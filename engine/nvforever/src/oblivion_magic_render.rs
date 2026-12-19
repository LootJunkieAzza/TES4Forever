//! Native Oblivion (TES4) 3D magic renderer and message consumer plugin.
//!
//! Consumes all 8 (+1) messages emitted by [`nvf_play::oblivion_magic`]:
//! - [`OblivionSpellCastRequest`] — logs cast details and spawns a brief hand-cast `PointLight` pulse.
//! - [`OblivionMagicProjectileSpawn`] — spawns the real `MGEF.MODL` NIF mesh with a dynamic
//!   school-tinted `PointLight`, stepped in flight each frame and capped at 32 active projectiles.
//! - [`OblivionMagicImpactEvent`] — retires matching projectiles, spawns the real impact `MGEF.MODL`
//!   NIF flash (when non-empty), and emits a brief decaying `PointLight` pulse.
//! - [`OblivionEfshVisualRequest`] — tracks active `EFSH` overlays by target `FormId`, clones
//!   per-shape `NifMaterial` handles for non-destructive emissive/tint boosts on matching
//!   `ActorRig` meshes, and restores the original handles cleanly on expiry.
//! - [`OblivionSummonSpawnRequest`] & [`OblivionSummonDespawnRequest`] — resolves real
//!   `CREA`/`NPC_`/`LVLC` rigs via `ActorWorld` + `ActorCtx` (falling back to the real NIF mesh
//!   via `ModelCtx` if unresolved), binds and loops `idle.kf` via `BlendPlayer`, spawns a fading
//!   Conjuration glow `PointLight`, and cleanly despawns on recast/expiry.
//! - [`OblivionBoundEquipRequest`] & [`OblivionBoundExpireRequest`] — tracks active bound gear
//!   by `(caster, slot)`, spawns the real Daedric weapon/armor NIFs near the player with a subtle
//!   Daedric shimmer light, and despawns cleanly on expiry.
//! - [`OblivionMagicSfxRequest`] — forwards exact `sound\fx\...` `.wav` paths into
//!   [`nvf_play::sfx::PlaySoundPath`], honoring mute and missing-file guards.
//!
//! Zero synthetic mesh primitives are ever created. If a NIF cannot be loaded yet, only a
//! `PointLight` pulse is attached (or the mesh is skipped) with a clear log line.
//!
//! Strictly gated on [`nvf_assets::data::oblivion_game`] so Fallout: New Vegas and TTW incur
//! zero runtime overhead and zero behavior change.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use fnv_combat::oblivion::{spell_cast_anim_path, AnimPerspective, SpellCastRange};
use fnv_game::oblivion_magic::{
    BoundSlot, CastDelivery, MagicSchool, OblivionMagicData, SummonTargetKind,
};
use fnv_sim::FormId;
use nvf_assets::actor::{bind_clip, blend_player, spawn_actor, ActorCtx, ActorParts, PartUse};
use nvf_assets::anim_play::{BlendPlayer, Layer};
use nvf_assets::model::{Billboard, ModelCtx, PreparedModel};
use nvf_assets::nif_material::NifMaterial;
use nvf_play::control::{PlayerControl, Pov};
use nvf_play::oblivion_magic::{
    resolve_summon_anim_folder, scan_creature_kf_clips, school_bolt_sfx, school_cast_sfx,
    MagicSfxKind, OblivionBoundEquipRequest, OblivionBoundExpireRequest,
    OblivionEfshVisualRequest, OblivionMagicImpactEvent, OblivionMagicProjectileSpawn,
    OblivionMagicRuntime, OblivionMagicSfxRequest, OblivionSpellCastRequest,
    OblivionSummonDespawnRequest, OblivionSummonSpawnRequest,
};
use nvf_play::pipboy::oblivion_menu::OblivionMenuState;
use nvf_play::player::Player;
use nvf_play::sfx::PlaySoundPath;
use nvf_play::{space, PlaySet, PlayState};

use crate::actors::{part_uses, ActorStats, ActorWorld};
use crate::limbs::ActorRig;
use crate::world::WorldRoot;

/// Maximum lifetime (seconds) for a rendered flying spell projectile before auto-despawn.
pub const MAX_RENDER_PROJECTILE_LIFETIME_SECS: f32 = 6.0;

/// Maximum concurrent rendered spell projectile entities.
pub const MAX_ACTIVE_PROJECTILES: usize = 32;

/// Distance (game units) within which an impact event matches and retires a flying projectile.
pub const IMPACT_MATCH_RADIUS: f32 = 160.0;

/// Duration (seconds) for an impact NIF flash and light pulse.
pub const IMPACT_FLASH_DURATION_SECS: f32 = 0.35;

/// Duration (seconds) for a spell cast hand/camera light flash.
pub const CAST_FLASH_DURATION_SECS: f32 = 0.35;

/// Duration (seconds) for a Conjuration summon spawn light burst.
pub const SUMMON_BURST_DURATION_SECS: f32 = 1.2;

/// Forward offset (game units) for live-spawned Conjuration summons relative to the player.
pub const SUMMON_FORWARD_OFFSET: f32 = 90.0;

/// Rightward offset (game units) for live-spawned Conjuration summons relative to the player.
pub const SUMMON_RIGHT_OFFSET: f32 = 28.0;

/// Forward distance (game units) in front of the player eye for live `C`-key spell launches.
pub const LIVE_CAST_FORWARD_OFFSET: f32 = 55.0;

/// Default projectile speed (game units/s) when a live `C`-key Fireball falls back without ESM data.
pub const DEFAULT_FIREBALL_SPEED: f32 = 240.0;

/// Verified fallback Fireball NIF (`Oblivion - Meshes.bsa`).
pub const VERIFIED_FIREBALL_NIF: &str = r"meshes\magiceffects\fireball.nif";

/// Verified fallback Skeleton summon NIF and idle clip (`Oblivion - Meshes.bsa`).
pub const VERIFIED_SKELETON_NIF: &str = r"meshes\creatures\skeleton\skeleton.nif";
pub const VERIFIED_SKELETON_IDLE_KF: &str = r"meshes\creatures\skeleton\idle.kf";
#[cfg(test)]
pub const VERIFIED_SKELETON_ANIM_FOLDER: &str = r"meshes\creatures\skeleton\";
pub const VERIFIED_SUMMON_SKELETON_CREA_ID: FormId = FormId(0x000C_8BCF);

// ============================================================================
// Pure Colour / Transform / Clip-Selection Helpers (directly unit-testable)
// ============================================================================

/// Returns the display-space RGB tint for a magic school (with element overrides for Destruction).
pub fn school_light_color(school: MagicSchool, effect_sig: Option<[u8; 4]>) -> [f32; 3] {
    if school == MagicSchool::Destruction {
        if let Some(sig) = effect_sig {
            return match &sig {
                b"FIDG" | b"DGFR" => [1.0, 0.36, 0.10],
                b"FRDG" | b"FRSH" => [0.28, 0.80, 1.0],
                b"SHDG" => [0.58, 0.72, 1.0],
                _ => [1.0, 0.42, 0.16],
            };
        }
        return [1.0, 0.38, 0.12];
    }
    match school {
        MagicSchool::Alteration => [0.45, 0.90, 0.72],
        MagicSchool::Conjuration => [0.64, 0.30, 1.0],
        MagicSchool::Destruction => [1.0, 0.38, 0.12],
        MagicSchool::Illusion => [0.95, 0.86, 0.34],
        MagicSchool::Mysticism => [0.56, 0.44, 0.98],
        MagicSchool::Restoration => [1.0, 0.88, 0.42],
    }
}

/// Returns the nominal display-value brightness for a school light source.
pub const fn school_brightness(school: MagicSchool) -> f32 {
    match school {
        MagicSchool::Destruction => 12.0,
        MagicSchool::Restoration => 1.15,
        MagicSchool::Conjuration => 1.10,
        MagicSchool::Illusion => 1.00,
        MagicSchool::Mysticism => 0.95,
        MagicSchool::Alteration => 0.90,
    }
}

/// Returns the orientation quaternion for a flying projectile in game space (Z-up, +Y forward).
pub fn projectile_rotation_game(velocity: [f32; 3]) -> Quat {
    let dir = Vec3::from_array(velocity);
    if dir.length_squared() <= f32::EPSILON {
        Quat::IDENTITY
    } else {
        Quat::from_rotation_arc(Vec3::Y, dir.normalize())
    }
}

/// Returns the orientation quaternion for a flying projectile in Bevy space (Y-up, -Z forward).
pub fn projectile_rotation_bevy(velocity: [f32; 3]) -> Quat {
    let dir = space::to_bevy(velocity);
    if dir.length_squared() <= f32::EPSILON {
        Quat::IDENTITY
    } else {
        Quat::from_rotation_arc(Vec3::NEG_Z, dir.normalize())
    }
}

/// Resolves a summon spawn position ~90 game units in front-right of `feet` along `heading`.
pub fn summon_spawn_position(feet: [f32; 3], heading: f32) -> [f32; 3] {
    let fwd = space::look_dir(heading, 0.0);
    let right = [fwd[1], -fwd[0], 0.0];
    [
        feet[0] + fwd[0] * SUMMON_FORWARD_OFFSET + right[0] * SUMMON_RIGHT_OFFSET,
        feet[1] + fwd[1] * SUMMON_FORWARD_OFFSET + right[1] * SUMMON_RIGHT_OFFSET,
        feet[2],
    ]
}

/// Converts a game-space point and rotation into a `Transform` in either `WorldRoot` (game space)
/// or Bevy root space.
fn place_transform(pos_game: [f32; 3], rot_game: Quat, in_world_root: bool) -> Transform {
    if in_world_root {
        Transform {
            translation: Vec3::from_array(pos_game),
            rotation: rot_game,
            scale: Vec3::ONE,
        }
    } else {
        Transform {
            translation: space::to_bevy(pos_game),
            rotation: Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2) * rot_game,
            scale: Vec3::ONE,
        }
    }
}

/// Picks the best looping idle `.kf` clip path for a summoned creature or NPC.
pub fn pick_idle_clip_path(kf_clips: &[String], anim_folder: &str, nif_path: &str) -> Option<String> {
    if let Some(exact) = kf_clips.iter().find(|p| {
        let lower = p.replace('/', "\\").to_ascii_lowercase();
        lower.ends_with("\\idle.kf") || lower == "idle.kf"
    }) {
        return Some(exact.clone());
    }
    if let Some(root_idle) = kf_clips.iter().find(|p| {
        let lower = p.replace('/', "\\").to_ascii_lowercase();
        !lower.contains("\\idleanims\\") && lower.contains("idle") && lower.ends_with(".kf")
    }) {
        return Some(root_idle.clone());
    }
    if let Some(any_idle) = kf_clips.iter().find(|p| {
        let lower = p.replace('/', "\\").to_ascii_lowercase();
        lower.contains("idle") && lower.ends_with(".kf")
    }) {
        return Some(any_idle.clone());
    }
    let folder = anim_folder.trim().replace('/', "\\");
    if !folder.is_empty() {
        let norm = if folder.ends_with('\\') { folder } else { format!("{folder}\\") };
        return Some(format!("{norm}idle.kf"));
    }
    let nif_norm = nif_path.trim().replace('/', "\\");
    nif_norm
        .rfind('\\')
        .map(|idx| format!("{}\\idle.kf", &nif_norm[..idx]))
}

/// Applies an `EFSH` shader tint cleanly onto a cloned `NifMaterial` without mutating the source.
pub fn efsh_tinted_material(
    base_mat: &NifMaterial,
    fill_color: [u8; 4],
    edge_color: [u8; 4],
) -> NifMaterial {
    let mut out = base_mat.clone();
    let f_a = (f32::from(fill_color[3]) / 255.0).clamp(0.0, 1.0);
    let e_a = (f32::from(edge_color[3]) / 255.0).clamp(0.0, 1.0);
    let strength = (0.28 * f_a + 0.36 * e_a).clamp(0.08, 0.75);
    let fr = f32::from(fill_color[0]) / 255.0;
    let fg = f32::from(fill_color[1]) / 255.0;
    let fb = f32::from(fill_color[2]) / 255.0;
    let er = f32::from(edge_color[0]) / 255.0;
    let eg = f32::from(edge_color[1]) / 255.0;
    let eb = f32::from(edge_color[2]) / 255.0;

    let base_em = out.base.emissive;
    out.base.emissive = LinearRgba::new(
        base_em.red + (fr * 0.5 + er * 0.5) * strength,
        base_em.green + (fg * 0.5 + eg * 0.5) * strength,
        base_em.blue + (fb * 0.5 + eb * 0.5) * strength,
        base_em.alpha,
    );

    let tint_mix = (0.22 * f_a).clamp(0.0, 0.35);
    let bc = out.base.base_color.to_linear();
    out.base.base_color = Color::LinearRgba(LinearRgba::new(
        bc.red * (1.0 - tint_mix) + fr * tint_mix,
        bc.green * (1.0 - tint_mix) + fg * tint_mix,
        bc.blue * (1.0 - tint_mix) + fb * tint_mix,
        bc.alpha,
    ));
    out
}

/// Checks whether a live projectile has exceeded its maximum render lifetime.
#[inline]
pub fn projectile_expired(age_secs: f32) -> bool {
    !age_secs.is_finite() || age_secs >= MAX_RENDER_PROJECTILE_LIFETIME_SECS
}

/// Computes the squared distance between two 3D points in game space.
#[inline]
pub fn dist_sq(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

// ============================================================================
// Tracking Resources & Components
// ============================================================================

/// Active flying spell projectile state tracked by [`ActiveOblivionProjectiles`].
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ActiveProjectileEntry {
    pub projectile_id: u64,
    pub spell_id: FormId,
    pub entity: Entity,
    pub nif_path: String,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub age_secs: f32,
    pub in_world_root: bool,
}

/// Resource tracking live flying Oblivion spell projectile NIF entities (capped at 32).
#[derive(Resource, Debug, Default)]
pub struct ActiveOblivionProjectiles {
    pub entries: VecDeque<ActiveProjectileEntry>,
}

impl ActiveOblivionProjectiles {
    /// Steps every active projectile by `velocity * dt`, returning entries that expired.
    pub fn step(&mut self, dt_secs: f32) -> Vec<Entity> {
        let dt = if dt_secs.is_finite() && dt_secs > 0.0 { dt_secs } else { 0.0 };
        let mut expired = Vec::new();
        self.entries.retain_mut(|entry| {
            entry.position[0] += entry.velocity[0] * dt;
            entry.position[1] += entry.velocity[1] * dt;
            entry.position[2] += entry.velocity[2] * dt;
            entry.age_secs += dt;
            if projectile_expired(entry.age_secs) {
                expired.push(entry.entity);
                false
            } else {
                true
            }
        });
        expired
    }

    /// Inserts a new projectile, returning the evicted oldest entity if the cap is exceeded.
    pub fn push(&mut self, entry: ActiveProjectileEntry) -> Option<Entity> {
        let evicted = if self.entries.len() >= MAX_ACTIVE_PROJECTILES {
            self.entries.pop_front().map(|old| old.entity)
        } else {
            None
        };
        self.entries.push_back(entry);
        evicted
    }

    /// Removes and returns the closest active projectile matching `spell_id` near `pos`.
    pub fn take_matching(&mut self, spell_id: FormId, pos: [f32; 3]) -> Option<ActiveProjectileEntry> {
        let max_sq = IMPACT_MATCH_RADIUS * IMPACT_MATCH_RADIUS;
        let idx = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.spell_id == spell_id && dist_sq(e.position, pos) <= max_sq)
            .min_by(|(_, a), (_, b)| {
                dist_sq(a.position, pos)
                    .partial_cmp(&dist_sq(b.position, pos))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(i, _)| i)?;
        self.entries.remove(idx)
    }
}

/// Unique key identifying a live Conjuration summon owned by a caster.
pub type SummonKey = (FormId, FormId, FormId);

/// Active summoned creature/NPC entity tracked by [`ActiveOblivionSummons`].
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ActiveSummonEntry {
    pub entity: Entity,
    pub target_edid: String,
    pub nif_path: String,
    pub clip_count: usize,
    pub remaining_secs: f32,
}

/// Resource tracking live Oblivion Conjuration summon entities.
#[derive(Resource, Debug, Default)]
pub struct ActiveOblivionSummons {
    pub entries: BTreeMap<SummonKey, ActiveSummonEntry>,
}

impl ActiveOblivionSummons {
    /// Inserts or replaces a summon entry, returning any previous entity to despawn.
    pub fn insert(&mut self, key: SummonKey, entry: ActiveSummonEntry) -> Option<Entity> {
        self.entries.insert(key, entry).map(|prev| prev.entity)
    }

    /// Removes a summon entry matching `key`, returning its entity to despawn.
    pub fn remove(&mut self, key: &SummonKey) -> Option<Entity> {
        self.entries.remove(key).map(|entry| entry.entity)
    }

    /// Removes all summons matching `(caster, source_spell)`, returning their entities.
    pub fn remove_by_spell(&mut self, caster: FormId, source_spell: FormId) -> Vec<Entity> {
        let keys: Vec<SummonKey> = self
            .entries
            .keys()
            .copied()
            .filter(|&(c, s, _)| c == caster && s == source_spell)
            .collect();
        keys.into_iter()
            .filter_map(|k| self.entries.remove(&k).map(|v| v.entity))
            .collect()
    }
}

/// Unique key identifying a live bound weapon or armor piece.
pub type BoundGearKey = (FormId, BoundSlot);

/// Active bound Daedric item entry tracked by [`ActiveOblivionBoundGear`].
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ActiveBoundGearEntry {
    pub entity: Option<Entity>,
    pub source_spell: FormId,
    pub item_form_id: FormId,
    pub item_edid: String,
    pub nif_paths: Vec<String>,
    pub remaining_secs: f32,
}

/// Resource tracking live Oblivion bound weapon and armor entities.
#[derive(Resource, Debug, Default)]
pub struct ActiveOblivionBoundGear {
    pub entries: BTreeMap<BoundGearKey, ActiveBoundGearEntry>,
}

impl ActiveOblivionBoundGear {
    /// Inserts or replaces a bound gear entry, returning any prior entity to despawn.
    pub fn insert(&mut self, key: BoundGearKey, entry: ActiveBoundGearEntry) -> Option<Entity> {
        self.entries.insert(key, entry).and_then(|prev| prev.entity)
    }

    /// Removes a bound gear entry matching `(caster, slot)` and returns its entity.
    pub fn remove(&mut self, key: &BoundGearKey) -> Option<Entity> {
        self.entries.remove(key).and_then(|entry| entry.entity)
    }
}

/// Active `EFSH` visual overlay record storing original handles for lossless restoration.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ActiveEfshEntry {
    pub target: FormId,
    pub shader_id: FormId,
    pub fill_texture: String,
    pub edge_texture: String,
    pub fill_color: [u8; 4],
    pub edge_color: [u8; 4],
    pub remaining_secs: f32,
    pub restored_handles: Vec<(Entity, Handle<NifMaterial>)>,
}

/// Resource tracking live `EFSH` shader overlays on actor meshes.
#[derive(Resource, Debug, Default)]
pub struct ActiveOblivionEfshOverlays {
    pub by_target: HashMap<FormId, ActiveEfshEntry>,
}

impl ActiveOblivionEfshOverlays {
    /// Steps overlay timers and returns expired entries whose original materials must be restored.
    pub fn step(&mut self, dt_secs: f32) -> Vec<ActiveEfshEntry> {
        let dt = if dt_secs.is_finite() && dt_secs > 0.0 { dt_secs } else { 0.0 };
        let expired_keys: Vec<FormId> = self
            .by_target
            .iter_mut()
            .filter_map(|(&fid, entry)| {
                entry.remaining_secs -= dt;
                (entry.remaining_secs <= 0.0).then_some(fid)
            })
            .collect();
        expired_keys
            .into_iter()
            .filter_map(|fid| self.by_target.remove(&fid))
            .collect()
    }
}

/// Cumulative runtime telemetry for Oblivion magic 3D rendering.
#[derive(Resource, Debug, Default)]
pub struct OblivionMagicRenderStats {
    pub casts: u64,
    pub projectiles_spawned: u64,
    pub impacts_rendered: u64,
    pub efsh_applied: u64,
    pub summons_spawned: u64,
    pub summons_despawned: u64,
    pub bound_equipped: u64,
    pub bound_expired: u64,
    pub sfx_forwarded: u64,
}

/// Marker component for a flying projectile entity.
#[derive(Component)]
struct OblivionMagicProjectileEntity;

/// Decaying temporary magic NIF flash (impact flash).
#[derive(Component)]
struct MagicFlash {
    remaining_secs: f32,
}

/// Decaying temporary magic `PointLight` pulse (cast, impact, summon burst).
#[derive(Component)]
struct MagicLightPulse {
    full_intensity: f32,
    age_secs: f32,
    duration_secs: f32,
}

/// Loops a summoned creature/NPC's real `.kf` idle clip via its [`BlendPlayer`].
#[derive(Component)]
struct SummonIdleAnim {
    duration_secs: f32,
}

/// Marker component attaching a bound Daedric visual to the player's current pose.
#[derive(Component)]
struct BoundGearVisual {
    slot: BoundSlot,
    in_world_root: bool,
}

// ============================================================================
// Bevy Plugin & Schedule Registration
// ============================================================================

/// Plugin consuming all 8 (+1) [`nvf_play::oblivion_magic`] messages to spawn real
/// `MGEF.MODL` NIFs, dynamic school lights, animated `CREA`/`NPC_` summons, bound Daedric
/// gear, non-destructive `EFSH` overlays, and `sound\fx\...` audio requests.
pub struct OblivionMagicRenderPlugin;

impl Plugin for OblivionMagicRenderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveOblivionProjectiles>()
            .init_resource::<ActiveOblivionSummons>()
            .init_resource::<ActiveOblivionBoundGear>()
            .init_resource::<ActiveOblivionEfshOverlays>()
            .init_resource::<OblivionMagicRenderStats>()
            .add_systems(
                Update,
                live_cast_and_summon_hotkeys
                    .in_set(PlaySet::Input)
                    .run_if(in_state(PlayState::Playing))
                    .run_if(nvf_assets::data::oblivion_game),
            )
            .add_systems(
                Update,
                (
                    consume_cast_requests,
                    consume_projectile_spawns,
                    consume_impact_events,
                    consume_summon_spawns,
                    consume_summon_despawns,
                    consume_bound_equips,
                    consume_bound_expires,
                )
                    .chain()
                    .after(PlaySet::Activation)
                    .run_if(nvf_assets::data::oblivion_game)
                    .run_if(resource_exists::<nvf_assets::GameData>),
            )
            .add_systems(
                Update,
                (
                    consume_magic_sfx_requests,
                    consume_efsh_requests,
                    tick_efsh_overlays,
                    step_rendered_projectiles,
                    step_magic_flashes_and_lights,
                    step_summon_animations,
                    sync_bound_gear_transforms,
                )
                    .chain()
                    .after(consume_bound_expires)
                    .run_if(nvf_assets::data::oblivion_game),
            );
    }
}

// ============================================================================
// Live `--play` Hotkeys (`C` = Cast Spell / Fireball, `Shift+C` = Summon)
// ============================================================================

#[allow(clippy::too_many_arguments)]
fn live_cast_and_summon_hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    console: Option<Res<nvf_play::console::Console>>,
    player: Option<Res<Player>>,
    control: Option<Res<PlayerControl>>,
    menu_state: Option<Res<OblivionMenuState>>,
    runtime: Option<Res<OblivionMagicRuntime>>,
    mut script: Option<ResMut<nvf_play::script::ScriptState>>,
    game_data: Option<Res<nvf_assets::GameData>>,
    mut next_proj_id: Local<u64>,
    mut casts: MessageWriter<OblivionSpellCastRequest>,
    mut projectiles: MessageWriter<OblivionMagicProjectileSpawn>,
    mut summons: MessageWriter<OblivionSummonSpawnRequest>,
    mut sfx: MessageWriter<OblivionMagicSfxRequest>,
) {
    if console.is_some_and(|c| c.open) || !keys.just_pressed(KeyCode::KeyC) {
        return;
    }
    let Some(player) = player else { return };
    let eye = player.eye();
    let look_dir = player.look_dir();
    let origin = [
        eye[0] + look_dir[0] * LIVE_CAST_FORWARD_OFFSET,
        eye[1] + look_dir[1] * LIVE_CAST_FORWARD_OFFSET,
        eye[2] + look_dir[2] * LIVE_CAST_FORWARD_OFFSET - 8.0,
    ];
    let perspective = control.as_ref().map_or(AnimPerspective::FirstPerson, |c| {
        if c.pov == Pov::First {
            AnimPerspective::FirstPerson
        } else {
            AnimPerspective::ThirdPerson
        }
    });
    let weapon_out = control.as_ref().is_some_and(|c| c.weapon_out && c.pov == Pov::First);
    let shift_held = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);

    if shift_held {
        let (source_spell, target_kind, target_form_id, target_edid, nif_path) = runtime
            .as_deref()
            .and_then(|rt| rt.data.as_ref())
            .and_then(pick_live_summon_target)
            .unwrap_or((
                FormId(0x000A_97C2),
                SummonTargetKind::Creature,
                VERIFIED_SUMMON_SKELETON_CREA_ID,
                "SummonSkeleton1".to_owned(),
                VERIFIED_SKELETON_NIF.to_owned(),
            ));
        let anim_folder = resolve_summon_anim_folder(target_kind, &nif_path);
        let kf_clips = game_data
            .as_deref()
            .map(|gd| scan_creature_kf_clips(&gd.vfs, &anim_folder))
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| vec![VERIFIED_SKELETON_IDLE_KF.to_owned()]);
        let cast_sound_path = school_cast_sfx(MagicSchool::Conjuration).to_owned();
        let mp_cost = 24.0_f32;
        if let Some(obl) = script
            .as_deref_mut()
            .and_then(|s| s.rt.as_mut())
            .and_then(|rt| rt.game.player.oblivion.as_mut())
        {
            obl.magicka = (obl.magicka - mp_cost).max(0.0);
        }
        casts.write(OblivionSpellCastRequest {
            caster: FormId(0x14),
            spell_id: source_spell,
            school: MagicSchool::Conjuration,
            delivery: CastDelivery::OnSelf,
            perspective,
            clip_path: spell_cast_anim_path(perspective, SpellCastRange::SelfCast, weapon_out),
            cast_sound_path: cast_sound_path.clone(),
            magicka_cost: mp_cost,
        });
        summons.write(OblivionSummonSpawnRequest {
            caster: FormId(0x14),
            source_spell,
            target_kind,
            target_form_id,
            target_edid,
            nif_path,
            anim_folder,
            kf_clips,
            allied_to_caster: true,
            duration_secs: 60.0,
        });
        sfx.write(OblivionMagicSfxRequest {
            kind: MagicSfxKind::Cast,
            path: cast_sound_path,
            at: Some(eye),
        });
        return;
    }

    let selected_id = menu_state.as_deref().and_then(|m| m.active_spell);
    let data = runtime.as_deref().and_then(|rt| rt.data.as_ref());
    let (spell_id, effect_sig, school, nif_path, area_radius, speed, light_id, bolt_sound_path, cast_sound_path) =
        resolve_live_projectile_spell(data, selected_id);

    *next_proj_id = next_proj_id.wrapping_add(1);
    let velocity = [look_dir[0] * speed, look_dir[1] * speed, look_dir[2] * speed];
    let mp_cost = 15.0_f32;
    if let Some(obl) = script
        .as_deref_mut()
        .and_then(|s| s.rt.as_mut())
        .and_then(|rt| rt.game.player.oblivion.as_mut())
    {
        obl.magicka = (obl.magicka - mp_cost).max(0.0);
    }
    casts.write(OblivionSpellCastRequest {
        caster: FormId(0x14),
        spell_id,
        school,
        delivery: CastDelivery::OnTarget,
        perspective,
        clip_path: spell_cast_anim_path(perspective, SpellCastRange::Target, weapon_out),
        cast_sound_path: cast_sound_path.clone(),
        magicka_cost: mp_cost,
    });
    projectiles.write(OblivionMagicProjectileSpawn {
        projectile_id: *next_proj_id,
        caster: FormId(0x14),
        spell_id,
        effect_sig,
        school,
        delivery: CastDelivery::OnTarget,
        nif_path,
        origin,
        velocity,
        area_radius,
        bolt_sound_path: bolt_sound_path.clone(),
        light_id,
    });
    sfx.write(OblivionMagicSfxRequest {
        kind: MagicSfxKind::Cast,
        path: cast_sound_path,
        at: Some(eye),
    });
    sfx.write(OblivionMagicSfxRequest {
        kind: MagicSfxKind::Bolt,
        path: bolt_sound_path,
        at: Some(origin),
    });
}

fn pick_live_summon_target(
    data: &OblivionMagicData,
) -> Option<(FormId, SummonTargetKind, FormId, String, String)> {
    if let Some(target) = data.summon_targets.values().find(|t| {
        t.kind == SummonTargetKind::Creature
            && t.edid.to_ascii_lowercase().contains("skeleton")
            && !t.model_path.is_empty()
    }) {
        return Some((
            FormId(0x000A_97C2),
            target.kind,
            target.form_id,
            target.edid.clone(),
            target.model_path.clone(),
        ));
    }
    data.summon_targets
        .values()
        .find(|t| t.kind == SummonTargetKind::Creature && !t.model_path.is_empty())
        .map(|target| {
            (
                FormId(0x000A_97C2),
                target.kind,
                target.form_id,
                target.edid.clone(),
                target.model_path.clone(),
            )
        })
}

fn resolve_live_projectile_spell(
    data: Option<&OblivionMagicData>,
    selected_id: Option<FormId>,
) -> (FormId, [u8; 4], MagicSchool, String, f32, f32, FormId, String, String) {
    if let Some(d) = data {
        let spell = selected_id
            .and_then(|id| d.spells.get(&id))
            .filter(|s| s.effects.iter().any(|e| e.delivery == CastDelivery::OnTarget))
            .or_else(|| {
                d.spells.values().find(|s| {
                    s.effects
                        .iter()
                        .any(|e| e.delivery == CastDelivery::OnTarget && &e.effect_sig == b"FIDG")
                })
            })
            .or_else(|| {
                d.spells
                    .values()
                    .find(|s| s.effects.iter().any(|e| e.delivery == CastDelivery::OnTarget))
            });
        if let Some(sp) = spell {
            if let Some(eff) = sp.effects.iter().find(|e| e.delivery == CastDelivery::OnTarget) {
                let mgef = d.effect_by_sig(eff.effect_sig);
                let school = mgef.map_or(MagicSchool::Destruction, |m| m.school);
                let nif = mgef
                    .filter(|m| !m.model_path.is_empty())
                    .map_or_else(|| VERIFIED_FIREBALL_NIF.to_owned(), |m| m.model_path.clone());
                let speed = mgef
                    .map(|m| m.projectile_speed)
                    .filter(|&s| s.is_finite() && s > 10.0)
                    .unwrap_or(DEFAULT_FIREBALL_SPEED);
                let cues = d.effect_cues(eff.effect_sig);
                let cast_sfx = if cues.cast_sound_path.is_empty() {
                    school_cast_sfx(school).to_owned()
                } else {
                    cues.cast_sound_path
                };
                let bolt_sfx = if cues.bolt_sound_path.is_empty() {
                    school_bolt_sfx(school).to_owned()
                } else {
                    cues.bolt_sound_path
                };
                return (
                    sp.form_id,
                    eff.effect_sig,
                    school,
                    nif,
                    eff.area as f32,
                    speed,
                    cues.light_id,
                    bolt_sfx,
                    cast_sfx,
                );
            }
        }
    }
    (
        FormId(0x0002_7454),
        *b"FIDG",
        MagicSchool::Destruction,
        VERIFIED_FIREBALL_NIF.to_owned(),
        10.0,
        DEFAULT_FIREBALL_SPEED,
        FormId(0),
        school_bolt_sfx(MagicSchool::Destruction).to_owned(),
        school_cast_sfx(MagicSchool::Destruction).to_owned(),
    )
}

// ============================================================================
// Message Consumers (8 + 1)
// ============================================================================

fn spawn_prepared_model(
    commands: &mut Commands,
    parent: Option<Entity>,
    pm: &PreparedModel,
    place: Transform,
) -> Entity {
    let mut ecmd = commands.spawn((place, Visibility::Inherited));
    if let Some(p) = parent {
        ecmd.insert(ChildOf(p));
    }
    let holder = ecmd.id();
    let nodes: Vec<Entity> = pm
        .nodes
        .iter()
        .map(|n| {
            let t = Transform::from_matrix(Mat4::from(n.local));
            let mut ec = commands.spawn((t, Visibility::Inherited));
            if let Some(mode) = n.billboard {
                ec.insert(Billboard { mode, bind: t.rotation });
            }
            ec.id()
        })
        .collect();
    for (n, e) in pm.nodes.iter().zip(&nodes) {
        commands.entity(n.parent.map_or(holder, |p| nodes[p])).add_child(*e);
    }
    for s in &pm.shapes {
        let shape_e = commands
            .spawn((
                Mesh3d(s.mesh.clone()),
                MeshMaterial3d(s.material.clone()),
                Transform::from_matrix(Mat4::from(s.own)),
                Visibility::Inherited,
                NotShadowCaster,
            ))
            .id();
        commands.entity(s.node.map_or(holder, |n| nodes[n])).add_child(shape_e);
    }
    holder
}

fn spawn_light_pulse(
    commands: &mut Commands,
    parent: Option<Entity>,
    pos_game: [f32; 3],
    rgb: [f32; 3],
    brightness: f32,
    range: f32,
    duration_secs: f32,
) -> Entity {
    let intensity = crate::lights::lumens(brightness.max(0.0), crate::sky::light_unit());
    let place = place_transform(pos_game, Quat::IDENTITY, parent.is_some());
    let mut ec = commands.spawn((
        PointLight {
            color: crate::lights::display_color(rgb),
            intensity,
            range: range.max(40.0),
            shadow_maps_enabled: false,
            ..default()
        },
        place,
        MagicLightPulse {
            full_intensity: intensity,
            age_secs: 0.0,
            duration_secs: duration_secs.max(0.05),
        },
    ));
    if let Some(p) = parent {
        ec.insert(ChildOf(p));
    }
    ec.id()
}

fn consume_cast_requests(
    mut commands: Commands,
    mut casts: MessageReader<OblivionSpellCastRequest>,
    player: Option<Res<Player>>,
    world_root: Query<Entity, With<WorldRoot>>,
    mut stats: ResMut<OblivionMagicRenderStats>,
) {
    let root = world_root.iter().next();
    for msg in casts.read() {
        stats.casts = stats.casts.saturating_add(1);
        info!(
            "oblivion magic render: cast spell 0x{:08X} ({:?}, {:?}, clip={}, cost={:.1})",
            msg.spell_id.0, msg.school, msg.delivery, msg.clip_path, msg.magicka_cost
        );
        if let Some(p) = player.as_deref() {
            let eye = p.eye();
            let fwd = p.look_dir();
            let flash_pos = [
                eye[0] + fwd[0] * 32.0,
                eye[1] + fwd[1] * 32.0,
                eye[2] + fwd[2] * 32.0 - 6.0,
            ];
            spawn_light_pulse(
                &mut commands,
                root,
                flash_pos,
                school_light_color(msg.school, None),
                school_brightness(msg.school),
                260.0,
                CAST_FLASH_DURATION_SECS,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn consume_projectile_spawns(
    mut commands: Commands,
    mut spawns: MessageReader<OblivionMagicProjectileSpawn>,
    mut models: ModelCtx,
    mut active: ResMut<ActiveOblivionProjectiles>,
    world_root: Query<Entity, With<WorldRoot>>,
    mut stats: ResMut<OblivionMagicRenderStats>,
) {
    let root = world_root.iter().next();
    let in_world_root = root.is_some();
    for msg in spawns.read() {
        let rot = if in_world_root {
            projectile_rotation_game(msg.velocity)
        } else {
            projectile_rotation_bevy(msg.velocity)
        };
        let place = if in_world_root {
            Transform {
                translation: Vec3::from_array(msg.origin),
                rotation: rot,
                scale: Vec3::ONE,
            }
        } else {
            Transform {
                translation: space::to_bevy(msg.origin),
                rotation: rot,
                scale: Vec3::ONE,
            }
        };

        let entity = if !msg.nif_path.is_empty() {
            if let Some(pm) = models.model(&msg.nif_path) {
                spawn_prepared_model(&mut commands, root, &pm, place)
            } else {
                info!(
                    "oblivion magic render: projectile NIF '{}' unavailable; spawning PointLight only (id={})",
                    msg.nif_path, msg.projectile_id
                );
                let mut ec = commands.spawn((place, Visibility::Inherited));
                if let Some(r) = root {
                    ec.insert(ChildOf(r));
                }
                ec.id()
            }
        } else {
            let mut ec = commands.spawn((place, Visibility::Inherited));
            if let Some(r) = root {
                ec.insert(ChildOf(r));
            }
            ec.id()
        };

        let rgb = school_light_color(msg.school, Some(msg.effect_sig));
        let intensity = crate::lights::lumens(school_brightness(msg.school), crate::sky::light_unit());
        let range = (msg.area_radius * 24.0).max(280.0);
        commands.entity(entity).insert(OblivionMagicProjectileEntity).with_child((
            PointLight {
                color: crate::lights::display_color(rgb),
                intensity,
                range,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::IDENTITY,
        ));

        if let Some(evicted) = active.push(ActiveProjectileEntry {
            projectile_id: msg.projectile_id,
            spell_id: msg.spell_id,
            entity,
            nif_path: msg.nif_path.clone(),
            position: msg.origin,
            velocity: msg.velocity,
            age_secs: 0.0,
            in_world_root,
        }) {
            commands.entity(evicted).try_despawn();
        }
        stats.projectiles_spawned = stats.projectiles_spawned.saturating_add(1);
        info!(
            "oblivion magic render: spawned projectile NIF {} (id={})",
            msg.nif_path, msg.projectile_id
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn consume_impact_events(
    mut commands: Commands,
    mut impacts: MessageReader<OblivionMagicImpactEvent>,
    mut models: ModelCtx,
    mut active: ResMut<ActiveOblivionProjectiles>,
    world_root: Query<Entity, With<WorldRoot>>,
    mut stats: ResMut<OblivionMagicRenderStats>,
) {
    let root = world_root.iter().next();
    for msg in impacts.read() {
        if let Some(proj) = active.take_matching(msg.spell_id, msg.position) {
            commands.entity(proj.entity).try_despawn();
        }

        if !msg.nif_path.is_empty() {
            if let Some(pm) = models.model(&msg.nif_path) {
                let place = place_transform(msg.position, Quat::IDENTITY, root.is_some());
                let flash_e = spawn_prepared_model(&mut commands, root, &pm, place);
                commands.entity(flash_e).insert(MagicFlash {
                    remaining_secs: IMPACT_FLASH_DURATION_SECS,
                });
            } else {
                debug!(
                    "oblivion magic render: impact NIF '{}' unavailable; light pulse only",
                    msg.nif_path
                );
            }
        }

        spawn_light_pulse(
            &mut commands,
            root,
            msg.position,
            school_light_color(msg.school, Some(msg.effect_sig)),
            school_brightness(msg.school) * 1.4,
            360.0,
            IMPACT_FLASH_DURATION_SECS,
        );
        stats.impacts_rendered = stats.impacts_rendered.saturating_add(1);
        info!(
            "oblivion magic render: impact spell 0x{:08X} ({:?}) NIF {} at ({:.1}, {:.1}, {:.1})",
            msg.spell_id.0, msg.school, msg.nif_path, msg.position[0], msg.position[1], msg.position[2]
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn consume_summon_spawns(
    mut commands: Commands,
    mut spawns: MessageReader<OblivionSummonSpawnRequest>,
    mut active: ResMut<ActiveOblivionSummons>,
    actor_world: Option<Res<ActorWorld>>,
    mut actor_parts: Option<ResMut<ActorParts>>,
    mut models: ModelCtx,
    player: Option<Res<Player>>,
    world_root: Query<Entity, With<WorldRoot>>,
    mut stats: ResMut<OblivionMagicRenderStats>,
) {
    let root = world_root.iter().next();
    let in_world_root = root.is_some();
    for msg in spawns.read() {
        let key: SummonKey = (msg.caster, msg.source_spell, msg.target_form_id);
        if let Some(prev) = active.remove(&key) {
            commands.entity(prev).try_despawn();
        }

        let (spawn_pos, heading) = player.as_deref().map_or(([0.0; 3], 0.0), |p| {
            (summon_spawn_position(p.feet, p.heading), p.heading)
        });
        let rot = Quat::from_rotation_z(-heading);
        let place = place_transform(spawn_pos, rot, in_world_root);

        let mut spawned_entity: Option<Entity> = None;
        let idle_candidate = pick_idle_clip_path(&msg.kf_clips, &msg.anim_folder, &msg.nif_path);

        // Primary path: full creature or NPC skeleton rig with real NIF parts and looping `.kf` idle.
        if let (Some(aw), Some(parts)) = (actor_world.as_deref(), actor_parts.as_deref_mut()) {
            let mut ctx = ActorCtx { cache: parts, models: &mut models };
            if msg.target_kind == SummonTargetKind::Npc {
                if let Ok(app) = aw.resolve(msg.target_form_id.0, msg.target_form_id.0) {
                    if let Some(skel) = ctx.skeleton(&app.skeleton) {
                        let mut astats = ActorStats::default();
                        let (_, uses): (Vec<usize>, Vec<PartUse>) =
                            part_uses(&app, aw, &mut ctx, &mut astats).into_iter().unzip();
                        let scale = (app.race_height * app.height) as f32;
                        let mut scaled_place = place;
                        scaled_place.scale = Vec3::splat(scale.max(0.1));
                        let parent_e = root.unwrap_or_else(|| {
                            commands.spawn((Transform::IDENTITY, Visibility::Inherited)).id()
                        });
                        let spawned = spawn_actor(&mut commands, parent_e, scaled_place, &skel, &uses);
                        if let Some(ref clip_path) = idle_candidate {
                            if let Some(clip) = ctx.clip(clip_path) {
                                let duration = (clip.length() / clip.frequency.max(1e-6)).max(0.1);
                                let bound = Arc::new(bind_clip(&skel, clip));
                                let mut bp = blend_player(&spawned, &skel);
                                bp.layers[0] = Some(Layer { clip: bound, phase: 0.0, weight: 1.0 });
                                commands.entity(spawned.root).insert((bp, SummonIdleAnim { duration_secs: duration }));
                            }
                        }
                        spawned_entity = Some(spawned.root);
                    }
                }
            } else if let Ok(c) = aw.resolve_creature(msg.target_form_id.0, msg.target_form_id.0) {
                if let Some(skel) = ctx.skeleton(&c.skeleton) {
                    let mut uses = Vec::with_capacity(c.parts.len());
                    for p in &c.parts {
                        if let Some(part) = ctx.part(&p.model) {
                            let materials = part.shapes.iter().map(|s| s.material.clone()).collect();
                            let meshes = vec![None; part.shapes.len()];
                            uses.push(PartUse {
                                meshes,
                                part,
                                materials,
                                layers: Vec::new(),
                                hidden_shapes: Vec::new(),
                                by_ancestor: true,
                                no_shadow: false,
                            });
                        }
                    }
                    let mut scaled_place = place;
                    scaled_place.scale = Vec3::splat((c.base_scale as f32).max(0.1));
                    let parent_e = root.unwrap_or_else(|| {
                        commands.spawn((Transform::IDENTITY, Visibility::Inherited)).id()
                    });
                    let spawned = spawn_actor(&mut commands, parent_e, scaled_place, &skel, &uses);
                    if let Some(ref clip_path) = idle_candidate {
                        if let Some(clip) = ctx.clip(clip_path) {
                            let duration = (clip.length() / clip.frequency.max(1e-6)).max(0.1);
                            let bound = Arc::new(bind_clip(&skel, clip));
                            let mut bp = blend_player(&spawned, &skel);
                            bp.layers[0] = Some(Layer { clip: bound, phase: 0.0, weight: 1.0 });
                            commands.entity(spawned.root).insert((bp, SummonIdleAnim { duration_secs: duration }));
                        }
                    }
                    spawned_entity = Some(spawned.root);
                }
            }
        }

        // Fallback: load the exact real NIF from `msg.nif_path` (no fake primitives).
        let entity = if let Some(e) = spawned_entity {
            e
        } else if !msg.nif_path.is_empty() {
            if let Some(pm) = models.model(&msg.nif_path) {
                spawn_prepared_model(&mut commands, root, &pm, place)
            } else {
                info!(
                    "oblivion magic render: summon {} NIF '{}' unavailable; spawning burst light only",
                    msg.target_edid, msg.nif_path
                );
                let mut ec = commands.spawn((place, Visibility::Inherited));
                if let Some(r) = root {
                    ec.insert(ChildOf(r));
                }
                ec.id()
            }
        } else {
            let mut ec = commands.spawn((place, Visibility::Inherited));
            if let Some(r) = root {
                ec.insert(ChildOf(r));
            }
            ec.id()
        };

        commands.entity(entity).insert(Name::new(format!("Summon {}", msg.target_edid)));
        spawn_light_pulse(
            &mut commands,
            root,
            spawn_pos,
            school_light_color(MagicSchool::Conjuration, None),
            school_brightness(MagicSchool::Conjuration) * 1.5,
            380.0,
            SUMMON_BURST_DURATION_SECS,
        );

        active.insert(
            key,
            ActiveSummonEntry {
                entity,
                target_edid: msg.target_edid.clone(),
                nif_path: msg.nif_path.clone(),
                clip_count: msg.kf_clips.len(),
                remaining_secs: msg.duration_secs.max(1.0),
            },
        );
        stats.summons_spawned = stats.summons_spawned.saturating_add(1);
        info!(
            "oblivion magic render: spawned summon {} NIF {} (clips={})",
            msg.target_edid,
            msg.nif_path,
            msg.kf_clips.len()
        );
    }
}

fn consume_summon_despawns(
    mut commands: Commands,
    mut despawns: MessageReader<OblivionSummonDespawnRequest>,
    mut active: ResMut<ActiveOblivionSummons>,
    mut stats: ResMut<OblivionMagicRenderStats>,
) {
    for msg in despawns.read() {
        let key: SummonKey = (msg.caster, msg.source_spell, msg.target_form_id);
        let entity = active
            .remove(&key)
            .map(|e| vec![e])
            .unwrap_or_else(|| active.remove_by_spell(msg.caster, msg.source_spell));
        for e in entity {
            commands.entity(e).try_despawn();
            stats.summons_despawned = stats.summons_despawned.saturating_add(1);
        }
        info!(
            "oblivion magic render: despawned summon 0x{:08X} (spell=0x{:08X}, recast={})",
            msg.target_form_id.0, msg.source_spell.0, msg.replaced_by_recast
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn consume_bound_equips(
    mut commands: Commands,
    mut equips: MessageReader<OblivionBoundEquipRequest>,
    mut active: ResMut<ActiveOblivionBoundGear>,
    mut models: ModelCtx,
    player: Option<Res<Player>>,
    world_root: Query<Entity, With<WorldRoot>>,
    mut stats: ResMut<OblivionMagicRenderStats>,
) {
    let root = world_root.iter().next();
    let in_world_root = root.is_some();
    for msg in equips.read() {
        let key: BoundGearKey = (msg.caster, msg.slot);
        if let Some(prev) = active.remove(&key) {
            commands.entity(prev).try_despawn();
        }

        let place = player.as_deref().map_or(Transform::IDENTITY, |p| {
            let eye = p.eye();
            let fwd = p.look_dir();
            let pos = [eye[0] + fwd[0] * 24.0, eye[1] + fwd[1] * 24.0, eye[2] - 12.0];
            place_transform(pos, Quat::from_rotation_z(-p.heading), in_world_root)
        });

        let mut bound_entity: Option<Entity> = None;
        for nif in &msg.nif_paths {
            if nif.is_empty() {
                continue;
            }
            if let Some(pm) = models.model(nif) {
                let e = spawn_prepared_model(&mut commands, root, &pm, place);
                commands.entity(e).insert((
                    Name::new(format!("Bound {}", msg.item_edid)),
                    BoundGearVisual { slot: msg.slot, in_world_root },
                )).with_child((
                    PointLight {
                        color: crate::lights::display_color(school_light_color(MagicSchool::Conjuration, None)),
                        intensity: crate::lights::lumens(0.55, crate::sky::light_unit()),
                        range: 160.0,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::IDENTITY,
                ));
                bound_entity = Some(e);
                break;
            }
        }

        active.insert(
            key,
            ActiveBoundGearEntry {
                entity: bound_entity,
                source_spell: msg.source_spell,
                item_form_id: msg.item_form_id,
                item_edid: msg.item_edid.clone(),
                nif_paths: msg.nif_paths.clone(),
                remaining_secs: msg.duration_secs.max(1.0),
            },
        );
        stats.bound_equipped = stats.bound_equipped.saturating_add(1);
        info!(
            "oblivion magic render: equipped bound {} ({:?}) NIFs={:?}",
            msg.item_edid, msg.slot, msg.nif_paths
        );
    }
}

fn consume_bound_expires(
    mut commands: Commands,
    mut expires: MessageReader<OblivionBoundExpireRequest>,
    mut active: ResMut<ActiveOblivionBoundGear>,
    mut stats: ResMut<OblivionMagicRenderStats>,
) {
    for msg in expires.read() {
        let key: BoundGearKey = (msg.caster, msg.slot);
        if let Some(entity) = active.remove(&key) {
            commands.entity(entity).try_despawn();
        }
        stats.bound_expired = stats.bound_expired.saturating_add(1);
        info!(
            "oblivion magic render: expired bound 0x{:08X} ({:?}, spell=0x{:08X})",
            msg.item_form_id.0, msg.slot, msg.source_spell.0
        );
    }
}

fn consume_magic_sfx_requests(
    mut requests: MessageReader<OblivionMagicSfxRequest>,
    mut path_sounds: MessageWriter<PlaySoundPath>,
    mut stats: ResMut<OblivionMagicRenderStats>,
) {
    for msg in requests.read() {
        if msg.path.trim().is_empty() {
            continue;
        }
        path_sounds.write(PlaySoundPath {
            path: msg.path.clone(),
            at: msg.at,
        });
        stats.sfx_forwarded = stats.sfx_forwarded.saturating_add(1);
        debug!("oblivion magic render: sfx {:?} -> {}", msg.kind, msg.path);
    }
}

fn collect_descendant_entities(root: Entity, children_q: &Query<&Children>, out: &mut Vec<Entity>) {
    let mut stack = vec![root];
    while let Some(curr) = stack.pop() {
        out.push(curr);
        if let Ok(children) = children_q.get(curr) {
            for child in children.iter() {
                stack.push(child);
            }
        }
    }
}

fn restore_efsh_entry(
    entry: ActiveEfshEntry,
    mat_q: &mut Query<&mut MeshMaterial3d<NifMaterial>>,
) {
    for (entity, original) in entry.restored_handles {
        if let Ok(mut mat) = mat_q.get_mut(entity) {
            mat.0 = original;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn consume_efsh_requests(
    mut requests: MessageReader<OblivionEfshVisualRequest>,
    mut overlays: ResMut<ActiveOblivionEfshOverlays>,
    rigs: Query<(Entity, &ActorRig)>,
    children_q: Query<&Children>,
    mut mat_q: Query<&mut MeshMaterial3d<NifMaterial>>,
    mut materials: Option<ResMut<Assets<NifMaterial>>>,
    mut stats: ResMut<OblivionMagicRenderStats>,
) {
    for msg in requests.read() {
        if let Some(prev) = overlays.by_target.remove(&msg.target) {
            restore_efsh_entry(prev, &mut mat_q);
        }

        let mut restored_handles = Vec::new();
        if let Some(mats) = materials.as_deref_mut() {
            if let Some((rig_entity, _)) = rigs.iter().find(|(_, r)| r.reference == msg.target.0) {
                let mut descendants = Vec::new();
                collect_descendant_entities(rig_entity, &children_q, &mut descendants);
                for desc in descendants {
                    if let Ok(mut mat_comp) = mat_q.get_mut(desc) {
                        let original = mat_comp.0.clone();
                        if let Some(base_mat) = mats.get(&original) {
                            let tinted = efsh_tinted_material(base_mat, msg.fill_color, msg.edge_color);
                            mat_comp.0 = mats.add(tinted);
                            restored_handles.push((desc, original));
                        }
                    }
                }
            }
        }

        overlays.by_target.insert(
            msg.target,
            ActiveEfshEntry {
                target: msg.target,
                shader_id: msg.shader_id,
                fill_texture: msg.fill_texture.clone(),
                edge_texture: msg.edge_texture.clone(),
                fill_color: msg.fill_color,
                edge_color: msg.edge_color,
                remaining_secs: msg.duration_secs.max(0.1),
                restored_handles,
            },
        );
        stats.efsh_applied = stats.efsh_applied.saturating_add(1);
    }
}

// ============================================================================
// Per-Frame Update Systems
// ============================================================================

fn tick_efsh_overlays(
    time: Res<Time>,
    mut overlays: ResMut<ActiveOblivionEfshOverlays>,
    mut mat_q: Query<&mut MeshMaterial3d<NifMaterial>>,
) {
    let expired = overlays.step(time.delta_secs());
    for entry in expired {
        restore_efsh_entry(entry, &mut mat_q);
    }
}

fn step_rendered_projectiles(
    mut commands: Commands,
    time: Res<Time>,
    mut active: ResMut<ActiveOblivionProjectiles>,
    mut transforms: Query<&mut Transform, With<OblivionMagicProjectileEntity>>,
) {
    let expired = active.step(time.delta_secs());
    for e in expired {
        commands.entity(e).try_despawn();
    }
    for entry in &active.entries {
        if let Ok(mut tr) = transforms.get_mut(entry.entity) {
            if entry.in_world_root {
                tr.translation = Vec3::from_array(entry.position);
                tr.rotation = projectile_rotation_game(entry.velocity);
            } else {
                tr.translation = space::to_bevy(entry.position);
                tr.rotation = projectile_rotation_bevy(entry.velocity);
            }
        }
    }
}

fn step_magic_flashes_and_lights(
    mut commands: Commands,
    time: Res<Time>,
    mut flashes: Query<(Entity, &mut MagicFlash)>,
    mut pulses: Query<(Entity, &mut MagicLightPulse, &mut PointLight)>,
) {
    let dt = time.delta_secs();
    for (e, mut flash) in &mut flashes {
        flash.remaining_secs -= dt;
        if flash.remaining_secs <= 0.0 {
            commands.entity(e).try_despawn();
        }
    }
    for (e, mut pulse, mut light) in &mut pulses {
        pulse.age_secs += dt;
        if pulse.age_secs >= pulse.duration_secs {
            commands.entity(e).try_despawn();
        } else {
            let frac = 1.0 - (pulse.age_secs / pulse.duration_secs).clamp(0.0, 1.0);
            light.intensity = pulse.full_intensity * frac * frac;
        }
    }
}

fn step_summon_animations(
    time: Res<Time>,
    mut summons: Query<(&SummonIdleAnim, &mut BlendPlayer)>,
    mut transforms: Query<&mut Transform>,
    mut scratch: Local<Vec<(usize, Transform)>>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 || !dt.is_finite() {
        return;
    }
    for (anim, mut player) in &mut summons {
        if let Some(layer) = player.layers[0].as_mut() {
            layer.phase = (layer.phase + dt / anim.duration_secs.max(0.1)).rem_euclid(1.0);
        }
        player.pose(&mut scratch, &mut transforms);
    }
}

fn sync_bound_gear_transforms(
    player: Option<Res<Player>>,
    mut gear: Query<(&BoundGearVisual, &mut Transform)>,
) {
    let Some(p) = player.as_deref() else { return };
    let eye = p.eye();
    let fwd = p.look_dir();
    let right = [fwd[1], -fwd[0], 0.0];
    for (visual, mut tr) in &mut gear {
        let side = match visual.slot {
            BoundSlot::Weapon => 16.0,
            BoundSlot::Shield => -16.0,
            _ => 0.0,
        };
        let pos = [
            eye[0] + fwd[0] * 26.0 + right[0] * side,
            eye[1] + fwd[1] * 26.0 + right[1] * side,
            eye[2] - 10.0,
        ];
        *tr = place_transform(pos, Quat::from_rotation_z(-p.heading), visual.in_world_root);
    }
}

// ============================================================================
// Unit Tests (zero GPU dependency; cargo nextest safe)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn school_colors_and_brightness_cover_all_schools_and_destruction_elements() {
        let fire = school_light_color(MagicSchool::Destruction, Some(*b"FIDG"));
        let frost = school_light_color(MagicSchool::Destruction, Some(*b"FRDG"));
        let shock = school_light_color(MagicSchool::Destruction, Some(*b"SHDG"));
        assert!(fire[0] > fire[2], "fire must be warmer than blue");
        assert!(frost[2] > frost[0], "frost must be cooler than red");
        assert!(shock[2] > shock[0], "shock must be blue-white");
        for school in [
            MagicSchool::Alteration,
            MagicSchool::Conjuration,
            MagicSchool::Destruction,
            MagicSchool::Illusion,
            MagicSchool::Mysticism,
            MagicSchool::Restoration,
        ] {
            let rgb = school_light_color(school, None);
            assert!(rgb.iter().all(|&c| (0.0..=1.0).contains(&c)));
            assert!(school_brightness(school) > 0.0);
        }
    }

    #[test]
    fn projectile_tracking_steps_evicts_at_cap_and_expires() {
        let mut active = ActiveOblivionProjectiles::default();
        let e1 = Entity::from_raw_u32(1).expect("valid entity");
        assert!(active
            .push(ActiveProjectileEntry {
                projectile_id: 1,
                spell_id: FormId(0x100),
                entity: e1,
                nif_path: VERIFIED_FIREBALL_NIF.to_owned(),
                position: [0.0, 0.0, 0.0],
                velocity: [100.0, 200.0, 0.0],
                age_secs: 0.0,
                in_world_root: true,
            })
            .is_none());

        let expired = active.step(0.5);
        assert!(expired.is_empty());
        assert_eq!(active.entries[0].position, [50.0, 100.0, 0.0]);

        let matched = active.take_matching(FormId(0x100), [55.0, 105.0, 0.0]);
        assert_eq!(matched.map(|m| m.entity), Some(e1));
        assert!(active.entries.is_empty());

        for i in 0..(MAX_ACTIVE_PROJECTILES + 2) {
            let e = Entity::from_raw_u32((i + 10) as u32).expect("valid entity");
            let evicted = active.push(ActiveProjectileEntry {
                projectile_id: i as u64,
                spell_id: FormId(0x200),
                entity: e,
                nif_path: VERIFIED_FIREBALL_NIF.to_owned(),
                position: [0.0; 3],
                velocity: [0.0, 10.0, 0.0],
                age_secs: 0.0,
                in_world_root: true,
            });
            if i >= MAX_ACTIVE_PROJECTILES {
                assert!(evicted.is_some());
            } else {
                assert!(evicted.is_none());
            }
        }
        assert_eq!(active.entries.len(), MAX_ACTIVE_PROJECTILES);

        let expired = active.step(MAX_RENDER_PROJECTILE_LIFETIME_SECS + 0.1);
        assert_eq!(expired.len(), MAX_ACTIVE_PROJECTILES);
        assert!(active.entries.is_empty());
    }

    #[test]
    fn summon_and_bound_gear_maps_replace_and_clean_up() {
        let mut summons = ActiveOblivionSummons::default();
        let e_old = Entity::from_raw_u32(1).expect("valid entity");
        let e_new = Entity::from_raw_u32(2).expect("valid entity");
        let key: SummonKey = (FormId(0x14), FormId(0x201), VERIFIED_SUMMON_SKELETON_CREA_ID);

        assert!(summons
            .insert(
                key,
                ActiveSummonEntry {
                    entity: e_old,
                    target_edid: "SummonSkeleton1".to_owned(),
                    nif_path: VERIFIED_SKELETON_NIF.to_owned(),
                    clip_count: 85,
                    remaining_secs: 30.0,
                },
            )
            .is_none());
        assert_eq!(
            summons.insert(
                key,
                ActiveSummonEntry {
                    entity: e_new,
                    target_edid: "SummonSkeleton1".to_owned(),
                    nif_path: VERIFIED_SKELETON_NIF.to_owned(),
                    clip_count: 85,
                    remaining_secs: 60.0,
                },
            ),
            Some(e_old)
        );
        assert_eq!(summons.remove(&key), Some(e_new));
        assert!(summons.entries.is_empty());

        let mut gear = ActiveOblivionBoundGear::default();
        let g1 = Entity::from_raw_u32(3).expect("valid entity");
        let gkey: BoundGearKey = (FormId(0x14), BoundSlot::Weapon);
        assert!(gear
            .insert(
                gkey,
                ActiveBoundGearEntry {
                    entity: Some(g1),
                    source_spell: FormId(0x301),
                    item_form_id: FormId(0x0002_6273),
                    item_edid: "BoundSword".to_owned(),
                    nif_paths: vec![r"meshes\weapons\daedric\claymore.nif".to_owned()],
                    remaining_secs: 120.0,
                },
            )
            .is_none());
        assert_eq!(gear.remove(&gkey), Some(g1));
        assert!(gear.entries.is_empty());
    }

    #[test]
    fn efsh_overlay_expires_and_returns_restoration_handles() {
        let mut overlays = ActiveOblivionEfshOverlays::default();
        let mesh_e = Entity::from_raw_u32(7).expect("valid entity");
        overlays.by_target.insert(
            FormId(0x99),
            ActiveEfshEntry {
                target: FormId(0x99),
                shader_id: FormId(0x801),
                fill_texture: r"textures\effects\firefill.dds".to_owned(),
                edge_texture: r"textures\effects\fireedge.dds".to_owned(),
                fill_color: [255, 128, 32, 200],
                edge_color: [255, 220, 120, 255],
                remaining_secs: 0.5,
                restored_handles: vec![(mesh_e, Handle::default())],
            },
        );
        assert!(overlays.step(0.25).is_empty());
        let expired = overlays.step(0.30);
        assert_eq!(expired.len(), 1);
        assert_eq!(expired[0].restored_handles.len(), 1);
        assert_eq!(expired[0].restored_handles[0].0, mesh_e);
        assert!(overlays.by_target.is_empty());

        let base = NifMaterial::default();
        let tinted = efsh_tinted_material(&base, [255, 128, 32, 200], [255, 220, 120, 255]);
        assert!(tinted.base.emissive.red > base.base.emissive.red);
    }

    #[test]
    fn idle_clip_picker_and_summon_offset_behave_accurately() {
        let clips = vec![
            r"meshes\creatures\skeleton\idleanims\agony.kf".to_owned(),
            r"meshes\creatures\skeleton\idle.kf".to_owned(),
            r"meshes\creatures\skeleton\forward.kf".to_owned(),
        ];
        assert_eq!(
            pick_idle_clip_path(&clips, VERIFIED_SKELETON_ANIM_FOLDER, VERIFIED_SKELETON_NIF).as_deref(),
            Some(VERIFIED_SKELETON_IDLE_KF)
        );
        assert_eq!(
            pick_idle_clip_path(&[], VERIFIED_SKELETON_ANIM_FOLDER, VERIFIED_SKELETON_NIF).as_deref(),
            Some(VERIFIED_SKELETON_IDLE_KF)
        );
        let pos = summon_spawn_position([0.0, 0.0, 10.0], 0.0);
        assert!((pos[0] - SUMMON_RIGHT_OFFSET).abs() < 1e-4);
        assert!((pos[1] - SUMMON_FORWARD_OFFSET).abs() < 1e-4);
        assert!((pos[2] - 10.0).abs() < 1e-4);
    }
}
