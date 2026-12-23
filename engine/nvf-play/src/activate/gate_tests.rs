use super::*;
use crate::script::ScriptState;
use fnv_esm::raw::{write_subrecords, Subrecord};
use fnv_esm::Plugin;
use fnv_sim::{SimConfig, World as SimWorld};

fn sub(sig: &[u8; 4], data: &[u8]) -> Subrecord {
    Subrecord {
        sig: *sig,
        data: data.to_vec(),
        extended: false,
    }
}

fn rec20(sig: &[u8; 4], id: u32, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(20 + body.len());
    out.extend_from_slice(sig);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(body);
    out
}

fn grup(label: [u8; 4], kind: u32, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(20 + body.len());
    out.extend_from_slice(b"GRUP");
    out.extend_from_slice(&((20 + body.len()) as u32).to_le_bytes());
    out.extend_from_slice(&label);
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(body);
    out
}

#[test]
fn deceptive_and_renamed_activators_never_dispatch_by_edid_and_run_on_activate_script() {
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let fn_table =
        fnv_script::FunctionTable::load(&repo_root.join("schemas/script/functions.json"))
            .expect("function table");

    struct GlobEnv(u32);
    impl fnv_script::compile::Env for GlobEnv {
        fn form(&self, name: &str) -> Option<fnv_script::compile::FormInfo> {
            name.eq_ignore_ascii_case("SynthActiHits")
                .then_some(fnv_script::compile::FormInfo {
                    form: self.0,
                    sig: *b"GLOB",
                })
        }
        fn info(&self, _: u32) -> Option<fnv_script::compile::FormInfo> {
            None
        }
        fn editor_id(&self, _: u32) -> Option<String> {
            None
        }
        fn local_form(&self, _: u32) -> Option<u32> {
            None
        }
        fn script_vars(&self, _: u32) -> Option<Vec<fnv_script::VarDecl>> {
            None
        }
    }

    let glob_id = 0x0000_4001u32;
    let scpt_id = 0x0000_3001u32;
    let src = "scn SynthActiScript\nBegin OnActivate\n  set SynthActiHits to SynthActiHits + 1\nEnd\n";
    let compiled = fnv_script::compile::compile(src, &fn_table, &GlobEnv(glob_id), None);
    assert!(compiled.errors().next().is_none(), "{:?}", compiled.diags);
    let mut schr = [0u8; 20];
    schr[4..8].copy_from_slice(&(compiled.refs.len() as u32).to_le_bytes());
    schr[8..12].copy_from_slice(&(compiled.bytes.len() as u32).to_le_bytes());
    schr[12..16].copy_from_slice(&(compiled.variables.len() as u32).to_le_bytes());
    let mut scpt_subs = vec![
        sub(b"EDID", b"SynthActiScript\0"),
        sub(b"SCHR", &schr),
        sub(b"SCDA", &compiled.bytes),
        sub(b"SCTX", src.as_bytes()),
    ];
    for r in &compiled.refs {
        match r {
            fnv_script::unit::RefSlot::Form(f) | fnv_script::unit::RefSlot::Unmapped(f) => {
                scpt_subs.push(sub(b"SCRO", &f.to_le_bytes()));
            }
            fnv_script::unit::RefSlot::Local(v) => {
                scpt_subs.push(sub(b"SCRV", &v.to_le_bytes()));
            }
        }
    }

    let cases = [
        (0x0000_1001u32, 0x0000_2001u32, "AyleidWellSyntheticA"),
        (0x0000_1002u32, 0x0000_2002u32, "DoomstoneSyntheticB"),
        (0x0000_1003u32, 0x0000_2003u32, "RunestoneSyntheticC"),
        (0x0000_1004u32, 0x0000_2004u32, "ARTrapSyntheticD"),
        (0x0000_1005u32, 0x0000_2005u32, "SynthRenamedPillar01"),
    ];
    let mut actis = Vec::new();
    let mut refrs = Vec::new();
    for (base_id, ref_id, edid) in cases {
        let mut ez = edid.as_bytes().to_vec();
        ez.push(0);
        actis.extend(rec20(
            b"ACTI",
            base_id,
            &write_subrecords(&[
                sub(b"EDID", &ez),
                sub(b"FULL", &ez),
                sub(b"SCRI", &scpt_id.to_le_bytes()),
            ]),
        ));
        refrs.extend(rec20(
            b"REFR",
            ref_id,
            &write_subrecords(&[
                sub(b"NAME", &base_id.to_le_bytes()),
                sub(b"DATA", &[0u8; 24]),
            ]),
        ));
    }

    let cell_id = 0x0000_0500u32;
    let cell_rec = rec20(
        b"CELL",
        cell_id,
        &write_subrecords(&[sub(b"EDID", b"ActiCell\0"), sub(b"DATA", &[1u8])]),
    );
    let cell_children = grup(
        cell_id.to_le_bytes(),
        6,
        &grup(cell_id.to_le_bytes(), 9, &refrs),
    );
    let cell_group = grup(
        *b"CELL",
        0,
        &grup(
            0u32.to_le_bytes(),
            2,
            &grup(0u32.to_le_bytes(), 3, &[cell_rec, cell_children].concat()),
        ),
    );
    let mut bytes = Vec::new();
    // TES4 header (20-byte records)
    let hedr = [0.8f32.to_le_bytes().as_slice(), &0u32.to_le_bytes(), &0u32.to_le_bytes()].concat();
    bytes.extend(rec20(b"TES4", 0, &write_subrecords(&[sub(b"HEDR", &hedr)])));
    bytes.extend(grup(
        *b"GLOB",
        0,
        &rec20(
            b"GLOB",
            glob_id,
            &write_subrecords(&[
                sub(b"EDID", b"SynthActiHits\0"),
                sub(b"FNAM", b"f"),
                sub(b"FLTV", &0.0f32.to_le_bytes()),
            ]),
        ),
    ));
    bytes.extend(grup(*b"SCPT", 0, &rec20(b"SCPT", scpt_id, &write_subrecords(&scpt_subs))));
    bytes.extend(grup(*b"ACTI", 0, &actis));
    bytes.extend(cell_group);

    let mut script = ScriptState::over_plugins(&[Plugin::parse(&bytes, "ActiDispatch.esm".into()).unwrap()]);
    let rt = script.rt.as_mut().unwrap();
    let mut sim = SimState {
        forms: rt.game.world.forms,
        refs: rt.game.world.placed,
        world: SimWorld::new(rt.game.world.forms, rt.game.world.placed, SimConfig::default()),
    };

    for (idx, (_, ref_id, edid)) in cases.iter().enumerate() {
        assert_eq!(
            classify_oblivion_target_inner(&sim, script.rt.as_ref().map(|r| &r.game), *ref_id, &Action::Activate),
            None,
            "ACTI with EDID {edid:?} must never be intercepted by an EDID classifier"
        );
        let res = crate::script::script_activate_by_hand(Some(&mut script), &mut sim, *ref_id);
        assert!(
            matches!(res, Some(Ok(_))),
            "ACTI {edid:?} should deliver activation to its winning OnActivate script"
        );
        let hits = sim.world.global(FormId(glob_id)).unwrap();
        assert_eq!(hits, (idx + 1) as f32);
    }

    assert!(!nvf_assets::data::oblivion_game());
}
