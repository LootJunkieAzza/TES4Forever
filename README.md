# TES4Forever

An open-source, clean-room reimplementation of the engine of **The Elder Scrolls IV: Oblivion**, in the
spirit of OpenMW and a sister project of
[NVForever](https://github.com/LootJunkieAzza/NVForever). It runs on the data files of
*your own copy* of the game; it ships no Bethesda content and contains no Bethesda,
Gamebryo or Creation Engine code.

TES4Forever is not affiliated with or endorsed by Bethesda Softworks, ZeniMax Media or
Microsoft.

**Status: just started.** There is no playable build yet. This page says how the project
is meant to work; each part below is marked as planned until it exists.

## Getting started

No builds are published yet. When they are:

1. Own and install *The Elder Scrolls IV: Oblivion* (base game; DLC optional).
2. Download a build from the [releases page](https://github.com/LootJunkieAzza/TES4Forever/releases)
   and unpack it **outside** the game folder.
3. Run `tes4forever.exe` (or `./tes4forever.sh` on Linux) and point it at your game folder
   when asked.

TES4Forever will never write into the game folder. Its settings, saves and logs will live in
`Documents\My Games\TES4Forever`.

## Mods

Planned, the way NVForever does it:

- **Mod Organizer 2:** add `tes4forever.exe` to MO2's executables and start it from there, so
  it loads the plugins ticked in MO2, in MO2's order.
- **Without a mod manager:** put the mod in the game's `Data` folder and turn its plugin
  on in `Documents\My Games\TES4Forever\plugins.txt`. TES4Forever keeps its own list, so the
  original game's mod list is not changed.

Script extender functions (OBSE) are planned as engine code: scripts that call them run
without the plugin `.dll` files, which TES4Forever will never load.

## Building from source

Nothing to build yet. The engine will be written in [Rust](https://rustup.rs), like
NVForever's.

## Community

Chat, questions and playtesting: the NVForever [Discord](https://discord.gg/3HsVrsXSb).

## Bugs

Once there is a build, report bugs and differences from the original in the
[issues](https://github.com/LootJunkieAzza/TES4Forever/issues). Never attach game files.

## Contributing

Pull requests are welcome. The clean-room rules are NVForever's: read its
[CONTRIBUTING.md](https://github.com/LootJunkieAzza/NVForever/blob/main/CONTRIBUTING.md)
first. In short: no leaked or decompiled source, no game data in the repository, and
every format fact written down with where it came from.

## Support

TES4Forever is free. If you'd like to support it: [ko-fi.com/lootjunkieazza](https://ko-fi.com/lootjunkieazza).
Donations buy nothing extra; you still need your own copy of the game.

## Licence

GPL-3.0-or-later; see [LICENSE](LICENSE).
