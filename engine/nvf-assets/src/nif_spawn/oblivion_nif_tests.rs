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
