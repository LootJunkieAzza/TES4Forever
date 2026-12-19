//! Complete Oblivion (TES4) magic, alchemy, enchanting, and soul-gem rules.
//!
//! Strictly scoped to Oblivion (`Game::is_oblivion()` / `HeaderFormat::Tes4`).
//! Fallout: New Vegas keeps its existing magic, chem, crafting, and weapon-poison
//! paths untouched (`PlayerState::oblivion_magic` remains `None` for FNV).
//!
//! Subsystems covered:
//! 1. All 6 magic schools, UESP skill-scaled Magicka cost multiplier
//!    `(1.4 - 0.012 * skill).max(0.2)`, mastery tier gating, armor
//!    spell-effectiveness (`85%..=95%` armored, `100%` unarmored), and skill XP.
//! 2. Delivery modes (`OnSelf`, `OnTouch`, `OnTarget`) returning projectile /
//!    reach / AoE specs for W2.5 VFX & combat hit hooks.
//! 3. Active magic effect tracker with duration timers, refresh/stacking,
//!    `Dispel`, `SpellReflect %`, `SpellAbsorb %` (restores Magicka), and
//!    `ResistMagic` / elemental resistances clamped to `0..=100%`.
//! 4. Conjuration active summon slot (replaces prior summon on re-cast) and
//!    bound weapon/armor equip slots (auto-expire, unbreakable while active).
//! 5. Alchemy potion & poison crafting with the 4-apparatus system
//!    (Mortar & Pestle required, Calcinator, Retort, Alembic), 2–4 ingredient
//!    effect matching (1 at Master 100), perk visibility (1/2/3/4), and
//!    Potion vs Poison classification feeding W2.1 `weapon_poison`.
//! 6. Soul Trap capture (Petty 150 .. Grand 1600, Black Soul Gems for NPCs,
//!    reusable Azura's Star), weapon recharging, Varla Stone, and Welkynd Stone.
//! 7. Spellmaking & Enchanting altars (Soul Gem or Sigil Stone), plus
//!    single-use Scrolls and charge-consuming Staves.
//!
//! TES4 record decoders (`MGEF`, `SPEL`, `ENCH`, `ALCH`, `INGR`, `APPA`,
//! `SLGM`, `SGST`, `EFIT`) match the byte layouts empirically verified against
//! `Oblivion.esm` (where `EFID`/`EFIT` reference 4-byte `MGEF` editor IDs,
//! `MGEF.DATA` is 36 or 64 bytes, `EFIT` is 24 bytes, `APPA.DATA` is 13 bytes
//! with quality `10..=100`, and `SGST.DATA` is 9 bytes).

use std::collections::{BTreeMap, BTreeSet};

use fnv_esm::raw::Record;
use fnv_esm::LoadOrder;
use fnv_sim::FormId;
use serde::{Deserialize, Serialize};

use crate::game::Game;
use crate::oblivion_rpg::{
    DecodeError, MasteryTier, OblivionAttribute, OblivionCharacterState, OblivionSkill,
};

// ---- Canonical Oblivion Magic Constants --------------------------------------

/// Minimum spell-cost multiplier at skill level 100 (`0.2×`).
pub const MIN_SPELL_COST_MULT: f32 = 0.2;
/// Spell-cost multiplier intercept at skill level 0 (`1.4×`).
pub const SPELL_COST_MULT_BASE: f32 = 1.4;
/// Spell-cost multiplier slope per skill level (`-0.012`).
pub const SPELL_COST_MULT_PER_SKILL: f32 = 0.012;

/// Minimum spell effectiveness while wearing armor (85%).
pub const ARMOR_SPELL_EFFECTIVENESS_MIN: f32 = 0.85;
/// Maximum spell effectiveness while wearing armor (95%).
pub const ARMOR_SPELL_EFFECTIVENESS_MAX: f32 = 0.95;

/// Default OnTarget spell projectile speed (game units/sec) when `MGEF` speed is 0.
pub const DEFAULT_PROJECTILE_SPEED: f32 = 1000.0;
/// Default OnTouch reach (game units).
pub const DEFAULT_TOUCH_REACH: f32 = 128.0;
/// Approximate Oblivion game units per foot (for converting `EFIT.area`).
pub const UNITS_PER_FOOT: f32 = 21.333_334;

/// Default base skill-use XP awarded per successful spell cast.
pub const XP_SPELL_CAST_ALTERATION: f32 = 4.0;
pub const XP_SPELL_CAST_CONJURATION: f32 = 6.0;
pub const XP_SPELL_CAST_DESTRUCTION: f32 = 1.2;
pub const XP_SPELL_CAST_ILLUSION: f32 = 3.0;
pub const XP_SPELL_CAST_MYSTICISM: f32 = 4.0;
pub const XP_SPELL_CAST_RESTORATION: f32 = 0.6;
/// Default base skill-use XP awarded per brewed potion or poison.
pub const XP_ALCHEMY_BREW: f32 = 5.0;

/// Soul capacities for Oblivion soul levels (`0, 150, 300, 800, 1200, 1600`).
pub const SOUL_CAPACITY_PETTY: u32 = 150;
pub const SOUL_CAPACITY_LESSER: u32 = 300;
pub const SOUL_CAPACITY_COMMON: u32 = 800;
pub const SOUL_CAPACITY_GREATER: u32 = 1200;
pub const SOUL_CAPACITY_GRAND: u32 = 1600;

/// TES4 actor-value codes for Oblivion magic resistances (`MGEF.DATA.resist_value`).
pub const AV_RESIST_FIRE: i32 = 61;
pub const AV_RESIST_FROST: i32 = 62;
pub const AV_RESIST_DISEASE: i32 = 63;
pub const AV_RESIST_MAGIC: i32 = 64;
pub const AV_RESIST_PARALYSIS: i32 = 66;
pub const AV_RESIST_POISON: i32 = 67;
pub const AV_RESIST_SHOCK: i32 = 68;

/// TES4 `MGEF.DATA.flags` bit masks [observed: `Oblivion.esm`].
pub const MGEF_FLAG_HOSTILE: u32 = 1 << 0;
pub const MGEF_FLAG_RECOVER: u32 = 1 << 1;
pub const MGEF_FLAG_DETRIMENTAL: u32 = 1 << 2;
pub const MGEF_FLAG_MAGNITUDE_IS_PERCENT: u32 = 1 << 3;
pub const MGEF_FLAG_SELF: u32 = 1 << 4;
pub const MGEF_FLAG_TOUCH: u32 = 1 << 5;
pub const MGEF_FLAG_TARGET: u32 = 1 << 6;
pub const MGEF_FLAG_NO_DURATION: u32 = 1 << 7;
pub const MGEF_FLAG_NO_MAGNITUDE: u32 = 1 << 8;
pub const MGEF_FLAG_NO_AREA: u32 = 1 << 9;
pub const MGEF_FLAG_FX_PERSIST: u32 = 1 << 10;
pub const MGEF_FLAG_SPELLMAKING: u32 = 1 << 11;
pub const MGEF_FLAG_ENCHANTING: u32 = 1 << 12;
pub const MGEF_FLAG_NO_INGREDIENT: u32 = 1 << 13;

/// TES4 `SPEL.SPIT.flags` bit masks.
pub const SPEL_FLAG_NO_AUTO_CALC: u8 = 1 << 0;
pub const SPEL_FLAG_PC_START: u8 = 1 << 2;
pub const SPEL_FLAG_IGNORE_LOS: u8 = 1 << 4;
pub const SPEL_FLAG_DISABLE_ABSORB_REFLECT: u8 = 1 << 6;

/// Gold cost multiplier per base Magicka cost point at a Spellmaking Altar.
pub const SPELLMAKING_GOLD_MULT: f32 = 3.0;
/// Gold cost multiplier per base Magicka cost point at an Enchanting Altar.
pub const ENCHANTING_GOLD_MULT: f32 = 10.0;

// ---- Core Enums --------------------------------------------------------------

/// The 6 Oblivion schools of magic (`MGEF.DATA.school` codes `0..=5`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum MagicSchool {
    Alteration = 0,
    Conjuration = 1,
    Destruction = 2,
    Illusion = 3,
    Mysticism = 4,
    Restoration = 5,
}

impl MagicSchool {
    pub const ALL: [MagicSchool; 6] = [
        Self::Alteration,
        Self::Conjuration,
        Self::Destruction,
        Self::Illusion,
        Self::Mysticism,
        Self::Restoration,
    ];

    pub const fn from_i32(raw: i32) -> Option<Self> {
        match raw {
            0 => Some(Self::Alteration),
            1 => Some(Self::Conjuration),
            2 => Some(Self::Destruction),
            3 => Some(Self::Illusion),
            4 => Some(Self::Mysticism),
            5 => Some(Self::Restoration),
            _ => None,
        }
    }

    pub const fn as_skill(self) -> OblivionSkill {
        match self {
            Self::Alteration => OblivionSkill::Alteration,
            Self::Conjuration => OblivionSkill::Conjuration,
            Self::Destruction => OblivionSkill::Destruction,
            Self::Illusion => OblivionSkill::Illusion,
            Self::Mysticism => OblivionSkill::Mysticism,
            Self::Restoration => OblivionSkill::Restoration,
        }
    }

    pub const fn governing_attribute(self) -> OblivionAttribute {
        self.as_skill().governing_attribute()
    }

    pub const fn cast_xp(self) -> f32 {
        match self {
            Self::Alteration => XP_SPELL_CAST_ALTERATION,
            Self::Conjuration => XP_SPELL_CAST_CONJURATION,
            Self::Destruction => XP_SPELL_CAST_DESTRUCTION,
            Self::Illusion => XP_SPELL_CAST_ILLUSION,
            Self::Mysticism => XP_SPELL_CAST_MYSTICISM,
            Self::Restoration => XP_SPELL_CAST_RESTORATION,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Alteration => "Alteration",
            Self::Conjuration => "Conjuration",
            Self::Destruction => "Destruction",
            Self::Illusion => "Illusion",
            Self::Mysticism => "Mysticism",
            Self::Restoration => "Restoration",
        }
    }
}

/// Spell effect delivery mode (`EFIT.type` codes `0..=2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum CastDelivery {
    OnSelf = 0,
    OnTouch = 1,
    OnTarget = 2,
}

impl CastDelivery {
    pub const fn from_u32(raw: u32) -> Option<Self> {
        match raw {
            0 => Some(Self::OnSelf),
            1 => Some(Self::OnTouch),
            2 => Some(Self::OnTarget),
            _ => None,
        }
    }

    pub const fn range_cost_mult(self) -> f32 {
        match self {
            Self::OnSelf | Self::OnTouch => 1.0,
            Self::OnTarget => 1.5,
        }
    }
}

/// TES4 `SPEL.SPIT.type` codes (`0..=5`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum SpellType {
    Spell = 0,
    Disease = 1,
    Power = 2,
    LesserPower = 3,
    Ability = 4,
    Poison = 5,
}

impl SpellType {
    pub const fn from_u32(raw: u32) -> Self {
        match raw {
            0 => Self::Spell,
            1 => Self::Disease,
            2 => Self::Power,
            3 => Self::LesserPower,
            4 => Self::Ability,
            5 => Self::Poison,
            _ => Self::Spell,
        }
    }
}

/// TES4 `ENCH.ENIT.type` codes (`0..=3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum EnchantmentType {
    Scroll = 0,
    Staff = 1,
    Weapon = 2,
    Apparel = 3,
}

impl EnchantmentType {
    pub const fn from_u32(raw: u32) -> Self {
        match raw {
            0 => Self::Scroll,
            1 => Self::Staff,
            2 => Self::Weapon,
            3 => Self::Apparel,
            _ => Self::Weapon,
        }
    }
}

/// Oblivion alchemical apparatus type (`APPA.DATA.type` codes `0..=3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum ApparatusType {
    MortarAndPestle = 0,
    Alembic = 1,
    Calcinator = 2,
    Retort = 3,
}

impl ApparatusType {
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::MortarAndPestle),
            1 => Some(Self::Alembic),
            2 => Some(Self::Calcinator),
            3 => Some(Self::Retort),
            _ => None,
        }
    }
}

/// Oblivion soul tiers (`SLGM.SOUL` / `SLGM.SLCP` codes `0..=5`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum SoulLevel {
    None = 0,
    Petty = 1,
    Lesser = 2,
    Common = 3,
    Greater = 4,
    Grand = 5,
}

impl SoulLevel {
    pub const fn from_u8(raw: u8) -> Self {
        match raw {
            1 => Self::Petty,
            2 => Self::Lesser,
            3 => Self::Common,
            4 => Self::Greater,
            5 => Self::Grand,
            _ => Self::None,
        }
    }

    /// Canonical Oblivion enchantment charge capacity for this soul tier.
    pub const fn charge_value(self) -> u32 {
        match self {
            Self::None => 0,
            Self::Petty => SOUL_CAPACITY_PETTY,
            Self::Lesser => SOUL_CAPACITY_LESSER,
            Self::Common => SOUL_CAPACITY_COMMON,
            Self::Greater => SOUL_CAPACITY_GREATER,
            Self::Grand => SOUL_CAPACITY_GRAND,
        }
    }

    /// Canonical creature soul tier by level (NPCs always yield `Grand` and
    /// require a Black Soul Gem).
    pub const fn from_creature_level(level: u32) -> Self {
        match level {
            0..=3 => Self::Petty,
            4..=7 => Self::Lesser,
            8..=14 => Self::Common,
            15..=21 => Self::Greater,
            _ => Self::Grand,
        }
    }
}

/// Resistance categories checked when applying hostile magic effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ResistKind {
    Magic,
    Fire,
    Frost,
    Shock,
    Poison,
    Disease,
    Paralysis,
}

impl ResistKind {
    pub const fn from_tes4_av(av: i32) -> Option<Self> {
        match av {
            AV_RESIST_FIRE => Some(Self::Fire),
            AV_RESIST_FROST => Some(Self::Frost),
            AV_RESIST_DISEASE => Some(Self::Disease),
            AV_RESIST_MAGIC => Some(Self::Magic),
            AV_RESIST_PARALYSIS => Some(Self::Paralysis),
            AV_RESIST_POISON => Some(Self::Poison),
            AV_RESIST_SHOCK => Some(Self::Shock),
            _ => None,
        }
    }
}

/// Equipment slots that Conjuration Bound Gear spells can occupy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BoundSlot {
    Weapon,
    Helmet,
    Cuirass,
    Gauntlets,
    Greaves,
    Boots,
    Shield,
}

// ---- TES4 Record Decoders (`MGEF`, `SPEL`, `ENCH`, `ALCH`, `INGR`, `APPA`, `SLGM`, `SGST`) ----

fn read_u8(b: &[u8], off: usize) -> Option<u8> {
    b.get(off).copied()
}

fn read_u32(b: &[u8], off: usize) -> Option<u32> {
    let slice = b.get(off..off + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_i32(b: &[u8], off: usize) -> Option<i32> {
    read_u32(b, off).map(|v| v as i32)
}

fn read_f32(b: &[u8], off: usize) -> Option<f32> {
    read_u32(b, off).map(f32::from_bits)
}

fn decode_zstring(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&c| c == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

fn sig_from_edid(edid: &str) -> [u8; 4] {
    let mut out = [0u8; 4];
    for (dst, src) in out.iter_mut().zip(edid.bytes()) {
        *dst = src;
    }
    out
}

fn mastery_from_raw(raw: u32) -> MasteryTier {
    match raw {
        0 => MasteryTier::Novice,
        1 => MasteryTier::Apprentice,
        2 => MasteryTier::Journeyman,
        3 => MasteryTier::Expert,
        4 => MasteryTier::Master,
        _ => MasteryTier::Novice,
    }
}

/// Decoded 24-byte TES4 `EFIT` effect entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectItemDef {
    pub effect_sig: [u8; 4],
    pub magnitude: u32,
    pub area: u32,
    pub duration: u32,
    pub delivery: CastDelivery,
    pub actor_value: i32,
}

impl EffectItemDef {
    pub fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < 24 {
            return None;
        }
        let effect_sig = [data[0], data[1], data[2], data[3]];
        let magnitude = read_u32(data, 4)?;
        let area = read_u32(data, 8)?;
        let duration = read_u32(data, 12)?;
        let delivery = CastDelivery::from_u32(read_u32(data, 16)?).unwrap_or(CastDelivery::OnSelf);
        let actor_value = read_i32(data, 20)?;
        Some(Self { effect_sig, magnitude, area, duration, delivery, actor_value })
    }

    pub fn sig_str(&self) -> String {
        String::from_utf8_lossy(&self.effect_sig).into_owned()
    }
}

/// Decoded Oblivion base magic effect (`MGEF`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OblivionMagicEffectDef {
    pub form_id: FormId,
    pub edid: String,
    pub sig: [u8; 4],
    pub name: String,
    pub description: String,
    pub flags: u32,
    pub base_cost: f32,
    pub associated_item: FormId,
    pub school: MagicSchool,
    pub resist_value: i32,
    pub projectile_speed: f32,
    pub ce_enchant_factor: f32,
    pub ce_barter_factor: f32,
}

impl OblivionMagicEffectDef {
    pub const fn has_flag(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }

    pub const fn is_hostile(&self) -> bool {
        self.has_flag(MGEF_FLAG_HOSTILE)
    }

    pub const fn is_detrimental(&self) -> bool {
        self.has_flag(MGEF_FLAG_DETRIMENTAL)
    }

    pub const fn is_harmful(&self) -> bool {
        self.is_hostile() || self.is_detrimental()
    }

    pub fn from_record(form_id: FormId, r: &Record) -> Result<Self, DecodeError> {
        if &r.header.sig != b"MGEF" {
            return Err(DecodeError::WrongSignature { expected: "MGEF", got: r.sig_str() });
        }
        let subs = r.subrecords().map_err(|e| DecodeError::Subrecords(e.to_string()))?;
        let mut edid = String::new();
        let mut name = String::new();
        let mut description = String::new();
        let mut data = None;

        for s in &subs {
            match &s.sig {
                b"EDID" => edid = decode_zstring(&s.data),
                b"FULL" => name = decode_zstring(&s.data),
                b"DESC" => description = decode_zstring(&s.data),
                b"DATA" => data = Some(s.data.clone()),
                _ => {}
            }
        }
        let d = data.ok_or(DecodeError::MissingSubrecord("DATA"))?;
        if d.len() < 36 {
            return Err(DecodeError::InvalidField { record: "MGEF", field: "DATA" });
        }
        let flags = read_u32(&d, 0).ok_or(DecodeError::InvalidField { record: "MGEF", field: "flags" })?;
        let base_cost = read_f32(&d, 4).ok_or(DecodeError::InvalidField { record: "MGEF", field: "base_cost" })?;
        let associated_item = FormId(
            read_u32(&d, 8).ok_or(DecodeError::InvalidField { record: "MGEF", field: "associated_item" })?,
        );
        let school_raw = read_i32(&d, 12).ok_or(DecodeError::InvalidField { record: "MGEF", field: "school" })?;
        let school = MagicSchool::from_i32(school_raw).unwrap_or(MagicSchool::Alteration);
        let resist_value =
            read_i32(&d, 16).ok_or(DecodeError::InvalidField { record: "MGEF", field: "resist_value" })?;
        let projectile_speed = read_f32(&d, 28).unwrap_or(0.0);
        let ce_enchant_factor = if d.len() >= 60 { read_f32(&d, 56).unwrap_or(1.0) } else { 1.0 };
        let ce_barter_factor = if d.len() >= 64 { read_f32(&d, 60).unwrap_or(1.0) } else { 1.0 };
        let sig = sig_from_edid(&edid);

        Ok(Self {
            form_id,
            edid,
            sig,
            name,
            description,
            flags,
            base_cost: if base_cost.is_finite() { base_cost.max(0.0) } else { 0.0 },
            associated_item,
            school,
            resist_value,
            projectile_speed: if projectile_speed.is_finite() { projectile_speed.max(0.0) } else { 0.0 },
            ce_enchant_factor: if ce_enchant_factor.is_finite() { ce_enchant_factor } else { 1.0 },
            ce_barter_factor: if ce_barter_factor.is_finite() { ce_barter_factor } else { 1.0 },
        })
    }
}

/// Decoded Oblivion spell (`SPEL`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellDef {
    pub form_id: FormId,
    pub edid: String,
    pub name: String,
    pub spell_type: SpellType,
    pub cost: u32,
    pub mastery: MasteryTier,
    pub flags: u8,
    pub effects: Vec<EffectItemDef>,
}

impl SpellDef {
    pub const fn ignores_los(&self) -> bool {
        self.flags & SPEL_FLAG_IGNORE_LOS != 0
    }

    pub const fn disables_absorb_reflect(&self) -> bool {
        self.flags & SPEL_FLAG_DISABLE_ABSORB_REFLECT != 0
    }

    pub const fn is_no_auto_calc(&self) -> bool {
        self.flags & SPEL_FLAG_NO_AUTO_CALC != 0
    }

    pub fn from_record(form_id: FormId, r: &Record) -> Result<Self, DecodeError> {
        if &r.header.sig != b"SPEL" {
            return Err(DecodeError::WrongSignature { expected: "SPEL", got: r.sig_str() });
        }
        let subs = r.subrecords().map_err(|e| DecodeError::Subrecords(e.to_string()))?;
        let mut edid = String::new();
        let mut name = String::new();
        let mut spit = None;
        let mut effects = Vec::new();

        for s in &subs {
            match &s.sig {
                b"EDID" => edid = decode_zstring(&s.data),
                b"FULL" => name = decode_zstring(&s.data),
                b"SPIT" => spit = Some(s.data.clone()),
                b"EFIT" => {
                    if let Some(eff) = EffectItemDef::from_bytes(&s.data) {
                        effects.push(eff);
                    }
                }
                _ => {}
            }
        }
        let sp = spit.ok_or(DecodeError::MissingSubrecord("SPIT"))?;
        if sp.len() < 13 {
            return Err(DecodeError::InvalidField { record: "SPEL", field: "SPIT" });
        }
        let spell_type = SpellType::from_u32(
            read_u32(&sp, 0).ok_or(DecodeError::InvalidField { record: "SPEL", field: "type" })?,
        );
        let cost = read_u32(&sp, 4).unwrap_or(0);
        let mastery = mastery_from_raw(read_u32(&sp, 8).unwrap_or(0));
        let flags = read_u8(&sp, 12).unwrap_or(0);

        Ok(Self { form_id, edid, name, spell_type, cost, mastery, flags, effects })
    }
}

/// Decoded Oblivion enchantment (`ENCH`), covering scrolls, staves, weapons, and apparel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnchantmentDef {
    pub form_id: FormId,
    pub edid: String,
    pub enchantment_type: EnchantmentType,
    pub charge_amount: u32,
    pub enchant_cost: u32,
    pub flags: u8,
    pub effects: Vec<EffectItemDef>,
}

impl EnchantmentDef {
    pub fn from_record(form_id: FormId, r: &Record) -> Result<Self, DecodeError> {
        if &r.header.sig != b"ENCH" {
            return Err(DecodeError::WrongSignature { expected: "ENCH", got: r.sig_str() });
        }
        let subs = r.subrecords().map_err(|e| DecodeError::Subrecords(e.to_string()))?;
        let mut edid = String::new();
        let mut enit = None;
        let mut effects = Vec::new();

        for s in &subs {
            match &s.sig {
                b"EDID" => edid = decode_zstring(&s.data),
                b"ENIT" => enit = Some(s.data.clone()),
                b"EFIT" => {
                    if let Some(eff) = EffectItemDef::from_bytes(&s.data) {
                        effects.push(eff);
                    }
                }
                _ => {}
            }
        }
        let en = enit.ok_or(DecodeError::MissingSubrecord("ENIT"))?;
        if en.len() < 13 {
            return Err(DecodeError::InvalidField { record: "ENCH", field: "ENIT" });
        }
        let enchantment_type = EnchantmentType::from_u32(
            read_u32(&en, 0).ok_or(DecodeError::InvalidField { record: "ENCH", field: "type" })?,
        );
        let charge_amount = read_u32(&en, 4).unwrap_or(0);
        let enchant_cost = read_u32(&en, 8).unwrap_or(0);
        let flags = read_u8(&en, 12).unwrap_or(0);

        Ok(Self { form_id, edid, enchantment_type, charge_amount, enchant_cost, flags, effects })
    }
}

/// Decoded Oblivion potion/poison/food (`ALCH`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PotionDef {
    pub form_id: FormId,
    pub edid: String,
    pub name: String,
    pub weight: f32,
    pub value: i32,
    pub flags: u8,
    pub effects: Vec<EffectItemDef>,
}

impl PotionDef {
    pub fn from_record(form_id: FormId, r: &Record) -> Result<Self, DecodeError> {
        if &r.header.sig != b"ALCH" {
            return Err(DecodeError::WrongSignature { expected: "ALCH", got: r.sig_str() });
        }
        let subs = r.subrecords().map_err(|e| DecodeError::Subrecords(e.to_string()))?;
        let mut edid = String::new();
        let mut name = String::new();
        let mut weight = 0.0;
        let mut value = 0;
        let mut flags = 0;
        let mut effects = Vec::new();

        for s in &subs {
            match &s.sig {
                b"EDID" => edid = decode_zstring(&s.data),
                b"FULL" => name = decode_zstring(&s.data),
                b"DATA" => weight = read_f32(&s.data, 0).unwrap_or(0.0),
                b"ENIT" => {
                    value = read_i32(&s.data, 0).unwrap_or(0);
                    flags = read_u8(&s.data, 4).unwrap_or(0);
                }
                b"EFIT" => {
                    if let Some(eff) = EffectItemDef::from_bytes(&s.data) {
                        effects.push(eff);
                    }
                }
                _ => {}
            }
        }
        Ok(Self { form_id, edid, name, weight, value, flags, effects })
    }
}

/// Decoded Oblivion alchemy ingredient (`INGR`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IngredientDef {
    pub form_id: FormId,
    pub edid: String,
    pub name: String,
    pub weight: f32,
    pub value: i32,
    pub flags: u8,
    pub effects: Vec<EffectItemDef>,
}

impl IngredientDef {
    pub fn from_record(form_id: FormId, r: &Record) -> Result<Self, DecodeError> {
        if &r.header.sig != b"INGR" {
            return Err(DecodeError::WrongSignature { expected: "INGR", got: r.sig_str() });
        }
        let subs = r.subrecords().map_err(|e| DecodeError::Subrecords(e.to_string()))?;
        let mut edid = String::new();
        let mut name = String::new();
        let mut weight = 0.0;
        let mut value = 0;
        let mut flags = 0;
        let mut effects = Vec::new();

        for s in &subs {
            match &s.sig {
                b"EDID" => edid = decode_zstring(&s.data),
                b"FULL" => name = decode_zstring(&s.data),
                b"DATA" => weight = read_f32(&s.data, 0).unwrap_or(0.0),
                b"ENIT" => {
                    value = read_i32(&s.data, 0).unwrap_or(0);
                    flags = read_u8(&s.data, 4).unwrap_or(0);
                }
                b"EFIT" => {
                    if let Some(eff) = EffectItemDef::from_bytes(&s.data) {
                        effects.push(eff);
                    }
                }
                _ => {}
            }
        }
        Ok(Self { form_id, edid, name, weight, value, flags, effects })
    }
}

/// Decoded Oblivion alchemy apparatus (`APPA`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApparatusDef {
    pub form_id: FormId,
    pub edid: String,
    pub name: String,
    pub apparatus_type: ApparatusType,
    pub value: i32,
    pub weight: f32,
    /// Raw quality from `APPA.DATA` (`10.0..=100.0` in `Oblivion.esm`).
    pub quality: f32,
}

impl ApparatusDef {
    /// Converts `APPA.DATA.quality` (`10.0..=100.0` or already `0.1..=1.0`) to `0.0..=2.0`.
    pub fn normalized_quality(&self) -> f32 {
        normalize_apparatus_quality(self.quality)
    }

    pub fn from_record(form_id: FormId, r: &Record) -> Result<Self, DecodeError> {
        if &r.header.sig != b"APPA" {
            return Err(DecodeError::WrongSignature { expected: "APPA", got: r.sig_str() });
        }
        let subs = r.subrecords().map_err(|e| DecodeError::Subrecords(e.to_string()))?;
        let mut edid = String::new();
        let mut name = String::new();
        let mut data = None;

        for s in &subs {
            match &s.sig {
                b"EDID" => edid = decode_zstring(&s.data),
                b"FULL" => name = decode_zstring(&s.data),
                b"DATA" => data = Some(s.data.clone()),
                _ => {}
            }
        }
        let d = data.ok_or(DecodeError::MissingSubrecord("DATA"))?;
        if d.len() < 13 {
            return Err(DecodeError::InvalidField { record: "APPA", field: "DATA" });
        }
        let apparatus_type = ApparatusType::from_u8(read_u8(&d, 0).unwrap_or(0))
            .ok_or(DecodeError::InvalidField { record: "APPA", field: "type" })?;
        let value = read_i32(&d, 1).unwrap_or(0);
        let weight = read_f32(&d, 5).unwrap_or(0.0);
        let quality = read_f32(&d, 9).unwrap_or(10.0);

        Ok(Self { form_id, edid, name, apparatus_type, value, weight, quality })
    }
}

/// Decoded Oblivion soul gem (`SLGM`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoulGemDef {
    pub form_id: FormId,
    pub edid: String,
    pub name: String,
    pub value: i32,
    pub weight: f32,
    pub soul: SoulLevel,
    pub capacity: SoulLevel,
    pub is_black: bool,
    pub is_reusable: bool,
}

impl SoulGemDef {
    pub fn from_record(form_id: FormId, r: &Record) -> Result<Self, DecodeError> {
        if &r.header.sig != b"SLGM" {
            return Err(DecodeError::WrongSignature { expected: "SLGM", got: r.sig_str() });
        }
        let subs = r.subrecords().map_err(|e| DecodeError::Subrecords(e.to_string()))?;
        let mut edid = String::new();
        let mut name = String::new();
        let mut value = 0;
        let mut weight = 0.0;
        let mut soul = SoulLevel::None;
        let mut capacity = SoulLevel::None;

        for s in &subs {
            match &s.sig {
                b"EDID" => edid = decode_zstring(&s.data),
                b"FULL" => name = decode_zstring(&s.data),
                b"DATA" => {
                    value = read_i32(&s.data, 0).unwrap_or(0);
                    weight = read_f32(&s.data, 4).unwrap_or(0.0);
                }
                b"SOUL" => soul = SoulLevel::from_u8(read_u8(&s.data, 0).unwrap_or(0)),
                b"SLCP" => capacity = SoulLevel::from_u8(read_u8(&s.data, 0).unwrap_or(0)),
                _ => {}
            }
        }
        // Some filled black soul gems in Oblivion.esm omit SLCP or leave it 0.
        if capacity == SoulLevel::None && soul != SoulLevel::None {
            capacity = soul;
        }
        let edid_lower = edid.to_ascii_lowercase();
        let is_black = edid_lower.contains("blacksoulgem");
        let is_reusable = edid_lower.contains("azura");

        Ok(Self { form_id, edid, name, value, weight, soul, capacity, is_black, is_reusable })
    }
}

/// Decoded Oblivion Sigil Stone (`SGST`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SigilStoneDef {
    pub form_id: FormId,
    pub edid: String,
    pub name: String,
    pub uses: u8,
    pub value: i32,
    pub weight: f32,
    pub effects: Vec<EffectItemDef>,
}

impl SigilStoneDef {
    pub fn from_record(form_id: FormId, r: &Record) -> Result<Self, DecodeError> {
        if &r.header.sig != b"SGST" {
            return Err(DecodeError::WrongSignature { expected: "SGST", got: r.sig_str() });
        }
        let subs = r.subrecords().map_err(|e| DecodeError::Subrecords(e.to_string()))?;
        let mut edid = String::new();
        let mut name = String::new();
        let mut uses = 1;
        let mut value = 0;
        let mut weight = 0.0;
        let mut effects = Vec::new();

        for s in &subs {
            match &s.sig {
                b"EDID" => edid = decode_zstring(&s.data),
                b"FULL" => name = decode_zstring(&s.data),
                b"DATA" => {
                    if s.data.len() >= 9 {
                        uses = read_u8(&s.data, 0).unwrap_or(1);
                        value = read_i32(&s.data, 1).unwrap_or(0);
                        weight = read_f32(&s.data, 5).unwrap_or(0.0);
                    }
                }
                b"EFIT" => {
                    if let Some(eff) = EffectItemDef::from_bytes(&s.data) {
                        effects.push(eff);
                    }
                }
                _ => {}
            }
        }
        Ok(Self { form_id, edid, name, uses, value, weight, effects })
    }
}

/// Decoded Oblivion magic/alchemy/enchanting records from a `LoadOrder`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OblivionMagicData {
    pub magic_effects: BTreeMap<FormId, OblivionMagicEffectDef>,
    pub magic_effects_by_sig: BTreeMap<[u8; 4], FormId>,
    pub spells: BTreeMap<FormId, SpellDef>,
    pub enchantments: BTreeMap<FormId, EnchantmentDef>,
    pub potions: BTreeMap<FormId, PotionDef>,
    pub ingredients: BTreeMap<FormId, IngredientDef>,
    pub apparatus: BTreeMap<FormId, ApparatusDef>,
    pub soul_gems: BTreeMap<FormId, SoulGemDef>,
    pub sigil_stones: BTreeMap<FormId, SigilStoneDef>,
}

impl OblivionMagicData {
    pub fn effect_by_sig(&self, sig: [u8; 4]) -> Option<&OblivionMagicEffectDef> {
        let id = self.magic_effects_by_sig.get(&sig)?;
        self.magic_effects.get(id)
    }

    pub fn load_from_load_order(lo: &LoadOrder) -> Result<Self, DecodeError> {
        let mut out = Self::default();
        for (&gid, defs) in &lo.index {
            let Some(last) = defs.last() else { continue };
            let pi = last.plugin as usize;
            let rec = lo.records[pi][last.ordinal as usize];
            let fid = FormId(gid);
            match &rec.header.sig {
                b"MGEF" => {
                    let def = OblivionMagicEffectDef::from_record(fid, rec)?;
                    if def.sig != [0; 4] {
                        out.magic_effects_by_sig.insert(def.sig, fid);
                    }
                    out.magic_effects.insert(fid, def);
                }
                b"SPEL" => {
                    out.spells.insert(fid, SpellDef::from_record(fid, rec)?);
                }
                b"ENCH" => {
                    out.enchantments.insert(fid, EnchantmentDef::from_record(fid, rec)?);
                }
                b"ALCH" => {
                    out.potions.insert(fid, PotionDef::from_record(fid, rec)?);
                }
                b"INGR" => {
                    out.ingredients.insert(fid, IngredientDef::from_record(fid, rec)?);
                }
                b"APPA" => {
                    out.apparatus.insert(fid, ApparatusDef::from_record(fid, rec)?);
                }
                b"SLGM" => {
                    out.soul_gems.insert(fid, SoulGemDef::from_record(fid, rec)?);
                }
                b"SGST" => {
                    out.sigil_stones.insert(fid, SigilStoneDef::from_record(fid, rec)?);
                }
                _ => {}
            }
        }
        Ok(out)
    }
}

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
    /// All effects are hostile/detrimental (applied to Blade/Blunt/Bow via W2.1 `weapon_poison`).
    Poison,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CraftedAlchemyEffect {
    pub effect_sig: [u8; 4],
    pub magnitude: f32,
    pub duration: f32,
    pub is_harmful: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CraftedAlchemyItem {
    pub kind: CraftedKind,
    pub effects: Vec<CraftedAlchemyEffect>,
    pub value: i32,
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
}

/// Crafts a Potion or Poison from carried ingredients using Oblivion's 4-apparatus rules:
/// - **Mortar & Pestle** (required): sets base potency with Alchemy skill.
/// - **Calcinator**: magnifies ALL effects (positive and negative).
/// - **Retort**: magnifies positive (beneficial) effects & duration.
/// - **Alembic**: reduces negative effects in Potions; leaves Poisons clean.
pub fn craft_alchemy(
    state: &mut OblivionCharacterState,
    ingredients: &[&IngredientDef],
    loadout: &ApparatusLoadout,
    magic_data: &OblivionMagicData,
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

    let base_power = (f32::from(skill) + 50.0 * mortar_q).max(1.0);
    let mut crafted_effects = Vec::with_capacity(matched_sigs.len());
    let mut total_value = 0.0f32;

    for sig in matched_sigs {
        let mgef = magic_data.effect_by_sig(sig);
        let is_harmful = mgef.is_some_and(OblivionMagicEffectDef::is_harmful);
        let base_cost = mgef.map_or(1.0, |m| m.base_cost).max(0.1);
        let no_mag = mgef.is_some_and(|m| m.has_flag(MGEF_FLAG_NO_MAGNITUDE));
        let no_dur = mgef.is_some_and(|m| m.has_flag(MGEF_FLAG_NO_DURATION));

        let mut power = base_power * (1.0 + 0.35 * calc_q);
        if !is_harmful {
            power *= 1.0 + 0.35 * retort_q;
        } else if kind == CraftedKind::Potion {
            // Alembic reduces unwanted negative side-effects in potions, but keeps poisons clean.
            power *= (1.0 - 0.5 * alembic_q).max(0.1);
        }

        let magnitude = if no_mag { 0.0 } else { (power / 10.0).max(1.0) };
        let duration = if no_dur { 0.0 } else { (power / 3.0).max(1.0) };
        total_value += base_cost * magnitude.max(1.0) * duration.max(1.0) * 0.05;
        crafted_effects.push(CraftedAlchemyEffect { effect_sig: sig, magnitude, duration, is_harmful });
    }

    let skill_levels_gained = state.add_skill_xp(OblivionSkill::Alchemy, XP_ALCHEMY_BREW);
    Ok(CraftedAlchemyItem {
        kind,
        effects: crafted_effects,
        value: total_value.round().max(1.0) as i32,
        xp_awarded: XP_ALCHEMY_BREW,
        skill_levels_gained,
    })
}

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

    let mut best: Option<(usize, SoulLevel)> = None;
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
            None => best = Some((idx, gem.capacity)),
            Some((_, best_cap)) if gem.capacity < best_cap => best = Some((idx, gem.capacity)),
            _ => {}
        }
    }

    let Some((gem_index, _)) = best else {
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
    pub gold_cost: u32,
    pub dominant_school: MagicSchool,
    pub required_mastery: MasteryTier,
}

/// Builds a custom spell at a Spellmaking Altar from known base effects.
pub fn create_custom_spell(
    at_altar: bool,
    known_effect_sigs: &BTreeSet<[u8; 4]>,
    name: String,
    effects: Vec<EffectItemDef>,
    magic_data: &OblivionMagicData,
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

    let required_mastery = match total_base_cost {
        c if c < 26.0 => MasteryTier::Novice,
        c if c < 63.0 => MasteryTier::Apprentice,
        c if c < 150.0 => MasteryTier::Journeyman,
        c if c < 400.0 => MasteryTier::Expert,
        _ => MasteryTier::Master,
    };
    let gold_cost = (total_base_cost * SPELLMAKING_GOLD_MULT).ceil().max(1.0) as u32;

    Ok(CreatedSpell {
        name,
        effects,
        base_cost: total_base_cost,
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
}

/// Enchants a Weapon or Apparel item using a filled Soul Gem (requires altar)
/// or a Sigil Stone (Oblivion Gate reward, usable anywhere).
pub fn enchant_item(
    at_altar: bool,
    target: EnchantTarget,
    source: &EnchantSource,
    name: String,
    effects: Vec<EffectItemDef>,
    magic_data: &OblivionMagicData,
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
            let mut total_cost = 0.0f32;
            for eff in &effects {
                let mgef = magic_data.effect_by_sig(eff.effect_sig);
                if mgef.is_some_and(|m| !m.has_flag(MGEF_FLAG_ENCHANTING)) {
                    return Err(EnchantingError::DisallowedEffect);
                }
                total_cost += effect_base_magicka_cost(eff, mgef);
            }
            let max_charge = soul.charge_value() as f32;
            let cost_per_use = if constant_effect { 0.0 } else { total_cost.max(1.0) };
            if !constant_effect && cost_per_use > max_charge {
                return Err(EnchantingError::ExceedsCapacity);
            }
            let uses_count = if constant_effect {
                0
            } else {
                (max_charge / cost_per_use).floor().max(1.0) as u32
            };
            let gold_cost = (total_cost * ENCHANTING_GOLD_MULT).ceil().max(1.0) as u32;
            Ok(CreatedEnchantment {
                name,
                enchantment_type,
                effects,
                max_charge: if constant_effect { 0.0 } else { max_charge },
                cost_per_use,
                uses: uses_count,
                gold_cost,
                constant_effect,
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

// ---- `Game::is_oblivion()`-Gated Integration Hooks ---------------------------

/// Casts a spell on `game`. Strictly a no-op returning `Err(CastError::EmptySpell)`
/// when `!game.is_oblivion()` or character state is missing.
pub fn oblivion_cast_spell(
    game: &mut Game<'_>,
    spell: &SpellDef,
    magic_data: &OblivionMagicData,
    effectiveness: f32,
    hit_valid_target: bool,
) -> Result<CastOutcome, CastError> {
    if !game.is_oblivion() {
        return Err(CastError::EmptySpell);
    }
    let Some(state) = game.player.oblivion.as_mut() else {
        return Err(CastError::EmptySpell);
    };
    cast_spell(state, spell, magic_data, effectiveness, hit_valid_target)
}

/// Advances Oblivion active effects, summon, and bound gear timers.
/// Returns `None` for non-Oblivion games.
pub fn oblivion_tick_magic(game: &mut Game<'_>, dt_secs: f32) -> Option<MagicTickReport> {
    if !game.is_oblivion() {
        return None;
    }
    game.player.oblivion_magic.as_mut().map(|m| m.tick_timers(dt_secs))
}

/// Returns `true` if `item_id` is currently an active conjured bound item
/// (unbreakable for W2.1 durability checks). Always `false` for FNV.
pub fn oblivion_is_bound_unbreakable(game: &Game<'_>, item_id: FormId) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    game.player
        .oblivion_magic
        .as_ref()
        .is_some_and(|m| m.is_bound_item_unbreakable(item_id))
}

/// Uses a Welkynd Stone on `game`, restoring full Magicka. Returns `0.0` for FNV.
pub fn oblivion_use_welkynd_stone(game: &mut Game<'_>) -> f32 {
    if !game.is_oblivion() {
        return 0.0;
    }
    game.player.oblivion.as_mut().map_or(0.0, use_welkynd_stone)
}

// ---- Unit & Real-Data Tests --------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_mgef(sig: [u8; 4], school: MagicSchool, base_cost: f32, flags: u32, resist_value: i32) -> OblivionMagicEffectDef {
        OblivionMagicEffectDef {
            form_id: FormId(0x0001_0000 + u32::from(sig[0])),
            edid: String::from_utf8_lossy(&sig).into_owned(),
            sig,
            name: String::from_utf8_lossy(&sig).into_owned(),
            description: String::new(),
            flags,
            base_cost,
            associated_item: FormId(0),
            school,
            resist_value,
            projectile_speed: 0.0,
            ce_enchant_factor: 1.0,
            ce_barter_factor: 1.0,
        }
    }

    fn mk_data() -> OblivionMagicData {
        let mut data = OblivionMagicData::default();
        let defs = [
            mk_mgef(*b"FIDG", MagicSchool::Destruction, 7.5, MGEF_FLAG_HOSTILE | MGEF_FLAG_DETRIMENTAL | MGEF_FLAG_SELF | MGEF_FLAG_TOUCH | MGEF_FLAG_TARGET | MGEF_FLAG_SPELLMAKING | MGEF_FLAG_ENCHANTING, AV_RESIST_FIRE),
            mk_mgef(*b"FRDG", MagicSchool::Destruction, 7.4, MGEF_FLAG_HOSTILE | MGEF_FLAG_DETRIMENTAL | MGEF_FLAG_SELF | MGEF_FLAG_TOUCH | MGEF_FLAG_TARGET | MGEF_FLAG_SPELLMAKING | MGEF_FLAG_ENCHANTING, AV_RESIST_FROST),
            mk_mgef(*b"SHDG", MagicSchool::Destruction, 7.8, MGEF_FLAG_HOSTILE | MGEF_FLAG_DETRIMENTAL | MGEF_FLAG_SELF | MGEF_FLAG_TOUCH | MGEF_FLAG_TARGET | MGEF_FLAG_SPELLMAKING | MGEF_FLAG_ENCHANTING, AV_RESIST_SHOCK),
            mk_mgef(*b"REHE", MagicSchool::Restoration, 10.0, MGEF_FLAG_SELF | MGEF_FLAG_TOUCH | MGEF_FLAG_TARGET | MGEF_FLAG_SPELLMAKING, -1),
            mk_mgef(*b"SHLD", MagicSchool::Alteration, 0.45, MGEF_FLAG_SELF | MGEF_FLAG_TOUCH | MGEF_FLAG_TARGET | MGEF_FLAG_SPELLMAKING | MGEF_FLAG_ENCHANTING, -1),
            mk_mgef(*b"DSPL", MagicSchool::Mysticism, 3.6, MGEF_FLAG_SELF | MGEF_FLAG_TOUCH | MGEF_FLAG_TARGET | MGEF_FLAG_NO_DURATION | MGEF_FLAG_SPELLMAKING | MGEF_FLAG_ENCHANTING, AV_RESIST_MAGIC),
            mk_mgef(*b"INVI", MagicSchool::Illusion, 40.0, MGEF_FLAG_SELF | MGEF_FLAG_TOUCH | MGEF_FLAG_TARGET | MGEF_FLAG_NO_MAGNITUDE | MGEF_FLAG_SPELLMAKING, -1),
            mk_mgef(*b"Z001", MagicSchool::Conjuration, 13.0, MGEF_FLAG_SELF | MGEF_FLAG_NO_MAGNITUDE, -1),
            mk_mgef(*b"DGHE", MagicSchool::Destruction, 12.0, MGEF_FLAG_HOSTILE | MGEF_FLAG_DETRIMENTAL | MGEF_FLAG_SELF, AV_RESIST_POISON),
            mk_mgef(*b"FOHE", MagicSchool::Restoration, 0.6, MGEF_FLAG_SELF | MGEF_FLAG_SPELLMAKING | MGEF_FLAG_ENCHANTING, -1),
            mk_mgef(*b"BRDN", MagicSchool::Alteration, 0.2, MGEF_FLAG_HOSTILE | MGEF_FLAG_DETRIMENTAL | MGEF_FLAG_SELF | MGEF_FLAG_SPELLMAKING, -1),
        ];
        for (i, mut d) in defs.into_iter().enumerate() {
            d.form_id = FormId(0x0002_0000 + i as u32);
            data.magic_effects_by_sig.insert(d.sig, d.form_id);
            data.magic_effects.insert(d.form_id, d);
        }
        data
    }

    #[test]
    fn school_cost_curve_mastery_and_armor_effectiveness() {
        for school in MagicSchool::ALL {
            assert_eq!(MagicSchool::from_i32(school as i32), Some(school));
            assert!(school.cast_xp() > 0.0);
        }
        assert!((spell_cost_multiplier(0) - 1.4).abs() < 1e-5);
        assert!((spell_cost_multiplier(25) - 1.1).abs() < 1e-5);
        assert!((spell_cost_multiplier(50) - 0.8).abs() < 1e-5);
        assert!((spell_cost_multiplier(75) - 0.5).abs() < 1e-5);
        assert!((spell_cost_multiplier(100) - 0.2).abs() < 1e-5);

        assert!(can_cast_mastery(MasteryTier::Novice, 5));
        assert!(!can_cast_mastery(MasteryTier::Apprentice, 24));
        assert!(can_cast_mastery(MasteryTier::Apprentice, 25));
        assert!(!can_cast_mastery(MasteryTier::Master, 99));
        assert!(can_cast_mastery(MasteryTier::Master, 100));

        assert!((armor_spell_effectiveness(false, false, 0, 0) - 1.0).abs() < 1e-5);
        assert!((armor_spell_effectiveness(true, false, 0, 0) - 0.85).abs() < 1e-5);
        assert!((armor_spell_effectiveness(false, true, 0, 100) - 0.95).abs() < 1e-5);
        assert!((armor_spell_effectiveness(true, true, 50, 50) - 0.90).abs() < 1e-5);

        let data = mk_data();
        let spell = SpellDef {
            form_id: FormId(1),
            edid: "TestFireball".into(),
            name: "Fireball".into(),
            spell_type: SpellType::Spell,
            cost: 20,
            mastery: MasteryTier::Apprentice,
            flags: SPEL_FLAG_IGNORE_LOS,
            effects: vec![EffectItemDef {
                effect_sig: *b"FIDG",
                magnitude: 15,
                area: 10,
                duration: 1,
                delivery: CastDelivery::OnTarget,
                actor_value: -1,
            }],
        };

        let mut ch = OblivionCharacterState::default();
        ch.skills[OblivionSkill::Destruction.index()] = 20;
        assert!(matches!(
            cast_spell(&mut ch, &spell, &data, 0.9, true),
            Err(CastError::MasteryTooLow { required: MasteryTier::Apprentice, .. })
        ));

        ch.skills[OblivionSkill::Destruction.index()] = 50;
        ch.magicka = 50.0;
        let out = cast_spell(&mut ch, &spell, &data, 0.9, true).expect("cast should succeed");
        assert_eq!(out.school, MagicSchool::Destruction);
        assert!((out.magicka_cost - 16.0).abs() < 1e-4);
        assert!((ch.magicka - 34.0).abs() < 1e-4);
        assert!((out.xp_awarded - XP_SPELL_CAST_DESTRUCTION).abs() < 1e-5);
        assert_eq!(out.delivery_specs.len(), 1);
        assert_eq!(out.delivery_specs[0].delivery, CastDelivery::OnTarget);
        assert!((out.delivery_specs[0].projectile_speed - DEFAULT_PROJECTILE_SPEED).abs() < 1e-4);
        assert!(out.delivery_specs[0].area_radius > 200.0);
        assert!(out.delivery_specs[0].ignores_los);
    }

    #[test]
    fn active_effects_dispel_reflect_absorb_and_resist() {
        let data = mk_data();
        let fidg = data.effect_by_sig(*b"FIDG");
        let eff = EffectItemDef {
            effect_sig: *b"FIDG",
            magnitude: 100,
            area: 0,
            duration: 5,
            delivery: CastDelivery::OnTarget,
            actor_value: -1,
        };

        let mut ms = OblivionMagicState::default();
        let mut ch = OblivionCharacterState::default();
        ch.magicka = 10.0;

        // Reflect takes priority.
        ms.resists.spell_reflect = 50.0;
        let r1 = ms.apply_incoming_effect(Some(&mut ch), FormId(10), &eff, fidg, 25.0, false, 0.25, 0.9);
        assert!(matches!(r1, IncomingEffectOutcome::Reflected { reflected_magnitude } if (reflected_magnitude - 100.0).abs() < 1e-4));

        // Absorb restores Magicka.
        ms.resists.spell_absorb = 60.0;
        let r2 = ms.apply_incoming_effect(Some(&mut ch), FormId(10), &eff, fidg, 25.0, false, 0.9, 0.1);
        assert!(matches!(r2, IncomingEffectOutcome::Absorbed { magicka_restored } if (magicka_restored - 25.0).abs() < 1e-4));
        assert!((ch.magicka - 35.0).abs() < 1e-4);

        // Magic + Fire resist clamp multiplicatively: (1 - 0.5) * (1 - 0.6) = 0.2.
        ms.resists.magic = 50.0;
        ms.resists.fire = 60.0;
        let r3 = ms.apply_incoming_effect(Some(&mut ch), FormId(10), &eff, fidg, 25.0, true, 0.0, 0.0);
        assert!(matches!(r3, IncomingEffectOutcome::Applied { effective_magnitude, .. } if (effective_magnitude - 20.0).abs() < 1e-3));

        // 100% resist blocks hostile effect.
        ms.resists.fire = 150.0; // clamped to 100%
        let r4 = ms.apply_incoming_effect(Some(&mut ch), FormId(11), &eff, fidg, 25.0, true, 0.0, 0.0);
        assert_eq!(r4, IncomingEffectOutcome::Resisted);

        // Permanent effect survives Dispel; low-magnitude timed effect is removed.
        ms.add_or_refresh_effect(FormId(20), *b"SHLD", MagicSchool::Alteration, 10.0, 0.0, true, false, -1);
        ms.add_or_refresh_effect(FormId(21), *b"SHLD", MagicSchool::Alteration, 15.0, 10.0, false, false, -1);
        assert_eq!(ms.dispel(25.0, None), 2);
        assert_eq!(ms.active_effects.len(), 1);
        assert!(ms.active_effects[0].permanent);
    }

    #[test]
    fn summons_replace_and_bound_gear_expires() {
        let mut ms = OblivionMagicState::default();
        assert!(ms.summon_creature(FormId(0x100), FormId(1), 30.0).is_none());
        let replaced = ms.summon_creature(FormId(0x200), FormId(2), 10.0);
        assert_eq!(replaced.map(|s| s.creature_id), Some(FormId(0x100)));

        ms.conjure_bound_item(BoundSlot::Weapon, FormId(0x300), FormId(3), 5.0);
        assert!(ms.is_bound_item_unbreakable(FormId(0x300)));

        let r1 = ms.tick_timers(6.0);
        assert!(r1.expired_summon.is_none());
        assert_eq!(r1.expired_bound_items.len(), 1);
        assert!(!ms.is_bound_item_unbreakable(FormId(0x300)));

        let r2 = ms.tick_timers(5.0);
        assert_eq!(r2.expired_summon.map(|s| s.creature_id), Some(FormId(0x200)));
    }

    #[test]
    fn four_apparatus_alchemy_potion_vs_poison() {
        let data = mk_data();
        let mk_ingr = |id: u32, sigs: &[[u8; 4]]| IngredientDef {
            form_id: FormId(id),
            edid: format!("Ingr{id}"),
            name: format!("Ingr {id}"),
            weight: 0.1,
            value: 5,
            flags: 0,
            effects: sigs
                .iter()
                .map(|&effect_sig| EffectItemDef {
                    effect_sig,
                    magnitude: 1,
                    area: 0,
                    duration: 1,
                    delivery: CastDelivery::OnSelf,
                    actor_value: -1,
                })
                .collect(),
        };

        let i1 = mk_ingr(1, &[*b"REHE", *b"BRDN"]);
        let i2 = mk_ingr(2, &[*b"REHE", *b"BRDN"]);
        let p1 = mk_ingr(3, &[*b"DGHE"]);
        let p2 = mk_ingr(4, &[*b"DGHE"]);

        let mut ch = OblivionCharacterState::default();
        ch.skills[OblivionSkill::Alchemy.index()] = 50; // Journeyman -> 3 visible effects

        assert!(matches!(
            craft_alchemy(&mut ch, &[&i1, &i2], &ApparatusLoadout::default(), &data),
            Err(AlchemyError::MissingMortarAndPestle)
        ));

        let basic = ApparatusLoadout {
            mortar_and_pestle: Some(50.0),
            calcinator: None,
            retort: None,
            alembic: None,
        };
        let full = ApparatusLoadout {
            mortar_and_pestle: Some(50.0),
            calcinator: Some(100.0),
            retort: Some(100.0),
            alembic: Some(100.0),
        };
        let pot_basic = craft_alchemy(&mut ch, &[&i1, &i2], &basic, &data).expect("potion");
        let pot_full = craft_alchemy(&mut ch, &[&i1, &i2], &full, &data).expect("potion full");
        assert_eq!(pot_basic.kind, CraftedKind::Potion);
        assert_eq!(pot_full.kind, CraftedKind::Potion);
        let rehe_b = pot_basic.effects.iter().find(|e| e.effect_sig == *b"REHE").expect("REHE");
        let rehe_f = pot_full.effects.iter().find(|e| e.effect_sig == *b"REHE").expect("REHE");
        let brdn_b = pot_basic.effects.iter().find(|e| e.effect_sig == *b"BRDN").expect("BRDN");
        let brdn_f = pot_full.effects.iter().find(|e| e.effect_sig == *b"BRDN").expect("BRDN");
        assert!(rehe_f.magnitude > rehe_b.magnitude, "Calcinator + Retort boost REHE");
        assert!(brdn_f.magnitude < brdn_b.magnitude, "Alembic reduces negative BRDN in potion");

        let pois_basic = craft_alchemy(&mut ch, &[&p1, &p2], &basic, &data).expect("poison");
        let pois_alembic = craft_alchemy(
            &mut ch,
            &[&p1, &p2],
            &ApparatusLoadout { mortar_and_pestle: Some(50.0), alembic: Some(100.0), ..Default::default() },
            &data,
        )
        .expect("poison with alembic");
        assert_eq!(pois_basic.kind, CraftedKind::Poison);
        assert!((pois_basic.effects[0].magnitude - pois_alembic.effects[0].magnitude).abs() < 1e-4, "Alembic keeps poisons clean");
    }

    #[test]
    fn soul_trap_azuras_star_varla_and_welkynd_stones() {
        let mut gems = [
            InventorySoulGem { form_id: FormId(1), capacity: SoulLevel::Grand, soul: SoulLevel::None, is_black: false, is_reusable: false },
            InventorySoulGem { form_id: FormId(2), capacity: SoulLevel::Common, soul: SoulLevel::None, is_black: false, is_reusable: false },
            InventorySoulGem { form_id: FormId(3), capacity: SoulLevel::Grand, soul: SoulLevel::None, is_black: false, is_reusable: true },
            InventorySoulGem { form_id: FormId(4), capacity: SoulLevel::Grand, soul: SoulLevel::None, is_black: true, is_reusable: false },
        ];

        assert_eq!(capture_soul(&mut gems, SoulLevel::Common, false, false), SoulTrapResult::TargetNotSoulTrapped);
        // Picks smallest fitting gem (Common index 1).
        assert_eq!(
            capture_soul(&mut gems, SoulLevel::Common, false, true),
            SoulTrapResult::Captured { gem_index: 1, soul: SoulLevel::Common, gem_form_id: FormId(2) }
        );
        // NPC requires Black Soul Gem (index 3).
        assert_eq!(
            capture_soul(&mut gems, SoulLevel::Petty, true, true),
            SoulTrapResult::Captured { gem_index: 3, soul: SoulLevel::Grand, gem_form_id: FormId(4) }
        );
        // Recharge with Azura's Star (index 2) keeps gem reusable!
        gems[2].soul = SoulLevel::Grand;
        let out = recharge_weapon_with_gem(100.0, 2000.0, &mut gems[2]).expect("recharge");
        assert!((out.new_charge - 1700.0).abs() < 1e-3);
        assert!(!out.gem_consumed);
        assert!(gems[2].is_empty());

        // Varla Stone recharges all enchanted items.
        let mut items = [(0.0, 1000.0), (500.0, 500.0), (10.0, 200.0)];
        assert_eq!(use_varla_stone(&mut items), 2);
        assert_eq!(items[0].0, 1000.0);
        assert_eq!(items[2].0, 200.0);

        // Welkynd Stone restores full Magicka.
        let mut ch = OblivionCharacterState::default();
        ch.magicka = 5.0;
        let restored = use_welkynd_stone(&mut ch);
        assert!((ch.magicka - ch.max_magicka()).abs() < 1e-4);
        assert!(restored > 0.0);
    }

    #[test]
    fn spellmaking_enchanting_sigil_stone_scroll_and_staff() {
        let data = mk_data();
        let mut known = BTreeSet::new();
        known.insert(*b"FIDG");
        known.insert(*b"SHLD");

        let eff = EffectItemDef {
            effect_sig: *b"FIDG",
            magnitude: 10,
            area: 0,
            duration: 1,
            delivery: CastDelivery::OnTouch,
            actor_value: -1,
        };
        assert_eq!(
            create_custom_spell(false, &known, "Spark".into(), vec![eff], &data),
            Err(SpellmakingError::AltarRequired)
        );
        let custom = create_custom_spell(true, &known, "Scorch".into(), vec![eff], &data).expect("custom spell");
        assert_eq!(custom.dominant_school, MagicSchool::Destruction);
        assert!(custom.gold_cost > 0);

        // Soul Gem enchanting requires altar.
        assert_eq!(
            enchant_item(false, EnchantTarget::Weapon, &EnchantSource::SoulGem(SoulLevel::Greater), "Blade".into(), vec![eff], &data),
            Err(EnchantingError::AltarRequired)
        );
        let ench_wep = enchant_item(true, EnchantTarget::Weapon, &EnchantSource::SoulGem(SoulLevel::Grand), "Flame Blade".into(), vec![eff], &data).expect("weapon enchant");
        assert_eq!(ench_wep.enchantment_type, EnchantmentType::Weapon);
        assert!(!ench_wep.constant_effect);
        assert!(ench_wep.uses >= 1);

        // Sigil Stone works anywhere and creates constant-effect apparel.
        let ench_sigil = enchant_item(false, EnchantTarget::Apparel, &EnchantSource::SigilStone { uses: 1, effect: eff }, "Sigil Ring".into(), vec![], &data).expect("sigil enchant");
        assert!(ench_sigil.constant_effect);
        assert_eq!(ench_sigil.enchantment_type, EnchantmentType::Apparel);

        // Scroll is zero-cost and Staff consumes charge.
        let scroll = EnchantmentDef {
            form_id: FormId(50),
            edid: "ScrollFire".into(),
            enchantment_type: EnchantmentType::Scroll,
            charge_amount: 0,
            enchant_cost: 0,
            flags: 0,
            effects: vec![eff],
        };
        assert_eq!(cast_scroll(&scroll, &data, false).expect("scroll").len(), 1);

        let staff = EnchantmentDef {
            form_id: FormId(51),
            edid: "StaffFire".into(),
            enchantment_type: EnchantmentType::Staff,
            charge_amount: 1000,
            enchant_cost: 40,
            flags: 0,
            effects: vec![eff],
        };
        let mut charge = 60.0;
        assert!(cast_staff(&staff, &mut charge, &data, false).is_ok());
        assert!((charge - 20.0).abs() < 1e-4);
        assert!(matches!(
            cast_staff(&staff, &mut charge, &data, false),
            Err(CastError::InsufficientCharge { needed: 40, have: 20 })
        ));
    }

    #[test]
    #[ignore = "requires real Oblivion Data directory via NVF_OBLIVION_DATA"]
    fn decodes_real_oblivion_esm_magic_records() {
        let data_dir = std::env::var("NVF_OBLIVION_DATA")
            .expect("set NVF_OBLIVION_DATA to a directory containing Oblivion.esm");
        let esm_path = std::path::PathBuf::from(data_dir).join("Oblivion.esm");
        let plugins = vec![fnv_esm::Plugin::open(esm_path).expect("open Oblivion.esm")];
        let lo = LoadOrder::new(&plugins).expect("load Oblivion.esm");
        let magic = OblivionMagicData::load_from_load_order(&lo).expect("decode magic records");

        assert!(magic.magic_effects.len() >= 100, "got {} MGEF", magic.magic_effects.len());
        assert!(magic.spells.len() >= 1000, "got {} SPEL", magic.spells.len());
        assert!(magic.enchantments.len() >= 1000, "got {} ENCH", magic.enchantments.len());
        assert!(magic.potions.len() >= 200, "got {} ALCH", magic.potions.len());
        assert!(magic.ingredients.len() >= 150, "got {} INGR", magic.ingredients.len());
        assert!(magic.apparatus.len() >= 20, "got {} APPA", magic.apparatus.len());
        assert!(magic.soul_gems.len() >= 20, "got {} SLGM", magic.soul_gems.len());
        assert!(magic.sigil_stones.len() >= 100, "got {} SGST", magic.sigil_stones.len());

        // Verify signature index resolves real spell EFIT entries.
        let resolved_effects = magic
            .spells
            .values()
            .flat_map(|s| s.effects.iter())
            .filter(|e| magic.effect_by_sig(e.effect_sig).is_some())
            .count();
        assert!(resolved_effects > 1000, "resolved only {resolved_effects} spell effects");

        // Verify at least one real Apparatus of every type decoded cleanly.
        for ty in [
            ApparatusType::MortarAndPestle,
            ApparatusType::Alembic,
            ApparatusType::Calcinator,
            ApparatusType::Retort,
        ] {
            assert!(
                magic.apparatus.values().any(|a| a.apparatus_type == ty),
                "missing apparatus type {ty:?}"
            );
        }

        // Verify real soul gems cover Petty through Grand plus Black Soul Gem.
        assert!(magic.soul_gems.values().any(|g| g.is_black));
        for lvl in [
            SoulLevel::Petty,
            SoulLevel::Lesser,
            SoulLevel::Common,
            SoulLevel::Greater,
            SoulLevel::Grand,
        ] {
            assert!(magic.soul_gems.values().any(|g| g.capacity == lvl), "missing soul cap {lvl:?}");
        }

        eprintln!(
            "Oblivion.esm magic decoded: MGEF={} (sig_idx={}), SPEL={}, ENCH={}, ALCH={}, INGR={}, APPA={}, SLGM={}, SGST={}, resolved_spel_efit={}",
            magic.magic_effects.len(),
            magic.magic_effects_by_sig.len(),
            magic.spells.len(),
            magic.enchantments.len(),
            magic.potions.len(),
            magic.ingredients.len(),
            magic.apparatus.len(),
            magic.soul_gems.len(),
            magic.sigil_stones.len(),
            resolved_effects,
        );
    }
}
