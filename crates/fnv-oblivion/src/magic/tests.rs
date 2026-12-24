use std::collections::BTreeSet;


use super::*;
use fnv_sim::FormId;
use crate::rpg::{OblivionAttribute, OblivionCharacterState};

fn mk_mgef(sig: [u8; 4], school: MagicSchool, base_cost: f32, flags: u32, resist_value: i32) -> OblivionMagicEffectDef {
    OblivionMagicEffectDef {
        form_id: FormId(0x0001_0000 + u32::from(sig[0])),
        edid: String::from_utf8_lossy(&sig).into_owned(),
        sig,
        name: String::from_utf8_lossy(&sig).into_owned(),
        description: String::new(),
        model_path: String::new(),
        icon_path: String::new(),
        flags,
        base_cost,
        associated_item: FormId(0),
        school,
        resist_value,
        counter_effect_count: 0,
        counter_effects: Vec::new(),
        light_id: FormId(0),
        projectile_speed: 0.0,
        enchant_effect_id: FormId(0),
        enchant_shader_id: FormId(0),
        casting_sound_id: FormId(0),
        bolt_sound_id: FormId(0),
        hit_sound_id: FormId(0),
        area_sound_id: FormId(0),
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
    let mut ch = OblivionCharacterState { magicka: 10.0, ..Default::default() };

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
    let mut ch = OblivionCharacterState { magicka: 5.0, ..Default::default() };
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
fn all_145_mgef_sigs_dispatch_cleanly() {
    let data = mk_data();
    let mut seen = BTreeSet::new();
    let caster = EffectActorSnapshot { level: 10, health: 100.0, max_health: 100.0, ..Default::default() };
    let target = EffectActorSnapshot {
        level: 8,
        health: 100.0,
        max_health: 100.0,
        is_undead: true,
        is_creature: true,
        is_in_sunlight: true,
        ..Default::default()
    };

    for &sig in &ALL_OBLIVION_MGEF_SIGS {
        assert!(seen.insert(sig), "duplicate sig {:?}", String::from_utf8_lossy(&sig));
        let kind = MgefKind::from_sig(sig)
            .unwrap_or_else(|| panic!("unhandled MGEF sig {:?}", String::from_utf8_lossy(&sig)));
        assert_eq!(kind.sig(), sig);
        let eff = EffectItemDef {
            effect_sig: sig,
            magnitude: 20,
            area: 0,
            duration: 15,
            delivery: CastDelivery::OnTouch,
            actor_value: 0,
        };
        let out = execute_effect(&eff, &data, &caster, &target, 1.0);
        assert_eq!(out.kind, Some(kind));
        assert_eq!(out.sig, sig);
        if kind.is_summon() {
            assert!(out.summon_request.is_some(), "{sig:?} must emit summon_request");
        }
        if kind.bound_slot().is_some() {
            assert!(out.bound_request.is_some(), "{sig:?} must emit bound_request");
        }
        if kind.is_deprecated() {
            assert!(out.deprecated_noop, "{sig:?} should flag deprecated_noop");
        }
    }
    assert_eq!(seen.len(), 145);
    assert!(MgefKind::from_sig(*b"XXXX").is_none());
}

#[test]
fn max_four_active_potions_cap_and_expiry() {
    let data = mk_data();
    let mk_pot = |id: u32, dur: u32| PotionDef {
        form_id: FormId(id),
        edid: format!("Pot{id}"),
        name: format!("Potion {id}"),
        model_path: String::new(),
        icon_path: String::new(),
        weight: 0.5,
        value: 20,
        flags: 0,
        effects: vec![EffectItemDef {
            effect_sig: *b"REHE",
            magnitude: 10,
            area: 0,
            duration: dur,
            delivery: CastDelivery::OnSelf,
            actor_value: -1,
        }],
    };

    let mut ms = OblivionMagicState::default();
    let p1 = mk_pot(1, 5);
    let p2 = mk_pot(2, 15);
    let p3 = mk_pot(3, 15);
    let p4 = mk_pot(4, 15);
    let p5 = mk_pot(5, 15);

    for (i, p) in [&p1, &p2, &p3, &p4].iter().enumerate() {
        let out = ms.drink_potion(p, &data).expect("potion under cap");
        assert_eq!(out.active_potion_count, i + 1);
        assert_eq!(out.sound_path, POTION_DRINK_SOUND_VFS);
    }
    assert_eq!(
        ms.drink_potion(&p5, &data),
        Err(PotionError::PotionCapReached { active: 4, max: 4 })
    );
    assert_eq!(ms.active_potions.len(), 4);

    let tick = ms.tick_timers(6.0);
    assert_eq!(tick.expired_potions.len(), 1);
    assert_eq!(ms.active_potions.len(), 3);

    let out5 = ms.drink_potion(&p5, &data).expect("5th succeeds after expiry");
    assert_eq!(out5.active_potion_count, 4);
}

#[test]
fn poison_single_charge_and_resist_poison() {
    let data = mk_data();
    let heal = PotionDef {
        form_id: FormId(10),
        edid: "RestoreHealth".into(),
        name: "Restore Health".into(),
        model_path: String::new(),
        icon_path: String::new(),
        weight: 0.5,
        value: 20,
        flags: 0,
        effects: vec![EffectItemDef {
            effect_sig: *b"REHE",
            magnitude: 20,
            area: 0,
            duration: 5,
            delivery: CastDelivery::OnSelf,
            actor_value: -1,
        }],
    };
    let poison = PotionDef {
        form_id: FormId(11),
        edid: "PoisonDamageHealth".into(),
        name: "Weak Poison of Health Damage".into(),
        model_path: String::new(),
        icon_path: String::new(),
        weight: 0.5,
        value: 30,
        flags: 0,
        effects: vec![EffectItemDef {
            effect_sig: *b"DGHE",
            magnitude: 40,
            area: 0,
            duration: 10,
            delivery: CastDelivery::OnTouch,
            actor_value: -1,
        }],
    };

    let mut ms = OblivionMagicState::default();
    assert!(!ms.apply_weapon_poison(&heal, &data));
    assert!(ms.apply_weapon_poison(&poison, &data));

    let caster = EffectActorSnapshot::default();
    let mut target = EffectActorSnapshot::default();
    target.resists.poison = 50.0;

    let hit = ms.consume_poison_hit(&data, &caster, &target).expect("poison hit");
    assert!(!hit.resisted_all);
    assert_eq!(hit.outcomes.len(), 1);
    assert!((hit.outcomes[0].target_health_delta - -20.0).abs() < 1e-3);
    assert!(ms.consume_poison_hit(&data, &caster, &target).is_none(), "single charge consumed");
}

#[test]
fn poison_does_not_double_apply_resist_or_weakness_magic() {
    // Use real Oblivion.esm semantics: DGHE has resist_value = AV_RESIST_MAGIC (64), NOT AV_RESIST_POISON (67).
    let mut data = mk_data();
    if let Some(dghe) = data.magic_effects_by_sig.get(b"DGHE").copied().and_then(|id| data.magic_effects.get_mut(&id)) {
        dghe.resist_value = AV_RESIST_MAGIC;
    }
    let poison = PotionDef {
        form_id: FormId(12),
        edid: "PoisonMagicResist".into(),
        name: "Poison of Damage Health".into(),
        model_path: String::new(),
        icon_path: String::new(),
        weight: 0.5,
        value: 30,
        flags: 0,
        effects: vec![EffectItemDef {
            effect_sig: *b"DGHE",
            magnitude: 40,
            area: 0,
            duration: 10,
            delivery: CastDelivery::OnTouch,
            actor_value: -1,
        }],
    };
    let caster = EffectActorSnapshot::default();

    // Breton: ResistMagic = 50%, ResistPoison = 0% -> 0.5x (-20.0), NOT 0.25x (-10.0).
    let mut ms = OblivionMagicState::default();
    let mut breton = EffectActorSnapshot::default();
    breton.resists.magic = 50.0;
    assert!(ms.apply_weapon_poison(&poison, &data));
    let hit_breton = ms.consume_poison_hit(&data, &caster, &breton).expect("breton poison hit");
    assert!(!hit_breton.resisted_all);
    assert!((hit_breton.outcomes[0].target_health_delta - -20.0).abs() < 1e-3);

    // Apprentice: WeaknessMagic = 100%, ResistPoison = 0% -> 2.0x (-80.0), NOT 4.0x (-160.0).
    let mut apprentice = EffectActorSnapshot::default();
    apprentice.weaknesses.magic = 100.0;
    assert!(ms.apply_weapon_poison(&poison, &data));
    let hit_apprentice = ms.consume_poison_hit(&data, &caster, &apprentice).expect("apprentice poison hit");
    assert!(!hit_apprentice.resisted_all);
    assert!((hit_apprentice.outcomes[0].target_health_delta - -80.0).abs() < 1e-3);
}

#[test]
fn apparel_enchant_stacking_and_weapon_on_strike_charge_drain() {
    let data = mk_data();
    let ring_fire = EnchantmentDef {
        form_id: FormId(100),
        edid: "RingFire".into(),
        enchantment_type: EnchantmentType::Apparel,
        charge_amount: 0,
        enchant_cost: 0,
        flags: 0,
        effects: vec![EffectItemDef {
            effect_sig: *b"RSFI",
            magnitude: 25,
            area: 0,
            duration: 0,
            delivery: CastDelivery::OnSelf,
            actor_value: -1,
        }],
    };
    let amulet_shield = EnchantmentDef {
        form_id: FormId(101),
        edid: "AmuletShield".into(),
        enchantment_type: EnchantmentType::Apparel,
        charge_amount: 0,
        enchant_cost: 0,
        flags: 0,
        effects: vec![
            EffectItemDef {
                effect_sig: *b"RSFI",
                magnitude: 15,
                area: 0,
                duration: 0,
                delivery: CastDelivery::OnSelf,
                actor_value: -1,
            },
            EffectItemDef {
                effect_sig: *b"SHLD",
                magnitude: 10,
                area: 0,
                duration: 0,
                delivery: CastDelivery::OnSelf,
                actor_value: -1,
            },
        ],
    };

    let mut ms = OblivionMagicState::default();
    ms.recompute_apparel_enchantments(
        &[(FormId(200), &ring_fire), (FormId(201), &amulet_shield)],
        &data,
    );
    assert!((ms.resists.fire - 40.0).abs() < 1e-4);
    assert!((ms.armor_rating_bonus - 10.0).abs() < 1e-4);

    // Recompute with only the ring: must NOT double-stack!
    ms.recompute_apparel_enchantments(&[(FormId(200), &ring_fire)], &data);
    assert!((ms.resists.fire - 25.0).abs() < 1e-4);
    assert!(ms.armor_rating_bonus.abs() < 1e-4);

    let sword = EnchantmentDef {
        form_id: FormId(102),
        edid: "SwordFlame".into(),
        enchantment_type: EnchantmentType::Weapon,
        charge_amount: 100,
        enchant_cost: 60,
        flags: 0,
        effects: vec![EffectItemDef {
            effect_sig: *b"FIDG",
            magnitude: 20,
            area: 0,
            duration: 1,
            delivery: CastDelivery::OnTouch,
            actor_value: -1,
        }],
    };
    let mut charge = 100.0;
    let caster = EffectActorSnapshot::default();
    let target = EffectActorSnapshot::default();
    let s1 = ms
        .strike_with_enchanted_weapon(&sword, &mut charge, &data, &caster, &target)
        .expect("first strike");
    assert!((s1.remaining_charge - 40.0).abs() < 1e-4);
    assert!(matches!(
        ms.strike_with_enchanted_weapon(&sword, &mut charge, &data, &caster, &target),
        Err(CastError::InsufficientCharge { needed: 60, have: 40 })
    ));

    // Recharge via Varla Stone and Azura's Star.
    let mut items = [(charge, 100.0)];
    assert_eq!(use_varla_stone(&mut items), 1);
    assert!((items[0].0 - 100.0).abs() < 1e-4);
}

#[test]
fn m6_and_gap11_to_gap18_uesp_magic_parity() {
    let data = mk_data();

    // Mag 100 Level-25 Illusion / Turn Undead infinite-level exception breaks in armor!
    assert_eq!(mind_control_max_level(100, 1.0), u32::MAX);
    assert_eq!(mind_control_max_level(100, 0.95), 23);
    assert_eq!(mind_control_max_level(100, 0.80), 20);

    // Single-reflect cap & 50% Spell Absorption penalty on reflected spells.
    let mut ms = OblivionMagicState::default();
    let mut ch = OblivionCharacterState { magicka: 0.0, ..Default::default() };
    ms.resists.spell_reflect = 100.0;
    ms.resists.spell_absorb = 100.0;
    let fire = EffectItemDef {
        effect_sig: *b"FIDG",
        magnitude: 40,
        area: 0,
        duration: 1,
        delivery: CastDelivery::OnTarget,
        actor_value: -1,
    };
    let fidg = data.effect_by_sig(*b"FIDG");
    // Already reflected -> cannot reflect again; 100% absorb becomes 50% (roll 0.6 misses absorb!).
    let res_miss = ms.apply_incoming_effect_with_reflection(
        Some(&mut ch),
        FormId(99),
        &fire,
        fidg,
        30.0,
        false,
        true,
        0.01,
        0.60,
    );
    assert!(matches!(res_miss, IncomingEffectOutcome::Applied { .. }));
    // Roll 0.40 hits the 50% reflected absorb chance and restores Base Magicka Cost (30).
    let res_hit = ms.apply_incoming_effect_with_reflection(
        Some(&mut ch),
        FormId(99),
        &fire,
        fidg,
        30.0,
        false,
        true,
        0.01,
        0.40,
    );
    assert!(matches!(res_hit, IncomingEffectOutcome::Absorbed { magicka_restored } if (magicka_restored - 30.0).abs() < 1e-4));

    // Resist Magic exempts Elemental & Paralyze poisons + no_murder_bounty == true.
    let mut p_ms = OblivionMagicState::default();
    let fire_poison = PotionDef {
        form_id: FormId(701),
        edid: "FirePoison".into(),
        name: "Fire Poison".into(),
        weight: 0.1,
        value: 20,
        flags: 0,
        model_path: String::new(),
        icon_path: String::new(),
        effects: vec![fire],
    };
    assert!(p_ms.apply_weapon_poison(&fire_poison, &data));
    let mut target = EffectActorSnapshot::default();
    target.resists.magic = 100.0; // 100% Resist Magic must NOT block Fire poison!
    let p_hit = p_ms
        .consume_poison_hit(&data, &EffectActorSnapshot::default(), &target)
        .expect("poison hit");
    assert!(p_hit.no_murder_bounty);
    assert!(!p_hit.resisted_all);
    assert!(p_hit.outcomes[0].target_health_delta < -39.0);

    // Temporary FortifyHealth raises max_health_delta, DrainHealth is temporary,
    // AbsorbAttribute & AbsorbSkill grant positive caster deltas.
    let fohe = execute_effect(
        &EffectItemDef { effect_sig: *b"FOHE", magnitude: 50, area: 0, duration: 10, delivery: CastDelivery::OnSelf, actor_value: -1 },
        &data,
        &EffectActorSnapshot::default(),
        &EffectActorSnapshot::default(),
        1.0,
    );
    assert!(fohe.is_temporary_modifier);
    assert!((fohe.max_health_delta - 50.0).abs() < 1e-5);
    assert!((fohe.target_health_delta - 50.0).abs() < 1e-5);

    let abat = execute_effect(
        &EffectItemDef { effect_sig: *b"ABAT", magnitude: 15, area: 0, duration: 10, delivery: CastDelivery::OnTouch, actor_value: 0 },
        &data,
        &EffectActorSnapshot::default(),
        &EffectActorSnapshot::default(),
        1.0,
    );
    assert!(abat.is_temporary_modifier);
    assert_eq!(abat.attribute_deltas, vec![(OblivionAttribute::Strength, -15.0)]);
    assert_eq!(abat.caster_attribute_deltas, vec![(OblivionAttribute::Strength, 15.0)]);

    // Bound weapon vanishes on sheathe, and Dispel uses 5*mag cost cap & excludes Potions/Diseases.
    let mut d_ms = OblivionMagicState::default();
    d_ms.conjure_bound_item(BoundSlot::Weapon, FormId(0xB1), FormId(0xB0), 30.0);
    assert!(d_ms.vanish_bound_weapon_on_sheathe().is_some());
    assert!(d_ms.bound_items.is_empty());

    d_ms.add_or_refresh_effect_detailed(
        FormId(1), *b"SHLD", MagicSchool::Alteration, 20.0, 30.0, false, false, -1,
        40.0, ActiveEffectSourceKind::Spell, ActiveEffectRevert::default(),
    );
    d_ms.add_or_refresh_effect_detailed(
        FormId(2), *b"SHLD", MagicSchool::Alteration, 20.0, 30.0, false, false, -1,
        100.0, ActiveEffectSourceKind::Spell, ActiveEffectRevert::default(),
    );
    d_ms.add_or_refresh_effect_detailed(
        FormId(3), *b"DGHE", MagicSchool::Destruction, 5.0, 30.0, false, true, -1,
        10.0, ActiveEffectSourceKind::Disease, ActiveEffectRevert::default(),
    );
    // Dispel 10 -> cost cap 50 -> removes 40-cost Spell only; leaves 100-cost Spell and Disease!
    assert_eq!(d_ms.dispel(10.0, None), 1);
    assert_eq!(d_ms.active_effects.len(), 2);

    // Prefer an eligible single-use gem over a reusable gem.
    let mut gems = vec![
        InventorySoulGem { form_id: FormId(1), capacity: SoulLevel::Grand, soul: SoulLevel::None, is_black: false, is_reusable: true },
        InventorySoulGem { form_id: FormId(2), capacity: SoulLevel::Grand, soul: SoulLevel::None, is_black: true, is_reusable: false },
    ];
    let cap = capture_soul(&mut gems, SoulLevel::Grand, false, true);
    assert_eq!(cap, SoulTrapResult::Captured { gem_index: 1, soul: SoulLevel::Grand, gem_form_id: FormId(2) });

    // Invisibility breaks on actions except Z-grab, Feather caps at carried weight.
    let mut i_ms = OblivionMagicState { invisible: true, ..Default::default() };
    assert!(!i_ms.break_invisibility_on_action(true));
    assert!(i_ms.invisible);
    assert!(i_ms.break_invisibility_on_action(false));
    assert!(!i_ms.invisible);
    assert!((apply_feather_capped(30.0, 100.0) - 30.0).abs() < 1e-5);
}

#[test]
fn w15_b17_1_gmst_potion_cap_above_four_and_preview_alchemy_zero_xp() {
    let data = mk_data();
    let mut ms = OblivionMagicState::default();
    let make_pot = |id| PotionDef {
        form_id: FormId(id),
        edid: format!("TestPot{id}"),
        name: "Test Potion".to_owned(),
        model_path: String::new(),
        icon_path: String::new(),
        weight: 0.5,
        value: 10,
        flags: 0,
        effects: vec![EffectItemDef {
            effect_sig: *b"REHE",
            magnitude: 5,
            area: 0,
            duration: 30,
            delivery: CastDelivery::OnSelf,
            actor_value: 0,
        }],
    };
    // A cap above 4 (e.g. GMST override = 6) must allow 6 active potions and reject the 7th.
    for i in 1..=6 {
        assert!(ms.drink_potion_with_cap(&make_pot(0x900 + i), &data, 6).is_ok());
    }
    assert_eq!(ms.active_potions.len(), 6);
    assert!(matches!(
        ms.drink_potion_with_cap(&make_pot(0x907), &data, 6),
        Err(PotionError::PotionCapReached { active: 6, max: 6 })
    ));

    // Zero Alchemy XP on preview / rejected brew.
    let ch = OblivionCharacterState::default();
    let before_xp = ch.skill_xp[OblivionSkill::Alchemy.index()];
    let ing_a = IngredientDef {
        form_id: FormId(1),
        edid: "IngA".to_owned(),
        name: "IngA".to_owned(),
        weight: 0.1,
        value: 1,
        flags: 0,
        effects: vec![EffectItemDef {
            effect_sig: *b"REHE",
            magnitude: 1,
            area: 0,
            duration: 1,
            delivery: CastDelivery::OnSelf,
            actor_value: 0,
        }],
    };
    let ing_b = ing_a.clone();
    let loadout = ApparatusLoadout {
        mortar_and_pestle: Some(0.5),
        ..Default::default()
    };
    let preview = preview_craft_alchemy(&ch, &[&ing_a, &ing_b], &loadout, &data);
    assert!(preview.is_ok());
    assert_eq!(ch.skill_xp[OblivionSkill::Alchemy.index()], before_xp);
}

fn synth_sub(sig: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + data.len());
    out.extend_from_slice(sig);
    out.extend_from_slice(&(data.len() as u16).to_le_bytes());
    out.extend_from_slice(data);
    out
}

fn synth_rec(sig: &[u8; 4], fid: u32, flags: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(sig);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&fid.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(payload);
    out
}

fn synth_grup(label: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"GRUP");
    out.extend_from_slice(&(20 + body.len() as u32).to_le_bytes());
    out.extend_from_slice(label);
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(body);
    out
}

fn synth_tes4_plugin(name: &str, masters: &[&str], groups: &[Vec<u8>]) -> fnv_esm::Plugin {
    let mut hedr = Vec::new();
    hedr.extend_from_slice(&1.0f32.to_le_bytes());
    hedr.extend_from_slice(&0i32.to_le_bytes());
    hedr.extend_from_slice(&0x800u32.to_le_bytes());
    let mut payload = synth_sub(b"HEDR", &hedr);
    for m in masters {
        let mut s = m.as_bytes().to_vec();
        s.push(0);
        payload.extend_from_slice(&synth_sub(b"MAST", &s));
        payload.extend_from_slice(&synth_sub(b"DATA", &0u64.to_le_bytes()));
    }
    let mut bytes = synth_rec(b"TES4", 0, 1, &payload);
    for g in groups {
        bytes.extend_from_slice(g);
    }
    fnv_esm::Plugin::parse(&bytes, name.into()).expect("parse synthetic tes4 plugin")
}

fn synth_spit(spell_type: u32) -> Vec<u8> {
    let mut b = vec![0u8; 16];
    b[0..4].copy_from_slice(&spell_type.to_le_bytes());
    synth_sub(b"SPIT", &b)
}

fn synth_efit(sig: &[u8; 4], mag: u32, av: i32) -> Vec<u8> {
    let mut b = vec![0u8; 24];
    b[0..4].copy_from_slice(sig);
    b[4..8].copy_from_slice(&mag.to_le_bytes());
    b[20..24].copy_from_slice(&av.to_le_bytes());
    synth_sub(b"EFIT", &b)
}

#[test]
fn origin_profiles_resolve_from_winning_records_across_all_controls() {
    let ability_a = 0x0000_2001u32;
    let active_spell = 0x0000_2002u32;
    let ability_b = 0x0000_2003u32;
    let race_id = 0x0000_3001u32;
    let race_translated_id = 0x0000_3002u32;
    let sign_id = 0x0000_4001u32;
    let mod_ability = 0x0100_2004u32;
    let mod_race = 0x0100_3004u32;

    let base_spel = synth_grup(
        b"SPEL",
        &[
            synth_rec(
                b"SPEL",
                ability_a,
                0,
                &[
                    synth_sub(b"EDID", b"SynthPassiveOne\0"),
                    synth_spit(4),
                    synth_efit(b"FOSP", 60, -1),
                    synth_efit(b"FOMM", 11, -1),
                    synth_efit(b"ABSP", 17, -1),
                    synth_efit(b"RSFI", 30, -1),
                    synth_efit(b"WABR", 1, -1),
                    synth_efit(b"FOAT", 5, 0), // Strength
                ]
                .concat(),
            ),
            // Non-ability spell (type 0): appears in spell_ids, contributes ZERO passive bonus.
            synth_rec(
                b"SPEL",
                active_spell,
                0,
                &[
                    synth_sub(b"EDID", b"SynthActiveSpell\0"),
                    synth_spit(0),
                    synth_efit(b"FOSP", 999, -1),
                ]
                .concat(),
            ),
            synth_rec(
                b"SPEL",
                ability_b,
                0,
                &[
                    synth_sub(b"EDID", b"SynthSignPassive\0"),
                    synth_spit(4),
                    synth_efit(b"SABS", 25, -1),
                    synth_efit(b"STMA", 1, -1),
                ]
                .concat(),
            ),
        ]
        .concat(),
    );
    let base_race = synth_grup(
        b"RACE",
        &[
            synth_rec(
                b"RACE",
                race_id,
                0,
                &[
                    synth_sub(b"EDID", b"SynthLineageA\0"),
                    synth_sub(b"FULL", b"Lineage Alpha\0"),
                    synth_sub(b"SPLO", &ability_a.to_le_bytes()),
                    synth_sub(b"SPLO", &active_spell.to_le_bytes()),
                ]
                .concat(),
            ),
            synth_rec(
                b"RACE",
                race_translated_id,
                0,
                &[
                    synth_sub(b"EDID", b"OrigineTraduite\0"),
                    synth_sub(b"FULL", b"Peuple du Nord\0"),
                    synth_sub(b"SPLO", &ability_a.to_le_bytes()),
                    synth_sub(b"SPLO", &active_spell.to_le_bytes()),
                ]
                .concat(),
            ),
        ]
        .concat(),
    );
    let base_bsgn = synth_grup(
        b"BSGN",
        &synth_rec(
            b"BSGN",
            sign_id,
            0,
            &[
                synth_sub(b"EDID", b"SynthStarSign\0"),
                synth_sub(b"SPLO", &ability_b.to_le_bytes()),
            ]
            .concat(),
        ),
    );
    // Winning override plugin alters `ability_a` FOSP 60 -> 20 and drops `WABR`,
    // and adds remapped mod-slot `0x01xxxxxx` race + ability.
    let ov_spel = synth_grup(
        b"SPEL",
        &[
            synth_rec(
                b"SPEL",
                ability_a,
                0,
                &[
                    synth_sub(b"EDID", b"SynthPassiveOne\0"),
                    synth_spit(4),
                    synth_efit(b"FOSP", 20, -1),
                    synth_efit(b"RSFI", 30, -1),
                ]
                .concat(),
            ),
            synth_rec(
                b"SPEL",
                mod_ability,
                0,
                &[
                    synth_sub(b"EDID", b"ModPassive\0"),
                    synth_spit(4),
                    synth_efit(b"RSFR", 40, -1),
                ]
                .concat(),
            ),
        ]
        .concat(),
    );
    let ov_race = synth_grup(
        b"RACE",
        &synth_rec(
            b"RACE",
            mod_race,
            0,
            &[
                synth_sub(b"EDID", b"ModLineage\0"),
                synth_sub(b"SPLO", &mod_ability.to_le_bytes()),
            ]
            .concat(),
        ),
    );

    let p_base = [synth_tes4_plugin("Base.esm", &[], &[base_spel.clone(), base_race.clone(), base_bsgn.clone()])];
    let lo_base = fnv_esm::LoadOrder::new(&p_base).expect("base lo");

    // Control 1 & 2: Base resolution + translated/renamed identity match identically.
    let prof_a = resolve_origin_profile_from_load_order(&lo_base, FormId(race_id)).expect("race profile");
    let prof_t = resolve_origin_profile_from_load_order(&lo_base, FormId(race_translated_id)).expect("translated race");
    assert_eq!(prof_a, prof_t);
    assert!((prof_a.magicka_bonus - 60.0).abs() < 1e-4, "non-ability FOSP 999 must not leak");
    assert!((prof_a.resist_fire - 30.0).abs() < 1e-4);
    assert!(prof_a.water_breathing);
    assert_eq!(prof_a.attribute_bonuses, vec![(OblivionAttribute::Strength, 5)]);
    assert_eq!(prof_a.spell_ids, vec![FormId(ability_a), FormId(active_spell)]);

    // Control 1 idempotence & reversion via apply_origin_from_load_order.
    let mut ch = OblivionCharacterState::default();
    let base_str = ch.attribute(OblivionAttribute::Strength);
    let mut ms = OblivionMagicState::default();
    ms.apply_origin_from_load_order(&mut ch, &lo_base, Some(FormId(race_id)), Some(FormId(sign_id)));
    ch.magicka = 13.;
    let ch_once = ch.clone();
    let ms_once = ms.clone();
    ms.apply_origin_from_load_order(&mut ch, &lo_base, Some(FormId(race_id)), Some(FormId(sign_id)));
    assert_eq!(ch, ch_once);
    assert_eq!(ms, ms_once);
    assert_eq!(ch.attribute(OblivionAttribute::Strength), base_str + 5);
    assert!(ms.water_breathing && ms.stunted_magicka);
    assert!((ms.resists.spell_absorb - 25.0).abs() < 1e-4);

    // Control 3 & 4: Winning override + remapped mod-slot FormIDs.
    let p_ov = [
        synth_tes4_plugin("Base.esm", &[], &[base_spel, base_race, base_bsgn]),
        synth_tes4_plugin("Patch.esp", &["Base.esm"], &[ov_spel, ov_race]),
    ];
    let lo_ov = fnv_esm::LoadOrder::new(&p_ov).expect("override lo");
    ms.apply_origin_from_load_order(&mut ch, &lo_ov, Some(FormId(race_id)), None);
    assert!((ch.magicka_bonus - 20.0).abs() < 1e-4, "winning override must lower FOSP 60 -> 20");
    assert!(!ms.water_breathing && !ms.stunted_magicka, "removed WABR and cleared sign must revert");
    assert_eq!(ch.attribute(OblivionAttribute::Strength), base_str, "removed FOAT must revert");
    let prof_mod = resolve_origin_profile_from_load_order(&lo_ov, FormId(mod_race)).expect("mod race");
    assert!((prof_mod.resist_frost - 40.0).abs() < 1e-4);
    assert_eq!(prof_mod.spell_ids, vec![FormId(mod_ability)]);

    // Control 5: Absent RACE/BSGN returns None and applies zero invented bonuses.
    assert!(resolve_origin_profile_from_load_order(&lo_ov, FormId(0x00FE_DEAD)).is_none());
    ms.apply_origin_from_load_order(&mut ch, &lo_ov, Some(FormId(0x00FE_DEAD)), None);
    assert!((ch.magicka_bonus - 0.0).abs() < 1e-4);
    assert!((ms.resists.fire - 0.0).abs() < 1e-4);

    // Serializing the resolved profile preserves the winning contributions.
    let json = serde_json::to_string(&prof_a).expect("serialize origin");
    let roundtrip: LoadedOriginProfile = serde_json::from_str(&json).expect("deserialize origin");
    assert_eq!(roundtrip, prof_a);
}

#[test]
fn alchemy_spellmaking_and_enchanting_use_explicit_gmst_multipliers_and_serde_defaults() {
    let data = mk_data();
    let mut ch = OblivionCharacterState::default();
    ch.skills[OblivionSkill::Alchemy.index()] = 40;
    ch.skills[OblivionSkill::Destruction.index()] = 30;
    ch.attributes[OblivionAttribute::Luck.index()] = 50;

    // Control 6: Custom synthetic alchemy with explicit fPotionGoldValueMult.
    let herb_a = IngredientDef {
        form_id: FormId(0x7001),
        edid: "SynthMoss".into(),
        name: "Blue Moss".into(),
        weight: 0.2,
        value: 2,
        flags: 0,
        effects: vec![EffectItemDef {
            effect_sig: *b"REHE",
            magnitude: 1,
            area: 0,
            duration: 1,
            delivery: CastDelivery::OnSelf,
            actor_value: 0,
        }],
    };
    let herb_b = IngredientDef {
        form_id: FormId(0x7002),
        edid: "SynthRoot".into(),
        name: "Dry Root".into(),
        weight: 0.6,
        value: 3,
        flags: 0,
        ..herb_a.clone()
    };
    let loadout = ApparatusLoadout {
        mortar_and_pestle: Some(0.5),
        ..Default::default()
    };
    let brewed_low = preview_craft_alchemy_with_gmst(&ch, &[&herb_a, &herb_b], &loadout, &data, 0.25)
        .expect("brew with 0.25 mult");
    let brewed_high = preview_craft_alchemy_with_gmst(&ch, &[&herb_a, &herb_b], &loadout, &data, 1.0)
        .expect("brew with 1.0 mult");
    assert!((brewed_low.weight - 0.4).abs() < 1e-4, "weight must average ingredient weights");
    assert!(brewed_high.value > brewed_low.value, "explicit fPotionGoldValueMult must scale value");

    // Legacy serde without `weight` defaults to 0.5 [design].
    let legacy_brew = serde_json::json!({
        "kind": "Potion",
        "effects": [],
        "value": 5,
        "xp_awarded": 0.0,
        "skill_levels_gained": 0
    });
    let parsed_brew: CraftedAlchemyItem = serde_json::from_value(legacy_brew).expect("legacy brew serde");
    assert!((parsed_brew.weight - 0.5).abs() < 1e-4);

    // Custom spellmaking with explicit fSpellmakingGoldMult and absent MGEF rejection.
    let mut known = BTreeSet::new();
    known.insert(*b"FIDG");
    let eff_target = EffectItemDef {
        effect_sig: *b"FIDG",
        magnitude: 10,
        area: 0,
        duration: 1,
        delivery: CastDelivery::OnTarget,
        actor_value: -1,
    };
    let custom_spell = create_custom_spell_for_caster_with_gmst(
        true,
        &known,
        "SynthBolt".into(),
        vec![eff_target],
        &data,
        Some(&ch),
        4.0,
    )
    .expect("custom spell");
    let as_def = SpellDef {
        form_id: FormId(0x7010),
        edid: "SynthBolt".into(),
        name: "SynthBolt".into(),
        spell_type: SpellType::Spell,
        cost: custom_spell.base_cost.round() as u32,
        mastery: custom_spell.required_mastery,
        flags: 0,
        effects: custom_spell.effects.clone(),
    };
    // Independent reference for the synthetic target effect and specified caster.
    let expected_cast = (7.5 * 10_f32.powf(1.28) * 0.1 * 1.5 * (1.4 - 0.012 * 30.)).floor() as u32;
    assert_eq!(actual_spell_casting_cost(&as_def, &data, &ch), expected_cast as f32);
    assert_eq!(custom_spell.casting_cost, expected_cast);
    assert_eq!(custom_spell.gold_cost, expected_cast.saturating_mul(4).max(1));

    assert_eq!(
        create_custom_spell_for_caster_with_gmst(
            true,
            &known,
            "Missing".into(),
            vec![EffectItemDef { effect_sig: *b"NOPE", ..eff_target }],
            &data,
            Some(&ch),
            3.0,
        ),
        Err(SpellmakingError::UnknownEffect)
    );

    // Legacy CreatedSpell serde without `casting_cost` defaults to 0.
    let legacy_spell = serde_json::json!({
        "name": "Legacy",
        "effects": [],
        "base_cost": 10.0,
        "gold_cost": 30,
        "dominant_school": "Destruction",
        "required_mastery": "Novice"
    });
    let parsed_spell: CreatedSpell = serde_json::from_value(legacy_spell).expect("legacy spell serde");
    assert_eq!(parsed_spell.casting_cost, 0);

    // Enchanting normalizes Weapon -> OnTouch and Apparel -> OnSelf and honors explicit mult.
    let wep = enchant_item_with_gmst(
        true,
        EnchantTarget::Weapon,
        &EnchantSource::SoulGem(SoulLevel::Grand),
        "SynthEdge".into(),
        vec![eff_target],
        &data,
        5.0,
    )
    .expect("weapon enchant");
    assert_eq!(wep.effects[0].delivery, CastDelivery::OnTouch);
    let app = enchant_item_with_gmst(
        true,
        EnchantTarget::Apparel,
        &EnchantSource::SoulGem(SoulLevel::Grand),
        "SynthBand".into(),
        vec![eff_target],
        &data,
        5.0,
    )
    .expect("apparel enchant");
    assert_eq!(app.effects[0].delivery, CastDelivery::OnSelf);
    assert_eq!(wep.gold_cost, (wep.cost_per_use * 5.0).round().max(1.0) as u32);
}
#[test]
fn origin_links_are_unique_reversible_and_do_not_refill() {
    let spell = 7011u32;
    let race = FormId(7012);
    let link = synth_sub(b"SPLO", &spell.to_le_bytes());
    let base = || {
        synth_tes4_plugin(
            "Start.esm",
            &[],
            &[
                synth_grup(
                    b"RACE",
                    &synth_rec(b"RACE", race.0, 0, &[link.clone(), link.clone()].concat()),
                ),
                synth_grup(
                    b"SPEL",
                    &synth_rec(
                        b"SPEL",
                        spell,
                        0,
                        &[
                            synth_spit(4),
                            synth_efit(b"RSFI", 13, -1),
                            synth_efit(b"FOSP", 21, -1),
                            synth_efit(b"FOAT", 3, 1),
                        ]
                        .concat(),
                    ),
                ),
            ],
        )
    };
    let plugins = [base()];
    let lo = fnv_esm::LoadOrder::new(&plugins).unwrap();
    let p = resolve_origin_profile_from_load_order(&lo, race).unwrap();
    assert_eq!(p.spell_ids, [FormId(spell)]);
    assert_eq!(p.resist_fire, 13.);
    let mut ch = OblivionCharacterState::default();
    let mut state = OblivionMagicState::default();
    ch.magicka = 9.;
    state.apply_origin_profiles(&mut ch, None, None, None, None);
    assert_eq!(ch.magicka, 9.);
    let initial = ch.clone();
    state.apply_origin_from_load_order(&mut ch, &lo, Some(race), None);
    assert_eq!(ch.magicka_bonus, initial.magicka_bonus + 21.);
    assert_eq!(ch.magicka, 9.);
    ch.magicka = ch.max_magicka() - 2.;
    let spent = ch.magicka;
    state.apply_origin_from_load_order(&mut ch, &lo, Some(race), None);
    assert_eq!(ch.magicka, spent);
    ch.magicka = 7.;
    let save = serde_json::to_vec(&(ch, state)).unwrap();
    for (kind, id, flags) in [(b"RACE", race.0, 0), (b"RACE", race.0, 32), (b"SPEL", spell, 32)] {
        let patch = synth_tes4_plugin(
            "Change.esp",
            &["Start.esm"],
            &[synth_grup(
                kind,
                &synth_rec(kind, id, flags, &synth_sub(b"EDID", b"Changed\0")),
            )],
        );
        let order = [base(), patch];
        let changed = fnv_esm::LoadOrder::new(&order).unwrap();
        let (mut c, mut m): (OblivionCharacterState, OblivionMagicState) = serde_json::from_slice(&save).unwrap();
        m.apply_origin_from_load_order(&mut c, &changed, Some(race), None);
        assert_eq!(c.magicka, 7.);
        assert_eq!(c.magicka_bonus, initial.magicka_bonus);
        assert_eq!(c.attributes, initial.attributes);
        assert_eq!(m.resists.fire, 0.);
        m.apply_origin_from_load_order(&mut c, &changed, None, None);
        assert_eq!(c.magicka, 7.);
    }
}
#[test]
fn spent_magicka_survives_reapplication_and_absence() {
    let mut state = OblivionMagicState::default();
    let mut c = OblivionCharacterState::default();
    let p = LoadedOriginProfile {
        magicka_bonus: 33.,
        ..Default::default()
    };
    state.apply_origin_profiles(&mut c, None, Some(&p), None, None);
    c.magicka = 11.;
    state.apply_origin_profiles(&mut c, None, Some(&p), None, None);
    assert_eq!(c.magicka, 11.);
    state.apply_origin_profiles(&mut c, None, None, None, None);
    assert_eq!(c.magicka, 11.);
    c.magicka = 9999.;
    state.apply_origin_profiles(&mut c, None, None, None, None);
    assert_eq!(c.magicka, c.max_magicka());
}
fn test_bolt() -> EffectItemDef {
    EffectItemDef {
        effect_sig: *b"FIDG",
        magnitude: 1,
        area: 0,
        duration: 4,
        delivery: CastDelivery::OnTarget,
        actor_value: -1,
    }
}
#[test]
fn fixed_zero_fixed_positive_and_auto_cost() {
    let data = mk_data();
    let mut spell = SpellDef {
        form_id: FormId(7020),
        edid: String::new(),
        name: String::new(),
        spell_type: SpellType::Spell,
        cost: 0,
        mastery: crate::rpg::MasteryTier::Novice,
        flags: SPEL_FLAG_NO_AUTO_CALC,
        effects: vec![test_bolt()],
    };
    let mut ch = OblivionCharacterState::default();
    assert_eq!(spell_dominant_school_and_base_cost(&spell, &data).1, 0.);
    ch.magicka = 0.;
    cast_spell(&mut ch, &spell, &data, 1., true).unwrap();
    assert_eq!(ch.magicka, 0.);
    spell.cost = 19;
    assert_eq!(spell_dominant_school_and_base_cost(&spell, &data).1, 19.);
    spell.flags = 0;
    assert_eq!(spell_dominant_school_and_base_cost(&spell, &data).1, 4.5);
}
#[test]
fn wrapper_prices_keep_base_cost_and_delivery() {
    let data = mk_data();
    let effect = test_bolt();
    let spell = create_custom_spell(
        true,
        &BTreeSet::from([effect.effect_sig]),
        "Pulse".into(),
        vec![effect],
        &data,
    )
    .unwrap();
    assert_eq!(spell.gold_cost, 14);
    let weapon = enchant_item(
        true,
        EnchantTarget::Weapon,
        &EnchantSource::SoulGem(SoulLevel::Grand),
        "Arc".into(),
        vec![effect],
        &data,
    )
    .unwrap();
    assert_eq!(weapon.effects, [effect]);
    assert_eq!(weapon.cost_per_use, 4.5);
    assert_eq!(weapon.gold_cost, 45);
}
fn herbs() -> [IngredientDef; 2] {
    [7111, 7112].map(|id| IngredientDef {
        form_id: FormId(id),
        edid: String::new(),
        name: String::new(),
        weight: 0.7,
        value: 2,
        flags: 0,
        effects: vec![EffectItemDef {
            effect_sig: *b"REHE",
            ..test_bolt()
        }],
    })
}
#[test]
fn preview_matches_committed_recipe_and_tracks_skill() {
    let [a, b] = herbs();
    let data = mk_data();
    let kit = ApparatusLoadout {
        mortar_and_pestle: Some(0.5),
        ..Default::default()
    };
    let mut ch = OblivionCharacterState::default();
    ch.skills[OblivionSkill::Alchemy.index()] = 40;
    ch.attributes[OblivionAttribute::Luck.index()] = 50;
    let preview = preview_craft_alchemy(&ch, &[&a, &b], &kit, &data).unwrap();
    assert_eq!(preview.value, 46);
    let item = craft_alchemy(&mut ch, &[&a, &b], &kit, &data).unwrap();
    assert_eq!(item.value, preview.value);
    assert_eq!(item.effects, preview.effects);
    ch.skills[OblivionSkill::Alchemy.index()] = 70;
    assert!(preview_craft_alchemy(&ch, &[&a, &b], &kit, &data).unwrap().value > item.value);
}
#[test]
fn unknown_effect_cannot_be_brewed() {
    let [a, b] = herbs();
    let mut c = OblivionCharacterState::default();
    let before = c.clone();
    let kit = ApparatusLoadout {
        mortar_and_pestle: Some(0.5),
        ..Default::default()
    };
    let missing = OblivionMagicData::default();
    assert!(preview_craft_alchemy_with_gmst(&c, &[&a, &b], &kit, &missing, 3.).is_err());
    assert!(craft_alchemy(&mut c, &[&a, &b], &kit, &missing).is_err());
    assert_eq!(c, before);
}
/// [observed: original 2006 GOG GOTY Deluxe v1.2.0416 Oblivion.esm]
/// Set NVF_OBLIVION_DATA to the installation and run
/// cargo nextest run --locked -p fnv-oblivion installed_origin_totals
/// to independently join RACE/BSGN SPLO with SPEL SPIT and EFIT via fnv_esm.
#[test]
fn installed_origin_totals() {
    let Some(root) = std::env::var_os("NVF_OBLIVION_DATA") else {
        return;
    };
    let root = std::path::PathBuf::from(root);
    let file = if root.join("Data").is_dir() {
        root.join("Data")
    } else {
        root
    }
    .join("Oblivion.esm");
    if !file.is_file() {
        return;
    }
    let plugins = [fnv_esm::Plugin::parse(&std::fs::read(file).unwrap(), "Oblivion.esm".into()).unwrap()];
    let lo = fnv_esm::LoadOrder::new(&plugins).unwrap();
    let mut totals = [0u32; 2];
    for (&id, defs) in &lo.index {
        let winner = defs.last().unwrap();
        let record = lo.records[winner.plugin as usize][winner.ordinal as usize];
        if !matches!(&record.header.sig, b"RACE" | b"BSGN")
            || record.header.flags & fnv_esm::raw::record_flags::DELETED != 0
        {
            continue;
        }
        let mut sums = [0.; 2];
        let mut seen = BTreeSet::new();
        for link in record.subrecords().unwrap().iter().filter(|s| &s.sig == b"SPLO") {
            let raw = u32::from_le_bytes(link.data.as_slice().try_into().unwrap());
            let Some(spell) = lo.to_global(winner.plugin as usize, raw) else {
                continue;
            };
            if !seen.insert(spell) {
                continue;
            }
            let Some((_, r)) = lo.winner(spell) else { continue };
            if r.header.flags & fnv_esm::raw::record_flags::DELETED != 0 {
                continue;
            }
            let Ok(def) = SpellDef::from_record(FormId(spell), r) else {
                continue;
            };
            if def.spell_type != SpellType::Ability {
                continue;
            }
            for e in def.effects {
                let k = match &e.effect_sig {
                    b"FOSP" => 0,
                    b"SABS" => 1,
                    _ => continue,
                };
                sums[k] += e.magnitude as f32;
                totals[k] += 1;
            }
        }
        let p = resolve_origin_profile_from_load_order(&lo, FormId(id)).unwrap();
        assert_eq!([p.magicka_bonus, p.spell_absorb], sums);
    }
    assert!(totals.iter().all(|&n| n > 0));
    eprintln!(
        "Ability links: {} flat magicka, {} spell absorption",
        totals[0], totals[1]
    );
}
#[test]
fn winning_settings_drive_recipes_and_projectile_speed() {
    use crate::gmst::{GmstValue, OblivionGmstTable};
    let plugin = |name: &str, masters: &[&str], values: [f32; 4]| {
        let mut records = Vec::new();
        for (i, (key, value)) in [
            "fPotionGoldValueMult",
            "fSpellmakingGoldMult",
            "fEnchantmentGoldMult",
            "fMagicProjectileBaseSpeed",
        ]
        .into_iter()
        .zip(values)
        .enumerate()
        {
            let mut name = key.as_bytes().to_vec();
            name.push(0);
            let body = [synth_sub(b"EDID", &name), synth_sub(b"DATA", &value.to_le_bytes())].concat();
            records.extend(synth_rec(b"GMST", 8100 + i as u32, 0, &body));
        }
        synth_tes4_plugin(name, masters, &[synth_grup(b"GMST", &records)])
    };
    let plugins = [
        plugin("Terms.esm", &[], [1., 2., 3., 300.]),
        plugin("Revised.esp", &["Terms.esm"], [2., 7., 9., 470.]),
    ];
    let data = mk_data();
    let mut caster = OblivionCharacterState::default();
    caster.attributes[OblivionAttribute::Luck.index()] = 50;
    caster.skills[OblivionSkill::Alchemy.index()] = 40;
    caster.skills[OblivionSkill::Destruction.index()] = 50;
    let [a, b] = herbs();
    let kit = ApparatusLoadout {
        mortar_and_pestle: Some(0.5),
        ..Default::default()
    };
    let bolt = test_bolt();
    let mut def = data.effect_by_sig(bolt.effect_sig).unwrap().clone();
    def.projectile_speed = 1.5;
    // Live `resolve_delivery` uses positive MGEF projectile_speed directly (not * 1000).
    let mut raw_fast = def.clone();
    raw_fast.projectile_speed = 800.0;
    assert_eq!(resolve_delivery(&bolt, Some(&raw_fast), false).projectile_speed, 800.0);

    for (count, expected) in [(1, (40, 6, 9, 450.)), (2, (80, 21, 27, 705.))] {
        let order = fnv_esm::LoadOrder::new(&plugins[..count]).unwrap();
        let settings = OblivionGmstTable::load_from_load_order(&order).unwrap();
        let brew = preview_craft_alchemy_with_gmst(
            &caster,
            &[&a, &b],
            &kit,
            &data,
            settings.get_float("fPotionGoldValueMult").unwrap(),
        )
        .unwrap();
        let spell = create_custom_spell_for_caster_with_gmst(
            true,
            &BTreeSet::from([bolt.effect_sig]),
            "Pulse".into(),
            vec![bolt],
            &data,
            Some(&caster),
            settings.get_float("fSpellmakingGoldMult").unwrap(),
        )
        .unwrap();
        let enchant = enchant_item_with_gmst(
            true,
            EnchantTarget::Weapon,
            &EnchantSource::SoulGem(SoulLevel::Grand),
            "Spark".into(),
            vec![bolt],
            &data,
            settings.get_float("fEnchantmentGoldMult").unwrap(),
        )
        .unwrap();
        let delivery = resolve_delivery_with_gmst(&bolt, Some(&def), false, Some(&settings));
        assert_eq!(
            (
                brew.value,
                spell.gold_cost,
                enchant.gold_cost,
                delivery.projectile_speed
            ),
            expected
        );
    }
    let mut bad = OblivionGmstTable::default();
    bad.set_override("fMagicProjectileBaseSpeed", GmstValue::Float(f32::NAN));
    assert_eq!(
        resolve_delivery_with_gmst(&bolt, Some(&def), false, Some(&bad)).projectile_speed,
        DEFAULT_PROJECTILE_SPEED * 1.5
    );
    assert_eq!(
        resolve_delivery(&bolt, None, false).projectile_speed,
        DEFAULT_PROJECTILE_SPEED
    );
    let touch = EffectItemDef {
        delivery: CastDelivery::OnTouch,
        ..bolt
    };
    assert_eq!(
        resolve_delivery_with_gmst(&touch, Some(&def), false, Some(&bad)).projectile_speed,
        0.
    );
}

#[test]
fn unresolved_effect_falls_back_to_record_spell_cost() {
    let data = mk_data();
    let known = test_bolt();
    let mut unknown = test_bolt();
    unknown.effect_sig = *b"XXXX";
    let spell = SpellDef {
        form_id: FormId(0x0000_9911),
        edid: "Mixed".into(),
        name: "Mixed".into(),
        spell_type: SpellType::Spell,
        cost: 42,
        mastery: crate::rpg::MasteryTier::Novice,
        flags: 0, // Auto-Calc enabled
        effects: vec![known, unknown],
    };
    let (_, base_cost) = spell_dominant_school_and_base_cost(&spell, &data);
    assert_eq!(base_cost, 42.0, "missing effect must fall back to stored spell.cost");
}

#[test]
fn preview_and_brew_oblivion_mixture_share_potion_gold_value() {
    use crate::economy_social::{
        brew_oblivion_mixture, AlchemyApparatusKit, AlchemyEffectInput, AlchemyEffectKind,
        ApparatusTier,
    };
    use crate::gmst::{GmstValue, OblivionGmstTable};
    let data = mk_data();
    let [a, b] = herbs();
    let mut state = OblivionCharacterState::default();
    state.attributes[OblivionAttribute::Luck.index()] = 50;
    state.skills[OblivionSkill::Alchemy.index()] = 40;
    let loadout = ApparatusLoadout {
        mortar_and_pestle: Some(0.5),
        ..Default::default()
    };
    let kit = AlchemyApparatusKit {
        mortar: ApparatusTier::Journeyman, // strength 0.5
        calcinator: None,
        alembic: None,
        retort: None,
    };
    let effects = [AlchemyEffectInput {
        base_cost: 10.0, // matches `REHE` in `mk_data()`
        is_positive: true,
        kind: AlchemyEffectKind::Standard,
    }];
    for (mortar_mult, gold_mult, luck_base, luck_mult, skill_bonus, luck) in [
        (0.37, 0.0, -13, 0.27, 0.0, 50),
        (0.37, 2.0, -13, 0.27, 0.0, 50),
        (0.61, 1.5, -13, 0.27, 0.0, 50),
        (0.83, 0.0, -13, 0.27, 0.0, 50),
        // Non-default loaded luck override + non-50 luck + altar bonus must match identically.
        (0.61, 1.5, 7, 0.63, 5.0, 62),
    ] {
        state.attributes[OblivionAttribute::Luck.index()] = luck;
        let mut gmst = OblivionGmstTable::default();
        gmst.set_override("fPotionMortPestleMult", GmstValue::Float(mortar_mult));
        gmst.set_override("fPotionGoldValueMult", GmstValue::Float(gold_mult));
        gmst.set_override("iActorLuckSkillBase", GmstValue::Int(luck_base));
        gmst.set_override("fActorLuckSkillMult", GmstValue::Float(luck_mult));
        let preview = preview_craft_alchemy_with_settings(
            &state,
            &[&a, &b],
            &loadout,
            &data,
            skill_bonus,
            &gmst,
        )
        .unwrap();
        let brewed =
            brew_oblivion_mixture(40, luck, skill_bonus, &kit, &effects, &[1.0, 1.0], &gmst)
                .unwrap();
        assert_eq!(
            preview.value, brewed.gold_value,
            "mismatch for mortar_mult={mortar_mult} gold_mult={gold_mult} luck_base={luck_base} luck_mult={luck_mult}"
        );
        assert_eq!(
            preview.effects[0].magnitude, brewed.effects[0].magnitude as f32,
            "magnitude mismatch for mortar_mult={mortar_mult} luck_base={luck_base} luck_mult={luck_mult}"
        );
        assert_eq!(
            preview.effects[0].duration, brewed.effects[0].duration_secs as f32,
            "duration mismatch for mortar_mult={mortar_mult} luck_base={luck_base} luck_mult={luck_mult}"
        );
        if gold_mult == 0.0 {
            assert_eq!(preview.value, 0);
        }
    }
    // Overriding fMagicCostScale and fPotionMortPestleMult changes brewed strength directly.
    let mut gmst_low = OblivionGmstTable::default();
    gmst_low.set_override("fPotionMortPestleMult", GmstValue::Float(0.25));
    gmst_low.set_override("fMagicCostScale", GmstValue::Float(2.0));
    let mut gmst_high = OblivionGmstTable::default();
    gmst_high.set_override("fPotionMortPestleMult", GmstValue::Float(1.2));
    gmst_high.set_override("fMagicCostScale", GmstValue::Float(0.8));
    let weak = preview_craft_alchemy_with_settings(&state, &[&a, &b], &loadout, &data, 0.0, &gmst_low).unwrap();
    let strong = preview_craft_alchemy_with_settings(&state, &[&a, &b], &loadout, &data, 0.0, &gmst_high).unwrap();
    assert!(
        strong.effects[0].magnitude > weak.effects[0].magnitude
            && strong.effects[0].duration > weak.effects[0].duration,
        "loaded settings overrides must drive alchemy strength: weak={:?}, strong={:?}",
        weak.effects[0],
        strong.effects[0]
    );
    // Single-multiplier wrapper also yields 0 when gold_mult == 0.0.
    let zero_preview = preview_craft_alchemy_with_gmst(&state, &[&a, &b], &loadout, &data, 0.0).unwrap();
    assert_eq!(zero_preview.value, 0);
}

#[test]
fn origin_validates_source_type_and_skips_deleted_winning_mgef() {
    let spell = 7201u32;
    let race = FormId(7202);
    let bsgn = FormId(7203);
    let mgef_id = 7204u32;
    let link = synth_sub(b"SPLO", &spell.to_le_bytes());
    let base = || {
        synth_tes4_plugin(
            "OriginCheck.esm",
            &[],
            &[
                synth_grup(b"RACE", &synth_rec(b"RACE", race.0, 0, &link)),
                synth_grup(b"BSGN", &synth_rec(b"BSGN", bsgn.0, 0, &link)),
                synth_grup(
                    b"MGEF",
                    &synth_rec(b"MGEF", mgef_id, 0, &synth_sub(b"EDID", b"RSFI\0")),
                ),
                synth_grup(
                    b"SPEL",
                    &synth_rec(
                        b"SPEL",
                        spell,
                        0,
                        &[
                            synth_spit(4),
                            synth_efit(b"RSFI", 25, -1),
                            synth_efit(b"FOSP", 40, -1),
                        ]
                        .concat(),
                    ),
                ),
            ],
        )
    };
    let plugins = [base()];
    let lo = fnv_esm::LoadOrder::new(&plugins).unwrap();

    // Swapped source types (BSGN passed as race_id, RACE passed as birthsign_id) grant nothing!
    let mut ch = OblivionCharacterState::default();
    let mut state = OblivionMagicState::default();
    state.apply_origin_from_load_order(&mut ch, &lo, Some(bsgn), Some(race));
    assert_eq!(ch.magicka_bonus, 0.0);
    assert_eq!(state.resists.fire, 0.0);

    // Correct types grant shared ability ONCE (deduplicated across race and birthsign).
    state.apply_origin_from_load_order(&mut ch, &lo, Some(race), Some(bsgn));
    assert_eq!(ch.magicka_bonus, 40.0);
    assert_eq!(state.resists.fire, 25.0);

    // Winning override deleting MGEF `RSFI` WITHOUT an EDID payload (payload-free tombstone)
    // still resolves via earlier FormID definition and suppresses fire resist!
    let del_patch = synth_tes4_plugin(
        "DeleteMgefPayloadFree.esp",
        &["OriginCheck.esm"],
        &[synth_grup(
            b"MGEF",
            &synth_rec(
                b"MGEF",
                mgef_id,
                fnv_esm::raw::record_flags::DELETED,
                &[],
            ),
        )],
    );
    let patched = [base(), del_patch];
    let lo_patched = fnv_esm::LoadOrder::new(&patched).unwrap();
    let loaded_magic = OblivionMagicData::load_from_load_order(&lo_patched).unwrap();
    assert!(loaded_magic.effect_by_sig(*b"RSFI").is_none(), "deleted MGEF must not load");

    state.apply_origin_from_load_order(&mut ch, &lo_patched, Some(race), Some(bsgn));
    assert_eq!(state.resists.fire, 0.0, "payload-free deleted MGEF tombstone must suppress resist");
    assert_eq!(ch.magicka_bonus, 40.0, "non-deleted effect still applies");

    // A distinct surviving non-deleted winning MGEF carrying `RSFI` restores fire resist
    // even while the older FormID (`mgef_id`) remains deleted by tombstone!
    let surviving_mgef_id = 0x0000_0815;
    let revive_patch = synth_tes4_plugin(
        "SurvivingMgef.esp",
        &["OriginCheck.esm"],
        &[synth_grup(
            b"MGEF",
            &synth_rec(
                b"MGEF",
                surviving_mgef_id,
                0,
                &[synth_sub(b"EDID", b"RSFI\0"), synth_sub(b"DATA", &[0u8; 36])].concat(),
            ),
        )],
    );
    let revived = [base(), synth_tes4_plugin(
        "DeleteMgefPayloadFree.esp",
        &["OriginCheck.esm"],
        &[synth_grup(
            b"MGEF",
            &synth_rec(b"MGEF", mgef_id, fnv_esm::raw::record_flags::DELETED, &[]),
        )],
    ), revive_patch];
    let lo_revived = fnv_esm::LoadOrder::new(&revived).unwrap();
    state.apply_origin_from_load_order(&mut ch, &lo_revived, Some(race), Some(bsgn));
    assert_eq!(
        state.resists.fire, 25.0,
        "distinct surviving winning MGEF must keep RSFI active despite deleted older record"
    );

    // Typed origin resolution rejects BSGN passed as race_id.
    let (wrong_race, wrong_bsgn) =
        resolve_typed_origins_from_load_order(&lo_revived, Some(bsgn), Some(race));
    assert!(wrong_race.is_none());
    assert!(wrong_bsgn.is_none());

    // Explicit 0.0 pricing multipliers yield 0g (not clamped to 1g) for both spellmaking and enchanting.
    let data = mk_data();
    let bolt = test_bolt();
    let free_spell = create_custom_spell_for_caster_with_gmst(
        true,
        &BTreeSet::from([bolt.effect_sig]),
        "FreePulse".into(),
        vec![bolt],
        &data,
        Some(&ch),
        0.0,
    )
    .unwrap();
    assert_eq!(free_spell.gold_cost, 0, "explicit 0.0 fSpellmakingGoldMult must yield 0g");
    let free_ench = enchant_item_with_gmst(
        true,
        EnchantTarget::Weapon,
        &EnchantSource::SoulGem(SoulLevel::Grand),
        "FreeBlade".into(),
        vec![bolt],
        &data,
        0.0,
    )
    .unwrap();
    assert_eq!(free_ench.gold_cost, 0, "explicit 0.0 fEnchantmentGoldMult must yield 0g");
}

#[test]
fn delivery_mode_keeps_positive_record_speed_absolute_and_gmst_defaults_zero() {
    use crate::gmst::{GmstValue, OblivionGmstTable};
    assert_eq!(OblivionGmstTable::default_count(), 0);

    let data = mk_data();
    let bolt = test_bolt();
    let mut mgef = data.effect_by_sig(bolt.effect_sig).unwrap().clone();
    mgef.projectile_speed = 720.0;
    let mut gmst = OblivionGmstTable::default();
    gmst.set_override("fMagicProjectileBaseSpeed", GmstValue::Float(1300.0));

    // AbsoluteRecord (and resolve_delivery) NEVER multiply positive MGEF speed by GMST.
    assert_eq!(
        resolve_delivery(&bolt, Some(&mgef), false).projectile_speed,
        720.0
    );
    assert_eq!(
        resolve_delivery_with_mode(
            &bolt,
            Some(&mgef),
            false,
            Some(&gmst),
            ProjectileSpeedMode::AbsoluteRecord
        )
        .projectile_speed,
        720.0
    );
    // Explicit ScaleByBase multiplies speed * base as configured.
    mgef.projectile_speed = 0.5;
    assert_eq!(
        resolve_delivery_with_mode(
            &bolt,
            Some(&mgef),
            false,
            Some(&gmst),
            ProjectileSpeedMode::ScaleByBase
        )
        .projectile_speed,
        650.0
    );
}
