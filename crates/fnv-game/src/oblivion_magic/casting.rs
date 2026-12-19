//! School mastery, spell cost scaling, armor spell effectiveness,
//! delivery specs, active magic effects, resistances, summons, and bound gear.

use std::collections::{BTreeMap, BTreeSet};

use fnv_sim::FormId;
use serde::{Deserialize, Serialize};

use super::{
    BoundSlot, CastDelivery, EffectItemDef, MagicSchool, OblivionMagicData,
    OblivionMagicEffectDef, ResistKind, SpellDef, ARMOR_SPELL_EFFECTIVENESS_MAX,
    ARMOR_SPELL_EFFECTIVENESS_MIN, DEFAULT_PROJECTILE_SPEED, DEFAULT_TOUCH_REACH,
    MGEF_FLAG_NO_AREA, MGEF_FLAG_NO_DURATION, MGEF_FLAG_NO_MAGNITUDE, MIN_SPELL_COST_MULT,
    SPELL_COST_MULT_BASE, SPELL_COST_MULT_PER_SKILL, UNITS_PER_FOOT,
};
use crate::oblivion_rpg::{MasteryTier, OblivionCharacterState};

// ---- 1. School Mastery, Cost Scaling & Armor Spell Effectiveness -------------

/// Canonical UESP Oblivion spell cost multiplier:
/// `(1.4 - 0.012 * skill).max(0.2)` (`1.4×` at 0, `0.8×` at 50, `0.2×` at 100).
pub fn spell_cost_multiplier(skill: u8) -> f32 {
    (SPELL_COST_MULT_BASE - SPELL_COST_MULT_PER_SKILL * f32::from(skill.min(100)))
        .max(MIN_SPELL_COST_MULT)
}

/// Computes effective Magicka cost for a spell with `base_cost` cast at `skill`.
pub fn scaled_spell_cost(base_cost: f32, skill: u8) -> f32 {
    if !base_cost.is_finite() || base_cost <= 0.0 {
        return 0.0;
    }
    base_cost * spell_cost_multiplier(skill)
}

/// Computes canonical base Magicka cost for one `EFIT` effect entry.
pub fn effect_base_magicka_cost(effect: &EffectItemDef, mgef: Option<&OblivionMagicEffectDef>) -> f32 {
    let base = mgef.map_or(1.0, |m| m.base_cost).max(0.0);
    if base == 0.0 {
        return 0.0;
    }
    let no_mag = mgef.is_some_and(|m| m.has_flag(MGEF_FLAG_NO_MAGNITUDE));
    let no_dur = mgef.is_some_and(|m| m.has_flag(MGEF_FLAG_NO_DURATION));
    let no_area = mgef.is_some_and(|m| m.has_flag(MGEF_FLAG_NO_AREA));

    let mag_factor = if no_mag || effect.magnitude == 0 {
        1.0
    } else {
        (effect.magnitude as f32).powf(1.28)
    };
    let dur_factor = if no_dur || effect.duration <= 1 {
        1.0
    } else {
        effect.duration as f32
    };
    let area_factor = if no_area || effect.area == 0 {
        1.0
    } else {
        ((effect.area as f32) * 0.15).max(1.0)
    };
    (base * mag_factor * dur_factor * area_factor * 0.1 * effect.delivery.range_cost_mult()).max(0.0)
}

/// Computes the dominant magic school and base Magicka cost for a spell.
pub fn spell_dominant_school_and_base_cost(
    spell: &SpellDef,
    magic_data: &OblivionMagicData,
) -> (MagicSchool, f32) {
    if spell.effects.is_empty() {
        return (MagicSchool::Alteration, spell.cost as f32);
    }
    let mut best_school = MagicSchool::Alteration;
    let mut best_effect_cost = -1.0f32;
    let mut total_base_cost = 0.0f32;
    for eff in &spell.effects {
        let mgef = magic_data.effect_by_sig(eff.effect_sig);
        let cost = effect_base_magicka_cost(eff, mgef);
        total_base_cost += cost;
        if cost > best_effect_cost {
            best_effect_cost = cost;
            if let Some(m) = mgef {
                best_school = m.school;
            }
        }
    }
    let base_cost = if spell.cost > 0 { spell.cost as f32 } else { total_base_cost };
    (best_school, base_cost)
}

/// Returns `true` when `skill_level` meets or exceeds `spell_mastery`.
pub const fn can_cast_mastery(spell_mastery: MasteryTier, skill_level: u8) -> bool {
    let tier = MasteryTier::from_skill_level(skill_level);
    (tier as u8) >= (spell_mastery as u8)
}

/// Oblivion armor spell-effectiveness fraction:
/// - `1.0` (100%) when wearing no armor.
/// - `0.85..=0.95` (85%–95%) when wearing Heavy/Light armor, scaling linearly
///   with the relevant armor skill (or average when wearing both).
pub fn armor_spell_effectiveness(
    wears_heavy: bool,
    wears_light: bool,
    heavy_armor_skill: u8,
    light_armor_skill: u8,
) -> f32 {
    if !wears_heavy && !wears_light {
        return 1.0;
    }
    let effective_skill = match (wears_heavy, wears_light) {
        (true, false) => f32::from(heavy_armor_skill.min(100)),
        (false, true) => f32::from(light_armor_skill.min(100)),
        (true, true) => {
            0.5 * (f32::from(heavy_armor_skill.min(100)) + f32::from(light_armor_skill.min(100)))
        }
        (false, false) => 100.0,
    };
    let frac = (effective_skill / 100.0).clamp(0.0, 1.0);
    ARMOR_SPELL_EFFECTIVENESS_MIN
        + frac * (ARMOR_SPELL_EFFECTIVENESS_MAX - ARMOR_SPELL_EFFECTIVENESS_MIN)
}

/// Scales an effect's magnitude by armor spell-effectiveness (clamped `0.85..=1.0`).
pub fn apply_spell_effectiveness(magnitude: f32, effectiveness: f32) -> f32 {
    if !magnitude.is_finite() {
        return 0.0;
    }
    magnitude * effectiveness.clamp(ARMOR_SPELL_EFFECTIVENESS_MIN, 1.0)
}

/// Errors returned when attempting to cast a spell, scroll, or staff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CastError {
    #[error("spell has no effects")]
    EmptySpell,
    #[error("skill mastery {have:?} is below required {required:?}")]
    MasteryTooLow { required: MasteryTier, have: MasteryTier },
    #[error("insufficient Magicka (need {needed}, have {have})")]
    InsufficientMagicka { needed: u32, have: u32 },
    #[error("insufficient staff charge (need {needed}, have {have})")]
    InsufficientCharge { needed: u32, have: u32 },
}

/// Result of a successful Oblivion spell cast.
#[derive(Debug, Clone, PartialEq)]
pub struct CastOutcome {
    pub school: MagicSchool,
    pub magicka_cost: f32,
    pub effectiveness: f32,
    pub skill_levels_gained: u8,
    pub xp_awarded: f32,
    pub delivery_specs: Vec<DeliverySpec>,
}

/// Casts a spell on `OblivionCharacterState`: checks mastery tier, deducts
/// skill-scaled Magicka, resolves delivery specs, and awards school XP when
/// the cast hits a valid target (or is `OnSelf`).
pub fn cast_spell(
    state: &mut OblivionCharacterState,
    spell: &SpellDef,
    magic_data: &OblivionMagicData,
    effectiveness: f32,
    hit_valid_target: bool,
) -> Result<CastOutcome, CastError> {
    if spell.effects.is_empty() {
        return Err(CastError::EmptySpell);
    }
    let (school, base_cost) = spell_dominant_school_and_base_cost(spell, magic_data);
    let skill_level = state.skill(school.as_skill());
    if !can_cast_mastery(spell.mastery, skill_level) {
        return Err(CastError::MasteryTooLow {
            required: spell.mastery,
            have: MasteryTier::from_skill_level(skill_level),
        });
    }
    let cost = scaled_spell_cost(base_cost, skill_level);
    if state.magicka + 1e-4 < cost {
        return Err(CastError::InsufficientMagicka {
            needed: cost.ceil() as u32,
            have: state.magicka.floor().max(0.0) as u32,
        });
    }
    state.magicka = (state.magicka - cost).max(0.0);

    let delivery_specs: Vec<DeliverySpec> = spell
        .effects
        .iter()
        .map(|eff| resolve_delivery(eff, magic_data.effect_by_sig(eff.effect_sig), spell.ignores_los()))
        .collect();

    let has_self = delivery_specs.iter().any(|d| d.delivery == CastDelivery::OnSelf);
    let xp_awarded = if hit_valid_target || has_self { school.cast_xp() } else { 0.0 };
    let skill_levels_gained = if xp_awarded > 0.0 {
        state.add_skill_xp(school.as_skill(), xp_awarded)
    } else {
        0
    };

    Ok(CastOutcome {
        school,
        magicka_cost: cost,
        effectiveness: effectiveness.clamp(ARMOR_SPELL_EFFECTIVENESS_MIN, 1.0),
        skill_levels_gained,
        xp_awarded,
        delivery_specs,
    })
}

// ---- 2. Delivery Modes & Projectile / AoE Specs ------------------------------

/// Resolved delivery geometry for W2.5 VFX & combat hit integration.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DeliverySpec {
    pub delivery: CastDelivery,
    pub projectile_speed: f32,
    pub touch_reach: f32,
    pub area_radius: f32,
    pub ignores_los: bool,
}

/// Resolves projectile speed, touch reach, and AoE radius for an `EFIT` effect.
pub fn resolve_delivery(
    effect: &EffectItemDef,
    mgef: Option<&OblivionMagicEffectDef>,
    ignores_los: bool,
) -> DeliverySpec {
    let raw_speed = mgef.map_or(0.0, |m| m.projectile_speed);
    let projectile_speed = match effect.delivery {
        CastDelivery::OnTarget => {
            if raw_speed > 0.0 {
                raw_speed
            } else {
                DEFAULT_PROJECTILE_SPEED
            }
        }
        CastDelivery::OnSelf | CastDelivery::OnTouch => 0.0,
    };
    let touch_reach = match effect.delivery {
        CastDelivery::OnTouch => DEFAULT_TOUCH_REACH,
        CastDelivery::OnSelf | CastDelivery::OnTarget => 0.0,
    };
    let no_area = mgef.is_some_and(|m| m.has_flag(MGEF_FLAG_NO_AREA));
    let area_radius = if no_area || effect.area == 0 {
        0.0
    } else {
        (effect.area as f32) * UNITS_PER_FOOT
    };
    DeliverySpec { delivery: effect.delivery, projectile_speed, touch_reach, area_radius, ignores_los }
}

// ---- 3. Active Effects, Timers, Dispel, Reflect / Absorb / Resist ------------

/// Per-actor percentage resistances and spell-deflection stats (clamped `0..=100`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ResistProfile {
    pub magic: f32,
    pub fire: f32,
    pub frost: f32,
    pub shock: f32,
    pub poison: f32,
    pub disease: f32,
    pub paralysis: f32,
    pub spell_reflect: f32,
    pub spell_absorb: f32,
}

impl ResistProfile {
    pub fn get(&self, kind: ResistKind) -> f32 {
        let v = match kind {
            ResistKind::Magic => self.magic,
            ResistKind::Fire => self.fire,
            ResistKind::Frost => self.frost,
            ResistKind::Shock => self.shock,
            ResistKind::Poison => self.poison,
            ResistKind::Disease => self.disease,
            ResistKind::Paralysis => self.paralysis,
        };
        if v.is_finite() { v.clamp(0.0, 100.0) } else { 0.0 }
    }

    /// Computes final resistance multiplier in `[0.0, 1.0]` combining
    /// `ResistMagic` and any specific elemental/poison/disease/paralysis resist.
    pub fn damage_multiplier(&self, resist_av: i32) -> f32 {
        let magic_mult = 1.0 - self.get(ResistKind::Magic) / 100.0;
        let specific_mult = match ResistKind::from_tes4_av(resist_av) {
            Some(ResistKind::Magic) | None => 1.0,
            Some(kind) => 1.0 - self.get(kind) / 100.0,
        };
        (magic_mult * specific_mult).clamp(0.0, 1.0)
    }

    pub fn reflect_pct(&self) -> f32 {
        if self.spell_reflect.is_finite() {
            self.spell_reflect.clamp(0.0, 100.0)
        } else {
            0.0
        }
    }

    pub fn absorb_pct(&self) -> f32 {
        if self.spell_absorb.is_finite() {
            self.spell_absorb.clamp(0.0, 100.0)
        } else {
            0.0
        }
    }
}

/// One active timed or permanent Oblivion magic effect on an actor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveMagicEffect {
    pub id: u64,
    pub source: FormId,
    pub effect_sig: [u8; 4],
    pub school: MagicSchool,
    pub magnitude: f32,
    pub remaining_secs: f32,
    pub permanent: bool,
    pub is_hostile: bool,
    pub resist_value: i32,
}

/// Outcome of resolving an incoming magic effect against Reflect, Absorb, and Resist.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IncomingEffectOutcome {
    Applied { id: u64, effective_magnitude: f32 },
    Reflected { reflected_magnitude: f32 },
    Absorbed { magicka_restored: f32 },
    Resisted,
}

// ---- 4. Conjuration Summons & Bound Gear -------------------------------------

/// Active Conjuration summon slot (Oblivion allows 1 active summon per caster).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ActiveSummon {
    pub creature_id: FormId,
    pub source_spell: FormId,
    pub remaining_secs: f32,
}

/// Active conjured bound weapon or armor piece (always unbreakable while active).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ActiveBoundItem {
    pub item_id: FormId,
    pub source_spell: FormId,
    pub slot: BoundSlot,
    pub remaining_secs: f32,
    pub unbreakable: bool,
}

/// Events emitted when advancing `OblivionMagicState` timers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MagicTickReport {
    pub expired_effects: Vec<ActiveMagicEffect>,
    pub expired_summon: Option<ActiveSummon>,
    pub expired_bound_items: Vec<ActiveBoundItem>,
}

/// Complete serializable Oblivion magic runtime state.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OblivionMagicState {
    pub next_effect_id: u64,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub active_effects: Vec<ActiveMagicEffect>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub active_summon: Option<ActiveSummon>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty", default)]
    pub bound_items: BTreeMap<BoundSlot, ActiveBoundItem>,
    pub resists: ResistProfile,
    #[serde(skip_serializing_if = "BTreeSet::is_empty", default)]
    pub known_effect_sigs: BTreeSet<[u8; 4]>,
    pub at_spellmaking_altar: bool,
    pub at_enchanting_altar: bool,
}

impl OblivionMagicState {
    fn alloc_id(&mut self) -> u64 {
        self.next_effect_id = self.next_effect_id.saturating_add(1);
        self.next_effect_id
    }

    /// Applies an incoming spell effect, checking `SpellReflect`, `SpellAbsorb`,
    /// and `ResistMagic`/elemental resistance (rolls are in `[0.0, 1.0)`).
    #[allow(clippy::too_many_arguments)]
    pub fn apply_incoming_effect(
        &mut self,
        character: Option<&mut OblivionCharacterState>,
        source: FormId,
        effect: &EffectItemDef,
        mgef: Option<&OblivionMagicEffectDef>,
        caster_magicka_cost: f32,
        disable_reflect_absorb: bool,
        roll_reflect: f32,
        roll_absorb: f32,
    ) -> IncomingEffectOutcome {
        let is_hostile = mgef.is_some_and(OblivionMagicEffectDef::is_hostile);
        let school = mgef.map_or(MagicSchool::Alteration, |m| m.school);
        let resist_value = mgef.map_or(-1, |m| m.resist_value);
        let base_mag = effect.magnitude as f32;

        if !disable_reflect_absorb && is_hostile {
            let reflect = self.resists.reflect_pct();
            if reflect > 0.0 && roll_reflect * 100.0 < reflect {
                return IncomingEffectOutcome::Reflected { reflected_magnitude: base_mag };
            }
        }
        if !disable_reflect_absorb {
            let absorb = self.resists.absorb_pct();
            if absorb > 0.0 && roll_absorb * 100.0 < absorb {
                let restored = caster_magicka_cost.max(0.0);
                if let Some(ch) = character {
                    let max_m = ch.max_magicka();
                    ch.magicka = (ch.magicka + restored).min(max_m);
                }
                return IncomingEffectOutcome::Absorbed { magicka_restored: restored };
            }
        }

        let mult = if is_hostile { self.resists.damage_multiplier(resist_value) } else { 1.0 };
        let effective_magnitude = base_mag * mult;
        if is_hostile && mult <= 0.0 {
            return IncomingEffectOutcome::Resisted;
        }

        let id = self.add_or_refresh_effect(
            source,
            effect.effect_sig,
            school,
            effective_magnitude,
            effect.duration as f32,
            false,
            is_hostile,
            resist_value,
        );
        IncomingEffectOutcome::Applied { id, effective_magnitude }
    }

    /// Inserts an active effect or refreshes an existing `(source, effect_sig)` entry.
    #[allow(clippy::too_many_arguments)]
    pub fn add_or_refresh_effect(
        &mut self,
        source: FormId,
        effect_sig: [u8; 4],
        school: MagicSchool,
        magnitude: f32,
        duration_secs: f32,
        permanent: bool,
        is_hostile: bool,
        resist_value: i32,
    ) -> u64 {
        if let Some(existing) = self
            .active_effects
            .iter_mut()
            .find(|e| e.source == source && e.effect_sig == effect_sig && e.permanent == permanent)
        {
            existing.magnitude = existing.magnitude.max(magnitude);
            existing.remaining_secs = existing.remaining_secs.max(duration_secs.max(0.0));
            return existing.id;
        }
        let id = self.alloc_id();
        self.active_effects.push(ActiveMagicEffect {
            id,
            source,
            effect_sig,
            school,
            magnitude,
            remaining_secs: duration_secs.max(0.0),
            permanent,
            is_hostile,
            resist_value,
        });
        id
    }

    /// Dispels non-permanent active effects up to `max_magnitude` (optionally
    /// restricted to `target_source`). Returns the number of effects removed.
    pub fn dispel(&mut self, max_magnitude: f32, target_source: Option<FormId>) -> usize {
        let before = self.active_effects.len();
        self.active_effects.retain(|e| {
            if e.permanent {
                return true;
            }
            if let Some(src) = target_source {
                if e.source != src {
                    return true;
                }
            }
            e.magnitude > max_magnitude
        });
        before.saturating_sub(self.active_effects.len())
    }

    /// Replaces the caster's active Conjuration summon slot, returning any prior summon.
    pub fn summon_creature(
        &mut self,
        creature_id: FormId,
        source_spell: FormId,
        duration_secs: f32,
    ) -> Option<ActiveSummon> {
        self.active_summon.replace(ActiveSummon {
            creature_id,
            source_spell,
            remaining_secs: duration_secs.max(0.0),
        })
    }

    /// Equips a conjured bound weapon/armor piece in `slot`, returning any displaced piece.
    pub fn conjure_bound_item(
        &mut self,
        slot: BoundSlot,
        item_id: FormId,
        source_spell: FormId,
        duration_secs: f32,
    ) -> Option<ActiveBoundItem> {
        self.bound_items.insert(
            slot,
            ActiveBoundItem {
                item_id,
                source_spell,
                slot,
                remaining_secs: duration_secs.max(0.0),
                unbreakable: true,
            },
        )
    }

    /// Returns `true` if `item_id` is an active bound item (unbreakable for W2.1 durability).
    pub fn is_bound_item_unbreakable(&self, item_id: FormId) -> bool {
        self.bound_items.values().any(|b| b.item_id == item_id && b.unbreakable)
    }

    /// Advances active effect, summon, and bound-gear timers by `dt_secs`.
    pub fn tick_timers(&mut self, dt_secs: f32) -> MagicTickReport {
        let mut report = MagicTickReport::default();
        if dt_secs <= 0.0 || !dt_secs.is_finite() {
            return report;
        }

        let mut kept_effects = Vec::with_capacity(self.active_effects.len());
        for mut eff in self.active_effects.drain(..) {
            if eff.permanent {
                kept_effects.push(eff);
                continue;
            }
            eff.remaining_secs -= dt_secs;
            if eff.remaining_secs <= 0.0 {
                report.expired_effects.push(eff);
            } else {
                kept_effects.push(eff);
            }
        }
        self.active_effects = kept_effects;

        if let Some(mut summon) = self.active_summon.take() {
            summon.remaining_secs -= dt_secs;
            if summon.remaining_secs <= 0.0 {
                report.expired_summon = Some(summon);
            } else {
                self.active_summon = Some(summon);
            }
        }

        let mut expired_slots = Vec::new();
        for (&slot, item) in &mut self.bound_items {
            item.remaining_secs -= dt_secs;
            if item.remaining_secs <= 0.0 {
                expired_slots.push(slot);
            }
        }
        for slot in expired_slots {
            if let Some(item) = self.bound_items.remove(&slot) {
                report.expired_bound_items.push(item);
            }
        }

        report
    }
}
