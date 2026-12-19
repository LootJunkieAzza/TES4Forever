//! Integration tests closing all 8 blockers discovered in the 271-Quest & 47-Catalog
//! UESP Parity Audit (`NEW-P0-1`..`NEW-P0-4`, `NEW-P0-7`, `NEW-P1-1`).
//!
//! Covers:
//! - `NEW-P0-1` part 1: TES4 4-char ASCII `EFID` -> canonical `MGEF` `FormId` resolution
//!   and `Begin OnMagicEffectHit <MGEF>` dispatch (real `Oblivion.esm` `Arg::Ref` SCRO style).
//! - `NEW-P0-1` part 2: TES4 `SCIT` scripted magic effects (`SPEL`/`ENCH`/`ALCH`/`INGR`) ->
//!   `Begin ScriptEffectStart` execution via both `OP_CAST` and `Game::consume`.
//! - `NEW-P0-2`, `NEW-P0-3`, `NEW-P0-4`, `NEW-P1-1`: `GetCrimeGold` (`0x1074`/`CI 116`),
//!   `CanPayCrimeGold` (`0x107F`/`CI 127`), `IsTurnArrest` (`0x1149`/`CI 329`),
//!   `GetVampire` (`0x1028`/`CI 40`), `HasVampireFed` (`0x10E3`), and
//!   `GetWeaponAnimType` (`0x106D`/`CI 109`), PLUS strict FNV zero-regression guard.
//! - `NEW-P0-7`: All 9 non-SI official DLC plugins resolve dynamically by runtime load-order
//!   mod index with zero `0x01xxxxxx` collisions when loaded simultaneously.

use fnv_esm::{LoadOrder, Plugin, Schema};
use fnv_game::cond::{Cmp, Condition, Operand, RunOn};
use fnv_game::data::GameData;
use fnv_game::functions::Ctx;
use fnv_game::game::{Game, GameConfig};
use fnv_game::oblivion_dlc::{
    activate_orrery_console, apply_horse_armor, buy_battlehorn_upgrade, can_equip_crusader_relic,
    deliver_orrery_part, dlc_mod_index, pray_shrine_of_sithis, pray_wayshrine,
    record_thieves_den_skeleton_kill, ArmoredHorseSlot, BattlehornState, HorseArmorKind,
    HorseArmorState, KnightsOfTheNineState, OrreryState, ThievesDenState, VileLairState,
    WayshrineDeity, BATTLEHORN_RECEIPT_BEDROOM, BATTLEHORN_RECEIPT_DINING,
    BATTLEHORN_RECEIPT_FORGE, BATTLEHORN_RECEIPT_KITCHEN, BATTLEHORN_RECEIPT_LIBRARY,
    BATTLEHORN_RECEIPT_MEN_AT_ARMS, BATTLEHORN_RECEIPT_TRAINING_ROOM,
    BATTLEHORN_RECEIPT_TROPHY_HALL, BATTLEHORN_RECEIPT_WINE_CELLAR, CRUSADER_RELIC_LOCAL_IDS,
    ORRERY_MOON_POWERS, ORRERY_PARTS, PLUGIN_BATTLEHORN, PLUGIN_FROSTCRAG, PLUGIN_HORSE_ARMOR,
    PLUGIN_KNIGHTS, PLUGIN_MEHRUNES_RAZOR, PLUGIN_ORRERY, PLUGIN_THIEVES_DEN, PLUGIN_VILE_LAIR,
    QUST_BATTLEHORN, QUST_FROSTCRAG, QUST_HORSE_ARMOR, QUST_MEHRUNES_RAZOR, QUST_ND_PILGRIM,
    QUST_ORRERY, QUST_THIEVES_DEN, QUST_VILE_LAIR, SPEL_SITHIS_BLESSING_2,
};
use fnv_game::oblivion_gates::GrayCowlState;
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

// ---- NEW-P0-1 (Part 1): 4CC EFID -> MGEF FormId & OnMagicEffectHit SCRO -----

#[test]
fn tes4_efid_4cc_resolves_mgef_and_fires_on_magic_effect_hit() {
    let mgef_fidg = 0x0000_1872u32;
    let quest_id = 0x0000_2100u32;
    let pillar_script = 0x0000_2101u32;
    let pillar_base = 0x0000_2102u32;
    let pillar_ref = 0x0000_2103u32;
    let fire_spell = 0x0000_2104u32;
    let cell_id = 0x0000_2105u32;

    // MGEF record with EDID "FIDG" (real Oblivion.esm MGEF FormID 0x00001872)
    let mgef = sub(b"EDID", b"FIDG\0");

    // QUST with stage 50
    let mut qust = Vec::new();
    qust.extend_from_slice(&sub(b"EDID", b"MG10Vahtacen\0"));
    qust.extend_from_slice(&sub(b"INDX", &50i16.to_le_bytes()));
    qust.extend_from_slice(&sub(b"QSDT", &[0u8]));

    // SPEL with 4-byte ASCII EFID = "FIDG"
    let mut spel = Vec::new();
    spel.extend_from_slice(&sub(b"EDID", b"MG10FireSpell\0"));
    spel.extend_from_slice(&sub(b"EFID", b"FIDG"));

    // Pillar script matching real Oblivion.esm MG10ColumnScript encoding:
    // `Begin OnMagicEffectHit <SCRO[1] = MGEF FIDG 0x00001872>` -> `SetStage <SCRO[2]> 50`
    let mut hit_param = Vec::new();
    hit_param.extend_from_slice(&1u16.to_le_bytes());
    hit_param.push(b'r');
    hit_param.extend_from_slice(&1u16.to_le_bytes()); // SCRO[1] = mgef_fidg
    let scda = build_event_setstage_scda(fnv_game::game::event::ON_MAGIC_EFFECT_HIT, &hit_param, 2, 50);

    let mut acti = Vec::new();
    acti.extend_from_slice(&sub(b"EDID", b"MG10GiantColumn\0"));
    acti.extend_from_slice(&sub(b"SCRI", &pillar_script.to_le_bytes()));

    let mut cell_body = Vec::new();
    cell_body.extend_from_slice(&sub(b"EDID", b"Vahtacen02\0"));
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
            &scpt_rec(pillar_script, "MG10ColumnScript", &scda, &[mgef_fidg, quest_id], 0, true),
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
        "OP_CAST must fire real Oblivion SCRO-ref Begin OnMagicEffectHit FIDG"
    );
}

// ---- NEW-P0-1 (Part 2): SCIT scripted magic effects (SPEL & ALCH) -----------

#[test]
fn tes4_scit_script_effect_runs_script_effect_start() {
    let mgef_seff = 0x0000_189Au32;
    let nd10_quest = 0x0000_2200u32;
    let ms40_quest = 0x0000_2201u32;
    let talos_script = 0x0000_2202u32;
    let cure_script = 0x0000_2203u32;
    let talos_spell = 0x0000_2204u32;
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
    let talos_scda = build_event_setstage_scda(fnv_game::game::event::SCRIPT_EFFECT_START, &[], 1, 70);
    let cure_scda = build_event_setstage_scda(fnv_game::game::event::SCRIPT_EFFECT_START, &[], 1, 100);

    // SPEL with EFID "SEFF" + SCIT (16 bytes: script, school=5 Restoration, vis="STRP", flags=1 Hostile)
    let mut spel = Vec::new();
    spel.extend_from_slice(&sub(b"EDID", b"ND10BlessingOfTalos\0"));
    spel.extend_from_slice(&sub(b"EFID", b"SEFF"));
    let mut scit_spel = Vec::new();
    scit_spel.extend_from_slice(&talos_script.to_le_bytes());
    scit_spel.extend_from_slice(&5u32.to_le_bytes()); // school
    scit_spel.extend_from_slice(b"STRP"); // visual_effect
    scit_spel.extend_from_slice(&[1u8, 0, 0, 0]); // flags = Hostile
    spel.extend_from_slice(&sub(b"SCIT", &scit_spel));

    // ALCH (Vampire Cure potion) with EFID "SEFF" + SCIT pointing to cure_script
    let mut alch = Vec::new();
    alch.extend_from_slice(&sub(b"EDID", b"MS40VampireCurePotion\0"));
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
                rec(b"QUST", nd10_quest, 0, &make_quest(b"ND10\0", 70), true),
                rec(b"QUST", ms40_quest, 0, &make_quest(b"MS40\0", 100), true),
            ]
            .concat(),
            true,
        ),
        grup_top(
            b"SCPT",
            &[
                scpt_rec(talos_script, "ND10BlessingScript", &talos_scda, &[nd10_quest], 256, true),
                scpt_rec(cure_script, "MS40CureScript", &cure_scda, &[ms40_quest], 256, true),
            ]
            .concat(),
            true,
        ),
        grup_top(b"SPEL", &rec(b"SPEL", talos_spell, 0, &spel, true), true),
        grup_top(b"ALCH", &rec(b"ALCH", cure_potion, 0, &alch, true), true),
    ];

    let (data, forms, refs) = build_single(true, &groups);

    // Verify SCIT metadata parsed accurately.
    let sc = data.script_effects.get(&(FormId(talos_spell), 0)).expect("SPEL SCIT parsed");
    assert_eq!(sc.script, FormId(talos_script));
    assert_eq!(sc.school, 5);
    assert_eq!(sc.visual_effect, *b"STRP");
    assert_eq!(sc.flags, 1);

    let sc_alch = data.script_effects.get(&(FormId(cure_potion), 0)).expect("ALCH SCIT parsed");
    assert_eq!(sc_alch.script, FormId(cure_script));

    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = Game::new(&data, world, GameConfig::default());

    // 1. Cast Blessing of Talos (SPEL SCIT) -> ScriptEffectStart advances ND10 to stage 70.
    let _ = g.call_function(
        &make_ctx(obl::OP_CAST, Some(FormId::PLAYER_REF)),
        &[
            ArgValue::Value(Value::Ref(talos_spell)),
            ArgValue::Value(Value::Ref(FormId::PLAYER_REF.0)),
        ],
    );
    assert_eq!(
        g.quests.get(&FormId(nd10_quest)).map(|q| q.stage()),
        Some(70),
        "SPEL SCIT ScriptEffectStart must execute on OP_CAST"
    );

    // 2. Drink Vampire Cure potion (ALCH SCIT) -> ScriptEffectStart advances MS40 to stage 100.
    g.world.add_item(FormId::PLAYER_REF, FormId(cure_potion), 1).unwrap();
    g.consume(FormId::PLAYER_REF, FormId(cure_potion)).unwrap();
    assert_eq!(
        g.quests.get(&FormId(ms40_quest)).map(|q| q.stage()),
        Some(100),
        "ALCH SCIT ScriptEffectStart must execute on Game::consume"
    );
}

// ---- NEW-P0-2, NEW-P0-3, NEW-P0-4, NEW-P1-1: Opcode/CTDA Collision Fixes ----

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

    // NEW-P0-2: 0x1074 / CI 116 GetCrimeGold
    g.oblivion_scripts.crime_gold = 500;
    assert_eq!(g.call_function(&make_ctx(obl::OP_GET_CRIME_GOLD, None), &[]), Value::Num(500.0));
    assert!(eval_cond(&mut g, obl::CTDA_GET_CRIME_GOLD, Some(FormId::PLAYER_REF), 500.0));

    // NEW-P0-3: 0x107F / CI 127 CanPayCrimeGold vs 0x1149 / CI 329 IsTurnArrest
    // 0 gold vs 500 bounty -> cannot pay
    assert_eq!(g.call_function(&make_ctx(obl::OP_CAN_PAY_CRIME_GOLD, None), &[]), Value::Num(0.0));
    assert!(eval_cond(&mut g, obl::CTDA_CAN_PAY_CRIME_GOLD, Some(FormId::PLAYER_REF), 0.0));
    // Give 600 gold -> can pay
    g.world.add_item(FormId::PLAYER_REF, GOLD_001, 600).unwrap();
    assert_eq!(g.call_function(&make_ctx(obl::OP_CAN_PAY_CRIME_GOLD, None), &[]), Value::Num(1.0));
    assert!(eval_cond(&mut g, obl::CTDA_CAN_PAY_CRIME_GOLD, Some(FormId::PLAYER_REF), 1.0));
    // Bounty >= 5000g lockout (UESP Oblivion:Crime GAP-25): cannot pay even with 10000 gold!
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

    // NEW-P0-4: CTDA 40 GetVampire & 0x10E3 HasVampireFed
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

    // NEW-P1-1: 0x106D / CI 109 GetWeaponAnimType (0=H2H/Staff, 1=1H, 2=2H, 3=Bow)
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

// ---- NEW-P0-7: Multi-DLC Dynamic Mod-Index Resolution -----------------------

#[test]
fn tes4_multi_dlc_formids_resolve_by_plugin_load_order() {
    // Load Oblivion.esm (0x00) + SI (0x01) + all 8 content DLCs at indices 0x02..0x09 simultaneously!
    let make_plugin = |name: &str, masters: &[&str]| {
        let mut raw = tes4_header_with_masters(true, 0, masters);
        if masters.is_empty() {
            for g in player_groups(true) {
                raw.extend_from_slice(&g);
            }
        }
        Plugin::parse(&raw, name.into()).expect("synthetic DLC parses")
    };
    let plugins = vec![
        make_plugin("Oblivion.esm", &[]),
        make_plugin("DLCShiveringIsles.esp", &["Oblivion.esm"]),
        make_plugin(PLUGIN_KNIGHTS, &["Oblivion.esm"]),       // 0x02
        make_plugin(PLUGIN_FROSTCRAG, &["Oblivion.esm"]),     // 0x03
        make_plugin(PLUGIN_BATTLEHORN, &["Oblivion.esm"]),    // 0x04
        make_plugin(PLUGIN_VILE_LAIR, &["Oblivion.esm"]),     // 0x05
        make_plugin(PLUGIN_THIEVES_DEN, &["Oblivion.esm"]),   // 0x06
        make_plugin(PLUGIN_ORRERY, &["Oblivion.esm"]),        // 0x07
        make_plugin(PLUGIN_MEHRUNES_RAZOR, &["Oblivion.esm"]),// 0x08
        make_plugin(PLUGIN_HORSE_ARMOR, &["Oblivion.esm"]),   // 0x09
    ];

    let (data, forms, refs) = build_from_plugins(true, plugins);

    // Every DLC must resolve to its exact runtime load-order index with 0 collisions!
    assert_eq!(dlc_mod_index(&data, PLUGIN_KNIGHTS), Some(2));
    assert_eq!(dlc_mod_index(&data, PLUGIN_FROSTCRAG), Some(3));
    assert_eq!(dlc_mod_index(&data, PLUGIN_BATTLEHORN), Some(4));
    assert_eq!(dlc_mod_index(&data, PLUGIN_VILE_LAIR), Some(5));
    assert_eq!(dlc_mod_index(&data, PLUGIN_THIEVES_DEN), Some(6));
    assert_eq!(dlc_mod_index(&data, PLUGIN_ORRERY), Some(7));
    assert_eq!(dlc_mod_index(&data, PLUGIN_MEHRUNES_RAZOR), Some(8));
    assert_eq!(dlc_mod_index(&data, PLUGIN_HORSE_ARMOR), Some(9));

    let resolved_quests = [
        QUST_ND_PILGRIM.resolve_in(&data).unwrap(),
        QUST_FROSTCRAG.resolve_in(&data).unwrap(),
        QUST_BATTLEHORN.resolve_in(&data).unwrap(),
        QUST_VILE_LAIR.resolve_in(&data).unwrap(),
        QUST_THIEVES_DEN.resolve_in(&data).unwrap(),
        QUST_ORRERY.resolve_in(&data).unwrap(),
        QUST_MEHRUNES_RAZOR.resolve_in(&data).unwrap(),
        QUST_HORSE_ARMOR.resolve_in(&data).unwrap(),
    ];
    assert_eq!(resolved_quests[0], FormId(0x0200_2D41));
    assert_eq!(resolved_quests[1], FormId(0x0300_0D53));
    assert_eq!(resolved_quests[2], FormId(0x0400_B089));
    assert_eq!(resolved_quests[3], FormId(0x0500_41C4));
    assert_eq!(resolved_quests[4], FormId(0x0600_3E84));
    assert_eq!(resolved_quests[5], FormId(0x0711_B9FB));
    assert_eq!(resolved_quests[6], FormId(0x0800_0ED9));
    assert_eq!(resolved_quests[7], FormId(0x0900_0CEC));
    let unique: std::collections::BTreeSet<FormId> = resolved_quests.into_iter().collect();
    assert_eq!(unique.len(), 8, "all 8 DLC quest FormIDs must be distinct");

    // Verify runtime DLC functions advance/return the dynamically resolved FormIDs (NOT 0x01xxxxxx!).
    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = Game::new(&data, world, GameConfig::default());
    g.player.oblivion = Some(OblivionCharacterState::default());

    // Knights of the Nine at index 0x02
    let mut knights = KnightsOfTheNineState::default();
    let cowl = GrayCowlState::default();
    for deity in WayshrineDeity::ALL {
        let _ = pray_wayshrine(&mut g, &mut knights, &cowl, deity);
    }
    assert!(g.quests.get(&FormId(0x0200_2D41)).unwrap().stages_done.contains(&200));
    g.oblivion_scripts.infamy = 5;
    let boots_idx2 = FormId((2u32 << 24) | CRUSADER_RELIC_LOCAL_IDS[0]);
    let boots_idx1 = FormId((1u32 << 24) | CRUSADER_RELIC_LOCAL_IDS[0]);
    assert!(!can_equip_crusader_relic(&g, boots_idx2, 99), "Knights index resolved from load_order (2)");
    assert!(can_equip_crusader_relic(&g, boots_idx1, 99), "wrong mod index 1 must NOT collide with Knights (2)");

    // Battlehorn Castle at index 0x04
    let mut bh = BattlehornState::default();
    for r in [
        BATTLEHORN_RECEIPT_BEDROOM,
        BATTLEHORN_RECEIPT_LIBRARY,
        BATTLEHORN_RECEIPT_DINING,
        BATTLEHORN_RECEIPT_KITCHEN,
        BATTLEHORN_RECEIPT_WINE_CELLAR,
        BATTLEHORN_RECEIPT_TRAINING_ROOM,
        BATTLEHORN_RECEIPT_TROPHY_HALL,
        BATTLEHORN_RECEIPT_FORGE,
        BATTLEHORN_RECEIPT_MEN_AT_ARMS,
    ] {
        assert!(buy_battlehorn_upgrade(&mut g, &mut bh, r.resolve_in(&data).unwrap()));
    }
    let bh_q = g.quests.get(&FormId(0x0400_B089)).expect("Battlehorn quest at 0x04");
    assert!(bh_q.stages_done.contains(&45));
    assert!(bh_q.stages_done.contains(&81));
    assert!(bh_q.stages_done.contains(&100));

    // Vile Lair at index 0x05
    let mut vl = VileLairState { ichor_activated: true, ..Default::default() };
    g.oblivion_scripts.fame = 1;
    g.oblivion_scripts.infamy = 60;
    assert_eq!(
        pray_shrine_of_sithis(&mut g, &mut vl, FormId(0), 5.0),
        Some(SPEL_SITHIS_BLESSING_2.with_mod_index(5))
    );

    // Thieves Den at index 0x06
    let mut td = ThievesDenState::default();
    for _ in 0..7 {
        record_thieves_den_skeleton_kill(&mut g, &mut td);
    }
    assert!(g.quests.get(&FormId(0x0600_3E84)).unwrap().stages_done.contains(&18));

    // Orrery at index 0x07
    let mut orrery = OrreryState::default();
    for p in ORRERY_PARTS {
        assert!(deliver_orrery_part(&mut g, &mut orrery, p.with_mod_index(7)));
    }
    assert!(g.quests.get(&FormId(0x0711_B9FB)).unwrap().stages_done.contains(&100));
    assert_eq!(
        activate_orrery_console(&mut g, &mut orrery, 9.0),
        Some((ORRERY_MOON_POWERS[3].0.with_mod_index(7), ORRERY_MOON_POWERS[3].1))
    );

    // Horse Armor at index 0x09 (auto-resolved from load_order, ignoring fallback arg 1)
    let mut ha = HorseArmorState::default();
    let (crea, _) = apply_horse_armor(&mut g, &mut ha, ArmoredHorseSlot::Shadowmere, HorseArmorKind::Steel, 1).unwrap();
    assert_eq!(crea, FormId(0x0900_0CE6));
}

// ---- Optional Live 11 Official Plugins Verification -------------------------

#[test]
#[ignore = "requires local Oblivion + 10 official DLCs via NVF_OBLIVION_DATA"]
fn real_official_11_plugins_271_quest_zero_decode_errors() {
    let root = std::env::var("NVF_OBLIVION_DATA").expect("set NVF_OBLIVION_DATA to Oblivion root or Data dir");
    let root_path = Path::new(&root);
    let data_dir = if root_path.join("Oblivion.esm").is_file() {
        root_path.to_path_buf()
    } else {
        root_path.join("Data")
    };
    let official_plugins = [
        "Oblivion.esm",
        "DLCShiveringIsles.esp",
        PLUGIN_KNIGHTS,
        PLUGIN_FROSTCRAG,
        PLUGIN_BATTLEHORN,
        PLUGIN_VILE_LAIR,
        PLUGIN_THIEVES_DEN,
        PLUGIN_ORRERY,
        PLUGIN_MEHRUNES_RAZOR,
        "DLCSpellTomes.esp",
        PLUGIN_HORSE_ARMOR,
    ];
    let mut plugins = Vec::with_capacity(official_plugins.len());
    for name in official_plugins {
        let p = Path::new(&data_dir).join(name);
        let bytes = std::fs::read(&p).unwrap_or_else(|e| panic!("failed reading {}: {e}", p.display()));
        plugins.push(Plugin::parse(&bytes, name.into()).unwrap_or_else(|e| panic!("parse {name}: {e}")));
    }

    let (data, _forms, _refs) = build_from_plugins(true, plugins);

    assert!(data.quests.len() >= 414, "expected >=414 QUST, got {}", data.quests.len());
    let total_qsta: usize = data.quests.values().map(|q| q.targets.len()).sum();
    assert!(total_qsta >= 1228, "expected >=1228 QSTA, got {total_qsta}");
    assert!(data.scripts.len() >= 3000, "expected >=3000 SCPTs, got {}", data.scripts.len());
    // All 158 executable SCIT entries across the 11 official plugins (161 raw SCIT
    // subrecords minus 3 null-script 0x00000000 placeholders: DarkNightBless,
    // RitualofDeactivation, DASheogorathRatPoison).
    assert_eq!(data.script_effects.len(), 158, "expected 158 executable official SCIT entries, got {}", data.script_effects.len());
    assert!(data.mgef_by_fourcc.len() >= 140, "expected >=140 MGEF 4CCs, got {}", data.mgef_by_fourcc.len());

    // Confirm every DLC quest resolves directly to a real loaded QUST record!
    for q in [
        QUST_ND_PILGRIM,
        QUST_FROSTCRAG,
        QUST_BATTLEHORN,
        QUST_VILE_LAIR,
        QUST_THIEVES_DEN,
        QUST_ORRERY,
        QUST_MEHRUNES_RAZOR,
        QUST_HORSE_ARMOR,
    ] {
        let resolved = q.resolve_in(&data).unwrap_or_else(|| panic!("missing plugin {}", q.plugin));
        assert!(data.quests.contains_key(&resolved), "resolved DLC quest {resolved} ({}) not found in GameData.quests", q.plugin);
    }
}
