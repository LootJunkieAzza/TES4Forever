//! Structural first-person selection. Shape labels and Fallout partition numbers
//! do not specify which TES4 vertices belong to the arms.
use super::mesh_vertex_count_if_readable;
use bevy::mesh::{Indices, Mesh, PrimitiveTopology, VertexAttributeValues};
use nvf_assets::actor::{PartShape, PreparedSkeleton};

/// Match `Scb` node prefix on the shape or its ancestors
/// [observed: 2026-12-22, TES IV: Oblivion GOTY Deluxe 1.2.0416 (GOG),
/// `Oblivion - Meshes.bsa` (v103, flags `0x787`): 18/60 of the first 60 lowercase path-sorted weapon NIFs
/// contain `Scb` or `Scb:` strings].
pub fn scabbard_node(name: &str) -> bool {
    name.split(':').next().is_some_and(|prefix| prefix.eq_ignore_ascii_case("Scb"))
}

pub fn weapon_part_visible(never: bool, scabbard: bool, in_hand: bool, enabled: bool) -> bool {
    enabled && !(never || scabbard && in_hand)
}

/// [design] In TES4 Oblivion, drop the unarmed base idle (`TAG_IDLE`) when a
/// full-body weapon stance (`tag_aim..tag_aim + 3` with positive weight) is active
/// so two full-body idles do not blend together. Keep the base idle if no stance
/// clip is present (e.g. custom rigs or unarmed).
pub fn should_drop_base_idle_for_stance<I>(oblivion: bool, layers: I, tag_aim: u32) -> bool
where
    I: IntoIterator<Item = (u32, f32)>,
{
    oblivion
        && layers
            .into_iter()
            .any(|(tag, weight)| (tag_aim..tag_aim + 3).contains(&tag) && weight > 0.0)
}

/// Choose the rig's main body clip index from `(tag, weight)` layers for animation
/// state queries (`rig.active_clip`): locomotion/jump/turn first, else standing
/// `tag_idle`, else the strongest active stance clip (`tag_aim..tag_aim + 3` with
/// positive weight, e.g. TES4 standing with weapon drawn after `tag_idle` is dropped).
pub fn select_main_body_clip<I>(
    layers: I,
    tag_jump: u32,
    tag_move: u32,
    tag_turn: u32,
    tag_idle: u32,
    tag_aim: u32,
) -> Option<usize>
where
    I: IntoIterator<Item = (u32, f32)>,
{
    let mut locomotion: Option<(usize, f32)> = None;
    let mut idle: Option<usize> = None;
    let mut stance: Option<(usize, f32)> = None;
    for (idx, (tag, weight)) in layers.into_iter().enumerate() {
        if tag == tag_jump || (tag_move..tag_move + 4).contains(&tag) || tag == tag_turn {
            if locomotion.is_none_or(|(_, best)| weight.total_cmp(&best).is_ge()) {
                locomotion = Some((idx, weight));
            }
        } else if tag == tag_idle && idle.is_none() {
            idle = Some(idx);
        } else if (tag_aim..tag_aim + 3).contains(&tag) && weight > 0.0
            && stance.is_none_or(|(_, best)| weight.total_cmp(&best).is_ge())
        {
            stance = Some((idx, weight));
        }
    }
    locomotion
        .map(|(i, _)| i)
        .or(idle)
        .or_else(|| stance.map(|(i, _)| i))
}

pub enum ArmMesh {
    All(Box<Mesh>),
    Mixed { arms: Box<Mesh>, body: Box<Mesh> },
    NoArm,
    Unreadable,
}

/// [observed: 2006 GOG GOTY Deluxe v1.2.0416, Meshes BSA v103] The six
/// length-prefixed joint names occur in the first-person and both standard
/// third-person skeleton NIFs. Resolve ancestry on the loaded rig.
/// [design] Walk the same joint mapping as skin binding. Standard arm nodes
/// establish a role inherited by fingers, twists and custom descendants.
pub fn oblivion_arm_joint(skeleton: &PreparedSkeleton, bone: &str) -> bool {
    let Some(mut index) = skeleton.by_name.get(bone).copied() else {
        return false;
    };
    for _ in 0..skeleton.names.len() {
        if matches!(
            skeleton.names.get(index).and_then(Option::as_deref),
            Some(
                "Bip01 L UpperArm"
                    | "Bip01 R UpperArm"
                    | "Bip01 L Forearm"
                    | "Bip01 R Forearm"
                    | "Bip01 L Hand"
                    | "Bip01 R Hand"
            )
        ) {
            return true;
        }
        let Some(&Some(parent)) = skeleton.parents.get(index) else {
            return false;
        };
        index = parent;
    }
    false
}

fn indexed_copy(cpu: &Mesh, indices: Vec<u32>) -> Option<Box<Mesh>> {
    let indices = match cpu.try_indices().ok()? {
        Indices::U16(_) => Indices::U16(
            indices
                .into_iter()
                .map(u16::try_from)
                .collect::<Result<_, _>>()
                .ok()?,
        ),
        Indices::U32(_) => Indices::U32(indices),
    };
    Some(Box::new(
        cpu.clone().try_with_inserted_indices(indices).ok()?,
    ))
}

/// [design] A triangle belongs to the sleeve when at least two vertices have
/// a dominant positive influence from the arm hierarchy.
pub fn oblivion_arm_only_mesh(
    cpu: &Mesh,
    bones: &[String],
    is_arm: impl Fn(&str) -> bool,
) -> ArmMesh {
    if cpu.primitive_topology() != PrimitiveTopology::TriangleList {
        return ArmMesh::Unreadable;
    }
    let (
        Some(count),
        Ok(VertexAttributeValues::Float32x3(positions)),
        Ok(VertexAttributeValues::Uint16x4(joints)),
        Ok(VertexAttributeValues::Float32x4(weights)),
        Ok(indices),
    ) = (
        mesh_vertex_count_if_readable(cpu),
        cpu.try_attribute(Mesh::ATTRIBUTE_POSITION),
        cpu.try_attribute(Mesh::ATTRIBUTE_JOINT_INDEX),
        cpu.try_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT),
        cpu.try_indices(),
    )
    else {
        return ArmMesh::Unreadable;
    };
    if count != positions.len()
        || count != joints.len()
        || count != weights.len()
        || indices.is_empty()
        || !indices.len().is_multiple_of(3)
    {
        return ArmMesh::Unreadable;
    }
    let roles: Vec<_> = bones.iter().map(|name| is_arm(name)).collect();
    let arm_vertex = |v: usize| -> Option<bool> {
        let mut best = 0.0;
        let mut role = None;
        for (&j, &w) in joints.get(v)?.iter().zip(weights.get(v)?) {
            if !w.is_finite() || w < 0.0 {
                return None;
            }
            if w > 0.0 {
                let arm = *roles.get(usize::from(j))?;
                if w > best {
                    best = w;
                    role = Some(arm);
                } else if w == best && !arm {
                    role = Some(false);
                }
            }
        }
        role
    };
    let mut arms = Vec::new();
    let mut body = Vec::new();
    let mut iter = indices.iter();
    while let Some(a) = iter.next() {
        let (Some(b), Some(c)) = (iter.next(), iter.next()) else {
            return ArmMesh::Unreadable;
        };
        let [Some(x), Some(y), Some(z)] = [a, b, c].map(arm_vertex) else {
            return ArmMesh::Unreadable;
        };
        let out = if u8::from(x) + u8::from(y) + u8::from(z) >= 2 {
            &mut arms
        } else {
            &mut body
        };
        out.extend([a as u32, b as u32, c as u32]);
    }
    if arms.is_empty() {
        return ArmMesh::NoArm;
    }
    if body.is_empty() {
        return ArmMesh::All(Box::new(cpu.clone()));
    }
    match (indexed_copy(cpu, arms), indexed_copy(cpu, body)) {
        (Some(arms), Some(body)) => ArmMesh::Mixed { arms, body },
        _ => ArmMesh::Unreadable,
    }
}

/// Partition indices define drawable geometry. A partition can include both
/// arm and torso triangles, so classify its vertices independently of the slot code.
pub fn oblivion_arm_shape(cpu: &Mesh, shape: &PartShape, skeleton: &PreparedSkeleton) -> ArmMesh {
    if shape.cap {
        return ArmMesh::NoArm;
    }
    let Some((_, bones)) = &shape.skin else {
        return ArmMesh::Unreadable;
    };
    let partitions = &shape.partitions;
    let classify = |mesh| oblivion_arm_only_mesh(mesh, bones, |b| oblivion_arm_joint(skeleton, b));
    if partitions.is_empty() {
        return classify(cpu);
    }
    if !super::mesh_can_mutate_vertices(cpu) || cpu.try_attributes().is_err() {
        return ArmMesh::Unreadable;
    }
    let mut seen = std::collections::HashSet::new();
    let mut indices = Vec::new();
    for part in partitions
        .iter()
        .filter(|p| !p.cap && !p.indices.is_empty())
    {
        let (triangles, extra) = part.indices.as_chunks::<3>();
        if !extra.is_empty() {
            return ArmMesh::Unreadable;
        }
        for tri in triangles {
            if seen.insert(*tri) {
                indices.extend_from_slice(tri);
            }
        }
    }
    if indices.is_empty() {
        return ArmMesh::NoArm;
    }
    match indexed_copy(cpu, indices) {
        Some(mesh) => classify(&mesh),
        None => ArmMesh::Unreadable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::RenderAssetUsages;
    use nvf_assets::actor::Partition;

    fn rig() -> PreparedSkeleton {
        let mut rig = PreparedSkeleton::default();
        for (name, parent) in [
            ("Spine", None),
            ("Bip01 L Forearm", Some(0)),
            ("Poignet", Some(1)),
            ("Forearmored torso", Some(0)),
        ] {
            rig.by_name.insert(name.into(), rig.names.len());
            rig.names.push(Some(name.into()));
            rig.parents.push(parent);
        }
        rig
    }

    fn mesh(indices: Indices) -> Mesh {
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[1.0, 2.0, 3.0]; 6]);
        m.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.5, 0.5]; 6]);
        m.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(vec![[0, 1, 0, 0]; 6]),
        );
        m.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_WEIGHT,
            vec![
                [0.8, 0.2, 0., 0.],
                [1., 0., 0., 0.],
                [0., 1., 0., 0.],
                [1., 0., 0., 0.],
                [0., 1., 0., 0.],
                [0.1, 0.9, 0., 0.],
            ],
        );
        m.insert_indices(indices);
        m
    }

    fn classify(m: &Mesh, cap: bool, parts: &[Partition]) -> ArmMesh {
        let mut shape = PartShape::fixture(
            "Sleeve",
            Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all()),
            parts.to_vec(),
            vec!["Poignet".into(), "Forearmored torso".into()],
        );
        shape.cap = cap;
        oblivion_arm_shape(m, &shape, &rig())
    }

    #[test]
    fn arm_selection_ignores_duplicate_missing_and_deceptive_shape_names() {
        let mut shape = PartShape::fixture(
            "UpperBody:0",
            mesh(Indices::U16(vec![0, 1, 2])),
            vec![],
            vec!["Poignet".into(), "Spine".into()],
        );
        let skeleton = rig();
        for name in [
            Some("UpperBody:0"),
            Some("Manche"),
            None,
            Some("Arms_Sleeve"),
        ] {
            shape.name = name.map(String::from);
            assert!(matches!(
                oblivion_arm_shape(&shape.cpu, &shape, &skeleton),
                ArmMesh::All(_)
            ));
            let mut torso = shape.clone();
            std::sync::Arc::make_mut(&mut torso.cpu)
                .insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, vec![[0., 1., 0., 0.]; 6]);
            assert!(matches!(
                oblivion_arm_shape(&torso.cpu, &torso, &skeleton),
                ArmMesh::NoArm
            ));
        }
        assert!(!oblivion_arm_joint(&skeleton, "Missing Hand"));
    }

    #[test]
    fn mixed_sleeve_keeps_index_width_attributes_and_complement() {
        for indices in [
            Indices::U16((0..6).collect()),
            Indices::U32((0..6).collect()),
        ] {
            let m = mesh(indices);
            let ArmMesh::Mixed { arms, body } = classify(&m, false, &[]) else {
                panic!("expected split")
            };
            for (part, want) in [(arms, [0, 1, 2]), (body, [3, 4, 5])] {
                assert_eq!(part.indices().unwrap().iter().collect::<Vec<_>>(), want);
                assert_eq!(
                    std::mem::discriminant(part.indices().unwrap()),
                    std::mem::discriminant(m.indices().unwrap())
                );
                assert_eq!(part.count_vertices(), 6);
                assert_eq!(
                    part.attribute(Mesh::ATTRIBUTE_UV_0),
                    m.attribute(Mesh::ATTRIBUTE_UV_0)
                );
                assert_eq!(
                    part.attribute(Mesh::ATTRIBUTE_POSITION),
                    m.attribute(Mesh::ATTRIBUTE_POSITION)
                );
            }
        }
    }

    #[test]
    fn partition_coverage_excludes_caps_and_duplicate_triangles() {
        let m = mesh(Indices::U32((0..6).collect()));
        let part = |cap, indices| Partition {
            body_part: 5,
            cap,
            indices,
        };
        let arm = part(false, vec![0, 1, 2]);
        let torso = part(false, vec![3, 4, 5]);
        assert!(matches!(classify(&m, true, &[]), ArmMesh::NoArm));
        assert!(matches!(classify(&m, false, &[torso]), ArmMesh::NoArm));
        let parts = [part(true, vec![3, 4, 5]), arm.clone(), arm];
        let ArmMesh::All(arms) = classify(&m, false, &parts) else {
            panic!("sleeve missing")
        };
        assert_eq!(arms.indices().unwrap().len(), 3);
        assert!(matches!(
            classify(&m, false, &[part(false, vec![0, 1])]),
            ArmMesh::Unreadable
        ));
    }

    #[test]
    fn invalid_weights_joints_indices_and_extracted_meshes_fail_closed() {
        for weight in [0., f32::NAN, f32::INFINITY, -1.] {
            let mut m = mesh(Indices::U16(vec![0, 1, 2]));
            m.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, vec![[weight, 0., 0., 0.]; 6]);
            assert!(matches!(classify(&m, false, &[]), ArmMesh::Unreadable));
        }
        let mut m = mesh(Indices::U16(vec![0, 1, 2]));
        m.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(vec![[99, 1, 0, 0]; 6]),
        );
        assert!(matches!(classify(&m, false, &[]), ArmMesh::Unreadable));
        for indices in [vec![0, 1, 99], vec![0, 1]] {
            assert!(matches!(
                classify(&mesh(Indices::U32(indices)), false, &[]),
                ArmMesh::Unreadable
            ));
        }
        let mut gpu = mesh(Indices::U32(vec![0, 1, 2]));
        gpu.asset_usage = RenderAssetUsages::RENDER_WORLD;
        let _ = gpu.take_gpu_data();
        assert!(matches!(classify(&gpu, false, &[]), ArmMesh::Unreadable));
        let lines = Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::all());
        assert!(matches!(classify(&lines, false, &[]), ArmMesh::Unreadable));
    }

    #[test]
    fn weapon_scabbard_visibility_respects_clip_state() {
        for drawn in [false, true, false] {
            assert_eq!(
                weapon_part_visible(false, scabbard_node("Scb:1"), drawn, true),
                !drawn
            );
            assert!(weapon_part_visible(
                false,
                scabbard_node("ScbDecoration"),
                drawn,
                true
            ));
            assert!(!weapon_part_visible(false, false, drawn, false));
        }
    }

    #[test]
    fn standing_with_weapon_drawn_keeps_active_main_clip() {
        const IDLE: u32 = 1;
        const MOVE: u32 = 2;
        const JUMP: u32 = 6;
        const TURN: u32 = 7;
        const AIM: u32 = 10;

        // Oblivion standing with weapon drawn: base idle is dropped for the active
        // full-body stance clip, and main-clip selection falls back to that stance clip
        // rather than reporting None.
        let mut want = vec![(IDLE, 1.0_f32), (AIM, 1.0_f32)];
        assert!(should_drop_base_idle_for_stance(true, want.iter().copied(), AIM));
        want.retain(|&(tag, _)| tag != IDLE);
        assert_eq!(
            select_main_body_clip(want.iter().copied(), JUMP, MOVE, TURN, IDLE, AIM),
            Some(0),
            "standing with weapon drawn must report the active stance clip, not None"
        );

        // Moving with weapon drawn still prefers the highest-weight locomotion clip.
        let moving = [(MOVE, 0.4), (MOVE + 1, 0.8), (AIM, 1.0)];
        assert_eq!(
            select_main_body_clip(moving, JUMP, MOVE, TURN, IDLE, AIM),
            Some(1)
        );

        // Unarmed or custom rig without a stance clip retains and selects base idle.
        let unarmed = [(IDLE, 1.0)];
        assert!(!should_drop_base_idle_for_stance(true, unarmed, AIM));
        assert_eq!(
            select_main_body_clip(unarmed, JUMP, MOVE, TURN, IDLE, AIM),
            Some(0)
        );

        // New Vegas keeps both IDLE and AIM and continues selecting IDLE.
        let fnv = [(IDLE, 1.0), (AIM, 1.0)];
        assert!(!should_drop_base_idle_for_stance(false, fnv, AIM));
        assert_eq!(
            select_main_body_clip(fnv, JUMP, MOVE, TURN, IDLE, AIM),
            Some(0)
        );

        // A zero-weight stance clip never drops base idle and is never selected as fallback.
        assert!(!should_drop_base_idle_for_stance(true, [(IDLE, 1.0), (AIM, 0.0)], AIM));
        assert_eq!(
            select_main_body_clip([(AIM, 0.0)], JUMP, MOVE, TURN, IDLE, AIM),
            None
        );
    }
}
