//! Native Oblivion (TES4) combat runtime plugin and state.
//!
//! Strictly gated on [`nvf_assets::data::oblivion_game`]. When running Fallout:
//! New Vegas or TTW, every system in this plugin is idle and mutates nothing.
//!
//! Asset provenance:
//! - Every `.kf` animation clip path comes from [`fnv_combat::oblivion::combat_anim_path`]
//!   and [`fnv_combat::oblivion::spell_cast_anim_path`] (verified verbatim in
//!   `obl-w7-asset-manifest.md`).
//! - Every arrow projectile uses a real `AMMO.MODL` NIF verified by
//!   [`fnv_combat::oblivion::is_verified_arrow_nif`] (zero synthetic mesh primitives).
//! - Every combat SFX event emits a manifest-verified `sound\fx\...` `.wav` path
//!   (`swish`, NOT `swing`).
//!
//! Note: `OblivionCombatPlugin` is registered in `engine/nvf-play/src/lib.rs`.
//! Every combat SFX event emits a manifest-verified `sound\fx\...` `.wav` path
//! (`swish`, NOT `swing`) `[observed: Oblivion - Sounds.bsa]`.

use bevy::prelude::*;
use fnv_combat::melee::PowerDir;
use fnv_combat::oblivion::{
    apply_armor_rating, apply_resist_normal_weapons, armor_hit_sfx, arrow_launch_speed,
    block_clang_sfx, bodyfall_sfx, bow_draw_sfx, bow_draw_tension, bow_impact_sfx,
    bow_release_sfx, can_shield_bash, combat_anim_path, degrade_armor_on_hit,
    degrade_weapon_on_hit, is_over_encumbered, is_verified_arrow_nif, poison_apply_sfx,
    poison_hit_sfx, repair_hammer_sfx, repair_item_with_hammer, resolve_arrow_hit,
    resolve_block, resolve_melee_attack, sheathe_plan, shield_block_anim_path, step_arrow_ballistics, total_armor_rating,
    weapon_draw_sfx, weapon_hit_sfx, weapon_sheathe_sfx, weapon_swish_sfx, AnimPerspective,
    ArmorPiece, ArrowHitInput, BlockInput, BlockKind, CombatAnimSlot, FatigueCollapseState,
    MeleeAttackInput, OblivionWeaponKind, OblivionWeaponMaterial, RepairError, RepairResult,
    WeaponPoisonCharge, ARROW_GRAVITY, BOW_FULL_DRAW_SECS, DEFAULT_ARROW_NIF,
};
use fnv_sim::FormId;

use crate::control::{PlayerControl, Pov};
use crate::player::{MoveIntent, Player};
use crate::{PlaySet, PlayState};

/// Base arrow launch speed in game units/sec at full bow draw tension.
/// [design: pairs with `ARROW_GRAVITY = 686.7` units/sec^2]
pub const BASE_ARROW_SPEED: f32 = 2200.0;

/// Maximum lifetime (seconds) for an unresolved in-flight arrow before expiry.
/// `[design]`
pub const MAX_ARROW_FLIGHT_SECS: f32 = 12.0;

/// Threshold (seconds) separating a light melee tap from a charged power attack.
/// [design]
pub const POWER_ATTACK_HOLD_SECS: f32 = 0.28;

/// Plugin installing Oblivion combat resources, messages, and systems.
/// Every system is gated on [`nvf_assets::data::oblivion_game`].
pub struct OblivionCombatPlugin;

impl Plugin for OblivionCombatPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OblivionCombatState>()
            .init_resource::<OblivionActiveArrows>()
            .add_message::<OblivionArrowSpawnRequest>()
            .add_message::<OblivionArrowImpact>()
            .add_message::<OblivionCombatSfxRequest>()
            .add_message::<OblivionShieldSparkRequest>()
            .add_message::<OblivionAnimRequest>()
            .add_systems(
                Update,
                sync_oblivion_encumbrance_and_fatigue
                    .in_set(PlaySet::Input)
                    .run_if(in_state(PlayState::Playing))
                    .run_if(nvf_assets::data::oblivion_game),
            )
            .add_systems(
                Update,
                (step_oblivion_player_combat, step_oblivion_arrows)
                    .chain()
                    .in_set(PlaySet::Activation)
                    .run_if(in_state(PlayState::Playing))
                    .run_if(nvf_assets::data::oblivion_game),
            );
    }
}

/// Player combat skill snapshot synced from `fnv_game::oblivion_rpg`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OblivionCombatSkills {
    pub blade: u8,
    pub blunt: u8,
    pub hand_to_hand: u8,
    pub block: u8,
    pub marksman: u8,
    pub heavy_armor: u8,
    pub light_armor: u8,
    pub armorer: u8,
}

impl Default for OblivionCombatSkills {
    fn default() -> Self {
        Self {
            blade: 25,
            blunt: 25,
            hand_to_hand: 25,
            block: 25,
            marksman: 25,
            heavy_armor: 25,
            light_armor: 25,
            armorer: 25,
        }
    }
}

impl OblivionCombatSkills {
    pub const fn for_weapon_kind(self, kind: OblivionWeaponKind) -> u8 {
        match kind {
            OblivionWeaponKind::Blade1H | OblivionWeaponKind::Blade2H => self.blade,
            OblivionWeaponKind::Blunt1H | OblivionWeaponKind::Blunt2H => self.blunt,
            OblivionWeaponKind::HandToHand => self.hand_to_hand,
            OblivionWeaponKind::Bow => self.marksman,
            OblivionWeaponKind::Staff => 25,
        }
    }
}

/// Currently equipped Oblivion weapon tracked by [`OblivionCombatState`].
#[derive(Debug, Clone, PartialEq)]
pub struct EquippedOblivionWeapon {
    pub form_id: FormId,
    pub kind: OblivionWeaponKind,
    pub material: OblivionWeaponMaterial,
    pub base_damage: f32,
    pub condition: f32,
    pub max_health: i32,
    pub enchanted: bool,
    pub unbreakable: bool,
    pub poison: Option<WeaponPoisonCharge>,
}

/// Currently equipped left-hand shield (`Bip01 L Forearm`).
#[derive(Debug, Clone, PartialEq)]
pub struct EquippedOblivionShield {
    pub form_id: FormId,
    pub heavy: bool,
    pub base_ar: f32,
    pub condition: f32,
    pub max_health: i32,
    pub unbreakable: bool,
    pub enchanted: bool,
}

/// Currently equipped arrow stack backed by a real `AMMO.MODL` NIF path.
#[derive(Debug, Clone, PartialEq)]
pub struct EquippedOblivionAmmo {
    pub form_id: FormId,
    /// Lowercase manifest-verified `AMMO.MODL` path (never a synthetic primitive).
    pub nif_path: String,
    pub base_damage: f32,
    pub count: u32,
}

impl EquippedOblivionAmmo {
    /// Creates an equipped arrow entry, rejecting non-manifest NIF paths by
    /// returning `None`.
    pub fn new(form_id: FormId, nif_path: &str, base_damage: f32, count: u32) -> Option<Self> {
        if !is_verified_arrow_nif(nif_path) {
            return None;
        }
        Some(Self {
            form_id,
            nif_path: nif_path.replace('/', "\\").to_ascii_lowercase(),
            base_damage: base_damage.max(0.0),
            count,
        })
    }

    /// Safe default iron arrow stack using [`DEFAULT_ARROW_NIF`].
    pub fn iron_default(form_id: FormId, count: u32) -> Self {
        Self {
            form_id,
            nif_path: DEFAULT_ARROW_NIF.to_string(),
            base_damage: 8.0,
            count,
        }
    }
}

/// Request to spawn a real `AMMO.MODL` arrow NIF projectile in the renderer.
/// Uses real BSA meshes only (zero synthetic mesh primitives).
#[derive(Message, Debug, Clone, PartialEq)]
pub struct OblivionArrowSpawnRequest {
    pub origin: [f32; 3],
    pub velocity: [f32; 3],
    pub nif_path: String,
    pub ammo_id: FormId,
    pub bow_damage: f32,
    pub arrow_damage: f32,
    pub tension: f32,
    pub sneak: bool,
    pub material: OblivionWeaponMaterial,
    pub poison: Option<FormId>,
}

/// Impact event produced when an arrow hits a target or surface.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct OblivionArrowImpact {
    pub target: Option<u32>,
    pub position: [f32; 3],
    pub damage: f32,
    pub knocked_down: bool,
    pub paralyzed: bool,
    /// True under Oblivion's 50% arrow recovery chance.
    pub recoverable: bool,
    pub ammo_id: FormId,
    pub nif_path: String,
}

/// Request to play a manifest-verified Oblivion combat SFX (`sound\fx\...`).
#[derive(Message, Debug, Clone, PartialEq)]
pub struct OblivionCombatSfxRequest {
    pub path: &'static str,
    pub at: Option<[f32; 3]>,
    pub tag: &'static str,
}

/// Request to spawn shield-block spark VFX and clang feedback (consumed by W7.2).
#[derive(Message, Debug, Clone, PartialEq)]
pub struct OblivionShieldSparkRequest {
    pub at: [f32; 3],
    pub heavy: bool,
    pub bash: bool,
}

/// Request to play a manifest-verified Oblivion combat `.kf` animation clip.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct OblivionAnimRequest {
    pub perspective: AnimPerspective,
    pub clip_path: &'static str,
    pub looping: bool,
}

/// Active in-flight arrow tracked under gravity.
#[derive(Debug, Clone, PartialEq)]
pub struct OblivionArrowFlight {
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub nif_path: String,
    pub ammo_id: FormId,
    pub bow_damage: f32,
    pub arrow_damage: f32,
    pub tension: f32,
    pub sneak: bool,
    pub material: OblivionWeaponMaterial,
    pub poison: Option<FormId>,
    pub age_secs: f32,
}

/// Queue of live ballistic arrows waiting for renderer NIF sync / collision.
#[derive(Resource, Debug, Default, Clone)]
pub struct OblivionActiveArrows {
    pub arrows: Vec<OblivionArrowFlight>,
}

/// Result of resolving an incoming hit against the player's Oblivion block,
/// Armor Rating, and Resist Normal Weapons rules.
#[derive(Debug, Clone, PartialEq)]
pub struct OblivionIncomingHitResult {
    pub final_damage: f32,
    pub blocked: bool,
    pub resisted_normal: bool,
    pub attacker_recoils: bool,
    pub defender_staggers: bool,
    pub attacker_disarmed: bool,
    pub attacker_knocked_down: bool,
    pub sfx_paths: Vec<&'static str>,
    pub shield_spark: bool,
}

/// Result of initiating a player melee swing (before hit confirmation).
/// Durability loss and single-charge poison consumption occur only on confirmed
/// contact via [`OblivionCombatState::confirm_melee_hit`] / [`OblivionCombatState::resolve_player_melee`].
#[derive(Debug, Clone, PartialEq)]
pub struct OblivionMeleeSwingInit {
    pub clip_path: &'static str,
    pub swish_sfx: &'static str,
    pub fatigue_cost: f32,
}

/// Result of a confirmed player melee hit against a target.
#[derive(Debug, Clone, PartialEq)]
pub struct OblivionMeleeSwingResult {
    pub clip_path: &'static str,
    pub swish_sfx: &'static str,
    pub hit_sfx: &'static str,
    pub health_damage: f32,
    pub fatigue_damage: f32,
    pub resisted_ethereal: bool,
    pub weapon_broken: bool,
    pub consumed_poison: Option<FormId>,
    pub poison_sfx: Option<&'static str>,
}

/// Core runtime state for Oblivion melee, bow, shield, durability, fatigue
/// collapse, and over-encumbrance mechanics.
#[derive(Resource, Debug, Clone)]
pub struct OblivionCombatState {
    pub weapon: Option<EquippedOblivionWeapon>,
    pub shield: Option<EquippedOblivionShield>,
    pub ammo: Option<EquippedOblivionAmmo>,
    pub armor: Vec<ArmorPiece>,
    pub skills: OblivionCombatSkills,
    pub strength: u8,
    pub agility: u8,
    pub fatigue: f32,
    pub max_fatigue: f32,
    pub carry_weight: f32,
    pub over_encumbered: bool,
    pub fatigue_collapse: FatigueCollapseState,
    pub blocking: bool,
    pub bow_draw_secs: Option<f32>,
    pub attack_hold_secs: Option<f32>,
    pub attack_dir: PowerDir,
    pub swing_variant: u8,
    pub active_anim_clip: Option<&'static str>,
    pub was_weapon_out: bool,
    /// Previous frame's attack trigger state for rising-edge gating (e.g. Shield Bash).
    pub was_trigger: bool,
    pub target_resist_normal: bool,
}

impl Default for OblivionCombatState {
    fn default() -> Self {
        Self {
            weapon: None,
            shield: None,
            ammo: None,
            armor: Vec::new(),
            skills: OblivionCombatSkills::default(),
            strength: 40,
            agility: 40,
            fatigue: 160.0,
            max_fatigue: 160.0,
            carry_weight: 0.0,
            over_encumbered: false,
            fatigue_collapse: FatigueCollapseState::default(),
            blocking: false,
            bow_draw_secs: None,
            attack_hold_secs: None,
            attack_dir: PowerDir::Stand,
            swing_variant: 0,
            active_anim_clip: None,
            was_weapon_out: false,
            was_trigger: false,
            target_resist_normal: false,
        }
    }
}

impl OblivionCombatState {
    /// Active weapon kind, falling back to bare fists (`HandToHand`).
    pub fn active_weapon_kind(&self) -> OblivionWeaponKind {
        self.weapon.as_ref().map_or(OblivionWeaponKind::HandToHand, |w| w.kind)
    }

    /// Equips `weapon`, clearing any poison on the old weapon and automatically
    /// unequipping a left-hand shield when equipping a 2H weapon, Bow, or Staff.
    /// Returns the auto-unequipped shield, if any.
    pub fn equip_weapon(&mut self, weapon: EquippedOblivionWeapon) -> Option<EquippedOblivionShield> {
        if let Some(old) = self.weapon.as_mut() {
            if let Some(p) = old.poison.as_mut() {
                p.clear_on_unequip();
            }
        }
        let unequipped = if sheathe_plan(weapon.kind).auto_unequip_shield {
            self.shield.take()
        } else {
            None
        };
        self.weapon = Some(weapon);
        self.bow_draw_secs = None;
        self.attack_hold_secs = None;
        unequipped
    }

    /// Returns `true` when movement and jumping are rooted (over-encumbered or
    /// collapsed from depleted fatigue).
    pub const fn movement_blocked(&self) -> bool {
        self.over_encumbered || self.fatigue_collapse.blocks_actions()
    }

    /// Computes total equipped Armor Rating (strictly capped at `85.0`).
    pub fn current_armor_rating(&self) -> f32 {
        let mut pieces = self.armor.clone();
        if let Some(sh) = &self.shield {
            pieces.push(ArmorPiece {
                base_ar: sh.base_ar,
                heavy: sh.heavy,
                condition: sh.condition,
                max_health: sh.max_health,
                unbreakable: sh.unbreakable,
            });
        }
        total_armor_rating(&pieces, self.skills.heavy_armor, self.skills.light_armor)
    }

    /// Coats the currently equipped poisonable weapon with a single-charge poison.
    pub fn coat_weapon_poison(&mut self, poison_id: FormId) -> Result<&'static str, &'static str> {
        let Some(w) = self.weapon.as_mut() else {
            return Err("cannot poison bare fists");
        };
        if !w.kind.is_poisonable() {
            return Err("weapon cannot be poisoned");
        }
        w.poison = Some(WeaponPoisonCharge::coat(poison_id));
        Ok(poison_apply_sfx())
    }

    /// Attempts a Shield Bash (`Block >= 75`, manifest clip `blockattack.kf`).
    pub fn try_shield_bash(&mut self, perspective: AnimPerspective) -> Option<(&'static str, &'static str)> {
        let sh = self.shield.as_ref()?;
        if !self.blocking || self.movement_blocked() || !can_shield_bash(self.skills.block) {
            return None;
        }
        let kind = self.active_weapon_kind();
        let clip = shield_block_anim_path(perspective, CombatAnimSlot::BlockAttack)
            .unwrap_or_else(|| combat_anim_path(perspective, kind, CombatAnimSlot::BlockAttack, false));
        let sfx = block_clang_sfx(BlockKind::Shield, sh.heavy, self.swing_variant);
        self.swing_variant = self.swing_variant.wrapping_add(1);
        self.active_anim_clip = Some(clip);
        Some((clip, sfx))
    }

    /// Starts a player melee swing (animation clip, swish SFX, and swing fatigue
    /// cost only). Never degrades weapon durability or consumes coated poison on
    /// an unconfirmed empty-air swing.
    pub fn start_player_melee(
        &mut self,
        perspective: AnimPerspective,
        sneaking: bool,
        power: Option<PowerDir>,
    ) -> OblivionMeleeSwingInit {
        let kind = self.active_weapon_kind();
        let slot = match power {
            Some(dir) => CombatAnimSlot::AttackPower(dir),
            None => {
                if self.swing_variant.is_multiple_of(2) {
                    CombatAnimSlot::AttackRight
                } else {
                    CombatAnimSlot::AttackLeft
                }
            }
        };
        let clip_path = combat_anim_path(perspective, kind, slot, sneaking);
        let variant = self.swing_variant;
        self.swing_variant = self.swing_variant.wrapping_add(1);
        self.active_anim_clip = Some(clip_path);

        let (base_damage, condition, enchanted, bypasses_ethereal) = match self.weapon.as_ref() {
            Some(w) => (
                w.base_damage,
                w.condition,
                w.enchanted,
                w.enchanted || !matches!(w.material, OblivionWeaponMaterial::Normal),
            ),
            None => (4.0, 1.0, false, false),
        };
        let _ = enchanted;
        let out = resolve_melee_attack(&MeleeAttackInput {
            weapon_kind: kind,
            base_damage,
            skill: self.skills.for_weapon_kind(kind),
            strength: self.strength,
            condition,
            current_fatigue: self.fatigue,
            max_fatigue: self.max_fatigue,
            power,
            sneak: sneaking,
            target_ethereal: false,
            weapon_bypasses_ethereal: bypasses_ethereal,
            target_recoiling: false,
            perk_roll: 1.0,
        });
        self.fatigue = (self.fatigue - out.attacker_fatigue_cost).max(0.0);

        OblivionMeleeSwingInit {
            clip_path,
            swish_sfx: weapon_swish_sfx(kind, variant),
            fatigue_cost: out.attacker_fatigue_cost,
        }
    }

    /// Confirms a player melee hit on actual contact with a target (delegates to
    /// [`Self::resolve_player_melee`]).
    pub fn confirm_melee_hit(
        &mut self,
        perspective: AnimPerspective,
        sneaking: bool,
        power: Option<PowerDir>,
        target_flesh: bool,
        target_ethereal: bool,
        perk_roll: f32,
    ) -> OblivionMeleeSwingResult {
        self.resolve_player_melee(perspective, sneaking, power, target_flesh, target_ethereal, perk_roll)
    }

    /// Resolves a confirmed player melee hit (light or directional power attack),
    /// returning manifest clip/SFX paths, Ghost resistance, durability loss,
    /// and any consumed single-charge poison.
    ///
    /// `[documented: UESP Oblivion Combat/Ghosts]` Enchanted, Silver, and Daedric
    /// weapons all bypass ethereal/ghost immunity.
    pub fn resolve_player_melee(
        &mut self,
        perspective: AnimPerspective,
        sneaking: bool,
        power: Option<PowerDir>,
        target_flesh: bool,
        target_ethereal: bool,
        perk_roll: f32,
    ) -> OblivionMeleeSwingResult {
        let kind = self.active_weapon_kind();
        let slot = match power {
            Some(dir) => CombatAnimSlot::AttackPower(dir),
            None => {
                if self.swing_variant.is_multiple_of(2) {
                    CombatAnimSlot::AttackRight
                } else {
                    CombatAnimSlot::AttackLeft
                }
            }
        };
        let clip_path = combat_anim_path(perspective, kind, slot, sneaking);
        let variant = self.swing_variant;
        self.swing_variant = self.swing_variant.wrapping_add(1);
        self.active_anim_clip = Some(clip_path);

        let (base_damage, condition, enchanted, bypasses_ethereal) = match self.weapon.as_ref() {
            Some(w) => (
                w.base_damage,
                w.condition,
                w.enchanted,
                w.enchanted || !matches!(w.material, OblivionWeaponMaterial::Normal),
            ),
            None => (4.0, 1.0, false, false),
        };
        let out = resolve_melee_attack(&MeleeAttackInput {
            weapon_kind: kind,
            base_damage,
            skill: self.skills.for_weapon_kind(kind),
            strength: self.strength,
            condition,
            current_fatigue: self.fatigue,
            max_fatigue: self.max_fatigue,
            power,
            sneak: sneaking,
            target_ethereal,
            weapon_bypasses_ethereal: bypasses_ethereal,
            target_recoiling: false,
            perk_roll,
        });
        self.fatigue = (self.fatigue - out.attacker_fatigue_cost).max(0.0);

        let mut weapon_broken = out.weapon_broken;
        let mut consumed_poison = None;
        let mut poison_sfx = None;
        if !out.resisted_ethereal && !out.weapon_broken {
            if let Some(w) = self.weapon.as_mut() {
                let (next_cond, broke) =
                    degrade_weapon_on_hit(w.condition, w.max_health, out.health_damage, w.unbreakable);
                w.condition = next_cond;
                weapon_broken = broke;
                if let Some(p) = w.poison.as_mut() {
                    if let Some(pid) = p.consume_on_hit() {
                        consumed_poison = Some(pid);
                        poison_sfx = Some(poison_hit_sfx());
                    }
                }
            }
        }

        OblivionMeleeSwingResult {
            clip_path,
            swish_sfx: weapon_swish_sfx(kind, variant),
            hit_sfx: weapon_hit_sfx(kind, target_flesh, enchanted, variant),
            health_damage: out.health_damage,
            fatigue_damage: out.fatigue_damage,
            resisted_ethereal: out.resisted_ethereal,
            weapon_broken,
            consumed_poison,
            poison_sfx,
        }
    }

    /// Resolves an incoming physical attack against Resist Normal Weapons,
    /// active Shield/Weapon block, 0..=85% Armor Rating cap, and durability.
    #[allow(clippy::too_many_arguments)]
    pub fn resolve_incoming_hit(
        &mut self,
        raw_damage: f32,
        attacker_skill: u8,
        incoming_power: bool,
        material: OblivionWeaponMaterial,
        attacker_kind: OblivionWeaponKind,
        recoil_roll: f32,
        perk_roll: f32,
    ) -> OblivionIncomingHitResult {
        let (after_resist, resisted_normal) = apply_resist_normal_weapons(
            raw_damage,
            self.target_resist_normal,
            material,
            attacker_kind,
            attacker_skill,
        );
        if resisted_normal {
            return OblivionIncomingHitResult {
                final_damage: 0.0,
                blocked: false,
                resisted_normal: true,
                attacker_recoils: false,
                defender_staggers: false,
                attacker_disarmed: false,
                attacker_knocked_down: false,
                sfx_paths: Vec::new(),
                shield_spark: false,
            };
        }

        let mut damage = after_resist;
        let mut sfx_paths = Vec::new();
        let mut shield_spark = false;
        let mut blocked = false;
        let mut attacker_recoils = false;
        let mut defender_staggers = false;
        let mut attacker_disarmed = false;
        let mut attacker_knocked_down = false;
        let mut blocked_no_degrade = false;

        if self.blocking && !self.fatigue_collapse.blocks_actions() {
            let block_kind = if self.shield.is_some() {
                BlockKind::Shield
            } else if self.active_weapon_kind() == OblivionWeaponKind::HandToHand {
                BlockKind::HandToHand
            } else {
                BlockKind::Weapon
            };
            let blk = resolve_block(&BlockInput {
                incoming_damage: damage,
                block_kind,
                block_skill: self.skills.block,
                attacker_skill,
                incoming_power,
                perk_roll,
                recoil_roll,
            });
            damage = blk.remaining_damage;
            self.fatigue = (self.fatigue - blk.defender_fatigue_cost).max(0.0);
            blocked = true;
            attacker_recoils = blk.attacker_recoils;
            defender_staggers = blk.defender_staggers;
            attacker_disarmed = blk.attacker_disarmed;
            attacker_knocked_down = blk.attacker_knocked_down;
            blocked_no_degrade = !blk.degrades_equipment;
            let heavy_shield = self.shield.as_ref().is_some_and(|s| s.heavy);
            sfx_paths.push(block_clang_sfx(block_kind, heavy_shield, self.swing_variant));
            shield_spark = block_kind == BlockKind::Shield;
            if blk.degrades_equipment {
                if let Some(sh) = self.shield.as_mut() {
                    let (nc, _) = degrade_armor_on_hit(sh.condition, sh.max_health, raw_damage, sh.unbreakable, false);
                    sh.condition = nc;
                }
            }
        }

        let ar = self.current_armor_rating();
        let final_damage = apply_armor_rating(damage, ar);
        let any_heavy = self.armor.iter().any(|p| p.heavy && p.condition > 0.0);
        if !self.armor.is_empty() {
            sfx_paths.push(armor_hit_sfx(any_heavy, self.swing_variant));
            for piece in &mut self.armor {
                let (nc, _) =
                    degrade_armor_on_hit(piece.condition, piece.max_health, raw_damage, piece.unbreakable, blocked_no_degrade);
                piece.condition = nc;
            }
        }
        self.swing_variant = self.swing_variant.wrapping_add(1);

        OblivionIncomingHitResult {
            final_damage,
            blocked,
            resisted_normal: false,
            attacker_recoils,
            defender_staggers,
            attacker_disarmed,
            attacker_knocked_down,
            sfx_paths,
            shield_spark,
        }
    }

    /// Repairs the equipped weapon using an Armorer Repair Hammer.
    pub fn repair_equipped_weapon(&mut self, break_roll: f32) -> Result<(RepairResult, &'static str), RepairError> {
        let Some(w) = self.weapon.as_mut() else {
            return Err(RepairError::Unbreakable);
        };
        let res = repair_item_with_hammer(self.skills.armorer, w.condition, w.enchanted, w.unbreakable, break_roll)?;
        w.condition = res.condition_after;
        Ok((res, repair_hammer_sfx(res.hammer_broke)))
    }

    /// Repairs an equipped armor piece by index using an Armorer Repair Hammer.
    pub fn repair_armor_piece(
        &mut self,
        index: usize,
        enchanted: bool,
        break_roll: f32,
    ) -> Result<(RepairResult, &'static str), RepairError> {
        let Some(piece) = self.armor.get_mut(index) else {
            return Err(RepairError::Unbreakable);
        };
        let res = repair_item_with_hammer(
            self.skills.armorer,
            piece.condition,
            enchanted,
            piece.unbreakable,
            break_roll,
        )?;
        piece.condition = res.condition_after;
        Ok((res, repair_hammer_sfx(res.hammer_broke)))
    }
}

/// Computes Oblivion's directional power-attack direction from `MoveIntent`.
pub fn power_dir_from_intent(intent: &MoveIntent) -> PowerDir {
    if intent.forward > 0.25 {
        PowerDir::Forward
    } else if intent.forward < -0.25 {
        PowerDir::Back
    } else if intent.right > 0.25 {
        PowerDir::Right
    } else if intent.right < -0.25 {
        PowerDir::Left
    } else {
        PowerDir::Stand
    }
}

fn sync_oblivion_encumbrance_and_fatigue(
    time: Res<Time>,
    mut state: ResMut<OblivionCombatState>,
    mut intent: Option<ResMut<MoveIntent>>,
    mut sfx: MessageWriter<OblivionCombatSfxRequest>,
) {
    state.over_encumbered = is_over_encumbered(state.carry_weight, f32::from(state.strength));
    let fatigue = state.fatigue;
    let just_collapsed = state.fatigue_collapse.step(fatigue, time.delta_secs());
    if just_collapsed {
        let heavy = state.armor.iter().any(|p| p.heavy && p.condition > 0.0);
        sfx.write(OblivionCombatSfxRequest {
            path: bodyfall_sfx(heavy, state.swing_variant),
            at: None,
            tag: "fatigue_collapse",
        });
    }
    if state.movement_blocked() {
        if let Some(intent) = intent.as_mut() {
            intent.forward = 0.0;
            intent.right = 0.0;
            intent.jump = false;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn step_oblivion_player_combat(
    time: Res<Time>,
    mut state: ResMut<OblivionCombatState>,
    control: Option<Res<PlayerControl>>,
    player: Option<Res<Player>>,
    intent: Option<Res<MoveIntent>>,
    mut arrows: ResMut<OblivionActiveArrows>,
    mut arrow_spawns: MessageWriter<OblivionArrowSpawnRequest>,
    mut sfx: MessageWriter<OblivionCombatSfxRequest>,
    mut sparks: MessageWriter<OblivionShieldSparkRequest>,
    mut anims: MessageWriter<OblivionAnimRequest>,
) {
    let (Some(control), Some(player)) = (control, player) else { return };
    let dt = time.delta_secs();
    let perspective = if control.pov == Pov::Third {
        AnimPerspective::ThirdPerson
    } else {
        AnimPerspective::FirstPerson
    };
    let kind = state.active_weapon_kind();
    let enchanted = state.weapon.as_ref().is_some_and(|w| w.enchanted);

    // Draw / sheathe transitions.
    if control.weapon_out != state.was_weapon_out {
        state.was_weapon_out = control.weapon_out;
        let slot = if control.weapon_out { CombatAnimSlot::Equip } else { CombatAnimSlot::Unequip };
        let clip_path = combat_anim_path(perspective, kind, slot, control.sneak);
        state.active_anim_clip = Some(clip_path);
        anims.write(OblivionAnimRequest { perspective, clip_path, looping: false });
        sfx.write(OblivionCombatSfxRequest {
            path: if control.weapon_out {
                weapon_draw_sfx(kind, enchanted)
            } else {
                weapon_sheathe_sfx(kind)
            },
            at: None,
            tag: if control.weapon_out { "weapon_draw" } else { "weapon_sheathe" },
        });
    }

    let trigger_just_pressed = control.trigger && !state.was_trigger;
    state.was_trigger = control.trigger;

    if !control.weapon_out || state.fatigue_collapse.blocks_actions() {
        state.blocking = false;
        state.bow_draw_secs = None;
        state.attack_hold_secs = None;
        return;
    }

    // Active block & Shield Bash (Block >= 75 [documented: UESP], rising-edge gated).
    state.blocking = control.aiming;
    if state.blocking && trigger_just_pressed && state.shield.is_some() {
        if let Some((clip_path, bash_sfx)) = state.try_shield_bash(perspective) {
            anims.write(OblivionAnimRequest { perspective, clip_path, looping: false });
            sfx.write(OblivionCombatSfxRequest { path: bash_sfx, at: None, tag: "shield_bash" });
            sparks.write(OblivionShieldSparkRequest {
                at: player.eye(),
                heavy: state.shield.as_ref().is_some_and(|s| s.heavy),
                bash: true,
            });
            return;
        }
    }

    // Bow draw tension & real `AMMO.MODL` arrow release.
    if kind == OblivionWeaponKind::Bow {
        if control.trigger {
            if state.bow_draw_secs.is_none() {
                state.bow_draw_secs = Some(0.0);
                sfx.write(OblivionCombatSfxRequest { path: bow_draw_sfx(), at: None, tag: "bow_draw" });
            }
            if let Some(secs) = state.bow_draw_secs.as_mut() {
                *secs += dt;
            }
        } else if let Some(draw_secs) = state.bow_draw_secs.take() {
            let shot_ammo = state.ammo.as_mut().filter(|a| a.count > 0).map(|ammo| {
                ammo.count -= 1;
                (ammo.nif_path.clone(), ammo.form_id, ammo.base_damage)
            });
            if let Some((nif_path, ammo_id, arrow_damage)) = shot_ammo {
                let tension = bow_draw_tension(draw_secs, BOW_FULL_DRAW_SECS);
                let speed = arrow_launch_speed(BASE_ARROW_SPEED, tension);
                let dir = player.look_dir();
                let origin = player.eye();
                let vel = [dir[0] * speed, dir[1] * speed, dir[2] * speed];
                let bow_damage = state.weapon.as_ref().map_or(0.0, |w| w.base_damage);
                let material = state.weapon.as_ref().map_or(OblivionWeaponMaterial::Normal, |w| w.material);
                let poison = state.weapon.as_mut().and_then(|w| w.poison.as_mut()).and_then(WeaponPoisonCharge::consume_on_hit);
                let req = OblivionArrowSpawnRequest {
                    origin,
                    velocity: vel,
                    nif_path,
                    ammo_id,
                    bow_damage,
                    arrow_damage,
                    tension,
                    sneak: control.sneak,
                    material,
                    poison,
                };
                arrows.arrows.push(OblivionArrowFlight {
                    pos: req.origin,
                    vel: req.velocity,
                    nif_path: req.nif_path.clone(),
                    ammo_id: req.ammo_id,
                    bow_damage: req.bow_damage,
                    arrow_damage: req.arrow_damage,
                    tension: req.tension,
                    sneak: req.sneak,
                    material: req.material,
                    poison: req.poison,
                    age_secs: 0.0,
                });
                arrow_spawns.write(req);
                let clip_path = combat_anim_path(perspective, OblivionWeaponKind::Bow, CombatAnimSlot::AttackRight, control.sneak);
                state.active_anim_clip = Some(clip_path);
                anims.write(OblivionAnimRequest { perspective, clip_path, looping: false });
                sfx.write(OblivionCombatSfxRequest { path: bow_release_sfx(), at: Some(origin), tag: "bow_release" });
                if poison.is_some() {
                    sfx.write(OblivionCombatSfxRequest { path: poison_hit_sfx(), at: Some(origin), tag: "poison_bow" });
                }
            }
        }
        return;
    }

    // Melee light tap vs 4-directional charged power attack.
    // Swing initiation only plays the clip/swish SFX and consumes swing fatigue;
    // durability loss and 1-charge poison consumption happen ONLY on hit confirmation.
    if control.trigger {
        if state.attack_hold_secs.is_none() {
            state.attack_hold_secs = Some(0.0);
            state.attack_dir = intent.as_deref().map_or(PowerDir::Stand, power_dir_from_intent);
        }
        if let Some(secs) = state.attack_hold_secs.as_mut() {
            *secs += dt;
        }
    } else if let Some(held_secs) = state.attack_hold_secs.take() {
        let power = (held_secs >= POWER_ATTACK_HOLD_SECS).then_some(state.attack_dir);
        let swing = state.start_player_melee(perspective, control.sneak, power);
        anims.write(OblivionAnimRequest { perspective, clip_path: swing.clip_path, looping: false });
        sfx.write(OblivionCombatSfxRequest { path: swing.swish_sfx, at: None, tag: "melee_swish" });
    }
}

fn step_oblivion_arrows(
    time: Res<Time>,
    mut active: ResMut<OblivionActiveArrows>,
    state: Res<OblivionCombatState>,
    mut impacts: MessageWriter<OblivionArrowImpact>,
    mut sfx: MessageWriter<OblivionCombatSfxRequest>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 || !dt.is_finite() {
        return;
    }
    let mut keep = Vec::with_capacity(active.arrows.len());
    for mut arrow in active.arrows.drain(..) {
        let (next_pos, next_vel) = step_arrow_ballistics(arrow.pos, arrow.vel, ARROW_GRAVITY, dt);
        arrow.pos = next_pos;
        arrow.vel = next_vel;
        arrow.age_secs += dt;
        if arrow.age_secs >= MAX_ARROW_FLIGHT_SECS {
            let outcome = resolve_arrow_hit(&ArrowHitInput {
                bow_base_damage: arrow.bow_damage,
                arrow_base_damage: arrow.arrow_damage,
                marksman_skill: state.skills.marksman,
                agility: state.agility,
                bow_condition: state.weapon.as_ref().map_or(1.0, |w| w.condition),
                tension: arrow.tension,
                sneak: arrow.sneak,
                perk_roll: 1.0,
                recovery_roll: 0.25, // 50% base recovery check default
            });
            impacts.write(OblivionArrowImpact {
                target: None,
                position: arrow.pos,
                damage: outcome.damage,
                knocked_down: outcome.knocked_down,
                paralyzed: outcome.paralyzed,
                recoverable: outcome.recoverable,
                ammo_id: arrow.ammo_id,
                nif_path: arrow.nif_path,
            });
            sfx.write(OblivionCombatSfxRequest {
                path: bow_impact_sfx(0),
                at: Some(arrow.pos),
                tag: "arrow_impact",
            });
        } else {
            keep.push(arrow);
        }
    }
    active.arrows = keep;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ammo_validates_only_manifest_nifs() {
        assert!(EquippedOblivionAmmo::new(FormId(0x10), r"meshes\weapons\steel\arrow.nif", 10.0, 20).is_some());
        assert!(EquippedOblivionAmmo::new(FormId(0x11), "Meshes/Weapons/Daedric/Arrow.NIF", 16.0, 5).is_some());
        assert!(EquippedOblivionAmmo::new(FormId(0x12), "meshes/fake/cylinder_arrow.nif", 99.0, 1).is_none());
    }

    #[test]
    fn equipping_two_handed_bow_or_staff_auto_unequips_shield() {
        let mut st = OblivionCombatState {
            shield: Some(EquippedOblivionShield {
                form_id: FormId(0x200),
                heavy: true,
                base_ar: 10.0,
                condition: 1.0,
                max_health: 200,
                unbreakable: false,
                enchanted: false,
            }),
            ..Default::default()
        };

        let make_w = |kind| EquippedOblivionWeapon {
            form_id: FormId(0x100),
            kind,
            material: OblivionWeaponMaterial::Normal,
            base_damage: 12.0,
            condition: 1.0,
            max_health: 150,
            enchanted: false,
            unbreakable: false,
            poison: None,
        };

        // 1H keeps shield.
        assert!(st.equip_weapon(make_w(OblivionWeaponKind::Blade1H)).is_none());
        assert!(st.shield.is_some());

        // 2H auto-unequips shield.
        assert!(st.equip_weapon(make_w(OblivionWeaponKind::Blade2H)).is_some());
        assert!(st.shield.is_none());

        // Bow and Staff also auto-unequip shield.
        st.shield = Some(EquippedOblivionShield {
            form_id: FormId(0x201),
            heavy: false,
            base_ar: 6.0,
            condition: 1.0,
            max_health: 120,
            unbreakable: false,
            enchanted: false,
        });
        assert!(st.equip_weapon(make_w(OblivionWeaponKind::Bow)).is_some());
        assert!(st.shield.is_none());
    }

    #[test]
    fn shield_bash_requires_block_75_and_emits_manifest_clip_and_clang() {
        let mut st = OblivionCombatState {
            shield: Some(EquippedOblivionShield {
                form_id: FormId(0x202),
                heavy: true,
                base_ar: 12.0,
                condition: 1.0,
                max_health: 200,
                unbreakable: false,
                enchanted: false,
            }),
            blocking: true,
            ..Default::default()
        };
        st.skills.block = 74;
        assert!(st.try_shield_bash(AnimPerspective::FirstPerson).is_none());

        st.skills.block = 75;
        let Some((clip, sfx)) = st.try_shield_bash(AnimPerspective::FirstPerson) else {
            panic!("Block 75 shield bash should succeed");
        };
        assert_eq!(clip, r"meshes\characters\_1stperson\blockattack.kf");
        assert!(sfx.contains("shieldheavy"));
    }

    #[test]
    fn melee_ghost_resist_poison_and_swish_sfx() {
        let mut st = OblivionCombatState::default();
        st.equip_weapon(EquippedOblivionWeapon {
            form_id: FormId(0x300),
            kind: OblivionWeaponKind::Blade1H,
            material: OblivionWeaponMaterial::Normal,
            base_damage: 14.0,
            condition: 1.0,
            max_health: 100,
            enchanted: false,
            unbreakable: false,
            poison: None,
        });
        assert!(st.coat_weapon_poison(FormId(0x400)).is_ok());

        let resisted = st.resolve_player_melee(AnimPerspective::FirstPerson, false, Some(PowerDir::Forward), true, true, 1.0);
        assert!(resisted.resisted_ethereal);
        assert_eq!(resisted.health_damage, 0.0);
        assert!(resisted.swish_sfx.contains(r"\swish\"));
        assert_eq!(resisted.consumed_poison, None);

        let hit = st.resolve_player_melee(AnimPerspective::FirstPerson, false, Some(PowerDir::Forward), true, false, 1.0);
        assert!(!hit.resisted_ethereal);
        assert!(hit.health_damage > 0.0);
        assert_eq!(hit.consumed_poison, Some(FormId(0x400)));
        assert!(hit.poison_sfx.is_some());
    }

    #[test]
    fn repair_hammer_enforces_journeyman_expert_and_master_perks() {
        let mut st = OblivionCombatState::default();
        st.equip_weapon(EquippedOblivionWeapon {
            form_id: FormId(0x500),
            kind: OblivionWeaponKind::Blade1H,
            material: OblivionWeaponMaterial::Enchanted,
            base_damage: 15.0,
            condition: 0.9,
            max_health: 200,
            enchanted: true,
            unbreakable: false,
            poison: None,
        });
        st.skills.armorer = 40;
        assert_eq!(st.repair_equipped_weapon(0.9), Err(RepairError::RequiresJourneymanForEnchanted));

        st.skills.armorer = 75;
        let Ok((res, sfx)) = st.repair_equipped_weapon(0.99) else {
            panic!("Expert Armorer should repair enchanted weapon");
        };
        assert!(res.condition_after > 1.0 && res.condition_after <= 1.25);
        assert_eq!(sfx, r"sound\fx\ui\ui_armorweapon_repair.wav");

        st.skills.armorer = 100;
        if let Some(w) = st.weapon.as_mut() {
            w.condition = 0.5;
        }
        let Ok((mres, _)) = st.repair_equipped_weapon(0.0) else {
            panic!("Master Armorer should succeed with unbreakable hammer");
        };
        assert!(!mres.hammer_broke);
    }

    #[test]
    fn incoming_hit_respects_block_armor_cap_and_ghost_resist() {
        let mut st = OblivionCombatState {
            shield: Some(EquippedOblivionShield {
                form_id: FormId(0x600),
                heavy: true,
                base_ar: 50.0,
                condition: 1.0,
                max_health: 200,
                unbreakable: false,
                enchanted: false,
            }),
            armor: vec![ArmorPiece {
                base_ar: 60.0,
                heavy: true,
                condition: 1.0,
                max_health: 300,
                unbreakable: false,
            }],
            blocking: true,
            target_resist_normal: true,
            ..Default::default()
        };
        st.skills.block = 100;
        st.skills.heavy_armor = 100;

        let blocked_normal = st.resolve_incoming_hit(100.0, 20, false, OblivionWeaponMaterial::Normal, OblivionWeaponKind::Blade1H, 0.1, 0.9);
        assert!(blocked_normal.resisted_normal);
        assert_eq!(blocked_normal.final_damage, 0.0);

        let blocked_silver = st.resolve_incoming_hit(100.0, 20, false, OblivionWeaponMaterial::Silver, OblivionWeaponKind::Blade1H, 0.1, 0.9);
        assert!(blocked_silver.blocked);
        assert!(blocked_silver.shield_spark);
        // 100 -> blocked 75% => 25 -> 85% armor cap => 3.75.
        assert!((blocked_silver.final_damage - 3.75).abs() < 1e-4);
    }

    #[test]
    fn over_encumbrance_and_fatigue_collapse_block_movement() {
        let mut st = OblivionCombatState {
            strength: 40,
            carry_weight: 201.0,
            fatigue: 50.0,
            ..Default::default()
        };
        st.over_encumbered = is_over_encumbered(st.carry_weight, f32::from(st.strength));
        assert!(st.movement_blocked());

        st.carry_weight = 100.0;
        st.over_encumbered = is_over_encumbered(st.carry_weight, f32::from(st.strength));
        assert!(!st.movement_blocked());

        assert!(st.fatigue_collapse.step(0.0, 0.016));
        assert!(st.movement_blocked());
    }

    #[test]
    fn shield_bash_fires_once_per_trigger_press() {
        let mut app = App::new();
        app.init_resource::<Time>();
        app.add_message::<OblivionArrowSpawnRequest>();
        app.add_message::<OblivionCombatSfxRequest>();
        app.add_message::<OblivionShieldSparkRequest>();
        app.add_message::<OblivionAnimRequest>();
        app.init_resource::<OblivionActiveArrows>();

        let mut st = OblivionCombatState {
            shield: Some(EquippedOblivionShield {
                form_id: FormId(0x700),
                heavy: true,
                base_ar: 12.0,
                condition: 1.0,
                max_health: 200,
                unbreakable: false,
                enchanted: false,
            }),
            was_weapon_out: true,
            ..Default::default()
        };
        st.skills.block = 75;
        app.insert_resource(st);
        app.insert_resource(Player {
            heading: 0.0,
            pitch: 0.0,
            eye_height: 120.0,
            feet: [0.0; 3],
            body_eye: None,
            body_view: None,
            placed: None,
        });
        app.insert_resource(PlayerControl {
            weapon_out: true,
            aiming: true,
            trigger: true,
            ..Default::default()
        });
        app.add_systems(Update, step_oblivion_player_combat);

        // Hold Block + Attack across 3 consecutive frames: only 1 bash must emit.
        let mut cursor = app.world().resource::<Messages<OblivionShieldSparkRequest>>().get_cursor();
        let mut held_sparks = 0usize;
        for _ in 0..3 {
            app.update();
            let sparks = app.world().resource::<Messages<OblivionShieldSparkRequest>>();
            held_sparks += cursor.read(sparks).count();
        }
        assert_eq!(held_sparks, 1, "holding Block+Attack must emit exactly 1 shield bash");

        // Releasing and pressing again fires a second bash.
        if let Some(mut ctrl) = app.world_mut().get_resource_mut::<PlayerControl>() {
            ctrl.trigger = false;
        }
        app.update();
        if let Some(mut ctrl) = app.world_mut().get_resource_mut::<PlayerControl>() {
            ctrl.trigger = true;
        }
        app.update();
        let sparks = app.world().resource::<Messages<OblivionShieldSparkRequest>>();
        let spark_count_after = cursor.read(sparks).count();
        assert_eq!(spark_count_after, 1, "new press must emit a second shield bash");
    }

    #[test]
    fn whiffed_melee_swing_preserves_durability_and_poison() {
        let mut st = OblivionCombatState::default();
        st.equip_weapon(EquippedOblivionWeapon {
            form_id: FormId(0x710),
            kind: OblivionWeaponKind::Blade1H,
            material: OblivionWeaponMaterial::Normal,
            base_damage: 14.0,
            condition: 1.0,
            max_health: 100,
            enchanted: false,
            unbreakable: false,
            poison: None,
        });
        assert!(st.coat_weapon_poison(FormId(0x711)).is_ok());
        let fatigue_before = st.fatigue;

        let swing = st.start_player_melee(AnimPerspective::FirstPerson, false, Some(PowerDir::Forward));
        assert!(swing.swish_sfx.contains(r"\swish\"));
        assert!(st.fatigue < fatigue_before);
        let Some(w) = st.weapon.as_ref() else {
            panic!("weapon should remain equipped");
        };
        assert_eq!(w.condition, 1.0, "empty-air swing must not degrade weapon durability");
        assert!(w.poison.is_some(), "empty-air swing must not consume 1-charge poison");
    }

    #[test]
    fn enchanted_normal_weapon_bypasses_ghost_immunity() {
        let mut st = OblivionCombatState::default();
        st.equip_weapon(EquippedOblivionWeapon {
            form_id: FormId(0x720),
            kind: OblivionWeaponKind::Blade1H,
            material: OblivionWeaponMaterial::Normal,
            base_damage: 14.0,
            condition: 1.0,
            max_health: 100,
            enchanted: true,
            unbreakable: false,
            poison: None,
        });
        let hit = st.confirm_melee_hit(AnimPerspective::FirstPerson, false, None, true, true, 1.0);
        assert!(!hit.resisted_ethereal, "enchanted Normal-material weapon must bypass ghost immunity");
        assert!(hit.health_damage > 0.0);
    }
}
