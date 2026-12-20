//! Integration tests for Wave 13 UESP parity gaps (`GAP-34`, `GAP-35`, `GAP-37`, `GAP-38`)
//! covering `fnv_oblivion::quests_dlc`, `fnv_game::oblivion_quests_dlc`, and `fnv_game::oblivion_dlc`
//! integration — plus strict Fallout: New Vegas (`!is_oblivion()`) no-op guards.

use fnv_esm::{LoadOrder, Plugin, Schema};
use fnv_game::data::GameData;
use fnv_game::game::{Game, GameConfig};
use fnv_game::oblivion_dlc::{
    dlc_mod_index, mehrunes_razor_banish_chance_pct, sithis_blessing_for_infamy, SpellTomesState,
    FROSTCRAG_ALCHEMY_BUFF_AMOUNT, GLOB_SE_OBELISK_MAX_HEARTS, INGR_DL9_BEATING_HEART,
    PLUGIN_KNIGHTS, PLUGIN_MEHRUNES_RAZOR, SPELL_TOME_SCROLL_REPLACE_CHANCE,
    SPEL_SITHIS_BLESSING_0, SPEL_SITHIS_BLESSING_3,
};
use fnv_game::oblivion_quests_dlc::*;
use fnv_game::oblivion_rpg::{OblivionAttribute, OblivionCharacterState, OblivionSkill};
use fnv_script::FunctionTable;
use fnv_sim::{FormId, FormStore, RefTable, SimConfig, World};
use std::collections::BTreeSet;
use std::path::Path;

const TEST_SPELL_TOME: FormId = FormId(0x0000_127E);
const TEST_SPELL_ID: FormId = FormId(0x0000_1218);

fn push_record(
    out: &mut Vec<u8>,
    sig: &[u8; 4],
    form_id: u32,
    tes4: bool,
    subs: &[(&[u8; 4], &[u8])],
) {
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
    push_record(
        body,
        b"MISC",
        form_id,
        tes4,
        &[(b"EDID", edid), (b"DATA", &data)],
    );
}

fn synthetic_game_data(tes4: bool) -> (GameData, FormStore, RefTable) {
    let mut hedr = Vec::new();
    hedr.extend_from_slice(&(if tes4 { 1.0f32 } else { 1.34f32 }).to_le_bytes());
    hedr.extend_from_slice(&12i32.to_le_bytes());
    hedr.extend_from_slice(&0x800u32.to_le_bytes());

    let mut payload = Vec::new();
    payload.extend_from_slice(b"HEDR");
    payload.extend_from_slice(&(hedr.len() as u16).to_le_bytes());
    payload.extend_from_slice(&hedr);

    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"TES4");
    bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    if !tes4 {
        bytes.extend_from_slice(&15u16.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
    }
    bytes.extend_from_slice(&payload);

    let mut misc_body = Vec::new();
    for (fid, edid) in [
        (ITEM_GOLD_001.0, b"Gold001\0".as_slice()),
        (ITEM_GLOW_DUST.0, b"GlowDust\0"),
        (ITEM_DAEDRA_HEART.0, b"DaedraHeart\0"),
        (ITEM_TROLL_FAT.0, b"TrollFat\0"),
        (ITEM_NIGHTSHADE.0, b"Nightshade\0"),
        (ITEM_CYRODILIC_BRANDY.0, b"CyrodilicBrandy\0"),
        (ITEM_LETTUCE.0, b"Lettuce\0"),
        (ITEM_YARN_A.0, b"YarnA\0"),
        (ITEM_LESSER_SOUL_GEM_EMPTY.0, b"LesserGem\0"),
        (ITEM_BLACK_SOUL_GEM_EMPTY.0, b"BlackGem\0"),
        (ITEM_BONEMEAL_REGULAR.0, b"Bonemeal\0"),
        (ITEM_ECTOPLASM.0, b"Ectoplasm\0"),
        (ITEM_MORT_FLESH.0, b"MortFlesh\0"),
        (ITEM_WOLF_PELT.0, b"WolfPelt\0"),
        (ITEM_BEAR_PELT.0, b"BearPelt\0"),
        (ITEM_LION_PELT.0, b"LionPelt\0"),
        (TEST_SPELL_TOME.0, b"SpellTome\0"),
    ] {
        push_misc(&mut misc_body, fid, tes4, edid);
    }
    push_grup(&mut bytes, b"MISC", 0, tes4, &misc_body);

    // Minimal NPC_ (0x07) and CELL containing persistent PLAYER_REF (0x14).
    let mut npc_body = Vec::new();
    push_record(&mut npc_body, b"NPC_", 0x0000_0007, tes4, &[(b"EDID", b"Player\0")]);
    push_grup(&mut bytes, b"NPC_", 0, tes4, &npc_body);

    let test_cell = 0x0000_1000u32;
    let mut cell_body = Vec::new();
    push_record(&mut cell_body, b"CELL", test_cell, tes4, &[(b"EDID", b"TestCell\0"), (b"DATA", &[1u8])]);
    let mut persist_body = Vec::new();
    push_record(
        &mut persist_body,
        b"ACHR",
        FormId::PLAYER_REF.0,
        tes4,
        &[(b"NAME", &0x0000_0007u32.to_le_bytes()), (b"DATA", &[0u8; 24])],
    );
    let mut persist_grup = Vec::new();
    push_grup(&mut persist_grup, &test_cell.to_le_bytes(), 8, tes4, &persist_body);
    push_grup(&mut cell_body, &test_cell.to_le_bytes(), 6, tes4, &persist_grup);
    push_grup(&mut bytes, b"CELL", 0, tes4, &cell_body);

    let plugin_name = if tes4 { "Oblivion.esm" } else { "FalloutNV.esm" };
    let plugin = Plugin::parse(&bytes, plugin_name.into()).expect("parse synthetic plugin");
    let plugins = [plugin];
    let lo = LoadOrder::new(&plugins).expect("load order");
    let schema_dir = fnv_esm::schema::schema_dir_for(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas"),
        if tes4 {
            fnv_esm::HeaderFormat::Tes4
        } else {
            fnv_esm::HeaderFormat::Fallout
        },
    );
    let schema = Schema::load_dir(&schema_dir).expect("load schema");
    let forms = FormStore::build(&lo, &schema);
    let refs = RefTable::build(&lo, &schema);
    let table = FunctionTable::builtin().expect("builtin fn table");
    let functions: serde_json::Value =
        serde_json::from_str(fnv_script::table::FUNCTIONS_JSON).expect("functions json");
    let mut data = GameData::build(&lo, &schema, table, &functions, &refs);
    if tes4 {
        // Register DLC plugin names for mod-index resolution tests.
        data.load_order.push(PLUGIN_KNIGHTS.to_string()); // idx 1
        data.load_order.push(PLUGIN_MEHRUNES_RAZOR.to_string()); // idx 2
    }
    (data, forms, refs)
}

fn make_game<'a>(data: &'a GameData, world: World<'a>) -> Game<'a> {
    let mut g = Game::new(data, world, GameConfig::default());
    if data.is_oblivion() {
        g.player.oblivion = Some(OblivionCharacterState::default());
    }
    g
}

#[test]
fn gap34_all_15_daedric_shrines_and_mq08_exclusions() {
    let (data, forms, refs) = synthetic_game_data(true);
    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = make_game(&data, world);
    let done = BTreeSet::new();

    // Azura: level 1 rejected, level 2 without glow dust rejected, noon rejected, dusk + dust eligible.
    assert_eq!(
        check_shrine_on_game(&mut g, DaedricPrince::Azura, 1, 50, 6.0, false, &done),
        Some(DaedricShrineCheck::LevelTooLow {
            required: 2,
            actual: 1
        })
    );
    assert_eq!(
        check_shrine_on_game(&mut g, DaedricPrince::Azura, 2, 50, 12.0, false, &done),
        Some(DaedricShrineCheck::WrongTimeOfDay)
    );
    assert_eq!(
        check_shrine_on_game(&mut g, DaedricPrince::Azura, 2, 50, 6.0, false, &done),
        Some(DaedricShrineCheck::MissingOffering)
    );
    g.world
        .add_item(FormId::PLAYER_REF, ITEM_GLOW_DUST, 1)
        .unwrap();
    assert_eq!(
        check_shrine_on_game(&mut g, DaedricPrince::Azura, 2, 50, 18.0, false, &done),
        Some(DaedricShrineCheck::Eligible)
    );

    // Namira: Personality <= 20 required.
    assert_eq!(
        check_shrine_on_game(&mut g, DaedricPrince::Namira, 5, 40, 12.0, false, &done),
        Some(DaedricShrineCheck::PersonalityTooHigh {
            max_allowed: 20,
            actual: 40
        })
    );
    assert_eq!(
        check_shrine_on_game(&mut g, DaedricPrince::Namira, 5, 20, 12.0, false, &done),
        Some(DaedricShrineCheck::Eligible)
    );

    // Clavicus Vile: 500g at level 20.
    assert_eq!(
        check_shrine_on_game(&mut g, DaedricPrince::ClavicusVile, 20, 50, 12.0, false, &done),
        Some(DaedricShrineCheck::MissingOffering)
    );
    g.world
        .add_item(FormId::PLAYER_REF, ITEM_GOLD_001, 500)
        .unwrap();
    assert_eq!(
        check_shrine_on_game(&mut g, DaedricPrince::ClavicusVile, 20, 50, 12.0, false, &done),
        Some(DaedricShrineCheck::Eligible)
    );

    // Sheogorath: Lettuce + Lesser Soul Gem + Yarn.
    g.world
        .add_item(FormId::PLAYER_REF, ITEM_LETTUCE, 1)
        .unwrap();
    g.world
        .add_item(FormId::PLAYER_REF, ITEM_LESSER_SOUL_GEM_EMPTY, 1)
        .unwrap();
    assert_eq!(
        check_shrine_on_game(&mut g, DaedricPrince::Sheogorath, 2, 50, 12.0, false, &done),
        Some(DaedricShrineCheck::MissingOffering)
    );
    g.world
        .add_item(FormId::PLAYER_REF, ITEM_YARN_A, 1)
        .unwrap();
    assert_eq!(
        check_shrine_on_game(&mut g, DaedricPrince::Sheogorath, 2, 50, 12.0, false, &done),
        Some(DaedricShrineCheck::Eligible)
    );

    // Mephala: Nightshade between midnight and dawn.
    g.world
        .add_item(FormId::PLAYER_REF, ITEM_NIGHTSHADE, 1)
        .unwrap();
    assert_eq!(
        check_shrine_on_game(&mut g, DaedricPrince::Mephala, 15, 50, 15.0, false, &done),
        Some(DaedricShrineCheck::WrongTimeOfDay)
    );
    assert_eq!(
        check_shrine_on_game(&mut g, DaedricPrince::Mephala, 15, 50, 2.0, false, &done),
        Some(DaedricShrineCheck::Eligible)
    );

    // Hermaeus Mora: requires all 14 others + MQ08 started.
    let mut all_14 = BTreeSet::new();
    for p in DaedricPrince::ALL {
        if p != DaedricPrince::HermaeusMora {
            all_14.insert(p);
        }
    }
    assert_eq!(
        check_shrine_on_game(&mut g, DaedricPrince::HermaeusMora, 20, 50, 12.0, false, &done),
        Some(DaedricShrineCheck::MissingOtherDaedricQuests {
            completed: 0,
            required: 14
        })
    );
    assert_eq!(
        check_shrine_on_game(
            &mut g,
            DaedricPrince::HermaeusMora,
            20,
            50,
            12.0,
            false,
            &all_14
        ),
        Some(DaedricShrineCheck::RequiresMq08Started)
    );
    assert_eq!(
        check_shrine_on_game(
            &mut g,
            DaedricPrince::HermaeusMora,
            20,
            50,
            12.0,
            true,
            &all_14
        ),
        Some(DaedricShrineCheck::Eligible)
    );

    // Oghma Infinium (+10 to 2 attrs & 3 skills).
    let str_before = g.player.oblivion.as_ref().unwrap().attribute(OblivionAttribute::Strength);
    let spd_before = g.player.oblivion.as_ref().unwrap().attribute(OblivionAttribute::Speed);
    let blade_before = g.player.oblivion.as_ref().unwrap().skill(OblivionSkill::Blade);
    assert!(apply_oghma_infinium_on_game(&mut g, OghmaInfiniumPath::Steel));
    let obl = g.player.oblivion.as_ref().unwrap();
    assert_eq!(obl.attribute(OblivionAttribute::Strength), str_before + 10);
    assert_eq!(obl.attribute(OblivionAttribute::Speed), spd_before + 10);
    assert_eq!(obl.skill(OblivionSkill::Blade), blade_before + 10);

    // Hermaeus Mora 10-race soul tracker.
    let mut souls = HermaeusMoraSoulTracker::default();
    for race in [
        TamrielRace::Altmer,
        TamrielRace::Argonian,
        TamrielRace::Bosmer,
        TamrielRace::Breton,
        TamrielRace::Dunmer,
        TamrielRace::Imperial,
        TamrielRace::Khajiit,
        TamrielRace::Nord,
        TamrielRace::Orc,
        TamrielRace::Redguard,
    ] {
        souls.record_soul(race);
    }
    assert!(souls.is_complete());

    // MQ08 Blood of the Daedra eligibility + exclusions (runtime mod index 2 for Mehrunes' Razor).
    assert_eq!(dlc_mod_index(g.data, PLUGIN_MEHRUNES_RAZOR), Some(2));
    for &fid in &MQ08_ELIGIBLE_ARTIFACTS {
        assert!(can_sacrifice_mq08_artifact_on_game(&g, fid));
    }
    assert!(!can_sacrifice_mq08_artifact_on_game(&g, EXCLUDED_GRAY_COWL));
    assert!(!can_sacrifice_mq08_artifact_on_game(
        &g,
        EXCLUDED_STAFF_OF_SHEOGORATH
    ));
    assert!(!can_sacrifice_mq08_artifact_on_game(
        &g,
        EXCLUDED_STAFF_OF_EVERSCAMP
    ));
    assert!(!can_sacrifice_mq08_artifact_on_game(&g, EXCLUDED_UMBRA));
    assert!(!can_sacrifice_mq08_artifact_on_game(
        &g,
        FormId(0x0200_1AB0) // Mehrunes' Razor at runtime mod index 2
    ));
}

#[test]
fn gap35_guilds_blood_price_wrath_of_sithis_and_arena() {
    let (data, forms, refs) = synthetic_game_data(true);
    let world = World::new(&forms, &refs, SimConfig::default());
    let g = make_game(&data, world);

    // Fighters Guild: 20 Bear Pelts -> 20 Minotaur Horns -> permanent expulsion.
    let mut fg = GuildMembershipState::new(ExpulsionGuild::FightersGuild);
    assert_eq!(
        record_guild_crime_on_game(&g, &mut fg, GuildCrimeKind::Theft, 1),
        Some(GuildCrimeOutcome::Suspended {
            strike: 1,
            penance: GuildPenance::CollectItems {
                quest_editor_id: "FG00Expulsion".to_string(),
                items: vec![(ITEM_BEAR_PELT, 20)],
            },
        })
    );
    assert!(reinstate_guild_member(&mut fg));
    assert_eq!(
        record_guild_crime_on_game(&g, &mut fg, GuildCrimeKind::Assault, 1),
        Some(GuildCrimeOutcome::Suspended {
            strike: 2,
            penance: GuildPenance::CollectItems {
                quest_editor_id: "FG00Expulsion".to_string(),
                items: vec![(ITEM_MINOTAUR_HORN, 20)],
            },
        })
    );
    assert!(reinstate_guild_member(&mut fg));
    assert!(matches!(
        record_guild_crime_on_game(&g, &mut fg, GuildCrimeKind::Murder, 1),
        Some(GuildCrimeOutcome::PermanentlyExpelled { strike: 3, .. })
    ));
    assert!(!reinstate_guild_member(&mut fg));

    // Dark Brotherhood: Wrath of Sithis HP 215 -> 500 -> 700 (permanent on strike 3).
    let mut db = GuildMembershipState::new(ExpulsionGuild::DarkBrotherhood);
    assert_eq!(
        record_guild_crime_on_game(&g, &mut db, GuildCrimeKind::TenetBreak, 1),
        Some(GuildCrimeOutcome::Suspended {
            strike: 1,
            penance: GuildPenance::DefeatWrathOfSithis {
                quest_editor_id: "DarkExile".to_string(),
                enemy_hp: 215.0,
                permanent_after_defeat: false,
            },
        })
    );
    assert!(reinstate_guild_member(&mut db));
    assert_eq!(
        record_guild_crime_on_game(&g, &mut db, GuildCrimeKind::TenetBreak, 1),
        Some(GuildCrimeOutcome::Suspended {
            strike: 2,
            penance: GuildPenance::DefeatWrathOfSithis {
                quest_editor_id: "DarkExile2".to_string(),
                enemy_hp: 500.0,
                permanent_after_defeat: false,
            },
        })
    );
    assert!(reinstate_guild_member(&mut db));
    assert_eq!(
        record_guild_crime_on_game(&g, &mut db, GuildCrimeKind::TenetBreak, 1),
        Some(GuildCrimeOutcome::PermanentlyExpelled {
            strike: 3,
            penance: GuildPenance::DefeatWrathOfSithis {
                quest_editor_id: "DarkExile3".to_string(),
                enemy_hp: 700.0,
                permanent_after_defeat: true,
            },
        })
    );

    // Thieves Guild: Blood Price (never permanently expelled!).
    let mut tg = GuildMembershipState::new(ExpulsionGuild::ThievesGuild);
    for _ in 0..5 {
        let out = record_guild_crime_on_game(&g, &mut tg, GuildCrimeKind::Murder, 1).unwrap();
        assert!(matches!(
            out,
            GuildCrimeOutcome::Suspended {
                penance: GuildPenance::PayBloodPrice { gold: 1000 },
                ..
            }
        ));
        assert!(reinstate_guild_member(&mut tg));
        assert!(!tg.permanently_expelled);
    }

    // Arena: hours 9..=21, no corpse looting, Bound Armor DQ, Luck betting bias.
    let mut arena = ArenaRulesState {
        match_active: true,
        issued_raiment_heavy: Some(false),
        ..Default::default()
    };
    assert!(!can_start_arena_match(&arena, 8.0));
    assert!(can_start_arena_match(&arena, 9.0));
    assert!(can_start_arena_match(&arena, 21.0));
    assert!(!can_start_arena_match(&arena, 22.0));
    assert!(!can_loot_in_arena(false, false));
    assert!(can_loot_in_arena(true, false));
    assert!(can_loot_in_arena(false, true));
    assert!(arena_spectator_luck_hp_bonus(80) > arena_spectator_luck_hp_bonus(50));
    assert_eq!(
        check_arena_raiment_on_game(&g, &mut arena, true, Some(false), true),
        Some(ArenaDqOutcome::FirstWarning)
    );
    arena.match_active = true;
    assert_eq!(
        check_arena_raiment_on_game(&g, &mut arena, false, None, false),
        Some(ArenaDqOutcome::PermanentlyBanned)
    );
    assert!(!can_start_arena_match(&arena, 12.0));
}

#[test]
fn gap37_shivering_isles_deep_mechanics() {
    let (data, forms, refs) = synthetic_game_data(true);
    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = make_game(&data, world);

    // Obelisk hearts constant synced with oblivion_dlc.
    assert_eq!(GLOB_SE_OBELISK_MAX_HEARTS, SI_OBELISK_MAX_HEARTS);

    // Felldew withdrawal lowers base attributes every 45s -> Chalice restores so >100 is possible.
    let mut felldew = FelldewAddictionState::default();
    let str_start = g
        .player
        .oblivion
        .as_ref()
        .unwrap()
        .attribute(OblivionAttribute::Strength);
    ingest_felldew_addiction(&mut felldew);
    // 90s euphoria + 2*45s withdrawal = stage 2 (-6 base).
    assert_eq!(tick_felldew_addiction_on_game(&mut g, &mut felldew, 180.0), Some(2));
    assert_eq!(
        g.player
            .oblivion
            .as_ref()
            .unwrap()
            .attribute(OblivionAttribute::Strength),
        str_start - 6
    );
    // Simulate leveling Strength up by +6 while withdrawn, then taking Chalice of Reversal.
    g.player
        .oblivion
        .as_mut()
        .unwrap()
        .attributes[OblivionAttribute::Strength.index()] = 98;
    assert!(take_chalice_of_reversal_on_game(&mut g, &mut felldew));
    assert_eq!(
        g.player
            .oblivion
            .as_ref()
            .unwrap()
            .attribute(OblivionAttribute::Strength),
        104 // permanently above 100!
    );

    // Staff of Sheogorath: 20,000 charge, 75 ft fighting-only freeze, Hold/Release, Font recharge.
    let mut staff = StaffOfSheogorathState::default();
    assert_eq!(staff.charge, 20_000.0);
    let res = cast_staff_of_sheogorath_on_game(
        &g,
        &mut staff,
        &[
            StaffTargetCandidate {
                actor: FormId(0x10),
                distance_ft: 75.0,
                is_actively_fighting: true,
                is_immune_boss: false,
            },
            StaffTargetCandidate {
                actor: FormId(0x11),
                distance_ft: 76.0,
                is_actively_fighting: true,
                is_immune_boss: false,
            },
            StaffTargetCandidate {
                actor: FormId(0x12),
                distance_ft: 10.0,
                is_actively_fighting: false,
                is_immune_boss: false,
            },
            StaffTargetCandidate {
                actor: FormId(0x13),
                distance_ft: 10.0,
                is_actively_fighting: true,
                is_immune_boss: true,
            },
        ],
    )
    .unwrap();
    assert_eq!(res.audio_cue, "Hold");
    assert_eq!(res.newly_frozen, vec![FormId(0x10)]);
    assert!(res.targets_invulnerable);
    assert_eq!(staff.charge, 19_000.0);
    assert_eq!(tick_staff_of_sheogorath(&mut staff, 15.0), Some("Release"));
    recharge_staff_at_font_of_madness(&mut staff);
    assert_eq!(staff.charge, 20_000.0);

    // SI separate justice & Punishment Point.
    assert_eq!(
        resolve_si_justice_on_game(&g, SiJusticeRegion::TheFringe, false),
        Some(SiArrestOutcome::ResistOnly)
    );
    assert_eq!(
        resolve_si_justice_on_game(&g, SiJusticeRegion::Mania, false),
        Some(SiArrestOutcome::ExileToCombatJail(SiJailDungeon::Aichan))
    );
    assert_eq!(
        resolve_si_justice_on_game(&g, SiJusticeRegion::Dementia, false),
        Some(SiArrestOutcome::ExileToCombatJail(
            SiJailDungeon::CorpserotPassage
        ))
    );
    assert_eq!(
        resolve_si_justice_on_game(&g, SiJusticeRegion::Mania, true),
        Some(SiArrestOutcome::TeleportToPunishmentPoint)
    );
}

#[test]
fn gap38_plugin_dlc_signatures_and_fnv_regression_guard() {
    let (data, forms, refs) = synthetic_game_data(true);
    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = make_game(&data, world);

    // Orrery 8 moon-phase powers.
    assert_eq!(ORRERY_POWER_SPECS.len(), 8);
    assert_eq!(orrery_power_spec_for_day(0.0).name, "Masser's Might");
    assert_eq!(orrery_power_spec_for_day(12.0).name, "Masser's Alacrity");
    assert_eq!(orrery_power_spec_for_day(21.0).name, "Masser's Courage");

    // Vile Lair: Sithis tiers synced + Dark Minion weekly run (+1 Infamy).
    assert_eq!(sithis_blessing_for_infamy(5), SPEL_SITHIS_BLESSING_0);
    assert_eq!(sithis_blessing_for_infamy(100), SPEL_SITHIS_BLESSING_3);
    let mut minion = DarkMinionState::default();
    assert!(dispatch_dark_minion(&mut minion, 1.0));
    assert_eq!(collect_dark_minion_on_game(&mut g, &mut minion, 5.0), None);
    assert_eq!(
        collect_dark_minion_on_game(&mut g, &mut minion, 8.0),
        Some((250, 1))
    );
    assert_eq!(g.oblivion_scripts.infamy, 1);

    // Frostcrag Spire: Alchemical Brilliance bypasses base-skill-only rule.
    assert_eq!(FROSTCRAG_ALCHEMY_BUFF_AMOUNT, 15);
    assert_eq!(brewing_alchemy_skill_on_game(&g, 40, 50, false), Some(40));
    assert_eq!(brewing_alchemy_skill_on_game(&g, 40, 50, true), Some(55));

    // Thieves Den: Security Training Chest resets infinitely & trainer cap 75.
    assert_eq!(THIEVES_DEN_MAX_TRAINER_SKILL, 75);
    let mut chest = SecurityTrainingChestState::new();
    assert!(chest.on_unlock_attempt(true));
    assert!(chest.on_unlock_attempt(true));
    assert_eq!(chest.unlock_count, 2);
    assert!(chest.always_locked);

    // Mehrunes' Razor: Beating Heart (+4 Infamy) + Luck-scaled banish formula synced.
    assert_eq!(INGR_DL9_BEATING_HEART.local_id, BEATING_HEART_LOCAL_ID);
    assert!((mehrunes_razor_banish_chance_pct(80) - 4.0).abs() < 1e-5);
    let bh = consume_beating_heart_on_game(&mut g).unwrap();
    assert_eq!(bh.infamy_gain, 4);
    assert_eq!(bh.porphyric_hemophilia, DISEASE_PORPHYRIC_HEMOPHILIA);
    assert_eq!(bh.secondary_disease, "Cannibal's Prion");
    assert_eq!(g.oblivion_scripts.infamy, 5);

    // Knights of the Nine: Priory armor-stand relic upgrade (level tier + 100% health).
    let (lvl1_sword, hp1) =
        upgrade_relic_at_priory_stand_on_game(&g, CrusaderRelicSlot::Sword, true, 1).unwrap();
    let (lvl15_sword, hp15) =
        upgrade_relic_at_priory_stand_on_game(&g, CrusaderRelicSlot::Sword, true, 15).unwrap();
    assert_eq!(dlc_mod_index(g.data, PLUGIN_KNIGHTS), Some(1));
    assert_eq!(lvl1_sword, FormId(0x0100_0F30));
    assert_eq!(lvl15_sword, FormId(0x0100_0F3E));
    assert_eq!(hp1, 1.0);
    assert_eq!(hp15, 1.0);

    // Spell Tomes: ~25% scroll replacement + consumes tome even if spell already known.
    assert!((SPELL_TOME_SCROLL_REPLACE_CHANCE - 0.25).abs() < 1e-5);
    assert!(should_replace_scroll_with_tome(0.10));
    assert!(!should_replace_scroll_with_tome(0.25));
    assert_eq!(SpellTomeTier::Journeyman.min_spawn_level(), 6);
    assert_eq!(SpellTomeTier::Master.min_spawn_level(), 16);
    let mut tomes = SpellTomesState::default();
    g.world
        .add_item(FormId::PLAYER_REF, TEST_SPELL_TOME, 2)
        .unwrap();
    assert_eq!(
        consume_spell_tome_even_if_known_on_game(&mut g, &mut tomes, TEST_SPELL_TOME, TEST_SPELL_ID),
        Some(true)
    );
    assert_eq!(
        consume_spell_tome_even_if_known_on_game(&mut g, &mut tomes, TEST_SPELL_TOME, TEST_SPELL_ID),
        Some(false) // consumed even though already known!
    );
    assert_eq!(
        g.world.item_count(FormId::PLAYER_REF, TEST_SPELL_TOME).unwrap(),
        0
    );

    // Strict FNV zero-regression guard: every helper returns None/false when !is_oblivion().
    let (fnv_data, fnv_forms, fnv_refs) = synthetic_game_data(false);
    let fnv_world = World::new(&fnv_forms, &fnv_refs, SimConfig::default());
    let mut fnv_game = make_game(&fnv_data, fnv_world);
    assert!(!fnv_game.is_oblivion());
    assert_eq!(
        check_shrine_on_game(
            &mut fnv_game,
            DaedricPrince::Azura,
            10,
            50,
            6.0,
            false,
            &BTreeSet::new()
        ),
        None
    );
    assert!(!apply_oghma_infinium_on_game(
        &mut fnv_game,
        OghmaInfiniumPath::Steel
    ));
    assert!(!can_sacrifice_mq08_artifact_on_game(
        &fnv_game,
        ARTIFACT_AZURAS_STAR
    ));
    assert_eq!(
        resolve_si_justice_on_game(&fnv_game, SiJusticeRegion::Mania, true),
        None
    );
    assert_eq!(consume_beating_heart_on_game(&mut fnv_game), None);
    assert_eq!(
        upgrade_relic_at_priory_stand_on_game(&fnv_game, CrusaderRelicSlot::Sword, true, 15),
        None
    );
    assert_eq!(
        brewing_alchemy_skill_on_game(&fnv_game, 40, 20, true),
        None
    );
}
