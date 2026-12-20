use super::{Decoded, NifMaterial, Props, TextureSource};
use bevy::prelude::*;
use fnv_nif::flip::FlipController;

#[derive(Default, Clone, Debug)]
pub(super) struct Surface {
    diffuse: Option<[f32; 3]>,
    flips: Vec<FlipController>,
}

#[derive(Component, Debug)]
pub struct OblivionFlipAnim(Vec<Track>);

#[derive(Debug)]
struct Track {
    controller: FlipController,
    images: Vec<Option<Handle<Image>>>,
}

impl OblivionFlipAnim {
    pub fn changes(&self, base: &StandardMaterial, seconds: f32) -> [Option<Handle<Image>>; 2] {
        let mut changes = [None, None];
        for track in &self.0 {
            let glow = track.controller.slot == 4;
            let current = if glow {
                &base.emissive_texture
            } else {
                &base.base_color_texture
            };
            let Some(Some(image)) = track.images.get(track.controller.frame(seconds)) else {
                continue;
            };
            if current.as_ref() != Some(image) {
                changes[usize::from(glow)] = Some(image.clone());
            }
        }
        changes
    }
}

// Resolve inherited properties only after the shader and alpha flags are final.
pub(super) fn apply(p: &mut Props, dec: &Decoded, chain: &[usize]) {
    if p.shader {
        return;
    }
    let mut surface = Surface::default();
    for &i in chain.iter().rev() {
        let Some(refs) = dec.get(i as i32).and_then(|s| s.refs("properties")) else {
            continue;
        };
        for &r in refs {
            let Some(s) = dec.get(r) else { continue };
            match dec
                .lineage
                .get(r as usize)
                .and_then(|l| l.first())
                .map(String::as_str)
            {
                Some("NiVertexColorProperty") => {
                    p.vertex_alpha =
                        p.alpha.is_some() || matches!(s.int("vertex_mode"), Some(1 | 2));
                    p.unlit = s.int("lighting_mode") == Some(0);
                }
                Some("NiMaterialProperty") => {
                    surface.diffuse = s.floats("diffuse_color").and_then(|v| v.try_into().ok())
                }
                Some("NiTexturingProperty") => {
                    p.glow = s
                        .strukt("glow_texture")
                        .and_then(|g| g.block_ref("source"))
                        .and_then(|id| dec.get(id))
                        .and_then(|src| src.text("file_name"))
                        .filter(|v| !v.is_empty())
                        .map(str::to_owned);
                    surface.flips.clear();
                    let mut next = s.block_ref("controller");
                    for _ in 0..64 {
                        let Some(c) = next.filter(|&v| v >= 0) else {
                            break;
                        };
                        if let Some(flip) =
                            FlipController::read(dec, c).filter(|f| matches!(f.slot, 0 | 4))
                        {
                            if surface.flips.iter().any(|f| f.slot == flip.slot) {
                                break;
                            }
                            surface.flips.push(flip);
                        }
                        next = dec.get(c).and_then(|b| b.block_ref("next_controller"));
                    }
                }
                _ => {}
            }
        }
    }
    p.tes4 = Some(Box::new(surface));
}

impl Surface {
    pub(super) fn bind(&self, m: &mut NifMaterial, textures: &mut impl TextureSource) {
        let base = &mut m.base;
        if let Some([r, g, b]) = self.diffuse {
            base.base_color = Color::linear_rgba(r, g, b, base.base_color.alpha());
        }
        if !self.flips.is_empty() {
            let tracks = self
                .flips
                .iter()
                .map(|controller| {
                    let images = controller
                        .sources
                        .iter()
                        .map(|path| textures.texture(path.as_deref()?, true))
                        .collect();
                    Track {
                        controller: controller.clone(),
                        images,
                    }
                })
                .collect();
            let anim = OblivionFlipAnim(tracks);
            let [color, glow] = anim.changes(base, 0.);
            if color.is_some() {
                base.base_color_texture = color;
            }
            if glow.is_some() {
                base.emissive_texture = glow;
            }
            m.extension.oblivion_flip = Some(anim.into());
        }
        if base.emissive_texture.is_some() && base.emissive == LinearRgba::BLACK {
            base.emissive = LinearRgba::WHITE;
        }
    }
}
