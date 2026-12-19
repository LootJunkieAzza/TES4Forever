//! Clean Oblivion parchment UI sub-menus ready for Wave 5 live wiring:
//! - Oblivion Dialog (LIVE-hooked from `dialogue_menu.rs` when `oblivion_game()` is true)
//! - Persuasion Wheel (4-wedge Admire / Boast / Joke / Coerce visual wheel)
//! - Tumbler Lockpicking (5-pin brass tumbler visual — LIVE-hooked from `lockpick.rs`)
//! - Alchemy (4 ingredient slots + Mortar & Pestle apparatus + Result potion preview)
//! - Repair (Hammer condition + damaged weapon/armor list + Repair button)
//! - Sleep / Wait (1-24 hour selector bar + Wait / Sleep / Cancel)
//! - Level-Up (+1..+5 Attribute selector for 3 chosen attributes)
//! - Race / Class / Birthsign Chargen parchment selector cards

use super::style::{
    body_text, spawn_badge, spawn_card, spawn_meter, spawn_parchment_shell, spawn_rule,
    spawn_title, OblivionUiKit, BACKDROP_SCRIM, BADGE_TEXT, BORDER_BRONZE, BORDER_WOOD,
    BRASS, BRASS_DARK, CRIMSON, FATIGUE_GREEN, GOLD_ACCENT, INK_BODY, INK_DARK, INK_MUTED,
    MAGICKA_BLUE, PAGE_FILL_INNER, PAGE_HIGHLIGHT, ROW_SELECTED,
};
use bevy::image::CompressedImageFormatSupport;
use bevy::prelude::*;
use fnv_game::oblivion_rpg::{attribute_multiplier, OblivionAttribute};
use fnv_game::oblivion_systems::{LockTier, PersuasionAction, PersuasionWheel};
use nvf_assets::GameData;

// ---- 1. Oblivion Dialog (LIVE-hooked into `dialogue_menu.rs`) ---------------

/// Marker component for the live Oblivion parchment dialogue root.
#[derive(Component)]
pub struct OblivionDialogueRoot;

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

/// Spawn the authentic Oblivion parchment dialogue panel directly from `dialogue_menu.rs`
/// when `oblivion_game()` is true. Attaches real `crate::dialogue::ChoiceButton` markers so
/// mouse clicks route straight through the live dialogue backend.
#[allow(clippy::too_many_arguments)]
pub fn spawn_dialogue_parchment(
    commands: &mut Commands,
    kit: &OblivionUiKit,
    view: &crate::dialogue_menu::MenuView,
    selected: usize,
    list_id: Option<&crate::dialogue::ListId>,
    disposition: u8,
) {
    commands
        .spawn((
            OblivionDialogueRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::FlexEnd,
                justify_content: JustifyContent::Center,
                padding: UiRect::bottom(Val::Px(26.0)),
                ..default()
            },
            GlobalZIndex(92),
            Pickable::IGNORE,
            Name::new("Oblivion parchment dialogue"),
        ))
        .with_children(|root| {
            // Outer parchment dialogue bar along the bottom (classic Oblivion framing).
            root.spawn((
                Node {
                    width: Val::Percent(76.0),
                    max_width: Val::Px(1040.0),
                    max_height: Val::Percent(40.0),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(6.0)),
                    border: UiRect::all(Val::Px(2.5)),
                    border_radius: BorderRadius::all(Val::Px(4.0)),
                    ..default()
                },
                BorderColor::all(BORDER_WOOD),
                BackgroundColor(BORDER_BRONZE),
            ))
            .with_children(|outer| {
                outer
                    .spawn((
                        Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(6.0),
                            padding: UiRect::axes(Val::Px(16.0), Val::Px(10.0)),
                            border: UiRect::all(Val::Px(1.5)),
                            border_radius: BorderRadius::all(Val::Px(3.0)),
                            ..default()
                        },
                        BorderColor::all(BORDER_BRONZE),
                        BackgroundColor(PAGE_HIGHLIGHT.with_alpha(0.96)),
                    ))
                    .with_children(|card| {
                        // Speaker header + Disposition badge + Service icon buttons.
                        card.spawn(Node {
                            width: Val::Percent(100.0),
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|hdr| {
                            hdr.spawn(Node {
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(10.0),
                                ..default()
                            })
                            .with_children(|left| {
                                spawn_title(left, kit, &view.speaker, 22.0, INK_DARK);
                                spawn_badge(
                                    left,
                                    &format!("Disp: {disposition}"),
                                    if disposition >= 70 {
                                        FATIGUE_GREEN
                                    } else if disposition < 35 {
                                        CRIMSON
                                    } else {
                                        GOLD_ACCENT
                                    },
                                    BADGE_TEXT,
                                );
                            });

                            hdr.spawn(Node {
                                column_gap: Val::Px(6.0),
                                ..default()
                            })
                            .with_children(|services| {
                                for svc in ["Persuade", "Barter", "Train", "Repair"] {
                                    spawn_badge(services, svc, PAGE_FILL_INNER, INK_DARK);
                                }
                            });
                        });

                        spawn_rule(card);

                        if let Some(line) = &view.line {
                            card.spawn(body_text(line, 16.0, INK_BODY));
                        }

                        if !view.choices.is_empty() {
                            card.spawn(Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(3.0),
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
                                            padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                                            border: UiRect::all(Val::Px(if is_sel { 1.2 } else { 0.0 })),
                                            border_radius: BorderRadius::all(Val::Px(2.0)),
                                            ..default()
                                        },
                                        BorderColor::all(if is_sel { BORDER_WOOD } else { Color::NONE }),
                                        BackgroundColor(if is_sel { ROW_SELECTED } else { Color::NONE }),
                                    ))
                                    .with_children(|c| {
                                        let color = if row.short {
                                            CRIMSON
                                        } else if row.darkened {
                                            INK_MUTED
                                        } else {
                                            INK_DARK
                                        };
                                        c.spawn(body_text(&row.label, 14.5, color));
                                    });
                                }
                            });
                        }

                        if view.goodbye {
                            card.spawn(body_text("[Tab] Goodbye", 12.5, INK_MUTED));
                        }
                    });
            });
        });
}

// ---- 2. Persuasion Wheel (4-wedge Admire / Boast / Joke / Coerce) -----------

/// Pure UI state model for the 4-wedge Oblivion Persuasion Wheel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersuasionWheelView {
    pub npc_name: String,
    pub disposition: u8,
    pub wedges: [(PersuasionAction, u8); 4],
    pub selected: Option<PersuasionAction>,
}

impl PersuasionWheelView {
    pub fn from_wheel(npc_name: impl Into<String>, wheel: &PersuasionWheel, selected: Option<PersuasionAction>) -> Self {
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

/// Build the 4-wedge parchment Persuasion Wheel UI card.
pub fn spawn_persuasion_wheel(p: &mut ChildSpawnerCommands, kit: &OblivionUiKit, view: &PersuasionWheelView) {
    spawn_card(p, Val::Px(340.0), PAGE_HIGHLIGHT, |c| {
        spawn_title(c, kit, &format!("Persuade: {}", view.npc_name), 20.0, INK_DARK);
        spawn_meter(
            c,
            "Disposition",
            &format!("{} / 100", view.disposition),
            f32::from(view.disposition) / 100.0,
            if view.disposition >= 70 { FATIGUE_GREEN } else { GOLD_ACCENT },
            10.0,
        );
        spawn_rule(c);
        c.spawn(Node {
            width: Val::Percent(100.0),
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(8.0),
            row_gap: Val::Px(8.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|grid| {
            for (action, size) in view.wedges {
                let active = view.selected == Some(action);
                let fill = 25.0 + f32::from(size) * 18.0;
                grid.spawn((
                    Node {
                        width: Val::Px(148.0),
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(8.0)),
                        row_gap: Val::Px(4.0),
                        border: UiRect::all(Val::Px(if active { 2.0 } else { 1.2 })),
                        border_radius: BorderRadius::all(Val::Px(12.0)),
                        ..default()
                    },
                    BorderColor::all(if active { CRIMSON } else { BORDER_WOOD }),
                    BackgroundColor(if active { ROW_SELECTED } else { PAGE_FILL_INNER }),
                ))
                .with_children(|w| {
                    w.spawn(body_text(PersuasionWheelView::action_label(action), 14.5, INK_DARK));
                    spawn_meter(w, "Wedge", &format!("{size} / 4"), fill / 100.0, GOLD_ACCENT, 8.0);
                });
            }
        });
    });
}

// ---- 3. Tumbler Lockpicking (5-pin brass tumbler — LIVE-hooked in `lockpick.rs`) ----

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
            height_frac: if is_set { 0.88 } else { 0.25 + (i as f32 * 0.08).min(0.32) },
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
    pub status: Option<String>,
    pub auto_chance: f32,
}

/// Marker component for the live Oblivion tumbler lockpicking root.
#[derive(Component)]
pub struct OblivionLockpickRoot;

/// Live Bevy UI system rendering Oblivion's parchment + brass 5-pin tumbler lockpicking
/// panel when `oblivion_game()` is true (hooked in `lockpick.rs`, FNV `screen::draw` skipped).
#[allow(clippy::too_many_arguments)]
pub fn draw_lockpick(
    mut commands: Commands,
    screen: Res<crate::lockpick::LockpickScreen>,
    roots: Query<Entity, With<OblivionLockpickRoot>>,
    data: Option<Res<GameData>>,
    mut images: ResMut<Assets<Image>>,
    formats: Option<Res<CompressedImageFormatSupport>>,
    mut kit: Local<OblivionUiKit>,
    mut last_key: Local<Option<String>>,
) {
    let key = screen.0.as_ref().map(|s| {
        format!(
            "{}:{}:{:.0}:{}:{:?}",
            s.name,
            s.game.pins,
            s.game.force_chance(),
            s.game.skill,
            s.status
        )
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

    let set_count = ((s.game.pin / 36.0).floor() as usize).min(5);
    let flags: Vec<bool> = (0..5).map(|i| i < set_count).collect();
    let view = TumblerLockView {
        lock_name: s.name.clone(),
        tier_label: format!("{:?}", s.game.level),
        security_skill: s.game.skill.max(0.0).round() as u32,
        lockpicks: s.game.pins.max(0) as u32,
        pins: tumbler_pin_geometry(LockTier::VeryHard, &flags),
        status: s.status.clone(),
        auto_chance: s.game.force_chance(),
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
            Name::new("Oblivion tumbler lockpick"),
        ))
        .with_children(|r| {
            spawn_parchment_shell(r, &kit, 62.0, 62.0, |page| {
                spawn_lockpick_parchment(page, &kit, &view);
            });
        });
}

/// Build the 5-pin brass tumbler panel inside a parchment container.
pub fn spawn_lockpick_parchment(p: &mut ChildSpawnerCommands, kit: &OblivionUiKit, view: &TumblerLockView) {
    p.spawn(Node {
        width: Val::Percent(100.0),
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        ..default()
    })
    .with_children(|hdr| {
        spawn_title(hdr, kit, &format!("Lock: {}", view.lock_name), 24.0, INK_DARK);
        spawn_badge(hdr, &view.tier_label, CRIMSON, BADGE_TEXT);
    });
    spawn_rule(p);

    // Brass cylinder chamber with 5 tumbler pins.
    p.spawn((
        Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            min_height: Val::Px(210.0),
            padding: UiRect::axes(Val::Px(32.0), Val::Px(18.0)),
            justify_content: JustifyContent::SpaceAround,
            align_items: AlignItems::FlexEnd,
            border: UiRect::all(Val::Px(3.0)),
            border_radius: BorderRadius::all(Val::Px(6.0)),
            ..default()
        },
        BorderColor::all(BRASS_DARK),
        BackgroundColor(Color::srgb(0.18, 0.14, 0.09)),
    ))
    .with_children(|chamber| {
        for pin in view.pins {
            chamber
                .spawn((
                    Node {
                        width: Val::Px(46.0),
                        height: Val::Percent(100.0),
                        position_type: PositionType::Relative,
                        border: UiRect::all(Val::Px(1.5)),
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        align_items: AlignItems::FlexEnd,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BorderColor::all(BRASS_DARK),
                    BackgroundColor(Color::srgb(0.11, 0.08, 0.05)),
                ))
                .with_children(|slot| {
                    // Brass tumbler pin block.
                    slot.spawn((
                        Node {
                            width: Val::Px(32.0),
                            height: Val::Percent((pin.height_frac * 65.0).clamp(18.0, 68.0)),
                            margin: UiRect::bottom(Val::Percent(if pin.is_set { 28.0 } else { 4.0 })),
                            border: UiRect::all(Val::Px(1.5)),
                            border_radius: BorderRadius::all(Val::Px(3.0)),
                            ..default()
                        },
                        BorderColor::all(BORDER_WOOD),
                        BackgroundColor(if pin.is_set { GOLD_ACCENT } else { BRASS }),
                    ));
                });
        }
    });

    if let Some(status) = &view.status {
        p.spawn(body_text(status, 14.0, CRIMSON));
    }

    p.spawn(Node {
        width: Val::Percent(100.0),
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        ..default()
    })
    .with_children(|foot| {
        foot.spawn(body_text(
            format!("Security: {}   |   Lockpicks: {}", view.security_skill, view.lockpicks),
            14.5,
            INK_DARK,
        ));
        foot.spawn(Node {
            column_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|btns| {
            btns.spawn((
                crate::ui_pointer::Button,
                crate::lockpick::screen::LockButton(crate::lockpick::LockpickInput::Force(None)),
                Node {
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                    border: UiRect::all(Val::Px(1.5)),
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    ..default()
                },
                BorderColor::all(BORDER_WOOD),
                BackgroundColor(GOLD_ACCENT),
            ))
            .with_children(|b| {
                b.spawn(body_text(
                    format!("Auto-Attempt [{:.0}%] (F)", view.auto_chance),
                    13.5,
                    INK_DARK,
                ));
            });

            btns.spawn((
                crate::ui_pointer::Button,
                crate::lockpick::screen::LockButton(crate::lockpick::LockpickInput::Exit),
                Node {
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                    border: UiRect::all(Val::Px(1.5)),
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    ..default()
                },
                BorderColor::all(BORDER_WOOD),
                BackgroundColor(PAGE_FILL_INNER),
            ))
            .with_children(|b| {
                b.spawn(body_text("Exit (E / Esc)", 13.5, INK_DARK));
            });
        });
    });
}

// ---- 4. Alchemy (4 ingredient slots + Apparatus + Result preview) -----------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AlchemyView {
    pub mortar_tier: String,
    pub ingredients: [Option<String>; 4],
    pub result_name: Option<String>,
    pub result_effects: Vec<String>,
}

pub fn spawn_alchemy_panel(p: &mut ChildSpawnerCommands, kit: &OblivionUiKit, view: &AlchemyView) {
    spawn_card(p, Val::Percent(100.0), PAGE_HIGHLIGHT, |c| {
        spawn_title(c, kit, "Alchemy Apparatus", 21.0, INK_DARK);
        c.spawn(body_text(
            format!("Mortar & Pestle: {}  |  Alembic  |  Calcinator  |  Retort", view.mortar_tier),
            13.0,
            INK_MUTED,
        ));
        spawn_rule(c);
        c.spawn(Node {
            width: Val::Percent(100.0),
            column_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|slots| {
            for (i, ing) in view.ingredients.iter().enumerate() {
                spawn_card(slots, Val::Percent(25.0), PAGE_FILL_INNER, |s| {
                    s.spawn(body_text(format!("Slot {}", i + 1), 12.0, INK_MUTED));
                    s.spawn(body_text(ing.as_deref().unwrap_or("Empty"), 13.5, INK_DARK));
                });
            }
        });
        spawn_rule(c);
        let preview = view.result_name.as_deref().unwrap_or("Combine 2-4 matching ingredients");
        c.spawn(body_text(format!("Result: {preview}"), 14.5, MAGICKA_BLUE));
        for eff in &view.result_effects {
            c.spawn(body_text(format!("• {eff}"), 13.0, INK_BODY));
        }
    });
}

// ---- 5. Repair (Hammer condition + damaged list + Repair button) ------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RepairView {
    pub hammer_count: u32,
    pub armorer_skill: u8,
    pub items: Vec<(String, f32)>,
}

pub fn spawn_repair_panel(p: &mut ChildSpawnerCommands, kit: &OblivionUiKit, view: &RepairView) {
    spawn_card(p, Val::Percent(100.0), PAGE_HIGHLIGHT, |c| {
        spawn_title(c, kit, "Repair Equipment", 21.0, INK_DARK);
        c.spawn(body_text(
            format!("Repair Hammers: {}  |  Armorer Skill: {}", view.hammer_count, view.armorer_skill),
            13.5,
            INK_MUTED,
        ));
        spawn_rule(c);
        if view.items.is_empty() {
            c.spawn(body_text("All weapons and armor are in pristine condition.", 14.0, FATIGUE_GREEN));
        } else {
            for (name, cond) in &view.items {
                spawn_meter(c, name, &format!("{:.0}%", cond * 100.0), *cond, GOLD_ACCENT, 9.0);
            }
        }
        spawn_badge(c, "Repair Selected", CRIMSON, BADGE_TEXT);
    });
}

// ---- 6. Sleep / Wait (1-24 hour selector) -----------------------------------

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

pub fn spawn_sleep_wait_panel(p: &mut ChildSpawnerCommands, kit: &OblivionUiKit, view: &SleepWaitView) {
    let hrs = view.clamped_hours();
    spawn_card(p, Val::Px(420.0), PAGE_HIGHLIGHT, |c| {
        spawn_title(c, kit, if view.is_sleep { "Sleep" } else { "Wait" }, 22.0, INK_DARK);
        spawn_rule(c);
        spawn_meter(c, "Duration", &format!("{hrs} hr{}", if hrs == 1 { "" } else { "s" }), hrs as f32 / 24.0, GOLD_ACCENT, 12.0);
        c.spawn(Node {
            column_gap: Val::Px(10.0),
            ..default()
        })
        .with_children(|btns| {
            spawn_badge(btns, if view.is_sleep { "Sleep" } else { "Wait" }, CRIMSON, BADGE_TEXT);
            spawn_badge(btns, "Cancel", PAGE_FILL_INNER, INK_DARK);
        });
    });
}

// ---- 7. Level-Up (+1..+5 Attribute selector for 3 chosen attributes) --------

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
    spawn_card(p, Val::Px(460.0), PAGE_HIGHLIGHT, |c| {
        spawn_title(c, kit, &format!("Advance to Level {}", view.next_level), 22.0, INK_DARK);
        c.spawn(body_text(
            format!("Choose 3 attributes ({} / 3 selected)", view.chosen.len()),
            13.5,
            INK_MUTED,
        ));
        spawn_rule(c);
        for attr in OblivionAttribute::ALL {
            let bonus = view.bonus_for(attr);
            let picked = view.chosen.contains(&attr);
            c.spawn((
                Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::SpaceBetween,
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                    border: UiRect::all(Val::Px(if picked { 1.2 } else { 0.0 })),
                    ..default()
                },
                BorderColor::all(if picked { CRIMSON } else { Color::NONE }),
                BackgroundColor(if picked { ROW_SELECTED } else { Color::NONE }),
            ))
            .with_children(|r| {
                r.spawn(body_text(attr.name(), 14.0, INK_DARK));
                r.spawn(body_text(format!("+{bonus}"), 14.0, if picked { CRIMSON } else { INK_MUTED }));
            });
        }
    });
}

// ---- 8. Race / Class / Birthsign Chargen Parchment Cards --------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChargenCardView {
    pub races: Vec<String>,
    pub classes: Vec<String>,
    pub birthsigns: Vec<String>,
    pub selected_race: usize,
    pub selected_class: usize,
    pub selected_birthsign: usize,
}

pub fn spawn_chargen_panel(p: &mut ChildSpawnerCommands, kit: &OblivionUiKit, view: &ChargenCardView) {
    spawn_card(p, Val::Percent(100.0), PAGE_HIGHLIGHT, |c| {
        spawn_title(c, kit, "Character Chronicle", 22.0, INK_DARK);
        spawn_rule(c);
        c.spawn(Node {
            width: Val::Percent(100.0),
            column_gap: Val::Px(10.0),
            ..default()
        })
        .with_children(|cols| {
            for (title, items, sel) in [
                ("Race", &view.races, view.selected_race),
                ("Class", &view.classes, view.selected_class),
                ("Birthsign", &view.birthsigns, view.selected_birthsign),
            ] {
                spawn_card(cols, Val::Percent(33.3), PAGE_FILL_INNER, |card| {
                    spawn_title(card, kit, title, 18.0, INK_DARK);
                    spawn_rule(card);
                    for (i, label) in items.iter().take(6).enumerate() {
                        card.spawn(body_text(
                            if i == sel { format!("◆ {label}") } else { label.clone() },
                            13.5,
                            if i == sel { CRIMSON } else { INK_BODY },
                        ));
                    }
                });
            }
        });
    });
}
