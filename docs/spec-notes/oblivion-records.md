# Oblivion: record types and subrecords, the schema against xEdit

Game: *The Elder Scrolls IV: Oblivion*. What `schemas/oblivion/*.json` says the game's
records hold, held against a public description. The container (records, groups,
subrecords, compression) is in [esm.md](esm.md), written for New Vegas; what differs in
Oblivion's files is not yet in a note. This note is the first pass asked for by #30 and
#31: which record types and which subrecords exist. The fields inside each subrecord are
compared for a sample in §5 and for every entry in §9.

**Source.** xEdit's public record definitions, `Core/wbDefinitionsTES4.pas` with the shared
helpers of `Core/wbDefinitionsCommon.pas`, branch `dev-4.1.6`
(https://github.com/TES5Edit/TES5Edit, Mozilla Public License 2.0). Read as documentation
and described in our own words; nothing in the repository is generated from them
(LEGAL.md, "Sources we use"; owner decision 2026-12-23, #33). Every `[documented]` below
means "xEdit's TES4 definition says so".

**xEdit's file also describes Oblivion Remastered.** Four places in it are marked as
applying only to that release (`IsTES4R`), for example two subrecords of placed
references. Whether Remastered may be a source is not ruled (#32), so those parts are
left out of this note and must not be copied into the schema until it is.

**Method and its limits.** The lists in §2 to §4 were made by a throwaway script, kept
outside the repository, that reads each record definition in xEdit's file, follows the
shared helpers it names, and collects the subrecord signatures; they were then spot-checked
by hand. A signature xEdit builds in a way the script does not follow would be reported
here as missing from xEdit, so §3 says "not found", not "does not exist". No copy of the
game was at hand: nothing here is `[observed]`, and how often a subrecord occurs in the
game's files is not known to this note.

## 1. Where the schema stood before §8

- `schemas/oblivion` began as a copy of `schemas/fnv` (schemas/README.md). It held 109
  record types and 724 subrecord entries under them: 560 marked `hypothesis`, 110
  `observed`, 54 `documented`. The `documented` ones cite xEdit by name in their note, but
  the names they cite are of xEdit's New Vegas definitions (for example the `PACK`
  entries) [hypothesis: read from the notes' wording].
- An `observed` entry here means that the subrecord's size was found to fit its
  occurrences in the official plugins (schemas/README.md; many such entries carry no
  note). That shows a size, not what the fields mean (#31).

## 2. Record types

xEdit defines 65 record types for Oblivion [documented]. The schema has 63 of them (and,
since §8, no others); the
two it lacks are the file header `TES4` (read in code, as in New Vegas) and `PLYR`, which
xEdit calls "Player Reference".

**46 record types of the schema were not Oblivion's** [documented: absent from xEdit's
TES4 definitions]. They are New Vegas's and were carried over:

`ADDN`, `ALOC`, `AMEF`, `ARMA`, `ASPC`, `BPTD`, `CAMS`, `CCRD`, `CHAL`, `CHIP`, `CMNY`, `CPTH`, `CSNO`, `DEHY`, `DOBJ`, `ECZN`, `EXPL`, `FLST`, `HDPT`, `HUNG`, `IDLM`, `IMAD`, `IMGS`, `IMOD`, `IPCT`, `IPDS`, `LGTM`, `LSCT`, `LVLN`, `MESG`, `MSET`, `MSTT`, `MUSC`, `NOTE`, `PERK`, `PGRE`, `PROJ`, `PWAT`, `RADS`, `REPU`, `RGDL`, `SCOL`, `SLPD`, `TACT`, `TERM`, `TXST`.

While they were there, a file that contained one would have been decoded by a New Vegas
layout. `HDPT`, `LVLN`, `IDLM`, `PROJ` and `EXPL` are among them, so Oblivion code that
asks the schema for head parts, levelled NPCs, idle markers, projectiles or explosions is
asking for something the game's files do not have [hypothesis: whether any code does was
not checked here].

## 3. Subrecords the schema has and xEdit's TES4 definition of the record does not

32 of the 63 shared record types carry 199 such subrecords. Most are
recognisably New Vegas's (pick-up and put-down sounds, weapon mods, repair lists, VATS
data, map-marker reputation). Each is `[hypothesis]` at best for Oblivion and a candidate
for removal; none should be raised to `documented`.

| Record | xEdit's name | In the schema, not found in xEdit's TES4 definition |
|---|---|---|
| `ACHR` | Placed NPC | `INAM`, `TNAM` |
| `ACRE` | Placed Creature | `INAM`, `TNAM` |
| `ACTI` | Activator | `INAM`, `RNAM`, `VNAM`, `WNAM` |
| `ALCH` | Potion | `YNAM`, `ZNAM` |
| `AMMO` | Ammunition | `DAT2`, `ONAM`, `QNAM`, `RCIL`, `YNAM`, `ZNAM` |
| `ARMO` | Armor | `BMCT`, `BNAM`, `DNAM`, `SNAM`, `TNAM`, `YNAM`, `ZNAM` |
| `BOOK` | Book | `YNAM`, `ZNAM` |
| `CELL` | Cell | `IMPF`, `LTMP`, `XCAS`, `XCET`, `XCIM`, `XCMO`, `XNAM` |
| `CLAS` | Class | `ATTR` |
| `CONT` | Container | `RNAM` |
| `CREA` | Creature | `CNAM`, `EAMT`, `LNAM`, `NAM4`, `NAM5`, `PNAM`, `TPLT`, `VTCK` |
| `CSTY` | Combat Style | `CSSD` |
| `DIAL` | Dialog Topic | `INFC`, `INFX`, `PNAM`, `TDUM` |
| `EFSH` | Effect Shader | `NAM7` |
| `FACT` | Faction | `WMI1` |
| `INFO` | Dialog response | `ANAM`, `DNAM`, `KNAM`, `LNAM`, `NAM3`, `NEXT`, `RNAM`, `SNAM`, `SNDD`, `TCFU` |
| `KEYM` | Key | `RNAM`, `YNAM`, `ZNAM` |
| `LSCR` | Load Screen | `WMI1` |
| `LVLI` | Leveled Item | `LVLG` |
| `MISC` | Misc. Item | `RNAM`, `YNAM`, `ZNAM` |
| `NPC_` | Non-Player Character | `DNAM`, `EAMT`, `NAM4`, `NAM5`, `NAM6`, `NAM7`, `PNAM`, `TPLT`, `VTCK` |
| `PACK` | Package | `CNAM`, `IDLA`, `IDLC`, `IDLF`, `IDLT`, `INAM`, `PKAM`, `PKDD`, `PKE2`, `PKED`, `PKFD`, `PKPT`, `PKW3`, `PLD2`, `POBA`, `POCA`, `POEA`, `PTD2`, `PUID`, `TNAM` |
| `QUST` | Quest | `NAM0`, `NNAM`, `QOBJ` |
| `RACE` | Race | `NAM2`, `ONAM`, `VTCK`, `YNAM` |
| `REFR` | Placed Object | `BNAM`, `CNAM`, `INAM`, `MMRK`, `MNAM`, `NNAM`, `RCLR`, `WMI1`, `XAMC`, `XAMT`, `XLRM`, `XLTW`, `XMBO`, `XMBP`, `XNDP`, `XOCP`, `XORD`, `XPOD`, `XPRM`, `XPTL`, `XRAD`, `XRDO`, `XRMR`, `XSRD`, `XSRF`, `XTRI` |
| `REGN` | Region | `RDID`, `RDMO`, `RDSB`, `RDSI` |
| `SOUN` | Sound | `ANAM`, `GNAM`, `HNAM`, `RNAM` |
| `STAT` | Static | `BRUS`, `RNAM` |
| `WATR` | Water | `DNAM`, `NNAM`, `XNAM` |
| `WEAP` | Weapon | `CRDT`, `DNAM`, `EAMT`, `EFSD`, `INAM`, `MWD1`, `MWD2`, `MWD3`, `MWD4`, `MWD5`, `MWD6`, `MWD7`, `NAM0`, `NAM6`, `NAM7`, `NAM8`, `NAM9`, `NNAM`, `SNAM`, `TNAM`, `UNAM`, `VANM`, `VATS`, `VNAM`, `WMI1`, `WMI2`, `WMI3`, `WMS1`, `WMS2`, `WNAM`, `WNM1`, `WNM2`, `WNM3`, `WNM4`, `WNM5`, `WNM6`, `WNM7`, `XNAM`, `YNAM`, `ZNAM` |
| `WRLD` | Worldspace | `DNAM`, `IMPF`, `IMPS`, `INAM`, `NAM3`, `NAM4`, `NNAM`, `ONAM`, `PNAM`, `XNAM`, `ZNAM` |
| `WTHR` | Weather | `ANAM`, `BNAM`, `INAM`, `LNAM`, `ONAM`, `PNAM` and six whose first byte is 0 to 5 followed by `IAD` (not determined: xEdit may spell these another way) |

The other 31 shared record types have no such subrecord: every subrecord the
schema lists for them is one xEdit's TES4 definition also lists (shared subrecords such as
the Editor ID, name, model and icon are kept in `common.json` and were not counted).

`common.json` also holds shared subrecords that no TES4 record definition of xEdit uses,
among them the object bounds `OBND`, the destruction data (`DEST`, `DSTD`, `DSTF`,
`DMDL`, `DMDT`), `EITM`, `ETYP`, `REPL`, `BIPL`, `COED`, the model texture swaps (`MODS`,
`MO2S` to `MO4S`, `MODD`, `MOSD`) and a group of placed-reference subrecords (`XAPD`,
`XAPR`, `XATO`, `XEMI`, `XEZN`, `XLKR`, `XMBR`, `XPRD`, `XPWR`, `XRDS` and others)
[documented: not in xEdit's TES4 definitions; New Vegas's].

## 4. Subrecords xEdit's TES4 definition has and the schema does not

Checked by hand, so this list is short and not complete:

| Record | Subrecord | What xEdit says it is |
|---|---|---|
| `CELL` | `XTLI` | a threat level, one u32 |
| `CELL` | `XLRL` | unknown |
| `REFR` | `XHLT` | health, one i32 |
| `REFR` | `XSOL` | the soul a soul gem holds, one u8 |
| `STAT` | `DMTL` | a list of texture hashes for the distant model |
| `SCPT`, `QUST` | `SCHD` | an older form of the script header |

All `[documented]`.

## 5. Fields: a sample

Five structures the engine leans on, compared field by field. "Agrees" means the same
sizes in the same order with the same meaning.

| Subrecord | Result |
|---|---|
| `WEAP` `DATA` | Agrees in size and order. xEdit reads the weapon type as one byte followed by three unused bytes; the schema reads the four bytes as one number. xEdit reads value and health as unsigned, the schema as signed. |
| `LIGH` `DATA` | Agrees, flag names included; value and weight are optional in both. |
| `ARMO` `DATA` | Agrees in size and order. xEdit shows the armour number divided by 100, so the stored number is a hundred times the shown rating [documented]; the schema entry does not say so. Signedness of value and health differs as for weapons. |
| `CELL` `DATA` | One byte of flags in both. Bit 3 differs: the schema calls it "No LOD Water" (New Vegas's name), xEdit's TES4 definition gives it another meaning, to do with hiding land in exteriors and with Oblivion-plane interiors. Bits 0, 1, 2, 5, 6 and 7 agree. |
| `NPC_` `ACBS` (the schema's `Tes4Acbs`) | Sizes and order agree: flags, then six 16-bit numbers. **The flag names do not.** xEdit's TES4 definition names bits 0, 1, 3, 4, 7, 9, 13, 14, 15 and 20. The schema agrees on 0, 1, 3, 4 and 9, names 7 differently, and gives 13, 14, 15 and 20 New Vegas meanings (missing arms and head, opening doors) where xEdit has rumours, summoning, persuasion and corpse checks. The schema also names bits 2, 5, 11, 12, 16, 17, 18, 21 and 22, which xEdit's TES4 NPC definition does not have. The entry is marked `observed`. |

So a structure marked `observed` can carry New Vegas field names. Every struct of the 63
record types needs this comparison before its fields are relied on; that work is not done.

## 6. Actor values

`common.json`'s `ActorValue` type is the New Vegas list (it holds Perception and Action
Points) and is wrong for Oblivion (#31). xEdit's TES4 definitions number Oblivion's actor
values 0 to 71, with -1 for none [documented]:

0 Strength, 1 Intelligence, 2 Willpower, 3 Agility, 4 Speed, 5 Endurance, 6 Personality, 7 Luck, 8 Health, 9 Magicka, 10 Fatigue, 11 Encumbrance, 12 Armorer, 13 Athletics, 14 Blade, 15 Block, 16 Blunt, 17 Hand To Hand, 18 Heavy Armor, 19 Alchemy, 20 Alteration, 21 Conjuration, 22 Destruction, 23 Illusion, 24 Mysticism, 25 Restoration, 26 Acrobatics, 27 Light Armor, 28 Marksman, 29 Mercantile, 30 Security, 31 Sneak, 32 Speechcraft, 33 Aggression, 34 Confidence, 35 Energy, 36 Responsibility, 37 Bounty, 38 Fame, 39 Infamy, 40 Magicka Multiplier, 41 Night Eye Bonus, 42 Attack Bonus, 43 Defend Bonus, 44 Casting Penalty, 45 Blindness, 46 Chameleon, 47 Invisibility, 48 Paralysis, 49 Silence, 50 Confusion, 51 Detect Item Range, 52 Spell Absorb Chance, 53 Spell Reflect Chance, 54 Swim Speed Multiplier, 55 Water Breathing, 56 Water Walking, 57 Stunted Magicka, 58 Detect Life Range, 59 Reflect Damage, 60 Telekinesis, 61 Resist Fire, 62 Resist Frost, 63 Resist Disease, 64 Resist Magic, 65 Resist Normal Weapons, 66 Resist Paralysis, 67 Resist Poison, 68 Resist Shock, 69 Vampirism, 70 Darkness, 71 Resist Water Damage.

(The names are xEdit's labels, not text taken from the game.)

## 7. What follows for the schema (#31)

In this order, each step a change to `schemas/oblivion` with this note as its source:

1. Remove the 46 record types of §2 and the subrecords of §3, or keep one only with an
   observation that it occurs in Oblivion's files.
2. Replace the `ActorValue` type with the list of §6.
3. Compare each remaining struct with xEdit's TES4 definition as in §5, fix the names,
   and only then mark it `documented` with the definition's name in its note.
4. Add the subrecords of §4.

The engine reads some of these by name, so each step needs the code that uses the entry
checked in the same change.

## 8. What has been applied (#31, first change)

- **Removed:** the 46 record types of §2, and 179 of the subrecords of §3: those whose own
  note in the schema said they occur nowhere in the official plugins. Two sources agree on
  each of them (xEdit's TES4 definition does not have it; the schema's earlier count found
  none), so they went. 27 types that only those entries used went with them.
- **Kept, as `hypothesis`:** the other subrecords of §3 (26, among them the `PACK`, `WRLD`
  and `WTHR` entries that cited xEdit's New Vegas definitions as `documented`, and `REGN`
  `RDMO`). Their notes now say xEdit's TES4 definition does not list them. `RDMO` is a
  disagreement: the schema says it was seen in Oblivion's files as the region's music
  type; xEdit's TES4 definition has the music type under another signature, `RDMD`. Left
  as it was, to be settled on the data.
- **Actor values and skills:** `ActorValue` and `ActorValueI8` are the list of §6; `Skill`
  (what a book teaches) is numbered 0 to 20 in the order of the skills in §6, -1 for none
  [documented: xEdit `wbSkillEnum`]. A race's skill bonuses use actor value numbers
  [documented: xEdit `wbMajorSkillEnum`].
- **`ACBS`:** two types now, one for `NPC_` and one for `CREA`, each with the flag names of
  xEdit's TES4 definition [documented]. A creature's bits are: 0 biped, 1 essential, 2
  weapon and shield, 3 respawn, 4 swims, 5 flies, 6 walks, 7 the level is an offset, 9 no
  low-level processing, 11 and 12 no blood spray and decal, 15 to 17 no head, right arm,
  left arm, 18 no combat in water, 19 no shadow, 20 no corpse check. Before, both record
  types shared one list with New Vegas names, so the engine read an NPC's "no persuasion"
  bit as "no head" and never saw a creature's swims, flies and walks bits.
- **`CELL` `DATA` bit 3** carries xEdit's TES4 name. `fnv-world` still reads that bit by
  number as New Vegas's "No LOD Water" for both games [hypothesis that this is wrong for
  Oblivion; not changed here].
- **Added:** `CELL` `XTLI`, `REFR` `XHLT` and `XSOL` (§4). `DMTL`, `XLRL` and `SCHD` are
  not added yet.

**An open disagreement the change exposes.** Flag bit 7 of `ACBS` is, by xEdit's TES4
definition, "PC Level Offset", and the level field beside it "Level (offset)": the actor's
level is the player's plus a signed offset [documented for the names; the arithmetic is
`[hypothesis]`]. The Oblivion code computes New Vegas's rule instead (the field as a
multiplier in thousandths of the player's level). The loader reads the new name into the
same switch, so behaviour is unchanged by this change; the levelling rule needs its own
note and fix.

Still to do from §7 after this first change: step 3 (done in §9) and the rest of step 4.

## 9. The fields, entry by entry (#31, second change)

All 311 subrecord entries left in `schemas/oblivion` were held against xEdit's TES4
definitions by a second throwaway script (outside the repository). It reads xEdit's
definition of each subrecord into a list of fields (size, name, flag and enum names),
following shared helpers and taking the Oblivion branch where the file chooses by game,
and compares that with the schema's entry. Limits: names are compared loosely (shared
words, a short list of synonyms), so a wrong name that shares a word with the right one
passes; unions and a few helpers are not followed (group D); nothing here is `[observed]`.

| Group | Entries | Meaning |
|---|---|---|
| A | 176 | Same sizes in the same order, names agree |
| B | 28 | Same sizes, a name or a flag or enum label differs |
| E | 13 | Same total size, cut into fields differently |
| C | 21 | Sizes differ, or one side leaves the subrecord undecoded |
| D | 17 | Not compared: a union or helper the script does not follow |
| N | 56 | Not compared: no definition of that subrecord found for the record |

**Applied to the schema:** the 176 of group A carry a note saying so. 105 of them were
`hypothesis` and are now `documented`; the 58 `observed` and 13 `documented` keep their
mark. Nothing else was changed: the differences below are findings, not yet fixes. The
schema now stands at 136 `documented`, 108 `observed`, 67 `hypothesis`.

### 9.1 Group B: what differs

Differences that are only wording (a position's fields named x, y, z on one side and
position and rotation on the other; "spell" for "actor effect"; a yes/no field that the
schema writes as a one-bit flag) are left out. The rest:

| Entry | Schema | xEdit's TES4 definition |
|---|---|---|
| `NPC_` and `CREA` `AIDT`, the services flags | bits 2, 4, 5 and 6 named for alcohol, food, chems and stimpaks (New Vegas's); no names for 7, 8, 11, 12, 13 | bit 2 clothing, 4 ingredients, 7 lights, 8 apparatus, 11 spells, 12 magic items, 13 potions; 5 and 6 unused. Weapons, armour, books, miscellaneous, training, recharge and repair (0, 1, 3, 10, 14, 16, 17) agree |
| `CREA` `CSDT`, sound type | names types 10 to 19 | lists types 0 to 9 only |
| `CELL` `XCMT` | "Unused" | the cell's music type |
| `FACT` `CNAM` | "Unused" | a crime gold multiplier |
| `DOOR` `FNAM`, flags | bit 4 "Sliding Door"; no name for bit 0 | bit 0 marks an Oblivion gate; no bit 4 |
| `WRLD` `DATA`, flags | bits 5, 6 and 7 named (LOD noise, fall damage, water adjustment) | bit 2 marks an Oblivion-plane worldspace; no bits 5 to 7 |
| `EYES` `DATA` | three flags (playable, not male, not female) | one yes/no: playable |
| `RACE` `DATA`, flags | bit 2 "Child" | one yes/no: playable |
| `QUST` `QSDT` | two flags (complete, fail) | one yes/no: complete |
| `LVLI` `LVLF` | bit 2 "Use All" | no bit 2 |
| `REFR` `FNAM`, map marker flags | names bit 2 | no bit 2 |
| `LTEX` `HNAM`, material type | stops at 14 | goes on to the stair materials, 15 and up |
| `NPC_` `DATA`, `CREA` `DATA` | 4 and 10 fields | the same bytes as 31 and 17 fields (each skill and attribute named); names not compared |

All `[documented]` on xEdit's side. The services flags and the `AIDT` and `DATA` fields
are read by name in `fnv-game`'s actor loader, so fixing them is a change to code as well.

### 9.2 Group E: same bytes, cut differently

`ALCH` `SCIT`; `ARMO` `BMDT`; `CLAS` `DATA`; `CLOT` `BMDT`; `ENCH` `ENIT`, `SCIT`; `IDLE` `DATA`; `INGR` `SCIT`; `NPC_` `FNAM`; `RACE` `SNAM`; `SPEL` `SPIT`, `SCIT`; `WEAP` `DATA`.

For `SCIT` (four records) the schema reads the last eight bytes as single bytes where
xEdit has a 32-bit number and four more; for `BMDT` the schema reads one 32-bit number
where xEdit has a 16-bit set of body slots and two bytes of flags; `WEAP` `DATA` is §5's.
Each needs a look before its fields are used.

### 9.3 Group C: sizes differ

- **The schema begins as xEdit does and then has more, optional, fields:** `CELL` `XCLC`
  and `XCLL`, `DIAL` `DATA`, `FACT` `DATA`, `QUST` `DATA`, `INFO` `TRDT`. The extra
  fields are New Vegas's; in Oblivion's files they should never be present
  [hypothesis], and they should go.
- **xEdit has a layout where the schema keeps raw bytes:** `CSTY` `CSTD`, `FURN` `MNAM`,
  `RACE` `ATTR`, `REGN` `RDOT`, `PGRD` `PGRR`, `PGRI` and `PGRL`
  ([oblivion-pathgrid.md](oblivion-pathgrid.md); the path grid code reads these itself),
  `ROAD` `PGRP` and `PGRR`.
- **A list on one side, one value or a fixed count on the other:** `NPC_` `ENAM`, the
  animation name lists `KFFZ` and `NIFZ`, `LAND` `VTEX`, `REGN` `RDGS`. These are ways
  of writing the same thing, except `NPC_` `ENAM`, where xEdit has a list of eyes and the
  schema one FormID.

### 9.4 Not compared

- Group D (unions and unfollowed helpers): `CLMT` `TNAM`; `CREA` `NIFT`; `EFSH` `DATA`; `GMST` `DATA`; `MGEF` `DATA`; `MISC` `DATA`; `PACK` `PKDT`, `PLDT`, `PTDT`; `REFR` `TNAM`, `XLOC`, `XSED`; `SOUN` `SNDD`, `SNDX`; `WATR` `DATA`; `WTHR` `NAM0`, `FNAM`.
- Group N: `AMMO` `ANAM`, `ENAM`; `ARMO` `ANAM`, `ENAM`; `BOOK` `ANAM`, `ENAM`; `CELL` `LNAM`, `XTLI`; `CLOT` `ANAM`, `ENAM`; `IDLE` `CTDT`; `INFO` `CTDT`, `SCHD`; `LAND` `VNML`, `VHGT`, `VCLR`, `BTXT`, `ATXT`, `VTXT`; `NPC_` `FGGS`, `FGGA`, `FGTS`; `PACK` `PLD2`, `PTD2`, `IDLC`, `IDLT`, `IDLA`, `CNAM`, `PKED`, `PKE2`, `PKFD`, `PKPT`, `PKW3`, `PUID`, `PKAM`, `PKDD`, `POBA`, `POEA`, `POCA`, `INAM`, `TNAM`, `CTDT`; `RACE` `FGGS`, `FGGA`, `FGTS`; `REGN` `RDMO`, `RDSD`; `WEAP` `ANAM`, `ENAM`; `WRLD` `NAM3`, `NAM4`, `DNAM`, `IMPS`, `IMPF`, `OFST`; `WTHR` `PNAM`. Most are the subrecords §8 kept as `hypothesis` because xEdit's
  TES4 definition does not list them; the others (the enchantment pair `ANAM` and `ENAM`,
  the FaceGen data, the land data, `CTDT`, `SCHD`) sit behind helpers the script did not
  follow and need a look by hand.

### 9.5 What was left after this pass

The entries of §9.1 and §9.3 (first bullet): fixed in §10. §9.2, the rest of §9.3 and
groups D and N: still open. The shared subrecords of `common.json` were not part of this
pass.

## 10. The differences of §9, fixed (#31, third change)

Each entry below now follows xEdit's TES4 definition [documented] and says so in its
note. No engine code changed: the code reads these by number or by subrecord, or reads
a name that Oblivion's entry no longer carries and so finds nothing, as it should.

| Entry | Now |
|---|---|
| `AIDT` services flags (`NPC_`, `CREA`) | Oblivion's names: 0 weapons, 1 armour, 2 clothing, 3 books, 4 ingredients, 7 lights, 8 apparatus, 10 miscellaneous, 11 spells, 12 magic items, 13 potions, 14 training, 16 recharge, 17 repair. The engine reads these flags by number, and the numbers it uses for weapons, armour, books, miscellaneous, training, recharge and repair are the same in both games. Its constants for alcohol, food, chems and stimpaks (bits 2, 4, 5, 6) mean other things in Oblivion [a caution for code that uses them on an Oblivion actor; none was found] |
| `CREA` `CSDT` | types 0 to 9 only |
| `CELL` `XCMT` | "Music", one byte (it was an unused byte) |
| `FACT` `CNAM` | "Crime Gold Multiplier" |
| `DOOR` `FNAM` | 0 Oblivion gate, 1 automatic door, 2 hidden, 3 minimal use |
| `WRLD` `DATA` | 0 small world, 1 no fast travel, 2 Oblivion-plane worldspace, 4 no LOD water |
| `EYES` `DATA`, `RACE` `DATA` flags, `QUST` `QSDT` | one named bit each (playable; playable; completes the quest) |
| `LVLI` `LVLF`, `REFR` `FNAM` | bits 0 and 1 only |
| `LTEX` `HNAM` | material types 15 to 29 (the stair form of each of 0 to 14) and 30 (elevator) added |
| `CELL` `XCLC` | two coordinates, 8 bytes |
| `CELL` `XCLL` | nine fields, 36 bytes |
| `DIAL` `DATA` | one byte, types 0 to 6 |
| `FACT` `DATA` | one byte of flags |
| `QUST` `DATA` | flags (bits 0, 2, 3) and priority, 2 bytes |
| `INFO` `TRDT` | 16 bytes, emotions 0 to 6 |

For the last six, the removed fields were optional ones after Oblivion's, so a file of
the documented size decodes as before. If Oblivion's files do hold a longer form
somewhere, the decoder will now report the extra bytes instead of naming them with New
Vegas's names [hypothesis that they never do; the earlier counts in the schema's notes
give one size each, the documented one, for `XCLL`, `DIAL` `DATA`, `FACT` `DATA`, `QUST`
`DATA` and `TRDT`].

**Not changed, and why:**

- `AIDT`'s skill-taught byte stays an unsigned number in the schema (xEdit: signed, with
  the skill names), and `NPC_` and `CREA` `DATA` stay as they are (§9.1, last row): their
  shape is what the actor loader reads, so they change with that code.
- Group E (§9.2): reviewed in §11. The raw-bytes entries and lists of §9.3: reviewed in
  §12. Groups D and N: reviewed in §13.

## 11. Group E reviewed by hand (#31, fourth change)

The 13 entries of §9.2, each read against xEdit's TES4 definition.

**Nine agree** [documented]; the two sides only cut the same bytes differently, and the
schema keeps its form:

| Entry | The difference in form |
|---|---|
| `SCIT` in `ALCH`, `ENCH`, `INGR`, `SPEL` | script, magic school, a four-character visual effect code, one yes/no (hostile), padding. xEdit reads the code as one number, the schema as four bytes |
| `BMDT` in `ARMO`, `CLOT` | xEdit: 16 body slot flags, one byte of general flags, one unused byte. The schema: one 32-bit set of flags, the general ones at bits 16, 17, 22 and 23. Same bits, same names |
| `CLAS` `DATA` | the last two bytes are unused in both |
| `RACE` `SNAM` | two bytes, unknown in both |
| `WEAP` `DATA` | xEdit reads the type as one byte and three unused, the schema as one number (§5) |

**Four were wrong and are fixed:**

| Entry | Was | Is, by xEdit's TES4 definition |
|---|---|---|
| `ENCH` `ENIT` | type (weapon, apparel only), two "unused" numbers, three flags | type (scroll, staff, weapon, apparel), charge amount, enchantment cost, one yes/no (the cost is not calculated), padding |
| `SPEL` `SPIT` | type with New Vegas's names, "cost unused", "level unused", flags | type (spell, disease, power, lesser power, ability, poison), cost, level (five ranks, novice to master), eight flags, padding |
| `IDLE` `DATA` | New Vegas's layout: animation section, loop counts, replay delay, flags | the parent and the previous idle, two FormIDs. The animation group section is `ANAM`, one byte |
| `NPC_` `FNAM` | "Face/NPC Flags" | two bytes, meaning unknown |

The magic code already read `ENIT` and `SPIT` from the raw bytes at these offsets, so
only the schema's names were wrong for them.

**`IDLE` needed code.** The loader in `fnv-game` read every idle the New Vegas way: the
section and loop counts from `DATA`, the parent and previous idle from `ANAM`. For an
Oblivion idle that took the low bytes of the parent's FormID as section and loop counts
and found no parent at all. It now takes the section from `ANAM` when `ANAM` is a single
number, and the two links from `DATA` when `ANAM` does not hold them; New Vegas records
are read as before. Oblivion has no loop counts or replay delay in the record
[documented: absent from xEdit's TES4 definition], so an Oblivion idle is played once
unless something else repeats it [hypothesis: what the original does between plays is
not known]. Whether the top bits of Oblivion's `ANAM` byte carry New Vegas's two flags
("loose", "must return a file") is `[hypothesis]`: xEdit uses the same reader for both
games' section byte, and the loader treats them alike.

## 12. The raw-bytes entries and lists of §9.3 reviewed (#31, fifth change)

The 15 entries where one side kept raw bytes or wrote a list differently.

**Eight now have xEdit's layout** [documented]:

| Entry | Layout |
|---|---|
| `CSTY` `CSTD` | the combat style's standard block: dodge and left/right chances, six dodge timers, idle timers, block and attack chances, the bonuses to attack and power attack, the five power attack directions, hold timers, eight flags, the acrobatic dodge chance; then, optional: two range multipliers, two switch distances, three standoff distances, the rushing attack chance and distance multiplier, and a last yes/no. 84 bytes required, 124 in full |
| `RACE` `ATTR` | eight base attributes for male, then eight for female, one byte each. It was named "Unused" |
| `REGN` `RDOT` | region objects, 52 bytes each: the object, a parent index, density, clustering, slopes, eight flags, two radii, heights, sink and size variances, three angle variances |
| `PGRD` `PGRR`, `PGRI`, `PGRL` | as in [oblivion-pathgrid.md](oblivion-pathgrid.md). `PGRR` is written as a flat list of 16-bit indices, since the grouping by point cannot be expressed in the schema |
| `ROAD` `PGRP`, `PGRR` | the same 16-byte points as a path grid; the connections are positions, three floats each |

**Seven agree or stay** [documented unless said]:

- `FURN` `MNAM`: four bytes of marker flags in both; xEdit does not name the bits.
- `CREA` `KFFZ` and `NIFZ`, `NPC_` `KFFZ`: lists of strings in both.
- `REGN` `RDGS`: the grass and four more bytes, unused in xEdit, "unknown" here.
- `NPC_` `ENAM`: xEdit allows a list of eyes; the schema's earlier count found one
  FormID in every occurrence, so it stays a single one [hypothesis that no plugin has
  two].
- `LAND` `VTEX`: xEdit has a list of any length; the schema fixes it at 64 and is marked
  `observed` [left as it is; a land record with another count would not decode].

**One disagreement kept visible.** For `CSTD` xEdit makes the first 92 bytes required;
the schema's earlier note says records of 84 bytes were seen. The entry takes 84 as
required so that both decode.

**What this changes in a game.** The combat style loader in `fnv-game` reads `CSTD` by
field name, and for Oblivion it found only raw bytes, so every Oblivion combat style had
the defaults (never block, always attack, no power attacks, no dodging). With the
layout, and the field names the New Vegas schema uses for the same fields, an Oblivion
actor's combat style now carries its record's values. No code changed. Whether the
combat code uses those values as the original does is a separate question and is
`[hypothesis]` throughout. The Oblivion-only tail (range multipliers, switch and standoff
distances, the last yes/no) is decoded and not read by anything yet.

`RACE` `ATTR` is decoded and read by RaceMenu (`engine/nvf-play/src/chargen.rs`,
`crates/fnv-game/src/oblivion_chargen.rs`) [documented for layout; design]:

- RaceMenu displays and commits the winning record's sex-specific `RACE` `ATTR` base
  attributes (male slice first, female slice second).
- On commit, `apply_race_menu` runs when the player changes race or sex, or during
  character creation while `race_base_attributes` is `None` (so keeping the player
  record's default race and sex still initializes the race's attributes and derived pools).
- On an untouched reopen where `race_base_attributes` is already `Some`, RaceMenu
  preserves existing attributes, magicka bonuses, caps, depleted pools, and authored look.
- When a `RACE` record omits `ATTR`, RaceMenu never invents placeholder attributes or
  overwrites existing `race_base_attributes`; it updates only identity and any race
  magicka bonus delta.
- When the player's current effective race is absent from the playable catalogue, preview
  and untouched commit preserve the current identity without silently switching to row 0.

## 13. The 73 entries the script could not compare, by hand (#31, sixth change)

**26 have nothing to compare:** they are the subrecords §8 kept as `hypothesis` because
xEdit's TES4 definition of the record does not list them (19 of `PACK`, five of `WRLD`,
`REGN` `RDMO`, `WTHR` `PNAM`). They stay as they are.

**36 agree** [documented]:

- the enchantment and its capacity, `ENAM` and `ANAM`, in `AMMO`, `ARMO`, `BOOK`, `CLOT`
  and `WEAP`;
- the FaceGen data `FGGS`, `FGGA`, `FGTS` (50, 30 and 50 floats) in `NPC_` and `RACE`;
- the land data `VNML`, `VHGT`, `VCLR` (33 by 33) and the layer headers `BTXT`, `ATXT`;
- `CLMT` `TNAM`, `MISC` `DATA`, `REGN` `RDSD`, `WTHR` `FNAM`, `CELL` `XTLI`, `INFO` `SCHD`
  (raw in both), `GMST` `DATA` (raw here; a string, integer or float by the setting's
  name), `PACK` `PKDT` in its two sizes (flag and type names not compared);
- after the fixes below: the older condition `CTDT` in `IDLE`, `INFO` and `PACK`, `PACK`
  `PLDT` and `PTDT`, `SOUN` `SNDX`;
- with a difference of form only: `REFR` `XSED` (xEdit: one byte, the tree's seed, the
  rest unused; here a 4-byte form read as one number), `REFR` `TNAM` in its 2-byte form.

**Fixed:**

| Entry | Was | Is, by xEdit's TES4 definition |
|---|---|---|
| Conditions: `CTDA` (shared) and `CTDT` | after the two parameters, New Vegas's "run on" and a reference | after the two parameters, unused bytes |
| `SOUN` `SNDX` | flag names up to bit 12 | eight flags, bits 0 to 7 |
| `PACK` `PLDT` | location types 0 to 7 | 0 to 5 |
| `PACK` `PTDT` | target types 0 to 3 and an optional fourth field | types 0 to 2, three fields |
| `REFR` `XLOC`, the 16-byte form | level, key, flags, then four unknown bytes | level, key, four unused bytes, then the flags |
| `CELL` `LNAM` | New Vegas's light template flags | removed (not Oblivion's; the schema's count found none) |

**Two of these change what the game does.** The condition reader in `fnv-game` took the
four bytes after a condition's parameters as New Vegas's "run on" choice: 1 ran the
condition on the target, 2 on a named reference, and so on. In Oblivion those bytes are
unused, so whatever they hold no longer redirects a condition; an Oblivion condition
runs on its subject, or on the target when its type byte says so [documented for the
layout; `[hypothesis]` that the bytes were ever non-zero in the game's files]. And a
16-byte lock record now has its "leveled lock" flag read from the right byte.

**Not settled (11):**

- `EFSH` `DATA` (224 bytes), `MGEF` `DATA`, `WATR` `DATA`, `WTHR` `NAM0`: long structures
  or ones xEdit reads through a chooser; sizes look alike, the fields were not compared.
- `CREA` `NIFT`: the schema reads one 32-bit number; xEdit's TES4 definition has a list
  of model texture hashes there. Left as it is [hypothesis].
- `SOUN` `SNDD`: xEdit gives it `SNDX`'s fields; kept as raw bytes.
- `REFR` `XLOC` in a 20-byte form and `REFR` `TNAM` in a 4-byte form: not in xEdit's
  TES4 definition.
- `LAND` `VTXT`, `WRLD` `OFST`, `PACK` `PKDT`'s flag names: xEdit's definition was not
  found or is raw there.

That closes the comparison of §9: of the 311 entries, 26 are New Vegas leftovers kept as
`hypothesis`, 11 are not settled, and the rest agree with xEdit's TES4 definitions or
were changed to. `common.json`'s other shared subrecords: §14.

## 14. The shared subrecords of `common.json` (#31, seventh change)

The 77 subrecords the schema keeps once for all records, each held against every use of
the signature in xEdit's TES4 definitions (the script of §9, then by hand for those behind
helpers).

**36 agree** [documented]: the Editor ID, name, icon and description strings; the model
file names with their bound radii and texture hashes (`MODL`, `MODT`, `MOD2` to `MOD4`,
`MO2B` to `MO4B`, `MO2T` to `MO4T`); `SCRI`; the script's compiled bytes, source,
variable names and references (`SCDA`, `SCTX`, `SCVR`, `SCRO`, `SCRV`); ownership (`XOWN`,
`XRNK`); `XSCL`, `XLCM`, `XMRC`, `XCNT`, `XACT`, `XLOD`, `XRGD`; `CNTO`; `ICO2`; the
effect item `EFIT` and `SCIT`; and the two condition forms after §13.

**Five fixed:**

| Entry | Was | Is, by xEdit's TES4 definitions |
|---|---|---|
| `MODB` | four unknown bytes | the model's bound radius, one float |
| `EFID` | a FormID | the magic effect's four-character code, as one 32-bit number |
| `XESP` | two flags | the parent and one yes/no (the opposite of the parent's state) |
| `SCHR` | a 16-bit type and 16 bits of flags ("Enabled") | a 32-bit type: object, quest or effect |
| `SLSD` | variable types 0 to 5 (the higher ones the New Vegas script extender's) | one yes/no byte: the variable is an integer |

None of these changes what the game does: the model loader reads `MODB` from the raw
bytes; the effect loader in `fnv-game` read `EFID` through the schema as a FormID's
number and now accepts the plain number too (one line of code, found by its tests); the
script reader finds the same type names as before; and
the loader already treats every Oblivion script as enabled, in code, because the flag is
New Vegas's. An Oblivion reference's "pop in" flag now always reads as off.

**36 are not in xEdit's TES4 definitions of any record** and are New Vegas's: object
bounds `OBND`, the destruction data (`DEST`, `DSTD`, `DMDL`, `DMDT`, `DSTF`), the
alternate texture lists and FaceGen model flags (`MODS`, `MO2S` to `MO4S`, `MODD`,
`MOSD`), the small icons (`MICO`, `MIC2`), `ETYP`, `EITM`, `REPL`, `BIPL`, `COED`, `DODT`,
and the placed-reference group (`XEZN`, `XRGB`, `XPRD`, `XPPA`, `XRDS`, `XHLP`, `XDCR`,
`XLKR`, `XCLP`, `XAPD`, `XAPR`, `XATO`, `XEMI`, `XMBR`, `XIBS`, `XPWR`). They are
`hypothesis` and say so in their notes. They are kept, not removed, because the schema
holds no count of them in Oblivion's files: for the per-record subrecords of §8 two
sources agreed before one was removed, and here there is only one. A run of
`fnvtool esm coverage` over the official plugins that shows none of them occurs is what
lets them go [the command a reviewer with the game can run; schemas/README.md].

With this, every entry of `schemas/oblivion` has been held against xEdit's TES4
definitions once.

## 15. The 11 entries §13 left unsettled (#31, eighth change)

| Entry | Result |
|---|---|
| `EFSH` `DATA` | The 224-byte form agrees with xEdit's TES4 definition field for field [documented]. The optional fields the schema had after it were New Vegas's and could never be read in a record of exactly 224 bytes; removed. The 96-byte old form stays raw |
| `MGEF` `DATA` | Agrees field for field [documented]. The schema named none of the flags; it now has xEdit's 23 names. The associated item is a weapon, armour, creature or actor value, chosen by the flags |
| `WATR` `DATA` | xEdit's full form is 102 bytes: eleven floats (wind, waves, sun power, reflectivity, fresnel, scroll speeds, fog near and far), three colours, a blend byte, two groups of five floats, the damage as the last 16 bits. The schema now reads a 102-byte record that way and still keeps the 2-byte form (the damage alone) and the other old sizes as they were |
| `WTHR` `NAM0` | The same 160 bytes: ten groups (sky upper, fog, clouds lower, ambient, sunlight, sun, stars, sky lower, horizon, clouds upper) of four colours (sunrise, day, sunset, night). The schema writes them as one list of colours; left so |
| `CREA` `NIFT` | xEdit has a counted list of models, each a list of texture hashes. The schema reads four bytes as one number, which is that list's count when it is zero. Left so [hypothesis that no creature has a non-empty list; the earlier count gives one size] |
| `LAND` `VTXT` | Agrees: a position, two unused bytes, an opacity |
| `WRLD` `OFST` | Raw bytes in xEdit; 32-bit offsets here. Left so |
| `PACK` `PKDT` | The schema names neither the flags nor the type, so nothing disagrees. The names are still to be added, with the package note |
| `SOUN` `SNDD` | The same fields as `SNDX` in xEdit; kept as raw bytes, since the schema has no count of its sizes |
| `REFR` `XLOC`, 20-byte form; `REFR` `TNAM`, 4-byte form | Not in xEdit's TES4 definition. They stay in the schema's unions as `hypothesis` |

**One disagreement kept visible.** The schema's earlier note says old water records of 42,
62 and 86 bytes were seen. Those are not the sizes at which xEdit's optional groups end
(60, 80 and 100 before the damage). Which is right needs the game's files.

Nothing here changes what the game does: the water loader takes the damage from the last
two bytes of the raw data, which is where xEdit has it. One reader takes a magic effect
flag by name through the schema: the New Vegas stats page looks for "Detrimental". An
Oblivion effect's bit 2 now carries that name, with the same meaning in xEdit's TES4
definition, so that page would mark such an effect where before it could not.
