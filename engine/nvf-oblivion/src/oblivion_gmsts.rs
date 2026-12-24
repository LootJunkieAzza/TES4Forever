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
    BarterGmsts, EnchantingGmsts, GmstValue, LockpickGmsts, OblivionGmstTable,
    PersuasionBribeGmsts, StealthGmsts, TrainingAndLuckGmsts,
};
use fnv_sim::settings::Setting;

use nvf_play::{PlaySet, PlayWorld};

/// Overlays live runtime session GMST changes (`World::setting_changes`) onto an optional
/// load-order base table. Returns `None` only when both `base` and runtime changes are empty.
fn overlay_world_settings(
    base: Option<&OblivionGmstTable>,
    world: &fnv_sim::World,
) -> Option<OblivionGmstTable> {
    let changes = world.setting_changes();
    if base.is_none() && changes.is_empty() {
        return None;
    }
    let mut merged = base.cloned().unwrap_or_default();
    for (name, val) in changes {
        let gmst = match val {
            Setting::Float(v) => GmstValue::Float(*v),
            Setting::Int(v) => GmstValue::Int(*v),
            Setting::Str(s) => GmstValue::Str(s.clone()),
            Setting::Raw(_) => continue,
        };
        merged.set_override(name.clone(), gmst);
    }
    Some(merged)
}

/// Resolves the live effective TES4 GMST table combining load-order overrides from `gmsts`
/// and any live runtime session overrides from `world` (`SetNumericGameSetting` / `setgs`).
pub fn effective_table_with_world(
    gmsts: Option<&OblivionGmsts>,
    world: Option<&fnv_sim::World>,
) -> Option<OblivionGmstTable> {
    match (gmsts, world) {
        (Some(g), w) => g.effective_table(w),
        (None, Some(w)) => overlay_world_settings(None, w),
        (None, None) => None,
    }
}

/// Bevy resource holding the live layered TES4 [`OblivionGmstTable`].
#[derive(Resource, Clone, Debug, Default)]
pub struct OblivionGmsts {
    pub table: Option<OblivionGmstTable>,
    base_table: Option<OblivionGmstTable>,
    pub loaded: bool,
    pub esm_overrides: usize,
    synced_generation: Option<u64>,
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
            self.base_table = Some(table.clone());
            self.table = Some(table);
            self.synced_generation = None;
            true
        } else {
            false
        }
    }

    /// Construct directly from an already-built [`OblivionGmstTable`] (useful in tests).
    pub fn from_table(table: OblivionGmstTable) -> Self {
        let esm_overrides = table.override_count();
        Self {
            base_table: Some(table.clone()),
            table: Some(table),
            loaded: true,
            esm_overrides,
            synced_generation: None,
        }
    }

    /// Synchronizes live runtime session setting overrides (`World::settings_generation`) onto
    /// `self.table` whenever `world` has changed since the last sync.
    pub fn sync_runtime_overrides(&mut self, world: &fnv_sim::World) -> bool {
        let gen = world.settings_generation();
        if self.synced_generation == Some(gen) {
            return false;
        }
        self.synced_generation = Some(gen);
        let base = self.base_table.as_ref().or(self.table.as_ref());
        self.table = overlay_world_settings(base, world);
        true
    }

    /// Returns the effective layered table including any live runtime overrides on `world`,
    /// even when `world` changed later in the same frame than `init_oblivion_gmsts`.
    pub fn effective_table(&self, world: Option<&fnv_sim::World>) -> Option<OblivionGmstTable> {
        if let Some(w) = world {
            if self.synced_generation == Some(w.settings_generation()) {
                return self.table.clone();
            }
            let base = self.base_table.as_ref().or(self.table.as_ref());
            return overlay_world_settings(base, w);
        }
        self.table.clone()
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

/// Plugin initializing [`OblivionGmsts`] from the load order and synchronizing live
/// runtime session setting overrides (`World::settings_generation`).
/// Strictly gated on [`nvf_assets::data::oblivion_game`].
pub struct OblivionGmstsPlugin;

impl Plugin for OblivionGmstsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OblivionGmsts>().add_systems(
            Update,
            init_oblivion_gmsts
                .in_set(PlaySet::Input)
                .before(crate::oblivion_magic::OblivionMagicInitSet)
                .run_if(nvf_assets::data::oblivion_game),
        );
    }
}

fn init_oblivion_gmsts(
    mut gmsts: ResMut<OblivionGmsts>,
    play_world: Option<Res<PlayWorld>>,
    sim: Option<Res<nvf_play::sim::SimState>>,
) {
    if !gmsts.loaded {
        if let Some(pw) = play_world {
            gmsts.ensure_loaded_from_load_order(pw.0.lo);
        }
    }
    if let Some(sim) = sim {
        gmsts.sync_runtime_overrides(&sim.world);
    }
}
