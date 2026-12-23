//! Synthetic winning settings and record-driven consumers.
use fnv_esm::raw::Subrecord;
use fnv_esm::{LoadOrder, Plugin};
use fnv_oblivion::economy_social::*;
use fnv_oblivion::gmst::OblivionGmstTable;
use fnv_oblivion::gmst::{GmstLookup, GmstValue, OblivionActorValue};
use fnv_oblivion::living_world::{
    compute_oblivion_walk_run_speeds, level_up_lore_quote, resolve_level_up_message, OblivionMovementInputs,
    SleepLevelUpSession,
};
use fnv_oblivion::rpg::{OblivionAttribute, OblivionAv, OblivionCharacterState, OblivionSkill};
use fnv_sim::FormId;
fn sub(sig: &[u8; 4], data: &[u8]) -> Subrecord {
    Subrecord {
        sig: *sig,
        data: data.to_vec(),
        extended: false,
    }
}

fn rec20(sig: &[u8; 4], form_id: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(20 + payload.len());
    out.extend_from_slice(sig);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&form_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(payload);
    out
}

fn grp20(label: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(20 + body.len());
    out.extend_from_slice(b"GRUP");
    out.extend_from_slice(&((20 + body.len()) as u32).to_le_bytes());
    out.extend_from_slice(label);
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(body);
    out
}

fn synthetic_tes4_plugin(name: &str, masters: &[&str], groups: &[(&[u8; 4], Vec<u8>)]) -> Plugin {
    let mut hedr = Vec::new();
    hedr.extend_from_slice(&1.0f32.to_le_bytes());
    hedr.extend_from_slice(&(groups.len() as i32).to_le_bytes());
    hedr.extend_from_slice(&0x800u32.to_le_bytes());
    let mut hdr_subs = vec![sub(b"HEDR", &hedr)];
    for m in masters {
        let mut z = m.as_bytes().to_vec();
        z.push(0);
        hdr_subs.push(sub(b"MAST", &z));
        hdr_subs.push(sub(b"DATA", &0u64.to_le_bytes()));
    }
    let mut file = rec20(b"TES4", 0, &fnv_esm::raw::write_subrecords(&hdr_subs));
    for (label, body) in groups {
        file.extend_from_slice(&grp20(label, body));
    }
    Plugin::parse(&file, name.into()).expect("parse synthetic TES4 plugin")
}

fn gmst_float_rec(fid: u32, edid: &str, val: f32) -> Vec<u8> {
    let mut ez = edid.as_bytes().to_vec();
    ez.push(0);
    rec20(
        b"GMST",
        fid,
        &fnv_esm::raw::write_subrecords(&[sub(b"EDID", &ez), sub(b"DATA", &val.to_le_bytes())]),
    )
}
#[test]
fn winning_settings_follow_plugin_order_and_deletion() {
    for (base, patch) in [(8201, 8100), (8100, 8201)] {
        let mut gone = gmst_float_rec(8599, "fRemoved", 9.);
        gone[8] |= fnv_esm::raw::record_flags::DELETED as u8;
        let plugins = [
            synthetic_tes4_plugin(
                "Alpha.esm",
                &[],
                &[(
                    b"GMST",
                    [gmst_float_rec(base, "fRatio", 2.), gmst_float_rec(8599, "fRemoved", 3.)].concat(),
                )],
            ),
            synthetic_tes4_plugin(
                "Beta.esp",
                &["Alpha.esm"],
                &[(b"GMST", [gmst_float_rec(patch, "fRATIO", 7.), gone].concat())],
            ),
        ];
        let lo = LoadOrder::new(&plugins).unwrap();
        let table = OblivionGmstTable::load_from_load_order(&lo).unwrap();
        assert_eq!(table.get_float("fratio"), Some(7.));
        assert_eq!(table.get_float("fRemoved"), None);
        assert_eq!(table.override_count(), 1);
    }
}

fn spit(spell_type: u32, flags: u32) -> Vec<u8> {
    let mut d = Vec::with_capacity(16);
    d.extend_from_slice(&spell_type.to_le_bytes());
    d.extend_from_slice(&0u32.to_le_bytes());
    d.extend_from_slice(&0u32.to_le_bytes());
    d.extend_from_slice(&flags.to_le_bytes());
    d
}

fn enit(ench_type: u32) -> Vec<u8> {
    let mut d = Vec::with_capacity(16);
    d.extend_from_slice(&ench_type.to_le_bytes());
    d.extend_from_slice(&100u32.to_le_bytes());
    d.extend_from_slice(&10u32.to_le_bytes());
    d.extend_from_slice(&0u32.to_le_bytes());
    d
}

fn efit(sig: &[u8; 4], magnitude: u32, duration: u32, av: i32) -> Vec<u8> {
    let mut d = Vec::with_capacity(24);
    d.extend_from_slice(sig);
    d.extend_from_slice(&magnitude.to_le_bytes());
    d.extend_from_slice(&0u32.to_le_bytes());
    d.extend_from_slice(&duration.to_le_bytes());
    d.extend_from_slice(&0u32.to_le_bytes());
    d.extend_from_slice(&av.to_le_bytes());
    d
}

fn gmst_int_rec(fid: u32, edid: &str, val: i32) -> Vec<u8> {
    let mut ez = edid.as_bytes().to_vec();
    ez.push(0);
    rec20(
        b"GMST",
        fid,
        &fnv_esm::raw::write_subrecords(&[sub(b"EDID", &ez), sub(b"DATA", &val.to_le_bytes())]),
    )
}

fn gmst_str_rec(fid: u32, edid: &str, val: &str) -> Vec<u8> {
    let mut ez = edid.as_bytes().to_vec();
    ez.push(0);
    let mut vz = val.as_bytes().to_vec();
    vz.push(0);
    rec20(
        b"GMST",
        fid,
        &fnv_esm::raw::write_subrecords(&[sub(b"EDID", &ez), sub(b"DATA", &vz)]),
    )
}

#[test]
fn level_up_notification_is_parameterized_and_prefers_loaded_gmst_text() {
    let mut seen = std::collections::BTreeSet::new();
    for lvl in 1..=25 {
        let text = level_up_lore_quote(lvl);
        assert_eq!(text, format!("Level {lvl} reached."));
        assert!(seen.insert(text));
    }

    let mut gmsts = Vec::new();
    gmsts.extend_from_slice(&gmst_str_rec(0x0000_1001, "sLevelUp4", "Custom level 4 record text."));
    gmsts.extend_from_slice(&gmst_str_rec(
        0x0000_1002,
        "sLevelDefault",
        "Custom default level text.",
    ));
    let plugin = synthetic_tes4_plugin("LvlMsg.esm", &[], &[(b"GMST", gmsts)]);
    let lo = LoadOrder::new(std::slice::from_ref(&plugin)).expect("lo");
    let table = OblivionGmstTable::load_from_load_order(&lo).expect("gmst");

    assert_eq!(resolve_level_up_message(4, Some(&table)), "Custom level 4 record text.");
    assert_eq!(resolve_level_up_message(9, Some(&table)), "Custom default level text.");
    assert_eq!(resolve_level_up_message(9, None), "Level 9 reached.");

    let mut st = OblivionCharacterState {
        major_skill_ups_since_level: 10,
        ..Default::default()
    };
    let session =
        SleepLevelUpSession::begin_sleep_with_gmst(&mut st, true, false, 1, Some(&table)).expect("sleep session");
    assert_eq!(session.quote, "Custom default level text.");
}

#[test]
fn settings_preserve_origin_and_drive_consumers() {
    for (base_fid, patch_fid) in [(0x0000_9999u32, 0x0000_0100u32), (0x0000_0100u32, 0x0000_9999u32)] {
        let p0 = synthetic_tes4_plugin(
            "Base.esm",
            &[],
            &[(b"GMST", gmst_float_rec(base_fid, "fDamageWeaponMult", 0.37))],
        );
        let p1 = synthetic_tes4_plugin(
            "Patch.esp",
            &["Base.esm"],
            &[(b"GMST", gmst_float_rec(patch_fid, "fDamageWeaponMult", 3.25))],
        );
        let plugins = [p0, p1];
        let lo = LoadOrder::new(&plugins).expect("lo");
        let table = OblivionGmstTable::load_from_load_order(&lo).expect("gmst");
        assert_eq!(
            table.lookup("fDamageWeaponMult"),
            GmstLookup::Loaded(GmstValue::Float(3.25))
        );
        assert_eq!(table.get_loaded_float("fDamageWeaponMult"), Some(3.25));

        assert_eq!(table.lookup("fMaxArmorRating"), GmstLookup::Missing);
        assert_eq!(table.get_loaded("fSneakMaxDistance"), None);
        assert_eq!(table.lookup("fSneakMaxDistance"), GmstLookup::Missing);

        assert_eq!(table.lookup("fNonExistentCustomSetting"), GmstLookup::Missing);

        let strict = OblivionGmstTable::load_loaded_only_from_load_order(&lo).expect("strict");
        assert_eq!(strict.get_float("fDamageWeaponMult"), Some(3.25));
        assert_eq!(strict.lookup("fMaxArmorRating"), GmstLookup::Missing);
        assert_eq!(strict.get("fMaxArmorRating"), None);
    }

    let mut gmsts = Vec::new();
    gmsts.extend_from_slice(&gmst_int_rec(0x0000_2001, "iLowResponsiblityLevel", 60));
    gmsts.extend_from_slice(&gmst_float_rec(0x0000_2002, "fLockPickAutoBase", 100.0));
    gmsts.extend_from_slice(&gmst_float_rec(0x0000_2003, "fMagicSunDamageBaseDamage", 2.5));
    gmsts.extend_from_slice(&gmst_float_rec(0x0000_2004, "fSneakMaxDistance", 2222.0));
    let plugin = synthetic_tes4_plugin("Consumers.esm", &[], &[(b"GMST", gmsts)]);
    let lo = LoadOrder::new(std::slice::from_ref(&plugin)).expect("lo");
    let table = OblivionGmstTable::load_from_load_order(&lo).expect("gmst");

    assert!(merchant_can_buy_item(
        MerchantItemCategory::Weapons,
        true,
        55,
        &[MerchantItemCategory::Weapons],
        25,
        &table
    )
    .is_ok());
    assert_eq!(
        merchant_can_buy_item(
            MerchantItemCategory::Weapons,
            true,
            60,
            &[MerchantItemCategory::Weapons],
            25,
            &table
        ),
        Err(MerchantRefusalReason::StolenItemLawfulMerchant)
    );

    assert_eq!(
        auto_attempt_probability(OblivionLockTier::VeryHard, 10, 50.0, false, &table),
        1.0
    );

    let sun = vampirism_sun_damage_per_sec(4.0, 13.0, true, false, false, false, &table);
    assert!((sun - 20.0).abs() < 1e-4);

    assert!((table.stealth_gmsts().max_distance - 2222.0).abs() < 1e-4);
}

#[test]
fn economy_social_decodes_diseases_vampirism_and_lockpick_bonus_from_records() {
    let mut spels = Vec::new();
    spels.extend_from_slice(&rec20(
        b"SPEL",
        0x0000_3101,
        &fnv_esm::raw::write_subrecords(&[
            sub(b"FULL", b"SynthBypassFever\0"),
            sub(b"SPIT", &spit(1, 0)), // Disease, Auto-Calc -> bypasses 100% resist
            sub(b"EFIT", &efit(b"DRFA", 5, 0, -1)),
        ]),
    ));
    spels.extend_from_slice(&rec20(
        b"SPEL",
        0x0000_3102,
        &fnv_esm::raw::write_subrecords(&[
            sub(b"FULL", b"SynthNormalAilment\0"),
            sub(b"SPIT", &spit(1, 1)), // Disease, No Auto-Calc -> resistible
            sub(
                b"EFIT",
                &efit(b"DRAT", 10, 0, OblivionAttribute::Strength.index() as i32),
            ),
        ]),
    ));
    spels.extend_from_slice(&rec20(
        b"SPEL",
        0x0000_3103,
        &fnv_esm::raw::write_subrecords(&[
            sub(b"FULL", b"SynthVampStage\0"),
            sub(b"SPIT", &spit(4, 0)),
            sub(b"EFIT", &efit(b"VAMP", 37, 0, -1)),
            sub(
                b"EFIT",
                &efit(b"FOAT", 7, 0, OblivionAttribute::Strength.index() as i32),
            ),
            sub(b"EFIT", &efit(b"FOSK", 11, 0, i32::from(OblivionSkill::Sneak.as_av()))),
            sub(b"EFIT", &efit(b"WKFI", 23, 0, -1)),
            sub(b"EFIT", &efit(b"RSNW", 13, 0, -1)),
            sub(b"EFIT", &efit(b"RSDI", 61, 0, -1)),
            sub(b"EFIT", &efit(b"RSPA", 47, 0, -1)),
            sub(b"EFIT", &efit(b"SUDG", 3, 0, -1)),
        ]),
    ));
    spels.extend_from_slice(&rec20(
        b"SPEL",
        0x0000_3105,
        &fnv_esm::raw::write_subrecords(&[
            sub(b"FULL", b"SynthOrdinaryBlessing\0"),
            sub(b"SPIT", &spit(4, 0)),
            sub(
                b"EFIT",
                &efit(b"FOAT", 7, 0, OblivionAttribute::Strength.index() as i32),
            ),
            sub(b"EFIT", &efit(b"WKFI", 23, 0, -1)),
            sub(b"EFIT", &efit(b"RSNW", 13, 0, -1)),
        ]),
    ));
    spels.extend_from_slice(&rec20(
        b"SPEL",
        0x0000_3104,
        &fnv_esm::raw::write_subrecords(&[
            sub(b"SPIT", &spit(4, 0)), // Ability
            sub(
                b"EFIT",
                &efit(b"FOSK", 19, 0, i32::from(OblivionSkill::Security.as_av())),
            ),
        ]),
    ));
    let ench = rec20(
        b"ENCH",
        0x0000_3201,
        &fnv_esm::raw::write_subrecords(&[
            sub(b"ENIT", &enit(3)), // Apparel
            sub(
                b"EFIT",
                &efit(b"FOSK", 13, 0, i32::from(OblivionSkill::Security.as_av())),
            ),
        ]),
    );
    let armo = rec20(
        b"ARMO",
        0x0000_3301,
        &fnv_esm::raw::write_subrecords(&[sub(b"ENAM", &0x0000_3201u32.to_le_bytes())]),
    );
    let plugin = synthetic_tes4_plugin(
        "SynthEcon.esm",
        &[],
        &[(b"SPEL", spels), (b"ENCH", ench), (b"ARMO", armo)],
    );
    let lo = LoadOrder::new(std::slice::from_ref(&plugin)).expect("lo");

    let all_diseases = load_disease_spells(&lo);
    assert_eq!(all_diseases.len(), 2);
    let d1 = decode_disease_spell(&lo, FormId(0x0000_3101)).expect("d1");
    assert_eq!(d1.name, "SynthBypassFever");
    assert!(d1.bypasses_resist_disease);
    assert_eq!(d1.effects, vec![DiseaseEffect::DrainFatigue { magnitude: 5 }]);
    assert!((d1.contraction_chance(0.2, 100.0, 0.0) - 0.2).abs() < 1e-4);

    let d2 = decode_disease_spell(&lo, FormId(0x0000_3102)).expect("d2");
    assert!(!d2.bypasses_resist_disease);
    assert!((d2.contraction_chance(0.2, 100.0, 0.0) - 0.0).abs() < 1e-4);

    assert!(
        decode_vampirism_spell(&lo, FormId(0x0000_3105)).is_none(),
        "ordinary Ability SPEL without VAMP EFIT must not decode as vampirism"
    );
    assert!(
        decode_vampirism_spell(&lo, FormId(0x0000_3101)).is_none(),
        "disease SPEL without VAMP EFIT must not decode as vampirism"
    );
    let vamp = decode_vampirism_spell(&lo, FormId(0x0000_3103)).expect("vamp");
    assert_eq!(vamp.attribute_bonuses, vec![(OblivionAttribute::Strength, 7)]);
    assert_eq!(vamp.skill_bonuses, vec![(OblivionSkill::Sneak, 11)]);
    assert_eq!(vamp.weakness_to_fire, 23);
    assert_eq!(vamp.resist_normal_weapons, 13);
    assert_eq!(vamp.base_sun_damage_per_sec, 3.0);
    let gmst = OblivionGmstTable::canonical_defaults();
    assert!(
        (vampirism_sun_damage_per_sec(vamp.base_sun_damage_per_sec, 13.0, true, false, false, false, &gmst) - 6.0)
            .abs()
            < 1e-4
    );
    assert_eq!(
        vampirism_sun_damage_per_sec(vamp.base_sun_damage_per_sec, 23.0, true, false, false, false, &gmst),
        0.0
    );

    let eq = resolve_lockpick_equipment_bonus(&lo, &[FormId(0x0000_3104)], &[FormId(0x0000_3301)], true);
    assert_eq!(eq.security_bonus, 32);
    assert!(eq.unbreakable_pick);
    let sim = OblivionLockpickSim::new(OblivionLockTier::Average, 30, 50, 0, eq, 42);
    assert!((sim.effective_security(&gmst) - 62.0).abs() < 1e-4);
}

#[test]
fn token_grammar_roundtrips_without_fallout_aliases() {
    let mut codes = std::collections::BTreeSet::new();
    for a in OblivionActorValue::ALL {
        assert_eq!(OblivionActorValue::from_tes4_code(a.tes4_code()), Some(a));
        assert_eq!(OblivionActorValue::from_name(a.name()), Some(a));
        if a.tes4_code() <= 32 {
            let av = OblivionAv::from_name(a.name()).unwrap();
            assert!(codes.insert(av.to_game_av_code()));
            assert_eq!(OblivionAv::from_game_av_code(av.to_game_av_code()), Some(av));
        }
    }
    for code in [6, 8, 17, 45, u16::MAX] {
        assert_eq!(OblivionAv::from_game_av_code(code), None);
    }
    assert_eq!(
        OblivionAv::from_name("heavy_armor"),
        Some(OblivionAv::Skill(OblivionSkill::HeavyArmor))
    );
    assert_eq!(OblivionAv::from_name("Luckier"), None);
    let mut state = OblivionCharacterState::default();
    let health = OblivionAv::Health;
    state.set_av_base(health, 86.);
    state.damage_av(health, 11.);
    state.restore_av(health, 2.);
    assert_eq!(state.read_av(health), 77.);
    state.mod_av(health, f32::NAN);
    assert_eq!(state.health, 77.);
    state.full_rest_recovery();
    assert_eq!(state.health, 86.);
    let before = state.attribute(OblivionAttribute::Luck);
    state.major_skill_ups_since_level = 10;
    state
        .apply_level_up([
            OblivionAttribute::Luck,
            OblivionAttribute::Speed,
            OblivionAttribute::Strength,
        ])
        .unwrap();
    assert_eq!(state.attribute(OblivionAttribute::Luck), before + 1);
}
#[test]
fn missing_settings_and_explicit_formula_inputs() {
    let empty = LoadOrder::new(&[]).unwrap();
    let mut table = OblivionGmstTable::load_loaded_only_from_load_order(&empty).unwrap();
    assert_eq!(table.override_count(), 0);
    assert_eq!(OblivionGmstTable::default_count(), 0);
    assert!(table.lookup("fMoveRunMult").is_missing());
    let mut inputs = OblivionMovementInputs {
        speed: 50.,
        athletics: 20.,
        race_height: 1.,
        weapon_drawn: true,
        ..Default::default()
    };
    assert!(compute_oblivion_walk_run_speeds(&inputs, &table).is_none());
    assert!(oblivion_repair_hammer_health_gain(12, 40, &table).is_none());
    for (key, val) in [
        ("fActorStrengthEncumbranceMult", 4.),
        ("fMoveCharWalkMin", 12.),
        ("fMoveCharWalkMax", 18.),
        ("fMoveWeightMin", 13.),
        ("fMoveWeightMax", 77.),
        ("fMoveEncumEffect", 0.3),
        ("fMoveRunMult", 2.),
        ("fMoveRunAthleticsMult", 0.5),
        ("fRepairArmorerBase", 2.),
        ("fRepairArmorerMult", 0.5),
        ("fRepairStrengthMult", 0.25),
        ("fTrainingCostMult", 3.),
    ] {
        table.set_override(key, GmstValue::Float(val));
    }
    assert_eq!(oblivion_repair_hammer_health_gain(12, 40, &table), Some(18.));
    assert_eq!(training_gold_cost(7, &table), 21);
    let (walk, run) = compute_oblivion_walk_run_speeds(&inputs, &table).unwrap();
    assert_eq!(walk, 15.);
    assert!((run - 31.5).abs() < 0.001);
    inputs.carry_weight = 200.;
    assert_eq!(compute_oblivion_walk_run_speeds(&inputs, &table), Some((0., 0.)));
    table.set_override("sLevelUp3", GmstValue::Str("   ".into()));
    table.set_override("sLevelDefault", GmstValue::Str("Niveau suivant".into()));
    let cold: OblivionGmstTable = serde_json::from_slice(&serde_json::to_vec(&table).unwrap()).unwrap();
    assert_eq!(resolve_level_up_message(3, Some(&cold)), "Niveau suivant");
    assert_eq!(cold, table);
}

#[test]
fn shifted_records_resolve_winning_spells_and_equipment_once() {
    use fnv_esm::raw::write_subrecords;
    let skill = OblivionSkill::Security.as_av() as i32;
    for shifted in [false, true] {
        for deleted in [false, true] {
            let mut plugins = Vec::new();
            if shifted {
                plugins.push(synthetic_tes4_plugin("Prefix.esm", &[], &[]));
            }
            let spell = |name: &[u8], amount| {
                rec20(
                    b"SPEL",
                    6011,
                    &write_subrecords(&[
                        sub(b"SPIT", &spit(1, 1)),
                        sub(b"FULL", name),
                        sub(b"EFIT", &efit(b"DRFA", amount, 0, -1)),
                    ]),
                )
            };
            let enchant = |amount| {
                rec20(
                    b"ENCH",
                    6012,
                    &write_subrecords(&[sub(b"ENIT", &enit(3)), sub(b"EFIT", &efit(b"FOSK", amount, 0, skill))]),
                )
            };
            let item = rec20(
                b"CLOT",
                6013,
                &write_subrecords(&[sub(b"ENAM", &6012u32.to_le_bytes())]),
            );
            plugins.push(synthetic_tes4_plugin(
                "Source.esm",
                &[],
                &[
                    (b"SPEL", spell(b"Vague", 5)),
                    (b"ENCH", enchant(9)),
                    (b"CLOT", item),
                    (b"GMST", gmst_str_rec(6014, "sLevelUp2", "Before")),
                ],
            ));
            let mut illness = spell(b"Nebel", 19);
            let mut buff = enchant(17);
            let mut msg = gmst_str_rec(6014, "sLevelUp2", "Nouveau rang");
            if deleted {
                for r in [&mut illness, &mut buff, &mut msg] {
                    r[8] |= fnv_esm::raw::record_flags::DELETED as u8;
                }
            }
            plugins.push(synthetic_tes4_plugin(
                "Update.esp",
                &["Source.esm"],
                &[(b"SPEL", illness), (b"ENCH", buff), (b"GMST", msg)],
            ));
            let lo = LoadOrder::new(&plugins).unwrap();
            let id = |n| FormId(n | (u32::from(shifted) << 24));
            let all = load_disease_spells(&lo);
            let bonus = resolve_lockpick_equipment_bonus(&lo, &[], &[id(6013), id(6013)], false);
            let table = OblivionGmstTable::load_from_load_order(&lo).unwrap();
            assert!(decode_disease_spell(&lo, id(6099)).is_none());
            if deleted {
                assert!(all.is_empty());
                assert_eq!(bonus, LockpickEquipmentBonus::default());
                assert!(table.lookup("sLevelUp2").is_missing());
            } else {
                assert_eq!(all.len(), 1);
                assert_eq!(all[0].form_id, id(6011));
                assert_eq!(all[0].name, "Nebel");
                assert_eq!(all[0].effects, [DiseaseEffect::DrainFatigue { magnitude: 19 }]);
                assert_eq!(bonus.security_bonus, 17);
                assert_eq!(resolve_level_up_message(2, Some(&table)), "Nouveau rang");
                let mut sim = OblivionLockpickSim::new(OblivionLockTier::Average, 30, 10, 3, bonus, 819);
                assert_eq!(sim.effective_security(&table), 47.);
                let mut cold: OblivionLockpickSim =
                    serde_json::from_slice(&serde_json::to_vec(&sim).unwrap()).unwrap();
                assert_eq!(cold.attempt_set_tumbler(0), sim.attempt_set_tumbler(0));
                assert_eq!(cold.lockpicks, 2);
                assert_eq!(sim, cold);
            }
        }
    }
}

#[test]
fn settings_are_tes4_only_and_ignore_invalid_values() {
    let mut header = rec20(b"TES4", 0, &fnv_esm::raw::write_subrecords(&[sub(b"HEDR", &[0; 12])]));
    header.splice(20..20, [15, 0, 0, 0]);
    let plugins = [Plugin::parse(&header, "Different.esm".into()).unwrap()];
    assert_eq!(plugins[0].format, fnv_esm::HeaderFormat::Fallout);
    let lo = LoadOrder::new(&plugins).unwrap();
    assert!(OblivionGmstTable::load_from_load_order(&lo).is_none());
    let p = synthetic_tes4_plugin(
        "Invalid.esm",
        &[],
        &[(b"GMST", gmst_float_rec(7001, "fScale", f32::NAN))],
    );
    let lo = LoadOrder::new(std::slice::from_ref(&p)).unwrap();
    assert!(OblivionGmstTable::load_from_load_order(&lo)
        .unwrap()
        .lookup("fScale")
        .is_missing());
}
#[test]
fn pricing_and_solar_scaling_use_supplied_inputs() {
    let mut table = OblivionGmstTable::empty();
    for (key, v) in [
        ("fBarterBuyBase", 213.),
        ("fBarterSellBase", -17.),
        ("fBarterBuyMult", 3.),
        ("fBarterSellMult", 2.),
        ("fBribeScale", 1.5),
        ("fBribeCurve", 1.),
        ("fBribeSpeechcraftMult", 0.02),
        ("fBribeNPCLevelMult", 0.05),
        ("fBribeCostCurve", 1.1),
        ("fMagicSunDamageSunHiddenScale", 0.75),
        ("fMagicSunDamageWaterScale", 0.4),
    ] {
        table.set_override(key, GmstValue::Float(v));
    }
    let (buy26, sell26) = barter_price_multipliers(26, 31., 1., 0., 1., &table);
    let (buy60, sell60) = barter_price_multipliers(60, 31., 1., 0., 1., &table);
    let (buy99, sell99) = barter_price_multipliers(99, 31., 1., 0., 1., &table);
    assert!(buy26 > buy60 && buy60 > buy99 && buy99 >= 1.0, "Mercantile 26/60/99 must improve buy prices");
    assert!(sell26 < sell60 && sell60 < sell99 && sell99 <= 1.0, "Mercantile 26/60/99 must improve sell prices");
    assert_eq!(barter_price_multipliers(100, 31., 1., 0., 1., &table), (1., 1.));

    let offer = calculate_bribe_for_ceiling(64, 65, 17, 40, 71, &table);
    assert_eq!(offer.disposition_gain, 1);
    assert!(offer.allowed);
    assert_eq!(
        calculate_bribe_for_ceiling(40, 100, 17, 40, 71, &table),
        calculate_bribe(40, 17, 40, 71, &table),
        "ceiling 100 must match calculate_bribe exactly"
    );
    let high_npc_speech = calculate_bribe_for_ceiling(40, 80, 17, 90, 20, &table);
    let low_npc_speech = calculate_bribe_for_ceiling(40, 80, 17, 10, 20, &table);
    assert!(high_npc_speech.gold_cost > low_npc_speech.gold_cost, "loaded fBribeSpeechcraftMult must affect bribe cost");
    assert!(!calculate_bribe_for_ceiling(65, 65, 17, 40, 71, &table).allowed);
    assert!((vampirism_sun_damage_per_sec(8., 13., true, false, true, true, &table) - 4.8).abs() < 1e-4);
}

#[test]
fn missing_optional_settings_still_record_note_missing() {
    let empty = OblivionGmstTable::empty();
    let inputs = DispositionInputs {
        npc_personality: 40,
        player_personality: 40,
        npc_race: OblivionRace::Nord,
        player_race: OblivionRace::Nord,
        npc_responsibility: 50,
        player_fame: 0,
        player_infamy: 0,
        guild_rank_bonus: 0,
        weapon_or_fists_drawn: false,
        charm_magnitude: 0,
        persuasion_and_crime_offset: 0,
    };
    let _ = compute_disposition(&inputs, &empty);
    let mut tracker = TrainingTracker::default();
    let _ = tracker.train_skill(
        OblivionSkill::Blade,
        20,
        20,
        TrainerTier::Basic,
        false,
        500,
        &empty,
    );
    let kit = AlchemyApparatusKit {
        mortar: ApparatusTier::Novice,
        calcinator: None,
        alembic: None,
        retort: None,
    };
    let effects = [AlchemyEffectInput {
        base_cost: 2.,
        is_positive: true,
        kind: AlchemyEffectKind::Standard,
    }];
    let _ = brew_oblivion_mixture(20, 11, 0., &kit, &effects, &[1., 2.], &empty);
    let missing = fnv_oblivion::gmst::missing_settings();
    for key in ["fDispInfamyMax", "iTrainingSkills", "fMagicCostScale"] {
        assert!(
            missing.iter().any(|k| k == key),
            "expected missing_settings() to record {key}, got {missing:?}"
        );
    }
}
#[test]
fn optional_price_and_skill_terms_are_independent() {
    let mut table = OblivionGmstTable::empty();
    let kit = AlchemyApparatusKit {
        mortar: ApparatusTier::Expert,
        calcinator: None,
        alembic: None,
        retort: None,
    };
    let effects = [AlchemyEffectInput {
        base_cost: 2.,
        is_positive: true,
        kind: AlchemyEffectKind::Standard,
    }];
    let price = |bonus, t: &OblivionGmstTable| {
        brew_oblivion_mixture(20, 11, bonus, &kit, &effects, &[1., 2.], t)
            .unwrap()
            .gold_value
    };
    assert_eq!(price(0., &table), 20);
    assert_eq!(price(7., &table), 27);
    table.set_override("fPotionGoldValueMult", GmstValue::Float(3.));
    assert_eq!(price(7., &table), 81);
    table.set_override("fPotionMortPestleMult", GmstValue::Float(0.2));
    assert_eq!(price(7., &table), 126);
}
