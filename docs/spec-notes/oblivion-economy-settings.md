# Oblivion: load-order settings, economy, and record-derived effects

Game: *The Elder Scrolls IV: Oblivion*. Code: `crates/fnv-oblivion/src/gmst.rs`,
`crates/fnv-oblivion/src/economy_social.rs`, `crates/fnv-oblivion/src/living_world.rs`,
`crates/fnv-oblivion/src/rpg.rs`, `crates/fnv-game/src/oblivion_gmst.rs`,
`crates/fnv-game/tests/oblivion_rpg.rs`.

## 1. Load-order `GMST` resolution

- [design] The built-in `GMST` default table is empty. `OblivionGmstTable` reads
  explicit `GMST` records from TES4-only load orders (rejecting Fallout or mixed
  headers), resolves FormID replacements first, ignores deleted records and
  non-finite floats, and layers winners in plugin and record order.
- [design] `lookup` returns `GmstLookup::Loaded(value)` or `GmstLookup::Missing`
  so callers can tell a loaded value apart from an absent setting.
- [design] When an optional setting is absent, `float_or` and `int_or` (and the
  explicit `fDispInfamyMax`, `iTrainingSkills`, and `fMagicCostScale` lookups in
  `economy_social.rs`) record the setting name via `note_missing` so
  `missing_settings()` reports every setting evaluated without a load-order entry.

## 2. Barter, bribery, disposition, and training

- [documented: UESP Oblivion:Mercantile; UESP Oblivion:Commerce] Effective
  Mercantile, fatigue, haggle slider, and Novice (`< 25`) condition wear penalty
  drive buy/sell multipliers; Master (`100`) returns `1.0 / 1.0`.
- [hypothesis] `barter_price_multipliers` combines `fBarterBuyBase`,
  `fBarterSellBase`, `fBarterHaggleMax`, effective Mercantile, and fatigue across
  all skills below 100 (the duplicate `oblivion_barter_price_multipliers` helper
  was removed).
- [documented: UESP CS Bribery; UESP Oblivion:Speechcraft] Bribe cost and
  disposition gain depend on `fBribeScale`, `fBribeCostCurve`, `fBribeCurve`,
  `fBribeNPCLevelMult`, and `fBribeSpeechcraftMult`.
- [hypothesis] `calculate_bribe_for_ceiling` reuses `calculate_bribe` directly
  and clamps `disposition_gain` to remaining headroom below `max_disposition`
  (returning `allowed: false` once `current_disposition >= max_disposition`).
- [design] Disposition and training apply `fDispInfamyMax` and `iTrainingSkills`
  when loaded; when absent, only the final disposition range or counter bound
  applies, and `note_missing` records the gap.

## 3. Record-derived disease, vampirism, and equipment effects

- [design] Disease spells, vampirism stage abilities (identified by a `VAMP`
  `EFIT` entry rather than spell names or FormIDs), and lockpick equipment bonuses
  are decoded directly from loaded winning `SPEL`/`ENCH`/`ARMO`/`CLOT` records.
- [hypothesis] Daylight sun damage scaling uses `fMagicSunDamageSunHiddenScale`
  and `fMagicSunDamageWaterScale` when loaded; omitted scales leave the authored
  magnitude unchanged.
- **Test coverage and scope note:** `tests/generic_gmst_ui_controls.rs` avoids
  exact same-setting matches against the removed `19177fb^` numeric defaults
  table. `load_loaded_only_from_load_order` **is** reached from live production
  code via `load_from_load_order` -> `ensure_loaded_from_load_order` ->
  `OblivionGmstsPlugin` (`engine/nvf-oblivion/src/oblivion_gmsts.rs`), consumed
  by `live_submenus.rs`. By contrast, `calculate_bribe_for_ceiling`,
  `resolve_lockpick_equipment_bonus`, `load_disease_spells`,
  `decode_disease_spell`, `decode_vampirism_spell`,
  `oblivion_repair_hammer_health_gain`, `compute_oblivion_walk_run_speeds`,
  `level_up_lore_quote`, `resolve_level_up_message`, and
  `vampirism_sun_damage_per_sec` currently have only test callers. This PR also
  updates `crates/fnv-game/src/oblivion_gmst.rs` and
  `crates/fnv-game/tests/oblivion_rpg.rs`.
