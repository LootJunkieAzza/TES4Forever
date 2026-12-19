//! Oblivion Map & Quest Journal tab: Split parchment layout with Active / Current /
//! Completed quest log on the left and a toggleable World Map / Local Map parchment
//! cartography canvas on the right (real player coordinates, discovered markers,
//! compass rose, and date/time footer — zero black void).

use super::style::{
    body_text, spawn_badge, spawn_card, spawn_rule, spawn_title, OblivionUiKit, BADGE_TEXT,
    BORDER_BRONZE, BORDER_WOOD, CRIMSON, FATIGUE_GREEN, GOLD_ACCENT, INK_BODY, INK_DARK,
    INK_MUTED, MAGICKA_BLUE, MAP_GRID, PAGE_EDGE, PAGE_FILL_INNER, PAGE_FOLD, PAGE_HIGHLIGHT,
    ROW_ALT, ROW_SELECTED,
};
use bevy::prelude::*;
use fnv_sim::FormId;

/// Quest ledger filter sub-tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum QuestFilter {
    #[default]
    Active,
    Current,
    Completed,
}

impl QuestFilter {
    pub const ALL: [QuestFilter; 3] = [Self::Active, Self::Current, Self::Completed];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Active => "Active",
            Self::Current => "Current",
            Self::Completed => "Completed",
        }
    }

    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn step(self, delta: i32) -> Self {
        let idx = (self.index() as i32 + delta).rem_euclid(Self::ALL.len() as i32) as usize;
        Self::ALL[idx]
    }
}

/// Toggle between Cyrodiil World Map and local interior/exterior parchment map.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MapMode {
    #[default]
    World,
    Local,
}

impl MapMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::World => "World Map",
            Self::Local => "Local Map",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::World => Self::Local,
            Self::Local => Self::World,
        }
    }
}

/// One quest row in the Oblivion journal ledger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestRow {
    pub id: FormId,
    pub title: String,
    pub stage: i32,
    pub log_text: String,
    pub is_active: bool,
    pub completed: bool,
    pub failed: bool,
}

/// One map marker plotted inside the cartography frame.
#[derive(Clone, Debug, PartialEq)]
pub struct MapMarkerPin {
    pub name: String,
    /// Normalized `(x, y)` coordinates in `[0.0, 1.0]` inside the parchment map canvas.
    pub u: f32,
    pub v: f32,
    pub discovered: bool,
}

/// Snapshot of quests, location, and map markers.
#[derive(Clone, Debug)]
pub struct JournalMapSnapshot {
    pub quests: Vec<QuestRow>,
    pub location_name: String,
    pub player_coords: [f32; 3],
    pub in_interior: bool,
    pub date_time: String,
    pub markers: Vec<MapMarkerPin>,
}

impl Default for JournalMapSnapshot {
    fn default() -> Self {
        Self {
            quests: Vec::new(),
            location_name: "Cyrodiil".to_string(),
            player_coords: [0.0; 3],
            in_interior: false,
            date_time: "3E 433".to_string(),
            markers: Vec::new(),
        }
    }
}

impl JournalMapSnapshot {
    pub fn filtered_quests(&self, filter: QuestFilter) -> Vec<&QuestRow> {
        self.quests
            .iter()
            .filter(|q| match filter {
                QuestFilter::Active => q.is_active && !q.completed && !q.failed,
                QuestFilter::Current => !q.completed && !q.failed,
                QuestFilter::Completed => q.completed || q.failed,
            })
            .collect()
    }
}

/// Read live quests, current cell/region name, player position, date, and discovered markers.
pub fn read_snapshot(
    script: Option<&crate::script::ScriptState>,
    sim: Option<&crate::sim::SimState>,
    play: Option<&crate::PlayWorld>,
    location: Option<&crate::Location>,
    player: Option<&crate::player::Player>,
    data_state: Option<&crate::pipboy::data::DataState>,
    active_quest_override: Option<FormId>,
) -> JournalMapSnapshot {
    let mut snap = JournalMapSnapshot::default();

    if let Some(p) = player {
        snap.player_coords = p.feet;
    }
    if let Some(loc) = location {
        snap.in_interior = loc.interior.is_some();
        if let Some(pw) = play {
            let name = crate::pipboy::data::place_name(&pw.0, *loc, snap.player_coords);
            if !name.trim().is_empty() {
                snap.location_name = name;
            }
        }
    }
    if let Some(sim_state) = sim {
        if let Ok(cal) = sim_state.world.calendar() {
            snap.date_time = crate::pipboy::data::model::date_time_with(&cal, false);
        }
    }

    if let Some(rt) = script.and_then(|s| s.rt.as_ref()) {
        let g = &rt.game;
        let active_id = active_quest_override
            .or(g.ui.active_quest)
            .or_else(|| {
                data_state
                    .and_then(|ds| ds.active_quest(Some(g)))
                    .map(FormId)
            });

        for (&qid, qstate) in &g.quests {
            if !qstate.running && !qstate.completed && !qstate.failed && qstate.stages_done.is_empty() {
                continue;
            }
            let Some(def) = g.data.quests.get(&qid) else {
                continue;
            };
            let title = def
                .name
                .clone()
                .filter(|n| !n.trim().is_empty())
                .or_else(|| def.edid.clone())
                .unwrap_or_else(|| format!("Quest {:08X}", qid.0));
            let stage = qstate.stage();
            let log_text = def
                .stages
                .get(&stage)
                .and_then(|entries| entries.iter().find_map(|e| e.log.clone()))
                .filter(|t| !t.trim().is_empty())
                .or_else(|| {
                    def.objectives
                        .values()
                        .find_map(|o| o.text.clone())
                        .filter(|t| !t.trim().is_empty())
                })
                .unwrap_or_else(|| "Follow the active journal entry to advance this quest.".to_string());

            snap.quests.push(QuestRow {
                id: qid,
                title,
                stage,
                log_text,
                is_active: active_id == Some(qid),
                completed: qstate.completed,
                failed: qstate.failed,
            });
        }
        snap.quests.sort_by(|a, b| {
            b.is_active
                .cmp(&a.is_active)
                .then_with(|| a.completed.cmp(&b.completed))
                .then_with(|| a.title.cmp(&b.title))
        });
    }

    // Populate real discovered map markers if available around player's worldspace.
    if let (Some(pw), Some(sim_state), Some(loc)) = (play, sim, location) {
        let discovered = data_state.map(|d| d.discovered());
        let world_markers = crate::pipboy::data::read::markers(pw.0.lo, pw.0.schema, sim_state.refs);
        let px = snap.player_coords[0];
        let py = snap.player_coords[1];
        let span = 65_536.0f32;
        for m in world_markers.into_iter().filter(|m| m.world == loc.world).take(24) {
            let is_disc = discovered.is_some_and(|set| set.contains(&m.form)) || (m.flags & 1 != 0);
            if !is_disc {
                continue;
            }
            let u = ((m.pos[0] - px) / span + 0.5).clamp(0.08, 0.92);
            let v = (0.5 - (m.pos[1] - py) / span).clamp(0.08, 0.92);
            snap.markers.push(MapMarkerPin {
                name: m.name,
                u,
                v,
                discovered: is_disc,
            });
        }
    }

    snap
}

/// Clickable marker for quest filter sub-tabs.
#[derive(Component, Clone, Copy, Debug)]
pub struct QuestFilterButton(pub QuestFilter);

/// Clickable marker for quest list rows.
#[derive(Component, Clone, Copy, Debug)]
pub struct QuestRowButton(pub FormId, pub usize);

/// Clickable marker for World / Local map toggle.
#[derive(Component, Clone, Copy, Debug)]
pub struct MapModeButton(pub MapMode);

/// Draw the split parchment Map & Quest Journal page.
pub fn draw(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    snap: &JournalMapSnapshot,
    quest_filter: QuestFilter,
    selected: usize,
    map_mode: MapMode,
) {
    // Main two-pane journal spread.
    p.spawn(Node {
        width: Val::Percent(100.0),
        flex_grow: 1.0,
        min_height: Val::Px(0.0),
        column_gap: Val::Px(12.0),
        overflow: Overflow::clip(),
        ..default()
    })
    .with_children(|spread| {
        // Left page: Quest Ledger.
        spawn_card(spread, Val::Percent(48.0), PAGE_FILL_INNER, |left| {
            left.spawn(Node {
                width: Val::Percent(100.0),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|hdr| {
                spawn_title(hdr, kit, "Quest Journal", 21.0, INK_DARK);
                hdr.spawn(Node {
                    column_gap: Val::Px(4.0),
                    ..default()
                })
                .with_children(|tabs| {
                    for f in QuestFilter::ALL {
                        let active = f == quest_filter;
                        let count = snap.filtered_quests(f).len();
                        tabs.spawn((
                            Node {
                                padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                                border: UiRect::all(Val::Px(1.2)),
                                border_radius: BorderRadius::all(Val::Px(2.0)),
                                ..default()
                            },
                            BorderColor::all(if active { BORDER_WOOD } else { BORDER_BRONZE }),
                            BackgroundColor(if active { CRIMSON } else { PAGE_HIGHLIGHT }),
                            QuestFilterButton(f),
                            Pickable::default(),
                        ))
                        .with_children(|b| {
                            b.spawn(body_text(
                                format!("{} ({count})", f.label()),
                                12.5,
                                if active { BADGE_TEXT } else { INK_DARK },
                            ));
                        })
                        .observe(super::on_quest_filter_click);
                    }
                });
            });
            spawn_rule(left);

            let filtered = snap.filtered_quests(quest_filter);
            if filtered.is_empty() {
                left.spawn(Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    row_gap: Val::Px(6.0),
                    padding: UiRect::all(Val::Px(16.0)),
                    ..default()
                })
                .with_children(|empty| {
                    spawn_title(empty, kit, "Journal Page Blank", 19.0, INK_MUTED);
                    let msg = if snap.quests.is_empty() {
                        "No quests recorded yet. Speak with citizens or explore Cyrodiil to begin your chronicle."
                    } else {
                        "No quests in this category. Switch between Active, Current, and Completed above."
                    };
                    empty.spawn(body_text(msg, 13.5, INK_MUTED));
                });
            } else {
                const VISIBLE: usize = 6;
                let clamped = selected.min(filtered.len() - 1);
                let start = if clamped >= VISIBLE {
                    clamped + 1 - VISIBLE
                } else {
                    0
                };
                left.spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(3.0),
                    ..default()
                })
                .with_children(|list| {
                    for (idx, q) in filtered.iter().enumerate().skip(start).take(VISIBLE) {
                        let is_sel = idx == clamped;
                        list.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                                border: UiRect::all(Val::Px(if is_sel { 1.2 } else { 0.0 })),
                                border_radius: BorderRadius::all(Val::Px(2.0)),
                                ..default()
                            },
                            BorderColor::all(if is_sel { BORDER_WOOD } else { Color::NONE }),
                            BackgroundColor(if is_sel {
                                ROW_SELECTED
                            } else if idx % 2 == 1 {
                                ROW_ALT
                            } else {
                                Color::NONE
                            }),
                            QuestRowButton(q.id, idx),
                            Pickable::default(),
                        ))
                        .with_children(|r| {
                            let prefix = if q.is_active { "◆ " } else { "" };
                            r.spawn(body_text(
                                format!("{prefix}{}", q.title),
                                14.0,
                                if q.is_active { CRIMSON } else { INK_DARK },
                            ));
                            let status = if q.failed {
                                "Failed"
                            } else if q.completed {
                                "Done"
                            } else {
                                "Active"
                            };
                            r.spawn(body_text(
                                format!("{status} (St. {})", q.stage),
                                12.0,
                                INK_MUTED,
                            ));
                        })
                        .observe(super::on_quest_row_click);
                    }
                });

                spawn_rule(left);
                if let Some(q) = filtered.get(clamped) {
                    left.spawn(Node {
                        width: Val::Percent(100.0),
                        flex_grow: 1.0,
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(4.0),
                        padding: UiRect::all(Val::Px(8.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(2.0)),
                        ..default()
                    })
                    .insert(BorderColor::all(BORDER_BRONZE))
                    .insert(BackgroundColor(PAGE_HIGHLIGHT))
                    .with_children(|detail| {
                        detail
                            .spawn(Node {
                                width: Val::Percent(100.0),
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                ..default()
                            })
                            .with_children(|hdr| {
                                detail_title(hdr, &q.title);
                                if q.is_active {
                                    spawn_badge(hdr, "ACTIVE QUEST", CRIMSON, BADGE_TEXT);
                                }
                            });
                        detail.spawn(body_text(&q.log_text, 13.5, INK_BODY));
                    });
                }
            }
        });

        // Right page: Parchment Cartography Frame (World / Local toggle).
        spawn_card(spread, Val::Percent(52.0), PAGE_FILL_INNER, |right| {
            right
                .spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|hdr| {
                    spawn_title(hdr, kit, map_mode.label(), 21.0, INK_DARK);
                    hdr.spawn(Node {
                        column_gap: Val::Px(4.0),
                        ..default()
                    })
                    .with_children(|modes| {
                        for m in [MapMode::World, MapMode::Local] {
                            let active = m == map_mode;
                            modes
                                .spawn((
                                    Node {
                                        padding: UiRect::axes(Val::Px(10.0), Val::Px(3.0)),
                                        border: UiRect::all(Val::Px(1.2)),
                                        border_radius: BorderRadius::all(Val::Px(2.0)),
                                        ..default()
                                    },
                                    BorderColor::all(if active { BORDER_WOOD } else { BORDER_BRONZE }),
                                    BackgroundColor(if active { MAGICKA_BLUE } else { PAGE_HIGHLIGHT }),
                                    MapModeButton(m),
                                    Pickable::default(),
                                ))
                                .with_children(|b| {
                                    b.spawn(body_text(
                                        m.label(),
                                        12.5,
                                        if active { BADGE_TEXT } else { INK_DARK },
                                    ));
                                })
                                .observe(super::on_map_mode_click);
                        }
                    });
                });
            spawn_rule(right);

            // Warm aged parchment cartography frame (never a black void).
            right
                .spawn((
                    Node {
                        width: Val::Percent(100.0),
                        flex_grow: 1.0,
                        position_type: PositionType::Relative,
                        border: UiRect::all(Val::Px(2.0)),
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    BorderColor::all(BORDER_WOOD),
                    BackgroundColor(if map_mode == MapMode::World {
                        PAGE_EDGE
                    } else {
                        PAGE_HIGHLIGHT
                    }),
                ))
                .with_children(|canvas| {
                    // Subtle cartographic grid lines.
                    for frac in [20.0, 40.0, 60.0, 80.0] {
                        canvas.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Percent(frac),
                                top: Val::Px(0.0),
                                width: Val::Px(1.0),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                            BackgroundColor(MAP_GRID),
                        ));
                        canvas.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(0.0),
                                top: Val::Percent(frac),
                                width: Val::Percent(100.0),
                                height: Val::Px(1.0),
                                ..default()
                            },
                            BackgroundColor(MAP_GRID),
                        ));
                    }

                    // Subtle aged border frame shadow inside map.
                    canvas.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(0.0),
                            top: Val::Px(0.0),
                            width: Val::Percent(100.0),
                            height: Val::Px(10.0),
                            ..default()
                        },
                        BackgroundColor(PAGE_FOLD.with_alpha(0.35)),
                    ));
                    canvas.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(0.0),
                            bottom: Val::Px(0.0),
                            width: Val::Percent(100.0),
                            height: Val::Px(10.0),
                            ..default()
                        },
                        BackgroundColor(PAGE_FOLD.with_alpha(0.35)),
                    ));

                    // Compass rose labels on N/E/S/W edges.
                    for (txt, left, right_v, top, bottom) in [
                        ("N", Val::Percent(49.0), Val::Auto, Val::Px(6.0), Val::Auto),
                        ("S", Val::Percent(49.0), Val::Auto, Val::Auto, Val::Px(6.0)),
                        ("W", Val::Px(8.0), Val::Auto, Val::Percent(47.0), Val::Auto),
                        ("E", Val::Auto, Val::Px(8.0), Val::Percent(47.0), Val::Auto),
                    ] {
                        canvas.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left,
                                right: right_v,
                                top,
                                bottom,
                                ..default()
                            },
                        ))
                        .with_children(|n| {
                            n.spawn(body_text(txt, 14.0, CRIMSON));
                        });
                    }

                    // Discovered real map markers.
                    for pin in &snap.markers {
                        canvas.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Percent(pin.u * 100.0 - 1.5),
                                top: Val::Percent(pin.v * 100.0 - 1.5),
                                width: Val::Px(9.0),
                                height: Val::Px(9.0),
                                border: UiRect::all(Val::Px(1.0)),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                            BorderColor::all(BORDER_WOOD),
                            BackgroundColor(if pin.discovered { GOLD_ACCENT } else { INK_MUTED }),
                        ));
                    }

                    // Player marker centered with crimson arrow diamond.
                    canvas.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Percent(48.5),
                            top: Val::Percent(48.0),
                            width: Val::Px(14.0),
                            height: Val::Px(14.0),
                            border: UiRect::all(Val::Px(1.5)),
                            border_radius: BorderRadius::MAX,
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                        BorderColor::all(BADGE_TEXT),
                        BackgroundColor(CRIMSON),
                    ));

                    // Region banner at lower center inside map canvas.
                    canvas.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Percent(18.0),
                            width: Val::Percent(64.0),
                            bottom: Val::Px(26.0),
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                            border: UiRect::all(Val::Px(1.2)),
                            border_radius: BorderRadius::all(Val::Px(3.0)),
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                        BorderColor::all(BORDER_BRONZE),
                        BackgroundColor(PAGE_HIGHLIGHT.with_alpha(0.92)),
                    ))
                    .with_children(|b| {
                        let scope = if snap.in_interior && map_mode == MapMode::Local {
                            "Interior"
                        } else {
                            "Cyrodiil"
                        };
                        b.spawn(body_text(
                            format!("{} - {} ({} markers)", snap.location_name, scope, snap.markers.len()),
                            13.0,
                            INK_DARK,
                        ));
                    });
                });

            // Footer metadata strip inside map card.
            right
                .spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|foot| {
                    foot.spawn(body_text(
                        format!(
                            "Pos: ({:.0}, {:.0}, {:.0})",
                            snap.player_coords[0], snap.player_coords[1], snap.player_coords[2]
                        ),
                        12.5,
                        INK_MUTED,
                    ));
                    foot.spawn(body_text(&snap.date_time, 12.5, FATIGUE_GREEN));
                });
        });
    });
}

fn detail_title(p: &mut ChildSpawnerCommands, title: &str) {
    p.spawn(body_text(title, 15.0, INK_DARK));
}
