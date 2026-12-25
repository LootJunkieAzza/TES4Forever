//! TES4 `NPC_.DATA` personality -> `ActorDef::disposition_base` and `RACE.XNAM` ->
//! `GameData::race_reactions` data-decoding regression controls.
//!
//! Synthetic records with original test values only.

use super::GameData;
use fnv_esm::{LoadOrder, Plugin, Schema};
use fnv_script::FunctionTable;
use fnv_sim::{FormId, FormStore, RefTable};
use std::path::Path;

const ACBS_AUTOCALC: u32 = 1 << 4;

fn sub(sig: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + data.len());
    out.extend_from_slice(sig);
    out.extend_from_slice(&(data.len() as u16).to_le_bytes());
    out.extend_from_slice(data);
    out
}

fn rec(sig: &[u8; 4], id: u32, body: &[u8], tes4: bool) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(sig);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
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
    let mut out = Vec::new();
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

fn header(tes4: bool, masters: &[&str]) -> Vec<u8> {
    let mut body = Vec::new();
    let mut hedr = Vec::new();
    hedr.extend_from_slice(&(if tes4 { 1.0f32 } else { 1.34f32 }).to_le_bytes());
    hedr.extend_from_slice(&1u32.to_le_bytes());
    hedr.extend_from_slice(&0x0000_0800u32.to_le_bytes());
    body.extend_from_slice(&sub(b"HEDR", &hedr));
    for m in masters {
        let mut s = m.as_bytes().to_vec();
        s.push(0);
        body.extend_from_slice(&sub(b"MAST", &s));
        body.extend_from_slice(&sub(b"DATA", &0u64.to_le_bytes()));
    }
    let flags = u32::from(masters.is_empty());
    let mut out = Vec::new();
    out.extend_from_slice(b"TES4");
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    if !tes4 {
        out.extend_from_slice(&15u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out.extend_from_slice(&body);
    out
}

/// TES4 `NPC_` with `ACBS` flags and an optional 33-byte `DATA` (21 skills, u16 health,
/// 2 unused, 8 attributes; personality is attribute index 6).
fn tes4_npc(id: u32, edid: &str, acbs_flags: u32, personality: Option<u8>) -> Vec<u8> {
    let mut body = sub(b"EDID", format!("{edid}\0").as_bytes());
    let mut acbs = acbs_flags.to_le_bytes().to_vec();
    acbs.extend_from_slice(&[0u8; 12]);
    body.extend_from_slice(&sub(b"ACBS", &acbs));
    if let Some(p) = personality {
        let mut data = vec![10u8; 21];
        data.extend_from_slice(&40u16.to_le_bytes());
        data.extend_from_slice(&[0, 0]);
        data.extend_from_slice(&[40, 41, 42, 43, 44, 45, p, 47]);
        body.extend_from_slice(&sub(b"DATA", &data));
    }
    rec(b"NPC_", id, &body, true)
}

fn plugin(name: &str, tes4: bool, masters: &[&str], npcs: &[Vec<u8>]) -> Plugin {
    let mut raw = header(tes4, masters);
    raw.extend_from_slice(&grup_top(b"NPC_", &npcs.concat(), tes4));
    Plugin::parse(&raw, name.into()).expect("synthetic plugin parses")
}

fn build(tes4: bool, plugins: Vec<Plugin>) -> (GameData, FormStore, RefTable) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let schema = Schema::load_dir(root.join(if tes4 { "schemas/oblivion" } else { "schemas/fnv" })).expect("schema");
    let table = FunctionTable::builtin().expect("fn table");
    let fns: serde_json::Value = serde_json::from_str(fnv_script::table::FUNCTIONS_JSON).expect("fns");
    let lo = LoadOrder::new(&plugins).expect("load order");
    let forms = FormStore::build(&lo, &schema);
    let refs = RefTable::build(&lo, &schema);
    let data = GameData::build(&lo, &schema, table, &fns, &refs);
    (data, forms, refs)
}

fn disposition(data: &GameData, id: u32) -> i64 {
    data.actors.get(&FormId(id)).expect("actor decoded").disposition_base
}

const NPC_LOW_AUTO: u32 = 0x0000_7101;
const NPC_LOW_SET: u32 = 0x0000_7102;
const NPC_HIGH: u32 = 0x0000_7103;
const NPC_ZERO: u32 = 0x0000_7104;
const NPC_NO_DATA: u32 = 0x0000_7105;
const NPC_REMAPPED: u32 = 0x0000_9F01;

#[test]
fn tes4_authored_personality_is_kept_and_missing_falls_back_to_neutral() {
    let base = plugin(
        "Oblivion.esm",
        true,
        &[],
        &[
            tes4_npc(NPC_LOW_AUTO, "SynthLowAuto", ACBS_AUTOCALC, Some(22)),
            tes4_npc(NPC_LOW_SET, "SynthLowSet", 0, Some(22)),
            tes4_npc(NPC_HIGH, "SynthHigh", ACBS_AUTOCALC, Some(81)),
            tes4_npc(NPC_ZERO, "SynthZero", ACBS_AUTOCALC, Some(0)),
            tes4_npc(NPC_NO_DATA, "SynthNoData", 0, None),
            tes4_npc(NPC_REMAPPED, "SynthRemapped", ACBS_AUTOCALC, Some(22)),
        ],
    );
    let (data, _, _) = build(true, vec![base]);
    assert!(data.actors[&FormId(NPC_LOW_AUTO)].autocalc, "fixture sets the auto-calc flag");
    // Low authored personality is preserved regardless of the auto-calc flag.
    assert_eq!(disposition(&data, NPC_LOW_AUTO), 22);
    assert_eq!(disposition(&data, NPC_LOW_SET), 22);
    assert_eq!(disposition(&data, NPC_HIGH), 81);
    // Relationship, not identity: an unrelated FormID with the same data decodes the same.
    assert_eq!(disposition(&data, NPC_REMAPPED), 22);
    // Zero / absent personality never invents a value from the record: neutral default.
    assert_eq!(disposition(&data, NPC_ZERO), 50);
    assert_eq!(disposition(&data, NPC_NO_DATA), 50);
}

#[test]
fn tes4_get_disposition_keeps_low_autocalc_personality() {
    use fnv_script::vm::{ArgValue, Value};
    let base = plugin("Oblivion.esm", true, &[], &[
        tes4_npc(NPC_LOW_AUTO, "Source", ACBS_AUTOCALC, Some(22)),
        tes4_npc(NPC_LOW_SET, "Peer", 0, Some(22)),
    ]);
    let (data, forms, refs) = build(true, vec![base]);
    let mut world = fnv_sim::World::new(&forms, &refs, Default::default());
    let actor = world.place(FormId(NPC_LOW_AUTO), None, [0.0; 3], [0.0; 3], 1).unwrap();
    let peer = world.place(FormId(NPC_LOW_SET), None, [1.0; 3], [0.0; 3], 1).unwrap();
    let mut game = crate::Game::new(&data, world, Default::default());
    let ctx = crate::functions::Ctx {
        unit: "disposition".into(), opcode: 0x104C, on: Some(actor), self_ref: None,
        action_ref: None, quest: None, inst: None, in_condition: false,
    };
    // Matching personalities neutralize the target modifier.
    let actual = game.call_function(&ctx, &[ArgValue::Value(Value::Ref(peer.0))]);
    assert_eq!(actual, Value::Num(disposition(&data, NPC_LOW_AUTO) as f64));
}

#[test]
fn tes4_winning_override_replaces_base_personality() {
    let base = plugin("Oblivion.esm", true, &[], &[tes4_npc(NPC_LOW_AUTO, "SynthLowAuto", ACBS_AUTOCALC, Some(22))]);
    let over = plugin(
        "SynthOverride.esp",
        true,
        &["Oblivion.esm"],
        &[tes4_npc(NPC_LOW_AUTO, "SynthLowAuto", ACBS_AUTOCALC, Some(64))],
    );
    let (data, _, _) = build(true, vec![base, over]);
    assert_eq!(disposition(&data, NPC_LOW_AUTO), 64, "winning override decides");

    // An override that drops DATA falls back to the neutral default, not the master's value.
    let base = plugin("Oblivion.esm", true, &[], &[tes4_npc(NPC_LOW_AUTO, "SynthLowAuto", ACBS_AUTOCALC, Some(22))]);
    let over = plugin("SynthOverride.esp", true, &["Oblivion.esm"], &[tes4_npc(NPC_LOW_AUTO, "SynthLowAuto", 0, None)]);
    let (data, _, _) = build(true, vec![base, over]);
    assert_eq!(disposition(&data, NPC_LOW_AUTO), 50);
}

#[test]
fn fnv_actors_do_not_take_the_tes4_personality_path() {
    // FNV NPC_ with no DATA/ACBS: the TES4-only fallback must not apply.
    let mut raw = header(false, &[]);
    raw.extend_from_slice(&grup_top(b"NPC_", &rec(b"NPC_", NPC_LOW_SET, &sub(b"EDID", b"SynthFnv\0"), false), false));
    let p = Plugin::parse(&raw, "FalloutNV.esm".into()).expect("fnv plugin parses");
    let (data, _, _) = build(false, vec![p]);
    assert_eq!(disposition(&data, NPC_LOW_SET), 0, "FNV keeps its own disposition_base source");
}

mod race_reactions {
    use super::*;

    const SOURCE: u32 = 0x6431;
    const TARGET: u32 = 0x6432;
    const OTHER: u32 = 0x6433;

    fn race(id: u32, name: &[u8], relation: Option<(u32, i32)>, tes4: bool) -> Vec<u8> {
        let mut body = sub(b"FULL", name);
        if let Some((target, modifier)) = relation {
            let mut pair = target.to_le_bytes().to_vec();
            pair.extend(modifier.to_le_bytes());
            body.extend(sub(b"XNAM", &pair));
        }
        rec(b"RACE", id, &body, tes4)
    }

    fn fixture(
        tes4: bool,
        shifted: bool,
        patch: Option<Vec<u8>>,
        source: Option<u32>,
    ) -> (GameData, FormStore, RefTable) {
        let mut plugins = Vec::new();
        if shifted {
            plugins.push(Plugin::parse(&header(tes4, &[]), "Preceding.esm".into()).unwrap());
        }
        let mut bytes = header(tes4, &[]);
        let races = [
            race(SOURCE, b"Nuage\0", Some((TARGET, -10)), tes4),
            race(TARGET, b"Pluie\0", Some((SOURCE, 10)), tes4),
            race(OTHER, b"Vent\0", None, tes4),
        ];
        bytes.extend(grup_top(b"RACE", &races.concat(), tes4));
        if tes4 {
            let npc = tes4_npc(NPC_LOW_AUTO, "Orateur", ACBS_AUTOCALC, Some(50));
            let mut body = npc[20..].to_vec();
            if let Some(race) = source {
                body.extend(sub(b"RNAM", &race.to_le_bytes()));
            }
            bytes.extend(grup_top(
                b"NPC_",
                &rec(b"NPC_", NPC_LOW_AUTO, &body, true),
                true,
            ));
        }
        plugins.push(Plugin::parse(&bytes, "Clouds.esm".into()).unwrap());
        if let Some(record) = patch {
            let mut bytes = header(tes4, &["Clouds.esm"]);
            bytes.extend(grup_top(b"RACE", &record, tes4));
            plugins.push(Plugin::parse(&bytes, "Weather.esp".into()).unwrap());
        }
        build(tes4, plugins)
    }

    #[test]
    fn directional_pairs_and_remapped_overrides_populate_race_reactions() {
        for shifted in [false, true] {
            let global = |id: u32| FormId(id | (u32::from(shifted) << 24));
            let (data, _, _) = fixture(true, shifted, None, Some(SOURCE));
            assert_eq!(data.race_reactions.get(&(global(SOURCE), global(TARGET))), Some(&-10));
            assert_eq!(data.race_reactions.get(&(global(TARGET), global(SOURCE))), Some(&10));
            assert_eq!(data.race_reactions.get(&(global(SOURCE), global(OTHER))), None);
            assert_eq!(data.race_reactions.get(&(global(OTHER), global(TARGET))), None);

            let patch = race(SOURCE, b"Wolke\0", Some((TARGET, 15)), true);
            let (patched, _, _) = fixture(true, shifted, Some(patch), Some(SOURCE));
            assert_eq!(patched.race_reactions.get(&(global(SOURCE), global(TARGET))), Some(&15));
            assert_eq!(patched.race_reactions.get(&(global(TARGET), global(SOURCE))), Some(&10));
        }
    }

    #[test]
    fn signed_reaction_values_are_decoded_without_truncation() {
        for modifier in [300, -300, i32::MIN, i32::MAX] {
            let patch = race(SOURCE, b"Range\0", Some((TARGET, modifier)), true);
            let (data, _, _) = fixture(true, false, Some(patch), Some(SOURCE));
            assert_eq!(data.race_reactions.get(&(FormId(SOURCE), FormId(TARGET))), Some(&modifier));
        }
    }

    #[test]
    fn cleared_deleted_and_absent_race_relations_are_excluded() {
        // Override removing XNAM clears the relation from the decoded map.
        let (cleared, _, _) = fixture(true, false, Some(race(SOURCE, b"Clear\0", None, true)), Some(SOURCE));
        assert_eq!(cleared.race_reactions.get(&(FormId(SOURCE), FormId(TARGET))), None);
        assert_eq!(cleared.race_reactions.get(&(FormId(TARGET), FormId(SOURCE))), Some(&10));

        // Deleted source RACE drops its outgoing relations.
        let mut deleted_src = race(SOURCE, b"GoneSrc\0", Some((TARGET, 15)), true);
        deleted_src[8..12].copy_from_slice(&fnv_esm::raw::record_flags::DELETED.to_le_bytes());
        let (del_src, _, _) = fixture(true, false, Some(deleted_src), Some(SOURCE));
        assert_eq!(del_src.race_reactions.get(&(FormId(SOURCE), FormId(TARGET))), None);
        assert_eq!(del_src.race_reactions.get(&(FormId(TARGET), FormId(SOURCE))), None);

        // Deleted target RACE drops incoming relations pointing to it.
        let mut deleted_dst = race(TARGET, b"GoneDst\0", Some((SOURCE, 15)), true);
        deleted_dst[8..12].copy_from_slice(&fnv_esm::raw::record_flags::DELETED.to_le_bytes());
        let (del_dst, _, _) = fixture(true, false, Some(deleted_dst), Some(SOURCE));
        assert_eq!(del_dst.race_reactions.get(&(FormId(SOURCE), FormId(TARGET))), None);
        assert_eq!(del_dst.race_reactions.get(&(FormId(TARGET), FormId(SOURCE))), None);

        // XNAM targeting an absent FormID (no RACE record) is filtered out.
        let missing = 0x6543;
        let (absent, _, _) = fixture(true, false, Some(race(SOURCE, b"Absent\0", Some((missing, 12)), true)), Some(SOURCE));
        assert_eq!(absent.race_reactions.get(&(FormId(SOURCE), FormId(missing))), None);
    }

    #[test]
    fn fallout_race_records_do_not_populate_tes4_reactions() {
        let (data, _, _) = fixture(false, false, None, None);
        assert!(!data.is_oblivion());
        assert_eq!(data.sig(FormId(SOURCE)), Some(*b"RACE"));
        assert!(data.race_reactions.is_empty());
    }

    #[test]
    #[ignore = "requires the original TES4 installation"]
    fn original_master_reactions_match_the_signed_record_pairs() {
        let root = std::env::var_os("NVF_OBLIVION_DATA").expect("original installation");
        let plugin = Plugin::open(Path::new(&root).join("Data").join("Oblivion.esm")).unwrap();
        let mut expected = std::collections::HashMap::new();
        {
            let lo = LoadOrder::new(std::slice::from_ref(&plugin)).unwrap();
            for (&source, defs) in &lo.index {
                let def = defs.last().unwrap();
                let rec = lo.records[0][def.ordinal as usize];
                if &rec.header.sig != b"RACE" {
                    continue;
                }
                for field in rec
                    .subrecords()
                    .unwrap()
                    .iter()
                    .filter(|s| &s.sig == b"XNAM")
                {
                    assert_eq!(field.data.len(), 8);
                    let target = u32::from_le_bytes(field.data[..4].try_into().unwrap());
                    let modifier = i32::from_le_bytes(field.data[4..].try_into().unwrap());
                    assert!(expected
                        .insert((FormId(source), FormId(target)), modifier)
                        .is_none());
                }
            }
        }
        assert!(expected.values().any(|&m| m < 0));
        assert!(expected.values().any(|&m| m > 0));
        let (data, _, _) = build(true, vec![plugin]);
        for &(_, target) in expected.keys() {
            assert_eq!(data.sig(target), Some(*b"RACE"));
        }
        assert_eq!(data.race_reactions, expected);
    }
}
