//! The stand-ins that replace removed game-setting values (#28) must not make a formula
//! degenerate (#52): no level that needs no experience, no clamp whose range is empty, no
//! distance cut-off at zero. These tests say nothing about the game's numbers.

use fnv_oblivion::living_world::{
    add_skill_xp_uesp, athletics_running_fatigue_regen, compute_stealth_detection, equip_horse_armor,
    pickpocket_success_chance, uesp_required_skill_xp, HorseArmorKind, HorseState, StealthEyeInputs, StealthStatus,
};
use fnv_oblivion::rpg::{required_skill_xp, OblivionCharacterState, OblivionSkill};
use fnv_oblivion::systems::HorseDef;
use fnv_sim::FormId;

#[test]
fn a_skill_level_needs_experience() {
    for level in [1u8, 5, 25, 50, 99] {
        for (major, spec) in [(false, false), (true, false), (false, true), (true, true)] {
            assert!(uesp_required_skill_xp(level, major, spec) > 0.0, "level {level}");
            assert!(required_skill_xp(level, major, spec) > 0.0, "level {level}");
        }
    }
    // A higher level needs more than a lower one.
    assert!(uesp_required_skill_xp(50, false, false) > uesp_required_skill_xp(10, false, false));
}

#[test]
fn a_small_gain_does_not_max_a_skill() {
    let mut state = OblivionCharacterState::default();
    let skill = OblivionSkill::Athletics;
    state.skills[skill.index()] = 20;
    let before = state.skills[skill.index()];
    let gained = add_skill_xp_uesp(&mut state, skill, 0.01);
    assert_eq!(gained, 0);
    assert_eq!(state.skills[skill.index()], before);
}

#[test]
fn horse_armour_does_not_panic_and_keeps_health_positive() {
    let def = HorseDef { form_id: FormId(0x0100_0001), name: "made-up horse".into(), speed_mult: 1.0 };
    let mut horse = HorseState::from_def(&def, 120.0, true, false);
    equip_horse_armor(&mut horse, HorseArmorKind::Steel);
    assert!(horse.max_health >= 1.0);
}

#[test]
fn pickpocket_chance_depends_on_its_inputs() {
    // The range is not empty: the chance is not one number whatever the thief's skill.
    let low = pickpocket_success_chance(0, 0, 0, 0.0, false);
    let high = pickpocket_success_chance(100, 0, 0, 0.0, false);
    assert!(high > low, "{high} > {low}");
}

#[test]
fn a_watcher_at_a_distance_is_not_blind() {
    let near = StealthEyeInputs { distance: 200.0, has_los: true, light_level: 100.0, ..StealthEyeInputs::default() };
    let (_, status) = compute_stealth_detection(&near);
    assert_ne!(status, StealthStatus::Hidden, "a lit, visible actor 200 units away");
    // A distance that is not a number is still out of range.
    let lost = StealthEyeInputs { distance: f32::NAN, ..near };
    assert_eq!(compute_stealth_detection(&lost).1, StealthStatus::Hidden);
}

#[test]
fn running_fatigue_regen_does_not_drop_at_master() {
    assert!(athletics_running_fatigue_regen(100) >= athletics_running_fatigue_regen(75));
}
