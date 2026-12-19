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

    let mage = FormId(0x0001_FD93);
    let warrior = FormId(0x0001_FD9D);
    let acrobat = FormId(0x0002_37A8);
    let barbarian = FormId(0x0002_3788);
    let obl_state = OblivionCharacterState {
        birthsign: Some(mage),
        class: Some(acrobat),
        specialization: OblivionSpecialization::Stealth,
        ..Default::default()
    };
    g.player.oblivion = Some(obl_state);

    // 0x1000 MessageBox records text + buttons & queues GetButtonPressed == 0 once.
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
    assert_eq!(g.call_function(&test_ctx(0x101F), &[]), Value::Num(0.0), "first GetButtonPressed returns 0");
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
    assert!(eval_one(&mut g, cond(obl::CTDA_GET_IS_BIRTHSIGN, vec![ArgValue::Value(Value::Ref(mage.0))]), "t"));
    assert!(!eval_one(&mut g, cond(obl::CTDA_GET_IS_BIRTHSIGN, vec![ArgValue::Value(Value::Ref(warrior.0))]), "t"));
    assert!(eval_one(&mut g, cond(obl::CTDA_GET_IS_CLASS, vec![ArgValue::Value(Value::Ref(acrobat.0))]), "t"));
    assert!(!eval_one(&mut g, cond(obl::CTDA_GET_IS_CLASS, vec![ArgValue::Value(Value::Ref(barbarian.0))]), "t"));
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
        birthsign: Some(FormId(0x0001_FD93)),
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
        params: vec![ArgValue::Value(Value::Ref(0x0001_FD93))],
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

    let chargen_quest = FormId(0x0002_466E);
    let chargen_script = FormId(0x0002_480B);
    assert!(data.quests.contains_key(&chargen_quest), "CharacterGen quest present");
    assert!(data.scripts.contains_key(&chargen_script), "CharGenQuest script present");

    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = Game::new(&data, world, GameConfig::default());
    let obl_state = OblivionCharacterState {
        birthsign: Some(FormId(0x0001_FD93)), // The Mage
        class: Some(FormId(0x0002_37A8)),     // Acrobat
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
    assert!(matched_224 >= 1, "Mage birthsign INFO condition must pass");
    assert!(matched_228 >= 1, "Acrobat class INFO condition must pass");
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
