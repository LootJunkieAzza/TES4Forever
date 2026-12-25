# Oblivion faces and worn skin

Game: The Elder Scrolls IV: Oblivion. Scope: fnv-actor resolution, nvf-assets
materials and the nvforever actor renderer and read-ahead path.

- [documented] ARMO and CLOT BMDT carry body-slot flags. See
  [Oblivion records](oblivion-records.md), xEdit TES4 BMDT comparison.
- [hypothesis] NPC_ and RACE FGGS/FGGA/FGTS contribute shape and tint.
  Projecting the combined face through the age control to choose texture
  variants is unverified. [design] Clamp the estimate to 10–65 and select
  decade variants from 10 to 60 by midpoint, using 30 without controls.
  Prefer the base diffuse and matching age normal, then its sibling normal.
- [design] `default_oblivion_face_delta` computes a pure own-delta baseline
  for RaceMenu (`apply_live_appearance`) without copying `RACE.facegen` into
  own coefficients (preventing double-addition at `resolve`). When the exact
  winning `(race, sex)` non-player cohort is present, take its per-coordinate
  median (`FGGS`/`FGTS`, neutral `FGGA`). When absent on a shared head with a
  loaded `si.ctl` `Ctl::gender` control and compatible-head paired races,
  project along the measured within-race paired contrast (each channel using
  its own offset and direction, non-degenerate norm guard; symmetric half-step
  around a shared baseline when neither sex is present locally). When zero
  compatible evidence exists, remain neutral zero without fabricating
  sex-separation constants. RaceMenu `cancel` restores the pre-menu look.
- [design] Double HCLR channels in sRGB and cap each at 1.85 before linear
  conversion to limit highlights. Transfer a uniform neck tint to body skin.
- [hypothesis] In a TES4 mesh without a shader marker, a NiMaterialProperty
  named "skin" identifies exposed skin. Map RACE body INDX and ICON by sex
  to upper body, lower body, hands and feet. A single covered skin slot
  identifies the replacement. For several, compare the shape diffuse with
  the normalized ICON paths on loaded races, restricted to covered slots.
  [design] Only a unique slot selects the wearer's texture. Otherwise keep
  the shape diffuse. This cannot identify unlinked custom textures.
- [design] A skeleton refresh carries rest transforms by matching bone.
  Embedded idle clips leave the placed root fixed. Keep head backface
  culling and apply canonical sibling `.egt` offsets (`oblivion_ear_egt_path`
  / `head_part_egt_path`) uniformly across read-ahead prefetch, offset cache
  keys, and ear/head spawn tinting.
- [design] NPC weapon stance loading (`weapons.rs`) uses explicit `prn:`
  presence flags (`resolve_mount_bones` + `weapon_mount_pair`) to fill missing
  TES4 holster/drawn sides from the skeleton's existing sheathe resolver only
  when a `Weapon` node exists, preserving deliberately identical authored
  parents and never reparenting a skeleton root. Rider-mount animation hold
  helpers (`set_accum_root_held` / `keep_tag`) remain deferred until a live
  rider-track producer lands.
