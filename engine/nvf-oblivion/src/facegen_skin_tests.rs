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
