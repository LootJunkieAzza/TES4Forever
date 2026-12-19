//! Oblivion (TES4) Radiant AI, `PGRD` pathgrid navigation, `FACT`/`AIDT` hostility,
//! shop hours, Essential knockout recovery, NPC-to-NPC chatter, and escort transitions.
//!
//! Strictly gated on [`nvf_assets::data::oblivion_game`] so Fallout: New Vegas and TTW
//! behavior is completely untouched.

use bevy::prelude::*;
use fnv_game::oblivion_systems::{select_radiant_package, OblivionPackageType, RadiantPackageEntry};
use fnv_game::package::Clock;
use fnv_sim::FormId;
use fnv_world::pathgrid::PathGrid;
use std::collections::{BTreeMap, BTreeSet};

/// Default Oblivion shop opening hour (`08:00`).
pub const SHOP_OPEN_HOUR: f64 = 8.0;
/// Default Oblivion shop closing hour (`20:00`).
pub const SHOP_CLOSE_HOUR: f64 = 20.0;
/// Seconds an Essential NPC remains unconscious before recovering.
#[allow(dead_code)]
/// Default unconscious duration for knocked-out essential NPCs [design].
pub const ESSENTIAL_UNCONSCIOUS_SECS: f32 = 10.0;
/// Cooldown between ambient NPC-to-NPC chatter exchanges in seconds [design].
pub const DEFAULT_CHATTER_COOLDOWN_SECS: f32 = 18.0;
/// Maximum distance (game units) between two NPCs starting ambient chatter [design].
pub const CHATTER_MAX_DISTANCE: f32 = 384.0;
/// Default arrival distance (game units) when advancing along `PGRD` waypoints [design].
pub const WAYPOINT_ARRIVAL_RADIUS: f32 = 48.0;
/// Minimum bounty at which guards treat the player as hostile on sight
/// (`iCrimeGoldAttackMin`, `0x000C4A27`) [observed: `Oblivion.esm` GMST].
pub const GUARD_BOUNTY_HOSTILE_THRESHOLD: i32 = 500;

/// Bevy plugin installing the Oblivion-gated AI update system.
pub struct OblivionAiPlugin;

impl Plugin for OblivionAiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OblivionAiSystemState>()
            .add_systems(Update, tick_oblivion_ai);
    }
}

/// Shop operating hours window in game hours (`0.0..24.0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OblivionShopHours {
    pub open_hour: f64,
    pub close_hour: f64,
}

impl Default for OblivionShopHours {
    fn default() -> Self {
        Self { open_hour: SHOP_OPEN_HOUR, close_hour: SHOP_CLOSE_HOUR }
    }
}

impl OblivionShopHours {
    /// Returns `true` when `hour` falls inside `[open_hour, close_hour]`, handling
    /// both daytime windows (`8.0..=20.0`) and overnight wrap-around windows.
    pub fn is_open(self, hour: f64) -> bool {
        if !hour.is_finite() || !self.open_hour.is_finite() || !self.close_hour.is_finite() {
            return false;
        }
        let h = hour.rem_euclid(24.0);
        let open = self.open_hour.rem_euclid(24.0);
        let close = self.close_hour.rem_euclid(24.0);
        if open <= close {
            h >= open && h <= close
        } else {
            h >= open || h <= close
        }
    }
}

/// Combat/hostility disposition derived purely from `FACT`, `AIDT`, bounty, and state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OblivionCombatDisposition {
    Neutral,
    Alert,
    Hostile,
    Flee,
    Unconscious,
}

/// Pending ambient NPC-to-NPC conversation request emitted by [`select_npc_chatter_pairs`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OblivionChatterIntent {
    pub speaker: FormId,
    pub listener: FormId,
}

/// Per-NPC Oblivion AI runtime state tracked on entities and in [`OblivionAiSystemState`].
#[derive(Component, Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub struct OblivionNpcAiState {
    pub form_id: FormId,
    pub cell_id: u32,
    pub pos: [f32; 3],
    pub path_waypoints: Vec<[f32; 3]>,
    pub waypoint_idx: usize,
    pub aggression: u8,
    pub confidence: u8,
    pub energy: u8,
    pub responsibility: u8,
    pub factions: Vec<(FormId, i32)>,
    pub essential: bool,
    pub unconscious_timer: f32,
    pub escort_target: Option<FormId>,
    pub chatter_cooldown: f32,
    pub current_package: Option<OblivionPackageType>,
    pub is_guard: bool,
    pub provoked: bool,
    pub hp_ratio: f32,
    pub move_speed: f32,
    pub packages: Vec<RadiantPackageEntry>,
    pub completed_daily_packages: BTreeSet<FormId>,
    pub last_escort_cell: Option<u32>,
    pub needs_door_follow: bool,
}

impl Default for OblivionNpcAiState {
    fn default() -> Self {
        Self {
            form_id: FormId(0),
            cell_id: 0,
            pos: [0.0; 3],
            path_waypoints: Vec::new(),
            waypoint_idx: 0,
            aggression: 5,
            confidence: 50,
            energy: 50,
            responsibility: 50,
            factions: Vec::new(),
            essential: false,
            unconscious_timer: 0.0,
            escort_target: None,
            chatter_cooldown: 0.0,
            current_package: None,
            is_guard: false,
            provoked: false,
            hp_ratio: 1.0,
            move_speed: 140.0,
            packages: Vec::new(),
            completed_daily_packages: BTreeSet::new(),
            last_escort_cell: None,
            needs_door_follow: false,
        }
    }
}

/// Resource owning active Oblivion `PGRD` graphs, NPC AI states, faction relations,
/// shop operating hours, and pending intents produced each frame.
#[derive(Resource, Debug, Clone, Default)]
pub struct OblivionAiSystemState {
    pub pathgrids: BTreeMap<u32, PathGrid>,
    pub npcs: BTreeMap<FormId, OblivionNpcAiState>,
    pub faction_reactions: BTreeMap<(FormId, FormId), i32>,
    #[allow(dead_code)]
    pub shop_hours: BTreeMap<FormId, OblivionShopHours>,
    pub player_factions: Vec<(FormId, i32)>,
    pub player_bounty: i32,
    pub clock: Clock,
    pub pending_chatter: Vec<OblivionChatterIntent>,
    pub pending_dispositions: BTreeMap<FormId, OblivionCombatDisposition>,
    pub pending_escort_transitions: Vec<(FormId, u32, u32)>,
}

/// Plans an A* route across enabled nodes of a TES4 `PGRD` pathgrid.
pub fn plan_pgrd_route(grid: &PathGrid, from: [f32; 3], to: [f32; 3]) -> Option<Vec<[f32; 3]>> {
    grid.find_path(from, to)
}

/// Enables or disables all `PGRD` pathgrid points linked to `reference` via `PGRL`.
#[allow(dead_code)]
pub fn toggle_linked_pathpoints(grid: &mut PathGrid, reference: u32, enabled: bool) -> usize {
    grid.set_linked_points_enabled(reference, enabled)
}

/// Advances `pos` along `waypoints` at `speed` units/second for `dt` seconds.
///
/// Returns `true` when there are no remaining waypoints to traverse.
pub fn step_along_waypoints(
    pos: &mut [f32; 3],
    waypoints: &[[f32; 3]],
    waypoint_idx: &mut usize,
    speed: f32,
    dt: f32,
    arrival_radius: f32,
) -> bool {
    if *waypoint_idx >= waypoints.len() {
        return true;
    }
    if !dt.is_finite() || dt <= 0.0 || !speed.is_finite() || speed <= 0.0 {
        return false;
    }
    let radius = if arrival_radius.is_finite() { arrival_radius.max(0.0) } else { 0.0 };
    let mut budget = speed * dt;

    while let Some(&target) = waypoints.get(*waypoint_idx) {
        let dx = target[0] - pos[0];
        let dy = target[1] - pos[1];
        let dz = target[2] - pos[2];
        let dist_sq = dx * dx + dy * dy + dz * dz;
        if !dist_sq.is_finite() {
            return true;
        }
        let dist = dist_sq.sqrt();
        if dist <= radius {
            *waypoint_idx = waypoint_idx.saturating_add(1);
            continue;
        }
        if budget >= dist {
            *pos = target;
            budget -= dist;
            *waypoint_idx = waypoint_idx.saturating_add(1);
            continue;
        }
        let inv = budget / dist;
        pos[0] += dx * inv;
        pos[1] += dy * inv;
        pos[2] += dz * inv;
        return false;
    }
    true
}

/// Computes the lowest (most hostile) `FACT` reaction modifier between two faction lists.
///
/// Uses strictly numeric `FormId` pairs — zero name/keyword matching.
pub fn faction_reaction_modifier(
    npc_factions: &[(FormId, i32)],
    target_factions: &[(FormId, i32)],
    reactions: &BTreeMap<(FormId, FormId), i32>,
) -> i32 {
    let mut worst: Option<i32> = None;
    for &(src, _) in npc_factions {
        for &(dst, _) in target_factions {
            if let Some(&mod_val) = reactions.get(&(src, dst)) {
                worst = Some(match worst {
                    None => mod_val,
                    Some(cur) => cur.min(mod_val),
                });
            }
        }
    }
    worst.unwrap_or(0)
}

/// Evaluates whether `npc` is neutral, alert, hostile, fleeing, or unconscious against
/// `target_factions` using `FACT` reaction modifiers, `AIDT` aggression/confidence, HP ratio,
/// provocation state, and guard bounty thresholds.
pub fn evaluate_npc_combat_disposition(
    npc: &OblivionNpcAiState,
    target_factions: &[(FormId, i32)],
    reactions: &BTreeMap<(FormId, FormId), i32>,
    player_bounty: i32,
) -> OblivionCombatDisposition {
    if npc.essential && (npc.unconscious_timer > 0.0 || npc.hp_ratio <= 0.0) {
        return OblivionCombatDisposition::Unconscious;
    }

    let min_reaction = faction_reaction_modifier(&npc.factions, target_factions, reactions);
    let effective_aggression = i32::from(npc.aggression).saturating_sub(min_reaction);
    let guard_hostile = npc.is_guard && player_bounty >= GUARD_BOUNTY_HOSTILE_THRESHOLD;
    // Aligned with `fnv_game::oblivion_living_world::evaluate_hostility` (`<= -25` faction
    // hostility modifier, `>= iCrimeGoldAttackMin` guard bounty) [documented: CS Wiki].
    let hostile = npc.provoked
        || guard_hostile
        || min_reaction <= -25
        || npc.aggression >= 80
        || effective_aggression >= 75;

    let hp = if npc.hp_ratio.is_finite() { npc.hp_ratio.clamp(0.0, 1.0) } else { 1.0 };
    let conf = f32::from(npc.confidence.min(100));
    // Aligned with `fnv_game::oblivion_living_world::evaluate_hostility` [documented: CS Wiki].
    let flee_threshold = (1.0 - conf / 100.0).clamp(0.0, 1.0);

    if npc.confidence == 0 && (npc.provoked || min_reaction < 0 || guard_hostile) {
        return OblivionCombatDisposition::Flee;
    }
    if hostile && npc.confidence < 100 && hp <= flee_threshold {
        return OblivionCombatDisposition::Flee;
    }
    if hostile {
        return OblivionCombatDisposition::Hostile;
    }
    if npc.aggression >= 30 && min_reaction < 0 {
        return OblivionCombatDisposition::Alert;
    }
    OblivionCombatDisposition::Neutral
}

/// Knocks an Essential NPC unconscious for [`ESSENTIAL_UNCONSCIOUS_SECS`].
/// Returns `false` if the NPC is not Essential.
#[allow(dead_code)]
pub fn knock_out_essential(npc: &mut OblivionNpcAiState) -> bool {
    if !npc.essential {
        return false;
    }
    npc.unconscious_timer = ESSENTIAL_UNCONSCIOUS_SECS;
    npc.hp_ratio = 0.0;
    true
}

/// Ticks Essential knockout recovery. Returns `true` on the frame the NPC wakes up.
pub fn tick_essential_recovery(npc: &mut OblivionNpcAiState, dt: f32) -> bool {
    if !npc.essential || npc.unconscious_timer <= 0.0 {
        return false;
    }
    if !dt.is_finite() || dt <= 0.0 {
        return false;
    }
    npc.unconscious_timer = (npc.unconscious_timer - dt).max(0.0);
    if npc.unconscious_timer <= 0.0 {
        npc.hp_ratio = npc.hp_ratio.max(0.5);
        return true;
    }
    false
}

/// Returns `true` when `hour` lies within `shop_hours` (defaults to `08:00..=20:00`).
pub fn is_shop_open_at(shop_hours: Option<&OblivionShopHours>, hour: f64) -> bool {
    shop_hours.copied().unwrap_or_default().is_open(hour)
}

/// Selects and stores the active Radiant AI package for `npc` at `clock`.
pub fn update_npc_radiant_schedule(
    npc: &mut OblivionNpcAiState,
    clock: &Clock,
) -> Option<OblivionPackageType> {
    let selected = select_radiant_package(&npc.packages, clock, &npc.completed_daily_packages)
        .map(|entry| entry.package_type);
    npc.current_package = selected;
    selected
}

/// Returns `true` if `npc` can offer merchant/service interaction right now.
#[allow(dead_code)]
pub fn can_offer_services_now(
    npc: &OblivionNpcAiState,
    clock: &Clock,
    shop_hours: Option<&OblivionShopHours>,
) -> bool {
    if npc.essential && npc.unconscious_timer > 0.0 {
        return false;
    }
    let package_ok = npc.current_package.is_some_and(OblivionPackageType::allows_services);
    package_ok && is_shop_open_at(shop_hours, clock.hour)
}

/// Ticks ambient chatter cooldowns and pairs nearby awake NPCs in the same cell.
pub fn select_npc_chatter_pairs(
    npcs: &mut BTreeMap<FormId, OblivionNpcAiState>,
    dt: f32,
) -> Vec<OblivionChatterIntent> {
    let step = if dt.is_finite() && dt > 0.0 { dt } else { 0.0 };
    for npc in npcs.values_mut() {
        if npc.chatter_cooldown > 0.0 {
            npc.chatter_cooldown = (npc.chatter_cooldown - step).max(0.0);
        }
    }

    let candidates: Vec<(FormId, u32, [f32; 3])> = npcs
        .values()
        .filter(|n| {
            n.chatter_cooldown <= 0.0
                && n.energy > 0
                && !(n.essential && n.unconscious_timer > 0.0)
                && !matches!(n.current_package, Some(OblivionPackageType::Sleep))
        })
        .map(|n| (n.form_id, n.cell_id, n.pos))
        .collect();

    let max_dist_sq = CHATTER_MAX_DISTANCE * CHATTER_MAX_DISTANCE;
    let mut paired = BTreeSet::new();
    let mut intents = Vec::new();

    for i in 0..candidates.len() {
        let (a_id, a_cell, a_pos) = candidates[i];
        if paired.contains(&a_id) {
            continue;
        }
        for &(b_id, b_cell, b_pos) in candidates.iter().skip(i + 1) {
            if paired.contains(&b_id) || a_cell != b_cell {
                continue;
            }
            let dx = a_pos[0] - b_pos[0];
            let dy = a_pos[1] - b_pos[1];
            let dz = a_pos[2] - b_pos[2];
            let d2 = dx * dx + dy * dy + dz * dz;
            if d2.is_finite() && d2 <= max_dist_sq {
                paired.insert(a_id);
                paired.insert(b_id);
                intents.push(OblivionChatterIntent { speaker: a_id, listener: b_id });
                if let Some(a) = npcs.get_mut(&a_id) {
                    a.chatter_cooldown = DEFAULT_CHATTER_COOLDOWN_SECS;
                }
                if let Some(b) = npcs.get_mut(&b_id) {
                    b.chatter_cooldown = DEFAULT_CHATTER_COOLDOWN_SECS;
                }
                break;
            }
        }
    }
    intents
}

/// Detects when an escorted target has changed cells across a load door.
pub fn update_escort_cross_door(
    npc: &mut OblivionNpcAiState,
    target_cell: u32,
) -> Option<(u32, u32)> {
    npc.escort_target?;
    let prev = npc.last_escort_cell.replace(target_cell);
    match prev {
        Some(old_cell) if old_cell != target_cell => {
            npc.needs_door_follow = true;
            Some((old_cell, target_cell))
        }
        _ => None,
    }
}

/// Pure simulation tick driving all Oblivion AI subsystems on [`OblivionAiSystemState`].
pub fn step_oblivion_ai_state(state: &mut OblivionAiSystemState, dt: f32) {
    state.pending_dispositions.clear();
    state.pending_escort_transitions.clear();

    let actor_lookup: BTreeMap<FormId, (u32, [f32; 3])> = state
        .npcs
        .iter()
        .map(|(&id, npc)| (id, (npc.cell_id, npc.pos)))
        .collect();

    for (&id, npc) in state.npcs.iter_mut() {
        let _ = tick_essential_recovery(npc, dt);
        let _ = update_npc_radiant_schedule(npc, &state.clock);

        if npc.unconscious_timer <= 0.0 {
            if npc.waypoint_idx >= npc.path_waypoints.len() && !npc.path_waypoints.is_empty() {
                npc.path_waypoints.clear();
                npc.waypoint_idx = 0;
            }
            if npc.path_waypoints.len() > npc.waypoint_idx {
                let done = step_along_waypoints(
                    &mut npc.pos,
                    &npc.path_waypoints,
                    &mut npc.waypoint_idx,
                    npc.move_speed,
                    dt,
                    WAYPOINT_ARRIVAL_RADIUS,
                );
                if done {
                    npc.path_waypoints.clear();
                    npc.waypoint_idx = 0;
                }
            }
        }

        let escort_info = npc
            .escort_target
            .and_then(|target_id| actor_lookup.get(&target_id).copied());
        if let Some((target_cell, target_pos)) = escort_info {
            if let Some((from_cell, to_cell)) = update_escort_cross_door(npc, target_cell) {
                state.pending_escort_transitions.push((id, from_cell, to_cell));
                let route = state
                    .pathgrids
                    .get(&to_cell)
                    .and_then(|grid| plan_pgrd_route(grid, npc.pos, target_pos));
                if let Some(waypoints) = route {
                    npc.path_waypoints = waypoints;
                    npc.waypoint_idx = 0;
                }
            }
        }

        let disp = evaluate_npc_combat_disposition(
            npc,
            &state.player_factions,
            &state.faction_reactions,
            state.player_bounty,
        );
        state.pending_dispositions.insert(id, disp);
    }

    state.pending_chatter = select_npc_chatter_pairs(&mut state.npcs, dt);
}

fn tick_oblivion_ai(time: Res<Time>, mut state: ResMut<OblivionAiSystemState>) {
    if !nvf_assets::data::oblivion_game() {
        return;
    }
    let dt = time.delta_secs();
    step_oblivion_ai_state(&mut state, dt);
}

#[cfg(test)]
mod tests {
    use super::*;
    use fnv_game::package::{Day, Schedule};
    use fnv_world::pathgrid::PathGridPoint;

    fn sample_pathgrid() -> PathGrid {
        PathGrid {
            form_id: 0x1001,
            cell: 0x2001,
            points: vec![
                PathGridPoint { pos: [0.0, 0.0, 0.0], connection_count: 2, auto_generated: false, enabled: true },
                PathGridPoint { pos: [100.0, 0.0, 0.0], connection_count: 2, auto_generated: false, enabled: true },
                PathGridPoint { pos: [100.0, 200.0, 0.0], connection_count: 2, auto_generated: false, enabled: true },
                PathGridPoint { pos: [200.0, 0.0, 0.0], connection_count: 2, auto_generated: false, enabled: true },
            ],
            adjacency: vec![vec![1, 2], vec![0, 3], vec![0, 3], vec![1, 2]],
            inter_cell: Vec::new(),
            ref_links: vec![fnv_world::pathgrid::PathGridRefLink {
                reference: 0x5555,
                points: vec![1],
            }],
        }
    }

    #[test]
    fn pgrd_route_step_and_linked_toggle() {
        let mut grid = sample_pathgrid();
        let route = plan_pgrd_route(&grid, [0.0, 0.0, 0.0], [200.0, 0.0, 0.0]);
        assert_eq!(route, Some(vec![[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [200.0, 0.0, 0.0]]));

        let waypoints = route.unwrap_or_default();
        let mut pos = [0.0, 0.0, 0.0];
        let mut idx = 0usize;
        assert!(!step_along_waypoints(&mut pos, &waypoints, &mut idx, 100.0, 0.5, 10.0));
        assert!(pos[0] > 40.0 && pos[0] < 60.0);
        assert!(step_along_waypoints(&mut pos, &waypoints, &mut idx, 200.0, 2.0, 10.0));
        assert_eq!(idx, waypoints.len());

        assert_eq!(toggle_linked_pathpoints(&mut grid, 0x5555, false), 1);
        let rerouted = plan_pgrd_route(&grid, [0.0, 0.0, 0.0], [200.0, 0.0, 0.0]);
        assert_eq!(
            rerouted,
            Some(vec![[0.0, 0.0, 0.0], [100.0, 200.0, 0.0], [200.0, 0.0, 0.0]])
        );
    }

    #[test]
    fn faction_and_aidt_hostility_without_keywords() {
        let f_npc = FormId(0x0100);
        let f_player = FormId(0x0200);
        let mut reactions = BTreeMap::new();
        reactions.insert((f_npc, f_player), -50);

        let mut npc = OblivionNpcAiState {
            form_id: FormId(0x0010),
            aggression: 35,
            confidence: 40,
            factions: vec![(f_npc, 0)],
            hp_ratio: 1.0,
            ..Default::default()
        };

        // Hostile purely through FACT reaction modifier + AIDT aggression (35 - (-50) = 85).
        assert_eq!(
            evaluate_npc_combat_disposition(&npc, &[(f_player, 0)], &reactions, 0),
            OblivionCombatDisposition::Hostile
        );

        // Low HP relative to confidence triggers flee.
        npc.hp_ratio = 0.2;
        assert_eq!(
            evaluate_npc_combat_disposition(&npc, &[(f_player, 0)], &reactions, 0),
            OblivionCombatDisposition::Flee
        );

        // Guard bounty threshold triggers hostility only at >= 500.
        let guard = OblivionNpcAiState {
            form_id: FormId(0x0011),
            is_guard: true,
            aggression: 5,
            confidence: 100,
            ..Default::default()
        };
        assert_eq!(
            evaluate_npc_combat_disposition(&guard, &[], &reactions, 499),
            OblivionCombatDisposition::Neutral
        );
        assert_eq!(
            evaluate_npc_combat_disposition(&guard, &[], &reactions, 500),
            OblivionCombatDisposition::Hostile
        );
    }

    #[test]
    fn shop_hours_and_radiant_schedule() {
        let hours = OblivionShopHours::default();
        assert!(!is_shop_open_at(Some(&hours), 7.99));
        assert!(is_shop_open_at(Some(&hours), 8.0));
        assert!(is_shop_open_at(Some(&hours), 14.5));
        assert!(is_shop_open_at(Some(&hours), 20.0));
        assert!(!is_shop_open_at(Some(&hours), 20.01));

        let overnight = OblivionShopHours { open_hour: 22.0, close_hour: 4.0 };
        assert!(overnight.is_open(23.5));
        assert!(overnight.is_open(2.0));
        assert!(!overnight.is_open(12.0));

        let mut npc = OblivionNpcAiState {
            packages: vec![
                RadiantPackageEntry {
                    form_id: FormId(1),
                    package_type: OblivionPackageType::Wander,
                    schedule: Schedule { month: -1, day_of_week: -1, date: 0, hour: 8, duration: 12 },
                    priority: 10,
                    must_complete: false,
                    once_per_day: false,
                    offers_services: true,
                    conditions_pass: true,
                },
                RadiantPackageEntry {
                    form_id: FormId(2),
                    package_type: OblivionPackageType::Sleep,
                    schedule: Schedule { month: -1, day_of_week: -1, date: 0, hour: 20, duration: 12 },
                    priority: 10,
                    must_complete: false,
                    once_per_day: false,
                    offers_services: false,
                    conditions_pass: true,
                },
            ],
            ..Default::default()
        };

        let noon = Clock { hour: 12.0, today: Day::default(), yesterday: Day::default() };
        assert_eq!(update_npc_radiant_schedule(&mut npc, &noon), Some(OblivionPackageType::Wander));
        assert!(can_offer_services_now(&npc, &noon, Some(&hours)));

        let midnight = Clock { hour: 23.0, today: Day::default(), yesterday: Day::default() };
        assert_eq!(update_npc_radiant_schedule(&mut npc, &midnight), Some(OblivionPackageType::Sleep));
        assert!(!can_offer_services_now(&npc, &midnight, Some(&hours)));
    }

    #[test]
    fn essential_recovery_and_chatter_cooldown() {
        let mut npc = OblivionNpcAiState {
            form_id: FormId(0x10),
            essential: true,
            hp_ratio: 0.0,
            ..Default::default()
        };
        assert!(knock_out_essential(&mut npc));
        assert_eq!(
            evaluate_npc_combat_disposition(&npc, &[], &BTreeMap::new(), 0),
            OblivionCombatDisposition::Unconscious
        );
        assert!(!tick_essential_recovery(&mut npc, 4.0));
        assert!(tick_essential_recovery(&mut npc, 6.5));
        assert!(npc.hp_ratio >= 0.5);

        let mut map = BTreeMap::new();
        map.insert(
            FormId(1),
            OblivionNpcAiState { form_id: FormId(1), cell_id: 10, pos: [0.0, 0.0, 0.0], ..Default::default() },
        );
        map.insert(
            FormId(2),
            OblivionNpcAiState { form_id: FormId(2), cell_id: 10, pos: [120.0, 0.0, 0.0], ..Default::default() },
        );
        let first = select_npc_chatter_pairs(&mut map, 0.016);
        assert_eq!(first.len(), 1);
        assert!(select_npc_chatter_pairs(&mut map, 1.0).is_empty());
        let after_cd = select_npc_chatter_pairs(&mut map, DEFAULT_CHATTER_COOLDOWN_SECS);
        assert_eq!(after_cd.len(), 1);
    }

    #[test]
    fn escort_cross_door_and_fnv_gate() {
        let mut npc = OblivionNpcAiState {
            form_id: FormId(7),
            escort_target: Some(FormId(9)),
            last_escort_cell: Some(100),
            ..Default::default()
        };
        assert_eq!(update_escort_cross_door(&mut npc, 100), None);
        assert_eq!(update_escort_cross_door(&mut npc, 200), Some((100, 200)));
        assert!(npc.needs_door_follow);

        // FNV default must leave oblivion_game() false so Bevy Update system stays idle.
        assert!(!nvf_assets::data::oblivion_game());
    }
}
