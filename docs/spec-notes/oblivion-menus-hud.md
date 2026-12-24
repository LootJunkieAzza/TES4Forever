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
- `load_oblivion_magic_hook` merges restored `custom_spells`, `custom_potions`,
  and `custom_enchantments` into `OblivionMenuCache`, and
  `OblivionMenuCache::ensure_loaded` preserves pre-populated custom entries and
  merges `OblivionMagicRuntime`'s custom maps across first-open plugin loading
  `[design]`.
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
- **Passive toast separation `[design]`:** non-interactive overlays
  (`QuestUpdated`, `Loading`) live in `OblivionSubmenuOverlay::passive` and draw
  on `OblivionPassiveOverlayRoot` with `Color::NONE` and `Pickable::IGNORE` (no
  fullscreen scrim or picking theft), so a toast arriving before, after, or in
  the same frame as an interactive submenu never displaces it or releases
  `ExternalModalOverlay`.
- **Scheduling and earliest blocked phase `[design]`:**
  - `ExternalModalPreInput` runs `.before(PlaySet::Input)`. Under `is_oblivion`,
    it drains pre-`Input` `OpenOblivionSubmenu` requests and publishes
    `ExternalModalOverlay`, blocking `PlaySet::Input`, `Physics`, `Activation`,
    `Scripts`, `oblivion_combat`, `oblivion_magic`, `npc_combat::fight`,
    `oblivion_ai`, and `oblivion_world` on that opening frame. Under
    `!is_oblivion`, `reset_stale_external_modal` clears any stale
    `ExternalModalOverlay(true)` before `PlaySet::Input` so non-TES4 sessions
    never inherit a held flag.
  - `ExternalModalUi` runs in `PlaySet::Ui` and explicitly chains
    `forward_oblivion_altar_requests -> open_submenus -> tick_submenus -> sync_submenu_play_state -> draw_submenu_overlay`.
    Late requests generated during `Scripts` or `Ui` publish in `PlaySet::Ui`
    and block `npc_combat::fight` (ordered `.after(ExternalModalUi)`) and all
    subsequent frames' `PlaySet::Input` onward (no gate can retroactively undo
    `Input`/`Scripts` work that already completed earlier in the same frame).
- **Competing-owner arbitration and Escape consumption `[design]`:**
  `sync_submenu_play_state` shares `nvf_play::script::CompetingMenuOwners` with
  `hold_player` and inspects pending `NextState<PlayState>`. It sets
  `took_menu_state` only when transitioning from `Playing` with no competing
  owner or pending non-`Playing` state, and refuses to transition back to
  `Playing` on close whenever another owner (`Paused`, `Dialogue`, `ActiveMenu`,
  `WaitMenu`, terminal, lockpick, console, recipe, repair, table games, or
  script message box) or pending higher-priority transition holds state. When
  `Escape` dismisses the top-layer submenu in `tick_submenus`, it clears
  `just_pressed(KeyCode::Escape)` and `oblivion_menu::journal_keys` runs
  `.after(ExternalModalUi)` with an `overlay.active.is_some()` guard so `Escape`
  is consumed once at the top layer.
- **Live consumers `[design]`:** `nvf_play::player::grab_cursor`,
  `nvf_play::script::hold_player`, `nvf_oblivion::world_unheld`,
  `nvforever::npc_combat::fight`, and `nvforever::oblivion_world::OblivionPlayGate`.
