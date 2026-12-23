# Oblivion: origin profiles, recipe settings, and casting helpers

Game: *The Elder Scrolls IV: Oblivion*. Code: `crates/fnv-oblivion/src/magic/`
(`alchemy.rs`, `casting.rs`, `effects.rs`, `enchant.rs`, `tests.rs`).

## 1. Origin profile resolution (`RACE` / `BSGN` `SPLO`)

- [design] `resolve_origin_profile_from_load_order` and
  `OblivionMagicState::apply_origin_from_load_order` derive passive spell lists
  from winning `RACE` and `BSGN` `SPLO` subrecords with no hardcoded racial or
  birthsign tables.
- **Current wiring:** `apply_origin_from_load_order` and the loaded-`GMST`
  parameter paths (`preview_craft_alchemy_with_gmst`,
  `preview_craft_alchemy_with_settings`, `enchant_item_with_gmst`,
  `resolve_delivery_with_gmst`) currently have test-only callers, so origin
  bonuses are not yet wired into live game startup. Note that
  `create_custom_spell_for_caster_with_gmst` **is** called from live code via
  `create_custom_spell` (with no caster and a constant multiplier, consumed by
  `live_submenus.rs`).

## 2. Spell casting cost and projectile delivery

- [hypothesis] Auto-calc spells sum resolved effect base costs; [design] when
  `SPEL_FLAG_NO_AUTO_CALC` is set, when the computed total is non-positive, or
  when any effect record cannot be resolved, `spell_dominant_school_and_base_cost`
  falls back to the record's stored `cost`. Separate from stored base cost,
  `actual_spell_casting_cost` (used by `cast_spell`) floors lesser-power cost
  and truncates positive ordinary scaled cost with epsilon `1e-4` and minimum
  `1.0` `[hypothesis]`.
- [design] `resolve_delivery` keeps `main`'s behavior and uses positive
  `mgef.projectile_speed` directly (never multiplying by `1000` in the live cast
  path). `resolve_delivery_with_gmst` scales `mgef.projectile_speed` by loaded
  `fMagicProjectileBaseSpeed` `[hypothesis]`.

## 3. Alchemy and enchanting settings

- [documented in general terms: UESP Oblivion:Alchemy] Crafted potion/poison
  strength scales with effective Alchemy and mortar quality; exact power
  exponents (`1/2.28` when both magnitude and duration vary, `1/1.28` for
  magnitude-only) and the `4.0` duration factor are tagged `[hypothesis]` until
  `fMagicCostScale` is threaded from the load order.
- [design] Duration-only effects are clamped to a `600.0`-second safety ceiling.
  `preview_craft_alchemy_with_settings` delegates both effective skill
  (`economy_social::effective_alchemy_skill`, reading `iActorLuckSkillBase`,
  `fActorLuckSkillMult`, and `skill_bonus`) and potion gold value
  (`economy_social::shared_potion_gold_value`, reading `fPotionMortPestleMult`
  and `fPotionGoldValueMult`, floored with minimum `0`) to the exact same
  helpers as `economy_social::brew_oblivion_mixture`. The single-multiplier
  `preview_craft_alchemy_with_gmst` wrapper uses a neutral `0.0` mortar factor
  `[design]` rather than a hardcoded removed-default constant.
- [design] Enchanting gold scaling uses the repository's `fEnchantmentGoldMult`
  setting name.
