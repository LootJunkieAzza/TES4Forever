//! Oblivion (TES4) Wave 9.2 support for all 10 official DLCs:
//! 1. Shivering Isles (`Oblivion.esm` baked `SE*` + 85-byte `DLCShiveringIsles.esp` stub)
//! 2. Knights of the Nine (`Knights.esp`: 9 Wayshrines, Tiber Septim Gray Cowl block, Crusader Relics infamy guard)
//! 3. Frostcrag Spire (`DLCFrostcrag.esp`: upgrades, Magetallow Candles, Atronach Altar, Alchemy buff, telepads)
//! 4. Battlehorn Castle (`DLCBattlehornCastle.esp`: Dwemer Forge, 9+ upgrades -> stage 100, wine barrels, trophies)
//! 5. Vile Lair (`DLCVileLair.esp`: Font of Renewal, Vampire Cattle, Shrine of Sithis tiered blessings, Chokeberry)
//! 6. Thieves Den (`DLCThievesDen.esp`: skeleton clear, 6 upgrades, pirate crew thresholds, weekly plunder runs)
//! 7. Orrery (`DLCOrrery.esp`: 5 Dwarven parts, repair quest, 8 moon-phase Greater Powers)
//! 8. Mehrunes' Razor (`DLCMehrunesRazor.esp`: Bezoar puzzle, Luck-scaled banish formula & soul counter)
//! 9. Spell Tomes (`DLCSpellTomes.esp`: 286 `BOOK` tomes, 61 new `SPEL`, `read_spell_tome`)
//! 10. Horse Armor (`DLCHorseArmor.esp`: Steel/Elven variants for all 10 horses + damage reduction)
//!
//! Strictly gated on `Game::is_oblivion()` (`HeaderFormat::Tes4`) so Fallout: New Vegas
//! and TTW games are completely unaffected.

use crate::game::Game;
use crate::oblivion_gates::{
    advance_quest_stage, emit_oblivion_message, reconcile_se_cowl_transition, GrayCowlState,
    CLOT_TG_GRAY_FOX_COWL,
};
use crate::oblivion_scripts::GOLD_001;
use fnv_sim::FormId;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Official non-SI Oblivion DLC plugin filenames (case-insensitive load-order lookup).
pub const PLUGIN_KNIGHTS: &str = "Knights.esp";
pub const PLUGIN_FROSTCRAG: &str = "DLCFrostcrag.esp";
pub const PLUGIN_BATTLEHORN: &str = "DLCBattlehornCastle.esp";
pub const PLUGIN_VILE_LAIR: &str = "DLCVileLair.esp";
pub const PLUGIN_THIEVES_DEN: &str = "DLCThievesDen.esp";
pub const PLUGIN_ORRERY: &str = "DLCOrrery.esp";
pub const PLUGIN_MEHRUNES_RAZOR: &str = "DLCMehrunesRazor.esp";
pub const PLUGIN_SPELL_TOMES: &str = "DLCSpellTomes.esp";
pub const PLUGIN_HORSE_ARMOR: &str = "DLCHorseArmor.esp";

/// A plugin-relative 24-bit local FormID belonging to one of the 9 non-SI official
/// Oblivion DLC `.esp` plugins, resolved dynamically against the plugin's actual
/// runtime load-order index so all 10 official DLCs load simultaneously with zero
/// `0x01xxxxxx` FormID collisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DlcFormId {
    pub plugin: &'static str,
    pub local_id: u32,
}

impl DlcFormId {
    pub const fn new(plugin: &'static str, local_id: u32) -> Self {
        Self {
            plugin,
            local_id: local_id & 0x00FF_FFFF,
        }
    }

    /// Resolves this plugin-local ID to a global `FormId` using `mod_index`.
    pub const fn with_mod_index(self, mod_index: u8) -> FormId {
        FormId(((mod_index as u32) << 24) | (self.local_id & 0x00FF_FFFF))
    }

    /// Resolves this plugin-local ID against `data.load_order` (case-insensitive).
    /// Returns `None` if the owning DLC `.esp` is not present in `data.load_order`.
    pub fn resolve_in(self, data: &crate::data::GameData) -> Option<FormId> {
        dlc_mod_index(data, self.plugin).map(|idx| self.with_mod_index(idx))
    }

    /// Resolves against `data.load_order`, falling back to mod index `1` only when
    /// the plugin is absent from a minimal synthetic test load order.
    pub fn resolve_or_default(self, data: &crate::data::GameData) -> FormId {
        self.resolve_in(data).unwrap_or_else(|| self.with_mod_index(1))
    }

    /// Returns `true` if `form` matches this DLC record's 24-bit local ID and belongs
    /// to this DLC plugin in `data.load_order` (or has high byte `>= 1` when the
    /// plugin is absent in a minimal synthetic unit test).
    pub fn matches(self, data: &crate::data::GameData, form: FormId) -> bool {
        if (form.0 & 0x00FF_FFFF) != self.local_id {
            return false;
        }
        match dlc_mod_index(data, self.plugin) {
            Some(idx) => (form.0 >> 24) == u32::from(idx),
            None => (form.0 >> 24) != 0,
        }
    }
}

/// Looks up the runtime load-order mod index (`0..=254`) for a plugin filename
/// (case-insensitive match against `data.load_order`).
pub fn dlc_mod_index(data: &crate::data::GameData, plugin_name: &str) -> Option<u8> {
    data.load_order
        .iter()
        .position(|p| p.eq_ignore_ascii_case(plugin_name))
        .and_then(|i| u8::try_from(i).ok())
}

/// Replaces the high byte of a plugin-local FormID with its actual runtime load-order
/// index. `Oblivion.esm` (`0x00xxxxxx`) IDs are returned unchanged.
pub const fn resolve_dlc_form_id(base: FormId, mod_index: u8) -> FormId {
    if (base.0 >> 24) == 0 {
        base
    } else {
        FormId(((mod_index as u32) << 24) | (base.0 & 0x00FF_FFFF))
    }
}

/// Unified serializable runtime state for all 10 official Oblivion DLCs [design].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OblivionDlcState {
    #[serde(default)]
    pub staff: crate::oblivion_quests_dlc::StaffOfSheogorathState,
    #[serde(default)]
    pub minion: crate::oblivion_quests_dlc::DarkMinionState,
    pub shivering_isles: ShiveringIslesState,
    pub knights: KnightsOfTheNineState,
    pub frostcrag: FrostcragState,
    pub battlehorn: BattlehornState,
    pub vile_lair: VileLairState,
    pub thieves_den: ThievesDenState,
    pub orrery: OrreryState,
    pub mehrunes_razor: MehrunesRazorState,
    pub spell_tomes: SpellTomesState,
    pub horse_armor: HorseArmorState,
}

// ============================================================================
// 1. Shivering Isles (`Oblivion.esm` + 85-byte `DLCShiveringIsles.esp` stub)
// ============================================================================

/// `DLCShiveringIsles.esp` is an 85-byte dummy stub; all `SE*` records live in `Oblivion.esm`
/// (`0x00xxxxxx`) [observed: DLCShiveringIsles.esp, Oblivion.esm].
pub const SI_STUB_EXPECTED_BYTES: usize = 85;
pub const WRLD_SE_WORLD: FormId = FormId(0x0000_9F18);
pub const WRLD_SE_THE_FRINGE: FormId = FormId(0x0001_1F7B);
pub const WRLD_SE_THE_FRINGE_ORDERED: FormId = FormId(0x0001_1F7C);
pub const WRLD_SE_BLISS: FormId = FormId(0x0001_1F7D);
pub const WRLD_SE_CRUCIBLE: FormId = FormId(0x0001_1F7E);
pub const WRLD_SE_PALACE: FormId = FormId(0x0001_22E5);

/// Key SI main quests [observed: Oblivion.esm].
pub const QUST_SE01_DOOR: FormId = FormId(0x0001_33BF);
pub const QUST_SE02_FRINGE: FormId = FormId(0x0001_1F9D);
pub const QUST_SE04_ADDICTION: FormId = FormId(0x0001_2105);
pub const QUST_SE07_ACCESSION: FormId = FormId(0x0001_20EA);
pub const QUST_SE09_REBUILD_GATEKEEPER: FormId = FormId(0x0001_3564);
pub const QUST_SE13_END_OF_ORDER: FormId = FormId(0x0001_5641);
pub const QUST_SE14_PRINCE_OF_MADNESS: FormId = FormId(0x0003_B819);
pub const QUST_SE30_ANTIPODEAN_HAMMER: FormId = FormId(0x0001_5639);
pub const QUST_SE_OBELISKS: FormId = FormId(0x0006_2D30);
pub const GLOB_SE_CRIME_GOLD: FormId = FormId(0x0004_59CB);
pub const GLOB_SE_OBELISK_MAX_HEARTS: u32 = fnv_oblivion::quests_dlc::SI_OBELISK_MAX_HEARTS;

/// Strange Door, Gatekeeper keys, Obelisk heart, Felldew, and ores [observed: Oblivion.esm].
pub const DOOR_SE01_STRANGE_DOOR: FormId = FormId(0x0001_33BC);
pub const DOOR_SE01_TO_TAMRIEL: FormId = FormId(0x0001_33D2);
pub const KEYM_SE02_MANIA: FormId = FormId(0x0001_20FB);
pub const KEYM_SE02_DEMENTIA: FormId = FormId(0x0001_20FC);
pub const ACTI_SE_OBELISK_NEW: FormId = FormId(0x0008_D305);
pub const INGR_SE_KNIGHT_HEART: FormId = FormId(0x0004_A863);
pub const INGR_SE04_FELLDEW: FormId = FormId(0x0001_3186);
pub const MISC_SE_AMBER: FormId = FormId(0x0001_6568);
pub const MISC_SE_MADNESS_ORE: FormId = FormId(0x0001_2D33);
pub const NPC_SE_CUTTER: FormId = FormId(0x0001_207E);
pub const NPC_SE_DUMAG_GRO_BONK: FormId = FormId(0x0001_559D);

/// All 11 smithable Amber/Madness gear slots [observed: Oblivion.esm `SE30*`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SiSmithSlot {
    Arrows,
    Boots,
    Bow,
    Cuirass,
    Gauntlets,
    Greaves,
    /// Amber Hammer / Madness Claymore.
    HammerOrClaymore,
    Helmet,
    /// Amber Mace / Madness War Axe.
    MaceOrAxe,
    Shield,
    Sword,
}

impl SiSmithSlot {
    pub const ALL: [Self; 11] = [
        Self::Arrows,
        Self::Boots,
        Self::Bow,
        Self::Cuirass,
        Self::Gauntlets,
        Self::Greaves,
        Self::HammerOrClaymore,
        Self::Helmet,
        Self::MaceOrAxe,
        Self::Shield,
        Self::Sword,
    ];

    /// Required ore/amber pieces (`SE30Pieces*` globals) [observed: Oblivion.esm].
    pub const fn ore_cost(self) -> u32 {
        match self {
            Self::Arrows => 1,
            Self::Boots => 2,
            Self::Bow => 2,
            Self::Cuirass => 5,
            Self::Gauntlets => 2,
            Self::Greaves => 3,
            Self::HammerOrClaymore => 4,
            Self::Helmet => 2,
            Self::MaceOrAxe => 2,
            Self::Shield => 2,
            Self::Sword => 3,
        }
    }

    /// Verified Amber Matrix FormID [observed: Oblivion.esm].
    pub const fn amber_matrix_id(self) -> FormId {
        match self {
            Self::Arrows => FormId(0x0001_6CF1),
            Self::Boots => FormId(0x0001_6561),
            Self::Bow => FormId(0x0001_6CF2),
            Self::Cuirass => FormId(0x0001_6562),
            Self::Gauntlets => FormId(0x0001_6560),
            Self::Greaves => FormId(0x0001_657F),
            Self::HammerOrClaymore => FormId(0x0001_6CF3),
            Self::Helmet => FormId(0x0001_657E),
            Self::MaceOrAxe => FormId(0x0001_F3E8),
            Self::Shield => FormId(0x0001_657D),
            Self::Sword => FormId(0x0001_6CF4),
        }
    }

    /// Verified Madness Matrix FormID [observed: Oblivion.esm].
    pub const fn madness_matrix_id(self) -> FormId {
        match self {
            Self::Arrows => FormId(0x0001_F3D5),
            Self::Boots => FormId(0x0001_F3D6),
            Self::Bow => FormId(0x0001_F3D4),
            Self::Cuirass => FormId(0x0001_F3D3),
            Self::Gauntlets => FormId(0x0001_F3D2),
            Self::Greaves => FormId(0x0001_F3D1),
            Self::HammerOrClaymore => FormId(0x0001_F3DE),
            Self::Helmet => FormId(0x0001_F3CF),
            Self::MaceOrAxe => FormId(0x0001_F3EE),
            Self::Shield => FormId(0x0001_F3CE),
            Self::Sword => FormId(0x0001_F3CD),
        }
    }
}

/// Player's Shivering Isles Court alignment choice (`SE02` / `SE07`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SiCourtChoice {
    Undecided,
    Mania,
    Dementia,
}

/// Ore material for SI smithing (`SE30`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SiSmithMaterial {
    Amber,
    MadnessOre,
}

/// Felldew (`0x00013186`) addiction phase (`SE04`) [observed: Oblivion.esm].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FelldewPhase {
    None,
    Euphoria,
    Withdrawal,
    Cured,
}

/// Serializable Shivering Isles runtime state [design].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShiveringIslesState {
    pub gatekeeper_defeated: bool,
    pub court_choice: SiCourtChoice,
    pub se_crime_gold: i32,
    /// Hearts of Order inserted per Obelisk reference (`>= 3` deactivates & opens chest).
    pub obelisk_hearts: BTreeMap<FormId, u32>,
    pub deactivated_obelisks: BTreeSet<FormId>,
    pub felldew_phase: FelldewPhase,
    pub felldew_timer_secs: f32,
}

impl Default for ShiveringIslesState {
    fn default() -> Self {
        Self {
            gatekeeper_defeated: false,
            court_choice: SiCourtChoice::Undecided,
            se_crime_gold: 0,
            obelisk_hearts: BTreeMap::new(),
            deactivated_obelisks: BTreeSet::new(),
            felldew_phase: FelldewPhase::None,
            felldew_timer_secs: 0.0,
        }
    }
}

/// Validates that a `DLCShiveringIsles.esp` plugin file matches the verified 85-byte stub
/// [observed: DLCShiveringIsles.esp].
pub const fn is_valid_si_stub_size(byte_len: usize) -> bool {
    byte_len == SI_STUB_EXPECTED_BYTES
}

/// Toggles `game.oblivion_scripts.in_se_world` when crossing the Strange Door between
/// Tamriel and `SEWorld` (`0x00009F18`), syncing `GrayCowlState` Cyrodiil bounty reconciliation
/// and swapping active bounty between Tamriel and `SECrimeGold` (`0x000459CB`).
pub fn toggle_in_se_world(
    game: &mut Game<'_>,
    si: &mut ShiveringIslesState,
    gray_cowl: &mut GrayCowlState,
    entering_se: bool,
) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    if game.oblivion_scripts.in_se_world == entering_se {
        return true;
    }
    if entering_se {
        reconcile_se_cowl_transition(game, gray_cowl, true);
        game.oblivion_scripts.in_se_world = true;
        // Store Tamriel bounty in gray_cowl.pc_crime_gold when bare-faced, activate SI bounty.
        if !gray_cowl.equipped {
            gray_cowl.pc_crime_gold = game.oblivion_scripts.crime_gold;
        }
        game.oblivion_scripts.crime_gold = si.se_crime_gold;
    } else {
        si.se_crime_gold = game.oblivion_scripts.crime_gold;
        game.oblivion_scripts.crime_gold = gray_cowl.pc_crime_gold;
        game.oblivion_scripts.in_se_world = false;
        reconcile_se_cowl_transition(game, gray_cowl, false);
    }
    true
}

/// Records Gatekeeper defeat (`SE02`), awarding `SE02KeytoMania` (`0x000120FB`) and
/// `SE02KeyToDementia` (`0x000120FC`).
pub fn defeat_gatekeeper(game: &mut Game<'_>, si: &mut ShiveringIslesState) -> bool {
    if !game.is_oblivion() || si.gatekeeper_defeated {
        return false;
    }
    si.gatekeeper_defeated = true;
    let _ = game.world.add_item(FormId::PLAYER_REF, KEYM_SE02_MANIA, 1);
    let _ = game.world.add_item(FormId::PLAYER_REF, KEYM_SE02_DEMENTIA, 1);
    advance_quest_stage(game, QUST_SE02_FRINGE, 190);
    true
}

/// Sets the player's Shivering Isles Court alignment (Mania or Dementia).
pub fn choose_si_court(si: &mut ShiveringIslesState, choice: SiCourtChoice) {
    si.court_choice = choice;
}

/// Smiths an Amber or Madness Ore item using the exact `SE30Pieces*` ore cost and matrix check.
pub fn craft_si_matrix_item(
    game: &mut Game<'_>,
    material: SiSmithMaterial,
    slot: SiSmithSlot,
    use_matrix: bool,
    output_item: FormId,
) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    let ore = match material {
        SiSmithMaterial::Amber => MISC_SE_AMBER,
        SiSmithMaterial::MadnessOre => MISC_SE_MADNESS_ORE,
    };
    let cost = slot.ore_cost() as i32;
    let have_ore = game.world.item_count(FormId::PLAYER_REF, ore).unwrap_or(0);
    if have_ore < cost {
        return false;
    }
    if use_matrix {
        let matrix = match material {
            SiSmithMaterial::Amber => slot.amber_matrix_id(),
            SiSmithMaterial::MadnessOre => slot.madness_matrix_id(),
        };
        let have_matrix = game.world.item_count(FormId::PLAYER_REF, matrix).unwrap_or(0);
        if have_matrix < 1 {
            return false;
        }
        let _ = game.world.remove_item(FormId::PLAYER_REF, matrix, 1);
    }
    let _ = game.world.remove_item(FormId::PLAYER_REF, ore, cost);
    let _ = game.world.add_item(FormId::PLAYER_REF, output_item, 1);
    true
}

/// Inserts one `Heart of Order` (`0x0004A863`) into an Obelisk of Order (`0x0008D305`).
/// Returns `true` when the 3rd heart deactivates the obelisk and opens its chest.
pub fn insert_obelisk_heart(
    game: &mut Game<'_>,
    si: &mut ShiveringIslesState,
    obelisk_ref: FormId,
) -> bool {
    if !game.is_oblivion() || si.deactivated_obelisks.contains(&obelisk_ref) {
        return false;
    }
    let hearts = game
        .world
        .item_count(FormId::PLAYER_REF, INGR_SE_KNIGHT_HEART)
        .unwrap_or(0);
    if hearts < 1 {
        return false;
    }
    let _ = game.world.remove_item(FormId::PLAYER_REF, INGR_SE_KNIGHT_HEART, 1);
    let count = si.obelisk_hearts.entry(obelisk_ref).or_insert(0);
    *count = count.saturating_add(1);
    if *count >= GLOB_SE_OBELISK_MAX_HEARTS {
        si.deactivated_obelisks.insert(obelisk_ref);
        let _ = game.world.set_enabled(obelisk_ref, false);
        advance_quest_stage(game, QUST_SE_OBELISKS, 50);
        return true;
    }
    false
}

/// Consumes `Felldew` (`0x00013186`), initiating euphoria (`SE04` stage `40`) and resetting timer.
pub const FELLDEW_EUPHORIA_DURATION_SECS: f32 = 120.0;

pub fn consume_felldew(game: &mut Game<'_>, si: &mut ShiveringIslesState) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    if si.felldew_phase == FelldewPhase::Cured {
        return false;
    }
    si.felldew_phase = FelldewPhase::Euphoria;
    si.felldew_timer_secs = FELLDEW_EUPHORIA_DURATION_SECS;
    advance_quest_stage(game, QUST_SE04_ADDICTION, 40);
    true
}

/// Advances the Felldew euphoria -> withdrawal timer [design].
pub fn tick_felldew(si: &mut ShiveringIslesState, dt_secs: f32) -> FelldewPhase {
    if si.felldew_phase == FelldewPhase::Euphoria && dt_secs > 0.0 {
        si.felldew_timer_secs -= dt_secs;
        if si.felldew_timer_secs <= 0.0 {
            si.felldew_timer_secs = 0.0;
            si.felldew_phase = FelldewPhase::Withdrawal;
        }
    }
    si.felldew_phase
}

// ============================================================================
// 2. Knights of the Nine (`Knights.esp`)
// ============================================================================

pub const QUST_ND_PILGRIM: DlcFormId = DlcFormId::new(PLUGIN_KNIGHTS, 0x00_2D41);
pub const QUST_ND00_RELIC_GUARD: DlcFormId = DlcFormId::new(PLUGIN_KNIGHTS, 0x00_2D42);
pub const GLOB_ND_PC_INFAMY: DlcFormId = DlcFormId::new(PLUGIN_KNIGHTS, 0x00_0CE7);
pub const FACT_ND_KNIGHTS_OF_THE_NINE: DlcFormId = DlcFormId::new(PLUGIN_KNIGHTS, 0x00_0CEE);

/// All 9 pilgrimage Wayshrines [observed: Oblivion.esm; Tiber Septim overridden by Knights.esp].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum WayshrineDeity {
    Akatosh,
    Arkay,
    Dibella,
    Julianos,
    Kynareth,
    Mara,
    Stendarr,
    TiberSeptim,
    Zenithar,
}

impl WayshrineDeity {
    pub const ALL: [Self; 9] = [
        Self::Akatosh,
        Self::Arkay,
        Self::Dibella,
        Self::Julianos,
        Self::Kynareth,
        Self::Mara,
        Self::Stendarr,
        Self::TiberSeptim,
        Self::Zenithar,
    ];

    /// Maps an `Oblivion.esm` Wayshrine `ACTI` base FormID to its deity [observed: Oblivion.esm].
    pub const fn from_activator(acti: FormId) -> Option<Self> {
        match acti.0 {
            0x0017_721B | 0x0017_7224 | 0x0017_722D | 0x0017_7A27 => Some(Self::Akatosh),
            0x0017_721C | 0x0017_7225 | 0x0017_7A22 => Some(Self::Arkay),
            0x0017_721D | 0x0017_7226 | 0x0017_7A23 => Some(Self::Dibella),
            0x0017_721E | 0x0017_7227 | 0x0017_722E | 0x0017_7A28 => Some(Self::Julianos),
            0x0017_721F | 0x0017_7228 | 0x0017_7A24 => Some(Self::Kynareth),
            0x0017_7220 | 0x0017_7229 | 0x0017_7A25 => Some(Self::Mara),
            0x0017_7221 | 0x0017_722A | 0x0017_722F => Some(Self::Stendarr),
            0x0017_7222 | 0x0017_722B | 0x0017_7230 => Some(Self::TiberSeptim),
            0x0017_7223 | 0x0017_722C | 0x0017_7A26 => Some(Self::Zenithar),
            _ => None,
        }
    }
}

/// Exact verified `Knights.esp` Crusader Relic local FormIDs (high byte stripped)
/// — excludes `NDUmarilClaymore*` [observed: Knights.esp].
pub const CRUSADER_RELIC_LOCAL_IDS: [u32; 80] = [
    // Heavy Armor (30): Boots, Cuirass, Gauntlets, Greaves, Helmet, Shield x 5 tiers
    0x000ECF, 0x000EC7, 0x000EC1, 0x000EBB, 0x000EB5,
    0x000ECE, 0x000EC6, 0x000EC0, 0x000EBA, 0x000EB4,
    0x000ECD, 0x000EC5, 0x000EBF, 0x000EB9, 0x000EB3,
    0x000ECC, 0x000EC4, 0x000EBE, 0x000EB8, 0x000EB2,
    0x000ECB, 0x000EC3, 0x000EBD, 0x000EB7, 0x000EB1,
    0x000ECA, 0x000EC2, 0x000EBC, 0x000EB6, 0x000EB0,
    // Light Armor (30): Boots, Cuirass, Gauntlets, Greaves, Helmet, Shield x 5 tiers
    0x000EAF, 0x000EA9, 0x000EA3, 0x000E9D, 0x000E97,
    0x000EAE, 0x000EA8, 0x000EA2, 0x000E9C, 0x000E96,
    0x000EAD, 0x000EA7, 0x000EA1, 0x000E9B, 0x000E95,
    0x000EAC, 0x000EA6, 0x000EA0, 0x000E9A, 0x000E94,
    0x000EAB, 0x000EA5, 0x000E9F, 0x000E99, 0x000E93,
    0x000EAA, 0x000EA4, 0x000E9E, 0x000E98, 0x000E92,
    // ND08 Sword (5)
    0x000F47, 0x000F46, 0x000F45, 0x000F44, 0x000F49,
    // Mace (7)
    0x000F32, 0x000F33, 0x000F42, 0x000F41, 0x000F40, 0x000F48, 0x000F4B,
    // Sword (7) + Pelinal sword (1)
    0x000F30, 0x000F31, 0x000F43, 0x000F3F, 0x000F3E, 0x000F3D, 0x000F4A, 0x000F2F,
];

/// Returns `true` if `item` is a Crusader Relic matching `knights_mod_index`.
pub fn is_crusader_relic(item: FormId, knights_mod_index: u8) -> bool {
    if (item.0 >> 24) != u32::from(knights_mod_index) {
        return false;
    }
    let local = item.0 & 0x00FF_FFFF;
    CRUSADER_RELIC_LOCAL_IDS.contains(&local)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnightsOfTheNineState {
    pub prayed_wayshrines: BTreeSet<WayshrineDeity>,
    pub pilgrims_grace_granted: bool,
    pub relic_unequip_warnings: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WayshrineOutcome {
    NotOblivion,
    BlockedByGrayCowl,
    Prayed {
        deity: WayshrineDeity,
        total_prayed: usize,
        pilgrimage_completed: bool,
    },
}

/// Prays at one of the 9 pilgrimage Wayshrines (`NDPilgrim 0x01002D41`).
/// Explicitly blocks Tiber Septim (`0x00177222`/`2B`/`30`) if the Gray Cowl (`0x00022E81`)
/// is equipped [observed: Knights.esp `ShrineTiberSeptim 0x00177216`].
/// Completing all 9 zeros `game.oblivion_scripts.infamy` and grants `AbPilgrimsGrace`.
pub fn pray_wayshrine(
    game: &mut Game<'_>,
    state: &mut KnightsOfTheNineState,
    gray_cowl: &GrayCowlState,
    deity: WayshrineDeity,
) -> WayshrineOutcome {
    if !game.is_oblivion() {
        return WayshrineOutcome::NotOblivion;
    }
    let cowl_equipped = gray_cowl.equipped
        || game
            .world
            .inspect_inventory(FormId::PLAYER_REF)
            .is_ok_and(|inv| inv.is_equipped(CLOT_TG_GRAY_FOX_COWL));
    if deity == WayshrineDeity::TiberSeptim && cowl_equipped {
        emit_oblivion_message(
            game,
            "The Wayshrine of Tiber Septim refuses your prayer while wearing the Gray Cowl.",
            "ShrineTiberSeptim",
        );
        return WayshrineOutcome::BlockedByGrayCowl;
    }

    state.prayed_wayshrines.insert(deity);
    game.oblivion_world.wayshrines.visit(deity.into());
    let total_prayed = state.prayed_wayshrines.len();
    let completed = total_prayed == WayshrineDeity::ALL.len();
    if completed {
        game.oblivion_scripts.infamy = 0;
        state.pilgrims_grace_granted = true;
        // Clear shrine set so repeat penance after earning new infamy requires all 9 again.
        state.prayed_wayshrines.clear();
        let pilgrim_quest = QUST_ND_PILGRIM.resolve_or_default(game.data);
        advance_quest_stage(game, pilgrim_quest, 200);
    }
    WayshrineOutcome::Prayed {
        deity,
        total_prayed,
        pilgrimage_completed: completed,
    }
}

/// Canonical Knights of the Nine / wilderness Wayshrine prayer operating directly on
/// `game.oblivion_world` (syncing both `dlc.knights` and `wayshrines`).
pub fn pray_wayshrine_on_game(game: &mut Game<'_>, deity: WayshrineDeity) -> WayshrineOutcome {
    if !game.is_oblivion() {
        return WayshrineOutcome::NotOblivion;
    }
    let mut knights = std::mem::take(&mut game.oblivion_world.dlc.knights);
    let gray_cowl = game.oblivion_world.gray_cowl.clone();
    let outcome = pray_wayshrine(game, &mut knights, &gray_cowl, deity);
    game.oblivion_world.dlc.knights = knights;
    outcome
}

/// Enforces `ND00` (`Knights.esp` local `0x002D42`) Crusader Relic infamy guard: if player
/// infamy `>= 1`, refuses/unequips all equipped Crusader Relics and returns the list of
/// unequipped items. Resolves `Knights.esp`'s runtime load-order index from `game.data`
/// when loaded, falling back to `knights_mod_index` for minimal synthetic tests.
pub fn enforce_crusader_relic_infamy(
    game: &mut Game<'_>,
    state: &mut KnightsOfTheNineState,
    knights_mod_index: u8,
) -> Vec<FormId> {
    if !game.is_oblivion() || game.oblivion_scripts.infamy < 1 {
        return Vec::new();
    }
    let resolved_idx = dlc_mod_index(game.data, PLUGIN_KNIGHTS).unwrap_or(knights_mod_index);
    let equipped: Vec<FormId> = game
        .world
        .inspect_inventory(FormId::PLAYER_REF)
        .map(|inv| {
            inv.equipped_iter()
                .filter(|&item| is_crusader_relic(item, resolved_idx))
                .collect()
        })
        .unwrap_or_default();
    for &item in &equipped {
        let _ = game.world.unequip(FormId::PLAYER_REF, item);
        state.relic_unequip_warnings = state.relic_unequip_warnings.saturating_add(1);
    }
    equipped
}

/// Returns `true` when equipping `item` is permitted under the `ND00` infamy rule.
pub fn can_equip_crusader_relic(game: &Game<'_>, item: FormId, knights_mod_index: u8) -> bool {
    if !game.is_oblivion() {
        return true;
    }
    let resolved_idx = dlc_mod_index(game.data, PLUGIN_KNIGHTS).unwrap_or(knights_mod_index);
    !(is_crusader_relic(item, resolved_idx) && game.oblivion_scripts.infamy >= 1)
}

// ============================================================================
// 3. Frostcrag Spire (`DLCFrostcrag.esp`)
// ============================================================================

pub const QUST_FROSTCRAG: DlcFormId = DlcFormId::new(PLUGIN_FROSTCRAG, 0x00_0D53);
pub const ACTI_FROSTCRAG_ATRONACH_ALTAR: DlcFormId = DlcFormId::new(PLUGIN_FROSTCRAG, 0x00_0D18);
pub const ITEM_FROSTCRAG_MAGETALLOW_CANDLE: DlcFormId = DlcFormId::new(PLUGIN_FROSTCRAG, 0x00_0D44);
pub const ACTI_FROSTCRAG_ALCHEMY_STATION: DlcFormId = DlcFormId::new(PLUGIN_FROSTCRAG, 0x00_858B);
pub const SPEL_FROSTCRAG_ALCHEMY_BUFF: DlcFormId = DlcFormId::new(PLUGIN_FROSTCRAG, 0x01_3131);
pub const NPC_AURELINWAE: DlcFormId = DlcFormId::new(PLUGIN_FROSTCRAG, 0x00_1246);
pub const CONT_FROSTCRAG_ADDONS: DlcFormId = DlcFormId::new(PLUGIN_FROSTCRAG, 0x00_124E);
pub const DOOR_FROSTCRAG_TELEPAD_TOWER: DlcFormId = DlcFormId::new(PLUGIN_FROSTCRAG, 0x00_AE35);
pub const DOOR_FROSTCRAG_TELEPAD_BRUMA: DlcFormId = DlcFormId::new(PLUGIN_FROSTCRAG, 0x00_BD27);
pub const DOOR_FROSTCRAG_TELEPAD_KVATCH: DlcFormId = DlcFormId::new(PLUGIN_FROSTCRAG, 0x00_8012);

pub const FROSTCRAG_RECEIPT_BEDROOM: DlcFormId = DlcFormId::new(PLUGIN_FROSTCRAG, 0x00_0D5A);
pub const FROSTCRAG_RECEIPT_VAULT: DlcFormId = DlcFormId::new(PLUGIN_FROSTCRAG, 0x00_0D5D);
pub const FROSTCRAG_RECEIPT_LIBRARY: DlcFormId = DlcFormId::new(PLUGIN_FROSTCRAG, 0x00_0D5E);
pub const FROSTCRAG_RECEIPT_APPARATUS: DlcFormId = DlcFormId::new(PLUGIN_FROSTCRAG, 0x00_0D5F);

pub const CREA_FROSTCRAG_ATRONACH_FLAME: DlcFormId = DlcFormId::new(PLUGIN_FROSTCRAG, 0x00_1254);
pub const CREA_FROSTCRAG_ATRONACH_FROST: DlcFormId = DlcFormId::new(PLUGIN_FROSTCRAG, 0x00_0D26);
pub const CREA_FROSTCRAG_ATRONACH_STORM: DlcFormId = DlcFormId::new(PLUGIN_FROSTCRAG, 0x00_0D27);

pub const FROSTCRAG_ALCHEMY_BUFF_AMOUNT: i32 =
    fnv_oblivion::quests_dlc::FROSTCRAG_ALCHEMICAL_BRILLIANCE_BONUS;
pub const FROSTCRAG_ATRONACH_SALT_COST: i32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AtronachKind {
    Flame,
    Frost,
    Storm,
}

impl AtronachKind {
    pub const fn creature_form_id(self) -> DlcFormId {
        match self {
            Self::Flame => CREA_FROSTCRAG_ATRONACH_FLAME,
            Self::Frost => CREA_FROSTCRAG_ATRONACH_FROST,
            Self::Storm => CREA_FROSTCRAG_ATRONACH_STORM,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrostcragState {
    pub purchased_upgrades: BTreeSet<FormId>,
    pub spellmaking_candles_lit: bool,
    pub enchanting_candles_lit: bool,
    pub active_atronach: Option<AtronachKind>,
    pub alchemy_buff_active: bool,
    pub bruma_telepad_unlocked: bool,
}

pub fn light_frostcrag_spellmaking_candles(
    game: &mut Game<'_>,
    state: &mut FrostcragState,
    candle_item: FormId,
) -> bool {
    if !game.is_oblivion() || state.spellmaking_candles_lit {
        return false;
    }
    if game.world.item_count(FormId::PLAYER_REF, candle_item).unwrap_or(0) < 1 {
        return false;
    }
    let _ = game.world.remove_item(FormId::PLAYER_REF, candle_item, 1);
    state.spellmaking_candles_lit = true;
    true
}

pub fn light_frostcrag_enchanting_candles(
    game: &mut Game<'_>,
    state: &mut FrostcragState,
    candle_item: FormId,
) -> bool {
    if !game.is_oblivion() || state.enchanting_candles_lit {
        return false;
    }
    if game.world.item_count(FormId::PLAYER_REF, candle_item).unwrap_or(0) < 1 {
        return false;
    }
    let _ = game.world.remove_item(FormId::PLAYER_REF, candle_item, 1);
    state.enchanting_candles_lit = true;
    true
}

/// Summons a permanent Frostcrag Atronach follower (`3x` matching Salts) [observed: DLCFrostcrag.esp].
pub fn summon_frostcrag_atronach(
    game: &mut Game<'_>,
    state: &mut FrostcragState,
    kind: AtronachKind,
    salt_item: FormId,
) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    let count = game.world.item_count(FormId::PLAYER_REF, salt_item).unwrap_or(0);
    if count < FROSTCRAG_ATRONACH_SALT_COST {
        return false;
    }
    let _ = game
        .world
        .remove_item(FormId::PLAYER_REF, salt_item, FROSTCRAG_ATRONACH_SALT_COST);
    state.active_atronach = Some(kind);
    true
}

/// Updates Frostcrag Alchemy Station proximity buff (`+15` Alchemy within distance `100`).
pub fn update_frostcrag_alchemy_buff(
    game: &Game<'_>,
    state: &mut FrostcragState,
    distance: f32,
) -> i32 {
    if !game.is_oblivion() {
        return 0;
    }
    state.alchemy_buff_active = distance <= 100.0;
    if state.alchemy_buff_active {
        FROSTCRAG_ALCHEMY_BUFF_AMOUNT
    } else {
        0
    }
}

/// Unlocks Bruma telepad after `MG14Plot >= 10` [observed: DLCFrostcrag.esp].
pub fn check_frostcrag_bruma_telepad(state: &mut FrostcragState, mg14_plot_stage: i32) -> bool {
    if mg14_plot_stage >= 10 {
        state.bruma_telepad_unlocked = true;
    }
    state.bruma_telepad_unlocked
}

// ============================================================================
// 4. Battlehorn Castle (`DLCBattlehornCastle.esp`)
// ============================================================================

pub const QUST_BATTLEHORN: DlcFormId = DlcFormId::new(PLUGIN_BATTLEHORN, 0x00_B089);
pub const ACTI_BATTLEHORN_DWEMER_FORGE: DlcFormId = DlcFormId::new(PLUGIN_BATTLEHORN, 0x00_A69F);
pub const SPEL_BATTLEHORN_ARMORER_BUFF: DlcFormId = DlcFormId::new(PLUGIN_BATTLEHORN, 0x00_C512);
pub const BATTLEHORN_ARMORER_BUFF_AMOUNT: i32 = 15;
pub const BATTLEHORN_UPGRADES_FOR_COMPLETION: usize = 9;

/// Verified Battlehorn upgrade receipt IDs [observed: DLCBattlehornCastle.esp].
pub const BATTLEHORN_RECEIPT_BEDROOM: DlcFormId = DlcFormId::new(PLUGIN_BATTLEHORN, 0x00_B097);
pub const BATTLEHORN_RECEIPT_LIBRARY: DlcFormId = DlcFormId::new(PLUGIN_BATTLEHORN, 0x00_B098);
pub const BATTLEHORN_RECEIPT_DINING: DlcFormId = DlcFormId::new(PLUGIN_BATTLEHORN, 0x00_B099);
pub const BATTLEHORN_RECEIPT_KITCHEN: DlcFormId = DlcFormId::new(PLUGIN_BATTLEHORN, 0x00_B09A);
pub const BATTLEHORN_RECEIPT_WINE_CELLAR: DlcFormId = DlcFormId::new(PLUGIN_BATTLEHORN, 0x00_B09C);
pub const BATTLEHORN_RECEIPT_TRAINING_ROOM: DlcFormId = DlcFormId::new(PLUGIN_BATTLEHORN, 0x00_B09D);
pub const BATTLEHORN_RECEIPT_TROPHY_HALL: DlcFormId = DlcFormId::new(PLUGIN_BATTLEHORN, 0x00_B0A1);
pub const BATTLEHORN_RECEIPT_FORGE: DlcFormId = DlcFormId::new(PLUGIN_BATTLEHORN, 0x00_B0AC);
pub const BATTLEHORN_RECEIPT_MEN_AT_ARMS: DlcFormId = DlcFormId::new(PLUGIN_BATTLEHORN, 0x00_D42B);
pub const BATTLEHORN_RECEIPT_CAPTAIN: DlcFormId = DlcFormId::new(PLUGIN_BATTLEHORN, 0x00_D42E);

/// Sample custom wine dispensables from Wine Cellar barrels [observed: DLCBattlehornCastle.esp].
pub const ALCH_FROSTDEW_BLANC: DlcFormId = DlcFormId::new(PLUGIN_BATTLEHORN, 0x00_A6A2);
pub const ALCH_COLOVIAN_BATTLE_CRY: DlcFormId = DlcFormId::new(PLUGIN_BATTLEHORN, 0x00_A6A5);
pub const ALCH_ARGONIAN_BLOODWINE: DlcFormId = DlcFormId::new(PLUGIN_BATTLEHORN, 0x00_A6A8);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattlehornState {
    pub purchased_upgrades: BTreeSet<FormId>,
    pub trophies_mounted: BTreeSet<FormId>,
    pub forge_buff_active: bool,
    pub wines_dispensed: u32,
}

/// Purchases a Battlehorn Castle upgrade; reaching `TotalBought >= 9` sets stage `100`
/// [observed: DLCBattlehornCastle.esp].
pub fn buy_battlehorn_upgrade(
    game: &mut Game<'_>,
    state: &mut BattlehornState,
    receipt: FormId,
) -> bool {
    if !game.is_oblivion() || !state.purchased_upgrades.insert(receipt) {
        return false;
    }
    let bh_quest = QUST_BATTLEHORN.resolve_or_default(game.data);
    if BATTLEHORN_RECEIPT_FORGE.matches(game.data, receipt) {
        advance_quest_stage(game, bh_quest, 45);
    } else if BATTLEHORN_RECEIPT_WINE_CELLAR.matches(game.data, receipt) {
        advance_quest_stage(game, bh_quest, 81);
    }
    if state.purchased_upgrades.len() >= BATTLEHORN_UPGRADES_FOR_COMPLETION {
        advance_quest_stage(game, bh_quest, 100);
    }
    true
}

/// Updates Battlehorn Dwemer Forge proximity buff (`+15` Armorer within distance `300`)
/// [observed: DLCBattlehornCastle.esp].
pub fn update_battlehorn_forge_buff(
    game: &Game<'_>,
    state: &mut BattlehornState,
    distance: f32,
) -> i32 {
    if !game.is_oblivion() {
        return 0;
    }
    state.forge_buff_active = distance <= 300.0;
    if state.forge_buff_active {
        BATTLEHORN_ARMORER_BUFF_AMOUNT
    } else {
        0
    }
}

pub fn dispense_battlehorn_wine(
    game: &mut Game<'_>,
    state: &mut BattlehornState,
    wine_item: FormId,
) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    let _ = game.world.add_item(FormId::PLAYER_REF, wine_item, 1);
    state.wines_dispensed = state.wines_dispensed.saturating_add(1);
    true
}

pub fn mount_battlehorn_trophy(state: &mut BattlehornState, trophy_id: FormId) -> bool {
    state.trophies_mounted.insert(trophy_id)
}

// ============================================================================
// 5. Vile Lair / Deepscorn Hollow (`DLCVileLair.esp`)
// ============================================================================

pub const QUST_VILE_LAIR: DlcFormId = DlcFormId::new(PLUGIN_VILE_LAIR, 0x00_41C4);
pub const ACTI_FONT_OF_RENEWAL: DlcFormId = DlcFormId::new(PLUGIN_VILE_LAIR, 0x00_30E7);
pub const INGR_PURGEBLOOD_SALTS: DlcFormId = DlcFormId::new(PLUGIN_VILE_LAIR, 0x00_1372);
pub const ACTI_SHRINE_OF_SITHIS: DlcFormId = DlcFormId::new(PLUGIN_VILE_LAIR, 0x00_1378);
pub const MISC_ICHOR_OF_SITHIS: DlcFormId = DlcFormId::new(PLUGIN_VILE_LAIR, 0x00_4B9B);
pub const NPC_VILE_LAIR_PRISONER: DlcFormId = DlcFormId::new(PLUGIN_VILE_LAIR, 0x00_0DB1);
pub const INGR_CHOKEBERRY: DlcFormId = DlcFormId::new(PLUGIN_VILE_LAIR, 0x00_9BFE);
pub const SPEL_CHOKEBERRY: DlcFormId = DlcFormId::new(PLUGIN_VILE_LAIR, 0x00_9BFF);

/// Shrine of Sithis tiered daily blessings scaled by Infamy (`<=20 / <=50 / <=90 / >90`)
/// [observed: DLCVileLair.esp].
pub const SPEL_SITHIS_BLESSING_0: DlcFormId = DlcFormId::new(PLUGIN_VILE_LAIR, 0x00_1379);
pub const SPEL_SITHIS_BLESSING_1: DlcFormId = DlcFormId::new(PLUGIN_VILE_LAIR, 0x00_A5D6);
pub const SPEL_SITHIS_BLESSING_2: DlcFormId = DlcFormId::new(PLUGIN_VILE_LAIR, 0x00_A5D4);
pub const SPEL_SITHIS_BLESSING_3: DlcFormId = DlcFormId::new(PLUGIN_VILE_LAIR, 0x00_A5D0);

/// Vile Lair upgrade receipts [observed: DLCVileLair.esp].
pub const VILE_LAIR_RECEIPT_BEDROOM: DlcFormId = DlcFormId::new(PLUGIN_VILE_LAIR, 0x00_46AE);
pub const VILE_LAIR_RECEIPT_DINING: DlcFormId = DlcFormId::new(PLUGIN_VILE_LAIR, 0x00_46AF);
pub const VILE_LAIR_RECEIPT_STUDY: DlcFormId = DlcFormId::new(PLUGIN_VILE_LAIR, 0x00_46B0);
pub const VILE_LAIR_RECEIPT_STORAGE: DlcFormId = DlcFormId::new(PLUGIN_VILE_LAIR, 0x00_46B1);
pub const VILE_LAIR_RECEIPT_MINION: DlcFormId = DlcFormId::new(PLUGIN_VILE_LAIR, 0x00_46B2);
pub const VILE_LAIR_RECEIPT_CELL: DlcFormId = DlcFormId::new(PLUGIN_VILE_LAIR, 0x00_46B3);
pub const VILE_LAIR_RECEIPT_VENOMGROWTH: DlcFormId = DlcFormId::new(PLUGIN_VILE_LAIR, 0x00_4B9C);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct VileLairState {
    pub ichor_activated: bool,
    pub last_sithis_blessing_day: Option<f32>,
    pub vampirism_cured_count: u32,
    pub cattle_feed_count: u32,
    pub purchased_upgrades: BTreeSet<FormId>,
}

/// Cures vampirism at the Font of Renewal (`0x010030E7`) using Purgeblood Salts (`0x01001372`)
/// [observed: DLCVileLair.esp].
pub fn use_font_of_renewal(
    game: &mut Game<'_>,
    state: &mut VileLairState,
    salts_item: FormId,
) -> bool {
    let is_vamp = game.oblivion_scripts.is_vampire
        || game.oblivion_world.vampirism.stage != crate::oblivion_living_world::VampirismStage::None;
    if !game.is_oblivion() || !is_vamp {
        return false;
    }
    if game.world.item_count(FormId::PLAYER_REF, salts_item).unwrap_or(0) < 1 {
        return false;
    }
    let _ = game.world.remove_item(FormId::PLAYER_REF, salts_item, 1);
    let _ = crate::oblivion_living_world::cure_vampirism_on_game(game);
    state.vampirism_cured_count = state.vampirism_cured_count.saturating_add(1);
    true
}

/// Feeds on the unconscious Vile Lair cattle prisoner (`0x01000DB1`) [observed: DLCVileLair.esp].
pub fn feed_on_vampire_cattle(game: &mut Game<'_>, state: &mut VileLairState) -> bool {
    let is_vamp = game.oblivion_scripts.is_vampire
        || game.oblivion_world.vampirism.stage != crate::oblivion_living_world::VampirismStage::None;
    if !game.is_oblivion() || !is_vamp {
        return false;
    }
    let _ = crate::oblivion_living_world::feed_vampire_on_game(game);
    state.cattle_feed_count = state.cattle_feed_count.saturating_add(1);
    true
}

/// Selects the Shrine of Sithis blessing tier by infamy (`<=20 / <=50 / <=90 / >90`)
/// [observed: DLCVileLair.esp].
pub const fn sithis_blessing_for_infamy(infamy: i32) -> DlcFormId {
    match infamy {
        ..=20 => SPEL_SITHIS_BLESSING_0,
        21..=50 => SPEL_SITHIS_BLESSING_1,
        51..=90 => SPEL_SITHIS_BLESSING_2,
        _ => SPEL_SITHIS_BLESSING_3,
    }
}

/// Requests the daily Shrine of Sithis blessing (`IchorofSithis` activated AND `fame < infamy`)
/// [observed: DLCVileLair.esp].
pub fn pray_shrine_of_sithis(
    game: &mut Game<'_>,
    state: &mut VileLairState,
    ichor_item: FormId,
    game_day: f32,
) -> Option<FormId> {
    if !game.is_oblivion() {
        return None;
    }
    if !state.ichor_activated {
        if game.world.item_count(FormId::PLAYER_REF, ichor_item).unwrap_or(0) < 1 {
            return None;
        }
        let _ = game.world.remove_item(FormId::PLAYER_REF, ichor_item, 1);
        state.ichor_activated = true;
    }
    if game.oblivion_scripts.fame >= game.oblivion_scripts.infamy {
        return None;
    }
    if let Some(last) = state.last_sithis_blessing_day {
        if (game_day - last) < 1.0 {
            return None;
        }
    }
    state.last_sithis_blessing_day = Some(game_day);
    Some(sithis_blessing_for_infamy(game.oblivion_scripts.infamy).resolve_or_default(game.data))
}

// ============================================================================
// 6. Thieves Den / Dunbarrow Cove (`DLCThievesDen.esp`)
// ============================================================================

/// Note: `DLCThievesDen.esp` also overrides `0x0002991F Arena` and `0x0002A86B DispositionBlockers`
/// [observed: DLCThievesDen.esp].
pub const QUST_THIEVES_DEN: DlcFormId = DlcFormId::new(PLUGIN_THIEVES_DEN, 0x00_3E84);
pub const THIEVES_DEN_SKELETON_CLEAR_TARGET: u32 = 7;
pub const THIEVES_DEN_PLUNDER_INTERVAL_DAYS: f32 = 7.0;

pub const THIEVES_DEN_UPGRADE_FLETCHER: DlcFormId = DlcFormId::new(PLUGIN_THIEVES_DEN, 0x00_6FDF);
pub const THIEVES_DEN_UPGRADE_STEALTH: DlcFormId = DlcFormId::new(PLUGIN_THIEVES_DEN, 0x00_6FE0);
pub const THIEVES_DEN_UPGRADE_SECURITY: DlcFormId = DlcFormId::new(PLUGIN_THIEVES_DEN, 0x00_6FE1);
pub const THIEVES_DEN_UPGRADE_FENCE: DlcFormId = DlcFormId::new(PLUGIN_THIEVES_DEN, 0x00_6FE2);
pub const THIEVES_DEN_UPGRADE_SUPPLIER: DlcFormId = DlcFormId::new(PLUGIN_THIEVES_DEN, 0x00_6FE3);
pub const THIEVES_DEN_UPGRADE_CAPTAINS_QUARTERS: DlcFormId = DlcFormId::new(PLUGIN_THIEVES_DEN, 0x00_BF4F);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ThievesDenState {
    pub skeletons_killed: u32,
    pub cave_cleared: bool,
    pub purchased_upgrades: BTreeSet<FormId>,
    pub pirates_out: bool,
    pub plunder_departure_day: Option<f32>,
    pub total_plunder_gold: i32,
}

impl ThievesDenState {
    /// Pirate crew unlocked at 2 / 4 / 6 upgrades (`1` / `2` / `3` pirates)
    /// [observed: DLCThievesDen.esp].
    pub fn unlocked_pirate_count(&self) -> u32 {
        match self.purchased_upgrades.len() {
            0..=1 => 0,
            2..=3 => 1,
            4..=5 => 2,
            _ => 3,
        }
    }
}

/// Records skeleton pirate kills (`7` kills -> `DLC06ThievesDen` stage `18`)
/// [observed: DLCThievesDen.esp].
pub fn record_thieves_den_skeleton_kill(game: &mut Game<'_>, state: &mut ThievesDenState) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    state.skeletons_killed = state.skeletons_killed.saturating_add(1);
    if !state.cave_cleared && state.skeletons_killed >= THIEVES_DEN_SKELETON_CLEAR_TARGET {
        state.cave_cleared = true;
        let td_quest = QUST_THIEVES_DEN.resolve_or_default(game.data);
        advance_quest_stage(game, td_quest, 18);
        return true;
    }
    false
}

/// Dispatches the unlocked pirate crew on a weekly plunder run [observed: DLCThievesDen.esp].
pub fn dispatch_pirate_plunder(
    game: &Game<'_>,
    state: &mut ThievesDenState,
    current_day: f32,
) -> bool {
    if !game.is_oblivion() || !state.cave_cleared || state.pirates_out {
        return false;
    }
    if state.unlocked_pirate_count() == 0 {
        return false;
    }
    state.pirates_out = true;
    state.plunder_departure_day = Some(current_day);
    true
}

/// Collects pirate plunder gold once `>= 7.0` days have elapsed since departure [design].
pub fn collect_pirate_plunder(
    game: &mut Game<'_>,
    state: &mut ThievesDenState,
    current_day: f32,
) -> i32 {
    if !game.is_oblivion() || !state.pirates_out {
        return 0;
    }
    let Some(departed) = state.plunder_departure_day else {
        return 0;
    };
    if (current_day - departed) < THIEVES_DEN_PLUNDER_INTERVAL_DAYS {
        return 0;
    }
    let crew = state.unlocked_pirate_count() as i32;
    let payout = crew * 250;
    let _ = game.world.add_item(FormId::PLAYER_REF, GOLD_001, payout);
    state.pirates_out = false;
    state.plunder_departure_day = None;
    state.total_plunder_gold = state.total_plunder_gold.saturating_add(payout);
    payout
}

// ============================================================================
// 7. Orrery (`DLCOrrery.esp`)
// ============================================================================

pub const QUST_ORRERY: DlcFormId = DlcFormId::new(PLUGIN_ORRERY, 0x11_B9FB);
pub const CELL_IMPERIAL_ORRERY: FormId = FormId(0x0002_C173);
pub const NPC_BOTHIEL: FormId = FormId(0x0003_4EB7);

/// 5 Dwarven parts required to repair the Imperial Orrery [observed: DLCOrrery.esp].
pub const ORRERY_PARTS: [DlcFormId; 5] = [
    DlcFormId::new(PLUGIN_ORRERY, 0x11_BEE5), // Coherer
    DlcFormId::new(PLUGIN_ORRERY, 0x11_BEE6), // Tube
    DlcFormId::new(PLUGIN_ORRERY, 0x11_BEE7), // Cylinder
    DlcFormId::new(PLUGIN_ORRERY, 0x11_BEE8), // Cog1
    DlcFormId::new(PLUGIN_ORRERY, 0x11_BEE9), // Cog2
];

/// All 8 moon-phase Greater Powers (`DLCOrreryPower1..8`) [observed: DLCOrrery.esp].
pub const ORRERY_MOON_POWERS: [(DlcFormId, &str); 8] = [
    (DlcFormId::new(PLUGIN_ORRERY, 0x11_DC5F), "Masser's Might"),
    (DlcFormId::new(PLUGIN_ORRERY, 0x11_DC60), "Masser's Grace"),
    (DlcFormId::new(PLUGIN_ORRERY, 0x11_DC62), "Secunda's Will"),
    (DlcFormId::new(PLUGIN_ORRERY, 0x11_DC64), "Secunda's Opportunity"),
    (DlcFormId::new(PLUGIN_ORRERY, 0x11_DC66), "Masser's Alacrity"),
    (DlcFormId::new(PLUGIN_ORRERY, 0x11_DC68), "Secunda's Magnetism"),
    (DlcFormId::new(PLUGIN_ORRERY, 0x11_DC6A), "Secunda's Brilliance"),
    (DlcFormId::new(PLUGIN_ORRERY, 0x11_DC6C), "Masser's Courage"),
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrreryState {
    pub delivered_parts: BTreeSet<FormId>,
    pub repaired: bool,
    pub active_power: Option<FormId>,
}

/// Computes the Orrery moon-phase index `0..=7`: `(GameDaysPassed % 24.0) / 3.0`
/// [observed: DLCOrrery.esp `DLCOrreryConsoleScript`].
pub fn orrery_moon_phase(game_days_passed: f32) -> usize {
    let wrapped = game_days_passed.rem_euclid(24.0);
    let idx = (wrapped / 3.0).floor() as usize;
    idx.min(7)
}

/// Returns the `(DlcFormId, Name)` Greater Power for `game_days_passed`.
pub fn orrery_power_for_day(game_days_passed: f32) -> (DlcFormId, &'static str) {
    ORRERY_MOON_POWERS[orrery_moon_phase(game_days_passed)]
}

/// Delivers one Dwarven Orrery part; completes repair (`stage 100`) when all 5 are delivered.
pub fn deliver_orrery_part(game: &mut Game<'_>, state: &mut OrreryState, part: FormId) -> bool {
    if !game.is_oblivion() || !ORRERY_PARTS.iter().any(|p| p.matches(game.data, part)) {
        return false;
    }
    if !state.delivered_parts.insert(part) {
        return false;
    }
    let orrery_quest = QUST_ORRERY.resolve_or_default(game.data);
    if state.delivered_parts.len() == ORRERY_PARTS.len() {
        state.repaired = true;
        advance_quest_stage(game, orrery_quest, 100);
    } else {
        advance_quest_stage(game, orrery_quest, 30);
    }
    true
}

/// Activates the Imperial Orrery console, granting the current moon-phase Greater Power
/// resolved against `DLCOrrery.esp`'s runtime mod index.
pub fn activate_orrery_console(
    game: &mut Game<'_>,
    state: &mut OrreryState,
    game_days_passed: f32,
) -> Option<(FormId, &'static str)> {
    if !game.is_oblivion() || !state.repaired {
        return None;
    }
    let (local_power, name) = orrery_power_for_day(game_days_passed);
    let power_id = local_power.resolve_or_default(game.data);
    state.active_power = Some(power_id);
    if let Some(obl) = game.player.oblivion.as_mut() {
        if !obl.known_spells.contains(&power_id) {
            obl.known_spells.push(power_id);
        }
    }
    Some((power_id, name))
}

// ============================================================================
// 8. Mehrunes' Razor (`DLCMehrunesRazor.esp`)
// ============================================================================

pub const QUST_MEHRUNES_RAZOR: DlcFormId = DlcFormId::new(PLUGIN_MEHRUNES_RAZOR, 0x00_0ED9);
pub const WEAP_MEHRUNES_RAZOR_01: DlcFormId = DlcFormId::new(PLUGIN_MEHRUNES_RAZOR, 0x00_1AB0);
pub const MISC_DL9_BEZOAR_01: DlcFormId = DlcFormId::new(PLUGIN_MEHRUNES_RAZOR, 0x00_1A16);
pub const ACTI_DL9_PEDESTAL_A: DlcFormId = DlcFormId::new(PLUGIN_MEHRUNES_RAZOR, 0x00_2037);
pub const ACTI_DL9_PEDESTAL_B: DlcFormId = DlcFormId::new(PLUGIN_MEHRUNES_RAZOR, 0x00_253F);
pub const INGR_DL9_BEATING_HEART: DlcFormId = DlcFormId::new(
    PLUGIN_MEHRUNES_RAZOR,
    fnv_oblivion::quests_dlc::BEATING_HEART_LOCAL_ID,
);

/// Canonical Spell Tomes scroll-loot replacement rate (`~25%`) [documented: UESP Oblivion:Spell Tomes].
pub use fnv_oblivion::quests_dlc::SPELL_TOME_SCROLL_REPLACE_CHANCE;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MehrunesRazorState {
    pub bezoar_placed: bool,
    pub soul_total: u32,
}

/// Instant-kill banish percent chance: `clamp(luck * 0.05, 1.0, 10.0)`
/// [observed: DLCMehrunesRazor.esp `MehrunesRazorSCRIPT 0x01001AB2`].
pub fn mehrunes_razor_banish_chance_pct(luck: u8) -> f32 {
    fnv_oblivion::quests_dlc::mehrunes_razor_banish_chance_pct(luck)
}

/// Rolls the Mehrunes' Razor instant-kill banish trigger:
/// requires `!is_essential && !is_oblivion_creature && roll_0_to_99 <= chance_pct`
/// [observed: DLCMehrunesRazor.esp `MehrunesRazorSCRIPT 0x01001AB2`].
pub fn roll_mehrunes_razor_banish(
    is_essential: bool,
    is_oblivion_creature: bool,
    luck: u8,
    roll_0_to_99: f32,
) -> bool {
    if is_essential || is_oblivion_creature {
        return false;
    }
    roll_0_to_99 <= mehrunes_razor_banish_chance_pct(luck)
}

/// Applies a Mehrunes' Razor banish strike, incrementing `soul_total` when triggered.
pub fn try_mehrunes_razor_banish(
    game: &Game<'_>,
    state: &mut MehrunesRazorState,
    is_essential: bool,
    is_oblivion_creature: bool,
    luck: u8,
    roll_0_to_99: f32,
) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    if roll_mehrunes_razor_banish(is_essential, is_oblivion_creature, luck, roll_0_to_99) {
        state.soul_total = state.soul_total.saturating_add(1);
        true
    } else {
        false
    }
}

// ============================================================================
// 9. Spell Tomes (`DLCSpellTomes.esp`)
// ============================================================================

/// Empirical `DLCSpellTomes.esp` totals [observed: DLCSpellTomes.esp].
pub const SPELL_TOME_TOTAL_BOOKS: usize = 286;
pub const SPELL_TOME_NEW_SPELLS: usize = 61;
pub const SPELL_TOME_LEVELED_LISTS: usize = 47;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellTomesState {
    /// Per-tome-ref consumed flags preventing re-prompting on the same copy.
    pub used_tomes: BTreeSet<FormId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpellTomeOutcome {
    NotOblivion,
    Declined,
    AlreadyUsed,
    AlreadyKnown,
    Learned { tome: FormId, spell: FormId },
}

/// Teaches a spell from a `DLCSpellTomes.esp` `BOOK` tome (`DLCTomeSCRIPT*` dual-trigger pattern):
/// declines cleanly, refuses re-use or already-known spells, otherwise adds `mapped_spell_id`
/// to `game.player.oblivion.known_spells` and marks `tome_form_id` used.
pub fn read_spell_tome(
    game: &mut Game<'_>,
    state: &mut SpellTomesState,
    tome_form_id: FormId,
    mapped_spell_id: FormId,
    player_accepts: bool,
    already_used: bool,
) -> SpellTomeOutcome {
    if !game.is_oblivion() {
        return SpellTomeOutcome::NotOblivion;
    }
    if already_used || state.used_tomes.contains(&tome_form_id) {
        return SpellTomeOutcome::AlreadyUsed;
    }
    if !player_accepts {
        return SpellTomeOutcome::Declined;
    }
    let Some(obl) = game.player.oblivion.as_mut() else {
        return SpellTomeOutcome::NotOblivion;
    };
    if obl.known_spells.contains(&mapped_spell_id) {
        return SpellTomeOutcome::AlreadyKnown;
    }
    obl.known_spells.push(mapped_spell_id);
    state.used_tomes.insert(tome_form_id);
    SpellTomeOutcome::Learned {
        tome: tome_form_id,
        spell: mapped_spell_id,
    }
}

// ============================================================================
// 10. Horse Armor (`DLCHorseArmor.esp`)
// ============================================================================

pub const QUST_HORSE_ARMOR: DlcFormId = DlcFormId::new(PLUGIN_HORSE_ARMOR, 0x00_0CEC);
pub const NPC_SNAK_GRA_BURA: FormId = FormId(0x0006_B32B);
pub const CELL_IC_CHESTNUT_HANDY_STABLES: FormId = FormId(0x0006_7A36);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HorseArmorKind {
    Steel,
    Elven,
}

impl HorseArmorKind {
    /// Incoming damage multiplier applied to armored horses [design].
    pub const fn damage_mult(self) -> f32 {
        match self {
            Self::Steel => 0.65,
            Self::Elven => 0.70,
        }
    }
}

/// All 10 official horses supported by `DLCHorseArmor.esp` [observed: DLCHorseArmor.esp].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ArmoredHorseSlot {
    BayBravil,
    Shadowmere,
    BlackCheydinhal,
    ChestnutChorrol,
    PaintBruma,
    WhiteAnvil,
    PaintWeynon,
    BaySkingrad,
    PaintLeyawiin,
    OldNag,
}

impl ArmoredHorseSlot {
    pub const ALL: [Self; 10] = [
        Self::BayBravil,
        Self::Shadowmere,
        Self::BlackCheydinhal,
        Self::ChestnutChorrol,
        Self::PaintBruma,
        Self::WhiteAnvil,
        Self::PaintWeynon,
        Self::BaySkingrad,
        Self::PaintLeyawiin,
        Self::OldNag,
    ];

    /// Exact verified Steel armored replacement `CREA` local FormID [observed: DLCHorseArmor.esp].
    pub const fn steel_form_id(self) -> DlcFormId {
        let local = match self {
            Self::BayBravil => 0x00_0CE5,
            Self::Shadowmere => 0x00_0CE6,
            Self::BlackCheydinhal => 0x00_0CE7,
            Self::ChestnutChorrol => 0x00_0CE8,
            Self::PaintBruma => 0x00_0CE9,
            Self::WhiteAnvil => 0x00_0CEA,
            Self::PaintWeynon => 0x00_0CEB,
            Self::BaySkingrad => 0x00_1BAE,
            Self::PaintLeyawiin => 0x00_1BAF,
            Self::OldNag => 0x00_34CA,
        };
        DlcFormId::new(PLUGIN_HORSE_ARMOR, local)
    }

    /// Exact verified Elven armored replacement `CREA` local FormID [observed: DLCHorseArmor.esp].
    pub const fn elven_form_id(self) -> DlcFormId {
        let local = match self {
            Self::BayBravil => 0x00_210F,
            Self::BaySkingrad => 0x00_2110,
            Self::BlackCheydinhal => 0x00_2111,
            Self::ChestnutChorrol => 0x00_2112,
            Self::PaintBruma => 0x00_2113,
            Self::PaintLeyawiin => 0x00_2114,
            Self::PaintWeynon => 0x00_2115,
            Self::Shadowmere => 0x00_2116,
            Self::WhiteAnvil => 0x00_2117,
            Self::OldNag => 0x00_34CC,
        };
        DlcFormId::new(PLUGIN_HORSE_ARMOR, local)
    }

    /// Resolves a base horse FormID (vanilla or armored replacement) to its [`ArmoredHorseSlot`].
    pub fn from_form_id(data: &crate::data::GameData, form: FormId) -> Option<Self> {
        for slot in Self::ALL {
            if slot.steel_form_id().matches(data, form) || slot.elven_form_id().matches(data, form) {
                return Some(slot);
            }
        }
        match form.0 {
            0x4de8d => return Some(Self::WhiteAnvil),
            0x4de8e => return Some(Self::BayBravil),
            0x4de8f => return Some(Self::BlackCheydinhal),
            0x4de90 => return Some(Self::ChestnutChorrol),
            0x4de91 => return Some(Self::PaintBruma),
            0x4e28b => return Some(Self::BaySkingrad),
            0x5322d => return Some(Self::PaintLeyawiin),
            _ => {}
        }
        // Observed vanilla Oblivion.esm Shadowmere base FormID (`0x00032BF5`).
        if form == FormId(0x0003_2BF5) {
            return Some(Self::Shadowmere);
        }
        None
    }

    pub const fn armored_form_id(self, kind: HorseArmorKind) -> DlcFormId {
        match kind {
            HorseArmorKind::Steel => self.steel_form_id(),
            HorseArmorKind::Elven => self.elven_form_id(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HorseArmorState {
    pub equipped_armor: BTreeMap<ArmoredHorseSlot, HorseArmorKind>,
}

/// Applies Steel or Elven Horse Armor to `slot`, updating `game.oblivion_scripts.last_ridden_horse`
/// and returning `(replacement_crea_id, incoming_damage_mult)`. Resolves `DLCHorseArmor.esp`'s
/// runtime load-order index from `game.data` when loaded, falling back to `horse_armor_mod_index`.
pub fn apply_horse_armor(
    game: &mut Game<'_>,
    state: &mut HorseArmorState,
    slot: ArmoredHorseSlot,
    kind: HorseArmorKind,
    horse_armor_mod_index: u8,
) -> Option<(FormId, f32)> {
    if !game.is_oblivion() {
        return None;
    }
    let resolved_idx = dlc_mod_index(game.data, PLUGIN_HORSE_ARMOR).unwrap_or(horse_armor_mod_index);
    let replacement = slot.armored_form_id(kind).with_mod_index(resolved_idx);
    state.equipped_armor.insert(slot, kind);
    game.oblivion_world.dlc.horse_armor.equipped_armor.insert(slot, kind);
    let lw_kind = match kind {
        HorseArmorKind::Steel => crate::oblivion_living_world::HorseArmorKind::Steel,
        HorseArmorKind::Elven => crate::oblivion_living_world::HorseArmorKind::Elven,
    };
    if let Some(prev_id) = game.oblivion_scripts.last_ridden_horse {
        if let Some(mut horse) = game.oblivion_world.horses.remove(&prev_id) {
            horse.form_id = replacement;
            crate::oblivion_living_world::equip_horse_armor(&mut horse, lw_kind);
            game.oblivion_world.horses.insert(replacement, horse);
        }
    }
    game.oblivion_scripts.last_ridden_horse = Some(replacement);
    game.oblivion_scripts.owned_horses.insert(replacement);
    Some((replacement, kind.damage_mult()))
}

/// Reconcile time, inventory and player proximity with the saved DLC state.
pub fn tick_live_dlc(game: &mut Game<'_>, dt: f32, alchemy: f32, forge: f32) {
    if !game.is_oblivion() {
        return;
    }
    let mut dlc = std::mem::take(&mut game.oblivion_world.dlc);
    tick_felldew(&mut dlc.shivering_isles, dt);
    crate::oblivion_quests_dlc::tick_staff_of_sheogorath(&mut dlc.staff, dt);
    if let Some(idx) = dlc_mod_index(game.data, PLUGIN_KNIGHTS) {
        enforce_crusader_relic_infamy(game, &mut dlc.knights, idx);
    }
    update_frostcrag_alchemy_buff(game, &mut dlc.frostcrag, alchemy);
    update_battlehorn_forge_buff(game, &mut dlc.battlehorn, forge);
    if check_frostcrag_bruma_telepad(&mut dlc.frostcrag, game.quest_state(FormId(0x3961)).stage()) {
        // FrostcragSpireTelepadBruma is the DOOR base, BrumaPadRef is the placed REFR.
        if let Some(pad) = DlcFormId::new(PLUGIN_FROSTCRAG, 0x00_bd28).resolve_in(game.data) {
            if matches!(game.world.is_enabled(pad), Ok(false)) {
                let _ = game.world.set_enabled(pad, true);
            }
        }
    }
    if let Some(player) = game.player.oblivion.as_mut() {
        for (ability,active) in [(SPEL_FROSTCRAG_ALCHEMY_BUFF,dlc.frostcrag.alchemy_buff_active),
            (SPEL_BATTLEHORN_ARMORER_BUFF,dlc.battlehorn.forge_buff_active)] {
            if let Some(spell) = ability.resolve_in(game.data) {
                if active && !player.known_spells.contains(&spell) {
                    player.known_spells.push(spell);
                } else if !active {
                    player.known_spells.retain(|&id|id!=spell);
                }
            }
        }
    }
    if let Some(idx) = dlc_mod_index(game.data, PLUGIN_BATTLEHORN) {
        for receipt in [
            BATTLEHORN_RECEIPT_BEDROOM,
            BATTLEHORN_RECEIPT_LIBRARY,
            BATTLEHORN_RECEIPT_DINING,
            BATTLEHORN_RECEIPT_KITCHEN,
            BATTLEHORN_RECEIPT_WINE_CELLAR,
            BATTLEHORN_RECEIPT_TRAINING_ROOM,
            BATTLEHORN_RECEIPT_TROPHY_HALL,
            BATTLEHORN_RECEIPT_FORGE,
            BATTLEHORN_RECEIPT_MEN_AT_ARMS,
            BATTLEHORN_RECEIPT_CAPTAIN,
        ] {
            let item = receipt.with_mod_index(idx);
            if !dlc.battlehorn.purchased_upgrades.contains(&item)
                && game.world.item_count(FormId::PLAYER_REF, item).unwrap_or(0) > 0
            {
                buy_battlehorn_upgrade(game, &mut dlc.battlehorn, item);
            }
        }
    }
    game.oblivion_world.dlc = dlc;
}

/// Dispatch only actual inventory uses and combat deaths.
#[derive(Clone, Copy)]
pub enum IslesEvent {
    Used(FormId),
    Killed(FormId),
}

pub fn dispatch_isles_event(game: &mut Game<'_>, event: IslesEvent) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    let mut si = std::mem::take(&mut game.oblivion_world.dlc.shivering_isles);
    let changed = match event {
        IslesEvent::Used(INGR_SE04_FELLDEW) => consume_felldew(game, &mut si),
        IslesEvent::Killed(FormId(0x435a2..=0x435a5 | 0x435ac..=0x435af)) => {
            defeat_gatekeeper(game, &mut si)
        }
        _ => false,
    };
    game.oblivion_world.dlc.shivering_isles = si;
    changed
}

pub fn deliver_carried_parts(game: &mut Game<'_>) {
    if !game.is_oblivion() {
        return;
    }
    let mut state = std::mem::take(&mut game.oblivion_world.dlc.orrery);
    for part in ORRERY_PARTS {
        let Some(id) = part.resolve_in(game.data) else {
            continue;
        };
        if !state.delivered_parts.contains(&id)
            && game.world.item_count(FormId::PLAYER_REF, id).unwrap_or(0) > 0
            && game.world.remove_item(FormId::PLAYER_REF, id, 1).is_ok()
        {
            deliver_orrery_part(game, &mut state, id);
        }
    }
    game.oblivion_world.dlc.orrery = state;
}

pub fn craft_carried_matrix(game: &mut Game<'_>, material: SiSmithMaterial) -> bool {
    let prefix = match material {
        SiSmithMaterial::Amber => "SEAmberMagic",
        SiSmithMaterial::MadnessOre => "SEMadnessMagic",
    };
    let level = game.player.oblivion.as_ref().map_or(1, |o| o.level);
    let tier = ((level.saturating_sub(1) / 5) + 1).min(5);
    for slot in SiSmithSlot::ALL {
        let name = match (slot, material) {
            (SiSmithSlot::HammerOrClaymore, SiSmithMaterial::Amber) => "Hammer".into(),
            (SiSmithSlot::HammerOrClaymore, _) => "Claymore".into(),
            (SiSmithSlot::MaceOrAxe, SiSmithMaterial::Amber) => "Mace".into(),
            (SiSmithSlot::MaceOrAxe, _) => "WarAxe".into(),
            _ => format!("{slot:?}"),
        };
        if let Some(output) = game.data.by_edid(&format!("{prefix}{name}{tier}")) {
            if craft_si_matrix_item(game, material, slot, true, output) {
                return true;
            }
        }
    }
    false
}
