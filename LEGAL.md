# Legal notice

TES4Forever is a free, open-source project: a clean-room reimplementation of the engine
behaviour of *The Elder Scrolls IV: Oblivion* (the 2006 game), written from scratch in
Rust. It is built on the engine of its sister project
[NVForever](https://github.com/LootJunkieAzza/NVForever), which does the same for
*Fallout: New Vegas*, and it still carries that engine's New Vegas support. It is an
engine only. To do anything with it you need the data files of your own lawfully
purchased copy of the game.

Every rule on this page holds for both games. Where a rule names a New Vegas file or
tool (`FalloutNV.exe`, the G.E.C.K., xNVSE), the same rule holds for Oblivion's
(`Oblivion.exe`, the Construction Set, OBSE). Issue and decision numbers from before
2026-12-20 (#919 to #7965) are NVForever's.

This page describes how the project is run. It is not legal advice.

## Independence

TES4Forever is an independent, non-commercial project made by volunteers. It is not
affiliated with, endorsed by, sponsored by or otherwise connected to Bethesda Softworks,
ZeniMax Media, Microsoft, 2K Games, Obsidian Entertainment, Valve, or any other company
involved in making or publishing *The Elder Scrolls IV: Oblivion* or *Fallout: New Vegas*
or the middleware they use.

- TES4Forever contains no code from the original games, from their editors (the
  Construction Set, the G.E.C.K.) or from the Gamebryo engine.
- TES4Forever is not a replacement for buying the game. It does not run without the
  original data files and does not help anyone obtain them.
- TES4Forever does not circumvent copy protection. No game or editor executable is
  unpacked, whichever game and store it is from. (The Steam `FalloutNV.exe` has an
  encrypted code section; the project does not unpack it.)
- TES4Forever does not modify the original game. It never writes into the game folder or
  into the original's `Documents\My Games\Oblivion` or `Documents\My Games\FalloutNV`; the
  game's `Data` folder is read-only input
  ([docs/design/install-layout.md](docs/design/install-layout.md)).

## Trademark acknowledgements

*The Elder Scrolls*, *Oblivion*, *Shivering Isles*, *Knights of the Nine*, *Fallout*,
*Fallout: New Vegas* and related names and logos are trademarks or registered trademarks
of ZeniMax Media Inc. or its affiliates, among them Bethesda Softworks LLC, in the United
States and/or other countries. *The Elder Scrolls IV: Oblivion* was developed by Bethesda
Game Studios; *Fallout: New Vegas* was developed by Obsidian Entertainment.

Gamebryo, Havok, SpeedTree, FaceGen, Bink, Steam, Windows and all other product and
company names mentioned in this repository are trademarks of their respective owners.

TES4Forever's logo (the orange-on-navy "TES4 FOREVER" tile: `engine/nvforever/assets/icon.png`,
`tes4forever.ico`, `crates/nvf-launcher/assets/` and the Android launcher icons) was supplied by
the owner (2026-12-20). It uses no Bethesda logo, art or game asset.

These names are used only to say what TES4Forever is compatible with and which file formats
and behaviours it describes. Their use does not imply any affiliation or endorsement, and
the project claims no rights in them. The name "TES4Forever" refers to this project only.

## No game files distributed

This repository and its releases contain no content from the game:

- no plugins or archives (`.esm`, `.esp`, `.bsa`);
- no meshes, textures or animations (`.nif`, `.dds`, `.kf`, FaceGen `.egm`/`.egt`/`.tri`);
- no audio, voice or lip-sync files (`.ogg`, `.wav`, `.mp3`, `.lip`);
- no saves (`.ess`, `.fos`, script-extender co-saves), no executables, no screenshots or
  frames rendered from game data.
- no copied game text or values: no script source, dialogue, message, book or
  quest-objective text and no record field values. Code, tests and notes name a record by
  its FormID or EditorID and describe what it does in our own words (#6538).

The engine also adds no game content of its own. What TES4Forever adds that the game does
not have (a perk, an item, a minigame) is shipped as a code mod that registers it, not
hard-coded in the engine (#6538).

The engine is data-driven. What a quest, a guild or a DLC does is in the player's own
plugins (records, scripts, packages, dialogue conditions), and the engine runs them: it
holds no quest or DLC logic of its own and does not single out a quest, character, item
or place by FormID, EditorID or name (maintainer's decision, 2026-12-22, #29). Code that
still does so is being removed (#29). The exception is the handful of records in the
reserved range below FormID `0x800` that the original engine itself relies on (the player,
the currency, the lockpick and the like): those may be named, in both games (maintainer's
decision, 2026-12-23, #29).

`.gitignore` blocks these file types so they cannot be committed by accident.

Testing does need material derived from the game: reference outputs ("goldens"), dumps,
captures from the running game and reference screenshots. These are produced by each
developer from their own copy and stay private, in a folder outside the repository. They
are never committed or published.

What the repository does contain is our own description of the game's file formats and
behaviour (`docs/spec-notes/`, `schemas/`) and the tools that read your copy of the data.
Those descriptions name records, fields, Editor IDs and file paths where that is needed to
explain a format or cite an observation. Quotations from documentation are kept short and
cite their source; descriptions of scripting functions are written in our own words.

The engine itself shows a handful of short on-screen phrases that are not in the data
files and so cannot be read from your copy, such as a terminal's prompts or the sneak
words. These are kept to short functional words and are tagged where they are defined
(for the terminals, [docs/spec-notes/hacking.md](docs/spec-notes/hacking.md) §8). Where
the load order defines the text as a game setting, that setting wins. Otherwise a label
may be:

- a name or term that the data files' own shown text already uses, such as
  "S.P.E.C.I.A.L.", which FalloutNV.esm writes in perk descriptions and messages (for
  Oblivion, a term Oblivion.esm's own shown text uses); it is
  spelled as the data spells it and the record is cited where the label is defined;
- a word or short phrase seen on the original's screen in the running game, tagged
  `[observed: …]` with where it was seen (a screenshot or capture of the running original,
  kept privately) and checked in game (maintainer's decision, 2026-12-03, #5560);
- otherwise the project's own wording.

Where the original's wording names a brand from the game's fiction, TES4Forever uses its own
wording instead.

What is never used is text read out of the program itself: string tables or text pulled
from `Oblivion.exe`, `FalloutNV.exe` or any other game or editor binary with a strings tool, hex editor,
disassembler, debugger or memory dump, and bulk dumps of the built-in game-setting
values. Text copied from a wiki or guide that quotes the game is still the game's text
and is not used either (#27). The game's own dialogue, quest text, messages, names, notes and menu layouts are read at run
time from your game's files and are not in this repository.

## How we learnt the game's behaviour and recreated it

TES4Forever follows a clean-room process, in the spirit of OpenMW.

**Sources we use**

1. *Public documentation.* Community and vendor documentation of the file formats and
   the scripting language: the UESP format pages, the Construction Set wiki, the
   G.E.C.K. wiki, the script extenders' public command documentation, Microsoft's DDS
   documentation, the xEdit project's record definitions (Mozilla Public License 2.0) and
   the niftools `nif.xml` description of NIF blocks. xEdit's definitions and `nif.xml`
   are read as documentation and re-expressed in this project's own data format
   (`schemas/`); no code from either is included and no code is generated from them
   ([schemas/README.md](schemas/README.md)). One data file is extracted from xEdit's
   definitions by script: `tools/capture/script_functions.py --xedit` reads the script
   functions' condition indices and parameter types from `wbDefinitionsFNV.pas` into
   `schemas/script/functions.json` (names, numbers and types only, cited as `xedit_index`
   or `xedit_param_types`), which the compiler's parameter table reads. That is the
   definitions used as documentation, in data, not their code (owner decision 2026-11-18,
   #3006). Mod Organizer 2's source code (GPL-3.0, the same licence as TES4Forever) may also
   be read as documentation for how MO2 lays out its instance and profile files; no code
   from it is copied, and any claim taken from it cites the MO2 file or function
   (maintainer decision 2026-12-10, #7251).
   UESP's pages on how the game plays (its formulas, and the constants in them) are a
   source too, each use cited by page (owner decision 2026-12-23, #33). That does not
   lift the rules below on game text and on tables of record values: what the load
   order holds is read from the load order.
   A default for an Oblivion game setting that `Oblivion.esm` leaves out may be kept in
   code when it cites the Construction Set Wiki page for that setting (owner decision
   2026-12-24, #28). Each default carries its own citation, a value in the load order
   always wins, and the rule below on bulk dumps of the built-in values stays.
   The ruling on xEdit's definitions above holds for its Oblivion (TES4) definitions as it
   does for New Vegas's (owner decision 2026-12-23, #33).
2. *The data files of a lawfully purchased copy.* We read the game's own archives and
   plugins and record what is in them: counts, layouts that decode with nothing left
   over, files that can be rewritten byte for byte.
3. *The running original game.* For New Vegas, we observe what the unmodified game does
   from the outside: `nvf_capture`, a plugin for the xNVSE script extender, runs unattended jobs
   and records results such as item counts, quest stages, positions over time and
   screenshots. It works only through xNVSE's public plugin interface and the game's own
   script language; it uses no game memory addresses and no game data structures
   ([docs/spec-notes/xnvse-capture.md](docs/spec-notes/xnvse-capture.md)). There is no
   such plugin for Oblivion yet (#33): until there is, an Oblivion fact tagged
   `[observed]` is one read from the data files, and says how it was read, or one measured
   by the geometry capture described next.
4. *Geometry the running Oblivion hands to Direct3D 9* (owner decision 2026-12-23, #80).
   To learn how a SpeedTree `.spt` file becomes branches, fronds and leaves, the geometry
   the unmodified game sends through the public Direct3D 9 interface may be recorded, on
   these terms:
   - The capture tool filters while it records. Only vertex and index data, the vertex
     layout and the draw parameters are written to disk; shader bytecode, shader
     disassembly and textures never are. A tool that records the whole call stream, such
     as an unmodified apitrace, is not used. The tool or its configuration is committed,
     so that others can repeat the measurement.
   - Nothing is disassembled or unpacked, nothing is read from the game's memory beyond
     the buffers it hands to Direct3D, and no function of the game or of its SpeedTree
     library is hooked.
   - Test `.spt` files are written from scratch where possible. Edited game files and all
     captures stay private.
   - What is learnt goes into `docs/spec-notes/speedtree.md` first, in plain language,
     with the method, the game version and the date. Captured vertex tables are not
     copied into notes, code or tests.
   - What cannot be worked out this way stays `[hypothesis]`. Capturing anything else,
     shader constants included, needs a new decision by the owner.

   This covers Oblivion only, not New Vegas.

**Sources we do not use**

- No leaked source code or debug symbols, from any platform.
- No decompiled or disassembled game or editor code, for either game. Nothing of
  `Oblivion.exe` or the Construction Set is read. Of the New Vegas executable, only
  unencrypted data was read (version resource, import table, plain strings and the type
  names they include), to identify the game build and the third-party components it uses
  ([docs/spec-notes/layer0-install.md](docs/spec-notes/layer0-install.md)).
- No source code of a script extender (OBSE, xOBSE, xNVSE, JIP LN and the others): only
  their public documentation is read. For OBSE and xOBSE that includes one file of the
  source distribution, the plugin header `PluginAPI.h`, which the Construction Set wiki
  names as the plugin interface's documentation (owner decision 2026-12-23, #83). It is
  read for interface facts only, to write a capture plugin for the running Oblivion;
  nothing is copied from it, and it is not a source for engine code. Every other OBSE or
  xOBSE source file, header or implementation, stays unread.
- No code or notes from other projects whose provenance does not meet these rules; such
  projects are not opened. Before this rule was tightened (2026-10-30), one such project,
  nv-rs, whose own policy admits leaked debug symbols and translated decompiled code, was
  used once, to cross-check NIF animation layouts already taken from `nif.xml` and the
  data. No code or layout was taken from it, and that cross-check has since been
  replaced by the data alone: every animation file in the game and its add-ons decodes
  exactly and re-encodes byte for byte ([docs/design/layer2.md](docs/design/layer2.md)).

**From notes to code**

- Every format and behaviour is first written down in plain language in
  [docs/spec-notes/](docs/spec-notes/). Each factual claim is tagged `[documented]` (with
  the source cited), `[observed]` (measured on a real install or in the running game) or
  `[hypothesis]` (not yet verified). Offsets, opcodes and field meanings are never
  invented.
- The implementation is written from those notes, not from the original program.
- Each layer is checked twice: against independent readers written from the same notes
  (`tools/capture/oracle_*.py`), and against captures from the original game, by the
  parity lab ([parity-lab/README.md](parity-lab/README.md)).

Contributions are accepted on the same terms: by contributing you confirm that your work
follows these rules and that you have the right to submit it, and each commit is signed
off under the [Developer Certificate of Origin](https://developercertificate.org/)
([CONTRIBUTING.md](CONTRIBUTING.md#licence)).

## Mods we reimplement, with permission

For New Vegas data, TES4Forever (as NVForever does) plays three minigames from other authors' mods, all by
[Luke2172](https://www.nexusmods.com/newvegas/users/523258) ([Ko-fi](https://ko-fi.com/luke2172)):

| Mod | Version | Nexus Mods page |
|---|---|---|
| Pool Tables Of The Mojave | 4 | <https://www.nexusmods.com/newvegas/mods/100097> |
| Dart Boards Of The Mojave | 3 | <https://www.nexusmods.com/newvegas/mods/100118> |
| Five Finger Fillet | 2 | <https://www.nexusmods.com/newvegas/mods/100243> |

**Permission.** Each mod's Nexus description says "Everything in this mod is free to use"
(read 2026-11-24). Luke2172 also wrote to the contributor on 2026-11-24: "Please use my
resources however you want just give credit as appropriate."

**How.** Our code for each game is a clean-room reimplementation written from the mod's
public files (its scripts, menus, plugin and meshes), described first in plain language in
`docs/spec-notes/pool.md`, `darts.md` and `fillet.md`. No script text is copied, and no file
of the mods is shipped: the player installs the mods from Nexus Mods, and the game plays
with their records, models and sounds. The credit is in those notes.

## Licence

TES4Forever is free software, licensed under the **GNU General Public License, version 3 or
(at your option) any later version** (`GPL-3.0-or-later`). The full text is in
[LICENSE](LICENSE). Copyright belongs to the TES4Forever contributors.

The program is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY;
without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.

This licence covers TES4Forever's own code, schemas and documentation. It does not cover,
and grants no rights in, *The Elder Scrolls IV: Oblivion*, *Fallout: New Vegas* or their
data files, which remain the property
of their owners and subject to the terms under which you bought the game.

Third-party Rust crates that TES4Forever depends on keep their own licences (MIT,
Apache-2.0 and similar permissive licences, and a few MPL-2.0 crates). The allowed set is
enforced by `cargo deny` ([deny.toml](deny.toml),
[docs/design/dependencies.md](docs/design/dependencies.md)). Every release archive
carries `THIRD-PARTY-LICENSES.txt`: each package the programs are built from, its
licence and where its source is, and the licence texts the packages ship.

The launcher (`tes4forever-launcher`) carries egui's fallback fonts (`epaint_default_fonts`:
Hack, Ubuntu-Light, Noto Emoji and two icon fonts), unmodified, under their own licences,
among them the SIL Open Font Licence 1.1 and the Ubuntu Font Licence 1.0. They are font data shipped beside the program,
not part of TES4Forever's code, and keep their own licences; the owner allowed them on
2026-11-15 (the exception in [deny.toml](deny.toml)). Their texts are in
`THIRD-PARTY-LICENSES.txt`.

`crates/nvf-dlss-files/src/nvngx_dlss.license.txt` is NVIDIA's licence text for
its DLSS files, copied unchanged from NVIDIA's Streamline 2.14.16 release archive. It is
NVIDIA's text, not under TES4Forever's licence, and is included only so that a player can read
and accept it in the game or the launcher before choosing to download NVIDIA's files from NVIDIA's own
release (Download DLSS…, [docs/dlss.md](docs/dlss.md)). TES4Forever ships no NVIDIA binary:
the files come from NVIDIA's release on the player's request, and nothing of them is hosted,
mirrored or bundled by the project.

The Windows launcher offers two AMD FidelityFX SDK 2.4.0 Vulkan upscaling DLLs on the
player's explicit acceptance ([owner decision 2026-12-01, #5046](https://github.com/LootJunkieAzza/NVForever/pull/5046)). AMD lists both signed files under the MIT
exception in its [v2.4.0 licence](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/blob/v2.4.0/docs/license.md).
The launcher shows AMD's applicable text verbatim from
`crates/nvf-dlss-files/src/ffx/amd-fidelityfx.license.txt`. The files come from AMD's
own release repository on the player's request. TES4Forever ships no AMD DLLs.

The capture plugin `nvf_capture` is a separate program that runs inside the original
*Fallout: New Vegas*. It is under the same licence with an additional permission under GPLv3 section 7
to be combined with the game and the xNVSE script extender
([tools/capture/nvf_capture/LICENSE-EXCEPTION.txt](tools/capture/nvf_capture/LICENSE-EXCEPTION.txt)).
