//! Native Oblivion Radiant AI Bevy host adapter (`nvforever` world/actor bridge).
//!
//! Pure AI state, PGRD routing, schedule evaluation, and unit tests live in `nvf_oblivion::ai`.

use crate::attack_anims::{Move as AttackMove, PlayAttack};
use crate::limbs::ActorRig;
use crate::locomotion::Locomotion;
use crate::sky::SkyState;
use crate::world::WorldData;
use bevy::prelude::*;
use fnv_game::oblivion_living_world::decode_faction_with_plugin_index;
use fnv_game::oblivion_systems::OblivionPackageType;
use fnv_sim::FormId;
use fnv_world::pathgrid::PathGrid;
use nvf_play::activate::HudMessage;
use nvf_play::combat::{ActorHit, ActorStrike};
use nvf_play::phys::PhysState;
use nvf_play::player::{Controls as PlayerControls, Player};
use nvf_play::script::ScriptState;
use nvf_play::sim::SimState;
use nvf_play::{space, Location};
use std::collections::BTreeMap;

pub use nvf_oblivion::ai::*;

/// Bevy plugin installing the Oblivion-gated AI update system.
pub struct OblivionAiPlugin;

impl Plugin for OblivionAiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OblivionAiSystemState>().add_systems(
            Update,
            tick_oblivion_ai
                .after(crate::residents::drive)
                .before(crate::locomotion::drive),
        );
    }
}

fn resolve_player_cell_id(
    location: Option<&Location>,
    player: Option<&Player>,
    world: Option<&WorldData>,
) -> u32 {
    let Some(loc) = location else {
        return 0;
    };
    if let Some(interior) = loc.interior {
        return interior;
    }
    let Some(p) = player else {
        return loc.world;
    };
    let grid = fnv_world::cell_of(p.feet[0], p.feet[1]);
    world
        .and_then(|w| w.index.worldspaces.get(&loc.world))
        .and_then(|ws| ws.grid.get(&grid).copied())
        .unwrap_or(loc.world)
}

fn resolve_package_target(
    rt: &nvf_play::script::Runtime,
    sim: Option<&SimState>,
    def: &fnv_game::package::PackageDef,
) -> (Option<FormId>, Option<u32>, Option<[f32; 3]>) {
    let target_ref = def.target.as_ref().and_then(|t| match t.kind {
        fnv_game::package::TargetKind::Reference(Some(r)) => Some(r),
        _ => None,
    });
    let (loc_ref, loc_cell) = match def.location.as_ref().map(|l| l.kind) {
        Some(fnv_game::package::LocationKind::NearReference(Some(r))) => (Some(r), None),
        Some(fnv_game::package::LocationKind::InCell(Some(c))) => (None, Some(c.0)),
        _ => (None, None),
    };
    let chosen_ref = target_ref.or(loc_ref);
    let looked_up = chosen_ref.and_then(|r| {
        sim.and_then(|s| s.world.peek(r).map(|st| (st.cell.map(|c| c.0), st.pos)))
            .or_else(|| rt.game.world.peek(r).map(|st| (st.cell.map(|c| c.0), st.pos)))
    });
    let (resolved_cell, resolved_pos) = match looked_up {
        Some((cell, pos)) => (cell.or(loc_cell), cell.map(|_| pos)),
        // Preserve `loc_cell` when an endpoint is unloaded without fabricating [0, 0, 0].
        None => (loc_cell, None),
    };
    (chosen_ref, resolved_cell, resolved_pos)
}

/// Finds a sensible entrance coordinate for a guard summoned to an interior crime scene:
/// prefers an exterior-exit load door (`XTEL`) inside `interior_cell`, falling back to a
/// nearby enabled PGRD node ~280 units away from the player.
fn find_interior_guard_spawn_pos(
    world_data: Option<&WorldData>,
    state: &OblivionAiSystemState,
    interior_cell: u32,
) -> [f32; 3] {
    if let Some(wd) = world_data {
        if let Some(cell) = wd.index.cells.get(&interior_cell) {
            for &ref_id in &cell.refs {
                if let Some(p) = wd.index.placement(wd.lo, wd.schema, ref_id) {
                    if p.teleport {
                        return p.position;
                    }
                }
            }
        }
    }
    if let Some(grid) = state.pathgrids.get(&interior_cell) {
        if let Some(pt) = grid
            .points
            .iter()
            .filter(|p| p.enabled)
            .max_by(|a, b| {
                let da = (a.pos[0] - state.player_pos[0]).hypot(a.pos[1] - state.player_pos[1]);
                let db = (b.pos[0] - state.player_pos[0]).hypot(b.pos[1] - state.player_pos[1]);
                let sa = (da - 320.0).abs();
                let sb = (db - 320.0).abs();
                sb.total_cmp(&sa)
            })
        {
            return pt.pos;
        }
    }
    [state.player_pos[0] + 220.0, state.player_pos[1], state.player_pos[2]]
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn tick_oblivion_ai(
    time: Res<Time>,
    play_gate: (Option<Res<State<nvf_play::PlayState>>>, Option<Res<nvf_play::pause::Paused>>),
    mut state: ResMut<OblivionAiSystemState>,
    world_ctx: (
        Option<Res<WorldData>>,
        Option<Res<SkyState>>,
        Option<Res<Player>>,
        Option<Res<PlayerControls>>,
        Option<Res<Location>>,
    ),
    mut phys: Option<ResMut<PhysState>>,
    mut script: Option<ResMut<ScriptState>>,
    mut sim: Option<ResMut<SimState>>,
    mut hud: Option<ResMut<HudMessage>>,
    io: (
        MessageReader<ActorHit>,
        MessageWriter<PlayAttack>,
        MessageWriter<ActorStrike>,
        Option<MessageWriter<nvf_oblivion::oblivion_menu::live_submenus::OpenOblivionSubmenu>>,
    ),
    mut actors: Query<(&ActorRig, &GlobalTransform, &ChildOf, &mut Transform, &mut Locomotion)>,
    globals: Query<&GlobalTransform>,
    mut last_dispositions: Local<BTreeMap<FormId, OblivionCombatDisposition>>,
) {
    let (play_state, paused) = play_gate;
    let (world_data, sky, player, player_controls, location) = world_ctx;
    let (mut actor_hits, mut play_attacks, mut actor_strikes, mut open_submenu) = io;
    if !nvf_assets::data::oblivion_game() {
        return;
    }
    if play_state.as_deref().is_some_and(|s| *s.get() != nvf_play::PlayState::Playing)
        || paused.as_deref().is_some_and(|p| p.0)
    {
        return;
    }
    let dt = time.delta_secs();

    // 1. Lazily load all TES4 PGRD pathgrids and FACT reactions once from WorldData.
    if !state.world_initialized {
        if let Some(wd) = world_data.as_deref() {
            state.pathgrids = PathGrid::from_load_order(wd.lo);
            for (pi, recs) in wd.lo.records.iter().enumerate() {
                for &rec in recs {
                    if &rec.header.sig == b"FACT" {
                        if let Some(fac) = decode_faction_with_plugin_index(rec, Some(wd.lo), Some(pi)) {
                            for rel in fac.reactions {
                                state
                                    .faction_reactions
                                    .insert((fac.form_id, rel.target_faction), rel.modifier);
                            }
                        }
                    }
                }
            }
            state.world_initialized = true;
            info!(
                "oblivion_ai: initialized {} PGRD pathgrids and {} FACT reactions",
                state.pathgrids.len(),
                state.faction_reactions.len()
            );
        }
    }

    // 2. Sync live clock (hour + authoritative calendar day for daily package rollover `P2-A2`),
    //    player pose/cell, bounty, and scripted linked-pathpoint toggles.
    if let Some(cal) = sim.as_deref().and_then(|s| s.world.calendar().ok()) {
        if cal.hour.is_finite() {
            state.clock.hour = f64::from(cal.hour);
        }
        state.clock.today.month = (cal.month as u8).min(11);
        state.clock.today.day = (cal.day as u8).max(1);
        if cal.days_passed.is_finite() {
            let day_index = cal.days_passed.floor() as i64;
            state.clock.today.day_of_week = day_index.rem_euclid(7) as u8;
            state.clock.yesterday.day_of_week = (day_index - 1).rem_euclid(7) as u8;
            state.clock.yesterday.month = state.clock.today.month;
            state.clock.yesterday.day = state.clock.today.day.saturating_sub(1).max(1);
            if state.sync_calendar_day(day_index) {
                if let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) {
                    rt.game.oblivion_scripts.completed_daily_packages.clear();
                }
            }
        }
    } else if let Some(s) = sky.as_deref() {
        if s.hour.is_finite() {
            state.clock.hour = f64::from(s.hour);
        }
    }
    if let Some(p) = player.as_deref() {
        state.player_pos = p.feet;
    }
    state.player_sneaking = player_controls.as_deref().is_some_and(|c| c.sneaking);
    state.player_cell_id =
        resolve_player_cell_id(location.as_deref(), player.as_deref(), world_data.as_deref());

    // Provoke NPCs/creatures struck by the player and alert nearby same-faction allies.
    for hit in actor_hits.read() {
        if hit.by == Some(FormId::PLAYER_REF) {
            let victim_id = FormId(hit.form_id);
            let mut ally_factions: Vec<FormId> = Vec::new();
            let mut victim_cell = state.player_cell_id;
            let mut victim_pos = state.player_pos;
            if let Some(victim) = state.npcs.get_mut(&victim_id) {
                victim.provoked = true;
                victim.combat_target_player = true;
                victim_cell = victim.cell_id;
                victim_pos = victim.pos;
                ally_factions = victim.factions.iter().map(|&(f, _)| f).collect();
            }
            if !ally_factions.is_empty() {
                for npc in state.npcs.values_mut() {
                    if npc.form_id == victim_id || npc.cell_id != victim_cell || npc.is_dead {
                        continue;
                    }
                    let d = (npc.pos[0] - victim_pos[0]).hypot(npc.pos[1] - victim_pos[1]);
                    if d <= 900.0 && npc.factions.iter().any(|(f, _)| ally_factions.contains(f)) {
                        npc.provoked = true;
                    }
                }
            }
        }
    }

    if let Some(rt) = script.as_deref().and_then(|s| s.rt.as_ref()) {
        state.player_bounty = rt.game.oblivion_scripts.crime_gold;
        let pending_toggles: Vec<(FormId, bool)> = rt
            .game
            .oblivion_scripts
            .linked_pathpoints_enabled
            .iter()
            .filter(|&(&ref_id, &en)| state.applied_linked_pathpoints.get(&ref_id).copied() != Some(en))
            .map(|(&ref_id, &en)| (ref_id, en))
            .collect();
        for (ref_id, en) in pending_toggles {
            for grid in state.pathgrids.values_mut() {
                let _ = toggle_linked_pathpoints(grid, ref_id.0, en);
            }
            state.applied_linked_pathpoints.insert(ref_id, en);
        }
    }

    // Interior Crime Alarm -> Guard Response: when bounty rises inside an interior shop/house
    // with no awake guard already present, summon a town guard through the entrance door!
    if state.player_bounty > state.last_synced_bounty {
        if let Some(interior_cell) = location.as_deref().and_then(|l| l.interior) {
            let guard_present = state.npcs.values().any(|n| {
                n.is_guard && n.cell_id == interior_cell && !n.is_dead && n.unconscious_timer <= 0.0
            });
            if !guard_present {
                let candidate_guard = state
                    .npcs
                    .values()
                    .find(|n| n.is_guard && !n.is_dead && n.unconscious_timer <= 0.0)
                    .map(|n| n.form_id)
                    .or_else(|| {
                        let rt = script.as_deref().and_then(|s| s.rt.as_ref())?;
                        sim.as_deref().and_then(|s| {
                            s.refs.iter().find_map(|(&ref_id, p)| {
                                (ref_id != FormId::PLAYER_REF
                                    && !rt.game.is_dead(ref_id)
                                    && (fnv_game::oblivion_systems::is_guard_actor(&rt.game, ref_id)
                                        || fnv_game::oblivion_systems::is_guard_actor(&rt.game, p.base)))
                                    .then_some(ref_id)
                            })
                        })
                    });
                if let Some(guard_id) = candidate_guard {
                    let spawn_pos = find_interior_guard_spawn_pos(world_data.as_deref(), &state, interior_cell);
                    if let Some(sim_mut) = sim.as_deref_mut() {
                        if let Ok(gw) = sim_mut.world.get(guard_id) {
                            gw.cell = Some(FormId(interior_cell));
                            gw.pos = spawn_pos;
                        }
                    }
                    if let Some(rt_mut) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) {
                        if let Ok(gw) = rt_mut.game.world.get(guard_id) {
                            gw.cell = Some(FormId(interior_cell));
                            gw.pos = spawn_pos;
                        }
                    }
                    let player_pos = state.player_pos;
                    let planned = state
                        .pathgrids
                        .get(&interior_cell)
                        .and_then(|grid| plan_pgrd_route(grid, spawn_pos, player_pos));
                    let entry = state.npcs.entry(guard_id).or_insert_with(|| OblivionNpcAiState {
                        form_id: guard_id,
                        is_guard: true,
                        ..Default::default()
                    });
                    entry.is_guard = true;
                    entry.cell_id = interior_cell;
                    entry.pos = spawn_pos;
                    entry.guard_arrest_cooldown = 0.0;
                    entry.path_waypoints = planned.unwrap_or_else(|| vec![player_pos]);
                    entry.waypoint_idx = 0;
                    if let Some(hud_mut) = hud.as_deref_mut() {
                        hud_mut.show("The guards have been alerted!".to_string());
                    }
                    info!(
                        "oblivion_ai: interior crime alarm in 0x{interior_cell:08X} -> summoned guard 0x{:08X} at {:?}",
                        guard_id.0, spawn_pos
                    );
                }
            }
        }
    }
    state.last_synced_bounty = state.player_bounty;

    // 3. Register live spawned Oblivion ActorRig entities using authoritative `Game`
    //    transforms, factions, AIDT, and active `PACK` records.
    let mut prev_positions: BTreeMap<FormId, [f32; 3]> = BTreeMap::new();
    for (rig, global, _, _, _) in actors.iter() {
        let fid = FormId(rig.reference);
        if fid == FormId::PLAYER_REF {
            continue;
        }
        let game_pos = space::to_game(global.translation());
        let sim_ref = sim.as_deref();
        let (cell_id, auth_pos) = sim_ref
            .and_then(|s| s.world.peek(fid).map(|st| (st.cell.map_or(state.player_cell_id, |c| c.0), st.pos)))
            .or_else(|| {
                sim_ref
                    .and_then(|s| s.refs.get(fid).and_then(|p| p.cell))
                    .map(|c| (c.0, game_pos))
            })
            .unwrap_or((state.player_cell_id, game_pos));
        let is_essential = script.as_deref().and_then(|s| s.rt.as_ref()).is_some_and(|rt| {
            let b = FormId(rig.base);
            let base_flag = rt
                .game
                .forms
                .essential
                .get(&b)
                .copied()
                .or_else(|| rt.game.data.actors.get(&b).map(|a| a.essential))
                .unwrap_or(false);
            base_flag || rt.game.extra.get(&fid).and_then(|e| e.essential).unwrap_or(false)
        });
        let is_guard = script.as_deref().and_then(|s| s.rt.as_ref()).is_some_and(|rt| {
            fnv_game::oblivion_systems::is_guard_actor(&rt.game, fid)
                || fnv_game::oblivion_systems::is_guard_actor(&rt.game, FormId(rig.base))
        });
        let entry = state.npcs.entry(fid).or_insert_with(|| OblivionNpcAiState {
            form_id: fid,
            cell_id,
            pos: auth_pos,
            essential: is_essential,
            is_guard,
            ..Default::default()
        });
        sync_external_pose(entry, cell_id, auth_pos);
        entry.essential = is_essential;
        entry.is_creature = rig.skeleton.to_ascii_lowercase().contains("creatures");
        // Sync authoritative guard classification, authored `SNAM` factions & `AIDT` defaults
        // (preserving dynamic & magic overrides), and active `PACK` directly from `Game` (`P1-A1`).
        if let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) {
            entry.is_dead = rt.game.is_dead(fid);
            if entry.is_dead {
                entry.hp_ratio = 0.0;
            } else {
                let (cur_hp, max_hp) = rt.game.health_now_and_full(fid);
                entry.hp_ratio = (cur_hp / max_hp.max(1.0)).clamp(0.0, 1.0) as f32;
            }
            let base_id = FormId(rig.base);
            let authored_def = rt.game.data.actors.get(&base_id);
            if let Some(def) = authored_def {
                if let Some(dmg) = def.attack_damage {
                    entry.attack_damage = dmg.max(2) as f32;
                }
            }
            let authored_factions: &[(FormId, i8)] = authored_def
                .map(|d| d.factions.as_slice())
                .unwrap_or(&[]);
            let authored_aidt = authored_def
                .map(|d| (d.aggression, d.confidence, d.energy, d.responsibility))
                .unwrap_or((None, None, None, None));
            let extra = rt.game.extra.get(&fid);
            // Preserve magic combat overrides (e.g. Frenzy/Calm/Demoralize/Rally) applied via
            // actor value modifiers on Aggression/Confidence.
            let has_magic_override =
                extra.is_some_and(|e| !e.av_permanent.is_empty() || !e.actor_values.is_empty());
            sync_actor_authored_ai_profile(
                entry,
                is_guard,
                authored_factions,
                extra.map(|e| &e.factions),
                authored_aidt,
                has_magic_override,
            );
            if let Some(extra) = extra {
                let pkg_id = extra.current_package;
                if let Some(pid) = pkg_id {
                    if !extra.package_goal_met && entry.reported_goal_met_pkg == Some(pid) {
                        entry.reported_goal_met_pkg = None;
                    }
                    if let Some(def) = rt.game.package_def(&pid) {
                        let mapped = map_package_type(def.ty);
                        let (target_ref, target_cell, target_pos) =
                            resolve_package_target(rt, sim_ref, def);
                        apply_authoritative_game_sync(
                            entry,
                            Some(pid),
                            mapped,
                            target_ref,
                            target_cell,
                            target_pos,
                            None,
                        );
                    } else if entry.has_authored_packages {
                        // Package FormID is no longer resolvable in `Game`; clear stale escort/package state.
                        apply_authoritative_game_sync(entry, None, None, None, None, None, None);
                    }
                } else if entry.has_authored_packages {
                    apply_authoritative_game_sync(entry, None, None, None, None, None, None);
                }
            }
            if !entry.has_authored_packages && entry.packages.is_empty() {
                entry.packages = default_radiant_schedule(rig.reference);
            }
        } else if !entry.has_authored_packages && entry.packages.is_empty() {
            entry.packages = default_radiant_schedule(rig.reference);
        }
        prev_positions.insert(fid, entry.pos);
    }

    // 4. Advance AI schedules, PGRD A* movement, essential recovery, chatter, and PLAYER_REF escorts.
    {
        let controls = |id| {
            script.as_deref().and_then(|s| s.rt.as_ref()).map_or((false, false), |rt| {
                (
                    rt.game.ai_off(id) || rt.game.oblivion_world.dlc.staff.frozen_actors.contains(&id),
                    rt.game.oblivion_scripts.force_run_actors.contains(&id),
                )
            })
        };
        step_scripted_ai(&mut state, dt, controls);
    }

    // 4b. Consume pending cross-door escort transitions, combat dispositions,
    //     package completions, and chatter BEFORE pushing transforms to the renderer.
    let consumed = consume_pending_ai_outputs(&mut state);
    if !consumed.escort_transitions.is_empty() {
        let player_pos = state.player_pos;
        for (npc_id, from_cell, to_cell) in consumed.escort_transitions {
            // Resolve the actual escort target's position instead of unconditionally
            // teleporting non-player escorts to `player_pos`.
            let target_ref = state.npcs.get(&npc_id).and_then(|n| n.escort_target);
            let resolved_target_pos = match target_ref {
                Some(FormId::PLAYER_REF) => Some(player_pos),
                Some(other) => state
                    .npcs
                    .get(&other)
                    .map(|n| n.pos)
                    .or_else(|| sim.as_deref().and_then(|s| s.world.peek(other).map(|st| st.pos))),
                None => None,
            };
            // Never change cell without a matching loaded target position; otherwise the NPC
            // would be stranded at old-cell coordinates inside `to_cell`.
            let Some(pos) = resolved_target_pos else {
                if let Some(npc) = state.npcs.get_mut(&npc_id) {
                    npc.cell_id = from_cell;
                    npc.last_escort_cell = Some(from_cell);
                    npc.needs_door_follow = true;
                }
                debug!(
                    "oblivion_ai: deferring escort 0x{:08X} transition 0x{from_cell:08X} -> 0x{to_cell:08X} (target {:?} unloaded)",
                    npc_id.0, target_ref
                );
                continue;
            };
            if let Some(sim_mut) = sim.as_deref_mut() {
                if let Ok(npc_world) = sim_mut.world.get(npc_id) {
                    npc_world.cell = Some(FormId(to_cell));
                    npc_world.pos = pos;
                }
            }
            if let Some(npc) = state.npcs.get_mut(&npc_id) {
                npc.cell_id = to_cell;
                npc.pos = pos;
            }
            info!(
                "oblivion_ai: escort 0x{:08X} transitioned cross-door 0x{from_cell:08X} -> 0x{to_cell:08X} (target={:?})",
                npc_id.0, target_ref
            );
        }
    }
    for (npc_id, disp) in consumed.dispositions {
        if last_dispositions.insert(npc_id, disp) != Some(disp) {
            info!(
                "oblivion_ai: disposition 0x{:08X} -> {disp:?}",
                npc_id.0
            );
        }
    }
    // Fire UseItemAt / Find target activations (e.g. RenoteRef activating CGPrisonWallSwitchRef
    // so CGPrisonSecretWallSwitchSCRIPT opens CGPrisonSecretWallRef) BEFORE package_goal_met.
    for (actor_id, target_ref) in consumed.package_activations {
        if let Some(rt_mut) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) {
            let res = rt_mut.game.activate(actor_id, target_ref, fnv_game::game::ActMode::Hand);
            info!(
                "oblivion_ai: package activation actor=0x{:08X} target=0x{:08X} -> {:?}",
                actor_id.0, target_ref.0, res.is_ok()
            );
        }
    }
    for (npc_id, pkg_id) in consumed.completed_packages {
        info!(
            "oblivion_ai: package 0x{:08X} completed for npc=0x{:08X}",
            pkg_id.0, npc_id.0
        );
        if let Some(rt_mut) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) {
            rt_mut.game.package_goal_met(npc_id);
        }
    }
    // Emit real Oblivion attack swing animations + combat strikes for hostile enemies in range.
    for atk in consumed.melee_attacks {
        let weapon = if atk.is_creature {
            None
        } else {
            sim.as_deref().and_then(|s| {
                s.world.equipment(atk.attacker).and_then(|eq| {
                    eq.iter()
                        .copied()
                        .find(|&item| s.forms.item(item).is_some_and(|i| i.kind == fnv_sim::forms::ItemKind::Weapon))
                })
            })
        };
        let attacker_pos = state.npcs.get(&atk.attacker).map_or(state.player_pos, |n| n.pos);
        let dx = state.player_pos[0] - attacker_pos[0];
        let dy = state.player_pos[1] - attacker_pos[1];
        let len = dx.hypot(dy).max(1.0);
        play_attacks.write(PlayAttack {
            actor: atk.attacker.0,
            weapon,
            melee: true,
            sights: false,
            kind: AttackMove::Attack,
            power: None,
            swing: None,
        });
        actor_strikes.write(ActorStrike {
            attacker: atk.attacker,
            target: FormId::PLAYER_REF,
            weapon,
            creature_damage: Some(atk.damage),
            point: [state.player_pos[0], state.player_pos[1], state.player_pos[2] + 64.0],
            dir: [dx / len, dy / len, 0.0],
            anim: None,
        });
    }
    for intent in consumed.chatter {
        info!(
            "oblivion_ai: chatter consumed speaker=0x{:08X} listener=0x{:08X}",
            intent.speaker.0, intent.listener.0
        );
    }
    if let Some(&guard_id) = consumed.guard_arrests.first() {
        let bounty = state.player_bounty;
        if bounty > 0 {
            let guard_name = sim
                .as_deref()
                .and_then(|s| s.name(guard_id).map(|n| n.into_owned()))
                .unwrap_or_else(|| "Imperial Guard".to_string());
            info!(
                "oblivion_ai: guard 0x{:08X} ({guard_name}) initiating arrest for bounty {bounty}g",
                guard_id.0
            );
            if let Some(writer) = open_submenu.as_mut() {
                writer.write(
                    nvf_oblivion::oblivion_menu::live_submenus::OpenOblivionSubmenu::GuardArrest {
                        guard: guard_id,
                        guard_name,
                        bounty,
                    },
                );
            }
        }
    }

    // 5. Push stepped PGRD A* / combat movement back into live Bevy Transform, Locomotion,
    //    AND commit authoritative position/heading back to SimState.
    let player_pos = state.player_pos;
    for (rig, _, parent, mut transform, mut locomotion) in actors.iter_mut() {
        let fid = FormId(rig.reference);
        if fid == FormId::PLAYER_REF {
            continue;
        }
        let ai_paused = script.as_deref().and_then(|s| s.rt.as_ref()).is_some_and(|rt| {
            rt.game.ai_off(fid) || rt.game.oblivion_world.dlc.staff.frozen_actors.contains(&fid)
        });
        if ai_paused {
            locomotion.velocity = [0.0; 2];
            locomotion.turn = 0.0;
            continue;
        }
        let Some(npc) = state.npcs.get_mut(&fid) else {
            continue;
        };
        if npc.is_dead {
            locomotion.velocity = [0.0; 2];
            locomotion.turn = 0.0;
            continue;
        }
        let Some(&prev_pos) = prev_positions.get(&fid) else {
            continue;
        };
        let mut dx = npc.pos[0] - prev_pos[0];
        let mut dy = npc.pos[1] - prev_pos[1];
        let mut horiz = (dx * dx + dy * dy).sqrt();
        // Obstacle steering during close combat pursuit: if a waist-high forward ray hits a
        // solid pillar/wall within 48 units, deflect smoothly around it instead of snagging.
        if npc.combat_target_player && horiz > 0.05 {
            if let Some(p) = phys.as_deref_mut() {
                let dir = [dx / horiz, dy / horiz, 0.0];
                let origin = [prev_pos[0], prev_pos[1], prev_pos[2] + 56.0];
                let filter = fnv_phys::Filter { no_actors: true, ..Default::default() };
                if p.ray(origin, dir, 48.0, filter.clone()).is_some() {
                    let sign = if fid.0 & 1 == 0 { 1.0_f32 } else { -1.0_f32 };
                    let (s, c) = (sign * 1.05_f32).sin_cos();
                    let sx = dir[0] * c - dir[1] * s;
                    let sy = dir[0] * s + dir[1] * c;
                    if p.ray(origin, [sx, sy, 0.0], 48.0, filter).is_none() {
                        npc.pos[0] = prev_pos[0] + sx * horiz;
                        npc.pos[1] = prev_pos[1] + sy * horiz;
                        dx = npc.pos[0] - prev_pos[0];
                        dy = npc.pos[1] - prev_pos[1];
                        horiz = dx.hypot(dy);
                    }
                }
            }
        }
        if horiz > 0.05 && dt.is_finite() && dt > 1e-4 && npc.unconscious_timer <= 0.0 {
            let Ok(cell) = globals.get(parent.parent()) else { continue };
            let heading = dx.atan2(dy);
            nvf_oblivion::world::set_cell_actor_pose(&mut transform, cell, npc.pos, heading);
            let speed = (horiz / dt).clamp(0.0, npc.move_speed.max(1.0) * 2.5);
            locomotion.velocity = [0.0, speed];
            locomotion.turn = 0.0;
            if let Some(sim_mut) = sim.as_deref_mut() {
                if let Ok(npc_world) = sim_mut.world.get(fid) {
                    npc_world.pos = npc.pos;
                    npc_world.rot[2] = heading;
                }
            }
        } else if npc.combat_target_player && npc.unconscious_timer <= 0.0 {
            // Keep hostile attackers facing the player while swinging in melee range.
            if let Ok(cell) = globals.get(parent.parent()) {
                let heading = (player_pos[0] - npc.pos[0]).atan2(player_pos[1] - npc.pos[1]);
                nvf_oblivion::world::set_cell_actor_pose(&mut transform, cell, npc.pos, heading);
            }
            locomotion.velocity = [0.0, 0.0];
            locomotion.turn = 0.0;
        } else if !npc.path_waypoints.is_empty() || matches!(npc.current_package, Some(OblivionPackageType::Sleep)) || npc.unconscious_timer > 0.0 {
            locomotion.velocity = [0.0, 0.0];
            locomotion.turn = 0.0;
        }
    }
}

