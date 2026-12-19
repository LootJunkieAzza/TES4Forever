//! Oblivion (TES4) world-environment helpers and Bevy state plugin:
//! - Left-hand Torch (`Torch02 = 0x0002CF9F`) light spec, flicker, and SFX
//! - Surface footstep and generic physics collision SFX mapped to verified BSA paths
//! - Underwater swimming, breath drain, drowning, audio muffle, fog, and lava DPS
//! - Weather precipitation meshes, ambient wind/rain/thunder SFX, and Secunda lunar phases
//! - Horse creature skeleton attach bone (`Bip02 Spine1` / `Bip02 Pelvis`) and KF selectors
//!
//! Strictly gated on [`nvf_assets::data::oblivion_game`] so Fallout: New Vegas and TTW
//! behavior is completely untouched.

use bevy::prelude::*;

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

/// Runtime player mount state tracking active horse animation and verified bone attachment.
#[derive(Resource, Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub struct OblivionHorseMountState {
    pub mounted: bool,
    pub mount_form_id: Option<u32>,
    pub attach_bone: &'static str,
    pub armor_kind: OblivionHorseArmorKind,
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
            attach_bone: HORSE_ATTACH_BONE,
            armor_kind: OblivionHorseArmorKind::None,
            speed_ratio: 0.0,
            airborne: false,
            swimming: false,
            active_kf: HORSE_IDLE_KF,
        }
    }
}

// ============================================================================
// Bevy Plugin & Gated Update System
// ============================================================================

/// Bevy plugin registering Oblivion world-environment resources and update logic.
pub struct OblivionWorldPlugin;

impl Plugin for OblivionWorldPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OblivionTorchState>()
            .init_resource::<OblivionWaterEnvState>()
            .init_resource::<OblivionWeatherState>()
            .init_resource::<OblivionHorseMountState>()
            .add_systems(Update, tick_oblivion_world);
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

fn tick_oblivion_world(
    time: Res<Time>,
    mut torch: ResMut<OblivionTorchState>,
    mut water: ResMut<OblivionWaterEnvState>,
    mut weather: ResMut<OblivionWeatherState>,
    mut horse: ResMut<OblivionHorseMountState>,
) {
    if !nvf_assets::data::oblivion_game() {
        return;
    }
    let elapsed = time.elapsed_secs();
    let dt = time.delta_secs();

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

    if horse.mounted {
        horse.active_kf = horse_locomotion_kf(horse.speed_ratio, horse.airborne, horse.swimming);
    } else {
        horse.active_kf = HORSE_IDLE_KF;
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
}
