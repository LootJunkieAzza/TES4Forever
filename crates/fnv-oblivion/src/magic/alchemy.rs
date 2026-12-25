//! Oblivion 4-apparatus alchemy potion and poison crafting rules.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{
    IngredientDef, OblivionMagicData, OblivionMagicEffectDef, MGEF_FLAG_NO_DURATION,
    MGEF_FLAG_NO_MAGNITUDE, XP_ALCHEMY_BREW,
};
use crate::rpg::{MasteryTier, OblivionAttribute, OblivionCharacterState, OblivionSkill};

// ---- 5. Alchemy Potion & Poison Crafting (4-Apparatus System) ----------------

/// Normalizes `APPA.DATA.quality` (`10.0..=100.0` in `Oblivion.esm` or `0.1..=1.0`).
pub fn normalize_apparatus_quality(raw: f32) -> f32 {
    if !raw.is_finite() || raw <= 0.0 {
        return 0.0;
    }
    let q = if raw > 2.0 { raw / 100.0 } else { raw };
    q.clamp(0.0, 2.0)
}

/// Carried Oblivion alchemy apparatus qualities (raw or normalized).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ApparatusLoadout {
    pub mortar_and_pestle: Option<f32>,
    pub calcinator: Option<f32>,
    pub retort: Option<f32>,
    pub alembic: Option<f32>,
}

/// Number of ingredient effects visible (and brewable) at `alchemy_skill`.
pub const fn visible_ingredient_effects(alchemy_skill: u8) -> usize {
    match MasteryTier::from_skill_level(alchemy_skill) {
        MasteryTier::Novice => 1,
        MasteryTier::Apprentice => 2,
        MasteryTier::Journeyman => 3,
        MasteryTier::Expert | MasteryTier::Master => 4,
    }
}

/// Classification of a crafted alchemy item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CraftedKind {
    /// Contains at least one beneficial effect (drunk by the player).
    Potion,
    /// All effects are hostile/detrimental (applied to Blade/Blunt/Bow via `weapon_poison`).
    Poison,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CraftedAlchemyEffect {
    pub effect_sig: [u8; 4],
    pub magnitude: f32,
    pub duration: f32,
    pub is_harmful: bool,
}

/// Legacy serde fallback weight for crafted items saved without a `weight` field `[design]`.
fn default_crafted_weight() -> f32 {
    0.5
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CraftedAlchemyItem {
    pub kind: CraftedKind,
    pub effects: Vec<CraftedAlchemyEffect>,
    /// Mean weight of the brewed ingredients (`[design]` fallback when missing in legacy saves).
    #[serde(default = "default_crafted_weight")]
    pub weight: f32,
    pub value: i32,
    /// Brewing with stolen ingredients produces a non-stolen potion or poison.
    #[serde(default)]
    pub stolen: bool,
    pub xp_awarded: f32,
    pub skill_levels_gained: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AlchemyError {
    #[error("Mortar & Pestle is required for alchemy")]
    MissingMortarAndPestle,
    #[error("expected 2..=4 ingredients (or 1 at Master Alchemy 100), got {0}")]
    InvalidIngredientCount(usize),
    #[error("ingredients share no visible alchemy effects")]
    NoSharedEffects,
    #[error("missing ingredient effect definition")]
    MissingEffect,
}

/// Validates and computes a Potion or Poison without mutating character state or
/// awarding Alchemy XP. [design] Retain the original preview and inventory
/// calculation for callers that do not supply a loaded multiplier.
pub fn preview_craft_alchemy(
    state: &OblivionCharacterState,
    ingredients: &[&IngredientDef],
    loadout: &ApparatusLoadout,
    magic_data: &OblivionMagicData,
) -> Result<CraftedAlchemyItem, AlchemyError> {
    preview_recipe(state, ingredients, loadout, magic_data, None)
}

/// Validates and computes a Potion or Poison using an explicit caller-supplied
/// `potion_gold_value_mult` (read from winning `fPotionGoldValueMult` `GMST`)
/// and a neutral `0.0` mortar multiplier `[design]` (use
/// [`preview_craft_alchemy_with_settings`] to pass loaded `fPotionMortPestleMult`
/// and luck settings matching `economy_social::brew_oblivion_mixture`).
pub fn preview_craft_alchemy_with_gmst(
    state: &OblivionCharacterState,
    ingredients: &[&IngredientDef],
    loadout: &ApparatusLoadout,
    magic_data: &OblivionMagicData,
    potion_gold_value_mult: f32,
) -> Result<CraftedAlchemyItem, AlchemyError> {
    preview_recipe(
        state,
        ingredients,
        loadout,
        magic_data,
        Some(AlchemyPricing::Simple(potion_gold_value_mult)),
    )
}

/// As [`preview_craft_alchemy_with_gmst`], using the loaded
/// [`crate::gmst::OblivionGmstTable`] and `skill_bonus` so both effective skill
/// (loaded `iActorLuckSkillBase` / `fActorLuckSkillMult`) and potion gold value
/// (loaded `fPotionMortPestleMult` / `fPotionGoldValueMult`) match
/// `economy_social::brew_oblivion_mixture` exactly.
pub fn preview_craft_alchemy_with_settings(
    state: &OblivionCharacterState,
    ingredients: &[&IngredientDef],
    loadout: &ApparatusLoadout,
    magic_data: &OblivionMagicData,
    skill_bonus: f32,
    gmst: &crate::gmst::OblivionGmstTable,
) -> Result<CraftedAlchemyItem, AlchemyError> {
    preview_recipe(
        state,
        ingredients,
        loadout,
        magic_data,
        Some(AlchemyPricing::Loaded { skill_bonus, gmst }),
    )
}

enum AlchemyPricing<'a> {
    Simple(f32),
    Loaded {
        skill_bonus: f32,
        gmst: &'a crate::gmst::OblivionGmstTable,
    },
}

fn preview_recipe(
    state: &OblivionCharacterState,
    ingredients: &[&IngredientDef],
    loadout: &ApparatusLoadout,
    magic_data: &OblivionMagicData,
    pricing_settings: Option<AlchemyPricing<'_>>,
) -> Result<CraftedAlchemyItem, AlchemyError> {
    let Some(mortar_raw) = loadout.mortar_and_pestle else {
        return Err(AlchemyError::MissingMortarAndPestle);
    };
    let skill = state.skill(OblivionSkill::Alchemy);
    let tier = MasteryTier::from_skill_level(skill);
    let min_ingr = if tier == MasteryTier::Master { 1 } else { 2 };
    if ingredients.len() < min_ingr || ingredients.len() > 4 {
        return Err(AlchemyError::InvalidIngredientCount(ingredients.len()));
    }

    let visible = visible_ingredient_effects(skill);
    let mut counts: BTreeMap<[u8; 4], usize> = BTreeMap::new();
    for ingr in ingredients {
        let mut seen_this = BTreeSet::new();
        for eff in ingr.effects.iter().take(visible) {
            if seen_this.insert(eff.effect_sig) {
                *counts.entry(eff.effect_sig).or_insert(0) += 1;
            }
        }
    }

    let matched_sigs: Vec<[u8; 4]> = if ingredients.len() == 1 && tier == MasteryTier::Master {
        counts.keys().copied().take(1).collect()
    } else {
        counts.into_iter().filter_map(|(sig, n)| (n >= 2).then_some(sig)).collect()
    };

    if matched_sigs.is_empty() {
        return Err(AlchemyError::NoSharedEffects);
    }

    let mortar_q = normalize_apparatus_quality(mortar_raw);
    let calc_q = loadout.calcinator.map(normalize_apparatus_quality).unwrap_or(0.0);
    let retort_q = loadout.retort.map(normalize_apparatus_quality).unwrap_or(0.0);
    let alembic_q = loadout.alembic.map(normalize_apparatus_quality).unwrap_or(0.0);

    let all_harmful = matched_sigs
        .iter()
        .all(|&sig| magic_data.effect_by_sig(sig).is_some_and(OblivionMagicEffectDef::is_harmful));
    let kind = if all_harmful { CraftedKind::Poison } else { CraftedKind::Potion };

    let luck = state.attribute(OblivionAttribute::Luck);
    let (eff_alchemy, m_eff, cost_scale, loaded_mortar_mult) = match pricing_settings {
        Some(AlchemyPricing::Loaded { skill_bonus, gmst }) => {
            let shared_eff =
                crate::economy_social::effective_alchemy_skill(skill, luck, skill_bonus, gmst);
            let mortar_mult = gmst.float_or("fPotionMortPestleMult", 1.0);
            let loaded_m_eff = (shared_eff + mortar_q * (mortar_mult * 100.0)).max(1.0);
            let raw_cost_scale = gmst.float_or("fMagicCostScale", 1.0);
            let loaded_cost_scale = if raw_cost_scale.is_finite() && raw_cost_scale > 0.0 {
                raw_cost_scale
            } else {
                1.0
            };
            (shared_eff, loaded_m_eff, loaded_cost_scale, Some(mortar_mult))
        }
        _ => {
            // [hypothesis] Fallback when no loaded settings table is supplied: luck
            // contributes 0.4 per point above or below 50, normalized mortar quality
            // contributes up to 25 per unit, and exponents assume fMagicCostScale = 1.28.
            // [design] Keep power positive even at zero skill and quality.
            let eff = (f32::from(skill) + 0.4 * (f32::from(luck) - 50.0)).clamp(0.0, 100.0);
            (eff, (eff + 25.0 * mortar_q).max(1.0), 1.28, None)
        }
    };
    let mut crafted_effects = Vec::with_capacity(matched_sigs.len());

    let mut legacy_value = 0.0;
    for sig in matched_sigs {
        let mgef = magic_data.effect_by_sig(sig).ok_or(AlchemyError::MissingEffect)?;
        let is_harmful = mgef.is_harmful();
        // [design] Bound the denominator for authored zero-cost effects.
        let base_cost = mgef.base_cost.max(0.1);
        let b = base_cost / 10.0;
        let no_mag = mgef.has_flag(MGEF_FLAG_NO_MAGNITUDE);
        let no_dur = mgef.has_flag(MGEF_FLAG_NO_DURATION);

        // [hypothesis] Apparatus quality modifies beneficial and harmful
        // entries separately, including the combined calcinator and retort.
        let (mag_mult, dur_mult) = if !is_harmful {
            if calc_q > 0.0 && retort_q > 0.0 {
                (1.0 + 1.40 * calc_q + 0.50 * retort_q, 1.0 + 1.40 * calc_q + 1.0 * retort_q)
            } else {
                (1.0 + 0.35 * calc_q + 0.50 * retort_q, 1.0 + 0.35 * calc_q + 1.0 * retort_q)
            }
        } else if kind == CraftedKind::Potion && alembic_q > 0.0 {
            let m = ((1.0 + 0.35 * calc_q) * (1.0 + 0.35 * calc_q - 2.0 * alembic_q)).max(0.1);
            (m, m)
        } else {
            let m = 1.0 + 0.35 * calc_q;
            (m, m)
        };

        if pricing_settings.is_none() {
            // [design] Preserve the existing linear recipe and effect-weighted
            // valuation until the host supplies its winning economic settings.
            let magnitude = if no_mag { 0.0 } else { (m_eff * mag_mult / 10.0).max(1.0) };
            let duration = if no_dur { 0.0 } else { (m_eff * dur_mult / 3.0).max(1.0) };
            legacy_value += base_cost * magnitude.max(1.0) * duration.max(1.0) * 0.05;
            crafted_effects.push(CraftedAlchemyEffect { effect_sig: sig, magnitude, duration, is_harmful });
            continue;
        }

        // [design] Round positive outputs half up, with a one-unit minimum
        // and a ten-minute safety cap on duration-only effects.
        let round_half_up_min_1 = |v: f32| -> f32 {
            if !v.is_finite() || v <= 0.5 {
                1.0
            } else {
                (v + 0.5).floor().max(1.0)
            }
        };
        let (magnitude, duration) = match (no_mag, no_dur) {
            (true, true) => (0.0, 0.0),
            (true, false) => (0.0, round_half_up_min_1((m_eff / b) * dur_mult).min(600.0)),
            (false, true) => (
                round_half_up_min_1((m_eff / b).powf(1.0 / cost_scale) * mag_mult),
                0.0,
            ),
            (false, false) => {
                let base_mag = (m_eff / (b * 4.0)).powf(1.0 / (cost_scale + 1.0));
                let base_dur = 4.0 * base_mag;
                (
                    round_half_up_min_1(base_mag * mag_mult),
                    round_half_up_min_1(base_dur * dur_mult),
                )
            }
        };
        crafted_effects.push(CraftedAlchemyEffect { effect_sig: sig, magnitude, duration, is_harmful });
    }

    let raw_avg_weight = ingredients
        .iter()
        .map(|i| if i.weight.is_finite() && i.weight >= 0.0 { i.weight } else { 0.0 })
        .sum::<f32>()
        / (ingredients.len().max(1) as f32);
    let weight = raw_avg_weight;
    // Delegate explicit-multiplier potion pricing and loaded-GMST effective skill
    // directly to the shared helpers used by `crate::economy_social::brew_oblivion_mixture`
    // (same loaded luck base/mult, skill bonus, mortar scaling, floor rounding, and 0 minimum).
    // Legacy preview keeps its separate linear path.
    let value = match pricing_settings {
        None => legacy_value.round().max(1.0) as i32,
        Some(AlchemyPricing::Simple(gold_mult)) => {
            crate::economy_social::shared_potion_gold_value(eff_alchemy, mortar_q, 0.0, gold_mult)
        }
        Some(AlchemyPricing::Loaded { gmst, .. }) => {
            let mortar_mult = loaded_mortar_mult.unwrap_or_else(|| gmst.float_or("fPotionMortPestleMult", 1.0));
            let gold_mult = gmst.float_or("fPotionGoldValueMult", 1.0);
            crate::economy_social::shared_potion_gold_value(eff_alchemy, mortar_q, mortar_mult, gold_mult)
        }
    };

    Ok(CraftedAlchemyItem {
        kind,
        effects: crafted_effects,
        weight,
        value,
        stolen: false,
        xp_awarded: XP_ALCHEMY_BREW,
        skill_levels_gained: 0,
    })
}

/// Crafts a Potion or Poison from carried ingredients using Oblivion's 4-apparatus rules:
/// - **Mortar & Pestle** (required): sets base potency with Alchemy skill.
/// - **Calcinator**: magnifies ALL effects (positive and negative).
/// - **Retort**: magnifies positive (beneficial) effects & duration.
/// - **Alembic**: reduces negative effects in Potions; leaves Poisons clean.
///
/// Awards zero Alchemy XP on any rejected brew.
pub fn craft_alchemy(
    state: &mut OblivionCharacterState,
    ingredients: &[&IngredientDef],
    loadout: &ApparatusLoadout,
    magic_data: &OblivionMagicData,
) -> Result<CraftedAlchemyItem, AlchemyError> {
    let mut item = preview_craft_alchemy(state, ingredients, loadout, magic_data)?;
    item.skill_levels_gained = state.add_skill_xp(OblivionSkill::Alchemy, item.xp_awarded);
    Ok(item)
}
