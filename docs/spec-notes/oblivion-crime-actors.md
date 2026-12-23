# Oblivion crime and actor services

Game: The Elder Scrolls IV: Oblivion. Scope: fnv-game crime, provocation,
actor values, lockpicking, breathing and disposition, and fnv-sim capacity.
No original-game run is claimed. Bounty amounts and jail remain unverified.

- [documented] For the setting policy see [status, section 0](../status.md).
  The winning GMST and session overrides supply each setting. Missing numeric
  settings read as zero. Construction Set Wiki pages
  [FActorSwimBreathBase](https://cs.uesp.net/wiki/FActorSwimBreathBase),
  [FActorSwimBreathMult](https://cs.uesp.net/wiki/FActorSwimBreathMult)
  and [FActorStrengthEncumbranceMult](https://cs.uesp.net/wiki/FActorStrengthEncumbranceMult)
  identify the breath settings and Strength multiplier for carrying capacity.
  [hypothesis] Use base plus Endurance times the multiplier for breath and
  fActorSwimBreathDamage times maximum health for drowning damage.
- [design] For iLockLevelMax tiers, use the first inclusive match. Missing
  thresholds contribute zero. Reject malformed or descending supplied limits
  without inventing a pickable tier. A positive level above all limits needs
  a key. See Construction Set Wiki [ILockLevelMax](https://cs.uesp.net/wiki/ILockLevelMaxVeryEasy)
  for lock difficulty. [documented] [FEssentialDeathTime](https://cs.uesp.net/wiki/FEssentialDeathTime)
  controls essential recovery. [hypothesis] Apply it
  even during combat. No Fallout timer substitutes for missing TES4 data.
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
  Stored training fields alone do not establish a training service.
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
