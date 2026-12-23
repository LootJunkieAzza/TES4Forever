//! Canonical Oblivion (TES4) GMST registry and 72-entry (`0..=71`) Actor Value table.
//!
//! Strictly clean-room and TES4-scoped (`Game::is_oblivion()` / `HeaderFormat::Tes4`):
//! - Never falls back to Fallout: New Vegas (`FalloutNV.esm`) GMST defaults.
//! - Reads settings from the load order's `GMST` records. The table of built-in
//!   defaults is empty (#28): see [`CANONICAL_OBLIVION_GMSTS`].
//! - Maps all TES4 Actor Value codes (`0..=71`) cleanly against FNV actor values so
//!   scripts, `MGEF`s, and skills never mis-index across games (e.g., TES4 `Health = 8`
//!   vs. FNV `Charisma = 8` / `Health = 16`).
//!
//! Provenance:
//! - `[documented: UESP CS Comprehensive Settings List / Category:Settings]`
//! - `[documented: UESP CS Category:Actor Values]`
//! - `[hypothesis]` for everything those pages do not cover

use crate::rpg::{OblivionAttribute, OblivionSkill};
use fnv_esm::raw::HeaderFormat;
use fnv_esm::LoadOrder;
use fnv_sim::settings::Setting;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ============================================================================
// 1. Typed Oblivion GMST Value & Canonical Default Table
// ============================================================================

/// A typed Oblivion game setting (`GMST`) value decided by the Editor ID prefix:
/// `f` → `Float(f32)`, `i` → `Int(i32)`, `s` → `Str(String)`
/// [documented: UESP CS Category:Settings].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum GmstValue {
    Float(f32),
    Int(i32),
    Str(String),
}

impl GmstValue {
    pub fn as_f32(&self) -> Option<f32> {
        match *self {
            Self::Float(v) => Some(v),
            Self::Int(v) => Some(v as f32),
            Self::Str(_) => None,
        }
    }

    pub fn as_i32(&self) -> Option<i32> {
        match *self {
            Self::Int(v) => Some(v),
            Self::Float(v) => Some(v.round() as i32),
            Self::Str(_) => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    /// Converts a `fnv_sim::settings::Setting` into an Oblivion [`GmstValue`].
    pub fn from_sim_setting(s: &Setting) -> Option<Self> {
        match s {
            Setting::Float(v) => Some(Self::Float(*v)),
            Setting::Int(v) => Some(Self::Int(*v)),
            Setting::Str(v) => Some(Self::Str(v.clone())),
            Setting::Raw(_) => None,
        }
    }
}

/// Static representation used in [`CANONICAL_OBLIVION_GMSTS`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StaticGmstValue {
    Float(f32),
    Int(i32),
    Str(&'static str),
}

impl StaticGmstValue {
    pub fn to_owned_value(self) -> GmstValue {
        match self {
            Self::Float(v) => GmstValue::Float(v),
            Self::Int(v) => GmstValue::Int(v),
            Self::Str(s) => GmstValue::Str(s.to_owned()),
        }
    }
}

/// Built-in defaults for settings the load order does not define.
///
/// Empty on purpose (#28). The table that stood here held 321 values under one blanket
/// citation, which the charter forbids as a bulk dump of the built-in game settings. A
/// setting is read from the load order's `GMST` records; one that only the original's
/// program defines is added back here singly, with its own citation or `[hypothesis]`
/// tag (as `docs/spec-notes/builtin-gmst-defaults.md` does for New Vegas).
pub const CANONICAL_OBLIVION_GMSTS: &[(&str, StaticGmstValue)] = &[];

/// Case-insensitive lookup in [`CANONICAL_OBLIVION_GMSTS`].
pub fn canonical_oblivion_default(name: &str) -> Option<GmstValue> {
    CANONICAL_OBLIVION_GMSTS
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.to_owned_value())
}

/// A loaded value is distinguishable from an absent setting. The built-in
/// registry is deliberately empty, so it cannot synthesize a third outcome.
#[derive(Debug, Clone, PartialEq)]
pub enum GmstLookup {
    Loaded(GmstValue),
    Missing,
}
impl GmstLookup {
    pub fn into_value(self) -> Option<GmstValue> {
        match self {
            Self::Loaded(v) => Some(v),
            Self::Missing => None,
        }
    }
    pub fn is_loaded(&self) -> bool {
        matches!(self, Self::Loaded(_))
    }
    pub fn is_missing(&self) -> bool {
        matches!(self, Self::Missing)
    }
}

/// Layered Oblivion GMST table: explicit ESM/ESP/runtime overrides sit strictly on top
/// of [`CANONICAL_OBLIVION_GMSTS`], guaranteeing Oblivion never falls back to FNV defaults.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OblivionGmstTable {
    /// Overrides keyed by ASCII-lowercased GMST Editor ID.
    overrides: BTreeMap<String, GmstValue>,
}

impl OblivionGmstTable {
    /// Compatibility constructor. No settings are preloaded.
    pub fn canonical_defaults() -> Self {
        Self { overrides: BTreeMap::new() }
    }

    /// Layers explicit ESM/ESP/runtime overrides on top of canonical Oblivion defaults.
    pub fn from_esm_overrides<I>(overrides: I) -> Self
    where
        I: IntoIterator<Item = (String, GmstValue)>,
    {
        let mut table = Self::canonical_defaults();
        for (name, value) in overrides {
            table.set_override(name, value);
        }
        table
    }

    pub fn empty() -> Self {
        Self::default()
    }

    /// [design] Empty input supplies no settings. Reject mixed or Fallout headers.
    pub fn load_loaded_only_from_load_order(lo: &LoadOrder<'_>) -> Option<Self> {
        if lo.plugins.iter().any(|p| p.format != HeaderFormat::Tes4) {
            return None;
        }
        // Resolve FormID replacement first. Distinct records can share a key,
        // so layer their winners in plugin and record order, never map order.
        let mut winners = Vec::new();
        for last in lo.index.values().filter_map(|defs| defs.last()) {
            let pi = last.plugin as usize;
            let ordinal = last.ordinal as usize;
            if let Some(&record) = lo.records.get(pi).and_then(|records| records.get(ordinal)) {
                if let Some(setting) = decode_tes4_gmst_record(record) {
                    winners.push((pi, ordinal, setting));
                }
            }
        }
        winners.sort_unstable_by_key(|(pi, ordinal, _)| (*pi, *ordinal));
        Some(Self::from_esm_overrides(winners.into_iter().map(|(_, _, pair)| pair)))
    }

    pub fn load_from_load_order(lo: &LoadOrder<'_>) -> Option<Self> {
        Self::load_loaded_only_from_load_order(lo)
    }

    pub fn get_loaded(&self, name: &str) -> Option<&GmstValue> {
        self.overrides.get(&name.to_ascii_lowercase())
    }

    pub fn get_loaded_float(&self, name: &str) -> Option<f32> {
        self.get_loaded(name)?.as_f32().filter(|v| v.is_finite())
    }

    pub fn get_loaded_int(&self, name: &str) -> Option<i32> {
        self.get_loaded(name)?.as_i32()
    }

    pub fn get_loaded_str(&self, name: &str) -> Option<&str> {
        self.get_loaded(name)?.as_str()
    }

    pub fn lookup(&self, name: &str) -> GmstLookup {
        self.get_loaded(name).cloned().map_or(GmstLookup::Missing, GmstLookup::Loaded)
    }

    /// Sets or replaces an override (case-insensitive key).
    pub fn set_override(&mut self, name: impl Into<String>, value: GmstValue) {
        let key = name.into().to_ascii_lowercase();
        self.overrides.insert(key, value);
    }

    /// Removes an override so lookups fall back to canonical Oblivion defaults.
    pub fn clear_override(&mut self, name: &str) -> Option<GmstValue> {
        self.overrides.remove(&name.to_ascii_lowercase())
    }

    /// Returns `true` if `name` has an explicit ESM or runtime override.
    pub fn is_overridden(&self, name: &str) -> bool {
        self.overrides.contains_key(&name.to_ascii_lowercase())
    }

    /// Number of active ESM/runtime overrides layered over canonical defaults.
    pub fn override_count(&self) -> usize {
        self.overrides.len()
    }

    /// Number of canonical built-in Oblivion GMST defaults in this registry.
    pub const fn default_count() -> usize {
        CANONICAL_OBLIVION_GMSTS.len()
    }

    /// Resolve only an explicit setting, retaining its original value type.
    pub fn get(&self, name: &str) -> Option<GmstValue> {
        self.lookup(name).into_value()
    }

    pub fn get_float(&self, name: &str) -> Option<f32> {
        self.get_loaded_float(name)
    }

    pub fn get_int(&self, name: &str) -> Option<i32> {
        self.get_loaded_int(name)
    }

    pub fn get_str(&self, name: &str) -> Option<String> {
        match self.get(name)? {
            GmstValue::Str(s) => Some(s),
            _ => None,
        }
    }

    /// The setting's number, or `fallback` when the load order has no such setting.
    ///
    /// What a missing setting does (#55): the caller's stand-in is used and the name is
    /// remembered ([`missing_settings`]), so a run shows which settings a formula ran
    /// without. With the game's master file loaded none should be missing `[hypothesis]`.
    pub fn float_or(&self, name: &str, fallback: f32) -> f32 {
        self.get_float(name).unwrap_or_else(|| {
            note_missing(name);
            fallback
        })
    }

    /// As [`Self::float_or`], for a whole number.
    pub fn int_or(&self, name: &str, fallback: i32) -> i32 {
        self.get_int(name).unwrap_or_else(|| {
            note_missing(name);
            fallback
        })
    }

    /// Returns all active override keys and values (useful for diagnostics/tests).
    pub fn overrides(&self) -> &BTreeMap<String, GmstValue> {
        &self.overrides
    }

    // ---- Domain-Grouped Typed Views ------------------------------------------

    /// Extracts all 17 Oblivion stealth detection GMSTs + thresholds.
    pub fn stealth_gmsts(&self) -> StealthGmsts {
        StealthGmsts {
            max_distance: self.float_or("fSneakMaxDistance", 0.0),
            exterior_distance_mult: self.float_or("fSneakExteriorDistanceMult", 0.0),
            base_value: self.float_or("fSneakBaseValue", 0.0),
            boot_weight_base: self.float_or("fSneakBootWeightBase", 0.0),
            boot_weight_mult: self.float_or("fSneakBootWeightMult", 0.0),
            running_mult: self.float_or("fSneakRunningMult", 0.0),
            sounds_mult: self.float_or("fSneakSoundsMult", 0.0),
            sound_los_mult: self.float_or("fSneakSoundLosMult", 0.0),
            target_in_combat_bonus: self.float_or("fSneakTargetInCombatBonus", 0.0),
            target_attack_bonus: self.float_or("fSneakTargetAttackBonus", 0.0),
            sleep_bonus: self.float_or("fSneakSleepBonus", 0.0),
            light_mult: self.float_or("fSneakLightMult", 0.0),
            swimming_light_mult: self.float_or("fSneakSwimmingLightMult", 0.0),
            skill_mult: self.float_or("fSneakSkillMult", 0.0),
            detection_sneak_light_mod: self.float_or("fDetectionSneakLightMod", 0.0),
            detection_night_eye_bonus: self.float_or("fDetectionNightEyeBonus", 0.0),
            spell_casting_detection_mod: self.float_or("fSpellCastingDetectionMod", 0.0),
            unseen_min: self.float_or("fSneakUnseenMin", 0.0),
            seen_min: self.float_or("fSneakSeenMin", 0.0),
            noticed_min: self.float_or("fSneakNoticedMin", 0.0),
            lost_min: self.float_or("fSneakLostMin", 0.0),
            combat_min_detection: self.int_or("iAICombatMinDetection", 0),
        }
    }

    /// Extracts Mercantile barter & haggle GMSTs.
    pub fn barter_gmsts(&self) -> BarterGmsts {
        BarterGmsts {
            buy_base: self.float_or("fBarterBuyBase", 0.0),
            buy_mult: self.float_or("fBarterBuyMult", 0.0),
            sell_base: self.float_or("fBarterSellBase", 0.0),
            sell_mult: self.float_or("fBarterSellMult", 0.0),
            disp_base: self.float_or("fBarterDispBase", 0.0),
            haggle_base: self.float_or("fBarterHaggleBase", 0.0),
            haggle_curve: self.float_or("fBarterHaggleCurve", 0.0),
            haggle_disp_mult: self.float_or("fBarterHaggleDispMult", 0.0),
            haggle_max: self.float_or("fBarterHaggleMax", 0.0),
            extra_barter_gold_master: self.int_or("iPerkExtraBarterGoldMaster", 0),
            low_responsibility_level: self.int_or("iLowResponsiblityLevel", 0),
        }
    }

    /// Extracts Bribe & Persuasion Wheel GMSTs.
    pub fn persuasion_bribe_gmsts(&self) -> PersuasionBribeGmsts {
        PersuasionBribeGmsts {
            bribe_cost_curve: self.float_or("fBribeCostCurve", 0.0),
            bribe_curve: self.float_or("fBribeCurve", 0.0),
            bribe_npc_level_mult: self.float_or("fBribeNPCLevelMult", 0.0),
            bribe_scale: self.float_or("fBribeScale", 0.0),
            bribe_speechcraft_mult: self.float_or("fBribeSpeechcraftMult", 0.0),
            persuasion_curve: self.float_or("fPersuasionCurve", 0.0),
            persuasion_mod: self.float_or("fPersuasionMod", 0.0),
            reaction_love: self.float_or("fPersuasionReactionLove", 0.0),
            reaction_like: self.float_or("fPersuasionReactionLike", 0.0),
            reaction_dislike: self.float_or("fPersuasionReactionDislike", 0.0),
            reaction_hate: self.float_or("fPersuasionReactionHate", 0.0),
            disp_target_weapon_base: self.float_or("fDispTargetWeaponBase", 0.0),
        }
    }

    /// Extracts Lockpicking & Security GMSTs.
    pub fn lockpick_gmsts(&self) -> LockpickGmsts {
        LockpickGmsts {
            auto_base: self.float_or("fLockPickAutoBase", 0.0),
            auto_difficulty: self.float_or("fLockPickAutoDifficulty", 0.0),
            auto_offset: self.float_or("fLockPickAutoOffset", 0.0),
            quality_base: self.float_or("fLockPickQualityBase", 0.0),
            quality_mult: self.float_or("fLockPickQualityMult", 0.0),
            level_max_very_easy: self.int_or("iLockLevelMaxVeryEasy", 0),
            level_max_easy: self.int_or("iLockLevelMaxEasy", 0),
            level_max_average: self.int_or("iLockLevelMaxAverage", 0),
            level_max_hard: self.int_or("iLockLevelMaxHard", 0),
            level_max_very_hard: self.int_or("iLockLevelMaxVeryHard", 0),
        }
    }

    /// Extracts Enchanting Altar & Soul Gem GMSTs.
    pub fn enchanting_gmsts(&self) -> EnchantingGmsts {
        EnchantingGmsts {
            ce_mag_offset: self.float_or("fMagicCEEnchantMagOffset", 0.0),
            ce_enchant_factor: self.float_or("fMagicDefaultCEEnchantFactor", 0.0),
            ce_barter_factor: self.float_or("fMagicDefaultCEBarterFactor", 0.0),
            weapon_points_mult: self.float_or("fEnchantmentPointsMult", 0.0),
            petty_limit: self.float_or("fEnchantPettyLimit", 0.0),
            lesser_limit: self.float_or("fEnchantLesserLimit", 0.0),
            common_limit: self.float_or("fEnchantCommonLimit", 0.0),
            greater_limit: self.float_or("fEnchantGreaterLimit", 0.0),
            grand_limit: self.float_or("fEnchantGrandLimit", 0.0),
            soul_petty: self.int_or("iSoulLevelValuePetty", 0),
            soul_lesser: self.int_or("iSoulLevelValueLesser", 0),
            soul_common: self.int_or("iSoulLevelValueCommon", 0),
            soul_greater: self.int_or("iSoulLevelValueGreater", 0),
            soul_grand: self.int_or("iSoulLevelValueGrand", 0),
            recharge_gold_mult: self.float_or("fRechargeGoldMult", 0.0),
        }
    }

    /// Extracts Training & Luck-Skill GMSTs.
    pub fn training_and_luck_gmsts(&self) -> TrainingAndLuckGmsts {
        TrainingAndLuckGmsts {
            trainings_per_level: self.int_or("iTrainingSkills", 0).max(0) as u32,
            training_cost_mult: self.float_or("fTrainingCostMult", 0.0),
            luck_skill_base: self.int_or("iActorLuckSkillBase", 0),
            luck_skill_mult: self.float_or("fActorLuckSkillMult", 0.0),
        }
    }
}

static MISSING: std::sync::Mutex<std::collections::BTreeSet<String>> = std::sync::Mutex::new(std::collections::BTreeSet::new());

pub(crate) fn note_missing(name: &str) {
    if let Ok(mut set) = MISSING.lock() {
        set.insert(name.to_string());
    }
}

/// The settings asked for with [`OblivionGmstTable::float_or`] or [`OblivionGmstTable::int_or`]
/// that no load order had, in name order: each got its caller's stand-in.
pub fn missing_settings() -> Vec<String> {
    MISSING.lock().map(|s| s.iter().cloned().collect()).unwrap_or_default()
}

/// Decodes a raw TES4 `GMST` record (`EDID` + `DATA`) into `(edid, GmstValue)`.
pub fn decode_tes4_gmst_record(rec: &fnv_esm::raw::Record) -> Option<(String, GmstValue)> {
    if &rec.header.sig != b"GMST" || rec.header.flags & fnv_esm::raw::record_flags::DELETED != 0 {
        return None;
    }
    let subs = rec.subrecords().ok()?;
    let mut edid: Option<String> = None;
    let mut data: Option<Vec<u8>> = None;

    for sub in &subs {
        match &sub.sig {
            b"EDID" => {
                let raw = sub.data.split(|&b| b == 0).next().unwrap_or(&[]);
                let s = String::from_utf8_lossy(raw).into_owned();
                if !s.is_empty() {
                    edid = Some(s);
                }
            }
            b"DATA" => {
                data = Some(sub.data.clone());
            }
            _ => {}
        }
    }

    let edid = edid?;
    let data = data?;
    let first = edid.as_bytes().first().copied()?.to_ascii_lowercase();
    let val = match first {
        b'f' if data.len() == 4 => {
            let arr: [u8; 4] = [data[0], data[1], data[2], data[3]];
            let value = f32::from_le_bytes(arr);
            if !value.is_finite() {
                return None;
            }
            GmstValue::Float(value)
        }
        b'i' if data.len() == 4 => {
            let arr: [u8; 4] = [data[0], data[1], data[2], data[3]];
            GmstValue::Int(i32::from_le_bytes(arr))
        }
        b's' => {
            let raw = data.split(|&b| b == 0).next().unwrap_or(&[]);
            GmstValue::Str(String::from_utf8_lossy(raw).into_owned())
        }
        _ => return None,
    };
    Some((edid, val))
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StealthGmsts {
    pub max_distance: f32,
    pub exterior_distance_mult: f32,
    pub base_value: f32,
    pub boot_weight_base: f32,
    pub boot_weight_mult: f32,
    pub running_mult: f32,
    pub sounds_mult: f32,
    pub sound_los_mult: f32,
    pub target_in_combat_bonus: f32,
    pub target_attack_bonus: f32,
    pub sleep_bonus: f32,
    pub light_mult: f32,
    pub swimming_light_mult: f32,
    pub skill_mult: f32,
    pub detection_sneak_light_mod: f32,
    pub detection_night_eye_bonus: f32,
    pub spell_casting_detection_mod: f32,
    pub unseen_min: f32,
    pub seen_min: f32,
    pub noticed_min: f32,
    pub lost_min: f32,
    pub combat_min_detection: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BarterGmsts {
    pub buy_base: f32,
    pub buy_mult: f32,
    pub sell_base: f32,
    pub sell_mult: f32,
    pub disp_base: f32,
    pub haggle_base: f32,
    pub haggle_curve: f32,
    pub haggle_disp_mult: f32,
    pub haggle_max: f32,
    pub extra_barter_gold_master: i32,
    pub low_responsibility_level: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PersuasionBribeGmsts {
    pub bribe_cost_curve: f32,
    pub bribe_curve: f32,
    pub bribe_npc_level_mult: f32,
    pub bribe_scale: f32,
    pub bribe_speechcraft_mult: f32,
    pub persuasion_curve: f32,
    pub persuasion_mod: f32,
    pub reaction_love: f32,
    pub reaction_like: f32,
    pub reaction_dislike: f32,
    pub reaction_hate: f32,
    pub disp_target_weapon_base: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LockpickGmsts {
    pub auto_base: f32,
    pub auto_difficulty: f32,
    pub auto_offset: f32,
    pub quality_base: f32,
    pub quality_mult: f32,
    pub level_max_very_easy: i32,
    pub level_max_easy: i32,
    pub level_max_average: i32,
    pub level_max_hard: i32,
    pub level_max_very_hard: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EnchantingGmsts {
    pub ce_mag_offset: f32,
    pub ce_enchant_factor: f32,
    pub ce_barter_factor: f32,
    pub weapon_points_mult: f32,
    pub petty_limit: f32,
    pub lesser_limit: f32,
    pub common_limit: f32,
    pub greater_limit: f32,
    pub grand_limit: f32,
    pub soul_petty: i32,
    pub soul_lesser: i32,
    pub soul_common: i32,
    pub soul_greater: i32,
    pub soul_grand: i32,
    pub recharge_gold_mult: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TrainingAndLuckGmsts {
    pub trainings_per_level: u32,
    pub training_cost_mult: f32,
    pub luck_skill_base: i32,
    pub luck_skill_mult: f32,
}

// ============================================================================
// 2. Complete Oblivion TES4 Actor Value Table (Codes 0..=71)
// ============================================================================

/// High-level category of a TES4 Actor Value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OblivionAvCategory {
    Attribute,
    Vital,
    Skill,
    AiAndReputation,
    MagicAndResistance,
}

/// Complete canonical TES4 Oblivion Actor Value index table (`0..=71`, 72 entries)
/// [documented: UESP CS Category:Actor Values].
///
/// Kept strictly distinct from FNV's `0..=76` actor-value table (`crate::actor_values`)
/// so Oblivion scripts, `MGEF`s, and skills never mis-index FNV stats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum OblivionActorValue {
    // Attributes (0..=7)
    Strength = 0,
    Intelligence = 1,
    Willpower = 2,
    Agility = 3,
    Speed = 4,
    Endurance = 5,
    Personality = 6,
    Luck = 7,
    // Vitals & Encumbrance (8..=11)
    Health = 8,
    Magicka = 9,
    Fatigue = 10,
    Encumbrance = 11,
    // Combat Skills (12..=18)
    Armorer = 12,
    Athletics = 13,
    Blade = 14,
    Block = 15,
    Blunt = 16,
    HandToHand = 17,
    HeavyArmor = 18,
    // Magic Skills (19..=25)
    Alchemy = 19,
    Alteration = 20,
    Conjuration = 21,
    Destruction = 22,
    Illusion = 23,
    Mysticism = 24,
    Restoration = 25,
    // Stealth Skills (26..=32)
    Acrobatics = 26,
    LightArmor = 27,
    Marksman = 28,
    Mercantile = 29,
    Security = 30,
    Sneak = 31,
    Speechcraft = 32,
    // AI & Reputation (33..=39)
    Aggression = 33,
    Confidence = 34,
    Energy = 35,
    Responsibility = 36,
    Bounty = 37,
    Fame = 38,
    Infamy = 39,
    // Magic, Combat Bonuses & Resistances (40..=71)
    MagickaMultiplier = 40,
    NightEyeBonus = 41,
    AttackBonus = 42,
    DefendBonus = 43,
    CastingPenalty = 44,
    Blindness = 45,
    Chameleon = 46,
    Invisibility = 47,
    Paralysis = 48,
    Silence = 49,
    Confusion = 50,
    DetectItemRange = 51,
    SpellAbsorbChance = 52,
    SpellReflectChance = 53,
    SwimSpeedMultiplier = 54,
    WaterBreathing = 55,
    WaterWalking = 56,
    StuntedMagicka = 57,
    DetectLifeRange = 58,
    ReflectDamage = 59,
    Telekinesis = 60,
    ResistFire = 61,
    ResistFrost = 62,
    ResistDisease = 63,
    ResistMagic = 64,
    ResistNormalWeapons = 65,
    ResistParalysis = 66,
    ResistPoison = 67,
    ResistShock = 68,
    Vampirism = 69,
    Darkness = 70,
    ResistWaterDamage = 71,
}

impl OblivionActorValue {
    /// Highest valid TES4 Actor Value code (`71`).
    pub const MAX_CODE: u16 = 71;

    /// All 72 canonical TES4 Actor Values in exact index order `0..=71`.
    pub const ALL: [Self; 72] = [
        Self::Strength,
        Self::Intelligence,
        Self::Willpower,
        Self::Agility,
        Self::Speed,
        Self::Endurance,
        Self::Personality,
        Self::Luck,
        Self::Health,
        Self::Magicka,
        Self::Fatigue,
        Self::Encumbrance,
        Self::Armorer,
        Self::Athletics,
        Self::Blade,
        Self::Block,
        Self::Blunt,
        Self::HandToHand,
        Self::HeavyArmor,
        Self::Alchemy,
        Self::Alteration,
        Self::Conjuration,
        Self::Destruction,
        Self::Illusion,
        Self::Mysticism,
        Self::Restoration,
        Self::Acrobatics,
        Self::LightArmor,
        Self::Marksman,
        Self::Mercantile,
        Self::Security,
        Self::Sneak,
        Self::Speechcraft,
        Self::Aggression,
        Self::Confidence,
        Self::Energy,
        Self::Responsibility,
        Self::Bounty,
        Self::Fame,
        Self::Infamy,
        Self::MagickaMultiplier,
        Self::NightEyeBonus,
        Self::AttackBonus,
        Self::DefendBonus,
        Self::CastingPenalty,
        Self::Blindness,
        Self::Chameleon,
        Self::Invisibility,
        Self::Paralysis,
        Self::Silence,
        Self::Confusion,
        Self::DetectItemRange,
        Self::SpellAbsorbChance,
        Self::SpellReflectChance,
        Self::SwimSpeedMultiplier,
        Self::WaterBreathing,
        Self::WaterWalking,
        Self::StuntedMagicka,
        Self::DetectLifeRange,
        Self::ReflectDamage,
        Self::Telekinesis,
        Self::ResistFire,
        Self::ResistFrost,
        Self::ResistDisease,
        Self::ResistMagic,
        Self::ResistNormalWeapons,
        Self::ResistParalysis,
        Self::ResistPoison,
        Self::ResistShock,
        Self::Vampirism,
        Self::Darkness,
        Self::ResistWaterDamage,
    ];

    /// Canonical TES4 Actor Value code (`0..=71`).
    pub const fn tes4_code(self) -> u16 {
        self as u16
    }

    /// Converts a TES4 Actor Value code (`0..=71`) into an [`OblivionActorValue`].
    pub const fn from_tes4_code(code: u16) -> Option<Self> {
        if (code as usize) < Self::ALL.len() {
            Some(Self::ALL[code as usize])
        } else {
            None
        }
    }

    /// Canonical CS/OBScript identifier name for this Actor Value.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Strength => "Strength",
            Self::Intelligence => "Intelligence",
            Self::Willpower => "Willpower",
            Self::Agility => "Agility",
            Self::Speed => "Speed",
            Self::Endurance => "Endurance",
            Self::Personality => "Personality",
            Self::Luck => "Luck",
            Self::Health => "Health",
            Self::Magicka => "Magicka",
            Self::Fatigue => "Fatigue",
            Self::Encumbrance => "Encumbrance",
            Self::Armorer => "Armorer",
            Self::Athletics => "Athletics",
            Self::Blade => "Blade",
            Self::Block => "Block",
            Self::Blunt => "Blunt",
            Self::HandToHand => "HandToHand",
            Self::HeavyArmor => "HeavyArmor",
            Self::Alchemy => "Alchemy",
            Self::Alteration => "Alteration",
            Self::Conjuration => "Conjuration",
            Self::Destruction => "Destruction",
            Self::Illusion => "Illusion",
            Self::Mysticism => "Mysticism",
            Self::Restoration => "Restoration",
            Self::Acrobatics => "Acrobatics",
            Self::LightArmor => "LightArmor",
            Self::Marksman => "Marksman",
            Self::Mercantile => "Mercantile",
            Self::Security => "Security",
            Self::Sneak => "Sneak",
            Self::Speechcraft => "Speechcraft",
            Self::Aggression => "Aggression",
            Self::Confidence => "Confidence",
            Self::Energy => "Energy",
            Self::Responsibility => "Responsibility",
            Self::Bounty => "Bounty",
            Self::Fame => "Fame",
            Self::Infamy => "Infamy",
            Self::MagickaMultiplier => "MagickaMultiplier",
            Self::NightEyeBonus => "NightEyeBonus",
            Self::AttackBonus => "AttackBonus",
            Self::DefendBonus => "DefendBonus",
            Self::CastingPenalty => "CastingPenalty",
            Self::Blindness => "Blindness",
            Self::Chameleon => "Chameleon",
            Self::Invisibility => "Invisibility",
            Self::Paralysis => "Paralysis",
            Self::Silence => "Silence",
            Self::Confusion => "Confusion",
            Self::DetectItemRange => "DetectItemRange",
            Self::SpellAbsorbChance => "SpellAbsorbChance",
            Self::SpellReflectChance => "SpellReflectChance",
            Self::SwimSpeedMultiplier => "SwimSpeedMultiplier",
            Self::WaterBreathing => "WaterBreathing",
            Self::WaterWalking => "WaterWalking",
            Self::StuntedMagicka => "StuntedMagicka",
            Self::DetectLifeRange => "DetectLifeRange",
            Self::ReflectDamage => "ReflectDamage",
            Self::Telekinesis => "Telekinesis",
            Self::ResistFire => "ResistFire",
            Self::ResistFrost => "ResistFrost",
            Self::ResistDisease => "ResistDisease",
            Self::ResistMagic => "ResistMagic",
            Self::ResistNormalWeapons => "ResistNormalWeapons",
            Self::ResistParalysis => "ResistParalysis",
            Self::ResistPoison => "ResistPoison",
            Self::ResistShock => "ResistShock",
            Self::Vampirism => "Vampirism",
            Self::Darkness => "Darkness",
            Self::ResistWaterDamage => "ResistWaterDamage",
        }
    }

    /// Case-insensitive lookup by CS/OBScript name (also accepts space-separated names
    /// such as `"Hand to Hand"`, `"Heavy Armor"`, `"Light Armor"`).
    pub fn from_name(name: &str) -> Option<Self> {
        let compact: String = name
            .chars()
            .filter(|c| !c.is_ascii_whitespace() && *c != '_' && *c != '-')
            .map(|c| c.to_ascii_lowercase())
            .collect();
        Self::ALL
            .into_iter()
            .find(|av| av.name().to_ascii_lowercase() == compact)
    }

    /// High-level category for this TES4 Actor Value.
    pub const fn category(self) -> OblivionAvCategory {
        match self.tes4_code() {
            0..=7 => OblivionAvCategory::Attribute,
            8..=11 => OblivionAvCategory::Vital,
            12..=32 => OblivionAvCategory::Skill,
            33..=39 => OblivionAvCategory::AiAndReputation,
            _ => OblivionAvCategory::MagicAndResistance,
        }
    }

    /// Converts attribute AVs (`0..=7`) to [`OblivionAttribute`].
    pub const fn as_attribute(self) -> Option<OblivionAttribute> {
        OblivionAttribute::from_av(self.tes4_code() as i32)
    }

    /// Converts skill AVs (`12..=32`) to [`OblivionSkill`].
    pub const fn as_skill(self) -> Option<OblivionSkill> {
        OblivionSkill::from_av(self.tes4_code() as i32)
    }

    /// Returns `true` if vanilla OBScript `GetActorValue`/`SetActorValue`/`ModActorValue`
    /// accepts this AV directly.
    ///
    /// `Fame` (`38`) and `Infamy` (`39`) require `GetPCFame`/`GetPCInfamy` in vanilla
    /// OBScript (OBSE `*C` commands accept them) [documented: UESP CS Category:Actor Values].
    pub const fn is_vanilla_script_av(self) -> bool {
        !matches!(self, Self::Fame | Self::Infamy)
    }

    /// Returns `true` if this AV is one of the 18 Oblivion skills modified by Luck
    /// (`clamp(Skill + 0.4 * (Luck - 50), 0, 100)`).
    ///
    /// **3 documented exceptions** (ignore Luck and continue scaling past 100):
    /// `Acrobatics`, `Athletics`, and `Speechcraft` [documented: UESP Oblivion:Luck].
    pub const fn is_luck_affected_skill(self) -> bool {
        matches!(self.category(), OblivionAvCategory::Skill)
            && !matches!(self, Self::Acrobatics | Self::Athletics | Self::Speechcraft)
    }

    /// Computes effective skill value incorporating Oblivion's Luck offset
    /// (`iActorLuckSkillBase + fActorLuckSkillMult * Luck`, default `0.4 * (Luck - 50)`).
    ///
    /// - For the 18 Luck-affected skills: clamped to `[0.0, 100.0]`.
    /// - For `Acrobatics`, `Athletics`, and `Speechcraft`: ignores Luck and scales past `100`
    ///   (base cap `255.0`) [documented: UESP Oblivion:Luck].
    pub fn effective_skill_with_luck(
        self,
        skill_value: f32,
        luck: f32,
        gmst: &OblivionGmstTable,
    ) -> f32 {
        if self.is_luck_affected_skill() {
            let luck_base = gmst.int_or("iActorLuckSkillBase", 0) as f32;
            let luck_mult = gmst.float_or("fActorLuckSkillMult", 0.0);
            (skill_value + luck_base + luck_mult * luck).clamp(0.0, 100.0)
        } else {
            skill_value.max(0.0)
        }
    }

    /// Explicit cross-game mapping to FNV's `crate::actor_values` index when a direct
    /// conceptual counterpart exists, or `None` for Oblivion-only actor values.
    ///
    /// Prevents accidental index aliasing between TES4 and FNV (for example, TES4
    /// `Health = 8` maps to FNV `HEALTH = 16`, NOT FNV `CHARISMA = 8`).
    pub const fn fnv_counterpart(self) -> Option<u16> {
        match self {
            Self::Strength => Some(5),
            Self::Intelligence => Some(9),
            Self::Agility => Some(10),
            Self::Endurance => Some(7),
            Self::Personality => Some(8),
            Self::Luck => Some(11),
            Self::Health => Some(16),
            Self::Fatigue => Some(22),
            Self::Encumbrance => Some(46),
            Self::Armorer => Some(39),
            Self::Mercantile => Some(32),
            Self::Security => Some(36),
            Self::Sneak => Some(42),
            Self::Speechcraft => Some(43),
            Self::Aggression => Some(0),
            Self::Confidence => Some(1),
            Self::Energy => Some(2),
            Self::Responsibility => Some(3),
            Self::ResistPoison => Some(19),
            _ => None,
        }
    }
}
