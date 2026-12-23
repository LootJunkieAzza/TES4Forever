//! Shared physical route checks, obstacle avoidance and line-of-sight shortcuts.

use fnv_phys::{Filter, Key};
use nvf_play::phys::PhysState;

/// [design] Fade obstacle and crowd steering inside 96 units to reduce oscillation.
pub const NEAR_GOAL_RAMP_DIST: f32 = 96.0;
/// [design] Inside 48 units crowd repulsion is disabled and
/// whisker deflection is suppressed unless a solid static wall directly blocks the
/// center chest ray strictly before the goal.
pub const NEAR_GOAL_DIRECT_DIST: f32 = 48.0;

/// [design] Tuning parameters for multi-whisker physics obstacle avoidance.
/// All defaults are engine `[design]` values.
#[derive(Clone, Debug)]
pub struct WhiskerParams {
    /// [design] Forward whisker probe length in game units (default `68.0`).
    pub reach: f32,
    /// [design] Knee-height ray origin offset above actor feet (default `26.0`).
    pub knee_z: f32,
    /// [design] Chest-height ray origin offset above actor feet (default `74.0`).
    pub chest_z: f32,
    /// [design] Maximum vertical step height treated as climbable without swerving (default `36.0`).
    pub max_step_up: f32,
    /// [design] Minimum walkable surface normal Z when confirming a step ahead (default `0.62`).
    pub min_walkable_normal_z: f32,
    /// [design] Horizontal distance within which nearby actors exert soft separation steering (default `56.0`).
    pub crowd_radius: f32,
    /// Optional horizontal distance to the final destination / target NPC / target door.
    /// When `< NEAR_GOAL_RAMP_DIST` (`96.0u`), whisker deflection and crowd separation
    /// smoothly attenuate to prevent near-goal oscillation.
    pub goal_dist: Option<f32>,
    /// Entities excluded from whisker ray hits (typically self + openable doors when desired).
    pub exclude: Vec<Key>,
}

impl Default for WhiskerParams {
    fn default() -> Self {
        Self {
            reach: 68.0,
            knee_z: 26.0,
            chest_z: 74.0,
            max_step_up: 36.0,
            min_walkable_normal_z: 0.62,
            crowd_radius: 56.0,
            goal_dist: None,
            exclude: Vec::new(),
        }
    }
}

/// Steering recommendation produced by [`steer_around_obstacles`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteerDecision {
    /// Unit horizontal steering direction `[dx, dy]`.
    pub dir: [f32; 2],
    /// `true` when an obstacle or crowd forced deflection away from `desired_dir`.
    pub deflected: bool,
    /// `true` when a low climbable ledge/step was detected ahead and a jump helps clear it.
    pub suggest_jump: bool,
    /// Updated lateral side commitment (`+1.0` left/CCW or `-1.0` right/CW) for hysteresis.
    pub side_bias: f32,
}

#[inline]
fn normalize2(v: [f32; 2]) -> Option<[f32; 2]> {
    let len = v[0].hypot(v[1]);
    (len.is_finite() && len > 1e-4).then(|| [v[0] / len, v[1] / len])
}

#[inline]
fn rotate2(dir: [f32; 2], angle_rad: f32) -> [f32; 2] {
    let (s, c) = angle_rad.sin_cos();
    [dir[0] * c - dir[1] * s, dir[0] * s + dir[1] * c]
}

fn static_nav_filter(exclude: &[Key], exclude_refs: &[u32]) -> Filter {
    let mut filter = Filter {
        no_actors: true,
        no_dynamic: true,
        exclude: exclude.to_vec(),
        exclude_layers: fnv_phys::layers::character_ignores()
            .union(fnv_phys::layers::actor_volumes()),
        ..Default::default()
    };
    for &id in exclude_refs {
        filter.exclude.push(Key::Ref(id));
    }
    filter
}

/// Probe live Rapier colliders along forward + angled knee/chest whiskers and blend soft
/// actor crowd separation to produce a smooth obstacle-avoiding horizontal direction.
pub fn steer_around_obstacles(
    phys: &mut PhysState,
    feet: [f32; 3],
    desired_dir: [f32; 2],
    preferred_side: f32,
    nearby_actors: &[[f32; 3]],
    params: &WhiskerParams,
) -> SteerDecision {
    let side_bias = if preferred_side < 0.0 { -1.0 } else { 1.0 };
    let Some(base) = normalize2(desired_dir) else {
        return SteerDecision {
            dir: [0.0, 0.0],
            deflected: false,
            suggest_jump: false,
            side_bias,
        };
    };

    // Near-goal attenuation: smoothly ramp down crowd separation and whisker reach below
    // `NEAR_GOAL_RAMP_DIST` (96u) and disable non-wall deflections inside
    // `NEAR_GOAL_DIRECT_DIST` (48u) so actors converge cleanly onto target NPCs and doors.
    let goal_dist = params.goal_dist.filter(|d| d.is_finite() && *d >= 0.0);
    let near_goal_weight = match goal_dist {
        Some(gd) => {
            ((gd - NEAR_GOAL_DIRECT_DIST) / (NEAR_GOAL_RAMP_DIST - NEAR_GOAL_DIRECT_DIST))
                .clamp(0.0, 1.0)
        }
        None => 1.0,
    };
    let within_direct_zone = goal_dist.is_some_and(|gd| gd <= NEAR_GOAL_DIRECT_DIST);

    // Never probe past the target (avoids hitting a wall, counter, or doorframe behind an NPC/door).
    let effective_reach = match goal_dist {
        Some(gd) => {
            let max_goal_reach = (gd - 8.0).max(0.0);
            if max_goal_reach < 8.0 {
                return SteerDecision {
                    dir: base,
                    deflected: false,
                    suggest_jump: false,
                    side_bias,
                };
            }
            params.reach.min(max_goal_reach)
        }
        None => params.reach,
    };

    // 1. Soft horizontal separation from crowding NPCs in the same vertical level, smoothly
    //    ramped down to 0 inside `NEAR_GOAL_DIRECT_DIST` (48u).
    let mut sep = [0.0f32; 2];
    if params.crowd_radius > 1.0 && near_goal_weight > 0.0 {
        for &other in nearby_actors {
            if (other[2] - feet[2]).abs() > 88.0 {
                continue;
            }
            let rx = feet[0] - other[0];
            let ry = feet[1] - other[1];
            let d = rx.hypot(ry);
            if d > 1e-3 && d < params.crowd_radius {
                // Only separate when the other actor is roughly ahead or beside us.
                let toward_other_dot = (-rx * base[0] - ry * base[1]) / d;
                if toward_other_dot > -0.25 {
                    let w = (1.0 - d / params.crowd_radius) * 0.85 * near_goal_weight;
                    sep[0] += (rx / d) * w;
                    sep[1] += (ry / d) * w;
                }
            }
        }
    }

    let filter = static_nav_filter(&params.exclude, &[]);
    let knee_origin = [feet[0], feet[1], feet[2] + params.knee_z];
    let chest_origin = [feet[0], feet[1], feet[2] + params.chest_z];

    let q = phys.world.queries_no_hitvol();
    let probe_dir = |d: [f32; 2], reach: f32| -> (Option<f32>, Option<f32>) {
        let dir3 = [d[0], d[1], 0.0];
        let knee_hit = q.ray(knee_origin, dir3, reach, &filter).map(|h| h.distance);
        let chest_hit = q.ray(chest_origin, dir3, reach, &filter).map(|h| h.distance);
        (knee_hit, chest_hit)
    };

    let (center_knee, center_chest) = probe_dir(base, effective_reach);

    // Within 48u of the target, NEVER deflect away unless a solid full-height static wall
    // directly blocks the center chest ray strictly between feet and the target.
    if within_direct_zone && center_chest.is_none() {
        return SteerDecision {
            dir: base,
            deflected: false,
            suggest_jump: false,
            side_bias,
        };
    }

    // Between 48u and 96u, ignore low knee-only clutter near the goal beyond the ramped reach
    // so chairs, thresholds, and counters beside a target NPC/door never trigger oscillation.
    let knee_ignored_near_goal = center_chest.is_none()
        && near_goal_weight < 1.0
        && center_knee.is_some_and(|kd| kd > effective_reach * near_goal_weight.max(0.25));

    // Clear ahead: apply only gentle crowd separation if it doesn't push into a wall.
    if (center_knee.is_none() || knee_ignored_near_goal) && center_chest.is_none() {
        let blended = normalize2([base[0] + sep[0], base[1] + sep[1]]).unwrap_or(base);
        let deflected = sep[0].hypot(sep[1]) > 0.08;
        if deflected {
            let (bk, bc) = probe_dir(blended, effective_reach * 0.85);
            if bk.is_none() && bc.is_none() {
                return SteerDecision {
                    dir: blended,
                    deflected: true,
                    suggest_jump: false,
                    side_bias,
                };
            }
        }
        return SteerDecision {
            dir: base,
            deflected: false,
            suggest_jump: false,
            side_bias,
        };
    }

    // Stair / low curb check: knee blocked while chest is open -> test if the surface
    // immediately ahead is a walkable step up (<= max_step_up). If so, walk straight up!
    if let Some(kd) = center_knee {
        if center_chest.is_none() {
            let step_ahead = (kd + 18.0).min(effective_reach);
            let down_origin = [
                feet[0] + base[0] * step_ahead,
                feet[1] + base[1] * step_ahead,
                feet[2] + params.max_step_up + 24.0,
            ];
            if let Some(ground) = q.ray(
                down_origin,
                [0.0, 0.0, -1.0],
                params.max_step_up + 40.0,
                &filter,
            ) {
                let step_rise = ground.point[2] - feet[2];
                if ground.normal[2] >= params.min_walkable_normal_z
                    && step_rise >= -8.0
                    && step_rise <= params.max_step_up
                {
                    return SteerDecision {
                        dir: base,
                        deflected: false,
                        suggest_jump: step_rise > 24.0,
                        side_bias,
                    };
                }
            }
        }
    }

    // Center blocked by a wall, pillar, rock, tree, or furniture -> evaluate angled whiskers
    // (`±28°`, `±58°`, `±90°`) with gentle hysteresis toward `side_bias`.
    let angles_deg: &[f32] = if near_goal_weight < 0.5 && !within_direct_zone {
        &[28.0, -28.0, 58.0, -58.0]
    } else {
        &[28.0, -28.0, 58.0, -58.0, 90.0, -90.0]
    };
    let mut best: Option<(f32, [f32; 2], f32)> = None;
    for &deg in angles_deg {
        let rad = deg.to_radians();
        let cand = rotate2(base, rad);
        let reach = if deg.abs() >= 85.0 {
            effective_reach * 0.85
        } else {
            effective_reach
        };
        let (kh, ch) = probe_dir(cand, reach);
        let clear_dist = match (kh, ch) {
            (None, None) => reach,
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (Some(a), Some(b)) => a.min(b),
        };
        // Reject angles that are blocked right at the actor's shoulder (< 16u when near goal, 20u otherwise).
        let min_clear = if near_goal_weight < 1.0 { 16.0 } else { 20.0 };
        if clear_dist < min_clear {
            continue;
        }
        // Check that ground exists in the steered direction (avoid steering off a cliff/ledge).
        let probe_step = (clear_dist * 0.7).clamp(18.0, 48.0);
        let floor_ok = q
            .ray(
                [
                    feet[0] + cand[0] * probe_step,
                    feet[1] + cand[1] * probe_step,
                    feet[2] + 48.0,
                ],
                [0.0, 0.0, -1.0],
                128.0,
                &filter,
            )
            .is_some_and(|h| h.normal[2] >= params.min_walkable_normal_z);
        if !floor_ok {
            continue;
        }

        let align = cand[0] * base[0] + cand[1] * base[1];
        let cand_side = if deg > 0.0 { 1.0 } else { -1.0 };
        let hysteresis = if (cand_side - side_bias).abs() < 0.5 { 8.0 } else { 0.0 };
        let fully_clear_bonus = if kh.is_none() && ch.is_none() { 30.0 } else { 0.0 };
        let align_weight = 24.0 + 28.0 * (1.0 - near_goal_weight);
        let score = clear_dist + align * align_weight + hysteresis + fully_clear_bonus;
        if best.is_none_or(|(bs, _, _)| score > bs) {
            best = Some((score, cand, cand_side));
        }
    }

    if let Some((_, dir, chosen_side)) = best {
        SteerDecision {
            dir,
            deflected: true,
            suggest_jump: false,
            side_bias: chosen_side,
        }
    } else if near_goal_weight < 1.0 {
        // Near a goal and boxed in on angled rays -> hold straight toward the goal instead
        // of oscillating `±90°` and jumping in place.
        SteerDecision {
            dir: base,
            deflected: false,
            suggest_jump: false,
            side_bias,
        }
    } else {
        // Boxed in on all forward angles -> try flanking along `side_bias` with a jump hint.
        SteerDecision {
            dir: rotate2(base, (side_bias * 90.0_f32).to_radians()),
            deflected: true,
            suggest_jump: true,
            side_bias: -side_bias,
        }
    }
}

/// Confirm via live Rapier rays that the straight segment `[a, b]` has clear knee/chest
/// line-of-sight AND continuous walkable floor support without abrupt cliffs or walls.
pub fn los_walkable_clear(
    phys: &mut PhysState,
    a: [f32; 3],
    b: [f32; 3],
    exclude_refs: &[u32],
) -> bool {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    let hd = dx.hypot(dy);
    if !hd.is_finite() || !dz.is_finite() {
        return false;
    }
    if hd < 8.0 {
        return dz.abs() <= 40.0;
    }
    // Reject overly steep chords (> ~40° overall slope).
    if dz.abs() > hd * 0.85 + 32.0 {
        return false;
    }
    let filter = static_nav_filter(&[], exclude_refs);
    let q = phys.world.queries_no_hitvol();

    // 1. Horizontal-ish knee and chest raycasts along the chord (including lateral shoulder offsets
    //    so string-pulling never scrapes a pillar corner or doorframe!).
    let seg_len = hd.hypot(dz);
    let dir = [dx / seg_len, dy / seg_len, dz / seg_len];
    let right = [dy / hd, -dx / hd];
    let check_len = (seg_len - 8.0).max(1.0);
    for up in [32.0_f32, 76.0_f32] {
        for lateral in [0.0_f32, -16.0_f32, 16.0_f32] {
            let origin = [
                a[0] + right[0] * lateral,
                a[1] + right[1] * lateral,
                a[2] + up,
            ];
            if q.ray(origin, dir, check_len, &filter).is_some() {
                return false;
            }
        }
    }

    // 2. Sample ground support every ~72u along the chord to prevent shortcutting across
    //    balcony gaps, pits, water drops, or staircases.
    let samples = ((hd / 72.0).ceil() as usize).clamp(1, 24);
    let mut prev_z = a[2];
    for i in 1..=samples {
        let t = i as f32 / (samples + 1) as f32;
        let px = a[0] + dx * t;
        let py = a[1] + dy * t;
        let expect_z = a[2] + dz * t;
        let probe_z = expect_z.max(prev_z) + 56.0;
        let Some(hit) = q.ray([px, py, probe_z], [0.0, 0.0, -1.0], 144.0, &filter) else {
            return false;
        };
        if hit.normal[2] < 0.62 {
            return false;
        }
        let step = hit.point[2] - prev_z;
        if step > 40.0 || step < -56.0 {
            return false;
        }
        prev_z = hit.point[2];
    }
    (b[2] - prev_z) <= 44.0 && (prev_z - b[2]) <= 64.0
}

/// Resolve a classic grid route without editing the authored graph. Only the
/// matching loaded interior has geometry suitable for testing its edges.
#[cfg_attr(not(test), expect(dead_code, reason = "pending actor navigation integration"))]
pub(crate) fn checked_pgrd_route(
    grid: Option<&fnv_world::pathgrid::PathGrid>,
    space: fnv_nav::Space,
    from: [f32; 3],
    to: [f32; 3],
    phys: Option<&mut PhysState>,
    exclude: &[u32],
) -> Option<Vec<[f32; 3]>> {
    use bevy::math::Vec3;
    let grid = grid?;
    let Some(phys) = phys.filter(|p| {
        space == fnv_nav::Space::Interior(grid.cell) && p.world.fixed_bounds().is_some()
    }) else {
        return grid.find_path(from, to);
    };
    // [design] Limit direct approaches to 220 units on clear, supported ground.
    let distance = |a: [f32; 3], b: [f32; 3]| Vec3::from(a).distance_squared(b.into());
    if distance(from, to) <= 220.0 * 220.0 && los_walkable_clear(phys, from, to, exclude) {
        return Some(vec![to]);
    }
    let mut nearest_visible = |pos| {
        let mut points: Vec<_> = grid.points.iter().enumerate().filter(|(_, p)| p.enabled).collect();
        points.sort_by(|(_, a), (_, b)| distance(pos, a.pos).total_cmp(&distance(pos, b.pos)));
        points.into_iter()
            .find(|(_, p)| los_walkable_clear(phys, pos, p.pos, exclude))
            .map(|(i, _)| i)
    };
    let start = nearest_visible(from)?;
    let goal = nearest_visible(to)?;
    let mut graph = std::borrow::Cow::Borrowed(grid);
    'search: loop {
        let path = graph.shortest_path_indices(start, goal)?;
        for pair in path.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if los_walkable_clear(phys, grid.points.get(a)?.pos, grid.points.get(b)?.pos, exclude) {
                continue;
            }
            // Exclude both directions for this search only. A retry must remove
            // at least one forward edge, even for malformed adjacency lists.
            let edges = &mut graph.to_mut().adjacency;
            let forward = edges.get_mut(a)?;
            let before = forward.len();
            forward.retain(|&i| usize::from(i) != b);
            if forward.len() == before {
                return None;
            }
            edges.get_mut(b)?.retain(|&i| usize::from(i) != a);
            continue 'search;
        }
        return path.into_iter().map(|i| grid.points.get(i).map(|p| p.pos)).collect();
    }
}

/// Test a proposed translation using current actor dimensions. The caller owns
/// movement, waypoint and replanning state.
#[cfg_attr(not(test), expect(dead_code, reason = "pending actor navigation integration"))]
pub(crate) fn translation_blocked(
    phys: &mut PhysState,
    actor: u32,
    from: [f32; 3],
    to: [f32; 3],
) -> bool {
    if from == to {
        return false;
    }
    let params = nvf_play::phys::npc_params(phys.actor_heights.get(&actor).copied());
    let radius = phys.actor_block_radii.get(&actor).copied()
        .filter(|r| r.is_finite() && *r > 0.0)
        .unwrap_or(params.radius);
    !capsule_clear(phys, from, to, radius, params.height.max(radius * 2.0))
}

pub(crate) fn capsule_clear(
    phys: &mut PhysState,
    mut from: [f32; 3],
    mut to: [f32; 3],
    radius: f32,
    height: f32,
) -> bool {
    // [design] A one-unit floor skin avoids contact with supporting geometry.
    from[2] += 1.0;
    to[2] += 1.0;
    let filter = Filter {
        no_actors: true,
        exclude_layers: fnv_phys::layers::character_ignores().union(fnv_phys::layers::actor_volumes()),
        ..Default::default()
    };
    phys.world.queries_no_hitvol().sweep_capsule(from, to, radius, height, &filter).is_none()
}

/// String-pull a waypoint polyline (such as a `PGRD` path leg) by removing redundant
/// intermediate corners whenever [`los_walkable_clear`] confirms clear walkable ground.
pub fn shortcut_waypoints(
    phys: &mut PhysState,
    points: &[[f32; 3]],
    exclude_refs: &[u32],
) -> Vec<[f32; 3]> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(points.len());
    let mut anchor = 0usize;
    out.push(points[anchor]);
    while anchor + 1 < points.len() {
        let mut farthest = anchor + 1;
        let max_j = (anchor + 10).min(points.len() - 1);
        for j in (anchor + 2..=max_j).rev() {
            let hd = (points[j][0] - points[anchor][0]).hypot(points[j][1] - points[anchor][1]);
            // Keep individual shortcut spans bounded so long exterior walks keep terrain fidelity.
            if hd <= 1024.0 && los_walkable_clear(phys, points[anchor], points[j], exclude_refs) {
                farthest = j;
                break;
            }
        }
        out.push(points[farthest]);
        anchor = farthest;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use fnv_phys::{PhysParams, PhysWorld};

    fn make_phys_with_floor_and_pillar() -> PhysState {
        let mut phys = PhysState::default();
        phys.world = nvf_play::phys::deferred::DeferredWorld::new(PhysWorld::new(PhysParams::default()));
        // Floor slab z in [-16, 0], x in [-400, 800], y in [-400, 400]
        assert!(phys.world.add_static_box(1, [200.0, 0.0, -8.0], [600.0, 400.0, 8.0]));
        // Solid central pillar at x=160, y=0, half-extents (28, 28, 120)
        assert!(phys.world.add_static_box(2, [160.0, 0.0, 120.0], [28.0, 28.0, 120.0]));
        phys.world.update_queries();
        phys
    }

    fn detour_grid() -> fnv_world::pathgrid::PathGrid {
        use fnv_world::pathgrid::{PathGrid, PathGridPoint};
        let points = [[0., 0., 0.], [320., 0., 0.], [0., 140., 0.], [320., 140., 0.]]
            .into_iter()
            .map(|pos| PathGridPoint { pos, connection_count: 2, auto_generated: false, enabled: true })
            .collect();
        PathGrid {
            form_id: 7301,
            cell: 73,
            points,
            adjacency: vec![vec![1, 2], vec![0, 3], vec![0, 3], vec![1, 2]],
            inter_cell: vec![],
            ref_links: vec![],
        }
    }

    #[test]
    fn interior_detours_then_reuses_the_original_edge_after_removal() {
        let grid = detour_grid();
        let original = grid.clone();
        let [start, goal, left, right] = [0, 1, 2, 3].map(|i| grid.points[i].pos);
        let space = fnv_nav::Space::Interior(grid.cell);
        let mut phys = make_phys_with_floor_and_pillar();
        let route = |p: &mut PhysState| checked_pgrd_route(Some(&grid), space, start, goal, Some(p), &[]);
        for _ in 0..2 {
            assert_eq!(route(&mut phys), Some(vec![start, left, right, goal]));
            assert_eq!(grid, original);
        }
        assert_eq!(
            checked_pgrd_route(Some(&grid), space, goal, start, Some(&mut phys), &[]),
            Some(vec![goal, right, left, start]),
        );
        assert_eq!(
            checked_pgrd_route(Some(&grid), space, start, goal, Some(&mut phys), &[2]),
            Some(vec![start, goal]),
        );
        assert!(phys.world.remove_ref(2));
        phys.world.update_queries();
        assert_eq!(route(&mut phys), Some(vec![start, goal]));
        assert_eq!(grid, original);
    }

    #[test]
    fn blocked_short_walk_replans_or_stops_without_a_blind_fallback() {
        let mut grid = detour_grid();
        let mut phys = make_phys_with_floor_and_pillar();
        let space = fnv_nav::Space::Interior(grid.cell);
        let start = [60., 0., 0.];
        let goal = [260., 0., 0.];
        let mut route = |g: &fnv_world::pathgrid::PathGrid| {
            checked_pgrd_route(Some(g), space, start, goal, Some(&mut phys), &[])
        };
        assert_eq!(route(&grid).unwrap().len(), 4);
        grid.points[2].enabled = false;
        assert_eq!(route(&grid), None);
        grid.adjacency = vec![vec![1, u16::MAX]];
        assert_eq!(route(&grid), None);
    }

    #[test]
    fn direct_walk_requires_a_loaded_matching_interior_and_clear_ground() {
        let grid = detour_grid();
        let mut phys = make_phys_with_floor_and_pillar();
        let space = fnv_nav::Space::Interior(grid.cell);
        let a = [0., 140., 0.];
        let b = [220., 140., 0.];
        let authored = grid.find_path(a, b);
        assert_eq!(authored, Some(vec![a, grid.points[3].pos]));
        assert_eq!(checked_pgrd_route(None, space, a, b, Some(&mut phys), &[]), None);
        assert_eq!(checked_pgrd_route(Some(&grid), space, a, b, None, &[]), authored);
        let mut empty = PhysState::default();
        assert_eq!(checked_pgrd_route(Some(&grid), space, a, b, Some(&mut empty), &[]), authored);
        for other in [fnv_nav::Space::World(73), fnv_nav::Space::Interior(74)] {
            assert_eq!(checked_pgrd_route(Some(&grid), other, a, b, Some(&mut phys), &[]), authored);
        }
        assert_eq!(checked_pgrd_route(Some(&grid), space, a, b, Some(&mut phys), &[]), Some(vec![b]));
        let far = [221., 140., 0.];
        assert_eq!(checked_pgrd_route(Some(&grid), space, a, far, Some(&mut phys), &[]), authored);
    }

    #[test]
    fn translation_checks_live_capsule_and_ignores_floor_contact() {
        let mut phys = make_phys_with_floor_and_pillar();
        let actor = 92;
        let blocked = |p: &mut PhysState, y| translation_blocked(p, actor, [0., y, 0.], [320., y, 0.]);
        assert!(blocked(&mut phys, 0.));
        assert!(!blocked(&mut phys, 140.));
        assert!(!translation_blocked(&mut phys, actor, [0.; 3], [0.; 3]));
        phys.actor_heights.insert(actor, 88.);
        phys.actor_block_radii.insert(actor, 8.);
        assert!(!blocked(&mut phys, 44.));
        phys.actor_block_radii.insert(actor, 24.);
        assert!(blocked(&mut phys, 44.));
        assert!(phys.world.remove_ref(2));
        phys.world.update_queries();
        assert!(!blocked(&mut phys, 0.));
    }

    #[test]
    fn whiskers_steer_around_pillar_and_stairs_stay_straight() {
        let mut phys = make_phys_with_floor_and_pillar();
        let params = WhiskerParams::default();

        // Facing straight into pillar from (100, 0, 0) toward +X -> must deflect cleanly around it!
        let decision = steer_around_obstacles(&mut phys, [100.0, 0.0, 0.0], [1.0, 0.0], 1.0, &[], &params);
        assert!(decision.deflected, "expected whisker deflection around pillar: {decision:?}");
        assert!(
            decision.dir[1].abs() > 0.3,
            "expected lateral steer around pillar, got {:?}",
            decision.dir
        );

        // Open lane along y = 140 -> straight ahead with zero deflection.
        let open = steer_around_obstacles(&mut phys, [100.0, 140.0, 0.0], [1.0, 0.0], 1.0, &[], &params);
        assert!(!open.deflected);
        assert!((open.dir[0] - 1.0).abs() < 1e-3);

        // Low climbable stair step (height 20u at x=200, y=240): knee sees it, chest is clear,
        // downward probe confirms walkable top -> keeps going straight up the stair!
        assert!(phys.world.add_static_box(3, [220.0, 240.0, 10.0], [40.0, 60.0, 10.0]));
        phys.world.update_queries();
        let stair = steer_around_obstacles(&mut phys, [155.0, 240.0, 0.0], [1.0, 0.0], 1.0, &[], &params);
        assert!(!stair.deflected, "climbable stair must not cause lateral swerve: {stair:?}");
        assert!((stair.dir[0] - 1.0).abs() < 1e-3);
    }

    #[test]
    fn shortcut_waypoints_removes_open_zigzag_and_respects_pillar() {
        let mut phys = make_phys_with_floor_and_pillar();

        // Zig-zag across clear open lane y=160..220 should collapse to direct [start, end]!
        let open_zigzag = [
            [0.0, 180.0, 0.0],
            [120.0, 220.0, 0.0],
            [240.0, 160.0, 0.0],
            [360.0, 180.0, 0.0],
        ];
        let smoothed = shortcut_waypoints(&mut phys, &open_zigzag, &[]);
        assert_eq!(
            smoothed,
            vec![[0.0, 180.0, 0.0], [360.0, 180.0, 0.0]],
            "open PGRD zig-zag should string-pull to direct segment"
        );

        // Detour going around the pillar at (160, 0) must NOT cut straight through the pillar!
        let around_pillar = [
            [40.0, 0.0, 0.0],
            [160.0, 96.0, 0.0],
            [280.0, 0.0, 0.0],
        ];
        let kept = shortcut_waypoints(&mut phys, &around_pillar, &[]);
        assert_eq!(
            kept.len(),
            3,
            "string-pulling must keep the pillar detour waypoint: {kept:?}"
        );
    }

    #[test]
    fn near_goal_converges_to_target_npc_or_door_without_oscillating() {
        let mut phys = PhysState::default();
        phys.world =
            nvf_play::phys::deferred::DeferredWorld::new(PhysWorld::new(PhysParams::default()));
        // Continuous floor slab
        assert!(phys.world.add_static_box(1, [200.0, 0.0, -8.0], [500.0, 300.0, 8.0]));
        // Solid wall immediately behind target NPC/door at x=316 (just 16u behind target at x=300!)
        assert!(phys.world.add_static_box(2, [330.0, 0.0, 96.0], [14.0, 200.0, 96.0]));
        phys.world.update_queries();

        let target = [300.0_f32, 0.0, 0.0];
        // Target NPC itself + bystander standing right beside the target NPC (crowd_radius = 56u)
        let crowd = [target, [300.0, 26.0, 0.0]];

        let mut pos = [140.0_f32, 0.0, 0.0];
        let mut side = 1.0_f32;
        let step_size = 12.0_f32;
        let mut prev_dist = (target[0] - pos[0]).hypot(target[1] - pos[1]);
        let mut reversals = 0usize;

        for _ in 0..32 {
            let dx = target[0] - pos[0];
            let dy = target[1] - pos[1];
            let dist = dx.hypot(dy);
            if dist < 12.0 {
                break;
            }
            let params = WhiskerParams {
                reach: 72.0,
                crowd_radius: 56.0,
                goal_dist: Some(dist),
                ..Default::default()
            };
            let decision = steer_around_obstacles(
                &mut phys,
                pos,
                [dx / dist, dy / dist],
                side,
                &crowd,
                &params,
            );
            side = decision.side_bias;
            pos[0] += decision.dir[0] * step_size;
            pos[1] += decision.dir[1] * step_size;
            let next_dist = (target[0] - pos[0]).hypot(target[1] - pos[1]);
            if next_dist > prev_dist + 0.5 {
                reversals += 1;
            }
            prev_dist = next_dist;
        }

        let final_dist = (target[0] - pos[0]).hypot(target[1] - pos[1]);
        assert!(
            final_dist < 16.0,
            "actor must converge cleanly within < 16u of wall-backed target NPC/door, ended at {final_dist:.1}u ({pos:?})"
        );
        assert_eq!(
            reversals, 0,
            "actor must approach target NPC/door monotonically without oscillating"
        );
    }

    #[test]
    fn within_48u_suppresses_crowd_and_back_wall_but_still_deflects_solid_front_wall() {
        let mut phys = PhysState::default();
        phys.world =
            nvf_play::phys::deferred::DeferredWorld::new(PhysWorld::new(PhysParams::default()));
        assert!(phys.world.add_static_box(1, [200.0, 0.0, -8.0], [500.0, 300.0, 8.0]));
        // Solid full-height partition wall at x=220 (width 16u -> front face at x=212)
        assert!(phys.world.add_static_box(2, [220.0, 0.0, 96.0], [8.0, 28.0, 96.0]));
        phys.world.update_queries();

        // Case A: Target at x=204 (just 8u in front of wall, 40u from feet at x=164) with
        // crowding NPC right at the target -> zero deflection!
        let params_clear = WhiskerParams {
            reach: 72.0,
            crowd_radius: 56.0,
            goal_dist: Some(40.0),
            ..Default::default()
        };
        let d_clear = steer_around_obstacles(
            &mut phys,
            [164.0, 0.0, 0.0],
            [1.0, 0.0],
            1.0,
            &[[200.0, 4.0, 0.0]],
            &params_clear,
        );
        assert!(
            !d_clear.deflected,
            "within 48u with wall behind target and crowding NPC, must walk straight: {d_clear:?}"
        );

        // Case B: Target at x=238 (44u from feet at x=194), solid full-height wall strictly
        // between feet and target (front face at x=212, only 18u ahead) -> MUST deflect around wall!
        let params_blocked = WhiskerParams {
            reach: 72.0,
            crowd_radius: 56.0,
            goal_dist: Some(44.0),
            ..Default::default()
        };
        let d_blocked = steer_around_obstacles(
            &mut phys,
            [194.0, 0.0, 0.0],
            [1.0, 0.0],
            1.0,
            &[],
            &params_blocked,
        );
        assert!(
            d_blocked.deflected && d_blocked.dir[1].abs() > 0.3,
            "solid static wall strictly blocking center ray within 48u must still deflect: {d_blocked:?}"
        );
    }
}
