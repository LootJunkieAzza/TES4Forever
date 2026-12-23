//! Explicit format-flag (`FormStore::is_tes4`) regressions for TES4 vs Fallout
//! encumbrance formulas, fractional vs floor comparisons, missing GMST errors, and
//! symmetric left-hand light/shield equip rules.

use super::*;
use crate::forms::{BaseData, BaseForm, FormStore, Item, ItemKind};
use fnv_esm::{LoadOrder, Plugin, Schema};
use std::path::Path;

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

fn grup(label: &[u8; 4], body: &[u8], tes4: bool) -> Vec<u8> {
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

fn header(tes4: bool) -> Vec<u8> {
    let mut hedr = Vec::new();
    hedr.extend_from_slice(&(if tes4 { 1.0f32 } else { 1.34f32 }).to_le_bytes());
    hedr.extend_from_slice(&1u32.to_le_bytes());
    hedr.extend_from_slice(&0x0000_0800u32.to_le_bytes());
    let body = sub(b"HEDR", &hedr);
    let mut out = Vec::new();
    out.extend_from_slice(b"TES4");
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    if !tes4 {
        out.extend_from_slice(&15u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out.extend_from_slice(&body);
    out
}

fn gmst_f32(id: u32, name: &str, value: f32, tes4: bool) -> Vec<u8> {
    let mut body = sub(b"EDID", format!("{name}\0").as_bytes());
    body.extend_from_slice(&sub(b"DATA", &value.to_le_bytes()));
    rec(b"GMST", id, &body, tes4)
}

fn build_store(tes4: bool, gmsts: &[(&str, f32)]) -> FormStore {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let schema = Schema::load_dir(root.join(if tes4 { "schemas/oblivion" } else { "schemas/fnv" })).expect("schema");
    let mut raw = header(tes4);
    if !gmsts.is_empty() {
        let recs: Vec<u8> = gmsts
            .iter()
            .enumerate()
            .flat_map(|(i, &(name, val))| gmst_f32(0x100 + i as u32, name, val, tes4))
            .collect();
        raw.extend_from_slice(&grup(b"GMST", &recs, tes4));
    }
    let name = if tes4 { "SynthTes4.esm" } else { "SynthFnv.esm" };
    let plugins = [Plugin::parse(&raw, name.into()).expect("plugin")];
    let lo = LoadOrder::new(&plugins).expect("load order");
    FormStore::build(&lo, &schema)
}

fn add_item(forms: &mut FormStore, id: FormId, sig: [u8; 4], mut item: Item) {
    if item.kind == ItemKind::Armor && item.slots.is_none() {
        item.slots = Some(1 << 2);
    }
    forms.sigs.insert(id, sig);
    forms.bases.insert(
        id,
        BaseForm {
            id,
            sig,
            edid: None,
            name: None,
            script: None,
            prompt: None,
            voice_filter: false,
            data: BaseData::Item(item),
        },
    );
}

fn add_actor(forms: &mut FormStore, id: FormId, strength: u8) {
    forms.sigs.insert(id, *b"NPC_");
    forms.bases.insert(
        id,
        BaseForm {
            id,
            sig: *b"NPC_",
            edid: None,
            name: None,
            script: None,
            prompt: None,
            voice_filter: false,
            data: BaseData::Actor(crate::forms::ActorBase {
                entries: Vec::new(),
                attributes: Some([strength, 5, 5, 5, 5, 5, 5]),
            }),
        },
    );
}

#[test]
fn form_store_tracks_immutable_format_flag() {
    assert!(!FormStore::default().is_tes4());
    assert!(!build_store(false, &[]).is_tes4());
    assert!(build_store(true, &[]).is_tes4());
}

#[test]
fn encumbrance_selects_formula_and_fractional_rule_by_format_never_gmst_absence() {
    const ACTOR_BASE: FormId = FormId(0x2000);
    const WEIGHT_ITEM: FormId = FormId(0x2001);

    // 1. TES4 with BOTH Fallout and TES4 carry GMSTs present: uses TES4 mult * Strength
    //    (7.0 * 10 = 70.0) and fractional comparison (70.5 > 70.0 -> over).
    let mut tes4_forms = build_store(
        true,
        &[
            ("fAVDCarryWeightsBase", 150.0),
            ("fAVDCarryWeightMult", 10.0),
            ("fActorStrengthEncumbranceMult", 7.0),
        ],
    );
    add_actor(&mut tes4_forms, ACTOR_BASE, 10);
    add_item(&mut tes4_forms, WEIGHT_ITEM, *b"MISC", Item::minimal(ItemKind::Misc, Some(1), Some(0.5)));
    let placed = RefTable::default();
    let mut w = World::new(&tes4_forms, &placed, SimConfig::default());
    let actor = w.place(ACTOR_BASE, None, [0.0; 3], [0.0; 3], 1).unwrap();
    w.add_item(actor, WEIGHT_ITEM, 140).unwrap(); // 70.0
    let e_exact = w.encumbrance(actor).unwrap();
    assert_eq!(e_exact.capacity, 70.0);
    assert!(!e_exact.over, "exact TES4 capacity is not over-encumbered");
    w.add_item(actor, WEIGHT_ITEM, 1).unwrap(); // 70.5
    let e_frac = w.encumbrance(actor).unwrap();
    assert!(e_frac.over, "fractional load above TES4 capacity is over-encumbered");

    // 2. TES4 with missing carry GMST falls back to 5.0 * Strength (5.0 * 10 = 50.0),
    //    even if Fallout carry GMSTs are absent.
    let mut tes4_missing = build_store(true, &[]);
    add_actor(&mut tes4_missing, ACTOR_BASE, 10);
    let mut w = World::new(&tes4_missing, &placed, SimConfig::default());
    let actor = w.place(ACTOR_BASE, None, [0.0; 3], [0.0; 3], 1).unwrap();
    assert_eq!(w.formula_capacity(actor).unwrap(), 50.0);

    // 3. Fallout with BOTH Fallout and TES4 carry GMSTs present: uses Fallout formula
    //    (150 + 10 * 5 = 200.0) and floor comparison (200.5 -> floor 200 <= 200 -> NOT over,
    //    201.0 -> floor 201 > 200 -> over).
    let mut fnv_forms = build_store(
        false,
        &[
            ("fAVDCarryWeightsBase", 150.0),
            ("fAVDCarryWeightMult", 10.0),
            ("fActorStrengthEncumbranceMult", 5.0),
        ],
    );
    add_actor(&mut fnv_forms, ACTOR_BASE, 5);
    add_item(&mut fnv_forms, WEIGHT_ITEM, *b"MISC", Item::minimal(ItemKind::Misc, Some(1), Some(0.5)));
    let mut w = World::new(&fnv_forms, &placed, SimConfig::default());
    let actor = w.place(ACTOR_BASE, None, [0.0; 3], [0.0; 3], 1).unwrap();
    w.add_item(actor, WEIGHT_ITEM, 401).unwrap(); // 200.5
    let e_half = w.encumbrance(actor).unwrap();
    assert_eq!(e_half.capacity, 200.0);
    assert!(!e_half.over, "Fallout floor rule keeps 200.5 under 200.0 capacity");
    w.add_item(actor, WEIGHT_ITEM, 1).unwrap(); // 201.0
    assert!(w.encumbrance(actor).unwrap().over);

    // 4. Fallout with missing Fallout carry GMSTs MUST preserve MissingSetting error even
    //    when TES4 fActorStrengthEncumbranceMult is present!
    let mut fnv_missing = build_store(false, &[("fActorStrengthEncumbranceMult", 5.0)]);
    add_actor(&mut fnv_missing, ACTOR_BASE, 5);
    let mut w = World::new(&fnv_missing, &placed, SimConfig::default());
    let actor = w.place(ACTOR_BASE, None, [0.0; 3], [0.0; 3], 1).unwrap();
    assert!(
        matches!(w.formula_capacity(actor), Err(SimError::MissingSetting(ref s)) if s == "fAVDCarryWeightsBase"),
        "Fallout must not silently adopt TES4 carry formula when Fallout GMST is absent"
    );
}

#[test]
fn light_equip_and_symmetric_shield_swaps_are_gated_by_format() {
    const ACTOR_BASE: FormId = FormId(0x3000);
    const LIGHT_A: FormId = FormId(0x3001);
    const LIGHT_B: FormId = FormId(0x3002);
    const SHIELD: FormId = FormId(0x3003);
    const CUIRASS: FormId = FormId(0x3004);
    const TES4_SHIELD_SLOT: u32 = 1 << 13;

    let mut shield_item = Item::minimal(ItemKind::Armor, Some(10), Some(5.0));
    shield_item.slots = Some(TES4_SHIELD_SLOT);
    let mut cuirass_item = Item::minimal(ItemKind::Armor, Some(20), Some(10.0));
    cuirass_item.slots = Some(1 << 2);

    // TES4: lights are equippable and clash symmetrically with other lights and shields,
    // while coexisting with non-shield armor.
    let mut tes4_forms = build_store(true, &[]);
    add_actor(&mut tes4_forms, ACTOR_BASE, 10);
    add_item(&mut tes4_forms, LIGHT_A, *b"LIGH", Item::minimal(ItemKind::Light, Some(1), Some(0.0)));
    add_item(&mut tes4_forms, LIGHT_B, *b"LIGH", Item::minimal(ItemKind::Light, Some(1), Some(0.0)));
    add_item(&mut tes4_forms, SHIELD, *b"ARMO", shield_item.clone());
    add_item(&mut tes4_forms, CUIRASS, *b"ARMO", cuirass_item.clone());

    let placed = RefTable::default();
    let mut w = World::new(&tes4_forms, &placed, SimConfig::default());
    let actor = w.place(ACTOR_BASE, None, [0.0; 3], [0.0; 3], 1).unwrap();
    for item in [LIGHT_A, LIGHT_B, SHIELD, CUIRASS] {
        w.add_item(actor, item, 1).unwrap();
    }

    w.equip(actor, CUIRASS).unwrap();
    w.equip(actor, SHIELD).unwrap();
    assert!(w.inventory(actor).unwrap().is_equipped(SHIELD));
    assert!(w.inventory(actor).unwrap().is_equipped(CUIRASS));

    // Equipping light A unequips shield, keeps cuirass.
    w.equip(actor, LIGHT_A).unwrap();
    assert!(w.inventory(actor).unwrap().is_equipped(LIGHT_A));
    assert!(!w.inventory(actor).unwrap().is_equipped(SHIELD));
    assert!(w.inventory(actor).unwrap().is_equipped(CUIRASS));

    // Equipping light B replaces light A.
    w.equip(actor, LIGHT_B).unwrap();
    assert!(w.inventory(actor).unwrap().is_equipped(LIGHT_B));
    assert!(!w.inventory(actor).unwrap().is_equipped(LIGHT_A));

    // Symmetric swap: equipping shield unequips light B, keeps cuirass.
    w.equip(actor, SHIELD).unwrap();
    assert!(w.inventory(actor).unwrap().is_equipped(SHIELD));
    assert!(!w.inventory(actor).unwrap().is_equipped(LIGHT_B));
    assert!(w.inventory(actor).unwrap().is_equipped(CUIRASS));

    // Fallout: lights remain non-equippable (existing armor/weapon rules untouched).
    let mut fnv_forms = build_store(false, &[]);
    add_actor(&mut fnv_forms, ACTOR_BASE, 5);
    add_item(&mut fnv_forms, LIGHT_A, *b"LIGH", Item::minimal(ItemKind::Light, Some(1), Some(0.0)));
    add_item(&mut fnv_forms, SHIELD, *b"ARMO", shield_item);
    let mut w = World::new(&fnv_forms, &placed, SimConfig::default());
    let actor = w.place(ACTOR_BASE, None, [0.0; 3], [0.0; 3], 1).unwrap();
    w.add_item(actor, LIGHT_A, 1).unwrap();
    w.add_item(actor, SHIELD, 1).unwrap();
    assert_eq!(w.equip(actor, LIGHT_A), Err(SimError::NotEquippable(LIGHT_A)));
    w.equip(actor, SHIELD).unwrap();
    assert!(w.inventory(actor).unwrap().is_equipped(SHIELD));
}
