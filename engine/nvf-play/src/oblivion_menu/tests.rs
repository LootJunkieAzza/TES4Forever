//! Focused unit tests for the Oblivion parchment journal UI state and pure models.

use super::inventory::{InvCategory, InvItemRow, InventorySnapshot};
use super::journal_map::{JournalMapSnapshot, MapMode, QuestFilter, QuestRow};
use super::magic::{MagicFilter, MagicSnapshot, SpellRow};
use super::stats::{grouped_skills, mastery_badge};
use super::submenus::{tumbler_pin_geometry, LevelUpView, PersuasionWheelView};
use super::{tab_key_action, OblivionMenuState, OblivionTab};
use bevy::prelude::KeyCode;
use fnv_game::oblivion_magic::{CastDelivery, MagicSchool};
use fnv_game::oblivion_rpg::{MasteryTier, OblivionAttribute, OblivionSpecialization};
use fnv_game::oblivion_systems::{LockTier, NpcPersonality, PersuasionAction, PersuasionWheel, ReactionLevel};
use fnv_sim::forms::ItemKind;
use fnv_sim::FormId;

#[test]
fn tab_switching_handles_digits_fkeys_letters_and_wrapping() {
    assert_eq!(tab_key_action(OblivionTab::Inventory, KeyCode::Digit1), Some(OblivionTab::Stats));
    assert_eq!(tab_key_action(OblivionTab::Stats, KeyCode::Digit2), Some(OblivionTab::Inventory));
    assert_eq!(tab_key_action(OblivionTab::Stats, KeyCode::Digit3), Some(OblivionTab::Magic));
    assert_eq!(tab_key_action(OblivionTab::Stats, KeyCode::Digit4), Some(OblivionTab::JournalMap));

    assert_eq!(tab_key_action(OblivionTab::Inventory, KeyCode::F1), Some(OblivionTab::Stats));
    assert_eq!(tab_key_action(OblivionTab::Stats, KeyCode::F2), Some(OblivionTab::Inventory));
    assert_eq!(tab_key_action(OblivionTab::Stats, KeyCode::F3), Some(OblivionTab::Magic));
    assert_eq!(tab_key_action(OblivionTab::Stats, KeyCode::F4), Some(OblivionTab::JournalMap));

    assert_eq!(tab_key_action(OblivionTab::Stats, KeyCode::KeyI), Some(OblivionTab::Inventory));
    assert_eq!(tab_key_action(OblivionTab::Stats, KeyCode::KeyM), Some(OblivionTab::Magic));
    assert_eq!(tab_key_action(OblivionTab::Stats, KeyCode::KeyJ), Some(OblivionTab::JournalMap));

    // Left / Right wrapping around the 4 journal tabs.
    assert_eq!(OblivionTab::Stats.step(-1), OblivionTab::JournalMap);
    assert_eq!(OblivionTab::JournalMap.step(1), OblivionTab::Stats);
    assert_eq!(tab_key_action(OblivionTab::Stats, KeyCode::ArrowLeft), Some(OblivionTab::JournalMap));
    assert_eq!(tab_key_action(OblivionTab::JournalMap, KeyCode::ArrowRight), Some(OblivionTab::Stats));

    let mut st = OblivionMenuState::default();
    assert_eq!(st.tab, OblivionTab::Inventory);
    st.set_tab(OblivionTab::Magic);
    assert_eq!(st.tab, OblivionTab::Magic);
    assert_eq!(st.revision, 1);
}

#[test]
fn inventory_category_filters_and_empty_vs_populated_formatting() {
    let empty = InventorySnapshot::default();
    assert_eq!(empty.encumbrance_text(), "0 / 200");
    assert!(empty.filtered(InvCategory::All).is_empty());

    let pop = InventorySnapshot {
        rows: vec![
            InvItemRow {
                id: FormId(1),
                name: "Iron Longsword".into(),
                count: 1,
                kind: Some(ItemKind::Weapon),
                equipped: true,
                weight: 10.0,
                value: 20,
                damage: Some(7),
                armor_rating: None,
                condition: Some(0.95),
                charges: None,
                effects: None,
            },
            InvItemRow {
                id: FormId(2),
                name: "Leather Cuirass".into(),
                count: 1,
                kind: Some(ItemKind::Armor),
                equipped: true,
                weight: 8.0,
                value: 40,
                damage: None,
                armor_rating: Some(5.0),
                condition: Some(1.0),
                charges: None,
                effects: None,
            },
            InvItemRow {
                id: FormId(3),
                name: "Restore Health".into(),
                count: 3,
                kind: Some(ItemKind::Aid),
                equipped: false,
                weight: 0.5,
                value: 30,
                damage: None,
                armor_rating: None,
                condition: None,
                charges: None,
                effects: Some("Restore Health 25 pt".into()),
            },
            InvItemRow {
                id: FormId(4),
                name: "Prison Cell Key".into(),
                count: 1,
                kind: Some(ItemKind::Key),
                equipped: false,
                weight: 0.0,
                value: 0,
                damage: None,
                armor_rating: None,
                condition: None,
                charges: None,
                effects: None,
            },
        ],
        total_weight: 19.5,
        max_weight: 200.0,
        gold: 125,
        armor_rating: 5.0,
        hp: 80.0,
        max_hp: 80.0,
    };

    assert_eq!(pop.filtered(InvCategory::All).len(), 4);
    assert_eq!(pop.filtered(InvCategory::Weapons).len(), 1);
    assert_eq!(pop.filtered(InvCategory::ArmorClothing).len(), 1);
    assert_eq!(pop.filtered(InvCategory::AlchemyPotions).len(), 1);
    assert_eq!(pop.filtered(InvCategory::MiscKeys).len(), 1);
    assert_eq!(pop.rows[2].display_name(), "Restore Health (3)");
    assert_eq!(pop.encumbrance_text(), "20 / 200");
}

#[test]
fn skills_group_into_exact_seven_per_specialization_and_mastery_tiers() {
    let groups = grouped_skills();
    assert_eq!(groups[0].0, OblivionSpecialization::Combat);
    assert_eq!(groups[0].1.len(), 7);
    assert_eq!(groups[1].0, OblivionSpecialization::Magic);
    assert_eq!(groups[1].1.len(), 7);
    assert_eq!(groups[2].0, OblivionSpecialization::Stealth);
    assert_eq!(groups[2].1.len(), 7);

    assert_eq!(mastery_badge(MasteryTier::from_skill_level(10)).0, "Novice");
    assert_eq!(mastery_badge(MasteryTier::from_skill_level(30)).0, "Apprentice");
    assert_eq!(mastery_badge(MasteryTier::from_skill_level(55)).0, "Journeyman");
    assert_eq!(mastery_badge(MasteryTier::from_skill_level(80)).0, "Expert");
    assert_eq!(mastery_badge(MasteryTier::from_skill_level(100)).0, "Master");
}

#[test]
fn magic_delivery_filters_work() {
    let snap = MagicSnapshot {
        spells: vec![
            SpellRow {
                id: FormId(0x10),
                name: "Flare".into(),
                school: MagicSchool::Destruction,
                delivery: CastDelivery::OnTarget,
                mastery: MasteryTier::Novice,
                cost: 12,
                summary: "Fire Damage 6 pt".into(),
            },
            SpellRow {
                id: FormId(0x11),
                name: "Heal Minor Wounds".into(),
                school: MagicSchool::Restoration,
                delivery: CastDelivery::OnSelf,
                mastery: MasteryTier::Novice,
                cost: 14,
                summary: "Restore Health 8 pt".into(),
            },
        ],
        ..Default::default()
    };

    assert_eq!(snap.filtered_spells(MagicFilter::All).len(), 2);
    assert_eq!(snap.filtered_spells(MagicFilter::Target).len(), 1);
    assert_eq!(snap.filtered_spells(MagicFilter::Touch).len(), 0);
    assert_eq!(snap.filtered_spells(MagicFilter::SelfOnly).len(), 1);
    assert_eq!(snap.filtered_spells(MagicFilter::ActiveEffects).len(), 0);
}

#[test]
fn persuasion_wheel_and_tumbler_geometry_and_levelup_rules() {
    let personality = NpcPersonality::new(
        ReactionLevel::Love,
        ReactionLevel::Like,
        ReactionLevel::Dislike,
        ReactionLevel::Hate,
    );
    let wheel = PersuasionWheel::new(50, personality, 25, 40);
    let view = PersuasionWheelView::from_wheel("Baurus", &wheel, Some(PersuasionAction::Admire));
    assert_eq!(view.wedges.len(), 4);
    assert_eq!(view.disposition, 50);

    let pins = tumbler_pin_geometry(LockTier::Easy, &[true, false, false, false, false]);
    assert_eq!(pins.len(), 5);
    assert!(pins[0].is_set);
    assert!(!pins[1].is_set);
    // Pins beyond Easy's 2 active tumblers are seated already.
    assert!(pins[2].is_set && pins[3].is_set && pins[4].is_set);

    let mut lv = LevelUpView {
        next_level: 2,
        attr_skill_ups: [10, 5, 3, 1, 0, 8, 2, 10],
        chosen: Vec::new(),
    };
    assert_eq!(lv.bonus_for(OblivionAttribute::Strength), 5);
    assert_eq!(lv.bonus_for(OblivionAttribute::Intelligence), 3);
    assert_eq!(lv.bonus_for(OblivionAttribute::Luck), 1);

    lv.toggle_attribute(OblivionAttribute::Strength);
    lv.toggle_attribute(OblivionAttribute::Intelligence);
    lv.toggle_attribute(OblivionAttribute::Endurance);
    lv.toggle_attribute(OblivionAttribute::Speed); // capped at 3 chosen!
    assert_eq!(lv.chosen.len(), 3);
    assert!(!lv.chosen.contains(&OblivionAttribute::Speed));
}

#[test]
fn journal_quest_filters_and_map_mode_toggle() {
    let snap = JournalMapSnapshot {
        quests: vec![
            QuestRow {
                id: FormId(1),
                title: "Deliver the Amulet".into(),
                stage: 20,
                log_text: "Speak to Jauffre.".into(),
                is_active: true,
                completed: false,
                failed: false,
            },
            QuestRow {
                id: FormId(2),
                title: "Tutorial".into(),
                stage: 100,
                log_text: "Escaped the sewers.".into(),
                is_active: false,
                completed: true,
                failed: false,
            },
        ],
        ..Default::default()
    };
    assert_eq!(snap.filtered_quests(QuestFilter::Active).len(), 1);
    assert_eq!(snap.filtered_quests(QuestFilter::Current).len(), 1);
    assert_eq!(snap.filtered_quests(QuestFilter::Completed).len(), 1);
    assert_eq!(MapMode::World.toggle(), MapMode::Local);
}
