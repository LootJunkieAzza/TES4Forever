pub const BREEZE: f32 = 0.30;
pub const SECUNDA: &str = "sky\\secunda";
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
    }
}
