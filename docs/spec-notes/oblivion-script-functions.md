# Oblivion: script function numbers and condition indices

Game: *The Elder Scrolls IV: Oblivion*. Which number means which function in compiled
scripts and in conditions (`CTDA`), where Oblivion differs from the New Vegas table the
engine starts from (`schemas/script/functions.json`). The differences live in
`schemas/script/oblivion_overrides.json` and as constants in
`crates/fnv-script/src/oblivion.rs`. The bytecode itself: [scripts.md](scripts.md) (New
Vegas; what of it holds for Oblivion is not yet written down).

Source for every `[documented: xEdit]` claim: xEdit's public definitions,
`Core/wbDefinitionsTES4.pas`, branch `dev-4.1.6` (https://github.com/TES5Edit/TES5Edit,
Mozilla Public License 2.0), the table `wbConditionFunctions` (200 entries: index, name,
parameter types). Read as documentation; the names and numbers below are compared by hand
and by a throwaway script, and nothing is generated from the file into the repository
(LEGAL.md, "Sources we use"; owner decision 2026-12-23, #33).

No session has had a copy of the game: nothing here is `[observed]` by us.

## 1. What the code claims

- 93 functions get an Oblivion number, a name and a parameter layout in
  `oblivion_overrides.json`; the Rust file repeats them as constants under the comment
  "Key empirically verified Oblivion opcodes". No method is given. 45 of the 93 have no
  note; 48 have a note, most of them counting uses in the official plugins (some with
  Editor IDs of the scripts), which shows the number occurs but not how its name was
  found (#30).
- One begin-block code, `0x000D`, is named `OnAlarm` for Oblivion (in New Vegas with
  xNVSE the same code is `Function`) [hypothesis: the note says "34 vanilla blocks" and
  names no source].
- 34 condition indices get parameter types (`ctda_param_types`). All 34 are indices
  xEdit's table has; the types have not been compared with xEdit's yet (§5).

## 2. The rule that ties the two numberings

A condition's function index plus `0x1000` is that function's opcode in compiled scripts.
For New Vegas this is `[observed]` on the functions checked there
([script-functions.md](script-functions.md), "The xEdit rule"). For Oblivion it is
`[hypothesis]`: the same editor lineage, not checked on Oblivion's data by us. Everything
in §3 that speaks of opcodes rests on it.

## 3. The code against xEdit's condition table

### 3.1 Agree with xEdit's condition table (29)

Index, then the name both use. `[documented: xEdit]` as a condition index; as a script opcode
(index + 0x1000) only by the rule of §2.

39 GetDisease, 40 GetVampire, 41 GetClothingValue, 43 SameRace, 48 GetGold, 102 IsTorchOut, 103 IsShieldOut, 104 IsYielding, 116 GetCrimeGold, 122 GetCrime, 125 IsGuard, 127 CanPayCrimeGold, 129 GetPCIsClass, 134 SameRaceAsPC, 171 IsPlayerInJail, 190 GetAmountSoldStolen, 195 GetPCFactionMurder, 197 GetPCFactionSteal, 199 GetPCFactionAttack, 227 HasVampireFed, 249 GetPCFame, 251 GetPCInfamy, 305 GetInvestmentGold, 306 IsActorUsingATorch, 312 GetPCMiscStat, 327 IsRidingHorse, 329 IsTurnArrest, 339 IsPlayersLastRiddenHorse, 365 GetPlayerInSEWorld.


### 3.2 Same index, another name (8)

| Index | Opcode | Name in the code | xEdit's name at that index | Where xEdit has the code's name |
|---|---|---|---|---|
| 109 | 0x106D | `GetWeaponAnimType` | `GetWeaponSkillType` | index 108 |
| 224 | 0x10E0 | `GetIsBirthsign` | `GetIsPlayerBirthsign` | nowhere |
| 225 | 0x10E1 | `GetBribeAmount` | `GetPersuasionNumber` | nowhere |
| 228 | 0x10E4 | `GetIsClass` | `GetIsClassDefault` | index 68 |
| 229 | 0x10E5 | `GetPCIsClassSpecialization` | `GetClassDefaultMatch` | nowhere |
| 315 | 0x113B | `GetLastPersuasion` | `GetTotalPersuasionNumber` | nowhere |
| 318 | 0x113E | `IsContinuingPackagePCNear` | `GetIdleDoneOnce` | index 150 |
| 323 | 0x1143 | `GetServiceRefusal` | `WhichServiceMenu` | nowhere |

### 3.3 Not in xEdit's condition table (56)

Opcode and the name the code gives it. xEdit lists condition functions only, so it neither
confirms nor contradicts these. Each is `[hypothesis]` until §5 is done; 25 of them carry a
note in `oblivion_overrides.json`, which at most counts uses in the plugins and does not say
how the name was matched to the number.

0x1000 `MessageBox`, 0x101E `Cast`, 0x1059 `Message`, 0x1075 `SetCrimeGold`, 0x1076 `ModCrimeGold`, 0x1077 `GetCrimeKnown`, 0x1078 `PosWorld`, 0x107B `PayFine`, 0x107C `PayFineThief`, 0x107E `GotoJail`, 0x10A9 `ModFactionReaction`, 0x10B5 `IsActorDetected`, 0x10BF `ModAmountSoldStolen`, 0x10C0 `CloseCurrentOblivionGate`, 0x10C2 `SetPCExpelled`, 0x10C4 `SetPCFactionMurder`, 0x10C6 `SetPCFactionSteal`, 0x10C8 `SetPCFactionAttack`, 0x10D1 `SetForceRun`, 0x10D8 `SetDoorDefaultOpen`, 0x10D9 `ShowClassMenu`, 0x10DB `ShowBirthsignMenu`, 0x10DE `CloseOblivionGate`, 0x10E2 `VampireFeed`, 0x10EA `ShowSpellmaking`, 0x10EB `ShowEnchantment`, 0x10F0 `SetClass`, 0x10F8 `ModPCFame`, 0x10FA `ModPCInfamy`, 0x10FC `SetPCFame`, 0x10FD `SetPCInfamy`, 0x110F `ModPCSkill`, 0x111B `SetCellFullName`, 0x111C `SetActorFullName`, 0x1124 `PlayMagicEffectVisuals`, 0x1126 `StopMagicEffectVisuals`, 0x112A `EnableLinkedPathPoints`, 0x112B `DisableLinkedPathPoints`, 0x1130 `SetInvestmentGold`, 0x1134 `ResetFallDamageTimer`, 0x1137 `ModPCMiscStat`, 0x1141 `SetNoRumors`, 0x1145 `RefreshTopicList`, 0x114D `EssentialDeathReload`, 0x114E `SetShowQuestItems`, 0x1154 `SetActorRefraction`, 0x1156 `SetRigidBodyMass`, 0x1164 `ShowDialogSubtitles`, 0x1165 `ForceCloseOblivionGate`, 0x1167 `CreateFullActorCopy`, 0x1168 `DeleteFullActorCopy`, 0x116B `PurgeCellBuffers`, 0x116C `SetPlayerInSEWorld`, 0x116E `PushActorAway`, 0x116F `SetActorsAI`, 0x1170 `ClearOwnership`.

## 4. What follows

- **§3.2 is a disagreement to resolve, not a ruling.** At eight indices the code and xEdit
  give different names, and for three of them (`GetWeaponAnimType`, `GetIsClass`,
  `IsContinuingPackagePCNear`) xEdit has the code's name at another index. Either the
  code's name is wrong for that number, or the game's own name differs from xEdit's label.
  Until one is shown, the name and the behaviour the code gives these eight numbers are
  `[hypothesis]`, and xEdit's name is the `[documented]` one. All eight are also
  condition indices in the engine (`CTDA_*` constants), so a wrong name there changes
  dialogue and package choices.
- **§3.3**: 56 numbers have no public source in the repository at all.
- The parameter layouts and "trailers" (format arguments, message-box buttons) in the
  overrides file have no source either [hypothesis].

## 5. To settle

- The Construction Set wiki's and UESP's function pages give each function's name and
  parameters; the script extender's public command documentation lists numbers. Both are
  allowed sources (LEGAL.md). Neither could be reached from the session that wrote this
  note. Each entry of the overrides file then gets its page in its `note`.
- With a copy of the game: compile each name in the Construction Set's script editor and
  read the number from the compiled bytes with `fnvtool script decompile`, as
  [script-functions.md](script-functions.md) did for New Vegas. That makes a number
  `[observed]`, with the command and its output in the pull request.
- Compare `ctda_param_types` with the parameter types of xEdit's table.
- Which block codes Oblivion has, and which of the New Vegas table's remaining functions
  exist in Oblivion under the same number.
