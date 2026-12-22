use crate::oblivion_menu::{assets::paths, style::{body_text, SerifLabel}};
use bevy::image::CompressedImageFormatSupport;
use bevy::prelude::*;
#[inline]
fn percent(v: f32) -> Val {
    Val::Percent(v)
}
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use nvf_assets::GameData;
use nvf_play::loading::OblivionLoadingHint;
use nvf_play::main_menu::{Entry, EntryNode, Logo, MainMenu, MenuRoot, OBLIVION_LOGO, OBLIVION_LOGO_SE};
use nvf_play::pause::Page;
use nvf_play::ui_pointer::Button;
use nvf_play::PlaySet;

const INK: Color = Color::srgb(0.24, 0.12, 0.05);
const INK_SELECTED: Color = Color::srgb(0.56, 0.12, 0.04);
const INK_DISABLED: Color = Color::srgb(0.48, 0.39, 0.28);
const LEATHER_TINT: Color = Color::srgb(0.68, 0.56, 0.44);

/// Cyrodiil world map crop centered on Imperial City & Lake Rumare (`2048x2048` DDS).
const MAP_CROP_RECT: Rect = Rect {
    min: Vec2::new(560.0, 680.0),
    max: Vec2::new(1480.0, 1180.0),
};

/// Usable parchment bounds of `menus/map/world/cyrodiil_full.dds` (`2048x1675`,
/// excluding the bottom dark padding strip).
const MAP_VALID_WIDTH: f32 = 2048.0;
const MAP_VALID_HEIGHT: f32 = 1675.0;

/// Authentic 2006 Oblivion looping parchment-map video path (present in original 2006 Data,
/// absent in Remastered `ObvData`, in which case [`animate_title_backdrop`] gently pans and
/// zooms across [`paths::MAP_CYRODIIL`]).
const MAP_LOOP_BIK: &str = "video\\map loop.bik";

/// Computes a smoothly drifting, gently breathing parchment-map crop rectangle for the
/// animated Oblivion Main Menu background at `elapsed` seconds.
pub(crate) fn title_map_drift_rect(elapsed: f32) -> Rect {
    let t = if elapsed.is_finite() { elapsed.max(0.0) } else { 0.0 };
    // Slow Lissajous drift across central Cyrodiil (~48s horizontal, ~63s vertical)
    // with a subtle ~5% breathing zoom, always staying inside the valid map texture.
    let zoom = 1.0 + 0.05 * (t * 0.11).sin();
    let base_w = MAP_CROP_RECT.width();
    let base_h = MAP_CROP_RECT.height();
    let half_w = (base_w * 0.5 / zoom).clamp(320.0, MAP_VALID_WIDTH * 0.45);
    let half_h = (base_h * 0.5 / zoom).clamp(180.0, MAP_VALID_HEIGHT * 0.45);

    let cx = 1020.0 + 210.0 * (t * 0.13).sin();
    let cy = 890.0 + 135.0 * (t * 0.097 + 0.6).cos();

    let cx = cx.clamp(half_w + 16.0, MAP_VALID_WIDTH - half_w - 16.0);
    let cy = cy.clamp(half_h + 16.0, MAP_VALID_HEIGHT - half_h - 16.0);
    Rect {
        min: Vec2::new(cx - half_w, cy - half_h),
        max: Vec2::new(cx + half_w, cy + half_h),
    }
}

/// Marker on the full-bleed Cyrodiil parchment map backdrop behind the Oblivion Main Menu.
#[derive(Component)]
struct TitleMapBackdrop;

/// Animation clock for the gently panning Oblivion Main Menu parchment backdrop.
#[derive(Resource, Default)]
struct TitleMapDrift {
    elapsed: f32,
}

/// Interior leather slice of `main_background.dds` (`1024x1024`), excluding corner stamps.
const LEATHER_STRIP_RECT: Rect = Rect {
    min: Vec2::new(140.0, 140.0),
    max: Vec2::new(884.0, 320.0),
};

#[derive(Component)]
pub(crate) struct Label(usize);

#[derive(Component)]
pub(crate) struct EntryLabelText(usize);

#[derive(Component)]
struct CreditsBtn;

#[derive(Component)]
struct CreditsModal;

/// Authentic 2006 Oblivion title label for each `MainMenu` entry.
pub(crate) fn title_entry_label(e: Entry) -> &'static str {
    match e {
        Entry::Continue => "Continue",
        Entry::New => "New",
        Entry::Load => "Load",
        Entry::Settings => "Options",
        Entry::Quit => "Exit",
        _ => e.label(),
    }
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<TitleMapDrift>()
        .add_observer(on_credits_click)
        .add_observer(on_credits_close_click)
        .add_systems(
            Update,
            (sync_title, animate_title_backdrop, horizontal_nav, spawn_loading_hints)
                .in_set(PlaySet::Ui)
                .run_if(nvf_assets::data::oblivion_game),
        )
        .add_systems(Last, cursor.run_if(nvf_assets::data::oblivion_game));
}

/// Smoothly drifts and subtly zooms the Cyrodiil parchment map behind the Main Menu logo
/// and horizontal bar, matching the gentle motion of Oblivion's `Map loop.bik`.
fn animate_title_backdrop(
    time: Res<Time>,
    menu: Option<Res<MainMenu>>,
    mut drift: ResMut<TitleMapDrift>,
    mut backdrops: Query<&mut ImageNode, With<TitleMapBackdrop>>,
) {
    if !menu.as_deref().is_some_and(|m| m.open) {
        return;
    }
    let dt = time.delta_secs();
    if dt.is_finite() && dt > 0.0 {
        drift.elapsed += dt.min(0.1);
    }
    let rect = title_map_drift_rect(drift.elapsed);
    for mut img in &mut backdrops {
        img.rect = Some(rect);
    }
}

fn sync_title(
    mut commands: Commands,
    menu: Option<Res<MainMenu>>,
    roots: Query<Entity, With<MenuRoot>>,
    credits: Query<Entity, With<CreditsModal>>,
    data: Option<Res<GameData>>,
    mut images: ResMut<Assets<Image>>,
    formats: Option<Res<CompressedImageFormatSupport>>,
) {
    let Some(menu) = menu.as_deref() else { return };
    if !menu.open {
        for e in &credits {
            commands.entity(e).try_despawn();
        }
        return;
    }
    if !roots.is_empty() {
        return;
    }
    let bc = nvf_play::interface::bc_supported(formats.as_deref());
    let logo = data.as_deref().and_then(|d| {
        nvf_play::interface::texture(OBLIVION_LOGO, d, &mut images, bc)
            .or_else(|| nvf_play::interface::texture(OBLIVION_LOGO_SE, d, &mut images, bc))
    });
    spawn(&mut commands, logo, menu, data.as_deref(), &mut images, bc);
}

/// Supports authentic horizontal `Left` / `Right` navigation across the bottom menu bar
/// alongside `main_menu`'s `Up` / `Down` and pointer clicks, plus `Esc` closing Credits.
fn horizontal_nav(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut menu: Option<ResMut<MainMenu>>,
    page: Option<Res<Page>>,
    credits: Query<Entity, With<CreditsModal>>,
) {
    let Some(menu) = menu.as_deref_mut() else { return };
    if !menu.open || page.as_deref().is_some_and(|p| *p != Page::Main) {
        return;
    }
    if !credits.is_empty() {
        if keys.just_pressed(KeyCode::Escape) || keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
            for e in &credits {
                commands.entity(e).try_despawn();
            }
        }
        return;
    }
    let delta = if keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::KeyA) {
        -1
    } else if keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::KeyD) {
        1
    } else {
        0
    };
    if delta != 0 {
        menu.selected = nvf_play::main_menu::step(menu.selected, delta, menu.saves, menu.coop);
    }
}

fn on_credits_click(
    click: On<PointerClick>,
    btns: Query<&CreditsBtn>,
    existing: Query<Entity, With<CreditsModal>>,
    mut commands: Commands,
) {
    if btns.get(click.entity).is_err() {
        return;
    }
    if !existing.is_empty() {
        for e in &existing {
            commands.entity(e).try_despawn();
        }
        return;
    }
    commands
        .spawn((
            CreditsModal,
            GlobalZIndex(125),
            Button,
            Pickable::default(),
            BackgroundColor(Color::srgba(0.06, 0.04, 0.02, 0.72)),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.0),
                height: percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn((
                BackgroundColor(Color::srgb(0.91, 0.84, 0.70)),
                BorderColor::all(Color::srgb(0.36, 0.24, 0.11)),
                Node {
                    width: Val::Px(520.0),
                    padding: UiRect::axes(Val::Px(30.0), Val::Px(24.0)),
                    border: UiRect::all(Val::Px(3.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(12.0),
                    ..default()
                },
            ))
            .with_children(|card| {
                card.spawn(body_text("The Elder Scrolls IV: Oblivion", 24.0, INK));
                card.spawn(body_text(
                    "Original Game by Bethesda Game Studios (2006)\nRunning natively on the NVForever Engine",
                    15.5,
                    INK,
                ));
                card.spawn(body_text("Click anywhere or press Esc to return", 13.5, INK_DISABLED));
            });
        });
}

fn on_credits_close_click(
    click: On<PointerClick>,
    modals: Query<Entity, With<CreditsModal>>,
    mut commands: Commands,
) {
    if modals.get(click.entity).is_ok() {
        for e in &modals {
            commands.entity(e).try_despawn();
        }
    }
}

fn spawn_loading_hints(
    mut commands: Commands,
    added: Query<(Entity, &OblivionLoadingHint), Added<OblivionLoadingHint>>,
) {
    for (root, h) in &added {
        hint(&mut commands, root, &h.0);
    }
}

pub(crate) fn cursor(
    menu: Res<MainMenu>,
    mut windows: Query<&mut CursorOptions, With<PrimaryWindow>>,
    page: Res<Page>,
    mut labels: Query<(&Label, &mut Visibility, &mut Node)>,
    mut rows: Query<(&EntryNode, &mut BackgroundColor)>,
    mut texts: Query<(&EntryLabelText, &mut SerifLabel)>,
) {
    if !menu.open {
        return;
    }
    for mut cursor in &mut windows {
        if !cursor.visible || cursor.grab_mode != CursorGrabMode::None {
            cursor.visible = true;
            cursor.grab_mode = CursorGrabMode::None;
        }
    }
    for (id, mut vis, mut node) in &mut labels {
        let shown = Entry::ALL[id.0].shown(menu.coop);
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
        vis.set_if_neq(if *page == Page::Main && shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (entry, mut bg) in &mut rows {
        let selected = entry.0 == menu.selected && Entry::ALL[entry.0].enabled(menu.saves, menu.coop);
        bg.set_if_neq(BackgroundColor(if selected {
            Color::srgba(0.66, 0.36, 0.10, 0.24)
        } else {
            Color::NONE
        }));
    }
    for (label_id, mut serif) in &mut texts {
        let e = Entry::ALL[label_id.0];
        let want = if !e.enabled(menu.saves, menu.coop) {
            INK_DISABLED
        } else if label_id.0 == menu.selected {
            INK_SELECTED
        } else {
            INK
        };
        if serif.color != want {
            serif.color = want;
        }
    }
}

pub(crate) fn spawn(
    commands: &mut Commands,
    logo: Option<(Handle<Image>, Vec2)>,
    menu: &MainMenu,
    data: Option<&GameData>,
    images: &mut Assets<Image>,
    bc: bool,
) {
    let map_tex = data.and_then(|d| nvf_play::interface::texture(paths::MAP_CYRODIIL, d, images, bc));
    let leather_tex =
        data.and_then(|d| nvf_play::interface::texture(paths::MAIN_BACKGROUND, d, images, bc));
    let edge_top =
        data.and_then(|d| nvf_play::interface::texture(paths::GEN_EDGE_TOP, d, images, bc));
    let edge_bot =
        data.and_then(|d| nvf_play::interface::texture(paths::GEN_EDGE_BOTTOM, d, images, bc));

    commands
        .spawn((
            MenuRoot,
            GlobalZIndex(100),
            BackgroundColor(Color::srgb(0.86, 0.77, 0.60)),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.0),
                height: percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                overflow: Overflow::clip(),
                ..default()
            },
        ))
        .with_children(|root| {
            // Full-bleed animated Cyrodiil parchment map drifting smoothly over Imperial City & Lake Rumare.
            let _has_map_loop_bik = data.is_some_and(|d| d.vfs.exists(MAP_LOOP_BIK));
            if let Some((map_img, _)) = map_tex {
                root.spawn((
                    TitleMapBackdrop,
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(0.0),
                        top: percent(10.0),
                        width: percent(100.0),
                        height: percent(78.0),
                        ..default()
                    },
                    ImageNode {
                        rect: Some(title_map_drift_rect(0.0)),
                        image_mode: NodeImageMode::Stretch,
                        ..ImageNode::new(map_img)
                    },
                    Pickable::IGNORE,
                ));
            }

            // ---- Top Dark-Brown Leather Band + Gold Laurel Trim ----
            root.spawn((
                Node {
                    width: percent(100.0),
                    height: percent(11.0),
                    position_type: PositionType::Relative,
                    flex_shrink: 0.0,
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.24, 0.14, 0.07)),
                ZIndex(2),
                Pickable::IGNORE,
            ))
            .with_children(|top_bar| {
                if let Some((tex, _)) = &leather_tex {
                    top_bar.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            width: percent(100.0),
                            height: percent(100.0),
                            ..default()
                        },
                        ImageNode {
                            rect: Some(LEATHER_STRIP_RECT),
                            color: LEATHER_TINT,
                            image_mode: NodeImageMode::Stretch,
                            ..ImageNode::new(tex.clone())
                        },
                        Pickable::IGNORE,
                    ));
                }
                if let Some((tex, _)) = &edge_top {
                    top_bar.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(0.0),
                            right: Val::Px(0.0),
                            bottom: Val::Px(0.0),
                            height: Val::Px(26.0),
                            ..default()
                        },
                        ImageNode {
                            image_mode: NodeImageMode::Stretch,
                            ..ImageNode::new(tex.clone())
                        },
                        Pickable::IGNORE,
                    ));
                }
            });

            // ---- Center Cyrodiil Canvas: Centered Oblivion Logo + Bottom Horizontal Menu Row ----
            root.spawn((
                Node {
                    width: percent(100.0),
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceBetween,
                    padding: UiRect {
                        top: percent(8.0),
                        bottom: Val::Px(14.0),
                        left: percent(6.0),
                        right: percent(6.0),
                    },
                    ..default()
                },
                ZIndex(3),
            ))
            .with_children(|center| {
                if let Some((image, size)) = logo {
                    center.spawn((
                        Logo,
                        ImageNode::new(image),
                        Node {
                            width: percent(46.0),
                            max_height: percent(34.0),
                            aspect_ratio: Some(size.x / size.y.max(1.0)),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                } else {
                    center.spawn((Logo, body_text("The Elder Scrolls IV: OBLIVION", 34.0, INK)));
                }

                // Authentic 2006 horizontal bottom row: Continue  New  Load  Options  Credits  Exit
                center
                    .spawn(Node {
                        width: percent(86.0),
                        min_height: Val::Px(46.0),
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::SpaceEvenly,
                        column_gap: Val::Px(18.0),
                        ..default()
                    })
                    .with_children(|bar| {
                        for (i, e) in Entry::ALL.iter().enumerate() {
                            if *e == Entry::Quit {
                                // Insert authentic 2006 "Credits" right before "Exit".
                                bar.spawn((
                                    CreditsBtn,
                                    Button,
                                    Pickable::default(),
                                    BackgroundColor(Color::NONE),
                                    Node {
                                        padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                                        align_items: AlignItems::Center,
                                        justify_content: JustifyContent::Center,
                                        border_radius: BorderRadius::all(Val::Px(3.0)),
                                        ..default()
                                    },
                                ))
                                .with_children(|c| {
                                    c.spawn((body_text("Credits", 22.0, INK), Pickable::IGNORE));
                                });
                            }
                            let enabled = e.enabled(menu.saves, menu.coop);
                            let selected = i == menu.selected && enabled;
                            bar.spawn((
                                Label(i),
                                Node {
                                    position_type: PositionType::Relative,
                                    padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                                    align_items: AlignItems::Center,
                                    justify_content: JustifyContent::Center,
                                    display: if e.shown(menu.coop) {
                                        Display::Flex
                                    } else {
                                        Display::None
                                    },
                                    ..default()
                                },
                                Visibility::Inherited,
                            ))
                            .with_children(|item| {
                                item.spawn((
                                    EntryLabelText(i),
                                    body_text(
                                        title_entry_label(*e),
                                        22.0,
                                        if !enabled {
                                            INK_DISABLED
                                        } else if selected {
                                            INK_SELECTED
                                        } else {
                                            INK
                                        },
                                    ),
                                    Pickable::IGNORE,
                                ));
                                // Full hit-area overlay captures pointer hover & clicks over bitmap glyphs.
                                item.spawn((
                                    EntryNode(i),
                                    Button,
                                    Pickable::default(),
                                    BackgroundColor(if selected {
                                        Color::srgba(0.66, 0.36, 0.10, 0.24)
                                    } else {
                                        Color::NONE
                                    }),
                                    Node {
                                        position_type: PositionType::Absolute,
                                        left: Val::Px(0.0),
                                        top: Val::Px(0.0),
                                        width: percent(100.0),
                                        height: percent(100.0),
                                        border_radius: BorderRadius::all(Val::Px(3.0)),
                                        ..default()
                                    },
                                ));
                            });
                        }
                    });
            });

            // ---- Bottom Dark-Brown Leather Band + Gold Laurel Trim ----
            root.spawn((
                Node {
                    width: percent(100.0),
                    height: percent(12.0),
                    position_type: PositionType::Relative,
                    flex_shrink: 0.0,
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.24, 0.14, 0.07)),
                ZIndex(2),
                Pickable::IGNORE,
            ))
            .with_children(|bot_bar| {
                if let Some((tex, _)) = &leather_tex {
                    bot_bar.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            width: percent(100.0),
                            height: percent(100.0),
                            ..default()
                        },
                        ImageNode {
                            rect: Some(LEATHER_STRIP_RECT),
                            color: LEATHER_TINT,
                            image_mode: NodeImageMode::Stretch,
                            ..ImageNode::new(tex.clone())
                        },
                        Pickable::IGNORE,
                    ));
                }
                if let Some((tex, _)) = &edge_bot {
                    bot_bar.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(0.0),
                            right: Val::Px(0.0),
                            top: Val::Px(0.0),
                            height: Val::Px(26.0),
                            ..default()
                        },
                        ImageNode {
                            image_mode: NodeImageMode::Stretch,
                            ..ImageNode::new(tex.clone())
                        },
                        Pickable::IGNORE,
                    ));
                }
            });
        });
}

fn band() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: percent(18.0),
        width: percent(64.0),
        top: percent(73.0),
        height: percent(15.0),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        overflow: Overflow::clip(),
        ..default()
    }
}

pub(crate) fn hint(commands: &mut Commands, root: Entity, text: &str) {
    commands.spawn((band(), ChildOf(root))).with_children(|p| {
        p.spawn(body_text(text, 18.0, INK));
    });
}

#[test]
fn parchment_hint_inside_lower_frame() {
    assert_eq!(band().top, percent(73.0));
    assert_eq!(band().height, percent(15.0));
    assert_eq!(INK, Color::srgb(0.24, 0.12, 0.05));
}

#[test]
fn oblivion_title_uses_authentic_2006_button_labels() {
    assert_eq!(title_entry_label(Entry::Continue), "Continue");
    assert_eq!(title_entry_label(Entry::New), "New");
    assert_eq!(title_entry_label(Entry::Load), "Load");
    assert_eq!(title_entry_label(Entry::Settings), "Options");
    assert_eq!(title_entry_label(Entry::Quit), "Exit");
}

#[test]
fn title_map_drift_animates_smoothly_within_valid_parchment_bounds() {
    let r0 = title_map_drift_rect(0.0);
    let r1 = title_map_drift_rect(12.0);
    let r2 = title_map_drift_rect(25.0);
    assert_ne!(r0.min, r1.min, "title backdrop should pan over time");
    assert_ne!(r1.max, r2.max, "title backdrop should continue drifting");
    for r in [r0, r1, r2, title_map_drift_rect(123.4), title_map_drift_rect(f32::NAN)] {
        assert!(r.min.x >= 0.0 && r.max.x <= MAP_VALID_WIDTH);
        assert!(r.min.y >= 0.0 && r.max.y <= MAP_VALID_HEIGHT);
        assert!(r.width() > 600.0 && r.height() > 350.0);
    }
}
