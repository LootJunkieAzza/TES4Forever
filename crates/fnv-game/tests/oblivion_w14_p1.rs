//! Wave 14.2 (`T106`) targeted integration tests for:
//! - `L1`: `DLCMehrunesRazor.esp` secondary disease FormID resolution (`resolve_beating_heart_disease_id`)
//! - `M2`/`P1-19`: Unified idempotent Phase B DLC & chapel dispatch APIs
//! - `P1-13`: `tick_oblivion_vitals_guarded` single-owner monotonic regen clock guard
//! - `P1-14`: `evaluate_theft_crime` unwitnessed vs witnessed alarm/bounty behavior
//! - `P1-15`/`P1-18`: `Game::is_horse_stolen` (CTDA `282`) and `Game::used_item_level` (CTDA `258`)
//! - `P1-16`: `CellRespawnTracker` departure clock (`mark_departed` / `should_respawn_after_departure`)
//! - Strict FNV/TTW isolation guards (`!is_oblivion()` returns `false` / `0.0` / `None`).

use fnv_game::oblivion_living_world::{
    tick_oblivion_vitals_guarded, CellRespawnTracker,
};
use fnv_game::oblivion_rpg::OblivionCharacterState;
use fnv_sim::FormId;


#[test]
fn cell_respawn_departure_clock_waits_for_absence() {
    let mut tracker = CellRespawnTracker::new();
    let cell = FormId(0x0000_4444);
    tracker.mark_cleared(cell, 10.5);
    // Still inside cell at hour 200 -> departing now starts the 72h clock at hour 201.
    tracker.mark_departed(cell, 200.25);
    assert!(!tracker.should_respawn_after_departure(cell, 272.9, 72.0));
    assert!(tracker.should_respawn_after_departure(cell, 273.0, 72.0));
    tracker.mark_respawned(cell, 273.0);
    assert!(tracker.last_departed(cell).is_none());
    assert!(!tracker.is_cleared(cell));
}

#[test]
fn guarded_vitals_regen_prevents_double_tick_on_same_timestamp() {
    let mut st = OblivionCharacterState {
        health: 40.0,
        magicka: 10.0,
        fatigue: 10.0,
        ..Default::default()
    };
    let mut clock = None;

    // First call seeds clock only (0 regen).
    assert_eq!(tick_oblivion_vitals_guarded(&mut st, &mut clock, 5.0, false, false), 0.0);
    assert_eq!(st.magicka, 10.0);
    // Duplicate call at same timestamp performs 0 regen.
    assert_eq!(tick_oblivion_vitals_guarded(&mut st, &mut clock, 5.0, false, false), 0.0);
    assert_eq!(st.magicka, 10.0);
    // Advancing 1.0s applies regen once; passive HP regen stays 0.
    assert!((tick_oblivion_vitals_guarded(&mut st, &mut clock, 6.0, false, false) - 1.0).abs() < 1e-6);
    assert_eq!(st.health, 40.0);
    assert!(st.magicka > 10.0);
    assert!((st.fatigue - 20.0).abs() < 1e-3);
}
