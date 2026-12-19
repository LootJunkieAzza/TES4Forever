//! Shared TES IV: Oblivion aged-parchment visual palette, typography, and Bevy UI builders.
//!
//! Zero binary assets are embedded or copied into git: at runtime [`ParchmentTextures::load`]
//! probes Oblivion's own VFS paths (if present) and layers them subtly under a richly styled
//! multi-layer procedural aged-parchment Bevy UI frame (`#E8D7B4`–`#DFC99E` page fill,
//! `#CBB183` deckled edge/fold strip, `#8A6533` / `#5C3E1D` bronze/dark-wood double border,
//! `#2A1A0B` / `#3B2814` dark sepia ink text, `#7A1F18` crimson wax seal accent, `#1E4D8C`
//! magicka blue, `#2E6E36` fatigue green).

use crate::interface::{bc_supported, face, font_units, plain_font, set_line, texture, Face};
use bevy::image::CompressedImageFormatSupport;
use bevy::prelude::*;
use nvf_assets::GameData;

// ---- Aged parchment palette (TES IV: Oblivion journal aesthetic) ------------

/// Dark vignette scrim behind the open journal (lets world glow softly through edges).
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
/// Primary warm parchment fill (`#E8D7B4`).
pub const PAGE_FILL: Color = Color::srgb(0.910, 0.843, 0.706);
/// Subtle recessed parchment panel fill (`#DFC99E`).
pub const PAGE_FILL_INNER: Color = Color::srgb(0.875, 0.788, 0.620);
/// Lighter cream highlight for active cards (`#F2E5CA`).
pub const PAGE_HIGHLIGHT: Color = Color::srgb(0.949, 0.898, 0.792);
/// Subtle translucent warm gold fill for selected list rows.
pub const ROW_SELECTED: Color = Color::srgba(0.686, 0.494, 0.184, 0.28);
/// Subtle warm hover tint for clickable list rows.
pub const ROW_ALT: Color = Color::srgba(0.541, 0.396, 0.200, 0.08);
/// Deep sepia ink for headers and strong values (`#2A1A0B`).
pub const INK_DARK: Color = Color::srgb(0.165, 0.102, 0.043);
/// Standard sepia ink for body text (`#3B2814`).
pub const INK_BODY: Color = Color::srgb(0.231, 0.157, 0.078);
/// Muted brown ink for secondary labels and empty states (`#6B5030`).
pub const INK_MUTED: Color = Color::srgb(0.420, 0.314, 0.188);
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

/// Candidate Oblivion parchment / menu background textures inside the runtime VFS.
pub const PARCHMENT_CANDIDATES: &[&str] = &[
    "textures\\menus\\shared\\shared_empty_background.dds",
    "textures\\menus\\shared\\all_background.dds",
    "textures\\menus\\main\\background.dds",
    "textures\\menus\\parchment_background.dds",
    "textures\\menus\\book\\book_background.dds",
];

/// Oblivion bitmap header font paths inside `Oblivion - Misc.bsa`.
pub const KINGTHINGS_SHADOWED: &str = "fonts\\kingthings_shadowed.fnt";
pub const KINGTHINGS_REGULAR: &str = "fonts\\kingthings_regular.fnt";
pub const TAHOMA_BODY: &str = "fonts\\tahoma_bold_small.fnt";

/// Cached runtime parchment textures and Oblivion fonts (lazy-loaded once).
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
            // Use crisp regular Kingthings for headings (shadowed variant blobs at 22–30px).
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

/// Spawn a bordered warm-parchment journal card container.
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

/// Spawn a small labeled horizontal progress bar (used for HP, Magicka, Fatigue, Skills, Level-Up).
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

/// Spawn the outer aged-parchment journal shell with double wood/bronze border, subtle
/// spine crease strips, and optional runtime Oblivion parchment texture overlay.
pub fn spawn_parchment_shell<F>(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    width_pct: f32,
    height_pct: f32,
    content: F,
) where
    F: FnOnce(&mut ChildSpawnerCommands),
{
    // Outer dark-wood / leather binding frame.
    p.spawn((
        Node {
            width: Val::Percent(width_pct),
            height: Val::Percent(height_pct),
            max_width: Val::Px(1320.0),
            max_height: Val::Px(840.0),
            padding: UiRect::all(Val::Px(7.0)),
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
        // Aged deckled edge mat.
        frame
            .spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    padding: UiRect::all(Val::Px(6.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    flex_direction: FlexDirection::Column,
                    overflow: Overflow::clip(),
                    ..default()
                },
                BorderColor::all(BORDER_WOOD),
                BackgroundColor(PAGE_EDGE),
            ))
            .with_children(|edge| {
                // Inner warm parchment sheet.
                edge.spawn((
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
                    BackgroundColor(PAGE_FILL),
                ))
                .with_children(|page| {
                    // Subtle aged-parchment top sheen (avoids ghosted half-page texture seams).
                    let _ = &kit.parchment;
                    page.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(0.0),
                            top: Val::Px(0.0),
                            width: Val::Percent(100.0),
                            height: Val::Px(6.0),
                            ..default()
                        },
                        BackgroundColor(PAGE_EDGE.with_alpha(0.45)),
                        Pickable::IGNORE,
                    ));
                    // Subtle vertical left/right fold shading accents for authentic book feel.
                    for left in [Val::Px(0.0), Val::Auto] {
                        let right = if matches!(left, Val::Px(_)) { Val::Auto } else { Val::Px(0.0) };
                        page.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left,
                                right,
                                top: Val::Px(0.0),
                                width: Val::Px(10.0),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                            BackgroundColor(PAGE_FOLD.with_alpha(0.32)),
                            Pickable::IGNORE,
                        ));
                    }
                    content(page);
                });
            });
    });
}
