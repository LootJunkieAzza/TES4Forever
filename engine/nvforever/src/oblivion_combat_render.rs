//! Native Oblivion (TES4) combat 3D & audio consumers (Wave 10.4 + C5 Live Wiring).
//!
//! Consumes the five runtime messages emitted by `nvf_play::oblivion_combat`:
//! - [`OblivionArrowSpawnRequest`] — spawns a real `AMMO.MODL` NIF mesh under
//!   [`WorldRoot`] and advances it under [`ARROW_GRAVITY`], pitching the nose along
//!   the live velocity vector every frame.
//! - [`OblivionArrowImpact`] — halts the matching in-flight arrow (or spawns the
//!   real `AMMO.MODL` NIF stuck at the hit point), capped at [`MAX_STUCK_ARROWS`]
//!   and [`STUCK_ARROW_LIFETIME_SECS`].
//! - [`OblivionShieldSparkRequest`] — spawns a brief golden-white metallic
//!   [`PointLight`] spark flash decaying smoothly to zero (no synthetic geometry).
//! - [`OblivionAnimRequest`] — queues manifest-verified `.kf` clip requests into
//!   [`PendingOblivionCombatAnims`] for live consumption by `player_body.rs` (`C5` + `M6`).
//! - [`OblivionCombatSfxRequest`] — forwards manifest-verified `sound\fx\...` paths
//!   to [`PlaySoundPath`] when present in the VFS (safe no-op when unresolvable or
//!   under `NVF_PLAY_TEST_MUTE=1`).
//!
//! Every runtime system is strictly gated on [`nvf_assets::data::oblivion_game`] so
//! Fallout: New Vegas and TTW incur zero overhead and zero behavior change.

use std::collections::VecDeque;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use fnv_combat::oblivion::{is_verified_arrow_nif, step_arrow_ballistics, ARROW_GRAVITY};
use fnv_sim::FormId;
use nvf_assets::model::ModelCtx;
use nvf_assets::GameData;
use nvf_play::oblivion_combat::{
    OblivionAnimRequest, OblivionArrowImpact, OblivionArrowSpawnRequest, OblivionCombatSfxRequest,
    OblivionCombatState, OblivionShieldSparkRequest, MAX_ARROW_FLIGHT_SECS,
};
use nvf_play::sfx::{PlaySoundPath, SfxSet};
use nvf_play::PlaySet;

use crate::lights::{display_color, lumens};
use crate::sky::light_unit;
use crate::world::{game_to_bevy, WorldRoot};

/// Maximum number of stuck arrows kept alive in the world simultaneously.
pub const MAX_STUCK_ARROWS: usize = 32;

/// Maximum lifetime (seconds) of a stuck arrow before despawning.
pub const STUCK_ARROW_LIFETIME_SECS: f32 = 45.0;

/// Base duration (seconds) of a shield-block spark light flash.
pub const SPARK_FLASH_DURATION_SECS: f32 = 0.18;

/// Extended duration (seconds) for heavy shield bash spark flashes.
pub const SPARK_BASH_DURATION_SECS: f32 = 0.24;

/// Maximum queued `.kf` animation requests retained when no rig consumer drains them.
pub const MAX_PENDING_ANIMS: usize = 64;

/// Marker component for the player's equipped left-hand shield hold so
/// [`OblivionCombatState::blocking`] only raises/lowers the player's shield and
/// never touches NPC shields (`C5`).
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct PlayerShield;

/// In-flight real `AMMO.MODL` arrow entity tracked in game space under [`WorldRoot`].
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveArrowEntity {
    pub entity: Entity,
    pub ammo_id: FormId,
    pub nif_path: String,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub age_secs: f32,
}

/// Stuck real `AMMO.MODL` arrow entity resting in the world after impact.
#[derive(Debug, Clone, PartialEq)]
pub struct StuckArrowEntity {
    pub entity: Entity,
    pub ammo_id: FormId,
    pub nif_path: String,
    pub position: [f32; 3],
    pub age_secs: f32,
}

/// Live tracking resource for flying and stuck Oblivion arrow NIF entities.
#[derive(Resource, Debug, Default, Clone)]
pub struct ActiveArrowEntities {
    pub in_flight: Vec<ActiveArrowEntity>,
    pub stuck: Vec<StuckArrowEntity>,
}

/// Transient golden-white metallic spark [`PointLight`] spawned on shield block/bash.
#[derive(Component, Debug, Clone, Copy)]
pub struct ShieldSparkLight {
    pub full_intensity: f32,
    pub age_secs: f32,
    pub life_secs: f32,
}

/// Queue of pending Oblivion combat & spellcast `.kf` animation requests consumed
/// live by `player_body.rs` onto 1P/3P player rigs (`C5` + `M6`).
#[derive(Resource, Debug, Default, Clone)]
pub struct PendingOblivionCombatAnims {
    pub queue: VecDeque<OblivionAnimRequest>,
}

impl PendingOblivionCombatAnims {
    /// Pushes a clip request, evicting the oldest entry if the queue is at capacity.
    pub fn push(&mut self, req: OblivionAnimRequest) {
        while self.queue.len() >= MAX_PENDING_ANIMS {
            self.queue.pop_front();
        }
        self.queue.push_back(req);
    }

    /// Pops the oldest pending combat/spell `.kf` clip request.
    pub fn pop(&mut self) -> Option<OblivionAnimRequest> {
        self.queue.pop_front()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}

/// Live consumer helper for `player_body.rs` to drain the next queued combat/cast `.kf` clip.
pub fn take_pending_anim(anims: &mut PendingOblivionCombatAnims) -> Option<OblivionAnimRequest> {
    anims.pop()
}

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

/// Converts a game-space coordinate (`+Z` up) to Bevy world space (`+Y` up).
#[cfg_attr(not(test), allow(dead_code))]
pub fn game_to_bevy_pos(pos: [f32; 3]) -> Vec3 {
    game_to_bevy().transform_point(Vec3::from_array(pos))
}

/// Orients an arrow NIF's forward axis (`+Y` in Gamebryo weapon/projectile meshes)
/// along the supplied game-space velocity vector.
pub fn arrow_flight_rotation(vel: Vec3) -> Quat {
    let dir = vel.normalize_or(Vec3::Y);
    Quat::from_rotation_arc(Vec3::Y, dir)
}

/// Advances one arrow state by `dt` seconds under Oblivion gravity and returns its
/// updated `(position, velocity, rotation)`.
pub fn step_arrow_state(pos: [f32; 3], vel: [f32; 3], dt: f32) -> ([f32; 3], [f32; 3], Quat) {
    let (next_pos, next_vel) = step_arrow_ballistics(pos, vel, ARROW_GRAVITY, dt);
    let rot = arrow_flight_rotation(Vec3::from_array(next_vel));
    (next_pos, next_vel, rot)
}

/// Returns `(brightness, range, life_secs)` for a metallic shield spark flash.
pub const fn spark_spec(heavy: bool, bash: bool) -> (f32, f32, f32) {
    match (heavy, bash) {
        (true, true) => (3.2, 240.0, SPARK_BASH_DURATION_SECS),
        (false, true) => (2.6, 220.0, SPARK_BASH_DURATION_SECS),
        (true, false) => (2.4, 200.0, SPARK_FLASH_DURATION_SECS),
        (false, false) => (1.6, 160.0, SPARK_FLASH_DURATION_SECS),
    }
}

/// Computes the smoothly decaying intensity of a shield spark light at `age_secs`.
pub fn spark_intensity_at(full_intensity: f32, age_secs: f32, life_secs: f32) -> f32 {
    if !full_intensity.is_finite() || !life_secs.is_finite() || life_secs <= 0.0 {
        return 0.0;
    }
    let t = (age_secs / life_secs).clamp(0.0, 1.0);
    let rem = 1.0 - t;
    full_intensity.max(0.0) * rem * rem
}

/// Enforces `max_stuck`, removing the oldest entries first and returning their
/// entities so the caller can despawn them.
pub fn enforce_stuck_arrow_cap(stuck: &mut Vec<StuckArrowEntity>, max_stuck: usize) -> Vec<Entity> {
    let mut evicted = Vec::new();
    while stuck.len() > max_stuck {
        evicted.push(stuck.remove(0).entity);
    }
    evicted
}

/// Ages every stuck arrow by `dt` seconds and removes those reaching `max_life_secs`,
/// returning evicted entity IDs for despawning.
pub fn expire_stuck_arrows(
    stuck: &mut Vec<StuckArrowEntity>,
    dt: f32,
    max_life_secs: f32,
) -> Vec<Entity> {
    let step = if dt.is_finite() && dt > 0.0 { dt } else { 0.0 };
    let mut evicted = Vec::new();
    let mut keep = Vec::with_capacity(stuck.len());
    for mut arrow in stuck.drain(..) {
        arrow.age_secs += step;
        if arrow.age_secs >= max_life_secs {
            evicted.push(arrow.entity);
        } else {
            keep.push(arrow);
        }
    }
    *stuck = keep;
    evicted
}

/// Returns `true` when `clip_path` references a `.kf` clip under one of the
/// supported Oblivion combat or spellcasting animation families.
pub fn is_valid_oblivion_combat_clip(clip_path: &str) -> bool {
    let lower = clip_path.replace('/', "\\").to_ascii_lowercase();
    let Some(file) = lower.rsplit('\\').next() else {
        return false;
    };
    if !file.ends_with(".kf") {
        return false;
    }
    let bare = file.strip_prefix("sneak").unwrap_or(file);
    bare.starts_with("onehand")
        || bare.starts_with("twohand")
        || bare.starts_with("handtohand")
        || bare.starts_with("block")
        || bare.starts_with("bow")
        || bare.starts_with("cast")
        || bare.starts_with("staff")
}

fn normalize_arrow_nif(path: &str) -> String {
    path.replace('/', "\\").to_ascii_lowercase()
}

fn distance_sq(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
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
    mut transforms: Query<&mut Transform>,
    root: Query<Entity, With<WorldRoot>>,
) {
    let world_root = root.single().ok();
    for req in impacts.read() {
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

fn age_stuck_arrows(
    mut commands: Commands,
    time: Res<Time>,
    mut active: ResMut<ActiveArrowEntities>,
) {
    for expired in expire_stuck_arrows(&mut active.stuck, time.delta_secs(), STUCK_ARROW_LIFETIME_SECS) {
        commands.entity(expired).try_despawn();
    }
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

fn age_shield_sparks(
    mut commands: Commands,
    time: Res<Time>,
    mut lights: Query<(Entity, &mut PointLight, &mut ShieldSparkLight)>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 || !dt.is_finite() {
        return;
    }
    for (entity, mut point, mut spark) in &mut lights {
        spark.age_secs += dt;
        if spark.age_secs >= spark.life_secs {
            commands.entity(entity).try_despawn();
        } else {
            point.intensity = spark_intensity_at(spark.full_intensity, spark.age_secs, spark.life_secs);
        }
    }
}

fn queue_oblivion_anims(
    mut anims: MessageReader<OblivionAnimRequest>,
    mut pending: ResMut<PendingOblivionCombatAnims>,
) {
    for req in anims.read() {
        if !is_valid_oblivion_combat_clip(req.clip_path) {
            debug!("oblivion combat render: skipping unrecognized clip path {}", req.clip_path);
            continue;
        }
        info!(
            "oblivion combat render: queued anim clip {} (perspective={:?}, looping={})",
            req.clip_path, req.perspective, req.looping
        );
        pending.push(req.clone());
    }
}

fn forward_oblivion_combat_sfx(
    mut sfx: MessageReader<OblivionCombatSfxRequest>,
    data: Option<Res<GameData>>,
    mut play_paths: MessageWriter<PlaySoundPath>,
) {
    let Some(data) = data else {
        sfx.clear();
        return;
    };
    for req in sfx.read() {
        if !data.vfs.exists(req.path) {
            debug!("oblivion combat render: SFX path not found in VFS ({}): {}", req.tag, req.path);
            continue;
        }
        play_paths.write(PlaySoundPath {
            path: req.path.to_string(),
            at: req.at,
        });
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
    for mut hold in &mut holds {
        crate::weapons::set_oblivion_shield_blocking(&mut hold, state.blocking, &mut transforms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fnv_combat::oblivion::{AnimPerspective, DEFAULT_ARROW_NIF};

    #[test]
    fn arrow_gravity_and_orientation_pitch_downward() {
        let pos0 = [0.0, 0.0, 120.0];
        let vel0 = [0.0, 1000.0, 100.0];
        let (pos1, vel1, rot1) = step_arrow_state(pos0, vel0, 0.25);

        assert!(pos1[1] > pos0[1], "arrow must travel forward along +Y");
        assert!(vel1[2] < vel0[2], "gravity must decrease vertical velocity");
        let forward = rot1 * Vec3::Y;
        let expected = Vec3::from_array(vel1).normalize();
        assert!(
            forward.distance(expected) < 1e-4,
            "arrow +Y axis must align with velocity vector"
        );

        let bevy_pos = game_to_bevy_pos([10.0, 20.0, 30.0]);
        assert!((bevy_pos.x - 10.0).abs() < 1e-4);
        assert!((bevy_pos.y - 30.0).abs() < 1e-4);
        assert!((bevy_pos.z + 20.0).abs() < 1e-4);
    }

    #[test]
    fn stuck_arrow_cap_and_lifetime_expiry() {
        let mut stuck = Vec::new();
        for i in 0..35u32 {
            stuck.push(StuckArrowEntity {
                entity: Entity::from_raw_u32(i + 1).expect("nonzero raw entity"),
                ammo_id: FormId(0x100 + i),
                nif_path: DEFAULT_ARROW_NIF.to_string(),
                position: [0.0, i as f32, 0.0],
                age_secs: 0.0,
            });
        }
        let evicted = enforce_stuck_arrow_cap(&mut stuck, MAX_STUCK_ARROWS);
        assert_eq!(evicted.len(), 3);
        assert_eq!(stuck.len(), MAX_STUCK_ARROWS);
        assert_eq!(stuck[0].ammo_id, FormId(0x103), "oldest arrows must be evicted first");

        stuck[0].age_secs = STUCK_ARROW_LIFETIME_SECS - 0.5;
        let expired = expire_stuck_arrows(&mut stuck, 1.0, STUCK_ARROW_LIFETIME_SECS);
        assert_eq!(expired.len(), 1);
        assert_eq!(stuck.len(), MAX_STUCK_ARROWS - 1);
    }

    #[test]
    fn shield_spark_flash_intensity_and_decay() {
        let (light_b, light_r, light_t) = spark_spec(false, false);
        let (heavy_b, heavy_r, heavy_t) = spark_spec(true, false);
        let (bash_b, bash_r, bash_t) = spark_spec(true, true);

        assert!(heavy_b > light_b && heavy_r > light_r);
        assert!(bash_b > heavy_b && bash_r > heavy_r && bash_t >= heavy_t);
        assert!((light_t - SPARK_FLASH_DURATION_SECS).abs() < 1e-6);

        let full = 100.0;
        assert!((spark_intensity_at(full, 0.0, light_t) - full).abs() < 1e-4);
        let mid = spark_intensity_at(full, light_t * 0.5, light_t);
        assert!(mid > 0.0 && mid < full);
        assert_eq!(spark_intensity_at(full, light_t, light_t), 0.0);
        assert_eq!(spark_intensity_at(full, light_t * 2.0, light_t), 0.0);
        assert_eq!(spark_intensity_at(full, 0.05, 0.0), 0.0);
    }

    #[test]
    fn pending_anim_queue_push_pop_and_clip_validation() {
        let mut queue = PendingOblivionCombatAnims::default();
        assert!(queue.is_empty());

        let r1 = OblivionAnimRequest {
            perspective: AnimPerspective::FirstPerson,
            clip_path: r"meshes\characters\_1stperson\onehandattackright.kf",
            looping: false,
        };
        let r2 = OblivionAnimRequest {
            perspective: AnimPerspective::ThirdPerson,
            clip_path: r"meshes\characters\_male\blockidle.kf",
            looping: true,
        };
        assert!(is_valid_oblivion_combat_clip(r1.clip_path));
        assert!(is_valid_oblivion_combat_clip(r2.clip_path));
        assert!(is_valid_oblivion_combat_clip(r"meshes\characters\_1stperson\sneakbowattack.kf"));
        assert!(is_valid_oblivion_combat_clip(r"meshes\characters\_1stperson\casttarget.kf"));
        assert!(!is_valid_oblivion_combat_clip(r"meshes\characters\_1stperson\unknown.txt"));

        queue.push(r1.clone());
        queue.push(r2.clone());
        assert_eq!(queue.len(), 2);
        assert_eq!(take_pending_anim(&mut queue), Some(r1));
        assert_eq!(queue.pop(), Some(r2));
        assert!(queue.is_empty());

        for i in 0..(MAX_PENDING_ANIMS + 5) {
            queue.push(OblivionAnimRequest {
                perspective: AnimPerspective::FirstPerson,
                clip_path: if i == 0 {
                    r"meshes\characters\_1stperson\onehandidle.kf"
                } else {
                    r"meshes\characters\_1stperson\twohandattackright.kf"
                },
                looping: false,
            });
        }
        assert_eq!(queue.len(), MAX_PENDING_ANIMS);
        let popped = queue.pop().expect("queue is full");
        assert_eq!(popped.clip_path, r"meshes\characters\_1stperson\twohandattackright.kf");
    }
}
