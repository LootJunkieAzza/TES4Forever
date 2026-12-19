//! Oblivion (TES4) combat parity formulas (headless, Layer 6).
//!
//! Covers Oblivion-specific mechanics without modifying any Fallout: New Vegas
//! damage, DT/DR, V.A.T.S., or AI formulas:
//! - Blade / Blunt / Hand-to-Hand melee with directional power attacks (`PowerDir`)
//!   and mastery-tier perks (`Novice` through `Master`).
//! - Fatigue-scaled melee damage: `0.5 + 0.5 * (fatigue / max_fatigue).clamp(0, 1)`.
//! - Active shield / weapon / hand-to-hand block, fatigue cost, recoil/stagger,
//!   and Block mastery perks.
//! - Marksman bow draw tension, arrow ballistics, zoom/knockdown/paralyze perks,
//!   and arrow recovery chance.
//! - Armor Rating (0..=85% cap) scaled by Heavy/Light Armor skill and condition.
//! - Hit-driven weapon/armor durability degradation and `repair_item_with_hammer`
//!   (Armorer mastery perks: Journeyman enchanted, Expert 125%, Master unbreakable hammer).
//! - Single-charge weapon-coated poisons (`WeaponPoisonCharge`).
//! - Melee / Archer / Mage combat AI decision helper (`decide_oblivion_combat_ai`).
//!
//! Callers in `fnv-game` / `engine` MUST gate calls on `Game::is_oblivion()` /
//! `GameKind::Oblivion`.

use fnv_sim::FormId;
use serde::{Deserialize, Serialize};

use crate::melee::PowerDir;

// ---- Canonical Oblivion combat constants -------------------------------------

/// Hard cap on physical damage reduction from Oblivion Armor Rating (percent).
pub const MAX_ARMOR_RATING: f32 = 85.0;

/// Minimum fatigue damage multiplier at 0% Fatigue.
pub const FATIGUE_DAMAGE_MIN: f32 = 0.5;

/// Default full bow draw duration (seconds).
pub const BOW_FULL_DRAW_SECS: f32 = 1.0;

/// Minimum tension multiplier for an instant/tapped arrow release.
pub const BOW_MIN_TENSION: f32 = 0.15;

/// Default gravity acceleration in game units/sec² (matches 9.81 m/s² at 70 units/m).
pub const ARROW_GRAVITY: f32 = 686.7;

/// Base probability that a struck arrow can be recovered from the target/surface.
pub const ARROW_RECOVERY_CHANCE: f32 = 0.5;

/// Standard maximum condition fraction below Expert Armorer (75).
pub const NORMAL_MAX_CONDITION: f32 = 1.0;

/// Over-repaired maximum condition fraction unlocked at Expert Armorer (75+).
pub const EXPERT_MAX_CONDITION: f32 = 1.25;

/// Single charge per poison application in Oblivion.
pub const OBLIVION_POISON_CHARGES: u8 = 1;

/// TES4 actor-value codes for combat skills (matches `fnv_game::oblivion_rpg::OblivionSkill`).
pub mod skill_av {
    pub const ARMORER: u16 = 12;
    pub const BLADE: u16 = 14;
    pub const BLOCK: u16 = 15;
    pub const BLUNT: u16 = 16;
    pub const HAND_TO_HAND: u16 = 17;
    pub const HEAVY_ARMOR: u16 = 18;
    pub const LIGHT_ARMOR: u16 = 27;
    pub const MARKSMAN: u16 = 28;
}

// ---- Mastery tiers & weapon kinds --------------------------------------------

/// Oblivion skill mastery tier (mirrors `fnv_game::oblivion_rpg::MasteryTier`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SkillTier {
    Novice,
    Apprentice,
    Journeyman,
    Expert,
    Master,
}

impl SkillTier {
    pub const fn from_skill(level: u8) -> Self {
        match level {
            0..=24 => Self::Novice,
            25..=49 => Self::Apprentice,
            50..=74 => Self::Journeyman,
            75..=99 => Self::Expert,
            100.. => Self::Master,
        }
    }
}

/// Oblivion weapon classifications matching TES4 `WEAP.DATA.type` plus Hand-to-Hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OblivionWeaponKind {
    Blade1H,
    Blade2H,
    Blunt1H,
    Blunt2H,
    Staff,
    Bow,
    HandToHand,
}

impl OblivionWeaponKind {
    /// Maps TES4 `WEAP.DATA.type` (`0..=5`).
    pub const fn from_tes4_type(raw: u32) -> Option<Self> {
        match raw {
            0 => Some(Self::Blade1H),
            1 => Some(Self::Blade2H),
            2 => Some(Self::Blunt1H),
            3 => Some(Self::Blunt2H),
            4 => Some(Self::Staff),
            5 => Some(Self::Bow),
            _ => None,
        }
    }

    /// Governing TES4 skill actor-value code (`None` for staves).
    pub const fn governing_skill_av(self) -> Option<u16> {
        match self {
            Self::Blade1H | Self::Blade2H => Some(skill_av::BLADE),
            Self::Blunt1H | Self::Blunt2H => Some(skill_av::BLUNT),
            Self::HandToHand => Some(skill_av::HAND_TO_HAND),
            Self::Bow => Some(skill_av::MARKSMAN),
            Self::Staff => None,
        }
    }

    /// Whether alchemy poisons can be coated onto this weapon in Oblivion.
    /// Blade, Blunt, and Bows are poisonable; Staves and bare fists are not.
    pub const fn is_poisonable(self) -> bool {
        matches!(self, Self::Blade1H | Self::Blade2H | Self::Blunt1H | Self::Blunt2H | Self::Bow)
    }

    pub const fn is_melee(self) -> bool {
        matches!(self, Self::Blade1H | Self::Blade2H | Self::Blunt1H | Self::Blunt2H | Self::HandToHand)
    }

    pub const fn is_two_handed(self) -> bool {
        matches!(self, Self::Blade2H | Self::Blunt2H | Self::Staff | Self::Bow)
    }
}

// ---- Fatigue & Melee / Power Attacks -----------------------------------------

/// Oblivion fatigue-scaled melee damage multiplier:
/// `0.5 + 0.5 * (current_fatigue / max_fatigue).clamp(0.0, 1.0)`.
///
/// Returns `0.5` safely when `max_fatigue <= 0.0` or inputs are non-finite.
pub fn fatigue_damage_mult(current_fatigue: f32, max_fatigue: f32) -> f32 {
    if !current_fatigue.is_finite() || !max_fatigue.is_finite() || max_fatigue <= 0.0 {
        return FATIGUE_DAMAGE_MIN;
    }
    let ratio = (current_fatigue / max_fatigue).clamp(0.0, 1.0);
    FATIGUE_DAMAGE_MIN + 0.5 * ratio
}

/// Secondary effect triggered by an Oblivion mastery-tier power attack perk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MeleePerkEffect {
    Disarm,
    Knockdown,
    Paralyze,
}

/// Input parameters for a single Oblivion melee/unarmed attack.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeleeAttackInput {
    pub weapon_kind: OblivionWeaponKind,
    /// Base weapon damage (or base fist damage for `HandToHand`).
    pub base_damage: f32,
    /// Weapon skill (`Blade`, `Blunt`, or `HandToHand`), `0..=100`.
    pub skill: u8,
    /// Attacker Strength attribute (`0..=100`).
    pub strength: u8,
    /// Current item condition (`0.0..=1.25`; ignored for `HandToHand`).
    pub condition: f32,
    pub current_fatigue: f32,
    pub max_fatigue: f32,
    /// `Some(dir)` for directional power attacks, `None` for light swings.
    pub power: Option<PowerDir>,
    /// True if sneaking undetected against the target.
    pub sneak: bool,
    /// True if target is an ethereal/ghost actor immune to normal weapons.
    pub target_ethereal: bool,
    /// True if the weapon is silver/daedric/enchanted (bypasses ethereal immunity).
    pub weapon_bypasses_ethereal: bool,
    /// True if target is currently staggered/recoiling (Master H2H bonus).
    pub target_recoiling: bool,
    /// Uniform random roll in `[0.0, 1.0)` for mastery perk triggers.
    pub perk_roll: f32,
}

impl Default for MeleeAttackInput {
    fn default() -> Self {
        Self {
            weapon_kind: OblivionWeaponKind::Blade1H,
            base_damage: 10.0,
            skill: 25,
            strength: 50,
            condition: 1.0,
            current_fatigue: 100.0,
            max_fatigue: 100.0,
            power: None,
            sneak: false,
            target_ethereal: false,
            weapon_bypasses_ethereal: false,
            target_recoiling: false,
            perk_roll: 1.0,
        }
    }
}

/// Output of resolving one Oblivion melee/unarmed attack.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeleeAttackOutcome {
    /// Physical health damage before defender block and Armor Rating.
    pub health_damage: f32,
    /// Bonus fatigue damage dealt (always non-zero for `HandToHand`).
    pub fatigue_damage: f32,
    /// Fatigue consumed by the attacker for swinging.
    pub attacker_fatigue_cost: f32,
    /// Fatigue multiplier actually applied (`0.5..=1.0`).
    pub fatigue_mult: f32,
    /// Power-attack multiplier actually applied (`1.0` for light attacks).
    pub power_mult: f32,
    /// Sneak-attack multiplier actually applied (`1.0` if not sneaking).
    pub sneak_mult: f32,
    /// Mastery tier of the attacker's weapon skill.
    pub tier: SkillTier,
    /// Optional perk proc (disarm/knockdown/paralyze).
    pub perk_effect: Option<MeleePerkEffect>,
    /// True if the strike was negated by ethereal/ghost immunity.
    pub resisted_ethereal: bool,
    /// True if the weapon was broken (`condition <= 0.0`).
    pub weapon_broken: bool,
}

/// Power attack damage multiplier by direction and mastery tier.
pub fn power_attack_mult(power: Option<PowerDir>, tier: SkillTier) -> f32 {
    match power {
        None => 1.0,
        Some(PowerDir::Stand) => {
            if tier >= SkillTier::Apprentice {
                3.0
            } else {
                2.5
            }
        }
        Some(PowerDir::Forward | PowerDir::Back | PowerDir::Left | PowerDir::Right) => {
            if tier >= SkillTier::Apprentice {
                2.5
            } else {
                2.0
            }
        }
    }
}

/// Sneak-attack damage multiplier for melee strikes based on weapon kind and skill.
pub fn melee_sneak_mult(weapon_kind: OblivionWeaponKind, sneak_skill: u8) -> f32 {
    let tier = SkillTier::from_skill(sneak_skill);
    if weapon_kind.is_two_handed() {
        if tier >= SkillTier::Journeyman { 4.0 } else { 2.0 }
    } else if weapon_kind == OblivionWeaponKind::HandToHand {
        if tier >= SkillTier::Journeyman { 6.0 } else { 4.0 }
    } else if tier >= SkillTier::Journeyman {
        6.0
    } else {
        4.0
    }
}

/// Fatigue cost paid by the attacker on a melee swing.
pub fn melee_fatigue_cost(weapon_kind: OblivionWeaponKind, power: Option<PowerDir>, tier: SkillTier) -> f32 {
    let base = match (weapon_kind, power) {
        (OblivionWeaponKind::HandToHand, None) => 4.0,
        (OblivionWeaponKind::HandToHand, Some(_)) => 16.0,
        (k, None) if k.is_two_handed() => 9.0,
        (k, Some(_)) if k.is_two_handed() => 28.0,
        (_, None) => 6.0,
        (_, Some(_)) => 20.0,
    };
    // Apprentice+ reduces power-attack fatigue drain slightly; stays >= 0.
    if power.is_some() && tier >= SkillTier::Apprentice {
        base * 0.75
    } else {
        base
    }
}

/// Resolves an Oblivion Blade, Blunt, or Hand-to-Hand melee attack.
pub fn resolve_melee_attack(input: &MeleeAttackInput) -> MeleeAttackOutcome {
    let tier = SkillTier::from_skill(input.skill);
    let attacker_fatigue_cost = melee_fatigue_cost(input.weapon_kind, input.power, tier);
    let fatigue_mult = fatigue_damage_mult(input.current_fatigue, input.max_fatigue);
    let power_mult = power_attack_mult(input.power, tier);

    // Ethereal/ghost check: Hand-to-Hand Journeyman+ can strike ghosts bare-handed.
    let can_hit_ethereal = !input.target_ethereal
        || input.weapon_bypasses_ethereal
        || (input.weapon_kind == OblivionWeaponKind::HandToHand && tier >= SkillTier::Journeyman);
    if !can_hit_ethereal {
        return MeleeAttackOutcome {
            health_damage: 0.0,
            fatigue_damage: 0.0,
            attacker_fatigue_cost,
            fatigue_mult,
            power_mult,
            sneak_mult: 1.0,
            tier,
            perk_effect: None,
            resisted_ethereal: true,
            weapon_broken: false,
        };
    }

    let weapon_broken = input.weapon_kind != OblivionWeaponKind::HandToHand && input.condition <= 0.0;
    if weapon_broken {
        return MeleeAttackOutcome {
            health_damage: 0.0,
            fatigue_damage: 0.0,
            attacker_fatigue_cost,
            fatigue_mult,
            power_mult,
            sneak_mult: 1.0,
            tier,
            perk_effect: None,
            resisted_ethereal: false,
            weapon_broken: true,
        };
    }

    let strength = f32::from(input.strength.min(100));
    let skill = f32::from(input.skill.min(100));
    let strength_mult = 0.75 + 0.005 * strength; // 0.75 at STR 0 .. 1.25 at STR 100
    let skill_mult = 0.2 + 0.015 * skill; // 0.20 at skill 0 .. 1.70 at skill 100
    let cond_mult = if input.weapon_kind == OblivionWeaponKind::HandToHand {
        1.0
    } else {
        let c = input.condition.clamp(0.0, EXPERT_MAX_CONDITION);
        (0.5 + 0.5 * c).max(0.5)
    };

    let mut base = input.base_damage.max(0.0) * strength_mult * skill_mult * cond_mult;
    if input.weapon_kind == OblivionWeaponKind::HandToHand && input.target_recoiling && tier >= SkillTier::Master {
        base *= 1.5;
    }

    let sneak_mult = if input.sneak { melee_sneak_mult(input.weapon_kind, input.skill) } else { 1.0 };
    let health_damage = (base * fatigue_mult * power_mult * sneak_mult).max(0.0);

    // Hand-to-Hand additionally drains target fatigue (stronger at Apprentice+).
    let fatigue_damage = if input.weapon_kind == OblivionWeaponKind::HandToHand {
        let h2h_fatigue_scale = if tier >= SkillTier::Apprentice { 1.5 } else { 1.0 };
        health_damage * h2h_fatigue_scale
    } else {
        0.0
    };

    // Directional power-attack mastery perk procs.
    let perk_effect = match (input.power, tier) {
        (Some(PowerDir::Left | PowerDir::Right), t) if t >= SkillTier::Journeyman && input.perk_roll < 0.25 => {
            Some(MeleePerkEffect::Disarm)
        }
        (Some(PowerDir::Back), t) if t >= SkillTier::Expert && input.perk_roll < 0.25 => {
            Some(MeleePerkEffect::Knockdown)
        }
        (Some(PowerDir::Forward), t) if t >= SkillTier::Master && input.perk_roll < 0.15 => {
            Some(MeleePerkEffect::Paralyze)
        }
        _ => None,
    };

    MeleeAttackOutcome {
        health_damage,
        fatigue_damage,
        attacker_fatigue_cost,
        fatigue_mult,
        power_mult,
        sneak_mult,
        tier,
        perk_effect,
        resisted_ethereal: false,
        weapon_broken: false,
    }
}

// ---- Active Block, Recoil & Stagger ------------------------------------------

/// What the defender is blocking with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BlockKind {
    Shield,
    Weapon,
    HandToHand,
}

/// Input parameters for blocking an incoming melee hit in Oblivion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockInput {
    pub incoming_damage: f32,
    pub block_kind: BlockKind,
    /// Defender's `Block` skill (`0..=100`).
    pub block_skill: u8,
    /// Attacker's weapon skill (`0..=100`).
    pub attacker_skill: u8,
    /// True if blocking a power attack.
    pub incoming_power: bool,
    /// Uniform roll in `[0.0, 1.0)` for attacker disarm/knockdown perks.
    pub perk_roll: f32,
    /// Uniform roll in `[0.0, 1.0)` for recoil/stagger triggers.
    pub recoil_roll: f32,
}

/// Outcome of an active Oblivion block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockOutcome {
    /// Damage remaining after block mitigation (before Armor Rating).
    pub remaining_damage: f32,
    /// Fraction of incoming damage mitigated (`0.0..=0.75`).
    pub mitigation_frac: f32,
    /// Fatigue drained from the blocker (`0.0` at Apprentice+ Block).
    pub defender_fatigue_cost: f32,
    /// Whether the blocking shield/weapon loses condition (`false` at Journeyman+ Block).
    pub degrades_equipment: bool,
    /// True if the attacker recoils/staggers off the block.
    pub attacker_recoils: bool,
    /// True if the defender staggers (e.g., low Block skill against power attack).
    pub defender_staggers: bool,
    /// True if Expert/Master Block perk disarms the recoiling attacker.
    pub attacker_disarmed: bool,
    /// True if Master Block perk knocks down the recoiling attacker.
    pub attacker_knocked_down: bool,
}

/// Block damage reduction fraction (`0.0..=0.75`).
pub fn block_mitigation_frac(block_skill: u8, block_kind: BlockKind) -> f32 {
    let s = f32::from(block_skill.min(100)) / 100.0;
    let frac = match block_kind {
        BlockKind::Shield => 0.45 + 0.30 * s,      // 45% .. 75%
        BlockKind::Weapon => 0.25 + 0.25 * s,      // 25% .. 50%
        BlockKind::HandToHand => 0.15 + 0.25 * s,  // 15% .. 40%
    };
    frac.clamp(0.0, 0.75)
}

/// Resolves an active Oblivion block against an incoming melee blow.
pub fn resolve_block(input: &BlockInput) -> BlockOutcome {
    let tier = SkillTier::from_skill(input.block_skill);
    let mitigation_frac = block_mitigation_frac(input.block_skill, input.block_kind);
    let remaining_damage = (input.incoming_damage.max(0.0) * (1.0 - mitigation_frac)).max(0.0);

    // Apprentice (25+): blocking drains no fatigue.
    let defender_fatigue_cost = if tier >= SkillTier::Apprentice {
        0.0
    } else {
        let base = if input.incoming_power { 15.0 } else { 8.0 };
        base * (1.0 - f32::from(input.block_skill) / 50.0).max(0.25)
    };

    // Journeyman (50+): blocking causes no shield/weapon durability loss.
    let degrades_equipment = input.block_kind != BlockKind::HandToHand && tier < SkillTier::Journeyman;

    // Attacker recoil chance: shields and higher Block vs lower attacker skill recoil reliably.
    let skill_delta = (f32::from(input.block_skill) - f32::from(input.attacker_skill)) / 100.0;
    let base_recoil = match input.block_kind {
        BlockKind::Shield => 0.65,
        BlockKind::Weapon => 0.40,
        BlockKind::HandToHand => 0.25,
    };
    let recoil_chance = (base_recoil + 0.25 * skill_delta - if input.incoming_power { 0.25 } else { 0.0 }).clamp(0.05, 0.95);
    let attacker_recoils = input.recoil_roll < recoil_chance;

    // Defender staggers only when a Novice takes a power attack without a shield.
    let defender_staggers = input.incoming_power && tier == SkillTier::Novice && input.block_kind != BlockKind::Shield;

    // Expert (75+): disarm chance against recoiling melee attacker.
    let attacker_disarmed = attacker_recoils && tier >= SkillTier::Expert && input.perk_roll < 0.20;
    // Master (100): knockdown chance on recoil.
    let attacker_knocked_down = attacker_recoils && tier >= SkillTier::Master && input.perk_roll < 0.10;

    BlockOutcome {
        remaining_damage,
        mitigation_frac,
        defender_fatigue_cost,
        degrades_equipment,
        attacker_recoils,
        defender_staggers,
        attacker_disarmed,
        attacker_knocked_down,
    }
}

// ---- Marksman: Bow Draw Tension & Arrow Ballistics ---------------------------

/// Bow draw tension multiplier in `[BOW_MIN_TENSION, 1.0]`.
pub fn bow_draw_tension(draw_time_secs: f32, full_draw_secs: f32) -> f32 {
    if !draw_time_secs.is_finite() || !full_draw_secs.is_finite() || full_draw_secs <= 0.0 {
        return BOW_MIN_TENSION;
    }
    let t = (draw_time_secs / full_draw_secs).clamp(0.0, 1.0);
    BOW_MIN_TENSION + (1.0 - BOW_MIN_TENSION) * t
}

/// Launch speed scaled by bow draw tension.
pub fn arrow_launch_speed(base_speed: f32, tension: f32) -> f32 {
    (base_speed.max(0.0) * tension.clamp(BOW_MIN_TENSION, 1.0)).max(0.0)
}

/// Steps an arrow projectile by `dt` seconds under gravity (game units, `+Z` up).
pub fn step_arrow_ballistics(pos: [f32; 3], vel: [f32; 3], gravity: f32, dt: f32) -> ([f32; 3], [f32; 3]) {
    if dt <= 0.0 || !dt.is_finite() {
        return (pos, vel);
    }
    let g = gravity.max(0.0);
    let next_vel = [vel[0], vel[1], vel[2] - g * dt];
    let next_pos = [
        pos[0] + vel[0] * dt,
        pos[1] + vel[1] * dt,
        pos[2] + vel[2] * dt - 0.5 * g * dt * dt,
    ];
    (next_pos, next_vel)
}

/// Whether Marksman zoom is unlocked (Journeyman 50+).
pub const fn marksman_can_zoom(marksman_skill: u8) -> bool {
    marksman_skill >= 50
}

/// Whether holding a drawn bow drains fatigue (Novice only; free at Apprentice 25+).
pub const fn marksman_drains_fatigue_on_draw(marksman_skill: u8) -> bool {
    marksman_skill < 25
}

/// Input parameters for resolving an Oblivion arrow impact.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArrowHitInput {
    pub bow_base_damage: f32,
    pub arrow_base_damage: f32,
    pub marksman_skill: u8,
    pub agility: u8,
    pub bow_condition: f32,
    /// Draw tension (`BOW_MIN_TENSION..=1.0`).
    pub tension: f32,
    pub sneak: bool,
    /// Uniform roll in `[0.0, 1.0)` for Expert knockdown / Master paralyze perks.
    pub perk_roll: f32,
    /// Uniform roll in `[0.0, 1.0)` for arrow recovery.
    pub recovery_roll: f32,
}

/// Output of resolving an Oblivion arrow hit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArrowHitOutcome {
    pub damage: f32,
    pub sneak_mult: f32,
    pub tier: SkillTier,
    pub knocked_down: bool,
    pub paralyzed: bool,
    pub recoverable: bool,
}

/// Resolves an Oblivion Marksman arrow hit with draw tension and mastery perks.
pub fn resolve_arrow_hit(input: &ArrowHitInput) -> ArrowHitOutcome {
    let tier = SkillTier::from_skill(input.marksman_skill);
    let tension = input.tension.clamp(BOW_MIN_TENSION, 1.0);
    let agility_mult = 0.75 + 0.005 * f32::from(input.agility.min(100));
    let skill_mult = 0.2 + 0.015 * f32::from(input.marksman_skill.min(100));
    let cond_mult = (0.5 + 0.5 * input.bow_condition.clamp(0.0, EXPERT_MAX_CONDITION)).max(0.5);
    let sneak_mult = if input.sneak {
        if tier >= SkillTier::Journeyman { 3.0 } else { 2.0 }
    } else {
        1.0
    };

    let raw = (input.bow_base_damage.max(0.0) + input.arrow_base_damage.max(0.0))
        * agility_mult
        * skill_mult
        * cond_mult
        * tension
        * sneak_mult;

    // Master (100): paralyze chance; Expert (75+): knockdown chance.
    let paralyzed = tier >= SkillTier::Master && input.perk_roll < 0.05;
    let knocked_down = !paralyzed && tier >= SkillTier::Expert && input.perk_roll < 0.15;
    let recoverable = input.recovery_roll < ARROW_RECOVERY_CHANCE;

    ArrowHitOutcome {
        damage: raw.max(0.0),
        sneak_mult,
        tier,
        knocked_down,
        paralyzed,
        recoverable,
    }
}

// ---- Armor Rating (0..=85% cap) ----------------------------------------------

/// A single equipped armor piece contributing to Oblivion Armor Rating.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ArmorPiece {
    /// Base armor rating in display points (TES4 `ARMO.DATA.armor_rating / 100.0`).
    pub base_ar: f32,
    /// `true` for Heavy Armor (uses Heavy Armor skill), `false` for Light Armor.
    pub heavy: bool,
    /// Condition fraction (`0.0..=1.25`; `0.0` is broken and gives 0 AR).
    pub condition: f32,
    /// Base health points from `ARMO.DATA.health`.
    pub max_health: i32,
    /// True for bound/unbreakable armor pieces.
    pub unbreakable: bool,
}

/// Armor Rating contribution of a single piece.
///
/// Follows Oblivion's formula: `base_ar * (0.35 + 0.0065 * skill) * condition`.
/// Returns `0.0` if broken (`condition <= 0.0`).
pub fn piece_armor_rating(base_ar: f32, armor_skill: u8, condition: f32) -> f32 {
    if !base_ar.is_finite() || !condition.is_finite() || base_ar <= 0.0 || condition <= 0.0 {
        return 0.0;
    }
    let skill = f32::from(armor_skill.min(100));
    let skill_mult = 0.35 + 0.0065 * skill;
    base_ar * skill_mult * condition.clamp(0.0, EXPERT_MAX_CONDITION)
}

/// Total equipped Oblivion Armor Rating, clamped strictly to `0.0..=85.0`.
pub fn total_armor_rating(pieces: &[ArmorPiece], heavy_skill: u8, light_skill: u8) -> f32 {
    let sum: f32 = pieces
        .iter()
        .map(|p| {
            let skill = if p.heavy { heavy_skill } else { light_skill };
            piece_armor_rating(p.base_ar, skill, p.condition)
        })
        .sum();
    if !sum.is_finite() {
        return 0.0;
    }
    sum.clamp(0.0, MAX_ARMOR_RATING)
}

/// Applies Oblivion Armor Rating (`0..=85%`) to incoming physical damage.
pub fn apply_armor_rating(raw_damage: f32, armor_rating: f32) -> f32 {
    if !raw_damage.is_finite() || raw_damage <= 0.0 {
        return 0.0;
    }
    let ar = if armor_rating.is_finite() { armor_rating.clamp(0.0, MAX_ARMOR_RATING) } else { 0.0 };
    raw_damage * (1.0 - ar / 100.0)
}

// ---- Durability & Armorer Repair Hammers -------------------------------------

/// Degrades a weapon's condition on a successful hit. Returns `(new_condition, broke)`.
pub fn degrade_weapon_on_hit(condition: f32, max_health: i32, damage_dealt: f32, unbreakable: bool) -> (f32, bool) {
    if unbreakable || max_health <= 0 || !condition.is_finite() || !damage_dealt.is_finite() {
        return (condition.clamp(0.0, EXPERT_MAX_CONDITION), false);
    }
    let before = condition.clamp(0.0, EXPERT_MAX_CONDITION);
    let loss = (damage_dealt.max(0.0) * 0.5) / max_health as f32;
    let after = (before - loss).max(0.0);
    (after, before > 0.0 && after <= 0.0)
}

/// Degrades an armor piece's condition on a hit. Returns `(new_condition, broke)`.
pub fn degrade_armor_on_hit(
    condition: f32,
    max_health: i32,
    raw_damage: f32,
    unbreakable: bool,
    blocked_no_degrade: bool,
) -> (f32, bool) {
    if unbreakable || blocked_no_degrade || max_health <= 0 || !condition.is_finite() || !raw_damage.is_finite() {
        return (condition.clamp(0.0, EXPERT_MAX_CONDITION), false);
    }
    let before = condition.clamp(0.0, EXPERT_MAX_CONDITION);
    let loss = (raw_damage.max(0.0) * 0.35) / max_health as f32;
    let after = (before - loss).max(0.0);
    (after, before > 0.0 && after <= 0.0)
}

/// Errors returned by [`repair_item_with_hammer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepairError {
    RequiresJourneymanForEnchanted,
    Unbreakable,
    AlreadyMaxed,
}

impl std::fmt::Display for RepairError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RequiresJourneymanForEnchanted => {
                f.write_str("Armorer 50 (Journeyman) is required to repair enchanted items")
            }
            Self::Unbreakable => f.write_str("item is unbreakable and cannot be repaired"),
            Self::AlreadyMaxed => {
                f.write_str("item is already at maximum repairable condition for this Armorer skill")
            }
        }
    }
}

impl std::error::Error for RepairError {}

/// Result of a single repair hammer attempt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RepairResult {
    pub condition_before: f32,
    pub condition_after: f32,
    pub hammer_broke: bool,
    pub hammer_break_chance: f32,
    pub armorer_xp: f32,
}

/// Maximum condition fraction reachable at `armorer_skill`:
/// `1.0` below Expert (75), `1.25` at Expert (75+).
pub const fn max_repair_condition(armorer_skill: u8) -> f32 {
    if armorer_skill >= 75 { EXPERT_MAX_CONDITION } else { NORMAL_MAX_CONDITION }
}

/// Probability that a repair hammer breaks on a single use (`0.0` at Master 100).
pub fn repair_hammer_break_chance(armorer_skill: u8) -> f32 {
    if armorer_skill >= 100 {
        return 0.0;
    }
    (1.0 - f32::from(armorer_skill) / 100.0).clamp(0.0, 1.0)
}

/// Repairs a weapon or armor piece using a Repair Hammer and the player's `Armorer` skill.
///
/// - Journeyman (50+): allows repairing enchanted/magical items.
/// - Expert (75+): allows repairing up to `125%` (`1.25`) condition.
/// - Master (100): repair hammer never breaks (`hammer_break_chance == 0.0`).
pub fn repair_item_with_hammer(
    armorer_skill: u8,
    condition: f32,
    enchanted: bool,
    unbreakable: bool,
    break_roll: f32,
) -> Result<RepairResult, RepairError> {
    if unbreakable {
        return Err(RepairError::Unbreakable);
    }
    if enchanted && armorer_skill < 50 {
        return Err(RepairError::RequiresJourneymanForEnchanted);
    }
    let cap = max_repair_condition(armorer_skill);
    let before = if condition.is_finite() { condition.clamp(0.0, cap) } else { 0.0 };
    if before >= cap - 1e-5 {
        return Err(RepairError::AlreadyMaxed);
    }

    // Condition restored per hammer strike scales smoothly with Armorer skill.
    let gain = 0.05 + 0.002 * f32::from(armorer_skill.min(100)); // +5% .. +25%
    let after = (before + gain).min(cap);
    let hammer_break_chance = repair_hammer_break_chance(armorer_skill);
    let hammer_broke = break_roll < hammer_break_chance;

    Ok(RepairResult {
        condition_before: before,
        condition_after: after,
        hammer_broke,
        hammer_break_chance,
        armorer_xp: 1.5,
    })
}

// ---- Weapon-Coated Poison Charge ---------------------------------------------

/// Single-charge Oblivion poison coating attached to a weapon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeaponPoisonCharge {
    pub poison_id: FormId,
    pub charges: u8,
}

impl WeaponPoisonCharge {
    /// Coats a weapon with `poison_id` (`1` charge in Oblivion).
    pub const fn coat(poison_id: FormId) -> Self {
        Self { poison_id, charges: OBLIVION_POISON_CHARGES }
    }

    /// Consumes the poison on a successful strike, returning the poison FormID.
    pub fn consume_on_hit(&mut self) -> Option<FormId> {
        if self.charges == 0 {
            return None;
        }
        self.charges -= 1;
        Some(self.poison_id)
    }

    /// Clears poison state when the weapon is unequipped.
    pub fn clear_on_unequip(&mut self) {
        self.charges = 0;
    }

    pub const fn is_active(&self) -> bool {
        self.charges > 0
    }
}

// ---- Melee / Archer / Mage Combat AI Decisions -------------------------------

/// Oblivion combat AI archetype.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CombatRole {
    Melee,
    Archer,
    Mage,
}

/// Snapshot of tactical inputs for one Oblivion combat AI tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiCombatContext {
    pub role: CombatRole,
    pub distance: f32,
    pub melee_reach: f32,
    pub preferred_ranged_distance: f32,
    pub fatigue_ratio: f32,
    pub magicka: f32,
    pub cheapest_spell_cost: f32,
    pub enemy_attacking: bool,
    pub enemy_recoiling: bool,
    pub bow_drawn_secs: f32,
    /// Uniform roll in `[0.0, 1.0)`.
    pub roll: f32,
}

/// Tactical decision returned by [`decide_oblivion_combat_ai`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AiCombatDecision {
    Advance,
    LightAttack,
    PowerAttack(PowerDir),
    Block,
    Recover,
    DrawBow,
    ReleaseArrow { tension: f32 },
    KiteBack,
    Strafe,
    CastSpell,
    BackstepToCastRange,
    FallbackMelee,
}

/// Computes the next tactical combat action for an Oblivion NPC.
pub fn decide_oblivion_combat_ai(ctx: &AiCombatContext) -> AiCombatDecision {
    let reach = ctx.melee_reach.max(64.0);
    let preferred = ctx.preferred_ranged_distance.max(reach * 2.5);
    match ctx.role {
        CombatRole::Melee => {
            if ctx.fatigue_ratio < 0.15 {
                return AiCombatDecision::Recover;
            }
            if ctx.distance > reach {
                return AiCombatDecision::Advance;
            }
            if ctx.enemy_attacking && !ctx.enemy_recoiling && ctx.roll < 0.45 {
                return AiCombatDecision::Block;
            }
            if ctx.enemy_recoiling || (ctx.fatigue_ratio > 0.55 && ctx.roll < 0.30) {
                let dir = if ctx.roll < 0.10 {
                    PowerDir::Forward
                } else if ctx.roll < 0.18 {
                    PowerDir::Back
                } else if ctx.roll < 0.24 {
                    PowerDir::Left
                } else {
                    PowerDir::Stand
                };
                AiCombatDecision::PowerAttack(dir)
            } else {
                AiCombatDecision::LightAttack
            }
        }
        CombatRole::Archer => {
            if ctx.distance < reach * 1.35 {
                return AiCombatDecision::KiteBack;
            }
            if ctx.bow_drawn_secs >= BOW_FULL_DRAW_SECS * 0.85 {
                let tension = bow_draw_tension(ctx.bow_drawn_secs, BOW_FULL_DRAW_SECS);
                AiCombatDecision::ReleaseArrow { tension }
            } else if ctx.bow_drawn_secs <= 0.0 && ctx.roll > 0.85 {
                AiCombatDecision::Strafe
            } else {
                AiCombatDecision::DrawBow
            }
        }
        CombatRole::Mage => {
            if ctx.magicka < ctx.cheapest_spell_cost.max(0.0) {
                return AiCombatDecision::FallbackMelee;
            }
            if ctx.distance < preferred * 0.45 {
                return AiCombatDecision::BackstepToCastRange;
            }
            AiCombatDecision::CastSpell
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fatigue_scaling_matches_oblivion_formula_and_handles_zero_max() {
        assert!((fatigue_damage_mult(100.0, 100.0) - 1.0).abs() < 1e-6);
        assert!((fatigue_damage_mult(50.0, 100.0) - 0.75).abs() < 1e-6);
        assert!((fatigue_damage_mult(0.0, 100.0) - 0.5).abs() < 1e-6);
        assert!((fatigue_damage_mult(-10.0, 100.0) - 0.5).abs() < 1e-6);
        assert!((fatigue_damage_mult(200.0, 100.0) - 1.0).abs() < 1e-6);
        assert!((fatigue_damage_mult(10.0, 0.0) - 0.5).abs() < 1e-6);
        assert!((fatigue_damage_mult(f32::NAN, 100.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn melee_power_attacks_perks_and_ethereal_rules() {
        let mut inp = MeleeAttackInput {
            weapon_kind: OblivionWeaponKind::Blade1H,
            base_damage: 10.0,
            skill: 100,
            strength: 100,
            condition: 1.0,
            current_fatigue: 100.0,
            max_fatigue: 100.0,
            power: Some(PowerDir::Forward),
            perk_roll: 0.05,
            ..Default::default()
        };
        let out = resolve_melee_attack(&inp);
        assert_eq!(out.tier, SkillTier::Master);
        assert_eq!(out.perk_effect, Some(MeleePerkEffect::Paralyze));
        assert!(out.health_damage > 40.0);

        inp.skill = 80;
        inp.power = Some(PowerDir::Back);
        assert_eq!(resolve_melee_attack(&inp).perk_effect, Some(MeleePerkEffect::Knockdown));

        inp.skill = 55;
        inp.power = Some(PowerDir::Left);
        assert_eq!(resolve_melee_attack(&inp).perk_effect, Some(MeleePerkEffect::Disarm));

        inp.skill = 20;
        inp.target_ethereal = true;
        inp.weapon_bypasses_ethereal = false;
        assert!(resolve_melee_attack(&inp).resisted_ethereal);

        // Journeyman Hand-to-Hand bypasses ethereal immunity and drains fatigue.
        inp.weapon_kind = OblivionWeaponKind::HandToHand;
        inp.skill = 50;
        inp.power = None;
        let h2h = resolve_melee_attack(&inp);
        assert!(!h2h.resisted_ethereal);
        assert!(h2h.health_damage > 0.0);
        assert!(h2h.fatigue_damage > h2h.health_damage);

        // Broken blade deals 0 damage.
        inp.weapon_kind = OblivionWeaponKind::Blade1H;
        inp.condition = 0.0;
        inp.target_ethereal = false;
        assert!(resolve_melee_attack(&inp).weapon_broken);
        assert_eq!(resolve_melee_attack(&inp).health_damage, 0.0);
    }

    #[test]
    fn block_mitigation_fatigue_degradation_and_recoil_perks() {
        let novice_block = resolve_block(&BlockInput {
            incoming_damage: 40.0,
            block_kind: BlockKind::Weapon,
            block_skill: 15,
            attacker_skill: 50,
            incoming_power: true,
            perk_roll: 0.01,
            recoil_roll: 0.99,
        });
        assert!(novice_block.defender_fatigue_cost > 0.0);
        assert!(novice_block.degrades_equipment);
        assert!(novice_block.defender_staggers);
        assert!(!novice_block.attacker_disarmed);

        let master_shield = resolve_block(&BlockInput {
            incoming_damage: 100.0,
            block_kind: BlockKind::Shield,
            block_skill: 100,
            attacker_skill: 40,
            incoming_power: false,
            perk_roll: 0.05,
            recoil_roll: 0.1,
        });
        assert!((master_shield.mitigation_frac - 0.75).abs() < 1e-6);
        assert!((master_shield.remaining_damage - 25.0).abs() < 1e-5);
        assert_eq!(master_shield.defender_fatigue_cost, 0.0);
        assert!(!master_shield.degrades_equipment);
        assert!(master_shield.attacker_recoils);
        assert!(master_shield.attacker_disarmed);
        assert!(master_shield.attacker_knocked_down);
    }

    #[test]
    fn bow_tension_ballistics_and_marksman_perks() {
        assert!((bow_draw_tension(0.0, 1.0) - BOW_MIN_TENSION).abs() < 1e-6);
        assert!((bow_draw_tension(1.0, 1.0) - 1.0).abs() < 1e-6);
        assert!((bow_draw_tension(3.0, 1.0) - 1.0).abs() < 1e-6);
        assert!(arrow_launch_speed(1000.0, 1.0) > arrow_launch_speed(1000.0, 0.3));
        assert!(marksman_drains_fatigue_on_draw(24));
        assert!(!marksman_drains_fatigue_on_draw(25));
        assert!(!marksman_can_zoom(49));
        assert!(marksman_can_zoom(50));

        let (p1, v1) = step_arrow_ballistics([0.0, 0.0, 100.0], [500.0, 0.0, 0.0], ARROW_GRAVITY, 0.5);
        assert!(p1[0] > 200.0);
        assert!(p1[2] < 100.0);
        assert!(v1[2] < 0.0);

        let master = resolve_arrow_hit(&ArrowHitInput {
            bow_base_damage: 18.0,
            arrow_base_damage: 8.0,
            marksman_skill: 100,
            agility: 100,
            bow_condition: 1.0,
            tension: 1.0,
            sneak: true,
            perk_roll: 0.02,
            recovery_roll: 0.2,
        });
        assert!(master.paralyzed);
        assert!(!master.knocked_down);
        assert!(master.recoverable);
        assert!((master.sneak_mult - 3.0).abs() < 1e-6);

        let expert = resolve_arrow_hit(&ArrowHitInput {
            marksman_skill: 80,
            perk_roll: 0.10,
            recovery_roll: 0.9,
            bow_base_damage: 12.0,
            arrow_base_damage: 4.0,
            agility: 60,
            bow_condition: 1.0,
            tension: 1.0,
            sneak: false,
        });
        assert!(expert.knocked_down);
        assert!(!expert.paralyzed);
        assert!(!expert.recoverable);
    }

    #[test]
    fn armor_rating_caps_at_85_and_respects_condition_and_skill() {
        let low = piece_armor_rating(20.0, 0, 1.0);
        let high = piece_armor_rating(20.0, 100, 1.0);
        assert!((low - 7.0).abs() < 1e-4);
        assert!((high - 20.0).abs() < 1e-4);
        assert_eq!(piece_armor_rating(20.0, 100, 0.0), 0.0);

        let god_set = [
            ArmorPiece { base_ar: 50.0, heavy: true, condition: 1.25, max_health: 500, unbreakable: false },
            ArmorPiece { base_ar: 50.0, heavy: false, condition: 1.25, max_health: 500, unbreakable: false },
        ];
        let ar = total_armor_rating(&god_set, 100, 100);
        assert_eq!(ar, 85.0);
        assert!((apply_armor_rating(100.0, ar) - 15.0).abs() < 1e-4);
        assert!((apply_armor_rating(100.0, 200.0) - 15.0).abs() < 1e-4);
    }

    #[test]
    fn durability_and_armorer_repair_hammers_follow_mastery_tiers() {
        let (c1, broke1) = degrade_weapon_on_hit(0.1, 100, 40.0, false);
        assert_eq!(c1, 0.0);
        assert!(broke1);
        let (c_ub, broke_ub) = degrade_weapon_on_hit(1.0, 100, 40.0, true);
        assert_eq!(c_ub, 1.0);
        assert!(!broke_ub);

        let (ac_blk, ab_blk) = degrade_armor_on_hit(0.8, 100, 50.0, false, true);
        assert_eq!(ac_blk, 0.8);
        assert!(!ab_blk);

        // Novice cannot repair enchanted item.
        assert_eq!(
            repair_item_with_hammer(49, 0.5, true, false, 0.9),
            Err(RepairError::RequiresJourneymanForEnchanted)
        );
        // Journeyman can repair enchanted item up to 1.0.
        let j = repair_item_with_hammer(50, 0.95, true, false, 0.9).expect("journeyman repairs enchanted");
        assert!((j.condition_after - 1.0).abs() < 1e-5);
        assert_eq!(
            repair_item_with_hammer(50, 1.0, false, false, 0.9),
            Err(RepairError::AlreadyMaxed)
        );
        // Expert can over-repair up to 1.25.
        let ex = repair_item_with_hammer(75, 1.0, true, false, 0.9).expect("expert over-repairs");
        assert!(ex.condition_after > 1.0 && ex.condition_after <= 1.25);
        // Master hammer never breaks even on roll 0.0.
        let ms = repair_item_with_hammer(100, 0.5, true, false, 0.0).expect("master unbreakable hammer");
        assert!(!ms.hammer_broke);
        assert_eq!(ms.hammer_break_chance, 0.0);
    }

    #[test]
    fn poison_charge_lasts_one_hit_and_clears_on_unequip() {
        let mut p = WeaponPoisonCharge::coat(FormId(0x0001_2345));
        assert!(p.is_active());
        assert_eq!(p.consume_on_hit(), Some(FormId(0x0001_2345)));
        assert!(!p.is_active());
        assert_eq!(p.consume_on_hit(), None);

        let mut p2 = WeaponPoisonCharge::coat(FormId(0x0001_2346));
        p2.clear_on_unequip();
        assert!(!p2.is_active());
        assert_eq!(p2.consume_on_hit(), None);
    }

    #[test]
    fn combat_ai_decisions_cover_melee_archer_and_mage_roles() {
        let melee_block = decide_oblivion_combat_ai(&AiCombatContext {
            role: CombatRole::Melee,
            distance: 90.0,
            melee_reach: 120.0,
            preferred_ranged_distance: 400.0,
            fatigue_ratio: 0.8,
            magicka: 0.0,
            cheapest_spell_cost: 0.0,
            enemy_attacking: true,
            enemy_recoiling: false,
            bow_drawn_secs: 0.0,
            roll: 0.2,
        });
        assert_eq!(melee_block, AiCombatDecision::Block);

        let archer_kite = decide_oblivion_combat_ai(&AiCombatContext {
            role: CombatRole::Archer,
            distance: 100.0,
            melee_reach: 120.0,
            preferred_ranged_distance: 500.0,
            fatigue_ratio: 1.0,
            magicka: 0.0,
            cheapest_spell_cost: 0.0,
            enemy_attacking: false,
            enemy_recoiling: false,
            bow_drawn_secs: 0.0,
            roll: 0.5,
        });
        assert_eq!(archer_kite, AiCombatDecision::KiteBack);

        let archer_release = decide_oblivion_combat_ai(&AiCombatContext {
            role: CombatRole::Archer,
            distance: 450.0,
            melee_reach: 120.0,
            preferred_ranged_distance: 500.0,
            fatigue_ratio: 1.0,
            magicka: 0.0,
            cheapest_spell_cost: 0.0,
            enemy_attacking: false,
            enemy_recoiling: false,
            bow_drawn_secs: 1.0,
            roll: 0.5,
        });
        assert!(matches!(archer_release, AiCombatDecision::ReleaseArrow { tension } if (tension - 1.0).abs() < 1e-5));

        let mage_fallback = decide_oblivion_combat_ai(&AiCombatContext {
            role: CombatRole::Mage,
            distance: 300.0,
            melee_reach: 120.0,
            preferred_ranged_distance: 500.0,
            fatigue_ratio: 1.0,
            magicka: 5.0,
            cheapest_spell_cost: 20.0,
            enemy_attacking: false,
            enemy_recoiling: false,
            bow_drawn_secs: 0.0,
            roll: 0.5,
        });
        assert_eq!(mage_fallback, AiCombatDecision::FallbackMelee);
    }
}
