use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn oblivion_data_dir() -> Option<PathBuf> {
    let p = std::env::var("NVF_OBLIVION_DATA").ok()?;
    let pb = PathBuf::from(p);
    if pb.join("Oblivion.esm").is_file() {
        Some(pb)
    } else if pb.join("Data").join("Oblivion.esm").is_file() {
        Some(pb.join("Data"))
    } else {
        None
    }
}

fn open_oblivion_vfs(data: &Path) -> fnv_vfs::Vfs {
    let bsas: Vec<String> = [
        "Oblivion - Meshes.bsa",
        "Oblivion - Misc.bsa",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    fnv_vfs::Vfs::open(data, &bsas).expect("open Oblivion VFS")
}

#[test]
fn installed_race_only_head_and_hair_morphs() {
    let Some(data) = oblivion_data_dir() else { return };
    let vfs = open_oblivion_vfs(&data);
    let nif_schema = fnv_nif::Schema::load_dir(&repo_root().join("schemas/nif")).expect("nif schema");
    let esm_schema = fnv_esm::Schema::load_dir(repo_root().join("schemas/oblivion")).expect("esm schema");
    let esm_bytes = std::fs::read(data.join("Oblivion.esm")).expect("read Oblivion.esm");
    let plugin = fnv_esm::Plugin::parse(&esm_bytes, "Oblivion.esm".to_string()).expect("parse Oblivion.esm");
    let plugins = [plugin];
    let lo = fnv_esm::LoadOrder::new(&plugins).expect("lo");
    let forms = fnv_actor::records::ActorForms::build(&lo, &esm_schema);
    let kh_id = forms
        .races
        .iter()
        .find(|(_, r)| r.edid.as_deref() == Some("Khajiit"))
        .map(|(id, _)| *id)
        .expect("Khajiit race");
    let kh_race_fg = forms.races[&kh_id].facegen[0].as_ref().expect("Khajiit RACE.FGGS");
    let doubled_sym = fnv_actor::facegen::add_coefficients(&kh_race_fg.fggs, &kh_race_fg.fggs);

    let load_verts_and_egm = |nif_path: &str, egm_path: &str| -> (Vec<[f32; 3]>, fnv_actor::facegen::Egm) {
        let nb = vfs.read(nif_path).expect("nif exists").expect("read nif");
        let nf = fnv_nif::NifFile::parse(&nb, Some(&nif_schema)).expect("parse nif");
        let dec = fnv_nif::scene::Decoded::new(&nf, &nb, &nif_schema);
        let objs = fnv_nif::scene::scene_objects(&nf, &dec);
        let verts = objs
            .iter()
            .filter(|o| !o.is_node)
            .find_map(|o| {
                let s = dec.blocks[o.block].as_ref().ok()?;
                let d = s.block_ref("data").and_then(|r| dec.get(r))?;
                let md = fnv_nif::scene::mesh_data(d);
                (!md.positions.is_empty()).then_some(md.positions)
            })
            .expect("mesh positions");
        let eb = vfs.read(egm_path).expect("egm exists").expect("read egm");
        let egm = fnv_actor::facegen::Egm::parse(&eb).expect("parse egm");
        (verts, egm)
    };
    let bbox = |pts: &[[f32; 3]]| -> ([f32; 3], [f32; 3]) {
        let (mut mn, mut mx) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for p in pts {
            for k in 0..3 {
                mn[k] = mn[k].min(p[k]);
                mx[k] = mx[k].max(p[k]);
            }
        }
        (mn, mx)
    };

    let (head_base, head_egm) = load_verts_and_egm(
        r"meshes\characters\khajiit\headkhajiit.nif",
        r"meshes\characters\khajiit\headkhajiit.egm",
    );
    let (braid_base, braid_egm) = load_verts_and_egm(
        r"meshes\characters\hair\khajiitbraid.nif",
        r"meshes\characters\hair\khajiitbraid.egm",
    );

    let mut head_fixed = head_base.clone();
    head_egm.apply(&mut head_fixed, &kh_race_fg.fggs, &kh_race_fg.fgga);
    let mut head_broken = head_base;
    head_egm.apply(&mut head_broken, &doubled_sym, &[]);

    let mut braid_fixed = braid_base;
    braid_egm.apply(&mut braid_fixed, &kh_race_fg.fggs, &kh_race_fg.fgga);

    let (hmn, hmx) = bbox(&head_fixed);
    let (_, bmx_broken) = bbox(&head_broken);
    let (bmn, bmx) = bbox(&braid_fixed);

    let x_span = hmx[0] - hmn[0];
    let y_span = hmx[1] - hmn[1];
    let aspect_yx = y_span / x_span.max(1e-3);
    assert!(
        hmx[1] < 13.6 && hmx[1] < bmx_broken[1] - 1.2,
        "fixed Khajiit snout Y_max ({:.2}) must stay sane and well below 2x-race baseline ({:.2})",
        hmx[1],
        bmx_broken[1]
    );
    assert!(aspect_yx < 1.56, "Khajiit head Y/X aspect ratio ({aspect_yx:.2}) must not be elongated");
    assert!(
        bmx[0] > hmx[0] + 1.0 && bmn[0] < hmn[0] - 1.0,
        "KhajiitBraid outer X [{:.2}, {:.2}] must clear skull side X [{:.2}, {:.2}]",
        bmn[0],
        bmx[0],
        hmn[0],
        hmx[0]
    );
}

#[test]
fn racemenu_apply_live_appearance_stores_own_delta_only_and_cancel_restores_look() {
    use fnv_actor::creator::{AuthoredFace, Catalogue, Creator, RaceChoice};
    use fnv_actor::records::FaceGen;
    use fnv_game::oblivion_chargen::OblivionMenuKind;
    use fnv_sim::FormId;
    use nvf_play::chargen::{OblivionChargenMenu, OblivionRaceEntry};
    use nvf_play::creator::CreatorData;
    use std::sync::Arc;

    let lo = fnv_esm::LoadOrder::new(&[]).expect("empty lo");
    let schemas = repo_root().join("schemas");
    let schema = fnv_esm::Schema::load_dir(schemas.join("oblivion")).expect("esm schema");
    let functions = schemas.join("script/functions.json");
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&functions).expect("read functions")).expect("json");
    let forms = fnv_sim::FormStore::default();
    let refs = fnv_sim::RefTable::default();
    let mut data = fnv_game::GameData::build(
        &lo,
        &schema,
        fnv_script::FunctionTable::load(&functions).expect("fn table"),
        &json,
        &refs,
    );
    data.header_format = fnv_esm::raw::HeaderFormat::Tes4;
    let world = fnv_sim::World::new(&forms, &refs, fnv_sim::SimConfig::default());
    let mut game = fnv_game::Game::new(&data, world, fnv_game::GameConfig::default());

    let race_id = FormId(0x0000_0901);
    let mut race_fg = FaceGen { fggs: vec![0.0; 50], fgga: vec![0.0; 30], fgts: vec![0.0; 50] };
    race_fg.fggs[0] = 4.0;
    race_fg.fgts[0] = 3.0;

    let mut male_own = FaceGen { fggs: vec![0.0; 50], fgga: vec![0.0; 30], fgts: vec![0.0; 50] };
    male_own.fggs[0] = -0.5;
    male_own.fgts[0] = -0.25;
    let mut female_own = FaceGen { fggs: vec![0.0; 50], fgga: vec![0.0; 30], fgts: vec![0.0; 50] };
    female_own.fggs[0] = 0.75;
    female_own.fgts[0] = 0.5;

    let catalogue = Catalogue {
        races: vec![RaceChoice {
            id: race_id,
            name: "Synthetic".into(),
            edid: "Synthetic".into(),
            hairs: [Vec::new(), Vec::new()],
            eyes: [Vec::new(), Vec::new()],
            default_hair: [None, None],
            older: None,
            facegen: [Some(race_fg.clone()), Some(race_fg.clone())],
        }],
        faces: vec![
            AuthoredFace {
                npc: FormId(0x2001),
                preset: false,
                name: None,
                race: race_id,
                female: false,
                facegen: male_own.clone(),
                hair: None,
                hair_color: None,
                eyes: None,
                head_parts: Vec::new(),
            },
            AuthoredFace {
                npc: FormId(0x2002),
                preset: false,
                name: None,
                race: race_id,
                female: true,
                facegen: female_own.clone(),
                hair: None,
                hair_color: None,
                eyes: None,
                head_parts: Vec::new(),
            },
        ],
        ..Default::default()
    };
    let creator = CreatorData(Arc::new(Creator {
        catalogue,
        sliders: [Vec::new(), Vec::new()],
        gender: None,
        ctl_problem: None,
        player: None,
    }));

    let orig_look = fnv_game::chargen::Look {
        race: FormId(0x0000_0900),
        female: false,
        hair: None,
        hair_color: None,
        eyes: None,
        head_parts: Vec::new(),
        fggs: vec![0.1; 50],
        fgga: vec![0.0; 30],
        fgts: vec![0.2; 50],
    };
    game.player.look = Some(orig_look.clone());
    game.player.name = Some("Initial".into());

    let mut menu = OblivionChargenMenu::open(OblivionMenuKind::RaceMenu, &game);
    menu.races.push(OblivionRaceEntry {
        form_id: race_id,
        name: "Synthetic".into(),
        base_attributes: [40; 8],
        magicka_bonus: 0.0,
    });
    menu.selected_race = 0;

    // Male -> Female -> Male toggle must store ONLY own delta (never adding race_fg=4.0!)
    // and never drift across repeated toggles.
    menu.female = false;
    menu.apply_live_appearance(&mut game, Some(&creator));
    let m1 = game.player.look.as_ref().expect("male look").clone();
    assert!((m1.fggs[0] - (-0.5)).abs() < 1e-6, "male look must hold own delta, not race+own: {}", m1.fggs[0]);
    assert!((m1.fgts[0] - (-0.25)).abs() < 1e-6);

    menu.female = true;
    menu.apply_live_appearance(&mut game, Some(&creator));
    let f1 = game.player.look.as_ref().expect("female look").clone();
    assert!((f1.fggs[0] - 0.75).abs() < 1e-6);
    assert!((f1.fgts[0] - 0.5).abs() < 1e-6);

    menu.female = false;
    menu.apply_live_appearance(&mut game, Some(&creator));
    let m2 = game.player.look.as_ref().expect("male look 2").clone();
    assert_eq!(m1.fggs, m2.fggs, "repeated toggles must not drift");
    assert_eq!(m1.fgts, m2.fgts);

    // Cancel restores the original pre-menu look and name.
    menu.player_name = "Changed".into();
    menu.cancel(&mut game);
    assert_eq!(game.player.look.as_ref(), Some(&orig_look));
    assert_eq!(game.player.name.as_deref(), Some("Initial"));
}

#[test]
fn weapon_mount_pair_respects_explicit_presence_and_missing_bones() {
    use nvf_assets::actor::weapon_mount_pair;

    let bones = ["SideWeapon", "Weapon", "Bip01 R Hand"];
    let has = |n: &str| bones.contains(&n);

    // 1. Deliberately identical explicit authored parents are preserved untouched.
    assert_eq!(
        weapon_mount_pair(true, "Bip01 R Hand".into(), "Bip01 R Hand".into(), true, true, has, || {
            panic!("must not call fallback when both sides are explicit")
        }),
        ("Bip01 R Hand".into(), "Bip01 R Hand".into())
    );

    // 2. Missing holster key fills from fallback on Oblivion while keeping explicit drawn key.
    assert_eq!(
        weapon_mount_pair(true, "Weapon".into(), "Weapon".into(), false, true, has, || {
            Some((Some("SideWeapon"), Some("Bip01 R Hand")))
        }),
        ("SideWeapon".into(), "Weapon".into())
    );

    // 3. FNV/FO3 gate leaves missing keys untouched.
    assert_eq!(
        weapon_mount_pair(false, "Weapon".into(), "Weapon".into(), false, false, has, || {
            panic!("must not run on non-Oblivion")
        }),
        ("Weapon".into(), "Weapon".into())
    );

    // 4. Fallback naming a bone absent from skeleton keeps original parent cleanly.
    assert_eq!(
        weapon_mount_pair(true, "Bip01 R Hand".into(), "Bip01 R Hand".into(), false, false, has, || {
            Some((Some("MissingBone"), Some("Weapon")))
        }),
        ("Bip01 R Hand".into(), "Weapon".into())
    );
}
