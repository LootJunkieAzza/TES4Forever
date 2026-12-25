# Oblivion crime and actor services

Game: The Elder Scrolls IV: Oblivion. Scope: fnv-game crime, provocation,
actor values, lockpicking, breathing and disposition, and fnv-sim capacity.
No original-game run is claimed. Bounty amounts and jail remain unverified.

- [documented] Winning `GMST` records and session overrides always take precedence.
  [observed: 2006 GOG GOTY Deluxe v1.2.0416 Oblivion.esm read via generic GMST record parser]
  `Oblivion.esm` defines 3 of the 10 settings referenced here
  (`fActorStrengthEncumbranceMult`, `fActorSwimBreathBase`, `fActorSwimBreathMult`)
  and omits 7 (`fActorSwimBreathDamage`, the five `iLockLevelMax*` thresholds, and
  `fEssentialDeathTime`). Zeroing absent settings breaks lockpicking, drowning, and
  essential-NPC recovery (and encumbrance if omitted by a plugin).
  When a setting omitted by `Oblivion.esm` is absent, fall back to its documented UESP /
  Construction Set Wiki formula constant; settings supplied by `Oblivion.esm` use a
  neutral `0.0` fallback when absent from a synthetic load order:
  - Encumbrance: [Oblivion:Encumbrance](https://en.uesp.net/wiki/Oblivion:Encumbrance)
    and [FActorStrengthEncumbranceMult](https://cs.uesp.net/wiki/FActorStrengthEncumbranceMult)
    (`fActorStrengthEncumbranceMult = 5.0`; capacity = `Strength * 5`).
  - Swimming breath and drowning: `fActorSwimBreathBase` and `fActorSwimBreathMult`
    are supplied by the load order (`0.0` neutral fallback when omitted [design]);
    [FActorSwimBreathDamage](https://cs.uesp.net/wiki/FActorSwimBreathDamage) uses
    `DROWN_SHARE = 0.2` per second when omitted.
    [hypothesis] Breath duration = `(base + Endurance * mult).max(0.0)`,
    and drowning damage = `dmg_share * max_health` per second.
    [design] When an actor lacks an Endurance value, use `40.0`; for the player,
    read Endurance from `player.oblivion` when initialized (matching `CARRY_WEIGHT`).
- [documented] Lock difficulty thresholds
  ([ILockLevelMaxVeryEasy](https://cs.uesp.net/wiki/ILockLevelMaxVeryEasy)):
  `iLockLevelMaxVeryEasy = 7`, `iLockLevelMaxEasy = 20`, `iLockLevelMaxAverage = 40`,
  `iLockLevelMaxHard = 80`, `iLockLevelMaxVeryHard = 99` (`100+` requires a key).
  [design] Enforce `level >= 100 => RequiresKey` before checking configurable
  `iLockLevelMax*` bounds so no plugin override can make key-only locks pickable.
  For levels below `100`, first inclusive match wins; valid winning plugin/session
  overrides replace these defaults, and malformed or descending supplied bounds fall
  back to the documented defaults.
- [documented] Essential NPC recovery:
  [FEssentialDeathTime](https://cs.uesp.net/wiki/FEssentialDeathTime) (`10.0 s`
  default, `ESSENTIAL_DOWN`, when omitted or invalid; loaded finite non-negative
  values always win). [hypothesis] Apply recovery even during nearby combat.
  No Fallout timer substitutes for a loaded TES4 override.
- [hypothesis] For assault and murder, evidence of a prior player assault
  takes priority over a later StartCombat order. Defending against a third
  party is not initiation. [design] Use directed combat orders and the
  reason for hostility, not a target's attitude alone. Distinguish a hit
  while intervening against an aggressor from an unprovoked assault for
  the duration of the fight. See UESP
  [Oblivion:Crime](https://en.uesp.net/wiki/Oblivion:Crime) for crime types.
- [hypothesis] NPC_ DATA Personality seeds disposition even under ACBS
  auto-calculation. [design] A missing or zero Personality uses neutral 50.
  GetDisposition applies the existing modifiers or saved override to this
  same base. See UESP [Oblivion:Disposition](https://en.uesp.net/wiki/Oblivion:Disposition).
  RACE XNAM is a directional reaction, independent of combat initiation.
  Stored training fields alone do not establish a training service:
  `Game::trainer_spec` requires the `TRAINING` service flag and reads both the
  skill index (`0..=20`, preserving `0` and rejecting `255`) and a positive
  maximum training level atomically from `NPC_.AIDT` (following `template_ai`),
  returning `Option<(u8, u8)>`. TES4 `NPC_.ACBS` defines no `Autocalc Service`
  flag in `schemas/oblivion/common.json` or UESP/xEdit references, so `CLAS.DATA`
  is not mixed into or substituted for incomplete `NPC_.AIDT` data. The live
  Training submenu in `engine/nvf-oblivion/src/oblivion_menu/live_submenus.rs`
  offers, displays, and charges for training only when `trainer_spec` returns
  a valid `(skill, cap)` pair, with no ID arithmetic or invented level caps.
- [hypothesis] A carried LIGH conflicts with a shield in the ARMO BMDT
  shield slot. MGEF DATA casting and effect sounds serve different events.
  See the [TES4 record comparison](oblivion-records.md) for format limits.
- [design] Preserve intervention as a distinct grudge reason in snapshots.
  Scripted light equipment follows normal displacement and NoUnequip rules.
  Compare fractional carried weight to capacity with a small tolerance.
  ShowMap changes marker flags without releasing unrelated control holds.
- [hypothesis] Equip and Unequip use TES4 group codes 17 and 18. See
  fnv-game anims.rs for the original-master SCDA comparison. These are
  animation group identifiers, not references to particular actors.
