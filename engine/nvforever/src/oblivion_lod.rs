use super::*;

pub(super) fn tiles(p: Vec2, reach: f32, o: Grid, gen_radius: i32) -> Vec<Chunk> {
    let mut tiles = Vec::new();
    // Schedule generated level-4 chunks around the camera so `lodgen` renders crisp
    // multi-texture near/mid terrain on Cyrodiil while level-32 tiles cover far horizons.
    if gen_radius >= 0 {
        let c = cell_of(p.x, p.y);
        let cc = ((c.0 - o.0).div_euclid(LEVEL), (c.1 - o.1).div_euclid(LEVEL));
        for dx in -gen_radius..=gen_radius {
            for dy in -gen_radius..=gen_radius {
                let x = o.0 + (cc.0 + dx) * LEVEL;
                let y = o.1 + (cc.1 + dy) * LEVEL;
                if square_distance(p, (x, y), LEVEL) < reach.max(DEFAULT_FAR) {
                    tiles.push((LEVEL, x, y));
                }
            }
        }
    }
    for x in (-96..96).step_by(32) {
        for y in (-96..96).step_by(32) {
            if square_distance(p, (x, y), 32) < reach.max(DEFAULT_FAR) {
                tiles.push((32, x, y));
            }
        }
    }
    tiles.sort_by(|&(la, x, y), &(lb, u, v)| {
        square_distance(p, (x, y), la).total_cmp(&square_distance(p, (u, v), lb))
    });
    tiles
}

/// Extends `full` with the 16 cells of every ready generated level-4 chunk overlapping
/// an Oblivion level-32 tile so level-32 and generated level-4 terrain never Z-fight.
pub(super) fn tile_cut(chunk: Chunk, full: &HashSet<Grid>, gen: Option<&GenState>) -> Option<HashSet<Grid>> {
    if chunk.0 != 32 {
        return None;
    }
    let gen = gen?;
    if gen.ready.is_empty() {
        return None;
    }
    let mut merged: Option<HashSet<Grid>> = None;
    for &(gx, gy) in gen.ready.keys() {
        if !in_chunk((gx, gy), chunk) {
            continue;
        }
        let set = merged.get_or_insert_with(|| full.clone());
        for i in 0..CELLS {
            set.insert(chunk_cell((gx, gy), i));
        }
    }
    merged
}

// TES4 ships bare NiTriStrips with separate per-tile diffuse and `_fn.dds` normal maps.
pub(super) fn texture(models: &mut ModelCtx, handle: &Handle<NifMaterial>, world_id: u32, x: i32, y: i32) {
    let (diffuse_path, normal_path) = nvf_oblivion::landscape::lod_tile_textures(world_id, x, y);
    let formats = models.formats.as_deref();
    let diffuse = models
        .textures
        .get(&diffuse_path, true, &models.data, &mut models.images, formats);
    let normal = models
        .textures
        .normal(&normal_path, &models.data, &mut models.images, formats)
        .map(|(img, _)| img);
    if let Some(mut m) = models.materials.get_mut(handle) {
        if let Some(image) = diffuse {
            m.base.base_color_texture = Some(image);
        }
        if let Some(norm) = normal {
            m.base.normal_map_texture = Some(norm);
            m.base.flip_normal_map_y = false;
        }
    }
}

#[derive(Default)]
pub(super) struct Distant {
    centre: Option<Grid>,
    full: HashSet<Grid>,
    pending: std::collections::VecDeque<Grid>,
    drawn: HashMap<Grid, Vec<Entity>>,
}

impl Distant {
    pub(super) fn clear(&mut self, commands: &mut Commands) {
        despawn_all(
            commands,
            self.drawn.drain().flat_map(|(_, entities)| entities),
        );
        *self = Self::default();
    }

    pub(super) fn update(
        &mut self,
        world: &WorldData,
        c: Grid,
        full: &HashSet<Grid>,
        commands: &mut Commands,
        root: Entity,
        models: &mut ModelCtx,
    ) {
        if self.centre != Some(c) || &self.full != full {
            self.centre = Some(c);
            self.full.clone_from(full);
            let p = Vec2::new(c.0 as f32 + 0.5, c.1 as f32 + 0.5) * CELL_SIZE;
            let cells = crate::treelod::cells_within(p, DEFAULT_FAR);
            self.drawn.retain(|&g, entities| {
                if full.contains(&g) || square_distance(p, g, 1) >= DEFAULT_FAR {
                    despawn_all(commands, entities.drain(..));
                    return false;
                }
                true
            });
            self.pending = cells
                .into_iter()
                .filter(|g| !full.contains(g) && !self.drawn.contains_key(g))
                .collect();
        }
        let physical = nvf_assets::authored::physical_pbr();
        for _ in 0..12 {
            let Some(g) = self.pending.pop_front() else {
                break;
            };
            let entities = self.drawn.entry(g).or_default();
            let refs = world
                .grid_cell(g)
                .into_iter()
                .flat_map(|cell| &cell.refs)
                .chain(world.persistent_by_grid.get(&g).into_iter().flatten());
            let cell_dist = (g.0 - c.0).abs().max((g.1 - c.1).abs());
            let allow_extended_stat = cell_dist <= nvf_oblivion::landscape::DISTANT_STATIC_RADIUS;
            for &id in refs {
                // Reject ordinary references before decoding their fields unless within
                // the extended 11×11 distant static structure ring.
                let Some((_, rec)) = fnv_world::fields::winner(world.lo, id) else {
                    continue;
                };
                if rec.header.sig != *b"REFR" {
                    continue;
                }
                let is_vwd = rec.header.flags & 0x8000 != 0;
                if !is_vwd && !allow_extended_stat {
                    continue;
                }
                let Some(p) = world.index.placement(world.lo, world.schema, id) else {
                    continue;
                };
                if !world.enabled(&p, 0) || p.imposter || !p.draws_base_model() {
                    continue;
                }
                let Some(base) = p
                    .base
                    .and_then(|id| fnv_world::placed::base_object(world.lo, world.schema, id))
                else {
                    continue;
                };
                let Some(raw_model) = base.model_path() else {
                    continue;
                };
                let path = if is_vwd {
                    if let Some(far) = nvf_oblivion::landscape::far_mesh(&raw_model)
                        .filter(|fp| models.data.vfs.exists(fp))
                    {
                        far
                    } else if allow_extended_stat
                        && &base.sig == b"STAT"
                        && !base.is_speedtree()
                        && nvf_oblivion::landscape::distant_static_admits(
                            cell_dist,
                            base.bound_radius().unwrap_or(0.0),
                            p.scale,
                        )
                        && models.data.vfs.exists(&raw_model)
                    {
                        raw_model
                    } else {
                        continue;
                    }
                } else if &base.sig == b"STAT"
                    && !base.is_speedtree()
                    && nvf_oblivion::landscape::distant_static_admits(
                        cell_dist,
                        base.bound_radius().unwrap_or(0.0),
                        p.scale,
                    )
                    && models.data.vfs.exists(&raw_model)
                {
                    raw_model
                } else {
                    continue;
                };
                let Some(model) = models.model(&path) else {
                    continue;
                };
                for s in &model.shapes {
                    if models.materials.get(&s.material).is_some_and(|m| lod_surface_needs_matte(m, physical)) {
                        if let Some(mut mat) = models.materials.get_mut(&s.material) {
                            apply_lod_matte_surface(&mut mat, physical);
                        }
                    }
                }
                let t = crate::world::ref_affine(&p) * model.root;
                for s in &model.shapes {
                    entities.push(spawn_entity(
                        commands,
                        root,
                        s.mesh.clone(),
                        s.material.clone(),
                        Transform::from_matrix(Mat4::from(t * s.transform)),
                        None,
                    ));
                }
            }
        }
    }
}
