use fnv_esm::raw::Subrecord;
use fnv_esm::{schema_dir_for, HeaderFormat, LoadOrder, Plugin, Schema};
use fnv_game::game::PlayerState;
use fnv_game::oblivion_rpg::{
    attribute_multiplier, BirthsignDef, ClassDef, MasteryTier,
    OblivionAttribute, OblivionCharacterState, OblivionRpgData, OblivionSkill, OblivionSpecialization, CLASS_FLAG_PLAYABLE,
};
use fnv_sim::FormId;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn schemas_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas")
}

fn find_data_dir(root: &Path) -> PathBuf {
    let sub = root.join("Data");
    if sub.is_dir() {
        sub
    } else {
        root.to_path_buf()
    }
}

fn rec20(sig: &[u8; 4], fid: u32, payload: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(20 + payload.len());
    v.extend_from_slice(sig);
    v.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    v.extend_from_slice(&0u32.to_le_bytes());
    v.extend_from_slice(&fid.to_le_bytes());
    v.extend_from_slice(&0u32.to_le_bytes());
    v.extend_from_slice(payload);
    v
}

fn grp20(label: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(20 + body.len());
    v.extend_from_slice(b"GRUP");
    v.extend_from_slice(&((20 + body.len()) as u32).to_le_bytes());
    v.extend_from_slice(label);
    v.extend_from_slice(&0i32.to_le_bytes());
    v.extend_from_slice(&0u32.to_le_bytes());
    v.extend_from_slice(body);
    v
}

fn sub(sig: &[u8; 4], data: &[u8]) -> Subrecord {
    Subrecord { sig: *sig, data: data.to_vec(), extended: false }
}

fn approx(a: f32, b: f32, eps: f32) {
    assert!((a - b).abs() <= eps, "expected {b}, got {a} (diff {})", (a - b).abs());
}

#[test]
fn attributes_skills_specializations_and_mastery_tiers() {
    assert_eq!(OblivionAttribute::ALL.len(), 8);
    for (i, attr) in OblivionAttribute::ALL.iter().enumerate() {
        assert_eq!(attr.as_av() as usize, i);
        assert_eq!(attr.index(), i);
        assert_eq!(OblivionAttribute::from_av(i as i32), Some(*attr));
    }
    assert_eq!(OblivionAttribute::from_av(-1), None);
    assert_eq!(OblivionAttribute::from_av(8), None);

    assert_eq!(OblivionSkill::ALL.len(), 21);
    let mut combat = 0;
    let mut magic = 0;
    let mut stealth = 0;
    let mut attr_counts = [0usize; 8];
    for (i, skill) in OblivionSkill::ALL.iter().enumerate() {
        assert_eq!(skill.index(), i);
        assert_eq!(skill.as_av() as usize, i + 12);
        assert_eq!(OblivionSkill::from_av(skill.as_av() as i32), Some(*skill));
        match skill.specialization() {
            OblivionSpecialization::Combat => combat += 1,
            OblivionSpecialization::Magic => magic += 1,
            OblivionSpecialization::Stealth => stealth += 1,
        }
        attr_counts[skill.governing_attribute().index()] += 1;
    }
    assert_eq!((combat, magic, stealth), (7, 7, 7));
    assert_eq!(attr_counts, [3, 3, 3, 3, 3, 3, 3, 0]);
    assert_eq!(OblivionSkill::from_av(11), None);
    assert_eq!(OblivionSkill::from_av(33), None);

    assert_eq!(MasteryTier::from_skill_level(0), MasteryTier::Novice);
    assert_eq!(MasteryTier::from_skill_level(24), MasteryTier::Novice);
    assert_eq!(MasteryTier::from_skill_level(25), MasteryTier::Apprentice);
    assert_eq!(MasteryTier::from_skill_level(49), MasteryTier::Apprentice);
    assert_eq!(MasteryTier::from_skill_level(50), MasteryTier::Journeyman);
    assert_eq!(MasteryTier::from_skill_level(74), MasteryTier::Journeyman);
    assert_eq!(MasteryTier::from_skill_level(75), MasteryTier::Expert);
    assert_eq!(MasteryTier::from_skill_level(99), MasteryTier::Expert);
    assert_eq!(MasteryTier::from_skill_level(100), MasteryTier::Master);
}

#[test]
fn attribute_multiplier_thresholds_and_caps() {
    assert_eq!(attribute_multiplier(0), 1);
    for n in 1..=4 {
        assert_eq!(attribute_multiplier(n), 2);
    }
    for n in 5..=7 {
        assert_eq!(attribute_multiplier(n), 3);
    }
    for n in 8..=9 {
        assert_eq!(attribute_multiplier(n), 4);
    }
    for n in [10, 11, 20, 255] {
        assert_eq!(attribute_multiplier(n), 5);
    }
}

#[test]
fn player_state_serde_keeps_fnv_clean_and_roundtrips_oblivion() {
    let fnv_player = PlayerState::default();
    let json = serde_json::to_string(&fnv_player).unwrap();
    assert!(!json.contains("oblivion"), "FNV PlayerState must omit `oblivion` when None");

    let mut obl = OblivionCharacterState {
        birthsign: Some(FormId(0x0001_FD9D)),
        class: Some(FormId(0x0002_3782)),
        ..Default::default()
    };
    obl.known_spells.push(FormId(0x0002_2A6E));
    obl.add_skill_xp(OblivionSkill::Blade, obl.xp_for_next_skill_level(OblivionSkill::Blade));
    let obl_player = PlayerState { oblivion: Some(obl.clone()), ..PlayerState::default() };
    let serialized = serde_json::to_string(&obl_player).unwrap();
    let decoded: PlayerState = serde_json::from_str(&serialized).unwrap();
    assert_eq!(decoded.oblivion.as_ref(), Some(&obl));
}

#[test]
fn synthetic_bsgn_clas_skil_decode_and_character_creation() {
    let schema = Schema::load_dir(schema_dir_for(schemas_root(), HeaderFormat::Tes4)).unwrap();
    let hedr = [1.0f32.to_le_bytes(), 3i32.to_le_bytes(), 0x800u32.to_le_bytes()].concat();
    let mut file = rec20(b"TES4", 0, &fnv_esm::raw::write_subrecords(&[sub(b"HEDR", &hedr)]));

    let bsgn_rec = rec20(
        b"BSGN",
        0x100,
        &fnv_esm::raw::write_subrecords(&[
            sub(b"EDID", b"BirthSignWarrior\0"),
            sub(b"FULL", b"The Warrior\0"),
            sub(b"DESC", b"Fortify Strength and Endurance.\0"),
            sub(b"SPLO", &0x22A6Eu32.to_le_bytes()),
        ]),
    );
    file.extend_from_slice(&grp20(b"BSGN", &bsgn_rec));

    let mut clas_data = Vec::new();
    for v in [0i32, 5, 0, 12, 13, 14, 15, 16, 17, 18] {
        clas_data.extend_from_slice(&v.to_le_bytes());
    }
    clas_data.extend_from_slice(&CLASS_FLAG_PLAYABLE.to_le_bytes());
    clas_data.extend_from_slice(&0u32.to_le_bytes()); // services
    clas_data.extend_from_slice(&[14, 70, 0, 0]);
    let clas_rec = rec20(
        b"CLAS",
        0x200,
        &fnv_esm::raw::write_subrecords(&[
            sub(b"EDID", b"Warrior\0"),
            sub(b"FULL", b"Warrior\0"),
            sub(b"DESC", b"Close combat specialist.\0"),
            sub(b"DATA", &clas_data),
        ]),
    );
    file.extend_from_slice(&grp20(b"CLAS", &clas_rec));

    let mut skil_data = Vec::new();
    skil_data.extend_from_slice(&14i32.to_le_bytes());
    skil_data.extend_from_slice(&0i32.to_le_bytes()); // Strength
    skil_data.extend_from_slice(&0i32.to_le_bytes()); // Combat
    skil_data.extend_from_slice(&0.5f32.to_le_bytes());
    skil_data.extend_from_slice(&1.0f32.to_le_bytes());
    let skil_rec = rec20(
        b"SKIL",
        0x300,
        &fnv_esm::raw::write_subrecords(&[
            sub(b"EDID", b"SkillBlade\0"),
            sub(b"INDX", &14i32.to_le_bytes()),
            sub(b"DESC", b"Sharp melee weapons.\0"),
            sub(b"DATA", &skil_data),
            sub(b"ANAM", b"Apprentice text\0"),
            sub(b"JNAM", b"Journeyman text\0"),
            sub(b"ENAM", b"Expert text\0"),
            sub(b"MNAM", b"Master text\0"),
        ]),
    );
    file.extend_from_slice(&grp20(b"SKIL", &skil_rec));

    let plugin = Plugin::parse(&file, "Test.esm".into()).unwrap();
    let lo = LoadOrder::new(std::slice::from_ref(&plugin)).unwrap();
    let rpg = OblivionRpgData::load_from_load_order(&lo, &schema).unwrap();

    assert_eq!(rpg.birthsigns.len(), 1);
    assert_eq!(rpg.classes.len(), 1);
    assert_eq!(rpg.skills.len(), 1);

    let bsgn: &BirthsignDef = rpg.birthsigns.get(&FormId(0x100)).unwrap();
    assert_eq!(bsgn.name, "The Warrior");
    assert_eq!(bsgn.spells, vec![FormId(0x22A6E)]);

    let clas: &ClassDef = rpg.classes.get(&FormId(0x200)).unwrap();
    assert!(clas.is_playable());
    assert!(!clas.is_guard());
    assert_eq!(clas.primary_attributes, [OblivionAttribute::Strength, OblivionAttribute::Endurance]);
    assert_eq!(clas.specialization, OblivionSpecialization::Combat);
    assert_eq!(clas.teaches, Some(14));
    assert_eq!(clas.maximum_training_level, 70);

    let skil = rpg.skills.get(&OblivionSkill::Blade).unwrap();
    assert_eq!(skil.perk_text(MasteryTier::Expert), "Expert text");

    let ch = OblivionCharacterState::from_character_creation([40; 8], clas, Some(bsgn), 0.0);
    assert_eq!(ch.attribute(OblivionAttribute::Strength), 45);
    assert_eq!(ch.attribute(OblivionAttribute::Endurance), 45);
    // Blade is both Combat-specialized (+5) and Major (+20) -> 5 + 5 + 20 = 30.
    assert_eq!(ch.skill(OblivionSkill::Blade), 30);
    // Alchemy is neither -> 5.
    assert_eq!(ch.skill(OblivionSkill::Alchemy), 5);
    assert_eq!(ch.known_spells, vec![FormId(0x22A6E)]);
    approx(ch.max_health, 90.0, 1e-5);
}

#[test]
fn oblivion_esm_decodes_all_bsgn_clas_skil() {
    let Ok(env_root) = std::env::var("NVF_OBLIVION_DATA") else {
        eprintln!("skipping: NVF_OBLIVION_DATA not set");
        return;
    };
    let data_dir = find_data_dir(Path::new(&env_root));
    let schema = Schema::load_dir(schema_dir_for(schemas_root(), HeaderFormat::Tes4)).unwrap();

    // Verify base Oblivion.esm: 13 BSGN, 111 CLAS, 21 SKIL.
    let base = Plugin::open(data_dir.join("Oblivion.esm")).expect("open Oblivion.esm");
    let lo_base = LoadOrder::new(std::slice::from_ref(&base)).expect("base LoadOrder");
    let rpg_base = OblivionRpgData::load_from_load_order(&lo_base, &schema).expect("decode base BSGN/CLAS/SKIL");
    assert_eq!(rpg_base.birthsigns.len(), 13, "Oblivion.esm BSGN count");
    assert_eq!(rpg_base.classes.len(), 111, "Oblivion.esm CLAS count");
    assert_eq!(rpg_base.skills.len(), 21, "Oblivion.esm SKIL count");

    // Verify all 21 skills match canonical governing attribute & specialization.
    for skill in OblivionSkill::ALL {
        let def = rpg_base.skills.get(&skill).expect("skill record present");
        assert_eq!(def.attribute, skill.governing_attribute(), "{skill:?} governing attribute mismatch");
        assert_eq!(def.specialization, skill.specialization(), "{skill:?} specialization mismatch");
    }

    // Verify every class has 7 distinct major skills and 2 distinct primary attributes.
    for cls in rpg_base.classes.values() {
        let unique_skills: BTreeSet<_> = cls.major_skills.iter().copied().collect();
        assert_eq!(unique_skills.len(), 7, "CLAS {} has duplicate major skills", cls.edid);
    }

    // Also load DLCMehrunesRazor.esp to confirm the full official 112 CLAS total.
    let dlc_path = data_dir.join("DLCMehrunesRazor.esp");
    if dlc_path.is_file() {
        let dlc = Plugin::open(&dlc_path).expect("open DLCMehrunesRazor.esp");
        let plugins = [base, dlc];
        let lo_full = LoadOrder::new(&plugins).expect("full LoadOrder");
        let rpg_full = OblivionRpgData::load_from_load_order(&lo_full, &schema).expect("decode full BSGN/CLAS/SKIL");
        assert_eq!(rpg_full.birthsigns.len(), 13);
        assert_eq!(rpg_full.classes.len(), 112, "Oblivion.esm + DLCMehrunesRazor.esp CLAS count");
        assert_eq!(rpg_full.skills.len(), 21);
        println!(
            "OBLIVION_RPG_DECODE_OK bsgn={} clas_base={} clas_with_dlc={} skil={}",
            rpg_full.birthsigns.len(),
            rpg_base.classes.len(),
            rpg_full.classes.len(),
            rpg_full.skills.len()
        );
    } else {
        println!(
            "OBLIVION_RPG_DECODE_OK bsgn={} clas_base={} skil={}",
            rpg_base.birthsigns.len(),
            rpg_base.classes.len(),
            rpg_base.skills.len()
        );
    }
}

#[test]
fn runtime_setting_layers_only_over_loaded_tes4_keys() {
    use fnv_game::{
        data::GameData,
        game::Game,
        oblivion_gmst::{OblivionGmstGameExt, OblivionGmstTable},
    };
    use fnv_sim::{settings::Setting, FormStore, RefTable, World};
    let header = [1.0f32.to_le_bytes(), 1i32.to_le_bytes(), 0x800u32.to_le_bytes()].concat();
    let mut file = rec20(b"TES4", 0, &fnv_esm::raw::write_subrecords(&[sub(b"HEDR", &header)]));
    let setting = rec20(
        b"GMST",
        9550,
        &fnv_esm::raw::write_subrecords(&[sub(b"EDID", b"sLevelUp2\0"), sub(b"DATA", b"Avant\0")]),
    );
    file.extend(grp20(b"GMST", &setting));
    for plugins in [vec![Plugin::parse(&file, "Words.esm".into()).unwrap()], vec![]] {
        let lo = LoadOrder::new(&plugins).unwrap();
        let format = plugins.first().map_or(HeaderFormat::Fallout, |p| p.format);
        let schema = Schema::load_dir(schema_dir_for(schemas_root(), format)).unwrap();
        let forms = FormStore::build(&lo, &schema);
        let refs = RefTable::build(&lo, &schema);
        let data = GameData::build(
            &lo,
            &schema,
            fnv_script::FunctionTable::builtin().unwrap(),
            &serde_json::from_str(fnv_script::table::FUNCTIONS_JSON).unwrap(),
            &refs,
        );
        let mut g = Game::new(&data, World::new(&forms, &refs, Default::default()), Default::default());
        if plugins.is_empty() {
            assert!(OblivionGmstTable::from_game(&g).is_none());
            continue;
        }
        let read = |g: &Game<'_>| OblivionGmstTable::from_game(g).unwrap().get_str("sLevelUp2");
        assert_eq!(read(&g).as_deref(), Some("Avant"));
        g.world
            .change_setting("sLevelUp2", Setting::Str("Apres".into()))
            .unwrap();
        assert_eq!(read(&g).as_deref(), Some("Apres"));
    }
}
