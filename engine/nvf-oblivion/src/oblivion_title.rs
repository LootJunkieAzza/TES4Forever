use crate::oblivion_menu::{assets::paths, style::body_text};
use bevy::image::CompressedImageFormatSupport;
use bevy::prelude::*;
#[inline]
fn percent(v: i32) -> Val {
    Val::Percent(v as f32)
}
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use nvf_assets::GameData;
use nvf_play::loading::OblivionLoadingHint;
use nvf_play::main_menu::{Entry, EntryNode, Logo, MainMenu, MenuRoot, OBLIVION_LOGO, OBLIVION_LOGO_SE};
use nvf_play::pause::Page;
use nvf_play::ui_pointer::Button;
use nvf_play::PlaySet;

const INK: Color = Color::srgb(0.24, 0.12, 0.05);

pub(crate) fn install(app: &mut App) {
    app.add_systems(
        Update,
        (sync_title, spawn_loading_hints)
            .in_set(PlaySet::Ui)
            .run_if(nvf_assets::data::oblivion_game),
    )
    .add_systems(Last, cursor.run_if(nvf_assets::data::oblivion_game));
}

fn sync_title(
    mut commands: Commands,
    menu: Option<Res<MainMenu>>,
    roots: Query<Entity, With<MenuRoot>>,
    data: Option<Res<GameData>>,
    mut images: ResMut<Assets<Image>>,
    formats: Option<Res<CompressedImageFormatSupport>>,
) {
    let Some(menu) = menu.as_deref() else { return };
    if !menu.open || !roots.is_empty() {
        return;
    }
    let bc = nvf_play::interface::bc_supported(formats.as_deref());
    let logo = data.as_deref().and_then(|d| {
        nvf_play::interface::texture(OBLIVION_LOGO, d, &mut images, bc)
            .or_else(|| nvf_play::interface::texture(OBLIVION_LOGO_SE, d, &mut images, bc))
    });
    spawn(&mut commands, logo, menu, data.as_deref(), &mut images, bc);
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
        let display = if Entry::ALL[id.0].shown(menu.coop) {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        vis.set_if_neq(
            if *page == Page::Main && Entry::ALL[id.0].shown(menu.coop) {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            },
        );
    }
    for (entry, mut bg) in &mut rows {
        bg.set_if_neq(BackgroundColor(if entry.0 == menu.selected {
            Color::srgba(0.64, 0.34, 0.08, 0.35)
        } else {
            Color::NONE
        }));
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
    let mut root = commands.spawn((
        MenuRoot,
        GlobalZIndex(100),
        BackgroundColor(Color::srgb(0.88, 0.78, 0.58)),
        Node {
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
    ));
    if let Some((image, _)) =
        data.and_then(|d| nvf_play::interface::texture(paths::MAIN_BACKGROUND, d, images, bc))
    {
        root.insert(ImageNode::new(image));
    }
    root.with_children(|p| {
        if let Some((image, size)) = logo {
            p.spawn((
                Logo,
                ImageNode::new(image),
                Node {
                    width: percent(48),
                    max_height: percent(36),
                    aspect_ratio: Some(size.x / size.y.max(1.0)),
                    ..default()
                },
            ));
        } else {
            p.spawn((Logo, body_text("The Elder Scrolls IV: OBLIVION", 32., INK)));
        }
        for (i, e) in Entry::ALL.iter().enumerate() {
            let text = match e {
                Entry::Settings => "Options",
                Entry::New => "New Game",
                _ => e.label(),
            };
            p.spawn((
                Label(i),
                Node {
                    width: percent(38),
                    height: percent(7),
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
            .with_children(|row| {
                row.spawn(body_text(
                    text,
                    24.,
                    if e.enabled(menu.saves, menu.coop) {
                        INK
                    } else {
                        Color::srgb(0.52, 0.42, 0.32)
                    },
                ));
                // Last sibling covers bitmap glyphs, which otherwise block pointer hits.
                row.spawn((
                    EntryNode(i),
                    Button,
                    BackgroundColor(Color::NONE),
                    Node {
                        position_type: PositionType::Absolute,
                        width: percent(100),
                        height: percent(100),
                        ..default()
                    },
                ));
            });
        }
    });
}

#[derive(Component)]
pub(crate) struct Label(usize);

fn band() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: percent(18),
        width: percent(64),
        top: percent(73),
        height: percent(15),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        overflow: Overflow::clip(),
        ..default()
    }
}

pub(crate) fn hint(commands: &mut Commands, root: Entity, text: &str) {
    commands.spawn((band(), ChildOf(root))).with_children(|p| {
        p.spawn(body_text(text, 18., INK));
    });
}

#[test]
fn parchment_hint_inside_lower_frame() {
    assert_eq!(band().top, percent(73));
    assert_eq!(band().height, percent(15));
    assert_eq!(INK, Color::srgb(0.24, 0.12, 0.05));
}
