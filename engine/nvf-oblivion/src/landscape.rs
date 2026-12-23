pub const BREEZE: f32 = 0.30;
pub const SECUNDA: &str = "sky\\secunda";
/// Exterior sun-to-ambient contrast calibration for Oblivion (no FNV `IMGS` worldspace
/// image space: slightly crisper sun punch and deeper shadow fill for Tamriel & IC).
pub const EXTERIOR_SUN_GAIN: f32 = 1.15;
pub const EXTERIOR_AMBIENT_GAIN: f32 = 0.84;
/// Minimum exterior sun shadow distance in Oblivion when shadows are enabled.
pub const EXTERIOR_SHADOW_MIN_DISTANCE: f32 = 12_000.0;
/// Oblivion exterior grass lighting `(ambient, sun)` and fade range for crisp sunlit meadows.
pub const GRASS_LIGHT: (f32, f32) = (1.0, 0.65);
pub const GRASS_FADE_RANGE_MIN: f32 = 2_000.0;

pub fn moon_enabled(flags: u8, secunda: bool) -> bool {
    flags & if secunda { 0x40 } else { 0x80 } != 0
}

pub fn tree_limit(far: f32) -> f32 {
    if far > 0.0 {
        far
    } else {
        125_000.0
    }
}

pub fn far_mesh(path: &str) -> Option<String> {
    // By `get`, not slicing: a path ending in a character of several bytes has no `.nif`
    // and is not cut inside that character (TES4Forever #14).
    fn tail(s: &str) -> Option<&str> {
        s.get(s.len().checked_sub(4)?..)
    }
    if !tail(path).is_some_and(|t| t.eq_ignore_ascii_case(".nif")) {
        return None;
    }
    let stem = &path[..path.len() - 4];
    let already_far = tail(stem).is_some_and(|t| t.eq_ignore_ascii_case("_far"));
    (!already_far).then(|| format!("{stem}_far.nif"))
}

/// Grid step radius (Chebyshev distance from camera cell) for Oblivion's extended
/// render-only distant static architecture/ruins/bridges/rocks (`5` = 11×11 cells).
pub const DISTANT_STATIC_RADIUS: i32 = 5;

/// Minimum scaled `OBND` bounding radius (game units) required to draw an unflagged
/// `STAT` structure in Oblivion's extended distant ring at Chebyshev cell distance
/// `cell_dist` (`3..=DISTANT_STATIC_RADIUS`), keeping hills rich with buildings,
/// Ayleid ruins, bridges, walls, and boulders while skipping tiny clutter/props.
pub fn distant_static_admits(cell_dist: i32, bound_radius: f32, scale: f32) -> bool {
    if cell_dist <= 0 || cell_dist > DISTANT_STATIC_RADIUS {
        return false;
    }
    if !bound_radius.is_finite() || !scale.is_finite() || bound_radius <= 0.0 || scale <= 0.0 {
        return false;
    }
    let scaled = bound_radius * scale;
    let min_radius = match cell_dist {
        1..=3 => 150.0,
        4 => 210.0,
        _ => 280.0,
    };
    scaled >= min_radius
}

/// Oblivion `LAND` top-down remaining-alpha partition weights for a single vertex/texel.
///
/// Oblivion's CS landscape painter writes normalized additive brush weights across `ATXT`
/// layers (e.g. `0.5 GrassA + 0.5 GrassB` over `BTXT = TerrainMud01.dds`), so naive
/// sequential Porter-Duff `over` blending leaks `25%` of dark-brown `BTXT` along every
/// 50/50 transition contour ring. Walking layers from top (`highest layer`) to bottom
/// while clamping each layer against remaining opacity `rem` gives `(base_weight, layer_weights)`
/// where `base_weight + sum(layer_weights) == 1.0`, eliminating dark brown contour rings
/// while preserving stacked opaque roads/overrides.
pub fn oblivion_land_weights(alphas: &[f32]) -> (f32, Vec<f32>) {
    let mut weights = vec![0.0f32; alphas.len()];
    let mut rem = 1.0f32;
    for (i, &a) in alphas.iter().enumerate().rev() {
        let clamped = if a.is_finite() { a.clamp(0.0, 1.0) } else { 0.0 };
        let w = clamped.min(rem);
        weights[i] = w;
        rem = (rem - w).max(0.0);
    }
    (rem, weights)
}

/// Converts Oblivion top-down `LAND` layer opacities (`alphas[layer][vertex]`) in-place
/// into mathematically equivalent bottom-to-top Porter-Duff `over` opacities so the
/// standard folded terrain shader reproduces exact Oblivion weights with zero `BTXT`
/// contour-ring bleed and zero shader changes.
pub fn normalize_oblivion_layer_alphas(alphas: &mut [Vec<f32>]) {
    let n_layers = alphas.len();
    if n_layers < 2 {
        return;
    }
    let n_verts = alphas[0].len();
    let mut raw = vec![0.0f32; n_layers];
    for v in 0..n_verts {
        for (l, grid) in alphas.iter().enumerate() {
            raw[l] = grid.get(v).copied().unwrap_or(0.0);
        }
        let (base_w, weights) = oblivion_land_weights(&raw);
        let mut acc = base_w;
        for (l, &w) in weights.iter().enumerate() {
            acc += w;
            if let Some(slot) = alphas[l].get_mut(v) {
                *slot = if acc > 1e-6 { (w / acc).clamp(0.0, 1.0) } else { 0.0 };
            }
        }
    }
}

/// Deterministic two-tap rotated UV offset for Oblivion L4 LOD diffuse bakes so large
/// mid-distance grass/dirt hillsides break up 256-unit tiling patterns cleanly.
pub fn lod_anti_tile_taps(u: f32, v: f32) -> ([f32; 2], [f32; 2], f32) {
    let cell_x = (u * 0.25).floor();
    let cell_y = (v * 0.25).floor();
    let fx = (u * 0.25 - cell_x).clamp(0.0, 1.0);
    let fy = (v * 0.25 - cell_y).clamp(0.0, 1.0);
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let blend = (0.5 - (sx - 0.5).abs().max((sy - 0.5).abs())).clamp(0.0, 0.5);
    let h = ((cell_x as i32).wrapping_mul(374_761_393)
        ^ (cell_y as i32).wrapping_mul(668_265_263)) as u32;
    let angle = ((h & 3) as f32) * std::f32::consts::FRAC_PI_2 + 0.37;
    let (sn, cs) = angle.sin_cos();
    let ox = ((h >> 8) & 255) as f32 / 255.0;
    let oy = ((h >> 16) & 255) as f32 / 255.0;
    let u2 = u * cs - v * sn + ox;
    let v2 = u * sn + v * cs + oy;
    ([u, v], [u2, v2], blend)
}

/// Softens SpeedTree leaf card brightness on Oblivion so shaded crown undersides keep
/// natural foliage readability instead of collapsing to pitch black under canopy shadows.
pub fn oblivion_leaf_brightness(raw_dim: f32, height_frac: f32) -> f32 {
    let base = 0.78 + 0.22 * raw_dim.clamp(0.0, 1.0);
    let h = height_frac.clamp(0.0, 1.0);
    (base * (0.90 + 0.10 * h)).clamp(0.0, 1.0)
}

/// Alpha-test cutoff (128/255) for Oblivion two-sided SpeedTree frond meshes.
pub const TES4_FROND_ALPHA_CUTOFF: f32 = 128.0 / 255.0;

/// Generates Oblivion SpeedTree wood/leaf-card geometry and segmented atlas frond strips
/// from a parsed `.spt` recipe (after `align_tes4_leaf_rows()`).
pub fn generate_tes4_tree_geometry(spt: &fnv_spt::Tree) -> (fnv_spt::Geometry, fnv_spt::Geometry) {
    fnv_spt::generate::generate_tes4_with_fronds(spt)
}

/// Builds a Bevy `Mesh` for Oblivion segmented SpeedTree frond strips using raw `UV_0`
/// coordinates directly (tag 10003 composite atlas UVs, no V-flip or leaf-row remap).
/// Returns `None` when the recipe emits no frond triangles.
pub fn build_tes4_frond_mesh(
    fronds: &fnv_spt::Geometry,
    wood: &fnv_spt::Geometry,
    leaf_dimming: Option<f32>,
) -> Option<bevy::mesh::Mesh> {
    if fronds.indices.is_empty() || fronds.positions.is_empty() {
        return None;
    }
    let mut mesh = bevy::mesh::Mesh::new(
        bevy::mesh::PrimitiveTopology::TriangleList,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(bevy::mesh::Mesh::ATTRIBUTE_POSITION, fronds.positions.clone());
    mesh.insert_attribute(bevy::mesh::Mesh::ATTRIBUTE_NORMAL, fronds.normals.clone());
    mesh.insert_attribute(bevy::mesh::Mesh::ATTRIBUTE_UV_0, fronds.uvs.clone());
    if let Some(d) = leaf_dimming {
        let top = wood.top().max(1.0);
        let colours: Vec<[f32; 4]> = fronds
            .positions
            .iter()
            .map(|p| {
                let b = oblivion_leaf_brightness(
                    wood.brightness(d, p[2]),
                    (p[2] / top).clamp(0.0, 1.0),
                );
                let l = b.clamp(0.0, 1.0).powf(2.2);
                [l, l, l, 1.0]
            })
            .collect();
        mesh.insert_attribute(bevy::mesh::Mesh::ATTRIBUTE_COLOR, colours);
    }
    mesh.insert_indices(bevy::mesh::Indices::U32(fronds.indices.clone()));
    Some(mesh)
}

/// Two-sided alpha-masked PBR material base for Oblivion SpeedTree frond meshes
/// bound to `rec.leaf_texture` (composite atlas) and animated with branch rock wind.
pub fn tes4_frond_standard_material(
    image: bevy::prelude::Handle<bevy::prelude::Image>,
) -> bevy::pbr::StandardMaterial {
    bevy::pbr::StandardMaterial {
        base_color: bevy::prelude::Color::WHITE,
        base_color_texture: Some(image),
        alpha_mode: bevy::prelude::AlphaMode::Mask(TES4_FROND_ALPHA_CUTOFF),
        cull_mode: None,
        double_sided: true,
        perceptual_roughness: 1.0,
        reflectance: 0.1,
        ..Default::default()
    }
}

/// [design] Preserve aspect and use the generated extent, not the asset name.
/// Limit a card to 9.5% of the authored span and 240 world units, the previous
/// large-tree safety limits. An eighth-power smooth minimum approaches both
/// limits without a size threshold or a floor that overwhelms small models.
/// Convert back to local units once. The placement transform supplies scale.
pub fn oblivion_leaf_card_size(_model_path: &str, tree_size: f32, raw_size: [f32; 2], tree_scale: f32) -> [f32; 2] {
    if !tree_scale.is_finite() || tree_scale <= 0.0 || !tree_size.is_finite() || tree_size <= 0.0 {
        return [0.0; 2];
    }
    let span = tree_size * 0.095;
    let ratio = span.min(240.0) / span.max(240.0);
    let limit = span.min(240.0) / (1.0 + ratio.powi(8)).sqrt().sqrt().sqrt();
    fnv_spt::fit_card(raw_size, limit / tree_scale)
}

use bevy::camera::primitives::Aabb;
use bevy::prelude::{Assets, Handle, Image, Mat4, Mesh, StandardMaterial, Transform, Vec3};
use std::collections::HashMap;

/// CPU input shared by the near-tree renderer and cold-load regression tests.
pub struct TreeGeometry {
    pub record: fnv_world::placed::TreeRecord,
    pub recipe: fnv_spt::Tree,
    pub wood: fnv_spt::Geometry,
    pub strips: fnv_spt::Geometry,
    pub scale: f32,
    pub tes4: bool,
}

pub struct CardMesh {
    pub mesh: Mesh,
    pub cards: Vec<(u32, Vec3)>,
    pub bounds: Aabb,
    pub reach: f32,
    pub whole_area: f32,
    pub kept_area: f32,
    pub image: Handle<Image>,
}

pub struct FrondMesh {
    pub mesh: Mesh,
    pub material: StandardMaterial,
    pub bounds: Aabb,
}

#[derive(Default)]
pub struct Foliage {
    pub cards: Option<CardMesh>,
    pub fronds: Option<FrondMesh>,
}

impl TreeGeometry {
    pub fn load(
        lo: &fnv_esm::LoadOrder,
        schema: &fnv_esm::Schema,
        tree: u32,
        data: &nvf_assets::data::GameData,
    ) -> Option<Self> {
        let rec = fnv_world::placed::tree_record(lo, schema, tree)?;
        let tes4 = nvf_assets::data::oblivion_game() && lo.plugins.first()?.format == fnv_esm::HeaderFormat::Tes4;
        let bytes = data.read(&rec.model)?;
        // A broken file (an error or a panic) draws the billboard instead.
        let (spt, g, fronds) = match nvf_assets::guard::guarded(|| {
            let mut spt = fnv_spt::Tree::parse(&bytes).map_err(|e| e.to_string())?;
            if tes4 {
                spt.align_tes4_leaf_rows();
            }
            let (mut g, fronds) = if tes4 {
                generate_tes4_tree_geometry(&spt)
            } else {
                (fnv_spt::generate(&spt), fnv_spt::Geometry::default())
            };
            // Physical lighting & Oblivion: use smooth dome canopy normals so foliage crowns
            // don't suffer harsh 50/50 vertical black splits across shadowed sides.
            if tes4 || nvf_assets::authored::physical_pbr() {
                fnv_spt::canopy_normals(&mut g.leaves);
            }
            Ok((spt, g, fronds))
        }) {
            Ok(v) => v,
            Err(e) => {
                bevy::log::warn!("{}: {e}", rec.model);
                return None;
            }
        };
        let scale = rec.size? / g.width().max(g.top()).max(1e-6);
        if tes4 && (!scale.is_finite() || scale <= 0.0) {
            return None;
        }
        Some(Self {
            record: rec,
            recipe: spt,
            wood: g,
            strips: fronds,
            scale,
            tes4,
        })
    }

    /// Both surfaces sample the same winning TREE.ICON. Missing required
    /// foliage keeps the billboard fallback. A strip-only image is optional.
    pub fn foliage(
        &self,
        data: &nvf_assets::data::GameData,
        textures: &mut nvf_assets::TextureCache,
        images: &mut Assets<Image>,
        formats: Option<&bevy::image::CompressedImageFormatSupport>,
        trim: bool,
    ) -> Option<Foliage> {
        let cards = !self.wood.leaves.is_empty();
        let strips = self.tes4 && !self.recipe.fronds.uvs.is_empty() && !self.strips.indices.is_empty();
        if !cards && !strips {
            return Some(Foliage::default());
        }
        let texture = self.record.leaf_texture.as_deref();
        let image = texture.and_then(|t| textures.get(t, true, data, images, formats));
        let Some(image) = image else {
            return (!cards).then(Foliage::default);
        };
        let fronds = if strips {
            build_tes4_frond_mesh(&self.strips, &self.wood, self.record.leaf_dimming).map(|mesh| FrondMesh {
                mesh,
                material: tes4_frond_standard_material(image.clone()),
                bounds: tree_bounds(self.strips.positions.iter().copied(), 0.3 * self.wood.top()),
            })
        } else {
            None
        };
        let cards = if cards {
            let texture = texture?;
            let alpha = trim
                .then(|| {
                    let path = nvf_assets::texture::resolved_path(texture, |p| data.vfs.exists(p));
                    data.read(&path).and_then(|b| nvf_assets::texture::alpha_map(&b))
                })
                .flatten();
            Some(self.card_mesh(image, alpha.as_ref()))
        } else {
            None
        };
        Some(Foliage { cards, fronds })
    }

    fn card_mesh(&self, image: Handle<Image>, alpha: Option<&nvf_assets::texture::AlphaMap>) -> CardMesh {
        let (rec, spt, g, scale, oblivion) = (&self.record, &self.recipe, &self.wood, self.scale, self.tes4);
        let top = g.top();
        let sway = 0.3 * top;
        let mut kept_parts: HashMap<usize, Option<[f32; 4]>> = HashMap::new();
        let (mut whole_area, mut kept_area) = (0.0f32, 0.0f32);
        let n = g.leaves.len();
        let (mut pos, mut nor, mut uv, mut corner) = (
            Vec::with_capacity(4 * n),
            Vec::with_capacity(4 * n),
            Vec::with_capacity(4 * n),
            Vec::with_capacity(4 * n),
        );
        let mut colour = Vec::with_capacity(4 * n);
        let mut reach = 0.0f32;
        // Canopy shading (Physical lighting): cards near the crown's core darker, out to
        // their full colour at its rim, the core a third of the way up the crown [design,
        // tuned by eye on #3828's branch].
        let canopy_depth = oblivion || nvf_assets::authored::physical_pbr();
        let (crown_core, crown_max_dist) = if canopy_depth {
            let (mut c_min, mut c_max) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
            for l in &g.leaves {
                let p = Vec3::from_array(l.position);
                c_min = c_min.min(p);
                c_max = c_max.max(p);
            }
            let core = Vec3::new(
                (c_min.x + c_max.x) * 0.5,
                (c_min.y + c_max.y) * 0.5,
                c_min.z + 0.35 * (c_max.z - c_min.z),
            );
            let max_d = g
                .leaves
                .iter()
                .map(|l| Vec3::from_array(l.position).distance(core))
                .fold(0.0f32, f32::max)
                .max(1e-4);
            (core, max_d)
        } else {
            (Vec3::ZERO, 1.0)
        };
        // Each card's first vertex and its place, for the draw orders (`LeafOrder`).
        let mut cards: Vec<(u32, Vec3)> = Vec::with_capacity(n);
        let tree_size = rec.size.unwrap_or(0.0);
        for l in &g.leaves {
            let [w, h] = if oblivion {
                oblivion_leaf_card_size(&rec.model, tree_size, l.size, scale)
            } else {
                l.size
            };
            let [px, py] = l.pivot;
            let (x0, x1, y0, y1) = (-px * w, (1.0 - px) * w, -py * h, (1.0 - py) * h);
            reach = reach.max(x0.abs()).max(x1.abs()).max(y0.abs()).max(y1.abs());
            // Leaf-map cell corners as stored: bottom right, bottom left, top left, top
            // right (speedtree.md §3, tag 10002); the whole texture without one.
            let c = spt
                .leaf_uvs
                .get(l.map)
                .copied()
                .unwrap_or([1.0, 1.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0]);
            // Corner k's texture coordinate.
            let at = |k: usize| [c[2 * k], c[2 * k + 1]];
            // The card is cut down to its cell's visible part, the texture coordinates with
            // it, so the same texels land on the same places and the clear rest is never
            // rasterised (bottom left is corner 1, bottom right 0, top left 2).
            let [s0, s1, t0, t1] = match alpha {
                Some(a) => match *kept_parts
                    .entry(l.map)
                    .or_insert_with(|| a.kept_part(at(1), at(0), at(2), LEAF_CLEAR, LEAF_PAD))
                {
                    Some(k) => k,
                    None => continue,
                },
                None => [0.0, 1.0, 0.0, 1.0],
            };
            whole_area += w * h;
            kept_area += w * h * (s1 - s0) * (t1 - t0);
            let uv_at = |s: f32, t: f32| {
                let (bl, br, tl) = (at(1), at(0), at(2));
                [
                    bl[0] + s * (br[0] - bl[0]) + t * (tl[0] - bl[0]),
                    bl[1] + s * (br[1] - bl[1]) + t * (tl[1] - bl[1]),
                ]
            };
            let (x0, x1, y0, y1) = (
                x0 + s0 * (x1 - x0),
                x0 + s1 * (x1 - x0),
                y0 + t0 * (y1 - y0),
                y0 + t1 * (y1 - y0),
            );
            let first = pos.len() as u32;
            cards.push((first, Vec3::from_array(l.position)));
            let raw_light = rec.leaf_dimming.map_or(1.0, |d| g.brightness(d, l.position[2]));
            let light = if oblivion {
                let height = (l.position[2] / top.max(1.0)).clamp(0.0, 1.0);
                oblivion_leaf_brightness(raw_light, height)
            } else {
                raw_light
            };
            let mut tint = tree_dim_colour(light);
            if canopy_depth {
                let r_norm = (Vec3::from_array(l.position).distance(crown_core) / crown_max_dist).clamp(0.0, 1.0);
                let (floor, span) = if oblivion { (0.86, 0.14) } else { (0.60, 0.40) };
                let depth = floor + span * r_norm.powf(0.75);
                tint[0] *= depth;
                tint[1] *= depth;
                tint[2] *= depth;
            }
            // Bottom left, bottom right, top right, top left: counter-clockwise on screen.
            for (cx, cy, s, t) in [(x0, y0, s0, t0), (x1, y0, s1, t0), (x1, y1, s1, t1), (x0, y1, s0, t1)] {
                pos.push(l.position);
                nor.push(l.normal);
                uv.push(uv_at(s, t));
                corner.push([cx, cy]);
                colour.push(tint);
            }
        }
        let aabb = tree_bounds(pos.iter().copied(), reach + sway);
        let mut mesh = Mesh::new(
            bevy::mesh::PrimitiveTopology::TriangleList,
            bevy::asset::RenderAssetUsages::RENDER_WORLD,
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nor);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, corner);
        if rec.leaf_dimming.is_some() || canopy_depth {
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colour);
        }
        CardMesh {
            mesh,
            cards,
            bounds: aabb,
            reach,
            whole_area,
            kept_area,
            image,
        }
    }
}

pub fn tree_transform(rt: Mat4, scale: f32) -> Transform {
    Transform::from_matrix(rt * Mat4::from_scale(Vec3::splat(scale)))
}

/// Leaf cards keep the part of their cell above this alpha (of 255), [`LEAF_PAD`] texels
/// wider: well under the cutoff (0.5), so the soft edge a multisampled view draws from the
/// alpha just under the cutoff (nvf_assets coverage.wesl) is kept, and a coarser mip,
/// which spreads the visible texels, loses at most a sliver at the card's edge.
const LEAF_CLEAR: u8 = 8;
const LEAF_PAD: f32 = 2.0;

/// Vertex colour for a dimming brightness. The brightness is a display-space factor (the
/// original shades in display space [hypothesis]); this renderer lights in linear space,
/// where the same darkening is the factor to the power 2.2.
pub fn tree_dim_colour(brightness: f32) -> [f32; 4] {
    let l = brightness.clamp(0.0, 1.0).powf(2.2);
    [l, l, l, 1.0]
}

pub fn tree_bounds(points: impl Iterator<Item = [f32; 3]>, pad: f32) -> Aabb {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for p in points {
        lo = lo.min(Vec3::from_array(p));
        hi = hi.max(Vec3::from_array(p));
    }
    if lo.x > hi.x {
        (lo, hi) = (Vec3::ZERO, Vec3::ZERO);
    }
    Aabb::from_min_max(lo - pad, hi + pad)
}

/// Rigid branches and strips share a draw path. Cards use a distinct
/// camera-facing material and must never be submitted here.
pub fn spawn_rigid_tree_part<M: bevy::pbr::Material>(
    commands: &mut bevy::prelude::Commands,
    parent: bevy::prelude::Entity,
    mesh: Handle<Mesh>,
    material: Handle<M>,
    transform: Transform,
    bounds: Aabb,
    extra: impl bevy::prelude::Bundle,
) {
    use bevy::prelude::*;
    commands.entity(parent).with_child((
        Mesh3d(mesh),
        MeshMaterial3d(material),
        transform,
        bounds,
        bevy::camera::visibility::NoAutoAabb,
        extra,
    ));
}


/// Resolve an Oblivion terrain normal map when the exact `<stem>_n.dds` is absent:
/// handles `*_dark_n.dds` -> `*_n.dds` (e.g. `terrainwetsand02_dark_n.dds`) and
/// numbered variant twins like `terrainanvilstreet02_n.dds` -> `terrainanvilstreet_n.dds`.
pub fn terrain_normal_fallback(path: &str, exists: impl Fn(&str) -> bool) -> Option<String> {
    if exists(path) {
        return None;
    }
    let dark_suffix = "_dark_n.dds";
    if path.len() > dark_suffix.len()
        && path[path.len() - dark_suffix.len()..].eq_ignore_ascii_case(dark_suffix)
    {
        let base = format!("{}_n.dds", &path[..path.len() - dark_suffix.len()]);
        if exists(&base) {
            return Some(base);
        }
    }
    let norm_suffix = "_n.dds";
    if path.len() > norm_suffix.len()
        && path[path.len() - norm_suffix.len()..].eq_ignore_ascii_case(norm_suffix)
    {
        let stem = &path[..path.len() - norm_suffix.len()];
        let trimmed = stem.trim_end_matches(|c: char| c.is_ascii_digit());
        if !trimmed.is_empty() && trimmed.len() < stem.len() {
            let base = format!("{trimmed}_n.dds");
            if exists(&base) {
                return Some(base);
            }
        }
    }
    None
}

/// Oblivion LOD tile texture paths `(diffuse, normal)` for worldspace FormID `world_id`
/// and level-32 tile origin `(x, y)` (e.g. `60.-32.00.32.dds` and `60.-32.00.32_fn.dds`).
pub fn lod_tile_textures(world_id: u32, x: i32, y: i32) -> (String, String) {
    (
        format!(r"textures\landscapelod\generated\{world_id}.{x:02}.{y:02}.32.dds"),
        format!(r"textures\landscapelod\generated\{world_id}.{x:02}.{y:02}.32_fn.dds"),
    )
}

/// Oblivion LOD tile mesh path for worldspace FormID `world_id` and level-32 tile `(x, y)`.
pub fn lod_tile_mesh(world_id: u32, x: i32, y: i32) -> String {
    format!(r"meshes\landscape\lod\{world_id}.{x:02}.{y:02}.32.nif")
}

/// Returns `true` if the VFS contains any level-32 Oblivion landscape LOD quad for
/// `world_id` (`world_form_id & 0x00FF_FFFF`), probing standard 32-cell quad origins.
pub fn world_has_lod_tiles(world_id: u32, exists: impl Fn(&str) -> bool) -> bool {
    for x in (-96..=64).step_by(32) {
        for y in (-96..=64).step_by(32) {
            if exists(&lod_tile_mesh(world_id, x, y)) {
                return true;
            }
        }
    }
    false
}

/// One placed distant object decoded from an Oblivion `distantlod\<world>_<x>_<y>.lod` file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DistantLodInstance {
    pub base_form_id: u32,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    pub scale: f32,
}

/// Parses an Oblivion binary `distantlod\<world>_<x>_<y>.lod` placement file
/// (`u32 num_forms`, then `num_forms × (u32 base_form_id, u32 count, count × 28B)`).
pub fn parse_distant_lod_file(bytes: &[u8]) -> Option<Vec<DistantLodInstance>> {
    if bytes.len() < 4 {
        return None;
    }
    let num_forms = u32::from_le_bytes(bytes[0..4].try_into().ok()?) as usize;
    let mut o = 4usize;
    let mut out = Vec::new();
    for _ in 0..num_forms {
        if o + 8 > bytes.len() {
            return None;
        }
        let base_form_id = u32::from_le_bytes(bytes[o..o + 4].try_into().ok()?);
        let count = u32::from_le_bytes(bytes[o + 4..o + 8].try_into().ok()?) as usize;
        o += 8;
        let need = count.checked_mul(28)?;
        if o.checked_add(need)? > bytes.len() {
            return None;
        }
        for _ in 0..count {
            let f = |off: usize| f32::from_le_bytes(bytes[off..off + 4].try_into().unwrap());
            let inst = DistantLodInstance {
                base_form_id,
                pos: [f(o), f(o + 4), f(o + 8)],
                rot: [f(o + 12), f(o + 16), f(o + 20)],
                scale: f(o + 24),
            };
            o += 28;
            if inst.pos.iter().all(|v| v.is_finite()) && inst.scale.is_finite() && inst.scale > 0.0 {
                out.push(inst);
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cyrodiil_defaults() {
        assert!(moon_enabled(195, true) && moon_enabled(195, false));
        assert!(!moon_enabled(3, true));
        assert!(!moon_enabled(131, true));
        assert!((0.25..=0.35).contains(&BREEZE));
        assert!(tree_limit(0.0) > 0.0);
        assert_eq!(format!("{SECUNDA}_full.dds"), r"sky\secunda_full.dds");
        assert_eq!(
            far_mesh("kvatchcastletower01.nif").as_deref(),
            Some("kvatchcastletower01_far.nif")
        );
        assert_eq!(far_mesh("tree.spt"), None);
        assert_eq!(
            terrain_normal_fallback(r"textures\landscape\terrainanvilstreet02_n.dds", |p| {
                p == r"textures\landscape\terrainanvilstreet_n.dds"
            })
            .as_deref(),
            Some(r"textures\landscape\terrainanvilstreet_n.dds")
        );
        assert_eq!(
            lod_tile_textures(60, 0, -32),
            (
                r"textures\landscapelod\generated\60.00.-32.32.dds".to_string(),
                r"textures\landscapelod\generated\60.00.-32.32_fn.dds".to_string(),
            )
        );
    }

    #[test]
    fn tes4_frond_mesh_and_material_preserve_raw_uvs_and_skip_empty() {
        let wood = fnv_spt::Geometry {
            positions: vec![[0.0, 0.0, 0.0], [0.0, 0.0, 10.0]],
            crown: [2.0, 10.0],
            ..Default::default()
        };
        assert!(build_tes4_frond_mesh(&fnv_spt::Geometry::default(), &wood, Some(0.5)).is_none());

        let fronds = fnv_spt::Geometry {
            positions: vec![[0.0, 0.0, 4.0], [1.0, 0.0, 4.0], [0.5, 0.0, 6.0]],
            normals: vec![[0.0, 1.0, 0.0]; 3],
            uvs: vec![[0.75, 0.5], [0.25, 0.5], [0.5, 0.0]],
            indices: vec![0, 1, 2],
            ..Default::default()
        };
        let mesh = build_tes4_frond_mesh(&fronds, &wood, Some(0.5)).expect("non-empty frond mesh");
        assert_eq!(mesh.count_vertices(), 3);
        let Some(bevy::mesh::VertexAttributeValues::Float32x2(uvs)) =
            mesh.attribute(bevy::mesh::Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("UV_0 preserved directly");
        };
        assert_eq!(uvs.as_slice(), &[[0.75, 0.5], [0.25, 0.5], [0.5, 0.0]]);
        assert!(mesh.attribute(bevy::mesh::Mesh::ATTRIBUTE_COLOR).is_some());

        let mat = tes4_frond_standard_material(bevy::prelude::Handle::default());
        assert!(mat.double_sided);
        assert!(mat.cull_mode.is_none());
        assert_eq!(
            mat.alpha_mode,
            bevy::prelude::AlphaMode::Mask(TES4_FROND_ALPHA_CUTOFF)
        );
    }
}


#[cfg(test)]
#[test]
fn installed_tamriel_leaf_cards() {
    let Some(read) = crate::speedtree_live_parity_tests::recipe_reader() else { return };
    // Oblivion.esm TREE BNAM maximum dimension for each installed model.
    for (name, size) in [
        ("treesugarmapleforestfa.spt", 1600.0),
        ("treeenglishoakfreesu.spt", 1300.0),
        ("treewillowoakforest01su.spt", 1475.0),
        ("treesilverbirchforest01su.spt", 1560.0),
    ] {
        let tree = fnv_spt::Tree::parse(&read(name)).unwrap();
        let geometry = fnv_spt::generate(&tree);
        let scale = size / geometry.width().max(geometry.top()).max(1e-6);
        let mut max = 0.0f32;
        let cap = (size * 0.095).clamp(64.0, 240.0) + 0.01;
        for leaf in &geometry.leaves {
            let card = oblivion_leaf_card_size(name, size, leaf.size, scale);
            max = max.max(leaf.size[0].max(leaf.size[1])*scale);
            assert!(card[0].max(card[1])*scale <= cap, "{name}");
        }
        assert!(max > 175.0, "{name} should reproduce oversized cards");
        assert!(tree.fronds.uvs.is_empty());
    }
}


#[test]
fn far_mesh_names_and_odd_paths() {
    assert_eq!(far_mesh("Architecture\\Bridge.NIF").as_deref(), Some("Architecture\\Bridge_far.nif"));
    assert_eq!(far_mesh("rocks\\cliff_far.nif"), None);
    assert_eq!(far_mesh("rocks\\cliff.dds"), None);
    // Multi-byte last characters: no panic, no far model.
    for odd in ["é", "éabc", "aéé", "nif\u{1F600}"] {
        assert_eq!(far_mesh(odd), None, "{odd}");
    }
}

#[test]
fn installed_frond_supports_and_sprays() {
    let Some(read) = crate::speedtree_live_parity_tests::recipe_reader() else { return };
    let largest_face = |g: &fnv_spt::Geometry| {
        g.indices.as_chunks::<3>().0.iter().map(|face| {
            let v = |i: usize| bevy::math::Vec3::from(g.positions[face[i] as usize]);
            (v(1) - v(0)).cross(v(2) - v(0)).length() * 0.5
        }).fold(0.0f32, f32::max)
    };
    for name in ["shrubmugopine", "shrubmugopinefa", "treeeasthemlock", "treejuniper01", "treeyewforest"] {
        let bytes = read(&format!("{name}.spt"));
        let tree = fnv_spt::Tree::parse(&bytes).unwrap();
        assert!(!tree.fronds.uvs.is_empty());
        let old = fnv_spt::generate::generate_tes4_without_sprays(&tree);
        let new = fnv_spt::generate::generate_tes4(&tree);
        // Only the strip output switch preserves the generator's branch sampling.
        // The no-spray diagnostic also changes growth and can change the count.
        let (live, strips) = generate_tes4_tree_geometry(&tree);
        assert_eq!(new, live, "{name}: requesting strips changed primary geometry");
        assert!(!strips.indices.is_empty(), "{name}: missing strip surface");
        assert!(!old.leaves.is_empty() && !new.leaves.is_empty());
        assert!(old.leaves.iter().zip(&new.leaves).any(|(a,b)| a.position != b.position), "{name}");
        if name == "treeyewforest" {
            // Tamriel (2, 4), REFR 0017145D. Compare each card to its
            // unmodified attachment point along the same seeded bough.
            use bevy::math::Vec3;
            let lateral = old.leaves.windows(2).zip(&new.leaves).filter(|(pair, leaf)| {
                let anchor = Vec3::from(pair[0].position);
                let tangent = (Vec3::from(pair[1].position) - anchor).normalize_or_zero();
                (Vec3::from(leaf.position) - anchor).cross(tangent).length() > 0.01
            }).count();
            assert!(lateral > new.leaves.len() / 2, "collapsed yew sprays: {lateral}");
        }
        if name.starts_with("shrubmugo") {
            assert!(largest_face(&new) < largest_face(&old), "{name}");
        }
    }
}
