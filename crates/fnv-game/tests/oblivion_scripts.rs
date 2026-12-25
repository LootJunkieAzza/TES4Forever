//! Oblivion (TES4) OBScript & CTDA runtime parity tests, FNV zero-collision checks,
//! and env-gated headless `CharacterGen` (`0x0002466E`) execution smoke test.

use fnv_esm::{LoadOrder, Plugin, Schema};
use fnv_game::cond::{Cmp, Condition, Operand, RunOn};
use fnv_game::data::GameData;
use fnv_game::functions::Ctx;
use fnv_game::game::{Game, GameConfig};
use fnv_game::oblivion_rpg::{OblivionCharacterState, OblivionSpecialization};
use fnv_script::oblivion as obl;
use fnv_script::vm::{ArgValue, Value};
use fnv_script::FunctionTable;
use fnv_sim::{FormId, FormStore, RefTable, SimConfig, World};
use std::path::Path;
use std::sync::Arc;

fn tes4_plugin_bytes(header_format_tes4: bool) -> Vec<u8> {
    let mut hedr = Vec::new();
    hedr.extend_from_slice(&(if header_format_tes4 { 1.0f32 } else { 1.34f32 }).to_le_bytes());
    hedr.extend_from_slice(&0i32.to_le_bytes());
    hedr.extend_from_slice(&0x800u32.to_le_bytes());

    let mut payload = Vec::new();
    payload.extend_from_slice(b"HEDR");
    payload.extend_from_slice(&(hedr.len() as u16).to_le_bytes());
    payload.extend_from_slice(&hedr);

    let mut out = Vec::new();
    out.extend_from_slice(b"TES4");
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes()); // MASTER
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    if !header_format_tes4 {
        out.extend_from_slice(&15u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out.extend_from_slice(&payload);
    out
}

fn synthetic_game_data(tes4: bool) -> (GameData, FormStore, RefTable) {
    let name = if tes4 { "Oblivion.esm" } else { "FalloutNV.esm" };
    let plugin = Plugin::parse(&tes4_plugin_bytes(tes4), name.into()).expect("parse synthetic plugin");
    let plugins = [plugin];
    let lo = LoadOrder::new(&plugins).expect("load order builds");
    let schema_dir = fnv_esm::schema::schema_dir_for(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas"),
        if tes4 { fnv_esm::HeaderFormat::Tes4 } else { fnv_esm::HeaderFormat::Fallout },
    );
    let schema = Schema::load_dir(&schema_dir).expect("schema loads");
    let forms = FormStore::build(&lo, &schema);
    let refs = RefTable::build(&lo, &schema);
    let table = FunctionTable::builtin().expect("builtin table");
    let functions: serde_json::Value = serde_json::from_str(fnv_script::table::FUNCTIONS_JSON).unwrap();
    let data = GameData::build(&lo, &schema, table, &functions, &refs);
    (data, forms, refs)
}

fn test_ctx(opcode: u16) -> Ctx {
    Ctx {
        unit: Arc::from("test|oblivion"),
        opcode,
        on: None,
        self_ref: None,
        action_ref: None,
        quest: None,
        inst: None,
        in_condition: false,
    }
}

fn eval_one(g: &mut Game, c: Condition, label: &str) -> bool {
    g.eval_conditions(&[c], None, None, label).first().is_some_and(|r| r.passed)
}

#[test]
fn oblivion_messagebox_message_menus_and_ctda_224_228_229() {
    let (data, forms, refs) = synthetic_game_data(true);
    assert!(data.is_oblivion());
    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = Game::new(&data, world, GameConfig::default());

    let sign_a = FormId(0x0000_2B11);
    let sign_b = FormId(0x0000_2B12);
    let class_a = FormId(0x0000_2B13);
    let class_b = FormId(0x0000_2B14);
    let obl_state = OblivionCharacterState {
        birthsign: Some(sign_a),
        class: Some(class_a),
        specialization: OblivionSpecialization::Stealth,
        ..Default::default()
    };
    g.player.oblivion = Some(obl_state);

    // 0x1000 MessageBox opens a real interactive modal choice prompt (`pressed: None`)
    // instead of auto-clicking button 0; GetButtonPressed returns -1 until the player picks.
    let mb_args = vec![
        ArgValue::Str("Revise your character?".into()),
        ArgValue::Vars(vec![]),
        ArgValue::Str("Edit Race".into()),
        ArgValue::Str("Exit Sewers".into()),
    ];
    assert_eq!(g.call_function(&test_ctx(obl::OP_MESSAGE_BOX), &mb_args), Value::ZERO);
    assert_eq!(g.oblivion_scripts.messages.len(), 1);
    assert_eq!(g.oblivion_scripts.messages[0].text, "Revise your character?");
    assert_eq!(g.oblivion_scripts.messages[0].buttons, vec!["Edit Race", "Exit Sewers"]);
    assert!(g.oblivion_scripts.messages[0].is_box);
    assert!(g.front_box_state().is_some_and(|b| b.waiting()), "interactive MessageBox must wait for player choice");
    assert_eq!(g.call_function(&test_ctx(0x101F), &[]), Value::Num(-1.0), "GetButtonPressed returns -1 while waiting");
    g.set_front_box_button(1).expect("select button 1");
    g.close_menu();
    assert_eq!(g.call_function(&test_ctx(0x101F), &[]), Value::Num(1.0), "first GetButtonPressed returns chosen button 1");
    assert_eq!(g.call_function(&test_ctx(0x101F), &[]), Value::Num(-1.0), "second GetButtonPressed returns -1");

    // 0x1059 Message records text cleanly with no MESG FormID lookup.
    assert_eq!(
        g.call_function(&test_ctx(obl::OP_MESSAGE), &[ArgValue::Str("Button = 0".into()), ArgValue::Vars(vec![]), ArgValue::Int32(0)]),
        Value::ZERO
    );
    assert_eq!(g.oblivion_scripts.messages.len(), 2);
    assert!(!g.oblivion_scripts.messages[1].is_box);

    // 0x10DB ShowBirthsignMenu & 0x10D9 ShowClassMenu emit menu requests.
    assert_eq!(g.call_function(&test_ctx(obl::OP_SHOW_BIRTHSIGN_MENU), &[]), Value::ZERO);
    assert_eq!(g.call_function(&test_ctx(obl::OP_SHOW_CLASS_MENU), &[]), Value::ZERO);
    assert_eq!(g.oblivion_scripts.menu_requests, vec!["BirthsignMenu", "ClassMenu"]);

    // CTDA 224 (GetIsBirthsign), 228 (GetIsClass), 229 (GetPCIsClassSpecialization).
    let cond = |func, p1| Condition {
        cmp: Cmp::Eq,
        or: false,
        run_on: RunOn::Subject,
        function: func,
        params: p1,
        rhs: Operand::Value(1.0),
    };
    assert!(eval_one(&mut g, cond(obl::CTDA_GET_IS_BIRTHSIGN, vec![ArgValue::Value(Value::Ref(sign_a.0))]), "t"));
    assert!(!eval_one(&mut g, cond(obl::CTDA_GET_IS_BIRTHSIGN, vec![ArgValue::Value(Value::Ref(sign_b.0))]), "t"));
    assert!(eval_one(&mut g, cond(obl::CTDA_GET_IS_CLASS, vec![ArgValue::Value(Value::Ref(class_a.0))]), "t"));
    assert!(!eval_one(&mut g, cond(obl::CTDA_GET_IS_CLASS, vec![ArgValue::Value(Value::Ref(class_b.0))]), "t"));
    let spec_cond = Condition {
        cmp: Cmp::Eq,
        or: false,
        run_on: RunOn::Subject,
        function: obl::CTDA_GET_PC_IS_CLASS_SPEC,
        params: vec![],
        rhs: Operand::Value(2.0), // Stealth
    };
    assert!(eval_one(&mut g, spec_cond, "t"));

    // Fame/Infamy round-trip.
    assert_eq!(g.call_function(&test_ctx(obl::OP_SET_PC_FAME), &[ArgValue::Value(Value::Num(12.0))]), Value::ZERO);
    assert_eq!(g.call_function(&test_ctx(obl::OP_SET_PC_INFAMY), &[ArgValue::Value(Value::Num(5.0))]), Value::ZERO);
    assert!(eval_one(&mut g, Condition { cmp: Cmp::Eq, or: false, run_on: RunOn::Subject, function: obl::CTDA_GET_PC_FAME, params: vec![], rhs: Operand::Value(12.0) }, "t"));
    assert!(eval_one(&mut g, Condition { cmp: Cmp::Eq, or: false, run_on: RunOn::Subject, function: obl::CTDA_GET_PC_INFAMY, params: vec![], rhs: Operand::Value(5.0) }, "t"));
}

#[test]
fn fnv_mode_keeps_0x10db_and_ctda_224_unmodified() {
    let (data, forms, refs) = synthetic_game_data(false);
    assert!(!data.is_oblivion());
    assert_eq!(data.table.get(0x10DB).unwrap().name, "GetAnimAction");
    assert_eq!(data.table.get(0x10E0).unwrap().name, "GetVATSMode");
    assert_eq!(data.table.get(0x1059).unwrap().name, "ShowMessage");

    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = Game::new(&data, world, GameConfig::default());
    let obl_state = OblivionCharacterState {
        birthsign: Some(FormId(0x0000_2B11)),
        ..Default::default()
    };
    g.player.oblivion = Some(obl_state);

    // Calling 0x10DB in FNV mode must NOT enqueue BirthsignMenu!
    let _ = g.call_function(&test_ctx(0x10DB), &[]);
    assert!(g.oblivion_scripts.menu_requests.is_empty());

    // Calling CTDA 224 in FNV mode must NOT match birthsign FormID (returns VATS mode = 0.0)!
    let c = Condition {
        cmp: Cmp::Eq,
        or: false,
        run_on: RunOn::Subject,
        function: 224,
        params: vec![ArgValue::Value(Value::Ref(0x0000_2B11))],
        rhs: Operand::Value(1.0),
    };
    assert!(!eval_one(&mut g, c, "fnv"));
}

#[test]
fn env_gated_headless_chargen_smoke() {
    let Ok(root) = std::env::var("NVF_OBLIVION_DATA") else {
        eprintln!("skipping env_gated_headless_chargen_smoke (NVF_OBLIVION_DATA unset)");
        return;
    };
    let esm = Path::new(&root).join("Data").join("Oblivion.esm");
    let plugins = [Plugin::open(&esm).expect("open Oblivion.esm")];
    let lo = LoadOrder::new(&plugins).expect("load order builds");
    let schema_dir = fnv_esm::schema::schema_dir_for(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas"),
        fnv_esm::HeaderFormat::Tes4,
    );
    let schema = Schema::load_dir(&schema_dir).expect("oblivion schema loads");
    let forms = FormStore::build(&lo, &schema);
    let refs = RefTable::build(&lo, &schema);
    let table = FunctionTable::builtin().expect("builtin table");
    let functions: serde_json::Value = serde_json::from_str(fnv_script::table::FUNCTIONS_JSON).unwrap();
    let data = GameData::build(&lo, &schema, table, &functions, &refs);
    assert!(data.is_oblivion());

    let chargen_quest = FormId(0x0000_2B15);
    let chargen_script = FormId(0x0000_2B16);
    assert!(data.quests.contains_key(&chargen_quest), "CharacterGen quest present");
    assert!(data.scripts.contains_key(&chargen_script), "CharGenQuest script present");

    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = Game::new(&data, world, GameConfig::default());
    let obl_state = OblivionCharacterState {
        birthsign: Some(FormId(0x0000_2B11)),
        class: Some(FormId(0x0000_2B13)),
        specialization: OblivionSpecialization::Stealth,
        ..Default::default()
    };
    g.player.oblivion = Some(obl_state);

    // Start CharacterGen, run initial frames, trigger stage 44/87 paths and menu calls.
    g.start_quest(chargen_quest);
    g.set_stage(chargen_quest, 87);
    let _ = g.call_function(&test_ctx(obl::OP_SHOW_BIRTHSIGN_MENU), &[]);
    let _ = g.call_function(&test_ctx(obl::OP_SHOW_CLASS_MENU), &[]);
    let _ = g.call_function(&test_ctx(obl::OP_MESSAGE_BOX), &[ArgValue::Str("CharGen smoke".into()), ArgValue::Vars(vec![])]);
    for _ in 0..3 {
        g.tick();
    }

    // Evaluate actual loaded CharacterGen INFO CTDA conditions for 224/228/229!
    let mut matched_224 = 0usize;
    let mut matched_228 = 0usize;
    let mut matched_229 = 0usize;
    for (&info_id, info) in &data.infos {
        if info.quest != Some(chargen_quest) {
            continue;
        }
        for c in &info.conditions {
            if matches!(c.function, obl::CTDA_GET_IS_BIRTHSIGN | obl::CTDA_GET_IS_CLASS | obl::CTDA_GET_PC_IS_CLASS_SPEC) {
                let res = g.eval_conditions(std::slice::from_ref(c), None, None, &format!("INFO:{:08X}", info_id.0));
                if res.first().is_some_and(|r| r.passed) {
                    match c.function {
                        obl::CTDA_GET_IS_BIRTHSIGN => matched_224 += 1,
                        obl::CTDA_GET_IS_CLASS => matched_228 += 1,
                        obl::CTDA_GET_PC_IS_CLASS_SPEC => matched_229 += 1,
                        _ => {}
                    }
                }
            }
        }
    }
    eprintln!("Headless CharacterGen INFO matches: CTDA224={matched_224} CTDA228={matched_228} CTDA229={matched_229}");
    assert!(matched_224 >= 1, "The birthsign INFO condition must pass");
    assert!(matched_228 >= 1, "The class INFO condition must pass");
    assert!(matched_229 >= 1, "Stealth specialization INFO condition must pass");

    // Verify none of the 6 CharacterGen blocker opcodes landed in unhandled.
    for blocker in [
        obl::OP_MESSAGE_BOX,
        obl::OP_MESSAGE,
        obl::OP_SHOW_CLASS_MENU,
        obl::OP_SHOW_BIRTHSIGN_MENU,
        obl::OP_GET_IS_BIRTHSIGN,
        obl::OP_GET_IS_CLASS,
        obl::OP_GET_PC_IS_CLASS_SPEC,
    ] {
        assert!(!g.unhandled.contains_key(&blocker), "blocker opcode 0x{blocker:04X} was unhandled!");
    }
    assert!(g.oblivion_scripts.menu_requests.contains(&"BirthsignMenu".to_string()));
    assert!(g.oblivion_scripts.menu_requests.contains(&"ClassMenu".to_string()));
}

#[test]
fn oblivion_w2_3_all_14_collisions_and_p0_p1_state() {
    let (data, forms, refs) = synthetic_game_data(true);
    assert!(data.is_oblivion());

    // Confirm all 14 newly fixed collision opcodes resolve to Oblivion names in the TES4 table.
    let expected = [
        (0x1075, "SetCrimeGold"),
        (0x1076, "ModCrimeGold"),
        (0x1078, "PosWorld"),
        (0x107C, "PayFineThief"),
        (0x107E, "GotoJail"),
        (0x10C0, "CloseCurrentOblivionGate"),
        (0x10C6, "SetPCFactionSteal"),
        (0x10E2, "VampireFeed"),
        (0x10EB, "ShowEnchantment"),
        (0x1130, "SetInvestmentGold"),
        (0x116B, "PurgeCellBuffers"),
        (0x116C, "SetPlayerInSEWorld"),
        (0x116F, "SetActorsAI"),
        (0x1170, "ClearOwnership"),
    ];
    for (code, name) in expected {
        let f = data.table.get(code).unwrap_or_else(|| panic!("missing override for 0x{code:04X}"));
        assert_eq!(f.name, name, "opcode 0x{code:04X} name mismatch");
        assert!(obl::is_override_opcode(code), "is_override_opcode missing 0x{code:04X}");
    }

    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = Game::new(&data, world, GameConfig::default());
    g.player.oblivion = Some(OblivionCharacterState::default());

    let faction = FormId(0x0000_2B1A);
    let faction2 = FormId(0x0000_2B1B);
    let gate = FormId(0x0003_C001);
    let horse = FormId(0x0004_1001);
    let shader = FormId(0x0005_2001);
    let world_tamriel = FormId(0x0000_003C);

    // Crime, PayFine, PayFineThief, GotoJail, CanPayCrimeGold.
    let _ = g.call_function(&test_ctx(obl::OP_SET_CRIME_GOLD), &[ArgValue::Value(Value::Num(100.0))]);
    assert_eq!(g.oblivion_scripts.crime_gold, 100);
    let _ = g.call_function(&test_ctx(obl::OP_MOD_CRIME_GOLD), &[ArgValue::Value(Value::Num(40.0))]);
    assert_eq!(g.oblivion_scripts.crime_gold, 140);
    assert_eq!(g.call_function(&test_ctx(obl::OP_CAN_PAY_CRIME_GOLD), &[]), Value::Num(0.0));
    let _ = g.call_function(&test_ctx(obl::OP_PAY_FINE), &[]);
    assert_eq!(g.oblivion_scripts.crime_gold, 0);
    assert_eq!(g.oblivion_scripts.fines_paid, 1);
    let _ = g.call_function(&test_ctx(obl::OP_SET_CRIME_GOLD), &[ArgValue::Value(Value::Num(25.0))]);
    let _ = g.call_function(&test_ctx(obl::OP_PAY_FINE_THIEF), &[]);
    assert_eq!(g.oblivion_scripts.crime_gold, 0);
    assert_eq!(g.oblivion_scripts.stolen_fines_paid, 1);
    let _ = g.call_function(&test_ctx(obl::OP_SET_CRIME_GOLD), &[ArgValue::Value(Value::Num(500.0))]);
    let _ = g.call_function(&test_ctx(obl::OP_GOTO_JAIL), &[]);
    assert_eq!(g.oblivion_scripts.crime_gold, 0);
    assert_eq!(g.oblivion_scripts.jailed_count, 1);

    // Oblivion Gates: CloseCurrentOblivionGate, CloseOblivionGate, ForceCloseOblivionGate.
    let mut gate_ctx = test_ctx(obl::OP_CLOSE_OBLIVION_GATE);
    gate_ctx.on = Some(gate);
    let _ = g.call_function(&gate_ctx, &[]);
    assert!(g.oblivion_scripts.closed_gates.contains(&gate));
    let _ = g.call_function(&test_ctx(obl::OP_CLOSE_CURRENT_OBLIVION_GATE), &[]);
    assert_eq!(g.oblivion_scripts.current_gate_closed_count, 1);
    let gate2 = FormId(0x0003_C002);
    let mut gate2_ctx = test_ctx(obl::OP_FORCE_CLOSE_OBLIVION_GATE);
    gate2_ctx.on = Some(gate2);
    let _ = g.call_function(&gate2_ctx, &[]);
    assert!(g.oblivion_scripts.closed_gates.contains(&gate2));

    // Fame/Infamy mod + ModPCSkill + ModFactionReaction + Thieves Guild fencing + expulsion.
    let _ = g.call_function(&test_ctx(obl::OP_MOD_PC_FAME), &[ArgValue::Value(Value::Num(5.0))]);
    let _ = g.call_function(&test_ctx(obl::OP_MOD_PC_INFAMY), &[ArgValue::Value(Value::Num(3.0))]);
    assert_eq!(g.oblivion_scripts.fame, 5);
    assert_eq!(g.oblivion_scripts.infamy, 3);
    let before_blade = g.player.oblivion.as_ref().unwrap().skills[fnv_game::oblivion_rpg::OblivionSkill::Blade.index()];
    let _ = g.call_function(&test_ctx(obl::OP_MOD_PC_SKILL), &[ArgValue::Enum(14), ArgValue::Value(Value::Num(4.0))]);
    assert_eq!(g.player.oblivion.as_ref().unwrap().skills[fnv_game::oblivion_rpg::OblivionSkill::Blade.index()], before_blade + 4);
    let _ = g.call_function(
        &test_ctx(obl::OP_MOD_FACTION_REACTION),
        &[ArgValue::Value(Value::Ref(faction.0)), ArgValue::Value(Value::Ref(faction2.0)), ArgValue::Value(Value::Num(-50.0))],
    );
    assert_eq!(g.forms.faction_modifiers[&faction][&faction2], -50);
    let _ = g.call_function(&test_ctx(obl::OP_MOD_AMOUNT_SOLD_STOLEN), &[ArgValue::Value(Value::Num(120.0))]);
    assert_eq!(g.call_function(&test_ctx(obl::OP_GET_AMOUNT_SOLD_STOLEN), &[]), Value::Num(120.0));
    assert!(eval_one(&mut g, Condition { cmp: Cmp::Ge, or: false, run_on: RunOn::Subject, function: obl::CTDA_GET_AMOUNT_SOLD_STOLEN, params: vec![], rhs: Operand::Value(100.0) }, "tg"));

    let _ = g.call_function(&test_ctx(obl::OP_SET_PC_EXPELLED), &[ArgValue::Value(Value::Ref(faction.0)), ArgValue::Value(Value::Num(1.0))]);
    assert!(g.oblivion_scripts.expelled_factions.contains(&faction));
    let _ = g.call_function(&test_ctx(obl::OP_SET_PC_FACTION_MURDER), &[ArgValue::Value(Value::Ref(faction.0)), ArgValue::Value(Value::Num(1.0))]);
    assert_eq!(g.call_function(&test_ctx(obl::OP_GET_PC_FACTION_MURDER), &[ArgValue::Value(Value::Ref(faction.0))]), Value::Num(1.0));
    assert!(eval_one(&mut g, Condition { cmp: Cmp::Eq, or: false, run_on: RunOn::Subject, function: obl::CTDA_GET_PC_FACTION_MURDER, params: vec![ArgValue::Value(Value::Ref(faction.0))], rhs: Operand::Value(1.0) }, "fg"));
    let _ = g.call_function(&test_ctx(obl::OP_SET_PC_FACTION_STEAL), &[ArgValue::Value(Value::Ref(faction.0)), ArgValue::Value(Value::Num(2.0))]);
    assert_eq!(g.oblivion_scripts.faction_steal[&faction], 2);
    let _ = g.call_function(&test_ctx(obl::OP_SET_PC_FACTION_ATTACK), &[ArgValue::Value(Value::Ref(faction.0)), ArgValue::Value(Value::Num(1.0))]);
    assert_eq!(g.call_function(&test_ctx(obl::OP_GET_PC_FACTION_ATTACK), &[ArgValue::Value(Value::Ref(faction.0))]), Value::Num(1.0));

    // SE World, EnchantmentMenu, InvestmentGold, VampireFeed, PosWorld, Shaders, Horse, AI, PCB, linked path points.
    let _ = g.call_function(&test_ctx(obl::OP_SET_PLAYER_IN_SE_WORLD), &[ArgValue::Value(Value::Num(1.0))]);
    assert!(g.oblivion_scripts.in_se_world);
    let _ = g.call_function(&test_ctx(obl::OP_SHOW_ENCHANTMENT), &[]);
    assert!(g.oblivion_scripts.menu_requests.contains(&"EnchantmentMenu".to_string()));
    let _ = g.call_function(&test_ctx(obl::OP_SET_INVESTMENT_GOLD), &[ArgValue::Value(Value::Num(500.0))]);
    assert_eq!(g.oblivion_scripts.investment_gold, 500);
    let _ = g.call_function(&test_ctx(obl::OP_VAMPIRE_FEED), &[ArgValue::Value(Value::Ref(0x0001_0001))]);
    assert_eq!(g.oblivion_scripts.vampire_feed_count, 1);
    let _ = g.call_function(&test_ctx(obl::OP_PURGE_CELL_BUFFERS), &[]);
    let _ = g.call_function(&test_ctx(obl::OP_ENABLE_LINKED_PATH_POINTS), &[]);
    let _ = g.call_function(&test_ctx(obl::OP_DISABLE_LINKED_PATH_POINTS), &[]);
    let _ = g.call_function(&test_ctx(obl::OP_RESET_FALL_DAMAGE_TIMER), &[]);

    let _ = g.call_function(
        &test_ctx(obl::OP_POS_WORLD),
        &[
            ArgValue::Value(Value::Num(-100.0)),
            ArgValue::Value(Value::Num(200.0)),
            ArgValue::Value(Value::Num(300.0)),
            ArgValue::Value(Value::Num(90.0)),
            ArgValue::Value(Value::Ref(world_tamriel.0)),
        ],
    );
    assert_eq!(g.oblivion_scripts.pos_world_targets.get(&FormId::PLAYER_REF), Some(&world_tamriel));

    let mut sh_ctx = test_ctx(obl::OP_PLAY_MAGIC_SHADER_VISUALS);
    sh_ctx.on = Some(FormId::PLAYER_REF);
    let _ = g.call_function(&sh_ctx, &[ArgValue::Value(Value::Ref(shader.0)), ArgValue::Value(Value::Num(5.0))]);
    assert_eq!(g.oblivion_scripts.active_magic_shaders.get(&FormId::PLAYER_REF), Some(&shader));
    let mut sh_stop = test_ctx(obl::OP_STOP_MAGIC_SHADER_VISUALS);
    sh_stop.on = Some(FormId::PLAYER_REF);
    let _ = g.call_function(&sh_stop, &[ArgValue::Value(Value::Ref(shader.0))]);
    assert!(!g.oblivion_scripts.active_magic_shaders.contains_key(&FormId::PLAYER_REF));

    g.oblivion_scripts.riding_horse = true;
    g.oblivion_scripts.last_ridden_horse = Some(horse);
    assert_eq!(g.call_function(&test_ctx(obl::OP_IS_RIDING_HORSE), &[]), Value::Num(1.0));
    let mut h_ctx = test_ctx(obl::OP_IS_PLAYERS_LAST_RIDDEN_HORSE);
    h_ctx.on = Some(horse);
    assert_eq!(g.call_function(&h_ctx, &[]), Value::Num(1.0));

    let mut run_ctx = test_ctx(obl::OP_SET_FORCE_RUN);
    run_ctx.on = Some(horse);
    let _ = g.call_function(&run_ctx, &[ArgValue::Value(Value::Num(1.0))]);
    assert!(g.oblivion_scripts.force_run_actors.contains(&horse));
}

#[test]
fn fnv_mode_keeps_all_14_collision_opcodes_unmodified() {
    let (data, forms, refs) = synthetic_game_data(false);
    assert!(!data.is_oblivion());
    let fnv_expected = [
        (0x1075, "GetMajorCrimeCount"),
        (0x1076, "GetActorAggroRadiusViolated"),
        (0x1078, "SetEnemy"),
        (0x107C, "StartMisterSandman"),
        (0x107E, "StartCannibal"),
        (0x10C0, "GetIgnoreCrime"),
        (0x10C6, "SetPCEnemyOfFaction"),
        (0x10E2, "GetSandman"),
        (0x10EB, "GetVATSTargetHeight"),
        (0x1130, "IsWaterObject"),
        (0x116B, "GetLinkedRef"),
        (0x116C, "DamageObject"),
        (0x116F, "GetLastPlayerAction"),
        (0x1170, "IsPlayerActionActive"),
    ];
    for (code, name) in fnv_expected {
        assert_eq!(data.table.get(code).unwrap().name, name, "FNV opcode 0x{code:04X} was modified!");
    }

    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = Game::new(&data, world, GameConfig::default());
    let _ = g.call_function(&test_ctx(0x1075), &[ArgValue::Value(Value::Num(99.0))]);
    let _ = g.call_function(&test_ctx(0x10C0), &[]);
    let _ = g.call_function(&test_ctx(0x10EB), &[]);
    let _ = g.call_function(&test_ctx(0x116C), &[ArgValue::Value(Value::Num(1.0))]);
    assert!(g.oblivion_scripts.is_empty(), "FNV mode must not mutate OblivionScriptState!");
}

#[test]
fn oblivion_w3_3_p2_opcodes_hidden_collisions_and_ctdas() {
    let (data, forms, refs) = synthetic_game_data(true);
    assert!(data.is_oblivion());

    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = Game::new(&data, world, GameConfig::default());
    g.player.oblivion = Some(OblivionCharacterState {
        class: Some(FormId(0x0000_2B13)),
        ..Default::default()
    });

    let faction = FormId(0x0000_2B1A);
    let victim = FormId(0x0001_0100);
    let npc = FormId(0x0001_0200);
    let other_class = FormId(0x0000_2B1E);

    let cond = |func, params, cmp, rhs| Condition {
        cmp,
        or: false,
        run_on: RunOn::Subject,
        function: func,
        params,
        rhs: Operand::Value(rhs),
    };

    // 0x10C5 GetPCFactionSteal <-> 0x10C6 SetPCFactionSteal
    let _ = g.call_function(&test_ctx(obl::OP_SET_PC_FACTION_STEAL), &[ArgValue::Value(Value::Ref(faction.0)), ArgValue::Value(Value::Num(1.0))]);
    assert_eq!(g.call_function(&test_ctx(obl::OP_GET_PC_FACTION_STEAL), &[ArgValue::Value(Value::Ref(faction.0))]), Value::Num(1.0));
    assert!(eval_one(&mut g, cond(obl::CTDA_GET_PC_FACTION_STEAL, vec![ArgValue::Value(Value::Ref(faction.0))], Cmp::Eq, 1.0), "steal"));

    // 0x1077 GetCrimeKnown & 0x107A GetCrime
    assert_eq!(
        g.call_function(&test_ctx(obl::OP_GET_CRIME_KNOWN), &[ArgValue::Value(Value::Num(2.0)), ArgValue::Value(Value::Ref(FormId::PLAYER_REF.0)), ArgValue::Value(Value::Ref(victim.0))]),
        Value::Num(0.0)
    );
    g.oblivion_scripts.known_crimes.insert((2, FormId::PLAYER_REF, victim));
    assert_eq!(
        g.call_function(&test_ctx(obl::OP_GET_CRIME_KNOWN), &[ArgValue::Value(Value::Num(2.0)), ArgValue::Value(Value::Ref(FormId::PLAYER_REF.0)), ArgValue::Value(Value::Ref(victim.0))]),
        Value::Num(1.0)
    );
    assert!(eval_one(
        &mut g,
        cond(obl::CTDA_GET_CRIME, vec![ArgValue::Value(Value::Ref(FormId::PLAYER_REF.0)), ArgValue::Value(Value::Num(2.0))], Cmp::Eq, 1.0),
        "trespass"
    ));

    // 0x1132 IsActorUsingATorch (0.0 when no LIGH equipped)
    assert_eq!(g.call_function(&test_ctx(obl::OP_IS_ACTOR_USING_A_TORCH), &[]), Value::Num(0.0));

    // 0x10F0 SetClass per-actor override read by GetIsClass / GetPCIsClass
    let mut set_cls_ctx = test_ctx(obl::OP_SET_CLASS);
    set_cls_ctx.on = Some(npc);
    let _ = g.call_function(&set_cls_ctx, &[ArgValue::Value(Value::Ref(other_class.0))]);
    assert_eq!(g.oblivion_scripts.actor_class_overrides.get(&npc), Some(&other_class));
    let mut get_cls_ctx = test_ctx(obl::OP_GET_IS_CLASS);
    get_cls_ctx.on = Some(npc);
    assert_eq!(g.call_function(&get_cls_ctx, &[ArgValue::Value(Value::Ref(other_class.0))]), Value::Num(1.0));
    assert_eq!(g.call_function(&test_ctx(obl::OP_GET_PC_IS_CLASS), &[ArgValue::Value(Value::Ref(other_class.0))]), Value::Num(0.0));

    // 0x10AB IsPlayerInJail & 0x116D GetPlayerInSEWorld
    assert_eq!(g.call_function(&test_ctx(obl::OP_IS_PLAYER_IN_JAIL), &[]), Value::Num(0.0));
    g.oblivion_scripts.player_in_jail = true;
    assert!(eval_one(&mut g, cond(obl::CTDA_IS_PLAYER_IN_JAIL, vec![], Cmp::Eq, 1.0), "jail"));
    let _ = g.call_function(&test_ctx(obl::OP_SET_PLAYER_IN_SE_WORLD), &[ArgValue::Value(Value::Num(1.0))]);
    assert_eq!(g.call_function(&test_ctx(obl::OP_GET_PLAYER_IN_SE_WORLD), &[]), Value::Num(1.0));
    assert!(eval_one(&mut g, cond(obl::CTDA_GET_PLAYER_IN_SE_WORLD, vec![], Cmp::Eq, 1.0), "seworld"));

    // Remaining CTDA conditions: 39 GetDisease, 103 IsShieldOut, 104 IsYielding, 225 GetBribeAmount,
    // 305 GetInvestmentGold, 315 GetLastPersuasion, 318 IsContinuingPackagePCNear, 323 GetServiceRefusal.
    assert!(!eval_one(&mut g, cond(obl::CTDA_GET_DISEASE, vec![], Cmp::Eq, 1.0), "healthy"));
    g.oblivion_scripts.diseased_actors.insert(FormId::PLAYER_REF);
    assert!(eval_one(&mut g, cond(obl::CTDA_GET_DISEASE, vec![], Cmp::Eq, 1.0), "diseased"));
    assert_eq!(g.call_function(&test_ctx(obl::OP_IS_SHIELD_OUT), &[]), Value::Num(0.0));
    assert_eq!(g.call_function(&test_ctx(obl::OP_IS_YIELDING), &[]), Value::Num(0.0));
    assert_eq!(g.call_function(&test_ctx(obl::OP_IS_CONTINUING_PACKAGE_PC_NEAR), &[]), Value::Num(0.0));

    let _ = g.call_function(&test_ctx(obl::OP_SET_INVESTMENT_GOLD), &[ArgValue::Value(Value::Num(500.0))]);
    assert!(eval_one(&mut g, cond(obl::CTDA_GET_INVESTMENT_GOLD, vec![], Cmp::Eq, 500.0), "invest"));
    g.oblivion_scripts.last_bribe_amount = 10;
    assert!(eval_one(&mut g, cond(obl::CTDA_GET_BRIBE_AMOUNT, vec![], Cmp::Le, 10.0), "bribe"));
    g.oblivion_scripts.last_persuasion_delta = -3;
    assert!(eval_one(&mut g, cond(obl::CTDA_GET_LAST_PERSUASION, vec![], Cmp::Lt, 0.0), "persuasion"));
    g.oblivion_scripts.service_refusal_reason = 2;
    assert!(eval_one(&mut g, cond(obl::CTDA_GET_SERVICE_REFUSAL, vec![], Cmp::Eq, 2.0), "refusal"));

    // GameSnapshot JSON round-trip preserves OblivionScriptState.
    g.oblivion_scripts.closed_gates.insert(FormId(0x0003_C099));
    let json = serde_json::to_vec(&g.checked_snapshot().expect("snapshot")).expect("serialize");
    let snap: fnv_game::game::GameSnapshot = serde_json::from_slice(&json).expect("deserialize");
    let restored_world = World::new(&forms, &refs, SimConfig::default());
    let g2 = Game::restore(&data, restored_world, GameConfig::default(), &snap).expect("restore");
    assert!(g2.oblivion_scripts.closed_gates.contains(&FormId(0x0003_C099)));
    assert_eq!(g2.oblivion_scripts.faction_steal.get(&faction), Some(&1));
    assert_eq!(g2.oblivion_scripts.actor_class_overrides.get(&npc), Some(&other_class));
    assert_eq!(g2.oblivion_scripts.investment_gold, 500);
    assert!(g2.oblivion_scripts.in_se_world);
    assert!(g2.oblivion_scripts.player_in_jail);
    assert!(g2.oblivion_scripts.diseased_actors.contains(&FormId::PLAYER_REF));
    assert!(g2.oblivion_scripts.known_crimes.contains(&(2, FormId::PLAYER_REF, victim)));
}

#[test]
fn fnv_mode_keeps_w3_3_collisions_unmodified() {
    let (data, forms, refs) = synthetic_game_data(false);
    assert!(!data.is_oblivion());
    for (code, name) in [
        (0x1068, "CreateDetectionEvent"),
        (0x10AB, "IgnoreCrime"),
        (0x10C5, "GetPCEnemyOfFaction"),
        (0x116D, "IsChild"),
    ] {
        assert_eq!(data.table.get(code).unwrap().name, name, "FNV opcode 0x{code:04X} was modified!");
    }
    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = Game::new(&data, world, GameConfig::default());
    let _ = g.call_function(&test_ctx(0x10C5), &[ArgValue::Value(Value::Ref(0x1234))]);
    let _ = g.call_function(&test_ctx(0x10AB), &[]);
    let _ = g.call_function(&test_ctx(0x116D), &[]);
    let _ = g.call_function(&test_ctx(0x10F0), &[ArgValue::Value(Value::Ref(0x5678))]);
    assert!(g.oblivion_scripts.is_empty(), "FNV mode must not mutate OblivionScriptState!");
}

fn check_scripted_menu(opcode: u16, request: &str) {
    let (data, forms, refs) = synthetic_game_data(true);
    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = Game::new(&data, world, GameConfig::default());
    g.call_function(&test_ctx(opcode), &[]);
    assert!(g.in_menu(), "{request} did not pause GameMode");
    assert_eq!(g.oblivion_scripts.menu_requests, [request]);
    assert!(g.close_menu().is_some());
    assert!(!g.in_menu());
}

#[test]
fn scripted_chargen_race() {
    check_scripted_menu(0x10da, "RaceMenu");
}

#[test]
fn scripted_chargen_class() {
    assert_eq!(fnv_game::game::menus::OBL_CLASS, 0xE002);
    check_scripted_menu(obl::OP_SHOW_CLASS_MENU, "ClassMenu");
}

#[test]
fn scripted_chargen_birthsign() {
    assert_eq!(fnv_game::game::menus::OBL_BIRTHSIGN, 0xE003);
    check_scripted_menu(obl::OP_SHOW_BIRTHSIGN_MENU, "BirthsignMenu");
}

#[test]
fn scripted_chargen_choices_require_a_reply_and_consume_it_once() {
    let (data, forms, refs) = synthetic_game_data(true);
    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = Game::new(&data, world, GameConfig::default());
    let args = [
        ArgValue::Str("Choose a prism".into()),
        ArgValue::Vars(vec![]),
        ArgValue::Str("Quartz".into()),
        ArgValue::Str("Jade".into()),
    ];
    let poll = test_ctx(0x101f);
    for answer in [0, 1] {
        g.call_function(&test_ctx(obl::OP_MESSAGE_BOX), &args);
        assert!(g.front_box_state().is_some_and(|b| b.waiting()));
        assert_eq!(g.call_function(&poll, &[]), Value::Num(-1.0));
        assert_eq!(g.close_menu(), None);
        assert!(g.front_box_state().is_some_and(|b| b.waiting()));
        g.set_front_box_button(answer).unwrap();
        let _ = g.set_front_box_button(1 - answer);
        assert!(g.close_menu().is_some());
        assert_eq!(g.call_function(&poll, &[]), Value::Num(answer as f64));
        assert_eq!(g.call_function(&poll, &[]), Value::Num(-1.0));
    }
}

#[test]
fn disposition_uses_the_listener_only_for_an_omitted_tes4_operand() {
    for tes4 in [true, false] {
        let (data, forms, refs) = synthetic_game_data(tes4);
        let mut game = Game::new(&data, World::new(&forms, &refs, Default::default()), Default::default());
        let speaker = FormId(8461);
        let listener = FormId(8462);
        let other = FormId(8463);
        let saved = &mut game.extra.entry(speaker).or_default().dispositions;
        saved.insert(listener, 71.);
        saved.insert(other, 27.);
        let mut check = |arg: Option<FormId>, target, expected| {
            let c = Condition {
                cmp: Cmp::Eq, or: false, run_on: RunOn::Subject, function: 76,
                params: arg.into_iter().map(|id| ArgValue::Value(Value::Ref(id.0))).collect(),
                rhs: Operand::Value(expected),
            };
            game.conditions_pass(&[c], Some(speaker), target, "listener")
        };
        assert!(check(Some(other), Some(listener), 27.));
        for arg in [None, Some(FormId(0))] {
            assert_eq!(check(arg, Some(listener), 71.), tes4);
            assert!(!check(arg, None, 71.));
        }
    }
}

#[test]
fn tes4_message_formatting_leaves_choice_labels_alone() {
    let (data, forms, refs) = synthetic_game_data(true);
    let mut game = Game::new(&data, World::new(&forms, &refs, Default::default()), Default::default());
    for opcode in [obl::OP_MESSAGE, obl::OP_MESSAGE_BOX] {
        game.call_function(&test_ctx(opcode), &[
            ArgValue::Str("Indice %.2f".into()),
            ArgValue::Vars(vec![Value::Num(2.75)]),
            ArgValue::Str("A %".into()),
            ArgValue::Str("B".into()),
        ]);
        let message = game.oblivion_scripts.messages.last().unwrap();
        assert_eq!(message.text, "Indice 2.75");
        if message.is_box {
            assert_eq!(message.buttons, ["A %", "B"]);
        }
    }
}
