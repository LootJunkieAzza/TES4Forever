use bevy::prelude::*;
use nvf_assets::nif_material::NifMaterial;
use std::collections::HashSet;

pub struct OblivionFlipAnimPlugin;

impl Plugin for OblivionFlipAnimPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, advance.run_if(nvf_assets::data::oblivion_game));
    }
}

// Track assets once, including worker-built materials and actor copies. IDs
// do not keep a streamed-out model or its frame images alive.
fn advance(
    time: Res<Time>,
    mut events: MessageReader<AssetEvent<NifMaterial>>,
    mut active: Local<HashSet<AssetId<NifMaterial>>>,
    mut materials: ResMut<Assets<NifMaterial>>,
) {
    for event in events.read() {
        let (AssetEvent::Added { id } | AssetEvent::Modified { id }) = *event else {
            continue;
        };
        if materials
            .get(id)
            .is_some_and(|m| m.extension.oblivion_flip.is_some())
        {
            active.insert(id);
        }
    }
    active.retain(|&id| {
        let Some(material) = materials.get(id) else {
            return false;
        };
        let Some(anim) = &material.extension.oblivion_flip else {
            return false;
        };
        let [color, glow] = anim.changes(&material.base, time.elapsed_secs());
        if color.is_some() || glow.is_some() {
            let Some(mut m) = materials.get_mut(id) else {
                return false;
            };
            if color.is_some() {
                m.base.base_color_texture = color;
            }
            if glow.is_some() {
                m.base.emissive_texture = glow;
            }
        }
        true
    });
}
