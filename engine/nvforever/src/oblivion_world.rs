//! Oblivion (TES4) world-environment helpers and Bevy state plugin:
//! - Left-hand Torch (`Torch02 = 0x0002CF9F`) light spec, flicker, and SFX
//! - Surface footstep and generic physics collision SFX mapped to verified BSA paths
//! - Underwater swimming, breath drain, drowning, audio muffle, fog, and lava DPS
//! - Weather precipitation meshes, ambient wind/rain/thunder SFX, and Secunda lunar phases
//! - Horse creature skeleton attach bone (`Bip02 Spine1` / `Bip02 Pelvis`) and KF selectors
//!
//! Strictly gated on [`nvf_assets::data::oblivion_game`] so Fallout: New Vegas and TTW
//! behavior is completely untouched.

use crate::limbs::ActorRig;
use crate::locomotion::Locomotion;
use crate::oblivion_ai::OblivionAiSystemState;
use crate::sky::SkyState;
use crate::world::WorldData;
use bevy::asset::RenderAssetUsages;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use fnv_game::oblivion_living_world::{
    acrobatics_jump_fatigue_cost, apply_skill_use_event, can_mount_while_encumbered,
    can_open_shadowmere_storage, can_reverse_pickpocket_item, compute_oblivion_movement_speed,
    compute_stealth_detection, decode_leveled_list_with_plugin_index,
    effective_sneak_or_power_attack_multiplier, evaluate_mastery_perks, fall_damage,
    horse_effective_speed, pickpocket_effective_chance, record_oblivion_skill_xp_on_game,
    resolve_leveled_list, sneak_attack_multiplier, steal_horse_bounty, stealth_alert_tier,
    tick_oblivion_vitals, try_dismount_horse, try_mount_horse, use_varla_stone, use_welkynd_stone,
    AyleidTrapKind, AyleidTrapState, AyleidWellOutcome, AyleidWellTracker, CellRespawnTracker,
    DoomstoneOutcome, DoomstoneTracker, FloraNode, HorseState, LeveledListDef, LeveledListKind,
    MasteryPerkEffects, NirnrootTracker, OblivionMovementInputs, PickpocketCooldownTracker,
    RunestoneOutcome, RunestoneTracker, SkillUseEvent, SleepLevelUpSession, SneakAttackKind,
    StealthAlertTier, StealthEyeInputs, StealthStatus, DEFAULT_HOURS_TO_RESPAWN_CELL,
    FORM_HORSE_SHADOWMERE, FORM_NIRNROOT_INGREDIENT, FORM_NIRNROOT_PLANT,
    FORM_NIRNROOT_PLANT_SMALL, FORM_VARLA_STONE, FORM_WELKYND_STONE,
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
use std::collections::{BTreeMap, BTreeSet};

// ============================================================================
// 1. Left-Hand Torch (Torch02 = 0x0002CF9F, verified in vanilla Oblivion BSAs)
// ============================================================================

pub const TORCH02_FORM_ID: u32 = 0x0002_CF9F;
pub const TORCH02_MESH_LIT: &str = "meshes\\lights\\torch02.nif";
pub const TORCH02_MESH_UNLIT: &str = "meshes\\lights\\torch02noflame.nif";
pub const TORCH02_SFX_LOOP: &str = "sound\\fx\\itm\\itm_torchheld_lp.wav";
pub const TORCH02_SFX_EQUIP: &str = "sound\\fx\\itm\\itm_torchheld_equip.wav";
pub const TORCH02_SFX_EXTINGUISH: &str = "sound\\fx\\itm\\itm_torchheld_ext.wav";
#[allow(dead_code)]
pub const TORCH02_SFX_UNEQUIP: &str = "sound\\fx\\itm\\itm_torchheld_unequip.wav";
/// Verified `Torch02` (`0x0002CF9F`) radius, color, and flags [observed: `Oblivion.esm` LIGH].
pub const TORCH02_RADIUS: f32 = 768.0;
pub const TORCH02_COLOR_RGB: [u8; 3] = [184, 123, 69]; // #B87B45
pub const TORCH02_FLAGS: u32 = 0x0000_003B; // dynamic | can_carry | flicker | off_by_default
/// Handheld torch flicker intensity envelope [design].
pub const TORCH_FLICKER_MIN_RATIO: f32 = 0.72;
pub const TORCH_FLICKER_MAX_RATIO: f32 = 1.18;

/// Static + live light specification for Oblivion's handheld `Torch02`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TorchPointLightSpec {
    pub form_id: u32,
    pub mesh_path: &'static str,
    pub radius: f32,
    pub color_rgb: [u8; 3],
    pub flags: u32,
    pub intensity: f32,
    pub loop_sfx: &'static str,
    pub equip_sfx: &'static str,
    pub extinguish_sfx: &'static str,
}

/// Builds the point-light specification for a lit or unlit `Torch02`.
pub fn torch_point_light_spec(lit: bool, intensity: f32) -> TorchPointLightSpec {
    let clamped = if lit && intensity.is_finite() { intensity.max(0.0) } else { 0.0 };
    TorchPointLightSpec {
        form_id: TORCH02_FORM_ID,
        mesh_path: if lit { TORCH02_MESH_LIT } else { TORCH02_MESH_UNLIT },
        radius: TORCH02_RADIUS,
        color_rgb: TORCH02_COLOR_RGB,
        flags: TORCH02_FLAGS,
        intensity: clamped,
        loop_sfx: TORCH02_SFX_LOOP,
        equip_sfx: TORCH02_SFX_EQUIP,
        extinguish_sfx: TORCH02_SFX_EXTINGUISH,
    }
}

/// Smooth deterministic torch flame flicker bounded strictly to
/// `[base_intensity * TORCH_FLICKER_MIN_RATIO, base_intensity * TORCH_FLICKER_MAX_RATIO]`.
pub fn torch_flicker_intensity(time_secs: f32, base_intensity: f32) -> f32 {
    if !base_intensity.is_finite() || base_intensity <= 0.0 {
        return 0.0;
    }
    let t = if time_secs.is_finite() { time_secs } else { 0.0 };
    let wave = 0.50 * (t * 6.3).sin() + 0.30 * (t * 13.7 + 1.1).sin() + 0.20 * (t * 23.1 + 2.4).sin();
    let ratio = (0.95 + wave * 0.23).clamp(TORCH_FLICKER_MIN_RATIO, TORCH_FLICKER_MAX_RATIO);
    base_intensity * ratio
}

/// Runtime state of the player's left-hand equipped torch.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct OblivionTorchState {
    pub equipped_left_hand: bool,
    pub submerged_extinguished: bool,
    pub base_intensity: f32,
    pub current_intensity: f32,
    pub remaining_burn_secs: f32,
    pub active_spec: TorchPointLightSpec,
    pub pending_sfx: Option<&'static str>,
}

impl Default for OblivionTorchState {
    fn default() -> Self {
        Self {
            equipped_left_hand: false,
            submerged_extinguished: false,
            base_intensity: 1.0,
            current_intensity: 0.0,
            remaining_burn_secs: 1000.0,
            active_spec: torch_point_light_spec(false, 0.0),
            pending_sfx: None,
        }
    }
}

// ============================================================================
// 2. Footstep Material SFX & Generic Physics Collision SFX (verified BSA paths)
// ============================================================================

/// Surface and action footstep material categories verified in `Oblivion - Sounds.bsa`.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OblivionSurfaceMaterial {
    Earth,
    Grass,
    Metal,
    Snow,
    Stone,
    Water,
    Wood,
    ArmorHeavy,
    ArmorLight,
    HorseRide,
    Dodge,
}

const FST_EARTH: [&str; 11] = [
    "sound\\fx\\fst\\earth\\fst_earth_01.wav",
    "sound\\fx\\fst\\earth\\fst_earth_02.wav",
    "sound\\fx\\fst\\earth\\fst_earth_03.wav",
    "sound\\fx\\fst\\earth\\fst_earth_04.wav",
    "sound\\fx\\fst\\earth\\fst_earth_05.wav",
    "sound\\fx\\fst\\earth\\fst_earth_06.wav",
    "sound\\fx\\fst\\earth\\fst_earth_07.wav",
    "sound\\fx\\fst\\earth\\fst_earth_08.wav",
    "sound\\fx\\fst\\earth\\fst_earth_09.wav",
    "sound\\fx\\fst\\earth\\fst_earth_10.wav",
    "sound\\fx\\fst\\earth\\fst_earth_11.wav",
];
const FST_EARTH_LAND: [&str; 2] = [
    "sound\\fx\\fst\\earthland\\fst_earthland_01.wav",
    "sound\\fx\\fst\\earthland\\fst_earthland_02.wav",
];
const FST_GRASS: [&str; 8] = [
    "sound\\fx\\fst\\grass\\fst_grass_01.wav",
    "sound\\fx\\fst\\grass\\fst_grass_02.wav",
    "sound\\fx\\fst\\grass\\fst_grass_03.wav",
    "sound\\fx\\fst\\grass\\fst_grass_04.wav",
    "sound\\fx\\fst\\grass\\fst_grass_05.wav",
    "sound\\fx\\fst\\grass\\fst_grass_06.wav",
    "sound\\fx\\fst\\grass\\fst_grass_07.wav",
    "sound\\fx\\fst\\grass\\fst_grass_08.wav",
];
const FST_GRASS_LAND: [&str; 2] = [
    "sound\\fx\\fst\\grassland\\fst_grassland_01.wav",
    "sound\\fx\\fst\\grassland\\fst_grassland_02.wav",
];
const FST_METAL: [&str; 8] = [
    "sound\\fx\\fst\\metal\\fst_metal_01.wav",
    "sound\\fx\\fst\\metal\\fst_metal_02.wav",
    "sound\\fx\\fst\\metal\\fst_metal_03.wav",
    "sound\\fx\\fst\\metal\\fst_metal_04.wav",
    "sound\\fx\\fst\\metal\\fst_metal_05.wav",
    "sound\\fx\\fst\\metal\\fst_metal_06.wav",
    "sound\\fx\\fst\\metal\\fst_metal_07.wav",
    "sound\\fx\\fst\\metal\\fst_metal_08.wav",
];
const FST_METAL_LAND: [&str; 2] = [
    "sound\\fx\\fst\\metalland\\fst_metalland_01.wav",
    "sound\\fx\\fst\\metalland\\fst_metalland_02.wav",
];
const FST_SNOW: [&str; 8] = [
    "sound\\fx\\fst\\snow\\fst_snow_01.wav",
    "sound\\fx\\fst\\snow\\fst_snow_02.wav",
    "sound\\fx\\fst\\snow\\fst_snow_03.wav",
    "sound\\fx\\fst\\snow\\fst_snow_04.wav",
    "sound\\fx\\fst\\snow\\fst_snow_05.wav",
    "sound\\fx\\fst\\snow\\fst_snow_06.wav",
    "sound\\fx\\fst\\snow\\fst_snow_07.wav",
    "sound\\fx\\fst\\snow\\fst_snow_08.wav",
];
const FST_SNOW_LAND: [&str; 2] = [
    "sound\\fx\\fst\\snowland\\fst_snowland_01.wav",
    "sound\\fx\\fst\\snowland\\fst_snowland_02.wav",
];
const FST_STONE: [&str; 8] = [
    "sound\\fx\\fst\\stone\\fst_stone_01.wav",
    "sound\\fx\\fst\\stone\\fst_stone_02.wav",
    "sound\\fx\\fst\\stone\\fst_stone_03.wav",
    "sound\\fx\\fst\\stone\\fst_stone_04.wav",
    "sound\\fx\\fst\\stone\\fst_stone_05.wav",
    "sound\\fx\\fst\\stone\\fst_stone_06.wav",
    "sound\\fx\\fst\\stone\\fst_stone_07.wav",
    "sound\\fx\\fst\\stone\\fst_stone_08.wav",
];
const FST_STONE_LAND: [&str; 2] = [
    "sound\\fx\\fst\\stoneland\\fst_stoneland_01.wav",
    "sound\\fx\\fst\\stoneland\\fst_stoneland_02.wav",
];
const FST_WATER: [&str; 8] = [
    "sound\\fx\\fst\\water\\fst_water_01.wav",
    "sound\\fx\\fst\\water\\fst_water_02.wav",
    "sound\\fx\\fst\\water\\fst_water_03.wav",
    "sound\\fx\\fst\\water\\fst_water_04.wav",
    "sound\\fx\\fst\\water\\fst_water_05.wav",
    "sound\\fx\\fst\\water\\fst_water_06.wav",
    "sound\\fx\\fst\\water\\fst_water_07.wav",
    "sound\\fx\\fst\\water\\fst_water_08.wav",
];
const FST_WATER_LAND: [&str; 2] = [
    "sound\\fx\\fst\\waterland\\fst_waterland_01.wav",
    "sound\\fx\\fst\\waterland\\fst_waterland_02.wav",
];
const FST_WOOD: [&str; 8] = [
    "sound\\fx\\fst\\wood\\fst_wood_01.wav",
    "sound\\fx\\fst\\wood\\fst_wood_02.wav",
    "sound\\fx\\fst\\wood\\fst_wood_03.wav",
    "sound\\fx\\fst\\wood\\fst_wood_04.wav",
    "sound\\fx\\fst\\wood\\fst_wood_05.wav",
    "sound\\fx\\fst\\wood\\fst_wood_06.wav",
    "sound\\fx\\fst\\wood\\fst_wood_07.wav",
    "sound\\fx\\fst\\wood\\fst_wood_08.wav",
];
const FST_WOOD_LAND: [&str; 2] = [
    "sound\\fx\\fst\\woodland\\fst_woodland_01.wav",
    "sound\\fx\\fst\\woodland\\fst_woodland_02.wav",
];
const FST_ARMOR_HEAVY: [&str; 8] = [
    "sound\\fx\\fst\\armorheavy\\fst_armorheavy_01.wav",
    "sound\\fx\\fst\\armorheavy\\fst_armorheavy_02.wav",
    "sound\\fx\\fst\\armorheavy\\fst_armorheavy_03.wav",
    "sound\\fx\\fst\\armorheavy\\fst_armorheavy_04.wav",
    "sound\\fx\\fst\\armorheavy\\fst_armorheavy_05.wav",
    "sound\\fx\\fst\\armorheavy\\fst_armorheavy_06.wav",
    "sound\\fx\\fst\\armorheavy\\fst_armorheavy_07.wav",
    "sound\\fx\\fst\\armorheavy\\fst_armorheavy_08.wav",
];
const FST_ARMOR_LIGHT: [&str; 8] = [
    "sound\\fx\\fst\\armorlight\\fst_armorlight_01.wav",
    "sound\\fx\\fst\\armorlight\\fst_armorlight_02.wav",
    "sound\\fx\\fst\\armorlight\\fst_armorlight_03.wav",
    "sound\\fx\\fst\\armorlight\\fst_armorlight_04.wav",
    "sound\\fx\\fst\\armorlight\\fst_armorlight_05.wav",
    "sound\\fx\\fst\\armorlight\\fst_armorlight_06.wav",
    "sound\\fx\\fst\\armorlight\\fst_armorlight_07.wav",
    "sound\\fx\\fst\\armorlight\\fst_armorlight_08.wav",
];
const FST_HORSERIDE: [&str; 8] = [
    "sound\\fx\\fst\\horseride\\fst_horseride_01.wav",
    "sound\\fx\\fst\\horseride\\fst_horseride_02.wav",
    "sound\\fx\\fst\\horseride\\fst_horseride_03.wav",
    "sound\\fx\\fst\\horseride\\fst_horseride_04.wav",
    "sound\\fx\\fst\\horseride\\fst_horseride_05.wav",
    "sound\\fx\\fst\\horseride\\fst_horseride_06.wav",
    "sound\\fx\\fst\\horseride\\fst_horseride_07.wav",
    "sound\\fx\\fst\\horseride\\fst_horseride_08.wav",
];
const FST_DODGE: [&str; 2] = [
    "sound\\fx\\fst\\dodge\\fst_dodge.wav",
    "sound\\fx\\fst\\dodge\\fst_dodgebackward.wav",
];

/// Returns a verified lowercase BSA footstep or landing SFX path for `mat`.
#[allow(dead_code)]
pub fn footstep_sfx_path(mat: OblivionSurfaceMaterial, landing: bool, variant_idx: usize) -> &'static str {
    let table: &[&str] = match (mat, landing) {
        (OblivionSurfaceMaterial::Earth, false) => &FST_EARTH,
        (OblivionSurfaceMaterial::Earth, true) => &FST_EARTH_LAND,
        (OblivionSurfaceMaterial::Grass, false) => &FST_GRASS,
        (OblivionSurfaceMaterial::Grass, true) => &FST_GRASS_LAND,
        (OblivionSurfaceMaterial::Metal, false) => &FST_METAL,
        (OblivionSurfaceMaterial::Metal, true) => &FST_METAL_LAND,
        (OblivionSurfaceMaterial::Snow, false) => &FST_SNOW,
        (OblivionSurfaceMaterial::Snow, true) => &FST_SNOW_LAND,
        (OblivionSurfaceMaterial::Stone, false) => &FST_STONE,
        (OblivionSurfaceMaterial::Stone, true) => &FST_STONE_LAND,
        (OblivionSurfaceMaterial::Water, false) => &FST_WATER,
        (OblivionSurfaceMaterial::Water, true) => &FST_WATER_LAND,
        (OblivionSurfaceMaterial::Wood, false) => &FST_WOOD,
        (OblivionSurfaceMaterial::Wood, true) => &FST_WOOD_LAND,
        (OblivionSurfaceMaterial::ArmorHeavy, _) => &FST_ARMOR_HEAVY,
        (OblivionSurfaceMaterial::ArmorLight, _) => &FST_ARMOR_LIGHT,
        (OblivionSurfaceMaterial::HorseRide, _) => &FST_HORSERIDE,
        (OblivionSurfaceMaterial::Dodge, _) => &FST_DODGE,
    };
    table[variant_idx % table.len()]
}

/// Generic physics collision material groups under `sound\fx\phy\genericcollisions\`.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OblivionPhysicsMaterial {
    Chain,
    Cloth,
    Earth,
    Glass,
    Grass,
    Metal,
    Organic,
    Stone,
    Water,
    Wood,
}

/// Impact weight tier for physics item drop SFX.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OblivionImpactWeight {
    Light,
    Medium,
    Heavy,
}

const PHY_CHAIN: [&str; 5] = [
    "sound\\fx\\phy\\genericcollisions\\chain\\phy_chain_01.wav",
    "sound\\fx\\phy\\genericcollisions\\chain\\phy_chain_02.wav",
    "sound\\fx\\phy\\genericcollisions\\chain\\phy_chain_03.wav",
    "sound\\fx\\phy\\genericcollisions\\chain\\phy_chain_04.wav",
    "sound\\fx\\phy\\genericcollisions\\chain\\phy_chain_05.wav",
];
const PHY_CLOTH_L: [&str; 2] = [
    "sound\\fx\\phy\\genericcollisions\\cloth\\light\\phy_cloth_l_01.wav",
    "sound\\fx\\phy\\genericcollisions\\cloth\\light\\phy_cloth_l_02.wav",
];
const PHY_CLOTH_M: [&str; 2] = [
    "sound\\fx\\phy\\genericcollisions\\cloth\\medium\\phy_cloth_m_01.wav",
    "sound\\fx\\phy\\genericcollisions\\cloth\\medium\\phy_cloth_m_02.wav",
];
const PHY_CLOTH_H: [&str; 2] = [
    "sound\\fx\\phy\\genericcollisions\\cloth\\heavy\\phy_cloth_h_01.wav",
    "sound\\fx\\phy\\genericcollisions\\cloth\\heavy\\phy_cloth_h_02.wav",
];
const PHY_EARTH_L: [&str; 2] = [
    "sound\\fx\\phy\\genericcollisions\\earth\\light\\phy_earth_l_01.wav",
    "sound\\fx\\phy\\genericcollisions\\earth\\light\\phy_earth_l_02.wav",
];
const PHY_EARTH_M: [&str; 2] = [
    "sound\\fx\\phy\\genericcollisions\\earth\\medium\\phy_earth_m_01.wav",
    "sound\\fx\\phy\\genericcollisions\\earth\\medium\\phy_earth_m_02.wav",
];
const PHY_EARTH_H: [&str; 1] = [
    "sound\\fx\\phy\\genericcollisions\\earth\\heavy\\phy_earth_h_01.wav",
];
const PHY_GLASS_L: [&str; 3] = [
    "sound\\fx\\phy\\genericcollisions\\glass\\light\\phy_glass_l_01.wav",
    "sound\\fx\\phy\\genericcollisions\\glass\\light\\phy_glass_l_02.wav",
    "sound\\fx\\phy\\genericcollisions\\glass\\light\\phy_glass_l_03.wav",
];
const PHY_GLASS_M: [&str; 3] = [
    "sound\\fx\\phy\\genericcollisions\\glass\\medium\\phy_glass_m_01.wav",
    "sound\\fx\\phy\\genericcollisions\\glass\\medium\\phy_glass_m_02.wav",
    "sound\\fx\\phy\\genericcollisions\\glass\\medium\\phy_glass_m_03.wav",
];
const PHY_GLASS_H: [&str; 1] = [
    "sound\\fx\\phy\\genericcollisions\\glass\\heavy\\phy_glass_h_01.wav",
];
const PHY_GRASS_L: [&str; 2] = [
    "sound\\fx\\phy\\genericcollisions\\grass\\light\\phy_grass_l_01.wav",
    "sound\\fx\\phy\\genericcollisions\\grass\\light\\phy_grass_l_02.wav",
];
const PHY_GRASS_M: [&str; 2] = [
    "sound\\fx\\phy\\genericcollisions\\grass\\medium\\phy_grass_m_01.wav",
    "sound\\fx\\phy\\genericcollisions\\grass\\medium\\phy_grass_m_02.wav",
];
const PHY_GRASS_H: [&str; 1] = [
    "sound\\fx\\phy\\genericcollisions\\grass\\heavy\\phy_grass_h_01.wav",
];
const PHY_METAL_L: [&str; 4] = [
    "sound\\fx\\phy\\genericcollisions\\metal\\light\\phy_metal_l_01.wav",
    "sound\\fx\\phy\\genericcollisions\\metal\\light\\phy_metal_l_02.wav",
    "sound\\fx\\phy\\genericcollisions\\metal\\light\\phy_metal_l_03.wav",
    "sound\\fx\\phy\\genericcollisions\\metal\\light\\phy_metal_l_04.wav",
];
const PHY_METAL_M: [&str; 4] = [
    "sound\\fx\\phy\\genericcollisions\\metal\\medium\\phy_metal_m_01.wav",
    "sound\\fx\\phy\\genericcollisions\\metal\\medium\\phy_metal_m_02.wav",
    "sound\\fx\\phy\\genericcollisions\\metal\\medium\\phy_metal_m_03.wav",
    "sound\\fx\\phy\\genericcollisions\\metal\\medium\\phy_metal_m_04.wav",
];
const PHY_METAL_H: [&str; 4] = [
    "sound\\fx\\phy\\genericcollisions\\metal\\heavy\\phy_metal_h_01.wav",
    "sound\\fx\\phy\\genericcollisions\\metal\\heavy\\phy_metal_h_02.wav",
    "sound\\fx\\phy\\genericcollisions\\metal\\heavy\\phy_metal_h_03.wav",
    "sound\\fx\\phy\\genericcollisions\\metal\\heavy\\phy_metal_h_04.wav",
];
const PHY_ORGANIC: [&str; 3] = [
    "sound\\fx\\phy\\genericcollisions\\organic\\phy_organic_m_01.wav",
    "sound\\fx\\phy\\genericcollisions\\organic\\phy_organic_m_02.wav",
    "sound\\fx\\phy\\genericcollisions\\organic\\phy_organic_m_03.wav",
];
const PHY_STONE_L: [&str; 3] = [
    "sound\\fx\\phy\\genericcollisions\\stone\\light\\phy_stone_l_01.wav",
    "sound\\fx\\phy\\genericcollisions\\stone\\light\\phy_stone_l_02.wav",
    "sound\\fx\\phy\\genericcollisions\\stone\\light\\phy_stone_l_03.wav",
];
const PHY_STONE_M: [&str; 3] = [
    "sound\\fx\\phy\\genericcollisions\\stone\\medium\\phy_stone_m_01.wav",
    "sound\\fx\\phy\\genericcollisions\\stone\\medium\\phy_stone_m_02.wav",
    "sound\\fx\\phy\\genericcollisions\\stone\\medium\\phy_stone_m_03.wav",
];
const PHY_STONE_H: [&str; 3] = [
    "sound\\fx\\phy\\genericcollisions\\stone\\heavy\\phy_stone_h_01.wav",
    "sound\\fx\\phy\\genericcollisions\\stone\\heavy\\phy_stone_h_02.wav",
    "sound\\fx\\phy\\genericcollisions\\stone\\heavy\\phy_stone_h_03.wav",
];
const PHY_WATER_L: [&str; 4] = [
    "sound\\fx\\phy\\genericcollisions\\water\\light\\phy_water_l_01.wav",
    "sound\\fx\\phy\\genericcollisions\\water\\light\\phy_water_l_02.wav",
    "sound\\fx\\phy\\genericcollisions\\water\\light\\phy_water_l_03.wav",
    "sound\\fx\\phy\\genericcollisions\\water\\light\\phy_water_l_04.wav",
];
const PHY_WATER_M: [&str; 2] = [
    "sound\\fx\\phy\\genericcollisions\\water\\medium\\phy_water_m_01.wav",
    "sound\\fx\\phy\\genericcollisions\\water\\medium\\phy_water_m_02.wav",
];
const PHY_WATER_H: [&str; 2] = [
    "sound\\fx\\phy\\genericcollisions\\water\\heavy\\phy_water_h_01.wav",
    "sound\\fx\\phy\\genericcollisions\\water\\heavy\\phy_water_h_02.wav",
];
const PHY_WOOD_L: [&str; 3] = [
    "sound\\fx\\phy\\genericcollisions\\wood\\light\\phy_wood_l_01.wav",
    "sound\\fx\\phy\\genericcollisions\\wood\\light\\phy_wood_l_02.wav",
    "sound\\fx\\phy\\genericcollisions\\wood\\light\\phy_wood_l_03.wav",
];
const PHY_WOOD_M: [&str; 3] = [
    "sound\\fx\\phy\\genericcollisions\\wood\\medium\\phy_wood_m_01.wav",
    "sound\\fx\\phy\\genericcollisions\\wood\\medium\\phy_wood_m_02.wav",
    "sound\\fx\\phy\\genericcollisions\\wood\\medium\\phy_wood_m_03.wav",
];
const PHY_WOOD_H: [&str; 4] = [
    "sound\\fx\\phy\\genericcollisions\\wood\\heavy\\phy_wood_h_01.wav",
    "sound\\fx\\phy\\genericcollisions\\wood\\heavy\\phy_wood_h_02.wav",
    "sound\\fx\\phy\\genericcollisions\\wood\\heavy\\phy_wood_h_03.wav",
    "sound\\fx\\phy\\genericcollisions\\wood\\heavy\\phy_wood_h_04.wav",
];

/// Returns a verified lowercase BSA physics item collision SFX path.
#[allow(dead_code)]
pub fn physics_collision_sfx_path(
    mat: OblivionPhysicsMaterial,
    weight: OblivionImpactWeight,
    variant_idx: usize,
) -> &'static str {
    let table: &[&str] = match (mat, weight) {
        (OblivionPhysicsMaterial::Chain, _) => &PHY_CHAIN,
        (OblivionPhysicsMaterial::Cloth, OblivionImpactWeight::Light) => &PHY_CLOTH_L,
        (OblivionPhysicsMaterial::Cloth, OblivionImpactWeight::Medium) => &PHY_CLOTH_M,
        (OblivionPhysicsMaterial::Cloth, OblivionImpactWeight::Heavy) => &PHY_CLOTH_H,
        (OblivionPhysicsMaterial::Earth, OblivionImpactWeight::Light) => &PHY_EARTH_L,
        (OblivionPhysicsMaterial::Earth, OblivionImpactWeight::Medium) => &PHY_EARTH_M,
        (OblivionPhysicsMaterial::Earth, OblivionImpactWeight::Heavy) => &PHY_EARTH_H,
        (OblivionPhysicsMaterial::Glass, OblivionImpactWeight::Light) => &PHY_GLASS_L,
        (OblivionPhysicsMaterial::Glass, OblivionImpactWeight::Medium) => &PHY_GLASS_M,
        (OblivionPhysicsMaterial::Glass, OblivionImpactWeight::Heavy) => &PHY_GLASS_H,
        (OblivionPhysicsMaterial::Grass, OblivionImpactWeight::Light) => &PHY_GRASS_L,
        (OblivionPhysicsMaterial::Grass, OblivionImpactWeight::Medium) => &PHY_GRASS_M,
        (OblivionPhysicsMaterial::Grass, OblivionImpactWeight::Heavy) => &PHY_GRASS_H,
        (OblivionPhysicsMaterial::Metal, OblivionImpactWeight::Light) => &PHY_METAL_L,
        (OblivionPhysicsMaterial::Metal, OblivionImpactWeight::Medium) => &PHY_METAL_M,
        (OblivionPhysicsMaterial::Metal, OblivionImpactWeight::Heavy) => &PHY_METAL_H,
        (OblivionPhysicsMaterial::Organic, _) => &PHY_ORGANIC,
        (OblivionPhysicsMaterial::Stone, OblivionImpactWeight::Light) => &PHY_STONE_L,
        (OblivionPhysicsMaterial::Stone, OblivionImpactWeight::Medium) => &PHY_STONE_M,
        (OblivionPhysicsMaterial::Stone, OblivionImpactWeight::Heavy) => &PHY_STONE_H,
        (OblivionPhysicsMaterial::Water, OblivionImpactWeight::Light) => &PHY_WATER_L,
        (OblivionPhysicsMaterial::Water, OblivionImpactWeight::Medium) => &PHY_WATER_M,
        (OblivionPhysicsMaterial::Water, OblivionImpactWeight::Heavy) => &PHY_WATER_H,
        (OblivionPhysicsMaterial::Wood, OblivionImpactWeight::Light) => &PHY_WOOD_L,
        (OblivionPhysicsMaterial::Wood, OblivionImpactWeight::Medium) => &PHY_WOOD_M,
        (OblivionPhysicsMaterial::Wood, OblivionImpactWeight::Heavy) => &PHY_WOOD_H,
    };
    table[variant_idx % table.len()]
}

// ============================================================================
// 3. Underwater / Swimming / Breath / Audio Muffle / Lava / Nirnroot
// ============================================================================

#[allow(dead_code)]
pub const NIRNROOT_HUM_SFX: &str = "sound\\fx\\ambient\\amb_nirnroot_lp.wav";
#[allow(dead_code)]
pub const LAVA_CAUSTICS_TEXTURE: &str = "textures\\fire\\lava\\caustics_001.dds";
#[allow(dead_code)]
pub const LAVA_CAUSTICS_GLOW_TEXTURE: &str = "textures\\fire\\lava\\caustics_001_g.dds";

/// Default breath, drowning, lava, and underwater audio/fog tuning [design].
pub const DEFAULT_BASE_BREATH_SECS: f32 = 15.0;
pub const DROWNING_DPS: f32 = 10.0;
pub const LAVA_DPS: f32 = 30.0;
pub const WATER_LOWPASS_MUFFLE_FACTOR: f32 = 0.25;
pub const WATER_FOG_COLOR_RGB: [u8; 3] = [28, 72, 92];
pub const WATER_FOG_DENSITY: f32 = 0.045;
pub const LAVA_FOG_COLOR_RGB: [u8; 3] = [196, 62, 18];
pub const LAVA_FOG_DENSITY: f32 = 0.14;

/// Maximum underwater breath capacity in seconds scaled by Endurance.
pub fn max_breath_for_endurance(endurance: f32) -> f32 {
    let e = if endurance.is_finite() { endurance.clamp(0.0, 100.0) } else { 40.0 };
    DEFAULT_BASE_BREATH_SECS + e * 0.25
}

/// Output produced each tick by [`tick_water_environment`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaterEnvStep {
    pub swimming: bool,
    pub drowning: bool,
    pub drowning_damage: f32,
    pub lava_damage: f32,
    pub audio_muffle_factor: f32,
    pub fog_color_rgb: Option<[u8; 3]>,
    pub fog_density: f32,
    pub breath_ratio: f32,
}

/// Runtime water/lava environment state for the active player camera/body.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct OblivionWaterEnvState {
    pub breath_remaining_secs: f32,
    pub max_breath_secs: f32,
    pub swimming: bool,
    pub eye_submerged: bool,
    pub body_submerged: bool,
    pub in_lava: bool,
    pub has_water_breathing: bool,
    pub endurance: f32,
    pub audio_muffle_factor: f32,
    pub fog_color_rgb: Option<[u8; 3]>,
    pub fog_density: f32,
    pub last_step: WaterEnvStep,
}

impl Default for OblivionWaterEnvState {
    fn default() -> Self {
        let max_breath = max_breath_for_endurance(40.0);
        Self {
            breath_remaining_secs: max_breath,
            max_breath_secs: max_breath,
            swimming: false,
            eye_submerged: false,
            body_submerged: false,
            in_lava: false,
            has_water_breathing: false,
            endurance: 40.0,
            audio_muffle_factor: 1.0,
            fog_color_rgb: None,
            fog_density: 0.0,
            last_step: WaterEnvStep {
                swimming: false,
                drowning: false,
                drowning_damage: 0.0,
                lava_damage: 0.0,
                audio_muffle_factor: 1.0,
                fog_color_rgb: None,
                fog_density: 0.0,
                breath_ratio: 1.0,
            },
        }
    }
}

/// Advances underwater breath, drowning damage, audio low-pass muffle, fog, and lava DPS.
pub fn tick_water_environment(
    state: &mut OblivionWaterEnvState,
    dt: f32,
    eye_submerged: bool,
    body_submerged: bool,
    in_lava: bool,
    has_water_breathing: bool,
    endurance: f32,
) -> WaterEnvStep {
    let step_dt = if dt.is_finite() && dt > 0.0 { dt } else { 0.0 };
    state.max_breath_secs = max_breath_for_endurance(endurance);
    state.swimming = body_submerged || eye_submerged;
    state.eye_submerged = eye_submerged;
    state.body_submerged = body_submerged;
    state.in_lava = in_lava;
    state.has_water_breathing = has_water_breathing;
    state.endurance = endurance;

    let mut drowning = false;
    let mut drowning_damage = 0.0;
    if eye_submerged && !has_water_breathing {
        state.breath_remaining_secs = (state.breath_remaining_secs - step_dt).max(0.0);
        if state.breath_remaining_secs <= 0.0 {
            drowning = true;
            drowning_damage = DROWNING_DPS * step_dt;
        }
    } else {
        state.breath_remaining_secs = state.max_breath_secs;
    }

    let lava_damage = if in_lava { LAVA_DPS * step_dt } else { 0.0 };

    let (audio_muffle_factor, fog_color_rgb, fog_density) = if eye_submerged {
        if in_lava {
            (WATER_LOWPASS_MUFFLE_FACTOR, Some(LAVA_FOG_COLOR_RGB), LAVA_FOG_DENSITY)
        } else {
            (WATER_LOWPASS_MUFFLE_FACTOR, Some(WATER_FOG_COLOR_RGB), WATER_FOG_DENSITY)
        }
    } else if in_lava {
        (1.0, Some(LAVA_FOG_COLOR_RGB), LAVA_FOG_DENSITY * 0.5)
    } else {
        (1.0, None, 0.0)
    };

    state.audio_muffle_factor = audio_muffle_factor;
    state.fog_color_rgb = fog_color_rgb;
    state.fog_density = fog_density;

    let breath_ratio = if state.max_breath_secs > 0.0 {
        (state.breath_remaining_secs / state.max_breath_secs).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let out = WaterEnvStep {
        swimming: state.swimming,
        drowning,
        drowning_damage,
        lava_damage,
        audio_muffle_factor,
        fog_color_rgb,
        fog_density,
        breath_ratio,
    };
    state.last_step = out;
    out
}

// ============================================================================
// 4. Weather / Sky / Secunda Second Moon / Thunder / Interior Light Flicker
// ============================================================================

#[allow(dead_code)]
pub const SKY_CLOUDS_OBLIVION_NIF: &str = "meshes\\sky\\clouds_oblivion.nif";
#[allow(dead_code)]
pub const SKY_STARS_OBLIVION_NIF: &str = "meshes\\sky\\stars_oblivion.nif";
pub const SKY_RAIN_LIGHT_NIF: &str = "meshes\\sky\\rainlight.nif";
pub const SKY_RAIN_HEAVY_NIF: &str = "meshes\\sky\\rainheavy.nif";
pub const SKY_SNOW_NIF: &str = "meshes\\sky\\snow.nif";
#[allow(dead_code)]
pub const MASSER_FULL_TEXTURE: &str = "textures\\sky\\masser_full.dds";

const AMB_WIND_LIGHT: [&str; 1] = ["sound\\fx\\ambient\\amb_windlight_lp.wav"];
const AMB_WIND_MEDIUM: [&str; 1] = ["sound\\fx\\ambient\\amb_windmedium_lp.wav"];
const AMB_RAIN: [&str; 2] = [
    "sound\\fx\\ambient\\amb_rain_lp.wav",
    "sound\\fx\\ambient\\amb_windmedium_lp.wav",
];
const AMB_THUNDERSTORM: [&str; 2] = [
    "sound\\fx\\ambient\\amb_rainstorm_lp.wav",
    "sound\\fx\\ambient\\amb_windheavy_lp.wav",
];
const AMB_THUNDER_CLOSE: [&str; 4] = [
    "sound\\fx\\ambient\\thunder\\amb_thunder_01.wav",
    "sound\\fx\\ambient\\thunder\\amb_thunder_02.wav",
    "sound\\fx\\ambient\\thunder\\amb_thunder_03.wav",
    "sound\\fx\\ambient\\thunder\\amb_thunder_04.wav",
];
const AMB_THUNDER_DISTANT: [&str; 4] = [
    "sound\\fx\\ambient\\thunderdistant\\amb_thunderdistant_01.wav",
    "sound\\fx\\ambient\\thunderdistant\\amb_thunderdistant_02.wav",
    "sound\\fx\\ambient\\thunderdistant\\amb_thunderdistant_03.wav",
    "sound\\fx\\ambient\\thunderdistant\\amb_thunderdistant_04.wav",
];

/// Oblivion weather archetypes mapped to verified precipitation meshes and ambient audio.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OblivionWeatherKind {
    Clear,
    Cloudy,
    Overcast,
    Fog,
    Rain,
    Thunderstorm,
    Snow,
}

/// The 8 lunar phases of Secunda (Oblivion's smaller moon), verified in `Oblivion - Textures`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SecundaPhase {
    New,
    OneWax,
    HalfWax,
    ThreeWax,
    Full,
    ThreeWan,
    HalfWan,
    OneWan,
}

impl SecundaPhase {
    /// Returns the verified lowercase BSA texture path for this Secunda lunar phase.
    #[allow(dead_code)]
    pub const fn texture_path(self) -> &'static str {
        match self {
            Self::New => "textures\\sky\\secunda_new.dds",
            Self::OneWax => "textures\\sky\\secunda_one_wax.dds",
            Self::HalfWax => "textures\\sky\\secunda_half_wax.dds",
            Self::ThreeWax => "textures\\sky\\secunda_three_wax.dds",
            Self::Full => "textures\\sky\\secunda_full.dds",
            Self::ThreeWan => "textures\\sky\\secunda_three_wan.dds",
            Self::HalfWan => "textures\\sky\\secunda_half_wan.dds",
            Self::OneWan => "textures\\sky\\secunda_one_wan.dds",
        }
    }

    /// Maps an in-game day counter onto Secunda's 8-phase lunar cycle.
    pub const fn from_day_index(day: u32) -> Self {
        match day % 8 {
            0 => Self::New,
            1 => Self::OneWax,
            2 => Self::HalfWax,
            3 => Self::ThreeWax,
            4 => Self::Full,
            5 => Self::ThreeWan,
            6 => Self::HalfWan,
            _ => Self::OneWan,
        }
    }
}

/// Returns the verified sky precipitation NIF for `kind`, or `None` when dry.
pub const fn weather_precip_mesh(kind: OblivionWeatherKind) -> Option<&'static str> {
    match kind {
        OblivionWeatherKind::Rain => Some(SKY_RAIN_LIGHT_NIF),
        OblivionWeatherKind::Thunderstorm => Some(SKY_RAIN_HEAVY_NIF),
        OblivionWeatherKind::Snow => Some(SKY_SNOW_NIF),
        OblivionWeatherKind::Clear
        | OblivionWeatherKind::Cloudy
        | OblivionWeatherKind::Overcast
        | OblivionWeatherKind::Fog => None,
    }
}

/// Returns the verified looping ambient audio stems for `kind`.
pub fn weather_ambient_sfx(kind: OblivionWeatherKind) -> &'static [&'static str] {
    match kind {
        OblivionWeatherKind::Clear | OblivionWeatherKind::Cloudy | OblivionWeatherKind::Snow => {
            &AMB_WIND_LIGHT
        }
        OblivionWeatherKind::Overcast | OblivionWeatherKind::Fog => &AMB_WIND_MEDIUM,
        OblivionWeatherKind::Rain => &AMB_RAIN,
        OblivionWeatherKind::Thunderstorm => &AMB_THUNDERSTORM,
    }
}

/// Returns a verified close or distant thunder SFX path.
pub fn thunder_sfx_path(distant: bool, variant_idx: usize) -> &'static str {
    let table = if distant { &AMB_THUNDER_DISTANT } else { &AMB_THUNDER_CLOSE };
    table[variant_idx % table.len()]
}

/// Smooth bounded flicker multiplier for interior Oblivion candles/braziers/torches.
#[allow(dead_code)]
pub fn interior_light_flicker_factor(time_secs: f32, phase: f32, speed: f32) -> f32 {
    let t = if time_secs.is_finite() { time_secs } else { 0.0 };
    let p = if phase.is_finite() { phase } else { 0.0 };
    let s = if speed.is_finite() { speed.max(0.0) } else { 1.0 };
    let raw = 0.90 + 0.10 * (t * s * 5.0 + p).sin() + 0.05 * (t * s * 11.3 + p * 1.7).cos();
    raw.clamp(0.75, 1.15)
}

/// Runtime Oblivion weather, thunder cadence, and Secunda lunar phase state.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct OblivionWeatherState {
    pub kind: OblivionWeatherKind,
    pub secunda_phase: SecundaPhase,
    pub day_index: u32,
    pub thunder_timer_secs: f32,
    pub thunder_interval_secs: f32,
    pub thunder_counter: usize,
    pub pending_thunder_sfx: Option<&'static str>,
    pub precip_mesh: Option<&'static str>,
    pub active_ambient_sfx: &'static [&'static str],
}

impl Default for OblivionWeatherState {
    fn default() -> Self {
        Self {
            kind: OblivionWeatherKind::Clear,
            secunda_phase: SecundaPhase::from_day_index(0),
            day_index: 0,
            thunder_timer_secs: 0.0,
            thunder_interval_secs: 14.0,
            thunder_counter: 0,
            pending_thunder_sfx: None,
            precip_mesh: weather_precip_mesh(OblivionWeatherKind::Clear),
            active_ambient_sfx: weather_ambient_sfx(OblivionWeatherKind::Clear),
        }
    }
}

// ============================================================================
// 5. Horse Rig & Mount Hook (NO "Rider" node in horse skeleton.nif!)
// ============================================================================

#[allow(dead_code)]
pub const HORSE_SKELETON_NIF: &str = "meshes\\creatures\\horse\\skeleton.nif";
pub const HORSE_ATTACH_BONE: &str = "Bip02 Spine1";
#[allow(dead_code)]
pub const HORSE_FALLBACK_ATTACH_BONE: &str = "Bip02 Pelvis";
#[allow(dead_code)]
pub const HORSE_MOUNT_KF: &str = "meshes\\creatures\\horse\\idleanims\\horsemount.kf";
#[allow(dead_code)]
pub const HORSE_DISMOUNT_KF: &str = "meshes\\creatures\\horse\\idleanims\\horsedismount.kf";
pub const HORSE_IDLE_KF: &str = "meshes\\creatures\\horse\\idle.kf";
pub const HORSE_FORWARD_KF: &str = "meshes\\creatures\\horse\\forward.kf";
pub const HORSE_FAST_FORWARD_KF: &str = "meshes\\creatures\\horse\\fastforward.kf";
pub const HORSE_BACKWARD_KF: &str = "meshes\\creatures\\horse\\backward.kf";
pub const HORSE_JUMP_START_KF: &str = "meshes\\creatures\\horse\\jumpstart.kf";
pub const HORSE_JUMP_LOOP_KF: &str = "meshes\\creatures\\horse\\jumploop.kf";
#[allow(dead_code)]
pub const HORSE_JUMP_LAND_KF: &str = "meshes\\creatures\\horse\\jumpland.kf";
pub const HORSE_SWIM_BACKWARD_KF: &str = "meshes\\creatures\\horse\\swimbackward.kf";
pub const HORSE_SWIM_FORWARD_KF: &str = "meshes\\creatures\\horse\\swimforward.kf";
pub const HORSE_SWIM_IDLE_KF: &str = "meshes\\creatures\\horse\\swimidle.kf";

/// Official `DLCHorseArmor.bsa` armor variants.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OblivionHorseArmorKind {
    None,
    Elven,
    Steel,
}

/// Verified body + bridle NIF paths for an armored horse.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HorseArmorNifs {
    pub body: &'static str,
    pub bridle: &'static str,
}

/// Returns the verified `DLCHorseArmor.bsa` NIF pair for `armor_kind`, or `None` when unarmored.
#[allow(dead_code)]
pub const fn horse_armor_nifs(armor_kind: OblivionHorseArmorKind) -> Option<HorseArmorNifs> {
    match armor_kind {
        OblivionHorseArmorKind::None => None,
        OblivionHorseArmorKind::Elven => Some(HorseArmorNifs {
            body: "meshes\\creatures\\horse\\armorelven.nif",
            bridle: "meshes\\creatures\\horse\\bridleelven.nif",
        }),
        OblivionHorseArmorKind::Steel => Some(HorseArmorNifs {
            body: "meshes\\creatures\\horse\\armorsteel.nif",
            bridle: "meshes\\creatures\\horse\\bridlesteel.nif",
        }),
    }
}

/// Selects the verified horse creature KF animation path for the current movement state.
pub fn horse_locomotion_kf(speed_ratio: f32, airborne: bool, swimming: bool) -> &'static str {
    let s = if speed_ratio.is_finite() { speed_ratio } else { 0.0 };
    if swimming {
        return if s < -0.05 {
            HORSE_SWIM_BACKWARD_KF
        } else if s > 0.05 {
            HORSE_SWIM_FORWARD_KF
        } else {
            HORSE_SWIM_IDLE_KF
        };
    }
    if airborne {
        return if s.abs() > 0.15 {
            HORSE_JUMP_LOOP_KF
        } else {
            HORSE_JUMP_START_KF
        };
    }
    if s < -0.05 {
        HORSE_BACKWARD_KF
    } else if s > 0.65 {
        HORSE_FAST_FORWARD_KF
    } else if s > 0.05 {
        HORSE_FORWARD_KF
    } else {
        HORSE_IDLE_KF
    }
}

/// Picks the real attach bone from the horse skeleton (`Bip02 Spine1`, fallback `Bip02 Pelvis`).
#[allow(dead_code)]
pub fn resolve_horse_attach_bone(available_bones: &[&str]) -> &'static str {
    if available_bones.contains(&HORSE_ATTACH_BONE) {
        HORSE_ATTACH_BONE
    } else {
        HORSE_FALLBACK_ATTACH_BONE
    }
}

/// Runtime player mount state tracking active horse animation, live entity binding,
/// verified `Bip02 Spine1` attachment, armor NIFs, and Shadowmere unconscious storage.
#[derive(Resource, Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub struct OblivionHorseMountState {
    pub mounted: bool,
    pub mount_form_id: Option<u32>,
    pub mounted_entity: Option<Entity>,
    pub attach_bone: &'static str,
    pub attach_bone_entity: Option<Entity>,
    pub armor_kind: OblivionHorseArmorKind,
    pub armor_attached_entity: Option<Entity>,
    pub horse_state: Option<HorseState>,
    pub shadowmere_storage: BTreeMap<FormId, u32>,
    pub shadowmere_storage_open: bool,
    pub speed_ratio: f32,
    pub airborne: bool,
    pub swimming: bool,
    pub active_kf: &'static str,
}

impl Default for OblivionHorseMountState {
    fn default() -> Self {
        Self {
            mounted: false,
            mount_form_id: None,
            mounted_entity: None,
            attach_bone: HORSE_ATTACH_BONE,
            attach_bone_entity: None,
            armor_kind: OblivionHorseArmorKind::None,
            armor_attached_entity: None,
            horse_state: None,
            shadowmere_storage: BTreeMap::new(),
            shadowmere_storage_open: false,
            speed_ratio: 0.0,
            airborne: false,
            swimming: false,
            active_kf: HORSE_IDLE_KF,
        }
    }
}

// ============================================================================
// 6. Live World Visual Markers, Leveled Cell Spawns, RPG/Stealth & Interactables
// ============================================================================

/// Marker on the spawned left-hand `Torch02` BSA NIF root entity.
#[derive(Component)]
pub struct OblivionTorchVisual {
    pub lit: bool,
}

/// Marker on the live Bevy `PointLight` paired with `Torch02`.
#[derive(Component)]
pub struct OblivionTorchLight;

/// Marker on the Secunda lunar billboard quad displaying verified `textures\sky\secunda_*.dds`.
#[derive(Component)]
pub struct OblivionSecundaMoonDisc {
    pub shown_phase: Option<SecundaPhase>,
}

/// Marker on the active BSA weather precipitation NIF (`rainlight.nif`/`rainheavy.nif`/`snow.nif`).
#[derive(Component)]
pub struct OblivionPrecipVisual {
    pub mesh_path: &'static str,
}

/// Marker on a spawned `DLCHorseArmor.bsa` barding mesh attached to a mounted horse.
#[derive(Component)]
pub struct OblivionHorseArmorVisual;

/// Resolved leveled entry spawned for a cell (`LVLC`/`LVLI`/`LVSP`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedLeveledSpawn {
    pub list_form_id: FormId,
    pub kind: LeveledListKind,
    pub resolved: Vec<(FormId, u16)>,
}

/// Live `LVLC`/`LVLI`/`LVSP` registry and 73-hour cell respawn tracker.
#[derive(Resource, Debug, Default, Clone)]
pub struct OblivionLeveledWorldState {
    pub lists_loaded: bool,
    pub lists: BTreeMap<FormId, LeveledListDef>,
    pub respawn_tracker: CellRespawnTracker,
    pub active_cell_id: Option<u32>,
    pub cell_spawns: BTreeMap<u32, Vec<ResolvedLeveledSpawn>>,
}

/// Live Oblivion 17-GMST Stealth Detection & sneak-attack state computed each frame.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct OblivionStealthState {
    pub detection_level: f32,
    pub status: StealthStatus,
    pub alert_tier: StealthAlertTier,
    pub sneaking: bool,
    pub current_light_level: f32,
    pub nearest_detector: Option<FormId>,
    pub last_sneak_mult: f32,
    pub pickpocket_cooldowns: PickpocketCooldownTracker,
}

impl Default for OblivionStealthState {
    fn default() -> Self {
        Self {
            detection_level: -25.0,
            status: StealthStatus::Hidden,
            alert_tier: StealthAlertTier::Unseen,
            sneaking: false,
            current_light_level: 25.0,
            nearest_detector: None,
            last_sneak_mult: 1.0,
            pickpocket_cooldowns: PickpocketCooldownTracker::default(),
        }
    }
}

/// Live GAP-09 movement speed & active 84 Mastery Perk runtime snapshot.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct OblivionProgressionRuntime {
    pub effective_speed: f32,
    pub over_encumbered: bool,
    pub worn_weight: f32,
    pub race_height: f32,
    pub perks: MasteryPerkEffects,
    pub air_time_secs: f32,
    pub was_jumping: bool,
    pub last_fall_damage: f32,
    pub last_jump_fatigue_cost: f32,
}

impl Default for OblivionProgressionRuntime {
    fn default() -> Self {
        let defaults = OblivionCharacterState::default();
        Self {
            effective_speed: 106.0,
            over_encumbered: false,
            worn_weight: 0.0,
            race_height: 1.0,
            perks: evaluate_mastery_perks(&defaults),
            air_time_secs: 0.0,
            was_jumping: false,
            last_fall_damage: 0.0,
            last_jump_fatigue_cost: 30.0,
        }
    }
}

/// Live world interactable states: Flora/Nirnroot, Beds -> Sleep-to-Level-Up, 35 Ayleid Wells,
/// 20 Doomstones, 3 Runestones, and timed Dungeon Traps.
#[derive(Resource, Debug, Default, Clone)]
pub struct OblivionInteractablesState {
    pub flora_nodes: BTreeMap<FormId, FloraNode>,
    pub nirnroot: NirnrootTracker,
    pub ayleid_wells: AyleidWellTracker,
    pub doomstones: DoomstoneTracker,
    pub runestones: RunestoneTracker,
    pub traps: BTreeMap<FormId, AyleidTrapState>,
    pub pending_sleep_level_up: Option<SleepLevelUpSession>,
    pub active_nirnroot_hum_sfx: Option<&'static str>,
    pub last_activated_summary: Option<String>,
    pub well_rng_counter: u64,
    pub harvested_refs: BTreeSet<u32>,
}

/// Builds a 4-vertex textured billboard quad mesh (no synthetic 3D Bevy primitives).
fn build_billboard_quad_mesh(size: f32) -> Mesh {
    let half = size * 0.5;
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [-half, -half, 0.0],
            [half, -half, 0.0],
            [half, half, 0.0],
            [-half, half, 0.0],
        ],
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        vec![[0.0, 0.0, 1.0]; 4],
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
    );
    mesh.insert_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
    mesh
}

/// Maps live `SkyState::weather` fields onto `OblivionWeatherKind`.
pub fn weather_kind_from_sky(weather: &fnv_world::sky::Weather) -> OblivionWeatherKind {
    if let Some(ref model) = weather.precipitation_model {
        let low = model.to_ascii_lowercase();
        if low.contains("snow") {
            return OblivionWeatherKind::Snow;
        }
        if low.contains("rainheavy") || weather.lightning_frequency > 0 {
            return OblivionWeatherKind::Thunderstorm;
        }
        if low.contains("rain") {
            return OblivionWeatherKind::Rain;
        }
    }
    if (weather.classification & 0x08) != 0 {
        return OblivionWeatherKind::Snow;
    }
    if (weather.classification & 0x04) != 0 || weather.rainy {
        return if weather.lightning_frequency > 0 {
            OblivionWeatherKind::Thunderstorm
        } else {
            OblivionWeatherKind::Rain
        };
    }
    if let Some(ref edid) = weather.edid {
        let low = edid.to_ascii_lowercase();
        if low.contains("fog") {
            return OblivionWeatherKind::Fog;
        }
        if low.contains("overcast") {
            return OblivionWeatherKind::Overcast;
        }
        if low.contains("cloud") {
            return OblivionWeatherKind::Cloudy;
        }
    }
    if (weather.classification & 0x02) != 0 {
        OblivionWeatherKind::Cloudy
    } else {
        OblivionWeatherKind::Clear
    }
}

/// Evaluates Oblivion's effective sneak or power-attack multiplier (`GAP-02`: 6x 1H/H2H,
/// 3x bow, 1x 2H/spells, `max(sneak, power_attack)` never stacks).
pub fn evaluate_oblivion_attack_multiplier(
    kind: SneakAttackKind,
    sneak_skill: u8,
    undetected: bool,
    power_attack_mult: f32,
) -> f32 {
    let sneak_mult = if undetected {
        sneak_attack_multiplier(kind, sneak_skill)
    } else {
        1.0
    };
    effective_sneak_or_power_attack_multiplier(sneak_mult, power_attack_mult)
}

/// Validates a reverse-pickpocket item placement (`GAP-24`: strictly 0-weight items only).
pub fn validate_oblivion_reverse_pickpocket(item_weight: f32) -> bool {
    can_reverse_pickpocket_item(item_weight)
}

/// Commits a pending Bed Sleep-to-Level-Up session on `game.player.oblivion`.
#[allow(dead_code)]
pub fn commit_pending_sleep_level_up(
    interactables: &mut OblivionInteractablesState,
    state: &mut OblivionCharacterState,
    chosen: [OblivionAttribute; 3],
) -> Option<u32> {
    let session = interactables.pending_sleep_level_up.as_ref()?;
    match session.commit(state, chosen) {
        Ok(new_level) => {
            interactables.pending_sleep_level_up = None;
            Some(new_level)
        }
        Err(_) => None,
    }
}

// ============================================================================
// Bevy Plugin & Gated Update Systems
// ============================================================================

/// Bevy plugin registering Oblivion world-environment resources and live update systems.
pub struct OblivionWorldPlugin;

impl Plugin for OblivionWorldPlugin {
    fn build(&self, app: &mut App) {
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

fn step_torch_state(torch: &mut OblivionTorchState, elapsed_secs: f32, dt: f32, eye_submerged: bool) {
    torch.pending_sfx = None;
    let step_dt = if dt.is_finite() && dt > 0.0 { dt } else { 0.0 };
    if torch.equipped_left_hand && eye_submerged && !torch.submerged_extinguished {
        torch.submerged_extinguished = true;
        torch.pending_sfx = Some(TORCH02_SFX_EXTINGUISH);
    }
    let lit = torch.equipped_left_hand && !torch.submerged_extinguished && torch.remaining_burn_secs > 0.0;
    if lit {
        torch.remaining_burn_secs = (torch.remaining_burn_secs - step_dt).max(0.0);
        if torch.remaining_burn_secs <= 0.0 {
            torch.pending_sfx = Some(TORCH02_SFX_EXTINGUISH);
        }
    }
    let now_lit = torch.equipped_left_hand && !torch.submerged_extinguished && torch.remaining_burn_secs > 0.0;
    torch.current_intensity = if now_lit {
        torch_flicker_intensity(elapsed_secs, torch.base_intensity)
    } else {
        0.0
    };
    torch.active_spec = torch_point_light_spec(now_lit, torch.current_intensity);
}

fn step_weather_state(weather: &mut OblivionWeatherState, dt: f32) {
    weather.secunda_phase = SecundaPhase::from_day_index(weather.day_index);
    weather.precip_mesh = weather_precip_mesh(weather.kind);
    weather.active_ambient_sfx = weather_ambient_sfx(weather.kind);
    weather.pending_thunder_sfx = None;

    if weather.kind != OblivionWeatherKind::Thunderstorm {
        weather.thunder_timer_secs = 0.0;
        return;
    }
    let step_dt = if dt.is_finite() && dt > 0.0 { dt } else { 0.0 };
    if !weather.thunder_timer_secs.is_finite() || weather.thunder_timer_secs < 0.0 {
        weather.thunder_timer_secs = 0.0;
    }
    weather.thunder_timer_secs += step_dt;
    let interval = if weather.thunder_interval_secs.is_finite() {
        weather.thunder_interval_secs.max(1.0)
    } else {
        1.0
    };
    if weather.thunder_timer_secs >= interval {
        weather.thunder_timer_secs -= interval;
        let distant = weather.thunder_counter % 2 == 1;
        weather.pending_thunder_sfx = Some(thunder_sfx_path(distant, weather.thunder_counter));
        weather.thunder_counter = weather.thunder_counter.wrapping_add(1);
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
    // Sync Torch02 equipped state if player carries a lit Torch02 in SimState.
    if let Some(s) = sim.as_deref() {
        if let Some(p) = s.world.peek(FormId::PLAYER_REF) {
            if let Some(inv) = p.inventory.as_ref() {
                let carries_torch = inv.count(FormId(TORCH02_FORM_ID)) > 0;
                if !carries_torch && torch.equipped_left_hand {
                    torch.equipped_left_hand = false;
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

    // Advance timed Dungeon Traps reset timers & Nirnroot proximity hum.
    for trap in interactables.traps.values_mut() {
        let _ = trap.tick_reset(dt);
    }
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
    leveled.active_cell_id = Some(cell_id);

    let game_hours = sky.as_deref().map_or(0.0, |s| {
        f64::from(s.days_passed.max(0.0)) * 24.0 + f64::from(s.hour.rem_euclid(24.0))
    });
    let cell_fid = FormId(cell_id);
    if leveled
        .respawn_tracker
        .should_respawn_next_whole_hour(cell_fid, game_hours)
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
) {
    if !nvf_assets::data::oblivion_game() {
        return;
    }
    let dt = time.delta_secs();
    if !dt.is_finite() || dt <= 0.0 {
        return;
    }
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

    // 1. Live GAP-19 vitals & continuous 21-skill XP mutations onto `game.player.oblivion`.
    {
        let obl = rt
            .game
            .player
            .oblivion
            .get_or_insert_with(OblivionCharacterState::default);
        tick_oblivion_vitals(obl, dt, running && !horse.mounted, stunted_magicka);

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
                        true,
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
                    let obl = rt
                        .game
                        .player
                        .oblivion
                        .get_or_insert_with(OblivionCharacterState::default);
                    let sneak_lvl = obl.skill(OblivionSkill::Sneak);
                    let chance = pickpocket_effective_chance(
                        sneak_lvl,
                        15,
                        25,
                        1.0,
                        false,
                        is_ragdolled,
                        is_essential,
                    );
                    let _ = apply_skill_use_event(obl, SkillUseEvent::SneakPickpocket);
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
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn torch02_spec_and_flicker_bounds() {
        let lit = torch_point_light_spec(true, 1.5);
        assert_eq!(lit.form_id, 0x0002_CF9F);
        assert_eq!(lit.mesh_path, "meshes\\lights\\torch02.nif");
        assert_eq!(lit.radius, 768.0);
        assert_eq!(lit.color_rgb, [184, 123, 69]);
        assert_eq!(lit.flags, 0x3B);
        assert_eq!(lit.loop_sfx, "sound\\fx\\itm\\itm_torchheld_lp.wav");
        assert_eq!(lit.equip_sfx, "sound\\fx\\itm\\itm_torchheld_equip.wav");
        assert_eq!(lit.extinguish_sfx, "sound\\fx\\itm\\itm_torchheld_ext.wav");

        let unlit = torch_point_light_spec(false, 1.5);
        assert_eq!(unlit.mesh_path, "meshes\\lights\\torch02noflame.nif");
        assert_eq!(unlit.intensity, 0.0);

        for i in 0..200 {
            let t = i as f32 * 0.13;
            let f = torch_flicker_intensity(t, 2.0);
            assert!(f >= 2.0 * TORCH_FLICKER_MIN_RATIO - 1e-4);
            assert!(f <= 2.0 * TORCH_FLICKER_MAX_RATIO + 1e-4);
        }
        assert_eq!(torch_flicker_intensity(1.0, 0.0), 0.0);
    }

    #[test]
    fn footstep_and_physics_collision_sfx_paths() {
        assert_eq!(footstep_sfx_path(OblivionSurfaceMaterial::Earth, false, 10), "sound\\fx\\fst\\earth\\fst_earth_11.wav");
        assert_eq!(footstep_sfx_path(OblivionSurfaceMaterial::Earth, true, 1), "sound\\fx\\fst\\earthland\\fst_earthland_02.wav");
        assert_eq!(footstep_sfx_path(OblivionSurfaceMaterial::Stone, false, 0), "sound\\fx\\fst\\stone\\fst_stone_01.wav");
        assert_eq!(footstep_sfx_path(OblivionSurfaceMaterial::HorseRide, false, 7), "sound\\fx\\fst\\horseride\\fst_horseride_08.wav");
        assert_eq!(footstep_sfx_path(OblivionSurfaceMaterial::Dodge, false, 0), "sound\\fx\\fst\\dodge\\fst_dodge.wav");
        assert_eq!(footstep_sfx_path(OblivionSurfaceMaterial::Dodge, false, 1), "sound\\fx\\fst\\dodge\\fst_dodgebackward.wav");

        assert_eq!(
            physics_collision_sfx_path(OblivionPhysicsMaterial::Chain, OblivionImpactWeight::Light, 0),
            "sound\\fx\\phy\\genericcollisions\\chain\\phy_chain_01.wav"
        );
        assert_eq!(
            physics_collision_sfx_path(OblivionPhysicsMaterial::Cloth, OblivionImpactWeight::Heavy, 1),
            "sound\\fx\\phy\\genericcollisions\\cloth\\heavy\\phy_cloth_h_02.wav"
        );
        assert_eq!(
            physics_collision_sfx_path(OblivionPhysicsMaterial::Metal, OblivionImpactWeight::Medium, 3),
            "sound\\fx\\phy\\genericcollisions\\metal\\medium\\phy_metal_m_04.wav"
        );
    }

    #[test]
    fn water_breath_muffle_and_lava() {
        let mut water = OblivionWaterEnvState::default();
        let step1 = tick_water_environment(&mut water, 2.0, true, true, false, false, 40.0);
        assert!(step1.swimming);
        assert!(!step1.drowning);
        assert_eq!(step1.audio_muffle_factor, WATER_LOWPASS_MUFFLE_FACTOR);
        assert_eq!(step1.fog_color_rgb, Some(WATER_FOG_COLOR_RGB));

        let step2 = tick_water_environment(&mut water, 30.0, true, true, false, false, 40.0);
        assert!(step2.drowning);
        assert!(step2.drowning_damage > 0.0);

        let lava = tick_water_environment(&mut water, 1.0, false, true, true, true, 40.0);
        assert!(!lava.drowning);
        assert_eq!(lava.lava_damage, LAVA_DPS);
        assert_eq!(lava.fog_color_rgb, Some(LAVA_FOG_COLOR_RGB));
    }

    #[test]
    fn weather_secunda_thunder_and_flicker() {
        let phases = [
            SecundaPhase::New,
            SecundaPhase::OneWax,
            SecundaPhase::HalfWax,
            SecundaPhase::ThreeWax,
            SecundaPhase::Full,
            SecundaPhase::ThreeWan,
            SecundaPhase::HalfWan,
            SecundaPhase::OneWan,
        ];
        for (i, phase) in phases.iter().enumerate() {
            assert_eq!(SecundaPhase::from_day_index(i as u32), *phase);
            assert!(phase.texture_path().starts_with("textures\\sky\\secunda_"));
            assert!(phase.texture_path().ends_with(".dds"));
        }
        assert_eq!(weather_precip_mesh(OblivionWeatherKind::Rain), Some("meshes\\sky\\rainlight.nif"));
        assert_eq!(weather_precip_mesh(OblivionWeatherKind::Thunderstorm), Some("meshes\\sky\\rainheavy.nif"));
        assert_eq!(weather_precip_mesh(OblivionWeatherKind::Snow), Some("meshes\\sky\\snow.nif"));
        assert_eq!(weather_precip_mesh(OblivionWeatherKind::Clear), None);
        assert_eq!(thunder_sfx_path(false, 0), "sound\\fx\\ambient\\thunder\\amb_thunder_01.wav");
        assert_eq!(thunder_sfx_path(true, 3), "sound\\fx\\ambient\\thunderdistant\\amb_thunderdistant_04.wav");

        let f = interior_light_flicker_factor(3.7, 0.5, 1.2);
        assert!((0.75..=1.15).contains(&f));
    }

    #[test]
    fn horse_rig_uses_real_bip02_bones_and_kfs() {
        assert!(!HORSE_ATTACH_BONE.to_ascii_lowercase().contains("rider"));
        assert_eq!(HORSE_ATTACH_BONE, "Bip02 Spine1");
        assert_eq!(HORSE_FALLBACK_ATTACH_BONE, "Bip02 Pelvis");
        assert_eq!(resolve_horse_attach_bone(&["Bip02 Pelvis", "Bip02 Spine1"]), "Bip02 Spine1");
        assert_eq!(resolve_horse_attach_bone(&["Bip02 Pelvis"]), "Bip02 Pelvis");

        assert_eq!(horse_locomotion_kf(0.0, false, false), "meshes\\creatures\\horse\\idle.kf");
        assert_eq!(horse_locomotion_kf(0.4, false, false), "meshes\\creatures\\horse\\forward.kf");
        assert_eq!(horse_locomotion_kf(0.9, false, false), "meshes\\creatures\\horse\\fastforward.kf");
        assert_eq!(horse_locomotion_kf(-0.3, false, false), "meshes\\creatures\\horse\\backward.kf");
        assert_eq!(horse_locomotion_kf(0.0, true, false), "meshes\\creatures\\horse\\jumpstart.kf");
        assert_eq!(horse_locomotion_kf(0.5, true, false), "meshes\\creatures\\horse\\jumploop.kf");
        assert_eq!(horse_locomotion_kf(-0.2, false, true), "meshes\\creatures\\horse\\swimbackward.kf");

        let elven = horse_armor_nifs(OblivionHorseArmorKind::Elven);
        assert_eq!(
            elven.map(|a| (a.body, a.bridle)),
            Some(("meshes\\creatures\\horse\\armorelven.nif", "meshes\\creatures\\horse\\bridleelven.nif"))
        );
        let steel = horse_armor_nifs(OblivionHorseArmorKind::Steel);
        assert_eq!(
            steel.map(|a| (a.body, a.bridle)),
            Some(("meshes\\creatures\\horse\\armorsteel.nif", "meshes\\creatures\\horse\\bridlesteel.nif"))
        );
        assert_eq!(horse_armor_nifs(OblivionHorseArmorKind::None), None);
    }

    #[test]
    fn fnv_gate_default_is_false() {
        assert!(!nvf_assets::data::oblivion_game());
    }

    #[test]
    fn world_helpers_attack_mult_weather_and_quad_mesh() {
        // GAP-02: 6x 1H, 3x bow, 1x 2H/spells, max(sneak, power) never stacks.
        assert_eq!(evaluate_oblivion_attack_multiplier(SneakAttackKind::OneHandedMelee, 25, true, 3.0), 6.0);
        assert_eq!(evaluate_oblivion_attack_multiplier(SneakAttackKind::Bow, 25, true, 1.0), 3.0);
        assert_eq!(evaluate_oblivion_attack_multiplier(SneakAttackKind::TwoHandedMelee, 100, true, 2.5), 2.5);
        assert_eq!(evaluate_oblivion_attack_multiplier(SneakAttackKind::Spell, 100, true, 1.0), 1.0);
        assert!(validate_oblivion_reverse_pickpocket(0.0));
        assert!(!validate_oblivion_reverse_pickpocket(0.5));

        // Weather mapping from live SkyState::weather.
        let rain_w = fnv_world::sky::Weather {
            precipitation_model: Some("Sky\\RainLight.NIF".to_string()),
            classification: 4,
            ..Default::default()
        };
        assert_eq!(weather_kind_from_sky(&rain_w), OblivionWeatherKind::Rain);
        let storm_w = fnv_world::sky::Weather {
            precipitation_model: Some("Sky\\RainHeavy.NIF".to_string()),
            lightning_frequency: 120,
            classification: 4,
            ..Default::default()
        };
        assert_eq!(weather_kind_from_sky(&storm_w), OblivionWeatherKind::Thunderstorm);
        let snow_w = fnv_world::sky::Weather {
            precipitation_model: Some("Sky\\Snow.NIF".to_string()),
            classification: 8,
            ..Default::default()
        };
        assert_eq!(weather_kind_from_sky(&snow_w), OblivionWeatherKind::Snow);

        // Explicit 4-vertex billboard quad mesh (zero synthetic 3D Bevy primitives).
        let quad = build_billboard_quad_mesh(100.0);
        assert_eq!(quad.count_vertices(), 4);
    }
}
