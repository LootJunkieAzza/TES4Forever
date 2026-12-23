use super::*;

pub(super) fn clouds(data: &GameData, world: Option<&WorldData>) -> Vec<SkyShape> {
    // No worldspace is told apart by a word in its EditorID (#54): every one gets the
    // same cloud domes until the data says otherwise.
    let _ = world;
    let plane = false;
    let mut clouds = sky_shapes(data, r"meshes\sky\clouds.nif");
    {
        // Cloud02 (upper) precedes Cloud01 (lower). The Plane supplies only
        // an upper dome, so retain the weather's moving lower cloud sheet.
        if plane {
            if let Some(dome) = sky_shapes(data, r"meshes\sky\clouds_oblivion.nif")
                .into_iter()
                .next()
            {
                if let Some(upper) = clouds.first_mut() {
                    *upper = dome;
                }
            }
        }
        clouds.reverse();
    }
    clouds
}
