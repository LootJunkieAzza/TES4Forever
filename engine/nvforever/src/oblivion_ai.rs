//! Native Oblivion Radiant AI Bevy host adapter (`nvforever` world/actor bridge).
//!
//! Pure AI state, PGRD routing, schedule evaluation, and unit tests live in `nvf_oblivion::ai`.

use crate::limbs::ActorRig;
use crate::locomotion::Locomotion;
use crate::sky::SkyState;
use crate::world::WorldData;
use bevy::prelude::*;
use fnv_game::oblivion_living_world::decode_faction_with_plugin_index;
use fnv_game::oblivion_systems::OblivionPackageType;
use fnv_sim::FormId;
use fnv_world::pathgrid::PathGrid;
use nvf_play::player::Player;
use nvf_play::script::ScriptState;
use nvf_play::sim::SimState;
use nvf_play::{space, Location};
use std::collections::BTreeMap;

pub use nvf_oblivion::ai::*;

/// Bevy plugin installing the Oblivion-gated AI update system.
pub struct OblivionAiPlugin;

impl Plugin for OblivionAiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OblivionAiSystemState>()
            .add_systems(Update, tick_oblivion_ai);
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

#[allow(clippy::too_many_arguments)]
fn tick_oblivion_ai(
    time: Res<Time>,
    mut state: ResMut<OblivionAiSystemState>,
    world_data: Option<Res<WorldData>>,
    sky: Option<Res<SkyState>>,
    player: Option<Res<Player>>,
    location: Option<Res<Location>>,
    script: Option<Res<ScriptState>>,
    sim: Option<Res<SimState>>,
    mut actors: Query<(&ActorRig, &mut Transform, &mut Locomotion)>,
) {
    if !nvf_assets::data::oblivion_game() {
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

    // 2. Sync live clock, player pose/cell, bounty, and scripted linked-pathpoint toggles.
    if let Some(s) = sky.as_deref() {
        if s.hour.is_finite() {
            state.clock.hour = f64::from(s.hour);
        }
    }
    if let Some(p) = player.as_deref() {
        state.player_pos = p.feet;
    }
    state.player_cell_id =
        resolve_player_cell_id(location.as_deref(), player.as_deref(), world_data.as_deref());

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

    // 3. Register live spawned Oblivion ActorRig entities into OblivionAiSystemState.
    let mut prev_positions: BTreeMap<FormId, [f32; 3]> = BTreeMap::new();
    for (rig, transform, _) in actors.iter() {
        let fid = FormId(rig.reference);
        if fid == FormId::PLAYER_REF {
            continue;
        }
        let game_pos = space::to_game(transform.translation);
        let cell_id = sim
            .as_deref()
            .and_then(|s| s.world.peek(fid).and_then(|st| st.cell).or_else(|| s.refs.get(fid).and_then(|p| p.cell)))
            .map_or(state.player_cell_id, |c| c.0);
        let is_essential = script
            .as_deref()
            .and_then(|s| s.rt.as_ref())
            .is_some_and(|rt| {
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
        let entry = state.npcs.entry(fid).or_insert_with(|| OblivionNpcAiState {
            form_id: fid,
            cell_id,
            pos: game_pos,
            essential: is_essential,
            packages: default_radiant_schedule(rig.reference),
            ..Default::default()
        });
        entry.cell_id = cell_id;
        entry.essential = is_essential;
        prev_positions.insert(fid, entry.pos);
    }

    // 4. Advance AI schedules, PGRD A* movement, essential recovery, chatter, and PLAYER_REF escorts.
    step_oblivion_ai_state(&mut state, dt);

    // 5. Push stepped PGRD A* movement back into live Bevy Transform + Locomotion.
    for (rig, mut transform, mut locomotion) in actors.iter_mut() {
        let fid = FormId(rig.reference);
        if fid == FormId::PLAYER_REF {
            continue;
        }
        let Some(npc) = state.npcs.get(&fid) else {
            continue;
        };
        let Some(&prev_pos) = prev_positions.get(&fid) else {
            continue;
        };
        let dx = npc.pos[0] - prev_pos[0];
        let dy = npc.pos[1] - prev_pos[1];
        let horiz = (dx * dx + dy * dy).sqrt();
        if horiz > 0.05 && dt.is_finite() && dt > 1e-4 && npc.unconscious_timer <= 0.0 {
            transform.translation = space::to_bevy(npc.pos);
            let heading = dx.atan2(dy);
            transform.rotation = Quat::from_rotation_y(-heading);
            let speed = (horiz / dt).clamp(0.0, npc.move_speed.max(1.0) * 2.0);
            locomotion.velocity = [0.0, speed];
            locomotion.turn = 0.0;
        } else if !npc.path_waypoints.is_empty() || matches!(npc.current_package, Some(OblivionPackageType::Sleep)) || npc.unconscious_timer > 0.0 {
            locomotion.velocity = [0.0, 0.0];
            locomotion.turn = 0.0;
        }
    }
}

