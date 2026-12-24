# Oblivion: origin profiles, recipe settings, and casting helpers

Game: *The Elder Scrolls IV: Oblivion*. Code: `crates/fnv-oblivion/src/magic/`
(`alchemy.rs`, `casting.rs`, `defs.rs`, `effects.rs`, `enchant.rs`, `tests.rs`)
and `engine/nvf-oblivion/src/` (`oblivion_magic.rs`, `oblivion_menu/magic.rs`,
`oblivion_menu/live_submenus.rs`).

## 1. Origin profile resolution (`RACE` / `BSGN` `SPLO`)

- [design] `resolve_origin_profile_from_load_order` and
  `OblivionMagicState::apply_origin_from_load_order` derive passive spell lists
  from winning non-deleted `RACE` and `BSGN` `SPLO` subrecords with no hardcoded
  racial or birthsign tables. `apply_origin_from_load_order` validates `RACE`
  and `BSGN` record signatures separately, skips deleted winning `SPEL` and
  `MGEF` records (and `OblivionMagicData::load_from_load_order` skips deleted
  winning records), deduplicates abilities shared across race and birthsign,
  reverses saturated attribute deltas cleanly, and preserves depleted
  Health/Magicka/Fatigue pools across reselection and reload.
- **Live wiring:** `reconcile_oblivion_origins` in
  `engine/nvf-oblivion/src/oblivion_magic.rs` runs in `PlaySet::Input` between
  `init_oblivion_magic_data` and `sync_oblivion_magic_equipment`, reconciling
  committed player `actor_race(PLAYER_REF)` and `character.birthsign` (never
  transient preview IDs) against `PlayWorld.lo` in a single reversible
  transaction that avoids double-counting legacy chargen Magicka slots.

## 2. Spell casting cost and projectile delivery

- [hypothesis] Auto-calc spells sum resolved effect base costs; [design] when
  `SPEL_FLAG_NO_AUTO_CALC` is set, when the computed total is non-finite or
  non-positive, or when any effect record cannot be resolved,
  `spell_dominant_school_and_base_cost` falls back to the record's stored
  `cost`. Separate from stored base cost, `actual_spell_casting_cost` (used by
  both `cast_spell` and `engine/nvf-oblivion/src/oblivion_menu/magic.rs` for
  displayed cost and affordability) floors lesser-power cost and truncates
  positive ordinary scaled cost with epsilon `1e-4` and minimum `1.0`
  `[hypothesis]`.
- [design] `resolve_delivery_with_mode` is the single shared delivery resolver
  parameterized by `ProjectileSpeedMode`:
  - `resolve_delivery` delegates with `ProjectileSpeedMode::AbsoluteRecord`,
    preserving positive finite `mgef.projectile_speed` unchanged (never
    silently multiplying positive record speeds by a GMST), and
    `cast_spell_from_runtime` consumes `outcome.deliveries` directly so cast
    and projectile spawn share one delivery spec.
  - `resolve_delivery_with_gmst` delegates with
    `ProjectileSpeedMode::ScaleByBase`, scaling `mgef.projectile_speed` by
    loaded `fMagicProjectileBaseSpeed` `[hypothesis]`.

## 3. Alchemy, spellmaking, and enchanting settings

- [design] `OblivionGmstTable::default_count()` remains `0` (zero bulk
  canonical defaults); live menus pass loaded `OblivionGmsts` tables directly.
- [documented in general terms: UESP Oblivion:Alchemy] Crafted potion/poison
  strength scales with effective Alchemy and mortar quality; exact power
  exponents (`1/2.28` when both magnitude and duration vary, `1/1.28` for
  magnitude-only) and the `4.0` duration factor are tagged `[hypothesis]` until
  `fMagicCostScale` is threaded from the load order.
- [design] Duration-only effects are clamped to a `600.0`-second safety ceiling.
  `live_submenus.rs` routes both preview and commit through three shared pure
  quotes:
  - Alchemy (`quote_live_alchemy`): calls
    `preview_craft_alchemy_with_settings` when a loaded `OblivionGmstTable` is
    present (sharing `effective_alchemy_skill` and `shared_potion_gold_value`
    with `economy_social::brew_oblivion_mixture`), displays the exact computed
    gold value (including `0g`) in preview, preserves `crafted.value` (including
    `0`) in `register_custom_potion`, and awards Alchemy XP once after
    successful inventory insertion.
  - Spellmaking (`quote_live_spellmaking`): calls
    `create_custom_spell_for_caster_with_gmst` with the actual player character
    and loaded `fSpellmakingGoldMult`, displays `casting_cost` / `gold_cost`,
    and stores `base_cost` on the created `SpellDef` so skill scaling is not
    applied twice.
  - Enchanting (`quote_live_enchanting`): calls `enchant_item_with_gmst` with
    loaded `fEnchantmentGoldMult` (preserving free Sigil Stones, normalizing
    weapon effects to `OnTouch` and apparel effects to `OnSelf`, flooring
    non-constant charge units, and validating gold before mutating inventory).
