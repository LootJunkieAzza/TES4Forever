//! Oblivion (TES4) Wave 8 living-world systems.
//!
//! Covers:
//! - Verified W8.0 GMST constants, FormIDs, and official BSA VFS asset paths
//! - Leveled lists (`LVLC`, `LVLI`, `LVSP`) decoding, deterministic resolution, and 73-hour cell respawn
//! - Real `FACT` / `AIDT` hostility evaluation, essential knockout, door-crossing escort/follower AI,
//!   Radiant NPC chatter scheduling, and shop hours / trespassing checks
//! - All 21-skill use-based XP triggers, bed-to-sleep level-up session & lore quotes,
//!   all 84 skill mastery perks (`21 * 4`), and sneak-attack multipliers
//! - Stealth eye detection, pickpocketing, stolen inventory & Thieves Guild fence tiers,
//!   evidence chest preservation, and guard arrest/jail/yield flow
//! - Full horse riding & Horse Armor DLC metadata (`Bip02 Spine1` attachment — no `Rider` node exists)
//! - Interactive world: flora & Nirnroot hum tracking, Welkynd & Varla stones, Ayleid traps,
//!   moving platforms/elevators/secret doors, Acrobatics fall damage, 3D item drop descriptors,
//!   diseases, vampirism stages 1–4 & feeding, chapel altars (infamy-gated), and 9 Divines wayshrines
//!
//! Strictly gated on Oblivion (`Game::is_oblivion()` / `HeaderFormat::Tes4`) for all `&Game` /
//! `&mut Game` entry points so Fallout: New Vegas and TTW behavior is completely untouched.
//!
//! Epistemic provenance follows repository rules:
//! - `[observed: Oblivion.esm/BSA]` — read directly from official vanilla Oblivion BSAs/ESM
//! - `[documented: UESP / CS Wiki]` — cited public Elder Scrolls documentation
//! - `[design]` — NVForever engineering defaults and deterministic simulation choices

use crate::game::Game;
use crate::oblivion_rpg::{
    MasteryTier, OblivionAttribute, OblivionCharacterState, OblivionSkill, BASE_SKILL_MAX,
    MAJOR_SKILL_UPS_PER_LEVEL,
};
pub use crate::oblivion_rpg::{F_SKILL_USE_EXP, F_SKILL_USE_FACTOR};
use crate::oblivion_systems::{
    can_fast_travel, dismount_horse, is_guard_actor, mount_horse, mounted_speed_multiplier,
    own_horse, record_stolen_item, resolve_arrest, ArrestChoice, ArrestOutcome, CrimeKind,
    FastTravelBlockReason, FastTravelCheck, HorseDef,
};
use fnv_esm::raw::Record;
use fnv_esm::LoadOrder;
use fnv_sim::FormId;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

// ============================================================================
// 1. Verified Wave 8.0 Constants (GMSTs, FormIDs, VFS Paths)
// ============================================================================

/// Base sneak detection offset [observed: `Oblivion.esm` GMST `fSneakBaseValue = -25.0`].
pub const F_SNEAK_BASE_VALUE: f32 = -25.0;
/// Base boot weight penalty in sneak detection [observed: `Oblivion.esm` GMST `fSneakBootWeightBase = 14.0`].
pub const F_SNEAK_BOOT_WEIGHT_BASE: f32 = 14.0;
/// Multiplier applied to boot weight in sneak detection [observed: `Oblivion.esm` GMST `fSneakBootWeightMult = 1.0`].
pub const F_SNEAK_BOOT_WEIGHT_MULT: f32 = 1.0;
/// Light-level multiplier in sneak detection [observed: `Oblivion.esm` GMST `fSneakLightMult = 1.4`].
pub const F_SNEAK_LIGHT_MULT: f32 = 1.4;
/// Maximum sneak detection distance in game units [observed: `Oblivion.esm` GMST `fSneakMaxDistance = 1500.0`].
pub const F_SNEAK_MAX_DISTANCE: f32 = 1500.0;
/// Multiplier applied when moving quickly while sneaking [observed: `Oblivion.esm` GMST `fSneakRunningMult = 1.3`].
pub const F_SNEAK_RUNNING_MULT: f32 = 1.3;
/// Multiplier applied to Sneak skill in detection [observed: `Oblivion.esm` GMST `fSneakSkillMult = 0.5`].
pub const F_SNEAK_SKILL_MULT: f32 = 0.5;
/// Bonus lowering detection against sleeping targets [observed: `Oblivion.esm` GMST `fSneakSleepBonus = -10.0`].
pub const F_SNEAK_SLEEP_BONUS: f32 = -10.0;
/// Sound line-of-sight attenuation multiplier [observed: `Oblivion.esm` GMST `fSneakSoundLosMult = 1.0`].
pub const F_SNEAK_SOUND_LOS_MULT: f32 = 1.0;
/// Detection bonus when target is attacking [observed: `Oblivion.esm` GMST `fSneakTargetAttackBonus = 100.0`].
pub const F_SNEAK_TARGET_ATTACK_BONUS: f32 = 100.0;
/// Detection bonus when target is already in combat [observed: `Oblivion.esm` GMST `fSneakTargetInCombatBonus = 25.0`].
pub const F_SNEAK_TARGET_IN_COMBAT_BONUS: f32 = 25.0;

/// Pickpocket base chance offset [observed: `Oblivion.esm` GMST `fPickPocketActorSkillBase = 40.0`].
pub const F_PICKPOCKET_ACTOR_SKILL_BASE: f32 = 40.0;
/// Pickpocket actor Sneak multiplier [observed: `Oblivion.esm` GMST `fPickPocketActorSkillMult = 0.6`].
pub const F_PICKPOCKET_ACTOR_SKILL_MULT: f32 = 0.6;
/// Pickpocket item amount/weight penalty multiplier [observed: `Oblivion.esm` GMST `fPickPocketAmountMult = -0.1`].
pub const F_PICKPOCKET_AMOUNT_MULT: f32 = -0.1;
/// Maximum pickpocket success chance [observed: `Oblivion.esm` GMST `fPickPocketMaxChance = 85.0`].
pub const F_PICKPOCKET_MAX_CHANCE: f32 = 85.0;
/// Pickpocket target Sneak penalty multiplier [observed: `Oblivion.esm` GMST `fPickPocketTargetSkillMult = -0.6`].
pub const F_PICKPOCKET_TARGET_SKILL_MULT: f32 = -0.6;

/// Fall-damage time multiplier [observed: `Oblivion.esm` GMST `fJumpFallTimeMult = 80.0`].
pub const F_JUMP_FALL_TIME_MULT: f32 = 80.0;

/// Minimum bounty floor for violent assault crimes [observed: `Oblivion.esm` GMST `iCrimeGoldAttackMin = 500`].
pub const I_CRIME_GOLD_ATTACK_MIN: i32 = 500;
/// Bounty added for breaking out of jail [observed: `Oblivion.esm` GMST `iCrimeGoldJailBreak = 50`].
pub const I_CRIME_GOLD_JAIL_BREAK: i32 = 50;
/// Bounty added for stealing a horse [observed: `Oblivion.esm` GMST `iCrimeGoldStealHorse = 250`].
pub const I_CRIME_GOLD_STEAL_HORSE: i32 = 250;

/// Default hours before an unvisited cell respawns leveled actors and loot
/// [documented: UESP Oblivion:Respawning — `iHoursToRespawnCell` default is 73 hours].
pub const DEFAULT_HOURS_TO_RESPAWN_CELL: u32 = 73;

/// `NirnrootPlant` `FLOR` record [observed: `Oblivion.esm` `0x00066538`].
pub const FORM_NIRNROOT_PLANT: FormId = FormId(0x0006_6538);
/// `NirnrootPlantSmall` `FLOR` record [observed: `Oblivion.esm` `0x00066A26`].
pub const FORM_NIRNROOT_PLANT_SMALL: FormId = FormId(0x0006_6A26);
/// `MS39Nirnroot` ingredient `INGR` record [observed: `Oblivion.esm` `0x0004E940`].
pub const FORM_NIRNROOT_INGREDIENT: FormId = FormId(0x0004_E940);
/// `WelkyndStone` `MISC` record [observed: `Oblivion.esm` `0x00000191`].
pub const FORM_WELKYND_STONE: FormId = FormId(0x0000_0191);
/// `VarlaStone` `MISC` record [observed: `Oblivion.esm` `0x00000194`].
pub const FORM_VARLA_STONE: FormId = FormId(0x0000_0194);
/// `MQ12GreatWelkyndStone` `MISC` record [observed: `Oblivion.esm` `0x000345AF`].
pub const FORM_GREAT_WELKYND_STONE: FormId = FormId(0x0003_45AF);
/// `VampDisease` (Porphyric Hemophilia) `SPEL` [observed: `Oblivion.esm` `0x0003DB3D`].
pub const FORM_VAMP_DISEASE: FormId = FormId(0x0003_DB3D);
/// `Vampirism25` (Stage 1) `SPEL` [observed: `Oblivion.esm` `0x0003DB3A`].
pub const FORM_VAMPIRISM_25: FormId = FormId(0x0003_DB3A);
/// `Vampirism50` (Stage 2) `SPEL` [observed: `Oblivion.esm` `0x0002C2A2`].
pub const FORM_VAMPIRISM_50: FormId = FormId(0x0002_C2A2);
/// `Vampirism75` (Stage 3) `SPEL` [observed: `Oblivion.esm` `0x0002C2A4`].
pub const FORM_VAMPIRISM_75: FormId = FormId(0x0002_C2A4);
/// `Vampirism100` (Stage 4) `SPEL` [observed: `Oblivion.esm` `0x0002C2A5`].
pub const FORM_VAMPIRISM_100: FormId = FormId(0x0002_C2A5);
/// `Torch02` portable torch `LIGH` record [observed: `Oblivion.esm` `0x0002CF9F`].
pub const FORM_TORCH_02: FormId = FormId(0x0002_CF9F);
/// `AltarNine` (Blessings of the Nine) `SPEL` [observed: `Oblivion.esm` `0x00064C9D`].
pub const FORM_ALTAR_NINE_BLESSING: FormId = FormId(0x0006_4C9D);
/// `DisRockjoint` `SPEL` [observed: `Oblivion.esm` `0x00098412`].
pub const FORM_DISEASE_ROCKJOINT: FormId = FormId(0x0009_8412);
/// `DisAtaxia` `SPEL` [observed: `Oblivion.esm` `0x0009840B`].
pub const FORM_DISEASE_ATAXIA: FormId = FormId(0x0009_840B);
/// `DisBrownRot` `SPEL` [observed: `Oblivion.esm` `0x00098409`].
pub const FORM_DISEASE_BROWN_ROT: FormId = FormId(0x0009_8409);
/// `DisZombieDread` (Astral Vapors) `SPEL` [observed: `Oblivion.esm` `0x00098533`].
pub const FORM_DISEASE_ASTRAL_VAPORS: FormId = FormId(0x0009_8533);

/// Nirnroot looping hum SFX [observed: `Oblivion - Sounds.bsa`].
pub const SFX_NIRNROOT_HUM: &str = "sound\\fx\\ambient\\amb_nirnroot_lp.wav";
/// Held torch looping crackle SFX [observed: `Oblivion - Sounds.bsa`].
pub const SFX_TORCH_HELD: &str = "sound\\fx\\itm\\itm_torchheld_lp.wav";
/// Horse rider mount SFX [observed: `Oblivion - Sounds.bsa`].
pub const SFX_HORSE_MOUNT: &str = "sound\\fx\\npc\\human\\npc_human_horsemount.wav";
/// Horse rider dismount SFX [observed: `Oblivion - Sounds.bsa`].
pub const SFX_HORSE_DISMOUNT: &str = "sound\\fx\\npc\\human\\npc_human_horsedismount.wav";

/// Verified saddle attachment bone on `meshes\creatures\horse\skeleton.nif`.
/// `skeleton.nif` and all 41 other horse NIFs contain **no** `Rider` node
/// [observed: `Oblivion - Meshes.bsa` + `DLCHorseArmor.bsa` byte scan].
pub const HORSE_ATTACH_BONE: &str = "Bip02 Spine1";
/// Horse mount idle animation clip [observed: `Oblivion - Meshes.bsa`].
pub const HORSE_MOUNT_KF: &str = "meshes\\creatures\\horse\\idleanims\\horsemount.kf";
/// Horse dismount idle animation clip [observed: `Oblivion - Meshes.bsa`].
pub const HORSE_DISMOUNT_KF: &str = "meshes\\creatures\\horse\\idleanims\\horsedismount.kf";
/// Steel horse barding mesh [observed: `DLCHorseArmor.bsa`].
pub const HORSE_ARMOR_STEEL_NIF: &str = "meshes\\creatures\\horse\\armorsteel.nif";
/// Elven horse barding mesh [observed: `DLCHorseArmor.bsa`].
pub const HORSE_ARMOR_ELVEN_NIF: &str = "meshes\\creatures\\horse\\armorelven.nif";

// Deterministic PRNG helper (SplitMix64 — pure safe Rust, zero external RNG deps).
fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn find_plugin_index(rec: &Record, lo: Option<&LoadOrder>) -> Option<usize> {
    let load_order = lo?;
    for (pi, recs) in load_order.records.iter().enumerate() {
        if recs.iter().any(|&r| std::ptr::eq(r, rec)) {
            return Some(pi);
        }
    }
    None
}

fn remap_form_id(local: u32, pi: Option<usize>, lo: Option<&LoadOrder>) -> FormId {
    if let (Some(idx), Some(load_order)) = (pi, lo) {
        if let Some(global) = load_order.to_global(idx, local) {
            return FormId(global);
        }
    }
    FormId(local)
}

// ============================================================================
// 2. Leveled Lists (`LVLC`, `LVLI`, `LVSP`) & 73-Hour Respawn
// ============================================================================

/// Kind of TES4 leveled list record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LeveledListKind {
    Creature,
    Item,
    Spell,
}

impl LeveledListKind {
    pub const fn from_sig(sig: &[u8; 4]) -> Option<Self> {
        match sig {
            b"LVLC" => Some(Self::Creature),
            b"LVLI" => Some(Self::Item),
            b"LVSP" => Some(Self::Spell),
            _ => None,
        }
    }
}

/// Bitflag namespace for TES4 `LVLF` leveled list flags [observed: `schemas/oblivion/gameplay.json`].
pub struct LeveledListFlags;

impl LeveledListFlags {
    /// Calculate from all levels `<=` player's level (bit 0).
    pub const CALC_ALL_LEVELS: u8 = 0x01;
    /// Calculate separately for each item in count (bit 1).
    pub const CALC_EACH_ITEM: u8 = 0x02;
    /// Resolve all eligible entries (`LVSP` boss spell lists use `0x04` / `0x07`) (bit 2).
    pub const USE_ALL: u8 = 0x04;
}

/// Single `LVLO` entry inside a TES4 leveled list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeveledEntry {
    pub level: u16,
    pub form_id: FormId,
    pub count: u16,
}

/// Decoded TES4 `LVLC` / `LVLI` / `LVSP` definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeveledListDef {
    pub form_id: FormId,
    pub kind: LeveledListKind,
    pub chance_none: u8,
    pub flags: u8,
    pub entries: Vec<LeveledEntry>,
}

/// Decodes a TES4 `LVLC`, `LVLI`, or `LVSP` record with an explicit plugin index (O(1)).
///
/// Supports both 8-byte (`u16 level, u16 unused, u32 form_id`) and 12-byte
/// (`u16 level, u16 unused, u32 form_id, u16 count, u16 unused2`) `LVLO` payloads
/// [observed: `schemas/oblivion/gameplay.json`].
/// Prefer this over [`decode_leveled_list`] when batch-decoding full load orders.
pub fn decode_leveled_list_with_plugin_index(
    rec: &Record,
    lo: Option<&LoadOrder>,
    pi: Option<usize>,
) -> Option<LeveledListDef> {
    let kind = LeveledListKind::from_sig(&rec.header.sig)?;
    let form_id = remap_form_id(rec.header.form_id, pi, lo);
    let mut chance_none = 0u8;
    let mut flags = 0u8;
    let mut entries = Vec::new();

    rec.visit_subrecords(|sig, data| match sig {
        b"LVLD" => {
            if let Some(&b) = data.first() {
                chance_none = b.min(100);
            }
        }
        b"LVLF" => {
            if let Some(&b) = data.first() {
                flags = b;
            }
        }
        b"LVLO" if data.len() >= 8 => {
            let level = if kind == LeveledListKind::Spell {
                // `LVSP.LVLO.level` is signed `i16` in Oblivion [observed: schemas/oblivion/gameplay.json].
                i16::from_le_bytes([data[0], data[1]]).max(0) as u16
            } else {
                u16::from_le_bytes([data[0], data[1]])
            };
            let raw_fid = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
            let count = if data.len() >= 10 {
                u16::from_le_bytes([data[8], data[9]]).max(1)
            } else {
                1
            };
            if raw_fid != 0 {
                entries.push(LeveledEntry {
                    level,
                    form_id: remap_form_id(raw_fid, pi, lo),
                    count,
                });
            }
        }
        _ => {}
    })
    .ok()?;

    Some(LeveledListDef {
        form_id,
        kind,
        chance_none,
        flags,
        entries,
    })
}

/// Decodes a TES4 `LVLC`, `LVLI`, or `LVSP` record.
///
/// Scans `lo.records` to locate the plugin index; for batch decoding prefer
/// [`decode_leveled_list_with_plugin_index`] to avoid O(N) scans.
pub fn decode_leveled_list(rec: &Record, lo: Option<&LoadOrder>) -> Option<LeveledListDef> {
    let pi = find_plugin_index(rec, lo);
    decode_leveled_list_with_plugin_index(rec, lo, pi)
}

/// Deterministically resolves a TES4 leveled list for `player_level` using SplitMix64.
///
/// Respects `chance_none`, `CALC_ALL_LEVELS` (pool all `<= player_level` instead of only the
/// highest matching level tier), `USE_ALL` (return every eligible entry), and `CALC_EACH_ITEM`.
pub fn resolve_leveled_list(def: &LeveledListDef, player_level: u16, seed: u64) -> Vec<(FormId, u16)> {
    if def.entries.is_empty() || def.chance_none >= 100 {
        return Vec::new();
    }

    let mut rng = seed ^ u64::from(def.form_id.0) ^ (u64::from(player_level) << 32);
    if def.chance_none > 0 {
        let roll = (splitmix64(&mut rng) % 100) as u8;
        if roll < def.chance_none {
            return Vec::new();
        }
    }

    let eligible: Vec<&LeveledEntry> = def
        .entries
        .iter()
        .filter(|e| e.level <= player_level)
        .collect();
    if eligible.is_empty() {
        return Vec::new();
    }

    let pool: Vec<&LeveledEntry> = if (def.flags & LeveledListFlags::CALC_ALL_LEVELS) != 0 {
        eligible
    } else {
        let max_level = eligible.iter().map(|e| e.level).max().unwrap_or(0);
        eligible.into_iter().filter(|e| e.level == max_level).collect()
    };

    if (def.flags & LeveledListFlags::USE_ALL) != 0 {
        return pool.into_iter().map(|e| (e.form_id, e.count.max(1))).collect();
    }

    if (def.flags & LeveledListFlags::CALC_EACH_ITEM) != 0 {
        let mut out = Vec::new();
        let draw_count = pool.len().min(u16::MAX as usize).max(1);
        for _ in 0..draw_count {
            let pick = pool[(splitmix64(&mut rng) as usize) % pool.len()];
            out.push((pick.form_id, pick.count.max(1)));
        }
        return out;
    }

    let pick = pool[(splitmix64(&mut rng) as usize) % pool.len()];
    vec![(pick.form_id, pick.count.max(1))]
}

/// Tracks per-cell last-visited / cleared game hours for Oblivion's 73-hour cell respawn rule
/// [documented: UESP Oblivion:Respawning].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CellRespawnTracker {
    last_visited_hour: BTreeMap<FormId, f64>,
    cleared_cells: BTreeSet<FormId>,
}

impl CellRespawnTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records that the player visited `cell_id` at `current_hour`.
    pub fn mark_visited(&mut self, cell_id: FormId, current_hour: f64) {
        if current_hour.is_finite() {
            self.last_visited_hour.insert(cell_id, current_hour);
        }
    }

    /// Marks `cell_id` as cleared at `current_hour`.
    pub fn mark_cleared(&mut self, cell_id: FormId, current_hour: f64) {
        self.cleared_cells.insert(cell_id);
        self.mark_visited(cell_id, current_hour);
    }

    pub fn last_visited(&self, cell_id: FormId) -> Option<f64> {
        self.last_visited_hour.get(&cell_id).copied()
    }

    pub fn is_cleared(&self, cell_id: FormId) -> bool {
        self.cleared_cells.contains(&cell_id)
    }

    /// Returns `true` when at least `respawn_hours` (default [`DEFAULT_HOURS_TO_RESPAWN_CELL`] = 73)
    /// have elapsed since `cell_id` was last visited.
    pub fn should_respawn(&self, cell_id: FormId, current_hour: f64, respawn_hours: f64) -> bool {
        let Some(&last) = self.last_visited_hour.get(&cell_id) else {
            return false;
        };
        if !current_hour.is_finite() || !respawn_hours.is_finite() {
            return false;
        }
        (current_hour - last) >= respawn_hours.max(0.0)
    }

    /// Clears the respawned flag for `cell_id` and resets its visit timestamp.
    pub fn mark_respawned(&mut self, cell_id: FormId, current_hour: f64) {
        self.cleared_cells.remove(&cell_id);
        self.mark_visited(cell_id, current_hour);
    }
}

// ============================================================================
// 3. `FACT` / `AIDT` Hostility, Essential Knockout, Escort AI, Chatter & Shops
// ============================================================================

/// Inter-faction modifier from TES4 `FACT.XNAM` (8 bytes: `FormID, i32 modifier`)
/// [observed: `schemas/oblivion/gameplay.json`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactionReaction {
    pub target_faction: FormId,
    pub modifier: i32,
}

/// Decoded TES4 `FACT` record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactionDef {
    pub form_id: FormId,
    pub flags: u8,
    pub reactions: Vec<FactionReaction>,
}

/// Decoded TES4 `AIDT` (12 bytes) AI parameters [observed: `schemas/oblivion/gameplay.json`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiData {
    pub aggression: u8,
    pub confidence: u8,
    pub energy_level: u8,
    pub responsibility: u8,
    pub buys_flags: u32,
    pub teaches: Option<u8>,
    pub max_training: u8,
}

/// Decodes a TES4 `FACT` record (`DATA` flags byte and all `XNAM` relation entries) with an
/// explicit plugin index (O(1)). Prefer this over [`decode_faction`] for batch decoding.
pub fn decode_faction_with_plugin_index(
    rec: &Record,
    lo: Option<&LoadOrder>,
    pi: Option<usize>,
) -> Option<FactionDef> {
    if &rec.header.sig != b"FACT" {
        return None;
    }
    let form_id = remap_form_id(rec.header.form_id, pi, lo);
    let mut flags = 0u8;
    let mut reactions = Vec::new();

    rec.visit_subrecords(|sig, data| match sig {
        b"DATA" => {
            if let Some(&b) = data.first() {
                flags = b;
            }
        }
        b"XNAM" if data.len() >= 8 => {
            let raw_target = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
            let modifier = i32::from_le_bytes([data[4], data[5], data[6], data[7]]);
            if raw_target != 0 {
                reactions.push(FactionReaction {
                    target_faction: remap_form_id(raw_target, pi, lo),
                    modifier,
                });
            }
        }
        _ => {}
    })
    .ok()?;

    Some(FactionDef {
        form_id,
        flags,
        reactions,
    })
}

/// Decodes a TES4 `FACT` record (`DATA` flags byte and all `XNAM` relation entries).
///
/// Scans `lo.records` to locate the plugin index; for batch decoding prefer
/// [`decode_faction_with_plugin_index`] to avoid O(N) scans.
pub fn decode_faction(rec: &Record, lo: Option<&LoadOrder>) -> Option<FactionDef> {
    let pi = find_plugin_index(rec, lo);
    decode_faction_with_plugin_index(rec, lo, pi)
}

/// Decodes a 12-byte TES4 `AIDT` payload (`aggression, confidence, energy, responsibility,
/// buys_flags: u32, teaches: u8, max_training: u8, pad: u16`).
pub fn decode_aidt(payload: &[u8]) -> Option<AiData> {
    if payload.len() < 12 {
        return None;
    }
    let teaches_raw = payload[8];
    Some(AiData {
        aggression: payload[0],
        confidence: payload[1],
        energy_level: payload[2],
        responsibility: payload[3],
        buys_flags: u32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]),
        teaches: (teaches_raw != 0xFF).then_some(teaches_raw),
        max_training: payload[9],
    })
}

/// Resulting AI combat stance evaluated purely from `AIDT`, `FACT.XNAM`, disposition, and crime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HostilityVerdict {
    Friendly,
    Neutral,
    Hostile,
    Flee,
}

/// Evaluates Oblivion NPC/creature hostility from real `AIDT` stats and `FACT.XNAM` relations
/// — **zero** editor-ID or display-name keyword matching!
///
/// Rules follow the Construction Set Wiki aggression/disposition check:
/// - Effective aggression = `actor_ai.aggression + faction_hostility_pressure`
/// - Provoked actors or guards encountering a bountied criminal react immediately
/// - Low confidence combined with low HP ratio yields [`HostilityVerdict::Flee`]
///
/// [documented: CS Wiki Oblivion:Aggression; UESP Oblivion:Disposition].
#[allow(clippy::too_many_arguments)]
pub fn evaluate_hostility(
    actor_ai: &AiData,
    actor_factions: &[FactionDef],
    target_factions: &[FormId],
    disposition: i32,
    player_bounty: i32,
    is_guard: bool,
    provoked: bool,
    current_hp_ratio: f32,
) -> HostilityVerdict {
    let mut best_faction_mod: i32 = 0;
    let mut saw_relation = false;
    for fac in actor_factions {
        for rel in &fac.reactions {
            if target_factions.contains(&rel.target_faction)
                && (!saw_relation || rel.modifier < best_faction_mod)
            {
                best_faction_mod = rel.modifier;
                saw_relation = true;
            }
        }
    }

    let wants_fight = provoked
        || (is_guard && player_bounty >= I_CRIME_GOLD_ATTACK_MIN)
        || (saw_relation && best_faction_mod <= -25)
        || i32::from(actor_ai.aggression) > disposition.clamp(0, 100) + 5;

    if !wants_fight {
        // Guard against negative aggression thresholds: high disposition or allied faction -> Friendly.
        if (saw_relation && best_faction_mod >= 25) || disposition >= 65 {
            return HostilityVerdict::Friendly;
        }
        return HostilityVerdict::Neutral;
    }

    // Confidence check: cowardly actors flee when injured or at 0 confidence [documented: CS Wiki].
    let hp = if current_hp_ratio.is_finite() {
        current_hp_ratio.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let flee_threshold = (1.0 - f32::from(actor_ai.confidence.min(100)) / 100.0).clamp(0.0, 1.0);
    if actor_ai.confidence == 0 || (actor_ai.confidence < 100 && hp < flee_threshold) {
        return HostilityVerdict::Flee;
    }

    HostilityVerdict::Hostile
}

/// Essential NPC knockout state (never dies; recovers after unconscious timer).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum EssentialNpcState {
    Conscious,
    Unconscious { remaining_secs: f32 },
}

/// Applies damage to an essential NPC. When `hp - damage <= 0.0`, clamps HP to `1.0` and
/// transitions to [`EssentialNpcState::Unconscious`] for `knockout_secs`
/// [documented: UESP Oblivion:Essential_NPCs].
pub fn damage_essential_npc(
    state: &mut EssentialNpcState,
    current_hp: f32,
    damage: f32,
    knockout_secs: f32,
) -> f32 {
    if damage <= 0.0 {
        return current_hp;
    }
    let next_hp = current_hp - damage;
    if next_hp <= 0.0 {
        *state = EssentialNpcState::Unconscious {
            remaining_secs: knockout_secs.max(1.0),
        };
        1.0
    } else {
        next_hp
    }
}

/// Advances an essential NPC's unconscious countdown; returns `true` on the tick they wake up.
pub fn tick_essential_knockout(state: &mut EssentialNpcState, dt_secs: f32) -> bool {
    if dt_secs <= 0.0 {
        return false;
    }
    match state {
        EssentialNpcState::Conscious => false,
        EssentialNpcState::Unconscious { remaining_secs } => {
            *remaining_secs -= dt_secs;
            if *remaining_secs <= 0.0 {
                *state = EssentialNpcState::Conscious;
                true
            } else {
                false
            }
        }
    }
}

/// Escort / follower AI transition state across load doors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EscortFollowerState {
    Following,
    Waiting,
    FollowingThroughDoor { target_cell: u32 },
}

/// Updates an escort/follower when the player traverses a load door.
/// Waiting followers stay behind; following actors transition to
/// [`EscortFollowerState::FollowingThroughDoor`] and snap to `new_cell` once arrived [design].
pub fn update_escort_across_door(
    state: &mut EscortFollowerState,
    player_cell: u32,
    follower_cell: u32,
    arrived: bool,
) -> bool {
    match *state {
        EscortFollowerState::Waiting => false,
        EscortFollowerState::Following => {
            if player_cell != follower_cell {
                *state = EscortFollowerState::FollowingThroughDoor {
                    target_cell: player_cell,
                };
                true
            } else {
                false
            }
        }
        EscortFollowerState::FollowingThroughDoor { target_cell } => {
            if arrived || follower_cell == target_cell {
                *state = EscortFollowerState::Following;
                true
            } else if player_cell != target_cell {
                *state = EscortFollowerState::FollowingThroughDoor {
                    target_cell: player_cell,
                };
                true
            } else {
                false
            }
        }
    }
}

/// Cooldown-based Radiant NPC-to-NPC ambient chatter scheduler [design].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatterScheduler {
    pub cooldown_secs: f32,
    elapsed_since_last: f32,
    last_topic_index: Option<usize>,
}

impl ChatterScheduler {
    pub fn new(cooldown_secs: f32) -> Self {
        Self {
            cooldown_secs: cooldown_secs.max(1.0),
            elapsed_since_last: cooldown_secs.max(1.0),
            last_topic_index: None,
        }
    }

    /// Ticks elapsed time and selects a deterministic non-repeating topic when off cooldown.
    pub fn tick<'a>(&mut self, dt_secs: f32, topics: &'a [&'a str], seed: u64) -> Option<&'a str> {
        if dt_secs > 0.0 {
            self.elapsed_since_last += dt_secs;
        }
        if topics.is_empty() || self.elapsed_since_last < self.cooldown_secs {
            return None;
        }
        self.elapsed_since_last = 0.0;
        let mut rng = seed ^ (self.last_topic_index.unwrap_or(0) as u64).wrapping_mul(31);
        let mut idx = (splitmix64(&mut rng) as usize) % topics.len();
        if topics.len() > 1 && self.last_topic_index == Some(idx) {
            idx = (idx + 1) % topics.len();
        }
        self.last_topic_index = Some(idx);
        topics.get(idx).copied()
    }
}

/// Oblivion shop opening hours and trespassing rule (default `8:00..=20:00`)
/// [documented: UESP Oblivion:Merchants].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShopHours {
    pub open_hour: f32,
    pub close_hour: f32,
}

impl Default for ShopHours {
    fn default() -> Self {
        Self {
            open_hour: 8.0,
            close_hour: 20.0,
        }
    }
}

impl ShopHours {
    pub fn is_open(&self, hour: f32) -> bool {
        let h = hour.rem_euclid(24.0);
        if self.open_hour <= self.close_hour {
            h >= self.open_hour && h <= self.close_hour
        } else {
            // Overnight business (e.g., taverns open 18:00..=04:00).
            h >= self.open_hour || h <= self.close_hour
        }
    }

    pub fn is_trespassing(&self, hour: f32, inside_shop: bool, has_permission: bool) -> bool {
        inside_shop && !has_permission && !self.is_open(hour)
    }
}

// ============================================================================
// 4. 21-Skill Use-Based XP, Level-Up Lore Quotes & All 84 Mastery Perks
// ============================================================================

/// Use-based XP triggers covering all 21 Oblivion skills.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SkillUseEvent {
    BladeHit,
    BluntHit,
    HandToHandHit,
    BowHit,
    BlockSuccess,
    HeavyArmorHit,
    LightArmorHit,
    ArmorerRepair,
    AthleticsRunTick,
    AthleticsSwimTick,
    AcrobaticsJump,
    AcrobaticsFall,
    DestructionHit,
    RestorationCast,
    AlterationCast,
    ConjurationCast,
    IllusionCast,
    MysticismCast,
    AlchemyCraft,
    MercantileTrade,
    SecurityPickSuccess,
    SecurityBreak,
    SneakAvoidTick,
    SneakPickpocket,
    SpeechcraftPersuade,
}

/// Maps each [`SkillUseEvent`] to `(OblivionSkill, base_xp)`
/// [documented: UESP Oblivion:Increasing_Skills].
pub const fn skill_use_xp(event: SkillUseEvent) -> (OblivionSkill, f32) {
    match event {
        SkillUseEvent::BladeHit => (OblivionSkill::Blade, 0.5),
        SkillUseEvent::BluntHit => (OblivionSkill::Blunt, 0.5),
        SkillUseEvent::HandToHandHit => (OblivionSkill::HandToHand, 0.6),
        SkillUseEvent::BowHit => (OblivionSkill::Marksman, 0.8),
        SkillUseEvent::BlockSuccess => (OblivionSkill::Block, 0.5),
        SkillUseEvent::HeavyArmorHit => (OblivionSkill::HeavyArmor, 0.5),
        SkillUseEvent::LightArmorHit => (OblivionSkill::LightArmor, 0.5),
        SkillUseEvent::ArmorerRepair => (OblivionSkill::Armorer, 1.5),
        SkillUseEvent::AthleticsRunTick => (OblivionSkill::Athletics, 0.03),
        SkillUseEvent::AthleticsSwimTick => (OblivionSkill::Athletics, 0.04),
        SkillUseEvent::AcrobaticsJump => (OblivionSkill::Acrobatics, 0.3),
        SkillUseEvent::AcrobaticsFall => (OblivionSkill::Acrobatics, 3.0),
        SkillUseEvent::DestructionHit => (OblivionSkill::Destruction, 1.2),
        SkillUseEvent::RestorationCast => (OblivionSkill::Restoration, 0.6),
        SkillUseEvent::AlterationCast => (OblivionSkill::Alteration, 1.0),
        SkillUseEvent::ConjurationCast => (OblivionSkill::Conjuration, 1.0),
        SkillUseEvent::IllusionCast => (OblivionSkill::Illusion, 1.0),
        SkillUseEvent::MysticismCast => (OblivionSkill::Mysticism, 1.0),
        SkillUseEvent::AlchemyCraft => (OblivionSkill::Alchemy, 5.0),
        SkillUseEvent::MercantileTrade => (OblivionSkill::Mercantile, 0.4),
        SkillUseEvent::SecurityPickSuccess => (OblivionSkill::Security, 1.5),
        SkillUseEvent::SecurityBreak => (OblivionSkill::Security, 0.5),
        SkillUseEvent::SneakAvoidTick => (OblivionSkill::Sneak, 0.75),
        SkillUseEvent::SneakPickpocket => (OblivionSkill::Sneak, 2.0),
        SkillUseEvent::SpeechcraftPersuade => (OblivionSkill::Speechcraft, 2.4),
    }
}

/// Applies one use-based skill XP event to `state`, returning `(skill, levels_gained)`.
pub fn apply_skill_use_event(
    state: &mut OblivionCharacterState,
    event: SkillUseEvent,
) -> (OblivionSkill, u8) {
    let (skill, xp) = skill_use_xp(event);
    let gained = state.add_skill_xp(skill, xp);
    (skill, gained)
}

/// Authentic Oblivion level-up reflection quotes for levels `2..=20` and `21+`
/// [documented: UESP Oblivion:Leveling].
pub const fn level_up_lore_quote(new_level: u32) -> &'static str {
    match new_level {
        0 | 1 => "Your journey in Cyrodiil begins.",
        2 => "You realize that all your life you have been coasting along as if you were in a dream. Suddenly, facing the trials of the last few days, you have come alive.",
        3 => "You realize that you are catching on to the secret of success. It's just a matter of concentration.",
        4 => "It's all suddenly obvious to you. You just have to concentrate. All the energy and time you've wasted -- it's a sin. But without the experience you've gained, taking risks, taking responsibility for failure, how could you have understood?",
        5 => "Everything you do is just a bit easier, more instinctive, more satisfying. It is as though you had suddenly developed keen senses and instincts.",
        6 => "You sense yourself more aware, more open to new ideas. You've learned a lot about Cyrodiil. It's hard to believe how ignorant you were -- but now you have so much more to learn.",
        7 => "You resolve to continue pushing yourself. Perhaps there's more to you than you thought.",
        8 => "The secret does seem to be hard work, yes, but it's also a kind of blind passion, an inspiration.",
        9 => "So that's how it works. You plod along, putting one foot before the other, look up, and suddenly, there you are. Right where you wanted to be all along.",
        10 => "You woke today with a new sense of purpose. You're no longer afraid of failure. Failure is just an opportunity to learn something new.",
        11 => "Being smart doesn't hurt. And a little luck now and then is nice. But the key is patience and hard work. And when it pays off, it's SWEET!",
        12 => "You can't believe how easy it is. You just have to go -- a little crazy. And then, suddenly, it all makes sense, and everything you do turns to gold.",
        13 => "It's the most amazing thing. Yesterday it was hard, and today it is easy. Just a good night's sleep, and yesterday's mysteries are today's masteries.",
        14 => "Today you wake up, full of energy and ideas, and you know, somehow, that overnight everything has changed. What a difference a day makes.",
        15 => "Today you suddenly realized the life you've been living, the punishment your body has taken -- there are limits to what the body can do, and perhaps you have reached them. You've wondered if it's time to slow down, take it easy. But you're not ready to give up yet.",
        16 => "You've been trying too hard, thinking too much. Relax. Trust your instincts. Just be yourself. Do the little things, and the big things take care of themselves.",
        17 => "Life isn't over. You can still get smarter, or cleverer, or more experienced, or meaner -- but your body and soul just aren't going to get any younger.",
        18 => "The challenge now is to stay at the peak as long as you can. You may be as strong today as any mortal who has ever walked the earth, but there's always someone younger, a new challenger.",
        19 => "You're really good. Maybe the best. And that's why it's so hard to get better. But you just keep trying, because that's the way you are.",
        20 => "You'll never be better than you are today. If you are lucky, by superhuman effort, you can avoid slipping backwards for a while. But sooner or later, you're going to lose a step, or drop a beat, or miss a detail -- and you'll be gone forever.",
        _ => "The results of hard work and dedication always look like luck to saps. But you know you've earned every ounce of your success.",
    }
}

/// Errors produced by [`SleepLevelUpSession`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SleepLevelUpError {
    NotABed,
    EnemiesNearby,
    InvalidHours,
    NotReadyToLevelUp { current: u32, needed: u32 },
    DuplicateAttribute(OblivionAttribute),
}

/// Bed -> Sleep -> Level-Up flow tracking readiness, quote, and 3-attribute selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SleepLevelUpSession {
    pub hours_slept: u32,
    pub ready_to_level_up: bool,
    pub pending_new_level: u32,
    #[serde(skip_deserializing, default)]
    pub quote: &'static str,
    pub attribute_multipliers: [u8; 8],
}

impl SleepLevelUpSession {
    /// Begins a sleep attempt at a bed and checks level-up eligibility.
    pub fn begin_sleep(
        state: &mut OblivionCharacterState,
        is_bed: bool,
        enemies_nearby: bool,
        hours: u32,
    ) -> Result<Self, SleepLevelUpError> {
        if !is_bed {
            return Err(SleepLevelUpError::NotABed);
        }
        if enemies_nearby {
            return Err(SleepLevelUpError::EnemiesNearby);
        }
        if hours == 0 {
            return Err(SleepLevelUpError::InvalidHours);
        }
        // Full pool recovery on bed sleep [documented: UESP Oblivion:Sleeping].
        state.health = state.max_health;
        state.magicka = state.max_magicka();
        state.fatigue = state.max_fatigue();

        let ready = state.can_level_up();
        let pending_new_level = if ready {
            state.level.saturating_add(1)
        } else {
            state.level
        };
        let quote = if ready {
            level_up_lore_quote(pending_new_level)
        } else {
            ""
        };
        Ok(Self {
            hours_slept: hours,
            ready_to_level_up: ready,
            pending_new_level,
            quote,
            attribute_multipliers: state.attribute_multipliers(),
        })
    }

    /// Commits the player's 3 distinct attribute selections using
    /// [`OblivionCharacterState::apply_level_up`].
    pub fn commit(
        &self,
        state: &mut OblivionCharacterState,
        chosen: [OblivionAttribute; 3],
    ) -> Result<u32, SleepLevelUpError> {
        if !self.ready_to_level_up || !state.can_level_up() {
            return Err(SleepLevelUpError::NotReadyToLevelUp {
                current: state.major_skill_ups_since_level,
                needed: MAJOR_SKILL_UPS_PER_LEVEL,
            });
        }
        match state.apply_level_up(chosen) {
            Ok(res) => Ok(res.new_level),
            Err(crate::oblivion_rpg::LevelUpError::NotReady { major_skill_ups }) => {
                Err(SleepLevelUpError::NotReadyToLevelUp {
                    current: major_skill_ups,
                    needed: MAJOR_SKILL_UPS_PER_LEVEL,
                })
            }
            Err(crate::oblivion_rpg::LevelUpError::DuplicateAttribute(attr)) => {
                Err(SleepLevelUpError::DuplicateAttribute(attr))
            }
        }
    }
}

/// One of Oblivion's 84 skill mastery perks (`21 skills * 4 tiers: Apprentice..=Master`)
/// [documented: UESP Oblivion:Skills].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MasteryPerk {
    pub skill: OblivionSkill,
    pub tier: MasteryTier,
    #[serde(skip_deserializing, default)]
    pub title: &'static str,
    #[serde(skip_deserializing, default)]
    pub summary: &'static str,
    pub effect_mult: f32,
}

/// Complete table of all 84 Oblivion skill mastery perks (21 skills × 4 tiers).
pub const MASTERY_PERKS: [MasteryPerk; 84] = [
    // Armorer (12)
    MasteryPerk { skill: OblivionSkill::Armorer, tier: MasteryTier::Apprentice, title: "Apprentice Armorer", summary: "Repair hammers break half as often.", effect_mult: 0.5 },
    MasteryPerk { skill: OblivionSkill::Armorer, tier: MasteryTier::Journeyman, title: "Journeyman Armorer", summary: "Repair magical weapons and armor.", effect_mult: 1.0 },
    MasteryPerk { skill: OblivionSkill::Armorer, tier: MasteryTier::Expert, title: "Expert Armorer", summary: "Repair gear up to 125% durability.", effect_mult: 1.25 },
    MasteryPerk { skill: OblivionSkill::Armorer, tier: MasteryTier::Master, title: "Master Armorer", summary: "Repair hammers never break.", effect_mult: 0.0 },
    // Athletics (13)
    MasteryPerk { skill: OblivionSkill::Athletics, tier: MasteryTier::Apprentice, title: "Apprentice Athletics", summary: "Fatigue regenerates 25% faster while running.", effect_mult: 1.25 },
    MasteryPerk { skill: OblivionSkill::Athletics, tier: MasteryTier::Journeyman, title: "Journeyman Athletics", summary: "Fatigue regenerates 50% faster while running.", effect_mult: 1.5 },
    MasteryPerk { skill: OblivionSkill::Athletics, tier: MasteryTier::Expert, title: "Expert Athletics", summary: "Fatigue regenerates 75% faster while running.", effect_mult: 1.75 },
    MasteryPerk { skill: OblivionSkill::Athletics, tier: MasteryTier::Master, title: "Master Athletics", summary: "Running drains no Fatigue.", effect_mult: 0.0 },
    // Blade (14)
    MasteryPerk { skill: OblivionSkill::Blade, tier: MasteryTier::Apprentice, title: "Apprentice Blade", summary: "Standing power attack unlocked.", effect_mult: 2.5 },
    MasteryPerk { skill: OblivionSkill::Blade, tier: MasteryTier::Journeyman, title: "Journeyman Blade", summary: "Directional disarming power attacks unlocked.", effect_mult: 3.0 },
    MasteryPerk { skill: OblivionSkill::Blade, tier: MasteryTier::Expert, title: "Expert Blade", summary: "Knockdown backward power attack unlocked.", effect_mult: 3.0 },
    MasteryPerk { skill: OblivionSkill::Blade, tier: MasteryTier::Master, title: "Master Blade", summary: "Paralyzing power attack unlocked.", effect_mult: 3.5 },
    // Block (15)
    MasteryPerk { skill: OblivionSkill::Block, tier: MasteryTier::Apprentice, title: "Apprentice Block", summary: "Blocking drains no Fatigue.", effect_mult: 0.0 },
    MasteryPerk { skill: OblivionSkill::Block, tier: MasteryTier::Journeyman, title: "Journeyman Block", summary: "Shield/weapon suffers no damage while blocking.", effect_mult: 0.0 },
    MasteryPerk { skill: OblivionSkill::Block, tier: MasteryTier::Expert, title: "Expert Block", summary: "Shield bash counter-attack unlocked.", effect_mult: 1.5 },
    MasteryPerk { skill: OblivionSkill::Block, tier: MasteryTier::Master, title: "Master Block", summary: "Disarm chance when blocking attacks.", effect_mult: 0.25 },
    // Blunt (16)
    MasteryPerk { skill: OblivionSkill::Blunt, tier: MasteryTier::Apprentice, title: "Apprentice Blunt", summary: "Standing power attack unlocked.", effect_mult: 2.5 },
    MasteryPerk { skill: OblivionSkill::Blunt, tier: MasteryTier::Journeyman, title: "Journeyman Blunt", summary: "Directional disarming power attacks unlocked.", effect_mult: 3.0 },
    MasteryPerk { skill: OblivionSkill::Blunt, tier: MasteryTier::Expert, title: "Expert Blunt", summary: "Silence/knockdown power attack unlocked.", effect_mult: 3.0 },
    MasteryPerk { skill: OblivionSkill::Blunt, tier: MasteryTier::Master, title: "Master Blunt", summary: "Paralyzing power attack unlocked.", effect_mult: 3.5 },
    // Hand to Hand (17)
    MasteryPerk { skill: OblivionSkill::HandToHand, tier: MasteryTier::Apprentice, title: "Apprentice Hand to Hand", summary: "Standing power attack unlocked.", effect_mult: 2.5 },
    MasteryPerk { skill: OblivionSkill::HandToHand, tier: MasteryTier::Journeyman, title: "Journeyman Hand to Hand", summary: "Block disarms armed foes and hurts Fatigue.", effect_mult: 1.25 },
    MasteryPerk { skill: OblivionSkill::HandToHand, tier: MasteryTier::Expert, title: "Expert Hand to Hand", summary: "Power attack disarms and staggers.", effect_mult: 3.0 },
    MasteryPerk { skill: OblivionSkill::HandToHand, tier: MasteryTier::Master, title: "Master Hand to Hand", summary: "Paralyzing unarmed power attack unlocked.", effect_mult: 3.5 },
    // Heavy Armor (18)
    MasteryPerk { skill: OblivionSkill::HeavyArmor, tier: MasteryTier::Apprentice, title: "Apprentice Heavy Armor", summary: "Heavy armor degrades slower.", effect_mult: 0.75 },
    MasteryPerk { skill: OblivionSkill::HeavyArmor, tier: MasteryTier::Journeyman, title: "Journeyman Heavy Armor", summary: "Heavy armor degrades at half rate.", effect_mult: 0.5 },
    MasteryPerk { skill: OblivionSkill::HeavyArmor, tier: MasteryTier::Expert, title: "Expert Heavy Armor", summary: "Equipped heavy armor weighs half as much.", effect_mult: 0.5 },
    MasteryPerk { skill: OblivionSkill::HeavyArmor, tier: MasteryTier::Master, title: "Master Heavy Armor", summary: "Equipped heavy armor weighs nothing.", effect_mult: 0.0 },
    // Alchemy (19)
    MasteryPerk { skill: OblivionSkill::Alchemy, tier: MasteryTier::Apprentice, title: "Apprentice Alchemy", summary: "Reveals second ingredient effect.", effect_mult: 2.0 },
    MasteryPerk { skill: OblivionSkill::Alchemy, tier: MasteryTier::Journeyman, title: "Journeyman Alchemy", summary: "Reveals third ingredient effect.", effect_mult: 3.0 },
    MasteryPerk { skill: OblivionSkill::Alchemy, tier: MasteryTier::Expert, title: "Expert Alchemy", summary: "Reveals all four ingredient effects.", effect_mult: 4.0 },
    MasteryPerk { skill: OblivionSkill::Alchemy, tier: MasteryTier::Master, title: "Master Alchemy", summary: "Craft single-ingredient potions.", effect_mult: 1.0 },
    // Alteration (20)
    MasteryPerk { skill: OblivionSkill::Alteration, tier: MasteryTier::Apprentice, title: "Apprentice Alteration", summary: "Cast Apprentice Alteration spells.", effect_mult: 25.0 },
    MasteryPerk { skill: OblivionSkill::Alteration, tier: MasteryTier::Journeyman, title: "Journeyman Alteration", summary: "Cast Journeyman Alteration spells.", effect_mult: 50.0 },
    MasteryPerk { skill: OblivionSkill::Alteration, tier: MasteryTier::Expert, title: "Expert Alteration", summary: "Cast Expert Alteration spells.", effect_mult: 75.0 },
    MasteryPerk { skill: OblivionSkill::Alteration, tier: MasteryTier::Master, title: "Master Alteration", summary: "Cast Master Alteration spells.", effect_mult: 100.0 },
    // Conjuration (21)
    MasteryPerk { skill: OblivionSkill::Conjuration, tier: MasteryTier::Apprentice, title: "Apprentice Conjuration", summary: "Cast Apprentice Conjuration spells.", effect_mult: 25.0 },
    MasteryPerk { skill: OblivionSkill::Conjuration, tier: MasteryTier::Journeyman, title: "Journeyman Conjuration", summary: "Cast Journeyman Conjuration spells.", effect_mult: 50.0 },
    MasteryPerk { skill: OblivionSkill::Conjuration, tier: MasteryTier::Expert, title: "Expert Conjuration", summary: "Cast Expert Conjuration spells.", effect_mult: 75.0 },
    MasteryPerk { skill: OblivionSkill::Conjuration, tier: MasteryTier::Master, title: "Master Conjuration", summary: "Cast Master Conjuration spells.", effect_mult: 100.0 },
    // Destruction (22)
    MasteryPerk { skill: OblivionSkill::Destruction, tier: MasteryTier::Apprentice, title: "Apprentice Destruction", summary: "Cast Apprentice Destruction spells.", effect_mult: 25.0 },
    MasteryPerk { skill: OblivionSkill::Destruction, tier: MasteryTier::Journeyman, title: "Journeyman Destruction", summary: "Cast Journeyman Destruction spells.", effect_mult: 50.0 },
    MasteryPerk { skill: OblivionSkill::Destruction, tier: MasteryTier::Expert, title: "Expert Destruction", summary: "Cast Expert Destruction spells.", effect_mult: 75.0 },
    MasteryPerk { skill: OblivionSkill::Destruction, tier: MasteryTier::Master, title: "Master Destruction", summary: "Cast Master Destruction spells.", effect_mult: 100.0 },
    // Illusion (23)
    MasteryPerk { skill: OblivionSkill::Illusion, tier: MasteryTier::Apprentice, title: "Apprentice Illusion", summary: "Cast Apprentice Illusion spells.", effect_mult: 25.0 },
    MasteryPerk { skill: OblivionSkill::Illusion, tier: MasteryTier::Journeyman, title: "Journeyman Illusion", summary: "Cast Journeyman Illusion spells.", effect_mult: 50.0 },
    MasteryPerk { skill: OblivionSkill::Illusion, tier: MasteryTier::Expert, title: "Expert Illusion", summary: "Cast Expert Illusion spells.", effect_mult: 75.0 },
    MasteryPerk { skill: OblivionSkill::Illusion, tier: MasteryTier::Master, title: "Master Illusion", summary: "Cast Master Illusion spells.", effect_mult: 100.0 },
    // Mysticism (24)
    MasteryPerk { skill: OblivionSkill::Mysticism, tier: MasteryTier::Apprentice, title: "Apprentice Mysticism", summary: "Cast Apprentice Mysticism spells.", effect_mult: 25.0 },
    MasteryPerk { skill: OblivionSkill::Mysticism, tier: MasteryTier::Journeyman, title: "Journeyman Mysticism", summary: "Cast Journeyman Mysticism spells.", effect_mult: 50.0 },
    MasteryPerk { skill: OblivionSkill::Mysticism, tier: MasteryTier::Expert, title: "Expert Mysticism", summary: "Cast Expert Mysticism spells.", effect_mult: 75.0 },
    MasteryPerk { skill: OblivionSkill::Mysticism, tier: MasteryTier::Master, title: "Master Mysticism", summary: "Cast Master Mysticism spells.", effect_mult: 100.0 },
    // Restoration (25)
    MasteryPerk { skill: OblivionSkill::Restoration, tier: MasteryTier::Apprentice, title: "Apprentice Restoration", summary: "Cast Apprentice Restoration spells.", effect_mult: 25.0 },
    MasteryPerk { skill: OblivionSkill::Restoration, tier: MasteryTier::Journeyman, title: "Journeyman Restoration", summary: "Cast Journeyman Restoration spells.", effect_mult: 50.0 },
    MasteryPerk { skill: OblivionSkill::Restoration, tier: MasteryTier::Expert, title: "Expert Restoration", summary: "Cast Expert Restoration spells.", effect_mult: 75.0 },
    MasteryPerk { skill: OblivionSkill::Restoration, tier: MasteryTier::Master, title: "Master Restoration", summary: "Cast Master Restoration spells.", effect_mult: 100.0 },
    // Acrobatics (26)
    MasteryPerk { skill: OblivionSkill::Acrobatics, tier: MasteryTier::Apprentice, title: "Apprentice Acrobatics", summary: "Dodge roll while blocking and moving.", effect_mult: 1.0 },
    MasteryPerk { skill: OblivionSkill::Acrobatics, tier: MasteryTier::Journeyman, title: "Journeyman Acrobatics", summary: "Jump off water surface once.", effect_mult: 1.0 },
    MasteryPerk { skill: OblivionSkill::Acrobatics, tier: MasteryTier::Expert, title: "Expert Acrobatics", summary: "Reduced Fatigue cost for jumping.", effect_mult: 0.5 },
    MasteryPerk { skill: OblivionSkill::Acrobatics, tier: MasteryTier::Master, title: "Master Acrobatics", summary: "Dodge roll requires no Fatigue.", effect_mult: 0.0 },
    // Light Armor (27)
    MasteryPerk { skill: OblivionSkill::LightArmor, tier: MasteryTier::Apprentice, title: "Apprentice Light Armor", summary: "Light armor degrades slower.", effect_mult: 0.75 },
    MasteryPerk { skill: OblivionSkill::LightArmor, tier: MasteryTier::Journeyman, title: "Journeyman Light Armor", summary: "Equipped light armor weighs nothing.", effect_mult: 0.0 },
    MasteryPerk { skill: OblivionSkill::LightArmor, tier: MasteryTier::Expert, title: "Expert Light Armor", summary: "Light armor degrades at half rate.", effect_mult: 0.5 },
    MasteryPerk { skill: OblivionSkill::LightArmor, tier: MasteryTier::Master, title: "Master Light Armor", summary: "Full light armor set gains +50% rating.", effect_mult: 1.5 },
    // Marksman (28)
    MasteryPerk { skill: OblivionSkill::Marksman, tier: MasteryTier::Apprentice, title: "Apprentice Marksman", summary: "Drawing a bow drains no Fatigue.", effect_mult: 0.0 },
    MasteryPerk { skill: OblivionSkill::Marksman, tier: MasteryTier::Journeyman, title: "Journeyman Marksman", summary: "Zoom view while drawing a bow.", effect_mult: 1.0 },
    MasteryPerk { skill: OblivionSkill::Marksman, tier: MasteryTier::Expert, title: "Expert Marksman", summary: "Chance to knock down targets.", effect_mult: 0.2 },
    MasteryPerk { skill: OblivionSkill::Marksman, tier: MasteryTier::Master, title: "Master Marksman", summary: "Chance to paralyze targets.", effect_mult: 0.2 },
    // Mercantile (29)
    MasteryPerk { skill: OblivionSkill::Mercantile, tier: MasteryTier::Apprentice, title: "Apprentice Mercantile", summary: "Item condition no longer lowers sale price.", effect_mult: 1.0 },
    MasteryPerk { skill: OblivionSkill::Mercantile, tier: MasteryTier::Journeyman, title: "Journeyman Mercantile", summary: "Buy and sell any item with any merchant.", effect_mult: 1.0 },
    MasteryPerk { skill: OblivionSkill::Mercantile, tier: MasteryTier::Expert, title: "Expert Mercantile", summary: "Invest 500 gold into a shop's base limit.", effect_mult: 500.0 },
    MasteryPerk { skill: OblivionSkill::Mercantile, tier: MasteryTier::Master, title: "Master Mercantile", summary: "All shops gain +500 gold permanently.", effect_mult: 500.0 },
    // Security (30)
    MasteryPerk { skill: OblivionSkill::Security, tier: MasteryTier::Apprentice, title: "Apprentice Security", summary: "1 tumbler stays set when a pick breaks.", effect_mult: 1.0 },
    MasteryPerk { skill: OblivionSkill::Security, tier: MasteryTier::Journeyman, title: "Journeyman Security", summary: "2 tumblers stay set when a pick breaks.", effect_mult: 2.0 },
    MasteryPerk { skill: OblivionSkill::Security, tier: MasteryTier::Expert, title: "Expert Security", summary: "3 tumblers stay set when a pick breaks.", effect_mult: 3.0 },
    MasteryPerk { skill: OblivionSkill::Security, tier: MasteryTier::Master, title: "Master Security", summary: "4 tumblers stay set when a pick breaks.", effect_mult: 4.0 },
    // Sneak (31)
    MasteryPerk { skill: OblivionSkill::Sneak, tier: MasteryTier::Apprentice, title: "Apprentice Sneak", summary: "Sneak attacks deal 6× (1H) or 3× (bow).", effect_mult: 6.0 },
    MasteryPerk { skill: OblivionSkill::Sneak, tier: MasteryTier::Journeyman, title: "Journeyman Sneak", summary: "Boot weight no longer penalizes stealth.", effect_mult: 0.0 },
    MasteryPerk { skill: OblivionSkill::Sneak, tier: MasteryTier::Expert, title: "Expert Sneak", summary: "Running while sneaking no longer penalizes stealth.", effect_mult: 1.0 },
    MasteryPerk { skill: OblivionSkill::Sneak, tier: MasteryTier::Master, title: "Master Sneak", summary: "Sneak attacks ignore target armor rating.", effect_mult: 1.0 },
    // Speechcraft (32)
    MasteryPerk { skill: OblivionSkill::Speechcraft, tier: MasteryTier::Apprentice, title: "Apprentice Speechcraft", summary: "Rotate persuasion wheel once for free.", effect_mult: 1.0 },
    MasteryPerk { skill: OblivionSkill::Speechcraft, tier: MasteryTier::Journeyman, title: "Journeyman Speechcraft", summary: "Failed persuasion reduces disposition less.", effect_mult: 0.5 },
    MasteryPerk { skill: OblivionSkill::Speechcraft, tier: MasteryTier::Expert, title: "Expert Speechcraft", summary: "Persuasion disposition decays more slowly.", effect_mult: 0.5 },
    MasteryPerk { skill: OblivionSkill::Speechcraft, tier: MasteryTier::Master, title: "Master Speechcraft", summary: "Bribes cost half as much gold.", effect_mult: 0.5 },
];

/// Returns the highest unlocked [`MasteryPerk`] for `(skill, level)`, or `None` for Novice (`< 25`).
pub fn mastery_perk(skill: OblivionSkill, level: u8) -> Option<&'static MasteryPerk> {
    let tier = MasteryTier::from_skill_level(level);
    if tier == MasteryTier::Novice {
        return None;
    }
    MASTERY_PERKS.iter().find(|p| p.skill == skill && p.tier == tier)
}

/// Returns all unlocked [`MasteryPerk`]s for `(skill, level)` in ascending tier order.
pub fn unlocked_mastery_perks(skill: OblivionSkill, level: u8) -> Vec<&'static MasteryPerk> {
    MASTERY_PERKS
        .iter()
        .filter(|p| p.skill == skill && level >= p.tier.min_level())
        .collect()
}

/// Attack weapon class for Oblivion sneak-attack multiplier calculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SneakAttackKind {
    OneHandedMelee,
    TwoHandedMelee,
    Bow,
    HandToHand,
}

/// Canonical Oblivion sneak-attack damage multiplier
/// [documented: UESP Oblivion:Sneak — 1H 4×->6×, Bow 2×->3×, H2H/2H 1×->2× at Apprentice].
pub const fn sneak_attack_multiplier(kind: SneakAttackKind, sneak_level: u8) -> f32 {
    let apprentice_or_better = sneak_level >= 25;
    match kind {
        SneakAttackKind::OneHandedMelee => if apprentice_or_better { 6.0 } else { 4.0 },
        SneakAttackKind::Bow => if apprentice_or_better { 3.0 } else { 2.0 },
        SneakAttackKind::TwoHandedMelee | SneakAttackKind::HandToHand => {
            if apprentice_or_better { 2.0 } else { 1.0 }
        }
    }
}

// ============================================================================
// 5. Stealth Eye, Pickpocketing, Stolen Items, Fences, Evidence Chest & Arrest
// ============================================================================

/// Inputs to Oblivion's stealth detection calculation using verified W8.0 GMST constants.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StealthEyeInputs {
    pub light_level: f32,
    pub boot_weight: f32,
    pub moving: bool,
    pub running: bool,
    pub sneaking: bool,
    pub target_sleeping: bool,
    pub target_in_combat: bool,
    pub distance: f32,
    pub has_los: bool,
    pub sneak_skill: u8,
    pub chameleon_pct: f32,
}

/// Binary Oblivion stealth eye status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StealthStatus {
    Hidden,
    Detected,
}

/// Computes `(detection_score, StealthStatus)` using the verified W8.0 `Oblivion.esm` GMSTs.
/// Values `> 0.0` are [`StealthStatus::Detected`]; `<= 0.0` are [`StealthStatus::Hidden`].
/// Journeyman (`50+`) Sneak ignores boot weight; Expert (`75+`) ignores the running penalty
/// [documented: UESP Oblivion:Sneak; observed: W8.0 GMST constants].
pub fn compute_stealth_detection(inputs: &StealthEyeInputs) -> (f32, StealthStatus) {
    if !inputs.sneaking {
        return (100.0, StealthStatus::Detected);
    }
    let distance = if inputs.distance.is_finite() {
        inputs.distance.max(0.0)
    } else {
        F_SNEAK_MAX_DISTANCE
    };
    if distance >= F_SNEAK_MAX_DISTANCE {
        return (F_SNEAK_BASE_VALUE, StealthStatus::Hidden);
    }

    let skill_level = inputs.sneak_skill.min(BASE_SKILL_MAX);
    let light_raw = if inputs.light_level.is_finite() {
        inputs.light_level
    } else {
        0.0
    };
    let light = light_raw.clamp(0.0, 100.0) * F_SNEAK_LIGHT_MULT;
    let boot_weight = if inputs.boot_weight.is_finite() {
        inputs.boot_weight.max(0.0)
    } else {
        0.0
    };
    let boot_penalty = if skill_level >= 50 || !inputs.moving {
        0.0
    } else {
        F_SNEAK_BOOT_WEIGHT_BASE + boot_weight * F_SNEAK_BOOT_WEIGHT_MULT
    };
    let move_mult = if inputs.moving && inputs.running && skill_level < 75 {
        F_SNEAK_RUNNING_MULT
    } else {
        1.0
    };
    let skill_reduction = f32::from(skill_level) * F_SNEAK_SKILL_MULT;
    let sleep_mod = if inputs.target_sleeping { F_SNEAK_SLEEP_BONUS } else { 0.0 };
    let combat_mod = if inputs.target_in_combat { F_SNEAK_TARGET_IN_COMBAT_BONUS } else { 0.0 };
    let los_mult = if inputs.has_los { 1.0 } else { F_SNEAK_SOUND_LOS_MULT * 0.5 };
    let dist_falloff = (1.0 - (distance / F_SNEAK_MAX_DISTANCE)).clamp(0.0, 1.0);
    let cham_raw = if inputs.chameleon_pct.is_finite() {
        inputs.chameleon_pct
    } else {
        0.0
    };
    let chameleon_mult = (1.0 - cham_raw.clamp(0.0, 100.0) / 100.0).clamp(0.0, 1.0);

    let raw = F_SNEAK_BASE_VALUE
        + (light + boot_penalty - skill_reduction + sleep_mod + combat_mod)
            * move_mult
            * los_mult
            * dist_falloff
            * chameleon_mult;
    let status = if raw > 0.0 {
        StealthStatus::Detected
    } else {
        StealthStatus::Hidden
    };
    (raw, status)
}

/// Computes pickpocket success probability (`0.0..=85.0`) using verified W8.0 GMSTs
/// (`fPickPocketActorSkillBase = 40.0`, `fPickPocketActorSkillMult = 0.6`,
/// `fPickPocketTargetSkillMult = -0.6`, `fPickPocketAmountMult = -0.1`,
/// `fPickPocketMaxChance = 85.0`) [observed: `Oblivion.esm` GMSTs].
pub fn pickpocket_success_chance(
    actor_sneak: u8,
    target_sneak: u8,
    item_value: i32,
    item_weight: f32,
    target_sleeping: bool,
) -> f32 {
    let actor_term = F_PICKPOCKET_ACTOR_SKILL_BASE
        + f32::from(actor_sneak.min(BASE_SKILL_MAX)) * F_PICKPOCKET_ACTOR_SKILL_MULT;
    let target_term = f32::from(target_sneak.min(BASE_SKILL_MAX)) * F_PICKPOCKET_TARGET_SKILL_MULT;
    let amount_proxy = (item_value.max(0) as f32 * 0.05) + item_weight.max(0.0);
    let amount_term = amount_proxy * F_PICKPOCKET_AMOUNT_MULT;
    let sleep_bonus = if target_sleeping { -F_SNEAK_SLEEP_BONUS } else { 0.0 };
    (actor_term + target_term + amount_term + sleep_bonus).clamp(0.0, F_PICKPOCKET_MAX_CHANCE)
}

/// Tracks stolen `(FormId, count)` items carried by the player [design].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StolenInventory {
    items: BTreeMap<FormId, u32>,
}

impl StolenInventory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, item: FormId, count: u32) {
        if count > 0 {
            let entry = self.items.entry(item).or_insert(0);
            *entry = entry.saturating_add(count);
        }
    }

    pub fn remove(&mut self, item: FormId, count: u32) -> u32 {
        let Some(entry) = self.items.get_mut(&item) else {
            return 0;
        };
        let taken = count.min(*entry);
        *entry -= taken;
        if *entry == 0 {
            self.items.remove(&item);
        }
        taken
    }

    pub fn count(&self, item: FormId) -> u32 {
        self.items.get(&item).copied().unwrap_or(0)
    }

    pub fn is_stolen(&self, item: FormId) -> bool {
        self.count(item) > 0
    }

    pub fn total_units(&self) -> u32 {
        self.items.values().copied().fold(0u32, u32::saturating_add)
    }

    pub fn take_all(&mut self) -> BTreeMap<FormId, u32> {
        std::mem::take(&mut self.items)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&FormId, &u32)> {
        self.items.iter()
    }
}

/// The 5 Thieves Guild fence tiers and their required stolen-gold fenced thresholds
/// [documented: UESP Oblivion:Fences].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FenceTier {
    Ongar,
    DarJee,
    LucianaGalena,
    Orrin,
    FathisUles,
}

impl FenceTier {
    pub const ALL: [Self; 5] = [
        Self::Ongar,
        Self::DarJee,
        Self::LucianaGalena,
        Self::Orrin,
        Self::FathisUles,
    ];

    /// Total gold fenced required to unlock this Thieves Guild fence tier.
    pub const fn gold_fenced_required(self) -> i32 {
        match self {
            Self::Ongar => 0,
            Self::DarJee => 50,
            Self::LucianaGalena => 100,
            Self::Orrin => 300,
            Self::FathisUles => 700,
        }
    }

    /// Base merchant gold limit for this fence.
    pub const fn gold_limit(self) -> i32 {
        match self {
            Self::Ongar => 600,
            Self::DarJee => 800,
            Self::LucianaGalena => 1000,
            Self::Orrin => 1200,
            Self::FathisUles => 1500,
        }
    }

    pub fn unlocked_for_total(total_fenced: i32) -> Option<Self> {
        Self::ALL
            .into_iter()
            .rev()
            .find(|tier| total_fenced >= tier.gold_fenced_required())
    }
}

/// Returns whether a merchant/fence may buy an item of `item_value`.
/// Stolen items require `is_fence == true`, and value must fit within `fence_gold_limit`.
pub const fn fence_sell_allowed(
    item_is_stolen: bool,
    is_fence: bool,
    item_value: i32,
    fence_gold_limit: i32,
) -> bool {
    if item_is_stolen && !is_fence {
        return false;
    }
    item_value > 0 && item_value <= fence_gold_limit
}

/// Castle/prison evidence chest storing confiscated stolen goods until reclaimed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceChest {
    items: BTreeMap<FormId, u32>,
}

impl EvidenceChest {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn store(&mut self, confiscated: BTreeMap<FormId, u32>) {
        for (item, count) in confiscated {
            if count > 0 {
                let entry = self.items.entry(item).or_insert(0);
                *entry = entry.saturating_add(count);
            }
        }
    }

    pub fn count(&self, item: FormId) -> u32 {
        self.items.get(&item).copied().unwrap_or(0)
    }

    pub fn total_units(&self) -> u32 {
        self.items.values().copied().fold(0u32, u32::saturating_add)
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Returns all stored evidence items to the caller, emptying the chest.
    pub fn reclaim_evidence(&mut self) -> BTreeMap<FormId, u32> {
        std::mem::take(&mut self.items)
    }
}

/// Full Oblivion guard arrest workflow wrapping `oblivion_systems::{resolve_arrest,
/// is_guard_actor, record_stolen_item}` and preserving confiscated stolen items in
/// `evidence` on [`ArrestChoice::GoToJail`] (or clearing them on [`ArrestChoice::PayGold`]).
///
/// Strictly gated on `game.is_oblivion()`. Returns [`ArrestOutcome::NotOblivion`] with zero
/// mutations for Fallout: New Vegas / TTW.
#[allow(clippy::too_many_arguments)]
pub fn arrest_flow(
    game: &mut Game<'_>,
    guard: FormId,
    choice: ArrestChoice,
    disposition: u8,
    fame: i32,
    infamy: i32,
    stolen: &mut StolenInventory,
    evidence: &mut EvidenceChest,
    guards_nearby: &[FormId],
    rng_seed: u64,
) -> ArrestOutcome {
    if !game.is_oblivion() {
        return ArrestOutcome::NotOblivion;
    }

    // Guard classification check kept explicit for caller contracts [design].
    let _is_guard = is_guard_actor(game, guard);
    game.oblivion_scripts.fame = fame;
    game.oblivion_scripts.infamy = infamy;

    // Sync any stolen items tracked externally into game.oblivion_scripts before resolving.
    let before_stolen = game.oblivion_scripts.stolen_items.clone();
    let pending: Vec<(FormId, u32)> = stolen.iter().map(|(&id, &cnt)| (id, cnt)).collect();
    for (item, cnt) in pending {
        let already = game.oblivion_scripts.stolen_items.get(&item).copied().unwrap_or(0);
        let target = i32::try_from(cnt).unwrap_or(i32::MAX);
        if target > already {
            record_stolen_item(game, item, target - already);
        }
    }

    let outcome = resolve_arrest(game, guard, choice, disposition, guards_nearby, rng_seed);
    match &outcome {
        ArrestOutcome::WentToJail { .. } => {
            // Only move units that `resolve_arrest` actually confiscated from `stolen_items`.
            let all_tracked = stolen.take_all();
            let mut confiscated = BTreeMap::new();
            for (item, count) in all_tracked {
                let remaining = game.oblivion_scripts.stolen_items.get(&item).copied().unwrap_or(0).max(0) as u32;
                let had_before = before_stolen.get(&item).copied().unwrap_or(0).max(0) as u32;
                let delta_removed = count.max(had_before).saturating_sub(remaining);
                if delta_removed > 0 {
                    confiscated.insert(item, delta_removed.min(count));
                }
            }
            if !confiscated.is_empty() {
                evidence.store(confiscated);
            }
        }
        ArrestOutcome::PaidFine {
            half_bounty_thief: false,
            ..
        } => {
            let _ = stolen.take_all();
        }
        ArrestOutcome::PaidFine {
            half_bounty_thief: true,
            ..
        }
        | ArrestOutcome::InsufficientGold { .. }
        | ArrestOutcome::ResistedArrest { .. }
        | ArrestOutcome::YieldSucceeded { .. }
        | ArrestOutcome::YieldRefused { .. }
        | ArrestOutcome::NotOblivion => {}
    }
    outcome
}

// ============================================================================
// 6. Full Horse Riding & Horse Armor DLC
// ============================================================================

/// Horse Armor DLC barding type [observed: `DLCHorseArmor.bsa`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HorseArmorKind {
    None,
    Steel,
    Elven,
}

impl HorseArmorKind {
    pub const fn mesh_path(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Steel => Some(HORSE_ARMOR_STEEL_NIF),
            Self::Elven => Some(HORSE_ARMOR_ELVEN_NIF),
        }
    }

    /// Health multiplier granted by barding [documented: UESP Oblivion:Horse_Armor_Pack].
    pub const fn health_multiplier(self) -> f32 {
        match self {
            Self::None => 1.0,
            Self::Steel | Self::Elven => 2.0,
        }
    }
}

/// Complete runtime horse state including ownership, mount status, and barding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HorseState {
    pub form_id: FormId,
    pub name: String,
    pub owned: bool,
    pub mounted: bool,
    pub base_health: f32,
    pub health: f32,
    pub max_health: f32,
    pub speed_mult: f32,
    pub armor: HorseArmorKind,
    pub is_essential: bool,
}

impl HorseState {
    pub fn from_def(def: &HorseDef, base_health: f32, owned: bool, is_essential: bool) -> Self {
        let hp = base_health.max(1.0);
        Self {
            form_id: def.form_id,
            name: def.name.clone(),
            owned,
            mounted: false,
            base_health: hp,
            health: hp,
            max_health: hp,
            speed_mult: def.speed_mult,
            armor: HorseArmorKind::None,
            is_essential,
        }
    }
}

/// Maximum armored horse HP in Original 2006 Oblivion `[documented: UESP Oblivion:Horse Armor Pack]`.
pub const HORSE_ARMOR_MAX_HEALTH_CAP: f32 = 750.0;

/// Equips Steel or Elven Horse Armor DLC barding, doubling `max_health` capped at `750.0`
/// and restoring HP `[documented: UESP Oblivion:Horse_Armor_Pack]`.
pub fn equip_horse_armor(horse: &mut HorseState, armor: HorseArmorKind) {
    horse.armor = armor;
    let new_max = (horse.base_health * armor.health_multiplier()).clamp(1.0, HORSE_ARMOR_MAX_HEALTH_CAP);
    horse.max_health = new_max;
    horse.health = new_max;
}

/// Registers a horse in canonical `game.oblivion_world.horses` (and marks ownership if owned).
pub fn register_horse_on_game(game: &mut Game<'_>, horse: HorseState) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    let id = horse.form_id;
    let owned = horse.owned;
    game.oblivion_world.horses.insert(id, horse);
    if owned {
        own_horse(game, id);
    }
    true
}

/// Mounts `horse` inside an Oblivion game session, reusing `oblivion_systems::mount_horse`
/// and keeping canonical `game.oblivion_world.horses` in sync.
pub fn try_mount_horse(game: &mut Game<'_>, horse: &mut HorseState) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    if horse.owned {
        own_horse(game, horse.form_id);
    }
    if mount_horse(game, horse.form_id) {
        horse.mounted = true;
        game.oblivion_world.horses.insert(horse.form_id, horse.clone());
        true
    } else {
        false
    }
}

/// Dismounts `horse` inside an Oblivion game session, reusing `oblivion_systems::dismount_horse`
/// and keeping canonical `game.oblivion_world.horses` in sync.
pub fn try_dismount_horse(game: &mut Game<'_>, horse: &mut HorseState) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    if dismount_horse(game) {
        horse.mounted = false;
        if let Some(stored) = game.oblivion_world.horses.get_mut(&horse.form_id) {
            stored.mounted = false;
        }
        true
    } else {
        false
    }
}

/// Returns the mounted movement speed multiplier reusing `oblivion_systems::mounted_speed_multiplier`.
pub fn horse_effective_speed(horse: &HorseState, player_speed: u8) -> f32 {
    mounted_speed_multiplier(horse.speed_mult, player_speed)
}

/// Delegates mounted fast-travel eligibility directly to `oblivion_systems::can_fast_travel`.
pub const fn mounted_fast_travel_check(check: &FastTravelCheck) -> Result<(), FastTravelBlockReason> {
    can_fast_travel(check)
}

/// Returns the bounty added for stealing a horse (`iCrimeGoldStealHorse = 250`)
/// [observed: `Oblivion.esm` GMST].
pub const fn steal_horse_bounty() -> i32 {
    let _ = CrimeKind::HorseTheft;
    I_CRIME_GOLD_STEAL_HORSE
}

// ============================================================================
// 7. Interactive World: Flora, Stones, Traps, Mechanisms, Fall Damage,
//    Drops, Diseases, Vampirism 1–4, Chapel Altars & Wayshrines
// ============================================================================

/// Harvestable flora node (including non-respawning Nirnroot plants).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloraNode {
    pub form_id: FormId,
    pub ingredient: FormId,
    pub is_nirnroot: bool,
    pub harvested: bool,
    pub respawn_hour: Option<f64>,
    pub position: [f32; 3],
}

impl FloraNode {
    /// Attempts to harvest this plant at `current_hour`, returning its ingredient `FormId`.
    /// Regular flora respawns after `respawn_hours` (typically 73); Nirnroot never respawns
    /// [documented: UESP Oblivion:Nirnroot].
    pub fn harvest(&mut self, current_hour: f64, respawn_hours: f64) -> Option<FormId> {
        if !current_hour.is_finite() || !respawn_hours.is_finite() {
            return None;
        }
        if self.harvested && !self.is_nirnroot {
            if let Some(at) = self.respawn_hour {
                if current_hour >= at {
                    self.harvested = false;
                    self.respawn_hour = None;
                }
            }
        }
        if self.harvested {
            return None;
        }
        self.harvested = true;
        self.respawn_hour = if self.is_nirnroot {
            None
        } else {
            Some(current_hour + respawn_hours.max(0.0))
        };
        Some(self.ingredient)
    }
}

/// Tracks collected Nirnroot count and proximity hum playback (`SFX_NIRNROOT_HUM`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NirnrootTracker {
    collected: BTreeSet<FormId>,
}

impl NirnrootTracker {
    pub const HUM_RADIUS_UNITS: f32 = 1024.0;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_collected(&mut self, plant_ref: FormId) -> bool {
        self.collected.insert(plant_ref)
    }

    pub fn collected_count(&self) -> usize {
        self.collected.len()
    }

    /// Returns [`SFX_NIRNROOT_HUM`] when an unharvested Nirnroot is within hum radius.
    pub fn hum_sfx_for_distance(node: &FloraNode, distance_units: f32) -> Option<&'static str> {
        if node.is_nirnroot && !node.harvested && distance_units <= Self::HUM_RADIUS_UNITS {
            Some(SFX_NIRNROOT_HUM)
        } else {
            None
        }
    }
}

/// Consumes a Welkynd Stone (`0x00000191`), fully restoring Magicka
/// [documented: UESP Oblivion:Welkynd_Stone].
pub fn use_welkynd_stone(state: &mut OblivionCharacterState) -> f32 {
    let max_m = state.max_magicka();
    let restored = (max_m - state.magicka).max(0.0);
    state.magicka = max_m;
    restored
}

/// Consumes a Varla Stone (`0x00000194`), fully recharging every carried enchanted item
/// `(current_charge, max_charge)` pair [documented: UESP Oblivion:Varla_Stone].
pub fn use_varla_stone(charges: &mut [(f32, f32)]) -> usize {
    let mut recharged = 0usize;
    for (current, max) in charges.iter_mut() {
        let cap = (*max).max(0.0);
        if *current < cap {
            *current = cap;
            recharged += 1;
        }
    }
    recharged
}

/// Ayleid ruin trap archetypes [observed: `Oblivion.esm` `ACTI` trap records].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AyleidTrapKind {
    Spike,
    Dart,
    Gas,
    SwingingBlade,
    CollapseFloor,
}

/// Stateful Ayleid trap supporting arm/trigger/damage and timed reset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AyleidTrapState {
    pub kind: AyleidTrapKind,
    pub damage: f32,
    pub armed: bool,
    pub reset_secs: f32,
    cooldown: f32,
    pub trigger_count: u32,
}

impl AyleidTrapState {
    pub fn new(kind: AyleidTrapKind, damage: f32, reset_secs: f32) -> Self {
        Self {
            kind,
            damage: damage.max(0.0),
            armed: true,
            reset_secs: reset_secs.max(0.0),
            cooldown: 0.0,
            trigger_count: 0,
        }
    }

    /// Triggers the trap if armed, returning the damage dealt.
    pub fn trigger(&mut self) -> Option<f32> {
        if !self.armed {
            return None;
        }
        self.armed = false;
        self.cooldown = self.reset_secs;
        self.trigger_count = self.trigger_count.saturating_add(1);
        Some(self.damage)
    }

    /// Advances the reset timer; returns `true` when the trap re-arms.
    pub fn tick_reset(&mut self, dt_secs: f32) -> bool {
        if self.armed || self.reset_secs <= 0.0 || dt_secs <= 0.0 {
            return false;
        }
        self.cooldown -= dt_secs;
        if self.cooldown <= 0.0 {
            self.cooldown = 0.0;
            self.armed = true;
            true
        } else {
            false
        }
    }
}

/// Archetype of moving ruin/castle mechanism.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MovingMechanismKind {
    Elevator,
    Platform,
    SecretDoor,
}

/// Smooth normalized (`0.0..=1.0`) moving mechanism state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MovingMechanism {
    pub kind: MovingMechanismKind,
    /// Current normalized position (`0.0` = closed/bottom, `1.0` = open/top).
    pub position: f32,
    pub target: f32,
    /// Travel speed in normalized units per second.
    pub speed: f32,
}

impl MovingMechanism {
    pub fn new(kind: MovingMechanismKind, speed: f32) -> Self {
        Self {
            kind,
            position: 0.0,
            target: 0.0,
            speed: speed.max(0.01),
        }
    }

    /// Toggles target endpoint between `0.0` and `1.0`.
    pub fn activate(&mut self) {
        self.target = if self.target >= 0.5 { 0.0 } else { 1.0 };
    }

    /// Advances motion by `dt_secs`, clamping cleanly into `0.0..=1.0`.
    pub fn tick(&mut self, dt_secs: f32) -> f32 {
        if dt_secs > 0.0 {
            let delta = self.speed * dt_secs;
            if self.position < self.target {
                self.position = (self.position + delta).min(self.target);
            } else if self.position > self.target {
                self.position = (self.position - delta).max(self.target);
            }
            self.position = self.position.clamp(0.0, 1.0);
        }
        self.position
    }
}

/// Computes Acrobatics fall damage using verified `fJumpFallTimeMult = 80.0`
/// [observed: `Oblivion.esm` GMST; documented: UESP Oblivion:Acrobatics].
pub fn fall_damage(fall_time_secs: f32, acrobatics: u8, fatigue_ratio: f32) -> f32 {
    let safe_time = 0.75_f32;
    if !fall_time_secs.is_finite() || fall_time_secs <= safe_time {
        return 0.0;
    }
    let excess = fall_time_secs - safe_time;
    let acro = f32::from(acrobatics.min(BASE_SKILL_MAX));
    let skill_mitigation = (1.0 - acro * 0.0065).clamp(0.25, 1.0);
    let safe_fatigue = if fatigue_ratio.is_finite() {
        fatigue_ratio.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let fatigue_mod = 1.15 - 0.15 * safe_fatigue;
    (excess * excess * F_JUMP_FALL_TIME_MULT * skill_mitigation * fatigue_mod).max(0.0)
}

/// Material categories for verified `sound\fx\phy\genericcollisions\...` drop SFX.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DropMaterial {
    Metal,
    Wood,
    Stone,
    Glass,
    Cloth,
    Organic,
    Earth,
    Grass,
    Water,
    Chain,
}

/// Weight tier for physics collision sounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DropWeightClass {
    Light,
    Medium,
    Heavy,
}

/// Returns a verified official BSA physics drop SFX path
/// [observed: `Oblivion - Sounds.bsa` `sound\fx\phy\genericcollisions\...`].
pub const fn physics_drop_sfx(material: DropMaterial, weight: DropWeightClass) -> &'static str {
    match (material, weight) {
        (DropMaterial::Metal, DropWeightClass::Light) => "sound\\fx\\phy\\genericcollisions\\metal\\light\\phy_metal_l_01.wav",
        (DropMaterial::Metal, DropWeightClass::Medium) => "sound\\fx\\phy\\genericcollisions\\metal\\medium\\phy_metal_m_01.wav",
        (DropMaterial::Metal, DropWeightClass::Heavy) => "sound\\fx\\phy\\genericcollisions\\metal\\heavy\\phy_metal_h_01.wav",
        (DropMaterial::Wood, DropWeightClass::Light) => "sound\\fx\\phy\\genericcollisions\\wood\\light\\phy_wood_l_01.wav",
        (DropMaterial::Wood, DropWeightClass::Medium) => "sound\\fx\\phy\\genericcollisions\\wood\\medium\\phy_wood_m_01.wav",
        (DropMaterial::Wood, DropWeightClass::Heavy) => "sound\\fx\\phy\\genericcollisions\\wood\\heavy\\phy_wood_h_01.wav",
        (DropMaterial::Stone, DropWeightClass::Light) => "sound\\fx\\phy\\genericcollisions\\stone\\light\\phy_stone_l_01.wav",
        (DropMaterial::Stone, DropWeightClass::Medium) => "sound\\fx\\phy\\genericcollisions\\stone\\medium\\phy_stone_m_01.wav",
        (DropMaterial::Stone, DropWeightClass::Heavy) => "sound\\fx\\phy\\genericcollisions\\stone\\heavy\\phy_stone_h_01.wav",
        (DropMaterial::Glass, DropWeightClass::Light) => "sound\\fx\\phy\\genericcollisions\\glass\\light\\phy_glass_l_01.wav",
        (DropMaterial::Glass, DropWeightClass::Medium) => "sound\\fx\\phy\\genericcollisions\\glass\\medium\\phy_glass_m_01.wav",
        (DropMaterial::Glass, DropWeightClass::Heavy) => "sound\\fx\\phy\\genericcollisions\\glass\\heavy\\phy_glass_h_01.wav",
        (DropMaterial::Cloth, DropWeightClass::Light) => "sound\\fx\\phy\\genericcollisions\\cloth\\light\\phy_cloth_l_01.wav",
        (DropMaterial::Cloth, DropWeightClass::Medium) => "sound\\fx\\phy\\genericcollisions\\cloth\\medium\\phy_cloth_m_01.wav",
        (DropMaterial::Cloth, DropWeightClass::Heavy) => "sound\\fx\\phy\\genericcollisions\\cloth\\heavy\\phy_cloth_h_01.wav",
        (DropMaterial::Organic, _) => "sound\\fx\\phy\\genericcollisions\\organic\\phy_organic_m_01.wav",
        (DropMaterial::Earth, DropWeightClass::Light) => "sound\\fx\\phy\\genericcollisions\\earth\\light\\phy_earth_l_01.wav",
        (DropMaterial::Earth, DropWeightClass::Medium) => "sound\\fx\\phy\\genericcollisions\\earth\\medium\\phy_earth_m_01.wav",
        (DropMaterial::Earth, DropWeightClass::Heavy) => "sound\\fx\\phy\\genericcollisions\\earth\\heavy\\phy_earth_h_01.wav",
        (DropMaterial::Grass, DropWeightClass::Light) => "sound\\fx\\phy\\genericcollisions\\grass\\light\\phy_grass_l_01.wav",
        (DropMaterial::Grass, DropWeightClass::Medium) => "sound\\fx\\phy\\genericcollisions\\grass\\medium\\phy_grass_m_01.wav",
        (DropMaterial::Grass, DropWeightClass::Heavy) => "sound\\fx\\phy\\genericcollisions\\grass\\heavy\\phy_grass_h_01.wav",
        (DropMaterial::Water, DropWeightClass::Light) => "sound\\fx\\phy\\genericcollisions\\water\\light\\phy_water_l_01.wav",
        (DropMaterial::Water, DropWeightClass::Medium) => "sound\\fx\\phy\\genericcollisions\\water\\medium\\phy_water_m_01.wav",
        (DropMaterial::Water, DropWeightClass::Heavy) => "sound\\fx\\phy\\genericcollisions\\water\\heavy\\phy_water_h_01.wav",
        (DropMaterial::Chain, _) => "sound\\fx\\phy\\genericcollisions\\chain\\phy_chain_01.wav",
    }
}

/// Descriptor emitted when the player drops an item into the 3D world [design].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemDropDescriptor {
    pub form_id: FormId,
    pub count: u32,
    pub world_pos: [f32; 3],
    pub velocity: [f32; 3],
    #[serde(skip_deserializing, default)]
    pub physics_sfx: &'static str,
}

impl ItemDropDescriptor {
    pub fn new(
        form_id: FormId,
        count: u32,
        world_pos: [f32; 3],
        velocity: [f32; 3],
        material: DropMaterial,
        weight: DropWeightClass,
    ) -> Self {
        Self {
            form_id,
            count: count.max(1),
            world_pos,
            velocity,
            physics_sfx: physics_drop_sfx(material, weight),
        }
    }
}

/// Active disease entry carried by the player [observed: `Oblivion.esm` disease `SPEL` records].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveDisease {
    pub form_id: FormId,
    pub name: String,
    pub incubation_hours: f32,
    pub drained_attrs: Vec<(OblivionAttribute, u8)>,
}

/// Oblivion Vampirism stages 1–4 matching verified `Oblivion.esm` `SPEL` records.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum VampirismStage {
    #[default]
    None,
    Stage1_25,
    Stage2_50,
    Stage3_75,
    Stage4_100,
}

impl VampirismStage {
    /// Verified `Oblivion.esm` ability FormID (`Vampirism25..100`).
    pub const fn spell_form_id(self) -> Option<FormId> {
        match self {
            Self::None => None,
            Self::Stage1_25 => Some(FORM_VAMPIRISM_25),
            Self::Stage2_50 => Some(FORM_VAMPIRISM_50),
            Self::Stage3_75 => Some(FORM_VAMPIRISM_75),
            Self::Stage4_100 => Some(FORM_VAMPIRISM_100),
        }
    }

    /// Sun damage per second (`SUDG` magnitude) [observed: `Oblivion.esm` `Vampirism25..100`].
    pub const fn sun_damage_per_sec(self) -> f32 {
        match self {
            Self::None | Self::Stage1_25 => 0.0,
            Self::Stage2_50 => 1.0,
            Self::Stage3_75 => 4.0,
            Self::Stage4_100 => 8.0,
        }
    }

    /// Bonus applied to Strength, Willpower, and Speed (`FOAT` magnitude)
    /// [observed: `Oblivion.esm` `Vampirism25Att..Vampirism100Att`].
    pub const fn attribute_bonus(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Stage1_25 => 5,
            Self::Stage2_50 => 10,
            Self::Stage3_75 => 15,
            Self::Stage4_100 => 20,
        }
    }

    /// Weakness to Fire percent (`WKFI` magnitude) [observed: `Oblivion.esm` `Vampirism25..100`].
    pub const fn fire_weakness_pct(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Stage1_25 => 20,
            Self::Stage2_50 => 30,
            Self::Stage3_75 => 40,
            Self::Stage4_100 => 50,
        }
    }

    /// Advances one stage after 24 hours without feeding [documented: UESP Oblivion:Vampirism].
    pub const fn from_hours_since_feed(hours: f32) -> Self {
        if hours < 24.0 {
            Self::Stage1_25
        } else if hours < 48.0 {
            Self::Stage2_50
        } else if hours < 72.0 {
            Self::Stage3_75
        } else {
            Self::Stage4_100
        }
    }
}

/// Complete disease & vampirism runtime tracker.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct VampireDiseaseState {
    pub diseases: Vec<ActiveDisease>,
    pub stage: VampirismStage,
    pub hours_since_feed: f32,
    /// Permanent cure lock (`PCVampire = -1`) once cured via Vampire Cure quest or
    /// Vile Lair Font of Renewal `[documented: UESP Oblivion:Vampirism]`.
    #[serde(default)]
    pub permanently_cured: bool,
}

/// Advances disease incubation hours. When Porphyric Hemophilia (`0x0003DB3D`) reaches
/// `72.0` hours and `slept` is `true` (and not `permanently_cured`), transitions to
/// [`VampirismStage::Stage1_25`]. Active vampires advance through stages 1–4 every
/// 24 hours without feeding `[documented: UESP Oblivion:Vampirism]`.
pub fn advance_disease_hours(state: &mut VampireDiseaseState, hours: f32, slept: bool) {
    if hours <= 0.0 || !hours.is_finite() {
        return;
    }

    for disease in &mut state.diseases {
        disease.incubation_hours += hours;
    }

    if state.stage == VampirismStage::None {
        let turns_vampire = !state.permanently_cured
            && slept
            && state
                .diseases
                .iter()
                .any(|d| d.form_id == FORM_VAMP_DISEASE && d.incubation_hours >= 72.0);
        if turns_vampire {
            state.diseases.retain(|d| d.form_id != FORM_VAMP_DISEASE);
            state.stage = VampirismStage::Stage1_25;
            state.hours_since_feed = 0.0;
        }
    } else {
        state.hours_since_feed += hours;
        state.stage = VampirismStage::from_hours_since_feed(state.hours_since_feed);
    }
}

/// Feeds on a sleeping NPC, resetting an active vampire back to [`VampirismStage::Stage1_25`].
pub fn feed_on_sleeping_npc(state: &mut VampireDiseaseState) -> bool {
    if state.stage == VampirismStage::None {
        return false;
    }
    state.stage = VampirismStage::Stage1_25;
    state.hours_since_feed = 0.0;
    true
}

/// Canonical vampire feeding on `Game`, shared by `OP_VAMPIRE_FEED`, sleeping-NPC feeding,
/// and Vile Lair cattle feeding. Resets `game.oblivion_world.vampirism` to `Stage1_25` and
/// increments `game.oblivion_scripts.vampire_feed_count`.
pub fn feed_vampire_on_game(game: &mut Game<'_>) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    if game.oblivion_world.vampirism.stage == VampirismStage::None && game.oblivion_scripts.is_vampire {
        game.oblivion_world.vampirism.stage = VampirismStage::Stage1_25;
    }
    if game.oblivion_world.vampirism.stage != VampirismStage::None {
        feed_on_sleeping_npc(&mut game.oblivion_world.vampirism);
        game.oblivion_scripts.is_vampire = true;
        game.oblivion_scripts.vampire_has_fed = true;
        game.oblivion_scripts.vampire_feed_count =
            game.oblivion_scripts.vampire_feed_count.saturating_add(1);
        true
    } else {
        // Still bump script counter if a script explicitly invoked VampireFeed while non-vampire.
        game.oblivion_scripts.vampire_has_fed = true;
        game.oblivion_scripts.vampire_feed_count =
            game.oblivion_scripts.vampire_feed_count.saturating_add(1);
        false
    }
}

/// Permanently cures vampirism on `Game` (`PCVampire = -1`), clearing active stage and
/// blocking re-infection `[documented: UESP Oblivion:Vampirism]`.
pub fn cure_vampirism_on_game(game: &mut Game<'_>) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    let was_vampire = game.oblivion_scripts.is_vampire
        || game.oblivion_world.vampirism.stage != VampirismStage::None;
    game.oblivion_scripts.is_vampire = false;
    game.oblivion_scripts.vampire_has_fed = false;
    game.oblivion_world.vampirism.stage = VampirismStage::None;
    game.oblivion_world.vampirism.hours_since_feed = 0.0;
    game.oblivion_world.vampirism.permanently_cured = true;
    was_vampire
}

/// Canonical Chapel Altar prayer on `Game`: blocks when `infamy > fame` OR `crime_gold > 0`
/// `[documented: UESP Oblivion:Chapels]`, cures all standard diseases, and restores pools.
pub fn pray_at_chapel_altar_on_game(game: &mut Game<'_>) -> Option<ChapelPrayerOutcome> {
    if !game.is_oblivion() {
        return None;
    }
    let infamy = game.oblivion_scripts.infamy;
    let fame = game.oblivion_scripts.fame;
    if game.oblivion_scripts.crime_gold > 0 {
        return Some(ChapelPrayerOutcome::BlockedByInfamy { infamy, fame });
    }
    let obl = game.player.oblivion.as_mut()?;
    Some(pray_at_chapel_altar(
        &mut game.oblivion_world.chapel_altar,
        infamy,
        fame,
        obl,
        &mut game.oblivion_world.vampirism,
    ))
}

/// Cures all standard diseases (including unincubated Porphyric Hemophilia), leaving
/// established Vampirism intact [documented: UESP Oblivion:Disease].
pub fn cure_all_diseases(state: &mut VampireDiseaseState) -> usize {
    let removed = state.diseases.len();
    state.diseases.clear();
    removed
}

/// Outcome of praying at an Oblivion Chapel Altar of the Nine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChapelPrayerOutcome {
    Blessed {
        diseases_cured: usize,
        blessing_spell: FormId,
    },
    BlockedByInfamy {
        infamy: i32,
        fame: i32,
    },
}

/// Chapel Altar state tracking active blessing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapelAltarState {
    pub last_blessing: Option<FormId>,
}

/// Prays at a Chapel Altar: cures diseases, restores Health/Magicka/Fatigue, and grants
/// `AltarNine` (`0x00064C9D`). Blocked when `infamy > fame`
/// [documented: UESP Oblivion:Altars; observed: `Oblivion.esm` `0x00064C9D`].
pub fn pray_at_chapel_altar(
    altar: &mut ChapelAltarState,
    infamy: i32,
    fame: i32,
    char_state: &mut OblivionCharacterState,
    diseases: &mut VampireDiseaseState,
) -> ChapelPrayerOutcome {
    if infamy > fame {
        return ChapelPrayerOutcome::BlockedByInfamy { infamy, fame };
    }
    let cured = cure_all_diseases(diseases);
    char_state.health = char_state.max_health;
    char_state.magicka = char_state.max_magicka();
    char_state.fatigue = char_state.max_fatigue();
    altar.last_blessing = Some(FORM_ALTAR_NINE_BLESSING);
    ChapelPrayerOutcome::Blessed {
        diseases_cured: cured,
        blessing_spell: FORM_ALTAR_NINE_BLESSING,
    }
}

/// The Nine Divines for the Knights of the Nine Wayshrine Pilgrimage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum NineDivine {
    Akatosh,
    Arkay,
    Dibella,
    Julianos,
    Kynareth,
    Mara,
    Stendarr,
    Talos,
    Zenithar,
}

impl NineDivine {
    pub const ALL: [Self; 9] = [
        Self::Akatosh,
        Self::Arkay,
        Self::Dibella,
        Self::Julianos,
        Self::Kynareth,
        Self::Mara,
        Self::Stendarr,
        Self::Talos,
        Self::Zenithar,
    ];
}

impl From<crate::oblivion_dlc::WayshrineDeity> for NineDivine {
    fn from(d: crate::oblivion_dlc::WayshrineDeity) -> Self {
        use crate::oblivion_dlc::WayshrineDeity as W;
        match d {
            W::Akatosh => Self::Akatosh,
            W::Arkay => Self::Arkay,
            W::Dibella => Self::Dibella,
            W::Julianos => Self::Julianos,
            W::Kynareth => Self::Kynareth,
            W::Mara => Self::Mara,
            W::Stendarr => Self::Stendarr,
            W::TiberSeptim => Self::Talos,
            W::Zenithar => Self::Zenithar,
        }
    }
}

impl From<NineDivine> for crate::oblivion_dlc::WayshrineDeity {
    fn from(d: NineDivine) -> Self {
        use crate::oblivion_dlc::WayshrineDeity as W;
        match d {
            NineDivine::Akatosh => W::Akatosh,
            NineDivine::Arkay => W::Arkay,
            NineDivine::Dibella => W::Dibella,
            NineDivine::Julianos => W::Julianos,
            NineDivine::Kynareth => W::Kynareth,
            NineDivine::Mara => W::Mara,
            NineDivine::Stendarr => W::Stendarr,
            NineDivine::Talos => W::TiberSeptim,
            NineDivine::Zenithar => W::Zenithar,
        }
    }
}

/// Tracks which of the Nine Divines wayshrines the player has visited.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WayshrineTracker {
    visited: BTreeSet<NineDivine>,
}

impl WayshrineTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn visit(&mut self, divine: NineDivine) -> bool {
        self.visited.insert(divine)
    }

    pub fn visited_count(&self) -> usize {
        self.visited.len()
    }

    pub fn has_visited(&self, divine: NineDivine) -> bool {
        self.visited.contains(&divine)
    }

    pub fn all_nine_visited(&self) -> bool {
        self.visited.len() == NineDivine::ALL.len()
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use fnv_esm::raw::{write_subrecords, Node, Subrecord};
    use fnv_esm::{HeaderFormat, LoadOrder, Plugin, Schema};
    use fnv_script::FunctionTable;
    use fnv_sim::{FormStore, RefTable, SimConfig, World};
    use std::path::Path;

    fn push_tes4_header(out: &mut Vec<u8>, record_count: i32) {
        let mut hedr = Vec::new();
        hedr.extend_from_slice(&1.0f32.to_le_bytes());
        hedr.extend_from_slice(&record_count.to_le_bytes());
        hedr.extend_from_slice(&0x800u32.to_le_bytes());
        let mut payload = Vec::new();
        payload.extend_from_slice(b"HEDR");
        payload.extend_from_slice(&(hedr.len() as u16).to_le_bytes());
        payload.extend_from_slice(&hedr);
        out.extend_from_slice(b"TES4");
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&payload);
    }

    fn push_raw_record(out: &mut Vec<u8>, sig: [u8; 4], form_id: u32, tes4: bool, subs: &[Subrecord]) {
        let raw = write_subrecords(subs);
        out.extend_from_slice(&sig);
        out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&form_id.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        if !tes4 {
            out.extend_from_slice(&15u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
        }
        out.extend_from_slice(&raw);
    }

    fn push_grup(out: &mut Vec<u8>, label: &[u8; 4], gtype: u32, tes4: bool, body: &[u8]) {
        let hdr_len = if tes4 { 20 } else { 24 };
        out.extend_from_slice(b"GRUP");
        out.extend_from_slice(&((hdr_len + body.len()) as u32).to_le_bytes());
        out.extend_from_slice(label);
        out.extend_from_slice(&gtype.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        if !tes4 {
            out.extend_from_slice(&0u32.to_le_bytes());
        }
        out.extend_from_slice(body);
    }

    fn make_record(sig: [u8; 4], form_id: u32, subs: Vec<Subrecord>) -> Record {
        let mut buf = Vec::new();
        push_tes4_header(&mut buf, 1);
        push_raw_record(&mut buf, sig, form_id, true, &subs);
        let plugin = Plugin::parse(&buf, "test.esp".into()).unwrap();
        match plugin.nodes.into_iter().nth(1).unwrap() {
            Node::Record(r) => r,
            Node::Group(_) => panic!("expected single record node"),
        }
    }

    fn synthetic_game_env(tes4: bool) -> (crate::GameData, FormStore, RefTable) {
        let mut out = Vec::new();
        let mut hedr = Vec::new();
        hedr.extend_from_slice(&(if tes4 { 1.0f32 } else { 1.34f32 }).to_le_bytes());
        hedr.extend_from_slice(&4i32.to_le_bytes());
        hedr.extend_from_slice(&0x800u32.to_le_bytes());
        let mut payload = Vec::new();
        payload.extend_from_slice(b"HEDR");
        payload.extend_from_slice(&(hedr.len() as u16).to_le_bytes());
        payload.extend_from_slice(&hedr);
        out.extend_from_slice(b"TES4");
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        if !tes4 {
            out.extend_from_slice(&15u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
        }
        out.extend_from_slice(&payload);

        let mut misc_body = Vec::new();
        let mut val1 = [0u8; 8];
        val1[0..4].copy_from_slice(&1i32.to_le_bytes());
        push_raw_record(
            &mut misc_body,
            *b"MISC",
            0x0000_000F,
            tes4,
            &[
                Subrecord { sig: *b"EDID", data: b"Gold001\0".to_vec(), extended: false },
                Subrecord { sig: *b"DATA", data: val1.to_vec(), extended: false },
            ],
        );
        push_raw_record(
            &mut misc_body,
            *b"MISC",
            0x0000_7001,
            tes4,
            &[
                Subrecord { sig: *b"EDID", data: b"StolenCup\0".to_vec(), extended: false },
                Subrecord { sig: *b"DATA", data: val1.to_vec(), extended: false },
            ],
        );
        push_grup(&mut out, b"MISC", 0, tes4, &misc_body);

        let mut npc_body = Vec::new();
        push_raw_record(
            &mut npc_body,
            *b"NPC_",
            0x0000_0007,
            tes4,
            &[Subrecord { sig: *b"EDID", data: b"Player\0".to_vec(), extended: false }],
        );
        push_grup(&mut out, b"NPC_", 0, tes4, &npc_body);

        let mut cell_body = Vec::new();
        push_raw_record(
            &mut cell_body,
            *b"CELL",
            0x0000_1000,
            tes4,
            &[
                Subrecord { sig: *b"EDID", data: b"TestCell\0".to_vec(), extended: false },
                Subrecord { sig: *b"DATA", data: vec![1u8], extended: false },
            ],
        );
        let mut achr_body = Vec::new();
        push_raw_record(
            &mut achr_body,
            *b"ACHR",
            0x0000_0014,
            tes4,
            &[
                Subrecord { sig: *b"NAME", data: 0x0000_0007u32.to_le_bytes().to_vec(), extended: false },
                Subrecord { sig: *b"DATA", data: vec![0u8; 24], extended: false },
            ],
        );
        let mut persist = Vec::new();
        push_grup(&mut persist, &0x0000_1000u32.to_le_bytes(), 8, tes4, &achr_body);
        push_grup(&mut cell_body, &0x0000_1000u32.to_le_bytes(), 6, tes4, &persist);
        push_grup(&mut out, b"CELL", 0, tes4, &cell_body);

        let name = if tes4 { "Oblivion.esm" } else { "FalloutNV.esm" };
        let plugin = Plugin::parse(&out, name.into()).unwrap();
        let plugins = [plugin];
        let lo = LoadOrder::new(&plugins).unwrap();
        let schema_dir = fnv_esm::schema::schema_dir_for(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas"),
            if tes4 { HeaderFormat::Tes4 } else { HeaderFormat::Fallout },
        );
        let schema = Schema::load_dir(&schema_dir).unwrap();
        let mut forms = FormStore::build(&lo, &schema);
        forms.globals.insert(FormId(0x39), 8.0);
        forms.edids.insert("gamehour".into(), FormId(0x39));
        forms.globals.insert(FormId(0x3A), 1.0);
        forms.edids.insert("gamedayspassed".into(), FormId(0x3A));
        let refs = RefTable::build(&lo, &schema);
        let table = FunctionTable::builtin().unwrap();
        let functions: serde_json::Value =
            serde_json::from_str(fnv_script::table::FUNCTIONS_JSON).unwrap();
        let data = crate::GameData::build(&lo, &schema, table, &functions, &refs);
        (data, forms, refs)
    }

    #[test]
    fn leveled_list_decode_12_and_8_byte_and_resolve() {
        let mut lvlo_12 = Vec::new();
        lvlo_12.extend_from_slice(&1u16.to_le_bytes());
        lvlo_12.extend_from_slice(&0u16.to_le_bytes());
        lvlo_12.extend_from_slice(&0x0001_0001u32.to_le_bytes());
        lvlo_12.extend_from_slice(&2u16.to_le_bytes());
        lvlo_12.extend_from_slice(&0u16.to_le_bytes());

        let mut lvlo_8 = Vec::new();
        lvlo_8.extend_from_slice(&5u16.to_le_bytes());
        lvlo_8.extend_from_slice(&0u16.to_le_bytes());
        lvlo_8.extend_from_slice(&0x0001_0002u32.to_le_bytes());

        let rec = make_record(
            *b"LVLC",
            0x0008_F032,
            vec![
                Subrecord { sig: *b"LVLD", data: vec![0], extended: false },
                Subrecord { sig: *b"LVLF", data: vec![LeveledListFlags::CALC_ALL_LEVELS], extended: false },
                Subrecord { sig: *b"LVLO", data: lvlo_12, extended: false },
                Subrecord { sig: *b"LVLO", data: lvlo_8, extended: false },
            ],
        );

        let def = decode_leveled_list(&rec, None).unwrap();
        assert_eq!(def.kind, LeveledListKind::Creature);
        assert_eq!(def.entries.len(), 2);
        assert_eq!(def.entries[0].count, 2);
        assert_eq!(def.entries[1].count, 1);

        let pick_l1 = resolve_leveled_list(&def, 1, 42);
        assert_eq!(pick_l1, vec![(FormId(0x0001_0001), 2)]);

        let pick_l10_a = resolve_leveled_list(&def, 10, 99);
        let pick_l10_b = resolve_leveled_list(&def, 10, 99);
        assert_eq!(pick_l10_a, pick_l10_b);
        assert_eq!(pick_l10_a.len(), 1);

        let mut all_def = def.clone();
        all_def.flags = LeveledListFlags::CALC_ALL_LEVELS | LeveledListFlags::USE_ALL;
        assert_eq!(resolve_leveled_list(&all_def, 10, 1).len(), 2);

        let mut never_def = def;
        never_def.chance_none = 100;
        assert!(resolve_leveled_list(&never_def, 10, 1).is_empty());
    }

    #[test]
    fn cell_respawn_73_hours() {
        let mut tracker = CellRespawnTracker::new();
        let cell = FormId(0x0000_1234);
        assert!(!tracker.should_respawn(cell, 100.0, f64::from(DEFAULT_HOURS_TO_RESPAWN_CELL)));
        tracker.mark_cleared(cell, 10.0);
        assert!(tracker.is_cleared(cell));
        assert!(!tracker.should_respawn(cell, 82.9, f64::from(DEFAULT_HOURS_TO_RESPAWN_CELL)));
        assert!(tracker.should_respawn(cell, 83.0, f64::from(DEFAULT_HOURS_TO_RESPAWN_CELL)));
        tracker.mark_respawned(cell, 83.0);
        assert!(!tracker.is_cleared(cell));
    }

    #[test]
    fn fact_aidt_decode_and_real_hostility() {
        let mut xnam = Vec::new();
        xnam.extend_from_slice(&0x0003_486Fu32.to_le_bytes());
        xnam.extend_from_slice(&(-50i32).to_le_bytes());
        let fact_rec = make_record(
            *b"FACT",
            0x0001_F1A6,
            vec![
                Subrecord { sig: *b"DATA", data: vec![0x02], extended: false },
                Subrecord { sig: *b"XNAM", data: xnam, extended: false },
            ],
        );
        let fact = decode_faction(&fact_rec, None).unwrap();
        assert_eq!(fact.flags, 0x02);
        assert_eq!(fact.reactions.len(), 1);
        assert_eq!(fact.reactions[0].modifier, -50);

        let mut aidt_bytes = [0u8; 12];
        aidt_bytes[0] = 5; // aggression
        aidt_bytes[1] = 80; // confidence
        aidt_bytes[2] = 50; // energy
        aidt_bytes[3] = 50; // responsibility
        aidt_bytes[4..8].copy_from_slice(&0x0001u32.to_le_bytes());
        aidt_bytes[8] = 14; // teaches Blade
        aidt_bytes[9] = 75; // max_training
        let ai = decode_aidt(&aidt_bytes).unwrap();
        assert_eq!(ai.teaches, Some(14));
        assert_eq!(ai.max_training, 75);

        assert_eq!(
            evaluate_hostility(&ai, &[fact.clone()], &[FormId(0x0003_486F)], 50, 0, false, false, 1.0),
            HostilityVerdict::Hostile
        );
        assert_eq!(
            evaluate_hostility(&ai, &[fact], &[FormId(0x0009_9999)], 70, 0, false, false, 1.0),
            HostilityVerdict::Friendly
        );

        let coward = AiData { confidence: 10, ..ai };
        assert_eq!(
            evaluate_hostility(&coward, &[], &[], 50, 100, true, false, 0.5),
            HostilityVerdict::Neutral
        );
        assert_eq!(
            evaluate_hostility(&coward, &[], &[], 50, I_CRIME_GOLD_ATTACK_MIN, true, false, 0.5),
            HostilityVerdict::Flee
        );
    }

    #[test]
    fn essential_knockout_escort_chatter_and_shop_hours() {
        let mut ess = EssentialNpcState::Conscious;
        let hp = damage_essential_npc(&mut ess, 50.0, 999.0, 10.0);
        assert_eq!(hp, 1.0);
        assert!(matches!(ess, EssentialNpcState::Unconscious { .. }));
        assert!(!tick_essential_knockout(&mut ess, 5.0));
        assert!(tick_essential_knockout(&mut ess, 6.0));
        assert_eq!(ess, EssentialNpcState::Conscious);

        let mut escort = EscortFollowerState::Following;
        assert!(update_escort_across_door(&mut escort, 2, 1, false));
        assert_eq!(escort, EscortFollowerState::FollowingThroughDoor { target_cell: 2 });
        assert!(update_escort_across_door(&mut escort, 2, 2, true));
        assert_eq!(escort, EscortFollowerState::Following);

        let mut waiting = EscortFollowerState::Waiting;
        assert!(!update_escort_across_door(&mut waiting, 5, 1, false));
        assert_eq!(waiting, EscortFollowerState::Waiting);

        let mut chatter = ChatterScheduler::new(10.0);
        let topics = ["Mudcrabs", "Imperial City", "Kvatch"];
        let first = chatter.tick(0.0, &topics, 7).unwrap();
        assert!(chatter.tick(3.0, &topics, 7).is_none());
        let second = chatter.tick(10.0, &topics, 7).unwrap();
        assert_ne!(first, second);

        let shop = ShopHours::default();
        assert!(shop.is_open(12.0));
        assert!(!shop.is_open(23.0));
        assert!(shop.is_trespassing(23.0, true, false));
        assert!(!shop.is_trespassing(23.0, true, true));
    }

    #[test]
    fn all_21_skills_xp_level_up_quotes_and_84_perks() {
        let events = [
            SkillUseEvent::BladeHit,
            SkillUseEvent::BluntHit,
            SkillUseEvent::HandToHandHit,
            SkillUseEvent::BowHit,
            SkillUseEvent::BlockSuccess,
            SkillUseEvent::HeavyArmorHit,
            SkillUseEvent::LightArmorHit,
            SkillUseEvent::ArmorerRepair,
            SkillUseEvent::AthleticsRunTick,
            SkillUseEvent::AthleticsSwimTick,
            SkillUseEvent::AcrobaticsJump,
            SkillUseEvent::AcrobaticsFall,
            SkillUseEvent::DestructionHit,
            SkillUseEvent::RestorationCast,
            SkillUseEvent::AlterationCast,
            SkillUseEvent::ConjurationCast,
            SkillUseEvent::IllusionCast,
            SkillUseEvent::MysticismCast,
            SkillUseEvent::AlchemyCraft,
            SkillUseEvent::MercantileTrade,
            SkillUseEvent::SecurityPickSuccess,
            SkillUseEvent::SecurityBreak,
            SkillUseEvent::SneakAvoidTick,
            SkillUseEvent::SneakPickpocket,
            SkillUseEvent::SpeechcraftPersuade,
        ];
        let mut seen = BTreeSet::new();
        for ev in events {
            let (skill, xp) = skill_use_xp(ev);
            assert!(xp > 0.0);
            seen.insert(skill);
        }
        assert_eq!(seen.len(), 21);

        assert_eq!(MASTERY_PERKS.len(), 84);
        for skill in OblivionSkill::ALL {
            assert!(mastery_perk(skill, 24).is_none());
            assert_eq!(mastery_perk(skill, 25).unwrap().tier, MasteryTier::Apprentice);
            assert_eq!(mastery_perk(skill, 50).unwrap().tier, MasteryTier::Journeyman);
            assert_eq!(mastery_perk(skill, 75).unwrap().tier, MasteryTier::Expert);
            assert_eq!(mastery_perk(skill, 100).unwrap().tier, MasteryTier::Master);
            assert_eq!(unlocked_mastery_perks(skill, 100).len(), 4);
        }

        let mut quotes = BTreeSet::new();
        for lvl in 2..=20 {
            let q = level_up_lore_quote(lvl);
            assert!(!q.is_empty());
            assert!(quotes.insert(q), "duplicate level-up quote at level {lvl}");
        }
        assert!(!level_up_lore_quote(21).is_empty());

        let mut st = OblivionCharacterState::default();
        let (_, _) = apply_skill_use_event(&mut st, SkillUseEvent::BladeHit);
        st.major_skill_ups_since_level = 10;
        assert_eq!(
            SleepLevelUpSession::begin_sleep(&mut st, false, false, 8),
            Err(SleepLevelUpError::NotABed)
        );
        assert_eq!(
            SleepLevelUpSession::begin_sleep(&mut st, true, true, 8),
            Err(SleepLevelUpError::EnemiesNearby)
        );
        let session = SleepLevelUpSession::begin_sleep(&mut st, true, false, 8).unwrap();
        assert!(session.ready_to_level_up);
        assert_eq!(session.pending_new_level, 2);
        let new_lvl = session
            .commit(
                &mut st,
                [
                    OblivionAttribute::Strength,
                    OblivionAttribute::Endurance,
                    OblivionAttribute::Luck,
                ],
            )
            .unwrap();
        assert_eq!(new_lvl, 2);
    }

    #[test]
    fn stealth_pickpocket_fences_evidence_and_arrest_fnv_guard() {
        assert_eq!(sneak_attack_multiplier(SneakAttackKind::OneHandedMelee, 24), 4.0);
        assert_eq!(sneak_attack_multiplier(SneakAttackKind::OneHandedMelee, 25), 6.0);
        assert_eq!(sneak_attack_multiplier(SneakAttackKind::Bow, 24), 2.0);
        assert_eq!(sneak_attack_multiplier(SneakAttackKind::Bow, 25), 3.0);

        let hidden_in = StealthEyeInputs {
            light_level: 10.0,
            boot_weight: 0.0,
            moving: false,
            running: false,
            sneaking: true,
            target_sleeping: true,
            target_in_combat: false,
            distance: 500.0,
            has_los: false,
            sneak_skill: 80,
            chameleon_pct: 25.0,
        };
        assert_eq!(compute_stealth_detection(&hidden_in).1, StealthStatus::Hidden);

        let loud_in = StealthEyeInputs {
            light_level: 100.0,
            boot_weight: 30.0,
            moving: true,
            running: true,
            sneaking: true,
            target_sleeping: false,
            target_in_combat: true,
            distance: 100.0,
            has_los: true,
            sneak_skill: 10,
            chameleon_pct: 0.0,
        };
        assert_eq!(compute_stealth_detection(&loud_in).1, StealthStatus::Detected);

        let pp_max = pickpocket_success_chance(100, 5, 1, 0.0, true);
        assert!((pp_max - F_PICKPOCKET_MAX_CHANCE).abs() < 1e-4);
        assert!(pickpocket_success_chance(5, 100, 1000, 50.0, false) >= 0.0);

        assert!(!fence_sell_allowed(true, false, 100, 600));
        assert!(fence_sell_allowed(true, true, 100, 600));
        assert!(!fence_sell_allowed(true, true, 700, 600));
        assert_eq!(FenceTier::unlocked_for_total(100), Some(FenceTier::LucianaGalena));

        let mut stolen = StolenInventory::new();
        stolen.add(FormId(0x0005_0001), 3);
        let mut evidence = EvidenceChest::new();
        evidence.store(stolen.take_all());
        assert_eq!(evidence.count(FormId(0x0005_0001)), 3);
        let reclaimed = evidence.reclaim_evidence();
        assert_eq!(reclaimed.get(&FormId(0x0005_0001)), Some(&3));
        assert!(evidence.is_empty());

        // Zero FNV state change: non-Oblivion arrest_flow must be a strict no-op.
        let (fnv_data, fnv_forms, fnv_refs) = synthetic_game_env(false);
        let fnv_world = World::new(&fnv_forms, &fnv_refs, SimConfig::default());
        let mut fnv_game = Game::new(&fnv_data, fnv_world, crate::GameConfig::default());
        let mut stolen2 = StolenInventory::new();
        stolen2.add(FormId(0x0000_7001), 1);
        let mut ev2 = EvidenceChest::new();
        let outcome = arrest_flow(
            &mut fnv_game,
            FormId(0x0001),
            ArrestChoice::GoToJail,
            50,
            10,
            0,
            &mut stolen2,
            &mut ev2,
            &[],
            1,
        );
        assert_eq!(outcome, ArrestOutcome::NotOblivion);
        assert_eq!(stolen2.count(FormId(0x0000_7001)), 1);
        assert!(ev2.is_empty());

        // Oblivion GoToJail preserves confiscated stolen items in EvidenceChest for reclaim.
        let (obl_data, obl_forms, obl_refs) = synthetic_game_env(true);
        let mut obl_world = World::new(&obl_forms, &obl_refs, SimConfig::default());
        let _ = obl_world.add_item(FormId::PLAYER_REF, FormId(0x0000_7001), 2);
        let mut obl_game = Game::new(&obl_data, obl_world, crate::GameConfig::default());
        obl_game.player.oblivion = Some(OblivionCharacterState::default());
        obl_game.oblivion_scripts.crime_gold = 250;
        let mut obl_stolen = StolenInventory::new();
        obl_stolen.add(FormId(0x0000_7001), 2);
        let mut obl_ev = EvidenceChest::new();
        let jail = arrest_flow(
            &mut obl_game,
            FormId(0x0000_9999),
            ArrestChoice::GoToJail,
            50,
            10,
            2,
            &mut obl_stolen,
            &mut obl_ev,
            &[],
            7,
        );
        assert!(matches!(jail, ArrestOutcome::WentToJail { days_served: 3, .. }));
        assert_eq!(obl_stolen.total_units(), 0);
        assert_eq!(obl_ev.count(FormId(0x0000_7001)), 2);
        let got_back = obl_ev.reclaim_evidence();
        assert_eq!(got_back.get(&FormId(0x0000_7001)), Some(&2));
    }

    #[test]
    fn horse_armor_and_bounty_and_bone_constants() {
        assert_eq!(HORSE_ATTACH_BONE, "Bip02 Spine1");
        assert_eq!(steal_horse_bounty(), 250);
        let def = HorseDef {
            form_id: FormId(0x0003_2BF4),
            name: "Shadowmere".to_string(),
            speed_mult: 1.8,
        };
        let mut horse = HorseState::from_def(&def, 500.0, true, true);
        equip_horse_armor(&mut horse, HorseArmorKind::Elven);
        assert_eq!(horse.max_health, 750.0);
        assert_eq!(horse.armor.mesh_path(), Some(HORSE_ARMOR_ELVEN_NIF));
        assert!(horse_effective_speed(&horse, 50) > 1.8);
        assert_eq!(
            mounted_fast_travel_check(&FastTravelCheck {
                mounted: true,
                ..FastTravelCheck::default()
            }),
            Ok(())
        );
    }

    #[test]
    fn interactive_world_flora_stones_traps_fall_vamp_altars_wayshrines() {
        let mut nirn = FloraNode {
            form_id: FORM_NIRNROOT_PLANT,
            ingredient: FORM_NIRNROOT_INGREDIENT,
            is_nirnroot: true,
            harvested: false,
            respawn_hour: None,
            position: [0.0, 0.0, 0.0],
        };
        assert_eq!(NirnrootTracker::hum_sfx_for_distance(&nirn, 500.0), Some(SFX_NIRNROOT_HUM));
        assert_eq!(nirn.harvest(0.0, 73.0), Some(FORM_NIRNROOT_INGREDIENT));
        assert_eq!(nirn.harvest(500.0, 73.0), None);
        assert_eq!(NirnrootTracker::hum_sfx_for_distance(&nirn, 10.0), None);

        let mut st = OblivionCharacterState::default();
        st.magicka = 5.0;
        assert!(use_welkynd_stone(&mut st) > 0.0);
        assert_eq!(st.magicka, st.max_magicka());

        let mut charges = [(10.0, 100.0), (50.0, 50.0)];
        assert_eq!(use_varla_stone(&mut charges), 1);
        assert_eq!(charges[0].0, 100.0);

        let mut trap = AyleidTrapState::new(AyleidTrapKind::SwingingBlade, 35.0, 5.0);
        assert_eq!(trap.trigger(), Some(35.0));
        assert_eq!(trap.trigger(), None);
        assert!(!trap.tick_reset(2.0));
        assert!(trap.tick_reset(3.5));
        assert!(trap.armed);

        let mut elev = MovingMechanism::new(MovingMechanismKind::Elevator, 0.5);
        elev.activate();
        assert!((elev.tick(1.0) - 0.5).abs() < 1e-4);
        assert!((elev.tick(2.0) - 1.0).abs() < 1e-4);

        assert_eq!(fall_damage(0.5, 50, 1.0), 0.0);
        assert!(fall_damage(2.0, 10, 1.0) > fall_damage(2.0, 90, 1.0));

        let drop = ItemDropDescriptor::new(
            FORM_WELKYND_STONE,
            1,
            [1.0, 2.0, 3.0],
            [0.0, 0.0, -1.0],
            DropMaterial::Stone,
            DropWeightClass::Light,
        );
        assert_eq!(
            drop.physics_sfx,
            "sound\\fx\\phy\\genericcollisions\\stone\\light\\phy_stone_l_01.wav"
        );

        let mut vd = VampireDiseaseState {
            diseases: vec![ActiveDisease {
                form_id: FORM_VAMP_DISEASE,
                name: "Porphyric Hemophilia".to_string(),
                incubation_hours: 0.0,
                drained_attrs: Vec::new(),
            }],
            ..VampireDiseaseState::default()
        };
        advance_disease_hours(&mut vd, 72.0, true);
        assert_eq!(vd.stage, VampirismStage::Stage1_25);
        assert_eq!(vd.stage.sun_damage_per_sec(), 0.0);
        advance_disease_hours(&mut vd, 72.0, false);
        assert_eq!(vd.stage, VampirismStage::Stage4_100);
        assert_eq!(vd.stage.sun_damage_per_sec(), 8.0);
        assert_eq!(vd.stage.attribute_bonus(), 20);
        assert!(feed_on_sleeping_npc(&mut vd));
        assert_eq!(vd.stage, VampirismStage::Stage1_25);

        let mut altar = ChapelAltarState::default();
        assert!(matches!(
            pray_at_chapel_altar(&mut altar, 10, 5, &mut st, &mut vd),
            ChapelPrayerOutcome::BlockedByInfamy { .. }
        ));
        vd.diseases.push(ActiveDisease {
            form_id: FORM_DISEASE_ROCKJOINT,
            name: "Rockjoint".to_string(),
            incubation_hours: 1.0,
            drained_attrs: vec![(OblivionAttribute::Agility, 10)],
        });
        assert!(matches!(
            pray_at_chapel_altar(&mut altar, 2, 10, &mut st, &mut vd),
            ChapelPrayerOutcome::Blessed { diseases_cured: 1, blessing_spell: FORM_ALTAR_NINE_BLESSING }
        ));

        let mut ws = WayshrineTracker::new();
        for div in NineDivine::ALL {
            assert!(!ws.all_nine_visited());
            ws.visit(div);
        }
        assert!(ws.all_nine_visited());
    }
}
