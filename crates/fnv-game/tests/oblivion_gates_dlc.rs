//! Comprehensive tests for Oblivion (TES4) Wave 9.2 systems:
//! - Oblivion Gate portals, 150 Sigil Stones, `MQ10`/`MQ14`/`MQ16` collapse
//! - Imperial City Arena (raiment DQ, 12s pit gate timer, rank ladder, betting, Adoring Fan)
//! - All 8 Player Houses, merchant upgrades, and non-respawning safe storage
//! - Dark Brotherhood (`Dark01Knife` innocent-murder -> sleep trigger & excluded cells)
//! - Thieves Guild Gray Cowl of Nocturnal (`CLOT 0x00022E81` identity swap + `SEWorld` sync)
//! - All 10 Official DLCs (Shivering Isles, Knights of the Nine, Frostcrag, Battlehorn,
//!   Vile Lair, Thieves Den, Orrery, Mehrunes' Razor, Spell Tomes, Horse Armor)
//! - FNV zero-regression guard

use fnv_esm::{LoadOrder, Plugin, Schema};
use fnv_game::data::GameData;
use fnv_game::game::{Game, GameConfig};
use fnv_game::oblivion_dlc::{
    activate_orrery_console, apply_horse_armor, buy_battlehorn_upgrade, can_equip_crusader_relic,
    check_frostcrag_bruma_telepad, choose_si_court, collect_pirate_plunder, consume_felldew,
    craft_si_matrix_item, defeat_gatekeeper, deliver_orrery_part, dispatch_pirate_plunder,
    dispense_battlehorn_wine, enforce_crusader_relic_infamy, feed_on_vampire_cattle,
    insert_obelisk_heart, is_crusader_relic, is_valid_si_stub_size,
    light_frostcrag_enchanting_candles, light_frostcrag_spellmaking_candles,
    mehrunes_razor_banish_chance_pct, mount_battlehorn_trophy, orrery_moon_phase,
    orrery_power_for_day, pray_shrine_of_sithis, pray_wayshrine, read_spell_tome,
    record_thieves_den_skeleton_kill, resolve_dlc_form_id, roll_mehrunes_razor_banish,
    sithis_blessing_for_infamy, summon_frostcrag_atronach, tick_felldew, toggle_in_se_world,
    try_mehrunes_razor_banish, update_battlehorn_forge_buff, update_frostcrag_alchemy_buff,
    use_font_of_renewal, ArmoredHorseSlot, AtronachKind, BattlehornState, FelldewPhase,
    FrostcragState, HorseArmorKind, HorseArmorState, KnightsOfTheNineState, MehrunesRazorState,
    OblivionDlcState, OrreryState, ShiveringIslesState, SiCourtChoice, SiSmithMaterial, SiSmithSlot,
    SpellTomeOutcome, SpellTomesState, ThievesDenState, VileLairState, WayshrineDeity,
    WayshrineOutcome, ALCH_FROSTDEW_BLANC, BATTLEHORN_ARMORER_BUFF_AMOUNT,
    BATTLEHORN_RECEIPT_BEDROOM, BATTLEHORN_RECEIPT_DINING, BATTLEHORN_RECEIPT_FORGE,
    BATTLEHORN_RECEIPT_KITCHEN, BATTLEHORN_RECEIPT_LIBRARY, BATTLEHORN_RECEIPT_MEN_AT_ARMS,
    BATTLEHORN_RECEIPT_TRAINING_ROOM, BATTLEHORN_RECEIPT_TROPHY_HALL,
    BATTLEHORN_RECEIPT_WINE_CELLAR, FROSTCRAG_ALCHEMY_BUFF_AMOUNT, INGR_SE_KNIGHT_HEART,
    KEYM_SE02_DEMENTIA, KEYM_SE02_MANIA, MISC_SE_AMBER, ORRERY_MOON_POWERS, ORRERY_PARTS,
    QUST_BATTLEHORN, QUST_ND_PILGRIM, QUST_ORRERY, QUST_SE04_ADDICTION, QUST_SE_OBELISKS,
    QUST_THIEVES_DEN, SI_STUB_EXPECTED_BYTES, SPELL_TOME_LEVELED_LISTS, SPELL_TOME_NEW_SPELLS,
    SPELL_TOME_TOTAL_BOOKS, SPEL_SITHIS_BLESSING_0, SPEL_SITHIS_BLESSING_1, SPEL_SITHIS_BLESSING_2,
    SPEL_SITHIS_BLESSING_3, THIEVES_DEN_UPGRADE_CAPTAINS_QUARTERS, THIEVES_DEN_UPGRADE_FENCE,
    THIEVES_DEN_UPGRADE_FLETCHER, THIEVES_DEN_UPGRADE_SECURITY, THIEVES_DEN_UPGRADE_STEALTH,
    THIEVES_DEN_UPGRADE_SUPPLIER,
};
use fnv_game::oblivion_gates::{
    activate_sigil_stone, begin_arena_match, buy_furniture_upgrade, enter_oblivion_gate,
    equip_gray_cowl, force_close_all_gates_on_mq16, is_db_excluded_sleep_cell,
    is_oblivion_plane_world, on_player_sleep, place_arena_bet, purchase_house,
    record_arena_victory, record_innocent_murder, set_adoring_fan_following, settle_arena_bet,
    tick_arena_match, unequip_gray_cowl, AdoringFanState, ArenaRank, ArenaState, ArenaTeam,
    DarkBrotherhoodState, GrayCowlState, OblivionGateState, PlayerHouseId, PlayerHousingState,
    SigilCollapseOutcome, SigilStoneTier, ACTI_MQ10_SIGIL_STONE, ACTI_MQ14_GREAT_SIGIL_STONE,
    ACTI_SIGIL_STONE_ACTIVE_01, ALL_OBLIVION_WORLDS, ARENA_PIT_GATE_OPEN_DELAY_SECS,
    ARMO_ARENA_RAIMENT_LIGHT, CELL_ARENA_MATCH, CLOT_TG_GRAY_FOX_COWL,
    CONT_IC_WATERFRONT_HOUSE_CHEST, DB_EXCLUDED_SLEEP_CELL_EDIDS, DB_OBSERVED_MESSAGE,
    GRAY_FOX_MIN_CRIME_GOLD, GRAY_FOX_MIN_INFAMY, MQ10_STAGE_GATE_CLOSED,
    MQ16_STAGE_FORCE_CLOSE_GATES, QUST_ARENA_DISQUALIFICATION, QUST_ARENA_GRAND_CHAMPION,
    QUST_DARK01_KNIFE, QUST_MQ10_BRUMA_GATE, QUST_MQ16_DRAGONFIRES, SGST_ABS_AGI_FOR_AGI_1,
    SIGIL_STONE_TOTAL_COUNT, WRLD_MQ14_GREAT_GATE, WRLD_OBLIVION_RD001,
};
use fnv_game::oblivion_rpg::OblivionCharacterState;
use fnv_game::oblivion_scripts::GOLD_001;
use fnv_script::FunctionTable;
use fnv_sim::{FormId, FormStore, RefTable, SimConfig, World};
use std::path::Path;

const TEST_CELL: FormId = FormId(0x0000_1000);
const TEST_GATE_REF: FormId = FormId(0x0009_0002);
const TEST_GATE_REF_2: FormId = FormId(0x0009_0003);
const TEST_OBELISK_REF: FormId = FormId(0x0009_0004);
const TEST_UPGRADE_RECEIPT: FormId = FormId(0x0009_0005);
const TEST_SAFE_CHEST: FormId = FormId(0x0009_0006);
const TEST_AMBER_CUIRASS: FormId = FormId(0x0009_0007);
const TEST_MAGETALLOW_CANDLE: FormId = FormId(0x0100_0D44);
const TEST_FIRE_SALTS: FormId = FormId(0x0003_3688);
const TEST_PURGEBLOOD_SALTS: FormId = FormId(0x0100_1372);
const TEST_ICHOR_OF_SITHIS: FormId = FormId(0x0100_4B9B);
const TEST_CRUSADER_BOOTS_HEAVY_1: FormId = FormId(0x0100_0ECF);
const TEST_UMARIL_CLAYMORE_1: FormId = FormId(0x0100_0F34);
const TEST_SPELL_TOME_1: FormId = FormId(0x0100_5001);
const TEST_MAPPED_SPELL: FormId = FormId(0x0100_6001);

fn push_record(out: &mut Vec<u8>, sig: &[u8; 4], form_id: u32, tes4: bool, subs: &[(&[u8; 4], &[u8])]) {
    let mut payload = Vec::new();
    for (ss, sd) in subs {
        payload.extend_from_slice(*ss);
        payload.extend_from_slice(&(sd.len() as u16).to_le_bytes());
        payload.extend_from_slice(sd);
    }
    out.extend_from_slice(sig);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&form_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    if !tes4 {
        out.extend_from_slice(&15u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out.extend_from_slice(&payload);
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

fn push_misc(body: &mut Vec<u8>, form_id: u32, tes4: bool, edid: &[u8]) {
    let mut data = [0u8; 8];
    data[0..4].copy_from_slice(&10i32.to_le_bytes());
    push_record(body, b"MISC", form_id, tes4, &[(b"EDID", edid), (b"DATA", &data)]);
}

fn synthetic_plugin_bytes(tes4: bool) -> Vec<u8> {
    let mut hedr = Vec::new();
    hedr.extend_from_slice(&(if tes4 { 1.0f32 } else { 1.34f32 }).to_le_bytes());
    hedr.extend_from_slice(&12i32.to_le_bytes());
    hedr.extend_from_slice(&0x800u32.to_le_bytes());

    let mut payload = Vec::new();
    payload.extend_from_slice(b"HEDR");
    payload.extend_from_slice(&(hedr.len() as u16).to_le_bytes());
    payload.extend_from_slice(&hedr);

    let mut out = Vec::new();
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

    // MISC items indexed by FormStore (note: INGR/SGST use MISC in synthetic fixture).
    let mut misc_body = Vec::new();
    push_misc(&mut misc_body, GOLD_001.0, tes4, b"Gold001\0");
    push_misc(&mut misc_body, SGST_ABS_AGI_FOR_AGI_1.0, tes4, b"SSAbsAGIForAGI1\0");
    push_misc(&mut misc_body, TEST_UPGRADE_RECEIPT.0, tes4, b"TestReceipt\0");
    push_misc(&mut misc_body, KEYM_SE02_MANIA.0, tes4, b"SE02KeytoMania\0");
    push_misc(&mut misc_body, KEYM_SE02_DEMENTIA.0, tes4, b"SE02KeyToDementia\0");
    push_misc(&mut misc_body, MISC_SE_AMBER.0, tes4, b"SEAmber\0");
    push_misc(&mut misc_body, SiSmithSlot::Cuirass.amber_matrix_id().0, tes4, b"SEAmberCuirassMatrix\0");
    push_misc(&mut misc_body, TEST_AMBER_CUIRASS.0, tes4, b"SEAmberCuirass\0");
    push_misc(&mut misc_body, INGR_SE_KNIGHT_HEART.0, tes4, b"SEKnightHeart\0");
    push_misc(&mut misc_body, TEST_FIRE_SALTS.0, tes4, b"FireSalts\0");
    push_misc(&mut misc_body, ALCH_FROSTDEW_BLANC.with_mod_index(1).0, tes4, b"DrinkFrostdewBlanc\0");
    push_grup(&mut out, b"MISC", 0, tes4, &misc_body);

    // CLOT: Gray Cowl (head slot bit 0).
    let mut clot_body = Vec::new();
    let mut cowl_bmdt = [0u8; 8];
    cowl_bmdt[0..4].copy_from_slice(&0x0000_0001u32.to_le_bytes());
    push_record(
        &mut clot_body,
        b"CLOT",
        CLOT_TG_GRAY_FOX_COWL.0,
        tes4,
        &[(b"EDID", b"TGGrayFoxCowl\0"), (b"BMDT", &cowl_bmdt)],
    );
    push_grup(&mut out, b"CLOT", 0, tes4, &clot_body);

    // ARMO: Arena Raiment (upper body bit 2) & Crusader Boots (feet bit 4).
    let mut armo_body = Vec::new();
    let mut raiment_bmdt = [0u8; 8];
    raiment_bmdt[0..4].copy_from_slice(&0x0000_0004u32.to_le_bytes());
    push_record(
        &mut armo_body,
        b"ARMO",
        ARMO_ARENA_RAIMENT_LIGHT.0,
        tes4,
        &[(b"EDID", b"ArenaRaimentLight\0"), (b"BMDT", &raiment_bmdt)],
    );
    push_grup(&mut out, b"ARMO", 0, tes4, &armo_body);

    // DOOR base for gate refs.
    let mut door_body = Vec::new();
    push_record(&mut door_body, b"DOOR", 0x0009_1C9C, tes4, &[(b"EDID", b"OblivionGate\0")]);
    push_record(&mut door_body, b"DOOR", fnv_game::oblivion_gates::DOOR_MS48_GATE.0, tes4, &[(b"EDID", b"TestKvatchGate\0")]);
    push_grup(&mut out, b"DOOR", 0, tes4, &door_body);

    // Player base NPC_ (0x07).
    let mut npc_body = Vec::new();
    push_record(&mut npc_body, b"NPC_", 0x0000_0007, tes4, &[(b"EDID", b"Player\0")]);
    push_grup(&mut out, b"NPC_", 0, tes4, &npc_body);

    // Cells: TestCell (0x1000) containing persistent PLAYER_REF (0x14) and gate refs.
    let mut cell_body = Vec::new();
    push_record(&mut cell_body, b"CELL", TEST_CELL.0, tes4, &[(b"EDID", b"TestCell\0"), (b"DATA", &[1u8])]);
    let mut persist_body = Vec::new();
    let mut player_pos = [0u8; 24];
    player_pos[0..4].copy_from_slice(&120.0f32.to_le_bytes());
    player_pos[4..8].copy_from_slice(&240.0f32.to_le_bytes());
    player_pos[8..12].copy_from_slice(&32.0f32.to_le_bytes());
    push_record(
        &mut persist_body,
        b"ACHR",
        FormId::PLAYER_REF.0,
        tes4,
        &[(b"NAME", &0x0000_0007u32.to_le_bytes()), (b"DATA", &player_pos)],
    );
    for ref_id in [TEST_GATE_REF.0, TEST_GATE_REF_2.0, TEST_OBELISK_REF.0] {
        push_record(
            &mut persist_body,
            b"REFR",
            ref_id,
            tes4,
            &[(b"NAME", &0x0009_1C9Cu32.to_le_bytes()), (b"DATA", &[0u8; 24])],
        );
    }
    let mut persist_grup = Vec::new();
    push_grup(&mut persist_grup, &TEST_CELL.0.to_le_bytes(), 8, tes4, &persist_body);
    push_grup(&mut cell_body, &TEST_CELL.0.to_le_bytes(), 6, tes4, &persist_grup);
    push_record(
        &mut cell_body,
        b"CELL",
        CELL_ARENA_MATCH.0,
        tes4,
        &[(b"EDID", b"ArenaMatchCell\0"), (b"DATA", &[1u8])],
    );
    push_grup(&mut out, b"CELL", 0, tes4, &cell_body);

    out
}

fn synthetic_dlc_plugin_bytes(tes4: bool) -> Vec<u8> {
    let mut hedr = Vec::new();
    hedr.extend_from_slice(&(if tes4 { 1.0f32 } else { 1.34f32 }).to_le_bytes());
    hedr.extend_from_slice(&4i32.to_le_bytes());
    hedr.extend_from_slice(&0x800u32.to_le_bytes());

    let mut payload = Vec::new();
    payload.extend_from_slice(b"HEDR");
    payload.extend_from_slice(&(hedr.len() as u16).to_le_bytes());
    payload.extend_from_slice(&hedr);
    let mast: &[u8] = if tes4 { b"Oblivion.esm\0" } else { b"FalloutNV.esm\0" };
    payload.extend_from_slice(b"MAST");
    payload.extend_from_slice(&(mast.len() as u16).to_le_bytes());
    payload.extend_from_slice(mast);
    payload.extend_from_slice(b"DATA");
    payload.extend_from_slice(&8u16.to_le_bytes());
    payload.extend_from_slice(&0u64.to_le_bytes());

    let mut out = Vec::new();
    out.extend_from_slice(b"TES4");
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    if !tes4 {
        out.extend_from_slice(&15u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out.extend_from_slice(&payload);

    let mut misc_body = Vec::new();
    push_misc(&mut misc_body, TEST_MAGETALLOW_CANDLE.0, tes4, b"FrostcragMagetallowCandle\0");
    push_misc(&mut misc_body, TEST_PURGEBLOOD_SALTS.0, tes4, b"LairVileSalts\0");
    push_misc(&mut misc_body, TEST_ICHOR_OF_SITHIS.0, tes4, b"IchorofSithis\0");
    push_grup(&mut out, b"MISC", 0, tes4, &misc_body);

    let mut armo_body = Vec::new();
    let mut boots_bmdt = [0u8; 8];
    boots_bmdt[0..4].copy_from_slice(&0x0000_0010u32.to_le_bytes());
    push_record(
        &mut armo_body,
        b"ARMO",
        TEST_CRUSADER_BOOTS_HEAVY_1.0,
        tes4,
        &[(b"EDID", b"NDArmorHeavyBoots1\0"), (b"BMDT", &boots_bmdt)],
    );
    push_grup(&mut out, b"ARMO", 0, tes4, &armo_body);

    out
}

fn synthetic_game_data(tes4: bool) -> (GameData, FormStore, RefTable) {
    let name = if tes4 { "Oblivion.esm" } else { "FalloutNV.esm" };
    let plugin = Plugin::parse(&synthetic_plugin_bytes(tes4), name.into()).expect("parse plugin");
    let dlc = Plugin::parse(&synthetic_dlc_plugin_bytes(tes4), "TestDLC.esp".into()).expect("parse dlc");
    let plugins = [plugin, dlc];
    let lo = LoadOrder::new(&plugins).expect("load order");
    let schema_dir = fnv_esm::schema::schema_dir_for(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas"),
        if tes4 {
            fnv_esm::HeaderFormat::Tes4
        } else {
            fnv_esm::HeaderFormat::Fallout
        },
    );
    let schema = Schema::load_dir(&schema_dir).expect("schema");
    let forms = FormStore::build(&lo, &schema);
    let refs = RefTable::build(&lo, &schema);
    let table = FunctionTable::builtin().expect("builtin fn table");
    let functions: serde_json::Value =
        serde_json::from_str(fnv_script::table::FUNCTIONS_JSON).expect("functions json");
    let data = GameData::build(&lo, &schema, table, &functions, &refs);
    (data, forms, refs)
}

fn make_game<'a>(data: &'a GameData, world: World<'a>) -> Game<'a> {
    let mut g = Game::new(data, world, GameConfig::default());
    if data.is_oblivion() {
        g.player.oblivion = Some(OblivionCharacterState::default());
    }
    g
}

// ============================================================================
// 1. Oblivion Gates & Sigil Stones
// ============================================================================

#[test]
fn scripted_gate_records_departure_only_on_player_transfer_to_a_plane() {
    use fnv_game::oblivion_gates::{DOOR_MS48_GATE, WRLD_OBLIVION_MQ_KVATCH};
    let tamriel = FormId(0x3C);
    for (tes4, destination, expected) in [
        (true, WRLD_OBLIVION_MQ_KVATCH, true),
        (true, tamriel, false),
        (false, WRLD_OBLIVION_MQ_KVATCH, false),
    ] {
        let (data, forms, mut refs) = synthetic_game_data(tes4);
        refs.cell_world.insert(TEST_CELL, tamriel);
        refs.cell_world.insert(CELL_ARENA_MATCH, destination);
        refs.refs.get_mut(&TEST_GATE_REF_2).unwrap().cell = Some(CELL_ARENA_MATCH);
        let gate = refs.refs.get_mut(&TEST_GATE_REF).unwrap();
        gate.base = DOOR_MS48_GATE;
        gate.enable_parent = Some(fnv_sim::refs::EnableParent {
            reference: TEST_OBELISK_REF, opposite: false, pop_in: false,
        });
        gate.teleport = Some(fnv_sim::refs::Teleport {
            door: TEST_GATE_REF_2, pos: [900.0, 800.0, 700.0], rot: [0.0; 3], no_alarm: false,
        });
        let mut g = make_game(&data, World::new(&forms, &refs, SimConfig::default()));
        let player = g.world.get(FormId::PLAYER_REF).unwrap();
        player.pos = [11.0, 22.0, 33.0];
        player.rot[2] = 1.25;
        let result = g.activate(FormId::PLAYER_REF, TEST_GATE_REF, fnv_game::game::ActMode::Default).unwrap();
        assert_eq!(result["result"], "teleported");
        let state = &g.oblivion_world.gates;
        assert_eq!(state.active_gate_ref, expected.then_some(TEST_GATE_REF));
        assert_eq!(state.active_world, expected.then_some(destination));
        assert_eq!(state.return_anchor, expected.then_some(fnv_game::oblivion_gates::GateReturnAnchor {
            world: Some(tamriel), cell: Some(TEST_CELL), pos: [11.0, 22.0, 33.0], rot_z: 1.25,
        }));
        if expected {
            let outcome = fnv_game::oblivion_gates::activate_sigil_stone_on_game(
                &mut g, fnv_game::oblivion_gates::ACTI_KVATCH_SIGIL_STONE, Some(SGST_ABS_AGI_FOR_AGI_1),
            );
            assert!(matches!(outcome, SigilCollapseOutcome::Collapsed { total_closed: 1, .. }));
            assert!(g.present(TEST_OBELISK_REF));
            assert!(!g.present(TEST_GATE_REF));
            let again = g.activate(FormId::PLAYER_REF, TEST_GATE_REF, fnv_game::game::ActMode::Default).unwrap();
            assert_ne!(again["result"], "teleported");
            assert_eq!(g.world.peek(FormId::PLAYER_REF).unwrap().cell, Some(TEST_CELL));
            let restored = Game::restore(&data, World::new(&forms, &refs, SimConfig::default()), GameConfig::default(), &g.snapshot()).unwrap();
            assert!(!restored.present(TEST_GATE_REF));
            assert!(restored.present(TEST_OBELISK_REF));
        }
    }
}

#[test]
fn oblivion_gates_and_sigil_stone_collapse() {
    assert_eq!(ALL_OBLIVION_WORLDS.len(), 11);
    assert!(is_oblivion_plane_world(WRLD_OBLIVION_RD001));
    assert!(is_oblivion_plane_world(WRLD_MQ14_GREAT_GATE));
    assert!(!is_oblivion_plane_world(FormId(0x0000_003C)));
    assert_eq!(SIGIL_STONE_TOTAL_COUNT, 150);
    assert_eq!(SigilStoneTier::for_player_level(1), SigilStoneTier::Descendent);
    assert_eq!(SigilStoneTier::for_player_level(7), SigilStoneTier::Subjacent);
    assert_eq!(SigilStoneTier::for_player_level(11), SigilStoneTier::Latent);
    assert_eq!(SigilStoneTier::for_player_level(15), SigilStoneTier::Ascendent);
    assert_eq!(SigilStoneTier::for_player_level(22), SigilStoneTier::Transcendent);

    let (data, forms, refs) = synthetic_game_data(true);
    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = make_game(&data, world);
    let mut gates = OblivionGateState::default();

    assert!(enter_oblivion_gate(&mut g, &mut gates, TEST_GATE_REF, WRLD_OBLIVION_RD001, Some(TEST_CELL), [900.0, 800.0, 700.0]));
    assert_eq!(g.world.peek(FormId::PLAYER_REF).unwrap().pos, [900.0, 800.0, 700.0]);

    let outcome = activate_sigil_stone(&mut g, &mut gates, ACTI_SIGIL_STONE_ACTIVE_01, Some(SGST_ABS_AGI_FOR_AGI_1));
    match outcome {
        SigilCollapseOutcome::Collapsed { gate_ref, fame_awarded, total_closed, return_anchor, is_great_sigil_stone, .. } => {
            assert_eq!(gate_ref, TEST_GATE_REF);
            assert_eq!(fame_awarded, 1);
            assert_eq!(total_closed, 1);
            assert!(!is_great_sigil_stone);
            assert_eq!(return_anchor.unwrap().pos, [120.0, 240.0, 32.0]);
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
    assert_eq!(g.world.peek(FormId::PLAYER_REF).unwrap().pos, [120.0, 240.0, 32.0]);
    assert_eq!(g.oblivion_scripts.fame, 1);
    assert!(g.oblivion_scripts.closed_gates.contains(&TEST_GATE_REF));
    assert!(!g.world.is_enabled(TEST_GATE_REF).unwrap());
    assert!(!enter_oblivion_gate(&mut g, &mut gates, TEST_GATE_REF, WRLD_OBLIVION_RD001, None, [0.0; 3]));

    // MQ10 special case sets stage 50 instead of +1 fame.
    assert!(enter_oblivion_gate(&mut g, &mut gates, TEST_GATE_REF_2, WRLD_OBLIVION_RD001, None, [10.0; 3]));
    let mq10 = activate_sigil_stone(&mut g, &mut gates, ACTI_MQ10_SIGIL_STONE, Some(SGST_ABS_AGI_FOR_AGI_1));
    assert!(matches!(mq10, SigilCollapseOutcome::Collapsed { fame_awarded: 0, .. }));
    assert!(g.quests.get(&QUST_MQ10_BRUMA_GATE).unwrap().stages_done.contains(&MQ10_STAGE_GATE_CLOSED));

    // MQ14 Great Gate flag + MQ16 force close.
    let mut great_gate = OblivionGateState::default();
    assert!(enter_oblivion_gate(&mut g, &mut great_gate, FormId(0x0009_0010), WRLD_MQ14_GREAT_GATE, None, [0.0; 3]));
    let great_out = activate_sigil_stone(&mut g, &mut great_gate, ACTI_MQ14_GREAT_SIGIL_STONE, Some(SGST_ABS_AGI_FOR_AGI_1));
    assert!(matches!(great_out, SigilCollapseOutcome::Collapsed { is_great_sigil_stone: true, .. }));
    assert!(great_gate.great_sigil_stone_taken);

    g.quest(QUST_MQ16_DRAGONFIRES).stages_done.insert(MQ16_STAGE_FORCE_CLOSE_GATES);
    assert_eq!(force_close_all_gates_on_mq16(&mut g, &mut great_gate, &[FormId(0x0009_0020), FormId(0x0009_0021)]), 2);
    assert!(great_gate.crisis_ended);
}

// ============================================================================
// 2. Imperial City Arena
// ============================================================================

#[test]
fn arena_raiment_timer_betting_and_adoring_fan() {
    let (data, forms, refs) = synthetic_game_data(true);
    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = make_game(&data, world);
    let mut arena = ArenaState::default();

    // Missing raiment disqualifies.
    assert!(!begin_arena_match(&mut g, &mut arena));
    assert!(arena.disqualified);
    assert!(g.quests.contains_key(&QUST_ARENA_DISQUALIFICATION));

    // Equip raiment and advance pit gate timer > 12.0s.
    g.world.add_item(FormId::PLAYER_REF, ARMO_ARENA_RAIMENT_LIGHT, 1).unwrap();
    g.world.equip(FormId::PLAYER_REF, ARMO_ARENA_RAIMENT_LIGHT).unwrap();
    g.world.get(FormId::PLAYER_REF).unwrap().cell = Some(CELL_ARENA_MATCH);
    assert!(begin_arena_match(&mut g, &mut arena));
    assert!(!tick_arena_match(&mut g, &mut arena, 6.0));
    assert!(!arena.pit_gates_open);
    assert!(tick_arena_match(&mut g, &mut arena, ARENA_PIT_GATE_OPEN_DELAY_SECS));
    assert!(arena.pit_gates_open);

    // Win matches to reach Grand Champion and unlock Adoring Fan.
    assert_eq!(arena.adoring_fan, AdoringFanState::Locked);
    for _ in 0..22 {
        record_arena_victory(&mut g, &mut arena);
    }
    assert_eq!(arena.rank, ArenaRank::GrandChampion);
    assert_eq!(arena.adoring_fan, AdoringFanState::Following);
    assert!(g.quests.contains_key(&QUST_ARENA_GRAND_CHAMPION));
    assert!(set_adoring_fan_following(&g, &mut arena, false));
    assert_eq!(arena.adoring_fan, AdoringFanState::Waiting);

    // Spectator betting (only 25/50/100 allowed).
    g.world.add_item(FormId::PLAYER_REF, GOLD_001, 200).unwrap();
    assert!(!place_arena_bet(&mut g, &mut arena, ArenaTeam::Blue, 33));
    assert!(place_arena_bet(&mut g, &mut arena, ArenaTeam::Blue, 50));
    assert_eq!(settle_arena_bet(&mut g, &mut arena, ArenaTeam::Blue), 100);
    assert_eq!(g.world.item_count(FormId::PLAYER_REF, GOLD_001).unwrap(), 250);
}

// ============================================================================
// 3. All 8 Player Houses & Safe Storage
// ============================================================================

#[test]
fn all_eight_player_houses_upgrades_and_safe_storage() {
    assert_eq!(PlayerHouseId::ALL.len(), 8);
    let (data, forms, refs) = synthetic_game_data(true);
    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = make_game(&data, world);
    let mut housing = PlayerHousingState::default();

    g.world.add_item(FormId::PLAYER_REF, GOLD_001, 10_000).unwrap();
    assert!(purchase_house(&mut g, &mut housing, PlayerHouseId::ImperialCity, 2000));
    assert!(housing.owns_house(PlayerHouseId::ImperialCity));
    assert!(housing.is_safe_storage_container(CONT_IC_WATERFRONT_HOUSE_CHEST));
    assert!(g.quests.get(&PlayerHouseId::ImperialCity.def().quest).unwrap().stages_done.contains(&10));

    for i in 0..5u32 {
        let receipt = FormId(0x0009_1000 + i);
        assert!(buy_furniture_upgrade(&mut g, &mut housing, PlayerHouseId::ImperialCity, receipt, 500, &[TEST_SAFE_CHEST]));
    }
    assert!(housing.is_safe_storage_container(TEST_SAFE_CHEST));
    assert!(g.quests.get(&PlayerHouseId::ImperialCity.def().quest).unwrap().stages_done.contains(&30));
}

// ============================================================================
// 4. Dark Brotherhood Murder -> Sleep Trigger
// ============================================================================

#[test]
fn dark_brotherhood_murder_and_sleep_exclusions() {
    let (data, forms, refs) = synthetic_game_data(true);
    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = make_game(&data, world);
    let mut db = DarkBrotherhoodState::default();

    assert!(record_innocent_murder(&mut g, &mut db));
    assert!(!record_innocent_murder(&mut g, &mut db));
    assert_eq!(g.oblivion_scripts.messages[0].text, DB_OBSERVED_MESSAGE);
    assert!(g.quests.get(&QUST_DARK01_KNIFE).unwrap().stages_done.contains(&10));

    for cell in DB_EXCLUDED_SLEEP_CELL_EDIDS {
        assert!(is_db_excluded_sleep_cell(cell));
        assert!(!on_player_sleep(&mut g, &mut db, Some(cell)));
    }
    g.oblivion_scripts.in_se_world = true;
    assert!(!on_player_sleep(&mut g, &mut db, Some("BravilLonelySuitorLodge")));
    g.oblivion_scripts.in_se_world = false;
    assert!(on_player_sleep(&mut g, &mut db, Some("BravilLonelySuitorLodge")));
    assert!(db.lachance_visited && db.wake_player_requested);
}

// ============================================================================
// 5. Thieves Guild Gray Cowl & Shivering Isles Reconciliation
// ============================================================================

#[test]
fn gray_cowl_identity_swap_and_se_world_round_trip() {
    let (data, forms, refs) = synthetic_game_data(true);
    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = make_game(&data, world);
    let mut cowl = GrayCowlState::default();
    let mut si = ShiveringIslesState::default();

    g.oblivion_scripts.crime_gold = 120;
    g.oblivion_scripts.fame = 15;
    g.oblivion_scripts.infamy = 3;

    // Equip Gray Cowl in Tamriel.
    assert!(equip_gray_cowl(&mut g, &mut cowl));
    assert_eq!(g.oblivion_scripts.crime_gold, GRAY_FOX_MIN_CRIME_GOLD);
    assert_eq!(g.oblivion_scripts.infamy, GRAY_FOX_MIN_INFAMY);
    assert_eq!(g.oblivion_scripts.fame, 0);

    // Increase Gray Fox bounty, enter SEWorld, commit SI crime, exit bare-faced.
    g.oblivion_scripts.crime_gold = 750;
    assert!(toggle_in_se_world(&mut g, &mut si, &mut cowl, true));
    assert!(g.oblivion_scripts.in_se_world);
    assert_eq!(g.oblivion_scripts.crime_gold, 0);
    g.oblivion_scripts.crime_gold = 40;
    assert!(unequip_gray_cowl(&mut g, &mut cowl));
    assert_eq!(g.oblivion_scripts.crime_gold, 40);
    assert_eq!(g.oblivion_scripts.fame, 15);
    assert!(toggle_in_se_world(&mut g, &mut si, &mut cowl, false));
    assert_eq!(si.se_crime_gold, 40);
    assert_eq!(g.oblivion_scripts.crime_gold, 120);

    // Re-enter bare-faced, equip cowl inside SI, exit wearing cowl -> preserves PC bounty & restores GF bounty!
    assert!(toggle_in_se_world(&mut g, &mut si, &mut cowl, true));
    assert!(equip_gray_cowl(&mut g, &mut cowl));
    assert_eq!(g.oblivion_scripts.crime_gold, 40);
    assert!(toggle_in_se_world(&mut g, &mut si, &mut cowl, false));
    assert_eq!(cowl.pc_crime_gold, 120);
    assert_eq!(g.oblivion_scripts.crime_gold, 750);
}

// ============================================================================
// 6. All 10 Official DLCs
// ============================================================================

#[test]
fn shivering_isles_smithing_obelisks_gatekeeper_and_felldew() {
    assert!(is_valid_si_stub_size(SI_STUB_EXPECTED_BYTES));
    assert!(!is_valid_si_stub_size(84));
    assert_eq!(SiSmithSlot::ALL.len(), 11);
    assert_eq!(SiSmithSlot::Cuirass.ore_cost(), 5);
    assert_eq!(SiSmithSlot::Arrows.ore_cost(), 1);
    assert_eq!(SiSmithSlot::HammerOrClaymore.ore_cost(), 4);

    let (data, forms, refs) = synthetic_game_data(true);
    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = make_game(&data, world);
    let mut si = ShiveringIslesState::default();

    assert!(defeat_gatekeeper(&mut g, &mut si));
    assert_eq!(g.world.item_count(FormId::PLAYER_REF, KEYM_SE02_MANIA).unwrap(), 1);
    assert_eq!(g.world.item_count(FormId::PLAYER_REF, KEYM_SE02_DEMENTIA).unwrap(), 1);
    choose_si_court(&mut si, SiCourtChoice::Dementia);
    assert_eq!(si.court_choice, SiCourtChoice::Dementia);

    // Amber Cuirass costs 5 Amber + 1 Matrix.
    g.world.add_item(FormId::PLAYER_REF, MISC_SE_AMBER, 5).unwrap();
    g.world.add_item(FormId::PLAYER_REF, SiSmithSlot::Cuirass.amber_matrix_id(), 1).unwrap();
    assert!(craft_si_matrix_item(&mut g, SiSmithMaterial::Amber, SiSmithSlot::Cuirass, true, TEST_AMBER_CUIRASS));
    assert_eq!(g.world.item_count(FormId::PLAYER_REF, TEST_AMBER_CUIRASS).unwrap(), 1);

    // Obelisk of Order takes 3 Hearts of Order.
    g.world.add_item(FormId::PLAYER_REF, INGR_SE_KNIGHT_HEART, 3).unwrap();
    assert!(!insert_obelisk_heart(&mut g, &mut si, TEST_OBELISK_REF));
    assert!(!insert_obelisk_heart(&mut g, &mut si, TEST_OBELISK_REF));
    assert!(insert_obelisk_heart(&mut g, &mut si, TEST_OBELISK_REF));
    assert!(si.deactivated_obelisks.contains(&TEST_OBELISK_REF));
    assert!(g.quests.get(&QUST_SE_OBELISKS).unwrap().stages_done.contains(&50));

    // Felldew euphoria -> withdrawal timer.
    assert!(consume_felldew(&mut g, &mut si));
    assert_eq!(si.felldew_phase, FelldewPhase::Euphoria);
    assert!(g.quests.get(&QUST_SE04_ADDICTION).unwrap().stages_done.contains(&40));
    assert_eq!(tick_felldew(&mut si, 200.0), FelldewPhase::Withdrawal);
}

#[test]
fn knights_of_the_nine_wayshrines_and_crusader_relics() {
    assert!(is_crusader_relic(TEST_CRUSADER_BOOTS_HEAVY_1, 1));
    assert!(is_crusader_relic(resolve_dlc_form_id(TEST_CRUSADER_BOOTS_HEAVY_1, 3), 3));
    assert!(!is_crusader_relic(TEST_UMARIL_CLAYMORE_1, 1));

    let (data, forms, refs) = synthetic_game_data(true);
    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = make_game(&data, world);
    let mut knights = KnightsOfTheNineState::default();
    let mut cowl = GrayCowlState::default();

    // Gray Cowl blocks Tiber Septim Wayshrine.
    g.oblivion_scripts.infamy = 12;
    cowl.equipped = true;
    assert_eq!(pray_wayshrine(&mut g, &mut knights, &cowl, WayshrineDeity::TiberSeptim), WayshrineOutcome::BlockedByGrayCowl);

    // Unequipping allows completing all 9, zeroing infamy.
    cowl.equipped = false;
    for deity in WayshrineDeity::ALL {
        let out = pray_wayshrine(&mut g, &mut knights, &cowl, deity);
        assert!(matches!(out, WayshrineOutcome::Prayed { .. }));
    }
    assert_eq!(g.oblivion_scripts.infamy, 0);
    assert!(knights.pilgrims_grace_granted);
    assert!(g.quests.get(&QUST_ND_PILGRIM.with_mod_index(1)).unwrap().stages_done.contains(&200));

    // Equip relic with infamy 0 -> allowed; raise infamy >= 1 -> auto-unequipped.
    g.world.add_item(FormId::PLAYER_REF, TEST_CRUSADER_BOOTS_HEAVY_1, 1).unwrap();
    g.world.equip(FormId::PLAYER_REF, TEST_CRUSADER_BOOTS_HEAVY_1).unwrap();
    assert!(can_equip_crusader_relic(&g, TEST_CRUSADER_BOOTS_HEAVY_1, 1));
    g.oblivion_scripts.infamy = 1;
    assert!(!can_equip_crusader_relic(&g, TEST_CRUSADER_BOOTS_HEAVY_1, 1));
    let removed = enforce_crusader_relic_infamy(&mut g, &mut knights, 1);
    assert_eq!(removed, vec![TEST_CRUSADER_BOOTS_HEAVY_1]);
}

#[test]
fn frostcrag_battlehorn_vile_lair_and_thieves_den() {
    let (data, forms, refs) = synthetic_game_data(true);
    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = make_game(&data, world);

    // Frostcrag Spire
    let mut frost = FrostcragState::default();
    g.world.add_item(FormId::PLAYER_REF, TEST_MAGETALLOW_CANDLE, 2).unwrap();
    assert!(light_frostcrag_spellmaking_candles(&mut g, &mut frost, TEST_MAGETALLOW_CANDLE));
    assert!(light_frostcrag_enchanting_candles(&mut g, &mut frost, TEST_MAGETALLOW_CANDLE));
    g.world.add_item(FormId::PLAYER_REF, TEST_FIRE_SALTS, 3).unwrap();
    assert!(summon_frostcrag_atronach(&mut g, &mut frost, AtronachKind::Flame, TEST_FIRE_SALTS));
    assert_eq!(update_frostcrag_alchemy_buff(&g, &mut frost, 80.0), FROSTCRAG_ALCHEMY_BUFF_AMOUNT);
    assert!(!check_frostcrag_bruma_telepad(&mut frost, 5));
    assert!(check_frostcrag_bruma_telepad(&mut frost, 10));

    // Battlehorn Castle
    let mut bh = BattlehornState::default();
    assert_eq!(update_battlehorn_forge_buff(&g, &mut bh, 250.0), BATTLEHORN_ARMORER_BUFF_AMOUNT);
    assert!(dispense_battlehorn_wine(&mut g, &mut bh, ALCH_FROSTDEW_BLANC.with_mod_index(1)));
    assert!(mount_battlehorn_trophy(&mut bh, FormId(0x0100_9999)));
    for r in [
        BATTLEHORN_RECEIPT_BEDROOM,
        BATTLEHORN_RECEIPT_LIBRARY,
        BATTLEHORN_RECEIPT_DINING,
        BATTLEHORN_RECEIPT_KITCHEN,
        BATTLEHORN_RECEIPT_WINE_CELLAR,
        BATTLEHORN_RECEIPT_TRAINING_ROOM,
        BATTLEHORN_RECEIPT_TROPHY_HALL,
        BATTLEHORN_RECEIPT_FORGE,
        BATTLEHORN_RECEIPT_MEN_AT_ARMS,
    ] {
        assert!(buy_battlehorn_upgrade(&mut g, &mut bh, r.with_mod_index(1)));
    }
    assert!(g.quests.get(&QUST_BATTLEHORN.with_mod_index(1)).unwrap().stages_done.contains(&100));

    // Vile Lair
    let mut vl = VileLairState::default();
    g.oblivion_scripts.is_vampire = true;
    assert!(feed_on_vampire_cattle(&mut g, &mut vl));
    g.world.add_item(FormId::PLAYER_REF, TEST_PURGEBLOOD_SALTS, 1).unwrap();
    assert!(use_font_of_renewal(&mut g, &mut vl, TEST_PURGEBLOOD_SALTS));
    assert!(!g.oblivion_scripts.is_vampire);

    assert_eq!(sithis_blessing_for_infamy(10), SPEL_SITHIS_BLESSING_0);
    assert_eq!(sithis_blessing_for_infamy(40), SPEL_SITHIS_BLESSING_1);
    assert_eq!(sithis_blessing_for_infamy(80), SPEL_SITHIS_BLESSING_2);
    assert_eq!(sithis_blessing_for_infamy(95), SPEL_SITHIS_BLESSING_3);
    g.world.add_item(FormId::PLAYER_REF, TEST_ICHOR_OF_SITHIS, 1).unwrap();
    g.oblivion_scripts.fame = 2;
    g.oblivion_scripts.infamy = 55;
    assert_eq!(pray_shrine_of_sithis(&mut g, &mut vl, TEST_ICHOR_OF_SITHIS, 10.0), Some(SPEL_SITHIS_BLESSING_2.with_mod_index(1)));
    assert_eq!(pray_shrine_of_sithis(&mut g, &mut vl, TEST_ICHOR_OF_SITHIS, 10.5), None);

    // Thieves Den
    let mut td = ThievesDenState::default();
    for _ in 0..7 {
        record_thieves_den_skeleton_kill(&mut g, &mut td);
    }
    assert!(td.cave_cleared);
    assert!(g.quests.get(&QUST_THIEVES_DEN.with_mod_index(1)).unwrap().stages_done.contains(&18));
    td.purchased_upgrades.insert(THIEVES_DEN_UPGRADE_FLETCHER.with_mod_index(1));
    td.purchased_upgrades.insert(THIEVES_DEN_UPGRADE_STEALTH.with_mod_index(1));
    assert_eq!(td.unlocked_pirate_count(), 1);
    td.purchased_upgrades.insert(THIEVES_DEN_UPGRADE_SECURITY.with_mod_index(1));
    td.purchased_upgrades.insert(THIEVES_DEN_UPGRADE_FENCE.with_mod_index(1));
    assert_eq!(td.unlocked_pirate_count(), 2);
    td.purchased_upgrades.insert(THIEVES_DEN_UPGRADE_SUPPLIER.with_mod_index(1));
    td.purchased_upgrades.insert(THIEVES_DEN_UPGRADE_CAPTAINS_QUARTERS.with_mod_index(1));
    assert_eq!(td.unlocked_pirate_count(), 3);
    assert!(dispatch_pirate_plunder(&g, &mut td, 5.0));
    assert_eq!(collect_pirate_plunder(&mut g, &mut td, 10.0), 0);
    assert_eq!(collect_pirate_plunder(&mut g, &mut td, 12.0), 750);
}

#[test]
fn orrery_mehrunes_razor_spell_tomes_and_horse_armor() {
    assert_eq!(SPELL_TOME_TOTAL_BOOKS, 286);
    assert_eq!(SPELL_TOME_NEW_SPELLS, 61);
    assert_eq!(SPELL_TOME_LEVELED_LISTS, 47);
    assert_eq!(orrery_moon_phase(0.0), 0);
    assert_eq!(orrery_moon_phase(3.5), 1);
    assert_eq!(orrery_moon_phase(23.9), 7);
    assert_eq!(orrery_power_for_day(0.0), ORRERY_MOON_POWERS[0]);

    assert!((mehrunes_razor_banish_chance_pct(10) - 1.0).abs() < 1e-5);
    assert!((mehrunes_razor_banish_chance_pct(60) - 3.0).abs() < 1e-5);
    assert!((mehrunes_razor_banish_chance_pct(250) - 10.0).abs() < 1e-5);
    assert!(!roll_mehrunes_razor_banish(true, false, 100, 0.0));
    assert!(!roll_mehrunes_razor_banish(false, true, 100, 0.0));
    assert!(roll_mehrunes_razor_banish(false, false, 100, 4.9));

    let (data, forms, refs) = synthetic_game_data(true);
    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = make_game(&data, world);

    // Orrery
    let mut orrery = OrreryState::default();
    for part in ORRERY_PARTS {
        assert!(deliver_orrery_part(&mut g, &mut orrery, part.with_mod_index(1)));
    }
    assert!(orrery.repaired);
    assert!(g.quests.get(&QUST_ORRERY.with_mod_index(1)).unwrap().stages_done.contains(&100));
    assert_eq!(
        activate_orrery_console(&mut g, &mut orrery, 9.0),
        Some((ORRERY_MOON_POWERS[3].0.with_mod_index(1), ORRERY_MOON_POWERS[3].1))
    );

    // Mehrunes' Razor
    let mut razor = MehrunesRazorState::default();
    assert!(try_mehrunes_razor_banish(&g, &mut razor, false, false, 100, 2.0));
    assert_eq!(razor.soul_total, 1);

    // Spell Tomes
    let mut tomes = SpellTomesState::default();
    assert_eq!(read_spell_tome(&mut g, &mut tomes, TEST_SPELL_TOME_1, TEST_MAPPED_SPELL, false, false), SpellTomeOutcome::Declined);
    assert_eq!(read_spell_tome(&mut g, &mut tomes, TEST_SPELL_TOME_1, TEST_MAPPED_SPELL, true, false), SpellTomeOutcome::Learned { tome: TEST_SPELL_TOME_1, spell: TEST_MAPPED_SPELL });
    assert_eq!(read_spell_tome(&mut g, &mut tomes, TEST_SPELL_TOME_1, TEST_MAPPED_SPELL, true, false), SpellTomeOutcome::AlreadyUsed);

    // Horse Armor
    let mut horses = HorseArmorState::default();
    assert_eq!(ArmoredHorseSlot::ALL.len(), 10);
    let (crea, mult) = apply_horse_armor(&mut g, &mut horses, ArmoredHorseSlot::Shadowmere, HorseArmorKind::Steel, 4).unwrap();
    assert_eq!(crea, FormId(0x0400_0CE6));
    assert!((mult - 0.65).abs() < 1e-5);
    let (elven, elven_mult) = apply_horse_armor(&mut g, &mut horses, ArmoredHorseSlot::OldNag, HorseArmorKind::Elven, 2).unwrap();
    assert_eq!(elven, FormId(0x0200_34CC));
    assert!((elven_mult - 0.70).abs() < 1e-5);

    // Serde round-trip sanity check on unified OblivionDlcState.
    let json = serde_json::to_string(&OblivionDlcState::default()).unwrap();
    let decoded: OblivionDlcState = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, OblivionDlcState::default());
}

// ============================================================================
// 7. FNV Zero-Regression Guard
// ============================================================================

#[test]
fn fnv_games_are_strictly_no_op() {
    let (data, forms, refs) = synthetic_game_data(false);
    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = make_game(&data, world);

    let mut gates = OblivionGateState::default();
    assert!(!enter_oblivion_gate(&mut g, &mut gates, TEST_GATE_REF, WRLD_OBLIVION_RD001, None, [0.0; 3]));
    assert_eq!(activate_sigil_stone(&mut g, &mut gates, ACTI_SIGIL_STONE_ACTIVE_01, None), SigilCollapseOutcome::NotOblivion);

    let mut arena = ArenaState::default();
    assert!(!begin_arena_match(&mut g, &mut arena));

    let mut housing = PlayerHousingState::default();
    assert!(!purchase_house(&mut g, &mut housing, PlayerHouseId::Bravil, 100));

    let mut db = DarkBrotherhoodState::default();
    assert!(!record_innocent_murder(&mut g, &mut db));
    assert!(!on_player_sleep(&mut g, &mut db, Some("AnyCell")));

    let mut cowl = GrayCowlState::default();
    assert!(!equip_gray_cowl(&mut g, &mut cowl));

    let mut si = ShiveringIslesState::default();
    assert!(!toggle_in_se_world(&mut g, &mut si, &mut cowl, true));

    let mut knights = KnightsOfTheNineState::default();
    assert_eq!(pray_wayshrine(&mut g, &mut knights, &cowl, WayshrineDeity::Akatosh), WayshrineOutcome::NotOblivion);

    let mut tomes = SpellTomesState::default();
    assert_eq!(read_spell_tome(&mut g, &mut tomes, TEST_SPELL_TOME_1, TEST_MAPPED_SPELL, true, false), SpellTomeOutcome::NotOblivion);

    let mut horses = HorseArmorState::default();
    assert_eq!(apply_horse_armor(&mut g, &mut horses, ArmoredHorseSlot::Shadowmere, HorseArmorKind::Steel, 1), None);
}

#[test]
fn p0_3_gate_idempotency_no_active_guard_great_gate_and_mq16() {
    use fnv_game::oblivion_gates::{
        activate_sigil_stone_on_game, close_current_gate_scripted_on_game,
        enter_oblivion_gate_on_game, force_close_all_gates_on_mq16_on_game,
        ACTI_KVATCH_SIGIL_STONE, ACTI_MQ14_GREAT_SIGIL_STONE, WRLD_MQ14_GREAT_GATE,
        WRLD_OBLIVION_MQ_KVATCH,
    };

    let (data, forms, refs) = synthetic_game_data(true);
    let mut g = make_game(&data, World::new(&forms, &refs, SimConfig::default()));

    // 1. No-active-gate guard on both interactive and scripted paths.
    assert_eq!(
        activate_sigil_stone_on_game(&mut g, ACTI_KVATCH_SIGIL_STONE, None),
        SigilCollapseOutcome::NoActiveGate
    );
    assert_eq!(
        close_current_gate_scripted_on_game(&mut g, None),
        SigilCollapseOutcome::NoActiveGate
    );
    assert_eq!(g.oblivion_scripts.current_gate_closed_count, 0);

    // 2. Normal gate entry saves exterior return anchor.
    let pc = g.world.get(FormId::PLAYER_REF).expect("player");
    pc.cell = Some(TEST_CELL);
    pc.pos = [100.0, 200.0, 30.0];
    pc.rot = [0.0, 0.0, 0.5];
    assert!(enter_oblivion_gate_on_game(
        &mut g,
        TEST_GATE_REF,
        WRLD_OBLIVION_MQ_KVATCH,
        Some(TEST_CELL),
        [10.0, 20.0, 30.0]
    ));
    assert_eq!(
        g.oblivion_world.gates.return_anchor,
        Some(fnv_game::oblivion_gates::GateReturnAnchor {
            world: None,
            cell: Some(TEST_CELL),
            pos: [100.0, 200.0, 30.0],
            rot_z: 0.5,
        })
    );

    // 3. Scripted close prefers stored active_gate_ref over a different subject
    //    and does NOT double-award stone or fame.
    let sigil_subject = FormId(0x0000_9991);
    let out = close_current_gate_scripted_on_game(&mut g, Some(sigil_subject));
    assert!(matches!(
        out,
        SigilCollapseOutcome::Collapsed {
            gate_ref,
            fame_awarded: 0,
            total_closed: 1,
            ..
        } if gate_ref == TEST_GATE_REF
    ));
    assert_eq!(g.oblivion_scripts.fame, 0);
    assert_eq!(g.oblivion_world.gates.sigil_stones_collected, 0);
    assert!(g.oblivion_scripts.closed_gates.contains(&TEST_GATE_REF));
    assert!(!g.oblivion_scripts.closed_gates.contains(&sigil_subject));
    assert_eq!(g.world.peek(FormId::PLAYER_REF).unwrap().pos, [100.0, 200.0, 30.0]);

    // 4. Repeat close of the same gate is strictly idempotent.
    assert_eq!(
        close_current_gate_scripted_on_game(&mut g, Some(TEST_GATE_REF)),
        SigilCollapseOutcome::AlreadyClosed(TEST_GATE_REF)
    );
    assert_eq!(g.oblivion_scripts.current_gate_closed_count, 1);

    // 5. Great Gate collapse sets great_sigil_stone_taken and awards once.
    let gate_2 = FormId(0x0000_9992);
    assert!(enter_oblivion_gate_on_game(
        &mut g,
        gate_2,
        WRLD_MQ14_GREAT_GATE,
        Some(TEST_CELL),
        [5.0, 5.0, 5.0]
    ));
    let great = activate_sigil_stone_on_game(&mut g, ACTI_MQ14_GREAT_SIGIL_STONE, None);
    assert!(matches!(
        great,
        SigilCollapseOutcome::Collapsed {
            gate_ref,
            is_great_sigil_stone: true,
            fame_awarded: 1,
            total_closed: 2,
            ..
        } if gate_ref == gate_2
    ));
    assert!(g.oblivion_world.gates.great_sigil_stone_taken);
    assert_eq!(g.oblivion_world.gates.sigil_stones_collected, 1);

    // 6. MQ16 stage 100 force-closes remaining open gates without double-counting closed ones.
    let gate_3 = FormId(0x0000_9993);
    g.quest(QUST_MQ16_DRAGONFIRES).stages_done.insert(MQ16_STAGE_FORCE_CLOSE_GATES);
    g.quest(QUST_MQ16_DRAGONFIRES).current_stage = Some(MQ16_STAGE_FORCE_CLOSE_GATES);
    assert_eq!(
        force_close_all_gates_on_mq16_on_game(&mut g, &[TEST_GATE_REF, gate_2, gate_3]),
        1
    );
    assert!(g.oblivion_world.gates.crisis_ended);
    assert_eq!(g.oblivion_scripts.current_gate_closed_count, 3);
}
