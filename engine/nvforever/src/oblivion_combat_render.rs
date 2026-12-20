//! Native Oblivion 3D combat visual consumers (`nvforever` WorldRoot/ShieldHold host bridge).
//!
//! Pure types, arrow/spark math, standalone systems, and unit tests live in `nvf_oblivion::combat_render`.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use fnv_combat::oblivion::is_verified_arrow_nif;
use nvf_assets::model::ModelCtx;
use nvf_assets::GameData;
use nvf_play::oblivion_combat::{
    OblivionArrowImpact, OblivionArrowSpawnRequest, OblivionCombatState,
    OblivionShieldSparkRequest, MAX_ARROW_FLIGHT_SECS,
};
use nvf_play::sfx::SfxSet;
use nvf_play::PlaySet;

use crate::lights::{display_color, lumens};
use crate::sky::light_unit;
use crate::world::WorldRoot;

pub use nvf_oblivion::combat_render::*;

/// Plugin wiring Oblivion combat message consumers (arrow NIFs, stuck arrows,
/// shield spark lights, `.kf` animation queue, SFX forwarding, and shield block
/// pose sync). Strictly gated on [`nvf_assets::data::oblivion_game`].
pub struct OblivionCombatRenderPlugin;

impl Plugin for OblivionCombatRenderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveArrowEntities>()
            .init_resource::<PendingOblivionCombatAnims>()
            .add_systems(
                Update,
                (
                    handle_arrow_spawns,
                    handle_arrow_impacts,
                    step_flying_arrows,
                    age_stuck_arrows,
                    spawn_shield_sparks,
                    age_shield_sparks,
                )
                    .chain()
                    .after(PlaySet::Activation)
                    .run_if(nvf_assets::data::oblivion_game)
                    .run_if(resource_exists::<GameData>),
            )
            .add_systems(
                Update,
                (
                    queue_oblivion_anims,
                    forward_oblivion_combat_sfx,
                    sync_player_shield_block_pose,
                )
                    .after(PlaySet::Activation)
                    .before(SfxSet)
                    .run_if(nvf_assets::data::oblivion_game),
            );
    }
}

fn spawn_real_arrow_nif(
    commands: &mut Commands,
    models: &mut ModelCtx,
    world_root: Entity,
    nif_path: &str,
    pos: [f32; 3],
    vel: Vec3,
) -> Option<Entity> {
    if !is_verified_arrow_nif(nif_path) {
        warn!("oblivion combat render: rejected unverified arrow NIF path {nif_path}");
        return None;
    }
    let path = fnv_actor::resolve::mesh_path(nif_path);
    let Some(pm) = models.model(&path) else {
        warn!("oblivion combat render: failed to load arrow NIF {path}");
        return None;
    };
    let place = Transform::from_translation(Vec3::from_array(pos))
        .with_rotation(arrow_flight_rotation(vel));
    // Oblivion `AMMO.MODL` NIFs (`arrow.nif`) bundle both the flying `Arrow:0` shaft and the
    // hip `ArrowQuiver` container; spawn only the flying arrow shapes so arrows fly cleanly.
    let has_non_quiver = pm.shapes.iter().any(|s| {
        let is_q = |n: &str| n.to_ascii_lowercase().contains("quiver");
        !s.name.as_deref().is_some_and(is_q) && !s.ancestors.iter().any(|a| is_q(a))
    });
    if !has_non_quiver {
        return Some(crate::shot_fx::spawn_model(commands, world_root, &pm, place));
    }
    let holder = commands
        .spawn((place, Visibility::Inherited, ChildOf(world_root)))
        .id();
    for s in &pm.shapes {
        let is_q = |n: &str| n.to_ascii_lowercase().contains("quiver");
        if s.name.as_deref().is_some_and(is_q) || s.ancestors.iter().any(|a| is_q(a)) {
            continue;
        }
        let shape_e = commands
            .spawn((
                Mesh3d(s.mesh.clone()),
                MeshMaterial3d(s.material.clone()),
                Transform::from_matrix(Mat4::from(s.transform)),
                Visibility::Inherited,
                NotShadowCaster,
            ))
            .id();
        commands.entity(holder).add_child(shape_e);
    }
    Some(holder)
}

fn handle_arrow_spawns(
    mut commands: Commands,
    mut spawns: MessageReader<OblivionArrowSpawnRequest>,
    mut models: ModelCtx,
    mut active: ResMut<ActiveArrowEntities>,
    root: Query<Entity, With<WorldRoot>>,
) {
    let Ok(world_root) = root.single() else {
        spawns.clear();
        return;
    };
    for req in spawns.read() {
        let vel = Vec3::from_array(req.velocity);
        let Some(entity) =
            spawn_real_arrow_nif(&mut commands, &mut models, world_root, &req.nif_path, req.origin, vel)
        else {
            continue;
        };
        let norm_path = normalize_arrow_nif(&req.nif_path);
        active.in_flight.push(ActiveArrowEntity {
            entity,
            ammo_id: req.ammo_id,
            nif_path: norm_path,
            pos: req.origin,
            vel: req.velocity,
            age_secs: 0.0,
        });
        info!(
            "oblivion combat render: spawned arrow NIF {} (ammo={})",
            req.nif_path, req.ammo_id
        );
    }
}

fn handle_arrow_impacts(
    mut commands: Commands,
    mut impacts: MessageReader<OblivionArrowImpact>,
    mut models: ModelCtx,
    mut active: ResMut<ActiveArrowEntities>,
    mut actor_effects: Option<ResMut<nvf_play::oblivion_magic::OblivionMagicActorEffects>>,
    mut transforms: Query<&mut Transform>,
    root: Query<Entity, With<WorldRoot>>,
) {
    let world_root = root.single().ok();
    for req in impacts.read() {
        // P1-11: Commit Marksman Expert/Master paralysis result onto the live target.
        if req.paralyzed {
            if let (Some(target_raw), Some(ae)) = (req.target, actor_effects.as_deref_mut()) {
                let entry = ae.paralyzed.entry(fnv_sim::FormId(target_raw)).or_insert(0.0);
                *entry = entry.max(5.0);
                info!("oblivion combat render: arrow paralyzed actor 0x{target_raw:08X} (5.0s)");
            }
        }
        let norm_path = normalize_arrow_nif(&req.nif_path);
        let matched_idx = active
            .in_flight
            .iter()
            .enumerate()
            .filter(|(_, a)| a.ammo_id == req.ammo_id && a.nif_path == norm_path)
            .min_by(|(_, a), (_, b)| {
                distance_sq(a.pos, req.position)
                    .partial_cmp(&distance_sq(b.pos, req.position))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(i, _)| i);

        let entity = if let Some(idx) = matched_idx {
            let arrow = active.in_flight.remove(idx);
            if let Ok(mut tr) = transforms.get_mut(arrow.entity) {
                tr.translation = Vec3::from_array(req.position);
                tr.rotation = arrow_flight_rotation(Vec3::from_array(arrow.vel));
            }
            Some(arrow.entity)
        } else if let Some(wr) = world_root {
            spawn_real_arrow_nif(
                &mut commands,
                &mut models,
                wr,
                &req.nif_path,
                req.position,
                Vec3::new(0.0, 1.0, -0.35),
            )
        } else {
            None
        };

        if let Some(entity) = entity {
            active.stuck.push(StuckArrowEntity {
                entity,
                ammo_id: req.ammo_id,
                nif_path: norm_path,
                position: req.position,
                age_secs: 0.0,
            });
            for old in enforce_stuck_arrow_cap(&mut active.stuck, MAX_STUCK_ARROWS) {
                commands.entity(old).try_despawn();
            }
        }
        info!(
            "oblivion combat render: arrow impact nif={} target={:?} pos=({:.1}, {:.1}, {:.1}) recoverable={}",
            req.nif_path, req.target, req.position[0], req.position[1], req.position[2], req.recoverable
        );
    }
}

fn step_flying_arrows(
    mut commands: Commands,
    time: Res<Time>,
    mut active: ResMut<ActiveArrowEntities>,
    mut transforms: Query<&mut Transform>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 || !dt.is_finite() {
        return;
    }
    let max_age = MAX_ARROW_FLIGHT_SECS + 1.0;
    let mut keep = Vec::with_capacity(active.in_flight.len());
    for mut arrow in active.in_flight.drain(..) {
        let (next_pos, next_vel, rot) = step_arrow_state(arrow.pos, arrow.vel, dt);
        arrow.pos = next_pos;
        arrow.vel = next_vel;
        arrow.age_secs += dt;
        if arrow.age_secs >= max_age {
            commands.entity(arrow.entity).try_despawn();
            continue;
        }
        if let Ok(mut tr) = transforms.get_mut(arrow.entity) {
            tr.translation = Vec3::from_array(next_pos);
            tr.rotation = rot;
        }
        keep.push(arrow);
    }
    active.in_flight = keep;
}


fn spawn_shield_sparks(
    mut commands: Commands,
    mut sparks: MessageReader<OblivionShieldSparkRequest>,
    root: Query<Entity, With<WorldRoot>>,
) {
    let Ok(world_root) = root.single() else {
        sparks.clear();
        return;
    };
    let color = display_color([1.0, 0.88, 0.60]);
    let unit = light_unit();
    for req in sparks.read() {
        let (brightness, range, life_secs) = spark_spec(req.heavy, req.bash);
        let full_intensity = lumens(brightness, unit);
        commands.spawn((
            PointLight {
                color,
                intensity: full_intensity,
                range,
                shadow_maps_enabled: false,
                ..default()
            },
            ShieldSparkLight {
                full_intensity,
                age_secs: 0.0,
                life_secs,
            },
            Transform::from_translation(Vec3::from_array(req.at)),
            ChildOf(world_root),
        ));
        info!(
            "oblivion combat render: shield spark at=({:.1}, {:.1}, {:.1}) heavy={} bash={}",
            req.at[0], req.at[1], req.at[2], req.heavy, req.bash
        );
    }
}


fn sync_player_shield_block_pose(
    state: Option<Res<OblivionCombatState>>,
    mut holds: Query<&mut crate::weapons::ShieldHold, With<PlayerShield>>,
    mut transforms: Query<&mut Transform>,
) {
    let Some(state) = state else {
        return;
    };
    let raised = state.blocking && state.shield_is_active_for_combat();
    for mut hold in &mut holds {
        crate::weapons::set_oblivion_shield_blocking(&mut hold, raised, &mut transforms);
    }
}

