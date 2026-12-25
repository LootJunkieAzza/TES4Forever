//! NVForever's tree generator (docs/spec-notes/speedtree.md §5). This is not the
//! original library's algorithm (undocumented); it builds a tree of the same shape from
//! the parameters: tube branches level by level and leaf cards on the last wood level.
//! Space: Z up, tree size 1, trunk base at the origin.

use crate::{Level, Tree};

/// A leaf card: drawn as a camera-facing quad of `size` attached at `pivot`.
#[derive(Debug, Clone, PartialEq)]
pub struct Leaf {
    pub position: [f32; 3],
    /// Index into `Tree::leaf_maps` / `Tree::leaf_uvs`.
    pub map: usize,
    /// Width, height.
    pub size: [f32; 2],
    /// Attachment point as a fraction of width and height from the bottom left.
    pub pivot: [f32; 2],
    /// Lighting normal: horizontally away from the middle of the crown, tilted up 45°
    /// (a rule chosen by eye; speedtree.md §6).
    pub normal: [f32; 3],
}

/// Branch triangles (Z up) and leaf cards.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Geometry {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// u around the branch, v along it, in bark texture repeats.
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub leaves: Vec<Leaf>,
    /// Lowest and highest leaf attachment point (z): the crown, for dimming.
    pub crown: [f32; 2],
}

impl Geometry {
    /// Highest point of the tree: branch vertices and the tops of the leaf cards.
    pub fn top(&self) -> f32 {
        let wood = self.positions.iter().map(|p| p[2]);
        let leaves = self.leaves.iter().map(|l| l.position[2] + l.size[1] * (1.0 - l.pivot[1]));
        wood.chain(leaves).fold(0.0, f32::max)
    }

    /// Width of the tree seen from the side: the larger of its x and y extents, leaf
    /// cards counted at their full width.
    pub fn width(&self) -> f32 {
        let mut lo = [f32::MAX; 2];
        let mut hi = [f32::MIN; 2];
        let mut grow = |p: [f32; 3], r: f32| {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k] - r);
                hi[k] = hi[k].max(p[k] + r);
            }
        };
        for &p in &self.positions {
            grow(p, 0.0);
        }
        for l in &self.leaves {
            grow(l.position, l.size[0] * l.pivot[0].max(1.0 - l.pivot[0]));
        }
        if lo[0] > hi[0] {
            return 0.0;
        }
        (hi[0] - lo[0]).max(hi[1] - lo[1])
    }

    /// Brightness at height z for a dimming value (TREE CNAM leaf or branch dimming):
    /// `dimming` at the bottom of the crown and below, rising to 1 at its top along the
    /// cube root of the height in the crown (speedtree.md §6) [hypothesis: the curve is
    /// fitted to the top-to-bottom brightness of two billboards]. A display-space factor.
    pub fn brightness(&self, dimming: f32, z: f32) -> f32 {
        let [lo, hi] = self.crown;
        let h = if hi > lo { ((z - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 1.0 };
        let d = dimming.clamp(0.0, 1.0);
        d + (1.0 - d) * h.cbrt()
    }
}

/// Generate the tree. Deterministic: the same parameters give the same geometry.
pub fn generate(tree: &Tree) -> Geometry {
    generate_with(tree, &angle_from_axis(tree))
}

/// Per level: whether its 6007 angle is measured from the parent's axis
/// ([`springs_from_stub`]) rather than from the plane across the parent.
pub fn angle_from_axis(tree: &Tree) -> Vec<bool> {
    (0..tree.levels.len()).map(|i| springs_from_stub(tree, i)).collect()
}

/// [`angle_from_axis`] for Oblivion's trees: conifer axis-angle curves read from the axis
/// too. New Vegas keeps [`angle_from_axis`] (TES4Forever #14).
pub fn angle_from_axis_tes4(tree: &Tree) -> Vec<bool> {
    let lv1_conifer = tree.levels.len() >= 3 && {
        let a = tree.levels[1].angle();
        let len_ratio_max = {
            let p = tree.levels[0].length();
            let c = tree.levels[1].length();
            let p_hi = p.min.max(p.max) + p.variance.abs();
            let c_hi = c.min.max(c.max) + c.variance.abs();
            if p_hi > 1e-4 { c_hi / p_hi } else { 0.0 }
        };
        // Some primary bough levels author 6007 directly
        // from the vertical trunk axis (`0°..90..120°`, or long-bough `0..60°` where
        // boughs exceed 2× trunk length). Exclude tiny low-trunk shrubs (`len <= 0.15`).
        let trunk_len = tree.levels[0].length().max;
        (trunk_len >= 0.16 && a.min >= -0.01 && a.max >= 85.0 && a.max <= 150.0)
            || (len_ratio_max >= STUB_RATIO && a.min >= -0.01 && a.max <= 85.0 && a.at(0.0) > a.at(1.0) + 1.0)
    };
    (0..tree.levels.len())
        .map(|i| {
            if springs_from_stub(tree, i) {
                return true;
            }
            if i == 1 && lv1_conifer {
                return true;
            }
            // Conifer Level 2 needle-bearing twigs (`0°..15°` on WhitePine/ScotchPine):
            // author 6007 along the parent bough axis rather than 85°..90° perpendicular,
            // preventing flat radial bristle paddles.
            if i == 2 && lv1_conifer && i + 1 < tree.levels.len() {
                let a = tree.levels[i].angle();
                if a.min >= -0.01 && a.max <= 15.0 {
                    return true;
                }
            }
            false
        })
        .collect()
}

/// [`generate`] with the angle reading of each level given (`from_axis[i]`; missing
/// entries read from the plane): for the measuring aids of `crate::probe`, which hold the
/// readings fixed while they edit other parameters.
pub fn generate_with(tree: &Tree, from_axis: &[bool]) -> Geometry {
    grow_tree(tree, from_axis, false, false)
}

/// TES4 Oblivion SpeedTree generator.
///
/// Keeps FNV (`generate` / `generate_with`) 100% untouched on the original path, while
/// applying the following TES4 design choices (speedtree.md):
/// [design] Crown coefficients target the generated frame's aspect ratio
/// and normalized card coverage. They are heuristic weights, not measurements
/// of the original renderer. See the synthetic two-axis and archive tests.
/// - Volumetric 3D terminal twig spray jitter (even when `.spt` lacks frond atlas UVs,
///   eliminating 1D straight-line radial paddle strips),
/// - Area-preserving bounded leaf card size compensation (`~1 / sqrt(leaf_scale)` in `[1.0, 1.85]`)
///   when dense canopies thin under `MAX_LEAVES`,
/// - Aspect-ratio bounding (`<= 2.4`) to prevent degenerate paddle ribbons, and
/// - Smooth spherical [`canopy_normals`] across the Oblivion crown.
pub fn generate_tes4(tree: &Tree) -> Geometry {
    tes4_geometry(tree, None)
}

/// Return the usual wood/cards plus separate atlas triangles for a two-sided
/// alpha-tested frond material. Bark-only consumers should use generate_tes4.
pub fn generate_tes4_with_fronds(tree: &Tree) -> (Geometry, Geometry) {
    let mut blades = Geometry::default();
    let wood = tes4_geometry(tree, Some(&mut blades));
    (wood, blades)
}

fn strong_bend(tree: &Tree, crooked: bool) -> bool {
    crooked
        || tree.levels.get(1).is_some_and(|l| {
            (l.curves[1].min >= 0.8
                && l.curves[3].at(1.0) - l.curves[3].at(0.0) > 0.75
                && l.curves[2].max < 0.4)
                || (l.angle().variance.abs() >= 0.2 * l.angle().max.abs().max(45.0) && l.curves[1].min > 0.0)
        })
}

fn tes4_geometry(tree: &Tree, mut blades: Option<&mut Geometry>) -> Geometry {
    // The penultimate level owns the frequency of terminal cards.
    // An unused map must not change bend, segmentation or root support.
    let dormant = tree
        .levels
        .iter()
        .take(MAX_LEVELS)
        .rev()
        .nth(1)
        .is_none_or(|l| l.frequency <= 0.0);
    let crooked =
        tree.fronds.uvs.is_empty() && (dormant || (tree.leaf_uvs.is_empty() && tree.leaf_maps.is_empty()));
    let mut recipe = tree.clone();
    // [design] Reserve clear stem below long, nearly axial primary limbs.
    if let [stem, primary, ..] = &mut recipe.levels[..] {
        if primary.angle().max <= 30.0 && stem.length().max > 0.2 && stem.first < 0.3 {
            stem.first = 0.48_f32.min(stem.last);
        }
    }
    let dispersed = tree.levels.get(1).is_some_and(|l| l.angle().variance.abs() > 0.0);
    if strong_bend(tree, crooked) || dispersed {
        for level in &mut recipe.levels {
            if crooked {
                level.segments_along = level.segments_along.max(9);
            }
            level.curves[0].variance *= (level.segments_along.clamp(1, 32) as f32).sqrt();
        }
    }
    let mut g = grow_channels(
        &recipe,
        &angle_from_axis_tes4(&recipe),
        true,
        true,
        blades.as_deref_mut(),
        crooked,
    );
    // [design] Spread sparse short-stem clusters by a fraction of card width.
    let low_shrub = matches!(tree.levels.as_slice(), [stem, primary, ..]
        if stem.length().max < 0.08 && primary.length().max > 2.0 * stem.length().max);
    let scatter = if low_shrub && !dispersed && tree.levels.get(2).is_some_and(|l| l.length().max < 0.22) {
        1.0
    } else if strong_bend(tree, crooked) {
        0.9
    } else if dispersed {
        0.55
    } else if low_shrub {
        (70.0 / (g.leaves.len().max(1) as f32).sqrt()).min(3.5)
    } else if tree.levels.first().is_some_and(|l| l.length().max < 0.08) {
        0.0
    } else {
        (24.0 / (g.leaves.len().max(1) as f32).sqrt()).min(0.8)
    };
    // [design] Taper densely tiered, wide-angle boughs together with their blades.
    if tree.levels.get(1).is_some_and(|l| l.angle().max >= 85.0) && g.leaves.len() > 3500 {
        taper_crown(&mut g, blades.as_deref_mut(), -0.35, 0.9, 0.0);
    }
    let mut jitter = Rng::new(tree.seed);
    for leaf in &mut g.leaves {
        if scatter > 0.0 {
            // [design] A fixed 90 degree terminal pitch stacks cards along
            // each spoke. Spread them across the twig in three dimensions.
            let span = leaf.size[0].min(leaf.size[1]) * scatter;
            for x in &mut leaf.position {
                *x += span * (jitter.f() - 0.5);
            }
        }

        if low_shrub {
            leaf.position[2] = leaf.position[2].max(leaf.size[1] * leaf.pivot[1] * 0.48);
        }
    }
    if let [stem, primary, ..] = tree.levels.as_slice() {
        // [design] Preserve a clear fork below the lower sprays. Constrain
        // the displacement to the available terminal reach.
        let reach = tree.levels.last().map_or(0.0, |l| l.length().max.max(0.0));
        let lift = if stem.length().max < 0.2
            && tree.levels.len() > 3
            && (primary.length().max > 2.0 * stem.length().max || dispersed)
            && !strong_bend(tree, false)
        {
            0.24
        } else if primary.angle().max <= 35.0 && stem.first >= 0.25 {
            0.15
        } else {
            0.0
        };
        let high = g.leaves.iter().map(|l| l.position[2]).fold(0.0, f32::max);
        for leaf in &mut g.leaves {
            let span = leaf.size[0].min(leaf.size[1]);
            leaf.position[2] += (lift * (high - leaf.position[2])).min(reach + span);
            if lift > 0.0 && low_shrub {
                leaf.position[2] = leaf.position[2].max(0.09 * high + leaf.size[1] * leaf.pivot[1]);
            }
        }
    }
    if !g.leaves.is_empty() {
        g.crown = g.leaves.iter().fold([f32::MAX, f32::MIN], |[lo, hi], l| {
            [lo.min(l.position[2]), hi.max(l.position[2])]
        });
    }
    fit_tes4_crown(&mut g, blades.as_deref_mut(), tree);
    let (taper, shoulder) = crown_profile(tree);
    if (taper != 0.0 || shoulder != 0.0) && !g.leaves.is_empty() {
        shape_crown(&mut g, blades, taper, shoulder, None, 0.0);
        // Taper can shrink the widest row. Recheck against the final scaffold.
        let (width, _, top) = frame_dimensions(&g);
        // Zero-radius supports can carry cards without a measurable scaffold.
        if width > 1e-5 && top > 1e-5 {
            let limit = card_limit(&g.leaves, width.max(top)).min(1.0);
            for leaf in &mut g.leaves {
                leaf.size = leaf.size.map(|x| x * limit);
            }
        }
    }
    canopy_normals(&mut g.leaves);
    g
}

/// [design] Taper expresses the width change from base to apex.
/// The shoulder widens or narrows the middle without shifting pivots
/// relative to their supporting branches.
fn crown_profile(tree: &Tree) -> (f32, f32) {
    let [stem, primary, ..] = tree.levels.as_slice() else {
        return (0.0, 0.0);
    };
    let height = stem.length().max;
    let pitch = primary.angle().max;
    let reach = primary.length().max;
    let depth = tree.levels.len();
    let taper = if height < 0.2 && depth == 3 && primary.angle().variance == 0.0 {
        -0.95
    } else if height < 0.1
        && (primary.angle().variance.abs() >= 10.0
            || tree.levels.get(2).is_some_and(|l| l.length().max >= reach))
    {
        0.55
    } else if height >= 0.2 && depth >= 4 && pitch <= 20.0 && stem.first >= 0.4 {
        -0.9
    } else if (0.2..0.55).contains(&height)
        && (45.0..85.0).contains(&pitch)
        && !strong_bend(tree, false)
        && stem.first < 0.3
    {
        0.30
    } else {
        0.0
    };
    let shoulder = if height >= 0.2 && depth >= 4 && (85.0..=180.0).contains(&pitch) && reach >= height * 0.18
    {
        0.25
    } else if tree.leaf_uvs.is_empty() && tree.fronds.uvs.is_empty() {
        0.0
    } else if depth == 3 && height >= 0.2 {
        // Fade out before the wide-angle tier fit takes over.
        let shoulder_weight = ((85.0 - pitch) / 10.0).clamp(0.0, 1.0);
        -0.22 * (reach / (0.24 * height)).clamp(0.0, 1.0) * shoulder_weight
    } else if strong_bend(tree, false) && stem.last <= 0.5 && height >= 0.2 {
        -0.12
    } else if pitch < 45.0 && height >= 0.2 {
        -0.15
    } else {
        0.0
    };
    (taper, shoulder)
}

/// [design] Estimate residual spread in log space. The correction
/// uses both horizontal axes, so swapping them cannot change the fit.
fn crown_response(tree: &Tree, g: &Geometry, width: f32, top: f32) -> f32 {
    let [stem, primary, ..] = tree.levels.as_slice() else {
        return 1.0;
    };
    if width <= 1e-5 || top <= 1e-5 || g.leaves.is_empty() {
        return 1.0;
    }
    let count = g.leaves.len() as f32;
    let centre = scale(
        g.leaves.iter().fold([0.0; 3], |p, l| add(p, l.position)),
        count.recip(),
    );
    let high = g.leaves.iter().map(|l| l.position[2]).fold(1e-5, f32::max);
    let skew = centre[0].hypot(centre[1]) / width;
    let height = stem.length().max;
    // A displaced crown needs more room around the supporting axis.
    // Use only relative heights and lengths in normalized recipe units.
    let profile = 0.30 * (top / width).ln() + skew - 0.60 * centre[2] / high;
    let support = 3.0 * stem.radius().max - height * (0.28 + 0.52 * stem.first)
        + 0.28 * stem.last
        + 0.25 * primary.first;
    let reach = 0.25 * primary.length().max - 0.82 * primary.length().variance.abs()
        + 0.1 * primary.angle().min.to_radians().sin()
        + 0.20 * (primary.curves[1].min - 0.5).clamp(0.0, 1.0);
    let density = 0.06 * (0.25 + count / 2000.0).ln();
    let secondary = tree.levels.get(2).map_or(0.0, |l| l.length().max.max(0.0));
    // Near-horizontal boughs carry a second tier beyond the main fork.
    let expansion = if primary.angle().max >= 85.0 {
        ((secondary - 0.05) * 3.5).clamp(0.0, 0.25)
    } else {
        0.0
    };
    // For stems much shorter than their forks, use the measured
    // envelope instead of extrapolating the main-stem relationship.
    let correction = if height < 0.1 && primary.angle().variance.abs() >= 10.0 && tree.levels.len() > 3 {
        let target = if stem.last < 0.08 {
            1.06 + 2.4 * secondary
        } else {
            1.0
        };
        (top / width / target).ln()
    } else {
        profile + support + reach + density + expansion - 0.065
    };
    let tiers = if height < 0.2 && !tree.fronds.uvs.is_empty() && tree.levels.len() >= 4 {
        0.25
    } else {
        0.0
    };
    let pitch = -0.30
        * ((height - 0.5) * 4.0).clamp(0.0, 1.0)
        * ((45.0 - primary.angle().max) / 20.0).clamp(0.0, 1.0)
        * ((0.45 - primary.length().max) * 5.0).clamp(0.0, 1.0);
    let damping = if tree.levels.len() > 4 {
        0.15
    } else if height < 0.2 && primary.angle().variance.abs() < 10.0 {
        0.55
    } else {
        1.0
    };
    ((correction + tiers + pitch) * damping).exp().clamp(0.7, 1.85)
}

fn frame_dimensions(g: &Geometry) -> (f32, f32, f32) {
    let mut lo = [f32::MAX; 2];
    let mut hi = [f32::MIN; 2];
    let mut top = 0.0_f32;
    for p in &g.positions {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
        top = top.max(p[2]);
    }
    let width = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    (width, 0.5 * ((hi[0] - lo[0]) + (hi[1] - lo[1])), top)
}

fn card_limit(leaves: &[Leaf], extent: f32) -> f32 {
    let mut area = 0.0;
    let mut largest = f32::EPSILON;
    for leaf in leaves {
        let [w, h] = leaf.size;
        area += w * h;
        largest = largest.max(w).max(h);
    }
    let side = 0.35 * extent / largest;
    if area > 0.0 {
        side.min((320.0 * extent * extent / area).sqrt())
    } else {
        side
    }
}

/// [design] Estimate overlap from total raw card area divided by a
/// side rectangle of the scaffold. Convert area to linear scale once.
fn coverage_scale(tree: &Tree, coverage: f32) -> f32 {
    let [stem, primary, ..] = tree.levels.as_slice() else {
        return 1.0;
    };
    let depth = tree.levels.len();
    let height = stem.length().max;
    let reach = primary.length().max;
    let angle = primary.angle().max;
    let dispersed = primary.angle().variance.abs();
    let adjust = |target: f32, low: f32, high: f32| (target / coverage.max(1e-5)).sqrt().clamp(low, high);
    if depth == 3 && height < 0.2 {
        return if dispersed > 0.0 {
            0.8
        } else if stem.first <= 0.0 {
            0.9
        } else {
            1.0
        };
    }
    if strong_bend(tree, false) {
        // Crowded rising shoots have a smaller lateral envelope.
        if stem.last > 0.5 {
            return 1.0;
        }
        let max_scale = if height < 0.1 && stem.last < 0.08 {
            1.32
        } else {
            1.1
        };
        return adjust(12.0, 0.55, max_scale);
    }
    if depth < 4 {
        return 1.0;
    }
    if height < 0.2 {
        if tree.levels[2].length().max >= reach && reach > 2.0 * height {
            return adjust(28.0, 1.0, 1.8);
        }
        return if angle < 85.0 && reach >= 2.0 * height {
            adjust(22.0, 0.65, 1.55)
        } else {
            adjust(20.0, 1.0, 1.55)
        };
    }
    if angle >= 85.0 || stem.last <= 0.5 {
        return 1.0;
    }
    if angle <= 20.0 && stem.first < 0.3 {
        return adjust(46.0, 1.0, 1.45);
    }
    if stem.first >= 0.3 && reach <= 0.32 && angle <= 80.0 {
        return adjust(6.0, 0.45, 1.0);
    }
    if stem.first < 0.3 {
        return adjust(18.0, 0.65, 1.0);
    }
    1.0
}

/// [design] Fit the radial spread of the branch frame before the engine
/// computes world scale. Measure both horizontal axes to avoid tuning to
/// one camera. Keep wood, strip seams and billboard pivots coincident.
pub(super) fn fit_tes4_crown(g: &mut Geometry, blades: Option<&mut Geometry>, tree: &Tree) {
    let (width, mean_width, top) = frame_dimensions(g);
    if width <= 1e-5 || top <= 1e-5 {
        return;
    }
    let aspect = top / width;
    // [design] Dampen extreme aspect ratios and compensate sparse coverage.
    let [stem, primary, ..] = tree.levels.as_slice() else {
        return;
    };
    let unmapped = tree.leaf_uvs.is_empty() && !g.leaves.is_empty() && tree.fronds.uvs.is_empty();
    let axial = primary.angle().max <= 20.0 && primary.length().max > stem.length().max * 0.5;
    let stub = stem.length().max < 0.08 && primary.length().max > 2.0 * stem.length().max;
    let density = g.leaves.len().max(1) as f32;
    let spread = if strong_bend(tree, false) && !g.leaves.is_empty() {
        (aspect / 1.35).clamp(0.45, 1.1)
    } else if axial && !stub {
        (aspect / 2.4).clamp(0.30, 0.85)
    } else if g.leaves.is_empty() {
        (aspect / 1.6).powf(0.35).clamp(1.0, 1.45)
    } else if stem.length().max < 0.2 {
        (aspect / 0.95).powf(0.55).clamp(0.45, 1.4)
    } else {
        (aspect / aspect.clamp(1.15, 2.25)).clamp(0.4, 1.55)
    };
    let long = stem.length().max > 0.35
        && primary.length().max > stem.length().max * 0.55
        && stem.first < 0.25
        && primary.angle().max < 60.0;
    let extra_spread = if stem.last > 0.5 && ((stem.length().max < 0.2 && tree.levels.len() == 3) || long) {
        1.2
    } else {
        1.0
    };
    let radial = if density < 900.0 {
        1.0
    } else if density < 3500.0 {
        0.9
    } else if axial || primary.angle().max >= 85.0 {
        1.0
    } else {
        0.95
    };
    let spread = spread * extra_spread * radial;
    // [design] Limit the regular correction to ten percent. Wide crowns
    // tend toward a rounded envelope, upright ones toward a taller spire.
    let fitted = aspect / spread;
    let spread = if g.leaves.is_empty() {
        spread
    } else if stub && !strong_bend(tree, false) {
        spread * (fitted / 0.8).clamp(0.9, 1.5)
    } else {
        let target = if fitted < 1.8 { 1.0 } else { 2.6 };
        spread * (fitted / target).clamp(0.9, 1.1)
    };
    // [design] A very short stem supports a fan of primary stems.
    // Allow extra reach when they dominate the vertical scaffold.
    let fan = stem.length().max < 0.15
        && !strong_bend(tree, false)
        && (tree.levels.len() == 3
            || (primary.length().max > 10.0 * stem.length().max && primary.length().max < 0.4));
    let exposed = g.leaves.is_empty() && strong_bend(tree, false);
    let compact = !fan && stem.length().max < 0.08 && !strong_bend(tree, false);
    let spread = if fan || exposed {
        spread * 1.25
    } else if compact {
        spread * 0.8
    } else {
        spread
    };

    let spread = if unmapped && primary.angle().max <= 90.0 {
        1.0
    } else if strong_bend(tree, false) && stem.length().max > 0.2 && stem.last <= 0.5 {
        spread * (top / (1.95 * mean_width * spread)).clamp(0.75, 1.22)
    } else {
        spread * crown_response(tree, g, mean_width * spread, top)
    };
    // [design] Size cards once. Extra branch reach must not compound
    // with overlap or inflate the extents used to scale the entire model.
    let mut card: f32 = if primary.angle().max >= 85.0 && density > 3500.0 {
        0.48
    } else if tree.levels.len() > 3 {
        0.65
    } else {
        1.0
    };
    // Reduce overlap along long, shallow primary forks.
    let crowding = ((stem.length().max - 0.55) * 5.0).clamp(0.0, 1.0)
        * ((45.0 - primary.angle().max) / 20.0).clamp(0.0, 1.0);
    card *= 1.0 - 0.52 * crowding;
    // A compact leaf row on an open tier may use the full authored span.
    if primary.angle().max > 90.0 && tree.levels.get(2).is_some_and(|l| l.length().max > 0.07) {
        card = card.max(0.8);
    }
    let short_fork = stem.length().max < 0.1 && primary.angle().variance.abs() >= 10.0;
    let basal = tree.levels.len() == 3
        && stem.length().max < 0.2
        && primary.angle().variance == 0.0
        && stem.first <= 0.0;
    let long = primary.length().max > 2.0 * stem.length().max;
    // [design] Compensate for the narrower upper section on low fans.
    let spread = if basal || (short_fork && stem.last >= 0.3 && long) {
        spread * 1.13
    } else {
        spread
    };
    let spread = if short_fork {
        if stem.last < 0.08 || !long {
            spread * 0.8
        } else if stem.last <= 0.5 && tree.levels.len() >= 4 {
            spread * (1.55 - 1.4 * stem.last).clamp(0.90, 1.4)
        } else {
            spread
        }
    } else if strong_bend(tree, false) && !g.leaves.is_empty() && stem.last <= 0.5 {
        spread * 1.06
    } else {
        spread
    };
    let extent = top.max(width * spread);
    let area = g.leaves.iter().map(|l| l.size[0] * l.size[1]).sum::<f32>();
    let coverage = area * card * card / (top * width * spread).max(1e-6);
    card = (card * coverage_scale(tree, coverage)).min(card_limit(&g.leaves, extent));
    for leaf in &mut g.leaves {
        leaf.position[0] *= spread;
        leaf.position[1] *= spread;
        leaf.size = leaf.size.map(|s| s * card);
    }
    for mesh in std::iter::once(g).chain(blades) {
        for (p, n) in mesh.positions.iter_mut().zip(&mut mesh.normals) {
            p[0] *= spread;
            p[1] *= spread;
            *n = norm([n[0], n[1], n[2] * spread]);
        }
    }
}

/// [design] Use fuller sprays in the core and smaller cards near
/// exposed tips. Transform normals by the inverse transpose of the
/// height-dependent radial scale so bark and blade lighting follow it.
fn taper_crown(g: &mut Geometry, blades: Option<&mut Geometry>, taper: f32, gain: f32, upturn: f32) {
    shape_crown(g, blades, taper, 0.0, Some(gain), upturn);
}

fn shape_crown(
    g: &mut Geometry,
    blades: Option<&mut Geometry>,
    taper: f32,
    shoulder: f32,
    gain: Option<f32>,
    upturn: f32,
) {
    let [lo, hi] = g.crown;
    let height = (hi - lo).max(1e-5);
    let width = |z: f32| {
        let t = ((z - lo) / height).clamp(0.0, 1.0);
        1.0 + taper * (t - 0.5) + shoulder * (4.0 * t * (1.0 - t) - 0.5)
    };
    let radius = |p: V| p[0].hypot(p[1]);
    let reach = if gain.is_some() {
        g.leaves.iter().map(|l| radius(l.position)).fold(1e-5, f32::max)
    } else {
        1.0
    };
    let lift = |p: V| upturn * radius(p) * (1.0 - ((p[2] - lo) / height).clamp(0.0, 1.0)).powi(2);
    for leaf in &mut g.leaves {
        if let Some(gain) = gain {
            let r = radius(leaf.position) / reach;
            let size = gain * (1.0 - 1.65 * (r - 0.4)).clamp(0.25, 2.0);
            leaf.size = leaf.size.map(|s| s * size);
        }
        let w = width(leaf.position[2]);
        leaf.position[2] += lift(leaf.position);
        leaf.position[0] *= w;
        leaf.position[1] *= w;
    }
    for mesh in std::iter::once(g).chain(blades) {
        for (p, n) in mesh.positions.iter_mut().zip(&mut mesh.normals) {
            let w = width(p[2]);
            let slope = if p[2] > lo && p[2] < hi {
                (taper + 4.0 * shoulder * (1.0 - 2.0 * (p[2] - lo) / height)) / height
            } else {
                0.0
            };
            let falloff = 1.0 - ((p[2] - lo) / height).clamp(0.0, 1.0);
            let radial = upturn * falloff.powi(2) / radius(*p).max(1e-6);
            let dz = if p[2] > lo && p[2] < hi {
                -2.0 * upturn * radius(*p) * falloff / height
            } else {
                0.0
            };
            let det = w * (1.0 + dz) - slope * radial * (p[0] * p[0] + p[1] * p[1]);
            let nz = w * n[2] - slope * (p[0] * n[0] + p[1] * n[1]);
            *n = norm([
                (det * n[0] - radial * p[0] * nz) / w,
                (det * n[1] - radial * p[1] * nz) / w,
                nz,
            ]);
            p[2] += lift(*p);
            p[0] *= w;
            p[1] *= w;
        }
    }
}

/// [`generate_tes4`] with no frond sprays: the same boughs and leaf count, for comparing
/// the sprays with their attachment points.
pub fn generate_tes4_without_sprays(tree: &Tree) -> Geometry {
    grow_tree(tree, &angle_from_axis_tes4(tree), true, false)
}

/// `tes4`: Oblivion's readings (conifer angles, the leaf-density cut); off, the tree is
/// New Vegas's, seed stream and geometry unchanged.
fn grow_tree(tree: &Tree, from_axis: &[bool], tes4: bool, sprays: bool) -> Geometry {
    grow_channels(tree, from_axis, tes4, sprays, None, false)
}

fn grow_channels(
    tree: &Tree,
    from_axis: &[bool],
    tes4: bool,
    sprays: bool,
    blades: Option<&mut Geometry>,
    crooked: bool,
) -> Geometry {
    let mut g = Geometry::default();
    let mut rng = Rng::new(tree.seed);
    let Some(trunk) = tree.levels.first() else {
        return g;
    };
    let length = trunk.length().sample(0.0, rng.f()).max(1e-4);
    let radius = trunk.radius().sample(0.0, rng.f()).max(0.0);
    // Pre-estimate total leaf count so dense canopies
    // scale leaf density evenly across the entire crown instead of exhausting `MAX_LEAVES`
    // on the bottom-most branches and leaving the upper trunk bare.
    let levels = tree.levels.len().min(MAX_LEVELS);
    let mut est_leaves = 1.0f32;
    for lv in tree.levels.iter().take(levels.saturating_sub(1)) {
        let l = lv.length();
        let avg_len = (0.5 * (l.min + l.max)).max(0.01);
        let children = (lv.frequency.max(0.0) * avg_len).max(1.0);
        est_leaves *= children;
    }
    let leaf_scale = if tes4 && est_leaves > MAX_LEAVES as f32 * 0.85 {
        ((MAX_LEAVES as f32 * 0.85) / est_leaves).clamp(0.05, 1.0)
    } else {
        1.0
    };
    let leaf_area_boost = if tes4 && sprays && leaf_scale < 0.999 {
        (1.0 / leaf_scale.sqrt()).clamp(1.0, 1.85)
    } else {
        1.0
    };
    let reinforced = sprays && strong_bend(tree, crooked);
    let load = tree.levels.get(1).map_or(0.0, |l| {
        let reach = l.length().max / trunk.length().max.max(0.01);
        if reach > 2.0 && trunk.length().max >= 0.08 {
            0.7
        } else if l.curves[1].min > 0.0 {
            0.01
        } else {
            0.0
        }
    });
    let mut budget = Budget {
        load,
        crooked,
        blades,
        reinforced,
        branches: MAX_BRANCHES,
        leaf_scale,
        leaf_area_boost,
        sprays,
        tes4,
    };
    let at = Branch {
        li: 0,
        base: [0.0, 0.0, 0.0],
        dir: [0.0, 0.0, 1.0],
        length,
        radius,
    };
    grow(tree, from_axis, at, &mut rng, &mut g, &mut budget);
    light_leaves(&mut g.leaves);
    let zs = || g.leaves.iter().map(|l| l.position[2]);
    g.crown = if g.leaves.is_empty() {
        [0.0, g.top()]
    } else {
        [zs().fold(f32::MAX, f32::min), zs().fold(f32::MIN, f32::max)]
    };
    g
}

/// Guard against runaway counts from odd parameters.
const MAX_CHILDREN: f32 = 4096.0;

/// Limits on the whole tree, so a broken file's frequencies (4096 children a level,
/// level after level) cannot grow it without end: past them the tree stops growing
/// [observed: the base game's trees (`Fallout - Meshes.bsa`, 10 files) have at most 5
/// levels, 7284 branch vertices and 6095 leaves; 3-5 levels, speedtree.md §3].
pub const MAX_LEVELS: usize = 8;
pub const MAX_VERTICES: usize = 200_000;
pub const MAX_LEAVES: usize = 20_000;
/// Branches grown (with or without wood: a branch of radius 0 adds no vertices).
pub const MAX_BRANCHES: usize = 50_000;

/// What is left of the whole tree's limits besides the geometry's own counts.
struct Budget<'a> {
    blades: Option<&'a mut Geometry>,
    load: f32,
    crooked: bool,

    reinforced: bool,
    sprays: bool,
    /// Oblivion's readings ([`grow_tree`]).
    tes4: bool,
    branches: usize,
    /// Per-twig leaf density scale in `(0, 1]` when a dense tree would otherwise exceed
    /// `MAX_LEAVES` and starve its upper branches.
    leaf_scale: f32,
    /// Area-preserving leaf card scale compensation (`~1 / sqrt(leaf_scale)` in `[1.0, 1.85]`)
    /// applied on TES4 SpeedTrees when `leaf_scale < 1.0`.
    leaf_area_boost: f32,
}

/// Golden angle: successive children turn this far around their parent.
const GOLDEN: f32 = 2.399_963;

/// One branch to grow: its level, base point, direction, length and base radius.
struct Branch {
    li: usize,
    base: V,
    dir: V,
    length: f32,
    radius: f32,
}

/// [design] Bound each child by its share of the local tapered section.
/// Siblings on a common ring split area, so radius falls as 1/sqrt(n).
/// A wider interval or longer laterals provide more room to separate.
fn fork_radius_share(
    parent: &Level,
    child: &Level,
    length: f32,
    radius: f32,
    count: usize,
    stem_first: f32,
) -> f32 {
    let span = (parent.last - parent.first).abs();
    let reach = child.length().max.max(0.0) / length;
    let rows = 1.0 + span * (0.03 * length / radius.max(1e-6) + reach * reach);
    // Basal fans approach independent stems as their attachment span
    // widens. The cubic blend has zero slope at either endpoint.
    let independent = (span * (1.0 - stem_first * 5.0) * 5.0).clamp(0.0, 1.0);
    let coupled = (1.0 - independent).powi(2) * (1.0 + 2.0 * independent);
    (1.0 + count.saturating_sub(1) as f32 * coupled / rows)
        .sqrt()
        .recip()
}

fn grow(tree: &Tree, from_axis: &[bool], b: Branch, rng: &mut Rng, g: &mut Geometry, budget: &mut Budget<'_>) {
    let Branch { li, base, dir, length, radius } = b;
    if budget.branches == 0 || g.positions.len() >= MAX_VERTICES {
        return;
    }
    budget.branches -= 1;
    let lv = &tree.levels[li];
    let segs = lv.segments_along.clamp(1, 32) as usize;
    // Centre line: equal steps, each turned a little from the last by the 6000 spread.
    // [design] Limit cumulative wander before applying the restoring
    // force to successive forks on a very short support.
    let short_support = budget.reinforced && tree.levels[0].length().max < 0.1 && tree.levels.len() >= 4;
    let drift = if budget.reinforced && li == 0 {
        0.85
    } else if short_support {
        0.4
    } else {
        1.0
    };
    let bend = lv.bend().variance.to_radians() / segs as f32 * drift;
    let mut pts = vec![base];
    let mut dirs = vec![dir];
    let mut d = dir;
    for s in 0..segs {
        if s > 0 && bend > 0.0 {
            let axis = rotate(perpendicular(d), d, rng.f() * std::f32::consts::TAU);
            d = norm(rotate(d, axis, (2.0 * rng.f() - 1.0) * bend));
        }
        // [hypothesis] Reinforced stems use strong 6001 response, modest
        // 6002 weight and a ramp on 6003. Treat them as a restoring
        // bend and a tip load, bounded per unit of normalized arc length.
        if budget.sprays && li > 0 {
            let u = s as f32 / segs as f32;
            let lift = lv.curves[1].at(u).clamp(0.0, 1.0);
            let weight = lv.curves[2].at(u).clamp(0.0, 1.0);
            let tip = lv.curves[3].at(u).clamp(0.0, 1.0);
            let force = if budget.reinforced {
                if short_support {
                    let pitch = (tree.levels[1].angle().min / 50.0).clamp(0.0, 1.0);
                    4.0 * lift + 2.5 + pitch - weight * tip
                } else {
                    3.6 * lift + 0.55 - weight * tip
                }
            } else {
                budget.load * (0.5 + lift + weight * tip)
            } / segs as f32;
            d = norm(add(d, [0.0, 0.0, force]));
        }
        pts.push(add(pts[s], scale(d, length / segs as f32)));
        dirs.push(d);
    }
    // [design] Alternate the bend across the branch rather than
    // accumulating a tilt. Preserve both endpoints and child attachment.
    if budget.crooked && li > 0 && segs >= 3 {
        let lateral = perpendicular(dir);
        let offset = rotate(lateral, dir, budget.branches as f32 * GOLDEN);
        for (i, point) in pts.iter_mut().enumerate().take(segs).skip(1) {
            let t = i as f32 / segs as f32;
            let phase = std::f32::consts::TAU * t;
            *point = add(*point, scale(offset, phase.sin() * length * 0.018));
        }
        for i in 1..=segs {
            dirs[i] = norm(sub(pts[i], pts[i - 1]));
        }
    }
    // [design] A long unbranched run can accumulate sideways drift.
    // Keep the exposed stem near its root axis. Leave both samples of
    // the first attachment interval intact, including the lower one.
    let exposed = budget.sprays && li == 0 && !budget.crooked;
    if exposed {
        let fork = (lv.first.min(lv.last).clamp(0.0, 1.0) * segs as f32).floor() as usize;
        for (i, p) in pts.iter_mut().enumerate().take(fork) {
            let blend = ((fork - i) as f32 / (0.1 * segs as f32)).min(1.0);
            p[0] *= 1.0 - blend;
            p[1] *= 1.0 - blend;
        }
        for i in 1..=fork {
            dirs[i] = norm(sub(pts[i], pts[i - 1]));
        }
    }
    if radius > 0.0 {
        // [design] Very short stems can have radius
        // variance greater than their base radius. Do not inflate a support
        // into a broad polygon when the authored length approaches zero.
        let wood = if exposed && !budget.reinforced {
            // A longer clear stem can retain more of its authored 6005 radius.
            radius.min(length * (0.055 + 0.032 * lv.first.clamp(0.0, 1.0)))
        } else if budget.reinforced {
            radius.min(length * if li == 0 {0.12} else {0.09})
        } else if budget.sprays {
            // [design] Bound the combined thickness of crowded lateral branches.
            let stem = &tree.levels[0];
            let coverage = (stem.frequency * stem.length().max / 100.0).clamp(0.0, 1.0);
            radius.min(length * 0.06) * (1.0 - 0.55 * coverage)
        } else {
            radius
        };
        // [design] Primary stems growing from a stub act as trunks.
        // Ease the 6005 parent-radius limit without exceeding the
        // short-stem safety cap or shrinking already wider supports.
        let wood = if budget.sprays && li == 1 && springs_from_stub(tree, li) {
            wood.max((2.0 * wood).min(length * 0.045))
        } else {
            wood
        };
        let first = g.positions.len();
        tube(lv, &pts, &dirs, wood, g);
        // [design] Preserve the radial seam and bark coordinates.
        if exposed || (budget.reinforced && li == 0) {
            let row = lv.segments_around.clamp(3, 32) as usize + 1;
            for (i, ring) in g.positions[first..].chunks_mut(row).enumerate() {
                let u = i as f32 / segs as f32;
                let base = if budget.reinforced { 0.45 * (1.0 - 5.0 * u).max(0.0).powi(2) } else { 0.0 };
                // [design] Keep the authored 6006 taper. Blend the
                // extra support out just above the first primary fork.
                let support = if exposed {
                    let girth = ((radius / length - 0.035) * 40.0).clamp(-1.0, 1.0);
                    let crowding = ((lv.frequency * length - 50.0) / 60.0).clamp(0.0, 1.0);
                    // Ease crowding on slender trunks with a clear lower stem.
                    let load = (length * lv.frequency / 150.0).clamp(0.0, 1.0);
                    let clearance = (lv.first * 5.0).clamp(0.0, 1.0);
                    let gain = 0.53 + 0.32 * girth - 0.62 * crowding * (lv.first * 3.0).min(1.0)
                        + 0.33 * load * clearance * (1.0 - girth.max(0.0));
                    gain * ((lv.first + 0.18 - u) / 0.2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                // Fade the additional bare-stem support to zero at the tip.
                let flare = base + support + if budget.crooked { 0.95 * (1.0 - u) } else { 0.0 };
                for p in ring {
                    *p = add(*p, scale(sub(*p, pts[i]), flare));
                }
            }
        }
    }

    // [design] Count the terminal card level in the inferred 13003/14007 start
    // level. Short recipes attach to the last available wood instead.
    let fr = &tree.fronds;
    if !fr.uvs.is_empty()
        && li == (fr.start_level as usize).saturating_sub(1).min(tree.levels.len().saturating_sub(2))
    {
        if let Some(out) = budget.blades.as_deref_mut() {
            frond_strips(fr, &pts, &dirs, length, out);
        }
    }
    let child = li + 1;
    let levels = tree.levels.len().min(MAX_LEVELS);
    if child >= levels {
        return;
    }
    let cl = &tree.levels[child];
    let leafy = child == levels - 1;
    let axis_reading = from_axis.get(child).copied().unwrap_or(false);
    // Children per unit of length (6012), rounded up or down at random.
    let raw_children = lv.frequency.max(0.0) * length;
    let scaled_children = if leafy {
        raw_children * budget.leaf_scale
    } else {
        raw_children
    };
    let n = (scaled_children + rng.f()).floor().min(MAX_CHILDREN) as usize;
    let share = if budget.sprays && !leafy && n > 1 {
        fork_radius_share(lv, cl, length, radius, n, tree.levels[0].first)
    } else {
        1.0
    };
    let mut azimuth = rng.f() * std::f32::consts::TAU;
    for k in 0..n {
        // On trunk/primary branches when budget is tight, distribute `t` across the whole
        // span `[first, last]` via a low-discrepancy golden stride rather than strictly
        // bottom-to-top so upper canopy tiers are never starved into a bare cone.
        let frac = if !leafy && li == 0 && budget.leaf_scale < 0.999 {
            ((k as f32 + 0.5) * 0.618_034 + rng.f() * (0.5 / n.max(1) as f32)).fract()
        } else {
            (k as f32 + rng.f()) / n as f32
        };
        let t = lv.first + (lv.last - lv.first) * frac;
        let (at, along) = point_at(&pts, &dirs, t);
        if leafy {
            if tree.leaf_maps.is_empty() || g.leaves.len() >= MAX_LEAVES {
                return;
            }
            let map = ((rng.f() * tree.leaf_maps.len() as f32) as usize).min(tree.leaf_maps.len() - 1);
            let m = &tree.leaf_maps[map];
            let s = (0.85 + 0.3 * rng.f()) * budget.leaf_area_boost;
            // [design] Preserve the leaf atlas and pivot. The last level
            // has no tube, but still carries attachment angles and lengths.
            // Distribute Oblivion cards in a compact 3D cluster around each
            // terminal twig (with bounded aspect ratio) so foliage never collapses
            // onto 1D straight-line radial paddles.
            let (at, card_size) = if budget.sprays {
                let turn = azimuth + k as f32 * GOLDEN + 0.45 * (2.0 * rng.f() - 1.0);
                let radial = rotate(perpendicular(along), along, turn);
                let has_fronds = !tree.fronds.uvs.is_empty() && tree.fronds.num_blades > 0;
                let width = if has_fronds { tree.fronds.width.abs().clamp(0.25, 0.85) } else { 0.45 };
                let card_span = m.size[0].abs().max(m.size[1].abs()).max(0.02);
                let authored_spread = cl.length().at(t).abs().min(card_span * 1.15);
                let spread = authored_spread.max(card_span * width * 0.35);
                let pitch = cl.angle().at(t).to_radians() + 0.28 * (2.0 * rng.f() - 1.0);
                let (out, up) = if from_axis.get(li) == Some(&true) {
                    pitch.sin_cos()
                } else {
                    (pitch.cos(), pitch.sin())
                };
                let arm = add(scale(radial, out), scale(along, up));
                let radius_cap = (length * 0.28).max(card_span * 0.55);
                let jitter_r = spread.min(radius_cap) * (0.45 + 0.55 * rng.f()) * s.min(1.35);
                let pos = add(at, scale(arm, jitter_r));
                // Clamp extreme paddle-strip aspect ratios (`<= 2.4`) while preserving area.
                let mut w = (m.size[0].abs() * s).max(1e-4);
                let mut h = (m.size[1].abs() * s).max(1e-4);
                const MAX_ASPECT: f32 = 2.4;
                if w > h * MAX_ASPECT {
                    let area = w * h;
                    w = (area * MAX_ASPECT).sqrt();
                    h = area / w;
                } else if h > w * MAX_ASPECT {
                    let area = w * h;
                    h = (area * MAX_ASPECT).sqrt();
                    w = area / h;
                }
                (pos, [w, h])
            } else {
                (at, [m.size[0] * s, m.size[1] * s])
            };
            g.leaves.push(Leaf { position: at, map, size: card_size, pivot: m.pivot, normal: [0.0, 0.0, 1.0] });
            continue;
        }
        let clen = cl.length().sample(t, rng.f()).max(1e-4);
        let parent_r = radius * lv.taper().y(t).max(0.0) * share;
        let crad = cl.radius().sample(t, rng.f()).clamp(0.0, parent_r.max(0.0));
        // Measured from the plane across the parent, positive towards its tip
        // [hypothesis: WhiteOak01's level-1 range −10° to 60° only makes sense so]; from
        // the parent's axis for branches springing from a stub (`springs_from_stub`).
        let angle = if axis_reading {
            let raw_deg = cl.angle().sample(t, 1.0 - rng.f());
            // Ascending curves (`80°` at base -> `115°` at top) store
            // the complement from downward vertical; mirror to `180° - deg` so lower boughs
            // flare wider (`~98°`) and upper tiers tighten toward the conical apex (`~65°`).
            let deg = if !budget.tes4 {
                raw_deg
            } else if child == 1 && cl.angle().min >= 60.0 && cl.angle().at(1.0) > cl.angle().at(0.0) + 5.0 {
                (180.0 - raw_deg).clamp(25.0, 115.0)
            } else if child == 2 && cl.angle().max <= 15.0 {
                // Conifer needle-bearing twigs fan forward along their bough at 20°..38°.
                (20.0 + raw_deg * 1.5).clamp(18.0, 42.0)
            } else {
                raw_deg
            };
            deg.to_radians()
        } else {
            std::f32::consts::FRAC_PI_2 - cl.angle().sample(t, rng.f()).to_radians()
        };
        azimuth += GOLDEN + 0.3 * (2.0 * rng.f() - 1.0);
        let axis = rotate(perpendicular(along), along, azimuth);
        let cdir = norm(rotate(along, axis, angle));
        grow(tree, from_axis, Branch { li: child, base: at, dir: cdir, length: clen, radius: crad }, rng, g, budget);
    }
}

/// Rings of `segments_around` (at least 3) vertices at each centre-line point, radius
/// tapered by the 6006 curve; quads between rings, wound counter-clockwise from outside.
/// The bark texture repeats `texture_repeat` times around and along.
fn tube(lv: &Level, pts: &[V], dirs: &[V], radius: f32, g: &mut Geometry) {
    let sides = lv.segments_around.clamp(3, 32) as usize;
    let first = g.positions.len() as u32;
    let [around, along] = lv.texture_repeat.map(|r| if r > 0.0 { r } else { 1.0 });
    let mut u = perpendicular(dirs[0]);
    let segs = pts.len() - 1;
    for (i, (&p, &d)) in pts.iter().zip(dirs).enumerate() {
        // Carry the frame along so the rings do not twist.
        u = norm(sub(u, scale(d, dot(u, d))));
        let v = cross(d, u);
        let s = i as f32 / segs as f32;
        let r = radius * lv.taper().y(s).max(0.0);
        for k in 0..=sides {
            let a = k as f32 / sides as f32 * std::f32::consts::TAU;
            let n = add(scale(u, a.cos()), scale(v, a.sin()));
            g.positions.push(add(p, scale(n, r)));
            g.normals.push(n);
            g.uvs.push([around * k as f32 / sides as f32, along * s]);
        }
    }
    let row = sides as u32 + 1;
    for i in 0..segs as u32 {
        for k in 0..sides as u32 {
            let a = first + i * row + k;
            let (b, c, d) = (a + 1, a + row + 1, a + row);
            g.indices.extend([a, b, c, a, c, d]);
        }
    }
}

/// How many times its parent's length level i's shortest branch must be at least for the
/// parent to count as a stub [design: a clear margin; EuonymusBush01's stems are 10 times
/// its trunk, WastelandShrub01's stems half its trunk, WhiteOak01's branches under a
/// tenth of its trunk (speedtree.md §7)].
pub const STUB_RATIO: f32 = 2.0;

/// Level i's shortest branch over its parent's longest (6004 ranges and spreads; infinite
/// under a parent of no length), or None for the trunk or a missing level.
pub fn length_ratio(tree: &Tree, i: usize) -> Option<f32> {
    let parent = tree.levels.get(i.checked_sub(1)?)?;
    let (p, c) = (parent.length(), tree.levels.get(i)?.length());
    let longest_parent = p.min.max(p.max) + p.variance.abs();
    let shortest = c.min.min(c.max) - c.variance.abs();
    Some(if longest_parent > 0.0 { shortest / longest_parent } else if shortest > 0.0 { f32::INFINITY } else { 0.0 })
}

/// Whether level `i`'s branches spring from a stub: its shortest branch is at least
/// [`STUB_RATIO`] times its parent's longest. Their 6007 angle is then measured from the
/// parent's axis, not from the plane across it (speedtree.md §4, §7) [hypothesis: fitted
/// to the three base-game trees' billboards; EuonymusBush01's stems (10-40°) on a 0.01
/// trunk stand up only so, while WhiteOak01's branches on its 0.5 trunk fit the plane
/// reading].
pub fn springs_from_stub(tree: &Tree, i: usize) -> bool {
    length_ratio(tree, i).is_some_and(|r| r >= STUB_RATIO)
}

/// [hypothesis] 13002 selects style, 13004 counts blades, 13006 counts
/// segments, 14003 scales width and 14004 scales length. The 10003 corners
/// follow leaf order (bottom right, bottom left, top left, top right).
/// See speedtree.md for the archive evidence and unresolved orientation.
/// [design] Transport the frame along the branch without extra RNG draws.
/// Both nonzero styles use the same bounds, taper and raised midrib.
fn frond_strips(fr: &crate::FrondInfo, pts: &[V], dirs: &[V], length: f32, out: &mut Geometry) {
    if length <= 1e-5 || fr.frond_type == 0 || fr.width <= 0.0 || fr.length <= 0.0 {
        return;
    }
    let steps = fr.length_segments.clamp(1, 32);
    let count = fr.num_blades.min(8);
    let span = length * fr.length.clamp(0.05, 1.5);
    for blade in 0..count {
        if out.positions.len() + 3 * (steps as usize + 1) > MAX_VERTICES {
            return;
        }
        let uv = fr.uvs[(out.positions.len() / (3 * (steps as usize + 1))) % fr.uvs.len()];
        let angle = std::f32::consts::PI * blade as f32 / count as f32;
        let mut side = rotate(perpendicular(dirs[0]), dirs[0], angle);
        for step in 0..=steps {
            let t = step as f32 / steps as f32;
            let (p, d) = point_at(pts, dirs, t);
            side = norm(sub(side, scale(d, dot(side, d))));
            let normal = cross(side, d);
            let center = add(pts[0], scale(sub(p, pts[0]), span / length));
            let width = span * fr.width.min(2.0) * 0.25 * (1.0 - 0.85 * t * t);
            let row = out.positions.len() as u32;
            for column in 0..3 {
                let u = column as f32 * 0.5;
                let ridge = if column == 1 { 0.15 * width } else { 0.0 };
                out.positions.push(add(add(center, scale(side, width * (2.0 * u - 1.0))), scale(normal, ridge)));
                out.normals.push(normal);
                out.uvs.push([0, 1].map(|i| {
                    let bottom = uv[2+i] * (1.0-u) + uv[i] * u;
                    let top = uv[4+i] * (1.0-u) + uv[6+i] * u;
                    bottom * (1.0-t) + top * t
                }));
                if step > 0 && column < 2 {
                    let a = row + column - 3;
                    out.indices.extend([a, a+1, a+4, a, a+4, a+3]);
                }
            }
        }
    }
}

/// Point and direction at fraction t of a centre line.
fn point_at(pts: &[V], dirs: &[V], t: f32) -> (V, V) {
    let segs = pts.len() - 1;
    let x = t.clamp(0.0, 1.0) * segs as f32;
    let i = (x.floor() as usize).min(segs - 1);
    let f = x - i as f32;
    (add(pts[i], scale(sub(pts[i + 1], pts[i]), f)), dirs[i + 1])
}

/// The lighting normals of NVForever's Physical lighting (#3827, part 3b) in place of
/// [`light_leaves`]'s: a dome around the crown's core (the leaves' box centre, lowered to 35 %
/// of its height): out from that core, with an upward part of three quarters of the leaf's
/// height above it plus a quarter of the crown's reach, so a crown
/// shades as a dense volume and its underside still sees the sky [design, chosen by eye on
/// #3828's branch; speedtree.md §6]. The CNAM dimming still darkens the crown towards its
/// bottom; this rule's upward normals keep the two from compounding into a black underside.
pub fn canopy_normals(leaves: &mut [Leaf]) {
    if leaves.is_empty() {
        return;
    }
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for l in leaves.iter() {
        for axis in 0..3 {
            lo[axis] = lo[axis].min(l.position[axis]);
            hi[axis] = hi[axis].max(l.position[axis]);
        }
    }
    let core = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5, lo[2] + 0.35 * (hi[2] - lo[2])];
    let max_r = leaves
        .iter()
        .map(|l| {
            let d = sub(l.position, core);
            dot(d, d).sqrt()
        })
        .fold(0.0f32, f32::max)
        .max(1e-4);
    for l in leaves.iter_mut() {
        let d = sub(l.position, core);
        let nz = d[2].max(0.0) * 0.75 + 0.25 * max_r;
        l.normal = norm([d[0], d[1], nz]);
    }
}

fn light_leaves(leaves: &mut [Leaf]) {
    if leaves.is_empty() {
        return;
    }
    let mut c = [0.0; 3];
    for l in leaves.iter() {
        c = add(c, l.position);
    }
    c = scale(c, 1.0 / leaves.len() as f32);
    // Outward around the crown only (no vertical part): the top-to-bottom darkening is
    // left to the CNAM dimming (Geometry::brightness), which would otherwise be counted
    // twice by down-facing normals under the crown.
    for l in leaves.iter_mut() {
        let out = sub(l.position, c);
        let out = [out[0], out[1], 0.0];
        let n = if dot(out, out) > 1e-12 { norm(out) } else { [0.0, 0.0, 0.0] };
        l.normal = norm(add(n, [0.0, 0.0, 1.0]));
    }
}

type V = [f32; 3];

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: V, s: f32) -> V {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V) -> V {
    let l = dot(a, a).sqrt();
    if l > 0.0 {
        scale(a, 1.0 / l)
    } else {
        [0.0, 0.0, 1.0]
    }
}
/// A unit vector perpendicular to `d`.
fn perpendicular(d: V) -> V {
    let other = if d[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    norm(cross(d, other))
}
/// `v` turned by `angle` radians about the unit `axis` (Rodrigues).
fn rotate(v: V, axis: V, angle: f32) -> V {
    let (s, c) = angle.sin_cos();
    add(add(scale(v, c), scale(cross(axis, v), s)), scale(axis, dot(axis, v) * (1.0 - c)))
}

/// SplitMix64: small, fast and fully determined by the seed.
struct Rng(u64);

impl Rng {
    fn new(seed: u32) -> Rng {
        Rng(seed as u64 ^ 0x9E37_79B9_7F4A_7C15)
    }
    /// Uniform in [0, 1).
    fn f(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 40) as f32 / (1u64 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taper_keeps_blades_attached_and_concentrates_area_near_the_axis() {
        let mut tree = Geometry {
            positions: vec![[0.0, 0.0, 0.25], [0.3, 0.0, 0.25], [0.3, 0.0, 0.75]],
            normals: vec![[1.0, 0.0, 0.0]; 3],
            crown: [0.0, 1.0],
            ..Geometry::default()
        };
        let mut blades = tree.clone();
        tree.leaves = tree.positions.iter().map(|&position| Leaf {
            position, map: 0, size: [0.1, 0.05], pivot: [0.5, 0.5], normal: [0.0, 0.0, 1.0],
        }).collect();
        taper_crown(&mut tree, Some(&mut blades), -0.8, 1.5, 0.4);
        assert_eq!(tree.positions, blades.positions);
        assert_eq!(tree.normals, blades.normals);
        for (i, leaf) in tree.leaves.iter().enumerate() {
            assert_eq!(leaf.position, tree.positions[i]);
            assert!((dot(tree.normals[i], tree.normals[i]) - 1.0).abs() < 1e-5);
            assert_eq!(leaf.size[0], 2.0 * leaf.size[1]);
        }
        assert!(tree.leaves[0].size[0] > tree.leaves[1].size[0]);
        assert!(tree.positions[1][0] > tree.positions[2][0]);
        assert!(tree.positions[1][2] > 0.25);
    }

    #[test]
    fn shoulder_keeps_blade_seams_and_leaf_origins_on_the_frame() {
        let mut wood = Geometry {
            positions: vec![[0.3, 0.0, 0.25], [0.3, 0.0, 0.5], [0.3, 0.0, 0.75]],
            normals: vec![[1.0, 0.0, 0.0]; 3],
            crown: [0.0, 1.0],
            ..Geometry::default()
        };
        let mut blades = wood.clone();
        for &position in &wood.positions {
            wood.leaves.push(Leaf {
                position, map: 0, size: [0.1, 0.08], pivot: [0.5, 0.5], normal: [0.0, 0.0, 1.0],
            });
        }
        shape_crown(&mut wood, Some(&mut blades), 0.0, 0.3, None, 0.0);
        assert_eq!(wood.positions, blades.positions);
        assert_eq!(wood.normals, blades.normals);
        for (i, leaf) in wood.leaves.iter().enumerate() {
            assert_eq!(leaf.position, wood.positions[i]);
            assert_eq!(leaf.size, [0.1, 0.08]);
        }
        assert!(wood.positions[1][0] > wood.positions[0][0]);
        assert!(wood.normals[0][2] < 0.0 && wood.normals[2][2] > 0.0);
    }

    #[test]
    fn canopy_normals_point_up_and_out_from_the_lowered_core() {
        let leaf = |p: [f32; 3]| Leaf { position: p, map: 0, size: [1.0, 1.0], pivot: [0.5, 0.5], normal: [0.0; 3] };
        let mut leaves = vec![leaf([-10.0, 0.0, 0.0]), leaf([10.0, 0.0, 0.0]), leaf([0.0, 0.0, 20.0]), leaf([0.0, 0.0, 0.0])];
        canopy_normals(&mut leaves);
        for l in &leaves {
            let n = l.normal;
            assert!(((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() - 1.0).abs() < 1e-4, "unit: {n:?}");
            assert!(n[2] > 0.0, "always up: {n:?}");
        }
        assert!(leaves[0].normal[0] < 0.0 && leaves[1].normal[0] > 0.0, "out from the core");
        assert!(leaves[2].normal[2] > leaves[0].normal[2], "the top faces up more than the sides");
    }
}
