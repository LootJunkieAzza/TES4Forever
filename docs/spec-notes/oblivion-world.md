# Oblivion: placed references, worldspaces and land

Game: *The Elder Scrolls IV: Oblivion*. What the records that place things in the world
and shape its ground hold, and what our world code does for Oblivion that it does not do
for New Vegas. New Vegas's side is in [cells-refs.md](cells-refs.md) and
[world-fields.md](world-fields.md). Code: `crates/fnv-world` (`placed.rs`,
`oblivion_placed.rs`, `index.rs`, `land.rs`). The layouts of every subrecord named here
are in `schemas/oblivion` and were held against the same source in
[oblivion-records.md](oblivion-records.md).

Source for every `[documented]` claim: xEdit's public definitions,
`Core/wbDefinitionsTES4.pas` with the shared helpers of `Core/wbDefinitionsCommon.pas`,
branch `dev-4.1.6` (https://github.com/TES5Edit/TES5Edit, Mozilla Public License 2.0):
the `REFR`, `ACHR`, `ACRE`, `CELL`, `WRLD`, `LAND`, `LTEX` and `CLOT` definitions. Read as
documentation; nothing is generated from it. Two subrecords of `REFR` that the file
marks as Oblivion Remastered's are left out (#32 is not ruled).

No session has had a copy of the game: nothing here is `[observed]` by us. Where the code
says something was seen in the game's files, that is quoted as the code's statement and
tagged `[hypothesis]`.

## 1. Placed references

Three record types [documented]: `REFR` places an object, `ACHR` an NPC, `ACRE` a
creature. Each names its base record in `NAME` and has its position and rotation in
`DATA`, six floats.

Record header flags [documented]: bit 10 persistent, bit 11 initially disabled, bit 15
visible when distant, on all three; `REFR` also has bit 7 "turn off fire" and bit 9
"cast shadows".

| Subrecord | On | What it is |
|---|---|---|
| `EDID` | all | an Editor ID |
| `NAME` | all | the base record |
| `DATA` | all | position and rotation |
| `XSCL` | all | scale |
| `XESP` | all | an enable parent: the parent and one yes/no, "the opposite of the parent's state" |
| `XLOD` | all | three floats of distant-LOD data |
| `XRGD` | all | ragdoll data: a list of bones, each a bone number and a position and rotation (Oblivion has no separate biped rotation) |
| `XOWN`, `XRNK`, `XGLB` | `REFR`, `ACRE` | ownership: the owner, a faction rank, a global variable. The schema has no entry for `XGLB` on `ACRE` yet |
| `XMRC` | `ACHR` | the merchant's container |
| `XHRS` | `ACHR` | a horse |
| `XTEL` | `REFR` | a door's destination: the other door and a position and rotation |
| `XLOC` | `REFR` | a lock: level, key, flags; 12 or 16 bytes |
| `XTRG` | `REFR` | a target reference |
| `XSED` | `REFR` | a tree's seed, one byte |
| `XCHG` | `REFR` | a charge, one float |
| `XHLT` | `REFR` | health, a signed 32-bit number |
| `XSOL` | `REFR` | the soul a soul gem holds, one byte |
| `XLCM` | `REFR` | a level modifier |
| `XRTM` | `REFR` | a "reference teleport marker" |
| `XCNT` | `REFR` | a count |
| `XMRK`, `FNAM`, `FULL`, `TNAM` | `REFR` | a map marker: an empty marker subrecord, its flags, its name, its type and one unused byte |
| `ONAM` | `REFR` | an empty subrecord: the door is open by default |
| `XPCI`, `FULL` | `REFR`, `ACHR` | a pair xEdit labels unused |

All `[documented]`. What the game does with each is not stated there. The readers in
`fnv-world` and `fnv-sim` were written for New Vegas and read the same signatures; each
use of one on an Oblivion reference is `[hypothesis]` that the meaning carried over.
Not read by any code yet: `XHRS`, `XSOL`, `XHLT`, `XCHG`, `XRTM`.

New Vegas's linked references, activation parents, patrol data, emittance, multibounds
and the rest of that group are not Oblivion's [documented: absent from xEdit's TES4
`REFR`; oblivion-records.md §14 lists them].

## 2. Worldspaces and cells

- A `WRLD` has a name, an optional parent worldspace (`WNAM`), a climate (`CNAM`), a
  water type (`NAM2`), a map image and map data, one byte of flags (`DATA`: small world,
  no fast travel, Oblivion-plane worldspace, no LOD water), object bounds and a music
  type (`SNAM`) [documented].
- It has no default land and water heights and no flags saying what a child takes from
  its parent: New Vegas's `DNAM` and `PNAM` are not in xEdit's TES4 `WRLD` [documented].
  The code therefore gives an Oblivion worldspace a default water height of 0 and has a
  child worldspace take land, LOD, map, water and climate from its parent
  [hypothesis for both; the code's comment says no `WRLD` of the base master has `DNAM`].
- An exterior `CELL` gives its grid position in `XCLC`, two 32-bit numbers [documented].
  The code treats an exterior cell without `XCLC` as the cell at (0, 0) when it lies in
  the file's sub-block for (0, 0) [hypothesis: the code's comment names one such cell of
  the base master; where records sit in groups is not in xEdit's definitions].
- A cell's `DATA` flags, lighting, water height and type, music and ownership:
  oblivion-records.md §10.

## 3. Land

A `LAND` record is one exterior cell's ground [documented]:

| Subrecord | What it is |
|---|---|
| `DATA` | flags: has vertex normals and height map, has vertex colours, has layers, and others |
| `VNML` | 33 rows of 33 normals, three bytes each |
| `VHGT` | one float, the offset; then 33 rows of 33 signed bytes; three unused bytes |
| `VCLR` | 33 rows of 33 colours, three bytes each |
| `BTXT` | a base layer for one quadrant: the land texture, the quadrant, the layer number |
| `ATXT`, `VTXT` | an alpha layer: the same header, then a list of cells, each a position in the quadrant and an opacity |
| `VTEX` | a list of land textures |

- How heights are built from the offset and the signed bytes (a running sum along rows,
  a fixed unit per step), the size of a cell and the meaning of a quadrant's 17 by 17
  positions are taken from New Vegas's land code unchanged [hypothesis: xEdit gives the
  layout, not the arithmetic; cells-refs.md has New Vegas's].
- A land texture `LTEX` has a texture file name (`ICON`), Havok data (material, friction,
  restitution), a specular exponent and a list of grasses [documented]. Oblivion has no
  texture-set records [documented: `TXST` is not a TES4 record type], so the ground's
  picture comes from the file name itself.
- The code turns that name into a path under the textures' `landscape` folder (adding
  the folder when the name lacks it) and looks for a normal map beside it, named with
  `_n` before the extension [hypothesis: both rules are the code's, with no source]. When
  a quadrant has no texture it uses a default file under `landscape`
  [hypothesis: the code's comment says the file is in the game's texture archive].

## 4. Base objects on the ground

- Clothing has four models [documented]: a male biped model (`MODL`), a male world model
  (`MOD2`), a female biped model (`MOD3`) and a female world model (`MOD4`), each with
  its bound radius and texture hashes, and an icon for each sex. Armour is laid out the
  same way [hypothesis for armour: read from the schema's entries, not from xEdit here].
- A placed piece of clothing is drawn with the male world model; one without it is
  treated as wearable only [hypothesis: the code's choice; its comment cites UESP's
  format page, which no session could read].
- Oblivion has no object bounds subrecord [documented: `OBND` is in no TES4 record
  definition]. The code makes a box from the model's bound radius (`MODB`), the radius
  in every direction [hypothesis: a stand-in of ours, not a rule of the original].
- The code draws these Oblivion base types where placed, besides the ones New Vegas
  draws: `FLOR`, `INGR`, `CLOT`, `APPA`, `SGST`, `SLGM`, `LVLC` [the code's list;
  hypothesis that a placed levelled creature should be drawn by this path at all].

## 5. To settle

- With the game: `fnvtool esm coverage` over the official plugins for the subrecords of
  §1, which makes their sizes `[observed]`; a count of `WRLD` records with `DNAM` or
  `PNAM` and of exterior cells without `XCLC`, with the command in the pull request.
- From UESP's format pages (read in a browser): the height arithmetic of `VHGT`, the
  quadrant numbering, and what `XRTM`, `XLOD` and the "unused" pair are.
- Whether a child worldspace takes everything from its parent, and the normal-map
  naming rule, need the running game or a page that says so.
