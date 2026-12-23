//! Navigation settings, cache reuse and installed interior bake coverage.

use fnv_nav::NavGraph;
use fnv_nav::pathgrid::PathGrids;
use fnv_nav::Space;
use fnv_phys::{PhysParams, PhysWorld};
use fnv_sim::FormId;
use nvf_oblivion::navmesh::OblivionRuntimeNavCache;
use nvf_play::phys::PhysState;
use std::path::PathBuf;

/// Build a realistic multi-level synthetic interior in Rapier `PhysState`:
/// - Ground floor `z = 0`, `x in [0, 640]`, `y in [0, 480]`
/// - Overlapping upper balcony `z = 144`, `x in [360, 640]`, `y in [0, 480]`
/// - Five climbable stair treads along `y in [360, 480]` rising from `x=140 (z=0)` to `x=360 (z=144)`
/// - Central pillar at `(220, 140)`
/// - Partition wall at `x = 420` (ground floor only, `z in [0, 128]`) with narrow doorway at `y in [120, 180]`
fn synthetic_multilevel_phys() -> PhysState {
    let mut phys = PhysState::default();
    phys.world = nvf_play::phys::deferred::DeferredWorld::new(PhysWorld::new(PhysParams::default()));
    // Ground floor slab
    assert!(phys.world.add_static_box(1, [320.0, 240.0, -8.0], [320.0, 240.0, 8.0]));
    // Overlapping upper balcony (132u headroom beneath it), x in [336, 640]
    assert!(phys.world.add_static_box(2, [488.0, 240.0, 138.0], [152.0, 240.0, 6.0]));
    // 5 non-overlapping climbable stair steps along north edge, centered on columns 120..312
    for step in 0..5 {
        let top_z = (step + 1) as f32 * 28.8;
        let cx = 120.0 + step as f32 * 48.0;
        assert!(phys.world.add_static_box(
            10 + step as u32,
            [cx, 420.0, top_z * 0.5],
            [24.0, 60.0, top_z * 0.5],
        ));
    }
    // Central ground-floor pillar at (220, 140)
    assert!(phys.world.add_static_box(20, [220.0, 140.0, 64.0], [30.0, 36.0, 64.0]));
    // Partition wall on ground floor at x=420 with narrow 64u doorway at y in [112, 176]
    assert!(phys.world.add_static_box(21, [420.0, 52.0, 64.0], [14.0, 56.0, 64.0]));
    assert!(phys.world.add_static_box(22, [420.0, 268.0, 64.0], [14.0, 88.0, 64.0]));
    phys.world.update_queries();
    phys
}

fn find_installed_oblivion_esm() -> Option<PathBuf> {
    let root = std::env::var("NVF_OBLIVION_DATA").ok()?;
    let p = PathBuf::from(root).join("Data").join("Oblivion.esm");
    p.exists().then_some(p)
}

#[test]
fn runtime_navmesh_reuses_chunks_until_explicit_invalidation() {
    let mut phys = PhysState::default();
    phys.world = nvf_play::phys::deferred::DeferredWorld::new(PhysWorld::new(PhysParams::default()));
    // Loaded exterior ground slab covering [0..4096, 0..4096]
    assert!(phys.world.add_static_box(1, [2048.0, 2048.0, -8.0], [2048.0, 2048.0, 8.0]));
    phys.world.update_queries();

    let exterior = Space::World(0x71A2);
    // Multi-chunk exterior caching: NPC A in chunk (0,0) and NPC B in chunk (1,1)
    //    must NOT evict each other or rebake when dynamic clutter bumps `refs_built`!
    let mut ext_cache = OblivionRuntimeNavCache::default();
    let _ = ext_cache
        .route_in_space(exterior, [300.0, 300.0, 0.0], [900.0, 900.0, 0.0], &mut phys, &[], 20_000)
        .expect("chunk (0,0)");
    let _ = ext_cache
        .route_in_space(exterior, [2600.0, 2600.0, 0.0], [3400.0, 3400.0, 0.0], &mut phys, &[], 20_000)
        .expect("chunk (1,1)");
    assert_eq!(ext_cache.total_bakes, 2, "two distinct exterior chunks should bake once each");

    // Simulate 20 combat repaths alternating between both NPCs + clutter bumping `refs_built`!
    for i in 0..20 {
        phys.refs_built += 1;
        let _ = ext_cache
            .route_in_space(exterior, [320.0 + i as f32, 300.0, 0.0], [900.0, 900.0, 0.0], &mut phys, &[i as u32], 20_000)
            .expect("cached chunk (0,0)");
        let _ = ext_cache
            .route_in_space(exterior, [2620.0 + i as f32, 2600.0, 0.0], [3400.0, 3400.0, 0.0], &mut phys, &[100 + i as u32], 20_000)
            .expect("cached chunk (1,1)");
    }
    assert_eq!(
        ext_cache.total_bakes, 2,
        "alternating NPC queries + dynamic clutter refs_built must reuse cached chunks (0 rebakes!)"
    );

    // Interior cell caching: baked ONCE across 25 queries + dynamic refs_built bumps,
    //    and re-baked ONLY after explicit `invalidate_space`!
    let mut int_phys = synthetic_multilevel_phys();
    let int_space = Space::Interior(0x5555_0020);
    let mut int_cache = OblivionRuntimeNavCache::default();
    for i in 0..25 {
        int_phys.refs_built += 1;
        let _ = int_cache
            .route_in_space(int_space, [80.0, 140.0, 0.0], [540.0, 144.0, 0.0], &mut int_phys, &[i as u32], 20_000)
            .expect("interior cached route");
    }
    assert_eq!(
        int_cache.total_bakes, 1,
        "interior cell must bake ONCE and reuse across all local queries"
    );
    assert!(int_cache.invalidate_space(int_space));
    let _ = int_cache
        .route_in_space(int_space, [80.0, 140.0, 0.0], [540.0, 144.0, 0.0], &mut int_phys, &[], 20_000)
        .expect("re-baked after invalidation");
    assert_eq!(int_cache.total_bakes, 2);
}

#[test]
fn installed_oblivion_real_bsa_interiors_bake_connected_navmesh() {
    let Some(esm) = find_installed_oblivion_esm() else {
        eprintln!("skipping real BSA interior navmesh test (Oblivion.esm not found)");
        return;
    };
    let data_dir = esm.parent().expect("Data dir");
    nvf_assets::data::set_oblivion_game(true);

    let plugins: &'static [fnv_esm::Plugin] = Box::leak(Box::new([
        fnv_esm::Plugin::open(&esm).expect("open Oblivion.esm"),
    ]));
    let lo: &'static fnv_esm::LoadOrder<'static> =
        Box::leak(Box::new(fnv_esm::LoadOrder::new(plugins).expect("load order")));
    let esm_schema_dir = fnv_esm::schema::schema_dir_for(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas"),
        fnv_esm::HeaderFormat::Tes4,
    );
    let schema: &'static fnv_esm::Schema =
        Box::leak(Box::new(fnv_esm::Schema::load_dir(&esm_schema_dir).expect("TES4 schema")));
    let index: &'static fnv_world::WorldIndex =
        Box::leak(Box::new(fnv_world::WorldIndex::build(lo, schema)));
    let nif_schema_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/nif");
    let assets = nvf_assets::data::GameData::open_for_plugins(
        data_dir,
        &["Oblivion.esm"],
        &nif_schema_dir,
    )
    .expect("open Oblivion BSAs");
    let sim = nvf_play::sim::SimState::new_with_mod_roots(lo, schema, index, &[]);
    let play_data = nvf_play::PlayData {
        lo,
        schema,
        index,
        world: 60,
        interior: None,
        eye: [0.0; 3],
        heading_deg: 0.0,
        pitch_deg: 0.0,
        auto_walk: 0.0,
        start_at_cell_spot: false,
        packages: false,
    };
    let ctx = nvf_play::phys::LoadCtx {
        d: &play_data,
        sim: &sim,
        data: Some(&assets),
    };

    let mut nav = NavGraph::default();
    let grid = PathGrids::load(lo, schema, index, &mut nav);

    // Sample connected routes across installed interior geometry and reuse the first bake.
    for &(edid, cell_id, min_ok_ratio) in &[
        ("SkingradHouseforSale", 0x0002_7D51u32, 0.50_f32),
        ("SkingradCastleSkingrad", 0x0002_7D59u32, 0.50_f32),
        ("SkingradCastleDiningHall", 0x0002_EEA0u32, 0.90_f32),
        ("SkingradCastleBarracks", 0x0002_D165u32, 0.90_f32),
        ("SkingradCastleDungeon", 0x0002_A0D0u32, 0.40_f32),
        // Closed walls and locked doors partition this cell into separate rooms.
        ("ImperialDungeon01", 0x0001_FBB9u32, 0.25_f32),
    ] {
        let mut phys = PhysState::default();
        phys.load(&ctx, nvf_play::phys::cells::PhysCell::Interior(cell_id));
        phys.world.update_queries();
        let space = Space::Interior(cell_id);
        let mut pts: Vec<[f32; 3]> = grid
            .enabled_points()
            .filter(|p| p.space == space)
            .map(|p| p.pos)
            .collect();
        pts.sort_by(|a, b| {
            a[0].total_cmp(&b[0])
                .then_with(|| a[1].total_cmp(&b[1]))
                .then_with(|| a[2].total_cmp(&b[2]))
        });
        assert!(pts.len() >= 6, "{edid} must have PGRD points");
        let door_refs: Vec<u32> = phys
            .ref_cell
            .keys()
            .copied()
            .filter(|&id| {
                sim.refs
                    .get(FormId(id))
                    .and_then(|r| sim.forms.sig(r.base))
                    == Some(*b"DOOR")
            })
            .collect();
        let mut cache = OblivionRuntimeNavCache::default();
        let step = (pts.len() / 6).max(1);
        let sample_pts: Vec<[f32; 3]> = pts.iter().step_by(step).copied().collect();
        let mut ok_count = 0usize;
        let mut total_pairs = 0usize;
        for i in 0..sample_pts.len() {
            for j in (i + 1)..sample_pts.len() {
                total_pairs += 1;
                if cache
                    .route_in_space(space, sample_pts[i], sample_pts[j], &mut phys, &door_refs, 50_000)
                    .is_ok()
                {
                    ok_count += 1;
                }
            }
        }
        assert_eq!(
            cache.total_bakes, 1,
            "{edid} must bake ONCE and reuse across all {total_pairs} route queries"
        );
        let mesh = cache.get(space).expect("cached interior navmesh");
        assert!(
            mesh.span_count() >= 300 && mesh.edge_count() >= 1_500,
            "{edid} baked sparse graph: {} spans, {} edges",
            mesh.span_count(),
            mesh.edge_count()
        );
        let ratio = ok_count as f32 / total_pairs.max(1) as f32;
        assert!(
            ratio >= min_ok_ratio,
            "{edid} runtime navmesh routed only {ok_count}/{total_pairs} ({:.0}%, expected >= {:.0}%)",
            ratio * 100.0,
            min_ok_ratio * 100.0
        );
    }
}

#[test]
fn live_router_switches_between_classic_hybrid_and_navmesh_modes() {
    use fnv_nav::{PathParams, Place};
    use fnv_world::pathgrid::{PathGrid, PathGridPoint};
    use nvf_oblivion::nav::{
        lock_nav_mode_for_test, set_oblivion_nav_mode, OblivionNavMode,
    };
    use nvf_oblivion::navmesh::clear_shared_nav_cache;
    use nvf_oblivion::pilot::{route_for_mode, route_with_active_mode};

    let _guard = lock_nav_mode_for_test();
    clear_shared_nav_cache();

    // 1. Interior with live walkable Rapier floor and NO PGRD points:
    //    ClassicPgrd must fail while Hybrid and RuntimeNavMesh route via live geometry.
    let mut phys = synthetic_multilevel_phys();
    let space = Space::Interior(0x7777_0001);
    let empty_grids = PathGrids::default();
    let empty_nav = NavGraph::default();
    let params = PathParams::default();
    let from = Place { space, pos: [80.0, 140.0, 0.0] };
    let goal = Place { space, pos: [540.0, 144.0, 0.0] };

    set_oblivion_nav_mode(OblivionNavMode::ClassicPgrd);
    assert!(
        route_with_active_mode(&empty_grids, from, goal, &params, &empty_nav, &mut phys, &[])
            .is_err(),
        "ClassicPgrd must not invent a path without PGRD points"
    );

    set_oblivion_nav_mode(OblivionNavMode::Hybrid);
    let (hybrid_path, hybrid_src) =
        route_with_active_mode(&empty_grids, from, goal, &params, &empty_nav, &mut phys, &[])
            .expect("Hybrid mode falls back to RuntimeNavMesh when PGRD cannot route");
    assert_eq!(hybrid_src, "hybrid");
    assert!(hybrid_path.legs[0].points.len() >= 2);

    set_oblivion_nav_mode(OblivionNavMode::RuntimeNavMesh);
    let (nav_path, nav_src) =
        route_with_active_mode(&empty_grids, from, goal, &params, &empty_nav, &mut phys, &[])
            .expect("RuntimeNavMesh mode routes directly over live physics geometry");
    assert_eq!(nav_src, "runtime_navmesh");
    assert!(nav_path.legs[0].points.len() >= 2);

    // 2. Interior with a 3-point zig-zag PGRD over an open walkable floor:
    //    ClassicPgrd keeps all 3 PGRD points while Hybrid shortcuts the redundant corner.
    let mut flat_phys = PhysState::default();
    flat_phys.world =
        nvf_play::phys::deferred::DeferredWorld::new(PhysWorld::new(PhysParams::default()));
    assert!(flat_phys.world.add_static_box(1, [200.0, 200.0, -8.0], [400.0, 400.0, 8.0]));
    flat_phys.world.update_queries();

    let zig_cell = 0x7777_0002;
    let zig_space = Space::Interior(zig_cell);
    let zig_grids = PathGrids::assemble(
        std::collections::BTreeMap::from([(
            zig_cell,
            PathGrid {
                form_id: 0x7777_0010,
                cell: zig_cell,
                points: vec![
                    PathGridPoint { pos: [0.0, 0.0, 0.0], connection_count: 1, auto_generated: false, enabled: true },
                    PathGridPoint { pos: [160.0, 160.0, 0.0], connection_count: 2, auto_generated: false, enabled: true },
                    PathGridPoint { pos: [320.0, 0.0, 0.0], connection_count: 1, auto_generated: false, enabled: true },
                ],
                adjacency: vec![vec![1], vec![0, 2], vec![1]],
                inter_cell: Vec::new(),
                ref_links: Vec::new(),
            },
        )]),
        |id| Some(Space::Interior(id)),
    );
    let z_from = Place { space: zig_space, pos: [0.0, 0.0, 0.0] };
    let z_goal = Place { space: zig_space, pos: [320.0, 0.0, 0.0] };

    let (classic_zig, classic_src) = route_for_mode(
        OblivionNavMode::ClassicPgrd,
        &zig_grids,
        z_from,
        z_goal,
        &params,
        &empty_nav,
        &mut flat_phys,
        &[],
    )
    .expect("ClassicPgrd routes along zig-zag PGRD");
    assert_eq!(classic_src, "classic_pgrd");
    assert!(
        classic_zig.legs[0].points.iter().any(|p| (p[1] - 160.0).abs() < 1.0),
        "ClassicPgrd must follow the authored PGRD middle corner"
    );

    let (hybrid_zig, hybrid_zig_src) = route_for_mode(
        OblivionNavMode::Hybrid,
        &zig_grids,
        z_from,
        z_goal,
        &params,
        &empty_nav,
        &mut flat_phys,
        &[],
    )
    .expect("Hybrid routes and shortcuts zig-zag PGRD");
    assert_eq!(hybrid_zig_src, "hybrid");
    assert_eq!(
        hybrid_zig.legs[0].points.len(),
        2,
        "Hybrid mode must string-pull the redundant corner over open walkable floor"
    );
    assert!(hybrid_zig.length < classic_zig.length);
    clear_shared_nav_cache();
}
