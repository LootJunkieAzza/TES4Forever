//! All 13 Oblivion interactive sub-menus backed by 100% real vanilla BSA DDS artwork
//! (Gate 1 — zero fake flat solid-color boxes, zero `unsafe`, zero `.unwrap()`/`.expect()`):
//!
//!  1. Container / Corpse Loot (`ref_05`, `ref_06`)
//!  2. Multi-Page Illustrated Book / Scroll Reader
//!  3. Dialogue (LIVE-hooked from `dialogue_menu.rs` via [`spawn_dialogue_parchment`])
//!  4. Persuasion Wheel (`PERS_FRAME`, `PERS_GLASS`, `PERS_ADMIRE_*`, `PERS_SELECTOR`, `PERS_BALL`)
//!  5. Barter / Haggle (`CONT_BG` + `HSCROLL_*` haggle slider + Buy/Sell tabs)
//!  6. Tumbler Lockpicking (LIVE-hooked from `lockpick.rs` via [`draw_lockpick`])
//!  7. Alchemy (`ALCHEMY_BG` 1024×1024)
//!  8. Winged-Gold Spellmaking & Enchanting Altars (`ref_14`, `ref_15`)
//!  9. Armor Repair & Recharge (`REPAIR_BG`, `RECHARGE_BG`)
//! 10. Sleep / Wait (`GEN_*` 9-slice + `HSCROLL_*` 1–24h slider)
//! 11. Level-Up (`LEVEL_UP_BG` + `LEVEL_UP_TRIM` + attribute icons + `+1..+5`)
//! 12. Chargen (real 13 Birthsigns + 21 Classes + Custom Class + Race/FaceGen)
//! 13. MessageBox / TextInput (`MSG_BG`, `MSG_FRAME_TOP/BOTTOM`, `BUTTON_SHORT_OFF/ON`)

use super::assets::{
    attribute_icon_path, birthsign_large_icon_path, class_small_icon_path, magic_effect_icon_path,
    normalize_icon_path, paths, spawn_bsa_bg_layer, spawn_bsa_image, OblivionBsaAssets,
};
use super::style::{
    body_text, spawn_rule, spawn_title, OblivionUiKit, BACKDROP_SCRIM, BADGE_TEXT, CRIMSON,
    FATIGUE_GREEN, INK_BODY, INK_DARK, INK_MUTED, MAGICKA_BLUE,
};
use crate::interface::font_units;
use bevy::image::CompressedImageFormatSupport;
use bevy::prelude::*;
use fnv_game::oblivion_magic::MagicSchool;
use fnv_game::oblivion_rpg::{attribute_multiplier, OblivionAttribute};
use fnv_game::oblivion_systems::{LockTier, PersuasionAction, PersuasionWheel};
use nvf_assets::GameData;

// =============================================================================
// Shared Real-BSA Lazy-Hydration Helpers (Zero Missing Textures, Zero Panic)
// =============================================================================

/// Deferred BSA texture request resolved at the end of the frame against `GameData`
/// and cached inside `OblivionBsaAssets`.
#[derive(Component, Clone, Debug)]
struct BsaImgSlot {
    path: String,
    tint: Color,
}

fn hydrate_bsa_img_slots(world: &mut World) {
    let mut query = world.query::<(Entity, &BsaImgSlot)>();
    let pending: Vec<(Entity, String, Color)> = query
        .iter(world)
        .map(|(e, s)| (e, s.path.clone(), s.tint))
        .collect();
    if pending.is_empty() {
        return;
    }
    if !world.contains_resource::<OblivionBsaAssets>() {
        world.init_resource::<OblivionBsaAssets>();
    }
    let mut resolved: Vec<(Entity, Option<Handle<Image>>, Color)> =
        Vec::with_capacity(pending.len());
    world.resource_scope(|world, mut bsa: Mut<OblivionBsaAssets>| {
        world.resource_scope(|world, mut images: Mut<Assets<Image>>| {
            let data = world.get_resource::<GameData>();
            let formats = world.get_resource::<CompressedImageFormatSupport>();
            for (entity, path, tint) in pending {
                let handle = bsa.get(&path, data, &mut images, formats);
                resolved.push((entity, handle, tint));
            }
        });
    });
    for (entity, handle, tint) in resolved {
        if let Ok(mut ec) = world.get_entity_mut(entity) {
            ec.remove::<BsaImgSlot>();
            if let Some(h) = handle {
                ec.insert(ImageNode {
                    color: tint,
                    image_mode: NodeImageMode::Stretch,
                    ..ImageNode::new(h)
                });
            }
        }
    }
}

/// Spawn a full-bleed real BSA background layer (`ImageNode` immediately if cached,
/// otherwise queued for same-frame hydration via `GameData`).
pub(crate) fn spawn_bsa_bg_or_load(
    p: &mut ChildSpawnerCommands,
    bsa: &OblivionBsaAssets,
    path: &str,
    tint: Color,
) {
    if let Some(h) = bsa.peek(path) {
        spawn_bsa_bg_layer(p, h, tint);
    } else {
        queue_bsa_bg(p, path, tint);
    }
}

/// Spawn a sized real BSA image (`ImageNode` immediately if cached, otherwise queued
/// for same-frame hydration via `GameData`).
pub(crate) fn spawn_bsa_img_or_load(
    p: &mut ChildSpawnerCommands,
    bsa: &OblivionBsaAssets,
    path: &str,
    width: Val,
    height: Val,
    tint: Color,
) {
    if let Some(h) = bsa.peek(path) {
        spawn_bsa_image(p, h, width, height, tint);
    } else {
        queue_bsa_img(p, path, width, height, tint);
    }
}

/// Queue a full-bleed real BSA background texture without requiring `&OblivionBsaAssets`.
fn queue_bsa_bg(p: &mut ChildSpawnerCommands, path: &str, tint: Color) {
    p.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        BsaImgSlot {
            path: path.to_string(),
            tint,
        },
        Pickable::IGNORE,
    ));
    p.commands().queue(hydrate_bsa_img_slots);
}

/// Queue a sized real BSA image without requiring `&OblivionBsaAssets`.
fn queue_bsa_img(p: &mut ChildSpawnerCommands, path: &str, width: Val, height: Val, tint: Color) {
    p.spawn((
        Node {
            width,
            height,
            flex_shrink: 0.0,
            ..default()
        },
        BsaImgSlot {
            path: path.to_string(),
            tint,
        },
        Pickable::IGNORE,
    ));
    p.commands().queue(hydrate_bsa_img_slots);
}

/// Spawn a real BSA 9-slice generic ornamental frame using cached or lazy-loaded textures.
fn spawn_gen_nine_slice<F>(
    p: &mut ChildSpawnerCommands,
    bsa: Option<&OblivionBsaAssets>,
    width: Val,
    height: Val,
    border_px: f32,
    center_tint: Color,
    content: F,
) where
    F: FnOnce(&mut ChildSpawnerCommands),
{
    let bg = |parent: &mut ChildSpawnerCommands, path: &str, tint: Color| {
        if let Some(cache) = bsa {
            spawn_bsa_bg_or_load(parent, cache, path, tint);
        } else {
            queue_bsa_bg(parent, path, tint);
        }
    };
    p.spawn(Node {
        width,
        height,
        position_type: PositionType::Relative,
        flex_direction: FlexDirection::Column,
        padding: UiRect::all(Val::Px(border_px)),
        overflow: Overflow::clip(),
        ..default()
    })
    .with_children(|root| {
        bg(root, paths::GEN_CENTER, center_tint);
        // Horizontal edges
        root.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(border_px),
                right: Val::Px(border_px),
                top: Val::Px(0.0),
                height: Val::Px(border_px),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|e| bg(e, paths::GEN_EDGE_TOP, Color::WHITE));
        root.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(border_px),
                right: Val::Px(border_px),
                bottom: Val::Px(0.0),
                height: Val::Px(border_px),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|e| bg(e, paths::GEN_EDGE_BOTTOM, Color::WHITE));
        // Vertical edges
        root.spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(border_px),
                bottom: Val::Px(border_px),
                left: Val::Px(0.0),
                width: Val::Px(border_px),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|e| bg(e, paths::GEN_EDGE_LEFT, Color::WHITE));
        root.spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(border_px),
                bottom: Val::Px(border_px),
                right: Val::Px(0.0),
                width: Val::Px(border_px),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|e| bg(e, paths::GEN_EDGE_RIGHT, Color::WHITE));
        // Corners
        for (path, l, r, t, b) in [
            (paths::GEN_TL, Val::Px(0.0), Val::Auto, Val::Px(0.0), Val::Auto),
            (paths::GEN_TR, Val::Auto, Val::Px(0.0), Val::Px(0.0), Val::Auto),
            (paths::GEN_BL, Val::Px(0.0), Val::Auto, Val::Auto, Val::Px(0.0)),
            (paths::GEN_BR, Val::Auto, Val::Px(0.0), Val::Auto, Val::Px(0.0)),
        ] {
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: l,
                    right: r,
                    top: t,
                    bottom: b,
                    width: Val::Px(border_px),
                    height: Val::Px(border_px),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|c| bg(c, path, Color::WHITE));
        }
        content(root);
    });
}

/// Spawn a real BSA Oblivion parchment button (`BUTTON_SHORT/LONG_OFF/ON` or `CONT_BTN_*`).
fn spawn_real_button(
    p: &mut ChildSpawnerCommands,
    bsa: Option<&OblivionBsaAssets>,
    tex_path: &str,
    label: &str,
    width_px: f32,
    height_px: f32,
    text_color: Color,
) {
    p.spawn((
        Node {
            width: Val::Px(width_px),
            height: Val::Px(height_px),
            position_type: PositionType::Relative,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            flex_shrink: 0.0,
            ..default()
        },
        Pickable::default(),
    ))
    .with_children(|btn| {
        if let Some(cache) = bsa {
            spawn_bsa_bg_or_load(btn, cache, tex_path, Color::WHITE);
        } else {
            queue_bsa_bg(btn, tex_path, Color::WHITE);
        }
        btn.spawn((
            Text::new(label),
            TextFont {
                font_size: font_units(14.0),
                ..default()
            },
            TextColor(text_color),
        ));
    });
}

/// Spawn an authentic gold horizontal slider (`HSCROLL_LEFT` + `HSCROLL_LINE` + `HSCROLL_MARKER`
/// + `HSCROLL_RIGHT`) matching `ref_15.jpg`.
fn spawn_bsa_hscroll(
    p: &mut ChildSpawnerCommands,
    bsa: Option<&OblivionBsaAssets>,
    frac: f32,
    height_px: f32,
) {
    let clamped = if frac.is_finite() {
        frac.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let img = |parent: &mut ChildSpawnerCommands, path: &str, w: Val, h: Val| {
        if let Some(cache) = bsa {
            spawn_bsa_img_or_load(parent, cache, path, w, h, Color::WHITE);
        } else {
            queue_bsa_img(parent, path, w, h, Color::WHITE);
        }
    };
    let bg = |parent: &mut ChildSpawnerCommands, path: &str| {
        if let Some(cache) = bsa {
            spawn_bsa_bg_or_load(parent, cache, path, Color::WHITE);
        } else {
            queue_bsa_bg(parent, path, Color::WHITE);
        }
    };
    p.spawn(Node {
        width: Val::Percent(100.0),
        height: Val::Px(height_px),
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        ..default()
    })
    .with_children(|row| {
        img(row, paths::HSCROLL_LEFT, Val::Px(height_px * 0.8), Val::Px(height_px * 0.8));
        row.spawn(Node {
            flex_grow: 1.0,
            height: Val::Px(height_px),
            position_type: PositionType::Relative,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|track| {
            track
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(0.0),
                        right: Val::Px(0.0),
                        top: Val::Percent(34.0),
                        height: Val::Px(6.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|line| bg(line, paths::HSCROLL_LINE));
            track
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent((clamped * 92.0).clamp(0.0, 92.0)),
                        top: Val::Px(0.0),
                        width: Val::Px(height_px * 0.9),
                        height: Val::Px(height_px),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|knob| bg(knob, paths::HSCROLL_MARKER));
        });
        img(row, paths::HSCROLL_RIGHT, Val::Px(height_px * 0.8), Val::Px(height_px * 0.8));
    });
}

/// Spawn a real BSA ribbon meter (`RIBBON_EMPTY_1` + clipped `RIBBON_FULL_*`).
fn spawn_real_ribbon(
    p: &mut ChildSpawnerCommands,
    bsa: Option<&OblivionBsaAssets>,
    full_path: &str,
    frac: f32,
    height_px: f32,
) {
    let clamped = if frac.is_finite() {
        frac.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let bg = |parent: &mut ChildSpawnerCommands, path: &str| {
        if let Some(cache) = bsa {
            spawn_bsa_bg_or_load(parent, cache, path, Color::WHITE);
        } else {
            queue_bsa_bg(parent, path, Color::WHITE);
        }
    };
    p.spawn(Node {
        width: Val::Percent(100.0),
        height: Val::Px(height_px),
        position_type: PositionType::Relative,
        overflow: Overflow::clip(),
        ..default()
    })
    .with_children(|track| {
        bg(track, paths::RIBBON_EMPTY_1);
        track
            .spawn(Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(clamped * 100.0),
                height: Val::Percent(100.0),
                overflow: Overflow::clip(),
                ..default()
            })
            .with_children(|fill| bg(fill, full_path));
    });
}

/// Spawn a section header banner (`INV_HEADER_*`) with ornamental title.
fn spawn_section_header(
    p: &mut ChildSpawnerCommands,
    bsa: &OblivionBsaAssets,
    header_path: &str,
    label: &str,
) {
    p.spawn(Node {
        width: Val::Percent(100.0),
        height: Val::Px(26.0),
        position_type: PositionType::Relative,
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        padding: UiRect::axes(Val::Px(10.0), Val::Px(0.0)),
        ..default()
    })
    .with_children(|hdr| {
        spawn_bsa_bg_or_load(hdr, bsa, header_path, Color::WHITE.with_alpha(0.75));
        hdr.spawn(body_text(label, 14.0, MAGICKA_BLUE));
        hdr.spawn(Node {
            column_gap: Val::Px(14.0),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|cols| {
            spawn_bsa_img_or_load(cols, bsa, paths::INV_SMALL_VALUE, Val::Px(16.0), Val::Px(16.0), Color::WHITE);
            spawn_bsa_img_or_load(cols, bsa, paths::INV_SMALL_WEIGHT, Val::Px(16.0), Val::Px(16.0), Color::WHITE);
            spawn_bsa_img_or_load(cols, bsa, paths::INV_SMALL_DAMAGE, Val::Px(16.0), Val::Px(16.0), Color::WHITE);
            spawn_bsa_img_or_load(cols, bsa, paths::INV_SMALL_HEALTH, Val::Px(16.0), Val::Px(16.0), Color::WHITE);
        });
    });
}

// =============================================================================
// 1. Container / Corpse Loot (`ref_05`, `ref_06`)
// =============================================================================

/// Category header classification for Container / Barter lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContainerSection {
    Weapons,
    Armor,
    Alchemy,
    #[default]
    Misc,
}

impl ContainerSection {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Weapons => "Weapons",
            Self::Armor => "Apparel",
            Self::Alchemy => "Alchemy",
            Self::Misc => "Misc",
        }
    }

    pub const fn header_path(self) -> &'static str {
        match self {
            Self::Weapons => paths::INV_HEADER_WEAPON,
            Self::Armor => paths::INV_HEADER_ARMOR,
            Self::Alchemy => paths::INV_HEADER_ALCHEMY,
            Self::Misc => paths::INV_HEADER_MISC,
        }
    }

    pub const fn fallback_icon(self) -> &'static str {
        match self {
            Self::Weapons => paths::DEFAULT_WEAPON_ICON,
            Self::Armor => paths::DEFAULT_ARMOR_ICON,
            Self::Alchemy => paths::DEFAULT_POTION_ICON,
            Self::Misc => paths::DEFAULT_CLUTTER_ICON,
        }
    }
}

/// One lootable / barterable item row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContainerItemRow {
    pub name: String,
    pub count: u32,
    pub value: i32,
    pub weight: f32,
    pub power: Option<i32>,
    pub condition: Option<u32>,
    pub section: ContainerSection,
    pub icon_raw: Option<String>,
}

/// View model for Container / Corpse Loot (`ref_05`, `ref_06`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContainerMenuView {
    pub title: String,
    pub showing_container: bool,
    pub player_gold: u32,
    pub carry_weight: f32,
    pub max_weight: f32,
    pub selected: usize,
    pub items: Vec<ContainerItemRow>,
}

/// Authentic Oblivion Container / Corpse Loot menu (`ref_05`, `ref_06`).
pub fn spawn_container_menu_bsa(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: &OblivionBsaAssets,
    view: &ContainerMenuView,
) {
    p.spawn(Node {
        width: Val::Px(500.0),
        height: Val::Px(640.0),
        position_type: PositionType::Relative,
        flex_direction: FlexDirection::Column,
        padding: UiRect::all(Val::Px(24.0)),
        row_gap: Val::Px(8.0),
        overflow: Overflow::clip(),
        ..default()
    })
    .with_children(|root| {
        spawn_bsa_bg_or_load(root, bsa, paths::CONT_BG, Color::WHITE);
        // Inner parchment sheet (`CONT_BOX_BG_1`).
        root.spawn(Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            min_height: Val::Px(0.0),
            position_type: PositionType::Relative,
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(Val::Px(14.0)),
            row_gap: Val::Px(6.0),
            overflow: Overflow::clip(),
            ..default()
        })
        .with_children(|sheet| {
            spawn_bsa_bg_or_load(sheet, bsa, paths::CONT_BOX_BG_1, Color::WHITE);
            sheet
                .spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|hdr| {
                    spawn_title(hdr, kit, &view.title, 20.0, INK_DARK);
                    hdr.spawn(body_text(
                        if view.showing_container { "Container" } else { "Inventory" },
                        12.5,
                        INK_MUTED,
                    ));
                });

            // Item rows grouped by section header (`INV_HEADER_*`).
            let mut last_sec: Option<ContainerSection> = None;
            sheet
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(3.0),
                    overflow: Overflow::clip(),
                    ..default()
                })
                .with_children(|list| {
                    for (idx, item) in view.items.iter().enumerate().take(9) {
                        if last_sec != Some(item.section) {
                            last_sec = Some(item.section);
                            spawn_section_header(list, bsa, item.section.header_path(), item.section.label());
                        }
                        let is_sel = idx == view.selected;
                        let icon_path = item
                            .icon_raw
                            .as_deref()
                            .map(normalize_icon_path)
                            .unwrap_or_else(|| item.section.fallback_icon().to_string());
                        list.spawn(Node {
                            width: Val::Percent(100.0),
                            min_height: Val::Px(38.0),
                            position_type: PositionType::Relative,
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::SpaceBetween,
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(3.0)),
                            column_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|row| {
                            if is_sel {
                                spawn_bsa_bg_or_load(row, bsa, paths::CONT_SELECT_FRAME, Color::WHITE);
                            }
                            row.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(8.0),
                                flex_grow: 1.0,
                                ..default()
                            })
                            .with_children(|left| {
                                spawn_bsa_img_or_load(
                                    left,
                                    bsa,
                                    &icon_path,
                                    Val::Px(28.0),
                                    Val::Px(28.0),
                                    Color::WHITE,
                                );
                                let label = if item.count > 1 {
                                    format!("{} ({})", item.name, item.count)
                                } else {
                                    item.name.clone()
                                };
                                left.spawn(body_text(label, 14.0, INK_DARK));
                            });
                            row.spawn(Node {
                                column_gap: Val::Px(14.0),
                                align_items: AlignItems::Center,
                                ..default()
                            })
                            .with_children(|nums| {
                                nums.spawn(body_text(format!("{}", item.value), 13.0, INK_BODY));
                                nums.spawn(body_text(format!("{:.0}", item.weight), 13.0, INK_BODY));
                                nums.spawn(body_text(
                                    item.power.map_or_else(String::new, |v| format!("{v}")),
                                    13.0,
                                    INK_BODY,
                                ));
                                nums.spawn(body_text(
                                    item.condition.map_or_else(String::new, |v| format!("{v}")),
                                    13.0,
                                    INK_BODY,
                                ));
                            });
                        });
                    }
                });

            // Footer: Gold & Weight (`ref_05`).
            sheet
                .spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|foot| {
                    foot.spawn(Node {
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(4.0),
                        ..default()
                    })
                    .with_children(|g| {
                        spawn_bsa_img_or_load(g, bsa, paths::INV_SMALL_VALUE, Val::Px(18.0), Val::Px(18.0), Color::WHITE);
                        g.spawn(body_text(format!("{}", view.player_gold), 14.0, INK_DARK));
                    });
                    foot.spawn(Node {
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(4.0),
                        ..default()
                    })
                    .with_children(|w| {
                        spawn_bsa_img_or_load(w, bsa, paths::INV_SMALL_WEIGHT, Val::Px(18.0), Val::Px(18.0), Color::WHITE);
                        w.spawn(body_text(
                            format!("{:.0}/{:.0}", view.carry_weight, view.max_weight),
                            14.0,
                            INK_DARK,
                        ));
                    });
                });
        });

        // Bottom control bar: `Take All` + Inventory/Container toggle icons + `Exit` (`ref_05`, `ref_06`).
        root.spawn(Node {
            width: Val::Percent(100.0),
            height: Val::Px(44.0),
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|bar| {
            spawn_real_button(bar, Some(bsa), paths::CONT_BTN_SHORT_OFF, "Take All", 112.0, 34.0, INK_DARK);
            bar.spawn(Node {
                column_gap: Val::Px(10.0),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|mid| {
                spawn_bsa_img_or_load(
                    mid,
                    bsa,
                    if view.showing_container {
                        paths::CONT_ICON_INV_OFF
                    } else {
                        paths::CONT_ICON_INV_ON
                    },
                    Val::Px(38.0),
                    Val::Px(38.0),
                    Color::WHITE,
                );
                spawn_bsa_img_or_load(
                    mid,
                    bsa,
                    if view.showing_container {
                        paths::CONT_ICON_CONT_ON
                    } else {
                        paths::CONT_ICON_CONT_OFF
                    },
                    Val::Px(38.0),
                    Val::Px(38.0),
                    Color::WHITE,
                );
            });
            spawn_real_button(bar, Some(bsa), paths::CONT_BTN_SHORT_OFF, "Exit", 96.0, 34.0, INK_DARK);
        });
    });
}

// =============================================================================
// 2. Multi-Page Illustrated Book / Scroll Reader
// =============================================================================

/// View model for Oblivion Books (`BOOK_BG` 2048×1024) and Scrolls (`SCROLL_BG` + `SCROLL_ROLL`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BookReaderView {
    pub title: String,
    pub is_scroll: bool,
    pub pages: Vec<String>,
    pub current_page: usize,
}

pub fn spawn_book_reader_bsa(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: &OblivionBsaAssets,
    view: &BookReaderView,
) {
    if view.is_scroll {
        p.spawn(Node {
            width: Val::Px(640.0),
            height: Val::Px(700.0),
            position_type: PositionType::Relative,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|scroll| {
            scroll
                .spawn((
                    Node {
                        width: Val::Percent(100.0),
                        height: Val::Px(54.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|r| spawn_bsa_bg_or_load(r, bsa, paths::SCROLL_ROLL, Color::WHITE));
            scroll
                .spawn(Node {
                    width: Val::Percent(92.0),
                    flex_grow: 1.0,
                    position_type: PositionType::Relative,
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::axes(Val::Px(46.0), Val::Px(28.0)),
                    row_gap: Val::Px(10.0),
                    overflow: Overflow::clip(),
                    ..default()
                })
                .with_children(|body| {
                    spawn_bsa_bg_or_load(body, bsa, paths::SCROLL_BG, Color::WHITE);
                    spawn_title(body, kit, &view.title, 24.0, INK_DARK);
                    spawn_rule(body);
                    let txt = view.pages.get(view.current_page).map_or("", String::as_str);
                    body.spawn(body_text(txt, 15.5, INK_BODY));
                    body.spawn(Node {
                        flex_grow: 1.0,
                        ..default()
                    });
                    body.spawn(Node {
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::Center,
                        ..default()
                    })
                    .with_children(|foot| {
                        spawn_real_button(foot, Some(bsa), paths::BUTTON_SHORT_OFF, "Close", 104.0, 34.0, INK_DARK);
                    });
                });
            scroll
                .spawn((
                    Node {
                        width: Val::Percent(100.0),
                        height: Val::Px(54.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|r| spawn_bsa_bg_or_load(r, bsa, paths::SCROLL_ROLL, Color::WHITE));
        });
    } else {
        // Two-page open illustrated book (`BOOK_BG` 2048×1024 + `BOOK_MARK`).
        p.spawn(Node {
            width: Val::Px(960.0),
            height: Val::Px(540.0),
            position_type: PositionType::Relative,
            flex_direction: FlexDirection::Column,
            padding: UiRect::new(Val::Px(74.0), Val::Px(74.0), Val::Px(46.0), Val::Px(34.0)),
            row_gap: Val::Px(12.0),
            overflow: Overflow::clip(),
            ..default()
        })
        .with_children(|book| {
            spawn_bsa_bg_or_load(book, bsa, paths::BOOK_BG, Color::WHITE);
            // Silk ribbon bookmark down center spine (`BOOK_MARK`).
            book.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(48.8),
                    top: Val::Px(12.0),
                    width: Val::Px(26.0),
                    height: Val::Percent(88.0),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|bm| spawn_bsa_bg_or_load(bm, bsa, paths::BOOK_MARK, Color::WHITE));

            let left_idx = view.current_page;
            let right_idx = left_idx + 1;
            book.spawn(Node {
                width: Val::Percent(100.0),
                flex_grow: 1.0,
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(78.0),
                overflow: Overflow::clip(),
                ..default()
            })
            .with_children(|spread| {
                spread
                    .spawn(Node {
                        width: Val::Percent(46.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(8.0),
                        ..default()
                    })
                    .with_children(|lp| {
                        if left_idx == 0 {
                            spawn_title(lp, kit, &view.title, 22.0, INK_DARK);
                        }
                        let txt = view.pages.get(left_idx).map_or("", String::as_str);
                        lp.spawn(body_text(txt, 14.5, INK_BODY));
                    });
                spread
                    .spawn(Node {
                        width: Val::Percent(46.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(8.0),
                        ..default()
                    })
                    .with_children(|rp| {
                        let txt = view.pages.get(right_idx).map_or("", String::as_str);
                        rp.spawn(body_text(txt, 14.5, INK_BODY));
                    });
            });

            book.spawn(Node {
                width: Val::Percent(100.0),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|nav| {
                nav.spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(6.0),
                    ..default()
                })
                .with_children(|prev| {
                    spawn_bsa_img_or_load(prev, bsa, paths::ARROW_LEFT, Val::Px(22.0), Val::Px(16.0), Color::WHITE);
                    spawn_real_button(prev, Some(bsa), paths::BUTTON_SHORT_OFF, "Prev", 82.0, 30.0, INK_DARK);
                });
                spawn_real_button(nav, Some(bsa), paths::BUTTON_SHORT_OFF, "Close", 96.0, 30.0, INK_DARK);
                nav.spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(6.0),
                    ..default()
                })
                .with_children(|next| {
                    spawn_real_button(next, Some(bsa), paths::BUTTON_SHORT_OFF, "Next", 82.0, 30.0, INK_DARK);
                    spawn_bsa_img_or_load(next, bsa, paths::ARROW_RIGHT, Val::Px(22.0), Val::Px(16.0), Color::WHITE);
                });
            });
        });
    }
}

// =============================================================================
// 3. Oblivion Dialog (LIVE-hooked into `dialogue_menu.rs`)
// =============================================================================

/// Marker component for the live Oblivion parchment dialogue root.
#[derive(Component)]
pub struct OblivionDialogueRoot;

/// Service icon actions along the bottom bar of Oblivion's Dialogue menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OblivionServiceKind {
    Persuade,
    Barter,
    SpellMerchant,
    Recharge,
    Repair,
    Train,
    Goodbye,
}

/// Live NPC dialogue service availability (derived from TES4 `NPC_.AIDT.services`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OblivionDialogServices {
    pub actor: fnv_sim::FormId,
    pub offers_persuade: bool,
    pub offers_barter: bool,
    pub offers_spells: bool,
    pub offers_recharge: bool,
    pub offers_repair: bool,
    pub offers_training: bool,
}

impl Default for OblivionDialogServices {
    fn default() -> Self {
        Self {
            actor: fnv_sim::FormId(0),
            offers_persuade: false,
            offers_barter: false,
            offers_spells: false,
            offers_recharge: false,
            offers_repair: false,
            offers_training: false,
        }
    }
}

impl OblivionDialogServices {
    /// TES4 `AIDT` service bit for Spell Merchant (`0x0000_8000`).
    pub const TES4_SPELLS: u32 = 1 << 15;
    /// Combined buy/sell item category bits in TES4 `AIDT.services`.
    pub const TES4_BARTER_MASK: u32 = 0x0000_3FFF;

    /// Compute live service availability from an NPC's `AIDT.services` mask and record kind.
    pub fn from_mask(actor: fnv_sim::FormId, mask: u32, is_npc: bool) -> Self {
        Self {
            actor,
            offers_persuade: is_npc,
            offers_barter: (mask & Self::TES4_BARTER_MASK) != 0,
            offers_spells: (mask & Self::TES4_SPELLS) != 0,
            offers_recharge: (mask & fnv_game::services::RECHARGE) != 0,
            offers_repair: (mask & fnv_game::services::REPAIR) != 0,
            offers_training: (mask & fnv_game::services::TRAINING) != 0,
        }
    }

    pub const fn offers(&self, kind: OblivionServiceKind) -> bool {
        match kind {
            OblivionServiceKind::Persuade => self.offers_persuade,
            OblivionServiceKind::Barter => self.offers_barter,
            OblivionServiceKind::SpellMerchant => self.offers_spells,
            OblivionServiceKind::Recharge => self.offers_recharge,
            OblivionServiceKind::Repair => self.offers_repair,
            OblivionServiceKind::Train => self.offers_training,
            OblivionServiceKind::Goodbye => true,
        }
    }

    pub const fn bitmask(&self) -> u8 {
        (self.offers_persuade as u8)
            | ((self.offers_barter as u8) << 1)
            | ((self.offers_spells as u8) << 2)
            | ((self.offers_recharge as u8) << 3)
            | ((self.offers_repair as u8) << 4)
            | ((self.offers_training as u8) << 5)
    }
}

/// Clickable button component on each Oblivion dialogue service icon & Goodbye button.
#[derive(Component, Clone, Copy, Debug)]
pub struct OblivionDialogServiceButton {
    pub kind: OblivionServiceKind,
    pub actor: fnv_sim::FormId,
    pub enabled: bool,
}

/// Pure view model for Oblivion dialog service icons and disposition header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OblivionDialogView {
    pub speaker: String,
    pub disposition: u8,
    pub subtitle: Option<String>,
    pub topics: Vec<(String, bool)>,
    pub selected: usize,
    pub offers_barter: bool,
    pub offers_persuade: bool,
    pub offers_training: bool,
    pub offers_repair: bool,
}

/// Spawn the live Oblivion dialogue UI directly from `dialogue_menu.rs` (exact public
/// signature preserved!). Uses real BSA 9-slice parchment, all 6 service icons + Goodbye
/// (+ `_HIT` active/hover variants), `DLG_SEL_FULL` selection banner, and Disposition ribbon
/// (`RIBBON_EMPTY_1` + `RIBBON_FULL_GREEN`). Keeps the subtle lower-left framing so the NPC's
/// face stays zoomed & visible above!
#[allow(clippy::too_many_arguments)]
pub fn spawn_dialogue_parchment(
    commands: &mut Commands,
    kit: &OblivionUiKit,
    view: &crate::dialogue_menu::MenuView,
    selected: usize,
    list_id: Option<&crate::dialogue::ListId>,
    disposition: u8,
) {
    let default_services = OblivionDialogServices {
        actor: fnv_sim::FormId(0),
        offers_persuade: true,
        ..Default::default()
    };
    spawn_dialogue_parchment_services_bsa(
        commands,
        kit,
        None,
        view,
        selected,
        list_id,
        disposition,
        default_services,
    );
}

/// Live Oblivion dialogue spawner with preloaded `OblivionBsaAssets` and real NPC
/// `AIDT.services` flags wiring all 6 service icons + Goodbye as clickable buttons.
#[allow(clippy::too_many_arguments)]
pub fn spawn_dialogue_parchment_services_bsa(
    commands: &mut Commands,
    kit: &OblivionUiKit,
    bsa: Option<&OblivionBsaAssets>,
    view: &crate::dialogue_menu::MenuView,
    selected: usize,
    list_id: Option<&crate::dialogue::ListId>,
    disposition: u8,
    services: OblivionDialogServices,
) {
    commands
        .spawn((
            OblivionDialogueRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::FlexEnd,
                justify_content: JustifyContent::FlexStart,
                padding: UiRect::new(Val::Px(34.0), Val::Px(34.0), Val::Px(24.0), Val::Px(24.0)),
                ..default()
            },
            GlobalZIndex(92),
            Pickable::IGNORE,
            Name::new("Oblivion real-BSA dialogue"),
        ))
        .with_children(|root| {
            spawn_dialogue_parchment_inner(
                root,
                kit,
                bsa,
                view,
                selected,
                list_id,
                disposition,
                services,
            );
        });
}

/// Direct real-BSA dialogue builder when caller holds `&OblivionBsaAssets`.
#[allow(clippy::too_many_arguments)]
pub fn spawn_dialogue_parchment_bsa(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: &OblivionBsaAssets,
    view: &crate::dialogue_menu::MenuView,
    selected: usize,
    list_id: Option<&crate::dialogue::ListId>,
    disposition: u8,
) {
    let default_services = OblivionDialogServices {
        actor: fnv_sim::FormId(0),
        offers_persuade: true,
        ..Default::default()
    };
    spawn_dialogue_parchment_inner(
        p,
        kit,
        Some(bsa),
        view,
        selected,
        list_id,
        disposition,
        default_services,
    );
}

#[allow(clippy::too_many_arguments)]
fn spawn_dialogue_parchment_inner(
    root: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: Option<&OblivionBsaAssets>,
    view: &crate::dialogue_menu::MenuView,
    selected: usize,
    list_id: Option<&crate::dialogue::ListId>,
    disposition: u8,
    services: OblivionDialogServices,
) {
    let img_tinted = |parent: &mut ChildSpawnerCommands, path: &str, w: Val, h: Val, tint: Color| {
        if let Some(cache) = bsa {
            spawn_bsa_img_or_load(parent, cache, path, w, h, tint);
        } else {
            queue_bsa_img(parent, path, w, h, tint);
        }
    };
    let bg = |parent: &mut ChildSpawnerCommands, path: &str, tint: Color| {
        if let Some(cache) = bsa {
            spawn_bsa_bg_or_load(parent, cache, path, tint);
        } else {
            queue_bsa_bg(parent, path, tint);
        }
    };

    // Subtle bottom-left dialogue frame leaving the NPC's face zoomed & unobstructed above/center.
    spawn_gen_nine_slice(
        root,
        bsa,
        Val::Percent(58.0),
        Val::Auto,
        18.0,
        Color::srgba(1.0, 1.0, 1.0, 0.94),
        |card| {
            card.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                ..default()
            })
            .with_children(|inner| {
                // Speaker header + Disposition green ribbon (`RIBBON_EMPTY_1` + `RIBBON_FULL_GREEN`).
                inner
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(12.0),
                        ..default()
                    })
                    .with_children(|hdr| {
                        spawn_title(hdr, kit, &view.speaker, 21.0, INK_DARK);
                        hdr.spawn(Node {
                            width: Val::Px(150.0),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(6.0),
                            ..default()
                        })
                        .with_children(|disp| {
                            disp.spawn(body_text(format!("{disposition}"), 13.0, INK_DARK));
                            disp.spawn(Node {
                                flex_grow: 1.0,
                                height: Val::Px(14.0),
                                ..default()
                            })
                            .with_children(|bar| {
                                spawn_real_ribbon(
                                    bar,
                                    bsa,
                                    paths::RIBBON_FULL_GREEN,
                                    f32::from(disposition) / 100.0,
                                    14.0,
                                );
                            });
                        });
                    });

                spawn_rule(inner);

                if let Some(line) = &view.line {
                    inner.spawn(body_text(line, 15.0, INK_BODY));
                }

                if !view.choices.is_empty() {
                    inner
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(2.0),
                            ..default()
                        })
                        .with_children(|list| {
                            let start = selected.saturating_sub(4);
                            for (idx, row) in view.choices.iter().enumerate().skip(start).take(6) {
                                let is_sel = idx == selected;
                                list.spawn((
                                    crate::ui_pointer::Button,
                                    crate::dialogue::ChoiceButton(idx, list_id.cloned()),
                                    Node {
                                        width: Val::Percent(100.0),
                                        position_type: PositionType::Relative,
                                        padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                                        ..default()
                                    },
                                ))
                                .with_children(|c| {
                                    if is_sel {
                                        bg(c, paths::DLG_SEL_FULL, Color::WHITE.with_alpha(0.9));
                                    }
                                    let color = if row.short {
                                        CRIMSON
                                    } else if row.darkened {
                                        INK_MUTED
                                    } else {
                                        INK_DARK
                                    };
                                    c.spawn(body_text(&row.label, 14.0, color));
                                });
                            }
                        });
                }

                // Bottom row: all 6 real clickable Oblivion dialogue service icons + Goodbye (`_HIT` when offered).
                inner
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        padding: UiRect::top(Val::Px(4.0)),
                        ..default()
                    })
                    .with_children(|bar| {
                        bar.spawn(Node {
                            column_gap: Val::Px(8.0),
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|svcs| {
                            for (kind, normal, hit) in [
                                (OblivionServiceKind::Persuade, paths::DLG_PERSUASION, paths::DLG_PERSUASION_HIT),
                                (OblivionServiceKind::Barter, paths::DLG_BARTER, paths::DLG_BARTER_HIT),
                                (OblivionServiceKind::SpellMerchant, paths::DLG_SPELL_BARTER, paths::DLG_SPELL_BARTER_HIT),
                                (OblivionServiceKind::Recharge, paths::DLG_RECHARGING, paths::DLG_RECHARGING_HIT),
                                (OblivionServiceKind::Repair, paths::DLG_REPAIRING, paths::DLG_REPAIRING_HIT),
                                (OblivionServiceKind::Train, paths::DLG_TRAINING, paths::DLG_TRAINING_HIT),
                            ] {
                                let offered = services.offers(kind);
                                let tex = if offered { hit } else { normal };
                                let tint = if offered {
                                    Color::WHITE
                                } else {
                                    Color::srgba(0.65, 0.62, 0.56, 0.42)
                                };
                                svcs.spawn((
                                    Node {
                                        width: Val::Px(34.0),
                                        height: Val::Px(34.0),
                                        align_items: AlignItems::Center,
                                        justify_content: JustifyContent::Center,
                                        ..default()
                                    },
                                    OblivionDialogServiceButton {
                                        kind,
                                        actor: services.actor,
                                        enabled: offered,
                                    },
                                    Pickable::default(),
                                ))
                                .with_children(|b| {
                                    img_tinted(b, tex, Val::Px(32.0), Val::Px(32.0), tint);
                                });
                            }
                        });
                        bar.spawn((
                            Node {
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(6.0),
                                padding: UiRect::axes(Val::Px(4.0), Val::Px(2.0)),
                                ..default()
                            },
                            OblivionDialogServiceButton {
                                kind: OblivionServiceKind::Goodbye,
                                actor: services.actor,
                                enabled: true,
                            },
                            Pickable::default(),
                        ))
                        .with_children(|bye| {
                            if view.goodbye {
                                bye.spawn(body_text("[Tab]", 12.0, INK_MUTED));
                            }
                            img_tinted(
                                bye,
                                if view.goodbye {
                                    paths::DLG_GOODBYE_HIT
                                } else {
                                    paths::DLG_GOODBYE
                                },
                                Val::Px(32.0),
                                Val::Px(32.0),
                                Color::WHITE,
                            );
                        });
                    });
            });
        },
    );
}

// =============================================================================
// 4. Persuasion Wheel (`PERS_FRAME`, `PERS_GLASS`, `PERS_ADMIRE_*`, `PERS_SELECTOR`, `PERS_BALL`)
// =============================================================================

/// Pure UI state model for the 4-wedge Oblivion Persuasion Wheel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersuasionWheelView {
    pub npc_name: String,
    pub disposition: u8,
    pub wedges: [(PersuasionAction, u8); 4],
    pub selected: Option<PersuasionAction>,
}

impl PersuasionWheelView {
    pub fn from_wheel(
        npc_name: impl Into<String>,
        wheel: &PersuasionWheel,
        selected: Option<PersuasionAction>,
    ) -> Self {
        Self {
            npc_name: npc_name.into(),
            disposition: wheel.disposition,
            wedges: [
                (PersuasionAction::Admire, wheel.wedge_size(PersuasionAction::Admire)),
                (PersuasionAction::Boast, wheel.wedge_size(PersuasionAction::Boast)),
                (PersuasionAction::Joke, wheel.wedge_size(PersuasionAction::Joke)),
                (PersuasionAction::Coerce, wheel.wedge_size(PersuasionAction::Coerce)),
            ],
            selected,
        }
    }

    pub const fn action_label(action: PersuasionAction) -> &'static str {
        match action {
            PersuasionAction::Admire => "Admire",
            PersuasionAction::Boast => "Boast",
            PersuasionAction::Joke => "Joke",
            PersuasionAction::Coerce => "Coerce",
        }
    }
}

fn admire_texture_for_size(size: u8) -> &'static str {
    match size {
        0..=1 => paths::PERS_ADMIRE_25,
        2 => paths::PERS_ADMIRE_50,
        3 => paths::PERS_ADMIRE_75,
        _ => paths::PERS_ADMIRE_100,
    }
}

/// Build the real-BSA Oblivion Persuasion Wheel card (legacy signature preserved!).
pub fn spawn_persuasion_wheel(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    view: &PersuasionWheelView,
) {
    spawn_persuasion_wheel_inner(p, kit, None, view);
}

/// Build the real-BSA Oblivion Persuasion Wheel card with cached handles.
pub fn spawn_persuasion_wheel_bsa(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: &OblivionBsaAssets,
    view: &PersuasionWheelView,
) {
    spawn_persuasion_wheel_inner(p, kit, Some(bsa), view);
}

fn spawn_persuasion_wheel_inner(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: Option<&OblivionBsaAssets>,
    view: &PersuasionWheelView,
) {
    let bg = |parent: &mut ChildSpawnerCommands, path: &str, tint: Color| {
        if let Some(cache) = bsa {
            spawn_bsa_bg_or_load(parent, cache, path, tint);
        } else {
            queue_bsa_bg(parent, path, tint);
        }
    };
    let admire_size = view.wedges[0].1;

    spawn_gen_nine_slice(p, bsa, Val::Px(370.0), Val::Auto, 16.0, Color::WHITE, |c| {
        c.spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(8.0),
            padding: UiRect::all(Val::Px(6.0)),
            ..default()
        })
        .with_children(|inner| {
            spawn_title(inner, kit, &format!("Persuade: {}", view.npc_name), 20.0, INK_DARK);
            // Layered real Persuasion Wheel DDS textures.
            inner
                .spawn(Node {
                    width: Val::Px(260.0),
                    height: Val::Px(260.0),
                    position_type: PositionType::Relative,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|wheel| {
                    bg(wheel, admire_texture_for_size(admire_size), Color::WHITE);
                    bg(wheel, paths::PERS_GLASS, Color::WHITE.with_alpha(0.75));
                    bg(wheel, paths::PERS_FRAME, Color::WHITE);
                    bg(wheel, paths::PERS_SELECTOR, Color::WHITE.with_alpha(0.92));
                    wheel
                        .spawn((
                            Node {
                                width: Val::Px(24.0),
                                height: Val::Px(24.0),
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_children(|ball| bg(ball, paths::PERS_BALL, Color::WHITE));

                    // Quadrant action labels around the real wheel.
                    for (action, size, left, right, top, bottom) in [
                        (view.wedges[0].0, view.wedges[0].1, Val::Px(14.0), Val::Auto, Val::Px(16.0), Val::Auto),
                        (view.wedges[1].0, view.wedges[1].1, Val::Auto, Val::Px(14.0), Val::Px(16.0), Val::Auto),
                        (view.wedges[2].0, view.wedges[2].1, Val::Px(14.0), Val::Auto, Val::Auto, Val::Px(16.0)),
                        (view.wedges[3].0, view.wedges[3].1, Val::Auto, Val::Px(14.0), Val::Auto, Val::Px(16.0)),
                    ] {
                        let sel = view.selected == Some(action);
                        wheel
                            .spawn(Node {
                                position_type: PositionType::Absolute,
                                left,
                                right,
                                top,
                                bottom,
                                ..default()
                            })
                            .with_children(|lbl| {
                                lbl.spawn(body_text(
                                    format!("{} ({size})", PersuasionWheelView::action_label(action)),
                                    12.5,
                                    if sel { CRIMSON } else { BADGE_TEXT },
                                ));
                            });
                    }
                });

            // Disposition ribbon readout.
            inner
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|d| {
                    d.spawn(body_text(format!("Disp: {}/100", view.disposition), 13.5, INK_DARK));
                    d.spawn(Node {
                        flex_grow: 1.0,
                        height: Val::Px(14.0),
                        ..default()
                    })
                    .with_children(|bar| {
                        spawn_real_ribbon(
                            bar,
                            bsa,
                            paths::RIBBON_FULL_GREEN,
                            f32::from(view.disposition) / 100.0,
                            14.0,
                        );
                    });
                });

            // Bribe & Exit real BSA buttons.
            inner
                .spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::SpaceBetween,
                    ..default()
                })
                .with_children(|btns| {
                    spawn_real_button(btns, bsa, paths::BUTTON_SHORT_OFF, "Bribe", 112.0, 32.0, INK_DARK);
                    spawn_real_button(btns, bsa, paths::BUTTON_SHORT_OFF, "Done", 112.0, 32.0, INK_DARK);
                });
        });
    });
}

// =============================================================================
// 5. Barter / Haggle (`CONT_BG` + `HSCROLL_*` + Buy/Sell tabs)
// =============================================================================

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BarterMenuView {
    pub merchant_name: String,
    pub merchant_gold: u32,
    pub player_gold: u32,
    pub buy_tab: bool,
    pub haggle_pct: u8,
    pub selected: usize,
    pub items: Vec<ContainerItemRow>,
}

pub fn spawn_barter_menu_bsa(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: &OblivionBsaAssets,
    view: &BarterMenuView,
) {
    let cont_view = ContainerMenuView {
        title: format!("{} ({}g)", view.merchant_name, view.merchant_gold),
        showing_container: view.buy_tab,
        player_gold: view.player_gold,
        carry_weight: 0.0,
        max_weight: 0.0,
        selected: view.selected,
        items: view.items.clone(),
    };
    p.spawn(Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(6.0),
        align_items: AlignItems::Center,
        ..default()
    })
    .with_children(|col| {
        spawn_container_menu_bsa(col, kit, bsa, &cont_view);
        spawn_gen_nine_slice(col, Some(bsa), Val::Px(500.0), Val::Auto, 14.0, Color::WHITE, |bar| {
            bar.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                padding: UiRect::all(Val::Px(4.0)),
                ..default()
            })
            .with_children(|inner| {
                inner
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|hdr| {
                        hdr.spawn(body_text(
                            if view.buy_tab { "Buy Mode" } else { "Sell Mode" },
                            13.5,
                            MAGICKA_BLUE,
                        ));
                        hdr.spawn(body_text(format!("Haggle: {}%", view.haggle_pct), 13.5, INK_DARK));
                    });
                spawn_bsa_hscroll(inner, Some(bsa), f32::from(view.haggle_pct) / 100.0, 22.0);
                inner
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::SpaceBetween,
                        ..default()
                    })
                    .with_children(|btns| {
                        spawn_real_button(btns, Some(bsa), paths::BUTTON_SHORT_OFF, "Buy", 96.0, 30.0, INK_DARK);
                        spawn_real_button(btns, Some(bsa), paths::BUTTON_SHORT_OFF, "Sell", 96.0, 30.0, INK_DARK);
                        spawn_real_button(btns, Some(bsa), paths::BUTTON_SHORT_OFF, "Haggle", 104.0, 30.0, INK_DARK);
                    });
            });
        });
    });
}

// =============================================================================
// 6. Tumbler Lockpicking (LIVE-hooked in `lockpick.rs` — 100% real `LOCK_*` DDS)
// =============================================================================

/// Pure geometry describing one brass tumbler pin inside the Oblivion lock cylinder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TumblerPinGeometry {
    pub index: usize,
    pub is_set: bool,
    /// Height fraction `[0.0, 1.0]` from bottom of cylinder (`1.0` = pinned at top shear line).
    pub height_frac: f32,
}

/// Build the 5-pin tumbler layout for a given `LockTier` (pins beyond `tier.tumbler_count()`
/// render already seated at the shear line).
pub fn tumbler_pin_geometry(tier: LockTier, set_flags: &[bool]) -> [TumblerPinGeometry; 5] {
    let active_count = tier.tumbler_count();
    std::array::from_fn(|i| {
        let is_set = i >= active_count || set_flags.get(i).copied().unwrap_or(false);
        TumblerPinGeometry {
            index: i,
            is_set,
            height_frac: if is_set {
                0.88
            } else {
                0.25 + (i as f32 * 0.08).min(0.32)
            },
        }
    })
}

/// Pure view model for the Oblivion tumbler lockpicking panel.
#[derive(Clone, Debug, PartialEq)]
pub struct TumblerLockView {
    pub lock_name: String,
    pub tier_label: String,
    pub security_skill: u32,
    pub lockpicks: u32,
    pub pins: [TumblerPinGeometry; 5],
    pub selected_pin: usize,
    pub active_count: usize,
    pub has_skeleton_key: bool,
    pub status: Option<String>,
    pub auto_chance: f32,
}

/// Marker component for the live Oblivion tumbler lockpicking root.
#[derive(Component)]
pub struct OblivionLockpickRoot;

/// Live Bevy UI system rendering Oblivion's real-BSA 1–5 pin tumbler lockpicking mechanism
/// backed by real [`crate::lockpick::OblivionTumblerState`] spring physics (hooked in `lockpick.rs`).
#[allow(clippy::too_many_arguments)]
pub fn draw_lockpick(
    mut commands: Commands,
    screen: Res<crate::lockpick::LockpickScreen>,
    roots: Query<Entity, With<OblivionLockpickRoot>>,
    data: Option<Res<GameData>>,
    mut images: ResMut<Assets<Image>>,
    formats: Option<Res<CompressedImageFormatSupport>>,
    mut kit: Local<OblivionUiKit>,
    mut bsa: Local<OblivionBsaAssets>,
    mut last_key: Local<Option<String>>,
) {
    let key = screen.0.as_ref().map(|s| {
        if let Some(obl) = s.oblivion.as_ref() {
            let heights: [i32; 5] = std::array::from_fn(|i| (obl.pins[i].height * 40.0).round() as i32);
            let set_mask: u8 = obl
                .session
                .tumblers_set
                .iter()
                .enumerate()
                .fold(0u8, |acc, (i, &v)| acc | ((v as u8) << i));
            format!(
                "{}:{}:{}:{:?}:{}:{}:{:?}",
                s.name,
                obl.session.picks_remaining,
                obl.selected,
                heights,
                set_mask,
                obl.security,
                s.status
            )
        } else {
            format!(
                "{}:{}:{:.0}:{}:{:?}",
                s.name,
                s.game.pins,
                s.game.force_chance(),
                s.game.skill,
                s.status
            )
        }
    });
    if key == *last_key {
        return;
    }
    for e in &roots {
        commands.entity(e).despawn();
    }
    *last_key = key;
    let Some(s) = screen.0.as_ref() else { return };
    kit.ensure_loaded(data.as_deref(), &mut images, formats.as_deref());
    for tex in [
        paths::LOCK_BASE,
        paths::LOCK_BOLT,
        paths::LOCK_MECH,
        paths::LOCK_GEAR_L,
        paths::LOCK_GEAR_R,
        paths::LOCK_TUMBLER,
        paths::LOCK_SPRING,
        paths::LOCK_PICK,
        paths::LOCK_SKELETON_KEY,
        paths::LOCK_WINDOW,
        paths::BUTTON_LONG_OFF,
        paths::BUTTON_SHORT_OFF,
    ] {
        let _ = bsa.get(tex, data.as_deref(), &mut images, formats.as_deref());
    }

    let view = if let Some(obl) = s.oblivion.as_ref() {
        let active_count = obl.active_count();
        let pins: [TumblerPinGeometry; 5] = std::array::from_fn(|i| {
            let is_set = i >= active_count || obl.session.tumblers_set.get(i).copied().unwrap_or(false);
            let height_frac = if is_set {
                1.0
            } else {
                obl.pins[i].height.clamp(0.0, 1.0)
            };
            TumblerPinGeometry {
                index: i,
                is_set,
                height_frac,
            }
        });
        TumblerLockView {
            lock_name: s.name.clone(),
            tier_label: format!("{:?}", obl.session.tier),
            security_skill: u32::from(
                fnv_game::oblivion_systems::LockpickSession::effective_security(
                    obl.security,
                    obl.session.has_skeleton_key,
                ),
            ),
            lockpicks: obl.session.picks_remaining,
            pins,
            selected_pin: obl.selected,
            active_count,
            has_skeleton_key: obl.session.has_skeleton_key,
            status: s.status.clone(),
            auto_chance: obl.auto_chance(),
        }
    } else {
        let tier = crate::lockpick::OblivionTumblerState::tier_from_level(s.game.level);
        TumblerLockView {
            lock_name: s.name.clone(),
            tier_label: format!("{tier:?}"),
            security_skill: s.game.skill.max(0.0).round() as u32,
            lockpicks: s.game.pins.max(0) as u32,
            pins: tumbler_pin_geometry(tier, &[]),
            selected_pin: 0,
            active_count: tier.tumbler_count(),
            has_skeleton_key: false,
            status: s.status.clone(),
            auto_chance: s.game.force_chance(),
        }
    };

    commands
        .spawn((
            OblivionLockpickRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(BACKDROP_SCRIM),
            GlobalZIndex(105),
            Name::new("Oblivion real-BSA tumbler lockpick"),
        ))
        .with_children(|r| {
            spawn_lockpick_bsa(r, &kit, &bsa, &view);
        });
}

/// Legacy signature preserved — forwards to real-BSA lockpick layout using lazy hydration.
pub fn spawn_lockpick_parchment(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    view: &TumblerLockView,
) {
    spawn_lockpick_inner(p, kit, None, view);
}

/// Real-BSA Oblivion tumbler lockpicking layout (`LOCK_BASE`, `LOCK_BOLT`, `LOCK_MECH`,
/// `LOCK_GEAR_L`, `LOCK_GEAR_R`, `LOCK_TUMBLER`, `LOCK_SPRING`, `LOCK_PICK`, `LOCK_WINDOW`).
pub fn spawn_lockpick_bsa(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: &OblivionBsaAssets,
    view: &TumblerLockView,
) {
    spawn_lockpick_inner(p, kit, Some(bsa), view);
}

fn spawn_lockpick_inner(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: Option<&OblivionBsaAssets>,
    view: &TumblerLockView,
) {
    let bg = |parent: &mut ChildSpawnerCommands, path: &str, tint: Color| {
        if let Some(cache) = bsa {
            spawn_bsa_bg_or_load(parent, cache, path, tint);
        } else {
            queue_bsa_bg(parent, path, tint);
        }
    };
    let img = |parent: &mut ChildSpawnerCommands, path: &str, w: Val, h: Val| {
        if let Some(cache) = bsa {
            spawn_bsa_img_or_load(parent, cache, path, w, h, Color::WHITE);
        } else {
            queue_bsa_img(parent, path, w, h, Color::WHITE);
        }
    };

    p.spawn(Node {
        width: Val::Px(680.0),
        height: Val::Px(520.0),
        position_type: PositionType::Relative,
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::SpaceBetween,
        padding: UiRect::axes(Val::Px(36.0), Val::Px(26.0)),
        overflow: Overflow::clip(),
        ..default()
    })
    .with_children(|root| {
        bg(root, paths::LOCK_BASE, Color::WHITE);

        // Header bar.
        root.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|hdr| {
            spawn_title(hdr, kit, &format!("Lock: {}", view.lock_name), 22.0, BADGE_TEXT);
            hdr.spawn(Node {
                position_type: PositionType::Relative,
                padding: UiRect::axes(Val::Px(14.0), Val::Px(4.0)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|badge| {
                bg(badge, paths::LOCK_WINDOW, Color::WHITE);
                badge.spawn(body_text(&view.tier_label, 13.5, BADGE_TEXT));
            });
        });

        // Mechanical cylinder chamber with gears, bolt, 5 tumblers + springs, and lockpick.
        root.spawn(Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            position_type: PositionType::Relative,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|chamber| {
            // Left & right brass gears.
            chamber
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(8.0),
                        top: Val::Percent(32.0),
                        width: Val::Px(92.0),
                        height: Val::Px(92.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|g| bg(g, paths::LOCK_GEAR_L, Color::WHITE));
            chamber
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        right: Val::Px(8.0),
                        top: Val::Percent(32.0),
                        width: Val::Px(92.0),
                        height: Val::Px(92.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|g| bg(g, paths::LOCK_GEAR_R, Color::WHITE));

            // Horizontal sliding bolt + mechanism backing.
            chamber
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(54.0),
                        right: Val::Px(54.0),
                        top: Val::Percent(40.0),
                        height: Val::Px(130.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|b| bg(b, paths::LOCK_BOLT, Color::WHITE));
            chamber
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(110.0),
                        right: Val::Px(110.0),
                        top: Val::Percent(16.0),
                        height: Val::Px(210.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|m| bg(m, paths::LOCK_MECH, Color::WHITE));

            // 5 real brass tumbler + spring columns driven by live spring height_frac.
            chamber
                .spawn(Node {
                    width: Val::Px(340.0),
                    height: Val::Px(220.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceAround,
                    align_items: AlignItems::FlexStart,
                    ..default()
                })
                .with_children(|pins| {
                    for pin in view.pins {
                        let active = pin.index < view.active_count;
                        let is_selected = active && pin.index == view.selected_pin;
                        // Spring compresses from 96px (bottom) down to 22px (shear line at height_frac=1.0).
                        let spring_h = (96.0 - pin.height_frac.clamp(0.0, 1.0) * 74.0).clamp(22.0, 96.0);
                        pins.spawn((
                            crate::ui_pointer::Button,
                            crate::lockpick::screen::LockButton(
                                crate::lockpick::LockpickInput::OblivionSelect(pin.index),
                            ),
                            Node {
                                width: Val::Px(52.0),
                                height: Val::Percent(100.0),
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::FlexStart,
                                border: UiRect::all(Val::Px(if is_selected { 1.5 } else { 0.0 })),
                                ..default()
                            },
                            BorderColor::all(if is_selected {
                                Color::srgba(0.95, 0.78, 0.32, 0.85)
                            } else {
                                Color::NONE
                            }),
                        ))
                        .with_children(|slot| {
                            img(slot, paths::LOCK_SPRING, Val::Px(30.0), Val::Px(spring_h));
                            img(slot, paths::LOCK_TUMBLER, Val::Px(36.0), Val::Px(74.0));
                        });
                    }
                });

            // Horizontal pick blade positioned under the currently selected tumbler column.
            let pick_left = -210.0 + (view.selected_pin.min(4) as f32) * 68.0;
            let pick_tex = if view.has_skeleton_key {
                paths::LOCK_SKELETON_KEY
            } else {
                paths::LOCK_PICK
            };
            chamber
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(pick_left),
                        bottom: Val::Px(22.0),
                        width: Val::Px(430.0),
                        height: Val::Px(32.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|pick| bg(pick, pick_tex, Color::WHITE));
        });

        let hint = view.status.as_deref().unwrap_or(
            "A/D: Move Pick   |   W / Right-Click: Push Tumbler   |   Space / Left-Click: Pin at Top",
        );
        root.spawn(body_text(hint, 13.5, BADGE_TEXT));

        // Footer stats & real BSA Auto-Attempt / Exit buttons.
        root.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|foot| {
            let pick_label = if view.has_skeleton_key {
                "Skeleton Key (Unbreakable)".to_string()
            } else {
                format!("Lockpicks: {}", view.lockpicks)
            };
            foot.spawn(body_text(
                format!(
                    "Security: {}   |   {pick_label}",
                    view.security_skill
                ),
                14.5,
                BADGE_TEXT,
            ));
            foot.spawn(Node {
                column_gap: Val::Px(10.0),
                ..default()
            })
            .with_children(|btns| {
                btns.spawn((
                    crate::ui_pointer::Button,
                    crate::lockpick::screen::LockButton(crate::lockpick::LockpickInput::Force(None)),
                    Node {
                        width: Val::Px(196.0),
                        height: Val::Px(34.0),
                        position_type: PositionType::Relative,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                ))
                .with_children(|b| {
                    bg(b, paths::BUTTON_LONG_OFF, Color::WHITE);
                    b.spawn(body_text(
                        format!("Auto-Attempt [{:.0}%] (F)", view.auto_chance),
                        13.0,
                        INK_DARK,
                    ));
                });

                btns.spawn((
                    crate::ui_pointer::Button,
                    crate::lockpick::screen::LockButton(crate::lockpick::LockpickInput::Exit),
                    Node {
                        width: Val::Px(120.0),
                        height: Val::Px(34.0),
                        position_type: PositionType::Relative,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                ))
                .with_children(|b| {
                    bg(b, paths::BUTTON_SHORT_OFF, Color::WHITE);
                    b.spawn(body_text("Exit (E / Esc)", 13.0, INK_DARK));
                });
            });
        });
    });
}

// =============================================================================
// 7. Alchemy (`ALCHEMY_BG` 1024×1024)
// =============================================================================

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AlchemyView {
    pub mortar_tier: String,
    pub ingredients: [Option<String>; 4],
    pub result_name: Option<String>,
    pub result_effects: Vec<String>,
}

pub fn spawn_alchemy_panel(p: &mut ChildSpawnerCommands, kit: &OblivionUiKit, view: &AlchemyView) {
    spawn_alchemy_inner(p, kit, None, view);
}

pub fn spawn_alchemy_panel_bsa(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: &OblivionBsaAssets,
    view: &AlchemyView,
) {
    spawn_alchemy_inner(p, kit, Some(bsa), view);
}

fn spawn_alchemy_inner(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: Option<&OblivionBsaAssets>,
    view: &AlchemyView,
) {
    let bg = |parent: &mut ChildSpawnerCommands, path: &str| {
        if let Some(cache) = bsa {
            spawn_bsa_bg_or_load(parent, cache, path, Color::WHITE);
        } else {
            queue_bsa_bg(parent, path, Color::WHITE);
        }
    };
    p.spawn(Node {
        width: Val::Px(640.0),
        height: Val::Px(560.0),
        position_type: PositionType::Relative,
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::SpaceBetween,
        padding: UiRect::all(Val::Px(38.0)),
        row_gap: Val::Px(10.0),
        overflow: Overflow::clip(),
        ..default()
    })
    .with_children(|root| {
        bg(root, paths::ALCHEMY_BG);
        spawn_title(root, kit, "Alchemy Apparatus", 22.0, INK_DARK);
        root.spawn(body_text(
            format!("Mortar & Pestle: {}  |  Alembic  |  Calcinator  |  Retort", view.mortar_tier),
            13.0,
            INK_MUTED,
        ));
        spawn_rule(root);
        root.spawn(Node {
            width: Val::Percent(100.0),
            column_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|slots| {
            for (i, ing) in view.ingredients.iter().enumerate() {
                slots
                    .spawn(Node {
                        width: Val::Percent(25.0),
                        min_height: Val::Px(68.0),
                        position_type: PositionType::Relative,
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        padding: UiRect::all(Val::Px(8.0)),
                        ..default()
                    })
                    .with_children(|s| {
                        bg(s, paths::CONT_SELECT_FRAME);
                        s.spawn(body_text(format!("Slot {}", i + 1), 11.5, INK_MUTED));
                        s.spawn(body_text(ing.as_deref().unwrap_or("Empty"), 13.0, INK_DARK));
                    });
            }
        });
        spawn_rule(root);
        let preview = view
            .result_name
            .as_deref()
            .unwrap_or("Combine 2–4 matching ingredients");
        root.spawn(body_text(format!("Potion Preview: {preview}"), 15.0, MAGICKA_BLUE));
        for eff in &view.result_effects {
            root.spawn(body_text(format!("- {eff}"), 13.0, INK_BODY));
        }
        root.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            column_gap: Val::Px(14.0),
            ..default()
        })
        .with_children(|btns| {
            spawn_real_button(btns, bsa, paths::BUTTON_SHORT_OFF, "Create", 108.0, 34.0, INK_DARK);
            spawn_real_button(btns, bsa, paths::BUTTON_SHORT_OFF, "Exit", 96.0, 34.0, INK_DARK);
        });
    });
}

// =============================================================================
// 8. Winged-Gold Spellmaking & Enchanting Altars (`ref_14`, `ref_15`)
// =============================================================================

/// One effect listed in Known Effects / Added Effects at a Spellmaking or Enchanting altar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AltarEffectRow {
    pub name: String,
    pub school: MagicSchool,
    pub summary: String,
}

/// Optional inner popup matching `ref_15.jpg` when configuring one added effect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AltarEffectConfig {
    pub effect_name: String,
    pub school: MagicSchool,
    pub attribute_label: String,
    pub range_label: String,
    pub magnitude: u32,
    pub area: u32,
    pub duration: u32,
}

/// View model for the ornate winged-gold Spellmaking Altar (`ref_14`, `ref_15`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpellmakingView {
    pub spell_name: String,
    pub magicka_cost: u32,
    pub spell_value: u32,
    pub player_gold: u32,
    pub known_effects: Vec<AltarEffectRow>,
    pub added_effects: Vec<AltarEffectRow>,
    pub active_config: Option<AltarEffectConfig>,
}

/// Draw the ornate winged-gold Spellmaking Altar (`SPELLMAKING_BG`, `ref_14.jpg`, `ref_15.jpg`).
pub fn spawn_spellmaking_altar_bsa(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: &OblivionBsaAssets,
    view: &SpellmakingView,
) {
    spawn_altar_frame(
        p,
        kit,
        bsa,
        paths::SPELLMAKING_BG,
        if view.spell_name.is_empty() {
            "Name Spell"
        } else {
            &view.spell_name
        },
        view.magicka_cost,
        view.spell_value,
        view.player_gold,
        &view.known_effects,
        &view.added_effects,
        view.active_config.as_ref(),
        None,
    );
}

/// View model for the Enchanting Altar (`ENCHANTING_BG`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnchantingView {
    pub item_name: String,
    pub soul_gem_name: String,
    pub charge_cost: u32,
    pub enchant_cost: u32,
    pub player_gold: u32,
    pub known_effects: Vec<AltarEffectRow>,
    pub added_effects: Vec<AltarEffectRow>,
    pub active_config: Option<AltarEffectConfig>,
}

/// Draw the ornate Enchanting Altar (`ENCHANTING_BG`).
pub fn spawn_enchanting_altar_bsa(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: &OblivionBsaAssets,
    view: &EnchantingView,
) {
    let header = if view.item_name.is_empty() {
        "Select Item to Enchant"
    } else {
        &view.item_name
    };
    spawn_altar_frame(
        p,
        kit,
        bsa,
        paths::ENCHANTING_BG,
        header,
        view.charge_cost,
        view.enchant_cost,
        view.player_gold,
        &view.known_effects,
        &view.added_effects,
        view.active_config.as_ref(),
        Some(if view.soul_gem_name.is_empty() {
            "Soul Gem: None"
        } else {
            &view.soul_gem_name
        }),
    );
}

#[allow(clippy::too_many_arguments)]
fn spawn_altar_frame(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: &OblivionBsaAssets,
    bg_path: &str,
    title: &str,
    cost_or_charge: u32,
    gold_cost: u32,
    player_gold: u32,
    known: &[AltarEffectRow],
    added: &[AltarEffectRow],
    config: Option<&AltarEffectConfig>,
    extra_label: Option<&str>,
) {
    p.spawn(Node {
        width: Val::Px(740.0),
        height: Val::Px(610.0),
        position_type: PositionType::Relative,
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::SpaceBetween,
        padding: UiRect::new(Val::Px(64.0), Val::Px(64.0), Val::Px(104.0), Val::Px(68.0)),
        row_gap: Val::Px(8.0),
        overflow: Overflow::clip(),
        ..default()
    })
    .with_children(|root| {
        spawn_bsa_bg_or_load(root, bsa, bg_path, Color::WHITE);

        if let Some(cfg) = config {
            // Inner effect slider popup matching `ref_15.jpg`.
            spawn_gen_nine_slice(root, Some(bsa), Val::Percent(100.0), Val::Percent(100.0), 16.0, Color::WHITE, |pop| {
                pop.spawn(Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::SpaceBetween,
                    padding: UiRect::axes(Val::Px(16.0), Val::Px(8.0)),
                    row_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|inner| {
                    inner
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            column_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|hdr| {
                            spawn_bsa_img_or_load(
                                hdr,
                                bsa,
                                magic_effect_icon_path(&cfg.effect_name, cfg.school),
                                Val::Px(32.0),
                                Val::Px(32.0),
                                Color::WHITE,
                            );
                            spawn_title(hdr, kit, &cfg.effect_name, 22.0, INK_DARK);
                        });

                    for (lbl, val) in [
                        ("Attribute:", cfg.attribute_label.as_str()),
                        ("Range:", cfg.range_label.as_str()),
                    ] {
                        inner
                            .spawn(Node {
                                width: Val::Percent(100.0),
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                ..default()
                            })
                            .with_children(|r| {
                                r.spawn(body_text(lbl, 15.0, INK_DARK));
                                r.spawn(body_text(val, 15.0, MAGICKA_BLUE));
                            });
                    }

                    for (lbl, val, max) in [
                        ("Magnitude:", cfg.magnitude, 100u32),
                        ("Area:", cfg.area, 100u32),
                        ("Duration:", cfg.duration, 120u32),
                    ] {
                        inner
                            .spawn(Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(10.0),
                                ..default()
                            })
                            .with_children(|r| {
                                r.spawn(Node {
                                    width: Val::Px(96.0),
                                    ..default()
                                })
                                .with_children(|l| { l.spawn(body_text(lbl, 14.5, INK_DARK)); });
                                r.spawn(Node {
                                    width: Val::Px(36.0),
                                    ..default()
                                })
                                .with_children(|v| { v.spawn(body_text(format!("{val}"), 14.5, INK_BODY)); });
                                r.spawn(Node {
                                    flex_grow: 1.0,
                                    ..default()
                                })
                                .with_children(|s| {
                                    spawn_bsa_hscroll(s, Some(bsa), val as f32 / max as f32, 22.0);
                                });
                            });
                    }

                    inner
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            justify_content: JustifyContent::SpaceAround,
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|stats| {
                            stats.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(4.0), ..default() })
                                .with_children(|s| {
                                    spawn_bsa_img_or_load(s, bsa, paths::SMALL_SPELL_COST, Val::Px(18.0), Val::Px(18.0), Color::WHITE);
                                    s.spawn(body_text(format!("{cost_or_charge}"), 14.0, INK_DARK));
                                });
                            stats.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(4.0), ..default() })
                                .with_children(|s| {
                                    spawn_bsa_img_or_load(s, bsa, paths::INV_SMALL_VALUE, Val::Px(18.0), Val::Px(18.0), Color::WHITE);
                                    s.spawn(body_text(format!("{gold_cost}"), 14.0, INK_DARK));
                                });
                            stats.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(4.0), ..default() })
                                .with_children(|s| {
                                    spawn_bsa_img_or_load(s, bsa, paths::INV_SMALL_VALUE, Val::Px(18.0), Val::Px(18.0), Color::WHITE);
                                    s.spawn(body_text(format!("{player_gold}"), 14.0, INK_DARK));
                                });
                        });

                    inner
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            justify_content: JustifyContent::Center,
                            column_gap: Val::Px(16.0),
                            ..default()
                        })
                        .with_children(|btns| {
                            spawn_real_button(btns, Some(bsa), paths::BUTTON_SHORT_OFF, "Ok", 96.0, 32.0, INK_DARK);
                            spawn_real_button(btns, Some(bsa), paths::BUTTON_SHORT_OFF, "Cancel", 104.0, 32.0, INK_DARK);
                        });
                });
            });
            return;
        }

        // Standard Spellmaking / Enchanting altar spread (`ref_14.jpg`).
        spawn_title(root, kit, title, 23.0, MAGICKA_BLUE);
        if let Some(sub) = extra_label {
            root.spawn(body_text(sub, 13.0, INK_MUTED));
        }

        root.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|metrics| {
            metrics.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(5.0), ..default() })
                .with_children(|m| {
                    spawn_bsa_img_or_load(m, bsa, paths::SMALL_SPELL_COST, Val::Px(18.0), Val::Px(18.0), Color::WHITE);
                    m.spawn(body_text(format!("{cost_or_charge}"), 14.5, INK_DARK));
                });
            metrics.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(5.0), ..default() })
                .with_children(|m| {
                    spawn_bsa_img_or_load(m, bsa, paths::SMALL_MAGNITUDE, Val::Px(18.0), Val::Px(18.0), Color::WHITE);
                    m.spawn(body_text(format!("{gold_cost}"), 14.5, INK_DARK));
                });
            metrics.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(5.0), ..default() })
                .with_children(|m| {
                    spawn_bsa_img_or_load(m, bsa, paths::INV_SMALL_VALUE, Val::Px(18.0), Val::Px(18.0), Color::WHITE);
                    m.spawn(body_text(format!("{player_gold}"), 14.5, INK_DARK));
                });
        });

        root.spawn(Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            min_height: Val::Px(0.0),
            flex_direction: FlexDirection::Row,
            column_gap: Val::Px(18.0),
            overflow: Overflow::clip(),
            ..default()
        })
        .with_children(|cols| {
            for (heading, rows) in [("Known Effects", known), ("Added Effects", added)] {
                cols.spawn(Node {
                    width: Val::Percent(48.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    overflow: Overflow::clip(),
                    ..default()
                })
                .with_children(|col| {
                    col.spawn(body_text(heading, 14.5, INK_DARK));
                    spawn_rule(col);
                    for eff in rows.iter().take(7) {
                        col.spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|r| {
                            spawn_bsa_img_or_load(
                                r,
                                bsa,
                                magic_effect_icon_path(&eff.name, eff.school),
                                Val::Px(26.0),
                                Val::Px(26.0),
                                Color::WHITE,
                            );
                            r.spawn(Node {
                                flex_direction: FlexDirection::Column,
                                ..default()
                            })
                            .with_children(|t| {
                                t.spawn(body_text(&eff.name, 13.5, INK_DARK));
                                if !eff.summary.is_empty() {
                                    t.spawn(body_text(&eff.summary, 11.0, INK_MUTED));
                                }
                            });
                        });
                    }
                });
            }
        });

        root.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            column_gap: Val::Px(18.0),
            ..default()
        })
        .with_children(|btns| {
            spawn_real_button(btns, Some(bsa), paths::BUTTON_SHORT_OFF, "Create", 112.0, 34.0, INK_DARK);
            spawn_real_button(btns, Some(bsa), paths::BUTTON_SHORT_OFF, "Exit", 96.0, 34.0, INK_DARK);
        });
    });
}

// =============================================================================
// 9. Armor Repair & Enchantment Recharge (`REPAIR_BG`, `RECHARGE_BG`)
// =============================================================================

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RepairView {
    pub hammer_count: u32,
    pub armorer_skill: u8,
    pub items: Vec<(String, f32)>,
}

pub fn spawn_repair_panel(p: &mut ChildSpawnerCommands, kit: &OblivionUiKit, view: &RepairView) {
    spawn_repair_inner(p, kit, None, view);
}

pub fn spawn_repair_panel_bsa(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: &OblivionBsaAssets,
    view: &RepairView,
) {
    spawn_repair_inner(p, kit, Some(bsa), view);
}

fn spawn_repair_inner(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: Option<&OblivionBsaAssets>,
    view: &RepairView,
) {
    p.spawn(Node {
        width: Val::Px(540.0),
        height: Val::Px(520.0),
        position_type: PositionType::Relative,
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::SpaceBetween,
        padding: UiRect::all(Val::Px(36.0)),
        row_gap: Val::Px(8.0),
        overflow: Overflow::clip(),
        ..default()
    })
    .with_children(|root| {
        if let Some(cache) = bsa {
            spawn_bsa_bg_or_load(root, cache, paths::REPAIR_BG, Color::WHITE);
        } else {
            queue_bsa_bg(root, paths::REPAIR_BG, Color::WHITE);
        }
        spawn_title(root, kit, "Repair Equipment", 22.0, INK_DARK);
        root.spawn(body_text(
            format!(
                "Repair Hammers: {}  |  Armorer Skill: {}",
                view.hammer_count, view.armorer_skill
            ),
            13.5,
            INK_MUTED,
        ));
        spawn_rule(root);
        root.spawn(Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(6.0),
            overflow: Overflow::clip(),
            ..default()
        })
        .with_children(|list| {
            if view.items.is_empty() {
                list.spawn(body_text(
                    "All weapons and armor are in pristine condition.",
                    14.0,
                    FATIGUE_GREEN,
                ));
            } else {
                for (name, cond) in view.items.iter().take(7) {
                    list.spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(2.0),
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn(Node {
                            width: Val::Percent(100.0),
                            justify_content: JustifyContent::SpaceBetween,
                            ..default()
                        })
                        .with_children(|r| {
                            r.spawn(body_text(name, 13.5, INK_DARK));
                            r.spawn(body_text(format!("{:.0}%", cond * 100.0), 13.0, INK_BODY));
                        });
                        spawn_real_ribbon(row, bsa, paths::RIBBON_FULL_GREEN, *cond, 12.0);
                    });
                }
            }
        });
        root.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            column_gap: Val::Px(12.0),
            ..default()
        })
        .with_children(|btns| {
            spawn_real_button(btns, bsa, paths::BUTTON_LONG_OFF, "Repair All", 136.0, 32.0, INK_DARK);
            spawn_real_button(btns, bsa, paths::BUTTON_SHORT_OFF, "Exit", 96.0, 32.0, INK_DARK);
        });
    });
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RechargeView {
    pub soul_gem_name: String,
    pub soul_charge: u32,
    pub items: Vec<(String, f32)>,
}

pub fn spawn_recharge_panel_bsa(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: &OblivionBsaAssets,
    view: &RechargeView,
) {
    p.spawn(Node {
        width: Val::Px(540.0),
        height: Val::Px(520.0),
        position_type: PositionType::Relative,
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::SpaceBetween,
        padding: UiRect::all(Val::Px(36.0)),
        row_gap: Val::Px(8.0),
        overflow: Overflow::clip(),
        ..default()
    })
    .with_children(|root| {
        spawn_bsa_bg_or_load(root, bsa, paths::RECHARGE_BG, Color::WHITE);
        spawn_title(root, kit, "Recharge Items", 22.0, INK_DARK);
        root.spawn(body_text(
            format!("{}  |  Charge: {}", view.soul_gem_name, view.soul_charge),
            13.5,
            MAGICKA_BLUE,
        ));
        spawn_rule(root);
        root.spawn(Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(6.0),
            overflow: Overflow::clip(),
            ..default()
        })
        .with_children(|list| {
            for (name, frac) in view.items.iter().take(7) {
                list.spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(2.0),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn(Node {
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::SpaceBetween,
                        ..default()
                    })
                    .with_children(|r| {
                        r.spawn(body_text(name, 13.5, INK_DARK));
                        r.spawn(body_text(format!("{:.0}%", frac * 100.0), 13.0, INK_BODY));
                    });
                    spawn_real_ribbon(row, Some(bsa), paths::RIBBON_FULL_BLUE, *frac, 12.0);
                });
            }
        });
        root.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            column_gap: Val::Px(12.0),
            ..default()
        })
        .with_children(|btns| {
            spawn_real_button(btns, Some(bsa), paths::BUTTON_SHORT_OFF, "Recharge", 116.0, 32.0, INK_DARK);
            spawn_real_button(btns, Some(bsa), paths::BUTTON_SHORT_OFF, "Exit", 96.0, 32.0, INK_DARK);
        });
    });
}

// =============================================================================
// 10. Sleep / Wait (`GEN_*` 9-slice + `HSCROLL_*` 1–24h slider)
// =============================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SleepWaitView {
    pub is_sleep: bool,
    pub hours: u8,
}

impl SleepWaitView {
    pub fn clamped_hours(&self) -> u8 {
        self.hours.clamp(1, 24)
    }
}

pub fn spawn_sleep_wait_panel(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    view: &SleepWaitView,
) {
    spawn_sleep_wait_inner(p, kit, None, view);
}

pub fn spawn_sleep_wait_panel_bsa(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: &OblivionBsaAssets,
    view: &SleepWaitView,
) {
    spawn_sleep_wait_inner(p, kit, Some(bsa), view);
}

fn spawn_sleep_wait_inner(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: Option<&OblivionBsaAssets>,
    view: &SleepWaitView,
) {
    let hrs = view.clamped_hours();
    spawn_gen_nine_slice(p, bsa, Val::Px(460.0), Val::Auto, 18.0, Color::WHITE, |c| {
        c.spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(10.0),
            padding: UiRect::all(Val::Px(10.0)),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|inner| {
            spawn_title(
                inner,
                kit,
                if view.is_sleep {
                    "How long should I sleep?"
                } else {
                    "How long should I wait?"
                },
                20.0,
                INK_DARK,
            );
            inner.spawn(body_text(
                format!("{hrs} hour{}", if hrs == 1 { "" } else { "s" }),
                16.0,
                MAGICKA_BLUE,
            ));
            spawn_bsa_hscroll(inner, bsa, hrs as f32 / 24.0, 24.0);
            inner
                .spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(14.0),
                    ..default()
                })
                .with_children(|btns| {
                    spawn_real_button(
                        btns,
                        bsa,
                        paths::BUTTON_SHORT_OFF,
                        if view.is_sleep { "Sleep" } else { "Wait" },
                        108.0,
                        32.0,
                        INK_DARK,
                    );
                    spawn_real_button(btns, bsa, paths::BUTTON_SHORT_OFF, "Cancel", 108.0, 32.0, INK_DARK);
                });
        });
    });
}

// =============================================================================
// 11. Level-Up (`LEVEL_UP_BG` + `LEVEL_UP_TRIM` + attribute icons + `+1..+5`)
// =============================================================================

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LevelUpView {
    pub next_level: u32,
    pub attr_skill_ups: [u8; 8],
    pub chosen: Vec<OblivionAttribute>,
}

impl LevelUpView {
    /// Toggle an attribute choice while enforcing Oblivion's 3-distinct-attribute rule.
    pub fn toggle_attribute(&mut self, attr: OblivionAttribute) {
        if let Some(pos) = self.chosen.iter().position(|&a| a == attr) {
            self.chosen.remove(pos);
        } else if self.chosen.len() < 3 {
            self.chosen.push(attr);
        }
    }

    /// Return the `+1..=+5` bonus for `attr` using canonical `oblivion_rpg` multipliers.
    pub fn bonus_for(&self, attr: OblivionAttribute) -> u8 {
        if attr == OblivionAttribute::Luck {
            1
        } else {
            attribute_multiplier(self.attr_skill_ups[attr.index()])
        }
    }
}

pub fn spawn_level_up_panel(p: &mut ChildSpawnerCommands, kit: &OblivionUiKit, view: &LevelUpView) {
    spawn_level_up_inner(p, kit, None, view);
}

pub fn spawn_level_up_panel_bsa(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: &OblivionBsaAssets,
    view: &LevelUpView,
) {
    spawn_level_up_inner(p, kit, Some(bsa), view);
}

fn spawn_level_up_inner(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: Option<&OblivionBsaAssets>,
    view: &LevelUpView,
) {
    let bg = |parent: &mut ChildSpawnerCommands, path: &str| {
        if let Some(cache) = bsa {
            spawn_bsa_bg_or_load(parent, cache, path, Color::WHITE);
        } else {
            queue_bsa_bg(parent, path, Color::WHITE);
        }
    };
    let img = |parent: &mut ChildSpawnerCommands, path: &str, w: Val, h: Val| {
        if let Some(cache) = bsa {
            spawn_bsa_img_or_load(parent, cache, path, w, h, Color::WHITE);
        } else {
            queue_bsa_img(parent, path, w, h, Color::WHITE);
        }
    };

    p.spawn(Node {
        width: Val::Px(540.0),
        height: Val::Px(590.0),
        position_type: PositionType::Relative,
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::SpaceBetween,
        padding: UiRect::all(Val::Px(42.0)),
        row_gap: Val::Px(6.0),
        overflow: Overflow::clip(),
        ..default()
    })
    .with_children(|root| {
        bg(root, paths::LEVEL_UP_BG);
        bg(root, paths::LEVEL_UP_TRIM);
        spawn_title(root, kit, &format!("Advance to Level {}", view.next_level), 24.0, MAGICKA_BLUE);
        root.spawn(body_text(
            format!("Choose 3 attributes ({} / 3 selected)", view.chosen.len()),
            13.5,
            INK_MUTED,
        ));
        spawn_rule(root);
        root.spawn(Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            ..default()
        })
        .with_children(|list| {
            for attr in OblivionAttribute::ALL {
                let bonus = view.bonus_for(attr);
                let picked = view.chosen.contains(&attr);
                list.spawn(Node {
                    width: Val::Percent(100.0),
                    position_type: PositionType::Relative,
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                    ..default()
                })
                .with_children(|r| {
                    if picked {
                        bg(r, paths::SHARED_PAPER_SELECTOR);
                    }
                    r.spawn(Node {
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(10.0),
                        ..default()
                    })
                    .with_children(|left| {
                        img(left, attribute_icon_path(attr.name()), Val::Px(28.0), Val::Px(28.0));
                        left.spawn(body_text(attr.name(), 14.5, INK_DARK));
                    });
                    r.spawn(body_text(
                        format!("+{bonus}"),
                        15.0,
                        if picked { CRIMSON } else { INK_MUTED },
                    ));
                });
            }
        });
        root.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|btn| {
            spawn_real_button(btn, bsa, paths::BUTTON_SHORT_OFF, "Ok", 108.0, 32.0, INK_DARK);
        });
    });
}

// =============================================================================
// 12. Chargen (real 13 Birthsigns + 21 Classes + Custom Class + Race/FaceGen)
// =============================================================================

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChargenCardView {
    pub races: Vec<String>,
    pub classes: Vec<String>,
    pub birthsigns: Vec<String>,
    pub selected_race: usize,
    pub selected_class: usize,
    pub selected_birthsign: usize,
}

pub fn spawn_chargen_panel(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    view: &ChargenCardView,
) {
    spawn_chargen_inner(p, kit, None, view);
}

pub fn spawn_chargen_panel_bsa(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: &OblivionBsaAssets,
    view: &ChargenCardView,
) {
    spawn_chargen_inner(p, kit, Some(bsa), view);
}

fn spawn_chargen_inner(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: Option<&OblivionBsaAssets>,
    view: &ChargenCardView,
) {
    let img = |parent: &mut ChildSpawnerCommands, path: &str, w: Val, h: Val| {
        if let Some(cache) = bsa {
            spawn_bsa_img_or_load(parent, cache, path, w, h, Color::WHITE);
        } else {
            queue_bsa_img(parent, path, w, h, Color::WHITE);
        }
    };
    let bg = |parent: &mut ChildSpawnerCommands, path: &str| {
        if let Some(cache) = bsa {
            spawn_bsa_bg_or_load(parent, cache, path, Color::WHITE);
        } else {
            queue_bsa_bg(parent, path, Color::WHITE);
        }
    };

    let sel_birthsign = view
        .birthsigns
        .get(view.selected_birthsign)
        .map(String::as_str)
        .unwrap_or("The Warrior");
    let sel_class = view
        .classes
        .get(view.selected_class)
        .map(String::as_str)
        .unwrap_or("Warrior");

    spawn_gen_nine_slice(p, bsa, Val::Percent(96.0), Val::Px(560.0), 18.0, Color::WHITE, |c| {
        c.spawn(Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(10.0),
            padding: UiRect::all(Val::Px(8.0)),
            ..default()
        })
        .with_children(|inner| {
            spawn_title(inner, kit, "Character Chronicle", 24.0, MAGICKA_BLUE);
            spawn_rule(inner);
            inner
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(12.0),
                    ..default()
                })
                .with_children(|cols| {
                    // Column 1: Race & FaceGen preview controls.
                    spawn_gen_nine_slice(cols, bsa, Val::Percent(32.0), Val::Percent(100.0), 10.0, Color::WHITE, |card| {
                        card.spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(5.0),
                            padding: UiRect::all(Val::Px(4.0)),
                            ..default()
                        })
                        .with_children(|col| {
                            spawn_title(col, kit, "Race & FaceGen", 18.0, INK_DARK);
                            spawn_rule(col);
                            for (i, label) in view.races.iter().take(10).enumerate() {
                                let sel = i == view.selected_race;
                                col.spawn(Node {
                                    width: Val::Percent(100.0),
                                    position_type: PositionType::Relative,
                                    padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                                    ..default()
                                })
                                .with_children(|r| {
                                    if sel {
                                        bg(r, paths::SHARED_PAPER_SELECTOR);
                                    }
                                    r.spawn(body_text(label, 13.0, if sel { CRIMSON } else { INK_BODY }));
                                });
                            }
                        });
                    });

                    // Column 2: Class list with real `small_*.dds` class icons + Custom Class button.
                    spawn_gen_nine_slice(cols, bsa, Val::Percent(34.0), Val::Percent(100.0), 10.0, Color::WHITE, |card| {
                        card.spawn(Node {
                            width: Val::Percent(100.0),
                            flex_grow: 1.0,
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(4.0),
                            padding: UiRect::all(Val::Px(4.0)),
                            ..default()
                        })
                        .with_children(|col| {
                            spawn_title(col, kit, "Class", 18.0, INK_DARK);
                            spawn_rule(col);
                            if let Some(cls_icon) = class_small_icon_path(sel_class) {
                                col.spawn(Node {
                                    align_items: AlignItems::Center,
                                    column_gap: Val::Px(8.0),
                                    ..default()
                                })
                                .with_children(|hdr| {
                                    img(hdr, cls_icon, Val::Px(40.0), Val::Px(40.0));
                                    hdr.spawn(body_text(sel_class, 15.0, MAGICKA_BLUE));
                                });
                            }
                            for (i, label) in view.classes.iter().take(7).enumerate() {
                                let sel = i == view.selected_class;
                                col.spawn(Node {
                                    width: Val::Percent(100.0),
                                    position_type: PositionType::Relative,
                                    align_items: AlignItems::Center,
                                    column_gap: Val::Px(6.0),
                                    padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                                    ..default()
                                })
                                .with_children(|r| {
                                    if sel {
                                        bg(r, paths::SHARED_PAPER_SELECTOR);
                                    }
                                    if let Some(p_icon) = class_small_icon_path(label) {
                                        img(r, p_icon, Val::Px(20.0), Val::Px(20.0));
                                    }
                                    r.spawn(body_text(label, 12.5, if sel { CRIMSON } else { INK_BODY }));
                                });
                            }
                            spawn_real_button(col, bsa, paths::BUTTON_LONG_OFF, "Custom Class", 140.0, 28.0, INK_DARK);
                        });
                    });

                    // Column 3: Birthsign with large authentic birthsign DDS illustration.
                    spawn_gen_nine_slice(cols, bsa, Val::Percent(34.0), Val::Percent(100.0), 10.0, Color::WHITE, |card| {
                        card.spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            row_gap: Val::Px(6.0),
                            padding: UiRect::all(Val::Px(4.0)),
                            ..default()
                        })
                        .with_children(|col| {
                            spawn_title(col, kit, "Birthsign", 18.0, INK_DARK);
                            spawn_rule(col);
                            if let Some(art) = birthsign_large_icon_path(sel_birthsign) {
                                img(col, art, Val::Px(150.0), Val::Px(150.0));
                            }
                            col.spawn(body_text(sel_birthsign, 14.5, MAGICKA_BLUE));
                            for (i, label) in view.birthsigns.iter().take(5).enumerate() {
                                let sel = i == view.selected_birthsign;
                                col.spawn(body_text(
                                    label,
                                    12.5,
                                    if sel { CRIMSON } else { INK_BODY },
                                ));
                            }
                        });
                    });
                });
        });
    });
}

// =============================================================================
// 13. MessageBox / TextInput (`MSG_BG`, `MSG_FRAME_TOP`, `MSG_FRAME_BOTTOM`)
// =============================================================================

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MessageBoxView {
    pub title: String,
    pub body: String,
    pub buttons: Vec<String>,
    pub selected: usize,
}

pub fn spawn_message_box_bsa(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: &OblivionBsaAssets,
    view: &MessageBoxView,
) {
    p.spawn(Node {
        width: Val::Px(520.0),
        min_height: Val::Px(240.0),
        position_type: PositionType::Relative,
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::SpaceBetween,
        padding: UiRect::axes(Val::Px(32.0), Val::Px(28.0)),
        row_gap: Val::Px(12.0),
        overflow: Overflow::clip(),
        ..default()
    })
    .with_children(|root| {
        spawn_bsa_bg_or_load(root, bsa, paths::MSG_BG, Color::WHITE);
        root.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                top: Val::Px(0.0),
                height: Val::Px(24.0),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|t| spawn_bsa_bg_or_load(t, bsa, paths::MSG_FRAME_TOP, Color::WHITE));
        root.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                bottom: Val::Px(0.0),
                height: Val::Px(24.0),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|b| spawn_bsa_bg_or_load(b, bsa, paths::MSG_FRAME_BOTTOM, Color::WHITE));

        if !view.title.is_empty() {
            spawn_title(root, kit, &view.title, 20.0, INK_DARK);
        }
        root.spawn(body_text(&view.body, 14.5, INK_BODY));
        root.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            column_gap: Val::Px(12.0),
            ..default()
        })
        .with_children(|bar| {
            for (i, label) in view.buttons.iter().enumerate() {
                let tex = if i == view.selected {
                    paths::BUTTON_SHORT_ON
                } else {
                    paths::BUTTON_SHORT_OFF
                };
                spawn_real_button(bar, Some(bsa), tex, label, 108.0, 32.0, INK_DARK);
            }
        });
    });
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextInputView {
    pub prompt: String,
    pub value: String,
}

pub fn spawn_text_input_bsa(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: &OblivionBsaAssets,
    view: &TextInputView,
) {
    spawn_message_box_bsa(
        p,
        kit,
        bsa,
        &MessageBoxView {
            title: view.prompt.clone(),
            body: if view.value.is_empty() {
                "_".to_string()
            } else {
                format!("{}_", view.value)
            },
            buttons: vec!["Ok".to_string(), "Cancel".to_string()],
            selected: 0,
        },
    );
}
