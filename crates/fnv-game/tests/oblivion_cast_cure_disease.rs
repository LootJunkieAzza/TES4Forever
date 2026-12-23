//! Synthetic 7-control regression suite for generic TES4 `OP_CAST` execution of
//! winning `SPEL` `EFIT` items (`CUDI` Cure Disease and independent `REHE`/`RESP`/`REFA`
//! restore effects), with strict Fallout/FNV isolation.

use fnv_esm::{LoadOrder, Plugin, Schema};
use fnv_game::data::GameData;
use fnv_game::functions::Ctx;
use fnv_game::game::{Game, GameConfig};
use fnv_game::oblivion_living_world::{ActiveDisease, VampirismStage};
use fnv_game::oblivion_rpg::{OblivionAttribute, OblivionCharacterState};
use fnv_game::trace::EventKind;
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

fn rec(sig: &[u8; 4], form_id: u32, payload: &[u8], tes4: bool) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(sig);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&form_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    if !tes4 {
        out.extend_from_slice(&15u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out.extend_from_slice(payload);
    out
}

fn grup_top(label: &[u8; 4], body: &[u8], tes4: bool) -> Vec<u8> {
    let hdr_len = if tes4 { 20u32 } else { 24u32 };
    let mut out = Vec::new();
    out.extend_from_slice(b"GRUP");
    out.extend_from_slice(&(hdr_len + body.len() as u32).to_le_bytes());
    out.extend_from_slice(label);
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    if !tes4 {
        out.extend_from_slice(&0u32.to_le_bytes());
    }
    out.extend_from_slice(body);
    out
}

fn plugin_bytes(tes4: bool, masters: &[&str], groups: &[Vec<u8>]) -> Vec<u8> {
    let mut hedr = Vec::new();
    hedr.extend_from_slice(&(if tes4 { 1.0f32 } else { 1.34f32 }).to_le_bytes());
    hedr.extend_from_slice(&0i32.to_le_bytes());
    hedr.extend_from_slice(&0x800u32.to_le_bytes());
    let mut payload = sub(b"HEDR", &hedr);
    for m in masters {
        let mut s = m.as_bytes().to_vec();
        s.push(0);
        payload.extend_from_slice(&sub(b"MAST", &s));
        payload.extend_from_slice(&sub(b"DATA", &0u64.to_le_bytes()));
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"TES4");
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    if !tes4 {
        out.extend_from_slice(&15u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out.extend_from_slice(&payload);
    for g in groups {
        out.extend_from_slice(g);
    }
    out
}

fn efit(sig: &[u8; 4], magnitude: u32, duration: u32, actor_value: i32) -> Vec<u8> {
    let mut d = Vec::with_capacity(24);
    d.extend_from_slice(sig);
    d.extend_from_slice(&magnitude.to_le_bytes());
    d.extend_from_slice(&0u32.to_le_bytes()); // area
    d.extend_from_slice(&duration.to_le_bytes());
    d.extend_from_slice(&2u32.to_le_bytes()); // range: Target
    d.extend_from_slice(&actor_value.to_le_bytes());
    let mut out = sub(b"EFID", sig);
    out.extend_from_slice(&sub(b"EFIT", &d));
    out
}

fn mgef_rec(fid: u32, fourcc: &[u8; 4], tes4: bool) -> Vec<u8> {
    let mut edid = fourcc.to_vec();
    edid.push(0);
    rec(b"MGEF", fid, &sub(b"EDID", &edid), tes4)
}

fn spel_rec(fid: u32, edid: &str, full: &str, items: &[(&[u8; 4], u32, u32, i32)], tes4: bool) -> Vec<u8> {
    let mut body = Vec::new();
    let mut e = edid.as_bytes().to_vec();
    e.push(0);
    body.extend_from_slice(&sub(b"EDID", &e));
    let mut f = full.as_bytes().to_vec();
    f.push(0);
    body.extend_from_slice(&sub(b"FULL", &f));
    for &(sig, mag, dur, av) in items {
        body.extend_from_slice(&efit(sig, mag, dur, av));
    }
    rec(b"SPEL", fid, &body, tes4)
}

type PluginDef<'a> = (&'a str, &'a [&'a str], Vec<Vec<u8>>);

fn build_env(tes4: bool, plugin_defs: &[PluginDef<'_>]) -> (GameData, FormStore, RefTable) {
    let plugins: Vec<Plugin> = plugin_defs
        .iter()
        .map(|(name, masters, groups)| {
            Plugin::parse(&plugin_bytes(tes4, masters, groups), (*name).into()).expect("parse plugin")
        })
        .collect();
    let lo = LoadOrder::new(&plugins).expect("load order builds");
    let schema_dir = fnv_esm::schema::schema_dir_for(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas"),
        if tes4 {
            fnv_esm::HeaderFormat::Tes4
        } else {
            fnv_esm::HeaderFormat::Fallout
        },
    );
    let schema = Schema::load_dir(&schema_dir).expect("schema loads");
    let forms = FormStore::build(&lo, &schema);
    let refs = RefTable::build(&lo, &schema);
    let table = FunctionTable::builtin().expect("builtin table");
    let functions: serde_json::Value = serde_json::from_str(fnv_script::table::FUNCTIONS_JSON).unwrap();
    let data = GameData::build(&lo, &schema, table, &functions, &refs);
    (data, forms, refs)
}

fn cast_ctx(caller: Option<FormId>) -> Ctx {
    Ctx {
        unit: Arc::from("test|cast_cudi"),
        opcode: obl::OP_CAST,
        on: caller,
        self_ref: caller,
        action_ref: None,
        quest: None,
        inst: None,
        in_condition: false,
    }
}

fn cast(g: &mut Game<'_>, spell: FormId, target: FormId, caller: Option<FormId>) -> Value {
    g.call_function(
        &cast_ctx(caller),
        &[
            ArgValue::Value(Value::Ref(spell.0)),
            ArgValue::Value(Value::Ref(target.0)),
        ],
    )
}

fn hurt_diseased_player() -> OblivionCharacterState {
    OblivionCharacterState {
        max_health: 100.0,
        health: 40.0,
        magicka: 10.0,
        fatigue: 20.0,
        ..Default::default()
    }
}

fn infect_player(g: &mut Game<'_>, disease_id: FormId) {
    g.oblivion_world.vampirism.diseases.push(ActiveDisease {
        form_id: disease_id,
        name: "Synthetic Fever".into(),
        incubation_hours: 12.0,
        drained_attrs: vec![(OblivionAttribute::Strength, 5)],
    });
    g.oblivion_scripts.diseased_actors.insert(FormId::PLAYER_REF);
}

#[test]
fn cast_executes_cudi_and_restore_effects_independently_across_all_controls() {
    let mgef_group = grup_top(
        b"MGEF",
        &[
            mgef_rec(0x0000_1860, b"CUDI", true),
            mgef_rec(0x0000_1861, b"REHE", true),
            mgef_rec(0x0000_1862, b"RESP", true),
            mgef_rec(0x0000_1863, b"REFA", true),
            mgef_rec(0x0000_1864, b"LIGH", true),
        ]
        .concat(),
        true,
    );
    let spell_combo = FormId(0x0000_5001);
    let spell_translated = FormId(0x0000_5002);
    let spell_misleading = FormId(0x0000_5003);
    let spell_disease_only = FormId(0x0000_5004);
    let spell_override_target = FormId(0x0000_5005);
    let spel_group = grup_top(
        b"SPEL",
        &[
            // Control 1: CUDI + separate authored REHE(20) / RESP(15) / REFA(10).
            spel_rec(
                spell_combo.0,
                "SynthShrineEffect",
                "Quiet Cleansing",
                &[
                    (b"CUDI", 0, 0, -1),
                    (b"REHE", 20, 0, 8),
                    (b"RESP", 15, 0, 9),
                    (b"REFA", 10, 0, 10),
                ],
                true,
            ),
            // Control 2: Renamed/translated non-English identity with identical effects.
            spel_rec(
                spell_translated.0,
                "BenedictionPurete",
                "Benediction de la source",
                &[(b"CUDI", 0, 0, -1), (b"REHE", 25, 0, 8)],
                true,
            ),
            // Control 3: Misleading English name with ONLY LIGH (no CUDI, no restore).
            spel_rec(
                spell_misleading.0,
                "MisleadingCureDisease",
                "Misleading Cure Disease",
                &[(b"LIGH", 50, 10, -1)],
                true,
            ),
            // Control 7: Disease-only CUDI spell (must NOT restore HP/MP/FP).
            spel_rec(
                spell_disease_only.0,
                "PureCleanse",
                "Cleanse Only",
                &[(b"CUDI", 0, 0, -1)],
                true,
            ),
            // Base for Control 5 winning override.
            spel_rec(
                spell_override_target.0,
                "OverriddenCleanse",
                "Overridden Cleanse",
                &[(b"CUDI", 0, 0, -1), (b"REHE", 30, 0, 8)],
                true,
            ),
        ]
        .concat(),
        true,
    );
    // Control 5: Higher-priority plugin overrides `spell_override_target` to REMOVE CUDI and set REHE(12).
    let override_spel = grup_top(
        b"SPEL",
        &spel_rec(
            spell_override_target.0,
            "OverriddenCleanse",
            "Weakened Cleanse",
            &[(b"REHE", 12, 0, 8)],
            true,
        ),
        true,
    );
    // Control 4: Remapped mod-slot (0x01xxxxxx) MGEF + SPEL records.
    let mod_spel_id = FormId(0x0100_0901);
    let mod_spel = grup_top(
        b"SPEL",
        &spel_rec(
            0x0100_0901,
            "ModCleanse",
            "Mod Source",
            &[(b"CUDI", 0, 0, -1), (b"REHE", 18, 0, 8)],
            true,
        ),
        true,
    );

    let (data, forms, refs) = build_env(
        true,
        &[
            ("TestBase.esm", &[], vec![mgef_group, spel_group, actors()]),
            ("TestOverride.esp", &["TestBase.esm"], vec![override_spel, mod_spel]),
        ],
    );
    let shrine = FormId(0x0000_9001);
    let npc = FormId(0x0000_9002);

    // Control 1: CUDI + authored REHE(20) / RESP(15) / REFA(10) — NOT full vitals!
    {
        let mut g = Game::new(
            &data,
            World::new(&forms, &refs, SimConfig::default()),
            GameConfig::default(),
        );
        g.player.oblivion = Some(hurt_diseased_player());
        infect_player(&mut g, FormId(0x0000_7777));
        g.oblivion_world.vampirism.stage = VampirismStage::Stage1_25;
        let res = cast(&mut g, spell_combo, FormId::PLAYER_REF, Some(shrine));
        assert_eq!(res, Value::Num(1.0));
        assert!(
            g.oblivion_world.vampirism.diseases.is_empty(),
            "CUDI must cure standard diseases"
        );
        assert!(!g.oblivion_scripts.diseased_actors.contains(&FormId::PLAYER_REF));
        assert_eq!(
            g.oblivion_world.vampirism.stage,
            VampirismStage::Stage1_25,
            "CUDI must leave established vampirism intact"
        );
        let obl = g.player.oblivion.as_ref().unwrap();
        assert_eq!(obl.health, 60.0, "REHE(20) must restore 40->60, not max_health");
        assert_eq!(obl.magicka, 25.0, "RESP(15) must restore 10->25, not max_magicka");
        assert_eq!(obl.fatigue, 30.0, "REFA(10) must restore 20->30, not max_fatigue");
        assert!(
            g.events.iter().any(|e| matches!(e.kind, EventKind::EffectStarted { target, source, .. } if target == FormId::PLAYER_REF && source == spell_combo)),
            "OP_CAST must emit EffectStarted for engine consumers"
        );
    }

    // Control 2: Translated/renamed spell behaves identically.
    {
        let mut g = Game::new(
            &data,
            World::new(&forms, &refs, SimConfig::default()),
            GameConfig::default(),
        );
        g.player.oblivion = Some(hurt_diseased_player());
        infect_player(&mut g, FormId(0x0000_7778));
        assert_eq!(
            cast(&mut g, spell_translated, FormId::PLAYER_REF, Some(shrine)),
            Value::Num(1.0)
        );
        assert!(g.oblivion_world.vampirism.diseases.is_empty());
        assert!(!g.oblivion_scripts.diseased_actors.contains(&FormId::PLAYER_REF));
        let obl = g.player.oblivion.as_ref().unwrap();
        assert_eq!((obl.health, obl.magicka, obl.fatigue), (65.0, 10.0, 20.0));
    }

    // Control 3: Misleading English name ("MisleadingCureDisease") without CUDI does NOT cure or restore.
    {
        let mut g = Game::new(
            &data,
            World::new(&forms, &refs, SimConfig::default()),
            GameConfig::default(),
        );
        g.player.oblivion = Some(hurt_diseased_player());
        infect_player(&mut g, FormId(0x0000_7779));
        let _ = cast(&mut g, spell_misleading, FormId::PLAYER_REF, Some(shrine));
        assert_eq!(
            g.oblivion_world.vampirism.diseases.len(),
            1,
            "misleading English name must not cure disease"
        );
        assert!(g.oblivion_scripts.diseased_actors.contains(&FormId::PLAYER_REF));
        let obl = g.player.oblivion.as_ref().unwrap();
        assert_eq!((obl.health, obl.magicka, obl.fatigue), (40.0, 10.0, 20.0));
    }

    // Control 4: Remapped mod-slot FormID (0x01000901) works identically.
    {
        let mut g = Game::new(
            &data,
            World::new(&forms, &refs, SimConfig::default()),
            GameConfig::default(),
        );
        g.player.oblivion = Some(hurt_diseased_player());
        infect_player(&mut g, FormId(0x0100_0777));
        assert_eq!(
            cast(&mut g, mod_spel_id, FormId::PLAYER_REF, Some(shrine)),
            Value::Num(1.0)
        );
        assert!(g.oblivion_world.vampirism.diseases.is_empty());
        assert_eq!(g.player.oblivion.as_ref().unwrap().health, 58.0);
    }

    // Control 5: Winning override removing CUDI and reducing REHE 30 -> 12 takes effect once.
    {
        let mut g = Game::new(
            &data,
            World::new(&forms, &refs, SimConfig::default()),
            GameConfig::default(),
        );
        g.player.oblivion = Some(hurt_diseased_player());
        infect_player(&mut g, FormId(0x0000_777A));
        assert_eq!(
            cast(&mut g, spell_override_target, FormId::PLAYER_REF, Some(shrine)),
            Value::Num(1.0)
        );
        assert_eq!(
            g.oblivion_world.vampirism.diseases.len(),
            1,
            "override removing CUDI must keep disease"
        );
        assert!(g.oblivion_scripts.diseased_actors.contains(&FormId::PLAYER_REF));
        assert_eq!(
            g.player.oblivion.as_ref().unwrap().health,
            52.0,
            "winning REHE(12) must apply once"
        );
    }

    // Control 6: Absent spell FormID does nothing and does NOT fabricate success.
    {
        let mut g = Game::new(
            &data,
            World::new(&forms, &refs, SimConfig::default()),
            GameConfig::default(),
        );
        g.player.oblivion = Some(hurt_diseased_player());
        infect_player(&mut g, FormId(0x0000_777B));
        assert_eq!(
            cast(&mut g, FormId(0x00FE_DEAD), FormId::PLAYER_REF, Some(shrine)),
            Value::Num(0.0)
        );
        assert_eq!(g.oblivion_world.vampirism.diseases.len(), 1);
        assert_eq!(g.player.oblivion.as_ref().unwrap().health, 40.0);
    }

    // Control 7: Disease-only CUDI leaves vitals untouched, clears NPC diseased_actors, repeats cleanly, and persists across cold reload.
    {
        let mut g = Game::new(
            &data,
            World::new(&forms, &refs, SimConfig::default()),
            GameConfig::default(),
        );
        g.player.oblivion = Some(hurt_diseased_player());
        infect_player(&mut g, FormId(0x0000_777C));
        g.oblivion_scripts.diseased_actors.insert(npc);

        assert_eq!(
            cast(&mut g, spell_disease_only, FormId::PLAYER_REF, Some(shrine)),
            Value::Num(1.0)
        );
        assert!(g.oblivion_world.vampirism.diseases.is_empty());
        assert!(!g.oblivion_scripts.diseased_actors.contains(&FormId::PLAYER_REF));
        assert!(
            g.oblivion_scripts.diseased_actors.contains(&npc),
            "player cure must not clear unrelated NPC"
        );
        assert_eq!(
            (
                g.player.oblivion.as_ref().unwrap().health,
                g.player.oblivion.as_ref().unwrap().magicka,
                g.player.oblivion.as_ref().unwrap().fatigue
            ),
            (40.0, 10.0, 20.0),
            "disease-only CUDI must never restore vitals"
        );
        // No disease, change or listener remains to run.
        assert_eq!(
            cast(&mut g, spell_disease_only, FormId::PLAYER_REF, Some(shrine)),
            Value::ZERO
        );
        assert!(g.oblivion_world.vampirism.diseases.is_empty());
        assert_eq!(g.player.oblivion.as_ref().unwrap().health, 40.0);

        // NPC target cure clears only that NPC.
        assert_eq!(cast(&mut g, spell_disease_only, npc, Some(shrine)), Value::Num(1.0));
        assert!(!g.oblivion_scripts.diseased_actors.contains(&npc));

        // Cold save/reload preserves cured state.
        let snap = g.snapshot();
        let bytes = serde_json::to_vec(&snap).expect("serialize snapshot");
        let parsed = serde_json::from_slice(&bytes).expect("deserialize snapshot");
        let restored = Game::restore(
            &data,
            World::new(&forms, &refs, SimConfig::default()),
            GameConfig::default(),
            &parsed,
        )
        .expect("restore snapshot");
        assert!(restored.oblivion_world.vampirism.diseases.is_empty());
        assert!(!restored.oblivion_scripts.diseased_actors.contains(&FormId::PLAYER_REF));
        assert!(!restored.oblivion_scripts.diseased_actors.contains(&npc));
        assert_eq!(restored.player.oblivion.as_ref().unwrap().health, 40.0);
    }
}

#[test]
fn fallout_load_order_does_not_run_tes4_cudi_hook() {
    let mgef_group = grup_top(b"MGEF", &mgef_rec(0x0000_1860, b"CUDI", false), false);
    let mut spell = sub(b"EFID", &0x1860u32.to_le_bytes());
    spell.extend(sub(b"EFIT", &[0; 20]));
    let group = grup_top(b"SPEL", &rec(b"SPEL", 4321, &spell, false), false);
    let (data, forms, refs) = build_env(false, &[("FalloutNV.esm", &[], vec![mgef_group, group])]);
    assert!(!data.is_oblivion());
    assert!(
        data.mgef_by_fourcc.is_empty(),
        "FNV must never populate TES4 mgef_by_fourcc"
    );
    let mut g = Game::new(
        &data,
        World::new(&forms, &refs, SimConfig::default()),
        GameConfig::default(),
    );
    g.oblivion_scripts.diseased_actors.insert(FormId::PLAYER_REF);
    let effects = g.apply_magic_item_with(PLAYER, FormId(4321), None, false, &Default::default());
    assert_eq!(effects.len(), 1);
    assert_eq!(effects[0].effect, FormId(0x1860));
    assert!(!effects[0].inactive);
    assert!(g.magic_news.is_empty());
    assert!(g.oblivion_scripts.diseased_actors.contains(&FormId::PLAYER_REF));
}
const ACT: FormId = FormId(0x9001);
const NPC: FormId = FormId(0x9002);
const PLAYER: FormId = FormId::PLAYER_REF;
const CURE: FormId = FormId(7001);
const TIMED: FormId = FormId(7002);
const BURST: FormId = FormId(7003);
const ABSENT: FormId = FormId(7004);
const INACTIVE: FormId = FormId(7005);
const DISEASE: FormId = FormId(7006);
const OTHER: FormId = FormId(7007);
fn actors() -> Vec<u8> {
    use fnv_game::game::event;
    let script = |id, ev: u16, ops: Vec<u8>, refs: &[u32]| {
        let mut code = vec![29, 0, 0, 0, 16, 0, 6, 0];
        code.extend(ev.to_le_bytes());
        code.extend((ops.len() as u32).to_le_bytes());
        code.extend(ops);
        code.extend([17, 0, 0, 0]);
        let mut header = [0; 20];
        header[4..8].copy_from_slice(&(refs.len() as u32).to_le_bytes());
        header[8..12].copy_from_slice(&(code.len() as u32).to_le_bytes());
        let mut body = [sub(b"SCHR", &header), sub(b"SCDA", &code)].concat();
        for id in refs {
            body.extend(sub(b"SCRO", &id.to_le_bytes()));
        }
        rec(b"SCPT", id, &body, true)
    };
    let mut op = obl::OP_CAST.to_le_bytes().to_vec();
    op.extend([8, 0, 2, 0, b'r', 1, 0, b'r', 2, 0]);
    let scripts = [
        script(8010, event::ON_ACTIVATE, op, &[BURST.0, NPC.0]),
        script(8011, event::ON_MAGIC_EFFECT_HIT, vec![], &[]),
    ]
    .concat();
    let placed = |sig, id: FormId, base: u32| {
        rec(
            sig,
            id.0,
            &[sub(b"NAME", &base.to_le_bytes()), sub(b"DATA", &[0; 24])].concat(),
            true,
        )
    };
    let children = |kind: u32, data: &[u8]| {
        let mut group = grup_top(&8012u32.to_le_bytes(), data, true);
        group[12..16].copy_from_slice(&kind.to_le_bytes());
        group
    };
    let refs = [placed(b"ACHR", NPC, 8013), placed(b"REFR", ACT, 8014)].concat();
    let cell = [
        rec(b"CELL", 8012, &sub(b"DATA", &[1]), true),
        children(6, &children(9, &refs)),
    ]
    .concat();
    [
        grup_top(b"SCPT", &scripts, true),
        grup_top(
            b"NPC_",
            &rec(b"NPC_", 8013, &sub(b"SCRI", &8011u32.to_le_bytes()), true),
            true,
        ),
        grup_top(
            b"ACTI",
            &rec(b"ACTI", 8014, &sub(b"SCRI", &8010u32.to_le_bytes()), true),
            true,
        ),
        grup_top(b"CELL", &cell, true),
    ]
    .concat()
}
fn fixture() -> (GameData, FormStore, RefTable) {
    let effects = [b"CUDI", b"REHE", b"RESP", b"REFA", b"ZZZZ", b"DRAT"]
        .into_iter()
        .enumerate()
        .flat_map(|(i, key)| mgef_rec(6000 + i as u32, key, true))
        .collect::<Vec<_>>();
    let mut disease = sub(b"SPIT", &[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    disease.extend(efit(b"DRAT", 6, 60, -1));
    let spells = [
        spel_rec(CURE.0, "A", "a", &[(b"CUDI", 0, 0, -1)], true),
        spel_rec(
            TIMED.0,
            "B",
            "b",
            &[(b"REHE", 4, 2, 8), (b"RESP", 6, 2, 9), (b"REFA", 8, 2, 10)],
            true,
        ),
        spel_rec(
            BURST.0,
            "C",
            "c",
            &[(b"REHE", 5, 0, 8), (b"RESP", 7, 0, 9), (b"REFA", 9, 0, 10)],
            true,
        ),
        spel_rec(ABSENT.0, "D", "d", &[(b"XXXX", 4, 0, -1)], true),
        spel_rec(INACTIVE.0, "E", "e", &[(b"REHE", 8, 4, 8)], true),
        rec(b"SPEL", DISEASE.0, &disease, true),
        spel_rec(OTHER.0, "F", "f", &[(b"DRAT", 2, 60, -1)], true),
        spel_rec(7008, "G", "g", &[(b"ZZZZ", 42, 0, 9)], true),
    ]
    .concat();
    let (mut data, forms, refs) = build_env(
        true,
        &[(
            "A.esm",
            &[],
            vec![
                actors(),
                grup_top(b"MGEF", &effects, true),
                grup_top(b"SPEL", &spells, true),
            ],
        )],
    );
    use fnv_game::cond::{Cmp, Condition, Operand, RunOn};
    data.effect_items.get_mut(&INACTIVE).unwrap()[0]
        .conditions
        .push(Condition {
            cmp: Cmp::Eq,
            or: false,
            run_on: RunOn::Subject,
            function: 5,
            params: vec![],
            rhs: Operand::Value(-999.),
        });
    data.magic_effects.insert(
        FormId(6005),
        fnv_game::data::MagicEffectDef {
            flags: 6,
            archetype: 0,
            actor_value: Some(21),
            script: None,
            shader: None,
            resistance: None,
            effect_sound: None,
            hit_sound: None,
        },
    );
    (data, forms, refs)
}
fn hits(g: &Game<'_>) -> usize {
    g.events
        .iter()
        .filter(|e| matches!(e.kind, EventKind::BlockRun { on: Some(NPC), .. }))
        .count()
}
#[test]
fn invalid_cast_never_notifies_listener() {
    let (d, f, r) = fixture();
    let mut g = Game::new(&d, World::new(&f, &r, Default::default()), Default::default());
    assert!(g.present(NPC));
    assert!(g.on_magic_effect_hit_code(NPC, FormId(6001), Some(ACT)));
    let before = hits(&g);
    assert_eq!(before, 1);
    for (spell, target) in [
        (FormId(8123), NPC),
        (CURE, FormId(8124)),
        (ABSENT, NPC),
        (INACTIVE, NPC),
        (INACTIVE, NPC),
    ] {
        assert_eq!(cast(&mut g, spell, target, Some(ACT)), Value::ZERO, "{spell:?}");
        assert_eq!(hits(&g), before);
    }
    assert!(!g
        .events
        .iter()
        .any(|e| matches!(e.kind, EventKind::EffectStarted { .. })));
    assert_eq!(cast(&mut g, FormId(6001), NPC, Some(ACT)), Value::Num(1.));
    assert_eq!(hits(&g), before + 1);
    assert_eq!(
        cast(&mut g, FormId(u32::from_le_bytes(*b"REHE")), NPC, Some(ACT)),
        Value::Num(1.)
    );
    assert_eq!(hits(&g), before + 2);
    assert_eq!(cast(&mut g, BURST, ACT, Some(ACT)), Value::ZERO);
    assert!(!g.extra.get(&ACT).is_some_and(|e| !e.av_damage.is_empty()));
}
#[test]
fn activation_and_periodic_vitals() {
    let (d, f, r) = fixture();
    let mut g = Game::new(&d, World::new(&f, &r, Default::default()), Default::default());
    g.player.oblivion = Some(hurt_diseased_player());
    let codes = [
        fnv_game::actor_values::HEALTH,
        fnv_game::aid::TES4_MAGICKA,
        fnv_game::actor_values::FATIGUE,
    ];
    for code in codes {
        g.extra.entry(NPC).or_default().av_damage.insert(code, 30.);
    }
    let damage = |g: &Game<'_>| codes.map(|k| g.extra[&NPC].av_damage[&k]);
    g.activate(PLAYER, ACT, fnv_game::game::ActMode::Hand).unwrap();
    assert_eq!(hits(&g), 3);
    assert_eq!(damage(&g), [25., 23., 21.]);
    cast(&mut g, TIMED, NPC, Some(ACT));
    cast(&mut g, TIMED, PLAYER, Some(ACT));
    assert_eq!(damage(&g), [25., 23., 21.]);
    g.advance_effects(0.5);
    assert_eq!(damage(&g), [23., 20., 17.]);
    let snap: fnv_game::game::GameSnapshot =
        serde_json::from_slice(&serde_json::to_vec(&g.snapshot()).unwrap()).unwrap();
    let mut restored = Game::restore(
        &d,
        World::restore(&f, &r, &snap.sim).unwrap(),
        Default::default(),
        &snap,
    )
    .unwrap();
    restored.advance_effects(2.);
    assert_eq!(damage(&restored), [17., 11., 5.]);
    assert_eq!(restored.player.oblivion.as_ref().unwrap().magicka, 22.);
    g.advance_effects(2.);
    assert_eq!(damage(&g), [17., 11., 5.]);
    assert_eq!(hits(&g), 6);
    assert_eq!(cast(&mut g, FormId(7008), PLAYER, Some(ACT)), Value::ZERO);
    let p = g.player.oblivion.as_ref().unwrap();
    assert_eq!((p.health, p.magicka, p.fatigue), (48., 22., 36.));
}
#[test]
fn cure_reverses_only_affected_target_and_source() {
    use fnv_game::oblivion_magic::{ActiveEffectRevert, ActiveEffectSourceKind, MagicSchool};
    let (d, f, r) = fixture();
    let mut g = Game::new(&d, World::new(&f, &r, Default::default()), Default::default());
    g.player.oblivion = Some(hurt_diseased_player());
    let m = g.player.oblivion_magic.get_or_insert_default();
    for (kind, delta) in [
        (ActiveEffectSourceKind::Disease, -5.),
        (ActiveEffectSourceKind::Spell, 2.),
    ] {
        m.add_or_refresh_effect_detailed(
            if delta < 0. { DISEASE } else { OTHER },
            *b"DRAT",
            MagicSchool::Restoration,
            1.,
            9.,
            false,
            true,
            -1,
            0.,
            kind,
            ActiveEffectRevert {
                temp_health_delta: delta,
                ..Default::default()
            },
        );
    }
    for a in [PLAYER, NPC] {
        g.apply_magic_item(a, DISEASE, None, false);
        g.apply_magic_item(a, OTHER, None, false);
        assert_eq!(g.extra[&a].av_temporary[&21], -8.);
    }
    for a in [PLAYER, NPC] {
        let n = g.magic_news.len();
        cast(&mut g, CURE, a, Some(ACT));
        assert_eq!(g.extra[&a].av_temporary[&21], -2.);
        assert_eq!(g.magic_news.len(), n + 1);
        assert!(matches!(g.magic_news[n], fnv_game::magic_archetypes::MagicNews::Cured {
            actor, count: 1, ..
        } if actor == a));
        cast(&mut g, CURE, a, Some(ACT));
        assert_eq!(g.magic_news.len(), n + 1);
        if a == PLAYER {
            assert_eq!(g.extra[&NPC].av_temporary[&21], -8.);
        }
    }
    assert_eq!(g.player.oblivion.as_ref().unwrap().health, 45.);
    assert_eq!(g.player.oblivion_magic.as_ref().unwrap().active_effects.len(), 1);
    assert!(g.effects.iter().all(|e| e.source == OTHER));
    let snap = serde_json::from_slice(&serde_json::to_vec(&g.snapshot()).unwrap()).unwrap();
    let restored = Game::restore(&d, World::new(&f, &r, Default::default()), Default::default(), &snap).unwrap();
    assert_eq!(restored.extra[&NPC].av_temporary[&21], -2.);
    assert!(restored.effects.iter().all(|e| e.source == OTHER));
}
#[test]
fn winning_base_effect_replacement_remap_and_deletion() {
    for deleted in [false, true] {
        let spell = spel_rec(8200, "Essai", "Essai", &[(b"RESP", 9, 0, -1)], true);
        let mut replacement = mgef_rec(0x01002001, b"RESP", true);
        if deleted {
            replacement[8] |= 0x20;
        }
        let (d, f, r) = build_env(
            true,
            &[
                ("Prefix.esm", &[], vec![]),
                (
                    "Vital.esm",
                    &[],
                    vec![
                        grup_top(b"MGEF", &mgef_rec(0x2001, b"ZZZZ", true), true),
                        grup_top(b"SPEL", &spell, true),
                    ],
                ),
                (
                    "Override.esp",
                    &["Prefix.esm", "Vital.esm"],
                    vec![grup_top(b"MGEF", &replacement, true)],
                ),
            ],
        );
        let mut g = Game::new(&d, World::new(&f, &r, Default::default()), Default::default());
        g.player.oblivion = Some(hurt_diseased_player());
        let result = cast(&mut g, FormId(0x01002008), PLAYER, None);
        assert_eq!(result, Value::Num(if deleted { 0. } else { 1. }));
        assert_eq!(
            g.player.oblivion.as_ref().unwrap().magicka,
            if deleted { 10. } else { 19. }
        );
    }
}
#[test]
fn modified_restore_uses_resistance_and_potency_once() {
    let (mut d, f, r) = fixture();
    let mut def = d.magic_effects[&FormId(6005)].clone();
    def.flags = 1;
    def.archetype = -1;
    def.resistance = Some(0);
    d.magic_effects.insert(FormId(6001), def);
    let mut g = Game::new(&d, World::new(&f, &r, Default::default()), Default::default());
    g.player.oblivion = Some(hurt_diseased_player());
    g.extra.entry(PLAYER).or_default().actor_values.insert(0, 50.);
    let mods = fnv_game::aid::Mods {
        hit: true,
        health: 2.,
        potency: 2.,
        ..Default::default()
    };
    g.apply_magic_item_with(PLAYER, TIMED, None, false, &mods);
    g.advance_effects(1.);
    let p = g.player.oblivion.as_ref().unwrap();
    assert_eq!((p.health, p.magicka), (44., 22.));
    g.advance_effects(1.);
    g.extra.get_mut(&PLAYER).unwrap().actor_values.insert(0, 100.);
    let applied = g.apply_magic_item_with(PLAYER, BURST, None, false, &mods);
    assert_eq!(applied.len(), 2);
    assert_eq!(g.player.oblivion.as_ref().unwrap().health, 48.);
}
#[test]
fn duplicate_fourcc_uses_latest_plugin_once() {
    let spell = spel_rec(8120, "Spray", "Spray", &[(b"RESP", 11, 0, -1)], true);
    let (d, f, r) = build_env(
        true,
        &[
            (
                "One.esm",
                &[],
                vec![
                    grup_top(b"MGEF", &mgef_rec(8201, b"RESP", true), true),
                    grup_top(b"SPEL", &spell, true),
                ],
            ),
            (
                "Two.esp",
                &["One.esm"],
                vec![grup_top(b"MGEF", &mgef_rec(0x01002007, b"RESP", true), true)],
            ),
        ],
    );
    let mut g = Game::new(&d, World::new(&f, &r, Default::default()), Default::default());
    g.player.oblivion = Some(hurt_diseased_player());
    let applied = g.apply_magic_item_with(PLAYER, FormId(8120), None, false, &Default::default());
    assert_eq!(applied.len(), 1);
    assert_eq!(applied[0].effect, FormId(0x01002007));
    assert_eq!(g.player.oblivion.as_ref().unwrap().magicka, 21.);
}

#[test]
fn permanent_tes4_restore_ticks_per_second() {
    let (d, f, r) = fixture();
    let mut g = Game::new(&d, World::new(&f, &r, Default::default()), Default::default());
    g.player.oblivion = Some(hurt_diseased_player());
    // Ability / worn enchantment: permanent = true, zero duration.
    let ids = g.apply_magic_item(PLAYER, BURST, None, true);
    assert!(!ids.is_empty());
    assert!(ids.iter().all(|&id| {
        g.effects
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| e.change)
            .is_some_and(|c| c.kind == fnv_game::aid::ChangeKind::PerSecond)
    }));
    let before = g.player.oblivion.as_ref().unwrap().clone();
    assert!(before.fatigue < before.max_fatigue(), "fixture fatigue must have headroom");
    g.advance_effects(1.0);
    let after_1s = g.player.oblivion.as_ref().unwrap().clone();
    assert!(after_1s.health > before.health, "permanent restore must tick health at 1s");
    assert!(after_1s.magicka > before.magicka, "permanent restore must tick magicka at 1s");
    assert!(after_1s.fatigue > before.fatigue, "permanent restore must tick fatigue at 1s");
    g.advance_effects(1.0);
    let after_2s = g.player.oblivion.as_ref().unwrap().clone();
    assert!(after_2s.health > after_1s.health, "permanent restore must keep ticking health at 2s");
    assert!(after_2s.magicka > after_1s.magicka, "permanent restore must keep ticking magicka at 2s");
    assert!(after_2s.fatigue > after_1s.fatigue, "permanent restore must keep ticking fatigue at 2s");
}

#[test]
fn worn_ench_resolves_competing_mgefs_ticks_unequips_and_handles_deletion() {
    for mode in ["override", "deleted", "absent"] {
        let mut enit = [0u8; 16];
        enit[0..4].copy_from_slice(&3u32.to_le_bytes()); // ENCHANTMENT_APPAREL
        let mut ench_body = sub(b"ENIT", &enit);
        ench_body.extend(efit(b"REHE", 5, 0, 8));
        ench_body.extend(efit(b"RESP", 6, 0, 9));
        ench_body.extend(efit(b"REFA", 7, 0, 10));
        let raw_ench = 0x0000_4101u32;
        let raw_armo = 0x0000_4102u32;
        // Base.esm is at load-order index 1 (after Prefix.esm), Patch.esp is at index 2.
        let ench_id = FormId(0x0100_4101);
        let armo_id = FormId(0x0100_4102);
        let mut armo_body = sub(b"FULL", b"SynthTunic\0");
        armo_body.extend(sub(b"BMDT", &[0x04, 0, 0, 0, 0, 0, 0, 0])); // Upper body biped slot
        // TES4 ARMO stores its enchantment link in ENAM (schemas/oblivion/objects.json,
        // docs/spec-notes/oblivion-records.md §13).
        armo_body.extend(sub(b"ENAM", &raw_ench.to_le_bytes()));
        let mut base_groups = vec![
            grup_top(b"ENCH", &rec(b"ENCH", raw_ench, &ench_body, true), true),
            grup_top(b"ARMO", &rec(b"ARMO", raw_armo, &armo_body, true), true),
        ];
        let mut override_mgefs = Vec::new();
        if mode != "absent" {
            let mut base_mgefs = Vec::new();
            for (i, code) in [b"REHE", b"RESP", b"REFA"].into_iter().enumerate() {
                base_mgefs.extend(mgef_rec(0x2100 + i as u32, code, true));
                // In "override" mode, Patch.esp adds a distinct competing MGEF (slot 2).
                // In "deleted" mode, Patch.esp deletes Base.esm's winning MGEF (master slot 1).
                let patch_fid = if mode == "deleted" { 0x0100_2100 + i as u32 } else { 0x0200_2100 + i as u32 };
                let mut m = mgef_rec(patch_fid, code, true);
                if mode == "deleted" {
                    m[8] |= 0x20;
                }
                override_mgefs.extend(m);
            }
            base_groups.push(grup_top(b"MGEF", &base_mgefs, true));
        }
        let player_npc = rec(b"NPC_", 7, &sub(b"FULL", b"SynthPlayer\0"), true);
        let player_ref = rec(
            b"ACHR",
            PLAYER.0,
            &[sub(b"NAME", &7u32.to_le_bytes()), sub(b"DATA", &[0; 24])].concat(),
            true,
        );
        let mut pers = grup_top(&8020u32.to_le_bytes(), &player_ref, true);
        pers[12..16].copy_from_slice(&8u32.to_le_bytes()); // Persistent cell children
        let mut cell_grp = grup_top(&8020u32.to_le_bytes(), &pers, true);
        cell_grp[12..16].copy_from_slice(&6u32.to_le_bytes()); // Cell children
        let player_cell = [
            rec(b"CELL", 8020, &sub(b"DATA", &[1]), true),
            cell_grp,
        ]
        .concat();
        let mut defs: Vec<PluginDef<'_>> = vec![
            (
                "Prefix.esm",
                &[],
                vec![
                    grup_top(b"NPC_", &player_npc, true),
                    grup_top(b"CELL", &player_cell, true),
                ],
            ),
            ("Base.esm", &[], base_groups),
        ];
        if !override_mgefs.is_empty() {
            defs.push((
                "Patch.esp",
                &["Prefix.esm", "Base.esm"],
                vec![grup_top(b"MGEF", &override_mgefs, true)],
            ));
        }
        let (mut d, f, r) = build_env(true, &defs);
        // Simulate unordered mgef_by_fourcc rewrite leaving older losing MGEF IDs on ENCH.
        if mode == "override" {
            let items = d.effect_items.get_mut(&ench_id).expect("ench effect items");
            for (i, item) in items.iter_mut().enumerate() {
                item.effect = FormId(0x0100_2100 + i as u32);
            }
        }
        let mut g = Game::new(&d, World::new(&f, &r, Default::default()), Default::default());
        g.player.oblivion = Some(hurt_diseased_player());
        g.world.add_item(PLAYER, armo_id, 1).expect("add armo");
        g.world.equip(PLAYER, armo_id).expect("equip armo");
        g.sync_actor_effects(PLAYER);

        let worn_effects: Vec<_> = g
            .effects
            .iter()
            .filter(|e| e.target == PLAYER && e.worn == Some(armo_id))
            .collect();
        if mode != "override" {
            assert!(worn_effects.is_empty(), "mode={mode}: deleted/absent MGEF must start no worn restore");
            let before = g.player.oblivion.as_ref().unwrap().clone();
            g.advance_effects(1.0);
            let after = g.player.oblivion.as_ref().unwrap().clone();
            assert_eq!((after.health, after.magicka, after.fatigue), (before.health, before.magicka, before.fatigue));
            continue;
        }
        assert_eq!(worn_effects.len(), 3, "all three worn ENCH effects must start");
        assert!(
            worn_effects.iter().all(|e| e.effect.0 >= 0x0200_2100 && e.effect.0 < 0x0200_2103),
            "worn ENCH must re-resolve to winning patch MGEF IDs, got {:?}",
            worn_effects.iter().map(|e| e.effect).collect::<Vec<_>>()
        );
        assert!(worn_effects.iter().all(|e| {
            e.change.is_some_and(|c| c.kind == fnv_game::aid::ChangeKind::PerSecond)
        }));

        let before = g.player.oblivion.as_ref().unwrap().clone();
        g.advance_effects(1.0);
        let t1 = g.player.oblivion.as_ref().unwrap().clone();
        assert!(t1.health > before.health && t1.magicka > before.magicka && t1.fatigue > before.fatigue);
        g.advance_effects(1.0);
        let t2 = g.player.oblivion.as_ref().unwrap().clone();
        assert!(t2.health > t1.health && t2.magicka > t1.magicka && t2.fatigue > t1.fatigue);

        // Unequip stops ticking.
        assert!(g.world.unequip(PLAYER, armo_id).expect("unequip armo"));
        g.sync_actor_effects(PLAYER);
        assert!(g.effects.iter().all(|e| e.worn != Some(armo_id)));
        g.advance_effects(1.0);
        let t3 = g.player.oblivion.as_ref().unwrap().clone();
        assert_eq!((t3.health, t3.magicka, t3.fatigue), (t2.health, t2.magicka, t2.fatigue));
    }
}

#[test]
fn fallout_armo_reads_eitm_and_ignores_enam() {
    let eit_ench = 0x0000_5101u32;
    let enam_ench = 0x0000_5102u32;
    let armo_eitm = 0x0000_5110u32;
    let armo_enam = 0x0000_5111u32;
    let mut enit = [0u8; 16];
    enit[0..4].copy_from_slice(&3u32.to_le_bytes()); // ENCHANTMENT_APPAREL
    let enchs = [
        rec(b"ENCH", eit_ench, &sub(b"ENIT", &enit), false),
        rec(b"ENCH", enam_ench, &sub(b"ENIT", &enit), false),
    ]
    .concat();
    let armos = [
        rec(b"ARMO", armo_eitm, &sub(b"EITM", &eit_ench.to_le_bytes()), false),
        rec(b"ARMO", armo_enam, &sub(b"ENAM", &enam_ench.to_le_bytes()), false),
    ]
    .concat();
    let (d, _f, _r) = build_env(
        false,
        &[(
            "FalloutSynth.esm",
            &[],
            vec![grup_top(b"ENCH", &enchs, false), grup_top(b"ARMO", &armos, false)],
        )],
    );
    assert_eq!(d.armor_enchantments.get(&FormId(armo_eitm)).copied(), Some(FormId(eit_ench)));
    assert_eq!(d.armor_enchantments.get(&FormId(armo_enam)).copied(), None);
}

#[test]
fn cured_disease_removed_from_spell_list_allows_re_add() {
    let (d, f, r) = fixture();
    let mut g = Game::new(&d, World::new(&f, &r, Default::default()), Default::default());
    g.player.oblivion = Some(hurt_diseased_player());
    let add = |g: &mut Game<'_>, actor: FormId| -> Value {
        let ctx = Ctx {
            unit: Arc::from("test|add_spell"),
            opcode: 0x101C, // AddSpell
            on: Some(actor),
            self_ref: Some(actor),
            action_ref: None,
            quest: None,
            inst: None,
            in_condition: false,
        };
        g.call_function(&ctx, &[ArgValue::Value(Value::Ref(DISEASE.0))])
    };
    for actor in [PLAYER, NPC] {
        assert_eq!(add(&mut g, actor), Value::Num(1.0), "first AddSpell adds disease");
        assert!(g.extra[&actor].spells.contains(&DISEASE));
        assert_eq!(add(&mut g, actor), Value::Num(0.0), "duplicate AddSpell reports already known");
        cast(&mut g, CURE, actor, Some(ACT));
        assert!(
            !g.extra.get(&actor).is_some_and(|x| x.spells.contains(&DISEASE)),
            "Cure Disease must remove disease from extra[target].spells"
        );
        assert_eq!(add(&mut g, actor), Value::Num(1.0), "AddSpell after Cure Disease re-adds disease");
        assert!(g.extra[&actor].spells.contains(&DISEASE));
    }
}
