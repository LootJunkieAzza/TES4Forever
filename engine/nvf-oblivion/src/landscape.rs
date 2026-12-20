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
    let stem = path.strip_suffix(".nif")?;
    (!stem.ends_with("_far")).then(|| format!("{stem}_far.nif"))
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
}
