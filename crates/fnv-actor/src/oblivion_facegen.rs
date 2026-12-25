//! Oblivion (TES4) FaceGen appearance, hair tinting, and `.lip` viseme morph helpers.
//!
//! Assumed of `Oblivion.esm` and the Oblivion BSAs `[hypothesis]`:
//! - `NPC_` records store `HCLR` as `RGB0` (`[r, g, b, pad]` with `pad == 0`).
//!   [design] Double the hair channels as for Fallout, with an upper cap for TES4.
//! - FaceGen coefficient subrecords are `FGGS` = 200 bytes (50 LE `f32`), `FGGA` = 120 bytes
//!   (30 LE `f32`), and `FGTS` = 200 bytes (50 LE `f32`).
//! - Oblivion `.lip` animations run at 30 FPS (`[documented: docs/spec-notes/lipsync.md §2.4]`).
//!
//! This module stays crate-local to `fnv-actor` (no `fnv-voice` dependency): callers in
//! `engine/nvforever` pass sampled `(channel, weight)` slices directly.

use std::collections::BTreeMap;

use crate::facegen::{add_coefficients, Egm, Egt};
use crate::records::FaceGen;
use crate::tri::{label_aliases, Tri};

/// Symmetric geometry FaceGen coefficient count (`FGGS`, 200 bytes of LE `f32`).
pub const OBLIVION_FGGS_COUNT: usize = 50;
/// Asymmetric geometry FaceGen coefficient count (`FGGA`, 120 bytes of LE `f32`).
pub const OBLIVION_FGGA_COUNT: usize = 30;
/// Symmetric texture FaceGen coefficient count (`FGTS`, 200 bytes of LE `f32`).
pub const OBLIVION_FGTS_COUNT: usize = 50;

/// Byte length of an Oblivion `FGGS` subrecord (`50 × 4`).
pub const OBLIVION_FGGS_BYTES: usize = OBLIVION_FGGS_COUNT * 4;
/// Byte length of an Oblivion `FGGA` subrecord (`30 × 4`).
pub const OBLIVION_FGGA_BYTES: usize = OBLIVION_FGGA_COUNT * 4;
/// Byte length of an Oblivion `FGTS` subrecord (`50 × 4`).
pub const OBLIVION_FGTS_BYTES: usize = OBLIVION_FGTS_COUNT * 4;

/// Playback rate of Oblivion/Bethesda `.lip` animation frames
/// `[documented: docs/spec-notes/lipsync.md §2.4]`.
pub const OBLIVION_LIP_FPS: f32 = 30.0;
/// Upper clamp applied to resolved `.lip` viseme morph weights `[design]`.
pub const OBLIVION_MAX_VISEME_WEIGHT: f32 = 1.0;

/// Tolerance for treating a FaceGen coefficient as neutral zero `[design]`.
const FACEGEN_NEUTRAL_EPSILON: f64 = 1e-6;

/// Oblivion sex+age face texture brackets (`head<race><f|m><10..60>[_n].dds`).
/// [observed: 2026-12-22, TES IV: Oblivion GOTY Deluxe 1.2.0416 (GOG),
/// `Oblivion - Textures - Compressed.bsa` (v103, flags `0x707`) contains 96 matching
/// entries: 48 diffuse + 48 `_n.dds` normal maps across `argonian`, `darkelf`,
/// `imperial`, and `orc` (24 each; 16 per bracket)].
pub const OBLIVION_FACE_AGE_BRACKETS: [u8; 6] = [10, 20, 30, 40, 50, 60];

/// Quantizes a FaceGen age estimate (in years) to one of [`OBLIVION_FACE_AGE_BRACKETS`],
/// defaulting non-finite values to `30`.
/// [design] Midpoint bracket boundaries (`<15..55`) and fallback `30`.
/// [hypothesis] Matches original 2006 runtime bracket selection pending a capture probe.
pub fn oblivion_age_bracket(age_years: f32) -> u8 {
    if !age_years.is_finite() {
        return 30;
    }
    if age_years < 15.0 {
        10
    } else if age_years < 25.0 {
        20
    } else if age_years < 35.0 {
        30
    } else if age_years < 45.0 {
        40
    } else if age_years < 55.0 {
        50
    } else {
        60
    }
}

/// Estimates an Oblivion actor's age in years from combined FaceGen coefficients (`fg`)
/// and the FaceGen `si.ctl` age control (`ctl_age`), falling back cleanly to `30.0`
/// for neutral/absent data.
///
/// The `.ctl` age control is a linear functional of the face coefficients: value =
/// `offset + dot(dir, coeffs)` [documented: FaceGen SDK manual, "File Formats", CTL —
/// matching [`crate::facegen::OffsetControl`] linear projection]. The result is used
/// directly, without normalizing by `|dir|^2`. A control whose direction is all zero (or
/// non-finite) carries no age information and is ignored; if neither the shape nor the
/// texture part is usable the estimate falls back to `30.0` [design].
pub fn estimate_oblivion_face_age(
    fg: Option<&FaceGen>,
    ctl_age: Option<&crate::facegen::OffsetControl>,
) -> f32 {
    let Some(fg) = fg else {
        return 30.0;
    };
    if let Some(ctl) = ctl_age {
        let project = |dir: &[f32], coeffs: &[f64], offset: f32| -> Option<f64> {
            let n = dir.len().min(coeffs.len());
            if n == 0 {
                return None;
            }
            let mut has_dir = false;
            let mut dot = 0.0f64;
            for i in 0..n {
                let d = f64::from(dir[i]);
                let c = sanitize_f64(coeffs[i]);
                if d.is_finite() {
                    if d.abs() > 1e-9 {
                        has_dir = true;
                    }
                    dot += d * c;
                }
            }
            has_dir.then(|| f64::from(offset) + dot)
        };
        let s = project(&ctl.shape, &fg.fggs, ctl.shape_offset);
        let t = project(&ctl.texture, &fg.fgts, ctl.texture_offset);
        let est = match (s, t) {
            (Some(a), Some(b)) => 0.5 * (a + b),
            (Some(a), None) | (None, Some(a)) => a,
            (None, None) => 30.0,
        };
        if est.is_finite() {
            return (est as f32).clamp(10.0, 65.0);
        }
    }
    30.0
}

/// Resolves Oblivion's sex + age face diffuse & normal maps.
///
/// [hypothesis] Age-specific diffuse maps supply detail rather than standalone
/// skin color. Archive names alone do not establish the compositing operation.
/// [design] Prefer a verified base diffuse and the matching age normal, then
/// the normal beside the selected diffuse. Preserve custom paths without a base.
pub fn resolve_oblivion_face_texture(
    base_diffuse: &str,
    female: bool,
    age_years: f32,
    exists: impl Fn(&str) -> bool,
) -> (String, Option<String>) {
    let bracket = oblivion_age_bracket(age_years);
    let sex_ch = if female { 'f' } else { 'm' };
    let norm = base_diffuse.trim().replace('/', "\\");
    let extension = norm.rsplit_once('.');
    let dds = extension.filter(|(_, ext)| ext.eq_ignore_ascii_case("dds"));
    let stem = dds.map_or(norm.as_str(), |(stem, _)| stem);
    let candidate = match stem.as_bytes() {
        [prefix @ .., b'f' | b'F' | b'm' | b'M', b'1'..=b'6', b'0'] if dds.is_some() => {
            std::str::from_utf8(prefix).ok().filter(|s| !s.is_empty())
        }
        _ => None,
    };
    let mut diffuse = base_diffuse.to_owned();
    let mut base_stem = stem;
    if let Some(base) = candidate {
        let path = format!("{base}.dds");
        if exists(&crate::resolve::texture_path(&path)) {
            diffuse = path;
            base_stem = base;
        }
    }
    let age_normal = format!("{base_stem}{sex_ch}{bracket}_n.dds");
    if exists(&crate::resolve::texture_path(&age_normal)) {
        return (diffuse, Some(age_normal));
    }
    let fallback_normal = extension
        .map(|(name, ext)| {
            if dds.is_some() { format!("{base_stem}_n.dds") } else { format!("{name}_n.{ext}") }
        })
        .filter(|n| exists(&crate::resolve::texture_path(n)));
    (diffuse, fallback_normal)
}

/// Derives the canonical FaceGen `.egt` sibling path beside an Oblivion ear mesh NIF,
/// e.g. `meshes\characters\darkelf\earsdarkelf.nif` -> `meshes\characters\darkelf\earsdarkelf.egt`.
/// Returns `None` when the input is not a `.nif` path with a non-empty stem.
pub fn oblivion_ear_egt_path(ear_model_path: &str) -> Option<String> {
    let norm = ear_model_path.trim().replace('/', "\\").to_ascii_lowercase();
    let stem = norm.strip_suffix(".nif")?;
    if stem.is_empty() {
        return None;
    }
    Some(format!("{stem}.egt"))
}

/// How an actor's `HCLR` RGB value is mapped to a hair tint multiplier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HairTintMode {
    /// Existing FNV path: unclamped `2.0 * channel / 255.0` in sRGB space before
    /// converting to linear (`engine/nvforever/src/actors.rs`).
    FnvUnclampedLegacy,
    /// Oblivion path: `2.0 * channel / 255.0` (2x modulate) capped to `[0.0, 1.85]`
    /// before converting to linear with the IEC 61966-2-1 transfer function.
    OblivionClampedSrgb,
}

/// Select the hair tint mode for the active game data.
pub fn hair_tint_mode(oblivion: bool) -> HairTintMode {
    if oblivion {
        HairTintMode::OblivionClampedSrgb
    } else {
        HairTintMode::FnvUnclampedLegacy
    }
}

/// Decode a TES4 `HCLR` 4-byte subrecord as `RGB0`.
///
/// Oblivion stores `R = raw[0]`, `G = raw[1]`, `B = raw[2]`, and ignores the unused
/// padding byte `raw[3]` (`0` across all 2,482 `NPC_` records in `Oblivion.esm`).
pub fn decode_tes4_hclr(raw: [u8; 4]) -> Option<[u8; 3]> {
    Some([raw[0], raw[1], raw[2]])
}

/// IEC 61966-2-1 sRGB-to-linear transfer function for a single channel.
///
/// Non-finite and non-positive values return `0.0` so callers never receive `NaN`.
/// Values above `1.0` are converted with the extended power curve so the legacy FNV
/// unclamped `2.0 * c / 255.0` path matches `Color::srgb(...).to_linear()`.
pub fn srgb_to_linear(c: f32) -> f32 {
    if !c.is_finite() || c <= 0.0 {
        return 0.0;
    }
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Convert an `HCLR` RGB triplet into sRGB tint multipliers using `mode`.
///
/// Oblivion mode applies the hair colour as a 2x modulate (`2.0 * channel / 255.0`), the
/// same factor the FNV path already uses, so a mid-gray `HCLR` leaves the hair texture's
/// own brightness unchanged instead of halving it [hypothesis: 2x hair-colour modulate for
/// TES4 hair textures; re-verify against 2006 GOG GOTY Deluxe v1.2.0416 rendering]. The
/// [design] Oblivion tint is capped at `1.85` sRGB so near-white `HCLR` cannot blow out highlights
/// [design].
pub fn hair_tint_rgb_srgb_for_mode(hclr: [u8; 3], mode: HairTintMode) -> [f32; 3] {
    match mode {
        HairTintMode::OblivionClampedSrgb => {
            hclr.map(|c| (2.0 * f32::from(c) / 255.0).clamp(0.0, 1.85))
        }
        HairTintMode::FnvUnclampedLegacy => hclr.map(|c| 2.0 * f32::from(c) / 255.0),
    }
}

/// Convert an `HCLR` RGB triplet into sRGB tint multipliers.
///
/// - `oblivion == true`: 2x modulate capped to `[0.0, 1.85]`.
/// - `oblivion == false`: preserves FNV's unclamped `2.0 * c / 255.0` formula.
pub fn hair_tint_rgb_srgb(hclr: [u8; 3], oblivion: bool) -> [f32; 3] {
    hair_tint_rgb_srgb_for_mode(hclr, hair_tint_mode(oblivion))
}

/// Convert an `HCLR` RGB triplet into linear-space tint multipliers.
pub fn hair_tint_rgb_linear(hclr: [u8; 3], oblivion: bool) -> [f32; 3] {
    hair_tint_rgb_srgb(hclr, oblivion).map(srgb_to_linear)
}

/// Multiply a linear hair texture RGB sample by the actor's `HCLR` hair tint.
///
/// When `oblivion == true`, inputs and outputs are sanitized and clamped to `[0.0, 1.0]`,
/// preserving luminance neutrality whenever `tex_rgb` and `hclr` are neutral gray.
/// When `oblivion == false`, performs the unclamped legacy FNV multiply unchanged.
pub fn apply_hair_texture_tint(tex_rgb: [f32; 3], hclr: [u8; 3], oblivion: bool) -> [f32; 3] {
    let tint = hair_tint_rgb_linear(hclr, oblivion);
    if oblivion {
        [
            (sanitize_f32(tex_rgb[0]).clamp(0.0, 1.0) * tint[0]).clamp(0.0, 1.0),
            (sanitize_f32(tex_rgb[1]).clamp(0.0, 1.0) * tint[1]).clamp(0.0, 1.0),
            (sanitize_f32(tex_rgb[2]).clamp(0.0, 1.0) * tint[2]).clamp(0.0, 1.0),
        ]
    } else {
        [
            tex_rgb[0] * tint[0],
            tex_rgb[1] * tint[1],
            tex_rgb[2] * tint[2],
        ]
    }
}

fn sanitize_f32(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

fn sanitize_f64(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

fn sanitized_prefix(src: &[f64], max_len: usize) -> Vec<f64> {
    src.iter().take(max_len).copied().map(sanitize_f64).collect()
}

fn combine_and_fit(a: &[f64], b: &[f64], target_len: usize) -> Vec<f64> {
    let a_clean: Vec<f64> = a.iter().copied().map(sanitize_f64).collect();
    let b_clean: Vec<f64> = b.iter().copied().map(sanitize_f64).collect();
    let mut out = add_coefficients(&a_clean, &b_clean);
    out.truncate(target_len);
    out.resize(target_len, 0.0);
    for v in &mut out {
        *v = sanitize_f64(*v);
    }
    out
}

/// Decode exactly `expected_count` little-endian `f32` FaceGen coefficients into `f64`.
///
/// Returns `None` if `bytes.len()` does not equal `expected_count * 4` (or overflows).
/// Non-finite floats (`NaN`, `±inf`) are replaced with `0.0`.
pub fn decode_facegen_floats(bytes: &[u8], expected_count: usize) -> Option<Vec<f64>> {
    let need = expected_count.checked_mul(4)?;
    if bytes.len() != need {
        return None;
    }
    let out = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|chunk| {
            let v = f32::from_le_bytes(*chunk);
            if v.is_finite() { f64::from(v) } else { 0.0 }
        })
        .collect();
    Some(out)
}

/// Decode Oblivion `FGGS` (200 B), `FGGA` (120 B), and `FGTS` (200 B) subrecords.
///
/// Returns `None` when all three inputs are `None`, or when any present slice has the
/// wrong byte length. Omitted optional arrays stay empty, matching `FaceGen`'s reader.
pub fn decode_oblivion_facegen(
    fggs: Option<&[u8]>,
    fgga: Option<&[u8]>,
    fgts: Option<&[u8]>,
) -> Option<FaceGen> {
    if fggs.is_none() && fgga.is_none() && fgts.is_none() {
        return None;
    }
    let decoded_fggs = match fggs {
        Some(bytes) => decode_facegen_floats(bytes, OBLIVION_FGGS_COUNT)?,
        None => Vec::new(),
    };
    let decoded_fgga = match fgga {
        Some(bytes) => decode_facegen_floats(bytes, OBLIVION_FGGA_COUNT)?,
        None => Vec::new(),
    };
    let decoded_fgts = match fgts {
        Some(bytes) => decode_facegen_floats(bytes, OBLIVION_FGTS_COUNT)?,
        None => Vec::new(),
    };
    Some(FaceGen {
        fggs: decoded_fggs,
        fgga: decoded_fgga,
        fgts: decoded_fgts,
    })
}

/// Sum a race's default FaceGen coefficients with an NPC's own coefficients, using
/// [`add_coefficients`], and fit the result to Oblivion's `50 / 30 / 50` lengths.
///
/// Non-finite inputs and overflowing sums are replaced with `0.0`.
pub fn merge_oblivion_facegen(race_default: &FaceGen, npc_own: &FaceGen) -> FaceGen {
    FaceGen {
        fggs: combine_and_fit(&race_default.fggs, &npc_own.fggs, OBLIVION_FGGS_COUNT),
        fgga: combine_and_fit(&race_default.fgga, &npc_own.fgga, OBLIVION_FGGA_COUNT),
        fgts: combine_and_fit(&race_default.fgts, &npc_own.fgts, OBLIVION_FGTS_COUNT),
    }
}

/// Apply Oblivion symmetric (`FGGS`) and asymmetric (`FGGA`) `.egm` morphs to a copy of
/// `base_positions`.
///
/// Returns an unchanged copy if `base_positions.len() != egm.vertices` or if any mode
/// scale is non-finite. Non-finite coefficients are treated as `0.0`.
pub fn apply_oblivion_facegen_to_positions(
    base_positions: &[[f32; 3]],
    egm: &Egm,
    fg: &FaceGen,
) -> Vec<[f32; 3]> {
    let mut out = base_positions.to_vec();
    if base_positions.is_empty()
        || base_positions.len() > egm.vertices
        || egm.modes.iter().any(|(s, _)| !s.is_finite())
    {
        return out;
    }
    let sym = sanitized_prefix(&fg.fggs, OBLIVION_FGGS_COUNT);
    let asym = sanitized_prefix(&fg.fgga, OBLIVION_FGGA_COUNT);
    if base_positions.len() == egm.vertices {
        egm.apply(&mut out, &sym, &asym);
    } else {
        let mut padded = vec![[0.0f32; 3]; egm.vertices];
        padded[..base_positions.len()].copy_from_slice(base_positions);
        egm.apply(&mut padded, &sym, &asym);
        out.copy_from_slice(&padded[..base_positions.len()]);
    }
    out
}

/// Compute an Oblivion per-texel skin tint offset from an `.egt` file and `FGTS` weights.
///
/// Returns `None` if the `.egt` has zero dimensions or any non-finite mode scale.
pub fn oblivion_skin_offset(egt: &Egt, fg: &FaceGen) -> Option<Vec<[f32; 3]>> {
    if egt.rows == 0 || egt.columns == 0 || egt.modes.iter().any(|(s, _)| !s.is_finite()) {
        return None;
    }
    let sym = sanitized_prefix(&fg.fgts, OBLIVION_FGTS_COUNT);
    Some(egt.offset(&sym, &[]))
}

/// Return `true` when every FaceGen coefficient is finite and within `1e-6` of zero.
pub fn has_neutral_facegen(fg: &FaceGen) -> bool {
    let neutral = |slice: &[f64]| {
        slice
            .iter()
            .all(|v| v.is_finite() && v.abs() <= FACEGEN_NEUTRAL_EPSILON)
    };
    neutral(&fg.fggs) && neutral(&fg.fgga) && neutral(&fg.fgts)
}

/// Compute a data-driven Oblivion per-`(race, sex)` **own-delta** [`FaceGen`] (relative to
/// `RACE.facegen`, NEVER adding `RACE.facegen` into the actor's own coefficients).
///
/// 1. Exact winning `(race, female)` cohort per-coordinate median across non-player
///    [`crate::creator::Catalogue::faces`] with complete finite `FGGS` and `FGTS` channels;
///    `FGGA` stays neutral zero.
/// 2. When that exact cohort is absent:
///    - If the race has distinct authored sex-specific `RACE.facegen` baselines, keep own
///      delta neutral zero.
///    - Otherwise, when a compatible [`crate::facegen::OffsetControl`] (`gender_ctl`) and
///      compatible-head paired races (having both non-player male and female faces) exist,
///      estimate the signed within-race contrast along `gender_ctl` per channel (`q(x) =
///      offset + dot(d, race + own)` in `f64`, weighting each eligible race once, using each
///      channel's own direction and offset). With a local opposite-sex anchor, step from that
///      anchor by the measured contrast; with neither sex locally on a shared baseline, center
///      symmetrically by half the contrast `[design]`. Project `own += d * (target - q(0)) /
///      dot(d, d)` in `f64` with a non-degenerate norm guard (`1e-12`).
/// 3. With zero compatible evidence, return a neutral zero own delta honestly (never
///    fabricating sex-separation constants).
pub fn default_oblivion_face_delta(
    catalogue: &crate::creator::Catalogue,
    race: fnv_sim::FormId,
    female: bool,
    gender_ctl: Option<&crate::facegen::OffsetControl>,
) -> FaceGen {
    let is_complete_finite = |fg: &FaceGen| -> bool {
        fg.fggs.len() == OBLIVION_FGGS_COUNT
            && fg.fgts.len() == OBLIVION_FGTS_COUNT
            && fg.fggs.iter().all(|v| v.is_finite())
            && fg.fgts.iter().all(|v| v.is_finite())
    };
    let median_sorted = |vals: &mut [f64]| -> f64 {
        vals.sort_by(f64::total_cmp);
        let mid = vals.len() / 2;
        if vals.len() % 2 == 1 {
            vals[mid]
        } else {
            0.5 * (vals[mid - 1] + vals[mid])
        }
    };

    let exact_pool: Vec<&FaceGen> = catalogue
        .faces
        .iter()
        .filter(|f| {
            f.npc != fnv_sim::FormId::PLAYER_BASE
                && f.race == race
                && f.female == female
                && is_complete_finite(&f.facegen)
        })
        .map(|f| &f.facegen)
        .collect();

    if !exact_pool.is_empty() {
        let median_vec = |len: usize, pick: fn(&FaceGen) -> &[f64]| -> Vec<f64> {
            let mut vals = Vec::with_capacity(exact_pool.len());
            (0..len)
                .map(|i| {
                    vals.clear();
                    for fg in &exact_pool {
                        vals.push(pick(fg)[i]);
                    }
                    median_sorted(&mut vals)
                })
                .collect()
        };
        return FaceGen {
            fggs: median_vec(OBLIVION_FGGS_COUNT, |f| &f.fggs),
            fgga: vec![0.0; OBLIVION_FGGA_COUNT],
            fgts: median_vec(OBLIVION_FGTS_COUNT, |f| &f.fgts),
        };
    }

    let mut out = FaceGen {
        fggs: vec![0.0; OBLIVION_FGGS_COUNT],
        fgga: vec![0.0; OBLIVION_FGGA_COUNT],
        fgts: vec![0.0; OBLIVION_FGTS_COUNT],
    };

    // If the race already authors distinct male/female RACE.facegen baselines, leave own
    // delta neutral rather than layering a synthetic contrast over sex-specific baselines.
    let target_race_choice = catalogue.race(race);
    if let Some(rc) = target_race_choice {
        if let (Some(m), Some(f)) = (rc.facegen[0].as_ref(), rc.facegen[1].as_ref()) {
            if m != f {
                return out;
            }
        }
    }

    let Some(ctl) = gender_ctl else {
        return out;
    };

    let sex = usize::from(female);
    let head_path = |rid: fnv_sim::FormId, s: usize| -> Option<&str> {
        catalogue
            .head_models
            .get(&rid)
            .and_then(|h| h[s].as_deref())
            .filter(|p| !p.trim().is_empty())
    };
    // Require a resolved, non-empty compatible head model on BOTH sexes of the target race
    // (including the local opposite-sex anchor) AND on BOTH sexes of every donor race.
    // Never treat two missing paths as compatible or accept a mixed-head donor/anchor.
    let Some(target_head) = head_path(race, sex) else {
        return out;
    };
    if head_path(race, 1 - sex) != Some(target_head) {
        return out;
    }
    let head_compatible = |other_race: fnv_sim::FormId| -> bool {
        head_path(other_race, 0) == Some(target_head)
            && head_path(other_race, 1) == Some(target_head)
    };

    let race_channel = |rid: fnv_sim::FormId, s: usize, pick: fn(&FaceGen) -> &[f64], len: usize| -> Vec<f64> {
        let mut v = vec![0.0; len];
        if let Some(fg) = catalogue.race(rid).and_then(|r| r.facegen[s].as_ref()) {
            for (dst, &src) in v.iter_mut().zip(pick(fg).iter()) {
                *dst = sanitize_f64(src);
            }
        }
        v
    };

    let project_channel = |dir: &[f32], offset: f32, pick: fn(&FaceGen) -> &[f64], len: usize| -> Vec<f64> {
        let mut own = vec![0.0; len];
        if dir.len() != len || !offset.is_finite() || !dir.iter().all(|d| d.is_finite()) {
            return own;
        }
        let d64: Vec<f64> = dir.iter().map(|&x| f64::from(x)).collect();
        let norm_sq: f64 = d64.iter().map(|&x| x * x).sum();
        if !norm_sq.is_finite() || norm_sq < 1e-12 {
            return own;
        }
        let off = f64::from(offset);
        let reading = |race_vec: &[f64], own_vec: &[f64]| -> f64 {
            let dot: f64 = d64
                .iter()
                .enumerate()
                .map(|(i, &d)| d * (race_vec[i] + own_vec[i]))
                .sum();
            off + dot
        };

        // Group compatible non-player faces by race and sex to estimate paired within-race contrast.
        let mut by_race: BTreeMap<fnv_sim::FormId, (Vec<f64>, Vec<f64>)> = BTreeMap::new();
        for f in &catalogue.faces {
            if f.npc == fnv_sim::FormId::PLAYER_BASE
                || !is_complete_finite(&f.facegen)
                || !head_compatible(f.race)
            {
                continue;
            }
            let r_vec = race_channel(f.race, usize::from(f.female), pick, len);
            let q = reading(&r_vec, pick(&f.facegen));
            if !q.is_finite() {
                continue;
            }
            let entry = by_race.entry(f.race).or_default();
            if f.female {
                entry.1.push(q);
            } else {
                entry.0.push(q);
            }
        }

        let mut paired_diffs = Vec::new();
        for (males, females) in by_race.values_mut() {
            if males.is_empty() || females.is_empty() {
                continue;
            }
            let q_m = median_sorted(males);
            let q_f = median_sorted(females);
            let diff = if female { q_f - q_m } else { q_m - q_f };
            if diff.is_finite() {
                paired_diffs.push(diff);
            }
        }
        if paired_diffs.is_empty() {
            return own;
        }
        let paired_diff = median_sorted(&mut paired_diffs);

        let target_race_vec = race_channel(race, sex, pick, len);
        let cur_q = reading(&target_race_vec, &own);

        // Local opposite-sex anchor if present; otherwise symmetric centering around shared baseline.
        let mut opp_readings: Vec<f64> = catalogue
            .faces
            .iter()
            .filter(|f| {
                f.npc != fnv_sim::FormId::PLAYER_BASE
                    && f.race == race
                    && f.female != female
                    && is_complete_finite(&f.facegen)
            })
            .filter_map(|f| {
                let r_vec = race_channel(race, usize::from(f.female), pick, len);
                let q = reading(&r_vec, pick(&f.facegen));
                q.is_finite().then_some(q)
            })
            .collect();

        let target_q = if !opp_readings.is_empty() {
            median_sorted(&mut opp_readings) + paired_diff
        } else {
            cur_q + 0.5 * paired_diff
        };

        let step = (target_q - cur_q) / norm_sq;
        if step.is_finite() {
            for (dst, &d) in own.iter_mut().zip(d64.iter()) {
                *dst = d * step;
            }
        }
        own
    };

    out.fggs = project_channel(&ctl.shape, ctl.shape_offset, |f| &f.fggs, OBLIVION_FGGS_COUNT);
    out.fgts = project_channel(&ctl.texture, ctl.texture_offset, |f| &f.fgts, OBLIVION_FGTS_COUNT);
    out
}

/// One sampled `.lip` channel weight supplied by a caller outside `fnv-actor`.
#[derive(Debug, Clone, PartialEq)]
pub struct LipVisemeWeight {
    pub channel: String,
    pub weight: f32,
}

/// A `.lip` weight resolved onto an actual morph or modifier label inside a `.tri` file.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedMorphTarget {
    pub morph_name: String,
    pub weight: f32,
}

fn find_tri_label<'a>(tri: &'a Tri, alias: &str) -> Option<&'a str> {
    if let Some(m) = tri.morph(alias) {
        return Some(m.label.as_str());
    }
    tri.modifier(alias).map(|m| m.label.as_str())
}

/// Resolve sampled `.lip` `(channel, weight)` pairs against a head part's `.tri` targets.
///
/// - When `oblivion == false`, returns an empty `Vec`.
/// - Resolves phoneme/modifier names through [`label_aliases`] (e.g. `Eee` ↔ `Ee`,
///   `SquintLeft` ↔ `EyeSquintLeft`).
/// - Drops non-finite or zero weights, clamps positive weights to
///   `[0.0, OBLIVION_MAX_VISEME_WEIGHT]`, and deduplicates keeping the max weight per
///   canonical `.tri` morph name.
pub fn resolve_lip_morphs_for_tri(
    tri: &Tri,
    channels: &[(&str, f32)],
    oblivion: bool,
) -> Vec<ResolvedMorphTarget> {
    if !oblivion {
        return Vec::new();
    }
    let mut best: BTreeMap<String, f32> = BTreeMap::new();
    for &(channel, raw_weight) in channels {
        if !raw_weight.is_finite() {
            continue;
        }
        let weight = raw_weight.clamp(0.0, OBLIVION_MAX_VISEME_WEIGHT);
        if weight == 0.0 {
            continue;
        }
        for alias in label_aliases(channel) {
            if let Some(canonical) = find_tri_label(tri, alias) {
                best.entry(canonical.to_string())
                    .and_modify(|existing| {
                        if weight > *existing {
                            *existing = weight;
                        }
                    })
                    .or_insert(weight);
                break;
            }
        }
    }
    best.into_iter()
        .map(|(morph_name, weight)| ResolvedMorphTarget { morph_name, weight })
        .collect()
}

fn modifier_is_in_bounds(tri: &Tri, morph_name: &str) -> bool {
    if tri.morph(morph_name).is_some() {
        return true;
    }
    let Some(m) = tri.modifier(morph_name) else {
        return false;
    };
    let Some(end_target) = m.first_target.checked_add(m.indices.len()) else {
        return false;
    };
    end_target <= tri.positions.len()
        && m.indices.iter().all(|&i| (i as usize) < tri.positions.len())
}

/// Apply resolved `.lip` morph weights to a copy of `base` vertex positions.
///
/// Missing morph names, non-finite weights/deltas, and out-of-bounds indices are skipped
/// safely without panicking.
pub fn apply_lip_morphs_to_positions(
    base: &[[f32; 3]],
    tri: &Tri,
    resolved: &[ResolvedMorphTarget],
) -> Vec<[f32; 3]> {
    let mut out = base.to_vec();
    for target in resolved {
        if !target.weight.is_finite() {
            continue;
        }
        let weight = target.weight.clamp(0.0, OBLIVION_MAX_VISEME_WEIGHT);
        if weight == 0.0 || !modifier_is_in_bounds(tri, &target.morph_name) {
            continue;
        }
        let Some(displacements) = tri.displacements(&target.morph_name, None) else {
            continue;
        };
        for (vertex_index, delta) in displacements {
            if !delta[0].is_finite() || !delta[1].is_finite() || !delta[2].is_finite() {
                continue;
            }
            if let Some(pos) = out.get_mut(vertex_index as usize) {
                pos[0] += weight * delta[0];
                pos[1] += weight * delta[1];
                pos[2] += weight * delta[2];
            }
        }
    }
    out
}

/// Map a voice audio path (`.mp3`, `.wav`, `.ogg`, or `.lip`) to its sibling `.lip` path
/// with a lowercase `.lip` extension.
///
/// Only replaces an extension after the last path separator (`\` or `/`), so directory
/// names such as `Oblivion.esm\` are preserved intact.
pub fn lip_path_for_voice(voice_path: &str) -> String {
    let trimmed = voice_path.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let sep = trimmed.rfind(['\\', '/']);
    let dot = trimmed.rfind('.').filter(|&i| sep.is_none_or(|s| i > s));
    if let Some(i) = dot {
        let ext = &trimmed[i + 1..];
        if ext.eq_ignore_ascii_case("mp3")
            || ext.eq_ignore_ascii_case("wav")
            || ext.eq_ignore_ascii_case("ogg")
            || ext.eq_ignore_ascii_case("lip")
        {
            return format!("{}.lip", &trimmed[..i]);
        }
    }
    format!("{trimmed}.lip")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tri::tests::tri_bytes;

    #[test]
    fn face_texture_utf8_stems_and_adjacent_normal() {
        for path in ["caf\u{e9}12.dds", "caf\u{e9}_n.dds"] {
            let resolved = resolve_oblivion_face_texture(path, false, 30.0, |_| false);
            assert_eq!(resolved, (path.into(), None));
        }
        let resolved = resolve_oblivion_face_texture("caf\u{e9}.dds", true, 20.0, |p| {
            p == "textures\\caf\u{e9}_n.dds"
        });
        assert_eq!(resolved, ("caf\u{e9}.dds".into(), Some("caf\u{e9}_n.dds".into())));
    }

    #[test]
    fn face_texture_mixed_case_extension_and_verified_base() {
        let resolved = resolve_oblivion_face_texture("HeadImperialM.DdS", false, 30.0, |p| {
            p == r"textures\headimperialm.dds"
        });
        assert_eq!(resolved, ("HeadImperialM.DdS".into(), None));
        let resolved = resolve_oblivion_face_texture("HeadImperialM30.DDS", false, 30.0, |p| {
            matches!(p, r"textures\headimperial.dds" | r"textures\headimperialm30_n.dds")
        });
        assert_eq!(resolved, ("HeadImperial.dds".into(), Some("HeadImperialm30_n.dds".into())));
    }

    #[test]
    fn face_texture_custom_diffuse_survives_missing_base_and_normal() {
        for path in [
            r"textures\characters\custom\hero30.dds",
            r"textures\characters\custom\herom30.dds",
            r"textures\characters\custom\herof60.dds",
        ] {
            let resolved = resolve_oblivion_face_texture(path, true, 40.0, |p| p == path);
            assert_eq!(resolved, (path.into(), None));
        }
    }

    fn bytes_from_f32s(values: &[f32]) -> Vec<u8> {
        let mut out = Vec::with_capacity(values.len() * 4);
        for v in values {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out
    }

    #[test]
    fn decodes_hclr_rgb0_bytes() {
        // HCLR bytes read as `RGB0` [hypothesis]. Made-up colours.
        let cases = [
            ([0xa0, 0x9a, 0x96, 0x00], [160, 154, 150]),
            ([0x3a, 0x28, 0x1a, 0x00], [58, 40, 26]),
            ([0x20, 0x20, 0x20, 0x00], [32, 32, 32]),
        ];
        for (raw, expected) in cases {
            assert_eq!(decode_tes4_hclr(raw), Some(expected));
        }
        // Padding byte raw[3] is ignored even if non-zero.
        assert_eq!(
            decode_tes4_hclr([160, 154, 150, 255]),
            Some([160, 154, 150])
        );
    }

    #[test]
    fn oblivion_hair_tint_is_2x_modulate_capped_and_neutral() {
        // Synthetic warm neutral gray HCLR (original test value).
        let hclr = [160u8, 155, 150];
        let srgb = hair_tint_rgb_srgb(hclr, true);
        for (c, raw) in srgb.iter().zip(hclr) {
            assert!((*c - 2.0 * f32::from(raw) / 255.0).abs() < 1e-6, "2x modulate: {c}");
        }
        let linear = hair_tint_rgb_linear(hclr, true);
        assert!(linear[0] >= linear[1] && linear[1] >= linear[2], "no hue shift: {linear:?}");

        // Cap: near-white HCLR never exceeds 1.85 sRGB; black stays 0; mid-gray is identity.
        assert_eq!(hair_tint_rgb_srgb([255, 255, 255], true), [1.85; 3]);
        assert_eq!(hair_tint_rgb_srgb([0, 0, 0], true), [0.0; 3]);
        let mid = hair_tint_rgb_srgb([127, 128, 128], true);
        assert!(mid.iter().all(|c| (c - 1.0).abs() < 0.01), "mid-gray ~ identity: {mid:?}");
        // FNV mode stays uncapped for the same input.
        assert!(hair_tint_rgb_srgb([255, 255, 255], false)[0] > 1.85);

        // Oblivion multiply keeps neutral textures neutral and clamps output to [0, 1].
        let exact_gray = apply_hair_texture_tint([0.25, 0.25, 0.25], [128, 128, 128], true);
        assert_eq!(exact_gray[0], exact_gray[1]);
        assert_eq!(exact_gray[1], exact_gray[2]);
        let bright = apply_hair_texture_tint([0.9, 0.9, 0.9], [255, 255, 255], true);
        assert!(bright.iter().all(|c| (0.0..=1.0).contains(c)), "clamped: {bright:?}");
    }

    fn age_ctl(shape: Vec<f32>, shape_offset: f32, texture: Vec<f32>, texture_offset: f32) -> crate::facegen::OffsetControl {
        crate::facegen::OffsetControl { shape, shape_offset, texture, texture_offset }
    }

    #[test]
    fn face_age_is_offset_plus_dot_without_norm_scaling() {
        // Arbitrary synthetic control and coefficients: shape 20 + (2*3 + 0.5*-4) = 24,
        // texture 40 + 10*1 = 50; the estimate averages both parts -> 37.
        let fg = FaceGen { fggs: vec![3.0, -4.0], fgga: vec![], fgts: vec![1.0] };
        let ctl = age_ctl(vec![2.0, 0.5], 20.0, vec![10.0], 40.0);
        assert!((estimate_oblivion_face_age(Some(&fg), Some(&ctl)) - 37.0).abs() < 1e-4);
        // Scaling the direction scales the contribution linearly (no |dir|^2 division).
        let ctl2 = age_ctl(vec![4.0, 1.0], 20.0, vec![20.0], 40.0);
        assert!((estimate_oblivion_face_age(Some(&fg), Some(&ctl2)) - 44.0).abs() < 1e-4);
        // Shape-only control (texture direction all zero) uses the shape part alone.
        let shape_only = age_ctl(vec![2.0, 0.5], 20.0, vec![0.0], 40.0);
        assert!((estimate_oblivion_face_age(Some(&fg), Some(&shape_only)) - 24.0).abs() < 1e-4);
        // Result is clamped to the supported bracket range.
        let old = age_ctl(vec![100.0], 0.0, vec![], 0.0);
        assert_eq!(estimate_oblivion_face_age(Some(&FaceGen { fggs: vec![5.0], ..FaceGen::default() }), Some(&old)), 65.0);
    }

    #[test]
    fn face_age_zero_norm_and_missing_inputs_fall_back_safely() {
        let fg = FaceGen { fggs: vec![3.0, -4.0], fgga: vec![], fgts: vec![1.0] };
        // All-zero / non-finite directions carry no age information.
        let zero = age_ctl(vec![0.0, 0.0], 55.0, vec![f32::NAN], 55.0);
        assert_eq!(estimate_oblivion_face_age(Some(&fg), Some(&zero)), 30.0);
        // Empty coefficient lists, absent control, absent FaceGen.
        assert_eq!(estimate_oblivion_face_age(Some(&FaceGen::default()), Some(&age_ctl(vec![1.0], 50.0, vec![1.0], 50.0))), 30.0);
        assert_eq!(estimate_oblivion_face_age(Some(&fg), None), 30.0);
        assert_eq!(estimate_oblivion_face_age(None, Some(&zero)), 30.0);
        // Non-finite coefficients are sanitized instead of poisoning the estimate.
        let nan_fg = FaceGen { fggs: vec![f64::NAN, 1.0], fgga: vec![], fgts: vec![] };
        let est = estimate_oblivion_face_age(Some(&nan_fg), Some(&age_ctl(vec![1.0, 2.0], 30.0, vec![], 0.0)));
        assert!(est.is_finite() && (10.0..=65.0).contains(&est));
    }

    #[test]
    fn legacy_fnv_hair_tint_mode_is_preserved_unchanged() {
        let grey = [159, 154, 151];
        assert_eq!(hair_tint_mode(false), HairTintMode::FnvUnclampedLegacy);
        assert_eq!(hair_tint_mode(true), HairTintMode::OblivionClampedSrgb);

        let srgb = hair_tint_rgb_srgb(grey, false);
        assert!((srgb[0] - (2.0 * 159.0 / 255.0)).abs() < 1e-6);
        assert!((srgb[1] - (2.0 * 154.0 / 255.0)).abs() < 1e-6);
        assert!((srgb[2] - (2.0 * 151.0 / 255.0)).abs() < 1e-6);
        assert!(srgb[0] > 1.0 && srgb[1] > 1.0 && srgb[2] > 1.0);

        let linear = hair_tint_rgb_linear(grey, false);
        assert!(linear[0] > 1.0);
        let tex = [0.5, 0.4, 0.3];
        let legacy_out = apply_hair_texture_tint(tex, grey, false);
        for ((out, t), l) in legacy_out.iter().zip(tex).zip(linear) {
            assert!((*out - t * l).abs() < 1e-6);
        }
    }

    #[test]
    fn srgb_to_linear_handles_threshold_and_invalid_values() {
        assert_eq!(srgb_to_linear(0.0), 0.0);
        assert_eq!(srgb_to_linear(-0.5), 0.0);
        assert_eq!(srgb_to_linear(f32::NAN), 0.0);
        assert_eq!(srgb_to_linear(f32::INFINITY), 0.0);
        assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-6);
        assert!((srgb_to_linear(0.04045) - 0.04045 / 12.92).abs() < 1e-7);
        assert!((srgb_to_linear(0.5) - ((0.5_f32 + 0.055) / 1.055).powf(2.4)).abs() < 1e-6);
    }

    #[test]
    fn decode_facegen_validates_lengths_and_sanitizes_non_finite() {
        let mut fggs_vals = vec![0.25_f32; OBLIVION_FGGS_COUNT];
        fggs_vals[3] = f32::NAN;
        fggs_vals[4] = f32::INFINITY;
        let fggs = bytes_from_f32s(&fggs_vals);
        let fgga = bytes_from_f32s(&[-0.5_f32; OBLIVION_FGGA_COUNT]);
        let fgts = bytes_from_f32s(&[0.125_f32; OBLIVION_FGTS_COUNT]);

        let decoded = decode_oblivion_facegen(Some(&fggs), Some(&fgga), Some(&fgts)).unwrap();
        assert_eq!(decoded.fggs.len(), OBLIVION_FGGS_COUNT);
        assert_eq!(decoded.fgga.len(), OBLIVION_FGGA_COUNT);
        assert_eq!(decoded.fgts.len(), OBLIVION_FGTS_COUNT);
        assert_eq!(decoded.fggs[0], 0.25);
        assert_eq!(decoded.fggs[3], 0.0);
        assert_eq!(decoded.fggs[4], 0.0);
        assert_eq!(decoded.fgga[0], -0.5);
        assert_eq!(decoded.fgts[0], 0.125);

        assert!(decode_oblivion_facegen(None, None, None).is_none());
        let partial = decode_oblivion_facegen(Some(&fggs), None, None).unwrap();
        assert_eq!(partial.fggs.len(), OBLIVION_FGGS_COUNT);
        assert!(partial.fgga.is_empty());
        assert!(partial.fgts.is_empty());

        // Malformed lengths rejected for every subrecord.
        assert!(decode_oblivion_facegen(Some(&fggs[..196]), Some(&fgga), Some(&fgts)).is_none());
        assert!(decode_oblivion_facegen(Some(&fggs), Some(&fgga[..116]), Some(&fgts)).is_none());
        assert!(decode_oblivion_facegen(Some(&fggs), Some(&fgga), Some(&fgts[..12])).is_none());
        assert!(decode_facegen_floats(&[], usize::MAX).is_none());
    }

    #[test]
    fn merge_oblivion_facegen_sums_pads_truncates_and_sanitizes() {
        let race = FaceGen {
            fggs: vec![1.0, f64::NAN, 0.5],
            fgga: vec![0.25; 40],
            fgts: vec![f64::MAX],
        };
        let npc = FaceGen {
            fggs: vec![0.5, 2.0],
            fgga: vec![0.75],
            fgts: vec![f64::MAX],
        };
        let merged = merge_oblivion_facegen(&race, &npc);
        assert_eq!(merged.fggs.len(), OBLIVION_FGGS_COUNT);
        assert_eq!(merged.fgga.len(), OBLIVION_FGGA_COUNT);
        assert_eq!(merged.fgts.len(), OBLIVION_FGTS_COUNT);
        assert_eq!(merged.fggs[0], 1.5);
        assert_eq!(merged.fggs[1], 2.0);
        assert_eq!(merged.fggs[2], 0.5);
        assert_eq!(merged.fggs[3], 0.0);
        assert_eq!(merged.fgga[0], 1.0);
        assert_eq!(merged.fgga[1], 0.25);
        assert_eq!(merged.fgts[0], 0.0); // Overflowing f64::MAX + f64::MAX sanitized.
    }

    #[test]
    fn apply_oblivion_facegen_and_skin_offset_guard_mismatches() {
        let egm = Egm {
            vertices: 2,
            symmetric: 1,
            asymmetric: 1,
            basis_version: 7,
            modes: vec![
                (0.5, vec![[2, 0, 0], [0, 4, 0]]),
                (0.25, vec![[0, 0, 8], [4, 0, 0]]),
            ],
        };
        let fg = FaceGen {
            fggs: vec![1.0, f64::NAN],
            fgga: vec![2.0],
            fgts: vec![1.0],
        };
        let base = [[0.0_f32; 3], [1.0, 1.0, 1.0]];
        assert_eq!(
            apply_oblivion_facegen_to_positions(&base, &egm, &fg),
            vec![[1.0, 0.0, 4.0], [3.0, 3.0, 1.0]]
        );

        // Mismatched vertex count returns unchanged copy.
        let wrong = [[0.0_f32; 3], [1.0, 1.0, 1.0], [9.0; 3]];
        assert_eq!(
            apply_oblivion_facegen_to_positions(&wrong, &egm, &fg),
            wrong.to_vec()
        );

        // Non-finite scale returns unchanged copy.
        let mut bad_egm = egm.clone();
        bad_egm.modes[0].0 = f32::NAN;
        assert_eq!(
            apply_oblivion_facegen_to_positions(&base, &bad_egm, &fg),
            base.to_vec()
        );

        let egt = Egt {
            rows: 1,
            columns: 2,
            symmetric: 1,
            asymmetric: 0,
            basis_version: 81,
            modes: vec![(2.0, [vec![10, -10], vec![0, 0], vec![5, 5]])],
        };
        assert_eq!(
            oblivion_skin_offset(&egt, &fg),
            Some(vec![[20.0, 0.0, 10.0], [-20.0, 0.0, 10.0]])
        );
        let empty_egt = Egt { rows: 0, ..egt };
        assert!(oblivion_skin_offset(&empty_egt, &fg).is_none());
    }

    #[test]
    fn has_neutral_facegen_checks_epsilon_and_finiteness() {
        assert!(has_neutral_facegen(&FaceGen::default()));
        assert!(has_neutral_facegen(&FaceGen {
            fggs: vec![0.0, -0.0, 5e-7],
            fgga: vec![-5e-7],
            fgts: vec![0.0],
        }));
        assert!(!has_neutral_facegen(&FaceGen {
            fggs: vec![1e-4],
            ..FaceGen::default()
        }));
        assert!(!has_neutral_facegen(&FaceGen {
            fgts: vec![f64::NAN],
            ..FaceGen::default()
        }));
    }

    #[test]
    fn lip_morph_resolution_gating_aliases_clamping_and_apply() {
        let bytes = tri_bytes(
            3,
            &[
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [1.0, 0.0, -1.0],
            ],
            &[
                ("Ee", 0.5, vec![[2, 0, 0], [0, 0, 0], [0, 0, 0]]),
                ("Aah", 1.0, vec![[0, 0, 0], [0, 2, 0], [0, 0, 0]]),
            ],
            &[("BlinkLeft", vec![1]), ("EyeSquintLeft", vec![])],
        );
        let tri = Tri::parse(&bytes).unwrap();

        let channels = [
            ("Eee", 0.6),
            ("Ee", 1.5), // Alias collision: keeps max clamped weight 1.0.
            ("SquintLeft", 0.4),
            ("BlinkLeft", 0.5),
            ("Aah", -0.2),
            ("Unknown", 0.9),
            ("Aah", f32::NAN),
        ];

        // Gated off when not Oblivion.
        assert!(resolve_lip_morphs_for_tri(&tri, &channels, false).is_empty());

        let resolved = resolve_lip_morphs_for_tri(&tri, &channels, true);
        assert_eq!(
            resolved,
            vec![
                ResolvedMorphTarget {
                    morph_name: "BlinkLeft".into(),
                    weight: 0.5,
                },
                ResolvedMorphTarget {
                    morph_name: "Ee".into(),
                    weight: 1.0,
                },
                ResolvedMorphTarget {
                    morph_name: "EyeSquintLeft".into(),
                    weight: 0.4,
                },
            ]
        );

        let moved = apply_lip_morphs_to_positions(&tri.positions[..3], &tri, &resolved);
        assert_eq!(moved, vec![[1.0, 0.0, 0.0], [1.0, 0.0, -0.5], [0.0, 1.0, 0.0]]);

        // Hand-constructed malformed modifier must not panic.
        let mut bad_tri = tri.clone();
        bad_tri.modifiers[0].first_target = 999;
        let safe = apply_lip_morphs_to_positions(&tri.positions[..3], &bad_tri, &resolved);
        assert_eq!(safe, vec![[1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
    }

    #[test]
    fn lip_path_for_voice_maps_audio_extensions_to_lowercase_lip() {
        assert_eq!(
            lip_path_for_voice(r"sound\voice\oblivion.esm\imperial\m\line_1.mp3"),
            r"sound\voice\oblivion.esm\imperial\m\line_1.lip"
        );
        assert_eq!(
            lip_path_for_voice(r"Sound\Voice\Oblivion.esm\Imperial\M\Line_1.MP3"),
            r"Sound\Voice\Oblivion.esm\Imperial\M\Line_1.lip"
        );
        assert_eq!(lip_path_for_voice("voice/a/line.WAV"), "voice/a/line.lip");
        assert_eq!(lip_path_for_voice("voice/a/line.OGG"), "voice/a/line.lip");
        assert_eq!(lip_path_for_voice("voice/a/line.LIP"), "voice/a/line.lip");
        assert_eq!(
            lip_path_for_voice(r"sound\voice\oblivion.esm\imperial\line_1"),
            r"sound\voice\oblivion.esm\imperial\line_1.lip"
        );
        assert_eq!(lip_path_for_voice(""), "");
    }

    #[test]
    fn oblivion_ear_egt_path_normalizes_and_rejects_non_nif() {
        assert_eq!(
            oblivion_ear_egt_path(r"Meshes/Characters/DarkElf/EarsDarkElfM.NIF").as_deref(),
            Some(r"meshes\characters\darkelf\earsdarkelfm.egt")
        );
        assert_eq!(
            oblivion_ear_egt_path(r"meshes\characters\darkelf\earsdarkelff.nif").as_deref(),
            Some(r"meshes\characters\darkelf\earsdarkelff.egt")
        );
        assert_eq!(oblivion_ear_egt_path(r"textures\characters\ears.dds"), None);
        assert_eq!(oblivion_ear_egt_path(".nif"), None);
    }

    #[test]
    fn default_oblivion_face_delta_uses_exact_cohort_and_paired_ctl_without_fabrication() {
        use crate::creator::{AuthoredFace, Catalogue, RaceChoice};
        use crate::facegen::OffsetControl;
        use fnv_sim::FormId;

        let make_fg = |s0: f64, s1: f64, t0: f64, t1: f64| {
            let mut fggs = vec![0.0; OBLIVION_FGGS_COUNT];
            let mut fgts = vec![0.0; OBLIVION_FGTS_COUNT];
            fggs[0] = s0;
            fggs[1] = s1;
            fgts[0] = t0;
            fgts[1] = t1;
            FaceGen { fggs, fgga: vec![0.25; OBLIVION_FGGA_COUNT], fgts }
        };
        let make_race = |id: u32, fg: Option<FaceGen>| RaceChoice {
            id: FormId(id),
            name: format!("Race{id}"),
            edid: format!("Race{id}"),
            hairs: [Vec::new(), Vec::new()],
            eyes: [Vec::new(), Vec::new()],
            default_hair: [None, None],
            older: None,
            facegen: [fg.clone(), fg],
            base_attributes: None,
        };
        let make_face = |npc: u32, race: u32, female: bool, fg: FaceGen| AuthoredFace {
            npc: FormId(npc),
            preset: false,
            name: None,
            race: FormId(race),
            female,
            facegen: fg,
            hair: None,
            hair_color: None,
            eyes: None,
            head_parts: Vec::new(),
        };

        // 1. Zero-evidence empty catalogue stays strictly neutral (no fabricated sex constants).
        let empty = Catalogue::default();
        assert!(has_neutral_facegen(&default_oblivion_face_delta(&empty, FormId(0x900), true, None)));
        assert!(has_neutral_facegen(&default_oblivion_face_delta(&empty, FormId(0x900), false, None)));

        // 2. Exact cohort median excludes PLAYER_BASE, averages even counts, keeps FGGA neutral,
        //    and NEVER adds RACE.facegen into the returned own delta.
        let race_base = make_fg(5.0, 0.0, 4.0, 0.0);
        let mut cat = Catalogue {
            races: vec![
                make_race(0x100, Some(race_base.clone())),
                make_race(0x200, Some(make_fg(0.0, 0.0, 0.0, 0.0))),
                make_race(0x300, Some(make_fg(0.0, 0.0, 0.0, 0.0))),
                make_race(0x400, Some(make_fg(0.0, 0.0, 0.0, 0.0))),
            ],
            faces: vec![
                // Player base outlier MUST be excluded
                make_face(FormId::PLAYER_BASE.0, 0x100, true, make_fg(999.0, 999.0, 999.0, 999.0)),
                // Exact cohort for (0x100, female): own median should be s0=2.0, t0=6.0
                make_face(0x1001, 0x100, true, make_fg(1.0, 0.0, 4.0, 0.0)),
                make_face(0x1002, 0x100, true, make_fg(3.0, 0.0, 8.0, 0.0)),
                // Paired reference race 0x100 males (s0=-1.0, t0=-2.0) -> female-male delta = +3.0 shape, +8.0 tex
                make_face(0x1003, 0x100, false, make_fg(-1.0, 0.0, -2.0, 0.0)),
                // One-sex local anchor on 0x200 (only male present: s0=0.5, t0=1.0)
                make_face(0x2001, 0x200, false, make_fg(0.5, 0.0, 1.0, 0.0)),
                // Incompatible head race 0x400 with huge opposite contrast (must be excluded)
                make_face(0x4001, 0x400, false, make_fg(100.0, 0.0, 100.0, 0.0)),
                make_face(0x4002, 0x400, true, make_fg(-100.0, 0.0, -100.0, 0.0)),
            ],
            head_models: BTreeMap::from([
                (FormId(0x100), [Some("shared_head.nif".into()), Some("shared_head.nif".into())]),
                (FormId(0x200), [Some("shared_head.nif".into()), Some("shared_head.nif".into())]),
                (FormId(0x300), [Some("shared_head.nif".into()), Some("shared_head.nif".into())]),
                (FormId(0x400), [Some("other_head.nif".into()), Some("other_head.nif".into())]),
            ]),
            ..Default::default()
        };

        let exact = default_oblivion_face_delta(&cat, FormId(0x100), true, None);
        assert!((exact.fggs[0] - 2.0).abs() < 1e-9, "exact cohort median own s0");
        assert!((exact.fgts[0] - 6.0).abs() < 1e-9, "exact cohort median own t0");
        assert!(exact.fgga.iter().all(|&v| v == 0.0), "FGGA stays neutral");

        // 3. Absent exact cohort on 0x200 (one-sex local male anchor) with non-unit CTL vs
        //    reversed CTL (-d) and distinct shape/texture offsets: both MUST produce the exact
        //    same physical projection along the axis (zero hardcoded sign or norm assumption!).
        let mut s_dir = vec![0.0_f32; OBLIVION_FGGS_COUNT];
        let mut t_dir = vec![0.0_f32; OBLIVION_FGTS_COUNT];
        s_dir[0] = 2.5;
        t_dir[0] = 1.5;
        let ctl_pos = OffsetControl {
            shape: s_dir.clone(),
            shape_offset: 10.0,
            texture: t_dir.clone(),
            texture_offset: -7.0,
        };
        let ctl_rev = OffsetControl {
            shape: s_dir.iter().map(|v| -v).collect(),
            shape_offset: -3.0,
            texture: t_dir.iter().map(|v| -v).collect(),
            texture_offset: 22.0,
        };

        // Absent CTL -> neutral zero.
        assert!(has_neutral_facegen(&default_oblivion_face_delta(&cat, FormId(0x200), true, None)));

        let proj_pos = default_oblivion_face_delta(&cat, FormId(0x200), true, Some(&ctl_pos));
        let proj_rev = default_oblivion_face_delta(&cat, FormId(0x200), true, Some(&ctl_rev));
        // Anchor male s0=0.5 + paired contrast (+3.0) => target own s0 = 3.5; t0 = 1.0 + 8.0 = 9.0
        assert!((proj_pos.fggs[0] - 3.5).abs() < 1e-6, "pos s0={}", proj_pos.fggs[0]);
        assert!((proj_pos.fgts[0] - 9.0).abs() < 1e-6, "pos t0={}", proj_pos.fgts[0]);
        assert!((proj_rev.fggs[0] - proj_pos.fggs[0]).abs() < 1e-6, "reversed axis invariance s0");
        assert!((proj_rev.fgts[0] - proj_pos.fgts[0]).abs() < 1e-6, "reversed axis invariance t0");

        // 4. Neither sex locally (0x300, shared baseline): symmetric half-step (+/- 1.5 shape, +/- 4.0 tex).
        let sym_f = default_oblivion_face_delta(&cat, FormId(0x300), true, Some(&ctl_pos));
        let sym_m = default_oblivion_face_delta(&cat, FormId(0x300), false, Some(&ctl_pos));
        assert!((sym_f.fggs[0] - 1.5).abs() < 1e-6);
        assert!((sym_m.fggs[0] + 1.5).abs() < 1e-6);
        assert!((sym_f.fgts[0] - 4.0).abs() < 1e-6);
        assert!((sym_m.fgts[0] + 4.0).abs() < 1e-6);

        // 5. Degenerate zero-norm CTL -> neutral zero.
        let ctl_zero = OffsetControl {
            shape: vec![0.0; OBLIVION_FGGS_COUNT],
            shape_offset: 1.0,
            texture: vec![0.0; OBLIVION_FGTS_COUNT],
            texture_offset: 2.0,
        };
        assert!(has_neutral_facegen(&default_oblivion_face_delta(&cat, FormId(0x300), true, Some(&ctl_zero))));

        // 6. Race with distinct authored male/female RACE.facegen baselines stays neutral.
        cat.races.push(RaceChoice {
            id: FormId(0x500),
            name: "Distinct".into(),
            edid: "Distinct".into(),
            hairs: [Vec::new(), Vec::new()],
            eyes: [Vec::new(), Vec::new()],
            default_hair: [None, None],
            older: None,
            facegen: [Some(make_fg(-1.0, 0.0, 0.0, 0.0)), Some(make_fg(1.0, 0.0, 0.0, 0.0))],
            base_attributes: None,
        });
        assert!(has_neutral_facegen(&default_oblivion_face_delta(&cat, FormId(0x500), true, Some(&ctl_pos))));

        // 7. Mixed-head donor (matching female head, unrelated male head) MUST NOT contribute
        //    a false contrast, and missing heads on both target and donor MUST abstain neutrally.
        let mut mixed_cat = Catalogue {
            races: vec![
                make_race(0x600, Some(make_fg(0.0, 0.0, 0.0, 0.0))),
                make_race(0x601, Some(make_fg(0.0, 0.0, 0.0, 0.0))),
                make_race(0x602, Some(make_fg(0.0, 0.0, 0.0, 0.0))),
                make_race(0x603, Some(make_fg(0.0, 0.0, 0.0, 0.0))),
                make_race(0x604, Some(make_fg(0.0, 0.0, 0.0, 0.0))),
            ],
            faces: vec![
                // Donor 0x600 has matching female head ("shared.nif") but unrelated male head ("beast.nif")!
                make_face(0x6001, 0x600, false, make_fg(-5.0, 0.0, -5.0, 0.0)),
                make_face(0x6002, 0x600, true, make_fg(5.0, 0.0, 5.0, 0.0)),
                // Donor 0x602 has BOTH heads missing (None, None)
                make_face(0x6021, 0x602, false, make_fg(-4.0, 0.0, -4.0, 0.0)),
                make_face(0x6022, 0x602, true, make_fg(4.0, 0.0, 4.0, 0.0)),
                // Local anchor for target 0x604 (male head differs from female head!)
                make_face(0x6041, 0x604, false, make_fg(1.0, 0.0, 1.0, 0.0)),
            ],
            head_models: BTreeMap::from([
                (FormId(0x600), [Some("beast.nif".into()), Some("shared.nif".into())]),
                (FormId(0x601), [Some("shared.nif".into()), Some("shared.nif".into())]),
                (FormId(0x602), [None, None]),
                (FormId(0x603), [None, None]),
                (FormId(0x604), [Some("other.nif".into()), Some("shared.nif".into())]),
            ]),
            ..Default::default()
        };
        // 0x601 has valid shared head, but only donor 0x600 is mixed-head -> must abstain!
        assert!(has_neutral_facegen(&default_oblivion_face_delta(&mixed_cat, FormId(0x601), true, Some(&ctl_pos))));
        // 0x603 has missing heads and donor 0x602 also has missing heads -> must abstain (None != None)!
        assert!(has_neutral_facegen(&default_oblivion_face_delta(&mixed_cat, FormId(0x603), true, Some(&ctl_pos))));
        // Even with a valid shared donor added, mixed-head target 0x604 (male != female) must abstain!
        mixed_cat.faces.push(make_face(0x6011, 0x601, false, make_fg(-1.0, 0.0, -1.0, 0.0)));
        mixed_cat.faces.push(make_face(0x6012, 0x601, true, make_fg(2.0, 0.0, 2.0, 0.0)));
        assert!(has_neutral_facegen(&default_oblivion_face_delta(&mixed_cat, FormId(0x604), true, Some(&ctl_pos))));
    }
}
