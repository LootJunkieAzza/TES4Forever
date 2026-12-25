use crate::landscape::*;
use std::path::PathBuf;

fn data_dir() -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os("NVF_OBLIVION_DATA")?);
    Some(if root.join("Data").is_dir() {
        root.join("Data")
    } else {
        root
    })
}

pub(super) fn recipe_reader() -> Option<impl Fn(&str) -> Vec<u8>> {
    let loose = std::env::var_os("NVF_TEST_SPT_DIR").map(PathBuf::from);
    let vfs = if loose.is_none() {
        Some(archive(&data_dir()?))
    } else {
        None
    };
    Some(move |name: &str| match &loose {
        Some(dir) => fs::read(dir.join(name)).unwrap(),
        None => vfs.as_ref().unwrap().read(&format!("trees\\{name}")).unwrap().unwrap(),
    })
}

struct EmptyLooseDir(PathBuf);

impl EmptyLooseDir {
    fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let pid = std::process::id();
        let base = std::env::temp_dir();
        for _ in 0..1024 {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = base.join(format!("nvf-spt-empty-{pid}-{id}"));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("failed to create empty temp dir {}: {e}", dir.display()),
            }
        }
        panic!("exhausted attempts to create an exclusive empty temp dir");
    }
}

impl Drop for EmptyLooseDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}

fn archive_only(root: &std::path::Path, names: &[&str]) -> fnv_vfs::Vfs {
    let empty = EmptyLooseDir::new();
    let archives: Vec<(String, PathBuf)> =
        names.iter().map(|&n| (n.to_owned(), root.join(n))).collect();
    fnv_vfs::Vfs::open_files(&empty.0, &archives).unwrap()
}

fn archive(root: &std::path::Path) -> fnv_vfs::Vfs {
    archive_only(
        root,
        &[
            "Oblivion - Meshes.bsa",
            "Oblivion - Textures - Compressed.bsa",
            "DLCShiveringIsles - Meshes.bsa",
            "DLCShiveringIsles - Textures.bsa",
        ],
    )
}

const ALIASES: [&str; 5] = ["neutral.spt", "shrub_x.spt", "pine_x.spt", "oak_x.spt", "arbre_ete.spt"];

#[test]
fn trimmed_leaf_card_width() {
    let Some(dir) = data_dir() else { return };
    let files = archive(&dir);
    let bytes = files.read(r"trees\treeginkgo.spt").unwrap().unwrap();
    let dds = files
        .read(r"textures\trees\leaves\treeginkgoleaves.dds")
        .unwrap()
        .unwrap();
    let alpha = nvf_assets::texture::alpha_map(&dds).unwrap();
    let mut tree = fnv_spt::Tree::parse(&bytes).unwrap();
    tree.align_tes4_leaf_rows();
    let (wood, _) = generate_tes4_tree_geometry(&tree);
    let scale = 2500. / wood.width().max(wood.top());
    let leaf = &wood.leaves[0];
    let uv = tree.leaf_uvs[leaf.map];
    let kept = alpha
        .kept_part([uv[2], uv[3]], [uv[0], uv[1]], [uv[4], uv[5]], 8, 2.)
        .unwrap();
    let width = oblivion_leaf_card_size(2500., leaf.size, scale)[0] * scale * (kept[1] - kept[0]);
    assert!(width > 0. && width <= 2500. * 0.095, "trimmed width {width}");
}

#[test]
fn leaf_card_continuity() {
    let size = |s| oblivion_leaf_card_size(s, [0.08, 0.04], s)[0] * s;
    // [design] Large cards may exceed the former 64-unit ceiling. The
    // smooth limit approaches 240 from below for large tree spans.
    let large = size(6000.);
    assert!(large > 64. && large <= 240., "world width {large}");
    let (a, b) = (size(350.), size(351.));
    eprintln!("350: {a}, 351: {b}");
    assert!((a - b).abs() < 0.2, "350: {a}, 351: {b}");
    for s in [349.99, 350., 350.01, 351., 2500., 6000.] {
        let raw = [0.28, 0.14];
        let [w, h] = oblivion_leaf_card_size(s, raw, s);
        assert!(w * s <= (s * 0.095).min(240.) + 0.001 && w > 0.);
        assert_eq!(w, 2. * h);
        let tiny = [0.012, 0.024];
        assert_eq!(oblivion_leaf_card_size(s, tiny, s), tiny);
    }
}

use bevy::{
    camera::primitives::Aabb,
    mesh::{Indices, VertexAttributeValues},
    prelude::*,
};
use fnv_esm::{LoadOrder, Plugin, Schema};
use nvf_assets::{data::GameData, TextureCache};
use std::{fs, path::Path, sync::Arc};

fn schemas() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas")
}

struct GameMode(bool);
impl GameMode {
    fn set(tes4: bool) -> Self {
        let old = Self(nvf_assets::data::oblivion_game());
        nvf_assets::data::set_oblivion_game(tes4);
        old
    }
}
impl Drop for GameMode {
    fn drop(&mut self) {
        nvf_assets::data::set_oblivion_game(self.0);
    }
}

fn assets(files: fnv_vfs::Vfs) -> GameData {
    GameData::new(
        Arc::new(files),
        Arc::new(fnv_nif::Schema::load_dir(&schemas().join("nif")).unwrap()),
    )
}

// Runtime-only loose aliases, never stored in the source tree. Start a fresh
// texture cache and build directly from the winning record for every alias.
struct Loose(PathBuf);
impl Loose {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "tree-cold-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        fs::create_dir(path.join("trees")).unwrap();
        Self(path)
    }
}
impl Drop for Loose {
    fn drop(&mut self) {
        let dir = self.0.join("trees");
        for name in ALIASES.into_iter().chain(["invalid.spt"]) {
            let _ = fs::remove_file(dir.join(name));
        }
        let _ = fs::remove_dir(dir);
        let _ = fs::remove_dir(&self.0);
    }
}

fn field(sig: &[u8; 4], bytes: &[u8]) -> Vec<u8> {
    [sig.as_slice(), &(bytes.len() as u16).to_le_bytes(), bytes].concat()
}

fn plugin(id: u32, model: &str, image: &str, size: f32, patch: bool) -> Plugin {
    let record = |sig: &[u8; 4], id: u32, payload: Vec<u8>| {
        [
            sig.as_slice(),
            &(payload.len() as u32).to_le_bytes(),
            &[0; 4],
            &id.to_le_bytes(),
            &[0; 4],
            &payload,
        ]
        .concat()
    };
    let mut data = field(
        b"HEDR",
        &[1f32.to_le_bytes(), 1u32.to_le_bytes(), 0x800u32.to_le_bytes()].concat(),
    );
    if patch {
        data.extend(field(b"MAST", b"Canopy.esm\0"));
        data.extend(field(b"DATA", &[0; 8]));
    }
    let mut raw = record(b"TES4", 0, data);
    let mut fields = field(b"MODL", format!("{model}\0").as_bytes());
    fields.extend(field(b"ICON", format!("{image}\0").as_bytes()));
    fields.extend(field(b"BNAM", &[size.to_le_bytes(), size.to_le_bytes()].concat()));
    let tree = record(b"TREE", id, fields);
    raw.extend(b"GRUP");
    raw.extend((tree.len() as u32 + 20).to_le_bytes());
    raw.extend(b"TREE");
    raw.extend([0; 8]);
    raw.extend(tree);
    Plugin::parse(&raw, if patch { "Patch.esp" } else { "Canopy.esm" }.into()).unwrap()
}

fn load(data: &GameData, schema: &Schema, id: u32, name: &str, icon: &str, size: f32) -> Option<TreeGeometry> {
    // A distinct, missing model in the master catches accidental first-wins resolution.
    let plugins = [
        plugin(id, "unavailable.spt", icon, 123., false),
        plugin(id, name, icon, size, true),
    ];
    let lo = LoadOrder::new(&plugins).unwrap();
    let tree = TreeGeometry::load(&lo, schema, id, data)?;
    assert!(tree.tes4);
    assert_eq!(tree.record.size, Some(size));
    assert_eq!(tree.record.model, fnv_world::placed::archive_path(name).unwrap());
    Some(tree)
}

fn uv(mesh: &Mesh, attr: bevy::mesh::MeshVertexAttribute) -> &[[f32; 2]] {
    let Some(VertexAttributeValues::Float32x2(values)) = mesh.attribute(attr) else {
        panic!("missing UV stream")
    };
    values
}
fn positions(mesh: &Mesh) -> &[[f32; 3]] {
    let Some(VertexAttributeValues::Float32x3(values)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
        panic!("missing positions")
    };
    values
}

fn stream<const N: usize>(values: &[[f32; N]]) -> Vec<u32> {
    values
        .iter()
        .flatten()
        .map(|v| {
            assert!(v.is_finite());
            v.to_bits()
        })
        .collect()
}

fn bounds_bits(a: Aabb) -> [u32; 6] {
    let [x, y, z] = a.center.to_array();
    let [w, h, d] = a.half_extents.to_array();
    [x, y, z, w, h, d].map(f32::to_bits)
}

fn corners(cards: &CardMesh, transform: Transform) -> Vec<[f32; 3]> {
    // Static camera right and up, zero wind, as in the vertex shader.
    let scale = transform.to_matrix().x_axis.truncate().length();
    positions(&cards.mesh)
        .iter()
        .zip(uv(&cards.mesh, Mesh::ATTRIBUTE_UV_1))
        .map(|(&position, &[x, y])| {
            (transform.transform_point(Vec3::from(position)) + Vec3::new(x, 0., y) * scale).to_array()
        })
        .collect()
}

type FrondStripIndices = (Vec<u32>, Vec<u32>, Vec<u32>, [u32; 6]);

#[derive(PartialEq)]
struct Capture {
    positions: Vec<u32>,
    coordinates: Vec<u32>,
    offsets: Vec<u32>,
    world: Vec<u32>,
    bounds: [u32; 6],
    texture: String,
    pixels: Vec<u8>,
    strip: Option<FrondStripIndices>,
}

fn capture(tree: &TreeGeometry, data: &GameData, trim: bool) -> Capture {
    let mut images = Assets::default();
    let mut cache = TextureCache::default();
    let draw = tree.foliage(data, &mut cache, &mut images, None, trim).unwrap();
    let cards = draw.cards.unwrap();
    let texture = tree.record.leaf_texture.as_deref().unwrap();
    let path = nvf_assets::texture::resolved_path(texture, |p| data.vfs.exists(p));
    assert_eq!(
        Some(cards.image.clone()),
        cache.get(texture, true, data, &mut images, None)
    );
    let pixels = images.get(&cards.image).unwrap().data.clone().unwrap();
    assert!(!pixels.is_empty());
    let transform = tree_transform(
        Mat4::from_scale_rotation_translation(Vec3::splat(1.75), Quat::from_rotation_z(0.63), Vec3::new(21., -13., 8.)),
        tree.scale,
    );
    let points = corners(&cards, transform);
    assert!(!points.is_empty());
    let mut world = World::new();
    let parent = world.spawn_empty().id();
    let mut meshes = Assets::<Mesh>::default();
    let mut materials = Assets::<StandardMaterial>::default();
    let strip = draw.fronds.map(|part| {
        assert_eq!(part.material.base_color_texture, Some(cards.image.clone()));
        assert_eq!(part.material.alpha_mode, AlphaMode::Mask(TES4_FROND_ALPHA_CUTOFF));
        assert!(part.material.double_sided && part.material.cull_mode.is_none());
        assert!(part.mesh.attribute(Mesh::ATTRIBUTE_UV_1).is_none());
        let mesh = meshes.add(part.mesh);
        let mat = materials.add(part.material);
        spawn_rigid_tree_part(
            &mut world.commands(),
            parent,
            mesh.clone(),
            mat.clone(),
            transform,
            part.bounds,
            (),
        );
        world.flush();
        let (m, material, placement, bounds) = world
            .query::<(&Mesh3d, &MeshMaterial3d<StandardMaterial>, &Transform, &Aabb)>()
            .single(&world)
            .unwrap();
        assert_eq!(m.0, mesh);
        assert_eq!(material.0, mat);
        assert_eq!(*placement, transform);
        let submitted = meshes.get(&m.0).unwrap();
        let Some(Indices::U32(indices)) = submitted.indices() else {
            panic!("strip indices")
        };
        let (_, export) = fnv_spt::generate::generate_tes4_with_fronds(&tree.recipe);
        assert!(positions(submitted) == export.positions);
        assert!(uv(submitted, Mesh::ATTRIBUTE_UV_0) == export.uvs);
        assert_eq!(indices, &export.indices);
        (
            stream(positions(submitted)),
            stream(uv(submitted, Mesh::ATTRIBUTE_UV_0)),
            indices.clone(),
            bounds_bits(*bounds),
        )
    });
    assert_eq!(
        world.query::<&Mesh3d>().iter(&world).count(),
        usize::from(!tree.strips.indices.is_empty())
    );
    Capture {
        positions: stream(positions(&cards.mesh)),
        coordinates: stream(uv(&cards.mesh, Mesh::ATTRIBUTE_UV_0)),
        offsets: stream(uv(&cards.mesh, Mesh::ATTRIBUTE_UV_1)),
        world: stream(&points),
        bounds: bounds_bits(cards.bounds),
        texture: path,
        pixels,
        strip,
    }
}

#[test]
fn cold_winning_tree_mesh_aliases_and_overrides() {
    let Some(dir) = data_dir() else { return };
    let _mode = GameMode::set(true);
    let schema = Schema::load_dir(schemas().join("oblivion")).unwrap();
    for (model, icon, has_strips) in [
        ("treeginkgo", "treeginkgoleaves.dds", false),
        ("shrubboxwood", "shrubboxwoodleaves.dds", true),
    ] {
        let mut files = archive(&dir);
        let bytes = files.read(&format!("trees\\{model}.spt")).unwrap().unwrap();
        let loose = Loose::new();
        for name in ALIASES {
            fs::write(loose.0.join("trees").join(name), &bytes).unwrap();
        }
        fs::write(loose.0.join("trees/invalid.spt"), b"bad").unwrap();
        files.add_loose_root(&loose.0);
        let data = assets(files);
        let build = |id, name, size| load(&data, &schema, id, name, icon, size);
        let base = build(0x9120, ALIASES[0], 2500.).unwrap();
        assert_eq!(!base.strips.indices.is_empty(), has_strips);
        let expected = capture(&base, &data, true);
        let whole = capture(&base, &data, false);
        assert!(expected.offsets != whole.offsets);
        for (i, name) in ALIASES.into_iter().enumerate().skip(1) {
            let tree = build(0x9120 + i as u32, name, 2500.).unwrap();
            assert!(data.read(&tree.record.model).unwrap() == bytes);
            assert!(capture(&tree, &data, true) == expected, "cold trimmed alias {name}");
            assert!(capture(&tree, &data, false) == whole, "cold whole alias {name}");
        }
        let small = build(0x9120, ALIASES[0], 1250.).unwrap();
        assert_eq!(small.scale * 2., base.scale);
        let smaller = capture(&small, &data, true);
        assert!(smaller.world != expected.world);
        assert!(smaller.positions == expected.positions);
        let mut cache = TextureCache::default();
        let mut images = Assets::default();
        let cards = base
            .foliage(&data, &mut cache, &mut images, None, true)
            .unwrap()
            .cards
            .unwrap();
        let a = corners(&cards, tree_transform(Mat4::IDENTITY, base.scale));
        let b = corners(&cards, tree_transform(Mat4::from_scale(Vec3::splat(2.)), base.scale));
        assert!(a.iter().zip(b).all(|(p, q)| p.map(|x| x * 2.) == q));
        let empty = LoadOrder::new(&[]).unwrap();
        assert!(TreeGeometry::load(&empty, &schema, 0x9120, &data).is_none());
        assert!(build(0x9120, "missing.spt", 2500.).is_none());
        assert!(build(0x9120, "invalid.spt", 2500.).is_none());
        assert!(build(0x9120, ALIASES[0], 0.).is_none());
        let no_image = load(&data, &schema, 0x9120, ALIASES[0], "absent.dds", 2500.).unwrap();
        assert!(no_image
            .foliage(&data, &mut TextureCache::default(), &mut Assets::default(), None, true)
            .is_none());
    }
}

#[test]
fn installed_frond_catalog_matches_generated_strips() {
    let Some(root) = data_dir() else { return };
    let _mode = GameMode::set(true);
    let data = assets(archive(&root));
    let schema = Schema::load_dir(schemas().join("oblivion")).unwrap();
    let plugins = [Plugin::open(root.join("Oblivion.esm")).unwrap()];
    let lo = LoadOrder::new(&plugins).unwrap();
    let mut seen = std::collections::HashSet::new();
    let mut positive = 0;
    let mut missing_atlas = 0;
    for (&id, defs) in &lo.index {
        if &lo.records[0][defs.last().unwrap().ordinal as usize].header.sig != b"TREE" {
            continue;
        }
        let record = fnv_world::placed::tree_record(&lo, &schema, id).unwrap();
        if !seen.insert(record.model) {
            continue;
        }
        let tree = TreeGeometry::load(&lo, &schema, id, &data).expect("installed TREE");
        let mapped = !tree.recipe.fronds.uvs.is_empty();
        assert_eq!(mapped, !tree.strips.indices.is_empty(), "{}", tree.record.model);
        let mut images = Assets::default();
        let mut cache = TextureCache::default();
        let result = tree.foliage(&data, &mut cache, &mut images, None, true);
        let part = result.as_ref().and_then(|f| f.fronds.as_ref());
        if mapped && tree.record.leaf_texture.is_none() {
            // [observed: 2006 GOG GOTY Deluxe 1.2.0416 TREE records] Some strip
            // recipes have no ICON. Preserve the optional material failure,
            // then exercise a winning override supplying a valid composite.
            missing_atlas += 1;
            assert!(part.is_none());
            assert_eq!(
                result.is_some(),
                tree.wood.leaves.is_empty(),
                "missing required cards must fall back to billboard"
            );
            let supplied = load(
                &data,
                &schema,
                id,
                &tree.record.model,
                "shrubboxwoodleaves.dds",
                tree.record.size.unwrap(),
            )
            .unwrap();
            let replacement = supplied
                .foliage(&data, &mut cache, &mut images, None, true)
                .unwrap()
                .fronds
                .unwrap();
            assert!(positions(&replacement.mesh) == tree.strips.positions);
            assert!(uv(&replacement.mesh, Mesh::ATTRIBUTE_UV_0) == tree.strips.uvs);
            continue;
        }
        assert_eq!(part.is_some(), mapped, "{}", tree.record.model);
        if let Some(part) = part {
            positive += 1;
            let atlas = tree.record.leaf_texture.as_deref().unwrap();
            assert_eq!(
                part.material.base_color_texture,
                cache.get(atlas, true, &data, &mut images, None)
            );
            let (_, raw) = fnv_spt::generate::generate_tes4_with_fronds(&tree.recipe);
            assert!(positions(&part.mesh) == raw.positions);
            assert!(uv(&part.mesh, Mesh::ATTRIBUTE_UV_0) == raw.uvs);
            assert!(matches!(part.mesh.indices(),Some(Indices::U32(i)) if *i==raw.indices));
        }
    }
    assert_eq!(seen.len(), 139);
    assert_eq!(positive + missing_atlas, 39);
    assert_eq!(missing_atlas, 2);
    let si = archive_only(&root, &["DLCShiveringIsles - Meshes.bsa"]);
    let paths = si.paths(|p| p.ends_with(".spt"));
    assert_eq!(paths.len(), 26);
    for path in paths {
        let mut recipe = fnv_spt::Tree::parse(&si.read(&path).unwrap().unwrap()).unwrap();
        recipe.align_tes4_leaf_rows();
        assert!(recipe.fronds.uvs.is_empty());
        let (wood, strips) = generate_tes4_tree_geometry(&recipe);
        assert!(strips.positions.is_empty() && strips.indices.is_empty());
        assert!(build_tes4_frond_mesh(&strips, &wood, None).is_none());
    }
}

#[test]
fn synthetic_frond_style_without_atlas_has_no_triangles() {
    let level = |angle: f32| fnv_spt::Level {
        curves: std::array::from_fn(|k| {
            let v = match k {
                4 => 0.45,
                5 => 0.02,
                7 => angle,
                _ => 1.,
            };
            fnv_spt::Curve {
                min: v,
                max: v,
                variance: 0.,
                points: vec![[0., 0., 1., 0., 0.1], [1., 1., 1., 0., 0.1]],
            }
        }),
        segments_along: 4,
        segments_around: 5,
        first: 0.25,
        last: 1.,
        frequency: 18.,
        texture_repeat: [1., 1.],
    };
    let recipe = fnv_spt::Tree {
        bark_texture: String::new(),
        seed: 123,
        levels: vec![level(-90.), level(30.), level(90.)],
        leaf_maps: vec![fnv_spt::LeafMap {
            texture: String::new(),
            pivot: [0.4, 0.6],
            size: [0.13, 0.09],
        }],
        leaf_uvs: vec![],
        fronds: fnv_spt::FrondInfo {
            num_blades: 3,
            frond_type: 1,
            width: 0.4,
            length: 0.6,
            length_segments: 4,
            start_level: 1,
            ..Default::default()
        },
    };
    let (wood, strip) = generate_tes4_tree_geometry(&recipe);
    assert!(!wood.positions.is_empty());
    assert!(strip.positions.is_empty() && strip.indices.is_empty());
    assert!(build_tes4_frond_mesh(&strip, &wood, None).is_none());
}

#[test]
fn fallout_tree_preserves_raw_cards_and_legacy_generator() {
    let Some(root) = std::env::var_os("NVF_FNV_DATA").map(PathBuf::from) else {
        return;
    };
    let _mode = GameMode::set(false);
    let plugins = [Plugin::open(root.join("FalloutNV.esm")).unwrap()];
    let lo = LoadOrder::new(&plugins).unwrap();
    let schema = Schema::load_dir(schemas().join("fnv")).unwrap();
    let data = assets(
        fnv_vfs::Vfs::open(
            &root,
            &[
                "Fallout - Meshes.bsa".into(),
                "Fallout - Textures.bsa".into(),
                "Fallout - Textures2.bsa".into(),
            ],
        )
        .unwrap(),
    );
    let mut checked = 0;
    for (&id, defs) in &lo.index {
        if &lo.records[0][defs.last().unwrap().ordinal as usize].header.sig != b"TREE" {
            continue;
        }
        let Some(tree) = TreeGeometry::load(&lo, &schema, id, &data) else {
            continue;
        };
        assert!(!tree.tes4);
        let original = fnv_spt::Tree::parse(&data.read(&tree.record.model).unwrap()).unwrap();
        assert!(original == tree.recipe);
        let mut legacy = fnv_spt::generate(&original);
        if nvf_assets::authored::physical_pbr() {
            fnv_spt::canopy_normals(&mut legacy.leaves);
        }
        assert!(tree.wood == legacy);
        assert!(tree.strips.indices.is_empty());
        if legacy.leaves.is_empty() {
            continue;
        }
        let Some(parts) = tree.foliage(&data, &mut TextureCache::default(), &mut Assets::default(), None, false) else {
            continue;
        };
        assert!(parts.fronds.is_none());
        let cards = parts.cards.unwrap();
        let offsets = uv(&cards.mesh, Mesh::ATTRIBUTE_UV_1);
        assert_eq!(cards.cards.len(), legacy.leaves.len());
        for (quad, leaf) in offsets.as_chunks::<4>().0.iter().zip(&legacy.leaves) {
            let [w, h] = leaf.size;
            let [x, y] = leaf.pivot;
            assert_eq!(quad[0], [-x * w, -y * h]);
            let right = -x * w + ((1. - x) * w - (-x * w));
            let top = -y * h + ((1. - y) * h - (-y * h));
            assert_eq!(quad[2], [right, top]);
        }
        checked += 1;
    }
    assert!(checked > 0);
}
