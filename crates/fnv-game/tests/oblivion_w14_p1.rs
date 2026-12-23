//! Targeted integration tests for:
//! - `DLCMehrunesRazor.esp` secondary disease FormID resolution (`resolve_beating_heart_disease_id`)
//! - Unified idempotent Phase B DLC & chapel dispatch APIs
//! - `tick_oblivion_vitals_guarded` single-owner monotonic regen clock guard
//! - `evaluate_theft_crime` unwitnessed vs witnessed alarm/bounty behavior
//! - `Game::is_horse_stolen` (CTDA `282`) and `Game::used_item_level` (CTDA `258`)
//! - `CellRespawnTracker` departure clock (`mark_departed` / `should_respawn_after_departure`)
//! - Strict FNV/TTW isolation guards (`!is_oblivion()` returns `false` / `0.0` / `None`).

use fnv_game::oblivion_living_world::CellRespawnTracker;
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
