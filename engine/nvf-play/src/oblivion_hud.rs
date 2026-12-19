//! Authentic TES IV: Oblivion gameplay HUD rendered in Bevy UI.
//!
//! Activated strictly when [`nvf_assets::data::oblivion_game`] is true; Fallout:
//! New Vegas and TTW leave every system in this module idle and spawn zero nodes.
//!
//! Elements:
//! 1. Bottom-left bronze/gold filigree status cluster:
//!    - Health (crimson), Magicka (sapphire), and Fatigue (emerald) jewel bars
//!    - Active Weapon square card (category silhouette + condition % bar)
//!    - Active Spell square card (school-tinted arcane sigil + active-effect badge)
//! 2. Bottom-center aged-parchment compass ribbon:
//!    - Scrolling cardinal labels (`N`, `NE`, `E`, `SE`, `S`, `SW`, `W`, `NW`) and
//!      minor 15-degree tick marks driven by live player camera yaw
//!    - Live quest, landmark, actor, hostile, door, and custom map markers from
//!      [`crate::compass::CompassView`]
//! 3. Center-screen subtle ivory/gold crosshair + Stealth Eye indicator while sneaking
//! 4. Top-left parchment/gold notification banner fed from [`crate::quest_messages::QuestMessages`]
//!    and [`crate::corner_messages::CornerMessages`], using Oblivion's bitmap font
//!    (`fonts\kingthings_regular.fnt`) with graceful fallback to Bevy text.

use super::{HudSet, HudView, Sneak, STRIP};
use crate::combat::Combat;
use crate::compass::{CompassView, Mark};
use crate::corner_messages::CornerMessages;
use crate::interface::{bc_supported, face, font_units, plain_font, set_scaled_bitmap_line, u, Face, Kept};
use crate::quest_messages::{self, QuestMessages};
use crate::script::ScriptState;
use crate::script_events::QuestNotice;
use crate::sim::SimState;
use crate::PlaySet;
use bevy::image::CompressedImageFormatSupport;
use bevy::prelude::*;
use fnv_game::oblivion_magic::MagicSchool;
use nvf_assets::GameData;

// ---- Oblivion authentic color palette --------------------------------------------------

const BRONZE_OUTER: Color = Color::srgba(0.28, 0.20, 0.11, 0.96);
const BRONZE_DARK: Color = Color::srgba(0.16, 0.11, 0.06, 0.96);
const GOLD_TRIM: Color = Color::srgba(0.76, 0.60, 0.28, 0.95);
const GOLD_BRIGHT: Color = Color::srgba(0.93, 0.80, 0.46, 0.98);
const INK_TROUGH: Color = Color::srgba(0.11, 0.08, 0.05, 0.92);
const PANEL_BACK: Color = Color::srgba(0.10, 0.07, 0.04, 0.68);
const PARCHMENT_RIBBON: Color = Color::srgba(0.84, 0.76, 0.58, 0.91);
const PARCHMENT_SHADE: Color = Color::srgba(0.64, 0.53, 0.34, 0.55);
const PARCHMENT_LIGHT: Color = Color::srgba(0.95, 0.90, 0.76, 0.42);
const PARCHMENT_INK: Color = Color::srgba(0.16, 0.11, 0.06, 0.98);
const PARCHMENT_TEXT: Color = Color::srgba(0.95, 0.89, 0.74, 0.98);
const NOTIFY_BACK: Color = Color::srgba(0.12, 0.09, 0.05, 0.78);
const CROSSHAIR_IVORY: Color = Color::srgba(0.96, 0.90, 0.72, 0.88);
const CROSSHAIR_SHADOW: Color = Color::srgba(0.08, 0.05, 0.03, 0.72);

// Status bar jewel tones: (base, sheen, shade)
const HP_COLORS: (Color, Color, Color) = (
    Color::srgba(0.722, 0.161, 0.141, 0.98), // #B82924
    Color::srgba(0.878, 0.290, 0.247, 0.90), // #E04A3F
    Color::srgba(0.450, 0.085, 0.075, 0.92),
);
const MAGICKA_COLORS: (Color, Color, Color) = (
    Color::srgba(0.141, 0.349, 0.722, 0.98), // #2459B8
    Color::srgba(0.290, 0.545, 0.878, 0.90), // #4A8BE0
    Color::srgba(0.080, 0.205, 0.460, 0.92),
);
const FATIGUE_COLORS: (Color, Color, Color) = (
    Color::srgba(0.184, 0.561, 0.239, 0.98), // #2F8F3D
    Color::srgba(0.322, 0.769, 0.384, 0.90), // #52C462
    Color::srgba(0.105, 0.335, 0.140, 0.92),
);

const CND_GOOD: Color = Color::srgba(0.32, 0.78, 0.38, 0.98);
const CND_WARN: Color = Color::srgba(0.88, 0.68, 0.24, 0.98);
const CND_LOW: Color = Color::srgba(0.84, 0.22, 0.18, 0.98);

const COMPASS_MARKER_QUEST: Color = Color::srgba(0.92, 0.74, 0.18, 0.98);
const COMPASS_MARKER_PLAYER: Color = Color::srgba(0.96, 0.94, 0.86, 0.98);
const COMPASS_MARKER_FOUND: Color = Color::srgba(0.24, 0.60, 0.28, 0.96);
const COMPASS_MARKER_PLACE: Color = Color::srgba(0.86, 0.76, 0.52, 0.92);
const COMPASS_MARKER_HOSTILE: Color = Color::srgba(0.84, 0.18, 0.16, 0.98);
const COMPASS_MARKER_COMPANION: Color = Color::srgba(0.20, 0.76, 0.62, 0.96);
const COMPASS_MARKER_ACTOR: Color = Color::srgba(0.56, 0.38, 0.18, 0.92);
const COMPASS_MARKER_DOOR: Color = Color::srgba(0.42, 0.29, 0.15, 0.92);

const OBLIVION_FONT_TITLE: &str = "fonts\\kingthings_regular.fnt";
const OBLIVION_FONT_SMALL: &str = "fonts\\tahoma_bold_small.fnt";

// ---- Layout constants (960-unit virtual screen height) -------------------------------

const CLUSTER_LEFT: f32 = 28.0;
const CLUSTER_BOTTOM: f32 = 24.0;
const BAR_WIDTH: f32 = 152.0;
const BAR_HEIGHT: f32 = 14.0;
const BAR_GAP: f32 = 5.5;
const CARD_SIZE: f32 = 44.0;
const CARD_GAP: f32 = 6.0;

const COMPASS_WIDTH: f32 = 360.0;
const COMPASS_HEIGHT: f32 = 34.0;
const COMPASS_BOTTOM: f32 = 24.0;
/// Half the angular span shown across the parchment ribbon (180 degrees total).
const COMPASS_HALF_FOV_DEG: f32 = 90.0;
const MAX_COMPASS_MARKERS: usize = 24;

const CARDINALS: [(&str, f32, bool); 8] = [
    ("N", 0.0, true),
    ("NE", 45.0, false),
    ("E", 90.0, true),
    ("SE", 135.0, false),
    ("S", 180.0, true),
    ("SW", 225.0, false),
    ("W", 270.0, true),
    ("NW", 315.0, false),
];

const MINOR_TICK_COUNT: usize = 24; // Every 15 degrees

const NOTIFY_LEFT: f32 = 28.0;
const NOTIFY_TOP: f32 = 30.0;
const NOTIFY_MAX_WIDTH: f32 = 460.0;

// ---- State & classification helpers --------------------------------------------------

/// Weapon category used to pick the silhouette rendered inside the Active Weapon card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum WeaponGlyph {
    #[default]
    Fist,
    Blade,
    Blunt,
    Bow,
    Staff,
}

impl WeaponGlyph {
    pub(crate) fn from_hints(name: Option<&str>, skill: Option<&str>, anim_type: Option<&str>) -> Self {
        let lower_skill = skill.unwrap_or("").to_ascii_lowercase();
        let lower_anim = anim_type.unwrap_or("").to_ascii_lowercase();
        let lower_name = name.unwrap_or("").to_ascii_lowercase();
        if lower_name.contains("staff") || lower_anim.contains("staff") {
            return Self::Staff;
        }
        if lower_skill.contains("marksman")
            || lower_skill.contains("guns")
            || lower_anim.contains("bow")
            || lower_name.contains("bow")
        {
            return Self::Bow;
        }
        if lower_skill.contains("blunt")
            || lower_name.contains("mace")
            || lower_name.contains("hammer")
            || lower_name.contains("axe")
            || lower_name.contains("club")
        {
            return Self::Blunt;
        }
        if lower_skill.contains("blade")
            || lower_skill.contains("melee")
            || lower_anim.contains("1hm")
            || lower_anim.contains("2hm")
            || lower_name.contains("sword")
            || lower_name.contains("dagger")
            || lower_name.contains("claymore")
            || lower_name.contains("katana")
            || lower_name.contains("blade")
        {
            return Self::Blade;
        }
        Self::Fist
    }

    pub(crate) fn short_label(self) -> &'static str {
        match self {
            Self::Fist => "FISTS",
            Self::Blade => "BLADE",
            Self::Blunt => "BLUNT",
            Self::Bow => "BOW",
            Self::Staff => "STAFF",
        }
    }
}

/// Snapshot of the active Oblivion notification message.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NoticeSnapshot {
    pub heading: Option<String>,
    pub body: String,
    pub alpha: f32,
}

/// Snapshot of everything the authentic Oblivion HUD renders each frame.
#[derive(Resource, Clone, Debug, PartialEq)]
pub(crate) struct OblivionHudState {
    pub shown: bool,
    pub health: f32,
    pub magicka: f32,
    pub fatigue: f32,
    pub heading_deg: f32,
    pub weapon_glyph: WeaponGlyph,
    pub weapon_label: String,
    pub weapon_condition: Option<f32>,
    pub spell_school: Option<MagicSchool>,
    pub spell_label: String,
    pub active_effects: usize,
    pub sneak: Option<Sneak>,
    pub notice: Option<NoticeSnapshot>,
}

impl Default for OblivionHudState {
    fn default() -> Self {
        Self {
            shown: false,
            health: 1.0,
            magicka: 1.0,
            fatigue: 1.0,
            heading_deg: 0.0,
            weapon_glyph: WeaponGlyph::Fist,
            weapon_label: "Fists".into(),
            weapon_condition: None,
            spell_school: None,
            spell_label: "Magic".into(),
            active_effects: 0,
            sneak: None,
            notice: None,
        }
    }
}

/// Clamps any pool ratio into `[0.0, 1.0]`; non-finite values return `0.0`.
pub(crate) fn clamp_ratio(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Computes a safe `[0.0, 1.0]` bar fill ratio from `current / max`, using `fallback`
/// when `max <= 0.0` or inputs are non-finite.
pub(crate) fn pool_ratio(current: f32, max: f32, fallback: f32) -> f32 {
    if current.is_finite() && max.is_finite() && max > 0.0 {
        (current / max).clamp(0.0, 1.0)
    } else {
        clamp_ratio(fallback)
    }
}

/// Picks the Oblivion condition bar color for a weapon condition in `[0.0, 1.0]`.
pub(crate) fn condition_color(condition: f32) -> Color {
    let c = clamp_ratio(condition);
    if c >= 0.75 {
        CND_GOOD
    } else if c >= 0.40 {
        CND_WARN
    } else {
        CND_LOW
    }
}

/// Accent color for an Oblivion magic school emblem.
pub(crate) fn school_color(school: Option<MagicSchool>) -> Color {
    match school {
        Some(MagicSchool::Destruction) => Color::srgba(0.92, 0.34, 0.22, 0.98),
        Some(MagicSchool::Restoration) => Color::srgba(0.95, 0.84, 0.42, 0.98),
        Some(MagicSchool::Alteration) => Color::srgba(0.32, 0.82, 0.48, 0.98),
        Some(MagicSchool::Conjuration) => Color::srgba(0.72, 0.44, 0.92, 0.98),
        Some(MagicSchool::Illusion) => Color::srgba(0.38, 0.84, 0.90, 0.98),
        Some(MagicSchool::Mysticism) => Color::srgba(0.56, 0.62, 0.96, 0.98),
        None => Color::srgba(0.34, 0.60, 0.96, 0.98),
    }
}

/// Shortest signed angular delta `(bearing - heading)` wrapped to `[-180.0, 180.0)`.
pub(crate) fn signed_angle_delta(heading_deg: f32, bearing_deg: f32) -> f32 {
    if !heading_deg.is_finite() || !bearing_deg.is_finite() {
        return 0.0;
    }
    (bearing_deg - heading_deg + 540.0).rem_euclid(360.0) - 180.0
}

/// Projects a world bearing onto the compass ribbon as a normalized fraction `[0.0, 1.0]`.
/// Returns `None` when outside `[-half_fov_deg, +half_fov_deg]`.
pub(crate) fn compass_fraction(heading_deg: f32, bearing_deg: f32, half_fov_deg: f32) -> Option<f32> {
    if !half_fov_deg.is_finite() || half_fov_deg <= 0.0 {
        return None;
    }
    let delta = signed_angle_delta(heading_deg, bearing_deg);
    if delta.abs() > half_fov_deg {
        return None;
    }
    Some(0.5 + delta / (2.0 * half_fov_deg))
}

/// Projects a `CompassView` offset (`compass.rs`, scaled to `STRIP.x = 1024` per 360°)
/// onto the Oblivion compass ribbon `[0.0, 1.0]`. Quest and Player markers clamp cleanly
/// to the ribbon edges `[0.03, 0.97]`.
pub(crate) fn compass_marker_fraction(mark: Mark, strip_offset: f32, half_fov_deg: f32) -> Option<f32> {
    if !strip_offset.is_finite() || !half_fov_deg.is_finite() || half_fov_deg <= 0.0 {
        return None;
    }
    let deg = strip_offset * 360.0 / STRIP.x;
    let raw = 0.5 + deg / (2.0 * half_fov_deg);
    match mark {
        Mark::Quest | Mark::Player => Some(raw.clamp(0.03, 0.97)),
        _ if deg.abs() <= half_fov_deg => Some(raw.clamp(0.02, 0.98)),
        _ => None,
    }
}

/// Color & square diamond size (in interface units) for a compass marker kind.
fn compass_marker_style(mark: Mark) -> (Color, f32, bool) {
    match mark {
        Mark::Quest => (COMPASS_MARKER_QUEST, 9.0, true),
        Mark::Player => (COMPASS_MARKER_PLAYER, 8.5, true),
        Mark::Found => (COMPASS_MARKER_FOUND, 7.5, true),
        Mark::Place => (COMPASS_MARKER_PLACE, 7.5, true),
        Mark::Hostile => (COMPASS_MARKER_HOSTILE, 6.5, true),
        Mark::Companion => (COMPASS_MARKER_COMPANION, 6.0, false),
        Mark::Actor => (COMPASS_MARKER_ACTOR, 5.5, false),
        Mark::Door => (COMPASS_MARKER_DOOR, 5.5, false),
    }
}

/// Truncates a label to fit cleanly under a compact HUD card.
pub(crate) fn compact_label(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || max_chars == 0 {
        return String::new();
    }
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    if max_chars == 1 {
        return ".".into();
    }
    let mut out: String = trimmed.chars().take(max_chars - 1).collect();
    out.push('.');
    out
}

/// Computes stealth eye visual properties: `(iris_visible, iris_color, lid_color, label)`.
pub(crate) fn stealth_eye_look(sneak: Sneak) -> (bool, Color, Color, &'static str) {
    match sneak {
        Sneak::Hidden => (
            false,
            Color::NONE,
            Color::srgba(0.76, 0.62, 0.34, 0.72),
            "HIDDEN",
        ),
        Sneak::Detected => (
            true,
            Color::srgba(0.95, 0.78, 0.28, 0.96),
            Color::srgba(0.96, 0.84, 0.46, 0.96),
            "DETECTED",
        ),
        Sneak::Caution => (
            true,
            Color::srgba(0.96, 0.56, 0.16, 0.96),
            Color::srgba(0.98, 0.68, 0.26, 0.96),
            "CAUTION",
        ),
        Sneak::Danger => (
            true,
            Color::srgba(0.92, 0.20, 0.18, 0.98),
            Color::srgba(0.96, 0.34, 0.26, 0.98),
            "DANGER",
        ),
    }
}

/// Formats an active `QuestNotice` into a heading + body line for the top-left Oblivion banner.
fn format_quest_notice(n: &QuestNotice) -> Option<(Option<String>, String)> {
    match n {
        QuestNotice::Added(name)
        | QuestNotice::Completed(name)
        | QuestNotice::Failed(name)
        | QuestNotice::Discovered(name) => {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                return None;
            }
            let head = quest_messages::label(n).map(str::to_string);
            Some((head, trimmed.to_string()))
        }
        QuestNotice::Objectives(list) => {
            let lines: Vec<String> = list
                .iter()
                .map(quest_messages::objective_text)
                .filter(|s| !s.is_empty())
                .collect();
            if lines.is_empty() {
                None
            } else {
                Some((None, lines.join("  •  ")))
            }
        }
    }
}

// ---- ECS markers & plugin registration -----------------------------------------------

#[derive(Component)]
pub(crate) struct OblivionHudRoot;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum PoolBar {
    Health,
    Magicka,
    Fatigue,
}

#[derive(Component)]
struct PoolFill(PoolBar);

#[derive(Component)]
struct WeaponCardIcon;

#[derive(Component)]
struct WeaponCardCndFill;

#[derive(Component)]
struct WeaponCardCndTrough;

#[derive(Component)]
struct WeaponCardLabel;

#[derive(Component)]
struct SpellCardGlow;

#[derive(Component)]
struct SpellCardDot;

#[derive(Component)]
struct SpellCardBadge;

#[derive(Component)]
struct SpellCardLabel;

#[derive(Component)]
struct CompassCardinal {
    bearing_deg: f32,
}

#[derive(Component)]
struct CompassMinorTick {
    bearing_deg: f32,
}

#[derive(Component)]
struct CompassMarkerSlot(usize);

#[derive(Component)]
struct StealthEyeRoot;

#[derive(Component)]
struct StealthEyeOuter;

#[derive(Component)]
struct StealthEyeSlit;

#[derive(Component)]
struct StealthEyeIris;

#[derive(Component)]
struct StealthEyePupil;

#[derive(Component)]
struct StealthEyeLabel;

#[derive(Component)]
struct NotifyBanner;

#[derive(Component)]
struct NotifyTextHolder;

/// Registers the authentic Oblivion HUD systems. Safe to call unconditionally: every
/// system checks [`nvf_assets::data::oblivion_game`] and is a zero-allocation no-op on FNV/TTW.
pub(super) fn add_systems(app: &mut App) {
    app.init_resource::<OblivionHudState>()
        .add_systems(
            Update,
            (
                gather,
                sync_root,
                draw_bars_and_cards,
                draw_compass,
                draw_crosshair_and_eye,
                draw_notifications,
            )
                .chain()
                .in_set(PlaySet::Ui)
                .after(HudSet),
        )
        .add_systems(
            PostUpdate,
            hide_fnv_hud
                .after(super::hide_parts)
                .before(crate::tiles::vanilla::hide_hand_built)
                .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
        );
}

// ---- Gathering live session state ----------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn gather(
    view: Res<HudView>,
    combat: Option<Res<Combat>>,
    sim: Option<Res<SimState>>,
    script: Option<Res<ScriptState>>,
    quest: Option<Res<QuestMessages>>,
    corner: Option<Res<CornerMessages>>,
    mut state: ResMut<OblivionHudState>,
) {
    if !nvf_assets::data::oblivion_game() {
        return;
    }

    let game = script.as_deref().and_then(|s| s.rt.as_ref()).map(|rt| &rt.game);
    let obl = game.and_then(|g| g.player.oblivion.as_ref());
    let obl_magic = game.and_then(|g| g.player.oblivion_magic.as_ref());

    let health = obl
        .map(|o| pool_ratio(o.health, o.max_health, view.health))
        .unwrap_or_else(|| clamp_ratio(view.health));
    let magicka = obl
        .map(|o| pool_ratio(o.magicka, o.max_magicka(), 1.0))
        .unwrap_or(1.0);
    let fatigue = obl
        .map(|o| pool_ratio(o.fatigue, o.max_fatigue(), view.action_points))
        .unwrap_or_else(|| clamp_ratio(view.action_points));

    // Active weapon name, category silhouette, and condition.
    let weapon_id = combat.as_deref().and_then(Combat::player_weapon);
    let sim_base = weapon_id.and_then(|id| sim.as_deref()?.forms.get(id));
    let weapon_stats = weapon_id.and_then(|id| combat.as_deref()?.forms.weapons.get(&id));
    let raw_weapon_name = sim_base.and_then(|b| b.name.clone());
    let weapon_glyph = WeaponGlyph::from_hints(
        raw_weapon_name.as_deref(),
        weapon_stats.and_then(|w| w.skill.as_deref()),
        weapon_stats.and_then(|w| w.anim_type.as_deref()),
    );
    let weapon_label = match raw_weapon_name.as_deref() {
        Some(n) if !n.trim().is_empty() => compact_label(n, 9),
        _ => weapon_glyph.short_label().to_string(),
    };

    // Active spell name, school tint, and active-effect count.
    let active_effects = obl_magic.map_or(0, |m| m.active_effects.len());
    let effect_school = obl_magic.and_then(|m| m.active_effects.last().map(|e| e.school));
    let known_spell = obl.and_then(|o| o.known_spells.first().copied());
    let spell_name = known_spell
        .and_then(|id| sim.as_deref()?.forms.get(id))
        .and_then(|b| b.name.clone());
    let spell_name = spell_name.as_deref().filter(|n| !n.trim().is_empty());
    let spell_school = effect_school;
    let spell_label = match spell_name {
        Some(n) => compact_label(n, 9),
        None => spell_school.map_or("Magic", MagicSchool::name).chars().take(9).collect(),
    };

    // Active notification banner (quest notices take priority over corner notices).
    let notice = if !view.shown {
        None
    } else if let Some((q, Some(n))) = quest.as_deref().map(|q| (q, q.showing())) {
        let alpha = q.strength(0.0).clamp(0.0, 1.0);
        format_quest_notice(n).filter(|_| alpha > 0.01).map(|(heading, body)| NoticeSnapshot {
            heading,
            body,
            alpha,
        })
    } else if let Some((c, Some(n))) = corner.as_deref().map(|c| (c, c.showing())) {
        let alpha = c.strength().clamp(0.0, 1.0);
        let body = n.text.trim();
        if !body.is_empty() && alpha > 0.01 {
            Some(NoticeSnapshot {
                heading: None,
                body: body.replace('\n', " "),
                alpha,
            })
        } else {
            None
        }
    } else {
        None
    };

    let next = OblivionHudState {
        shown: view.shown,
        health,
        magicka,
        fatigue,
        heading_deg: view.heading,
        weapon_glyph,
        weapon_label,
        weapon_condition: view.weapon.condition.map(clamp_ratio),
        spell_school,
        spell_label,
        active_effects,
        sneak: view.sneak,
        notice,
    };
    state.set_if_neq(next);
}

// ---- Hiding FNV HUD nodes in Oblivion mode -------------------------------------------

#[allow(clippy::type_complexity)]
fn hide_fnv_hud(
    mut nodes: Query<
        &mut Visibility,
        Or<(
            With<super::HpPiece>,
            With<super::ApPiece>,
            With<super::SneakText>,
            With<crate::tiles::vanilla::EnemyPiece>,
            With<crate::tiles::vanilla::WordsRoot>,
            With<crate::tiles::vanilla::LimbRoot>,
            With<crate::tiles::vanilla::MeterRoot>,
            With<crate::tiles::vanilla::BreathRoot>,
            With<crate::tiles::vanilla::MessagesArea>,
            With<crate::tiles::vanilla::QuestArea>,
        )>,
    >,
) {
    if !nvf_assets::data::oblivion_game() {
        return;
    }
    for mut v in &mut nodes {
        v.set_if_neq(Visibility::Hidden);
    }
}

// ---- Spawning & font helpers ---------------------------------------------------------

struct OblFonts {
    title: Face,
    small: Face,
}

impl OblFonts {
    fn load(data: Option<&GameData>, images: &mut Assets<Image>, bc: bool) -> Self {
        Self {
            title: face(OBLIVION_FONT_TITLE, plain_font(28.0, 13.0), data, images, bc),
            small: face(OBLIVION_FONT_SMALL, plain_font(18.0, 9.0), data, images, bc),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_obl_text(
    p: &mut ChildSpawnerCommands,
    face: &Face,
    text: &str,
    x: f32,
    base: f32,
    target_height: f32,
    color: Color,
    center_in: Option<f32>,
) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    let Some(line) = face.font.lines(trimmed, None).into_iter().next() else {
        return;
    };
    let scale = (target_height / face.font.size.max(1.0)).clamp(0.35, 2.0);
    let left = match center_in {
        Some(width) => x + (width - line.width * scale) * 0.5,
        None => x,
    };
    if face.image.is_some() {
        set_scaled_bitmap_line(p, face, &line, left, base, scale, color, ());
    } else {
        p.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: u(left),
                top: u(base - target_height * 0.85),
                ..default()
            },
            Text::new(trimmed.to_string()),
            TextFont {
                font_size: font_units(target_height * 0.85),
                ..default()
            },
            TextColor(color),
            Pickable::IGNORE,
        ));
    }
}

fn spawn_rivet(p: &mut ChildSpawnerCommands, left: Option<f32>, right: Option<f32>, top: Option<f32>, bottom: Option<f32>) {
    let mut node = Node {
        position_type: PositionType::Absolute,
        width: u(3.5),
        height: u(3.5),
        border_radius: BorderRadius::MAX,
        ..default()
    };
    if let Some(l) = left { node.left = u(l); }
    if let Some(r) = right { node.right = u(r); }
    if let Some(t) = top { node.top = u(t); }
    if let Some(b) = bottom { node.bottom = u(b); }
    p.spawn((node, BackgroundColor(GOLD_BRIGHT), Pickable::IGNORE));
}

fn spawn_status_bar(
    p: &mut ChildSpawnerCommands,
    bar: PoolBar,
    colors: (Color, Color, Color),
) {
    let (base, sheen, shade) = colors;
    p.spawn((
        Node {
            width: u(BAR_WIDTH),
            height: u(BAR_HEIGHT),
            border: UiRect::all(u(1.5)),
            border_radius: BorderRadius::all(u(2.0)),
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(INK_TROUGH),
        BorderColor::all(BRONZE_OUTER),
        Pickable::IGNORE,
    ))
    .with_children(|trough| {
        // Subtle inner gold bezel line along top/bottom of trough.
        trough.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: u(0.0),
                right: u(0.0),
                top: u(0.0),
                height: u(1.0),
                ..default()
            },
            BackgroundColor(GOLD_TRIM.with_alpha(0.35)),
            Pickable::IGNORE,
        ));
        trough.spawn((
            PoolFill(bar),
            Node {
                position_type: PositionType::Absolute,
                left: u(0.0),
                top: u(0.0),
                bottom: u(0.0),
                width: Val::Percent(100.0),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(base),
            Pickable::IGNORE,
        ))
        .with_children(|fill| {
            // Upper glass specular sheen strip.
            fill.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: u(0.0),
                    right: u(0.0),
                    top: u(0.0),
                    height: Val::Percent(36.0),
                    ..default()
                },
                BackgroundColor(sheen),
                Pickable::IGNORE,
            ));
            // Lower depth shadow strip.
            fill.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: u(0.0),
                    right: u(0.0),
                    bottom: u(0.0),
                    height: Val::Percent(22.0),
                    ..default()
                },
                BackgroundColor(shade),
                Pickable::IGNORE,
            ));
        });
    });
}

fn spawn_weapon_silhouette(p: &mut ChildSpawnerCommands, glyph: WeaponGlyph) {
    let steel = Color::srgba(0.86, 0.84, 0.78, 0.96);
    let gold = GOLD_TRIM;
    let wood = Color::srgba(0.56, 0.36, 0.18, 0.96);
    match glyph {
        WeaponGlyph::Blade => {
            // Connected diagonal broadsword (blade + crossguard + grip).
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: u(22.0),
                    top: u(6.0),
                    width: u(4.0),
                    height: u(22.0),
                    ..default()
                },
                UiTransform { rotation: Rot2::radians(0.68), ..UiTransform::IDENTITY },
                BackgroundColor(steel),
                Pickable::IGNORE,
            ));
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: u(10.6),
                    top: u(24.1),
                    width: u(13.0),
                    height: u(3.0),
                    ..default()
                },
                UiTransform { rotation: Rot2::radians(0.68), ..UiTransform::IDENTITY },
                BackgroundColor(gold),
                Pickable::IGNORE,
            ));
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: u(12.8),
                    top: u(24.7),
                    width: u(3.6),
                    height: u(8.0),
                    ..default()
                },
                UiTransform { rotation: Rot2::radians(0.68), ..UiTransform::IDENTITY },
                BackgroundColor(wood),
                Pickable::IGNORE,
            ));
        }
        WeaponGlyph::Blunt => {
            // Flanged mace/hammer head + shaft.
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: u(16.0),
                    top: u(6.0),
                    width: u(12.0),
                    height: u(9.0),
                    border_radius: BorderRadius::all(u(2.0)),
                    ..default()
                },
                BackgroundColor(steel),
                Pickable::IGNORE,
            ));
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: u(20.0),
                    top: u(14.0),
                    width: u(4.0),
                    height: u(19.0),
                    ..default()
                },
                BackgroundColor(wood),
                Pickable::IGNORE,
            ));
        }
        WeaponGlyph::Bow => {
            // Curved bow arc + vertical bowstring.
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: u(13.0),
                    top: u(6.0),
                    width: u(16.0),
                    height: u(27.0),
                    border: UiRect {
                        left: u(3.0),
                        top: u(2.0),
                        bottom: u(2.0),
                        right: u(0.0),
                    },
                    border_radius: BorderRadius::all(u(12.0)),
                    ..default()
                },
                BorderColor::all(wood),
                Pickable::IGNORE,
            ));
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: u(27.5),
                    top: u(7.0),
                    width: u(1.2),
                    height: u(25.0),
                    ..default()
                },
                BackgroundColor(steel),
                Pickable::IGNORE,
            ));
        }
        WeaponGlyph::Staff => {
            // Arcane staff shaft + glowing tip gem.
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: u(20.5),
                    top: u(12.0),
                    width: u(3.0),
                    height: u(21.0),
                    ..default()
                },
                BackgroundColor(wood),
                Pickable::IGNORE,
            ));
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: u(17.5),
                    top: u(6.0),
                    width: u(9.0),
                    height: u(9.0),
                    border_radius: BorderRadius::MAX,
                    border: UiRect::all(u(1.5)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.38, 0.72, 0.98, 0.95)),
                BorderColor::all(gold),
                Pickable::IGNORE,
            ));
        }
        WeaponGlyph::Fist => {
            // Simple gauntleted fist emblem.
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: u(13.0),
                    top: u(11.0),
                    width: u(18.0),
                    height: u(14.0),
                    border_radius: BorderRadius::all(u(3.0)),
                    border: UiRect::all(u(1.5)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.66, 0.56, 0.42, 0.92)),
                BorderColor::all(BRONZE_DARK),
                Pickable::IGNORE,
            ));
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: u(15.0),
                    top: u(24.0),
                    width: u(14.0),
                    height: u(8.0),
                    border_radius: BorderRadius::all(u(1.5)),
                    ..default()
                },
                BackgroundColor(gold.with_alpha(0.75)),
                Pickable::IGNORE,
            ));
        }
    }
}

fn spawn_oblivion_hud(commands: &mut Commands, fonts: &OblFonts) {
    let screen = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    };

    commands
        .spawn((
            OblivionHudRoot,
            screen,
            Visibility::Hidden,
            GlobalZIndex(25),
            Pickable::IGNORE,
        ))
        .with_children(|root| {
            // ---- 1. Bottom-Left Status Cluster ---------------------------------------
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: u(CLUSTER_LEFT),
                    bottom: u(CLUSTER_BOTTOM),
                    padding: UiRect::all(u(6.0)),
                    column_gap: u(8.0),
                    align_items: AlignItems::Center,
                    border: UiRect::all(u(2.0)),
                    border_radius: BorderRadius::all(u(3.0)),
                    ..default()
                },
                BackgroundColor(PANEL_BACK),
                BorderColor::all(BRONZE_OUTER),
                Pickable::IGNORE,
            ))
            .with_children(|cluster| {
                // Inner filigree gold trim frame.
                cluster.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: u(1.5),
                        right: u(1.5),
                        top: u(1.5),
                        bottom: u(1.5),
                        border: UiRect::all(u(1.0)),
                        border_radius: BorderRadius::all(u(2.0)),
                        ..default()
                    },
                    BorderColor::all(GOLD_TRIM.with_alpha(0.60)),
                    Pickable::IGNORE,
                ));
                spawn_rivet(cluster, Some(2.0), None, Some(2.0), None);
                spawn_rivet(cluster, None, Some(2.0), Some(2.0), None);
                spawn_rivet(cluster, Some(2.0), None, None, Some(2.0));
                spawn_rivet(cluster, None, Some(2.0), None, Some(2.0));

                // Stacked jewel bars: Health, Magicka, Fatigue.
                cluster
                    .spawn((
                        Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: u(BAR_GAP),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|bars| {
                        spawn_status_bar(bars, PoolBar::Health, HP_COLORS);
                        spawn_status_bar(bars, PoolBar::Magicka, MAGICKA_COLORS);
                        spawn_status_bar(bars, PoolBar::Fatigue, FATIGUE_COLORS);
                    });

                // Active Weapon + Active Spell bronze square cards.
                cluster
                    .spawn((
                        Node {
                            column_gap: u(CARD_GAP),
                            align_items: AlignItems::FlexStart,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|cards| {
                        // Active Weapon card.
                        cards
                            .spawn((
                                Node {
                                    flex_direction: FlexDirection::Column,
                                    align_items: AlignItems::Center,
                                    row_gap: u(2.0),
                                    ..default()
                                },
                                Pickable::IGNORE,
                            ))
                            .with_children(|col| {
                                col.spawn((
                                    Node {
                                        width: u(CARD_SIZE),
                                        height: u(CARD_SIZE),
                                        border: UiRect::all(u(2.0)),
                                        border_radius: BorderRadius::all(u(3.0)),
                                        overflow: Overflow::clip(),
                                        ..default()
                                    },
                                    BackgroundColor(INK_TROUGH),
                                    BorderColor::all(GOLD_TRIM),
                                    Pickable::IGNORE,
                                ))
                                .with_children(|sq| {
                                    sq.spawn((
                                        WeaponCardIcon,
                                        Node {
                                            position_type: PositionType::Absolute,
                                            left: u(0.0),
                                            top: u(0.0),
                                            width: u(CARD_SIZE),
                                            height: u(CARD_SIZE),
                                            ..default()
                                        },
                                        Pickable::IGNORE,
                                    ))
                                    .with_children(|icon| {
                                        spawn_weapon_silhouette(icon, WeaponGlyph::Fist);
                                    });
                                    // Condition bar trough along bottom edge.
                                    sq.spawn((
                                        WeaponCardCndTrough,
                                        Node {
                                            position_type: PositionType::Absolute,
                                            left: u(3.0),
                                            right: u(3.0),
                                            bottom: u(3.0),
                                            height: u(4.0),
                                            border_radius: BorderRadius::all(u(1.0)),
                                            overflow: Overflow::clip(),
                                            ..default()
                                        },
                                        BackgroundColor(Color::srgba(0.05, 0.04, 0.02, 0.90)),
                                        Visibility::Hidden,
                                        Pickable::IGNORE,
                                    ))
                                    .with_children(|cnd| {
                                        cnd.spawn((
                                            WeaponCardCndFill,
                                            Node {
                                                position_type: PositionType::Absolute,
                                                left: u(0.0),
                                                top: u(0.0),
                                                bottom: u(0.0),
                                                width: Val::Percent(100.0),
                                                ..default()
                                            },
                                            BackgroundColor(CND_GOOD),
                                            Pickable::IGNORE,
                                        ));
                                    });
                                });
                                col.spawn((
                                    WeaponCardLabel,
                                    Node {
                                        width: u(CARD_SIZE + 4.0),
                                        height: u(10.0),
                                        ..default()
                                    },
                                    Pickable::IGNORE,
                                ));
                            });

                        // Active Spell card.
                        cards
                            .spawn((
                                Node {
                                    flex_direction: FlexDirection::Column,
                                    align_items: AlignItems::Center,
                                    row_gap: u(2.0),
                                    ..default()
                                },
                                Pickable::IGNORE,
                            ))
                            .with_children(|col| {
                                col.spawn((
                                    Node {
                                        width: u(CARD_SIZE),
                                        height: u(CARD_SIZE),
                                        border: UiRect::all(u(2.0)),
                                        border_radius: BorderRadius::all(u(3.0)),
                                        align_items: AlignItems::Center,
                                        justify_content: JustifyContent::Center,
                                        overflow: Overflow::clip(),
                                        ..default()
                                    },
                                    BackgroundColor(INK_TROUGH),
                                    BorderColor::all(GOLD_TRIM),
                                    Pickable::IGNORE,
                                ))
                                .with_children(|sq| {
                                    // Outer arcane glow ring.
                                    sq.spawn((
                                        SpellCardGlow,
                                        Node {
                                            width: u(24.0),
                                            height: u(24.0),
                                            border_radius: BorderRadius::MAX,
                                            align_items: AlignItems::Center,
                                            justify_content: JustifyContent::Center,
                                            border: UiRect::all(u(1.5)),
                                            ..default()
                                        },
                                        BackgroundColor(school_color(None).with_alpha(0.24)),
                                        BorderColor::all(school_color(None).with_alpha(0.75)),
                                        Pickable::IGNORE,
                                    ))
                                    .with_children(|ring| {
                                        // Inner rotated diamond sigil.
                                        ring.spawn((
                                            SpellCardDot,
                                            Node {
                                                width: u(11.0),
                                                height: u(11.0),
                                                border_radius: BorderRadius::all(u(1.5)),
                                                ..default()
                                            },
                                            UiTransform {
                                                rotation: Rot2::radians(std::f32::consts::FRAC_PI_4),
                                                ..UiTransform::IDENTITY
                                            },
                                            BackgroundColor(school_color(None)),
                                            Pickable::IGNORE,
                                        ));
                                    });
                                    // Active magic effect count badge (top-right corner).
                                    sq.spawn((
                                        SpellCardBadge,
                                        Node {
                                            position_type: PositionType::Absolute,
                                            right: u(2.5),
                                            top: u(2.5),
                                            padding: UiRect::axes(u(3.0), u(0.5)),
                                            border_radius: BorderRadius::all(u(3.0)),
                                            ..default()
                                        },
                                        BackgroundColor(GOLD_TRIM.with_alpha(0.92)),
                                        Visibility::Hidden,
                                        Pickable::IGNORE,
                                    ));
                                });
                                col.spawn((
                                    SpellCardLabel,
                                    Node {
                                        width: u(CARD_SIZE + 4.0),
                                        height: u(10.0),
                                        ..default()
                                    },
                                    Pickable::IGNORE,
                                ));
                            });
                    });
            });

            // ---- 2. Bottom-Center Aged-Parchment Compass -----------------------------
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(50.0),
                    margin: UiRect::left(u(-COMPASS_WIDTH * 0.5)),
                    bottom: u(COMPASS_BOTTOM),
                    width: u(COMPASS_WIDTH),
                    height: u(COMPASS_HEIGHT),
                    border: UiRect::all(u(2.5)),
                    border_radius: BorderRadius::all(u(3.0)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(PARCHMENT_RIBBON),
                BorderColor::all(BRONZE_OUTER),
                Pickable::IGNORE,
            ))
            .with_children(|rib| {
                // Upper & lower warm parchment shading bands.
                rib.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: u(0.0),
                        right: u(0.0),
                        top: u(0.0),
                        height: u(4.0),
                        ..default()
                    },
                    BackgroundColor(PARCHMENT_LIGHT),
                    Pickable::IGNORE,
                ));
                rib.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: u(0.0),
                        right: u(0.0),
                        bottom: u(0.0),
                        height: u(5.0),
                        ..default()
                    },
                    BackgroundColor(PARCHMENT_SHADE),
                    Pickable::IGNORE,
                ));
                // Inner gold trim border.
                rib.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: u(0.0),
                        right: u(0.0),
                        top: u(0.0),
                        bottom: u(0.0),
                        border: UiRect::all(u(1.0)),
                        ..default()
                    },
                    BorderColor::all(GOLD_TRIM.with_alpha(0.70)),
                    Pickable::IGNORE,
                ));
                // Minor 15-degree tick marks.
                for i in 0..MINOR_TICK_COUNT {
                    let bearing_deg = i as f32 * (360.0 / MINOR_TICK_COUNT as f32);
                    let major = i % 3 == 0;
                    rib.spawn((
                        CompassMinorTick { bearing_deg },
                        Node {
                            position_type: PositionType::Absolute,
                            top: u(0.0),
                            width: u(if major { 1.8 } else { 1.0 }),
                            height: u(if major { 6.5 } else { 4.0 }),
                            ..default()
                        },
                        BackgroundColor(PARCHMENT_INK.with_alpha(if major { 0.72 } else { 0.42 })),
                        Visibility::Hidden,
                        Pickable::IGNORE,
                    ));
                }
                // Cardinal & intercardinal labels.
                for (name, bearing_deg, major) in CARDINALS {
                    let h = if major { 15.0 } else { 11.0 };
                    rib.spawn((
                        CompassCardinal { bearing_deg },
                        Node {
                            position_type: PositionType::Absolute,
                            top: u(if major { 6.0 } else { 8.5 }),
                            width: u(24.0),
                            height: u(16.0),
                            ..default()
                        },
                        Visibility::Hidden,
                        Pickable::IGNORE,
                    ))
                    .with_children(|holder| {
                        spawn_obl_text(
                            holder,
                            &fonts.title,
                            name,
                            0.0,
                            h * 0.85,
                            h,
                            PARCHMENT_INK.with_alpha(if major { 0.96 } else { 0.72 }),
                            Some(24.0),
                        );
                    });
                }
                // Reusable dynamic marker slots driven from CompassView.
                for slot in 0..MAX_COMPASS_MARKERS {
                    rib.spawn((
                        CompassMarkerSlot(slot),
                        Node {
                            position_type: PositionType::Absolute,
                            bottom: u(4.5),
                            width: u(8.0),
                            height: u(8.0),
                            border: UiRect::all(u(1.0)),
                            ..default()
                        },
                        UiTransform {
                            rotation: Rot2::radians(std::f32::consts::FRAC_PI_4),
                            ..UiTransform::IDENTITY
                        },
                        BackgroundColor(COMPASS_MARKER_QUEST),
                        BorderColor::all(BRONZE_DARK),
                        Visibility::Hidden,
                        Pickable::IGNORE,
                    ));
                }
                // Central heading diamond needle (top edge).
                rib.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent(50.0),
                        margin: UiRect::left(u(-3.5)),
                        top: u(-3.5),
                        width: u(7.0),
                        height: u(7.0),
                        border: UiRect::all(u(1.0)),
                        ..default()
                    },
                    UiTransform {
                        rotation: Rot2::radians(std::f32::consts::FRAC_PI_4),
                        ..UiTransform::IDENTITY
                    },
                    BackgroundColor(GOLD_BRIGHT),
                    BorderColor::all(BRONZE_DARK),
                    ZIndex(5),
                    Pickable::IGNORE,
                ));
                // Subtle bronze end caps.
                for (left, right) in [(Some(0.0), None), (None, Some(0.0))] {
                    let mut n = Node {
                        position_type: PositionType::Absolute,
                        top: u(0.0),
                        bottom: u(0.0),
                        width: u(5.0),
                        ..default()
                    };
                    if let Some(l) = left { n.left = u(l); }
                    if let Some(r) = right { n.right = u(r); }
                    rib.spawn((n, BackgroundColor(BRONZE_OUTER.with_alpha(0.75)), ZIndex(4), Pickable::IGNORE));
                }
            });

            // ---- 3. Center Crosshair & Stealth Eye -----------------------------------
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(50.0),
                    top: Val::Percent(50.0),
                    width: Val::Px(0.0),
                    height: Val::Px(0.0),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|mid| {
                // Four thin ivory/gold crosshair ticks with subtle dark shadow edges.
                for (x, y, w, h) in [
                    (-11.0, -0.75, 6.0, 1.5),
                    (5.0, -0.75, 6.0, 1.5),
                    (-0.75, -11.0, 1.5, 6.0),
                    (-0.75, 5.0, 1.5, 6.0),
                ] {
                    mid.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: u(x - 0.5),
                            top: u(y - 0.5),
                            width: u(w + 1.0),
                            height: u(h + 1.0),
                            ..default()
                        },
                        BackgroundColor(CROSSHAIR_SHADOW),
                        Pickable::IGNORE,
                    ));
                    mid.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: u(x),
                            top: u(y),
                            width: u(w),
                            height: u(h),
                            ..default()
                        },
                        BackgroundColor(CROSSHAIR_IVORY),
                        Pickable::IGNORE,
                    ));
                }
                // Center ivory diamond dot.
                mid.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: u(-1.5),
                        top: u(-1.5),
                        width: u(3.0),
                        height: u(3.0),
                        ..default()
                    },
                    UiTransform {
                        rotation: Rot2::radians(std::f32::consts::FRAC_PI_4),
                        ..UiTransform::IDENTITY
                    },
                    BackgroundColor(CROSSHAIR_IVORY),
                    Pickable::IGNORE,
                ));

                // Stealth Eye directly below crosshair when sneaking.
                mid.spawn((
                    StealthEyeRoot,
                    Node {
                        position_type: PositionType::Absolute,
                        left: u(-36.0),
                        top: u(20.0),
                        width: u(72.0),
                        height: u(30.0),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: u(2.0),
                        ..default()
                    },
                    Visibility::Hidden,
                    Pickable::IGNORE,
                ))
                .with_children(|eye_col| {
                    // Almond eye frame.
                    eye_col
                        .spawn((
                            StealthEyeOuter,
                            Node {
                                width: u(32.0),
                                height: u(15.0),
                                border: UiRect::all(u(1.6)),
                                border_radius: BorderRadius::MAX,
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::Center,
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.08, 0.06, 0.04, 0.52)),
                            BorderColor::all(GOLD_TRIM),
                            Pickable::IGNORE,
                        ))
                        .with_children(|eye| {
                            // Closed eye horizontal slit (shown when Hidden).
                            eye.spawn((
                                StealthEyeSlit,
                                Node {
                                    width: u(20.0),
                                    height: u(1.8),
                                    border_radius: BorderRadius::MAX,
                                    ..default()
                                },
                                BackgroundColor(GOLD_TRIM),
                                Pickable::IGNORE,
                            ));
                            // Open eye iris & vertical pupil (shown when Detected / Caution / Danger).
                            eye.spawn((
                                StealthEyeIris,
                                Node {
                                    position_type: PositionType::Absolute,
                                    width: u(10.0),
                                    height: u(10.0),
                                    border_radius: BorderRadius::MAX,
                                    align_items: AlignItems::Center,
                                    justify_content: JustifyContent::Center,
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.95, 0.78, 0.28, 0.96)),
                                Visibility::Hidden,
                                Pickable::IGNORE,
                            ))
                            .with_children(|iris| {
                                iris.spawn((
                                    StealthEyePupil,
                                    Node {
                                        width: u(2.8),
                                        height: u(7.0),
                                        border_radius: BorderRadius::MAX,
                                        ..default()
                                    },
                                    BackgroundColor(BRONZE_DARK),
                                    Pickable::IGNORE,
                                ));
                            });
                        });
                    eye_col.spawn((
                        StealthEyeLabel,
                        Node {
                            width: u(72.0),
                            height: u(11.0),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                });
            });

            // ---- 4. Top-Left Oblivion Notification Banner ----------------------------
            root.spawn((
                NotifyBanner,
                Node {
                    position_type: PositionType::Absolute,
                    left: u(NOTIFY_LEFT),
                    top: u(NOTIFY_TOP),
                    max_width: u(NOTIFY_MAX_WIDTH),
                    padding: UiRect {
                        left: u(12.0),
                        right: u(14.0),
                        top: u(7.0),
                        bottom: u(8.0),
                    },
                    border: UiRect {
                        left: u(3.5),
                        top: u(1.2),
                        right: u(1.2),
                        bottom: u(1.2),
                    },
                    border_radius: BorderRadius::all(u(2.0)),
                    ..default()
                },
                BackgroundColor(NOTIFY_BACK),
                BorderColor::all(GOLD_TRIM.with_alpha(0.85)),
                Visibility::Hidden,
                Pickable::IGNORE,
            ))
            .with_children(|banner| {
                banner.spawn((
                    NotifyTextHolder,
                    Node {
                        min_width: u(140.0),
                        min_height: u(18.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            });
        });
}

// ---- Per-frame update systems --------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn sync_root(
    mut commands: Commands,
    state: Res<OblivionHudState>,
    data: Option<Res<GameData>>,
    mut images: ResMut<Assets<Image>>,
    formats: Option<Res<CompressedImageFormatSupport>>,
    mut fonts: Local<Kept<OblFonts>>,
    mut roots: Query<(Entity, &mut Visibility), With<OblivionHudRoot>>,
    mut rebuild: crate::interface::HudRebuild,
) {
    if !nvf_assets::data::oblivion_game() {
        return;
    }
    let _hud = crate::interface::hud_units();
    if rebuild.stale() {
        for (e, _) in &roots {
            commands.entity(e).try_despawn();
        }
        return;
    }
    if roots.is_empty() {
        if state.shown {
            let bc = bc_supported(formats.as_deref());
            let loaded = fonts.get_or_make(|| OblFonts::load(data.as_deref(), &mut images, bc));
            spawn_oblivion_hud(&mut commands, loaded);
        }
        return;
    }
    let want = if state.shown {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for (_, mut v) in &mut roots {
        v.set_if_neq(want);
    }
}

#[derive(Default)]
struct LastCards {
    weapon_glyph: Option<WeaponGlyph>,
    weapon_label: Option<String>,
    spell_label: Option<String>,
    effect_count: Option<usize>,
}

#[derive(bevy::ecs::system::SystemParam)]
#[allow(clippy::type_complexity)]
struct CardSpellQueries<'w, 's> {
    spell_glow: Query<'w, 's, (&'static mut BackgroundColor, &'static mut BorderColor), (With<SpellCardGlow>, Without<SpellCardDot>, Without<WeaponCardCndFill>)>,
    spell_dot: Query<'w, 's, &'static mut BackgroundColor, (With<SpellCardDot>, Without<SpellCardGlow>, Without<WeaponCardCndFill>)>,
    spell_badge: Query<'w, 's, (Entity, &'static mut Visibility), (With<SpellCardBadge>, Without<WeaponCardCndTrough>)>,
    spell_label: Query<'w, 's, Entity, With<SpellCardLabel>>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw_bars_and_cards(
    mut commands: Commands,
    state: Res<OblivionHudState>,
    data: Option<Res<GameData>>,
    mut images: ResMut<Assets<Image>>,
    formats: Option<Res<CompressedImageFormatSupport>>,
    mut fonts: Local<Kept<OblFonts>>,
    mut last: Local<LastCards>,
    respawned: Query<(), Added<OblivionHudRoot>>,
    mut fills: Query<(&PoolFill, &mut Node), (Without<WeaponCardCndFill>, Without<SpellCardGlow>)>,
    mut cnd_trough: Query<&mut Visibility, With<WeaponCardCndTrough>>,
    mut cnd_fill: Query<(&mut Node, &mut BackgroundColor), (With<WeaponCardCndFill>, Without<PoolFill>)>,
    weapon_icon: Query<Entity, With<WeaponCardIcon>>,
    weapon_label: Query<Entity, With<WeaponCardLabel>>,
    mut spell: CardSpellQueries,
) {
    if !nvf_assets::data::oblivion_game() || !state.shown || fills.is_empty() {
        return;
    }
    if !respawned.is_empty() {
        *last = LastCards::default();
    }
    let _hud = crate::interface::hud_units();

    for (fill, mut node) in &mut fills {
        let ratio = match fill.0 {
            PoolBar::Health => state.health,
            PoolBar::Magicka => state.magicka,
            PoolBar::Fatigue => state.fatigue,
        };
        let want = Val::Percent(clamp_ratio(ratio) * 100.0);
        if node.width != want {
            node.width = want;
        }
    }

    // Weapon silhouette update when category changes.
    if last.weapon_glyph != Some(state.weapon_glyph) {
        if let Ok(entity) = weapon_icon.single() {
            commands
                .entity(entity)
                .despawn_related::<Children>()
                .with_children(|p| spawn_weapon_silhouette(p, state.weapon_glyph));
            last.weapon_glyph = Some(state.weapon_glyph);
        }
    }

    // Weapon condition bar.
    let show_cnd = state.weapon_condition.is_some();
    for mut v in &mut cnd_trough {
        v.set_if_neq(if show_cnd { Visibility::Inherited } else { Visibility::Hidden });
    }
    if let Some(cnd) = state.weapon_condition {
        let want_w = Val::Percent(clamp_ratio(cnd) * 100.0);
        let want_col = condition_color(cnd);
        for (mut node, mut bg) in &mut cnd_fill {
            if node.width != want_w {
                node.width = want_w;
            }
            if bg.0 != want_col {
                bg.0 = want_col;
            }
        }
    }

    // Spell school tint.
    let col = school_color(state.spell_school);
    for (mut bg, mut border) in &mut spell.spell_glow {
        let want_bg = col.with_alpha(0.24);
        let want_bd = col.with_alpha(0.78);
        if bg.0 != want_bg {
            bg.0 = want_bg;
        }
        *border = BorderColor::all(want_bd);
    }
    for mut bg in &mut spell.spell_dot {
        if bg.0 != col {
            bg.0 = col;
        }
    }

    let bc = bc_supported(formats.as_deref());
    let loaded = fonts.get_or_make(|| OblFonts::load(data.as_deref(), &mut images, bc));

    // Weapon & spell compact labels.
    if last.weapon_label.as_deref() != Some(state.weapon_label.as_str()) {
        if let Ok(e) = weapon_label.single() {
            commands.entity(e).despawn_related::<Children>().with_children(|p| {
                spawn_obl_text(
                    p,
                    &loaded.small,
                    &state.weapon_label,
                    0.0,
                    8.5,
                    9.0,
                    PARCHMENT_TEXT.with_alpha(0.90),
                    Some(CARD_SIZE + 4.0),
                );
            });
            last.weapon_label = Some(state.weapon_label.clone());
        }
    }

    if last.spell_label.as_deref() != Some(state.spell_label.as_str()) {
        if let Ok(e) = spell.spell_label.single() {
            commands.entity(e).despawn_related::<Children>().with_children(|p| {
                spawn_obl_text(
                    p,
                    &loaded.small,
                    &state.spell_label,
                    0.0,
                    8.5,
                    9.0,
                    PARCHMENT_TEXT.with_alpha(0.90),
                    Some(CARD_SIZE + 4.0),
                );
            });
            last.spell_label = Some(state.spell_label.clone());
        }
    }

    // Active magic effects badge.
    if last.effect_count != Some(state.active_effects) {
        for (e, mut v) in &mut spell.spell_badge {
            if state.active_effects > 0 {
                v.set_if_neq(Visibility::Inherited);
                let text = state.active_effects.to_string();
                commands.entity(e).despawn_related::<Children>().with_children(|p| {
                    spawn_obl_text(p, &loaded.small, &text, 0.0, 8.0, 8.5, BRONZE_DARK, None);
                });
            } else {
                v.set_if_neq(Visibility::Hidden);
                commands.entity(e).despawn_related::<Children>();
            }
        }
        last.effect_count = Some(state.active_effects);
    }
}

#[allow(clippy::type_complexity)]
fn draw_compass(
    state: Res<OblivionHudState>,
    compass: Option<Res<CompassView>>,
    mut cardinals: Query<(&CompassCardinal, &mut Node, &mut Visibility), (Without<CompassMinorTick>, Without<CompassMarkerSlot>)>,
    mut ticks: Query<(&CompassMinorTick, &mut Node, &mut Visibility), (Without<CompassCardinal>, Without<CompassMarkerSlot>)>,
    mut markers: Query<(&CompassMarkerSlot, &mut Node, &mut Visibility, &mut BackgroundColor, &mut UiTransform), (Without<CompassCardinal>, Without<CompassMinorTick>)>,
) {
    if !nvf_assets::data::oblivion_game() || !state.shown {
        return;
    }
    let _hud = crate::interface::hud_units();
    let heading = state.heading_deg;

    for (card, mut node, mut vis) in &mut cardinals {
        match compass_fraction(heading, card.bearing_deg, COMPASS_HALF_FOV_DEG) {
            Some(frac) => {
                let left = u(frac * COMPASS_WIDTH - 12.0);
                if node.left != left {
                    node.left = left;
                }
                vis.set_if_neq(Visibility::Inherited);
            }
            None => {
                vis.set_if_neq(Visibility::Hidden);
            }
        }
    }

    for (tick, mut node, mut vis) in &mut ticks {
        match compass_fraction(heading, tick.bearing_deg, COMPASS_HALF_FOV_DEG) {
            Some(frac) => {
                let left = u(frac * COMPASS_WIDTH - 0.75);
                if node.left != left {
                    node.left = left;
                }
                vis.set_if_neq(Visibility::Inherited);
            }
            None => {
                vis.set_if_neq(Visibility::Hidden);
            }
        }
    }

    // Populate live markers from CompassView (prioritizing Quest/Player/Hostile/Found).
    let mut visible_marks: Vec<(Mark, f32)> = Vec::new();
    if let Some(view) = compass.as_deref() {
        for &(mark, strip_off) in view.0.iter().rev() {
            if let Some(frac) = compass_marker_fraction(mark, strip_off, COMPASS_HALF_FOV_DEG) {
                visible_marks.push((mark, frac));
                if visible_marks.len() >= MAX_COMPASS_MARKERS {
                    break;
                }
            }
        }
    }

    for (slot, mut node, mut vis, mut bg, mut tf) in &mut markers {
        if let Some(&(mark, frac)) = visible_marks.get(slot.0) {
            let (color, size, diamond) = compass_marker_style(mark);
            let w = if diamond { size } else { (size * 0.55).max(3.0) };
            let h = if diamond { size } else { size + 2.0 };
            let left = u(frac * COMPASS_WIDTH - w * 0.5);
            let (wu, hu) = (u(w), u(h));
            if node.left != left {
                node.left = left;
            }
            if node.width != wu || node.height != hu {
                node.width = wu;
                node.height = hu;
            }
            if bg.0 != color {
                bg.0 = color;
            }
            tf.rotation = if diamond {
                Rot2::radians(std::f32::consts::FRAC_PI_4)
            } else {
                Rot2::IDENTITY
            };
            vis.set_if_neq(Visibility::Inherited);
        } else {
            vis.set_if_neq(Visibility::Hidden);
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw_crosshair_and_eye(
    mut commands: Commands,
    state: Res<OblivionHudState>,
    data: Option<Res<GameData>>,
    mut images: ResMut<Assets<Image>>,
    formats: Option<Res<CompressedImageFormatSupport>>,
    mut fonts: Local<Kept<OblFonts>>,
    mut last_sneak: Local<Option<Sneak>>,
    respawned: Query<(), Added<OblivionHudRoot>>,
    mut eye_root: Query<&mut Visibility, (With<StealthEyeRoot>, Without<StealthEyeSlit>, Without<StealthEyeIris>)>,
    mut eye_outer: Query<&mut BorderColor, With<StealthEyeOuter>>,
    mut eye_slit: Query<(&mut Visibility, &mut BackgroundColor), (With<StealthEyeSlit>, Without<StealthEyeRoot>, Without<StealthEyeIris>)>,
    mut eye_iris: Query<(&mut Visibility, &mut BackgroundColor), (With<StealthEyeIris>, Without<StealthEyeRoot>, Without<StealthEyeSlit>)>,
    eye_label: Query<Entity, With<StealthEyeLabel>>,
) {
    if !nvf_assets::data::oblivion_game() || !state.shown {
        return;
    }
    if !respawned.is_empty() {
        *last_sneak = None;
    }
    let _hud = crate::interface::hud_units();

    let Some(sneak) = state.sneak else {
        for mut v in &mut eye_root {
            v.set_if_neq(Visibility::Hidden);
        }
        *last_sneak = None;
        return;
    };

    for mut v in &mut eye_root {
        v.set_if_neq(Visibility::Inherited);
    }
    let (iris_on, iris_col, lid_col, label) = stealth_eye_look(sneak);
    for mut bd in &mut eye_outer {
        *bd = BorderColor::all(lid_col);
    }
    for (mut v, mut bg) in &mut eye_slit {
        v.set_if_neq(if iris_on { Visibility::Hidden } else { Visibility::Inherited });
        if bg.0 != lid_col {
            bg.0 = lid_col;
        }
    }
    for (mut v, mut bg) in &mut eye_iris {
        v.set_if_neq(if iris_on { Visibility::Inherited } else { Visibility::Hidden });
        if iris_on && bg.0 != iris_col {
            bg.0 = iris_col;
        }
    }
    if *last_sneak != Some(sneak) {
        if let Ok(e) = eye_label.single() {
            let bc = bc_supported(formats.as_deref());
            let loaded = fonts.get_or_make(|| OblFonts::load(data.as_deref(), &mut images, bc));
            commands.entity(e).despawn_related::<Children>().with_children(|p| {
                spawn_obl_text(p, &loaded.small, label, 0.0, 9.0, 9.5, lid_col, Some(72.0));
            });
            *last_sneak = Some(sneak);
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw_notifications(
    mut commands: Commands,
    state: Res<OblivionHudState>,
    data: Option<Res<GameData>>,
    mut images: ResMut<Assets<Image>>,
    formats: Option<Res<CompressedImageFormatSupport>>,
    mut fonts: Local<Kept<OblFonts>>,
    mut last_notice: Local<Option<(Option<String>, String)>>,
    respawned: Query<(), Added<OblivionHudRoot>>,
    mut banner: Query<(&mut Visibility, &mut BackgroundColor, &mut BorderColor), With<NotifyBanner>>,
    mut holder: Query<(Entity, &mut Node), With<NotifyTextHolder>>,
    children: Query<&Children>,
    mut glyph_tint: Query<(Option<&mut ImageNode>, Option<&mut TextColor>)>,
) {
    if !nvf_assets::data::oblivion_game() || !state.shown {
        for (mut v, _, _) in &mut banner {
            v.set_if_neq(Visibility::Hidden);
        }
        return;
    }
    if !respawned.is_empty() {
        *last_notice = None;
    }
    let _hud = crate::interface::hud_units();

    let Some(notice) = state.notice.as_ref() else {
        for (mut v, _, _) in &mut banner {
            v.set_if_neq(Visibility::Hidden);
        }
        *last_notice = None;
        return;
    };

    let alpha = notice.alpha.clamp(0.0, 1.0);
    for (mut v, mut bg, mut bd) in &mut banner {
        v.set_if_neq(Visibility::Inherited);
        bg.0 = NOTIFY_BACK.with_alpha(0.78 * alpha);
        *bd = BorderColor::all(GOLD_TRIM.with_alpha(0.85 * alpha));
    }

    let key = (notice.heading.clone(), notice.body.clone());
    let Ok((e, mut n)) = holder.single_mut() else { return };
    if *last_notice != Some(key.clone()) {
        let bc = bc_supported(formats.as_deref());
        let loaded = fonts.get_or_make(|| OblFonts::load(data.as_deref(), &mut images, bc));
        let head_w = notice.heading.as_deref().map_or(0.0, |h| {
            let scale = (10.5 / loaded.small.font.size.max(1.0)).clamp(0.35, 2.0);
            loaded.small.font.width(h) * scale
        });
        let body_scale = (16.0 / loaded.title.font.size.max(1.0)).clamp(0.35, 2.0);
        let body_w = loaded.title.font.width(&notice.body) * body_scale;
        let box_w = (head_w.max(body_w) + 6.0).clamp(140.0, NOTIFY_MAX_WIDTH - 30.0);
        let box_h = if notice.heading.is_some() { 32.0 } else { 19.0 };
        n.width = u(box_w);
        n.height = u(box_h);
        commands.entity(e).despawn_related::<Children>().with_children(|p| {
            let mut y = 0.0;
            if let Some(head) = notice.heading.as_deref() {
                spawn_obl_text(p, &loaded.small, head, 0.0, 10.0, 10.5, GOLD_BRIGHT.with_alpha(alpha), None);
                y = 14.0;
            }
            spawn_obl_text(p, &loaded.title, &notice.body, 0.0, y + 14.5, 16.0, PARCHMENT_TEXT.with_alpha(alpha), None);
        });
        *last_notice = Some(key);
        return;
    }
    // Keep fading notification glyphs in sync with the queue's fade envelope.
    for desc in children.iter_descendants(e) {
        if let Ok((image, text)) = glyph_tint.get_mut(desc) {
            if let Some(mut img) = image {
                if (img.color.alpha() - alpha).abs() > 0.01 {
                    img.color = img.color.with_alpha(alpha);
                }
            }
            if let Some(mut tc) = text {
                if (tc.0.alpha() - alpha).abs() > 0.01 {
                    tc.0 = tc.0.with_alpha(alpha);
                }
            }
        }
    }
}

// ---- Focused unit tests --------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_ratios_clamp_safely() {
        assert_eq!(clamp_ratio(0.65), 0.65);
        assert_eq!(clamp_ratio(-0.4), 0.0);
        assert_eq!(clamp_ratio(1.8), 1.0);
        assert_eq!(clamp_ratio(f32::NAN), 0.0);
        assert_eq!(clamp_ratio(f32::INFINITY), 0.0);
        assert_eq!(pool_ratio(45.0, 90.0, 0.1), 0.5);
        assert_eq!(pool_ratio(120.0, 80.0, 0.1), 1.0);
        assert_eq!(pool_ratio(10.0, 0.0, 0.75), 0.75);
        assert_eq!(pool_ratio(f32::NAN, 100.0, 0.4), 0.4);
    }

    #[test]
    fn condition_color_tracks_thresholds() {
        assert_eq!(condition_color(1.0), CND_GOOD);
        assert_eq!(condition_color(0.75), CND_GOOD);
        assert_eq!(condition_color(0.74), CND_WARN);
        assert_eq!(condition_color(0.40), CND_WARN);
        assert_eq!(condition_color(0.39), CND_LOW);
        assert_eq!(condition_color(0.0), CND_LOW);
    }

    #[test]
    fn compass_projection_wraps_and_clips() {
        // Heading north (0): N centered, E at right edge (90°), W at left edge (-90°), S clipped.
        assert_eq!(compass_fraction(0.0, 0.0, 90.0), Some(0.5));
        assert_eq!(compass_fraction(0.0, 45.0, 90.0), Some(0.75));
        assert_eq!(compass_fraction(0.0, 90.0, 90.0), Some(1.0));
        assert_eq!(compass_fraction(0.0, 270.0, 90.0), Some(0.0));
        assert_eq!(compass_fraction(0.0, 180.0, 90.0), None);
        // Wrapping across 360/0 seam.
        assert!((compass_fraction(350.0, 10.0, 90.0).unwrap() - (0.5 + 20.0 / 180.0)).abs() < 1e-5);
        assert!((compass_fraction(10.0, 350.0, 90.0).unwrap() - (0.5 - 20.0 / 180.0)).abs() < 1e-5);
        // Degenerate FOV returns None.
        assert_eq!(compass_fraction(0.0, 0.0, 0.0), None);
    }

    #[test]
    fn compass_markers_pin_quest_and_player_only() {
        // 256 strip units = 90° (1024 per 360°).
        assert!((compass_marker_fraction(Mark::Found, 0.0, 90.0).unwrap() - 0.5).abs() < 1e-5);
        assert_eq!(compass_marker_fraction(Mark::Found, 400.0, 90.0), None);
        assert_eq!(compass_marker_fraction(Mark::Actor, -400.0, 90.0), None);
        assert_eq!(compass_marker_fraction(Mark::Quest, 400.0, 90.0), Some(0.97));
        assert_eq!(compass_marker_fraction(Mark::Quest, -400.0, 90.0), Some(0.03));
        assert_eq!(compass_marker_fraction(Mark::Player, 500.0, 90.0), Some(0.97));
    }

    #[test]
    fn stealth_eye_distinguishes_hidden_and_detected_states() {
        let (h_iris, _, _, h_lbl) = stealth_eye_look(Sneak::Hidden);
        let (d_iris, _, _, d_lbl) = stealth_eye_look(Sneak::Detected);
        let (c_iris, _, _, c_lbl) = stealth_eye_look(Sneak::Caution);
        let (x_iris, _, _, x_lbl) = stealth_eye_look(Sneak::Danger);
        assert!(!h_iris && h_lbl == "HIDDEN");
        assert!(d_iris && d_lbl == "DETECTED");
        assert!(c_iris && c_lbl == "CAUTION");
        assert!(x_iris && x_lbl == "DANGER");
    }

    #[test]
    fn weapon_and_label_formatting_cover_oblivion_categories() {
        assert_eq!(WeaponGlyph::from_hints(Some("Iron Longsword"), Some("Blade"), None), WeaponGlyph::Blade);
        assert_eq!(WeaponGlyph::from_hints(Some("Steel Mace"), Some("Blunt"), None), WeaponGlyph::Blunt);
        assert_eq!(WeaponGlyph::from_hints(Some("Fine Steel Bow"), Some("Marksman"), None), WeaponGlyph::Bow);
        assert_eq!(WeaponGlyph::from_hints(Some("Staff of Fire"), None, None), WeaponGlyph::Staff);
        assert_eq!(WeaponGlyph::from_hints(None, None, None), WeaponGlyph::Fist);
        assert_eq!(compact_label("Iron Sword", 10), "Iron Sword");
        assert_eq!(compact_label("Daedric Longsword", 9), "Daedric .");
        assert_eq!(compact_label("   ", 9), "");
    }
}
