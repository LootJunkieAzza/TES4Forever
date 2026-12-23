# Oblivion: scripted casts, Cure Disease, and Restore effects

Game: *The Elder Scrolls IV: Oblivion*. Code: `crates/fnv-game/src/aid.rs`,
`crates/fnv-game/src/game.rs`, `crates/fnv-game/src/magic_archetypes.rs`,
`crates/fnv-game/src/oblivion_scripts.rs`.

## 1. Scripted `Cast` validation

- [documented: CS Wiki, "Cast"] `Cast <spell> <target>` casts a magic item from a
  calling reference or activator at a target reference.
- [design] Validate that the spell form exists in the load order and is a winning
  castable magic item before dispatching `Game::apply_magic_item`. Return `0` on
  absent or deleted forms rather than reporting success. Resolve effect records
  strictly through the winning `MGEF` four-character code table (`tes4_effects`)
  with no fixed spell FormIDs or English-name checks.

## 2. `CUDI` (Cure Disease)

- [observed: `fnvtool esm decode --schema schemas/oblivion Oblivion.esm`] `MGEF`
  records with editor IDs `CUDI` and `RESP` exist in the master file.
- [hypothesis] Applying `CUDI` to an actor clears active effects whose source
  `SPEL` has `SpellType::Disease`, removes those disease spell FormIDs from the
  actor's spell list (`extra[target].spells`, matching the Cure Addiction pattern
  so a subsequent `AddSpell` re-adds the disease instead of reporting it as
  already known), clears the scripted `diseased_actors` marker, and (for the
  player) clears `vampirism.diseases` and `ActiveEffectSourceKind::Disease`
  entries in `oblivion_magic`.
- [design] Collect disease source FormIDs from active effects, the target's spell
  list, and player disease stores, call `note_removed_base_spell` for non-player
  actors, and finish shared effects by ID so each modifier unwinds once.
- **Current decoder limitation:** loaded Oblivion `MGEF` records currently decode
  `archetype` to `-1`. Unwinding of active disease modifiers is therefore tested
  with a synthetic `MagicEffectDef { archetype: 0 }` and is not yet reached from
  real loaded Oblivion records.

## 3. TES4 `Restore` effects (`REHE`, `RESP`, `REFA`)

- [design] Resolve `REHE`, `RESP`, and `REFA` through `tes4_effects` to Health,
  the TES4-only Magicka actor value namespace (`TES4_MAGICKA`), and Fatigue.
- [hypothesis] A restore effect with `duration > 0` or marked `permanent` (such as
  an ability or worn enchantment) applies per second (`ChangeKind::PerSecond`),
  while a non-permanent zero-duration restore applies once (`ChangeKind::Once`).
- [design] Non-hostile restore magnitudes scale by `potency` (floored with a small
  epsilon for floating-point rounding); hostile or detrimental entries keep raw
  magnitude.
