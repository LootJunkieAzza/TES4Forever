//! Pure-Rust Native Oblivion (TES4) rules for Wave 13 UESP parity gaps:
//! - `GAP-34`: 15 Daedric Shrine level gates, offerings, time windows, `MQ08` *Blood of the Daedra*
//!   artifact eligibility/exclusions, `Hermaeus Mora` 10-race soul capture & *Oghma Infinium*.
//! - `GAP-35`: Guild suspension / 3-strike permanent expulsion (`FG00Expulsion`, `MGExpulsion01/02`,
//!   `DarkExile` 1/2/3, Thieves Guild Blood Price) & Imperial City Arena 2-strike Raiment DQ.
//! - `GAP-37`: Shivering Isles deep mechanics (immortal Obelisk Priests & 3-Heart Crystal Chest,
//!   Felldew addiction & base-attribute withdrawal over-100 quirk, Staff of Sheogorath `20,000`
//!   charge `Hold`/`Release`, separate SI bounty / `Aichan` / `Corpserot Passage` / Punishment Point).
//! - `GAP-38`: Official Plug-in DLC signature mechanics (Orrery 8 moon-phase Greater Powers,
//!   Vile Lair Shrine of Sithis / Dark Minion / Chokeberry, Frostcrag `Alchemical Brilliance`,
//!   Thieves Den Security Training Chest & trainer cap `75`, Mehrunes' Razor Luck-scaled banishing
//!   & Beating Heart, Knights of the Nine Priory relic armor-stand level upgrade, Spell Tomes `25%`
//!   scroll replacement & consume-if-known; Horse Armor references `living_world` / `GAP-33`).
//!
//! Zero dependency on `fnv-game` or engine crates. All FormIDs, EditorIDs, thresholds, and formulas
//! come directly from public UESP Oblivion & Shivering Isles documentation.

use crate::living_world::HORSE_ARMOR_MAX_HEALTH_CAP;
use crate::rpg::{OblivionAttribute, OblivionCharacterState, OblivionSkill};
use fnv_sim::FormId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

// ============================================================================
// GAP-34 · 15 Daedric Shrines, Offerings, MQ08 Blood of the Daedra & Oghma Infinium
// ============================================================================

/// The 15 Cyrodiil Daedric Princes with base-game shrine quests
/// [documented: UESP Oblivion:Daedric Quests].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum DaedricPrince {
    Azura,
    Boethia,
    ClavicusVile,
    HermaeusMora,
    Hircine,
    Malacath,
    Mephala,
    Meridia,
    MolagBal,
    Namira,
    Nocturnal,
    Peryite,
    Sanguine,
    Sheogorath,
    Vaermina,
}

impl DaedricPrince {
    pub const ALL: [Self; 15] = [
        Self::Azura,
        Self::Boethia,
        Self::ClavicusVile,
        Self::HermaeusMora,
        Self::Hircine,
        Self::Malacath,
        Self::Mephala,
        Self::Meridia,
        Self::MolagBal,
        Self::Namira,
        Self::Nocturnal,
        Self::Peryite,
        Self::Sanguine,
        Self::Sheogorath,
        Self::Vaermina,
    ];
}

// Verified base-game `Oblivion.esm` Daedric Artifact FormIDs
// [documented: UESP Oblivion:Artifacts / Oblivion:Staves / Oblivion:Blood of the Daedra].
pub const ARTIFACT_AZURAS_STAR: FormId = FormId(0x0000_0193);
pub const ARTIFACT_SKELETON_KEY: FormId = FormId(0x0000_000B);
pub const ARTIFACT_RING_OF_NAMIRA: FormId = FormId(0x0001_C10A);
pub const ARTIFACT_MASQUE_CLAVICUS_VILE: FormId = FormId(0x0002_28EE);
pub const ARTIFACT_SANGUINE_ROSE: FormId = FormId(0x0002_28EF);
pub const ARTIFACT_WABBAJACK: FormId = FormId(0x0002_28F0);
pub const ARTIFACT_OGHMA_INFINIUM: FormId = FormId(0x0002_28F1);
pub const ARTIFACT_GOLDBRAND: FormId = FormId(0x0002_7105);
pub const ARTIFACT_SAVIOURS_HIDE: FormId = FormId(0x0002_7107);
pub const ARTIFACT_EBONY_BLADE: FormId = FormId(0x0002_7109);
pub const ARTIFACT_RING_OF_KHAJIITI: FormId = FormId(0x0002_7110);
pub const ARTIFACT_SKULL_OF_CORRUPTION: FormId = FormId(0x0002_7116);
pub const ARTIFACT_MACE_OF_MOLAG_BAL: FormId = FormId(0x0002_7117);
pub const ARTIFACT_SPELL_BREAKER: FormId = FormId(0x0008_97C2);
pub const ARTIFACT_VOLENDRUNG: FormId = FormId(0x0009_DB4F);

// Verified Daedric-origin items explicitly EXCLUDED from `MQ08` *Blood of the Daedra*
// [documented: UESP Oblivion:Blood of the Daedra].
pub const EXCLUDED_UMBRA: FormId = FormId(0x0002_6B22);
pub const EXCLUDED_GRAY_COWL: FormId = FormId(0x0002_2E81);
pub const EXCLUDED_STAFF_OF_EVERSCAMP: FormId = FormId(0x0004_F790);
pub const EXCLUDED_STAFF_OF_SHEOGORATH: FormId = FormId(0x0004_FD09);
/// Plugin-local ID for `Mehrunes' Razor` (`DLCMehrunesRazor.esp`).
pub const LOCAL_MEHRUNES_RAZOR: u32 = 0x00_1AB0;

/// Exactly 15 Daedric artifacts satisfy Martin's `MQ08` *Blood of the Daedra* request
/// [documented: UESP Oblivion:Blood of the Daedra].
pub const MQ08_ELIGIBLE_ARTIFACTS: [FormId; 15] = [
    ARTIFACT_AZURAS_STAR,
    ARTIFACT_EBONY_BLADE,
    ARTIFACT_GOLDBRAND,
    ARTIFACT_MACE_OF_MOLAG_BAL,
    ARTIFACT_MASQUE_CLAVICUS_VILE,
    ARTIFACT_OGHMA_INFINIUM,
    ARTIFACT_RING_OF_KHAJIITI,
    ARTIFACT_RING_OF_NAMIRA,
    ARTIFACT_SANGUINE_ROSE,
    ARTIFACT_SAVIOURS_HIDE,
    ARTIFACT_SKELETON_KEY,
    ARTIFACT_SKULL_OF_CORRUPTION,
    ARTIFACT_SPELL_BREAKER,
    ARTIFACT_VOLENDRUNG,
    ARTIFACT_WABBAJACK,
];

/// Verified base-game `Oblivion.esm` shrine offering item FormIDs
/// [documented: UESP Oblivion:Ingredients / Oblivion:Miscellaneous Items].
pub const ITEM_GLOW_DUST: FormId = FormId(0x0001_EBE8);
pub const ITEM_DAEDRA_HEART: FormId = FormId(0x0001_EC8F);
pub const ITEM_TROLL_FAT: FormId = FormId(0x0002_6B5C);
pub const ITEM_NIGHTSHADE: FormId = FormId(0x0003_3688);
pub const ITEM_CYRODILIC_BRANDY: FormId = FormId(0x0003_3569);
pub const ITEM_LETTUCE: FormId = FormId(0x0003_3681);
pub const ITEM_YARN_A: FormId = FormId(0x0002_5205);
pub const ITEM_YARN_B: FormId = FormId(0x0002_5206);
pub const ITEM_LESSER_SOUL_GEM_EMPTY: FormId = FormId(0x0002_3D69);
pub const ITEM_LESSER_SOUL_GEM_PETTY: FormId = FormId(0x0003_82D2);
pub const ITEM_LESSER_SOUL_GEM_LESSER: FormId = FormId(0x0003_82D3);
pub const ITEM_BLACK_SOUL_GEM_EMPTY: FormId = FormId(0x0000_0192);
pub const ITEM_BLACK_SOUL_GEM_GRAND: FormId = FormId(0x0003_82E0);
pub const ITEM_BLACK_SOUL_GEM_ALT_A: FormId = FormId(0x0003_C7FC);
pub const ITEM_BLACK_SOUL_GEM_ALT_B: FormId = FormId(0x0001_EC14);
/// Regular Bonemeal only — Meridia rejects rare Bonemeal (`0x00048734`)
/// [documented: UESP Oblivion:Meridia].
pub const ITEM_BONEMEAL_REGULAR: FormId = FormId(0x0001_EBFF);
pub const ITEM_ECTOPLASM: FormId = FormId(0x0001_EBFE);
pub const ITEM_MORT_FLESH: FormId = FormId(0x0003_3685);
pub const ITEM_WOLF_PELT: FormId = FormId(0x0002_28E2);
pub const ITEM_BEAR_PELT: FormId = FormId(0x0002_28E3);
pub const ITEM_LION_PELT: FormId = FormId(0x0002_28E4);
pub const ITEM_GOLD_001: FormId = FormId(0x0000_000F);

/// Offering groups for Daedric shrines accepting alternate variants.
pub const OFFERING_HIRCINE_PELTS: &[FormId] = &[ITEM_WOLF_PELT, ITEM_BEAR_PELT];
pub const OFFERING_MERIDIA_UNDEAD: &[FormId] =
    &[ITEM_BONEMEAL_REGULAR, ITEM_ECTOPLASM, ITEM_MORT_FLESH];
pub const OFFERING_YARN: &[FormId] = &[ITEM_YARN_A, ITEM_YARN_B];
pub const OFFERING_LESSER_SOUL_GEM: &[FormId] = &[
    ITEM_LESSER_SOUL_GEM_EMPTY,
    ITEM_LESSER_SOUL_GEM_PETTY,
    ITEM_LESSER_SOUL_GEM_LESSER,
];
pub const OFFERING_BLACK_SOUL_GEM: &[FormId] = &[
    ITEM_BLACK_SOUL_GEM_EMPTY,
    ITEM_BLACK_SOUL_GEM_GRAND,
    ITEM_BLACK_SOUL_GEM_ALT_A,
    ITEM_BLACK_SOUL_GEM_ALT_B,
];

/// Time-of-day requirement for activating a Daedric shrine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShrineTimeWindow {
    Any,
    /// Dawn (`5:00–7:00 AM`) or Dusk (`5:00–7:00 PM`) [documented: UESP Oblivion:Azura].
    DawnOrDusk,
    /// Midnight to Dawn (`0:00–6:00 AM`) [documented: UESP Oblivion:Mephala].
    MidnightToDawn,
}

impl ShrineTimeWindow {
    pub fn matches_hour(self, game_hour: f32) -> bool {
        let h = game_hour.rem_euclid(24.0);
        match self {
            Self::Any => true,
            Self::DawnOrDusk => (5.0..=7.0).contains(&h) || (17.0..=19.0).contains(&h),
            Self::MidnightToDawn => (0.0..=6.0).contains(&h),
        }
    }
}

/// Offering or stat requirement to begin a Daedric shrine quest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DaedricOffering {
    None,
    Gold(i32),
    Item { form_id: FormId, count: i32 },
    /// Any one item from `variants`.
    AnyOf(&'static [FormId]),
    /// Every group must have at least one matching variant in inventory (e.g. Sheogorath).
    AllGroups(&'static [&'static [FormId]]),
    /// Namira requires Personality `<= 20` [documented: UESP Oblivion:Namira].
    PersonalityAtMost(i32),
}

/// Full specification of one of the 15 base-game Daedric shrine quests
/// [documented: UESP Oblivion:Daedric Quests].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DaedricShrineDef {
    pub prince: DaedricPrince,
    pub quest_editor_id: &'static str,
    pub min_level: u16,
    pub time_window: ShrineTimeWindow,
    pub offering: DaedricOffering,
    pub reward_artifact: FormId,
    pub reward_name: &'static str,
    pub requires_all_other_daedric: bool,
    pub requires_mq08_started: bool,
}

const SHEOGORATH_GROUPS: &[&[FormId]] =
    &[&[ITEM_LETTUCE], OFFERING_LESSER_SOUL_GEM, OFFERING_YARN];

pub const DAEDRIC_SHRINES: [DaedricShrineDef; 15] = [
    DaedricShrineDef {
        prince: DaedricPrince::Azura,
        quest_editor_id: "DAAzura",
        min_level: 2,
        time_window: ShrineTimeWindow::DawnOrDusk,
        offering: DaedricOffering::Item {
            form_id: ITEM_GLOW_DUST,
            count: 1,
        },
        reward_artifact: ARTIFACT_AZURAS_STAR,
        reward_name: "Azura's Star",
        requires_all_other_daedric: false,
        requires_mq08_started: false,
    },
    DaedricShrineDef {
        prince: DaedricPrince::Sheogorath,
        quest_editor_id: "DASheogorath",
        min_level: 2,
        time_window: ShrineTimeWindow::Any,
        offering: DaedricOffering::AllGroups(SHEOGORATH_GROUPS),
        reward_artifact: ARTIFACT_WABBAJACK,
        reward_name: "Wabbajack",
        requires_all_other_daedric: false,
        requires_mq08_started: false,
    },
    DaedricShrineDef {
        prince: DaedricPrince::Namira,
        quest_editor_id: "DANamira",
        min_level: 5,
        time_window: ShrineTimeWindow::Any,
        offering: DaedricOffering::PersonalityAtMost(20),
        reward_artifact: ARTIFACT_RING_OF_NAMIRA,
        reward_name: "Ring of Namira",
        requires_all_other_daedric: false,
        requires_mq08_started: false,
    },
    DaedricShrineDef {
        prince: DaedricPrince::Vaermina,
        quest_editor_id: "DAVaermina",
        min_level: 5,
        time_window: ShrineTimeWindow::Any,
        offering: DaedricOffering::AnyOf(OFFERING_BLACK_SOUL_GEM),
        reward_artifact: ARTIFACT_SKULL_OF_CORRUPTION,
        reward_name: "Skull of Corruption",
        requires_all_other_daedric: false,
        requires_mq08_started: false,
    },
    DaedricShrineDef {
        prince: DaedricPrince::Sanguine,
        quest_editor_id: "DASanguine",
        min_level: 8,
        time_window: ShrineTimeWindow::Any,
        offering: DaedricOffering::Item {
            form_id: ITEM_CYRODILIC_BRANDY,
            count: 1,
        },
        reward_artifact: ARTIFACT_SANGUINE_ROSE,
        reward_name: "Sanguine Rose",
        requires_all_other_daedric: false,
        requires_mq08_started: false,
    },
    DaedricShrineDef {
        prince: DaedricPrince::Malacath,
        quest_editor_id: "DAMalacath",
        min_level: 10,
        time_window: ShrineTimeWindow::Any,
        offering: DaedricOffering::Item {
            form_id: ITEM_TROLL_FAT,
            count: 1,
        },
        reward_artifact: ARTIFACT_VOLENDRUNG,
        reward_name: "Volendrung",
        requires_all_other_daedric: false,
        requires_mq08_started: false,
    },
    DaedricShrineDef {
        prince: DaedricPrince::Meridia,
        quest_editor_id: "DAMeridia",
        min_level: 10,
        time_window: ShrineTimeWindow::Any,
        offering: DaedricOffering::AnyOf(OFFERING_MERIDIA_UNDEAD),
        reward_artifact: ARTIFACT_RING_OF_KHAJIITI,
        reward_name: "Ring of Khajiiti",
        requires_all_other_daedric: false,
        requires_mq08_started: false,
    },
    DaedricShrineDef {
        prince: DaedricPrince::Nocturnal,
        quest_editor_id: "DANocturnal",
        min_level: 10,
        time_window: ShrineTimeWindow::Any,
        offering: DaedricOffering::None,
        reward_artifact: ARTIFACT_SKELETON_KEY,
        reward_name: "Skeleton Key",
        requires_all_other_daedric: false,
        requires_mq08_started: false,
    },
    DaedricShrineDef {
        prince: DaedricPrince::Peryite,
        quest_editor_id: "DAPeryite",
        min_level: 10,
        time_window: ShrineTimeWindow::Any,
        offering: DaedricOffering::None,
        reward_artifact: ARTIFACT_SPELL_BREAKER,
        reward_name: "Spell Breaker",
        requires_all_other_daedric: false,
        requires_mq08_started: false,
    },
    DaedricShrineDef {
        prince: DaedricPrince::Mephala,
        quest_editor_id: "DAMephala",
        min_level: 15,
        time_window: ShrineTimeWindow::MidnightToDawn,
        offering: DaedricOffering::Item {
            form_id: ITEM_NIGHTSHADE,
            count: 1,
        },
        reward_artifact: ARTIFACT_EBONY_BLADE,
        reward_name: "Ebony Blade",
        requires_all_other_daedric: false,
        requires_mq08_started: false,
    },
    DaedricShrineDef {
        prince: DaedricPrince::Hircine,
        quest_editor_id: "DAHircine",
        min_level: 17,
        time_window: ShrineTimeWindow::Any,
        offering: DaedricOffering::AnyOf(OFFERING_HIRCINE_PELTS),
        reward_artifact: ARTIFACT_SAVIOURS_HIDE,
        reward_name: "Saviour's Hide",
        requires_all_other_daedric: false,
        requires_mq08_started: false,
    },
    DaedricShrineDef {
        prince: DaedricPrince::MolagBal,
        quest_editor_id: "DAMolagBal",
        min_level: 17,
        time_window: ShrineTimeWindow::Any,
        offering: DaedricOffering::Item {
            form_id: ITEM_LION_PELT,
            count: 1,
        },
        reward_artifact: ARTIFACT_MACE_OF_MOLAG_BAL,
        reward_name: "Mace of Molag Bal",
        requires_all_other_daedric: false,
        requires_mq08_started: false,
    },
    DaedricShrineDef {
        prince: DaedricPrince::Boethia,
        quest_editor_id: "DABoethia",
        min_level: 20,
        time_window: ShrineTimeWindow::Any,
        offering: DaedricOffering::Item {
            form_id: ITEM_DAEDRA_HEART,
            count: 1,
        },
        reward_artifact: ARTIFACT_GOLDBRAND,
        reward_name: "Goldbrand",
        requires_all_other_daedric: false,
        requires_mq08_started: false,
    },
    DaedricShrineDef {
        prince: DaedricPrince::ClavicusVile,
        quest_editor_id: "DAClavicusVile",
        min_level: 20,
        time_window: ShrineTimeWindow::Any,
        offering: DaedricOffering::Gold(500),
        reward_artifact: ARTIFACT_MASQUE_CLAVICUS_VILE,
        reward_name: "Masque of Clavicus Vile",
        requires_all_other_daedric: false,
        requires_mq08_started: false,
    },
    DaedricShrineDef {
        prince: DaedricPrince::HermaeusMora,
        quest_editor_id: "DAHermaeusMora",
        min_level: 20,
        time_window: ShrineTimeWindow::Any,
        offering: DaedricOffering::None,
        reward_artifact: ARTIFACT_OGHMA_INFINIUM,
        reward_name: "Oghma Infinium",
        requires_all_other_daedric: true,
        requires_mq08_started: true,
    },
];

/// Returns the static definition for a Daedric shrine.
pub fn daedric_shrine_def(prince: DaedricPrince) -> &'static DaedricShrineDef {
    DAEDRIC_SHRINES
        .iter()
        .find(|d| d.prince == prince)
        .expect("all 15 Daedric princes present in DAEDRIC_SHRINES")
}

/// Result of attempting to activate a Daedric shrine statue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DaedricShrineCheck {
    Eligible,
    AlreadyCompleted,
    LevelTooLow { required: u16, actual: u16 },
    WrongTimeOfDay,
    PersonalityTooHigh { max_allowed: i32, actual: i32 },
    MissingOtherDaedricQuests { completed: usize, required: usize },
    RequiresMq08Started,
    MissingOffering,
}

/// Evaluates whether the player meets every vanilla prerequisite for `prince`'s shrine.
#[allow(clippy::too_many_arguments)]
pub fn check_daedric_shrine_eligibility(
    prince: DaedricPrince,
    player_level: u16,
    player_personality: i32,
    game_hour: f32,
    mq08_started: bool,
    completed_shrines: &BTreeSet<DaedricPrince>,
    player_gold: i32,
    mut item_count: impl FnMut(FormId) -> i32,
) -> DaedricShrineCheck {
    if completed_shrines.contains(&prince) {
        return DaedricShrineCheck::AlreadyCompleted;
    }
    let def = daedric_shrine_def(prince);
    if def.requires_all_other_daedric {
        let other_done = DaedricPrince::ALL
            .iter()
            .filter(|&&p| p != DaedricPrince::HermaeusMora && completed_shrines.contains(&p))
            .count();
        if other_done < 14 {
            return DaedricShrineCheck::MissingOtherDaedricQuests {
                completed: other_done,
                required: 14,
            };
        }
    }
    if def.requires_mq08_started && !mq08_started {
        return DaedricShrineCheck::RequiresMq08Started;
    }
    if player_level < def.min_level {
        return DaedricShrineCheck::LevelTooLow {
            required: def.min_level,
            actual: player_level,
        };
    }
    if !def.time_window.matches_hour(game_hour) {
        return DaedricShrineCheck::WrongTimeOfDay;
    }
    match def.offering {
        DaedricOffering::None => DaedricShrineCheck::Eligible,
        DaedricOffering::Gold(cost) => {
            if player_gold >= cost {
                DaedricShrineCheck::Eligible
            } else {
                DaedricShrineCheck::MissingOffering
            }
        }
        DaedricOffering::Item { form_id, count } => {
            if item_count(form_id) >= count {
                DaedricShrineCheck::Eligible
            } else {
                DaedricShrineCheck::MissingOffering
            }
        }
        DaedricOffering::AnyOf(variants) => {
            if variants.iter().any(|&fid| item_count(fid) >= 1) {
                DaedricShrineCheck::Eligible
            } else {
                DaedricShrineCheck::MissingOffering
            }
        }
        DaedricOffering::AllGroups(groups) => {
            if groups
                .iter()
                .all(|group| group.iter().any(|&fid| item_count(fid) >= 1))
            {
                DaedricShrineCheck::Eligible
            } else {
                DaedricShrineCheck::MissingOffering
            }
        }
        DaedricOffering::PersonalityAtMost(max_allowed) => {
            if player_personality <= max_allowed {
                DaedricShrineCheck::Eligible
            } else {
                DaedricShrineCheck::PersonalityTooHigh {
                    max_allowed,
                    actual: player_personality,
                }
            }
        }
    }
}

/// Returns `true` iff `item` is accepted by Martin for `MQ08` *Blood of the Daedra*.
/// Explicitly excludes `Gray Cowl of Nocturnal`, `Staff of Sheogorath`, `Staff of the Everscamp`,
/// `Umbra`, and `Mehrunes' Razor` [documented: UESP Oblivion:Blood of the Daedra].
pub fn is_mq08_sacrificable_artifact(item: FormId, mehrunes_razor_mod_index: Option<u8>) -> bool {
    if item == EXCLUDED_GRAY_COWL
        || item == EXCLUDED_STAFF_OF_SHEOGORATH
        || item == EXCLUDED_STAFF_OF_EVERSCAMP
        || item == EXCLUDED_UMBRA
    {
        return false;
    }
    if let Some(idx) = mehrunes_razor_mod_index {
        let razor = FormId((u32::from(idx) << 24) | LOCAL_MEHRUNES_RAZOR);
        if item == razor {
            return false;
        }
    } else if (item.0 >> 24) != 0 && (item.0 & 0x00FF_FFFF) == LOCAL_MEHRUNES_RAZOR {
        return false;
    }
    MQ08_ELIGIBLE_ARTIFACTS.contains(&item)
}

/// One of the 3 paths granted by reading the *Oghma Infinium* (`+10` to 2 attributes and 3 skills)
/// [documented: UESP Oblivion:Hermaeus Mora / Oblivion:Oghma Infinium].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OghmaInfiniumPath {
    /// Strength & Speed + Blade, Blunt, Heavy Armor.
    Steel,
    /// Agility & Speed + Light Armor, Security, Sneak.
    Shadow,
    /// Intelligence & Willpower + Conjuration, Destruction, Restoration.
    /// (Vanilla bug skipped Willpower; UOP grants Willpower `+10` — we follow UOP.)
    Spirit,
}

impl OghmaInfiniumPath {
    pub const fn attributes(self) -> [OblivionAttribute; 2] {
        match self {
            Self::Steel => [OblivionAttribute::Strength, OblivionAttribute::Speed],
            Self::Shadow => [OblivionAttribute::Agility, OblivionAttribute::Speed],
            Self::Spirit => [OblivionAttribute::Intelligence, OblivionAttribute::Willpower],
        }
    }

    pub const fn skills(self) -> [OblivionSkill; 3] {
        match self {
            Self::Steel => [
                OblivionSkill::Blade,
                OblivionSkill::Blunt,
                OblivionSkill::HeavyArmor,
            ],
            Self::Shadow => [
                OblivionSkill::LightArmor,
                OblivionSkill::Security,
                OblivionSkill::Sneak,
            ],
            Self::Spirit => [
                OblivionSkill::Conjuration,
                OblivionSkill::Destruction,
                OblivionSkill::Restoration,
            ],
        }
    }
}

/// Bonus granted by reading *Oghma Infinium* (`+10` to each path attribute & skill).
pub const OGHMA_INFINIUM_BONUS: u8 = 10;

/// Applies the selected *Oghma Infinium* path directly to `state` (saturating at `u8::MAX`,
/// matching Oblivion's ability to push past `100`).
pub fn apply_oghma_infinium(state: &mut OblivionCharacterState, path: OghmaInfiniumPath) {
    for attr in path.attributes() {
        let cur = state.attributes[attr.index()];
        state.attributes[attr.index()] = cur.saturating_add(OGHMA_INFINIUM_BONUS);
    }
    for skill in path.skills() {
        let cur = state.skills[skill.index()];
        state.skills[skill.index()] = cur.saturating_add(OGHMA_INFINIUM_BONUS);
    }
}

/// The 10 playable races required for `DAHermaeusMora` stages `30..=39`
/// [documented: UESP Oblivion:Hermaeus Mora].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TamrielRace {
    Altmer,
    Argonian,
    Bosmer,
    Breton,
    Dunmer,
    Imperial,
    Khajiit,
    Nord,
    Orc,
    Redguard,
}

impl TamrielRace {
    pub const fn daedra_stage(self) -> u16 {
        match self {
            Self::Argonian => 30,
            Self::Breton => 31,
            Self::Bosmer => 32,
            Self::Imperial => 33,
            Self::Khajiit => 34,
            Self::Dunmer => 35,
            Self::Altmer => 36,
            Self::Nord => 37,
            Self::Redguard => 38,
            Self::Orc => 39,
        }
    }
}

/// Tracks the 10-race soul capture state for `DAHermaeusMora`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HermaeusMoraSoulTracker {
    pub captured_races: BTreeSet<TamrielRace>,
}

impl HermaeusMoraSoulTracker {
    pub fn record_soul(&mut self, race: TamrielRace) -> (bool, bool) {
        let added = self.captured_races.insert(race);
        (added, self.is_complete())
    }

    pub fn is_complete(&self) -> bool {
        self.captured_races.len() == 10
    }
}

// ============================================================================
// GAP-35 · Guild Suspension / 3-Strike Expulsion & Arena 2-Strike Raiment DQ
// ============================================================================

/// The 4 major factions with crime suspension / expulsion mechanics
/// [documented: UESP Oblivion:Crime / FG00Expulsion / MGExpulsion01 / DarkExile].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExpulsionGuild {
    FightersGuild,
    MagesGuild,
    DarkBrotherhood,
    ThievesGuild,
}

/// Offense committed against a guild or its tenets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GuildCrimeKind {
    Theft,
    Assault,
    Murder,
    TenetBreak,
}

/// Verified guild penance item FormIDs (`Oblivion.esm`).
pub const ITEM_MINOTAUR_HORN: FormId = FormId(0x0003_3568);
pub const ITEM_DRAGONS_TONGUE: FormId = FormId(0x0002_5039);
pub const ITEM_REDWORT_FLOWER: FormId = FormId(0x0002_503A);
pub const ITEM_VAMPIRE_DUST: FormId = FormId(0x0000_9182);

/// Thieves Guild Blood Price fines [documented: UESP TG01BloodPrice..TG03BloodPrice].
pub const TG_BLOOD_PRICE_TRIAL_GOLD: i32 = 500;
pub const TG_BLOOD_PRICE_MEMBER_GOLD: i32 = 1000;

/// Wrath of Sithis health scaling across `DarkExile`, `DarkExile2`, `DarkExile3`
/// [documented: UESP Oblivion:A Dark Exile].
pub const WRATH_OF_SITHIS_HP_STRIKE_1: f32 = 215.0;
pub const WRATH_OF_SITHIS_HP_STRIKE_2: f32 = 500.0;
pub const WRATH_OF_SITHIS_HP_STRIKE_3: f32 = 700.0;

/// Concrete penance task assigned on suspension.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum GuildPenance {
    None,
    CollectItems {
        quest_editor_id: String,
        items: Vec<(FormId, u32)>,
    },
    DefeatWrathOfSithis {
        quest_editor_id: String,
        enemy_hp: f32,
        permanent_after_defeat: bool,
    },
    PayBloodPrice {
        gold: i32,
    },
    PermanentExpulsion {
        quest_editor_id: String,
    },
}

/// Tracks suspension strikes, guildmaster immunity, and active penance for one guild.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuildMembershipState {
    pub guild: ExpulsionGuild,
    pub strikes: u8,
    pub suspended: bool,
    pub permanently_expelled: bool,
    pub is_guildmaster: bool,
    pub is_trial_member: bool,
    pub pending_blood_price: i32,
}

impl GuildMembershipState {
    pub fn new(guild: ExpulsionGuild) -> Self {
        Self {
            guild,
            strikes: 0,
            suspended: false,
            permanently_expelled: false,
            is_guildmaster: false,
            is_trial_member: false,
            pending_blood_price: 0,
        }
    }
}

/// Outcome of committing an offense against a guild.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum GuildCrimeOutcome {
    Ignored,
    GuildmasterBountyOnly,
    AlreadyPermanentlyExpelled,
    Suspended {
        strike: u8,
        penance: GuildPenance,
    },
    PermanentlyExpelled {
        strike: u8,
        penance: GuildPenance,
    },
}

/// Applies a guild crime according to exact vanilla 2006 Oblivion rules:
/// - **Fighters Guild (`FG00Expulsion`):** Strike 1 = 20 Bear Pelts, Strike 2 = 20 Minotaur Horns,
///   Strike 3 = permanent expulsion (immune if Guildmaster).
/// - **Mages Guild (`MGExpulsion01`/`02`):** Theft = 20 Dragon's Tongue + 20 Redwort Flower;
///   Murder = 20 Vampire Dust + 20 Daedra Heart; Assault is ignored (vanilla commented out);
///   Strike 3 = permanent expulsion (immune if Arch-Mage).
/// - **Dark Brotherhood (`DarkExile` 1/2/3):** Tenet break spawns Wrath of Sithis (215 / 500 / 700 HP);
///   Strike 3 (`Eternal Exile`) permanently expels even after defeating Wrath of Sithis.
/// - **Thieves Guild (`TG*BloodPrice`):** Blood Price fine (`500g` trial / `1000g` member);
///   NEVER permanently expels.
pub fn record_guild_crime(
    state: &mut GuildMembershipState,
    crime: GuildCrimeKind,
    kills_count: i32,
) -> GuildCrimeOutcome {
    if state.permanently_expelled {
        return GuildCrimeOutcome::AlreadyPermanentlyExpelled;
    }

    match state.guild {
        ExpulsionGuild::MagesGuild => {
            if crime == GuildCrimeKind::Assault {
                return GuildCrimeOutcome::Ignored;
            }
            if state.is_guildmaster {
                return GuildCrimeOutcome::GuildmasterBountyOnly;
            }
            state.strikes = state.strikes.saturating_add(1);
            if state.strikes >= 3 {
                state.suspended = true;
                state.permanently_expelled = true;
                return GuildCrimeOutcome::PermanentlyExpelled {
                    strike: state.strikes,
                    penance: GuildPenance::PermanentExpulsion {
                        quest_editor_id: "MGExpulsion02".to_string(),
                    },
                };
            }
            state.suspended = true;
            let qid = if state.strikes == 1 {
                "MGExpulsion01"
            } else {
                "MGExpulsion02"
            };
            let items = match crime {
                GuildCrimeKind::Murder => vec![(ITEM_VAMPIRE_DUST, 20), (ITEM_DAEDRA_HEART, 20)],
                _ => vec![(ITEM_DRAGONS_TONGUE, 20), (ITEM_REDWORT_FLOWER, 20)],
            };
            GuildCrimeOutcome::Suspended {
                strike: state.strikes,
                penance: GuildPenance::CollectItems {
                    quest_editor_id: qid.to_string(),
                    items,
                },
            }
        }
        ExpulsionGuild::FightersGuild => {
            if state.is_guildmaster {
                return GuildCrimeOutcome::GuildmasterBountyOnly;
            }
            state.strikes = state.strikes.saturating_add(1);
            if state.strikes >= 3 {
                state.suspended = true;
                state.permanently_expelled = true;
                return GuildCrimeOutcome::PermanentlyExpelled {
                    strike: state.strikes,
                    penance: GuildPenance::PermanentExpulsion {
                        quest_editor_id: "FG00Expulsion".to_string(),
                    },
                };
            }
            state.suspended = true;
            let items = if state.strikes == 1 {
                vec![(ITEM_BEAR_PELT, 20)]
            } else {
                vec![(ITEM_MINOTAUR_HORN, 20)]
            };
            GuildCrimeOutcome::Suspended {
                strike: state.strikes,
                penance: GuildPenance::CollectItems {
                    quest_editor_id: "FG00Expulsion".to_string(),
                    items,
                },
            }
        }
        ExpulsionGuild::DarkBrotherhood => {
            if !matches!(crime, GuildCrimeKind::TenetBreak | GuildCrimeKind::Murder | GuildCrimeKind::Theft | GuildCrimeKind::Assault) {
                return GuildCrimeOutcome::Ignored;
            }
            state.strikes = state.strikes.saturating_add(1);
            state.suspended = true;
            match state.strikes {
                1 => GuildCrimeOutcome::Suspended {
                    strike: 1,
                    penance: GuildPenance::DefeatWrathOfSithis {
                        quest_editor_id: "DarkExile".to_string(),
                        enemy_hp: WRATH_OF_SITHIS_HP_STRIKE_1,
                        permanent_after_defeat: false,
                    },
                },
                2 => GuildCrimeOutcome::Suspended {
                    strike: 2,
                    penance: GuildPenance::DefeatWrathOfSithis {
                        quest_editor_id: "DarkExile2".to_string(),
                        enemy_hp: WRATH_OF_SITHIS_HP_STRIKE_2,
                        permanent_after_defeat: false,
                    },
                },
                _ => {
                    state.permanently_expelled = true;
                    GuildCrimeOutcome::PermanentlyExpelled {
                        strike: state.strikes,
                        penance: GuildPenance::DefeatWrathOfSithis {
                            quest_editor_id: "DarkExile3".to_string(),
                            enemy_hp: WRATH_OF_SITHIS_HP_STRIKE_3,
                            permanent_after_defeat: true,
                        },
                    }
                }
            }
        }
        ExpulsionGuild::ThievesGuild => {
            if crime != GuildCrimeKind::Murder && crime != GuildCrimeKind::TenetBreak {
                return GuildCrimeOutcome::Ignored;
            }
            let per_kill = if state.is_trial_member {
                TG_BLOOD_PRICE_TRIAL_GOLD
            } else {
                TG_BLOOD_PRICE_MEMBER_GOLD
            };
            let fine = per_kill * kills_count.max(1);
            state.pending_blood_price = state.pending_blood_price.saturating_add(fine);
            state.suspended = true;
            GuildCrimeOutcome::Suspended {
                strike: state.strikes,
                penance: GuildPenance::PayBloodPrice {
                    gold: state.pending_blood_price,
                },
            }
        }
    }
}

/// Reinstates a suspended member (always rejected if `permanently_expelled` is set).
pub fn reinstate_guild_member(state: &mut GuildMembershipState) -> bool {
    if state.permanently_expelled || !state.suspended {
        return false;
    }
    state.suspended = false;
    state.pending_blood_price = 0;
    true
}

/// Imperial City Arena hours & disqualification constants
/// [documented: UESP Oblivion:Arena (faction)].
pub const ARENA_OPEN_HOUR: f32 = 9.0;
pub const ARENA_CLOSE_HOUR: f32 = 21.0;
pub const ARENA_MAX_DISQUALIFICATIONS: u8 = 2;
pub const ARENA_MAX_CREATURES_PER_GC_MATCH: u8 = 3;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaRulesState {
    pub disqualifications: u8,
    pub permanently_banned: bool,
    pub match_active: bool,
    pub is_grand_champion: bool,
    pub is_grand_champion_match: bool,
    pub has_active_bet: bool,
    pub issued_raiment_heavy: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArenaDqOutcome {
    NoViolation,
    FirstWarning,
    PermanentlyBanned,
}

/// Fight hours are `9:00 AM – 9:00 PM`; Grand Champion is exempt.
pub fn is_arena_open_for_match(game_hour: f32, is_grand_champion: bool) -> bool {
    if is_grand_champion {
        return true;
    }
    let h = game_hour.rem_euclid(24.0);
    (ARENA_OPEN_HOUR..=ARENA_CLOSE_HOUR).contains(&h)
}

/// Returns `true` if a combatant may start a match (not banned, within hours, no open bet).
pub fn can_start_arena_match(state: &ArenaRulesState, game_hour: f32) -> bool {
    !state.permanently_banned
        && !state.has_active_bet
        && is_arena_open_for_match(game_hour, state.is_grand_champion)
}

/// Checks Arena Raiment compliance during a match: removing the issued raiment, swapping
/// Light<->Heavy after signing up, or casting Bound Armor triggers disqualification
/// (Grand Champion match exempt) [documented: UESP Oblivion:Arena (faction)].
pub fn check_arena_raiment_and_apply_dq(
    state: &mut ArenaRulesState,
    wearing_issued_raiment: bool,
    currently_heavy: Option<bool>,
    bound_armor_active: bool,
) -> ArenaDqOutcome {
    if !state.match_active || state.is_grand_champion_match || state.permanently_banned {
        return ArenaDqOutcome::NoViolation;
    }
    let swapped = matches!(
        (state.issued_raiment_heavy, currently_heavy),
        (Some(expected), Some(actual)) if expected != actual
    );
    if !wearing_issued_raiment || swapped || bound_armor_active {
        state.match_active = false;
        state.disqualifications = state.disqualifications.saturating_add(1);
        if state.disqualifications >= ARENA_MAX_DISQUALIFICATIONS {
            state.permanently_banned = true;
            ArenaDqOutcome::PermanentlyBanned
        } else {
            ArenaDqOutcome::FirstWarning
        }
    } else {
        ArenaDqOutcome::NoViolation
    }
}

/// Arena combatants may not loot corpses or disarmed weapons; only missed arrows are allowed
/// (Grand Champion matches exempt) [documented: UESP Oblivion:Arena (faction)].
pub const fn can_loot_in_arena(is_missed_arrow: bool, is_grand_champion_match: bool) -> bool {
    is_grand_champion_match || is_missed_arrow
}

/// Luck biases Arena spectator match odds by adjusting backed contestant starting HP
/// [documented: UESP Oblivion:Luck / Oblivion:Arena (faction)].
pub fn arena_spectator_luck_hp_bonus(player_luck: u8) -> f32 {
    (f32::from(player_luck) - 50.0) * 0.5
}

/// Grand Champion weekly creature fight max payout: `(40 + (level - 1) * 50) * count`
/// (capped at 3 creatures -> `4,470g` at level 30) [documented: UESP Oblivion:Arena (faction)].
pub fn arena_gc_max_reward(player_level: u16, creature_count: u8) -> i32 {
    let lvl = i32::from(player_level.max(1));
    let count = i32::from(creature_count.clamp(1, ARENA_MAX_CREATURES_PER_GC_MATCH));
    (40 + (lvl - 1) * 50) * count
}

// ============================================================================
// GAP-37 · Shivering Isles Deep Mechanics
// ============================================================================

/// Hearts of Order required to overload and deactivate an Obelisk of Order
/// [documented: UESP Shivering:Obelisk of Order].
pub const SI_OBELISK_MAX_HEARTS: u32 = 3;

/// Pure Obelisk of Order + linked Priest of Order state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObeliskOrderState {
    pub hearts_inserted: u32,
    pub deactivated: bool,
    pub crystal_chest_unlocked: bool,
    pub priest_unconscious: bool,
    pub priest_dead: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObeliskPriestHitOutcome {
    Damaged,
    KnockedUnconsciousImmortal,
    Killed,
}

/// Priests of Order are **immortal** (unconscious only) until their linked Obelisk is
/// overloaded with `3` Hearts of Order [documented: UESP Shivering:Obelisk of Order].
pub fn apply_damage_to_obelisk_priest(
    obelisk: &mut ObeliskOrderState,
    current_hp: f32,
    damage: f32,
) -> (f32, ObeliskPriestHitOutcome) {
    let next = current_hp - damage.max(0.0);
    if next > 0.0 {
        return (next, ObeliskPriestHitOutcome::Damaged);
    }
    if obelisk.deactivated {
        obelisk.priest_dead = true;
        obelisk.priest_unconscious = false;
        (0.0, ObeliskPriestHitOutcome::Killed)
    } else {
        obelisk.priest_unconscious = true;
        (1.0, ObeliskPriestHitOutcome::KnockedUnconsciousImmortal)
    }
}

/// Inserts a Heart of Order; the 3rd heart deactivates the Obelisk and unlocks its Crystal Chest.
pub fn overload_obelisk_with_heart(obelisk: &mut ObeliskOrderState) -> bool {
    if obelisk.deactivated {
        return false;
    }
    obelisk.hearts_inserted = obelisk.hearts_inserted.saturating_add(1);
    if obelisk.hearts_inserted >= SI_OBELISK_MAX_HEARTS {
        obelisk.deactivated = true;
        obelisk.crystal_chest_unlocked = true;
        true
    } else {
        false
    }
}

/// Felldew (`0x00013186`) & Chalice of Reversal (`0x000131C6`) (`SE04` *Addiction*)
/// [documented: UESP Shivering:Felldew / Shivering:Addiction].
pub const FELLDEW_FORM_ID: FormId = FormId(0x0001_3186);
pub const CHALICE_OF_REVERSAL_FORM_ID: FormId = FormId(0x0001_31C6);
/// 2 × 45s euphoria phases before withdrawal begins.
pub const FELLDEW_EUPHORIA_SECS: f32 = 90.0;
/// Withdrawal deepens every 45 seconds (5 stages max, lowering base attributes up to `-15`).
pub const FELLDEW_WITHDRAWAL_INTERVAL_SECS: f32 = 45.0;
pub const FELLDEW_MAX_WITHDRAWAL_STAGES: u8 = 5;
pub const FELLDEW_PENALTY_PER_STAGE: i32 = 3;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FelldewAddictionState {
    pub addicted: bool,
    pub cured: bool,
    pub euphoria_remaining_secs: f32,
    pub withdrawal_stage: u8,
    pub withdrawal_timer_secs: f32,
    /// Cumulative base-attribute reductions applied (restored on Chalice of Reversal).
    pub applied_base_penalty: i32,
}

/// Attributes affected by Felldew withdrawal (enables leveling base attributes past `100`
/// before picking up the Chalice of Reversal).
pub const FELLDEW_AFFECTED_ATTRS: [OblivionAttribute; 6] = [
    OblivionAttribute::Strength,
    OblivionAttribute::Intelligence,
    OblivionAttribute::Willpower,
    OblivionAttribute::Agility,
    OblivionAttribute::Speed,
    OblivionAttribute::Endurance,
];

/// Ingests Felldew: resets euphoria timer to `90s` (`2 × 45s`) and begins addiction unless cured.
pub fn ingest_felldew_addiction(state: &mut FelldewAddictionState) {
    if state.cured {
        return;
    }
    state.addicted = true;
    state.euphoria_remaining_secs = FELLDEW_EUPHORIA_SECS;
    state.withdrawal_timer_secs = 0.0;
}

/// Advances Felldew euphoria/withdrawal. Each withdrawal stage (`1..=5`, every `45s`) directly
/// lowers **base** attributes by `3` (total `-15` at stage 5), enabling base leveling above `100`.
pub fn tick_felldew_addiction(
    state: &mut FelldewAddictionState,
    chars: &mut OblivionCharacterState,
    dt_secs: f32,
) -> u8 {
    if !state.addicted || state.cured || dt_secs <= 0.0 {
        return state.withdrawal_stage;
    }
    let mut rem = dt_secs;
    if state.euphoria_remaining_secs > 0.0 {
        let used = rem.min(state.euphoria_remaining_secs);
        state.euphoria_remaining_secs -= used;
        rem -= used;
    }
    if state.euphoria_remaining_secs <= 0.0 && rem > 0.0 {
        state.withdrawal_timer_secs += rem;
        while state.withdrawal_timer_secs >= FELLDEW_WITHDRAWAL_INTERVAL_SECS
            && state.withdrawal_stage < FELLDEW_MAX_WITHDRAWAL_STAGES
        {
            state.withdrawal_timer_secs -= FELLDEW_WITHDRAWAL_INTERVAL_SECS;
            state.withdrawal_stage += 1;
            state.applied_base_penalty += FELLDEW_PENALTY_PER_STAGE;
            for attr in FELLDEW_AFFECTED_ATTRS {
                let cur = chars.attributes[attr.index()];
                chars.attributes[attr.index()] =
                    cur.saturating_sub(FELLDEW_PENALTY_PER_STAGE as u8);
            }
        }
    }
    state.withdrawal_stage
}

/// Consumes the Chalice of Reversal (`0x000131C6`): cures Felldew addiction permanently and
/// restores all lowered base attributes (preserving any levels gained past `100`!).
pub fn take_chalice_of_reversal(
    state: &mut FelldewAddictionState,
    chars: &mut OblivionCharacterState,
) -> bool {
    if state.cured {
        return false;
    }
    let restore = state.applied_base_penalty.max(0) as u8;
    if restore > 0 {
        for attr in FELLDEW_AFFECTED_ATTRS {
            let cur = chars.attributes[attr.index()];
            chars.attributes[attr.index()] = cur.saturating_add(restore);
        }
    }
    state.addicted = false;
    state.cured = true;
    state.euphoria_remaining_secs = 0.0;
    state.withdrawal_stage = 0;
    state.withdrawal_timer_secs = 0.0;
    state.applied_base_penalty = 0;
    true
}

/// Staff of Sheogorath (`0x0004FD09`) exact constants
/// [documented: UESP Shivering:Staff of Sheogorath].
pub const SI_STAFF_OF_SHEOGORATH: FormId = FormId(0x0004_FD09);
pub const SI_STAFF_MAX_CHARGE: f32 = 20_000.0;
pub const SI_STAFF_CHARGE_PER_CAST: f32 = 1_000.0;
pub const SI_STAFF_FREEZE_RADIUS_FT: f32 = 75.0;
pub const SI_STAFF_FREEZE_SECS: f32 = 15.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StaffOfSheogorathState {
    pub charge: f32,
    pub hold_active: bool,
    pub remaining_secs: f32,
    pub frozen_actors: BTreeSet<FormId>,
}

impl Default for StaffOfSheogorathState {
    fn default() -> Self {
        Self {
            charge: SI_STAFF_MAX_CHARGE,
            hold_active: false,
            remaining_secs: 0.0,
            frozen_actors: BTreeSet::new(),
        }
    }
}

/// Candidate actor evaluated by Staff of Sheogorath cast.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StaffTargetCandidate {
    pub actor: FormId,
    pub distance_ft: f32,
    pub is_actively_fighting: bool,
    pub is_immune_boss: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaffCastResult {
    pub audio_cue: &'static str,
    pub newly_frozen: Vec<FormId>,
    pub targets_invulnerable: bool,
}

/// Fires the Staff of Sheogorath: freezes ONLY actively fighting, non-immune actors within
/// `75 ft` for `15s` invulnerably and cues `"Hold"`. Costs `1,000` charge out of `20,000`.
pub fn cast_staff_of_sheogorath(
    state: &mut StaffOfSheogorathState,
    candidates: &[StaffTargetCandidate],
) -> Option<StaffCastResult> {
    if state.charge < SI_STAFF_CHARGE_PER_CAST {
        return None;
    }
    state.charge -= SI_STAFF_CHARGE_PER_CAST;
    let mut newly_frozen = Vec::new();
    for c in candidates {
        if c.is_actively_fighting
            && !c.is_immune_boss
            && c.distance_ft <= SI_STAFF_FREEZE_RADIUS_FT
        {
            state.frozen_actors.insert(c.actor);
            newly_frozen.push(c.actor);
        }
    }
    state.hold_active = true;
    state.remaining_secs = SI_STAFF_FREEZE_SECS;
    Some(StaffCastResult {
        audio_cue: "Hold",
        newly_frozen,
        targets_invulnerable: true,
    })
}

/// Advances the Staff freeze timer; returns `Some("Release")` when the 15s hold ends.
pub fn tick_staff_of_sheogorath(
    state: &mut StaffOfSheogorathState,
    dt_secs: f32,
) -> Option<&'static str> {
    if !state.hold_active || dt_secs <= 0.0 {
        return None;
    }
    state.remaining_secs -= dt_secs;
    if state.remaining_secs <= 0.0 {
        state.remaining_secs = 0.0;
        state.hold_active = false;
        state.frozen_actors.clear();
        Some("Release")
    } else {
        None
    }
}

/// Recharges the Staff of Sheogorath to full `20,000` at the Font of Madness.
pub fn recharge_staff_at_font_of_madness(state: &mut StaffOfSheogorathState) {
    state.charge = SI_STAFF_MAX_CHARGE;
}

/// Shivering Isles regional justice system (separate from Cyrodiil bounty)
/// [documented: UESP Oblivion:Crime#Getting_Arrested_in_the_Shivering_Isles].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SiJusticeRegion {
    TheFringe,
    Mania,
    Dementia,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SiJailDungeon {
    Aichan,
    CorpserotPassage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SiArrestOutcome {
    /// No jail in The Fringe — Resist only.
    ResistOnly,
    /// Mania -> Aichan, Dementia -> Corpserot Passage combat-escape dungeon.
    ExileToCombatJail(SiJailDungeon),
    /// Attacking Lord Sheogorath on his throne teleports player above Punishment Point.
    TeleportToPunishmentPoint,
}

/// Handles SI arrest/justice: no friendly-guard forgiveness, independent bounty,
/// Fringe resist-only, Mania/Dementia combat-escape dungeons, and Punishment Point.
pub fn resolve_si_justice(region: SiJusticeRegion, attacked_sheogorath: bool) -> SiArrestOutcome {
    if attacked_sheogorath {
        return SiArrestOutcome::TeleportToPunishmentPoint;
    }
    match region {
        SiJusticeRegion::TheFringe => SiArrestOutcome::ResistOnly,
        SiJusticeRegion::Mania => SiArrestOutcome::ExileToCombatJail(SiJailDungeon::Aichan),
        SiJusticeRegion::Dementia => {
            SiArrestOutcome::ExileToCombatJail(SiJailDungeon::CorpserotPassage)
        }
    }
}

// ============================================================================
// GAP-38 · Official Plug-in DLC Signature Mechanics
// ============================================================================

/// Orrery (`DLCOrrery.esp`) moon-phase Greater Power spec (`+20` / `-20` for `60s`, 1/day)
/// [documented: UESP Oblivion:Repairing the Orrery].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrreryPowerSpec {
    pub local_id: u32,
    pub name: &'static str,
    pub fortify_attr: OblivionAttribute,
    pub drain_attr: OblivionAttribute,
    pub magnitude: i32,
    pub duration_secs: u32,
    pub moon_phase: &'static str,
}

pub const ORRERY_POWER_SPECS: [OrreryPowerSpec; 8] = [
    OrreryPowerSpec {
        local_id: 0x11_DC5F,
        name: "Masser's Might",
        fortify_attr: OblivionAttribute::Strength,
        drain_attr: OblivionAttribute::Speed,
        magnitude: 20,
        duration_secs: 60,
        moon_phase: "New",
    },
    OrreryPowerSpec {
        local_id: 0x11_DC60,
        name: "Masser's Grace",
        fortify_attr: OblivionAttribute::Agility,
        drain_attr: OblivionAttribute::Endurance,
        magnitude: 20,
        duration_secs: 60,
        moon_phase: "Waxing Crescent",
    },
    OrreryPowerSpec {
        local_id: 0x11_DC62,
        name: "Secunda's Will",
        fortify_attr: OblivionAttribute::Willpower,
        drain_attr: OblivionAttribute::Intelligence,
        magnitude: 20,
        duration_secs: 60,
        moon_phase: "First Quarter",
    },
    OrreryPowerSpec {
        local_id: 0x11_DC64,
        name: "Secunda's Opportunity",
        fortify_attr: OblivionAttribute::Luck,
        drain_attr: OblivionAttribute::Personality,
        magnitude: 20,
        duration_secs: 60,
        moon_phase: "Waxing Gibbous",
    },
    OrreryPowerSpec {
        local_id: 0x11_DC66,
        name: "Masser's Alacrity",
        fortify_attr: OblivionAttribute::Speed,
        drain_attr: OblivionAttribute::Strength,
        magnitude: 20,
        duration_secs: 60,
        moon_phase: "Full",
    },
    OrreryPowerSpec {
        local_id: 0x11_DC68,
        name: "Secunda's Magnetism",
        fortify_attr: OblivionAttribute::Personality,
        drain_attr: OblivionAttribute::Luck,
        magnitude: 20,
        duration_secs: 60,
        moon_phase: "Waning Gibbous",
    },
    OrreryPowerSpec {
        local_id: 0x11_DC6A,
        name: "Secunda's Brilliance",
        fortify_attr: OblivionAttribute::Intelligence,
        drain_attr: OblivionAttribute::Willpower,
        magnitude: 20,
        duration_secs: 60,
        moon_phase: "Last Quarter",
    },
    OrreryPowerSpec {
        local_id: 0x11_DC6C,
        name: "Masser's Courage",
        fortify_attr: OblivionAttribute::Endurance,
        drain_attr: OblivionAttribute::Agility,
        magnitude: 20,
        duration_secs: 60,
        moon_phase: "Waning Crescent",
    },
];

pub fn orrery_power_spec_for_day(game_days_passed: f32) -> &'static OrreryPowerSpec {
    let wrapped = game_days_passed.rem_euclid(24.0);
    let idx = (wrapped / 3.0).floor().clamp(0.0, 7.0) as usize;
    &ORRERY_POWER_SPECS[idx]
}

/// Vile Lair (`DLCVileLair.esp`) Dark Minion weekly murder run & Chokeberry constants
/// [documented: UESP Oblivion:Vile Lair].
pub const DARK_MINION_RUN_DAYS: f32 = 7.0;
pub const DARK_MINION_INFAMY_GAIN: i32 = 1;
pub const DARK_MINION_BASE_GOLD: i32 = 250;
pub const VILE_LAIR_CHOKEBERRY_LOCAL_ID: u32 = 0x00_9BFE;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DarkMinionState {
    pub out_on_run: bool,
    pub departure_day: Option<f32>,
    pub completed_runs: u32,
}

pub fn dispatch_dark_minion(state: &mut DarkMinionState, current_day: f32) -> bool {
    if state.out_on_run {
        return false;
    }
    state.out_on_run = true;
    state.departure_day = Some(current_day);
    true
}

/// Returns `(gold_earned, infamy_added)` when `>= 7.0` days have elapsed.
pub fn collect_dark_minion_run(state: &mut DarkMinionState, current_day: f32) -> Option<(i32, i32)> {
    if !state.out_on_run {
        return None;
    }
    let departed = state.departure_day?;
    if (current_day - departed) < DARK_MINION_RUN_DAYS {
        return None;
    }
    state.out_on_run = false;
    state.departure_day = None;
    state.completed_runs = state.completed_runs.saturating_add(1);
    Some((DARK_MINION_BASE_GOLD, DARK_MINION_INFAMY_GAIN))
}

/// Frostcrag Spire (`DLCFrostcrag.esp`) *Alchemical Brilliance* (`xx013131`):
/// uniquely bypasses vanilla Oblivion's base-skill-only Alchemy brewing rule
/// [documented: UESP Oblivion:Alchemy / Oblivion:Wizard's Tower].
pub const FROSTCRAG_ALCHEMICAL_BRILLIANCE_BONUS: i32 = 15;
pub const FROSTCRAG_ALCHEMICAL_BRILLIANCE_LOCAL_ID: u32 = 0x01_3131;

/// Computes effective Alchemy skill for potion brewing: ignores ordinary `Fortify Alchemy`
/// bonuses and adds `+15` **only** when Frostcrag's *Alchemical Brilliance* is active.
pub fn effective_alchemy_for_brewing(
    base_alchemy: u8,
    _fortify_alchemy_ignored: i32,
    alchemical_brilliance_active: bool,
) -> u8 {
    let bonus = if alchemical_brilliance_active {
        FROSTCRAG_ALCHEMICAL_BRILLIANCE_BONUS
    } else {
        0
    };
    (i32::from(base_alchemy) + bonus).clamp(0, 100) as u8
}

/// Thieves Den (`DLCThievesDen.esp`) Security Training Chest & trainer skill cap
/// [documented: UESP Oblivion:Thieves Den].
pub const THIEVES_DEN_MAX_TRAINER_SKILL: u8 = 75;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityTrainingChestState {
    pub unlock_count: u32,
    pub always_locked: bool,
}

impl SecurityTrainingChestState {
    pub fn new() -> Self {
        Self {
            unlock_count: 0,
            always_locked: true,
        }
    }

    /// Simulates unlocking the unopenable training chest: increments count and immediately
    /// re-locks/resets tumblers for infinite Security practice.
    pub fn on_unlock_attempt(&mut self, succeeded: bool) -> bool {
        if succeeded {
            self.unlock_count = self.unlock_count.saturating_add(1);
        }
        self.always_locked = true;
        true
    }
}

/// Mehrunes' Razor (`DLCMehrunesRazor.esp`) banish formula & Beating Heart (`xx001AF2`)
/// [documented: UESP Oblivion:Mehrunes' Razor / Oblivion:Unearthing Mehrunes Razor].
pub const BEATING_HEART_LOCAL_ID: u32 = 0x00_1AF2;
pub const BEATING_HEART_INFAMY_GAIN: i32 = 4;
pub const DISEASE_PORPHYRIC_HEMOPHILIA: FormId = FormId(0x0003_DB3D);
/// Display name for the secondary disease inflicted by eating the Beating Heart
/// (`DLCMehrunesRazor.esp`); resolve its live FormID via [`resolve_beating_heart_disease_id`]
/// against the active `DLCMehrunesRazor.esp` load-order index.
pub const BEATING_HEART_DISEASE_NAME: &str = "Cannibal's Prion";

/// Resolves the secondary `DLCMehrunesRazor.esp` disease `SPEL` FormID strictly within
/// `razor_mod_index` from loaded `(edid, FormId)` pairs (no guessed FormIDs).
pub fn resolve_beating_heart_disease_id<'a>(
    razor_mod_index: Option<u8>,
    edids: impl IntoIterator<Item = (&'a str, FormId)>,
) -> Option<FormId> {
    let mod_idx = u32::from(razor_mod_index?);
    edids.into_iter().find_map(|(edid, fid)| {
        if (fid.0 >> 24) != mod_idx {
            return None;
        }
        let low = edid.to_ascii_lowercase();
        (low.contains("prion") || (low.contains("cannibal") && low.contains("disease"))).then_some(fid)
    })
}

/// Instant-kill Daedric Banishing percent chance: `clamp(luck * 0.05, 1.0, 10.0)`.
pub fn mehrunes_razor_banish_chance_pct(luck: u8) -> f32 {
    (f32::from(luck) * 0.05).clamp(1.0, 10.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BeatingHeartEffect {
    pub infamy_gain: i32,
    pub porphyric_hemophilia: FormId,
    pub secondary_disease: &'static str,
    /// Resolved `DLCMehrunesRazor.esp` `SPEL` FormID, or `None` when the plugin is absent
    /// or has no matching disease EDID loaded.
    pub secondary_disease_form_id: Option<FormId>,
}

pub const fn beating_heart_consumption_effect() -> BeatingHeartEffect {
    BeatingHeartEffect {
        infamy_gain: BEATING_HEART_INFAMY_GAIN,
        porphyric_hemophilia: DISEASE_PORPHYRIC_HEMOPHILIA,
        secondary_disease: BEATING_HEART_DISEASE_NAME,
        secondary_disease_form_id: None,
    }
}

/// Knights of the Nine (`Knights.esp`) Priory armor-stand relic level-upgrade tiers
/// [documented: UESP Oblivion:Knights of the Nine items].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CrusaderRelicSlot {
    Boots,
    Cuirass,
    Gauntlets,
    Greaves,
    Helmet,
    Shield,
    Mace,
    Sword,
}

/// Returns the 0-based armor tier (`0..=4`: `1-6 / 7-10 / 11-15 / 16-20 / 21+`).
pub const fn crusader_armor_tier_index(player_level: u16) -> usize {
    match player_level {
        0..=6 => 0,
        7..=10 => 1,
        11..=15 => 2,
        16..=20 => 3,
        _ => 4,
    }
}

/// Returns the 0-based weapon tier (`0..=6`: `1-4 / 5-6 / 7-9 / 10-12 / 13-16 / 17-20 / 21+`).
pub const fn crusader_weapon_tier_index(player_level: u16) -> usize {
    match player_level {
        0..=4 => 0,
        5..=6 => 1,
        7..=9 => 2,
        10..=12 => 3,
        13..=16 => 4,
        17..=20 => 5,
        _ => 6,
    }
}

/// Resolves the upgraded `Knights.esp` local FormID and resets health to `1.0` (`100%`)
/// when placing a Crusader Relic on the Priory armor stand.
pub const fn upgrade_crusader_relic_on_priory_stand(
    slot: CrusaderRelicSlot,
    is_heavy: bool,
    player_level: u16,
) -> (u32, f32) {
    let at = crusader_armor_tier_index(player_level);
    let wt = crusader_weapon_tier_index(player_level);
    let local_id = match slot {
        CrusaderRelicSlot::Boots if is_heavy => [0x0ECF, 0x0EC7, 0x0EC1, 0x0EBB, 0x0EB5][at],
        CrusaderRelicSlot::Cuirass if is_heavy => [0x0ECE, 0x0EC6, 0x0EC0, 0x0EBA, 0x0EB4][at],
        CrusaderRelicSlot::Gauntlets if is_heavy => [0x0ECD, 0x0EC5, 0x0EBF, 0x0EB9, 0x0EB3][at],
        CrusaderRelicSlot::Greaves if is_heavy => [0x0ECC, 0x0EC4, 0x0EBE, 0x0EB8, 0x0EB2][at],
        CrusaderRelicSlot::Helmet if is_heavy => [0x0ECB, 0x0EC3, 0x0EBD, 0x0EB7, 0x0EB1][at],
        CrusaderRelicSlot::Shield if is_heavy => [0x0ECA, 0x0EC2, 0x0EBC, 0x0EB6, 0x0EB0][at],
        CrusaderRelicSlot::Boots => [0x0EAF, 0x0EA9, 0x0EA3, 0x0E9D, 0x0E97][at],
        CrusaderRelicSlot::Cuirass => [0x0EAE, 0x0EA8, 0x0EA2, 0x0E9C, 0x0E96][at],
        CrusaderRelicSlot::Gauntlets => [0x0EAD, 0x0EA7, 0x0EA1, 0x0E9B, 0x0E95][at],
        CrusaderRelicSlot::Greaves => [0x0EAC, 0x0EA6, 0x0EA0, 0x0E9A, 0x0E94][at],
        CrusaderRelicSlot::Helmet => [0x0EAB, 0x0EA5, 0x0E9F, 0x0E99, 0x0E93][at],
        CrusaderRelicSlot::Shield => [0x0EAA, 0x0EA4, 0x0E9E, 0x0E98, 0x0E92][at],
        CrusaderRelicSlot::Mace => [0x0F32, 0x0F33, 0x0F42, 0x0F41, 0x0F40, 0x0F48, 0x0F4B][wt],
        CrusaderRelicSlot::Sword => [0x0F30, 0x0F31, 0x0F43, 0x0F3F, 0x0F3E, 0x0F3D, 0x0F4A][wt],
    };
    (local_id, 1.0)
}

/// Spell Tomes (`DLCSpellTomes.esp`) scroll replacement & spawn-level tiers
/// [documented: UESP Oblivion:Spell Tomes].
pub const SPELL_TOME_SCROLL_REPLACE_CHANCE: f32 = 0.25;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SpellTomeTier {
    Novice,
    Apprentice,
    Journeyman,
    Expert,
    Master,
}

impl SpellTomeTier {
    pub const fn min_spawn_level(self) -> u16 {
        match self {
            Self::Novice | Self::Apprentice => 1,
            Self::Journeyman => 6,
            Self::Expert => 11,
            Self::Master => 16,
        }
    }
}

pub fn should_replace_scroll_with_tome(roll_0_to_1: f32) -> bool {
    (0.0..SPELL_TOME_SCROLL_REPLACE_CHANCE).contains(&roll_0_to_1)
}

/// Horse Armor Pack (`DLCHorseArmor.esp`) cross-reference to `GAP-33` (`living_world.rs`).
pub const HORSE_ARMOR_HP_CAP_REF: f32 = HORSE_ARMOR_MAX_HEALTH_CAP;
pub const HORSE_ARMOR_RATING_BONUS: i32 = 0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daedric_shrine_table_complete_and_mq08_exclusions() {
        assert_eq!(DAEDRIC_SHRINES.len(), 15);
        assert_eq!(MQ08_ELIGIBLE_ARTIFACTS.len(), 15);
        assert!(is_mq08_sacrificable_artifact(ARTIFACT_AZURAS_STAR, Some(2)));
        assert!(!is_mq08_sacrificable_artifact(EXCLUDED_GRAY_COWL, Some(2)));
        assert!(!is_mq08_sacrificable_artifact(
            EXCLUDED_STAFF_OF_SHEOGORATH,
            Some(2)
        ));
        assert!(!is_mq08_sacrificable_artifact(
            EXCLUDED_STAFF_OF_EVERSCAMP,
            Some(2)
        ));
        assert!(!is_mq08_sacrificable_artifact(EXCLUDED_UMBRA, Some(2)));
        assert!(!is_mq08_sacrificable_artifact(FormId(0x0200_1AB0), Some(2)));
        assert!(ShrineTimeWindow::DawnOrDusk.matches_hour(6.0));
        assert!(ShrineTimeWindow::DawnOrDusk.matches_hour(18.0));
        assert!(!ShrineTimeWindow::DawnOrDusk.matches_hour(12.0));
        assert!(ShrineTimeWindow::MidnightToDawn.matches_hour(2.0));
        assert!(!ShrineTimeWindow::MidnightToDawn.matches_hour(14.0));
    }

    #[test]
    fn guild_expulsion_and_arena_dq() {
        let mut mg = GuildMembershipState::new(ExpulsionGuild::MagesGuild);
        assert_eq!(
            record_guild_crime(&mut mg, GuildCrimeKind::Assault, 1),
            GuildCrimeOutcome::Ignored
        );
        assert!(matches!(
            record_guild_crime(&mut mg, GuildCrimeKind::Theft, 1),
            GuildCrimeOutcome::Suspended { strike: 1, .. }
        ));
        assert!(reinstate_guild_member(&mut mg));
        assert!(matches!(
            record_guild_crime(&mut mg, GuildCrimeKind::Murder, 1),
            GuildCrimeOutcome::Suspended { strike: 2, .. }
        ));
        assert!(reinstate_guild_member(&mut mg));
        assert!(matches!(
            record_guild_crime(&mut mg, GuildCrimeKind::Theft, 1),
            GuildCrimeOutcome::PermanentlyExpelled { strike: 3, .. }
        ));
        assert!(!reinstate_guild_member(&mut mg));

        let mut arena = ArenaRulesState {
            match_active: true,
            issued_raiment_heavy: Some(true),
            ..Default::default()
        };
        assert_eq!(
            check_arena_raiment_and_apply_dq(&mut arena, false, None, false),
            ArenaDqOutcome::FirstWarning
        );
        arena.match_active = true;
        assert_eq!(
            check_arena_raiment_and_apply_dq(&mut arena, true, Some(false), false),
            ArenaDqOutcome::PermanentlyBanned
        );
        assert_eq!(arena_gc_max_reward(30, 3), 4470);
    }

    #[test]
    fn si_mechanics_and_dlc_signatures() {
        let mut ob = ObeliskOrderState::default();
        assert_eq!(
            apply_damage_to_obelisk_priest(&mut ob, 10.0, 50.0).1,
            ObeliskPriestHitOutcome::KnockedUnconsciousImmortal
        );
        assert!(!overload_obelisk_with_heart(&mut ob));
        assert!(!overload_obelisk_with_heart(&mut ob));
        assert!(overload_obelisk_with_heart(&mut ob));
        assert!(ob.crystal_chest_unlocked);
        assert_eq!(
            apply_damage_to_obelisk_priest(&mut ob, 10.0, 50.0).1,
            ObeliskPriestHitOutcome::Killed
        );

        let mut staff = StaffOfSheogorathState::default();
        let res = cast_staff_of_sheogorath(
            &mut staff,
            &[
                StaffTargetCandidate {
                    actor: FormId(0x1),
                    distance_ft: 40.0,
                    is_actively_fighting: true,
                    is_immune_boss: false,
                },
                StaffTargetCandidate {
                    actor: FormId(0x2),
                    distance_ft: 40.0,
                    is_actively_fighting: false,
                    is_immune_boss: false,
                },
            ],
        )
        .unwrap();
        assert_eq!(res.audio_cue, "Hold");
        assert_eq!(res.newly_frozen, vec![FormId(0x1)]);
        assert_eq!(tick_staff_of_sheogorath(&mut staff, 15.0), Some("Release"));

        assert_eq!(effective_alchemy_for_brewing(50, 40, false), 50);
        assert_eq!(effective_alchemy_for_brewing(50, 40, true), 65);
        assert_eq!(HORSE_ARMOR_HP_CAP_REF, 750.0);
        assert_eq!(HORSE_ARMOR_RATING_BONUS, 0);
    }
}
