# Oblivion: record types and subrecords, the schema against xEdit

Game: *The Elder Scrolls IV: Oblivion*. What `schemas/oblivion/*.json` says the game's
records hold, held against a public description. The container (records, groups,
subrecords, compression) is in [esm.md](esm.md), written for New Vegas; what differs in
Oblivion's files is not yet in a note. This note is the first pass asked for by #30 and
#31: which record types and which subrecords exist. The fields inside each subrecord are
compared for a sample only (§5).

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

Still to do from §7: step 3 for every other struct, and the rest of step 4.
