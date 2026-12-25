# Oblivion: Havok hinges, swinging traps and hanging fixtures

Game: *The Elder Scrolls IV: Oblivion*. Covers TES4 Havok hinge constraint decoding,
constrained-object classification, trap release, ambient hanging fixtures, and
transactional collision handoff in `crates/fnv-collide/src/ragdoll.rs`,
`crates/fnv-phys/src/{ragdoll,world}.rs`, `engine/nvf-assets/src/model.rs`,
`engine/nvf-oblivion/src/{havok_objects,world}.rs`, and
`engine/nvforever/src/{swing_traps,world}.rs`.

No session has captured the running original Oblivion executable: format claims are
`[documented]` from `nif.xml` (`schemas/nif/havok.json`), and runtime release, damping,
bump, and speed-cap behaviours are `[hypothesis]` or `[design]`. New Vegas trap handling
(`TrapRig::named`, partial-build acceptance, `live_traps`) stays unchanged.

## 1. TES4 hinge constraints (`bhkHingeConstraint`, `bhkLimitedHingeConstraint`)

- TES4 (`bs_version <= 16`) `bhkLimitedHingeConstraint` omits `perp_axis_in_b1` and
  stores `axis_b` with `perp_axis_in_b2` [documented: `nif.xml` via `schemas/nif/havok.json`].
- TES4 (`until: "20.0.0.5"`) unlimited `bhkHingeConstraint` stores both A perpendicular
  vectors and `axis_b`, omitting `axis_a`, `perp_axis_in_b1`, and `perp_axis_in_b2`
  [documented: `nif.xml` `<struct name="bhkHingeConstraintCInfo">` via `schemas/nif/havok.json`].
- `crates/fnv-collide/src/ragdoll.rs` derives `axis_a = unit(perp_a × perp_a2)` and, for
  an unlimited hinge (`ty == 1`) with no B perpendicular stored, chooses an arbitrary unit
  vector orthogonal to `axis_b` because an unconstrained hinge has no angular zero
  reference [design].

## 2. Release rules for Oblivion rigs

Every release rule in `engine/nvf-oblivion/src/world.rs` is `[hypothesis]` (no original
capture):

- **Scripted mechanical traps (`TrapRelease`)**: a placed Oblivion rig whose Havok model
  has at least one positive-mass `Motion::Dynamic` or `Motion::Keyframed` body releases
  into dynamic physics when `PlayGroup Unequip` is requested on the reference or its
  `SetDestroyed` flag is set [hypothesis]. Cocked keyframed bodies with positive mass are
  promoted to `Motion::Dynamic`; anchors (`mass <= 0` or `Motion::Static`) stay fixed.
- **Ambient hanging fixtures (`AmbientHangingFixture`)**: a placed Oblivion rig on base
  record signature `ACTI`, `STAT`, `LIGH`, `MISC`, `CLOT`, or `ARMO` whose Havok model has
  no cocked keyframed mass, at least one anchor, at least one dynamic body, and at least
  one constraint auto-releases as it streams in [hypothesis].
- **Hold**: any other rig (including cocked scripted traps before trigger) stays held in
  place.

## 3. Node binding, ownership handoff, and failure memory

- **Block-indexed binding**: Oblivion rigs bind physics bodies to scene entities by source
  NIF block index (`PreparedModel::jointed_blocks`, `TrapRig::indexed`) so unnamed or
  duplicate-named chain links bind cleanly [design]. New Vegas keeps `TrapRig::named`.
- **Transactional release (`release_object`)**: the physics ragdoll is built before
  suspending only the currently enabled keyframed colliders (`PhysWorld::suspend_keyframes`)
  and removing `Playing`. For Oblivion (`strict_complete = true`), a partial build or
  conversion error rejects the handoff, removes the partial ragdoll, and leaves animation
  and keyframed collision intact [design]. New Vegas passes `strict_complete = false` so
  existing partial-build acceptance is preserved.
- **Despawn cleanup**: despawning a released rig removes its ragdoll and restores only
  the keyframed colliders suspended by that release (`resume_keyframes`), ignoring stale
  handles if a cell streamed out or rebuilt [design].
- **Per-reference failure memory (`FailedRigReleases`)**: if a rig fails node binding or
  `release_object`, the failure is recorded per `(form_id, root_entity)` so it warns once
  instead of retrying every frame, without poisoning other placements of the same model.
  Entries clear when the entity despawns [design].
- **Self-collision**: Oblivion object ragdolls ignore their own reference's original
  static colliders and skip raw kinematic character contacts, using explicit bounded bump
  impulses and `TrapHit` capsule checks instead [design].

## 4. Tuning constants (`[design]`)

All damping, pivot-snap, bump-impulse, and speed-cap constants are `[design]` choices in
`engine/nvf-oblivion/src/havok_objects.rs` and `engine/nvforever/src/swing_traps.rs`:

- Ambient fixture damping & pivot snap: `HANGING_MIN_LINEAR_DAMPING = 0.45`,
  `HANGING_MIN_ANGULAR_DAMPING = 1.1`, `HANGING_PIVOT_SNAP_GAP = 2.0` units.
- Released trap minimum damping: `TRAP_MIN_LINEAR_DAMPING = 0.05`,
  `TRAP_MIN_ANGULAR_DAMPING = 0.1`.
- Ambient fixture player-bump impulse: `FIXTURE_MIN_BODY_RADIUS = 4.0`,
  `FIXTURE_BUMP_REACH_MARGIN = 6.0`, `FIXTURE_MIN_PLAYER_SPEED = 12.0`,
  `FIXTURE_HORIZ_DIR_EPS = 1e-3`, `FIXTURE_BUMP_VEL_SHARE = 0.50`,
  `FIXTURE_BUMP_RADIAL_SHARE = 0.40`, `FIXTURE_BUMP_VERT_VEL_SHARE = 0.15`,
  `FIXTURE_BUMP_UPWARD_LIFT_SHARE = 0.04`, `FIXTURE_BUMP_MAX_VERT_SPEED = 30.0`,
  `FIXTURE_BUMP_MIN_SPEED = 1.0`, `FIXTURE_MAX_BUMP_SPEED = 95.0`,
  `AMBIENT_FIXTURE_BUMP_COOLDOWN_SECS = 0.15`.
- Ambient fixture speed caps: `AMBIENT_FIXTURE_MAX_LINEAR_SPEED = 180.0` units/s,
  `AMBIENT_FIXTURE_MAX_ANGULAR_SPEED = 6.0` rad/s.

## 5. To settle

- Verify against the original Oblivion executable whether trap release is triggered by
  `PlayGroup Unequip` / `SetDestroyed` or by NIF controller / Havok motion-type switches,
  and whether ambient hanging fixtures release automatically on cell load.
- Measure whether ambient fixtures use only NIF-authored damping or an engine floor, and
  how player-to-fixture collisions impart velocity in the original.
