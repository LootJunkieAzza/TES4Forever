//! Generic TES IV: Oblivion NIF/Havok constrained-object classifier.
//!
//! Replaces brittle EDID/path whitelists (`PrisonCellChains01`, `clutter\signs\sign*`)
//! with a clean record-type & Havok-motion classifier so hanging chains, tavern/shop
//! signs, lanterns, tapestries, Shivering Isles `RootHavok*` hanging roots, `UpperScales01`,
//! and constrained `CLOT`/`ARMO`/`MISC` props all simulate cleanly through the shared
//! Havok object-ragdoll pipeline.

/// Returns `true` for TES4 Oblivion base record signatures that author Havok-constrained
/// swinging/hanging world fixtures (`ACTI` signs/scales, `STAT` chains/roots/tapestries,
/// `LIGH` hanging lamps/chandeliers, `MISC`/`CLOT`/`ARMO` jointed props).
#[inline]
pub const fn is_oblivion_constrained_base(sig: &[u8; 4]) -> bool {
    matches!(sig, b"ACTI" | b"STAT" | b"LIGH" | b"MISC" | b"CLOT" | b"ARMO")
}

/// Returns `true` when an Oblivion NIF mixes at least one fixed/keyframed anchor body
/// with at least one dynamic body (e.g. a 1-bracket + 1-signboard hanging sign or a
/// ceiling-anchored hanging chain/lamp).
#[inline]
pub const fn is_anchored_dynamic_fixture(dynamic_count: usize, anchor_count: usize) -> bool {
    dynamic_count > 0 && anchor_count > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constrained_base_covers_all_oblivion_fixture_record_types() {
        for sig in [b"ACTI", b"STAT", b"LIGH", b"MISC", b"CLOT", b"ARMO"] {
            assert!(is_oblivion_constrained_base(sig), "expected {sig:?} supported");
        }
        assert!(!is_oblivion_constrained_base(b"DOOR"));
        assert!(!is_oblivion_constrained_base(b"CONT"));
    }
}
