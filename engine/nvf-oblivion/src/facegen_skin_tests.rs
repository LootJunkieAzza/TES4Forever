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
fn racemenu_production_open_preserves_authored_look_binds_renamed_controls_and_morphs_cleanly() {
    use fnv_actor::creator::{AuthoredFace, Catalogue, Creator, RaceChoice, Slider, Space};
    use fnv_actor::facegen::{add_coefficients, Egm, Egt};
    use fnv_actor::records::FaceGen;
    use fnv_sim::FormId;
    use nvf_play::chargen::{
        dispatch_oblivion_card_action, sync_oblivion_menu_requests, CardAction, ChargenMenus,
        OpenMenu,
    };
    use nvf_play::creator::CreatorData;
    use nvf_play::script::ScriptState;
    use nvf_play::sim::SimState;
    use std::collections::BTreeMap;
    use std::sync::Arc;

    let tes4_header = [b"HEDR".as_slice(), &12u16.to_le_bytes(), &[0u8; 12]].concat();
    let tes4_bytes = [
        b"TES4".as_slice(),
        &(tes4_header.len() as u32).to_le_bytes(),
        &[0u8; 12],
        &tes4_header,
    ]
    .concat();
    let tes4_plugin = fnv_esm::Plugin::parse(&tes4_bytes, "Synthetic.esm".into()).expect("tes4 plugin");
    let plugins = [tes4_plugin];
    let lo = Box::leak(Box::new(fnv_esm::LoadOrder::new(&plugins).expect("lo")));
    let schema = Box::leak(Box::<fnv_esm::Schema>::default());
    let index = Box::leak(Box::<fnv_world::WorldIndex>::default());
    let mut sim = SimState::new_with_mod_roots(lo, schema, index, &[]);
    let mut script = ScriptState::over_plugins(&plugins);
    assert!(script.rt.as_ref().unwrap().game.is_oblivion());

    let race_a = FormId(0x0000_0901);
    let race_b = FormId(0x0000_0902);
    let mut race_a_fg = FaceGen { fggs: vec![0.0; 50], fgga: vec![0.0; 30], fgts: vec![0.0; 50] };
    race_a_fg.fggs[0] = 2.0;
    race_a_fg.fgts[0] = 1.5;
    let mut race_b_fg = FaceGen { fggs: vec![0.0; 50], fgga: vec![0.0; 30], fgts: vec![0.0; 50] };
    race_b_fg.fggs[0] = 4.0;
    race_b_fg.fgts[0] = 3.0;

    let mut male_b_own = FaceGen { fggs: vec![0.0; 50], fgga: vec![0.0; 30], fgts: vec![0.0; 50] };
    male_b_own.fggs[0] = -0.5;
    male_b_own.fgts[0] = -0.25;
    let mut female_b_own = FaceGen { fggs: vec![0.0; 50], fgga: vec![0.0; 30], fgts: vec![0.0; 50] };
    female_b_own.fggs[0] = 0.75;
    female_b_own.fgts[0] = 0.5;

    let mut dir = vec![0.0_f64; 50];
    dir[1] = 1.0;
    let renamed_slider = Slider {
        label: "Zzz_Renamed_Morph".into(),
        group: "ZzzCustom".into(),
        aspect: "Morph".into(),
        low: "Min".into(),
        high: "Max".into(),
        parts: vec![(Space::Shape, dir)],
        offset: 0.0,
        range: (-2.0, 2.0),
    };

    let catalogue = Catalogue {
        races: vec![
            RaceChoice {
                id: race_a,
                name: "AlphaKin".into(),
                edid: "AlphaKin".into(),
                hairs: [Vec::new(), Vec::new()],
                eyes: [Vec::new(), Vec::new()],
                default_hair: [None, None],
                older: None,
                facegen: [Some(race_a_fg.clone()), Some(race_a_fg.clone())],
            },
            RaceChoice {
                id: race_b,
                name: "BetaKin".into(),
                edid: "BetaKin".into(),
                hairs: [Vec::new(), Vec::new()],
                eyes: [Vec::new(), Vec::new()],
                default_hair: [None, None],
                older: None,
                facegen: [Some(race_b_fg.clone()), Some(race_b_fg.clone())],
            },
        ],
        faces: vec![
            AuthoredFace {
                npc: FormId(0x2001),
                preset: false,
                name: None,
                race: race_b,
                female: false,
                facegen: male_b_own.clone(),
                hair: None,
                hair_color: None,
                eyes: None,
                head_parts: Vec::new(),
            },
            AuthoredFace {
                npc: FormId(0x2002),
                preset: false,
                name: None,
                race: race_b,
                female: true,
                facegen: female_b_own.clone(),
                hair: None,
                hair_color: None,
                eyes: None,
                head_parts: Vec::new(),
            },
        ],
        head_models: BTreeMap::from([
            (race_a, [Some("shared_head.nif".into()), Some("shared_head.nif".into())]),
            (race_b, [Some("shared_head.nif".into()), Some("shared_head.nif".into())]),
        ]),
        ..Default::default()
    };
    let creator = CreatorData(Arc::new(Creator {
        catalogue,
        sliders: [vec![renamed_slider.clone()], vec![renamed_slider]],
        gender: None,
        ctl_problem: None,
        player: None,
    }));

    // Existing authored look on `race_a` with custom head_parts and custom FaceGen values.
    let authored_look = fnv_game::chargen::Look {
        race: race_a,
        female: false,
        hair: Some(FormId(0x3001)),
        hair_color: Some([80, 60, 40]),
        eyes: Some(FormId(0x3002)),
        head_parts: vec![FormId(0x4001), FormId(0x4002)],
        fggs: {
            let mut v = vec![0.0; 50];
            v[0] = 0.35;
            v[1] = 0.10;
            v
        },
        fgga: vec![0.0; 30],
        fgts: {
            let mut v = vec![0.0; 50];
            v[0] = 0.20;
            v
        },
    };
    {
        let g = &mut script.rt.as_mut().unwrap().game;
        g.player.look = Some(authored_look.clone());
        g.player.race = Some(race_a);
        g.player.female = Some(false);
        g.extra.entry(FormId::PLAYER_REF).or_default().race = Some(race_a);
        g.player.name = Some("Initial".into());
        g.oblivion_scripts.menu_requests.push("RaceMenu".into());
    }

    // 1. Production script open: ZERO manual race injection! Races & renamed slider auto-bind.
    let mut menus = ChargenMenus::default();
    assert!(sync_oblivion_menu_requests(&mut menus, &mut script, &mut sim, Some(&creator)));
    {
        let Some(OpenMenu::Oblivion(menu)) = menus.open.as_ref() else {
            panic!("RaceMenu must open from script queue");
        };
        assert_eq!(menu.races.len(), 2, "winning playable races must populate from CreatorData");
        assert_eq!(menu.races[menu.selected_race].form_id, race_a);
        assert_eq!(menu.slider_label(0), Some("Zzz_Renamed_Morph"));
        assert!(!menu.slider_supported(5), "slots beyond loaded controls must be disabled");
    }

    // 2. Untouched Done: MUST preserve existing authored look and head_parts verbatim!
    dispatch_oblivion_card_action(CardAction::Accept, &mut menus, &mut script, &mut sim, Some(&creator));
    assert!(menus.answered);
    assert_eq!(
        script.rt.as_ref().unwrap().game.player.look.as_ref(),
        Some(&authored_look),
        "untouched Done must preserve existing authored look and head_parts"
    );

    // 3. Reopen via script queue, tweak renamed slider slot 0 & disabled slot 5:
    //    slot 0 moves fggs[1] on top of authored_look while preserving head_parts; slot 5 is ignored.
    script
        .rt
        .as_mut()
        .unwrap()
        .game
        .oblivion_scripts
        .menu_requests
        .push("RaceMenu".into());
    assert!(sync_oblivion_menu_requests(&mut menus, &mut script, &mut sim, Some(&creator)));
    dispatch_oblivion_card_action(
        CardAction::FaceSlider(5, 1),
        &mut menus,
        &mut script,
        &mut sim,
        Some(&creator),
    );
    assert_eq!(
        script.rt.as_ref().unwrap().game.player.look.as_ref(),
        Some(&authored_look),
        "unsupported slider slot must stay disabled"
    );
    dispatch_oblivion_card_action(
        CardAction::FaceSlider(0, 1),
        &mut menus,
        &mut script,
        &mut sim,
        Some(&creator),
    );
    let tweaked = script
        .rt
        .as_ref()
        .unwrap()
        .game
        .player
        .look
        .as_ref()
        .expect("tweaked look")
        .clone();
    assert_eq!(tweaked.head_parts, authored_look.head_parts, "slider edit must preserve head_parts");
    assert!(
        tweaked.fggs[1] > authored_look.fggs[1] + 0.1,
        "renamed control slot 0 must move fggs[1]: {} vs {}",
        tweaked.fggs[1],
        authored_look.fggs[1]
    );

    // 4. Switch race to `race_b`, then toggle Male -> Female -> Male repeatedly:
    //    stored look holds ONLY own delta (never doubled race_b_fg=4.0), zero drift across toggles,
    //    and produces exact single-race mesh vertex morph + pixel tint through Egm/Egt!
    dispatch_oblivion_card_action(
        CardAction::Choose(1),
        &mut menus,
        &mut script,
        &mut sim,
        Some(&creator),
    );
    let m1 = script.rt.as_ref().unwrap().game.player.look.as_ref().unwrap().clone();
    assert_eq!(m1.race, race_b);
    assert!((m1.fggs[0] - (-0.5)).abs() < 1e-6);
    assert!((m1.fgts[0] - (-0.25)).abs() < 1e-6);

    dispatch_oblivion_card_action(
        CardAction::Gender,
        &mut menus,
        &mut script,
        &mut sim,
        Some(&creator),
    );
    let f1 = script.rt.as_ref().unwrap().game.player.look.as_ref().unwrap().clone();
    assert!(f1.female);
    assert!((f1.fggs[0] - 0.75).abs() < 1e-6);
    assert!((f1.fgts[0] - 0.5).abs() < 1e-6);

    dispatch_oblivion_card_action(
        CardAction::Gender,
        &mut menus,
        &mut script,
        &mut sim,
        Some(&creator),
    );
    let m2 = script.rt.as_ref().unwrap().game.player.look.as_ref().unwrap().clone();
    assert_eq!(m1.fggs, m2.fggs, "repeated sex toggles must not drift");
    assert_eq!(m1.fgts, m2.fgts);

    // Verify stored female look through actual mesh vertex morph (Egm) and pixel tint (Egt):
    // effective = race_b_fg (4.0 / 3.0) + own (0.75 / 0.5) = 4.75 shape, 3.50 tex (NOT 8.75 / 6.50!).
    let f1_fggs: Vec<f64> = f1.fggs.iter().map(|&v| f64::from(v)).collect();
    let f1_fgts: Vec<f64> = f1.fgts.iter().map(|&v| f64::from(v)).collect();
    let eff_shape = add_coefficients(&race_b_fg.fggs, &f1_fggs);
    let eff_tex = add_coefficients(&race_b_fg.fgts, &f1_fgts);
    let egm = Egm {
        vertices: 1,
        symmetric: 1,
        asymmetric: 0,
        basis_version: 2,
        modes: vec![(0.5, vec![[2, 0, 0]])],
    };
    let mut verts = [[0.0_f32, 0.0, 0.0]];
    egm.apply(&mut verts, &eff_shape, &[]);
    assert!(
        (verts[0][0] - 4.75).abs() < 1e-4,
        "resolved Egm mesh delta must reflect 1x race + own (4.75), got {}",
        verts[0][0]
    );
    let egt = Egt {
        rows: 1,
        columns: 1,
        symmetric: 1,
        asymmetric: 0,
        basis_version: 3,
        modes: vec![(1.0, [vec![2], vec![0], vec![0]])],
    };
    let tint = egt.offset(&eff_tex, &[]);
    assert!(
        (tint[0][0] - 7.0).abs() < 1e-4,
        "resolved Egt pixel offset must reflect 1x race + own (3.50 * 2 = 7.0), got {}",
        tint[0][0]
    );

    // Missing EGT for an ear NIF returns None cleanly without inventing a tint path.
    assert_eq!(fnv_actor::oblivion_facegen::oblivion_ear_egt_path(""), None);
    assert_eq!(fnv_actor::oblivion_facegen::oblivion_ear_egt_path("meshes\\ears.dds"), None);

    // 5. Cancel restores original pre-menu look, head_parts, race, sex, and name completely.
    if let Some(OpenMenu::Oblivion(menu)) = menus.open.as_mut() {
        menu.player_name = "Changed".into();
    }
    dispatch_oblivion_card_action(CardAction::Back, &mut menus, &mut script, &mut sim, Some(&creator));
    let g = &script.rt.as_ref().unwrap().game;
    assert_eq!(g.player.look.as_ref(), Some(&authored_look));
    assert_eq!(g.player.race, Some(race_a));
    assert_eq!(g.player.female, Some(false));
    assert_eq!(g.player.name.as_deref(), Some("Initial"));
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
