//! Shared TES IV: Oblivion aged-parchment visual palette, typography, and real-BSA Bevy UI builders.
//!
//! Zero binary assets are embedded or copied into git: every visual shell, border, ribbon meter,
//! scrollbar, tooltip popup, tab button, and HUD dock piece is loaded at runtime from the official
//! vanilla Oblivion BSAs via [`OblivionBsaAssets`] and [`OblivionUiKit`].

use super::assets::{paths, spawn_bsa_bg_layer, spawn_bsa_image, spawn_bsa_ribbon_meter, OblivionBsaAssets};
use crate::interface::{bc_supported, face, font_units, plain_font, set_line, texture, Face};
use bevy::image::CompressedImageFormatSupport;
use bevy::prelude::*;
use nvf_assets::GameData;

// ---- Aged parchment palette (TES IV: Oblivion journal aesthetic) ------------

/// Subtle scrim used only by legacy full-screen overlays (Classic left-book keeps right clear).
pub const BACKDROP_SCRIM: Color = Color::srgba(0.055, 0.035, 0.018, 0.78);
/// Outer dark-wood / leather book cover border (`#5C3E1D`).
pub const BORDER_WOOD: Color = Color::srgb(0.361, 0.243, 0.114);
/// Inner tarnished bronze rule border (`#8A6533`).
pub const BORDER_BRONZE: Color = Color::srgb(0.541, 0.396, 0.200);
/// Warm gold highlight rule / active tab trim (`#B88B3B`).
pub const GOLD_ACCENT: Color = Color::srgb(0.722, 0.545, 0.231);
/// Aged parchment outer margin / deckled edge (`#CBB183`).
pub const PAGE_EDGE: Color = Color::srgb(0.796, 0.694, 0.514);
/// Slightly deeper crease / spine fold shadow (`#B69868`).
pub const PAGE_FOLD: Color = Color::srgb(0.714, 0.596, 0.408);
/// Primary warm parchment fill fallback when BSAs are unavailable (headless tests).
pub const PAGE_FILL: Color = Color::srgb(0.910, 0.843, 0.706);
/// Subtle recessed parchment panel fill (`#DFC99E`).
pub const PAGE_FILL_INNER: Color = Color::srgb(0.875, 0.788, 0.620);
/// Lighter cream highlight for active cards (`#F2E5CA`).
pub const PAGE_HIGHLIGHT: Color = Color::srgb(0.949, 0.898, 0.792);
/// Subtle translucent warm gold fill for selected list rows.
pub const ROW_SELECTED: Color = Color::srgba(0.686, 0.494, 0.184, 0.28);
/// Subtle warm row stripe tint on parchment (like `ref_01` / `ref_12`).
pub const ROW_ALT: Color = Color::srgba(0.420, 0.314, 0.188, 0.10);
/// Deep sepia ink for headers and strong values (`#2A1A0B`).
pub const INK_DARK: Color = Color::srgb(0.165, 0.102, 0.043);
/// Standard sepia ink for body text (`#3B2814`).
pub const INK_BODY: Color = Color::srgb(0.231, 0.157, 0.078);
/// Muted brown ink for secondary labels and empty states (`#6B5030`).
pub const INK_MUTED: Color = Color::srgb(0.420, 0.314, 0.188);
/// Oblivion classic dark-blue header/value ink seen in `ref_07`–`ref_12`.
pub const INK_ROYAL_BLUE: Color = Color::srgb(0.114, 0.212, 0.424);
/// Crimson wax-seal / Health bar / active bookmark accent (`#7A1F18`).
pub const CRIMSON: Color = Color::srgb(0.478, 0.122, 0.094);
/// Bright crimson fill for Health meter.
pub const HEALTH_RED: Color = Color::srgb(0.612, 0.145, 0.110);
/// Magicka bar / spell accent (`#1E4D8C`).
pub const MAGICKA_BLUE: Color = Color::srgb(0.118, 0.302, 0.549);
/// Fatigue bar / completion accent (`#2E6E36`).
pub const FATIGUE_GREEN: Color = Color::srgb(0.180, 0.431, 0.212);
/// Dark trough behind HP/Magicka/Fatigue/Skill bars.
pub const BAR_TRACK: Color = Color::srgb(0.286, 0.204, 0.114);
/// Parchment text used on dark crimson/wood badges.
pub const BADGE_TEXT: Color = Color::srgb(0.957, 0.902, 0.784);
/// Warm brass color for lockpick tumblers.
pub const BRASS: Color = Color::srgb(0.761, 0.588, 0.243);
/// Darker brass trim for lockpick chamber.
pub const BRASS_DARK: Color = Color::srgb(0.467, 0.341, 0.125);
/// Cartography ink for map grid lines.
pub const MAP_GRID: Color = Color::srgba(0.420, 0.314, 0.188, 0.26);

/// Gate-2 verified Oblivion parchment menu background textures inside the runtime VFS.
pub const PARCHMENT_CANDIDATES: &[&str] = &[
    paths::SHARED_MAIN_BG_1,
    paths::MAIN_PAGE_1,
    paths::BOOK_BG,
];

/// Oblivion bitmap header font paths inside `Oblivion - Misc.bsa`.
pub const KINGTHINGS_SHADOWED: &str = "fonts\\kingthings_shadowed.fnt";
pub const KINGTHINGS_REGULAR: &str = "fonts\\kingthings_regular.fnt";
pub const TAHOMA_BODY: &str = "fonts\\tahoma_bold_small.fnt";

/// Cached runtime parchment texture and Oblivion fonts (lazy-loaded once).
#[derive(Resource, Default)]
pub struct OblivionUiKit {
    pub loaded: bool,
    pub parchment: Option<Handle<Image>>,
    pub header_face: Option<Face>,
    pub subhead_face: Option<Face>,
    pub body_face: Option<Face>,
}

impl OblivionUiKit {
    /// Load runtime textures and fonts once from `GameData` if available.
    pub fn ensure_loaded(
        &mut self,
        data: Option<&GameData>,
        images: &mut Assets<Image>,
        formats: Option<&CompressedImageFormatSupport>,
    ) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        let bc = bc_supported(formats);
        if let Some(d) = data {
            self.parchment = PARCHMENT_CANDIDATES
                .iter()
                .find_map(|path| texture(path, d, images, bc).map(|(h, _)| h));
            let hdr = face(KINGTHINGS_REGULAR, plain_font(30.0, 14.0), Some(d), images, bc);
            if hdr.image.is_some() {
                self.header_face = Some(hdr);
            }
            let sub = face(KINGTHINGS_REGULAR, plain_font(24.0, 11.0), Some(d), images, bc);
            if sub.image.is_some() {
                self.subhead_face = Some(sub);
            }
            let body = face(TAHOMA_BODY, plain_font(18.0, 8.5), Some(d), images, bc);
            if body.image.is_some() {
                self.body_face = Some(body);
            }
        }
    }
}

/// Wave 4 `L1`: singular/plural septim formatting (`"1 septim"` vs `"{v} septims"`).
pub fn septims_label(amount: i32) -> String {
    if amount == 1 || amount == -1 {
        format!("{amount} septim")
    } else {
        format!("{amount} septims")
    }
}

/// Convert compass heading radians (`0` = north, `PI/2` = east) to cardinal abbreviation.
pub fn cardinal_label(heading_rad: f32) -> &'static str {
    let deg = heading_rad.to_degrees().rem_euclid(360.0);
    match ((deg + 22.5) / 45.0) as u32 % 8 {
        0 => "N",
        1 => "NE",
        2 => "E",
        3 => "SE",
        4 => "S",
        5 => "SW",
        6 => "W",
        _ => "NW",
    }
}

/// Crisp flex-safe body text (`TextFont` scaled to 960 virtual height units).
pub fn body_text(text: impl Into<String>, size_u: f32, color: Color) -> (Text, TextFont, TextColor) {
    (
        Text::new(text.into()),
        TextFont {
            font_size: font_units(size_u),
            ..default()
        },
        TextColor(color),
    )
}

/// Spawn a Kingthings bitmap title when the Oblivion font atlas loaded, falling back to
/// clean crisp sepia `Text` so headless tests and fallback installs always read clearly.
pub fn spawn_title(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    text: &str,
    size_u: f32,
    color: Color,
) {
    if let Some(face) = kit.header_face.as_ref().or(kit.subhead_face.as_ref()) {
        if let Some(line) = face.font.lines(text, None).into_iter().next() {
            let scale = (size_u / face.font.size.max(1.0)).clamp(0.55, 1.35);
            let h = face.font.size * scale;
            let w = line.width * scale;
            p.spawn(Node {
                width: crate::interface::u(w.max(24.0)),
                height: crate::interface::u(h.max(18.0)),
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|n| {
                if (scale - 1.0).abs() < 0.05 {
                    set_line(n, face, &line, 0.0, h * 0.72, color);
                } else {
                    let mut scaled = face.clone();
                    scaled.font.size *= scale;
                    for g in &mut scaled.font.glyphs {
                        g.width *= scale;
                        g.height *= scale;
                        g.before *= scale;
                        g.after *= scale;
                        g.ascent *= scale;
                    }
                    if let Some(sline) = scaled.font.lines(text, None).into_iter().next() {
                        set_line(n, &scaled, &sline, 0.0, h * 0.72, color);
                    }
                }
            });
            return;
        }
    }
    p.spawn(body_text(text, size_u, color));
}

/// Spawn a bordered warm-parchment journal card container (kept for sibling modules).
pub fn spawn_card<F>(p: &mut ChildSpawnerCommands, width: Val, fill: Color, f: F)
where
    F: FnOnce(&mut ChildSpawnerCommands),
{
    p.spawn((
        Node {
            width,
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(Val::Px(10.0)),
            row_gap: Val::Px(6.0),
            border: UiRect::all(Val::Px(1.5)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            overflow: Overflow::clip(),
            ..default()
        },
        BorderColor::all(BORDER_BRONZE),
        BackgroundColor(fill),
    ))
    .with_children(f);
}

/// Spawn a small labeled horizontal progress bar (kept for sibling modules).
pub fn spawn_meter(
    p: &mut ChildSpawnerCommands,
    label: &str,
    value_text: &str,
    frac: f32,
    fill_color: Color,
    height_px: f32,
) {
    let clamped = if frac.is_finite() { frac.clamp(0.0, 1.0) } else { 0.0 };
    p.spawn(Node {
        width: Val::Percent(100.0),
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(2.0),
        ..default()
    })
    .with_children(|col| {
        col.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|row| {
            row.spawn(body_text(label, 14.5, INK_DARK));
            row.spawn(body_text(value_text, 14.0, INK_BODY));
        });
        col.spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(height_px),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(2.0)),
                overflow: Overflow::clip(),
                ..default()
            },
            BorderColor::all(BORDER_WOOD),
            BackgroundColor(BAR_TRACK),
        ))
        .with_children(|track| {
            track.spawn((
                Node {
                    width: Val::Percent(clamped * 100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(fill_color),
            ));
        });
    });
}

/// Spawn a thin decorative bronze horizontal divider rule.
pub fn spawn_rule(p: &mut ChildSpawnerCommands) {
    p.spawn((
        Node {
            width: Val::Percent(100.0),
            height: Val::Px(1.5),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(BORDER_BRONZE),
    ));
}

/// Spawn a real BSA horizontal border rule (`shared_border_horizontal_1.dds`) when cached.
pub fn spawn_bsa_rule(p: &mut ChildSpawnerCommands, bsa: &OblivionBsaAssets) {
    if let Some(h) = bsa.peek(paths::BORDER_H_1) {
        p.spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(4.0),
                flex_shrink: 0.0,
                ..default()
            },
            ImageNode {
                image_mode: NodeImageMode::Stretch,
                ..ImageNode::new(h)
            },
            Pickable::IGNORE,
        ));
    } else {
        spawn_rule(p);
    }
}

/// Spawn a compact parchment pill badge (e.g. mastery tier, active spell, disposition).
pub fn spawn_badge(p: &mut ChildSpawnerCommands, text: &str, bg: Color, fg: Color) {
    p.spawn((
        Node {
            padding: UiRect::axes(Val::Px(7.0), Val::Px(2.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            flex_shrink: 0.0,
            ..default()
        },
        BorderColor::all(BORDER_WOOD),
        BackgroundColor(bg),
    ))
    .with_children(|b| {
        b.spawn(body_text(text, 13.0, fg));
    });
}

/// Spawn the outer aged-parchment journal shell (signature kept compatible with
/// `journal_map.rs` and `submenus.rs`). Now layers the real loaded `kit.parchment`
/// BSA texture directly behind the page content instead of ignoring it.
pub fn spawn_parchment_shell<F>(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    width_pct: f32,
    height_pct: f32,
    content: F,
) where
    F: FnOnce(&mut ChildSpawnerCommands),
{
    p.spawn((
        Node {
            width: Val::Percent(width_pct),
            height: Val::Percent(height_pct),
            max_width: Val::Px(1320.0),
            max_height: Val::Px(840.0),
            padding: UiRect::all(Val::Px(6.0)),
            border: UiRect::all(Val::Px(3.0)),
            border_radius: BorderRadius::all(Val::Px(5.0)),
            flex_direction: FlexDirection::Column,
            overflow: Overflow::clip(),
            ..default()
        },
        BorderColor::all(BORDER_WOOD),
        BackgroundColor(BORDER_BRONZE),
    ))
    .with_children(|frame| {
        frame
            .spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    position_type: PositionType::Relative,
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::SpaceBetween,
                    padding: UiRect::axes(Val::Px(18.0), Val::Px(12.0)),
                    row_gap: Val::Px(8.0),
                    border: UiRect::all(Val::Px(1.5)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BorderColor::all(BORDER_BRONZE),
                BackgroundColor(if kit.parchment.is_some() {
                    Color::NONE
                } else {
                    PAGE_FILL
                }),
            ))
            .with_children(|page| {
                if let Some(tex) = kit.parchment.clone() {
                    spawn_bsa_bg_layer(page, tex, Color::WHITE);
                }
                content(page);
            });
    });
}

/// Spawn an authentic **Classic 2006 Oblivion BSA left-book shell** matching
/// `ref_01`, `ref_07`–`ref_12`, and `ref_16`–`ref_17`:
/// - Real Oblivion BSA parchment sheet (`MAIN_PAGE_1..5.dds` / `SHARED_MAIN_BG_1.dds`)
/// - Real ornamental top brass clip (`MAIN_TOP_CLIP.dds`)
/// - Real horizontal & vertical bronze borders (`BORDER_H_1.dds`, `BORDER_V_1.dds`)
/// - Zero solid-color fake boxes when BSAs are loaded!
#[allow(clippy::too_many_arguments)]
pub fn spawn_bsa_book_shell<F>(
    p: &mut ChildSpawnerCommands,
    bsa: &OblivionBsaAssets,
    width: Val,
    height: Val,
    margin: UiRect,
    page_bg_path: &str,
    content: F,
) where
    F: FnOnce(&mut ChildSpawnerCommands),
{
    // Always lay down a full-bleed opaque parchment sheet (`SHARED_PAPER_NO_TABS` /
    // `GEN_CENTER`) instead of alpha-masked `MAIN_PAGE_*` tab cutouts so item columns,
    // scrollbars, and bottom bars never bleed through onto the 3D scene behind the book.
    let _ = page_bg_path;
    let bg_handle = bsa
        .peek(paths::SHARED_PAPER_NO_TABS)
        .or_else(|| bsa.peek(paths::GEN_CENTER))
        .or_else(|| bsa.peek(paths::SHARED_MAIN_BG_1));
    let has_bsa_bg = bg_handle.is_some();

    p.spawn((
        Node {
            width,
            height,
            max_height: Val::Px(860.0),
            margin,
            position_type: PositionType::Relative,
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::SpaceBetween,
            padding: UiRect::new(Val::Px(14.0), Val::Px(14.0), Val::Px(22.0), Val::Px(8.0)),
            overflow: Overflow::clip(),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(if has_bsa_bg { Color::NONE } else { PAGE_FILL }),
    ))
    .with_children(|book| {
        // Real aged parchment page sheet.
        if let Some(bg) = bg_handle {
            spawn_bsa_bg_layer(book, bg, Color::WHITE);
        }

        // Subtle dark-wood edge frame around outer perimeter.
        if let Some(h) = bsa.peek(paths::BORDER_H_1) {
            // Top horizontal bronze border
            book.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    right: Val::Px(0.0),
                    top: Val::Px(0.0),
                    height: Val::Px(8.0),
                    ..default()
                },
                ImageNode {
                    image_mode: NodeImageMode::Stretch,
                    ..ImageNode::new(h.clone())
                },
                Pickable::IGNORE,
            ));
            // Bottom horizontal bronze border
            book.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    right: Val::Px(0.0),
                    bottom: Val::Px(0.0),
                    height: Val::Px(8.0),
                    ..default()
                },
                ImageNode {
                    image_mode: NodeImageMode::Stretch,
                    ..ImageNode::new(h)
                },
                Pickable::IGNORE,
            ));
        }

        if let Some(v) = bsa.peek(paths::BORDER_V_1) {
            // Left vertical bronze border
            book.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    top: Val::Px(0.0),
                    bottom: Val::Px(0.0),
                    width: Val::Px(8.0),
                    ..default()
                },
                ImageNode {
                    image_mode: NodeImageMode::Stretch,
                    ..ImageNode::new(v.clone())
                },
                Pickable::IGNORE,
            ));
            // Right vertical bronze border
            book.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Px(0.0),
                    top: Val::Px(0.0),
                    bottom: Val::Px(0.0),
                    width: Val::Px(8.0),
                    ..default()
                },
                ImageNode {
                    image_mode: NodeImageMode::Stretch,
                    ..ImageNode::new(v)
                },
                Pickable::IGNORE,
            ));
        }

        // Authentic brass ornamental top clip bar (`ref_01`, `ref_07`–`ref_12`, `ref_16`).
        if let Some(clip) = bsa.peek(paths::MAIN_TOP_CLIP) {
            book.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(4.0),
                    width: Val::Percent(92.0),
                    top: Val::Px(0.0),
                    height: Val::Px(24.0),
                    ..default()
                },
                ImageNode {
                    image_mode: NodeImageMode::Stretch,
                    ..ImageNode::new(clip)
                },
                Pickable::IGNORE,
            ));
        }

        content(book);
    });
}

/// Spawn an authentic vertical Oblivion parchment scrollbar (`SCROLL_UP`, `SCROLL_VERT`,
/// `SCROLL_MARKER`, `SCROLL_DOWN`) along the right edge of a scrollable list.
pub fn spawn_bsa_scrollbar(
    p: &mut ChildSpawnerCommands,
    bsa: &OblivionBsaAssets,
    scroll_frac: f32,
    visible_frac: f32,
) {
    let thumb_pct = (visible_frac.clamp(0.12, 1.0) * 100.0).min(100.0);
    let max_top_pct = (100.0 - thumb_pct).max(0.0);
    let top_pct = scroll_frac.clamp(0.0, 1.0) * max_top_pct;

    p.spawn(Node {
        width: Val::Px(18.0),
        height: Val::Percent(100.0),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        flex_shrink: 0.0,
        padding: UiRect::vertical(Val::Px(2.0)),
        ..default()
    })
    .with_children(|sb| {
        if let Some(up) = bsa.peek(paths::SCROLL_UP) {
            spawn_bsa_image(sb, up, Val::Px(16.0), Val::Px(16.0), Color::WHITE);
        }
        sb.spawn(Node {
            width: Val::Px(16.0),
            flex_grow: 1.0,
            min_height: Val::Px(24.0),
            position_type: PositionType::Relative,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|track| {
            if let Some(line) = bsa.peek(paths::SCROLL_VERT) {
                track.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(0.0),
                        width: Val::Px(16.0),
                        top: Val::Px(0.0),
                        bottom: Val::Px(0.0),
                        ..default()
                    },
                    ImageNode {
                        image_mode: NodeImageMode::Stretch,
                        ..ImageNode::new(line)
                    },
                    Pickable::IGNORE,
                ));
            }
            if let Some(marker) = bsa.peek(paths::SCROLL_MARKER) {
                track.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(0.0),
                        width: Val::Px(16.0),
                        top: Val::Percent(top_pct),
                        height: Val::Percent(thumb_pct.max(18.0)),
                        ..default()
                    },
                    ImageNode {
                        image_mode: NodeImageMode::Stretch,
                        ..ImageNode::new(marker)
                    },
                    Pickable::IGNORE,
                ));
            }
        });
        if let Some(down) = bsa.peek(paths::SCROLL_DOWN) {
            spawn_bsa_image(sb, down, Val::Px(16.0), Val::Px(16.0), Color::WHITE);
        }
    });
}

/// Spawn an authentic floating Oblivion parchment hover tooltip card matching `ref_17.jpg`:
/// `MAGIC_POPUP_BG` + `MAGIC_POPUP_EDGE_H` (top/bottom) + `MAGIC_POPUP_EDGE_V` (left/right)
/// + `MAGIC_POPUP_CORNER` (all 4 corners).
pub fn spawn_bsa_popup_card<F>(
    p: &mut ChildSpawnerCommands,
    bsa: &OblivionBsaAssets,
    width_px: f32,
    left: Val,
    top: Val,
    content: F,
) where
    F: FnOnce(&mut ChildSpawnerCommands),
{
    let bg = bsa.peek(paths::MAGIC_POPUP_BG);
    let has_bg = bg.is_some();
    const EDGE: f32 = 8.0;

    p.spawn((
        Node {
            position_type: PositionType::Absolute,
            left,
            top,
            width: Val::Px(width_px),
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(Val::Px(14.0)),
            row_gap: Val::Px(5.0),
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(if has_bg { Color::NONE } else { PAGE_HIGHLIGHT }),
        GlobalZIndex(102),
        Pickable::IGNORE,
    ))
    .with_children(|pop| {
        if let Some(tex) = bg {
            spawn_bsa_bg_layer(pop, tex, Color::WHITE);
        }
        if let Some(h) = bsa.peek(paths::MAGIC_POPUP_EDGE_H) {
            for (t, b) in [(Val::Px(0.0), Val::Auto), (Val::Auto, Val::Px(0.0))] {
                pop.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(EDGE),
                        right: Val::Px(EDGE),
                        top: t,
                        bottom: b,
                        height: Val::Px(EDGE),
                        ..default()
                    },
                    ImageNode {
                        image_mode: NodeImageMode::Stretch,
                        ..ImageNode::new(h.clone())
                    },
                    Pickable::IGNORE,
                ));
            }
        }
        if let Some(v) = bsa.peek(paths::MAGIC_POPUP_EDGE_V) {
            for (l, r) in [(Val::Px(0.0), Val::Auto), (Val::Auto, Val::Px(0.0))] {
                pop.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        top: Val::Px(EDGE),
                        bottom: Val::Px(EDGE),
                        left: l,
                        right: r,
                        width: Val::Px(EDGE),
                        ..default()
                    },
                    ImageNode {
                        image_mode: NodeImageMode::Stretch,
                        ..ImageNode::new(v.clone())
                    },
                    Pickable::IGNORE,
                ));
            }
        }
        if let Some(corner) = bsa.peek(paths::MAGIC_POPUP_CORNER) {
            for (l, r, t, b) in [
                (Val::Px(0.0), Val::Auto, Val::Px(0.0), Val::Auto),
                (Val::Auto, Val::Px(0.0), Val::Px(0.0), Val::Auto),
                (Val::Px(0.0), Val::Auto, Val::Auto, Val::Px(0.0)),
                (Val::Auto, Val::Px(0.0), Val::Auto, Val::Px(0.0)),
            ] {
                pop.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: l,
                        right: r,
                        top: t,
                        bottom: b,
                        width: Val::Px(EDGE),
                        height: Val::Px(EDGE),
                        ..default()
                    },
                    ImageNode {
                        image_mode: NodeImageMode::Stretch,
                        ..ImageNode::new(corner.clone())
                    },
                    Pickable::IGNORE,
                ));
            }
        }
        content(pop);
    });
}

/// Spawn a subtle decorative popup horizontal divider (`MAGIC_POPUP_DIVIDER`).
pub fn spawn_bsa_popup_divider(p: &mut ChildSpawnerCommands, bsa: &OblivionBsaAssets) {
    if let Some(div) = bsa.peek(paths::MAGIC_POPUP_DIVIDER) {
        p.spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(5.0),
                flex_shrink: 0.0,
                ..default()
            },
            ImageNode {
                image_mode: NodeImageMode::Stretch,
                ..ImageNode::new(div)
            },
            Pickable::IGNORE,
        ));
    } else {
        spawn_rule(p);
    }
}

/// Spawn an authentic section title strip flanked by Oblivion's blue/gold flourishes
/// (`STAT_TITLE_LEFT` / `STAT_TITLE_RIGHT`) or inventory category header texture.
pub fn spawn_bsa_title_banner(
    p: &mut ChildSpawnerCommands,
    bsa: &OblivionBsaAssets,
    kit: &OblivionUiKit,
    title: &str,
    size_u: f32,
) {
    p.spawn(Node {
        width: Val::Percent(100.0),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        column_gap: Val::Px(8.0),
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(|row| {
        if let Some(l) = bsa.peek(paths::STAT_TITLE_LEFT) {
            spawn_bsa_image(row, l, Val::Px(24.0), Val::Px(12.0), Color::WHITE);
        }
        spawn_title(row, kit, title, size_u, INK_ROYAL_BLUE);
        if let Some(r) = bsa.peek(paths::STAT_TITLE_RIGHT) {
            spawn_bsa_image(row, r, Val::Px(24.0), Val::Px(12.0), Color::WHITE);
        }
    });
}

/// Spawn an authentic inventory category header strip (`INV_HEADER_WEAPON` etc.) with
/// aligned small column icons (`INV_SMALL_VALUE`, `INV_SMALL_WEIGHT`, ...).
pub fn spawn_bsa_inv_header(
    p: &mut ChildSpawnerCommands,
    bsa: &OblivionBsaAssets,
    header_tex_path: &str,
    label: &str,
    column_icons: &[&str],
) {
    p.spawn(Node {
        width: Val::Percent(100.0),
        height: Val::Px(24.0),
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        padding: UiRect::horizontal(Val::Px(6.0)),
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(|hdr| {
        hdr.spawn(Node {
            flex_grow: 1.0,
            align_items: AlignItems::Center,
            column_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(|left| {
            if let Some(l) = bsa.peek(paths::STAT_TITLE_LEFT) {
                spawn_bsa_image(left, l, Val::Px(18.0), Val::Px(9.0), Color::WHITE);
            }
            if let Some(tex) = bsa.peek(header_tex_path) {
                left.spawn((
                    Node {
                        width: Val::Px(132.0),
                        height: Val::Px(18.0),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    ImageNode {
                        image_mode: NodeImageMode::Stretch,
                        ..ImageNode::new(tex)
                    },
                    Pickable::IGNORE,
                ));
            } else {
                left.spawn(body_text(label, 13.5, INK_ROYAL_BLUE));
            }
            if let Some(r) = bsa.peek(paths::STAT_TITLE_RIGHT) {
                spawn_bsa_image(left, r, Val::Px(18.0), Val::Px(9.0), Color::WHITE);
            }
        });

        hdr.spawn(Node {
            align_items: AlignItems::Center,
            column_gap: Val::Px(14.0),
            padding: UiRect::right(Val::Px(4.0)),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|cols| {
            for icon_path in column_icons {
                if let Some(icon) = bsa.peek(icon_path) {
                    spawn_bsa_image(cols, icon, Val::Px(18.0), Val::Px(18.0), Color::WHITE);
                }
            }
        });
    });
}

/// Spawn one authentic bottom icon tab tile (`TAB_SEL_ON` / `TAB_SEL_OFF` + 64×64 icon DDS).
pub fn spawn_bsa_tab_icon_tile(
    p: &mut ChildSpawnerCommands,
    bsa: &OblivionBsaAssets,
    icon_path: &str,
    active: bool,
    fallback_label: &str,
    marker: impl Component,
    on_click: impl FnOnce(&mut EntityCommands),
) {
    let bg_tex = bsa.peek(if active { paths::TAB_SEL_ON } else { paths::TAB_SEL_OFF });
    let mut ec = p.spawn((
        Node {
            flex_grow: 1.0,
            height: Val::Px(44.0),
            position_type: PositionType::Relative,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(if bg_tex.is_some() {
            Color::NONE
        } else if active {
            PAGE_HIGHLIGHT
        } else {
            PAGE_EDGE
        }),
        marker,
        Pickable::default(),
    ));
    ec.with_children(|tile| {
        if let Some(bg) = bg_tex {
            spawn_bsa_bg_layer(tile, bg, Color::WHITE);
        }
        if let Some(icon) = bsa.peek(icon_path) {
            spawn_bsa_image(
                tile,
                icon,
                Val::Px(34.0),
                Val::Px(34.0),
                if active {
                    Color::WHITE
                } else {
                    Color::srgba(0.85, 0.80, 0.72, 0.88)
                },
            );
        } else {
            tile.spawn(body_text(
                fallback_label,
                11.5,
                if active { CRIMSON } else { INK_DARK },
            ));
        }
    });
    on_click(&mut ec);
}

/// Integrated **Oblivion bottom HUD dock** inside the bottom edge of the left book
/// (matching `ref_01`, `ref_07`–`ref_12`, `ref_16`–`ref_17`):
/// - Real `HUD_RIBBON_HP_{EMPTY,FULL}`, `HUD_RIBBON_MP_{EMPTY,FULL}`, `HUD_RIBBON_FP_{EMPTY,FULL}`
/// - Equipped Weapon icon medallion (`HUD_DEFAULT_WEAPON` fallback)
/// - Active Spell icon medallion (`HUD_DEFAULT_MAGIC` fallback)
/// - Mini Compass strip (`HUD_COMPASS_FRAME` + `HUD_COMPASS_FACE` + cardinal letter)
#[allow(clippy::too_many_arguments)]
pub fn spawn_bsa_hud_dock(
    p: &mut ChildSpawnerCommands,
    bsa: &OblivionBsaAssets,
    hp_frac: f32,
    mp_frac: f32,
    fp_frac: f32,
    weapon_icon: Option<Handle<Image>>,
    spell_icon: Option<Handle<Image>>,
    heading_rad: f32,
) {
    let frame_bg = bsa.peek(paths::HUD_BACK);
    let has_bg = frame_bg.is_some();

    p.spawn((
        Node {
            width: Val::Percent(100.0),
            height: Val::Px(46.0),
            position_type: PositionType::Relative,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
            column_gap: Val::Px(8.0),
            flex_shrink: 0.0,
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(if has_bg { Color::NONE } else { PAGE_EDGE }),
    ))
    .with_children(|dock| {
        if let Some(bg) = frame_bg {
            spawn_bsa_bg_layer(dock, bg, Color::WHITE);
        }

        // Left: 3 stacked classic Oblivion HP / MP / FP ribbons.
        dock.spawn(Node {
            width: Val::Percent(36.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(2.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|bars| {
            spawn_bsa_ribbon_meter(
                bars,
                bsa,
                paths::HUD_RIBBON_HP_EMPTY,
                paths::HUD_RIBBON_HP_FULL,
                hp_frac,
                9.5,
            );
            spawn_bsa_ribbon_meter(
                bars,
                bsa,
                paths::HUD_RIBBON_MP_EMPTY,
                paths::HUD_RIBBON_MP_FULL,
                mp_frac,
                9.5,
            );
            spawn_bsa_ribbon_meter(
                bars,
                bsa,
                paths::HUD_RIBBON_FP_EMPTY,
                paths::HUD_RIBBON_FP_FULL,
                fp_frac,
                9.5,
            );
        });

        // Center: Equipped Weapon + Active Spell icon medallions.
        dock.spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(6.0),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|meds| {
            for (icon_opt, fallback) in [
                (weapon_icon, paths::HUD_DEFAULT_WEAPON),
                (spell_icon, paths::HUD_DEFAULT_MAGIC),
            ] {
                meds.spawn(Node {
                    width: Val::Px(36.0),
                    height: Val::Px(36.0),
                    position_type: PositionType::Relative,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    overflow: Overflow::clip(),
                    ..default()
                })
                .with_children(|slot| {
                    if let Some(br) = bsa.peek(paths::HUD_BRACKET_1) {
                        spawn_bsa_bg_layer(slot, br, Color::WHITE);
                    }
                    if let Some(h) = icon_opt.or_else(|| bsa.peek(fallback)) {
                        spawn_bsa_image(slot, h, Val::Px(28.0), Val::Px(28.0), Color::WHITE);
                    }
                });
            }
        });

        // Right: Mini Oblivion Compass strip (`HUD_COMPASS_FRAME` + widened tiled `HUD_COMPASS_FACE`).
        dock.spawn(Node {
            width: Val::Percent(36.0),
            height: Val::Px(32.0),
            position_type: PositionType::Relative,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            overflow: Overflow::clip(),
            ..default()
        })
        .with_children(|compass| {
            if let Some(face) = bsa.peek(paths::HUD_COMPASS_FACE) {
                // `hud_compass_face.dds` is 2048x64 wrapping heading linearly across 360 deg.
                // Using two tiled 300% strips keeps ~120 deg visible with crisp cardinal legibility.
                let norm = heading_rad.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
                const STRIP_PCT: f32 = 300.0;
                let mut left_pct = 50.0 - norm * STRIP_PCT;
                while left_pct > 0.0 {
                    left_pct -= STRIP_PCT;
                }
                while left_pct <= -STRIP_PCT {
                    left_pct += STRIP_PCT;
                }
                compass
                    .spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Percent(left_pct),
                            top: Val::Px(3.0),
                            width: Val::Percent(STRIP_PCT * 2.0),
                            height: Val::Px(26.0),
                            flex_direction: FlexDirection::Row,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|strip| {
                        for _ in 0..2 {
                            strip.spawn((
                                Node {
                                    width: Val::Percent(50.0),
                                    height: Val::Percent(100.0),
                                    flex_shrink: 0.0,
                                    ..default()
                                },
                                ImageNode {
                                    image_mode: NodeImageMode::Stretch,
                                    ..ImageNode::new(face.clone())
                                },
                                Pickable::IGNORE,
                            ));
                        }
                    });
            }
            if let Some(frame) = bsa.peek(paths::HUD_COMPASS_FRAME) {
                spawn_bsa_bg_layer(compass, frame, Color::WHITE);
            }
            compass.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(2.0),
                    ..default()
                },
                Text::new(cardinal_label(heading_rad)),
                TextFont {
                    font_size: font_units(12.0),
                    ..default()
                },
                TextColor(INK_DARK),
                Pickable::IGNORE,
            ));
        });
    });
}
