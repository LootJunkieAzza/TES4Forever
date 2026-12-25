# Oblivion: the map of spec notes

Game: *The Elder Scrolls IV: Oblivion*. One row per system of the Oblivion code: its note,
or that it has none yet (#30). The charter's rule is notes first: a format or behaviour is
written here, each claim tagged `[documented]` (source cited), `[observed]` (how it was
read) or `[hypothesis]`, and the code is written from the note. Most of the Oblivion code
came in before its notes, so for now the work runs the other way: a note is written for
each system from public sources, the code's claims are held against it, and what has no
source is tagged `[hypothesis]` in the note or taken out of the code.

## How an Oblivion note is written

- **Name the game** in the first lines, and the code the note is for.
- **Sources** (LEGAL.md, "Sources we use"): UESP's format pages and the Construction Set
  wiki; xEdit's TES4 definitions (`Core/wbDefinitionsTES4.pas`), read as documentation,
  nothing generated from them; UESP's pages on how the game plays, each use cited by
  page; the data files of one's own copy, saying how they were read (the tool, the
  record). Not yet ruled on: Oblivion Remastered (#32). Never: the executable, the
  Construction Set's program, OBSE's source (its plugin header `PluginAPI.h` may be read
  for a capture plugin only: LEGAL.md, #83).
- **`[observed]` means the data files**, with the command a reviewer can repeat. Nothing
  can record the running original yet, so what the game *does* with the data is
  `[documented]` with its page or `[hypothesis]`.
- **A statement in the code is not a source.** "Empirically verified" with no method is
  `[hypothesis]`. Work-item ids and files that are not in the repository (`obl-w7-…`,
  "Gate-2 manifest", `D125`, `T107`, `GAP-nn`) are not citations: replace them with the
  archive path, the record or the public page.
- **`[design]`** marks a choice of ours where the original is unknown or deliberately not
  followed; it is not a fourth kind of fact. A `[design]` value is listed in the pull
  request that adds it (CONTRIBUTING.md, "Making a change").
- **No game text and no tables of what the records hold** (CONTRIBUTING.md rules 5 and 8):
  a note describes the field and cites the record; the value comes from the load order.
- Where a disagreement between the code and a source is found, the note records both and
  says which is `[documented]`. It does not pick the winner without evidence.

## The systems

"Code" names the main files; "State" is the note's, not the code's.

| System | Note | State | Code |
|---|---|---|---|
| Path grids (`PGRD`) | [oblivion-pathgrid.md](oblivion-pathgrid.md) | Layout `[documented]` from xEdit; what the game does with a grid is all `[hypothesis]` | `crates/fnv-world/src/pathgrid.rs` |
| Script function numbers, condition indices | [oblivion-script-functions.md](oblivion-script-functions.md) | 29 of 93 numbers agree with xEdit, 8 disagree, 56 have no source | `crates/fnv-script/src/oblivion.rs`, `schemas/script/oblivion_overrides.json` |
| Archives (version 103) | [bsa.md](bsa.md), "Version 103" | Written; several points `[hypothesis]` | `crates/fnv-bsa` |
| New game start | [new-game-start.md](new-game-start.md) | Being revised in #36 (another contributor's) | `crates/fnv-game/src/oblivion_chargen.rs` |
| SpeedTree (`.spt`) | [speedtree.md](speedtree.md) | Written for New Vegas's trees; Oblivion's in #36. Where the frond tag meanings came from is still asked on #30 | `crates/fnv-spt` |
| Record layouts (TES4) | [oblivion-records.md](oblivion-records.md) | Record types and subrecords compared with xEdit and the New Vegas-only ones removed from the schema; actor values, skills, actor and cell flags fixed; every entry compared field by field (176 of 311 agree, the differences are listed). Fixing those: to do, with #31 | `schemas/oblivion`, `crates/fnv-esm` |
| Placed references, worldspaces, land | [oblivion-world.md](oblivion-world.md) | The records `[documented]` from xEdit; the code's Oblivion rules (water height, parent worldspace, texture paths, bounds from the model radius) are `[hypothesis]` | `crates/fnv-world/src/placed.rs`, `oblivion_placed.rs`, `index.rs`, `land.rs` |
| Weather, climate, water types | [oblivion-sky.md](oblivion-sky.md) | The records `[documented]` from xEdit; the code's cloud colour, water fresnel and water fog rules are `[hypothesis]`, three of them tunings of ours | `crates/fnv-world/src/sky.rs`, `engine/nvforever/src/oblivion_sky.rs` |
| Scripts: where they are stored, what differs from New Vegas | [oblivion-scripts.md](oblivion-scripts.md) | The records and subrecords `[documented]` from xEdit; the compiled bytes are assumed to be New Vegas's with three differences, all `[hypothesis]` | `crates/fnv-script`, `crates/fnv-game/src/oblivion_scripts.rs` |
| The original's saves (`.ess`) | [save-files.md](save-files.md) mentions it | To do: the code cites UESP and says no save was at hand | `crates/fnv-save/src/ess.rs` |
| Attributes, skills, levelling | [oblivion-alchemy-enchant-origins.md](oblivion-alchemy-enchant-origins.md) | `RACE`/`BSGN` origin-profile and `*_with_gmst` recipe/delivery notes written (live origin reconciliation and crafting callers wired in `nvf-oblivion`); core levelling still to do | `crates/fnv-oblivion/src/rpg.rs`, `crates/fnv-game/src/oblivion_rpg.rs`, `crates/fnv-oblivion/src/magic/`, `engine/nvf-oblivion/src/oblivion_magic.rs`, `engine/nvf-oblivion/src/oblivion_menu/live_submenus.rs` |
| Magic: effects, casting, enchanting, alchemy | [oblivion-alchemy-enchant-origins.md](oblivion-alchemy-enchant-origins.md) | `RACE`/`BSGN` origin-profile reconciliation and setting-driven alchemy/enchanting recipe notes written (strength and pricing read loaded GMSTs in `preview_craft_alchemy_with_settings`); full effect/casting parity still to do | `crates/fnv-oblivion/src/magic/`, `crates/fnv-game/src/oblivion_magic/`, `engine/nvf-oblivion/src/oblivion_magic.rs` |
| Combat: melee, blocking, bows, armour | none | To do | `crates/fnv-combat/src/oblivion.rs`, `engine/nvf-oblivion/src/oblivion_combat.rs` |
| Economy, persuasion, disposition, training | none | To do; `systems.rs` and `economy_social.rs` hold two versions of some formulas | `crates/fnv-oblivion/src/economy_social.rs`, `systems.rs` |
| Crime, bounties, jail | none | To do | `crates/fnv-oblivion/src/systems.rs` |
| AI packages, schedules | [packages.md](packages.md) is New Vegas's | To do: what differs | `crates/fnv-oblivion/src/living_world.rs`, `engine/nvf-oblivion/src/ai.rs` |
| Faces, hair, body parts, animation sounds | none | To do | `crates/fnv-actor/src/oblivion_facegen.rs`, `oblivion_biped.rs`, `oblivion_anim_sounds.rs` |
| Collision layers | none | To do | `crates/fnv-collide/src/oblivion_layers.rs` |
| Menus (the interface XML), HUD | none | To do; what may come from Oblivion Remastered waits on #32 | `crates/fnv-ui/src/oblivion_xml.rs`, `engine/nvf-oblivion/src/oblivion_menu/` |
| Distant land and objects (LOD) | none | To do | `engine/nvforever/src/oblivion_world.rs` |

A new note is added to this table by the pull request that adds it.
