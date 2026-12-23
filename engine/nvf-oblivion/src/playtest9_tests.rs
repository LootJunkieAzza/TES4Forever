//! Regression tests for generic TES4 Havok hanging fixtures, constraint hinge
//! basis reconstruction, and physics-only release classification (zero path heuristics).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fnv_collide::ragdoll::{ragdoll, JointKind, Ragdoll, RagdollBody, RagdollJoint};
use fnv_collide::{CollisionObject, Iso, Motion, Shape};
use fnv_nif::scene::Decoded;
use fnv_nif::NifFile;
use fnv_phys::ragdoll::widest_joint_gap;
use fnv_phys::{PhysParams, PhysWorld, RagdollStart};
use fnv_vfs::Vfs;

use crate::havok_objects::{player_fixture_bump_dv, prepare_oblivion_hanging_ragdoll};
use crate::world::{decide_oblivion_rig_release, OblivionRigReleaseKind};

fn oblivion_data_dir() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("NVF_OBLIVION_DATA").map(PathBuf::from) {
        if p.join("Oblivion.esm").is_file() {
            return Some(p);
        }
        if p.join("Data").join("Oblivion.esm").is_file() {
            return Some(p.join("Data"));
        }
    }
    None
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn open_oblivion_vfs(data: &Path) -> Vfs {
    let candidates = [
        "Oblivion - Meshes.bsa",
        "Oblivion - Misc.bsa",
        "DLCShiveringIsles - Meshes.bsa",
    ];
    let bsas: Vec<String> = candidates
        .into_iter()
        .filter(|name| data.join(name).is_file())
        .map(String::from)
        .collect();
    Vfs::open(data, &bsas).expect("open Oblivion VFS")
}

fn build_block_indexed_poses(
    path: &str,
    file: &NifFile,
    dec: &Decoded,
    rag: &Ragdoll,
    root_origin: [f32; 3],
) -> Vec<Iso> {
    let objs = fnv_nif::scene::scene_objects(file, dec);
    let mut by_block: HashMap<usize, &fnv_nif::scene::SceneObject> = HashMap::new();
    for o in &objs {
        by_block.insert(o.block, o);
    }
    let world_of = |block: usize| -> Iso {
        let mut chain = Vec::new();
        let mut cur = Some(block);
        while let Some(b) = cur {
            let Some(o) = by_block.get(&b) else { break };
            chain.push(*o);
            cur = o.parent;
            if chain.len() > 64 {
                break;
            }
        }
        let mut acc = Iso {
            translation: root_origin,
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        };
        for o in chain.into_iter().rev() {
            let iso = Iso {
                translation: o.transform.translation,
                rotation: o.transform.rotation,
            };
            acc = acc.compose(&iso);
        }
        acc
    };
    let mut ecs = bevy::prelude::World::new();
    let blocks: Vec<_> = objs.iter().map(|o| o.block).collect();
    let nodes: Vec<_> = blocks.iter().map(|_| ecs.spawn_empty().id()).collect();
    let lookup: HashMap<_, _> = nodes.iter().copied().zip(blocks.iter().copied()).collect();
    let rig = crate::havok_objects::TrapRig::indexed(1, path, &blocks, &nodes);
    let bound = rig.bind(rag, |e| Some(world_of(*lookup.get(&e)?))).expect("missing link");
    for (pose, body) in bound.poses.iter().zip(&rag.bodies) {
        assert_eq!(*pose, world_of(body.object.node_block));
    }
    bound.poses
}

fn checked_release(world: &mut PhysWorld, start: &RagdollStart<'_>) -> fnv_phys::RagdollReport {
    crate::havok_objects::release_object(world, start, true, || {}).expect("release fixture").0
}

fn synth_body(node_block: usize, motion: Motion, mass: f32) -> RagdollBody {
    let object = CollisionObject {
        node: Some(format!("Body{node_block}")),
        node_block,
        node_transform: Iso::IDENTITY,
        body_transform: Iso::IDENTITY,
        motion,
        layer: 0,
        mass,
        friction: 0.5,
        restitution: 0.1,
        shape: Shape::Sphere { radius: 8.0 }.into(),
        shell: 0.0,
        material: None,
        wind: false,
    };
    RagdollBody {
        object,
        linear_damping: 0.1,
        angular_damping: 0.1,
        stored: Iso::IDENTITY,
        unit: 7.0,
        inertia: None,
    }
}

#[test]
fn renamed_model_and_cocked_trap_controls_use_physics_not_path() {
    let joint = RagdollJoint {
        block: 0,
        a: 0,
        b: 1,
        kind: JointKind::Ball,
        pivot_a: [0.0; 3],
        pivot_b: [0.0, 0.0, 16.0],
        max_friction: 0.0,
        strength: None,
    };
    // Anchored dynamic hanging rig: always auto-releases regardless of model filename.
    let hanging = Ragdoll {
        bodies: vec![
            synth_body(1, Motion::Static, 0.0),
            synth_body(2, Motion::Dynamic, 5.0),
        ],
        joints: vec![joint.clone()],
        problems: Vec::new(),
    };
    assert_eq!(
        decide_oblivion_rig_release(Some(b"STAT"), &hanging, false, false),
        OblivionRigReleaseKind::AmbientHangingFixture
    );
    assert_eq!(
        decide_oblivion_rig_release(Some(b"ACTI"), &hanging, false, false),
        OblivionRigReleaseKind::AmbientHangingFixture
    );
    // Missing base signature fails closed to Hold unless explicitly triggered.
    assert_eq!(
        decide_oblivion_rig_release(None, &hanging, false, false),
        OblivionRigReleaseKind::Hold
    );
    // Non-fixture record type (e.g. DOOR) never auto-releases as an ambient hanging prop.
    assert_eq!(
        decide_oblivion_rig_release(Some(b"DOOR"), &hanging, false, false),
        OblivionRigReleaseKind::Hold
    );

    // Cocked mechanical rig (Keyframed with positive mass): holds until Unequip or Destroyed.
    let cocked = Ragdoll {
        bodies: vec![
            synth_body(1, Motion::Static, 0.0),
            synth_body(2, Motion::Keyframed, 25.0),
        ],
        joints: vec![joint],
        problems: Vec::new(),
    };
    assert_eq!(
        decide_oblivion_rig_release(Some(b"STAT"), &cocked, false, false),
        OblivionRigReleaseKind::Hold
    );
    assert_eq!(
        decide_oblivion_rig_release(Some(b"STAT"), &cocked, true, false),
        OblivionRigReleaseKind::TrapRelease
    );
    assert_eq!(
        decide_oblivion_rig_release(Some(b"STAT"), &cocked, false, true),
        OblivionRigReleaseKind::TrapRelease
    );
}

#[test]
fn hanging_chains_auto_release_and_swing_when_bumped() {
    let Some(data) = oblivion_data_dir() else { return };
    let vfs = open_oblivion_vfs(&data);
    let schema = fnv_nif::Schema::load_dir(&repo_root().join("schemas/nif")).expect("nif schema");
    let path = r"meshes\dungeons\chargen\prisoncellchains01.nif";
    let bytes = vfs.read(path).expect("chains exists").expect("read chains");
    let file = fnv_nif::NifFile::parse(&bytes, Some(&schema)).expect("parse chains");
    let dec = Decoded::new(&file, &bytes, &schema);
    let rag = ragdoll(&file, &dec);
    assert_eq!(
        decide_oblivion_rig_release(Some(b"STAT"), &rag, false, false),
        OblivionRigReleaseKind::AmbientHangingFixture
    );

    let mut phys = PhysWorld::new(PhysParams::default());
    let rag = Arc::new(prepare_oblivion_hanging_ragdoll(&rag));
    let poses = build_block_indexed_poses(path, &file, &dec, &rag, [0.0, 0.0, 200.0]);
    let report = checked_release(&mut phys, &RagdollStart {
        form_id: 0x0008_5A45,
        ragdoll: &rag,
        scale: 1.0,
        nodes: &poses,
        velocity: [0.0; 3],
        parts: &[],
        asleep: false,
    });
    assert_eq!(report.bodies, rag.bodies.len());
    assert!(report.joints >= 20);

    let dyn_idx = rag
        .bodies
        .iter()
        .enumerate()
        .filter(|(_, b)| b.object.motion == Motion::Dynamic)
        .min_by(|a, b| poses[a.0].translation[2].total_cmp(&poses[b.0].translation[2]))
        .map(|(i, _)| i)
        .unwrap();
    let before = phys.ragdoll_nodes(0x0008_5A45).unwrap()[dyn_idx].unwrap().translation;
    let dv = player_fixture_bump_dv(
        before,
        8.0,
        [before[0] - 16.0, before[1], before[2] - 64.0],
        20.0,
        128.0,
        [180.0, 40.0, 0.0],
    )
    .expect("player bump should produce velocity impulse");
    assert!(phys.push_ragdoll(0x0008_5A45, before, dv));
    for _ in 0..30 {
        phys.step();
    }
    let after = phys.ragdoll_nodes(0x0008_5A45).unwrap()[dyn_idx].unwrap().translation;
    let moved = (0..3).map(|k| (after[k] - before[k]).powi(2)).sum::<f32>().sqrt();
    assert!(moved > 1.0, "bumped hanging chain link should swing dynamically (moved={moved:.3})");
}

#[test]
fn well_rope_bucket_and_generic_tes4_constraints_swing() {
    let Some(data) = oblivion_data_dir() else { return };
    let vfs = open_oblivion_vfs(&data);
    let schema = fnv_nif::Schema::load_dir(&repo_root().join("schemas/nif")).expect("nif schema");
    let cases = [
        (r"meshes\dungeons\chargen\ropebucket01.nif", 0x0004_981Cu32, b"STAT", 8usize, 1usize, 9usize, [180.0, 40.0, 0.0]),
        (r"meshes\clutter\lowerclass\greymaresign.nif", 0x0003_7E62u32, b"ACTI", 1usize, 1usize, 1usize, [180.0, 40.0, 0.0]),
        (r"meshes\architecture\ships\shipflag01.nif", 0x0003_7E63u32, b"STAT", 1usize, 1usize, 1usize, [40.0, 180.0, 0.0]),
    ];

    for (path, form_id, sig, min_dyn, min_anchor, min_joints, bump_vel) in cases {
        let bytes = vfs.read(path).expect("nif exists").expect("read nif");
        let file = fnv_nif::NifFile::parse(&bytes, Some(&schema)).expect("parse nif");
        let dec = Decoded::new(&file, &bytes, &schema);
        let rag = ragdoll(&file, &dec);
        assert!(rag.problems.is_empty(), "{path}: unexpected ragdoll problems: {:?}", rag.problems);
        let dyn_n = rag.bodies.iter().filter(|b| b.object.motion == Motion::Dynamic).count();
        let anchor_n = rag.bodies.len().saturating_sub(dyn_n);
        assert!(dyn_n >= min_dyn);
        assert!(anchor_n >= min_anchor);
        assert!(rag.joints.len() >= min_joints);
        assert_eq!(
            decide_oblivion_rig_release(Some(sig), &rag, false, false),
            OblivionRigReleaseKind::AmbientHangingFixture,
            "{path} must auto-release via live physics/record classifier"
        );

        let mut phys = PhysWorld::new(PhysParams::default());
        let rag = Arc::new(prepare_oblivion_hanging_ragdoll(&rag));
        let poses = build_block_indexed_poses(path, &file, &dec, &rag, [0.0, 0.0, 200.0]);
        let report = checked_release(&mut phys, &RagdollStart {
            form_id,
            ragdoll: &rag,
            scale: 1.0,
            nodes: &poses,
            velocity: [0.0; 3],
            parts: &[],
            asleep: false,
        });
        assert_eq!(report.bodies, rag.bodies.len());
        assert_eq!(report.joints, rag.joints.len());

        let anchor_idx = rag.bodies.iter().position(|b| b.object.motion != Motion::Dynamic).unwrap();
        let anchor_pos = poses[anchor_idx].translation;
        let dyn_idx = rag
            .bodies
            .iter()
            .enumerate()
            .filter(|(_, b)| b.object.motion == Motion::Dynamic)
            .max_by(|a, b| {
                let da: f32 = (0..3).map(|k| (poses[a.0].translation[k] - anchor_pos[k]).powi(2)).sum();
                let db: f32 = (0..3).map(|k| (poses[b.0].translation[k] - anchor_pos[k]).powi(2)).sum();
                da.total_cmp(&db)
            })
            .map(|(i, _)| i)
            .unwrap();
        let before_dyn = phys.ragdoll_nodes(form_id).unwrap()[dyn_idx].unwrap().translation;
        let before_anchor = phys.ragdoll_nodes(form_id).unwrap()[anchor_idx].unwrap().translation;
        let dv = player_fixture_bump_dv(
            before_dyn,
            8.0,
            [before_dyn[0] - 16.0, before_dyn[1] - 16.0, before_dyn[2] - 64.0],
            20.0,
            128.0,
            bump_vel,
        )
        .expect("player bump should produce velocity impulse");
        assert!(phys.push_ragdoll(form_id, before_dyn, dv));
        for _ in 0..30 {
            phys.step();
        }
        let nodes_after = phys.ragdoll_nodes(form_id).unwrap();
        let after_dyn = nodes_after[dyn_idx].unwrap().translation;
        let after_anchor = nodes_after[anchor_idx].unwrap().translation;
        let moved_dyn = (0..3).map(|k| (after_dyn[k] - before_dyn[k]).powi(2)).sum::<f32>().sqrt();
        let moved_anchor = (0..3).map(|k| (after_anchor[k] - before_anchor[k]).powi(2)).sum::<f32>().sqrt();
        assert!(moved_dyn > 1.0, "{path}: bumped dynamic prop must swing (moved={moved_dyn:.3})");
        assert!(moved_anchor < 0.05, "{path}: fixed anchor must remain stationary (moved={moved_anchor:.3})");
    }

    // Synthetic BallAndSocket check.
    let bucket_bytes = vfs
        .read(r"meshes\dungeons\chargen\ropebucket01.nif")
        .expect("bucket exists")
        .expect("read bucket");
    let file = fnv_nif::NifFile::parse(&bucket_bytes, Some(&schema)).expect("parse bucket");
    let dec = Decoded::new(&file, &bucket_bytes, &schema);
    let mut rag = ragdoll(&file, &dec);
    for j in &mut rag.joints {
        j.kind = JointKind::Ball;
    }
    let poses = build_block_indexed_poses("meshes/alternate.nif", &file, &dec, &rag, [0.0, 0.0, 200.0]);
    let mut phys = PhysWorld::new(PhysParams::default());
    let rag = Arc::new(rag);
    let report = checked_release(&mut phys, &RagdollStart {
        form_id: 0x0004_981D,
        ragdoll: &rag,
        scale: 1.0,
        nodes: &poses,
        velocity: [0.0; 3],
        parts: &[],
        asleep: false,
    });
    assert_eq!(report.bodies, rag.bodies.len());
    assert_eq!(report.joints, rag.joints.len());
    let dyn_idx = rag
        .bodies
        .iter()
        .enumerate()
        .filter(|(_, b)| b.object.motion == Motion::Dynamic)
        .min_by(|a, b| poses[a.0].translation[2].total_cmp(&poses[b.0].translation[2]))
        .map(|(i, _)| i)
        .unwrap();
    let before = phys.ragdoll_nodes(0x0004_981D).unwrap()[dyn_idx].unwrap().translation;
    assert!(phys.push_ragdoll(0x0004_981D, before, [120.0, 20.0, 0.0]));
    for _ in 0..30 {
        phys.step();
    }
    let after = phys.ragdoll_nodes(0x0004_981D).unwrap()[dyn_idx].unwrap().translation;
    let moved = (0..3).map(|k| (after[k] - before[k]).powi(2)).sum::<f32>().sqrt();
    assert!(moved > 1.0, "BallAndSocket rope bucket must swing dynamically (moved={moved:.3})");
}

#[test]
fn real_bsa_hanging_nifs_joint_gap_under_2u_and_speed_bounded() {
    let Some(dir) = oblivion_data_dir() else {
        eprintln!("skipping installed-BSA hanging physics test: NVF_OBLIVION_DATA not set");
        return;
    };
    let vfs = open_oblivion_vfs(&dir);
    let schema = fnv_nif::Schema::load_dir(&repo_root().join("schemas/nif")).expect("nif schema");
    let fixtures = [
        (r"meshes\dungeons\chargen\prisoncellchains01.nif", [800.0, -400.0, 220.0], "prisoncellchains01"),
        (r"meshes\dungeons\chargen\ropebucket01.nif", [400.0, -200.0, 220.0], "ropebucket01"),
        (r"meshes\dungeons\misc\ropeskull01.nif", [600.0, -300.0, 240.0], "ropeskull01"),
        (r"meshes\dungeons\misc\roothavok01.nif", [200.0, 100.0, 260.0], "roothavok01"),
        (r"meshes\dungeons\misc\roothavok02.nif", [250.0, 120.0, 260.0], "roothavok02"),
        (r"meshes\dungeons\misc\roothavok04.nif", [300.0, 140.0, 260.0], "roothavok04"),
    ];

    let mut tested = 0usize;
    for (idx, (path, origin, label)) in fixtures.iter().enumerate() {
        let Some(Ok(bytes)) = vfs.read(path) else {
            panic!("missing required Oblivion BSA NIF: {path}");
        };
        let nif = NifFile::parse(&bytes, Some(&schema)).expect("parse hanging NIF");
        let dec = Decoded::new(&nif, &bytes, &schema);
        let raw_rag = ragdoll(&nif, &dec);
        assert_eq!(
            decide_oblivion_rig_release(Some(b"STAT"), &raw_rag, false, false),
            OblivionRigReleaseKind::AmbientHangingFixture,
            "{label}: must auto-release via live physics/record classifier"
        );

        let rag = Arc::new(prepare_oblivion_hanging_ragdoll(&raw_rag));
        let poses = build_block_indexed_poses(path, &nif, &dec, &rag, *origin);
        let anchor_idx = rag
            .bodies
            .iter()
            .position(|b| b.object.motion != Motion::Dynamic)
            .expect("hanging fixture must have fixed anchor");
        let anchor_start = poses[anchor_idx].translation;

        let mut pw = PhysWorld::new(PhysParams::default());
        let fid = 0x00CC_0001 + idx as u32;
        checked_release(&mut pw, &RagdollStart {
            form_id: fid,
            ragdoll: &rag,
            scale: 1.0,
            nodes: &poses,
            velocity: [0.0; 3],
            parts: &[],
            asleep: false,
        });

        let mut max_gap_rest = 0.0f32;
        let mut max_spd_rest = 0.0f32;
        let mut max_anchor_drift = 0.0f32;
        for _ in 0..120 {
            pw.step();
            pw.cap_ragdoll_speed(fid, 180.0, 6.0);
            let nodes = pw.ragdoll_nodes(fid).expect("ragdoll present");
            let a = nodes[anchor_idx].expect("anchor");
            let ad = (0..3).map(|k| (a.translation[k] - anchor_start[k]).powi(2)).sum::<f32>().sqrt();
            max_anchor_drift = max_anchor_drift.max(ad);
            let isos: Vec<Option<Iso>> = nodes
                .iter()
                .map(|o| o.map(|b| Iso { translation: b.translation, rotation: b.rotation }))
                .collect();
            if let Some((_, g)) = widest_joint_gap(&rag, 1.0, &[], &isos) {
                max_gap_rest = max_gap_rest.max(g);
            }
            for st in nodes.iter().flatten() {
                let v = (st.linvel[0].powi(2) + st.linvel[1].powi(2) + st.linvel[2].powi(2)).sqrt();
                max_spd_rest = max_spd_rest.max(v);
            }
        }

        let lowest_dyn = rag
            .bodies
            .iter()
            .enumerate()
            .filter(|(_, b)| b.object.motion == Motion::Dynamic)
            .min_by(|a, b| poses[a.0].translation[2].total_cmp(&poses[b.0].translation[2]))
            .map(|(i, _)| i)
            .expect("dynamic link");
        let before_pos = pw.ragdoll_nodes(fid).unwrap()[lowest_dyn].unwrap().translation;
        let dv = player_fixture_bump_dv(
            before_pos,
            10.0,
            [before_pos[0] - 18.0, before_pos[1], before_pos[2] - 48.0],
            20.0,
            128.0,
            [180.0, 0.0, 0.0],
        )
        .expect("moving player beside fixture must produce bump dv");
        assert!(pw.push_ragdoll(fid, before_pos, dv));

        let mut max_gap_bump = 0.0f32;
        let mut max_spd_bump = 0.0f32;
        let mut peak_disp = 0.0f32;
        for _ in 0..120 {
            pw.step();
            pw.cap_ragdoll_speed(fid, 180.0, 6.0);
            let nodes = pw.ragdoll_nodes(fid).expect("ragdoll present");
            let a = nodes[anchor_idx].expect("anchor");
            let ad = (0..3).map(|k| (a.translation[k] - anchor_start[k]).powi(2)).sum::<f32>().sqrt();
            max_anchor_drift = max_anchor_drift.max(ad);
            let isos: Vec<Option<Iso>> = nodes
                .iter()
                .map(|o| o.map(|b| Iso { translation: b.translation, rotation: b.rotation }))
                .collect();
            if let Some((_, g)) = widest_joint_gap(&rag, 1.0, &[], &isos) {
                max_gap_bump = max_gap_bump.max(g);
            }
            let cur = nodes[lowest_dyn].unwrap();
            peak_disp = peak_disp.max((cur.translation[0] - before_pos[0]).hypot(cur.translation[1] - before_pos[1]));
            for st in nodes.iter().flatten() {
                let v = (st.linvel[0].powi(2) + st.linvel[1].powi(2) + st.linvel[2].powi(2)).sqrt();
                max_spd_bump = max_spd_bump.max(v);
            }
        }

        pw.remove_ragdoll(fid);
        checked_release(&mut pw, &RagdollStart {
            form_id: fid,
            ragdoll: &rag,
            scale: 1.0,
            nodes: &poses,
            velocity: [0.0; 3],
            parts: &[],
            asleep: false,
        });
        let mut max_gap_reload = 0.0f32;
        let mut max_spd_reload = 0.0f32;
        for _ in 0..60 {
            pw.step();
            pw.cap_ragdoll_speed(fid, 180.0, 6.0);
            let nodes = pw.ragdoll_nodes(fid).expect("ragdoll present after reload");
            let isos: Vec<Option<Iso>> = nodes
                .iter()
                .map(|o| o.map(|b| Iso { translation: b.translation, rotation: b.rotation }))
                .collect();
            if let Some((_, g)) = widest_joint_gap(&rag, 1.0, &[], &isos) {
                max_gap_reload = max_gap_reload.max(g);
            }
            for st in nodes.iter().flatten() {
                let v = (st.linvel[0].powi(2) + st.linvel[1].powi(2) + st.linvel[2].powi(2)).sqrt();
                max_spd_reload = max_spd_reload.max(v);
            }
        }

        assert!(max_anchor_drift < 0.5, "{label}: anchor drift {max_anchor_drift:.3}u >= 0.5u");
        assert!(max_gap_rest < 2.0, "{label}: rest joint gap {max_gap_rest:.3}u >= 2.0u");
        assert!(max_gap_bump < 2.0, "{label}: bump joint gap {max_gap_bump:.3}u >= 2.0u");
        assert!(max_gap_reload < 2.0, "{label}: reload joint gap {max_gap_reload:.3}u >= 2.0u");
        assert!(max_spd_rest < 250.0, "{label}: rest speed {max_spd_rest:.1} >= 250 u/s");
        assert!(max_spd_bump < 250.0, "{label}: bump speed {max_spd_bump:.1} >= 250 u/s");
        assert!(max_spd_reload < 250.0, "{label}: reload speed {max_spd_reload:.1} >= 250 u/s");
        assert!(peak_disp >= 2.0, "{label}: must visibly swing when bumped (disp={peak_disp:.2}u)");
        tested += 1;
    }
    assert_eq!(tested, 6);
}

#[test]
fn indexed_spawn_preserves_independent_link_poses() {
    use crate::havok_objects::TrapRig;
    use bevy::prelude::*;
    use nvf_assets::model::{Rig, RigNode};
    for path in ["meshes/pendant.nif", "meshes/renomme/support.nif"] {
        let mut world = World::new();
        let parent = world.spawn_empty().id();
        let blocks = [41, 27, 91, 14];
        let rig = Rig {
            nodes: [Some("root"), Some("link"), Some("link"), None]
                .into_iter()
                .enumerate()
                .map(|(i, name)| RigNode {
                    name: name.map(str::to_owned),
                    parent: (i > 0).then_some(0),
                    local: Transform::from_xyz(i as f32, 0., 0.),
                    ..Default::default()
                })
                .collect(),
            shapes: vec![],
            idle: None,
            door: None,
            groups: vec![],
            effect: None,
        };
        let (_, _, names, entities) =
            rig.spawn_indexed(&mut world.commands(), parent, Transform::IDENTITY, path, 0., None);
        world.flush();
        assert_eq!(names.len(), 2);
        let trap = TrapRig::indexed(7, path, &blocks, &entities);
        let mut rag = Ragdoll::default();
        for i in [2, 1, 3] {
            let mut body = synth_body(blocks[i], Motion::Dynamic, 1.);
            body.object.node = rig.nodes[i].name.clone();
            rag.bodies.push(body);
        }
        let pose = |e| {
            Some(Iso {
                translation: world.get::<Transform>(e)?.translation.to_array(),
                ..Iso::IDENTITY
            })
        };
        assert!(trap.bind(&rag, |_| None).is_none());
        let incomplete = TrapRig::indexed(8, path, &blocks, &entities[..3]);
        assert!(incomplete.bind(&rag, pose).is_none());
        let bound = trap.bind(&rag, pose).expect("all links bind by source block");
        for (i, index) in [2, 1, 3].into_iter().enumerate() {
            assert_eq!(bound.moving[i], Some(entities[index]));
            assert_eq!(bound.poses[i].translation[0], index as f32);
        }
    }
}

fn exercise_release(fail: bool, disabled: bool) {
    use nvf_assets::anim_play::{Clip, Playing};
    let mut ecs = bevy::prelude::World::new();
    let clip = Clip::from_controllers(vec![], vec![], vec![]);
    let root = ecs.spawn(Playing::new("rig", &clip, |_| None)).id();
    let mut phys = PhysWorld::new(PhysParams::default());
    let id = 781;
    let mut held = synth_body(4, Motion::Keyframed, 1.).object;
    held.layer = fnv_phys::layers::ANIM_STATIC;
    let pose = fnv_phys::RefPose {
        form_id: id,
        position: [0.; 3],
        rotation: Iso::IDENTITY.rotation,
        scale: 1.,
    };
    phys.add_ref(&pose, &[held]);
    assert!(phys.ref_object_keyframed(id, 0));
    if disabled {
        assert_eq!(phys.set_ref_keyframed_solid(id, false), 1);
    }
    let mut body = synth_body(4, Motion::Dynamic, 1.);
    if fail {
        body.object.shape = Shape::Sphere { radius: -1. }.into();
    }
    let rag = Arc::new(Ragdoll {
        bodies: vec![synth_body(3, Motion::Dynamic, 1.), body],
        ..Default::default()
    });
    let start = RagdollStart {
        form_id: id,
        ragdoll: &rag,
        scale: 1.,
        nodes: &[Iso::IDENTITY; 2],
        velocity: [0.; 3],
        parts: &[],
        asleep: false,
    };
    let result = crate::havok_objects::release_object(&mut phys, &start, true, || {
        ecs.commands().entity(root).remove::<Playing>();
    });
    ecs.flush();
    assert_eq!(ecs.get::<Playing>(root).is_some(), fail);
    if fail {
        assert!(result.is_err());
    } else {
        let (_, release) = result.unwrap();
        assert!(phys.has_ragdoll(id));
        assert_eq!(phys.set_ref_keyframed_solid(id, false), 0);
        ecs.despawn(root);
        release.despawn(&mut phys);
    }
    assert!(!phys.has_ragdoll(id));
    assert_eq!(phys.set_ref_keyframed_solid(id, false), usize::from(!disabled));
}
#[test]
fn failed_release_keeps_animation_and_collision() {
    exercise_release(true, false);
    exercise_release(true, true);
}
#[test]
fn visual_despawn_restores_only_previously_enabled_collision() {
    exercise_release(false, true);
    exercise_release(false, false);
}
#[test]
fn partial_build_rejection_is_oblivion_only_while_fnv_retains_partial_release() {
    let mut phys = PhysWorld::new(PhysParams::default());
    let id = 782;
    let mut bad = synth_body(4, Motion::Dynamic, 1.);
    bad.object.shape = Shape::Sphere { radius: -1. }.into();
    let rag = Arc::new(Ragdoll {
        bodies: vec![synth_body(3, Motion::Dynamic, 1.), bad],
        ..Default::default()
    });
    let start = RagdollStart {
        form_id: id,
        ragdoll: &rag,
        scale: 1.,
        nodes: &[Iso::IDENTITY; 2],
        velocity: [0.; 3],
        parts: &[],
        asleep: false,
    };

    // Oblivion (`strict_complete = true`) rejects partial builds and rolls back.
    assert!(crate::havok_objects::release_object(&mut phys, &start, true, || {}).is_err());
    assert!(!phys.has_ragdoll(id));

    // New Vegas (`strict_complete = false`) retains partial-build acceptance from main.
    let (report, release) = crate::havok_objects::release_object(&mut phys, &start, false, || {})
        .expect("FNV partial build must remain accepted");
    assert_eq!(report.bodies, 1);
    assert!(!report.errors.is_empty());
    assert!(phys.has_ragdoll(id));
    release.despawn(&mut phys);
    assert!(!phys.has_ragdoll(id));
}
#[test]
fn failed_rig_memory_prevents_per_frame_retries_and_resets_on_despawn() {
    let mut ecs = bevy::prelude::World::new();
    let root_a = ecs.spawn_empty().id();
    let root_b = ecs.spawn_empty().id();
    let mut mem = crate::havok_objects::FailedRigReleases::default();
    let mut attempts = 0u32;

    // Simulate 5 frames for the same broken placement: fails once, skipped on frames 2..5.
    for _ in 0..5 {
        if !mem.is_failed(900, root_a) {
            attempts += 1;
            mem.mark_failed(900, root_a);
        }
    }
    assert_eq!(attempts, 1, "failed placement must not retry or spam warnings every frame");
    // Unrelated placement of the same model path is never poisoned.
    assert!(!mem.is_failed(901, root_b));

    // Despawning the failed entity prunes its entry so a streamed-in replacement gets a fresh try.
    ecs.despawn(root_a);
    mem.prune(|e| ecs.get_entity(e).is_ok());
    assert!(!mem.is_failed(900, root_a));
    assert!(!mem.is_failed(900, root_b));
}
#[test]
fn streamed_replacement_does_not_inherit_old_collision_handoff() {
    let mut world = PhysWorld::new(PhysParams::default());
    let mut link = synth_body(9, Motion::Keyframed, 1.).object;
    link.layer = fnv_phys::layers::ANIM_STATIC;
    let pose = fnv_phys::RefPose {
        form_id: 54,
        position: [0.; 3],
        rotation: Iso::IDENTITY.rotation,
        scale: 1.,
    };
    world.add_ref(&pose, std::slice::from_ref(&link));
    let held = world.suspend_keyframes(pose.form_id);
    assert!(world.remove_ref(pose.form_id));
    world.add_ref(&pose, &[link]);
    assert_eq!(world.set_ref_keyframed_solid(pose.form_id, false), 1);
    world.resume_keyframes(held);
    assert_eq!(world.set_ref_keyframed_solid(pose.form_id, false), 0);
}
