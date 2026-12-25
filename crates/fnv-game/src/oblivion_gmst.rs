//! Canonical TES4 Oblivion GMST table and Actor Value registry (`Game` bridge).
//!
//! Pure-Rust implementation lives in `fnv_oblivion::gmst`.

use crate::game::Game;

pub use fnv_oblivion::gmst::*;

/// `Game`-session extension for [`OblivionGmstTable`].
pub trait OblivionGmstGameExt: Sized {
    /// Builds an [`OblivionGmstTable`] from a live [`Game`] session.
    ///
    /// Strictly gated on `game.is_oblivion()` — returns `None` for FNV/TTW games.
    fn from_game(game: &Game<'_>) -> Option<Self>;
}

impl OblivionGmstGameExt for OblivionGmstTable {
    fn from_game(game: &Game<'_>) -> Option<Self> {
        if !game.is_oblivion() {
            return None;
        }
        // Only ask for keys supplied by this load order. This includes live
        // setting mutations without consulting the simulator's Fallout defaults.
        let mut table = Self::empty();
        for key in game.world.forms.settings.keys() {
            if let Some(value) = game.world.setting_value(key).and_then(GmstValue::from_sim_setting) {
                table.set_override(key, value);
            }
        }
        Some(table)
    }
}
