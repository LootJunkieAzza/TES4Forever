use super::*;

pub(super) fn tiles(p: Vec2, reach: f32) -> Vec<Chunk> {
    let mut tiles = Vec::new();
    for x in (-96..96).step_by(32) {
        for y in (-96..96).step_by(32) {
            if square_distance(p, (x, y), 32) < reach.max(DEFAULT_FAR) {
                tiles.push((32, x, y));
            }
        }
    }
    tiles.sort_by(|&(_, x, y), &(_, u, v)| {
        square_distance(p, (x, y), 32).total_cmp(&square_distance(p, (u, v), 32))
    });
    tiles
}

// TES4 ships bare NiTriStrips with a separate per-tile diffuse.
pub(super) fn texture(models: &mut ModelCtx, handle: &Handle<NifMaterial>, x: i32, y: i32) {
    let path = format!(r"textures\landscapelod\generated\60.{x:02}.{y:02}.32.dds");
    let Some(image) = models
        .textures
        .get(&path, true, &models.data, &mut models.images, None)
    else {
        return;
    };
    if let Some(mut m) = models.materials.get_mut(handle) {
        m.base.base_color_texture = Some(image);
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
            for &id in refs {
                // Reject ordinary references before decoding their fields.
                if !fnv_world::fields::winner(world.lo, id)
                    .is_some_and(|(_, r)| r.header.sig == *b"REFR" && r.header.flags & 0x8000 != 0)
                {
                    continue;
                }
                let Some(p) = world.index.placement(world.lo, world.schema, id) else {
                    continue;
                };
                if !world.enabled(&p, 0) {
                    continue;
                }
                let Some(path) = p
                    .base
                    .and_then(|id| fnv_world::placed::base_object(world.lo, world.schema, id))
                    .and_then(|b| b.model_path())
                    .and_then(|s| nvf_oblivion::landscape::far_mesh(&s))
                else {
                    continue;
                };
                if !models.data.vfs.exists(&path) {
                    continue;
                }
                let Some(model) = models.model(&path) else {
                    continue;
                };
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
