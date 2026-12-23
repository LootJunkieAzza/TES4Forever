//! The stand-ins that replace removed game-setting values (#28) must not make a formula
//! degenerate (#52): no level that needs no experience, no
//! distance cut-off at zero. These tests say nothing about the game's numbers.

use fnv_oblivion::living_world::{
    add_skill_xp_uesp, athletics_running_fatigue_regen, compute_stealth_detection, pickpocket_success_chance,
    uesp_required_skill_xp, StealthEyeInputs, StealthStatus,
};
use fnv_oblivion::rpg::{required_skill_xp, OblivionCharacterState, OblivionSkill};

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

#[test]
fn a_missing_setting_takes_the_stand_in_and_is_remembered() {
    use fnv_oblivion::gmst::{missing_settings, OblivionGmstTable};
    let store = OblivionGmstTable::default();
    assert_eq!(store.float_or("fMadeUpSettingForThisTest", 2.5), 2.5);
    assert_eq!(store.int_or("iMadeUpSettingForThisTest", 7), 7);
    let missing = missing_settings();
    assert!(missing.iter().any(|n| n == "fMadeUpSettingForThisTest"));
    assert!(missing.iter().any(|n| n == "iMadeUpSettingForThisTest"));
}
