# Oblivion: menus and HUD

Game: *The Elder Scrolls IV: Oblivion*. Behaviour of the Oblivion journal menus
(Magic and Inventory) and the shared player castable-spell list used by both the
Magic Menu and live spell casting. Code:
`engine/nvf-oblivion/src/oblivion_menu/magic.rs`,
`engine/nvf-oblivion/src/oblivion_menu/inventory.rs`,
`engine/nvf-oblivion/src/magic_render.rs`,
`engine/nvforever/src/oblivion_magic_render.rs`. Interface XML layout and HUD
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
- Unknown FormIDs (absent from loaded `OblivionMagicData::spells`) are skipped
  without fabricating spell rows or cast targets `[design]`.

## 2. Runtime-brewed potions in Inventory

- Potions brewed during play live in `OblivionMagicData::potions` and may have
  no base `ALCH` entry in `SimState::forms` `[design]`.
- When an inventory entry has no form-table record,
  `oblivion_menu::inventory::read_snapshot` falls back to its
  `OblivionMagicData::potions` definition (`ItemKind::Aid`, weight, value,
  optional icon path, name, and up to three effect summary lines) `[design]`.
- Each potion effect line formats magnitude and, when authored (`duration > 0`),
  duration (`"<name> <magnitude> pt for <duration>s"`, or `"<name> <magnitude> pt"`
  when duration is zero, or `"<name>"` when magnitude is zero) `[design]`.

## 3. External modal overlay cursor hold and world pause

- Interactive Oblivion submenus drawn in `nvf-oblivion` (Persuasion, Barter,
  Spell Purchase, Training, Alchemy, Spellmaking, Enchanting, Recharge, Repair,
  Text Input, Guard Arrest, Books, Scrolls — everything except non-interactive
  `QuestUpdated` toasts and `Loading` screens) require a free visible cursor and
  paused gameplay `[design]`.
- **Live producer (`is_oblivion`-gated) `[design]`:**
  `oblivion_menu::live_submenus::install` initializes
  `nvf_play::ExternalModalOverlay` and runs `sync_submenu_play_state` in
  `PlaySet::Ui` strictly under `.run_if(is_oblivion)` (Fallout: New Vegas and
  Fallout 3 never run it). When an interactive submenu opens, it sets
  `ExternalModalOverlay(true)`, frees and shows the primary window cursor, and
  transitions `PlayState::Playing -> PlayState::Menu`. When the submenu closes,
  it clears `ExternalModalOverlay(false)` and restores `PlayState::Playing` if
  no other engine menu (`ActiveMenu`, `WaitMenu`) is open.
- **Live consumers `[design]`:**
  - `nvf_play::player::grab_cursor` keeps the pointer unlocked while
    `ExternalModalOverlay::held(...)` is true.
  - `nvf_play::script::hold_player` does not revert `PlayState::Menu` to
    `PlayState::Playing` while `ExternalModalOverlay::held(...)` is true.
  - `nvf_oblivion::world_unheld`, `nvforever::npc_combat`, and
    `nvforever::oblivion_world::OblivionPlayGate` pause Oblivion combat, AI,
    and world simulation on the same frame an external modal opens.
