# Oblivion: combat and movement setting hooks

Game: *The Elder Scrolls IV: Oblivion*. Covers the load-order-driven movement and bow
draw hooks wired for Oblivion in `crates/fnv-combat/src/oblivion.rs`,
`engine/nvf-play/src/falls.rs`, `engine/nvf-play/src/player/jump_event.rs`,
`engine/nvf-play/src/drowning.rs`, and `engine/nvforever/src/oblivion_world.rs`.
The rest of Oblivion's combat formulas (melee, blocking, armour, wear) remain to be
written up in full.

No session has captured the running original Oblivion executable: every behaviour claim
here is `[documented]` from UESP / Construction Set Wiki pages, `[hypothesis]`, or
`[design]`. Every game setting (`GMST`) is read from the winning load order first; when a
setting is absent from the load order, the fallback uses the documented UESP /
Construction Set Wiki formula constant cited below (any finite loaded plugin GMST
overrides it, subject to the input validation limits below). Six of the seven restored
keys (the five fall-threshold/skill keys and `fPerkJumpFatigueExpertMult`) are absent
from `Oblivion.esm`, while `fActorStrengthEncumbranceMult` is present in `Oblivion.esm`
and retains its documented CS Wiki fallback (`5.0`) for partial or synthetic load orders.
Zeroing those omitted engine defaults breaks vanilla Oblivion (low drops would deal fall
damage and Expert Acrobatics would lose its 50% jump-fatigue discount).

## 1. Jump fatigue

- Jumping debits player Fatigue using load-order settings `fFatigueJumpBase`,
  `fFatigueJumpMult`, `fActorStrengthEncumbranceMult`, and (at Acrobatics 75+, Expert)
  `fPerkJumpFatigueExpertMult` [documented: UESP CS Fatigue Game Settings
  (https://cs.uesp.net/wiki/Fatigue_Game_Settings); UESP Oblivion:Acrobatics
  (https://en.uesp.net/wiki/Oblivion:Acrobatics); UESP Oblivion:Fatigue
  (https://en.uesp.net/wiki/Oblivion:Fatigue)].
- Carry load ratio is `carried_weight / (Strength × fActorStrengthEncumbranceMult)`,
  clamped to `[0.0, 1.0]`. When `fActorStrengthEncumbranceMult` is absent from the load
  order, it defaults to `5.0` (`MaxEncumbrance = Strength × 5`) [documented: UESP CS
  FActorStrengthEncumbranceMult (https://cs.uesp.net/wiki/FActorStrengthEncumbranceMult);
  UESP Oblivion:Encumbrance (https://en.uesp.net/wiki/Oblivion:Encumbrance)].
  `fFatigueJumpMult` may be positive or negative (when absent or `0.0`, the inventory
  walk is skipped and load ratio is `0.0`; non-positive capacity also yields `0.0`)
  [design].
- Combined cost is `(fFatigueJumpBase + load_ratio × fFatigueJumpMult).max(0.0) × expert_mult.max(0.0)`,
  where `expert_mult` is `fPerkJumpFatigueExpertMult` (default `0.5` when omitted) at
  Acrobatics `>= 75` and `1.0` otherwise [documented: UESP CS Fatigue Game Settings;
  UESP Oblivion:Acrobatics]. Missing `fFatigueJumpBase` or `fFatigueJumpMult` add `0.0`,
  and negative combined cost or negative `fPerkJumpFatigueExpertMult` clamp to `0.0`
  [design].
- The debit runs once on accepted physics jump start in
  `engine/nvf-play/src/player/jump_event.rs` for the Oblivion player only;
  `engine/nvforever/src/oblivion_world.rs` retains its existing jump-intent Acrobatics
  XP award without charging Fatigue a second time [design]. New Vegas jump events are
  unchanged.

## 2. Fall damage and Acrobatics fall XP

- Oblivion fall damage reads `fJumpFallVelocityMin`, `fJumpFallTimeMin`,
  `fJumpFallTimeBase`, `fJumpFallTimeMult`, `fJumpFallSkillBase`, and
  `fJumpFallSkillMult` from the winning load order, with documented CS Wiki defaults when
  absent from the load order:
  - `fJumpFallVelocityMin = 600.0` [documented: UESP CS FJumpFallVelocityMin
    (https://cs.uesp.net/wiki/FJumpFallVelocityMin)] (the wiki page is tentative on exact
    engine semantics).
  - `fJumpFallTimeMin = 0.2` [documented: UESP CS FJumpFallTimeMin
    (https://cs.uesp.net/wiki/FJumpFallTimeMin); UESP Oblivion:Acrobatics].
  - `fJumpFallTimeBase = 0.0` [documented: UESP CS FJumpFallTimeBase
    (https://cs.uesp.net/wiki/FJumpFallTimeBase)].
  - `fJumpFallSkillBase = 1.25` [documented: UESP CS FJumpFallSkillBase
    (https://cs.uesp.net/wiki/FJumpFallSkillBase); UESP Oblivion:Acrobatics].
  - `fJumpFallSkillMult = -0.01` [documented: UESP CS FJumpFallSkillMult
    (https://cs.uesp.net/wiki/FJumpFallSkillMult); UESP Oblivion:Acrobatics].
  - `fJumpFallTimeMult` defaults to `0.0` when completely absent from empty/synthetic
    load orders [design] (distinct from the seven restored CS Wiki defaults; UESP CS
    FJumpFallTimeMult separately documents `80.0`, and `Oblivion.esm` supplies this key).
- **CS Wiki sign discrepancy reconciled:** `FJumpFallSkillBase` prints
  `fJumpFallSkillBase - (Acrobatics * fJumpFallSkillMult / 100)` whereas
  `FJumpFallSkillMult` prints
  `fJumpFallSkillBase + (Acrobatics * fJumpFallSkillMult / 100)` and explicitly checks
  the default outputs `1.25` at Acrobatics `0` and `1.24` at Acrobatics `100` (and
  `1.2245` at `255`). Because `fJumpFallSkillMult` is negative (`-0.01`), addition is
  the sign that reduces damage with higher skill and matches `1.24` at skill `100`, so
  the implementation uses addition [documented: UESP CS FJumpFallSkillMult].
- **Kinematic height-to-time and threshold interpretation `[hypothesis]`:** Physics
  records fall height from apex to landing (`engine/nvf-play/src/falls.rs`) under engine
  gravity `OBLIVION_FALL_GRAVITY = ARROW_GRAVITY = 686.7` units/s² (`9.81 m/s² × 70
  units/m`, matching `fnv_phys::PhysParams::default().gravity`) [design]. This replaces
  the earlier unexplained `515.77` and `1.1723` constants with transparent kinematics:
  - Total free-fall duration from apex is `t_total = sqrt(2 × height / g)`.
  - Time to reach `fJumpFallVelocityMin` is `t_safe = fJumpFallVelocityMin / g`
    (`600.0 / 686.7 ≈ 0.8737 s`, ~262.1 units drop at default settings) `[hypothesis]`.
  - Excess fall time is `time = t_total − t_safe`, gated strictly above
    `fJumpFallTimeMin.max(0.0)` (`0.2 s` -> combined default gate `~1.0737 s` /
    `~395.9` units; note that `FJumpFallTimeMin` does not establish whether the velocity
    delay is additive, and custom jump-height configurations can exceed this height)
    `[hypothesis]`.
- **Formula and input validation limits:** When `time > fJumpFallTimeMin.max(0.0)`,
  damage is
  `(fJumpFallTimeBase + time × fJumpFallTimeMult.max(0.0)).max(0.0) × (fJumpFallSkillBase + acrobatics × fJumpFallSkillMult / 100.0).max(0.0)`
  [documented: UESP CS FJumpFallTimeMult, FJumpFallSkillBase, FJumpFallSkillMult;
  UESP Oblivion:Acrobatics]. Non-finite/non-positive heights return `0.0`; a negative
  `fJumpFallVelocityMin` falls back to `600.0`; negative `fJumpFallTimeMin`,
  `fJumpFallTimeMult`, and final damage clamp to `>= 0.0` [design].
- Only the player's Acrobatics skill is applied; NPCs and pre-chargen actors pass skill `0`
  [design]. When a TES4 player landing produces an affirmative non-immune hit with finite
  positive dealt health damage (`!h.immune && h.dealt.is_finite() && h.dealt > 0.0`),
  `engine/nvf-play/src/falls.rs::hurt` awards `SkillUseEvent::AcrobaticsFall` XP
  [documented: UESP Oblivion:Acrobatics; design: zeroed downstream hits such as immortal
  mode, health floor, or damage hooks do not award fall XP]. The legacy timed fall-damage
  branch in `engine/nvforever/src/oblivion_world.rs` is removed so landings go through
  `engine/nvf-play/src/falls.rs` only. New Vegas keeps its existing `FallRules` path
  unchanged.

## 3. Bow draw tension

- `bow_draw_tension_with_settings` computes linear draw tension
  `(base + seconds.max(0.0) × rate).min(1.0)` from `fArrowBowTimerBase` and
  `fArrowBowTimerMult` [documented: UESP CS FArrowBowTimerMult
  (https://cs.uesp.net/wiki/FArrowBowTimerMult)].
- When `fArrowBowTimerBase` or `fArrowBowTimerMult` is absent, it falls back to
  `BOW_MIN_TENSION = 0.15` (and clamps `base` to `[BOW_MIN_TENSION, 1.0]`) and
  `(1.0 − base) / BOW_FULL_DRAW_SECS` [design].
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
- Wire `bow_draw_tension_with_settings` into live bow draw callers and document the
  remaining melee, blocking, armour, and wear rules.
