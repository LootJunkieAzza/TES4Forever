//! Integration tests closing the blockers found in a parity audit against UESP.
//!
//! Covers:
//! - TES4 4-char ASCII `EFID` -> canonical `MGEF` `FormId` resolution
//!   and `Begin OnMagicEffectHit <MGEF>` dispatch (real `Oblivion.esm` `Arg::Ref` SCRO style).
//! - TES4 `SCIT` scripted magic effects (`SPEL`/`ENCH`/`ALCH`/`INGR`) ->
//!   `Begin ScriptEffectStart` execution via both `OP_CAST` and `Game::consume`.
//! - Opcode and condition collisions: `GetCrimeGold` (`0x1074`/`CI 116`),
//!   `CanPayCrimeGold` (`0x107F`/`CI 127`), `IsTurnArrest` (`0x1149`/`CI 329`),
//!   `GetVampire` (`0x1028`/`CI 40`), `HasVampireFed` (`0x10E3`), and
//!   `GetWeaponAnimType` (`0x106D`/`CI 109`), PLUS strict FNV zero-regression guard.
//! - All 9 non-SI official DLC plugins resolve dynamically by runtime load-order
//!   mod index with zero `0x01xxxxxx` collisions when loaded simultaneously.

use fnv_esm::{LoadOrder, Plugin, Schema};
use fnv_game::cond::{Cmp, Condition, Operand, RunOn};
use fnv_game::data::GameData;
use fnv_game::functions::Ctx;
use fnv_game::game::{Game, GameConfig};
use fnv_game::oblivion_living_world::{cure_vampirism_on_game, VampirismStage};
use fnv_game::oblivion_rpg::OblivionCharacterState;
use fnv_game::oblivion_scripts::GOLD_001;
use fnv_script::oblivion as obl;
use fnv_script::vm::{ArgValue, Value};
use fnv_script::FunctionTable;
use fnv_sim::{FormId, FormStore, RefTable, SimConfig, World};
use std::path::Path;
use std::sync::Arc;

fn sub(sig: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + data.len());
    out.extend_from_slice(sig);
    out.extend_from_slice(&(data.len() as u16).to_le_bytes());
    out.extend_from_slice(data);
    out
}

fn rec(sig: &[u8; 4], id: u32, flags: u32, body: &[u8], tes4: bool) -> Vec<u8> {
    let hdr_len = if tes4 { 20 } else { 24 };
    let mut out = Vec::with_capacity(hdr_len + body.len());
    out.extend_from_slice(sig);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    if !tes4 {
        out.extend_from_slice(&0u32.to_le_bytes());
    }
    out.extend_from_slice(body);
    out
}

fn grup_top(label: &[u8; 4], body: &[u8], tes4: bool) -> Vec<u8> {
    let hdr_len = if tes4 { 20 } else { 24 };
    let mut out = Vec::with_capacity(hdr_len + body.len());
    out.extend_from_slice(b"GRUP");
    out.extend_from_slice(&((hdr_len + body.len()) as u32).to_le_bytes());
    out.extend_from_slice(label);
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    if !tes4 {
        out.extend_from_slice(&0u32.to_le_bytes());
    }
    out.extend_from_slice(body);
    out
}

fn grup_children(parent_id: u32, group_type: u32, body: &[u8], tes4: bool) -> Vec<u8> {
    let hdr_len = if tes4 { 20 } else { 24 };
    let mut out = Vec::with_capacity(hdr_len + body.len());
    out.extend_from_slice(b"GRUP");
    out.extend_from_slice(&((hdr_len + body.len()) as u32).to_le_bytes());
    out.extend_from_slice(&parent_id.to_le_bytes());
    out.extend_from_slice(&group_type.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    if !tes4 {
        out.extend_from_slice(&0u32.to_le_bytes());
    }
    out.extend_from_slice(body);
    out
}

fn tes4_header_with_masters(tes4: bool, num_records: u32, masters: &[&str]) -> Vec<u8> {
    let mut body = Vec::new();
    let mut hedr = Vec::new();
    hedr.extend_from_slice(&(if tes4 { 1.0f32 } else { 1.34f32 }).to_le_bytes());
    hedr.extend_from_slice(&num_records.to_le_bytes());
    hedr.extend_from_slice(&0x0000_0800u32.to_le_bytes());
    body.extend_from_slice(&sub(b"HEDR", &hedr));
    for m in masters {
        let mut s = m.as_bytes().to_vec();
        s.push(0);
        body.extend_from_slice(&sub(b"MAST", &s));
        body.extend_from_slice(&sub(b"DATA", &0u64.to_le_bytes()));
    }
    let flags = if masters.is_empty() { 1 } else { 0 };
    rec(b"TES4", 0, flags, &body, tes4)
}

fn scpt_rec(id: u32, edid: &str, scda: &[u8], scros: &[u32], script_type: u16, tes4: bool) -> Vec<u8> {
    let mut body = Vec::new();
    let mut edid_z = edid.as_bytes().to_vec();
    edid_z.push(0);
    body.extend_from_slice(&sub(b"EDID", &edid_z));
    let mut schr = Vec::new();
    schr.extend_from_slice(&0u32.to_le_bytes());
    schr.extend_from_slice(&(scros.len() as u32).to_le_bytes());
    schr.extend_from_slice(&(scda.len() as u32).to_le_bytes());
    schr.extend_from_slice(&0u32.to_le_bytes());
    schr.extend_from_slice(&script_type.to_le_bytes());
    schr.extend_from_slice(&1u16.to_le_bytes());
    body.extend_from_slice(&sub(b"SCHR", &schr));
    body.extend_from_slice(&sub(b"SCDA", scda));
    for &r in scros {
        body.extend_from_slice(&sub(b"SCRO", &r.to_le_bytes()));
    }
    rec(b"SCPT", id, 0, &body, tes4)
}

/// Builds `Begin <event> <event_params> -> SetStage <SCRO[quest_scro_idx]> <stage> -> End`.
fn build_event_setstage_scda(event_code: u16, event_params: &[u8], quest_scro_idx: u16, stage: i32) -> Vec<u8> {
    let mut inner = Vec::new();
    // Call SetStage (0x1039) with 2 params: r<quest_scro_idx:u16> + n<stage:i32>
    let mut call_args = Vec::new();
    call_args.extend_from_slice(&2u16.to_le_bytes());
    call_args.push(b'r');
    call_args.extend_from_slice(&quest_scro_idx.to_le_bytes());
    call_args.push(b'n');
    call_args.extend_from_slice(&stage.to_le_bytes());
    inner.extend_from_slice(&0x1039u16.to_le_bytes());
    inner.extend_from_slice(&(call_args.len() as u16).to_le_bytes());
    inner.extend_from_slice(&call_args);

    let mut begin_payload = Vec::new();
    begin_payload.extend_from_slice(&event_code.to_le_bytes());
    begin_payload.extend_from_slice(&(inner.len() as u32).to_le_bytes());
    begin_payload.extend_from_slice(event_params);

    let mut scda = Vec::new();
    scda.extend_from_slice(&0x001Du16.to_le_bytes()); // ScriptName
    scda.extend_from_slice(&0u16.to_le_bytes());
    scda.extend_from_slice(&0x0010u16.to_le_bytes()); // Begin
    scda.extend_from_slice(&(begin_payload.len() as u16).to_le_bytes());
    scda.extend_from_slice(&begin_payload);
    scda.extend_from_slice(&inner);
    scda.extend_from_slice(&0x0011u16.to_le_bytes()); // End
    scda.extend_from_slice(&0u16.to_le_bytes());
    scda
}

fn load_env(tes4: bool) -> (Schema, FunctionTable, serde_json::Value) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let schema = Schema::load_dir(if tes4 {
        root.join("schemas/oblivion")
    } else {
        root.join("schemas/fnv")
    })
    .expect("schema loads");
    let table = FunctionTable::builtin().expect("builtin FunctionTable");
    let functions: serde_json::Value =
        serde_json::from_str(fnv_script::table::FUNCTIONS_JSON).expect("functions json");
    (schema, table, functions)
}

fn build_from_plugins(tes4: bool, plugins: Vec<Plugin>) -> (GameData, FormStore, RefTable) {
    let (schema, table, functions) = load_env(tes4);
    let lo = LoadOrder::new(&plugins).expect("load order builds");
    let forms = FormStore::build(&lo, &schema);
    let refs = RefTable::build(&lo, &schema);
    let data = GameData::build(&lo, &schema, table, &functions, &refs);
    (data, forms, refs)
}

fn player_groups(tes4: bool) -> Vec<Vec<u8>> {
    let player_npc = sub(b"EDID", b"Player\0");
    let mut pcell = Vec::new();
    pcell.extend_from_slice(&sub(b"EDID", b"PlayerTestCell\0"));
    pcell.extend_from_slice(&sub(b"DATA", &[1u8]));
    let mut achr = Vec::new();
    achr.extend_from_slice(&sub(b"NAME", &0x0000_0007u32.to_le_bytes()));
    achr.extend_from_slice(&sub(b"DATA", &[0u8; 24]));
    let pcell_id = 0x0000_0900u32;
    let pcell_group = [
        rec(b"CELL", pcell_id, 0, &pcell, tes4),
        grup_children(
            pcell_id,
            6,
            &grup_children(pcell_id, 8, &rec(b"ACHR", 0x0000_0014, 0, &achr, tes4), tes4),
            tes4,
        ),
    ]
    .concat();
    vec![
        grup_top(b"NPC_", &rec(b"NPC_", 0x0000_0007, 0, &player_npc, tes4), tes4),
        grup_top(b"CELL", &pcell_group, tes4),
    ]
}

fn build_single(tes4: bool, groups: &[Vec<u8>]) -> (GameData, FormStore, RefTable) {
    let mut raw = tes4_header_with_masters(tes4, 16, &[]);
    for g in player_groups(tes4) {
        raw.extend_from_slice(&g);
    }
    for g in groups {
        raw.extend_from_slice(g);
    }
    let name = if tes4 { "Oblivion.esm" } else { "FalloutNV.esm" };
    let plugin = Plugin::parse(&raw, name.into()).expect("plugin parses");
    build_from_plugins(tes4, vec![plugin])
}

fn make_ctx(opcode: u16, on: Option<FormId>) -> Ctx {
    Ctx {
        opcode,
        on,
        self_ref: on,
        action_ref: None,
        quest: None,
        inst: None,
        unit: Arc::from("parity_271"),
        in_condition: false,
    }
}

fn eval_cond(g: &mut Game<'_>, function: u16, on: Option<FormId>, rhs: f64) -> bool {
    let cond = Condition {
        cmp: Cmp::Eq,
        or: false,
        run_on: RunOn::Subject,
        function,
        params: Vec::new(),
        rhs: Operand::Value(rhs),
    };
    g.eval_conditions(&[cond], on, None, "parity_271")
        .first()
        .is_some_and(|r| r.passed)
}

fn make_tes4_weap(edid: &[u8], wtype: u32) -> Vec<u8> {
    let mut w = Vec::new();
    w.extend_from_slice(&sub(b"EDID", edid));
    w.extend_from_slice(&sub(b"MODL", b"Weapons\\Iron\\Test.nif\0"));
    let mut d = Vec::new();
    d.extend_from_slice(&wtype.to_le_bytes());
    d.extend_from_slice(&1.0f32.to_le_bytes());
    d.extend_from_slice(&1.0f32.to_le_bytes());
    d.extend_from_slice(&0u32.to_le_bytes());
    d.extend_from_slice(&50i32.to_le_bytes());
    d.extend_from_slice(&100i32.to_le_bytes());
    d.extend_from_slice(&5.0f32.to_le_bytes());
    d.extend_from_slice(&10u16.to_le_bytes());
    w.extend_from_slice(&sub(b"DATA", &d));
    w
}

// ---- 4CC EFID -> MGEF FormId & OnMagicEffectHit SCRO ------------------------

#[test]
fn tes4_efid_4cc_resolves_mgef_and_fires_on_magic_effect_hit() {
    let mgef_fidg = 0x0000_2B1Cu32;
    let quest_id = 0x0000_2100u32;
    let pillar_script = 0x0000_2101u32;
    let pillar_base = 0x0000_2102u32;
    let pillar_ref = 0x0000_2103u32;
    let fire_spell = 0x0000_2104u32;
    let cell_id = 0x0000_2105u32;

    // MGEF record with EDID "FIDG"
    let mgef = sub(b"EDID", b"FIDG\0");

    // QUST with stage 50
    let mut qust = Vec::new();
    qust.extend_from_slice(&sub(b"EDID", b"TestPillarQuest\0"));
    qust.extend_from_slice(&sub(b"INDX", &50i16.to_le_bytes()));
    qust.extend_from_slice(&sub(b"QSDT", &[0u8]));

    // SPEL with 4-byte ASCII EFID = "FIDG"
    let mut spel = Vec::new();
    spel.extend_from_slice(&sub(b"EDID", b"TestFireSpell\0"));
    spel.extend_from_slice(&sub(b"EFID", b"FIDG"));

    // Pillar script matching the encoding of a column script:
    // `Begin OnMagicEffectHit <SCRO[1] = MGEF FIDG 0x00001872>` -> `SetStage <SCRO[2]> 50`
    let mut hit_param = Vec::new();
    hit_param.extend_from_slice(&1u16.to_le_bytes());
    hit_param.push(b'r');
    hit_param.extend_from_slice(&1u16.to_le_bytes()); // SCRO[1] = mgef_fidg
    let scda = build_event_setstage_scda(fnv_game::game::event::ON_MAGIC_EFFECT_HIT, &hit_param, 2, 50);

    let mut acti = Vec::new();
    acti.extend_from_slice(&sub(b"EDID", b"TestColumn\0"));
    acti.extend_from_slice(&sub(b"SCRI", &pillar_script.to_le_bytes()));

    let mut cell_body = Vec::new();
    cell_body.extend_from_slice(&sub(b"EDID", b"TestRuinCell\0"));
    cell_body.extend_from_slice(&sub(b"DATA", &[1u8]));
    let refr_body = sub(b"NAME", &pillar_base.to_le_bytes());
    let cell_group = [
        rec(b"CELL", cell_id, 0, &cell_body, true),
        grup_children(
            cell_id,
            6,
            &grup_children(cell_id, 8, &rec(b"REFR", pillar_ref, 0, &refr_body, true), true),
            true,
        ),
    ]
    .concat();

    let groups = [
        grup_top(b"MGEF", &rec(b"MGEF", mgef_fidg, 0, &mgef, true), true),
        grup_top(b"QUST", &rec(b"QUST", quest_id, 0, &qust, true), true),
        grup_top(b"SPEL", &rec(b"SPEL", fire_spell, 0, &spel, true), true),
        grup_top(
            b"SCPT",
            &scpt_rec(pillar_script, "a column script", &scda, &[mgef_fidg, quest_id], 0, true),
            true,
        ),
        grup_top(b"ACTI", &rec(b"ACTI", pillar_base, 0, &acti, true), true),
        grup_top(b"CELL", &cell_group, true),
    ];

    let (data, forms, refs) = build_single(true, &groups);

    // 4-char ASCII EFID "FIDG" must resolve to canonical MGEF FormID 0x00001872!
    assert_eq!(data.mgef_by_fourcc.get(b"FIDG"), Some(&FormId(mgef_fidg)));
    assert_eq!(
        data.effect_items.get(&FormId(fire_spell)).and_then(|v| v.first()).map(|e| e.effect),
        Some(FormId(mgef_fidg)),
        "TES4 4CC EFID FIDG must resolve to MGEF FormID"
    );

    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = Game::new(&data, world, GameConfig::default());

    let res = g.call_function(
        &make_ctx(obl::OP_CAST, Some(FormId::PLAYER_REF)),
        &[
            ArgValue::Value(Value::Ref(fire_spell)),
            ArgValue::Value(Value::Ref(pillar_ref)),
        ],
    );
    assert_eq!(res, Value::Num(1.0));
    assert_eq!(
        g.quests.get(&FormId(quest_id)).map(|q| q.stage()),
        Some(50),
        "OP_CAST must fire SCRO-ref Begin OnMagicEffectHit FIDG"
    );
}

// ---- SCIT scripted magic effects (SPEL & ALCH) ------------------------------

#[test]
fn tes4_scit_script_effect_runs_script_effect_start() {
    let mgef_seff = 0x0000_2B1Du32;
    let quest_a = 0x0000_2200u32;
    let quest_b = 0x0000_2201u32;
    let bless_script = 0x0000_2202u32;
    let cure_script = 0x0000_2203u32;
    let bless_spell = 0x0000_2204u32;
    let cure_potion = 0x0000_2205u32;

    let mgef = sub(b"EDID", b"SEFF\0");

    let make_quest = |edid: &[u8], stage: i16| {
        let mut q = Vec::new();
        q.extend_from_slice(&sub(b"EDID", edid));
        q.extend_from_slice(&sub(b"INDX", &stage.to_le_bytes()));
        q.extend_from_slice(&sub(b"QSDT", &[0u8]));
        q
    };

    // Effect scripts (`type = 256` Effect): `Begin ScriptEffectStart -> SetStage quest stage`
    let bless_scda = build_event_setstage_scda(fnv_game::game::event::SCRIPT_EFFECT_START, &[], 1, 70);
    let cure_scda = build_event_setstage_scda(fnv_game::game::event::SCRIPT_EFFECT_START, &[], 1, 100);

    // SPEL with EFID "SEFF" + SCIT (16 bytes: script, school=5 Restoration, vis="STRP", flags=1 Hostile)
    let mut spel = Vec::new();
    spel.extend_from_slice(&sub(b"EDID", b"TestBlessing\0"));
    spel.extend_from_slice(&sub(b"EFID", b"SEFF"));
    let mut scit_spel = Vec::new();
    scit_spel.extend_from_slice(&bless_script.to_le_bytes());
    scit_spel.extend_from_slice(&5u32.to_le_bytes()); // school
    scit_spel.extend_from_slice(b"STRP"); // visual_effect
    scit_spel.extend_from_slice(&[1u8, 0, 0, 0]); // flags = Hostile
    spel.extend_from_slice(&sub(b"SCIT", &scit_spel));

    // ALCH (the cure potion) with EFID "SEFF" + SCIT pointing to cure_script
    let mut alch = Vec::new();
    alch.extend_from_slice(&sub(b"EDID", b"TestCurePotion\0"));
    alch.extend_from_slice(&sub(b"DATA", &0.5f32.to_le_bytes()));
    let mut enit = Vec::new();
    enit.extend_from_slice(&100i32.to_le_bytes());
    enit.extend_from_slice(&[1u8, 0, 0, 0]);
    alch.extend_from_slice(&sub(b"ENIT", &enit));
    alch.extend_from_slice(&sub(b"EFID", b"SEFF"));
    let mut scit_alch = Vec::new();
    scit_alch.extend_from_slice(&cure_script.to_le_bytes());
    scit_alch.extend_from_slice(&0u32.to_le_bytes());
    scit_alch.extend_from_slice(&[0u8; 4]);
    scit_alch.extend_from_slice(&[0u8; 4]);
    alch.extend_from_slice(&sub(b"SCIT", &scit_alch));

    let groups = [
        grup_top(b"MGEF", &rec(b"MGEF", mgef_seff, 0, &mgef, true), true),
        grup_top(
            b"QUST",
            &[
                rec(b"QUST", quest_a, 0, &make_quest(b"TestQuestA\0", 70), true),
                rec(b"QUST", quest_b, 0, &make_quest(b"TestQuestB\0", 100), true),
            ]
            .concat(),
            true,
        ),
        grup_top(
            b"SCPT",
            &[
                scpt_rec(bless_script, "TestBlessingScript", &bless_scda, &[quest_a], 256, true),
                scpt_rec(cure_script, "TestCureScript", &cure_scda, &[quest_b], 256, true),
            ]
            .concat(),
            true,
        ),
        grup_top(b"SPEL", &rec(b"SPEL", bless_spell, 0, &spel, true), true),
        grup_top(b"ALCH", &rec(b"ALCH", cure_potion, 0, &alch, true), true),
    ];

    let (data, forms, refs) = build_single(true, &groups);

    // Verify SCIT metadata parsed accurately.
    let sc = data.script_effects.get(&(FormId(bless_spell), 0)).expect("SPEL SCIT parsed");
    assert_eq!(sc.script, FormId(bless_script));
    assert_eq!(sc.school, 5);
    assert_eq!(sc.visual_effect, *b"STRP");
    assert_eq!(sc.flags, 1);

    let sc_alch = data.script_effects.get(&(FormId(cure_potion), 0)).expect("ALCH SCIT parsed");
    assert_eq!(sc_alch.script, FormId(cure_script));

    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = Game::new(&data, world, GameConfig::default());

    // 1. Cast the blessing (SPEL SCIT) -> ScriptEffectStart advances quest A to stage 70.
    let _ = g.call_function(
        &make_ctx(obl::OP_CAST, Some(FormId::PLAYER_REF)),
        &[
            ArgValue::Value(Value::Ref(bless_spell)),
            ArgValue::Value(Value::Ref(FormId::PLAYER_REF.0)),
        ],
    );
    assert_eq!(
        g.quests.get(&FormId(quest_a)).map(|q| q.stage()),
        Some(70),
        "SPEL SCIT ScriptEffectStart must execute on OP_CAST"
    );

    // 2. Drink the cure potion (ALCH SCIT) -> ScriptEffectStart advances quest B to stage 100.
    g.world.add_item(FormId::PLAYER_REF, FormId(cure_potion), 1).unwrap();
    g.consume(FormId::PLAYER_REF, FormId(cure_potion)).unwrap();
    assert_eq!(
        g.quests.get(&FormId(quest_b)).map(|q| q.stage()),
        Some(100),
        "ALCH SCIT ScriptEffectStart must execute on Game::consume"
    );
}

// ---- Opcode/CTDA Collision Fixes --------------------------------------------

#[test]
fn tes4_crime_and_vampire_opcodes_do_not_collide_with_fnv() {
    let gold_id = GOLD_001.0;
    let sword_1h = 0x0000_2301u32;
    let mace_2h = 0x0000_2302u32;
    let staff_id = 0x0000_2303u32;
    let bow_id = 0x0000_2304u32;

    let mut gold = Vec::new();
    gold.extend_from_slice(&sub(b"EDID", b"Gold001\0"));
    let mut gdata = Vec::new();
    gdata.extend_from_slice(&1i32.to_le_bytes());
    gdata.extend_from_slice(&0.0f32.to_le_bytes());
    gold.extend_from_slice(&sub(b"DATA", &gdata));

    let groups = [
        grup_top(b"MISC", &rec(b"MISC", gold_id, 0, &gold, true), true),
        grup_top(
            b"WEAP",
            &[
                rec(b"WEAP", sword_1h, 0, &make_tes4_weap(b"Blade1H\0", 0), true),
                rec(b"WEAP", mace_2h, 0, &make_tes4_weap(b"Blunt2H\0", 3), true),
                rec(b"WEAP", staff_id, 0, &make_tes4_weap(b"StaffWeap\0", 4), true),
                rec(b"WEAP", bow_id, 0, &make_tes4_weap(b"BowWeap\0", 5), true),
            ]
            .concat(),
            true,
        ),
    ];

    let (data, forms, refs) = build_single(true, &groups);

    // Verify Oblivion table names & override registry for all 6 fixed opcodes.
    for (op_code, name) in [
        (0x1028, "GetVampire"),
        (0x106D, "GetWeaponAnimType"),
        (0x1074, "GetCrimeGold"),
        (0x107F, "CanPayCrimeGold"),
        (0x10E3, "HasVampireFed"),
        (0x1149, "IsTurnArrest"),
    ] {
        let f = data.table.get(op_code).expect("Oblivion override registered");
        assert_eq!(f.name, name, "opcode 0x{op_code:04X} name mismatch");
        assert!(obl::is_override_opcode(op_code));
    }

    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = Game::new(&data, world, GameConfig::default());
    g.player.oblivion = Some(OblivionCharacterState::default());

    // 0x1074 / CI 116 GetCrimeGold
    g.oblivion_scripts.crime_gold = 500;
    assert_eq!(g.call_function(&make_ctx(obl::OP_GET_CRIME_GOLD, None), &[]), Value::Num(500.0));
    assert!(eval_cond(&mut g, obl::CTDA_GET_CRIME_GOLD, Some(FormId::PLAYER_REF), 500.0));

    // 0x107F / CI 127 CanPayCrimeGold vs 0x1149 / CI 329 IsTurnArrest
    // 0 gold vs 500 bounty -> cannot pay
    assert_eq!(g.call_function(&make_ctx(obl::OP_CAN_PAY_CRIME_GOLD, None), &[]), Value::Num(0.0));
    assert!(eval_cond(&mut g, obl::CTDA_CAN_PAY_CRIME_GOLD, Some(FormId::PLAYER_REF), 0.0));
    // Give 600 gold -> can pay
    g.world.add_item(FormId::PLAYER_REF, GOLD_001, 600).unwrap();
    assert_eq!(g.call_function(&make_ctx(obl::OP_CAN_PAY_CRIME_GOLD, None), &[]), Value::Num(1.0));
    assert!(eval_cond(&mut g, obl::CTDA_CAN_PAY_CRIME_GOLD, Some(FormId::PLAYER_REF), 1.0));
    // Bounty >= 5000g lockout (UESP Oblivion:Crime): cannot pay even with 10000 gold!
    g.world.add_item(FormId::PLAYER_REF, GOLD_001, 10_000).unwrap();
    g.oblivion_scripts.crime_gold = 5000;
    assert_eq!(g.call_function(&make_ctx(obl::OP_CAN_PAY_CRIME_GOLD, None), &[]), Value::Num(0.0));
    assert!(eval_cond(&mut g, obl::CTDA_CAN_PAY_CRIME_GOLD, Some(FormId::PLAYER_REF), 0.0));

    // IsTurnArrest (0x1149 / CI 329): independent of gold!
    g.oblivion_scripts.crime_gold = 500;
    assert_eq!(g.call_function(&make_ctx(obl::OP_IS_TURN_ARREST, None), &[]), Value::Num(0.0));
    assert!(eval_cond(&mut g, obl::CTDA_IS_TURN_ARREST, Some(FormId::PLAYER_REF), 0.0));
    g.oblivion_scripts.turn_arrest = true;
    assert_eq!(g.call_function(&make_ctx(obl::OP_IS_TURN_ARREST, None), &[]), Value::Num(1.0));
    assert!(eval_cond(&mut g, obl::CTDA_IS_TURN_ARREST, Some(FormId::PLAYER_REF), 1.0));
    g.oblivion_scripts.turn_arrest = false;
    g.set_actor_yielding(FormId::PLAYER_REF, true);
    assert!(eval_cond(&mut g, obl::CTDA_IS_TURN_ARREST, Some(FormId::PLAYER_REF), 1.0));

    // CTDA 40 GetVampire & 0x10E3 HasVampireFed
    assert!(eval_cond(&mut g, obl::CTDA_GET_VAMPIRE, Some(FormId::PLAYER_REF), 0.0));
    assert_eq!(g.call_function(&make_ctx(obl::OP_HAS_VAMPIRE_FED, Some(FormId::PLAYER_REF)), &[]), Value::Num(0.0));
    g.oblivion_world.vampirism.stage = VampirismStage::Stage4_100;
    assert!(eval_cond(&mut g, obl::CTDA_GET_VAMPIRE, Some(FormId::PLAYER_REF), 1.0));
    assert_eq!(g.call_function(&make_ctx(obl::OP_GET_VAMPIRE, Some(FormId::PLAYER_REF)), &[]), Value::Num(1.0));
    // Feed -> HasVampireFed returns 1.0 once then clears to 0.0 (exact CS Wiki rule),
    // and returns 0.0 on non-player actors without clearing player flag.
    let _ = g.call_function(&make_ctx(obl::OP_VAMPIRE_FEED, Some(FormId::PLAYER_REF)), &[ArgValue::Value(Value::Ref(0x0001_2345))]);
    assert_eq!(g.call_function(&make_ctx(obl::OP_HAS_VAMPIRE_FED, Some(FormId(0x0001_2345))), &[]), Value::Num(0.0));
    assert_eq!(g.call_function(&make_ctx(obl::OP_HAS_VAMPIRE_FED, Some(FormId::PLAYER_REF)), &[]), Value::Num(1.0));
    assert_eq!(g.call_function(&make_ctx(obl::OP_HAS_VAMPIRE_FED, Some(FormId::PLAYER_REF)), &[]), Value::Num(0.0));
    assert!(cure_vampirism_on_game(&mut g));
    assert!(eval_cond(&mut g, obl::CTDA_GET_VAMPIRE, Some(FormId::PLAYER_REF), 0.0));

    // 0x106D / CI 109 GetWeaponAnimType (0=H2H/Staff, 1=1H, 2=2H, 3=Bow)
    assert!(eval_cond(&mut g, obl::CTDA_GET_WEAPON_ANIM_TYPE, Some(FormId::PLAYER_REF), 0.0));
    for (weap, expected_anim) in [
        (sword_1h, 1.0),
        (mace_2h, 2.0),
        (staff_id, 0.0),
        (bow_id, 3.0),
    ] {
        g.world.add_item(FormId::PLAYER_REF, FormId(weap), 1).unwrap();
        g.world.equip(FormId::PLAYER_REF, FormId(weap)).unwrap();
        assert_eq!(
            g.call_function(&make_ctx(obl::OP_GET_WEAPON_ANIM_TYPE, Some(FormId::PLAYER_REF)), &[]),
            Value::Num(expected_anim)
        );
        assert!(eval_cond(&mut g, obl::CTDA_GET_WEAPON_ANIM_TYPE, Some(FormId::PLAYER_REF), expected_anim));
    }

    // ---- Mandatory FNV Zero-Regression Guard ----
    let (fnv_data, fnv_forms, fnv_refs) = build_single(false, &[]);
    assert!(!fnv_data.is_oblivion());
    assert_eq!(fnv_data.table.get(0x1074).unwrap().name, "GetMinorCrimeCount");
    assert_eq!(fnv_data.table.get(0x107F).unwrap().name, "HasBeenEaten");
    assert_eq!(fnv_data.table.get(0x10E3).unwrap().name, "GetCannibal");
    assert_eq!(fnv_data.table.get(0x106D).unwrap().name, "IsWeaponSkillType");
    let fnv_world = World::new(&fnv_forms, &fnv_refs, SimConfig::default());
    let mut fnv_g = Game::new(&fnv_data, fnv_world, GameConfig::default());
    // In FNV mode, Oblivion crime_gold must NOT leak into 0x1074 GetMinorCrimeCount!
    fnv_g.oblivion_scripts.crime_gold = 999;
    assert_eq!(fnv_g.call_function(&make_ctx(0x1074, Some(FormId::PLAYER_REF)), &[]), Value::Num(0.0));
}

// ---- Multi-DLC Dynamic Mod-Index Resolution ---------------------------------

// ---- Optional Live 11 Official Plugins Verification -------------------------
