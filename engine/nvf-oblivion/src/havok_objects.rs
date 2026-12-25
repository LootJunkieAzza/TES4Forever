//! Generic TES IV: Oblivion NIF/Havok constrained-object classifier and live bump helper.
//!
//! Replaces brittle EDID/path whitelists with a record-type and Havok-motion classifier
//! so hanging chains, signs, lamps, roots, and constrained props all simulate cleanly
//! through the shared Havok object-ragdoll pipeline.

use fnv_collide::ragdoll::Ragdoll;
use fnv_collide::Motion;

/// Returns `true` for TES4 Oblivion base record signatures that author Havok-constrained
/// swinging/hanging world fixtures (`ACTI` signs/scales, `STAT` chains/roots/tapestries,
/// `LIGH` hanging lamps/chandeliers, `MISC`/`CLOT`/`ARMO` jointed props).
#[inline]
pub const fn is_oblivion_constrained_base(sig: &[u8; 4]) -> bool {
    matches!(sig, b"ACTI" | b"STAT" | b"LIGH" | b"MISC" | b"CLOT" | b"ARMO")
}

/// Returns `true` when an Oblivion NIF mixes at least one fixed/keyframed anchor body
/// with at least one dynamic body (e.g. a 1-bracket + 1-signboard hanging sign or a
/// ceiling-anchored hanging chain/lamp).
#[inline]
pub const fn is_anchored_dynamic_fixture(dynamic_count: usize, anchor_count: usize) -> bool {
    dynamic_count > 0 && anchor_count > 0
}

/// Returns `true` when a parsed Oblivion NIF has at least one rigid body with positive
/// mass that can be released into live dynamic physics (`Motion::Dynamic` or cocked
/// `Motion::Keyframed`).
pub fn has_releasable_trap_bodies(rag: &Ragdoll) -> bool {
    rag.bodies
        .iter()
        .any(|b| b.object.mass > 0.0 && matches!(b.object.motion, Motion::Dynamic | Motion::Keyframed))
}

/// [hypothesis] Returns `true` when an Oblivion jointed world rig mixes fixed anchor
/// bodies, dynamic bodies, and at least one Havok constraint so it auto-releases as an
/// ambient hanging fixture on stream-in.
#[inline]
pub const fn should_auto_release_oblivion_rig(
    dynamic_count: usize,
    anchor_count: usize,
    joint_count: usize,
) -> bool {
    joint_count > 0 && is_anchored_dynamic_fixture(dynamic_count, anchor_count)
}

/// Minimum linear damping for ambient hanging fixtures so bumps settle back to rest `[design]`.
pub const HANGING_MIN_LINEAR_DAMPING: f32 = 0.45;
/// Minimum angular damping for ambient hanging fixtures `[design]`.
pub const HANGING_MIN_ANGULAR_DAMPING: f32 = 1.1;
/// Maximum bind-pose joint pivot offset (game units) kept without re-anchoring `[design]`.
pub const HANGING_PIVOT_SNAP_GAP: f32 = 2.0;
/// Minimum linear damping for released mechanical traps `[design]`.
pub const TRAP_MIN_LINEAR_DAMPING: f32 = 0.05;
/// Minimum angular damping for released mechanical traps `[design]`.
pub const TRAP_MIN_ANGULAR_DAMPING: f32 = 0.1;
/// Maximum player-bump velocity impulse magnitude (game units/s) `[design]`.
pub const FIXTURE_MAX_BUMP_SPEED: f32 = 95.0;
/// Minimum effective body sphere radius used for player-bump overlap (game units) `[design]`.
pub const FIXTURE_MIN_BODY_RADIUS: f32 = 4.0;
/// Extra capsule-to-fixture brush reach margin (game units) `[design]`.
pub const FIXTURE_BUMP_REACH_MARGIN: f32 = 6.0;
/// Minimum player movement speed required to impart a fixture bump (game units/s) `[design]`.
pub const FIXTURE_MIN_PLAYER_SPEED: f32 = 12.0;
/// Minimum horizontal separation before falling back to player travel direction (game units) `[design]`.
pub const FIXTURE_HORIZ_DIR_EPS: f32 = 1e-3;
/// Share of horizontal player velocity transferred into a fixture bump `[design]`.
pub const FIXTURE_BUMP_VEL_SHARE: f32 = 0.50;
/// Outward radial bump share proportional to player speed `[design]`.
pub const FIXTURE_BUMP_RADIAL_SHARE: f32 = 0.40;
/// Share of vertical player velocity transferred into a fixture bump `[design]`.
pub const FIXTURE_BUMP_VERT_VEL_SHARE: f32 = 0.15;
/// Small upward lift share proportional to player speed `[design]`.
pub const FIXTURE_BUMP_UPWARD_LIFT_SHARE: f32 = 0.04;
/// Clamp on vertical component of a fixture bump velocity (game units/s) `[design]`.
pub const FIXTURE_BUMP_MAX_VERT_SPEED: f32 = 30.0;
/// Minimum resulting bump velocity below which no impulse is emitted (game units/s) `[design]`.
pub const FIXTURE_BUMP_MIN_SPEED: f32 = 1.0;
/// Maximum linear speed cap applied to ambient Oblivion hanging fixtures (game units/s) `[design]`.
pub const AMBIENT_FIXTURE_MAX_LINEAR_SPEED: f32 = 180.0;
/// Maximum angular speed cap applied to ambient Oblivion hanging fixtures (rad/s) `[design]`.
pub const AMBIENT_FIXTURE_MAX_ANGULAR_SPEED: f32 = 6.0;
/// Cooldown between player bump impulses on the same ambient fixture (seconds) `[design]`.
pub const AMBIENT_FIXTURE_BUMP_COOLDOWN_SECS: f32 = 0.15;

/// Prepares an ambient Oblivion hanging fixture ragdoll for stable pendulum simulation:
/// anchors (`mass <= 0` or non-dynamic) stay strictly fixed, dynamic links get minimum
/// linear and angular damping (`[design]`) so bumps settle cleanly back to rest, and any
/// authored bind-pose pivot mismatch exceeding [`HANGING_PIVOT_SNAP_GAP`] (`[design]`) is
/// re-anchored so spawn never imparts a wrench impulse.
pub fn prepare_oblivion_hanging_ragdoll(rag: &Ragdoll) -> Ragdoll {
    let mut out = rag.clone();
    for b in &mut out.bodies {
        if b.object.motion == Motion::Dynamic && b.object.mass > 0.0 {
            if !b.linear_damping.is_finite() || b.linear_damping < HANGING_MIN_LINEAR_DAMPING {
                b.linear_damping = HANGING_MIN_LINEAR_DAMPING;
            }
            if !b.angular_damping.is_finite() || b.angular_damping < HANGING_MIN_ANGULAR_DAMPING {
                b.angular_damping = HANGING_MIN_ANGULAR_DAMPING;
            }
        } else {
            b.object.motion = Motion::Static;
        }
    }
    let rests: Vec<_> = out.bodies.iter().map(|b| b.rest()).collect();
    for j in &mut out.joints {
        let (Some(&ra), Some(&rb)) = (rests.get(j.a), rests.get(j.b)) else {
            continue;
        };
        let pa = ra.apply(j.pivot_a);
        let pb = rb.apply(j.pivot_b);
        let gap = (0..3).map(|k| (pa[k] - pb[k]).powi(2)).sum::<f32>().sqrt();
        if gap.is_finite() && gap > HANGING_PIVOT_SNAP_GAP {
            let a_fixed = out.bodies[j.a].object.motion != Motion::Dynamic;
            let b_fixed = out.bodies[j.b].object.motion != Motion::Dynamic;
            if a_fixed && !b_fixed {
                j.pivot_b = rb.inverse().apply(pa);
            } else if b_fixed && !a_fixed {
                j.pivot_a = ra.inverse().apply(pb);
            } else {
                // Both dynamic: meet at the midpoint so neither link receives a spawn yank.
                let mid = [(pa[0] + pb[0]) * 0.5, (pa[1] + pb[1]) * 0.5, (pa[2] + pb[2]) * 0.5];
                j.pivot_a = ra.inverse().apply(mid);
                j.pivot_b = rb.inverse().apply(mid);
            }
        }
    }
    out
}

/// Releases a cocked Oblivion mechanical trap into live physics by promoting its cocked
/// `Motion::Keyframed` bodies with `mass > 0` to `Motion::Dynamic`, while preserving
/// zero-mass / `Motion::Static` anchors as fixed bodies.
pub fn release_oblivion_trap_ragdoll(rag: &Ragdoll) -> Ragdoll {
    let mut out = rag.clone();
    for b in &mut out.bodies {
        if b.object.mass > 0.0 && matches!(b.object.motion, Motion::Keyframed | Motion::Dynamic) {
            b.object.motion = Motion::Dynamic;
            if !b.linear_damping.is_finite() || b.linear_damping < TRAP_MIN_LINEAR_DAMPING {
                b.linear_damping = TRAP_MIN_LINEAR_DAMPING;
            }
            if !b.angular_damping.is_finite() || b.angular_damping < TRAP_MIN_ANGULAR_DAMPING {
                b.angular_damping = TRAP_MIN_ANGULAR_DAMPING;
            }
        } else {
            b.object.motion = Motion::Static;
        }
    }
    out
}

/// Computes a bounded velocity bump (`dv`, game units/s) `[design]` imparted to a dynamic
/// body of a hanging fixture when the player's capsule overlaps or brushes against it.
/// Returns `None` when the player is out of contact or stationary.
pub fn player_fixture_bump_dv(
    body_center: [f32; 3],
    body_radius: f32,
    player_feet: [f32; 3],
    player_radius: f32,
    player_height: f32,
    player_vel: [f32; 3],
) -> Option<[f32; 3]> {
    if !body_radius.is_finite()
        || !player_radius.is_finite()
        || !player_height.is_finite()
        || !body_center.iter().chain(&player_feet).chain(&player_vel).all(|v| v.is_finite())
    {
        return None;
    }
    let lo = player_feet[2] + player_radius;
    let hi = (player_feet[2] + player_height - player_radius).max(lo);
    let cz = body_center[2].clamp(lo, hi);
    let dx = body_center[0] - player_feet[0];
    let dy = body_center[1] - player_feet[1];
    let dz = body_center[2] - cz;
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    let contact_reach = player_radius + body_radius.max(FIXTURE_MIN_BODY_RADIUS) + FIXTURE_BUMP_REACH_MARGIN;
    if dist > contact_reach {
        return None;
    }
    let speed = (player_vel[0].powi(2) + player_vel[1].powi(2) + player_vel[2].powi(2)).sqrt();
    if speed < FIXTURE_MIN_PLAYER_SPEED {
        return None;
    }
    let horiz = dx.hypot(dy);
    let (rx, ry) = if horiz > FIXTURE_HORIZ_DIR_EPS {
        (dx / horiz, dy / horiz)
    } else {
        (player_vel[0] / speed, player_vel[1] / speed)
    };
    let vx = player_vel[0] * FIXTURE_BUMP_VEL_SHARE + rx * (speed * FIXTURE_BUMP_RADIAL_SHARE);
    let vy = player_vel[1] * FIXTURE_BUMP_VEL_SHARE + ry * (speed * FIXTURE_BUMP_RADIAL_SHARE);
    let vz = (player_vel[2] * FIXTURE_BUMP_VERT_VEL_SHARE + speed * FIXTURE_BUMP_UPWARD_LIFT_SHARE)
        .clamp(-FIXTURE_BUMP_MAX_VERT_SPEED, FIXTURE_BUMP_MAX_VERT_SPEED);
    let mag = (vx * vx + vy * vy + vz * vz).sqrt();
    if mag < FIXTURE_BUMP_MIN_SPEED {
        return None;
    }
    let cap = mag.min(FIXTURE_MAX_BUMP_SPEED);
    let s = cap / mag;
    Some([vx * s, vy * s, vz * s])
}

use bevy::prelude::{Component, Entity};
use fnv_collide::Iso;
use fnv_phys::{PhysWorld, RagdollReport, RagdollStart};
use std::collections::HashMap;

enum RigNodes {
    Blocks(HashMap<usize, Entity>),
    Names(HashMap<String, Entity>),
}

#[derive(Component)]
pub struct TrapRig {
    pub form_id: u32,
    pub path: String,
    nodes: RigNodes,
}

pub struct BoundBodies {
    pub poses: Vec<Iso>,
    pub moving: Vec<Option<Entity>>,
}

impl TrapRig {
    pub fn indexed(form_id: u32, path: &str, blocks: &[usize], entities: &[Entity]) -> Self {
        let nodes = blocks.iter().copied().zip(entities.iter().copied()).collect();
        Self {
            form_id,
            path: path.into(),
            nodes: RigNodes::Blocks(nodes),
        }
    }

    /// Fallout rigs retain their original animation name bindings.
    pub fn named(form_id: u32, path: &str, nodes: HashMap<String, Entity>) -> Self {
        Self {
            form_id,
            path: path.into(),
            nodes: RigNodes::Names(nodes),
        }
    }

    /// Resolve each starting pose and its follow target together. A missing
    /// instance node cannot invalidate the model used by another placement.
    pub fn bind(&self, rag: &Ragdoll, mut pose: impl FnMut(Entity) -> Option<Iso>) -> Option<BoundBodies> {
        let mut poses = Vec::with_capacity(rag.bodies.len());
        let mut moving = Vec::with_capacity(rag.bodies.len());
        for b in &rag.bodies {
            let e = *match &self.nodes {
                RigNodes::Blocks(map) => map.get(&b.object.node_block)?,
                RigNodes::Names(map) => map.get(b.object.node.as_ref()?)?,
            };
            poses.push(pose(e)?);
            moving.push((b.object.motion == Motion::Dynamic).then_some(e));
        }
        (!poses.is_empty()).then_some(BoundBodies { poses, moving })
    }
}

/// [design] Per-reference failure memory for rig release so an undrawn body node
/// or failed physics build logs once and does not warn or rebuild every frame,
/// without poisoning other placements of the same model path. Entries clear
/// automatically when the failed rig entity despawns or is replaced on reload.
#[derive(Default, Debug)]
pub struct FailedRigReleases {
    failed: HashMap<u32, Entity>,
}

impl FailedRigReleases {
    pub fn is_failed(&self, reference: u32, root: Entity) -> bool {
        self.failed.get(&reference).copied() == Some(root)
    }

    pub fn mark_failed(&mut self, reference: u32, root: Entity) {
        self.failed.insert(reference, root);
    }

    pub fn clear(&mut self, reference: u32) {
        self.failed.remove(&reference);
    }

    pub fn prune(&mut self, mut is_alive: impl FnMut(Entity) -> bool) {
        self.failed.retain(|_, root| is_alive(*root));
    }
}

pub struct ObjectRelease {
    reference: u32,
    held: fnv_phys::world::SuspendedKeyframes,
}
impl ObjectRelease {
    pub fn despawn(self, world: &mut PhysWorld) {
        world.remove_ragdoll(self.reference);
        world.resume_keyframes(self.held);
    }
}

/// [design] Transfer animation and collision ownership only after the object
/// builds without panicking. When `strict_complete` is `true` (Oblivion), partial
/// builds and conversion errors also reject the handoff and roll back the ragdoll;
/// when `false` (New Vegas), existing partial-build acceptance is preserved.
pub fn release_object(
    world: &mut PhysWorld,
    start: &RagdollStart<'_>,
    strict_complete: bool,
    stop_animation: impl FnOnce(),
) -> Result<(RagdollReport, ObjectRelease), String> {
    let reference = start.form_id;
    let built = nvf_assets::guard::guarded(|| {
        let report = world.add_object_ragdoll(start);
        if strict_complete
            && (report.bodies == 0
                || report.bodies != start.ragdoll.bodies.len()
                || !report.errors.is_empty())
        {
            return Err(format!(
                "incomplete object: {} of {} bodies, {} conversion errors",
                report.bodies,
                start.ragdoll.bodies.len(),
                report.errors.len()
            ));
        }
        Ok(report)
    });
    let report = built.inspect_err(|_| {
        world.remove_ragdoll(reference);
    })?;
    let held = world.suspend_keyframes(reference);
    stop_animation();
    Ok((report, ObjectRelease { reference, held }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constrained_base_covers_all_oblivion_fixture_record_types() {
        for sig in [b"ACTI", b"STAT", b"LIGH", b"MISC", b"CLOT", b"ARMO"] {
            assert!(is_oblivion_constrained_base(sig), "expected {sig:?} supported");
        }
        assert!(!is_oblivion_constrained_base(b"DOOR"));
        assert!(!is_oblivion_constrained_base(b"CONT"));
    }

    #[test]
    fn auto_release_requires_anchors_dynamic_bodies_and_joints() {
        assert!(should_auto_release_oblivion_rig(28, 4, 28));
        assert!(should_auto_release_oblivion_rig(1, 1, 1));
        assert!(!should_auto_release_oblivion_rig(0, 4, 4));
        assert!(!should_auto_release_oblivion_rig(4, 0, 4));
        assert!(!should_auto_release_oblivion_rig(4, 1, 0));
    }

    #[test]
    fn player_bump_imparts_bounded_swing_velocity_only_on_moving_contact() {
        assert!(player_fixture_bump_dv([18.0, 0.0, 72.0], 8.0, [0.0; 3], 20.0, 128.0, [0.0; 3]).is_none());
        assert!(player_fixture_bump_dv([120.0, 0.0, 72.0], 8.0, [0.0; 3], 20.0, 128.0, [200.0, 0.0, 0.0]).is_none());
        let dv = player_fixture_bump_dv([18.0, 4.0, 72.0], 8.0, [0.0; 3], 20.0, 128.0, [180.0, 0.0, 0.0])
            .expect("moving overlap must impart bump dv");
        let mag = (dv[0].powi(2) + dv[1].powi(2) + dv[2].powi(2)).sqrt();
        assert!(mag > 30.0 && mag <= FIXTURE_MAX_BUMP_SPEED + 0.1, "unexpected bump magnitude {mag}");
        assert!(dv[0] > 0.0, "bump should push along travel/outward direction");
    }
}
