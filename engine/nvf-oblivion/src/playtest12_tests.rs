use std::collections::{BTreeMap, BTreeSet};

// ---------------------------------------------------------------------------
// 1. `terrain.wesl` Define-Matrix Symbol Guard
// ---------------------------------------------------------------------------

fn eval_wesl_cond(expr: &str, defs: &BTreeMap<&str, bool>) -> bool {
    let s = expr.trim();
    if let Some(inner) = strip_outer_parens(s) {
        return eval_wesl_cond(inner, defs);
    }
    if let Some(pos) = find_top_level_op(s, "||") {
        return eval_wesl_cond(&s[..pos], defs) || eval_wesl_cond(&s[pos + 2..], defs);
    }
    if let Some(pos) = find_top_level_op(s, "&&") {
        return eval_wesl_cond(&s[..pos], defs) && eval_wesl_cond(&s[pos + 2..], defs);
    }
    if let Some(rest) = s.strip_prefix('!') {
        return !eval_wesl_cond(rest, defs);
    }
    defs.get(s).copied().unwrap_or(false)
}

fn strip_outer_parens(s: &str) -> Option<&str> {
    if !s.starts_with('(') || !s.ends_with(')') {
        return None;
    }
    let mut depth = 0i32;
    for (i, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 && i + 1 < s.len() {
                    return None;
                }
            }
            _ => {}
        }
    }
    (depth == 0).then(|| &s[1..s.len() - 1])
}

fn find_top_level_op(s: &str, op: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let op_b = op.as_bytes();
    let mut depth = 0i32;
    let mut i = 0usize;
    while i + op_b.len() <= bytes.len() {
        match bytes[i] {
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ if depth == 0 && &bytes[i..i + op_b.len()] == op_b => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

fn parse_leading_if(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim_start();
    let rest = trimmed.strip_prefix("@if(")?;
    let mut depth = 1i32;
    for (i, ch) in rest.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&rest[..i], rest[i + 1..].trim_start()));
                }
            }
            _ => {}
        }
    }
    None
}

fn extract_import_symbols(import_tail: &str) -> Vec<String> {
    let stmt = import_tail.trim().trim_end_matches(';');
    if let (Some(l), Some(r)) = (stmt.find('{'), stmt.rfind('}')) {
        stmt[l + 1..r]
            .split(',')
            .map(|tok| tok.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    } else if let Some(last) = stmt.rsplit("::").next() {
        vec![last.trim().to_string()]
    } else {
        Vec::new()
    }
}

fn extract_fn_name(tail: &str) -> Option<String> {
    let after = tail.strip_prefix("fn ")?;
    let name: String = after
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    (!name.is_empty()).then_some(name)
}

/// Evaluates `terrain.wesl` line-by-line under a concrete WESL define set, returning
/// `(active_declared_and_imported_symbols, active_source_lines)`.
fn preprocess_wesl_for_defines(
    src: &str,
    defs: &BTreeMap<&str, bool>,
) -> (BTreeSet<String>, Vec<(usize, String)>) {
    let mut declared = BTreeSet::new();
    let mut active_lines = Vec::new();
    let mut brace_stack: Vec<bool> = Vec::new();

    for (idx, raw_line) in src.lines().enumerate() {
        let line_no = idx + 1;
        let code = raw_line.split("//").next().unwrap_or("");
        let trimmed = code.trim();
        let parent_active = brace_stack.iter().all(|&b| b);

        let (line_active, body) = if let Some((cond, tail)) = parse_leading_if(trimmed) {
            (parent_active && eval_wesl_cond(cond, defs), tail)
        } else {
            (parent_active, trimmed)
        };

        let opens = body.chars().filter(|&c| c == '{').count();
        let closes = body.chars().filter(|&c| c == '}').count();

        if line_active && !body.is_empty() {
            if let Some(imp) = body.strip_prefix("import ") {
                for sym in extract_import_symbols(imp) {
                    declared.insert(sym);
                }
            } else if let Some(fn_name) = extract_fn_name(body) {
                declared.insert(fn_name);
            }
            active_lines.push((line_no, body.to_string()));
        }

        if opens >= closes {
            for _ in 0..(opens - closes) {
                brace_stack.push(line_active);
            }
        } else {
            for _ in 0..(closes - opens) {
                brace_stack.pop();
            }
        }
    }
    (declared, active_lines)
}

#[test]
fn terrain_wesl_all_helpers_declared_across_all_define_combinations() {
    let terrain_wesl = include_str!("../../nvforever/src/terrain.wesl");
    let sampling_wesl = nvf_assets::terrain_sampling::SAMPLING_SOURCE;

    // 1. Unconditional helper declarations required for both Oblivion & FNV terrain rendering.
    assert!(
        terrain_wesl.contains("\nfn layer_repeat(instance_index: u32) -> f32 {"),
        "layer_repeat MUST be declared unconditionally (not gated by @if(TERRAIN_ANTI_TILING))"
    );
    assert!(
        !terrain_wesl.contains("@if(TERRAIN_ANTI_TILING) fn layer_repeat("),
        "layer_repeat must never be gated by TERRAIN_ANTI_TILING"
    );
    assert!(
        sampling_wesl.contains("fn terrain_steep_uv_offset("),
        "terrain_steep_uv_offset must be declared unconditionally in terrain_sampling.wesl"
    );

    let watched_helpers = [
        "layer_repeat",
        "layer_tile",
        "terrain_steep_uv_offset",
        "terrain_footprint",
        "terrain_taps",
        "layer_diffuse_antitiled",
        "layer_normal_antitiled",
        "parallax_tap",
        "parallax_shift",
        "parallax_shift_taps",
        "parallax_self_shadow",
        "height_params",
        "base_diffuse",
        "base_reference",
        "layer_reference",
    ];

    // 2. Sweep ALL 64 combinations of the 6 core terrain shader defines!
    let keys = [
        "BINDLESS",
        "TERRAIN_ANTI_TILING",
        "TERRAIN_HEIGHT_BLEND",
        "TERRAIN_PARALLAX",
        "VERTEX_UVS_A",
        "NVF_PHYSICAL_PBR",
    ];
    for mask in 0..(1u32 << keys.len()) {
        let mut defs = BTreeMap::new();
        for (bit, &k) in keys.iter().enumerate() {
            defs.insert(k, (mask & (1 << bit)) != 0);
        }
        defs.insert("SURFACE_BAKE", false);
        defs.insert("VERTEX_COLORS", true);
        defs.insert("VERTEX_UVS_B", true);
        defs.insert("VERTEX_TANGENTS", true);

        let (declared, active_lines) = preprocess_wesl_for_defines(terrain_wesl, &defs);
        for (line_no, line) in &active_lines {
            if line.starts_with("fn ") || line.starts_with("import ") {
                continue;
            }
            for helper in watched_helpers {
                let needle = format!("{helper}(");
                if let Some(pos) = line.find(&needle) {
                    let prev_ident = pos > 0
                        && (line.as_bytes()[pos - 1].is_ascii_alphanumeric()
                            || line.as_bytes()[pos - 1] == b'_');
                    if !prev_ident {
                        assert!(
                            declared.contains(helper),
                            "shader compile break: `{helper}()` called at terrain.wesl:{line_no} \
                             but NOT declared/imported under defines {defs:?}"
                        );
                    }
                }
            }
        }
    }
}
