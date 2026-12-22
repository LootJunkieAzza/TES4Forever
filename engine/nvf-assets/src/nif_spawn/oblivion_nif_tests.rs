#[test]
fn oblivion_nif_properties_and_frames() {
    use fnv_nif::Value as V;
    let block = |fields: Vec<(&str, V)>| Struct {
        fields: fields.into_iter().map(|(k, v)| (k.into(), v)).collect(),
    };
    let source = |name: &str| {
        block(vec![(
            "file_name",
            V::Str {
                index: None,
                text: Some(name.into()),
            },
        )])
    };
    let mut d = Decoded {
        lineage: [
            "NiTriShape",
            "NiVertexColorProperty",
            "NiMaterialProperty",
            "NiTexturingProperty",
            "NiSourceTexture",
            "NiFlipController",
            "NiSourceTexture",
            "NiSourceTexture",
        ]
        .map(|s| vec![s.to_owned()])
        .to_vec(),
        blocks: vec![
            Ok(block(vec![("properties", V::RefList(vec![1, 2, 3]))])),
            Ok(block(vec![
                ("vertex_mode", V::Int(2)),
                ("lighting_mode", V::Int(0)),
            ])),
            Ok(block(vec![(
                "diffuse_color",
                V::Floats(vec![0.3, 0.5, 0.7]),
            )])),
            Ok(block(vec![
                (
                    "glow_texture",
                    V::Struct(block(vec![("source", V::Ref(4))])),
                ),
                ("controller", V::Ref(5)),
            ])),
            Ok(source("flame_g.dds")),
            Ok(block(vec![
                ("texture_slot", V::Int(0)),
                ("sources", V::RefList(vec![6, 7])),
                ("stop_time", V::Float(1.)),
            ])),
            Ok(source("a.dds")),
            Ok(source("b.dds")),
        ],
    };
    let mut glow = d.blocks[5].clone().unwrap();
    glow.fields.push(("texture_slot".into(), V::Int(4)));
    d.blocks.push(Ok(glow));
    d.lineage.push(vec!["NiFlipController".into()]);
    d.blocks[5]
        .as_mut()
        .unwrap()
        .fields
        .push(("next_controller".into(), V::Ref(8)));
    let mut p = Props {
        material_alpha: Some(0.4),
        ..default()
    };
    oblivion_nif::apply(&mut p, &d, &[0]);
    assert!(p.unlit && p.vertex_alpha);
    assert_eq!(clean_vertex_color([0.2; 4], p.vertex_alpha)[3], 0.2);
    assert_eq!(p.glow.as_deref(), Some("flame_g.dds"));
    let mut source = RecordTextures::default();
    let (m, _) = shape_material_with(&p, &mut triangle(), &mut source, Tangents::Generate);
    assert_eq!(m.base.base_color, Color::linear_rgba(0.3, 0.5, 0.7, 0.4));
    assert!(m.base.emissive_texture.is_some());
    assert_eq!(m.base.emissive, LinearRgba::WHITE);
    let anim = m.extension.oblivion_flip.unwrap();
    assert!(anim.changes(&m.base, 0.49).iter().all(Option::is_none));
    assert!(anim.changes(&m.base, 0.5).iter().all(Option::is_some));
    assert!(anim.changes(&m.base, 1.).iter().all(Option::is_none));
    d.blocks[1].as_mut().unwrap().fields[0].1 = V::Int(0);
    let mut alpha = Props {
        alpha: Some((1, 0)),
        ..default()
    };
    oblivion_nif::apply(&mut alpha, &d, &[0]);
    assert!(alpha.vertex_alpha);
    let mut shader = Props {
        shader: true,
        alpha: Some((1, 0)),
        ..default()
    };
    oblivion_nif::apply(&mut shader, &d, &[0]);
    assert!(!shader.vertex_alpha && !shader.unlit && shader.tes4.is_none());
}

#[test]
fn tes4_root_rotation_bakes_icwalldoor_and_skips_fnv_or_lod() {
    use fnv_nif::header::V20_0_0_5;
    // ICWallDoor01.NIF (v10.2.0.0) stores a 90° Z rotation on root NiNode[0].
    let v10_2 = 0x0A02_0000;
    let v20_2 = 0x1402_0007;
    let rot90 = Affine3A::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let baked = oblivion_nif::root_rotation_for_shapes(v10_2, true, false, rot90);
    assert!(baked.is_some(), "TES4 non-identity root rotation must bake into shapes");
    let v = baked.unwrap().transform_point3(Vec3::new(64.0, 0.0, 0.0));
    assert!(v.x.abs() < 1e-4 && (v.y - 64.0).abs() < 1e-4);
    assert!(oblivion_nif::root_rotation_for_shapes(V20_0_0_5, true, false, rot90).is_some());

    // Identity root, FNV NIF (v20.2.0.7), non-Oblivion game, and LOD NIFs stay untouched.
    assert!(oblivion_nif::root_rotation_for_shapes(v10_2, true, false, Affine3A::IDENTITY).is_none());
    assert!(oblivion_nif::root_rotation_for_shapes(v20_2, true, false, rot90).is_none());
    assert!(oblivion_nif::root_rotation_for_shapes(v10_2, false, false, rot90).is_none());
    assert!(oblivion_nif::root_rotation_for_shapes(v10_2, true, true, rot90).is_none());
}

#[test]
fn tes4_normal_alpha_specular_override_activates_only_with_normal_map() {
    let mut p = Props {
        oblivion_texturing: true,
        specular: true,
        ..default()
    };
    let with_mask = oblivion_nif::specular_override(&p, true, false, 32.0);
    assert!(with_mask.is_some());
    let (refl, bind_spec, rough) = with_mask.unwrap();
    assert!(bind_spec && refl > 1.0 && rough < 0.85, "masked specular should bind alpha mask: refl={refl} rough={rough}");

    let unmasked = oblivion_nif::specular_override(&p, true, true, 32.0).unwrap();
    assert!(!unmasked.1 && unmasked.0 > 0.0 && unmasked.0 < 1.0);

    // Without normal map or with FNV shader property, returns None.
    assert!(oblivion_nif::specular_override(&p, false, false, 32.0).is_none());
    p.shader = true;
    assert!(oblivion_nif::specular_override(&p, true, false, 32.0).is_none());
}
