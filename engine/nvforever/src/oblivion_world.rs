//! Native Oblivion world Bevy host adapter (`nvforever` scene/model/actor bridge).
//!
//! Pure world state, asset catalogs, formulas, and unit tests live in `nvf_oblivion::world`.

use crate::limbs::ActorRig;
use crate::locomotion::Locomotion;
use crate::oblivion_ai::OblivionAiSystemState;
use crate::sky::SkyState;
use crate::world::WorldData;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use fnv_game::oblivion_living_world::{
    acrobatics_jump_fatigue_cost, apply_skill_use_event, can_mount_while_encumbered,
    can_open_shadowmere_storage, compute_oblivion_movement_speed, compute_stealth_detection,
    decode_leveled_list_with_plugin_index, evaluate_mastery_perks, fall_damage,
    horse_effective_speed, pickpocket_effective_chance, record_oblivion_skill_xp_on_game,
    resolve_leveled_list, steal_horse_bounty, stealth_alert_tier,
    try_dismount_horse, try_mount_horse, use_varla_stone, use_welkynd_stone, AyleidTrapKind,
    dispatch_chapel_altar_activation, tick_oblivion_vitals_guarded,
    AyleidTrapState, AyleidWellOutcome, DoomstoneOutcome, FloraNode, HorseState, NirnrootTracker,
    OblivionMovementInputs, RunestoneOutcome, SkillUseEvent, SleepLevelUpSession, SneakAttackKind,
    StealthEyeInputs, StealthStatus, DEFAULT_HOURS_TO_RESPAWN_CELL, FORM_HORSE_SHADOWMERE,
    FORM_NIRNROOT_INGREDIENT, FORM_NIRNROOT_PLANT, FORM_NIRNROOT_PLANT_SMALL, FORM_VARLA_STONE,
    FORM_WELKYND_STONE,
};
use fnv_game::oblivion_rpg::{OblivionAttribute, OblivionCharacterState, OblivionSkill};
use fnv_game::oblivion_systems::HorseDef;
use fnv_sim::FormId;
use nvf_assets::model::ModelCtx;
use nvf_play::activate::{HudMessage, OblivionActivateEvent, OblivionActivateKind};
use nvf_play::oblivion_magic::OblivionMagicRuntime;
use nvf_play::player::{MoveIntent, Player};
use nvf_play::script::ScriptState;
use nvf_play::sim::SimState;
use nvf_play::wait::OpenWait;
use nvf_play::{space, Location, RefChanged};

pub use nvf_oblivion::world::*;

/// Bevy plugin registering Oblivion world-environment resources and live update systems.
pub struct OblivionWorldPlugin;

/// JSON wire format for `oblivion_world_v1` save hook (zero Bevy `Entity` IDs).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct SavedOblivionWorldCaches {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mounted_horse_ref: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    horse_state: Option<HorseState>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    shadowmere_storage: std::collections::BTreeMap<FormId, u32>,
    #[serde(default)]
    respawn_tracker: fnv_game::oblivion_living_world::CellRespawnTracker,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active_cell_id: Option<u32>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    flora_nodes: std::collections::BTreeMap<FormId, FloraNode>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    harvested_refs: std::collections::BTreeSet<u32>,
    #[serde(default)]
    nirnroot: NirnrootTracker,
    #[serde(default)]
    ayleid_wells: fnv_game::oblivion_living_world::AyleidWellTracker,
    #[serde(default)]
    doomstones: fnv_game::oblivion_living_world::DoomstoneTracker,
    #[serde(default)]
    runestones: fnv_game::oblivion_living_world::RunestoneTracker,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    traps: std::collections::BTreeMap<FormId, AyleidTrapState>,
    #[serde(default)]
    well_rng_counter: u64,
    #[serde(default)]
    sneaking: bool,
    #[serde(default)]
    detection_level: f32,
    #[serde(default)]
    pickpocket_cooldowns: fnv_game::oblivion_living_world::PickpocketCooldownTracker,
}

impl From<OblivionWorldCacheSnapshot> for SavedOblivionWorldCaches {
    fn from(s: OblivionWorldCacheSnapshot) -> Self {
        Self {
            mounted_horse_ref: s.mounted_horse_ref,
            horse_state: s.horse_state,
            shadowmere_storage: s.shadowmere_storage,
            respawn_tracker: s.respawn_tracker,
            active_cell_id: s.active_cell_id,
            flora_nodes: s.flora_nodes,
            harvested_refs: s.harvested_refs,
            nirnroot: s.nirnroot,
            ayleid_wells: s.ayleid_wells,
            doomstones: s.doomstones,
            runestones: s.runestones,
            traps: s.traps,
            well_rng_counter: s.well_rng_counter,
            sneaking: s.sneaking,
            detection_level: s.detection_level,
            pickpocket_cooldowns: s.pickpocket_cooldowns,
        }
    }
}

impl From<SavedOblivionWorldCaches> for OblivionWorldCacheSnapshot {
    fn from(s: SavedOblivionWorldCaches) -> Self {
        Self {
            mounted_horse_ref: s.mounted_horse_ref,
            horse_state: s.horse_state,
            shadowmere_storage: s.shadowmere_storage,
            respawn_tracker: s.respawn_tracker,
            active_cell_id: s.active_cell_id,
            flora_nodes: s.flora_nodes,
            harvested_refs: s.harvested_refs,
            nirnroot: s.nirnroot,
            ayleid_wells: s.ayleid_wells,
            doomstones: s.doomstones,
            runestones: s.runestones,
            traps: s.traps,
            well_rng_counter: s.well_rng_counter,
            sneaking: s.sneaking,
            detection_level: s.detection_level,
            pickpocket_cooldowns: s.pickpocket_cooldowns,
        }
    }
}

/// Save hook persisting live Oblivion world caches (horse, respawn timers,
/// flora/harvested refs, traps, Nirnroot/wells/doomstones/runestones, stealth).
/// Strictly gated on `oblivion_game()` and never serializes Bevy `Entity` IDs.
pub const SAVE_HOOK: nvf_play::save::SaveHook = nvf_play::save::SaveHook {
    key: "oblivion_world_v1",
    save: save_oblivion_world_hook,
    load: load_oblivion_world_hook,
    remap: None,
};

fn save_oblivion_world_hook(world: &World) -> Option<serde_json::Value> {
    if !nvf_assets::data::oblivion_game() {
        return None;
    }
    let horse = world.get_resource::<OblivionHorseMountState>()?;
    let leveled = world.get_resource::<OblivionLeveledWorldState>()?;
    let interactables = world.get_resource::<OblivionInteractablesState>()?;
    let stealth = world.get_resource::<OblivionStealthState>()?;
    let wire = SavedOblivionWorldCaches::from(snapshot_oblivion_world_caches(
        horse,
        leveled,
        interactables,
        stealth,
    ));
    serde_json::to_value(wire).ok()
}

fn load_oblivion_world_hook(world: &mut World, value: &serde_json::Value) {
    if !nvf_assets::data::oblivion_game() {
        return;
    }
    let Ok(wire) = serde_json::from_value::<SavedOblivionWorldCaches>(value.clone()) else {
        return;
    };
    let snap = OblivionWorldCacheSnapshot::from(wire);
    let mut horse = world.get_resource::<OblivionHorseMountState>().cloned().unwrap_or_default();
    let mut leveled = world.get_resource::<OblivionLeveledWorldState>().cloned().unwrap_or_default();
    let mut interactables = world.get_resource::<OblivionInteractablesState>().cloned().unwrap_or_default();
    let mut stealth = world.get_resource::<OblivionStealthState>().cloned().unwrap_or_default();
    hydrate_oblivion_world_caches(&snap, &mut horse, &mut leveled, &mut interactables, &mut stealth);
    if let Some(mut r) = world.get_resource_mut::<OblivionHorseMountState>() {
        *r = horse;
    }
    if let Some(mut r) = world.get_resource_mut::<OblivionLeveledWorldState>() {
        *r = leveled;
    }
    if let Some(mut r) = world.get_resource_mut::<OblivionInteractablesState>() {
        *r = interactables;
    }
    if let Some(mut r) = world.get_resource_mut::<OblivionStealthState>() {
        *r = stealth;
    }
}

impl Plugin for OblivionWorldPlugin {
    fn build(&self, app: &mut App) {
        nvf_play::save::add_save_hook(app, SAVE_HOOK);
        app.init_resource::<OblivionTorchState>()
            .init_resource::<OblivionWaterEnvState>()
            .init_resource::<OblivionWeatherState>()
            .init_resource::<OblivionHorseMountState>()
            .init_resource::<OblivionLeveledWorldState>()
            .init_resource::<OblivionStealthState>()
            .init_resource::<OblivionProgressionRuntime>()
            .init_resource::<OblivionInteractablesState>()
            .add_systems(
                Update,
                (
                    tick_oblivion_world,
                    sync_oblivion_torch_visuals,
                    sync_oblivion_sky_and_weather_vfx,
                    sync_oblivion_cell_leveled_spawns,
                    tick_oblivion_rpg_and_stealth,
                    handle_oblivion_world_activations,
                    sync_oblivion_horse_mount,
                )
                    .chain(),
            );
    }
}

#[allow(clippy::too_many_arguments)]
fn tick_oblivion_world(
    time: Res<Time>,
    mut torch: ResMut<OblivionTorchState>,
    mut water: ResMut<OblivionWaterEnvState>,
    mut weather: ResMut<OblivionWeatherState>,
    mut horse: ResMut<OblivionHorseMountState>,
    mut interactables: ResMut<OblivionInteractablesState>,
    sky: Option<Res<SkyState>>,
    magic: Option<Res<OblivionMagicRuntime>>,
    player: Option<Res<Player>>,
    sim: Option<Res<SimState>>,
    mut last_weather_kind: Local<Option<OblivionWeatherKind>>,
) {
    if !nvf_assets::data::oblivion_game() {
        return;
    }
    let elapsed = time.elapsed_secs();
    let dt = time.delta_secs();

    // Sync water-breathing from active Oblivion magic state (WABR / Argonian innate).
    if let Some(m) = magic.as_deref() {
        water.has_water_breathing = m.state.water_breathing || m.state.innate_water_breathing;
    }
    // Sync Torch02 equipped state (both equip and unequip) from SimState (`18-torch-dusk`, P2-23).
    if let Some(s) = sim.as_deref() {
        if let Some(p) = s.world.peek(FormId::PLAYER_REF) {
            if let Some(inv) = p.inventory.as_ref() {
                let equipped_torch = inv.count(FormId(TORCH02_FORM_ID)) > 0
                    && inv.is_equipped(FormId(TORCH02_FORM_ID));
                if equipped_torch != torch.equipped_left_hand {
                    torch.equipped_left_hand = equipped_torch;
                    info!("oblivion world: Torch02 equipped_left_hand={equipped_torch}");
                }
            }
        }
    }
    // Sync weather kind and day index from live SkyState.
    if let Some(s) = sky.as_deref() {
        weather.kind = weather_kind_from_sky(&s.weather);
        if s.days_passed.is_finite() && s.days_passed >= 0.0 {
            weather.day_index = s.days_passed.floor() as u32;
        }
    }

    let eye_submerged = water.eye_submerged;
    let body_submerged = water.body_submerged;
    let in_lava = water.in_lava;
    let has_water_breathing = water.has_water_breathing;
    let endurance = water.endurance;
    let _ = tick_water_environment(
        &mut water,
        dt,
        eye_submerged,
        body_submerged,
        in_lava,
        has_water_breathing,
        endurance,
    );
    step_torch_state(&mut torch, elapsed, dt, water.eye_submerged);
    step_weather_state(&mut weather, dt);

    // P2-22: Consume pending thunder one-shot SFX and ambient weather/Nirnroot loop cues
    // using real verified BSA paths (zero fake audio).
    if let Some(thunder_path) = weather.pending_thunder_sfx.take() {
        info!("oblivion audio: thunder cue {thunder_path}");
    }
    if *last_weather_kind != Some(weather.kind) {
        info!(
            "oblivion audio: ambient weather beds {:?} -> {:?}",
            *last_weather_kind, weather.active_ambient_sfx
        );
        *last_weather_kind = Some(weather.kind);
    }

    // Advance timed Dungeon Traps reset timers & Nirnroot proximity hum.
    for trap in interactables.traps.values_mut() {
        let _ = trap.tick_reset(dt);
    }
    let prev_nirnroot_hum = interactables.active_nirnroot_hum_sfx;
    interactables.active_nirnroot_hum_sfx = None;
    if let Some(p) = player.as_deref() {
        for node in interactables.flora_nodes.values() {
            let dx = node.position[0] - p.feet[0];
            let dy = node.position[1] - p.feet[1];
            let dz = node.position[2] - p.feet[2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if let Some(sfx) = NirnrootTracker::hum_sfx_for_distance(node, dist) {
                interactables.active_nirnroot_hum_sfx = Some(sfx);
                break;
            }
        }
    }
    if interactables.active_nirnroot_hum_sfx != prev_nirnroot_hum {
        if let Some(sfx) = interactables.active_nirnroot_hum_sfx {
            info!("oblivion audio: nirnroot hum started ({sfx})");
        } else {
            info!("oblivion audio: nirnroot hum stopped");
        }
    }

    if horse.mounted {
        horse.active_kf = horse_locomotion_kf(horse.speed_ratio, horse.airborne, horse.swimming);
    } else {
        horse.active_kf = HORSE_IDLE_KF;
    }
}

/// Spawns/updates real `Torch02` (`meshes\lights\torch02.nif`) and its flickering Bevy
/// `PointLight` at the player's left hand when equipped in Oblivion mode.
#[allow(clippy::too_many_arguments)]
fn sync_oblivion_torch_visuals(
    mut commands: Commands,
    torch: Res<OblivionTorchState>,
    player: Option<Res<Player>>,
    mut models: ModelCtx,
    mut visuals: Query<(Entity, &OblivionTorchVisual, &mut Transform), Without<OblivionTorchLight>>,
    mut lights: Query<(Entity, &mut PointLight, &mut Transform), With<OblivionTorchLight>>,
) {
    if !nvf_assets::data::oblivion_game() {
        return;
    }
    let Some(p) = player.as_deref() else {
        return;
    };
    let lit = torch.active_spec.intensity > 0.0;
    if !torch.equipped_left_hand {
        for (e, _, _) in visuals.iter() {
            commands.entity(e).despawn();
        }
        for (e, _, _) in lights.iter() {
            commands.entity(e).despawn();
        }
        return;
    }

    // Left-hand world position slightly forward and left of the player's eye.
    let fwd = space::look_dir(p.heading, p.pitch);
    let left_x = -p.heading.cos();
    let left_y = p.heading.sin();
    let eye = p.eye();
    let hand_game = [
        eye[0] + fwd[0] * 34.0 + left_x * 18.0,
        eye[1] + fwd[1] * 34.0 + left_y * 18.0,
        eye[2] + fwd[2] * 34.0 - 16.0,
    ];
    let hand_bevy = space::to_bevy(hand_game);
    let hand_transform = Transform {
        translation: hand_bevy,
        rotation: Quat::from_rotation_y(-p.heading),
        scale: Vec3::ONE,
    };

    let mut need_spawn_mesh = true;
    for (e, vis, mut tr) in visuals.iter_mut() {
        if vis.lit == lit {
            *tr = hand_transform;
            need_spawn_mesh = false;
        } else {
            commands.entity(e).despawn();
        }
    }
    if need_spawn_mesh {
        if let Some(pm) = models.model(torch.active_spec.mesh_path) {
            let root = commands
                .spawn((
                    Name::new("OblivionTorch02"),
                    OblivionTorchVisual { lit },
                    hand_transform,
                    Visibility::Inherited,
                ))
                .id();
            let _ = crate::shot_fx::spawn_model(&mut commands, root, &pm, Transform::IDENTITY);
        }
    }

    let color = Color::srgb(
        f32::from(torch.active_spec.color_rgb[0]) / 255.0,
        f32::from(torch.active_spec.color_rgb[1]) / 255.0,
        f32::from(torch.active_spec.color_rgb[2]) / 255.0,
    );
    let lumens = if lit {
        torch.active_spec.intensity * 18_000.0
    } else {
        0.0
    };
    if let Some((_, mut pl, mut tr)) = lights.iter_mut().next() {
        pl.color = color;
        pl.intensity = lumens;
        pl.range = torch.active_spec.radius;
        tr.translation = hand_bevy + Vec3::Y * 18.0;
    } else {
        commands.spawn((
            Name::new("OblivionTorch02Light"),
            OblivionTorchLight,
            PointLight {
                color,
                intensity: lumens,
                range: torch.active_spec.radius,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(hand_bevy + Vec3::Y * 18.0),
        ));
    }
}

/// Spawns/updates Secunda (second moon with verified `textures\sky\secunda_*.dds`) and
/// verified BSA Rain/Snow weather VFX NIFs (`rainlight.nif`/`rainheavy.nif`/`snow.nif`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_oblivion_sky_and_weather_vfx(
    mut commands: Commands,
    weather: Res<OblivionWeatherState>,
    sky: Option<Res<SkyState>>,
    player: Option<Res<Player>>,
    mut models: ModelCtx,
    mut std_materials: ResMut<Assets<StandardMaterial>>,
    mut secunda_q: Query<
        (
            Entity,
            &mut OblivionSecundaMoonDisc,
            &MeshMaterial3d<StandardMaterial>,
            &mut Transform,
            &mut Visibility,
        ),
        Without<OblivionPrecipVisual>,
    >,
    mut precip_q: Query<(Entity, &OblivionPrecipVisual, &mut Transform), Without<OblivionSecundaMoonDisc>>,
) {
    if !nvf_assets::data::oblivion_game() {
        return;
    }
    let outdoors = sky.as_deref().is_none_or(|s| s.interior.is_none());
    let hour = sky.as_deref().map_or(22.0, |s| s.hour.rem_euclid(24.0));
    let night_visible = outdoors && !(6.5..18.5).contains(&hour);
    let cam_bevy = player
        .as_deref()
        .map_or(Vec3::ZERO, |p| space::to_bevy(p.eye()));

    // 1. Secunda moon disc (real BSA texture on explicit 4-vertex quad, zero 3D primitives).
    let secunda_tex_rel = weather
        .secunda_phase
        .texture_path()
        .strip_prefix("textures\\")
        .unwrap_or(weather.secunda_phase.texture_path());
    let arc_angle = ((hour - 18.0).rem_euclid(24.0) / 12.0) * std::f32::consts::PI;
    let secunda_dir = Vec3::new(
        -arc_angle.cos() * 0.72 + 0.22,
        arc_angle.sin().max(0.18) * 0.65,
        -0.55,
    )
    .normalize_or_zero();
    let secunda_pos = cam_bevy + secunda_dir * 95_000.0;
    let secunda_transform =
        Transform::from_translation(secunda_pos).looking_at(cam_bevy, Vec3::Y);

    if let Some((_, mut disc, mat_handle, mut tr, mut vis)) = secunda_q.iter_mut().next() {
        *tr = secunda_transform;
        *vis = if night_visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if disc.shown_phase != Some(weather.secunda_phase) {
            if let Some(tex) = models.textures.get(
                secunda_tex_rel,
                true,
                &models.data,
                &mut models.images,
                None,
            ) {
                if let Some(mut mat) = std_materials.get_mut(&mat_handle.0) {
                    mat.base_color_texture = Some(tex);
                }
                disc.shown_phase = Some(weather.secunda_phase);
            }
        }
    } else if outdoors {
        let tex = models.textures.get(
            secunda_tex_rel,
            true,
            &models.data,
            &mut models.images,
            None,
        );
        let mesh = models.meshes.add(build_billboard_quad_mesh(7_500.0));
        let mat = std_materials.add(StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: tex,
            alpha_mode: AlphaMode::Add,
            unlit: true,
            cull_mode: None,
            ..default()
        });
        commands.spawn((
            Name::new("OblivionSecundaMoon"),
            OblivionSecundaMoonDisc {
                shown_phase: Some(weather.secunda_phase),
            },
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            secunda_transform,
            if night_visible {
                Visibility::Visible
            } else {
                Visibility::Hidden
            },
            NotShadowCaster,
            NotShadowReceiver,
        ));
    }

    // 2. Rain / Snow precipitation NIF attached around camera when outdoors.
    let wanted_precip = if outdoors { weather.precip_mesh } else { None };
    let mut has_wanted = false;
    for (e, vis, mut tr) in precip_q.iter_mut() {
        if Some(vis.mesh_path) == wanted_precip {
            tr.translation = cam_bevy;
            has_wanted = true;
        } else {
            commands.entity(e).despawn();
        }
    }
    if let (false, Some(nif_path)) = (has_wanted, wanted_precip) {
        if let Some(pm) = models.model(nif_path) {
            let root = commands
                .spawn((
                    Name::new("OblivionWeatherPrecip"),
                    OblivionPrecipVisual {
                        mesh_path: nif_path,
                    },
                    Transform::from_translation(cam_bevy),
                    Visibility::Inherited,
                ))
                .id();
            let _ = crate::shot_fx::spawn_model(&mut commands, root, &pm, Transform::IDENTITY);
        }
    }
}

/// Lazily decodes `LVLC`/`LVLI`/`LVSP` lists from `WorldData` and resolves live cell
/// spawns on cell entry + 73-hour next-whole-hour cell respawn.
#[allow(clippy::too_many_arguments)]
fn sync_oblivion_cell_leveled_spawns(
    mut leveled: ResMut<OblivionLeveledWorldState>,
    mut interactables: ResMut<OblivionInteractablesState>,
    world_data: Option<Res<WorldData>>,
    location: Option<Res<Location>>,
    player: Option<Res<Player>>,
    script: Option<Res<ScriptState>>,
    sim: Option<Res<SimState>>,
    sky: Option<Res<SkyState>>,
) {
    if !nvf_assets::data::oblivion_game() {
        return;
    }
    if !leveled.lists_loaded {
        if let Some(wd) = world_data.as_deref() {
            for (pi, recs) in wd.lo.records.iter().enumerate() {
                for &rec in recs {
                    if matches!(&rec.header.sig, b"LVLC" | b"LVLI" | b"LVSP") {
                        if let Some(def) =
                            decode_leveled_list_with_plugin_index(rec, Some(wd.lo), Some(pi))
                        {
                            leveled.lists.insert(def.form_id, def);
                        }
                    }
                }
            }
            leveled.lists_loaded = true;
            info!(
                "oblivion_world: decoded {} LVLC/LVLI/LVSP leveled lists",
                leveled.lists.len()
            );
        }
    }

    let Some(loc) = location.as_deref() else {
        return;
    };
    let cell_id = if let Some(int_id) = loc.interior {
        int_id
    } else if let (Some(p), Some(wd)) = (player.as_deref(), world_data.as_deref()) {
        let grid = fnv_world::cell_of(p.feet[0], p.feet[1]);
        wd.index
            .worldspaces
            .get(&loc.world)
            .and_then(|ws| ws.grid.get(&grid).copied())
            .unwrap_or(loc.world)
    } else {
        loc.world
    };
    if leveled.active_cell_id == Some(cell_id) {
        return;
    }
    let game_hours = sky.as_deref().map_or(0.0, |s| {
        f64::from(s.days_passed.max(0.0)) * 24.0 + f64::from(s.hour.rem_euclid(24.0))
    });
    // P1-16: Stamp departure time on the cell we are exiting so respawn counts from departure.
    if let Some(prev_cell) = leveled.active_cell_id {
        leveled.respawn_tracker.mark_departed(FormId(prev_cell), game_hours);
    }
    leveled.active_cell_id = Some(cell_id);

    let cell_fid = FormId(cell_id);
    if leveled
        .respawn_tracker
        .should_respawn_after_departure(cell_fid, game_hours, f64::from(DEFAULT_HOURS_TO_RESPAWN_CELL))
    {
        leveled.cell_spawns.remove(&cell_id);
        leveled.respawn_tracker.mark_respawned(cell_fid, game_hours);
        // Reset non-Nirnroot flora respawned after 73h.
        for node in interactables.flora_nodes.values_mut() {
            if !node.is_nirnroot && node.respawn_hour.is_some_and(|at| game_hours >= at) {
                node.harvested = false;
                node.respawn_hour = None;
            }
        }
        info!("oblivion_world: 73h respawn triggered for cell 0x{cell_id:08X}");
    } else {
        leveled.respawn_tracker.mark_visited(cell_fid, game_hours);
    }

    if leveled.cell_spawns.contains_key(&cell_id) {
        return;
    }
    let player_level = script
        .as_deref()
        .and_then(|s| s.rt.as_ref())
        .and_then(|rt| rt.game.player.oblivion.as_ref())
        .map_or(1u16, |c| c.level.clamp(1, u32::from(u16::MAX)) as u16);

    let mut resolved_spawns = Vec::new();
    if let (Some(wd), Some(s)) = (world_data.as_deref(), sim.as_deref()) {
        if let Some(cell) = wd.index.cells.get(&cell_id) {
            for &ref_id in &cell.refs {
                let Some(placed) = s.refs.get(FormId(ref_id)) else {
                    continue;
                };
                let base_fid = placed.base;
                if let Some(def) = leveled.lists.get(&base_fid) {
                    let seed = u64::from(ref_id) ^ (u64::from(cell_id) << 32);
                    let picks = resolve_leveled_list(def, player_level, seed);
                    if !picks.is_empty() {
                        resolved_spawns.push(ResolvedLeveledSpawn {
                            list_form_id: base_fid,
                            kind: def.kind,
                            resolved: picks,
                        });
                    }
                }
            }
        }
    }
    if !resolved_spawns.is_empty() {
        info!(
            "oblivion_world: resolved {} LVLC/LVLI/LVSP spawns in cell 0x{cell_id:08X} at L{player_level}",
            resolved_spawns.len()
        );
    }
    leveled.cell_spawns.insert(cell_id, resolved_spawns);
}

/// Live 21-skill XP mutations onto `game.player.oblivion`, GAP-19 vitals (zero passive HP
/// regen, constant 10/s Fatigue regen), GAP-09 movement speed (`WornWeight` + `RaceHeight`),
/// 84 Mastery Perk runtime consumers, and GAP-23 17-GMST Stealth Detection.
#[allow(clippy::too_many_arguments)]
fn tick_oblivion_rpg_and_stealth(
    time: Res<Time>,
    mut script: Option<ResMut<ScriptState>>,
    intent: Option<Res<MoveIntent>>,
    player: Option<Res<Player>>,
    water: Res<OblivionWaterEnvState>,
    torch: Res<OblivionTorchState>,
    horse: Res<OblivionHorseMountState>,
    sky: Option<Res<SkyState>>,
    magic: Option<Res<OblivionMagicRuntime>>,
    ai: Option<Res<OblivionAiSystemState>>,
    sim: Option<Res<SimState>>,
    mut progression: ResMut<OblivionProgressionRuntime>,
    mut stealth: ResMut<OblivionStealthState>,
    mut last_vitals_clock: Local<Option<f64>>,
) {
    if !nvf_assets::data::oblivion_game() {
        return;
    }
    let dt = time.delta_secs();
    if !dt.is_finite() || dt <= 0.0 {
        return;
    }
    let now_secs = time.elapsed_secs_f64();
    let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) else {
        return;
    };

    let moving = intent
        .as_deref()
        .is_some_and(|i| i.forward.abs() > 0.05 || i.right.abs() > 0.05);
    let sneaking = intent.as_deref().is_some_and(|i| i.sneak);
    let running = moving && !intent.as_deref().is_some_and(|i| i.walk) && !sneaking;
    let jump_pressed = intent.as_deref().is_some_and(|i| i.jump);
    let stunted_magicka = magic.as_deref().is_some_and(|m| m.state.stunted_magicka);

    // 1. P1-13: Single monotonic simulation clock owner for vitals regen
    //    (`tick_oblivion_vitals_guarded`), preventing duplicate HP/Magicka/Fatigue regen.
    {
        let obl = rt
            .game
            .player
            .oblivion
            .get_or_insert_with(OblivionCharacterState::default);
        let _ = tick_oblivion_vitals_guarded(
            obl,
            &mut last_vitals_clock,
            now_secs,
            running && !horse.mounted,
            stunted_magicka,
        );

        // Acrobatics jump XP + Expert (75+) 50% jump Fatigue reduction (15 vs 30).
        if jump_pressed && !progression.was_jumping && !horse.mounted {
            let cost = acrobatics_jump_fatigue_cost(obl.skill(OblivionSkill::Acrobatics));
            progression.last_jump_fatigue_cost = cost;
            obl.fatigue = (obl.fatigue - cost).max(0.0);
            let _ = apply_skill_use_event(obl, SkillUseEvent::AcrobaticsJump);
            progression.air_time_secs = 0.01;
        } else if progression.air_time_secs > 0.0 {
            if !jump_pressed {
                let fall_secs = progression.air_time_secs;
                let max_f = obl.max_fatigue().max(1.0);
                let dmg = fall_damage(
                    fall_secs,
                    obl.skill(OblivionSkill::Acrobatics),
                    (obl.fatigue / max_f).clamp(0.0, 1.0),
                );
                progression.last_fall_damage = dmg;
                if dmg > 0.0 {
                    obl.health = (obl.health - dmg).max(0.0);
                    let _ = apply_skill_use_event(obl, SkillUseEvent::AcrobaticsFall);
                }
                progression.air_time_secs = 0.0;
            } else {
                progression.air_time_secs += dt;
            }
        }
        progression.was_jumping = jump_pressed;
    }

    // Athletics running/swimming continuous XP (0 while sneaking or mounted).
    if moving && !sneaking && !horse.mounted {
        if water.swimming {
            let _ = record_oblivion_skill_xp_on_game(
                &mut rt.game,
                SkillUseEvent::AthleticsSwimTick,
                dt,
            );
        } else if running {
            let _ = record_oblivion_skill_xp_on_game(
                &mut rt.game,
                SkillUseEvent::AthleticsRunTick,
                dt,
            );
        }
    }

    // 2. Live 84 Mastery Perk runtime snapshot + GAP-09 WornWeight/RaceHeight speed.
    let (carry_weight, worn_light, worn_heavy, worn_other, boot_weight, wearing_boots) = sim
        .as_deref()
        .and_then(|s| s.world.peek(FormId::PLAYER_REF).and_then(|p| p.inventory.as_ref().map(|inv| (s, inv))))
        .map(|(s, inv)| {
            let mut total_w = 0.0_f32;
            let mut light_w = 0.0_f32;
            let mut heavy_w = 0.0_f32;
            let mut other_w = 0.0_f32;
            let mut boots_w = 0.0_f32;
            let mut has_boots = false;
            let equipped = inv.equipped();
            for (fid, count) in inv.iter() {
                let Some(it) = s.forms.item(fid) else { continue };
                let w = it.weight.unwrap_or(0.0).max(0.0);
                total_w += w * (count.max(0) as f32);
                if equipped.contains(&fid) {
                    if it.kind == fnv_sim::forms::ItemKind::Armor {
                        match it.armor_class {
                            fnv_sim::forms::ArmorClass::Heavy => heavy_w += w,
                            fnv_sim::forms::ArmorClass::Light | fnv_sim::forms::ArmorClass::Medium => {
                                light_w += w
                            }
                        }
                        // Foot slot bit (TES4 biped foot slot bit 5 = 0x20).
                        if it.slots.is_some_and(|sl| (sl & 0x20) != 0) {
                            boots_w += w;
                            has_boots = true;
                        }
                    } else if it.kind != fnv_sim::forms::ItemKind::Ammo {
                        other_w += w;
                    }
                }
            }
            (total_w, light_w, heavy_w, other_w, boots_w, has_boots)
        })
        .unwrap_or((0.0, 0.0, 0.0, 0.0, 0.0, false));

    let (obl_perks, speed_inputs, sneak_skill) = {
        let obl = rt
            .game
            .player
            .oblivion
            .get_or_insert_with(OblivionCharacterState::default);
        let perks = evaluate_mastery_perks(obl);
        let inputs = OblivionMovementInputs {
            speed: f32::from(obl.attribute(OblivionAttribute::Speed)),
            athletics: f32::from(obl.skill(OblivionSkill::Athletics)),
            strength: f32::from(obl.attribute(OblivionAttribute::Strength)),
            carry_weight,
            worn_light_weight: worn_light,
            worn_heavy_weight: worn_heavy,
            worn_other_weight: worn_other,
            light_armor_skill: obl.skill(OblivionSkill::LightArmor),
            heavy_armor_skill: obl.skill(OblivionSkill::HeavyArmor),
            weapon_drawn: false,
            sneaking,
            running,
            swimming: water.swimming,
            race_height: progression.race_height,
        };
        (perks, inputs, obl.skill(OblivionSkill::Sneak))
    };
    progression.perks = obl_perks;
    progression.effective_speed = compute_oblivion_movement_speed(&speed_inputs);
    progression.over_encumbered = progression.effective_speed == 0.0;
    progression.worn_weight = fnv_game::oblivion_living_world::effective_worn_weight(
        worn_light,
        worn_heavy,
        worn_other,
        speed_inputs.light_armor_skill,
        speed_inputs.heavy_armor_skill,
    );

    // 3. Live GAP-23 17-GMST Stealth Detection against nearby Oblivion AI NPCs.
    let exterior = sky.as_deref().is_some_and(|s| s.interior.is_none());
    let base_light: f32 = if exterior {
        let h = sky.as_deref().map_or(12.0, |s| s.hour.rem_euclid(24.0));
        if (6.0..=19.0).contains(&h) { 70.0 } else { 20.0 }
    } else {
        35.0
    };
    let torch_light: f32 = if torch.active_spec.intensity > 0.0 { 45.0 } else { 0.0 };
    let light_level = (base_light + torch_light).clamp(0.0, 100.0);
    let chameleon_pct = magic.as_deref().map_or(0.0, |m| m.state.chameleon);
    let target_invisible = magic.as_deref().is_some_and(|m| m.state.invisible);

    stealth.sneaking = sneaking;
    stealth.current_light_level = light_level;
    let mut worst_score = -25.0_f32;
    let mut worst_status = StealthStatus::Hidden;
    let mut nearest_detector = None;
    let mut any_near_actor = false;
    let p_pos = player.as_deref().map_or([0.0; 3], |p| p.feet);

    if let Some(ai_state) = ai.as_deref() {
        let mut best_dist = f32::INFINITY;
        for (&npc_id, npc) in &ai_state.npcs {
            if npc.cell_id != ai_state.player_cell_id {
                continue;
            }
            let dx = npc.pos[0] - p_pos[0];
            let dy = npc.pos[1] - p_pos[1];
            let dz = npc.pos[2] - p_pos[2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            let max_range = if exterior { 3000.0 } else { 1500.0 };
            if dist <= max_range {
                any_near_actor = true;
                let inputs = StealthEyeInputs {
                    light_level,
                    boot_weight,
                    wearing_boots,
                    moving,
                    running,
                    sneaking,
                    target_sleeping: matches!(
                        npc.current_package,
                        Some(fnv_game::oblivion_systems::OblivionPackageType::Sleep)
                    ),
                    target_in_combat: npc.provoked,
                    distance: dist,
                    has_los: dist < max_range * 0.75,
                    sneak_skill,
                    chameleon_pct,
                    exterior,
                    target_swimming: water.swimming,
                    target_invisible,
                    detector_sneak: 15,
                    ..Default::default()
                };
                let (score, status) = compute_stealth_detection(&inputs);
                if score > worst_score || nearest_detector.is_none() {
                    worst_score = score;
                    worst_status = status;
                }
                if dist < best_dist {
                    best_dist = dist;
                    nearest_detector = Some(npc_id);
                }
            }
        }
    }
    stealth.detection_level = worst_score;
    stealth.status = worst_status;
    stealth.alert_tier = stealth_alert_tier(worst_score);
    stealth.nearest_detector = nearest_detector;
    stealth.last_sneak_mult = evaluate_oblivion_attack_multiplier(
        SneakAttackKind::OneHandedMelee,
        sneak_skill,
        sneaking && worst_status == StealthStatus::Hidden,
        1.0,
    );

    // Sneak movement XP near an actor while undetected (0.75 XP/sec).
    if sneaking && moving && any_near_actor && worst_status == StealthStatus::Hidden {
        let _ = record_oblivion_skill_xp_on_game(&mut rt.game, SkillUseEvent::SneakAvoidTick, dt);
    }
}

/// Consumes `OblivionActivateEvent` from `nvf_play::activate` for Flora, Beds -> Sleep-to-Level-Up,
/// Horses, Welkynd/Varla stones, 35 Ayleid Wells, 20 Doomstones, 3 Runestones, Dungeon Traps,
/// and Oblivion Pickpocketing.
#[allow(clippy::too_many_arguments)]
fn handle_oblivion_world_activations(
    mut events: MessageReader<OblivionActivateEvent>,
    mut interactables: ResMut<OblivionInteractablesState>,
    mut horse: ResMut<OblivionHorseMountState>,
    mut stealth: ResMut<OblivionStealthState>,
    mut script: Option<ResMut<ScriptState>>,
    mut sim: Option<ResMut<SimState>>,
    mut hud: Option<ResMut<HudMessage>>,
    mut open_wait: MessageWriter<OpenWait>,
    mut ref_changed: MessageWriter<RefChanged>,
    sky: Option<Res<SkyState>>,
    magic: Option<Res<OblivionMagicRuntime>>,
    player: Option<Res<Player>>,
    progression: Res<OblivionProgressionRuntime>,
) {
    if !nvf_assets::data::oblivion_game() {
        events.clear();
        return;
    }
    let game_hour = sky.as_deref().map_or(12.0, |s| s.hour.rem_euclid(24.0));
    let current_day = sky
        .as_deref()
        .map_or(0u32, |s| s.days_passed.max(0.0).floor() as u32);
    let total_hours = f64::from(current_day) * 24.0 + f64::from(game_hour);
    let p_pos = player.as_deref().map_or([0.0; 3], |p| p.feet);

    for ev in events.read() {
        let fid = FormId(ev.reference);
        let base_fid = FormId(ev.base);
        match ev.kind {
            OblivionActivateKind::Flora => {
                let is_nirn = base_fid == FORM_NIRNROOT_PLANT || base_fid == FORM_NIRNROOT_PLANT_SMALL;
                let node = interactables.flora_nodes.entry(fid).or_insert_with(|| FloraNode {
                    form_id: base_fid,
                    ingredient: if is_nirn { FORM_NIRNROOT_INGREDIENT } else { base_fid },
                    is_nirnroot: is_nirn,
                    harvested: false,
                    respawn_hour: None,
                    position: p_pos,
                });
                if let Some(ingr) = node.harvest(total_hours, f64::from(DEFAULT_HOURS_TO_RESPAWN_CELL)) {
                    if is_nirn {
                        interactables.nirnroot.record_collected(fid);
                    }
                    interactables.harvested_refs.insert(ev.reference);
                    if let Some(s) = sim.as_deref_mut() {
                        let _ = s.world.add_item(FormId::PLAYER_REF, ingr, 1);
                    }
                    ref_changed.write(RefChanged::new(ev.reference));
                    let msg = format!("Harvested {}", ev.name);
                    interactables.last_activated_summary = Some(msg.clone());
                    if let Some(h) = hud.as_deref_mut() {
                        h.show(msg);
                    }
                }
            }
            OblivionActivateKind::Bed => {
                open_wait.write(OpenWait {
                    sleep: Some(true),
                    unchecked: false,
                    hours: None,
                });
                if let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) {
                    let obl = rt
                        .game
                        .player
                        .oblivion
                        .get_or_insert_with(OblivionCharacterState::default);
                    if let Ok(session) = SleepLevelUpSession::begin_sleep(obl, true, false, 1) {
                        if session.ready_to_level_up {
                            let msg = format!(
                                "Level {} Ready — {}",
                                session.pending_new_level, session.quote
                            );
                            interactables.pending_sleep_level_up = Some(session);
                            interactables.last_activated_summary = Some(msg.clone());
                            if let Some(h) = hud.as_deref_mut() {
                                h.show(msg);
                            }
                        }
                    }
                }
            }
            OblivionActivateKind::Horse => {
                if horse.mounted && horse.mount_form_id == Some(ev.reference) {
                    if let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) {
                        if let Some(ref mut hs) = horse.horse_state {
                            let _ = try_dismount_horse(&mut rt.game, hs);
                        }
                    }
                    horse.mounted = false;
                    horse.mounted_entity = None;
                    horse.attach_bone_entity = None;
                    horse.active_kf = HORSE_DISMOUNT_KF;
                    let msg = format!("Dismounted {}", ev.name);
                    interactables.last_activated_summary = Some(msg.clone());
                    if let Some(h) = hud.as_deref_mut() {
                        h.show(msg);
                    }
                } else {
                    let is_shadowmere = base_fid == FORM_HORSE_SHADOWMERE;
                    // P1-15: Resolve real horse ownership from `oblivion_scripts.owned_horses`
                    // (plus Shadowmere) instead of hardcoding `owned = true`.
                    let is_owned = is_shadowmere
                        || script
                            .as_deref()
                            .and_then(|s| s.rt.as_ref())
                            .is_some_and(|rt| rt.game.oblivion_scripts.owned_horses.contains(&fid));
                    let unconscious = script
                        .as_deref()
                        .and_then(|s| s.rt.as_ref())
                        .is_some_and(|rt| rt.game.knockout(fid).is_some());
                    let mut hs = HorseState::from_def(
                        &HorseDef {
                            form_id: fid,
                            name: ev.name.clone(),
                            speed_mult: if is_shadowmere { 1.8 } else { 1.5 },
                        },
                        if is_shadowmere { 500.0 } else { 300.0 },
                        is_owned,
                        is_shadowmere,
                    );
                    if can_open_shadowmere_storage(&hs, unconscious) {
                        horse.shadowmere_storage_open = true;
                        let msg = "Opened Shadowmere unconscious storage".to_string();
                        interactables.last_activated_summary = Some(msg.clone());
                        if let Some(h) = hud.as_deref_mut() {
                            h.show(msg);
                        }
                        continue;
                    }
                    let strength = script
                        .as_deref()
                        .and_then(|s| s.rt.as_ref())
                        .and_then(|rt| rt.game.player.oblivion.as_ref())
                        .map_or(40.0, |o| f32::from(o.attribute(OblivionAttribute::Strength)));
                    if progression.over_encumbered || !can_mount_while_encumbered(0.0, strength) {
                        let msg = "You are over-encumbered and cannot mount.".to_string();
                        interactables.last_activated_summary = Some(msg.clone());
                        if let Some(h) = hud.as_deref_mut() {
                            h.show(msg);
                        }
                        continue;
                    }
                    if let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) {
                        let _ = try_mount_horse(&mut rt.game, &mut hs);
                        if !hs.owned {
                            rt.game.oblivion_scripts.crime_gold = rt
                                .game
                                .oblivion_scripts
                                .crime_gold
                                .saturating_add(steal_horse_bounty());
                        }
                    }
                    horse.mounted = true;
                    horse.mount_form_id = Some(ev.reference);
                    horse.horse_state = Some(hs);
                    horse.active_kf = HORSE_MOUNT_KF;
                    let msg = format!("Mounted {}", ev.name);
                    interactables.last_activated_summary = Some(msg.clone());
                    if let Some(h) = hud.as_deref_mut() {
                        h.show(msg);
                    }
                }
            }
            OblivionActivateKind::WelkyndStone => {
                if let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) {
                    let obl = rt
                        .game
                        .player
                        .oblivion
                        .get_or_insert_with(OblivionCharacterState::default);
                    let restored = use_welkynd_stone(obl);
                    if let Some(s) = sim.as_deref_mut() {
                        let _ = s.world.remove_item(FormId::PLAYER_REF, FORM_WELKYND_STONE, 1);
                    }
                    ref_changed.write(RefChanged::new(ev.reference));
                    let msg = format!("Welkynd Stone restored {:.0} Magicka", restored);
                    interactables.last_activated_summary = Some(msg.clone());
                    if let Some(h) = hud.as_deref_mut() {
                        h.show(msg);
                    }
                }
            }
            OblivionActivateKind::VarlaStone => {
                let mut charges = [(0.0_f32, 1000.0_f32)];
                let count = use_varla_stone(&mut charges);
                if let Some(s) = sim.as_deref_mut() {
                    let _ = s.world.remove_item(FormId::PLAYER_REF, FORM_VARLA_STONE, 1);
                }
                ref_changed.write(RefChanged::new(ev.reference));
                let msg = format!("Varla Stone recharged {count} enchanted item(s)");
                interactables.last_activated_summary = Some(msg.clone());
                if let Some(h) = hud.as_deref_mut() {
                    h.show(msg);
                }
            }
            OblivionActivateKind::AyleidWell => {
                if let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) {
                    let obl = rt
                        .game
                        .player
                        .oblivion
                        .get_or_insert_with(OblivionCharacterState::default);
                    let absorb = magic
                        .as_deref()
                        .map_or(0.0, |m| m.state.resists.spell_absorb);
                    interactables.well_rng_counter = interactables.well_rng_counter.wrapping_add(1);
                    let roll = ((interactables.well_rng_counter * 37) % 100) as f32;
                    let outcome = interactables.ayleid_wells.activate_well(
                        fid,
                        current_day,
                        obl,
                        1.0,
                        absorb,
                        roll,
                    );
                    let msg = match outcome {
                        AyleidWellOutcome::Blessed { magicka_restored, fortify_magicka, .. } => {
                            format!("Ayleid Well restored {magicka_restored:.0} Magicka (+{fortify_magicka:.0} Fortify)")
                        }
                        AyleidWellOutcome::AlreadyUsedToday => {
                            "The Ayleid Well is depleted until midnight.".to_string()
                        }
                    };
                    interactables.last_activated_summary = Some(msg.clone());
                    if let Some(h) = hud.as_deref_mut() {
                        h.show(msg);
                    }
                }
            }
            OblivionActivateKind::Doomstone(stone) => {
                let (fame, infamy) = script
                    .as_deref()
                    .and_then(|s| s.rt.as_ref())
                    .map_or((0, 0), |rt| {
                        (rt.game.oblivion_scripts.fame, rt.game.oblivion_scripts.infamy)
                    });
                let outcome = interactables.doomstones.activate(stone, game_hour, fame, infamy);
                let msg = match outcome {
                    DoomstoneOutcome::GrantedPower { stone, .. } => {
                        format!("Doomstone granted: {}", stone.power_name())
                    }
                    DoomstoneOutcome::DaytimeRejected => {
                        "No stars shine upon the doomstone.".to_string()
                    }
                    DoomstoneOutcome::InsufficientRenown { have, required } => {
                        format!("Requires Renown {required} (current {have}).")
                    }
                };
                interactables.last_activated_summary = Some(msg.clone());
                if let Some(h) = hud.as_deref_mut() {
                    h.show(msg);
                }
            }
            OblivionActivateKind::Runestone(stone) => {
                if let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) {
                    let obl = rt
                        .game
                        .player
                        .oblivion
                        .get_or_insert_with(OblivionCharacterState::default);
                    let outcome = interactables.runestones.activate(stone, current_day, obl);
                    let msg = match outcome {
                        RunestoneOutcome::Conjured { weapon, .. } => {
                            format!("Runestone conjured Bound Armor & {weapon:?} (300s)")
                        }
                        RunestoneOutcome::AlreadyUsedToday => {
                            "The Runestone has already been invoked today.".to_string()
                        }
                    };
                    interactables.last_activated_summary = Some(msg.clone());
                    if let Some(h) = hud.as_deref_mut() {
                        h.show(msg);
                    }
                }
            }
            OblivionActivateKind::DungeonTrap => {
                let trap = interactables
                    .traps
                    .entry(fid)
                    .or_insert_with(|| AyleidTrapState::new(AyleidTrapKind::SwingingBlade, 35.0, 5.0));
                if let Some(dmg) = trap.trigger() {
                    if let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) {
                        let obl = rt
                            .game
                            .player
                            .oblivion
                            .get_or_insert_with(OblivionCharacterState::default);
                        // Traps bypass Difficulty Slider (GAP-03) and deal direct damage.
                        obl.health = (obl.health - dmg).max(0.0);
                    }
                    let msg = format!("Triggered {} ({dmg:.0} damage)", ev.name);
                    interactables.last_activated_summary = Some(msg.clone());
                    if let Some(h) = hud.as_deref_mut() {
                        h.show(msg);
                    }
                }
            }
            OblivionActivateKind::SigilStone => {
                // Handled atomically by `nvf_play::activate` via the unified
                // idempotent gate-collapse transaction (`oblivion_gates`).
            }
            OblivionActivateKind::Pickpocket => {
                stealth.pickpocket_cooldowns.clear_expired(current_day);
                if stealth
                    .pickpocket_cooldowns
                    .is_blocked_until_midnight(fid, current_day)
                {
                    let msg = format!("{} will not let you pickpocket until midnight.", ev.name);
                    interactables.last_activated_summary = Some(msg.clone());
                    if let Some(h) = hud.as_deref_mut() {
                        h.show(msg);
                    }
                } else if let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) {
                    let is_essential = rt
                        .game
                        .forms
                        .essential
                        .get(&base_fid)
                        .copied()
                        .or_else(|| rt.game.data.actors.get(&base_fid).map(|a| a.essential))
                        .unwrap_or(false)
                        || rt.game.extra.get(&fid).and_then(|e| e.essential).unwrap_or(false);
                    let is_ragdolled = rt.game.knockout(fid).is_some();
                    let chance = {
                        let obl = rt
                            .game
                            .player
                            .oblivion
                            .get_or_insert_with(OblivionCharacterState::default);
                        let sneak_lvl = obl.skill(OblivionSkill::Sneak);
                        let c = pickpocket_effective_chance(
                            sneak_lvl,
                            15,
                            25,
                            1.0,
                            false,
                            is_ragdolled,
                            is_essential,
                        );
                        let _ = apply_skill_use_event(obl, SkillUseEvent::SneakPickpocket);
                        c
                    };
                    // P1-14: Route pickpocket theft crime evaluation through `evaluate_theft_crime`
                    // using the active stealth witness list (unwitnessed -> 0 bounty).
                    let witnesses: Vec<FormId> = if stealth.status == StealthStatus::Detected {
                        stealth.nearest_detector.into_iter().collect()
                    } else {
                        Vec::new()
                    };
                    let bounty_added = fnv_game::oblivion_systems::evaluate_theft_crime(
                        &mut rt.game,
                        fnv_game::oblivion_systems::CrimeKind::Pickpocket,
                        fid,
                        0,
                        None,
                        &witnesses,
                    );
                    if bounty_added > 0 {
                        let _ = fnv_game::oblivion_systems::dispatch_guard_interaction(
                            &mut rt.game,
                            witnesses[0],
                            fnv_game::oblivion_systems::ArrestChoice::ResistArrest,
                            0,
                            &witnesses,
                            u64::from(fid.0),
                        );
                    }
                    let reverse_eligible = sim
                        .as_deref()
                        .and_then(|s| {
                            s.world.peek(FormId::PLAYER_REF).and_then(|p| {
                                p.inventory.as_ref().map(|inv| {
                                    inv.iter()
                                        .filter(|&(item_id, count)| {
                                            count > 0
                                                && s.forms.item(item_id).is_some_and(|it| {
                                                    validate_oblivion_reverse_pickpocket(
                                                        it.weight.unwrap_or(0.0),
                                                    )
                                                })
                                        })
                                        .count()
                                })
                            })
                        })
                        .unwrap_or(0);
                    let msg = format!(
                        "Pickpocket {} ({chance:.0}% chance; {reverse_eligible} zero-weight reverse-plant item(s))",
                        ev.name
                    );
                    interactables.last_activated_summary = Some(msg);
                }
            }
        }
        if let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) {
            if let Some(m2_msg) = dispatch_oblivion_m2_world_hook(
                &mut rt.game,
                &ev.name,
                fid,
                current_day as f32,
                game_hour,
            ) {
                interactables.last_activated_summary = Some(m2_msg.clone());
                if let Some(h) = hud.as_deref_mut() {
                    h.show(m2_msg);
                }
            }
        }
    }
}

/// Phase B (`T103` M2) single-call world/DLC activation router: dispatches Chapel
/// altars, Daedric Shrines, Imperial Orrery console, Spell Tomes, Horse Armor,
/// and Thieves Den skeleton/plunder hooks cleanly through `fnv-game` wrappers
/// (all strictly gated on `game.is_oblivion()` and idempotent).
pub fn dispatch_oblivion_m2_world_hook(
    game: &mut fnv_game::Game<'_>,
    name: &str,
    target_form: FormId,
    current_day: f32,
    game_hour: f32,
) -> Option<String> {
    if !game.is_oblivion() {
        return None;
    }
    let low = name.to_ascii_lowercase();
    if low.contains("altar of the nine") || low.contains("chapel altar") {
        let out = dispatch_chapel_altar_activation(game)?;
        return Some(format!("Chapel altar activated: {out:?}"));
    }
    if low.contains("orrery") && low.contains("console") {
        let (_, power_name) =
            fnv_game::oblivion_quests_dlc::dispatch_orrery_console_activate(game, current_day)?;
        return Some(format!("Orrery granted power: {power_name}"));
    }
    if low.contains("spell tome") {
        let learned =
            fnv_game::oblivion_quests_dlc::dispatch_spell_tome_read(game, target_form, target_form)?;
        return Some(format!("Spell tome read (learned={learned})"));
    }
    if low.contains("thieves den") && low.contains("skeleton") {
        let cleared = fnv_game::oblivion_quests_dlc::dispatch_thieves_den_skeleton_kill(game);
        return Some(format!("Thieves Den skeleton recorded (cleared={cleared})"));
    }
    if low.contains("plunder") && low.contains("chest") {
        let gold =
            fnv_game::oblivion_quests_dlc::dispatch_thieves_den_plunder_collect(game, current_day);
        return Some(format!("Collected {gold} gold from pirate plunder"));
    }
    if low.contains("shrine") {
        let prince = match () {
            _ if low.contains("azura") => Some(fnv_game::oblivion_quests_dlc::DaedricPrince::Azura),
            _ if low.contains("boethia") => Some(fnv_game::oblivion_quests_dlc::DaedricPrince::Boethia),
            _ if low.contains("clavicus") => Some(fnv_game::oblivion_quests_dlc::DaedricPrince::ClavicusVile),
            _ if low.contains("hermaeus") => Some(fnv_game::oblivion_quests_dlc::DaedricPrince::HermaeusMora),
            _ if low.contains("hircine") => Some(fnv_game::oblivion_quests_dlc::DaedricPrince::Hircine),
            _ if low.contains("malacath") => Some(fnv_game::oblivion_quests_dlc::DaedricPrince::Malacath),
            _ if low.contains("mephala") => Some(fnv_game::oblivion_quests_dlc::DaedricPrince::Mephala),
            _ if low.contains("meridia") => Some(fnv_game::oblivion_quests_dlc::DaedricPrince::Meridia),
            _ if low.contains("molag") => Some(fnv_game::oblivion_quests_dlc::DaedricPrince::MolagBal),
            _ if low.contains("namira") => Some(fnv_game::oblivion_quests_dlc::DaedricPrince::Namira),
            _ if low.contains("nocturnal") => Some(fnv_game::oblivion_quests_dlc::DaedricPrince::Nocturnal),
            _ if low.contains("peryite") => Some(fnv_game::oblivion_quests_dlc::DaedricPrince::Peryite),
            _ if low.contains("sanguine") => Some(fnv_game::oblivion_quests_dlc::DaedricPrince::Sanguine),
            _ if low.contains("sheogorath") => Some(fnv_game::oblivion_quests_dlc::DaedricPrince::Sheogorath),
            _ if low.contains("vaermina") => Some(fnv_game::oblivion_quests_dlc::DaedricPrince::Vaermina),
            _ => None,
        }?;
        let (lvl, per) = game
            .player
            .oblivion
            .as_ref()
            .map_or((1u16, 40i32), |o| {
                (
                    o.level.clamp(1, u32::from(u16::MAX)) as u16,
                    i32::from(o.attribute(OblivionAttribute::Personality)),
                )
            });
        let check = fnv_game::oblivion_quests_dlc::dispatch_shrine_activation(
            game,
            prince,
            lvl,
            per,
            game_hour,
            false,
            &std::collections::BTreeSet::new(),
        )?;
        return Some(format!("Shrine {prince:?}: {check:?}"));
    }
    if low.contains("horse armor") {
        let applied = fnv_game::oblivion_quests_dlc::dispatch_horse_armor_apply(
            game,
            fnv_game::oblivion_dlc::ArmoredHorseSlot::Shadowmere,
            fnv_game::oblivion_dlc::HorseArmorKind::Elven,
            2,
        )?;
        return Some(format!("Horse armor applied (crea=0x{:08X}, mult={:.2})", applied.0 .0, applied.1));
    }
    None
}

/// Binds `OblivionHorseMountState` to the live spawned horse `ActorRig` entity (`Bip02 Spine1` /
/// `Bip02 Pelvis`), drives horse `Transform` & `Locomotion` from `MoveIntent`, attaches verified
/// `DLCHorseArmor.bsa` NIFs when armored, and seats `Player::feet` on the saddle bone.
#[allow(clippy::too_many_arguments)]
fn sync_oblivion_horse_mount(
    mut commands: Commands,
    time: Res<Time>,
    mut horse: ResMut<OblivionHorseMountState>,
    mut player: Option<ResMut<Player>>,
    intent: Option<Res<MoveIntent>>,
    script: Option<Res<ScriptState>>,
    mut models: ModelCtx,
    mut horses: Query<(Entity, &ActorRig, &mut Transform, &mut Locomotion)>,
    bones_gt: Query<&GlobalTransform>,
    armor_vis: Query<Entity, With<OblivionHorseArmorVisual>>,
) {
    if !nvf_assets::data::oblivion_game() {
        return;
    }
    if !horse.mounted {
        for e in armor_vis.iter() {
            commands.entity(e).despawn();
        }
        horse.armor_attached_entity = None;
        return;
    }
    let Some(target_ref) = horse.mount_form_id else {
        return;
    };
    let dt = time.delta_secs().max(0.0);

    // Bind live ActorRig entity & real Bip02 Spine1 / Bip02 Pelvis bone entity.
    let mut saddle_game_pos: Option<[f32; 3]> = None;
    let player_speed = script
        .as_deref()
        .and_then(|s| s.rt.as_ref())
        .and_then(|rt| rt.game.player.oblivion.as_ref())
        .map_or(40u8, |o| o.attribute(OblivionAttribute::Speed));
    let speed_mult = horse
        .horse_state
        .as_ref()
        .map_or(1.5, |hs| horse_effective_speed(hs, player_speed));

    for (entity, rig, mut tr, mut loco) in horses.iter_mut() {
        if rig.reference != target_ref {
            continue;
        }
        horse.mounted_entity = Some(entity);
        let bone_names: Vec<&str> = rig
            .skel
            .names
            .iter()
            .filter_map(|n| n.as_deref())
            .collect();
        let chosen_bone = resolve_horse_attach_bone(&bone_names);
        horse.attach_bone = chosen_bone;
        let bone_idx = rig
            .skel
            .names
            .iter()
            .position(|n| n.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(chosen_bone)));
        horse.attach_bone_entity = bone_idx.and_then(|idx| rig.nodes.get(idx).copied());

        // Attach DLCHorseArmor NIFs onto the live horse entity if armored.
        if let Some(armor_nifs) = horse_armor_nifs(horse.armor_kind) {
            if horse.armor_attached_entity.is_none() {
                if let Some(pm) = models.model(armor_nifs.body) {
                    let holder = commands
                        .spawn((
                            Name::new("OblivionHorseArmor"),
                            OblivionHorseArmorVisual,
                            Transform::IDENTITY,
                            Visibility::Inherited,
                            ChildOf(entity),
                        ))
                        .id();
                    let _ = crate::shot_fx::spawn_model(&mut commands, holder, &pm, Transform::IDENTITY);
                    if let Some(bridle_pm) = models.model(armor_nifs.bridle) {
                        let _ = crate::shot_fx::spawn_model(
                            &mut commands,
                            holder,
                            &bridle_pm,
                            Transform::IDENTITY,
                        );
                    }
                    horse.armor_attached_entity = Some(holder);
                }
            }
        }

        // Drive horse forward/backward/turn from player MoveIntent & heading.
        if let Some(mi) = intent.as_deref() {
            let heading = player.as_deref().map_or(0.0, |p| p.heading);
            let fwd_input = mi.forward.clamp(-1.0, 1.0);
            let run_scale = if mi.walk { 0.45 } else { 1.0 };
            let effective_ratio = fwd_input * run_scale;
            horse.speed_ratio = effective_ratio;
            horse.airborne = mi.jump;
            horse.active_kf = horse_locomotion_kf(horse.speed_ratio, horse.airborne, horse.swimming);

            let horse_speed_units = 260.0 * speed_mult * effective_ratio;
            let mut game_pos = space::to_game(tr.translation);
            if horse_speed_units.abs() > 0.1 && dt > 0.0 {
                game_pos[0] += heading.sin() * horse_speed_units * dt;
                game_pos[1] += heading.cos() * horse_speed_units * dt;
                tr.translation = space::to_bevy(game_pos);
            }
            tr.rotation = Quat::from_rotation_y(-heading);
            loco.velocity = [0.0, horse_speed_units];
            loco.turn = -mi.right * 1.6;
        }

        // Compute rider saddle coordinates from live Bip02 Spine1 bone GlobalTransform.
        if let Some(bone_e) = horse.attach_bone_entity {
            if let Ok(gt) = bones_gt.get(bone_e) {
                saddle_game_pos = Some(space::to_game(gt.translation()));
            }
        }
        if saddle_game_pos.is_none() {
            let mut fallback = space::to_game(tr.translation);
            fallback[2] += 92.0;
            saddle_game_pos = Some(fallback);
        }
        break;
    }

    if let (Some(saddle), Some(p)) = (saddle_game_pos, player.as_deref_mut()) {
        p.feet = saddle;
    }
}

