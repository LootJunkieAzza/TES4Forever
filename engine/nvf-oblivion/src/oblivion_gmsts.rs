//! Live TES4 Oblivion GMST Bevy resource (`OblivionGmsts`).
//!
//! Strictly gated on [`nvf_assets::data::oblivion_game`]. When running Fallout:
//! New Vegas or TTW, this plugin never loads or mutates anything.
//!
//! Layers winning `Oblivion.esm` / ESP `GMST` overrides on top of
//! [`fnv_game::oblivion_gmst::CANONICAL_OBLIVION_GMSTS`] so Oblivion combat,
//! magic, barter, persuasion, bribe, lockpicking, training, alchemy, and stealth
//! formulas read canonical TES4 settings rather than FNV defaults.

use bevy::prelude::*;
use fnv_esm::LoadOrder;
use fnv_game::oblivion_gmst::{
    BarterGmsts, EnchantingGmsts, LockpickGmsts, OblivionGmstTable, PersuasionBribeGmsts,
    StealthGmsts, TrainingAndLuckGmsts,
};

use nvf_play::{PlaySet, PlayWorld};

/// Bevy resource holding the live layered TES4 [`OblivionGmstTable`].
#[derive(Resource, Clone, Debug, Default)]
pub struct OblivionGmsts {
    pub table: Option<OblivionGmstTable>,
    pub loaded: bool,
    pub esm_overrides: usize,
}

impl OblivionGmsts {
    /// Loads winning `GMST` overrides once from `lo` (strictly TES4-only).
    /// Returns `true` if a fresh table was loaded on this call.
    pub fn ensure_loaded_from_load_order(&mut self, lo: &LoadOrder<'_>) -> bool {
        if self.loaded {
            return false;
        }
        self.loaded = true;
        if let Some(table) = OblivionGmstTable::load_from_load_order(lo) {
            self.esm_overrides = table.override_count();
            info!(
                "oblivion gmst: loaded {} overrides over {} canonical TES4 defaults",
                self.esm_overrides,
                OblivionGmstTable::default_count()
            );
            self.table = Some(table);
            true
        } else {
            false
        }
    }

    /// Construct directly from an already-built [`OblivionGmstTable`] (useful in tests).
    pub fn from_table(table: OblivionGmstTable) -> Self {
        let esm_overrides = table.override_count();
        Self {
            table: Some(table),
            loaded: true,
            esm_overrides,
        }
    }

    /// Borrow the loaded table if present.
    pub fn table(&self) -> Option<&OblivionGmstTable> {
        self.table.as_ref()
    }

    /// Read a float GMST override, falling back to canonical TES4 default, then `fallback`.
    pub fn float_or(&self, name: &str, fallback: f32) -> f32 {
        match self.table.as_ref() {
            Some(t) => t.float_or(name, fallback),
            None => fnv_game::oblivion_gmst::canonical_oblivion_default(name)
                .and_then(|v| v.as_f32())
                .unwrap_or(fallback),
        }
    }

    /// Read an integer GMST override, falling back to canonical TES4 default, then `fallback`.
    pub fn int_or(&self, name: &str, fallback: i32) -> i32 {
        match self.table.as_ref() {
            Some(t) => t.int_or(name, fallback),
            None => fnv_game::oblivion_gmst::canonical_oblivion_default(name)
                .and_then(|v| v.as_i32())
                .unwrap_or(fallback),
        }
    }

    pub fn stealth(&self) -> StealthGmsts {
        match self.table.as_ref() {
            Some(t) => t.stealth_gmsts(),
            None => OblivionGmstTable::canonical_defaults().stealth_gmsts(),
        }
    }

    pub fn barter(&self) -> BarterGmsts {
        match self.table.as_ref() {
            Some(t) => t.barter_gmsts(),
            None => OblivionGmstTable::canonical_defaults().barter_gmsts(),
        }
    }

    pub fn persuasion_bribe(&self) -> PersuasionBribeGmsts {
        match self.table.as_ref() {
            Some(t) => t.persuasion_bribe_gmsts(),
            None => OblivionGmstTable::canonical_defaults().persuasion_bribe_gmsts(),
        }
    }

    pub fn lockpick(&self) -> LockpickGmsts {
        match self.table.as_ref() {
            Some(t) => t.lockpick_gmsts(),
            None => OblivionGmstTable::canonical_defaults().lockpick_gmsts(),
        }
    }

    pub fn enchanting(&self) -> EnchantingGmsts {
        match self.table.as_ref() {
            Some(t) => t.enchanting_gmsts(),
            None => OblivionGmstTable::canonical_defaults().enchanting_gmsts(),
        }
    }

    pub fn training_and_luck(&self) -> TrainingAndLuckGmsts {
        match self.table.as_ref() {
            Some(t) => t.training_and_luck_gmsts(),
            None => OblivionGmstTable::canonical_defaults().training_and_luck_gmsts(),
        }
    }
}

/// Plugin initializing and loading [`OblivionGmsts`] once at Oblivion startup.
/// Strictly gated on [`nvf_assets::data::oblivion_game`].
pub struct OblivionGmstsPlugin;

impl Plugin for OblivionGmstsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OblivionGmsts>().add_systems(
            Update,
            init_oblivion_gmsts
                .in_set(PlaySet::Input)
                .run_if(nvf_assets::data::oblivion_game),
        );
    }
}

fn init_oblivion_gmsts(mut gmsts: ResMut<OblivionGmsts>, play_world: Option<Res<PlayWorld>>) {
    if gmsts.loaded {
        return;
    }
    if let Some(pw) = play_world {
        gmsts.ensure_loaded_from_load_order(pw.0.lo);
    }
}
