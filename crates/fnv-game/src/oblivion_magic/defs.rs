//! TES4 magic record definitions and binary subrecord decoders
//! (`MGEF`, `SPEL`, `ENCH`, `ALCH`, `INGR`, `APPA`, `SLGM`, `SGST`).

use std::collections::BTreeMap;

use fnv_esm::raw::Record;
use fnv_esm::LoadOrder;
use fnv_sim::FormId;
use serde::{Deserialize, Serialize};

use super::{
    normalize_apparatus_quality, ApparatusType, CastDelivery, EnchantmentType, MagicSchool,
    SoulLevel, SpellType, MGEF_FLAG_DETRIMENTAL, MGEF_FLAG_HOSTILE,
    SPEL_FLAG_DISABLE_ABSORB_REFLECT, SPEL_FLAG_IGNORE_LOS, SPEL_FLAG_NO_AUTO_CALC,
};
use crate::oblivion_rpg::{DecodeError, MasteryTier};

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
