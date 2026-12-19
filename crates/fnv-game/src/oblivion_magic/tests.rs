use std::collections::BTreeSet;

use fnv_esm::LoadOrder;

use super::*;
use crate::oblivion_rpg::{MasteryTier, OblivionCharacterState};

fn mk_mgef(sig: [u8; 4], school: MagicSchool, base_cost: f32, flags: u32, resist_value: i32) -> OblivionMagicEffectDef {
    OblivionMagicEffectDef {
        form_id: FormId(0x0001_0000 + u32::from(sig[0])),
        edid: String::from_utf8_lossy(&sig).into_owned(),
        sig,
        name: String::from_utf8_lossy(&sig).into_owned(),
        description: String::new(),
        flags,
        base_cost,
        associated_item: FormId(0),
        school,
        resist_value,
        projectile_speed: 0.0,
        ce_enchant_factor: 1.0,
        ce_barter_factor: 1.0,
    }
}

fn mk_data() -> OblivionMagicData {
    let mut data = OblivionMagicData::default();
    let defs = [
        mk_mgef(*b"FIDG", MagicSchool::Destruction, 7.5, MGEF_FLAG_HOSTILE | MGEF_FLAG_DETRIMENTAL | MGEF_FLAG_SELF | MGEF_FLAG_TOUCH | MGEF_FLAG_TARGET | MGEF_FLAG_SPELLMAKING | MGEF_FLAG_ENCHANTING, AV_RESIST_FIRE),
        mk_mgef(*b"FRDG", MagicSchool::Destruction, 7.4, MGEF_FLAG_HOSTILE | MGEF_FLAG_DETRIMENTAL | MGEF_FLAG_SELF | MGEF_FLAG_TOUCH | MGEF_FLAG_TARGET | MGEF_FLAG_SPELLMAKING | MGEF_FLAG_ENCHANTING, AV_RESIST_FROST),
        mk_mgef(*b"SHDG", MagicSchool::Destruction, 7.8, MGEF_FLAG_HOSTILE | MGEF_FLAG_DETRIMENTAL | MGEF_FLAG_SELF | MGEF_FLAG_TOUCH | MGEF_FLAG_TARGET | MGEF_FLAG_SPELLMAKING | MGEF_FLAG_ENCHANTING, AV_RESIST_SHOCK),
        mk_mgef(*b"REHE", MagicSchool::Restoration, 10.0, MGEF_FLAG_SELF | MGEF_FLAG_TOUCH | MGEF_FLAG_TARGET | MGEF_FLAG_SPELLMAKING, -1),
        mk_mgef(*b"SHLD", MagicSchool::Alteration, 0.45, MGEF_FLAG_SELF | MGEF_FLAG_TOUCH | MGEF_FLAG_TARGET | MGEF_FLAG_SPELLMAKING | MGEF_FLAG_ENCHANTING, -1),
        mk_mgef(*b"DSPL", MagicSchool::Mysticism, 3.6, MGEF_FLAG_SELF | MGEF_FLAG_TOUCH | MGEF_FLAG_TARGET | MGEF_FLAG_NO_DURATION | MGEF_FLAG_SPELLMAKING | MGEF_FLAG_ENCHANTING, AV_RESIST_MAGIC),
        mk_mgef(*b"INVI", MagicSchool::Illusion, 40.0, MGEF_FLAG_SELF | MGEF_FLAG_TOUCH | MGEF_FLAG_TARGET | MGEF_FLAG_NO_MAGNITUDE | MGEF_FLAG_SPELLMAKING, -1),
        mk_mgef(*b"Z001", MagicSchool::Conjuration, 13.0, MGEF_FLAG_SELF | MGEF_FLAG_NO_MAGNITUDE, -1),
        mk_mgef(*b"DGHE", MagicSchool::Destruction, 12.0, MGEF_FLAG_HOSTILE | MGEF_FLAG_DETRIMENTAL | MGEF_FLAG_SELF, AV_RESIST_POISON),
        mk_mgef(*b"FOHE", MagicSchool::Restoration, 0.6, MGEF_FLAG_SELF | MGEF_FLAG_SPELLMAKING | MGEF_FLAG_ENCHANTING, -1),
        mk_mgef(*b"BRDN", MagicSchool::Alteration, 0.2, MGEF_FLAG_HOSTILE | MGEF_FLAG_DETRIMENTAL | MGEF_FLAG_SELF | MGEF_FLAG_SPELLMAKING, -1),
    ];
    for (i, mut d) in defs.into_iter().enumerate() {
        d.form_id = FormId(0x0002_0000 + i as u32);
        data.magic_effects_by_sig.insert(d.sig, d.form_id);
        data.magic_effects.insert(d.form_id, d);
    }
    data
}

#[test]
fn school_cost_curve_mastery_and_armor_effectiveness() {
    for school in MagicSchool::ALL {
        assert_eq!(MagicSchool::from_i32(school as i32), Some(school));
        assert!(school.cast_xp() > 0.0);
    }
    assert!((spell_cost_multiplier(0) - 1.4).abs() < 1e-5);
    assert!((spell_cost_multiplier(25) - 1.1).abs() < 1e-5);
    assert!((spell_cost_multiplier(50) - 0.8).abs() < 1e-5);
    assert!((spell_cost_multiplier(75) - 0.5).abs() < 1e-5);
    assert!((spell_cost_multiplier(100) - 0.2).abs() < 1e-5);

    assert!(can_cast_mastery(MasteryTier::Novice, 5));
    assert!(!can_cast_mastery(MasteryTier::Apprentice, 24));
    assert!(can_cast_mastery(MasteryTier::Apprentice, 25));
    assert!(!can_cast_mastery(MasteryTier::Master, 99));
    assert!(can_cast_mastery(MasteryTier::Master, 100));

    assert!((armor_spell_effectiveness(false, false, 0, 0) - 1.0).abs() < 1e-5);
    assert!((armor_spell_effectiveness(true, false, 0, 0) - 0.85).abs() < 1e-5);
    assert!((armor_spell_effectiveness(false, true, 0, 100) - 0.95).abs() < 1e-5);
    assert!((armor_spell_effectiveness(true, true, 50, 50) - 0.90).abs() < 1e-5);

    let data = mk_data();
    let spell = SpellDef {
        form_id: FormId(1),
        edid: "TestFireball".into(),
        name: "Fireball".into(),
        spell_type: SpellType::Spell,
        cost: 20,
        mastery: MasteryTier::Apprentice,
        flags: SPEL_FLAG_IGNORE_LOS,
        effects: vec![EffectItemDef {
            effect_sig: *b"FIDG",
            magnitude: 15,
            area: 10,
            duration: 1,
            delivery: CastDelivery::OnTarget,
            actor_value: -1,
        }],
    };

    let mut ch = OblivionCharacterState::default();
    ch.skills[OblivionSkill::Destruction.index()] = 20;
    assert!(matches!(
        cast_spell(&mut ch, &spell, &data, 0.9, true),
        Err(CastError::MasteryTooLow { required: MasteryTier::Apprentice, .. })
    ));

    ch.skills[OblivionSkill::Destruction.index()] = 50;
    ch.magicka = 50.0;
    let out = cast_spell(&mut ch, &spell, &data, 0.9, true).expect("cast should succeed");
    assert_eq!(out.school, MagicSchool::Destruction);
    assert!((out.magicka_cost - 16.0).abs() < 1e-4);
    assert!((ch.magicka - 34.0).abs() < 1e-4);
    assert!((out.xp_awarded - XP_SPELL_CAST_DESTRUCTION).abs() < 1e-5);
    assert_eq!(out.delivery_specs.len(), 1);
    assert_eq!(out.delivery_specs[0].delivery, CastDelivery::OnTarget);
    assert!((out.delivery_specs[0].projectile_speed - DEFAULT_PROJECTILE_SPEED).abs() < 1e-4);
    assert!(out.delivery_specs[0].area_radius > 200.0);
    assert!(out.delivery_specs[0].ignores_los);
}

#[test]
fn active_effects_dispel_reflect_absorb_and_resist() {
    let data = mk_data();
    let fidg = data.effect_by_sig(*b"FIDG");
    let eff = EffectItemDef {
        effect_sig: *b"FIDG",
        magnitude: 100,
        area: 0,
        duration: 5,
        delivery: CastDelivery::OnTarget,
        actor_value: -1,
    };

    let mut ms = OblivionMagicState::default();
    let mut ch = OblivionCharacterState::default();
    ch.magicka = 10.0;

    // Reflect takes priority.
    ms.resists.spell_reflect = 50.0;
    let r1 = ms.apply_incoming_effect(Some(&mut ch), FormId(10), &eff, fidg, 25.0, false, 0.25, 0.9);
    assert!(matches!(r1, IncomingEffectOutcome::Reflected { reflected_magnitude } if (reflected_magnitude - 100.0).abs() < 1e-4));

    // Absorb restores Magicka.
    ms.resists.spell_absorb = 60.0;
    let r2 = ms.apply_incoming_effect(Some(&mut ch), FormId(10), &eff, fidg, 25.0, false, 0.9, 0.1);
    assert!(matches!(r2, IncomingEffectOutcome::Absorbed { magicka_restored } if (magicka_restored - 25.0).abs() < 1e-4));
    assert!((ch.magicka - 35.0).abs() < 1e-4);

    // Magic + Fire resist clamp multiplicatively: (1 - 0.5) * (1 - 0.6) = 0.2.
    ms.resists.magic = 50.0;
    ms.resists.fire = 60.0;
    let r3 = ms.apply_incoming_effect(Some(&mut ch), FormId(10), &eff, fidg, 25.0, true, 0.0, 0.0);
    assert!(matches!(r3, IncomingEffectOutcome::Applied { effective_magnitude, .. } if (effective_magnitude - 20.0).abs() < 1e-3));

    // 100% resist blocks hostile effect.
    ms.resists.fire = 150.0; // clamped to 100%
    let r4 = ms.apply_incoming_effect(Some(&mut ch), FormId(11), &eff, fidg, 25.0, true, 0.0, 0.0);
    assert_eq!(r4, IncomingEffectOutcome::Resisted);

    // Permanent effect survives Dispel; low-magnitude timed effect is removed.
    ms.add_or_refresh_effect(FormId(20), *b"SHLD", MagicSchool::Alteration, 10.0, 0.0, true, false, -1);
    ms.add_or_refresh_effect(FormId(21), *b"SHLD", MagicSchool::Alteration, 15.0, 10.0, false, false, -1);
    assert_eq!(ms.dispel(25.0, None), 2);
    assert_eq!(ms.active_effects.len(), 1);
    assert!(ms.active_effects[0].permanent);
}

#[test]
fn summons_replace_and_bound_gear_expires() {
    let mut ms = OblivionMagicState::default();
    assert!(ms.summon_creature(FormId(0x100), FormId(1), 30.0).is_none());
    let replaced = ms.summon_creature(FormId(0x200), FormId(2), 10.0);
    assert_eq!(replaced.map(|s| s.creature_id), Some(FormId(0x100)));

    ms.conjure_bound_item(BoundSlot::Weapon, FormId(0x300), FormId(3), 5.0);
    assert!(ms.is_bound_item_unbreakable(FormId(0x300)));

    let r1 = ms.tick_timers(6.0);
    assert!(r1.expired_summon.is_none());
    assert_eq!(r1.expired_bound_items.len(), 1);
    assert!(!ms.is_bound_item_unbreakable(FormId(0x300)));

    let r2 = ms.tick_timers(5.0);
    assert_eq!(r2.expired_summon.map(|s| s.creature_id), Some(FormId(0x200)));
}

#[test]
fn four_apparatus_alchemy_potion_vs_poison() {
    let data = mk_data();
    let mk_ingr = |id: u32, sigs: &[[u8; 4]]| IngredientDef {
        form_id: FormId(id),
        edid: format!("Ingr{id}"),
        name: format!("Ingr {id}"),
        weight: 0.1,
        value: 5,
        flags: 0,
        effects: sigs
            .iter()
            .map(|&effect_sig| EffectItemDef {
                effect_sig,
                magnitude: 1,
                area: 0,
                duration: 1,
                delivery: CastDelivery::OnSelf,
                actor_value: -1,
            })
            .collect(),
    };

    let i1 = mk_ingr(1, &[*b"REHE", *b"BRDN"]);
    let i2 = mk_ingr(2, &[*b"REHE", *b"BRDN"]);
    let p1 = mk_ingr(3, &[*b"DGHE"]);
    let p2 = mk_ingr(4, &[*b"DGHE"]);

    let mut ch = OblivionCharacterState::default();
    ch.skills[OblivionSkill::Alchemy.index()] = 50; // Journeyman -> 3 visible effects

    assert!(matches!(
        craft_alchemy(&mut ch, &[&i1, &i2], &ApparatusLoadout::default(), &data),
        Err(AlchemyError::MissingMortarAndPestle)
    ));

    let basic = ApparatusLoadout {
        mortar_and_pestle: Some(50.0),
        calcinator: None,
        retort: None,
        alembic: None,
    };
    let full = ApparatusLoadout {
        mortar_and_pestle: Some(50.0),
        calcinator: Some(100.0),
        retort: Some(100.0),
        alembic: Some(100.0),
    };
    let pot_basic = craft_alchemy(&mut ch, &[&i1, &i2], &basic, &data).expect("potion");
    let pot_full = craft_alchemy(&mut ch, &[&i1, &i2], &full, &data).expect("potion full");
    assert_eq!(pot_basic.kind, CraftedKind::Potion);
    assert_eq!(pot_full.kind, CraftedKind::Potion);
    let rehe_b = pot_basic.effects.iter().find(|e| e.effect_sig == *b"REHE").expect("REHE");
    let rehe_f = pot_full.effects.iter().find(|e| e.effect_sig == *b"REHE").expect("REHE");
    let brdn_b = pot_basic.effects.iter().find(|e| e.effect_sig == *b"BRDN").expect("BRDN");
    let brdn_f = pot_full.effects.iter().find(|e| e.effect_sig == *b"BRDN").expect("BRDN");
    assert!(rehe_f.magnitude > rehe_b.magnitude, "Calcinator + Retort boost REHE");
    assert!(brdn_f.magnitude < brdn_b.magnitude, "Alembic reduces negative BRDN in potion");

    let pois_basic = craft_alchemy(&mut ch, &[&p1, &p2], &basic, &data).expect("poison");
    let pois_alembic = craft_alchemy(
        &mut ch,
        &[&p1, &p2],
        &ApparatusLoadout { mortar_and_pestle: Some(50.0), alembic: Some(100.0), ..Default::default() },
        &data,
    )
    .expect("poison with alembic");
    assert_eq!(pois_basic.kind, CraftedKind::Poison);
    assert!((pois_basic.effects[0].magnitude - pois_alembic.effects[0].magnitude).abs() < 1e-4, "Alembic keeps poisons clean");
}

#[test]
fn soul_trap_azuras_star_varla_and_welkynd_stones() {
    let mut gems = [
        InventorySoulGem { form_id: FormId(1), capacity: SoulLevel::Grand, soul: SoulLevel::None, is_black: false, is_reusable: false },
        InventorySoulGem { form_id: FormId(2), capacity: SoulLevel::Common, soul: SoulLevel::None, is_black: false, is_reusable: false },
        InventorySoulGem { form_id: FormId(3), capacity: SoulLevel::Grand, soul: SoulLevel::None, is_black: false, is_reusable: true },
        InventorySoulGem { form_id: FormId(4), capacity: SoulLevel::Grand, soul: SoulLevel::None, is_black: true, is_reusable: false },
    ];

    assert_eq!(capture_soul(&mut gems, SoulLevel::Common, false, false), SoulTrapResult::TargetNotSoulTrapped);
    // Picks smallest fitting gem (Common index 1).
    assert_eq!(
        capture_soul(&mut gems, SoulLevel::Common, false, true),
        SoulTrapResult::Captured { gem_index: 1, soul: SoulLevel::Common, gem_form_id: FormId(2) }
    );
    // NPC requires Black Soul Gem (index 3).
    assert_eq!(
        capture_soul(&mut gems, SoulLevel::Petty, true, true),
        SoulTrapResult::Captured { gem_index: 3, soul: SoulLevel::Grand, gem_form_id: FormId(4) }
    );
    // Recharge with Azura's Star (index 2) keeps gem reusable!
    gems[2].soul = SoulLevel::Grand;
    let out = recharge_weapon_with_gem(100.0, 2000.0, &mut gems[2]).expect("recharge");
    assert!((out.new_charge - 1700.0).abs() < 1e-3);
    assert!(!out.gem_consumed);
    assert!(gems[2].is_empty());

    // Varla Stone recharges all enchanted items.
    let mut items = [(0.0, 1000.0), (500.0, 500.0), (10.0, 200.0)];
    assert_eq!(use_varla_stone(&mut items), 2);
    assert_eq!(items[0].0, 1000.0);
    assert_eq!(items[2].0, 200.0);

    // Welkynd Stone restores full Magicka.
    let mut ch = OblivionCharacterState::default();
    ch.magicka = 5.0;
    let restored = use_welkynd_stone(&mut ch);
    assert!((ch.magicka - ch.max_magicka()).abs() < 1e-4);
    assert!(restored > 0.0);
}

#[test]
fn spellmaking_enchanting_sigil_stone_scroll_and_staff() {
    let data = mk_data();
    let mut known = BTreeSet::new();
    known.insert(*b"FIDG");
    known.insert(*b"SHLD");

    let eff = EffectItemDef {
        effect_sig: *b"FIDG",
        magnitude: 10,
        area: 0,
        duration: 1,
        delivery: CastDelivery::OnTouch,
        actor_value: -1,
    };
    assert_eq!(
        create_custom_spell(false, &known, "Spark".into(), vec![eff], &data),
        Err(SpellmakingError::AltarRequired)
    );
    let custom = create_custom_spell(true, &known, "Scorch".into(), vec![eff], &data).expect("custom spell");
    assert_eq!(custom.dominant_school, MagicSchool::Destruction);
    assert!(custom.gold_cost > 0);

    // Soul Gem enchanting requires altar.
    assert_eq!(
        enchant_item(false, EnchantTarget::Weapon, &EnchantSource::SoulGem(SoulLevel::Greater), "Blade".into(), vec![eff], &data),
        Err(EnchantingError::AltarRequired)
    );
    let ench_wep = enchant_item(true, EnchantTarget::Weapon, &EnchantSource::SoulGem(SoulLevel::Grand), "Flame Blade".into(), vec![eff], &data).expect("weapon enchant");
    assert_eq!(ench_wep.enchantment_type, EnchantmentType::Weapon);
    assert!(!ench_wep.constant_effect);
    assert!(ench_wep.uses >= 1);

    // Sigil Stone works anywhere and creates constant-effect apparel.
    let ench_sigil = enchant_item(false, EnchantTarget::Apparel, &EnchantSource::SigilStone { uses: 1, effect: eff }, "Sigil Ring".into(), vec![], &data).expect("sigil enchant");
    assert!(ench_sigil.constant_effect);
    assert_eq!(ench_sigil.enchantment_type, EnchantmentType::Apparel);

    // Scroll is zero-cost and Staff consumes charge.
    let scroll = EnchantmentDef {
        form_id: FormId(50),
        edid: "ScrollFire".into(),
        enchantment_type: EnchantmentType::Scroll,
        charge_amount: 0,
        enchant_cost: 0,
        flags: 0,
        effects: vec![eff],
    };
    assert_eq!(cast_scroll(&scroll, &data, false).expect("scroll").len(), 1);

    let staff = EnchantmentDef {
        form_id: FormId(51),
        edid: "StaffFire".into(),
        enchantment_type: EnchantmentType::Staff,
        charge_amount: 1000,
        enchant_cost: 40,
        flags: 0,
        effects: vec![eff],
    };
    let mut charge = 60.0;
    assert!(cast_staff(&staff, &mut charge, &data, false).is_ok());
    assert!((charge - 20.0).abs() < 1e-4);
    assert!(matches!(
        cast_staff(&staff, &mut charge, &data, false),
        Err(CastError::InsufficientCharge { needed: 40, have: 20 })
    ));
}

#[test]
#[ignore = "requires real Oblivion Data directory via NVF_OBLIVION_DATA"]
fn decodes_real_oblivion_esm_magic_records() {
    let data_dir = std::env::var("NVF_OBLIVION_DATA")
        .expect("set NVF_OBLIVION_DATA to a directory containing Oblivion.esm");
    let esm_path = std::path::PathBuf::from(data_dir).join("Oblivion.esm");
    let plugins = vec![fnv_esm::Plugin::open(esm_path).expect("open Oblivion.esm")];
    let lo = LoadOrder::new(&plugins).expect("load Oblivion.esm");
    let magic = OblivionMagicData::load_from_load_order(&lo).expect("decode magic records");

    assert!(magic.magic_effects.len() >= 100, "got {} MGEF", magic.magic_effects.len());
    assert!(magic.spells.len() >= 1000, "got {} SPEL", magic.spells.len());
    assert!(magic.enchantments.len() >= 1000, "got {} ENCH", magic.enchantments.len());
    assert!(magic.potions.len() >= 200, "got {} ALCH", magic.potions.len());
    assert!(magic.ingredients.len() >= 150, "got {} INGR", magic.ingredients.len());
    assert!(magic.apparatus.len() >= 20, "got {} APPA", magic.apparatus.len());
    assert!(magic.soul_gems.len() >= 20, "got {} SLGM", magic.soul_gems.len());
    assert!(magic.sigil_stones.len() >= 100, "got {} SGST", magic.sigil_stones.len());

    // Verify signature index resolves real spell EFIT entries.
    let resolved_effects = magic
        .spells
        .values()
        .flat_map(|s| s.effects.iter())
        .filter(|e| magic.effect_by_sig(e.effect_sig).is_some())
        .count();
    assert!(resolved_effects > 1000, "resolved only {resolved_effects} spell effects");

    // Verify at least one real Apparatus of every type decoded cleanly.
    for ty in [
        ApparatusType::MortarAndPestle,
        ApparatusType::Alembic,
        ApparatusType::Calcinator,
        ApparatusType::Retort,
    ] {
        assert!(
            magic.apparatus.values().any(|a| a.apparatus_type == ty),
            "missing apparatus type {ty:?}"
        );
    }

    // Verify real soul gems cover Petty through Grand plus Black Soul Gem.
    assert!(magic.soul_gems.values().any(|g| g.is_black));
    for lvl in [
        SoulLevel::Petty,
        SoulLevel::Lesser,
        SoulLevel::Common,
        SoulLevel::Greater,
        SoulLevel::Grand,
    ] {
        assert!(magic.soul_gems.values().any(|g| g.capacity == lvl), "missing soul cap {lvl:?}");
    }

    eprintln!(
        "Oblivion.esm magic decoded: MGEF={} (sig_idx={}), SPEL={}, ENCH={}, ALCH={}, INGR={}, APPA={}, SLGM={}, SGST={}, resolved_spel_efit={}",
        magic.magic_effects.len(),
        magic.magic_effects_by_sig.len(),
        magic.spells.len(),
        magic.enchantments.len(),
        magic.potions.len(),
        magic.ingredients.len(),
        magic.apparatus.len(),
        magic.soul_gems.len(),
        magic.sigil_stones.len(),
        resolved_effects,
    );
}
