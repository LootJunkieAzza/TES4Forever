//! Native Oblivion (TES4) 3D magic renderer, live casting bridge, AI summons,
//! bone-attached bound gear, and core 145 MGEF gameplay/visual consumers.
//!
//! Strictly gated on [`nvf_assets::data::oblivion_game`] so Fallout: New Vegas and TTW incur
//! zero runtime overhead and zero behavior change.
//! ZERO synthetic mesh primitives are ever created anywhere in this file.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use fnv_combat::oblivion::AnimPerspective;
use fnv_game::oblivion_magic::{
    armor_spell_effectiveness, BoundSlot, CastDelivery, EffectActorSnapshot, MagicAiEvent,
    MagicSchool, OblivionMagicData, SpellDef, SummonTargetKind, UNITS_PER_FOOT,
};
use fnv_phys::{Filter, Owner};
use fnv_sim::FormId;
use nvf_assets::actor::{bind_clip, blend_player, spawn_actor, ActorCtx, ActorParts, PartUse};
use nvf_assets::anim_play::{BlendPlayer, BoundClip, Layer};
use nvf_assets::model::{Billboard, ModelCtx, PreparedModel};
use nvf_assets::nif_material::NifMaterial;
use nvf_play::combat::ActorStrike;
use nvf_play::control::{PlayerControl, Pov};
use nvf_play::hitvol::HitVolumes;
use nvf_play::activate::HudMessage;
use nvf_play::oblivion_combat::{OblivionAnimRequest, OblivionCombatState};
use nvf_play::oblivion_magic::{
    cast_oblivion_spell, school_fail_sfx, MagicSfxKind, OblivionBoundEquipRequest,
    OblivionBoundExpireRequest, OblivionEfshVisualRequest, OblivionMagicActorEffects,
    OblivionMagicImpactEvent, OblivionMagicProjectileSpawn, OblivionMagicRuntime,
    OblivionMagicSfxRequest, OblivionSpellCastRequest, OblivionSummonDespawnRequest,
    OblivionSummonSpawnRequest, RuntimeCastError,
};
use nvf_play::phys::PhysState;
use nvf_play::pipboy::oblivion_menu::OblivionMenuState;
use nvf_play::player::{MoveIntent, Player};
use nvf_play::script::ScriptState;
use nvf_play::sfx::PlaySoundPath;
use nvf_play::{space, PlaySet, PlayState};

use crate::actors::{part_uses, ActorStats, ActorWorld};
use crate::limbs::ActorRig;
use crate::oblivion_ai::OblivionAiSystemState;
use crate::oblivion_combat_render::PendingOblivionCombatAnims;
use crate::oblivion_world::OblivionWaterEnvState;
use crate::player_body::PlayerBody;
use crate::world::WorldRoot;

/// Maximum lifetime (seconds) for a rendered flying spell projectile before auto-despawn.
pub const MAX_RENDER_PROJECTILE_LIFETIME_SECS: f32 = 10.0;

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

/// Summon AI combat & follow tuning constants (`M4`).
pub const SUMMON_AGGRO_RADIUS: f32 = 900.0;
pub const SUMMON_MELEE_REACH: f32 = 110.0;
pub const SUMMON_FOLLOW_DISTANCE: f32 = 115.0;
pub const SUMMON_MOVE_SPEED: f32 = 165.0;
pub const SUMMON_ATTACK_COOLDOWN_SECS: f32 = 1.25;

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

/// Returns preferred player skeleton bone candidates for attaching a `BoundSlot` (`M4`).
pub const fn bound_slot_bone_candidates(slot: BoundSlot) -> &'static [&'static str] {
    match slot {
        BoundSlot::Weapon => &["Weapon", "Bip01 R Hand"],
        BoundSlot::Shield => &["Shield", "Bip01 L Forearm"],
        BoundSlot::Helmet => &["Bip01 Head"],
        BoundSlot::Cuirass => &["Bip01 Spine2", "Bip01 Spine1"],
        BoundSlot::Gauntlets => &["Bip01 L Hand", "Bip01 R Hand"],
        BoundSlot::Greaves => &["Bip01 Pelvis", "Bip01 L Thigh"],
        BoundSlot::Boots => &["Bip01 L Foot", "Bip01 R Foot"],
    }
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

/// Picks the best `.kf` clip path matching `keyword` (e.g. `idle`, `forward`, `attack`)
/// for a summoned creature or NPC.
pub fn pick_clip_by_keyword(
    kf_clips: &[String],
    anim_folder: &str,
    nif_path: &str,
    keyword: &str,
) -> Option<String> {
    let exact_suffix = format!("\\{keyword}.kf");
    let exact_bare = format!("{keyword}.kf");
    if let Some(exact) = kf_clips.iter().find(|p| {
        let lower = p.replace('/', "\\").to_ascii_lowercase();
        lower.ends_with(&exact_suffix) || lower == exact_bare
    }) {
        return Some(exact.clone());
    }
    if let Some(root_match) = kf_clips.iter().find(|p| {
        let lower = p.replace('/', "\\").to_ascii_lowercase();
        !lower.contains("\\idleanims\\") && lower.contains(keyword) && lower.ends_with(".kf")
    }) {
        return Some(root_match.clone());
    }
    if let Some(any_match) = kf_clips.iter().find(|p| {
        let lower = p.replace('/', "\\").to_ascii_lowercase();
        lower.contains(keyword) && lower.ends_with(".kf")
    }) {
        return Some(any_match.clone());
    }
    if keyword == "idle" {
        let folder = anim_folder.trim().replace('/', "\\");
        if !folder.is_empty() {
            let norm = if folder.ends_with('\\') { folder } else { format!("{folder}\\") };
            return Some(format!("{norm}idle.kf"));
        }
        let nif_norm = nif_path.trim().replace('/', "\\");
        return nif_norm
            .rfind('\\')
            .map(|idx| format!("{}\\idle.kf", &nif_norm[..idx]));
    }
    None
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

/// Applies translucent alpha fade for `Invisibility` / `Chameleon` (`M3`).
pub fn stealth_cloak_material(base_mat: &NifMaterial, alpha: f32) -> NifMaterial {
    let mut out = base_mat.clone();
    let a = alpha.clamp(0.08, 1.0);
    let bc = out.base.base_color.to_linear();
    out.base.base_color = Color::LinearRgba(LinearRgba::new(bc.red, bc.green, bc.blue, a));
    out.base.alpha_mode = AlphaMode::Blend;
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
    pub entities: Vec<Entity>,
    pub remaining_secs: f32,
}

/// Resource tracking live Oblivion bound weapon and armor entities.
#[derive(Resource, Debug, Default)]
pub struct ActiveOblivionBoundGear {
    pub entries: BTreeMap<BoundGearKey, ActiveBoundGearEntry>,
}

impl ActiveOblivionBoundGear {
    /// Inserts or replaces a bound gear entry, returning any prior entities to despawn.
    pub fn insert(&mut self, key: BoundGearKey, entry: ActiveBoundGearEntry) -> Vec<Entity> {
        self.entries
            .insert(key, entry)
            .map(|prev| prev.entities)
            .unwrap_or_default()
    }

    /// Removes a bound gear entry matching `(caster, slot)` and returns its entities.
    pub fn remove(&mut self, key: &BoundGearKey) -> Vec<Entity> {
        self.entries
            .remove(key)
            .map(|entry| entry.entities)
            .unwrap_or_default()
    }
}

/// Active `EFSH` visual overlay record storing original handles for lossless restoration.
#[derive(Debug, Clone)]
pub struct ActiveEfshEntry {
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

/// Live Night-Eye state tracked for M3 (`NEYE`).
#[derive(Resource, Debug, Default)]
pub struct OblivionNightEyeState {
    pub active: bool,
    pub light_entity: Option<Entity>,
}

/// Live orbiting `Light` (`LGHT`) spell entity tracked for M3.
#[derive(Resource, Debug, Default)]
pub struct OblivionSpellLightState {
    pub light_entity: Option<Entity>,
    pub phase_secs: f32,
}

/// Live `Telekinesis` (`TELE`) extra grab reach exposed for activation (`M3`).
#[derive(Resource, Debug, Default)]
pub struct OblivionTelekinesisState {
    pub extra_reach_units: f32,
}

/// Tracks non-destructive player material alpha cloak for `Invisibility` / `Chameleon` (`M3`).
#[derive(Resource, Debug, Default)]
pub struct OblivionPlayerCloakState {
    pub applied_alpha: Option<f32>,
    pub restored_handles: Vec<(Entity, Handle<NifMaterial>)>,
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

/// Live AI-driven Conjuration summon state (`M4`: follows player, engages nearby hostiles,
/// plays idle/walk/attack `.kf` clips, attacks via `ActorStrike`, despawns cleanly on expiry).
#[derive(Component)]
struct ActiveSummonAi {
    key: SummonKey,
    caster: FormId,
    source_spell: FormId,
    target_form_id: FormId,
    position: [f32; 3],
    heading: f32,
    scale: f32,
    remaining_secs: f32,
    attack_cooldown: f32,
    attack_damage: f32,
    in_world_root: bool,
    idle_clip: Option<(Arc<BoundClip>, f32)>,
    walk_clip: Option<(Arc<BoundClip>, f32)>,
    attack_clip: Option<(Arc<BoundClip>, f32)>,
    active_mode: u8, // 0=idle, 1=walk, 2=attack
    attack_anim_secs: f32,
}

/// Fallback visual marker used only when a bound item spawns before `PlayerBody` is built.
#[derive(Component)]
struct BoundGearFallbackVisual {
    slot: BoundSlot,
    in_world_root: bool,
}

// ============================================================================
// Bevy Plugin & Schedule Registration
// ============================================================================

/// Plugin consuming all `nvf_play::oblivion_magic` messages, wiring real `C`/`Shift+C`
/// casting through [`cast_oblivion_spell`], driving live AI summons & bone-attached bound
/// gear, and applying core 145 MGEF visual/gameplay consumers.
pub struct OblivionMagicRenderPlugin;

impl Plugin for OblivionMagicRenderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveOblivionProjectiles>()
            .init_resource::<ActiveOblivionSummons>()
            .init_resource::<ActiveOblivionBoundGear>()
            .init_resource::<ActiveOblivionEfshOverlays>()
            .init_resource::<OblivionNightEyeState>()
            .init_resource::<OblivionSpellLightState>()
            .init_resource::<OblivionTelekinesisState>()
            .init_resource::<OblivionPlayerCloakState>()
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
                    step_live_summon_ai,
                    sync_bound_gear_fallback_transforms,
                    sync_oblivion_mgef_world_effects,
                )
                    .chain()
                    .after(consume_bound_expires)
                    .run_if(nvf_assets::data::oblivion_game),
            );
    }
}

// ============================================================================
// M1: Live `C` / `Shift+C` Casting via Real `cast_oblivion_spell`
// ============================================================================

fn select_live_spell(
    data: &OblivionMagicData,
    selected_id: Option<FormId>,
    shift_summon: bool,
) -> Option<&SpellDef> {
    if shift_summon {
        return data
            .spells
            .values()
            .filter(|s| {
                s.effects.iter().any(|e| {
                    fnv_game::oblivion_magic::MgefKind::from_sig(e.effect_sig)
                        .is_some_and(fnv_game::oblivion_magic::MgefKind::is_summon)
                        && &e.effect_sig == b"ZSKE"
                })
            })
            .min_by_key(|s| (s.cost, s.form_id.0))
            .or_else(|| {
                data.spells
                    .values()
                    .filter(|s| {
                        s.effects.iter().any(|e| {
                            fnv_game::oblivion_magic::MgefKind::from_sig(e.effect_sig)
                                .is_some_and(fnv_game::oblivion_magic::MgefKind::is_summon)
                        })
                    })
                    .min_by_key(|s| (s.cost, s.form_id.0))
            });
    }
    if let Some(id) = selected_id {
        if let Some(sp) = data.spells.get(&id) {
            return Some(sp);
        }
    }
    // Prefer a starter OnTarget Fire spell (Flare / Fireball) from Oblivion.esm when none is
    // selected so live `C` launches a visible projectile, falling back to Heal Minor Wounds.
    data.spells
        .values()
        .find(|s| s.edid.eq_ignore_ascii_case("StandardFireDamageTarget1Novice"))
        .or_else(|| {
            data.spells.values().find(|s| {
                s.effects
                    .iter()
                    .any(|e| e.delivery == CastDelivery::OnTarget && &e.effect_sig == b"FIDG")
            })
        })
        .or_else(|| {
            data.spells
                .values()
                .find(|s| s.edid.eq_ignore_ascii_case("StandardRestoreHealth1Novice"))
        })
        .or_else(|| data.spells.values().next())
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn live_cast_and_summon_hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    (console, player, control, menu_state): (
        Option<Res<nvf_play::console::Console>>,
        Option<Res<Player>>,
        Option<Res<PlayerControl>>,
        Option<Res<OblivionMenuState>>,
    ),
    (mut runtime, combat_state, mut phys, mut script, mut hud, game_data): (
        Option<ResMut<OblivionMagicRuntime>>,
        Option<Res<OblivionCombatState>>,
        Option<ResMut<PhysState>>,
        Option<ResMut<ScriptState>>,
        Option<ResMut<HudMessage>>,
        Option<Res<nvf_assets::GameData>>,
    ),
    (mut casts, mut projectiles, mut impacts, mut efsh_out): (
        MessageWriter<OblivionSpellCastRequest>,
        MessageWriter<OblivionMagicProjectileSpawn>,
        MessageWriter<OblivionMagicImpactEvent>,
        MessageWriter<OblivionEfshVisualRequest>,
    ),
    (mut summons, mut summon_despawns, mut bound_equips, mut sfx): (
        MessageWriter<OblivionSummonSpawnRequest>,
        MessageWriter<OblivionSummonDespawnRequest>,
        MessageWriter<OblivionBoundEquipRequest>,
        MessageWriter<OblivionMagicSfxRequest>,
    ),
) {
    if console.is_some_and(|c| c.open) || !keys.just_pressed(KeyCode::KeyC) {
        return;
    }
    let (Some(player), Some(rt_res)) = (player, runtime.as_deref_mut()) else {
        return;
    };
    if rt_res.state.paralyzed {
        return;
    }
    let Some(data) = rt_res.data.clone() else {
        return;
    };
    let shift_held = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let selected_id = menu_state.as_deref().and_then(|m| m.active_spell);
    let Some(spell) = select_live_spell(&data, selected_id, shift_held).cloned() else {
        return;
    };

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

    // GAP-01 + GAP-11: Compute true Armor Spell Effectiveness (80-95%, shield with 2H/Bow/Unarmed exempt!).
    let effectiveness = combat_state.as_deref().map_or(1.0, |cs| {
        let (wears_heavy, wears_light) = cs.armor_classes_for_spell_effectiveness();
        armor_spell_effectiveness(
            wears_heavy,
            wears_light,
            cs.skills.heavy_armor,
            cs.skills.light_armor,
        )
    });

    // For OnTouch spells, raycast 128u ahead to locate a real target actor!
    let has_touch = spell.effects.iter().any(|e| e.delivery == CastDelivery::OnTouch);
    let direct_target = if has_touch {
        phys.as_deref_mut()
            .and_then(|p| p.ray(eye, look_dir, fnv_game::oblivion_magic::DEFAULT_TOUCH_REACH, Filter::default()))
            .and_then(|hit| match hit.owner {
                Owner::Actor { form_id, .. } if form_id != FormId::PLAYER_REF.0 => {
                    Some(EffectActorSnapshot { form_id: FormId(form_id), ..Default::default() })
                }
                _ => None,
            })
    } else {
        None
    };

    let Some(character) = script
        .as_deref_mut()
        .and_then(|s| s.rt.as_mut())
        .and_then(|rt| rt.game.player.oblivion.as_mut())
    else {
        return;
    };

    let vfs = game_data.as_deref().map(|gd| gd.vfs.as_ref());
    let magicka_before = character.magicka;
    let magicka_max = character.max_magicka();
    match cast_oblivion_spell(
        rt_res,
        character,
        &spell,
        perspective,
        origin,
        look_dir,
        effectiveness,
        direct_target.as_ref(),
        vfs,
        0.99,
        0.99,
    ) {
        Ok((_outcome, events)) => {
            info!(
                "oblivion magic render: live cast {} (0x{:08X}) magicka {:.1} -> {:.1} / {:.1}",
                spell.edid, spell.form_id.0, magicka_before, character.magicka, magicka_max
            );
            for ev in events.cast_requests {
                casts.write(ev);
            }
            for ev in events.projectile_spawns {
                projectiles.write(ev);
            }
            for ev in events.impacts {
                impacts.write(ev);
            }
            for ev in events.efsh_requests {
                efsh_out.write(ev);
            }
            for ev in events.summon_spawns {
                summons.write(ev);
            }
            for ev in events.summon_despawns {
                summon_despawns.write(ev);
            }
            for ev in events.bound_equips {
                bound_equips.write(ev);
            }
            for ev in events.sfx_requests {
                sfx.write(ev);
            }
        }
        Err(err) => {
            info!(
                "oblivion magic render: live cast {} (0x{:08X}) blocked: {:?}",
                spell.edid, spell.form_id.0, err
            );
            let school = spell
                .effects
                .first()
                .and_then(|e| data.effect_by_sig(e.effect_sig))
                .map_or(MagicSchool::Destruction, |m| m.school);
            sfx.write(OblivionMagicSfxRequest {
                kind: MagicSfxKind::Fail,
                path: school_fail_sfx(school).to_owned(),
                at: Some(eye),
            });
            if let Some(h) = hud.as_deref_mut() {
                match err {
                    RuntimeCastError::Silenced => {
                        h.show("You are silenced and cannot cast spells.".to_string())
                    }
                    RuntimeCastError::PowerOnCooldown => {
                        h.show("Greater Powers can only be cast once per day.".to_string())
                    }
                    RuntimeCastError::Cast(fnv_game::oblivion_magic::CastError::MasteryTooLow {
                        required,
                        ..
                    }) => h.show(format!("Your skill level is too low ({required:?} required).")),
                    RuntimeCastError::Cast(
                        fnv_game::oblivion_magic::CastError::InsufficientMagicka { .. },
                    ) => h.show("Not enough Magicka.".to_string()),
                    _ => {}
                }
            }
        }
    }
}

// ============================================================================
// Message Consumers (8 + 1)
// ============================================================================

fn spawn_prepared_model(
    commands: &mut Commands,
    parent: Option<Entity>,
    pm: &PreparedModel,
    place: Transform,
    particle_nif_path: Option<&str>,
    materials: Option<&mut Assets<NifMaterial>>,
    emissive_boost: Option<[f32; 3]>,
) -> Entity {
    let mut ecmd = commands.spawn((place, Visibility::Inherited));
    if let Some(p) = parent {
        ecmd.insert(ChildOf(p));
    }
    if pm.particles {
        if let Some(path) = particle_nif_path {
            ecmd.insert(crate::particles::ModelEmitter::new(path));
        }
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
    let mut mats = materials;
    for s in &pm.shapes {
        let mat_handle = if let (Some(rgb), Some(mat_assets)) = (emissive_boost, mats.as_deref_mut()) {
            if let Some(base) = mat_assets.get(&s.material).cloned() {
                let mut boosted = base;
                boosted.base.emissive = LinearRgba::rgb(rgb[0] * 4.5, rgb[1] * 4.5, rgb[2] * 4.5);
                mat_assets.add(boosted)
            } else {
                s.material.clone()
            }
        } else {
            s.material.clone()
        };
        let shape_e = commands
            .spawn((
                Mesh3d(s.mesh.clone()),
                MeshMaterial3d(mat_handle),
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

/// M6: Queues the spellcasting `.kf` clip (`castself.kf` / `casttouch.kf` / `casttarget.kf` /
/// `onehandcast*.kf`) onto [`PendingOblivionCombatAnims`] for live playback on the player rig
/// AND spawns the hand-cast `PointLight` pulse.
fn consume_cast_requests(
    mut commands: Commands,
    mut casts: MessageReader<OblivionSpellCastRequest>,
    player: Option<Res<Player>>,
    mut pending_anims: Option<ResMut<PendingOblivionCombatAnims>>,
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
        if let Some(queue) = pending_anims.as_deref_mut() {
            queue.push(OblivionAnimRequest {
                perspective: msg.perspective,
                clip_path: msg.clip_path,
                looping: false,
            });
        }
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

        let rgb = school_light_color(msg.school, Some(msg.effect_sig));
        let entity = if !msg.nif_path.is_empty() {
            if let Some(pm) = models.model(&msg.nif_path) {
                info!(
                    "oblivion magic render: spawned projectile NIF {} (id={}, particles={}, shapes={})",
                    msg.nif_path,
                    msg.projectile_id,
                    pm.particles,
                    pm.shapes.len()
                );
                spawn_prepared_model(
                    &mut commands,
                    root,
                    &pm,
                    place,
                    Some(&msg.nif_path),
                    Some(&mut models.materials),
                    Some(rgb),
                )
            } else {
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

        let intensity = crate::lights::lumens(school_brightness(msg.school) * 2.0, crate::sky::light_unit());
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
            position: msg.origin,
            velocity: msg.velocity,
            age_secs: 0.0,
            in_world_root,
        }) {
            commands.entity(evicted).try_despawn();
        }
        stats.projectiles_spawned = stats.projectiles_spawned.saturating_add(1);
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
                let flash_e = spawn_prepared_model(
                    &mut commands,
                    root,
                    &pm,
                    place,
                    Some(&msg.nif_path),
                    None,
                    None,
                );
                commands.entity(flash_e).insert(MagicFlash {
                    remaining_secs: IMPACT_FLASH_DURATION_SECS,
                });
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
    }
}

fn load_bound_clip(
    ctx: &mut ActorCtx<'_, '_>,
    skel: &nvf_assets::actor::PreparedSkeleton,
    path: Option<&str>,
) -> Option<(Arc<BoundClip>, f32)> {
    let clip = ctx.clip(path?)?;
    let dur = (clip.length() / clip.frequency.max(1e-6)).max(0.15);
    Some((Arc::new(bind_clip(skel, clip)), dur))
}

/// M4: Spawns real animated `CREA`/`NPC_` summons equipped with [`ActiveSummonAi`]
/// (follows player, engages hostile living actors, attacks via `ActorStrike`, and
/// despawns cleanly with Conjuration flash on timer expiry!).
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
            (summon_spawn_position(p.feet, p.heading), p.heading + std::f32::consts::PI)
        });
        let rot = Quat::from_rotation_z(-heading);
        let place = place_transform(spawn_pos, rot, in_world_root);
        info!(
            "oblivion magic render: spawned summon {} NIF {} (clips={})",
            msg.target_edid,
            msg.nif_path,
            msg.kf_clips.len()
        );

        let mut spawned_entity: Option<Entity> = None;
        let mut rig_scale = 1.0f32;
        let mut idle_clip = None;
        let mut walk_clip = None;
        let mut attack_clip = None;

        let idle_path = pick_clip_by_keyword(&msg.kf_clips, &msg.anim_folder, &msg.nif_path, "idle");
        let walk_path = pick_clip_by_keyword(&msg.kf_clips, &msg.anim_folder, &msg.nif_path, "forward")
            .or_else(|| pick_clip_by_keyword(&msg.kf_clips, &msg.anim_folder, &msg.nif_path, "walk"));
        let attack_path = pick_clip_by_keyword(&msg.kf_clips, &msg.anim_folder, &msg.nif_path, "attack");

        if let (Some(aw), Some(parts)) = (actor_world.as_deref(), actor_parts.as_deref_mut()) {
            let mut ctx = ActorCtx { cache: parts, models: &mut models };
            if msg.target_kind == SummonTargetKind::Npc {
                if let Ok(app) = aw.resolve(msg.target_form_id.0, msg.target_form_id.0) {
                    if let Some(skel) = ctx.skeleton(&app.skeleton) {
                        let mut astats = ActorStats::default();
                        let (_, uses): (Vec<usize>, Vec<PartUse>) =
                            part_uses(&app, aw, &mut ctx, &mut astats).into_iter().unzip();
                        rig_scale = ((app.race_height * app.height) as f32).max(0.1);
                        let mut scaled_place = place;
                        scaled_place.scale = Vec3::splat(rig_scale);
                        let parent_e = root.unwrap_or_else(|| {
                            commands.spawn((Transform::IDENTITY, Visibility::Inherited)).id()
                        });
                        let spawned = spawn_actor(&mut commands, parent_e, scaled_place, &skel, &uses);
                        idle_clip = load_bound_clip(&mut ctx, &skel, idle_path.as_deref());
                        walk_clip = load_bound_clip(&mut ctx, &skel, walk_path.as_deref());
                        attack_clip = load_bound_clip(&mut ctx, &skel, attack_path.as_deref());
                        if let Some((ref clip, _)) = idle_clip {
                            let mut bp = blend_player(&spawned, &skel);
                            bp.layers[0] = Some(Layer { clip: clip.clone(), phase: 0.0, weight: 1.0 });
                            commands.entity(spawned.root).insert(bp);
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
                    rig_scale = (c.base_scale as f32).max(0.1);
                    let mut scaled_place = place;
                    scaled_place.scale = Vec3::splat(rig_scale);
                    let parent_e = root.unwrap_or_else(|| {
                        commands.spawn((Transform::IDENTITY, Visibility::Inherited)).id()
                    });
                    let spawned = spawn_actor(&mut commands, parent_e, scaled_place, &skel, &uses);
                    idle_clip = load_bound_clip(&mut ctx, &skel, idle_path.as_deref());
                    walk_clip = load_bound_clip(&mut ctx, &skel, walk_path.as_deref());
                    attack_clip = load_bound_clip(&mut ctx, &skel, attack_path.as_deref());
                    if let Some((ref clip, _)) = idle_clip {
                        let mut bp = blend_player(&spawned, &skel);
                        bp.layers[0] = Some(Layer { clip: clip.clone(), phase: 0.0, weight: 1.0 });
                        commands.entity(spawned.root).insert(bp);
                    }
                    spawned_entity = Some(spawned.root);
                }
            }
        }

        let entity = if let Some(e) = spawned_entity {
            e
        } else if !msg.nif_path.is_empty() {
            if let Some(pm) = models.model(&msg.nif_path) {
                spawn_prepared_model(&mut commands, root, &pm, place, Some(&msg.nif_path), None, None)
            } else {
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

        let dur = msg.duration_secs.max(1.0);
        commands.entity(entity).insert((
            Name::new(format!("Summon {}", msg.target_edid)),
            ActiveSummonAi {
                key,
                caster: msg.caster,
                source_spell: msg.source_spell,
                target_form_id: msg.target_form_id,
                position: spawn_pos,
                heading,
                scale: rig_scale,
                remaining_secs: dur,
                attack_cooldown: 0.25,
                attack_damage: 14.0,
                in_world_root,
                idle_clip,
                walk_clip,
                attack_clip,
                active_mode: 0,
                attack_anim_secs: 0.0,
            },
        ));
        spawn_light_pulse(
            &mut commands,
            root,
            spawn_pos,
            school_light_color(MagicSchool::Conjuration, None),
            school_brightness(MagicSchool::Conjuration) * 1.5,
            380.0,
            SUMMON_BURST_DURATION_SECS,
        );

        active.insert(key, ActiveSummonEntry { entity, remaining_secs: dur });
        stats.summons_spawned = stats.summons_spawned.saturating_add(1);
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
        let entities = active
            .remove(&key)
            .map(|e| vec![e])
            .unwrap_or_else(|| active.remove_by_spell(msg.caster, msg.source_spell));
        for e in entities {
            commands.entity(e).try_despawn();
            stats.summons_despawned = stats.summons_despawned.saturating_add(1);
        }
    }
}

/// M4: Attaches Bound Gear NIFs directly onto real player skeleton bones (`Weapon`/`Bip01 R Hand`,
/// `Shield`/`Bip01 L Forearm`, `Bip01 Head`/`Bip01 Spine2`/`Bip01 Pelvis`) instead of floating
/// disconnected 24u in front of the camera!
#[allow(clippy::too_many_arguments)]
fn consume_bound_equips(
    mut commands: Commands,
    mut equips: MessageReader<OblivionBoundEquipRequest>,
    mut active: ResMut<ActiveOblivionBoundGear>,
    mut models: ModelCtx,
    player_body: Option<Res<PlayerBody>>,
    player: Option<Res<Player>>,
    control: Option<Res<PlayerControl>>,
    world_root: Query<Entity, With<WorldRoot>>,
    mut stats: ResMut<OblivionMagicRenderStats>,
) {
    let root = world_root.iter().next();
    let in_world_root = root.is_some();
    let first_person = control.as_deref().is_none_or(|c| c.pov == Pov::First);

    for msg in equips.read() {
        let key: BoundGearKey = (msg.caster, msg.slot);
        for prev in active.remove(&key) {
            commands.entity(prev).try_despawn();
        }

        let bone_candidates = bound_slot_bone_candidates(msg.slot);
        let prefer_fp = first_person && matches!(msg.slot, BoundSlot::Weapon | BoundSlot::Shield);
        let attach_bone = player_body
            .as_deref()
            .and_then(|pb| pb.oblivion_attach_bone(bone_candidates, prefer_fp));

        let mut spawned = Vec::new();
        for nif in &msg.nif_paths {
            if nif.is_empty() {
                continue;
            }
            let Some(pm) = models.model(nif) else {
                continue;
            };
            let entity = if let Some(bone_e) = attach_bone {
                let e = spawn_prepared_model(&mut commands, Some(bone_e), &pm, Transform::IDENTITY, Some(nif), None, None);
                commands.entity(e).insert(Name::new(format!("Bound {}", msg.item_edid)));
                e
            } else {
                // Only fall back to world-anchored follow if PlayerBody skeleton isn't spawned yet.
                let place = player.as_deref().map_or(Transform::IDENTITY, |p| {
                    place_transform(p.feet, Quat::from_rotation_z(-p.heading), in_world_root)
                });
                let e = spawn_prepared_model(&mut commands, root, &pm, place, Some(nif), None, None);
                commands.entity(e).insert((
                    Name::new(format!("Bound {}", msg.item_edid)),
                    BoundGearFallbackVisual { slot: msg.slot, in_world_root },
                ));
                e
            };
            commands.entity(entity).with_child((
                PointLight {
                    color: crate::lights::display_color(school_light_color(MagicSchool::Conjuration, None)),
                    intensity: crate::lights::lumens(0.55, crate::sky::light_unit()),
                    range: 140.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::IDENTITY,
            ));
            spawned.push(entity);
        }

        active.insert(
            key,
            ActiveBoundGearEntry {
                entities: spawned,
                remaining_secs: msg.duration_secs.max(1.0),
            },
        );
        stats.bound_equipped = stats.bound_equipped.saturating_add(1);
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
        for entity in active.remove(&key) {
            commands.entity(entity).try_despawn();
        }
        stats.bound_expired = stats.bound_expired.saturating_add(1);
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
                remaining_secs: msg.duration_secs.max(0.1),
                restored_handles,
            },
        );
        stats.efsh_applied = stats.efsh_applied.saturating_add(1);
    }
}

// ============================================================================
// Per-Frame Update Systems (Projectiles, Live Summon AI, Core 145 MGEFs)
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

/// M4: Live AI follower & combatant loop for Conjured Summons.
///
/// Ticks expiration timers, follows the player smoothly along ground terrain, engages
/// nearby living hostiles within [`SUMMON_AGGRO_RADIUS`], emits real [`ActorStrike`]
/// attacks (`1.0×` difficulty-exempt per `GAP-03`), and swaps idle/walk/attack `.kf` clips!
#[allow(clippy::too_many_arguments)]
fn step_live_summon_ai(
    mut commands: Commands,
    time: Res<Time>,
    player: Option<Res<Player>>,
    hitvols: Option<Res<HitVolumes>>,
    mut phys: Option<ResMut<PhysState>>,
    mut active: ResMut<ActiveOblivionSummons>,
    mut stats: ResMut<OblivionMagicRenderStats>,
    world_root: Query<Entity, With<WorldRoot>>,
    mut summons: Query<(Entity, &mut ActiveSummonAi, Option<&mut BlendPlayer>)>,
    mut transforms: Query<&mut Transform>,
    mut strikes: MessageWriter<ActorStrike>,
    mut scratch: Local<Vec<(usize, Transform)>>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 || !dt.is_finite() {
        return;
    }
    let root = world_root.iter().next();
    let player_feet = player.as_deref().map(|p| p.feet);

    for (entity, mut ai, mut blend) in &mut summons {
        ai.remaining_secs -= dt;
        if ai.remaining_secs <= 0.0 {
            active.remove(&ai.key);
            spawn_light_pulse(
                &mut commands,
                root,
                ai.position,
                school_light_color(MagicSchool::Conjuration, None),
                school_brightness(MagicSchool::Conjuration),
                260.0,
                0.5,
            );
            commands.entity(entity).try_despawn();
            stats.summons_despawned = stats.summons_despawned.saturating_add(1);
            continue;
        }
        ai.attack_cooldown = (ai.attack_cooldown - dt).max(0.0);
        ai.attack_anim_secs = (ai.attack_anim_secs - dt).max(0.0);

        // Locate nearest living actor within aggro range (excluding caster/player).
        let nearest_enemy = hitvols.as_deref().and_then(|hv| {
            hv.living
                .iter()
                .filter(|&&(fid, _)| fid != FormId::PLAYER_REF.0 && fid != ai.caster.0 && fid != ai.target_form_id.0)
                .map(|&(fid, feet)| (fid, feet, dist_sq(ai.position, feet)))
                .filter(|&(_, _, d2)| d2 <= SUMMON_AGGRO_RADIUS * SUMMON_AGGRO_RADIUS)
                .min_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal))
        });

        let mut want_mode = 0u8; // 0=idle, 1=walk, 2=attack
        if let Some((enemy_fid, enemy_feet, d2)) = nearest_enemy {
            let dist = d2.sqrt();
            let dx = enemy_feet[0] - ai.position[0];
            let dy = enemy_feet[1] - ai.position[1];
            if dx * dx + dy * dy > 1e-4 {
                ai.heading = dx.atan2(dy);
            }
            if dist <= SUMMON_MELEE_REACH {
                if ai.attack_cooldown <= 0.0 {
                    ai.attack_cooldown = SUMMON_ATTACK_COOLDOWN_SECS;
                    ai.attack_anim_secs = 0.65;
                    let dir = [dx / dist.max(1e-4), dy / dist.max(1e-4), 0.0];
                    strikes.write(ActorStrike {
                        attacker: ai.target_form_id,
                        target: FormId(enemy_fid),
                        weapon: Some(ai.source_spell),
                        creature_damage: Some(ai.attack_damage),
                        anim: None,
                        point: [enemy_feet[0], enemy_feet[1], enemy_feet[2] + 64.0],
                        dir,
                    });
                }
                want_mode = 2;
            } else {
                let step = (SUMMON_MOVE_SPEED * dt).min(dist - SUMMON_MELEE_REACH * 0.85).max(0.0);
                ai.position[0] += (dx / dist) * step;
                ai.position[1] += (dy / dist) * step;
                want_mode = 1;
            }
        } else if let Some(pf) = player_feet {
            let dx = pf[0] - ai.position[0];
            let dy = pf[1] - ai.position[1];
            let dist = (dx * dx + dy * dy).sqrt();
            if dist > SUMMON_FOLLOW_DISTANCE {
                ai.heading = dx.atan2(dy);
                let step = (SUMMON_MOVE_SPEED * dt).min(dist - SUMMON_FOLLOW_DISTANCE * 0.85).max(0.0);
                ai.position[0] += (dx / dist) * step;
                ai.position[1] += (dy / dist) * step;
                want_mode = 1;
            }
        }

        // Ground height snap via `PhysState::ground_below` (or fallback to player Z).
        if let Some(hit) = phys
            .as_deref_mut()
            .and_then(|p| p.ground_below(ai.position, 96.0, 256.0))
        {
            ai.position[2] = hit.point[2];
        } else if let Some(pf) = player_feet {
            ai.position[2] = pf[2];
        }

        if ai.attack_anim_secs > 0.0 {
            want_mode = 2;
        }

        // Update root transform.
        if let Ok(mut tr) = transforms.get_mut(entity) {
            let mut next_tr = place_transform(
                ai.position,
                Quat::from_rotation_z(-ai.heading),
                ai.in_world_root,
            );
            next_tr.scale = Vec3::splat(ai.scale);
            *tr = next_tr;
        }

        // Drive `.kf` animation blending (idle / walk / attack).
        if let Some(ref mut bp) = blend {
            let clip_pair = match want_mode {
                2 => ai.attack_clip.as_ref().or(ai.idle_clip.as_ref()),
                1 => ai.walk_clip.as_ref().or(ai.idle_clip.as_ref()),
                _ => ai.idle_clip.as_ref(),
            }
            .map(|(clip, dur)| (Arc::clone(clip), *dur));
            if let Some((clip, dur)) = clip_pair {
                if ai.active_mode != want_mode || bp.layers[0].is_none() {
                    ai.active_mode = want_mode;
                    bp.layers[0] = Some(Layer { clip, phase: 0.0, weight: 1.0 });
                } else if let Some(layer) = bp.layers[0].as_mut() {
                    layer.phase = (layer.phase + dt / dur.max(0.1)).rem_euclid(1.0);
                }
                bp.pose(&mut scratch, &mut transforms);
            }
        }
    }
}

fn sync_bound_gear_fallback_transforms(
    player: Option<Res<Player>>,
    mut gear: Query<(&BoundGearFallbackVisual, &mut Transform)>,
) {
    let Some(p) = player.as_deref() else { return };
    let eye = p.eye();
    let fwd = p.look_dir();
    let right = [fwd[1], -fwd[0], 0.0];
    for (visual, mut tr) in &mut gear {
        let side = match visual.slot {
            BoundSlot::Weapon => 12.0,
            BoundSlot::Shield => -12.0,
            _ => 0.0,
        };
        let pos = [
            eye[0] + fwd[0] * 18.0 + right[0] * side,
            eye[1] + fwd[1] * 18.0 + right[1] * side,
            eye[2] - 12.0,
        ];
        *tr = place_transform(pos, Quat::from_rotation_z(-p.heading), visual.in_world_root);
    }
}

/// M3: Live Bevy gameplay & visual consumers for core 145 MGEF families:
/// - `Light` (`LGHT`) orbiting `PointLight`
/// - `Night-Eye` (`NEYE`) cool-blue ambient vision light
/// - `Detect Life` (`DTCT`) glowing purple-pink EFSH aura on living/undead/invisible actors in cell
/// - `Invisibility` (`INVI`) / `Chameleon` (`CHML`) non-destructive translucent material alpha fade
/// - `Water Breathing` (`WABR`) -> `OblivionWaterEnvState.has_water_breathing`
/// - `Water Walking` (`WAWA`) -> water surface elevation clamp (dive when looking down + forward)
/// - `Paralyze` (`PARA`) / `MagicAiEvent` (`CALM`/`FRNZ`/`DEMO`/`RALY`/`COCR`/`COHU`/`CHRM`/`TURN`) -> `OblivionAiSystemState` + EFSH
/// - `Telekinesis` (`TELE`) -> `OblivionTelekinesisState`
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_oblivion_mgef_world_effects(
    mut commands: Commands,
    time: Res<Time>,
    (runtime, mut actor_effects, mut water_env, mut ai_sys): (
        Option<Res<OblivionMagicRuntime>>,
        Option<ResMut<OblivionMagicActorEffects>>,
        Option<ResMut<OblivionWaterEnvState>>,
        Option<ResMut<OblivionAiSystemState>>,
    ),
    (mut player, intent, phys, hitvols, player_body): (
        Option<ResMut<Player>>,
        Option<Res<MoveIntent>>,
        Option<Res<PhysState>>,
        Option<Res<HitVolumes>>,
        Option<Res<PlayerBody>>,
    ),
    (mut night_eye, mut spell_light, mut telekinesis, mut cloak): (
        ResMut<OblivionNightEyeState>,
        ResMut<OblivionSpellLightState>,
        ResMut<OblivionTelekinesisState>,
        ResMut<OblivionPlayerCloakState>,
    ),
    (world_root, children_q, mut mat_q, mut materials, mut transforms, mut efsh_out): (
        Query<Entity, With<WorldRoot>>,
        Query<&Children>,
        Query<&mut MeshMaterial3d<NifMaterial>>,
        Option<ResMut<Assets<NifMaterial>>>,
        Query<&mut Transform>,
        MessageWriter<OblivionEfshVisualRequest>,
    ),
) {
    let Some(rt) = runtime.as_deref() else {
        return;
    };
    let root = world_root.iter().next();
    let dt = time.delta_secs();

    // 1. Water Breathing (`WABR`) -> OblivionWaterEnvState.
    if let Some(we) = water_env.as_deref_mut() {
        we.has_water_breathing = rt.state.water_breathing;
    }

    // 2. Water Walking (`WAWA`): keep feet on water surface unless looking down + moving forward.
    if rt.state.water_walking {
        if let (Some(p), Some(ph)) = (player.as_deref_mut(), phys.as_deref()) {
            let diving = p.pitch < -0.55 && intent.as_deref().is_some_and(|i| i.forward > 0.25);
            if !diving {
                if let Some(surface_z) = ph.world.water_surface_for(p.feet) {
                    if p.feet[2] < surface_z {
                        p.feet[2] = surface_z;
                    }
                }
            }
        }
    }

    // 3. Telekinesis (`TELE`): expose extended grab reach in game units.
    telekinesis.extra_reach_units = (rt.actor.telekinesis_range.max(0.0)) * UNITS_PER_FOOT;

    // 4. Orbiting `Light` (`LGHT`) PointLight around player.
    let light_radius = rt.actor.light_radius;
    if light_radius > 0.0 {
        spell_light.phase_secs += dt;
        let p_eye = player.as_deref().map_or([0.0; 3], Player::eye);
        let angle = spell_light.phase_secs * 1.4;
        let orb_pos = [
            p_eye[0] + angle.cos() * 34.0,
            p_eye[1] + angle.sin() * 34.0,
            p_eye[2] + 24.0 + (angle * 2.0).sin() * 4.0,
        ];
        let range = (light_radius * UNITS_PER_FOOT).clamp(180.0, 2400.0);
        let intensity = crate::lights::lumens(2.2, crate::sky::light_unit());
        if let Some(e) = spell_light.light_entity {
            if let Ok(mut tr) = transforms.get_mut(e) {
                *tr = place_transform(orb_pos, Quat::IDENTITY, root.is_some());
            }
        } else {
            let mut ec = commands.spawn((
                PointLight {
                    color: crate::lights::display_color([1.0, 0.94, 0.78]),
                    intensity,
                    range,
                    shadow_maps_enabled: false,
                    ..default()
                },
                place_transform(orb_pos, Quat::IDENTITY, root.is_some()),
            ));
            if let Some(r) = root {
                ec.insert(ChildOf(r));
            }
            spell_light.light_entity = Some(ec.id());
        }
    } else if let Some(e) = spell_light.light_entity.take() {
        commands.entity(e).try_despawn();
    }

    // 5. Night-Eye (`NEYE`): cool-blue low-light vision boost around player camera.
    night_eye.active = rt.state.night_eye;
    if rt.state.night_eye {
        let p_eye = player.as_deref().map_or([0.0; 3], Player::eye);
        if let Some(e) = night_eye.light_entity {
            if let Ok(mut tr) = transforms.get_mut(e) {
                *tr = place_transform(p_eye, Quat::IDENTITY, root.is_some());
            }
        } else {
            let mut ec = commands.spawn((
                PointLight {
                    color: crate::lights::display_color([0.36, 0.56, 1.0]),
                    intensity: crate::lights::lumens(1.85, crate::sky::light_unit()),
                    range: 1800.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                place_transform(p_eye, Quat::IDENTITY, root.is_some()),
            ));
            if let Some(r) = root {
                ec.insert(ChildOf(r));
            }
            night_eye.light_entity = Some(ec.id());
        }
    } else if let Some(e) = night_eye.light_entity.take() {
        commands.entity(e).try_despawn();
    }

    // 6. Invisibility (`INVI`) & Chameleon (`CHML`): non-destructive translucent material fade on PlayerBody.
    let want_alpha = if rt.state.invisible {
        Some(0.14f32)
    } else if rt.state.chameleon > 0.0 {
        Some((1.0 - (rt.state.chameleon / 100.0) * 0.85).clamp(0.15, 0.95))
    } else {
        None
    };
    if want_alpha != cloak.applied_alpha {
        // Restore prior original handles first.
        for (ent, orig) in cloak.restored_handles.drain(..) {
            if let Ok(mut mat) = mat_q.get_mut(ent) {
                mat.0 = orig;
            }
        }
        if let (Some(alpha), Some(pb), Some(mats)) =
            (want_alpha, player_body.as_deref(), materials.as_deref_mut())
        {
            for root_e in pb.oblivion_rig_roots() {
                let mut desc = Vec::new();
                collect_descendant_entities(root_e, &children_q, &mut desc);
                for d in desc {
                    if let Ok(mut mc) = mat_q.get_mut(d) {
                        let orig = mc.0.clone();
                        if let Some(base) = mats.get(&orig) {
                            let cloaked = stealth_cloak_material(base, alpha);
                            mc.0 = mats.add(cloaked);
                            cloak.restored_handles.push((d, orig));
                        }
                    }
                }
            }
        }
        cloak.applied_alpha = want_alpha;
    }

    // 7. Detect Life (`DTCT`): glowing purple-pink EFSH aura on living actors within current cell (`GAP-18`).
    if rt.actor.detect_life_radius > 0.0 {
        if let (Some(p), Some(hv)) = (player.as_deref(), hitvols.as_deref()) {
            let max_r = rt.actor.detect_life_radius * UNITS_PER_FOOT;
            let max_r2 = max_r * max_r;
            for &(fid, feet) in &hv.living {
                if dist_sq(p.feet, feet) <= max_r2 {
                    efsh_out.write(OblivionEfshVisualRequest {
                        target: FormId(fid),
                        shader_id: FormId(0x0000_D7C7),
                        usage: nvf_play::oblivion_magic::EfshUsage::Hit,
                        fill_texture: String::new(),
                        edge_texture: String::new(),
                        fill_color: [220, 70, 210, 180],
                        edge_color: [255, 110, 240, 230],
                        duration_secs: 0.4,
                    });
                }
            }
        }
    }

    // 8. Paralyze (`PARA`) & Illusion `MagicAiEvent` (`CALM`/`FRNZ`/`DEMO`/`RALY`/`COCR`/`COHU`/`CHRM`/`TURN`)
    // applied onto `OblivionAiSystemState` + yellow-green paralysis EFSH tint.
    if let Some(ae) = actor_effects.as_deref_mut() {
        for (&fid, &rem) in &ae.paralyzed {
            if rem > 0.0 {
                efsh_out.write(OblivionEfshVisualRequest {
                    target: fid,
                    shader_id: FormId(0x0000_BA4A),
                    usage: nvf_play::oblivion_magic::EfshUsage::Hit,
                    fill_texture: String::new(),
                    edge_texture: String::new(),
                    fill_color: [160, 210, 50, 170],
                    edge_color: [210, 240, 80, 220],
                    duration_secs: 0.4,
                });
            }
        }
        if let Some(ai_state) = ai_sys.as_deref_mut() {
            for (&fid, &(ev, _)) in &ae.ai_effects {
                if let Some(npc) = ai_state.npcs.get_mut(&fid) {
                    match ev {
                        MagicAiEvent::Calm { .. } => {
                            npc.aggression = 0;
                            npc.provoked = false;
                        }
                        MagicAiEvent::Frenzy { .. } => {
                            npc.aggression = 100;
                            npc.provoked = true;
                        }
                        MagicAiEvent::Demoralize { .. } | MagicAiEvent::TurnUndead { .. } => {
                            npc.confidence = 0;
                        }
                        MagicAiEvent::Rally { confidence_bonus, .. } => {
                            npc.confidence = npc
                                .confidence
                                .saturating_add(confidence_bonus.round() as u8)
                                .min(100);
                        }
                        MagicAiEvent::Charm { disposition_bonus, .. } => {
                            npc.provoked = false;
                            npc.aggression = npc
                                .aggression
                                .saturating_sub(disposition_bonus.round() as u8);
                        }
                        MagicAiEvent::CommandCreature { .. } | MagicAiEvent::CommandHumanoid { .. } => {
                            npc.aggression = 5;
                            npc.provoked = false;
                            npc.escort_target = Some(FormId::PLAYER_REF);
                        }
                    }
                }
            }
        }
        ae.pending_reanimates.clear();
        ae.pending_script_effects.clear();
    }
}

// ============================================================================
// Unit Tests (zero GPU dependency; zero synthetic mesh primitives)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn school_colors_and_bound_bone_candidates_are_valid() {
        let fire = school_light_color(MagicSchool::Destruction, Some(*b"FIDG"));
        let frost = school_light_color(MagicSchool::Destruction, Some(*b"FRDG"));
        assert!(fire[0] > fire[2]);
        assert!(frost[2] > frost[0]);
        assert_eq!(bound_slot_bone_candidates(BoundSlot::Weapon)[0], "Weapon");
        assert_eq!(bound_slot_bone_candidates(BoundSlot::Shield)[0], "Shield");
        assert_eq!(bound_slot_bone_candidates(BoundSlot::Helmet)[0], "Bip01 Head");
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
                position: [0.0, 0.0, 0.0],
                velocity: [100.0, 200.0, 0.0],
                age_secs: 0.0,
                in_world_root: true,
            })
            .is_none());

        assert!(active.step(0.5).is_empty());
        assert_eq!(active.entries[0].position, [50.0, 100.0, 0.0]);
        assert_eq!(active.take_matching(FormId(0x100), [55.0, 105.0, 0.0]).map(|m| m.entity), Some(e1));

        for i in 0..(MAX_ACTIVE_PROJECTILES + 2) {
            let e = Entity::from_raw_u32((i + 10) as u32).expect("valid entity");
            let evicted = active.push(ActiveProjectileEntry {
                projectile_id: i as u64,
                spell_id: FormId(0x200),
                entity: e,
                position: [0.0; 3],
                velocity: [0.0, 10.0, 0.0],
                age_secs: 0.0,
                in_world_root: true,
            });
            assert_eq!(evicted.is_some(), i >= MAX_ACTIVE_PROJECTILES);
        }
        assert_eq!(active.entries.len(), MAX_ACTIVE_PROJECTILES);
        assert_eq!(active.step(MAX_RENDER_PROJECTILE_LIFETIME_SECS + 0.1).len(), MAX_ACTIVE_PROJECTILES);
    }

    #[test]
    fn summon_and_bound_gear_maps_replace_and_clean_up() {
        let mut summons = ActiveOblivionSummons::default();
        let e_old = Entity::from_raw_u32(1).expect("valid entity");
        let e_new = Entity::from_raw_u32(2).expect("valid entity");
        let key: SummonKey = (FormId(0x14), FormId(0x201), FormId(0xC8BCF));
        assert!(summons.insert(key, ActiveSummonEntry { entity: e_old, remaining_secs: 20.0 }).is_none());
        assert_eq!(summons.insert(key, ActiveSummonEntry { entity: e_new, remaining_secs: 30.0 }), Some(e_old));
        assert_eq!(summons.remove(&key), Some(e_new));

        let mut bound = ActiveOblivionBoundGear::default();
        let bkey: BoundGearKey = (FormId(0x14), BoundSlot::Weapon);
        assert!(bound.insert(bkey, ActiveBoundGearEntry { entities: vec![e_old], remaining_secs: 15.0 }).is_empty());
        assert_eq!(bound.remove(&bkey), vec![e_old]);
    }
}
