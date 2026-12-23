# Oblivion: combat and movement setting hooks

Game: *The Elder Scrolls IV: Oblivion*. Covers the load-order-driven movement and bow
draw hooks wired for Oblivion in `crates/fnv-combat/src/oblivion.rs`,
`engine/nvf-play/src/falls.rs`, `engine/nvf-play/src/player/jump_event.rs`,
`engine/nvf-play/src/drowning.rs`, and `engine/nvforever/src/oblivion_world.rs`.
The rest of Oblivion's combat formulas (melee, blocking, armour, wear) remain to be
written up in full.

No session has captured the running original Oblivion executable: every behaviour claim
here is `[documented]` from UESP / Construction Set Wiki pages, `[hypothesis]`, or
`[design]`. All game setting (`GMST`) values come from the winning load order; missing
settings use neutral stand-ins (`0.0` for additive/threshold/slope terms, `1.0` for
multiplicative terms) rather than built-in Oblivion defaults (#28).

## 1. Jump fatigue

- Jumping debits player Fatigue using load-order settings `fFatigueJumpBase`,
  `fFatigueJumpMult`, `fActorStrengthEncumbranceMult`, and (at Acrobatics 75+, Expert)
  `fPerkJumpFatigueExpertMult` [documented: UESP Oblivion:Acrobatics; UESP Oblivion:Fatigue].
- Carry load ratio is `carried_weight / (Strength × fActorStrengthEncumbranceMult)`,
  clamped to `[0.0, 1.0]`, and `0.0` when `fFatigueJumpMult` or
  `fActorStrengthEncumbranceMult` is absent or non-positive [design].
- Combined cost is `(fFatigueJumpBase + load_ratio × fFatigueJumpMult).max(0.0) × expert_mult`,
  where `expert_mult` is `fPerkJumpFatigueExpertMult` at Acrobatics `>= 75` and `1.0`
  otherwise [hypothesis: Expert Acrobatics multiplies the combined base + load cost].
- Missing settings use neutral stand-ins (`0.0` for additive terms, `1.0` for
  `fPerkJumpFatigueExpertMult`) [design].
- The debit runs once on physics jump start in `engine/nvf-play/src/player/jump_event.rs`
  for the Oblivion player only; `engine/nvforever/src/oblivion_world.rs` awards Acrobatics
  jump XP without charging Fatigue a second time [design]. New Vegas jump events are
  unchanged.

## 2. Fall damage

- Oblivion fall damage reads `fJumpFallVelocityMin`, `fJumpFallTimeMin`,
  `fJumpFallTimeBase`, `fJumpFallTimeMult`, `fJumpFallSkillBase`, and
  `fJumpFallSkillMult` from the winning load order [documented: UESP CS FJumpFallTimeMult,
  FJumpFallSkillMult].
- Physics records fall height from apex to landing (`engine/nvf-play/src/falls.rs`).
  Height is converted to fall time using `OBLIVION_FALL_GRAVITY = 686.7` units/s²
  (`9.81 m/s² × 70 units/m`, matching `fnv_phys::PhysParams::default().gravity` and
  `ARROW_GRAVITY`) [design].
- Excess fall time is `sqrt(2 × height / g) − safe_time`, where `safe_time` is
  `fJumpFallVelocityMin / g` (or `0.0` when `fJumpFallVelocityMin` is absent)
  [hypothesis: velocity threshold converted to elapsed safe time under engine gravity].
- When `time > fJumpFallTimeMin.max(0.0)`, damage is
  `(fJumpFallTimeBase + time × fJumpFallTimeMult.max(0.0)).max(0.0) × (fJumpFallSkillBase + acrobatics × fJumpFallSkillMult / 100.0).max(0.0)`
  [documented: UESP CS FJumpFallTimeMult, FJumpFallSkillMult; hypothesis: linear excess
  time above the velocity threshold]. Missing settings use neutral stand-ins (`0.0` for
  thresholds/additive/slope terms, `1.0` for `fJumpFallSkillBase`) [design].
- Only the player's Acrobatics skill is applied; NPCs and pre-chargen actors pass skill `0`
  [design]. The legacy timed fall-damage branch in `engine/nvforever/src/oblivion_world.rs`
  is removed so landings damage the player through `engine/nvf-play/src/falls.rs` only.
  New Vegas keeps its existing `FallRules` path unchanged.

## 3. Bow draw tension

- `bow_draw_tension_with_settings` computes linear draw tension
  `(base + seconds.max(0.0) × rate).min(1.0)` from `fArrowBowTimerBase` and
  `fArrowBowTimerMult` [documented: UESP CS FArrowBowTimerMult].
- When `fArrowBowTimerBase` or `fArrowBowTimerMult` is absent, it falls back to
  `BOW_MIN_TENSION = 0.15` and `(1.0 − base) / BOW_FULL_DRAW_SECS` [design].
- `BOW_FULL_DRAW_SECS` remains `1.0` s until live bow callers in
  `engine/nvf-oblivion/src/oblivion_combat.rs` and `oblivion_combat_render.rs` are wired
  to `bow_draw_tension_with_settings` [design].

## 4. Surfaced breath cap growth

- In `engine/nvf-play/src/drowning.rs`, when Oblivion breath rules grow above the previous
  maximum while the player is surfaced with a full breath pool (`!under && left == old_max`),
  the pool rises to the new maximum without refilling a partial dive or scripted reduction
  [design]. New Vegas breath handling is unchanged.

## 5. To settle

- Confirm against the original Oblivion executable whether `fJumpFallVelocityMin` gates
  impact speed directly or subtracts a safe time before applying `fJumpFallTimeMin`.
- Confirm whether `fPerkJumpFatigueExpertMult` multiplies the full jump cost or only
  `fFatigueJumpBase`.
- Wire `bow_draw_tension_with_settings` into live bow draw callers and document the
  remaining melee, blocking, armour, and wear rules.
