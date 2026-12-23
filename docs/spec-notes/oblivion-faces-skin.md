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
  No sex-specific geometry is synthesized for missing data.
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
  culling and apply sibling EGT offsets to ear and head shapes separately.
  This note makes no claim about weapon mounts or animation sounds.
