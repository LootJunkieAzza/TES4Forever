# Oblivion: menus and HUD

Game: *The Elder Scrolls IV: Oblivion*. Behaviour of the Oblivion journal menus
(Magic and Inventory), the shared player castable-spell list used by both the
Magic Menu and live spell casting, and the `ExternalModalOverlay` cursor-hold
and world-pause bridge for interactive Oblivion submenus. Code:
`engine/nvf-oblivion/src/oblivion_menu/magic.rs`,
`engine/nvf-oblivion/src/oblivion_menu/inventory.rs`,
`engine/nvf-oblivion/src/oblivion_menu/live_submenus.rs`,
`engine/nvf-oblivion/src/oblivion_menu/mod.rs`,
`engine/nvf-oblivion/src/magic_render.rs`,
`engine/nvf-oblivion/src/oblivion_magic.rs`,
`engine/nvf-play/src/lib.rs`,
`engine/nvf-play/src/player.rs`,
`engine/nvf-play/src/script.rs`,
`engine/nvforever/src/oblivion_magic_render.rs`,
`engine/nvforever/src/npc_combat.rs`,
`engine/nvforever/src/oblivion_world.rs`. Interface XML layout and HUD
elements remain to do (and anything from Oblivion Remastered waits on #32).

Sources for `[documented]` claims:

- xEdit `Core/wbDefinitionsTES4.pas` (`dev-4.1.6`,
  https://github.com/TES5Edit/TES5Edit, MPL-2.0) as summarised in
  [oblivion-records.md](oblivion-records.md), for `SPEL` `SPIT` spell types.
- UESP *Oblivion:Spells* (`https://en.uesp.net/wiki/Oblivion:Spells`) and
  *Oblivion:Magic Overview* (`https://en.uesp.net/wiki/Oblivion:Magic_Overview`),
  for the distinction between actively castable spells/powers and passive
  abilities/diseases.

## 1. Castable player spells (Magic Menu and live casting)

- `SPEL` `SPIT` defines six spell types: `0` Spell, `1` Disease, `2` Power,
  `3` Lesser Power, `4` Ability, `5` Poison `[documented: xEdit SPEL.SPIT / oblivion-records.md]`.
- Only Spells, Greater Powers (`Power`), and Lesser Powers (`LesserPower`) are
  selectable and actively cast by the player; Abilities and Diseases apply passive
  effects and are shown under Active Effects rather than as castable spells, and
  Poisons are applied to weapons rather than cast directly
  `[documented: UESP Oblivion:Spells]`.
- **Shared resolution across sources `[design]`:** both the Magic Menu
  (`oblivion_menu::magic::read_snapshot`) and the live cast hotkey
  (`oblivion_magic_render::live_cast_and_summon_hotkeys` -> `select_live_spell`)
  resolve the player's castable spell FormIDs through one helper,
  `nvf_oblivion::magic_render::player_castable_spell_ids`. It merges, in order
  and without duplicates:
  1. `player.oblivion.known_spells` (character state),
  2. `extra[PLAYER_REF].spells` (runtime script grants such as `AddSpell`),
  3. `data.actors[PLAYER_BASE].spells` (base player `NPC_` spell list),
  keeping only FormIDs present in `OblivionMagicData::spells` whose `SpellType`
  is `Spell`, `Power`, or `LesserPower`.
- **Stale selection refusal `[design]`:** when an explicit `selected_id` is no
  longer present in the player's castable spell list (e.g. removed via
  `RemoveSpell` or non-castable), `select_live_spell` refuses it (`None`) and
  `live_cast_and_summon_hotkeys` clears `active_spell` rather than silently
  casting a different spell. Unknown FormIDs (absent from loaded
  `OblivionMagicData::spells`) are skipped without fabricating rows or cast
  targets.

## 2. Runtime-brewed potions and custom spells across save reloads

- Potions brewed during play and custom spells/enchantments created at altars
  live in `OblivionMagicRuntime` and `OblivionMenuCache::magic` and may have no
  base `ALCH`/`SPEL`/`ENCH` entry in `SimState::forms` `[design]`.
- `load_oblivion_magic_hook` (`apply_oblivion_magic_snapshot`) reconciles
  restored `custom_spells`, `custom_potions`, and `custom_enchantments` against
  pristine plugin winners in both `OblivionMagicRuntime::data` and
  `OblivionMenuCache::magic` on every load (including empty snapshots), so
  reloading from a save with custom definitions into a save without them evicts
  the stale custom records and restores overridden plugin winners;
  `OblivionMenuCache::ensure_loaded` preserves tracked custom records across
  first-open plugin loading `[design]`.
- When an inventory entry has no form-table record,
  `oblivion_menu::inventory::read_snapshot` falls back to its
  `OblivionMagicData::potions` definition (`ItemKind::Aid`, weight, value,
  optional icon path, name, and up to three effect summary lines) `[design]`.
- Each potion effect line formats magnitude and, when authored (`duration > 0`),
  duration (`"<name> <magnitude> pt for <duration>s"`, or `"<name> <magnitude> pt"`
  when duration is zero, or `"<name>"` when magnitude is zero) `[design]`.

## 3. External modal overlay cursor hold, scheduling, and competing owners

- Interactive Oblivion submenus drawn in `nvf-oblivion` (Persuasion, Barter,
  Spell Purchase, Training, Alchemy, Spellmaking, Enchanting, Recharge, Repair,
  Text Input, Guard Arrest, Books, Scrolls) require a free visible cursor and
  paused gameplay `[design]`.
- **Passive overlay isolation, z-order, and lifetime `[design]`:**
  non-interactive overlays (`QuestUpdated`, `Loading`) live in
  `OblivionSubmenuOverlay::passive` and draw on `OblivionPassiveOverlayRoot`
  at `GlobalZIndex(111)` (strictly below interactive `OblivionSubmenuRoot` at
  `GlobalZIndex(112)`) with `Color::NONE` and `Pickable::IGNORE` applied across
  the entire passive root subtree. While an interactive submenu is open,
  full-bleed `Loading` art is suppressed from spawning so it cannot obscure or
  intercept clicks on the modal. `QuestUpdated` expires after a finite timer
  (`PASSIVE_TOAST_DURATION_SECS`), and `Loading` clears explicitly when
  `PlayState::Loading` ends, when `progress >= 1.0`, or on its fallback timer,
  even when no interactive submenu is active.
- **Scheduling and proven gates `[design]`:**
  - `ExternalModalPreInput` runs `.before(PlaySet::Input)`. Under `is_oblivion`,
    it drains pre-`Input` `OpenOblivionSubmenu` requests and publishes
    `ExternalModalOverlay`, which immediately gates the proven live consumers on
    that opening frame: `nvf_play::player::read_input` (zeroing `MoveIntent` and
    `JUMP_HELD`), `nvf_play::player::grab_cursor` (freeing and showing the
    cursor), `nvf_play::script::hold_player`, `nvf_play::pause::open`,
    `nvf_oblivion::world_unheld` (`oblivion_combat`, `oblivion_magic`,
    `oblivion_ai`), `nvforever::npc_combat::fight`, and
    `nvforever::oblivion_world::OblivionPlayGate`. Under `!is_oblivion`,
    `reset_stale_external_modal` clears any stale `ExternalModalOverlay(true)`
    before `PlaySet::Input` so non-TES4 sessions never inherit a held flag.
  - `ExternalModalUi` runs in `PlaySet::Ui` (strictly `.before(PauseOpenSet)`
    and `.before(PauseChooseSet)`) and explicitly chains
    `forward_oblivion_altar_requests -> open_submenus -> tick_submenus -> sync_submenu_play_state -> draw_submenu_overlay`.
    UI-time requests generated during `Scripts` or `Ui` publish during
    `PlaySet::Ui` and cannot retroactively block systems that already completed
    earlier in `Input`/`Physics`/`Activation`/`Scripts` on that same frame; they
    gate `npc_combat::fight` (ordered `.after(ExternalModalUi)`) and all gated
    systems from the next frame's `ExternalModalPreInput` onward.
- **Competing-owner arbitration and Escape consumption `[design]`:**
  `sync_submenu_play_state` shares `nvf_play::script::CompetingMenuOwners` with
  `hold_player`, and both systems honor `owners.in_dialogue()` and pending
  non-`Playing` `NextState<PlayState>` transitions so releasing an Oblivion
  overlay never overwrites `Paused`, `Dialogue`, waiting script message boxes,
  or other engine menus back to `Playing`. When `Escape` dismisses the top-layer
  submenu in `tick_submenus`, it clears `just_pressed(KeyCode::Escape)` before
  `nvf_play::pause::open` (`PauseOpenSet`), `oblivion_pause::handle_keys`, and
  `oblivion_menu::journal_keys` (all ordered `.after(ExternalModalUi)`), so
  `Escape` is consumed once at the top layer.
- **Live consumers `[design]`:** `nvf_play::player::read_input`,
  `nvf_play::player::grab_cursor`, `nvf_play::script::hold_player`,
  `nvf_play::pause::open`, `nvf_oblivion::world_unheld`,
  `nvf_oblivion::oblivion_pause::handle_keys`, `nvforever::npc_combat::fight`,
  and `nvforever::oblivion_world::OblivionPlayGate`.
