//! TES4 RACE body indices and BMDT slots [hypothesis]. Use only the race's
//! authored tail model and texture, including for custom beast races.
use super::{push_race_part, slot, FormId, Part, RacePart};

pub(super) fn push_body(parts: &mut Vec<Part>, race: FormId, p: &RacePart, covered: u32) {
    let (role, mask) = match p.index {
        0 => ("body:upper_body", slot::UPPER_BODY),
        1 => ("body:lower_body", 1 << 3),
        2 => ("body:hand", 1 << 4),
        3 => ("body:foot", 1 << 5),
        4 => ("body:tail", 1 << 15),
        _ => return,
    };
    if covered & mask == 0 {
        push_race_part(parts, role.into(), race, p, None);
    }
}

/// [design] Average the FGTS-weighted head offset in shader units. Body UVs
/// differ from the head, so only transfer the uniform colour shift.
pub fn mean_tint(pixels: impl Iterator<Item = [f32; 3]>) -> Option<[f32; 3]> {
    let mut sum = [0.0_f64; 3];
    let mut count = 0u64;
    for rgb in pixels {
        if !rgb.iter().all(|v| v.is_finite()) {
            return None;
        }
        for (total, v) in sum.iter_mut().zip(rgb) {
            *total += f64::from(v);
        }
        count += 1;
    }
    (count > 0).then(|| sum.map(|v| (v / count as f64) as f32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::first_person::head_slots;

    #[test]
    fn equipment_is_only_headgear_in_fallout() {
        assert_eq!(head_slots(true), 3);
        assert_eq!(head_slots(false), 0x17e03);
        for bit in 9..=14 {
            assert_eq!(head_slots(true) & (1 << bit), 0);
            assert_ne!(head_slots(false) & (1 << bit), 0);
        }
    }

    #[test]
    fn beast_tail_uses_race_model_and_icon_unless_replaced() {
        for name in ["argonian", "khajiit"] {
            let p = RacePart {
                index: 4,
                model: Some(format!("{name}.nif")),
                icon: Some(format!("{name}.dds")),
            };
            let mut parts = Vec::new();
            push_body(&mut parts, FormId(1), &p, 0x7fff);
            push_body(&mut parts, FormId(1), &p, 1 << 15);
            assert_eq!(parts.len(), 1);
            assert_eq!(parts[0].role, "body:tail");
            assert!(parts[0].model.ends_with(&format!("{name}.nif")));
            assert!(parts[0]
                .texture
                .as_ref()
                .unwrap()
                .ends_with(&format!("{name}.dds")));
        }
    }

    #[test]
    fn uniform_body_tint_keeps_signed_head_delta() {
        assert_eq!(
            mean_tint([[2., -3., 1.], [0., 1., -1.]].into_iter()),
            Some([1., -1., 0.])
        );
        assert_eq!(mean_tint(std::iter::empty()), None);
        assert_eq!(mean_tint([[f32::NAN; 3]].into_iter()), None);
    }
}
