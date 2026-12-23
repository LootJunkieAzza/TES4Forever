//! Soul Trap capture, soul gems, recharging, Varla/Welkynd stones,
//! spellmaking & enchanting altars, scrolls, and staves.

use std::collections::BTreeSet;

use fnv_sim::FormId;
use serde::{Deserialize, Serialize};

use super::{
    effect_base_magicka_cost, resolve_delivery, CastError, DeliverySpec, EffectItemDef,
    EnchantmentDef, EnchantmentType, MagicSchool, OblivionMagicData, SoulGemDef, SoulLevel,
    ENCHANTING_GOLD_MULT, MAX_WEAPON_ENCHANT_STRIKE_COST, MGEF_FLAG_ENCHANTING,
    MGEF_FLAG_SPELLMAKING, SOUL_CAPACITY_GRAND, SPELLMAKING_GOLD_MULT,
};
use crate::rpg::{MasteryTier, OblivionCharacterState};

// ---- 6. Soul Trap, Soul Gems, Azura's Star, Varla & Welkynd Stones -----------

/// Mutable inventory soul-gem entry for Soul Trap capture & weapon recharging.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventorySoulGem {
    pub form_id: FormId,
    pub capacity: SoulLevel,
    pub soul: SoulLevel,
    pub is_black: bool,
    pub is_reusable: bool,
}

impl InventorySoulGem {
    pub fn from_def(def: &SoulGemDef) -> Self {
        Self {
            form_id: def.form_id,
            capacity: def.capacity,
            soul: def.soul,
            is_black: def.is_black,
            is_reusable: def.is_reusable,
        }
    }

    pub const fn is_empty(&self) -> bool {
        matches!(self.soul, SoulLevel::None)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoulTrapResult {
    Captured { gem_index: usize, soul: SoulLevel, gem_form_id: FormId },
    TargetNotSoulTrapped,
    NpcRequiresBlackSoulGem,
    NoSuitableGem,
}

/// Captures a dying target's soul into the smallest suitable empty soul gem.
/// NPC souls always capture at `SoulLevel::Grand` and require a Black Soul Gem.
pub fn capture_soul(
    gems: &mut [InventorySoulGem],
    target_soul: SoulLevel,
    is_npc: bool,
    target_soul_trapped: bool,
) -> SoulTrapResult {
    if !target_soul_trapped {
        return SoulTrapResult::TargetNotSoulTrapped;
    }
    let soul_to_capture = if is_npc { SoulLevel::Grand } else { target_soul };
    if soul_to_capture == SoulLevel::None {
        return SoulTrapResult::NoSuitableGem;
    }

    // Pick smallest empty gem that fits; at equal Grand capacity, Black Soul Gems
    // fill BEFORE Azura's Star (reusable) even for creature souls!
    // `[documented: UESP Oblivion:Soul Trap]`
    let mut best: Option<(usize, SoulLevel, bool)> = None;
    for (idx, gem) in gems.iter().enumerate() {
        if !gem.is_empty() {
            continue;
        }
        if is_npc && !gem.is_black {
            continue;
        }
        if gem.capacity < soul_to_capture {
            continue;
        }
        match best {
            None => best = Some((idx, gem.capacity, gem.is_reusable)),
            Some((_, best_cap, best_reusable)) => {
                if gem.capacity < best_cap
                    || (gem.capacity == best_cap && !gem.is_reusable && best_reusable)
                {
                    best = Some((idx, gem.capacity, gem.is_reusable));
                }
            }
        }
    }

    let Some((gem_index, _, _)) = best else {
        return if is_npc {
            SoulTrapResult::NpcRequiresBlackSoulGem
        } else {
            SoulTrapResult::NoSuitableGem
        };
    };

    gems[gem_index].soul = soul_to_capture;
    SoulTrapResult::Captured {
        gem_index,
        soul: soul_to_capture,
        gem_form_id: gems[gem_index].form_id,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RechargeOutcome {
    pub charge_restored: f32,
    pub new_charge: f32,
    /// `false` for Azura's Star (emptied in-place instead of consumed).
    pub gem_consumed: bool,
}

/// Recharges an enchanted weapon using a filled soul gem.
pub fn recharge_weapon_with_gem(
    current_charge: f32,
    max_charge: f32,
    gem: &mut InventorySoulGem,
) -> Option<RechargeOutcome> {
    if gem.is_empty() || max_charge <= 0.0 || current_charge >= max_charge {
        return None;
    }
    let restore = gem.soul.charge_value() as f32;
    let new_charge = (current_charge + restore).min(max_charge);
    let charge_restored = (new_charge - current_charge).max(0.0);
    gem.soul = SoulLevel::None;
    Some(RechargeOutcome {
        charge_restored,
        new_charge,
        gem_consumed: !gem.is_reusable,
    })
}

/// Varla Stone: fully recharges every carried enchanted item `(current, max)`.
/// Returns the number of items that gained charge.
pub fn use_varla_stone(items: &mut [(f32, f32)]) -> usize {
    let mut recharged = 0usize;
    for (current, max) in items.iter_mut() {
        if *max > 0.0 && *current < *max {
            *current = *max;
            recharged += 1;
        }
    }
    recharged
}

/// Welkynd Stone: restores the character's Magicka to full maximum.
/// Returns the amount of Magicka restored.
pub fn use_welkynd_stone(state: &mut OblivionCharacterState) -> f32 {
    let max_m = state.max_magicka();
    let before = state.magicka.clamp(0.0, max_m);
    state.magicka = max_m;
    (max_m - before).max(0.0)
}

// ---- 7. Spellmaking & Enchanting Altars + Staves & Scrolls -------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SpellmakingError {
    #[error("a Spellmaking Altar is required")]
    AltarRequired,
    #[error("custom spell must have at least one effect")]
    NoEffects,
    #[error("effect is not known by the caster")]
    UnknownEffect,
    #[error("effect is disallowed for spellmaking")]
    DisallowedEffect,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreatedSpell {
    pub name: String,
    pub effects: Vec<EffectItemDef>,
    pub base_cost: f32,
    /// Caster skill-adjusted Magicka cost at creation time (`[hypothesis: floor(base * (1.4 - 0.012 * mod_skill))]`).
    #[serde(default)]
    pub casting_cost: u32,
    pub gold_cost: u32,
    pub dominant_school: MagicSchool,
    pub required_mastery: MasteryTier,
}

/// [design] Keep the original spellmaking wrapper price using the
/// crate's configured `SPELLMAKING_GOLD_MULT`. Prefer
/// [`create_custom_spell_for_caster_with_gmst`] when loaded `GMST` values are available.
pub fn create_custom_spell(
    at_altar: bool,
    known_effect_sigs: &BTreeSet<[u8; 4]>,
    name: String,
    effects: Vec<EffectItemDef>,
    magic_data: &OblivionMagicData,
) -> Result<CreatedSpell, SpellmakingError> {
    create_custom_spell_for_caster_with_gmst(
        at_altar,
        known_effect_sigs,
        name,
        effects,
        magic_data,
        None,
        SPELLMAKING_GOLD_MULT,
    )
}

/// Builds a custom spell at a Spellmaking Altar with optional caster skill/Luck and an
/// explicit caller-supplied `spellmaking_gold_mult` (read from winning `fSpellmakingGoldMult`).
pub fn create_custom_spell_for_caster_with_gmst(
    at_altar: bool,
    known_effect_sigs: &BTreeSet<[u8; 4]>,
    name: String,
    effects: Vec<EffectItemDef>,
    magic_data: &OblivionMagicData,
    caster: Option<&OblivionCharacterState>,
    spellmaking_gold_mult: f32,
) -> Result<CreatedSpell, SpellmakingError> {
    if !at_altar {
        return Err(SpellmakingError::AltarRequired);
    }
    if effects.is_empty() {
        return Err(SpellmakingError::NoEffects);
    }
    let mut total_base_cost = 0.0f32;
    let mut best_school = MagicSchool::Alteration;
    let mut best_cost = -1.0f32;

    for eff in &effects {
        if !known_effect_sigs.contains(&eff.effect_sig) {
            return Err(SpellmakingError::UnknownEffect);
        }
        let mgef = magic_data.effect_by_sig(eff.effect_sig).ok_or(SpellmakingError::UnknownEffect)?;
        if !mgef.has_flag(MGEF_FLAG_SPELLMAKING) {
            return Err(SpellmakingError::DisallowedEffect);
        }
        let cost = effect_base_magicka_cost(eff, Some(mgef));
        total_base_cost += cost;
        if cost > best_cost {
            best_cost = cost;
            best_school = mgef.school;
        }
    }

    // [hypothesis] Preserve the existing base-cost thresholds for mastery.
    let required_mastery = match total_base_cost {
        c if c < 26.0 => MasteryTier::Novice,
        c if c < 63.0 => MasteryTier::Apprentice,
        c if c < 150.0 => MasteryTier::Journeyman,
        c if c < 400.0 => MasteryTier::Expert,
        _ => MasteryTier::Master,
    };
    // [design] Without a caster retain the original unscaled base-price
    // calculation. Never fabricate skill or Luck for a live menu preview.
    // [design] Invalid multipliers use the minimum transaction price.
    let mult = if spellmaking_gold_mult.is_finite() { spellmaking_gold_mult.max(0.0) } else { 0.0 };
    let (casting_cost, price) = if let Some(caster) = caster {
        let raw = super::scaled_spell_cost_with_luck(
            total_base_cost, caster.skill(best_school.as_skill()),
            caster.attribute(crate::rpg::OblivionAttribute::Luck),
        );
        // [hypothesis] Truncate positive costs, allowing for floating-point noise.
        let cost = if raw > 0.0 { (raw + 1e-4).floor().max(1.0) as u32 } else { 0 };
        (cost, (cost as f32 * mult).round())
    } else {
        (total_base_cost.ceil() as u32, (total_base_cost * mult).ceil())
    };
    let gold_cost = price.max(1.0) as u32;

    Ok(CreatedSpell {
        name,
        effects,
        base_cost: total_base_cost,
        casting_cost,
        gold_cost,
        dominant_school: best_school,
        required_mastery,
    })
}

/// Source power for item enchanting: a filled Soul Gem or a Sigil Stone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnchantSource {
    SoulGem(SoulLevel),
    SigilStone { uses: u8, effect: EffectItemDef },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnchantTarget {
    Weapon,
    Apparel,
}

/// Returns `true` when `game_day` (1-indexed) falls on the **Shade of the Revenant**
/// (every 8 days starting Day 1: Days 1, 9, 17, 25, ...) for Black Soul Gem creation
/// at the 4 Necromancer Altars.
/// `[documented: UESP Oblivion:Black Soul Gem]`
pub const fn is_shade_of_the_revenant_day(game_day: u32) -> bool {
    game_day >= 1 && (game_day - 1).is_multiple_of(8)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EnchantingError {
    #[error("an Enchanting Altar is required when enchanting with a Soul Gem")]
    AltarRequired,
    #[error("enchantment must have at least one effect")]
    NoEffects,
    #[error("soul gem is empty")]
    EmptySoulGem,
    #[error("sigil stone has no uses left")]
    ExhaustedSigilStone,
    #[error("effect is disallowed for enchanting")]
    DisallowedEffect,
    #[error("enchantment cost exceeds soul gem capacity")]
    ExceedsCapacity,
    #[error("custom weapon strike cost exceeds 85 Magicka altar limit")]
    ExceedsMaxStrikeCost,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreatedEnchantment {
    pub name: String,
    pub enchantment_type: EnchantmentType,
    pub effects: Vec<EffectItemDef>,
    pub max_charge: f32,
    pub cost_per_use: f32,
    pub uses: u32,
    pub gold_cost: u32,
    pub constant_effect: bool,
    /// Enchanting launders stolen items.
    #[serde(default)]
    pub clears_stolen_flag: bool,
    /// Enchanting resets item condition to `100%` (even from `125%` Expert over-repair).
    #[serde(default)]
    pub resets_condition_to_full: bool,
}

/// Enchants a Weapon or Apparel item using a filled Soul Gem (requires altar)
/// or a Sigil Stone (usable anywhere). [design] Uses the crate's configured `ENCHANTING_GOLD_MULT`;
/// prefer [`enchant_item_with_gmst`] when loaded `GMST` values are available.
pub fn enchant_item(
    at_altar: bool,
    target: EnchantTarget,
    source: &EnchantSource,
    name: String,
    effects: Vec<EffectItemDef>,
    magic_data: &OblivionMagicData,
) -> Result<CreatedEnchantment, EnchantingError> {
    enchant_recipe(at_altar, target, source, name, effects, magic_data, None)
}

/// Enchants a Weapon or Apparel item with an explicit caller-supplied
/// `enchanting_gold_mult` (read from winning `fEnchantingGoldMult`).
pub fn enchant_item_with_gmst(
    at_altar: bool,
    target: EnchantTarget,
    source: &EnchantSource,
    name: String,
    effects: Vec<EffectItemDef>,
    magic_data: &OblivionMagicData,
    enchanting_gold_mult: f32,
) -> Result<CreatedEnchantment, EnchantingError> {
    enchant_recipe(at_altar, target, source, name, effects, magic_data, Some(enchanting_gold_mult))
}

fn enchant_recipe(
    at_altar: bool,
    target: EnchantTarget,
    source: &EnchantSource,
    name: String,
    mut effects: Vec<EffectItemDef>,
    magic_data: &OblivionMagicData,
    enchanting_gold_mult: Option<f32>,
) -> Result<CreatedEnchantment, EnchantingError> {
    let enchantment_type = match target {
        EnchantTarget::Weapon => EnchantmentType::Weapon,
        EnchantTarget::Apparel => EnchantmentType::Apparel,
    };
    let constant_effect = matches!(target, EnchantTarget::Apparel);

    match source {
        EnchantSource::SigilStone { uses, effect } => {
            if *uses == 0 {
                return Err(EnchantingError::ExhaustedSigilStone);
            }
            let max_charge = if constant_effect { 0.0 } else { SOUL_CAPACITY_GRAND as f32 };
            let cost_per_use = if constant_effect {
                0.0
            } else {
                effect_base_magicka_cost(effect, magic_data.effect_by_sig(effect.effect_sig))
                    .max(1.0)
            };
            let uses_count = if constant_effect {
                0
            } else {
                (max_charge / cost_per_use).floor().max(1.0) as u32
            };
            Ok(CreatedEnchantment {
                name,
                enchantment_type,
                effects: vec![*effect],
                max_charge,
                cost_per_use,
                uses: uses_count,
                gold_cost: 0,
                constant_effect,
                clears_stolen_flag: true,
                resets_condition_to_full: true,
            })
        }
        EnchantSource::SoulGem(soul) => {
            if !at_altar {
                return Err(EnchantingError::AltarRequired);
            }
            if *soul == SoulLevel::None {
                return Err(EnchantingError::EmptySoulGem);
            }
            if effects.is_empty() {
                return Err(EnchantingError::NoEffects);
            }
            // [hypothesis] Weapon altar enchantments normalize to Cast-on-Strike (`OnTouch`)
            // and apparel enchantments normalize to Constant Effect (`OnSelf`).
            // [design] Keep the existing menu's delivery and fractional charge
            // calculation until it opts into the parameterized recipe.
            if enchanting_gold_mult.is_some() {
                for effect in &mut effects {
                    effect.delivery = if constant_effect {
                        super::CastDelivery::OnSelf
                    } else {
                        super::CastDelivery::OnTouch
                    };
                }
            }
            let mut total_cost = 0.0f32;
            for eff in &effects {
                let mgef = magic_data.effect_by_sig(eff.effect_sig).ok_or(EnchantingError::DisallowedEffect)?;
                if !mgef.has_flag(MGEF_FLAG_ENCHANTING) {
                    return Err(EnchantingError::DisallowedEffect);
                }
                total_cost += effect_base_magicka_cost(eff, Some(mgef));
            }
            let max_charge = soul.charge_value() as f32;
            // [hypothesis] Loaded pricing uses whole charge units. [design]
            // A nonconstant effect consumes at least one unit.
            let charge = if enchanting_gold_mult.is_some() { total_cost.floor() } else { total_cost };
            let cost_per_use = if constant_effect { 0.0 } else { charge.max(1.0) };
            // [documented: UESP Oblivion:Enchanting] Altar weapons cap at 85 Magicka per strike.
            if !constant_effect && cost_per_use > MAX_WEAPON_ENCHANT_STRIKE_COST + 1e-4 {
                return Err(EnchantingError::ExceedsMaxStrikeCost);
            }
            if !constant_effect && cost_per_use > max_charge {
                return Err(EnchantingError::ExceedsCapacity);
            }
            let uses_count = if constant_effect {
                0
            } else {
                (max_charge / cost_per_use).floor().max(1.0) as u32
            };
            // [design] Retain legacy ceiling and configured multiplier for the
            // existing menu. Explicit prices round to the nearest positive coin.
            let gold_cost = match enchanting_gold_mult {
                None => (total_cost * ENCHANTING_GOLD_MULT).ceil(),
                Some(mult) if mult.is_finite() => (charge.max(1.0) * mult.max(0.0)).round(),
                Some(_) => 0.0,
            }.max(1.0) as u32;
            Ok(CreatedEnchantment {
                name,
                enchantment_type,
                effects,
                max_charge: if constant_effect { 0.0 } else { max_charge },
                cost_per_use,
                uses: uses_count,
                gold_cost,
                constant_effect,
                clears_stolen_flag: true,
                resets_condition_to_full: true,
            })
        }
    }
}

/// Casts a single-use Scroll (zero Magicka cost, ignores skill mastery).
pub fn cast_scroll(
    scroll: &EnchantmentDef,
    magic_data: &OblivionMagicData,
    ignores_los: bool,
) -> Result<Vec<DeliverySpec>, CastError> {
    if scroll.effects.is_empty() {
        return Err(CastError::EmptySpell);
    }
    Ok(scroll
        .effects
        .iter()
        .map(|eff| resolve_delivery(eff, magic_data.effect_by_sig(eff.effect_sig), ignores_los))
        .collect())
}

/// Casts an enchanted Staff (zero Magicka cost, consumes `staff.enchant_cost` charge).
pub fn cast_staff(
    staff: &EnchantmentDef,
    current_charge: &mut f32,
    magic_data: &OblivionMagicData,
    ignores_los: bool,
) -> Result<Vec<DeliverySpec>, CastError> {
    if staff.effects.is_empty() {
        return Err(CastError::EmptySpell);
    }
    let cost = staff.enchant_cost as f32;
    if *current_charge + 1e-4 < cost {
        return Err(CastError::InsufficientCharge {
            needed: staff.enchant_cost,
            have: current_charge.floor().max(0.0) as u32,
        });
    }
    *current_charge = (*current_charge - cost).max(0.0);
    Ok(staff
        .effects
        .iter()
        .map(|eff| resolve_delivery(eff, magic_data.effect_by_sig(eff.effect_sig), ignores_los))
        .collect())
}
