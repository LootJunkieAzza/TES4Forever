//! Authentic TES IV: Oblivion aged-parchment tabbed journal UI.
//!
//! Strictly gated on `nvf_assets::data::oblivion_game()` from `pipboy.rs`,
//! `dialogue_menu.rs`, and `lockpick.rs` so Fallout: New Vegas and TTW's amber
//! Pip-Boy, Dialogue, and Lockpick menus are 100% untouched.
//!
//! ### Hotkeys
//! - While **playing**: `Tab` opens last tab; `F1` = Stats, `F2` / `I` = Inventory,
//!   `F3` / `M` = Magic, `F4` / `J` = Map & Quests.
//! - While **open**: `1`–`4` or `F1`–`F4` or `I`/`M`/`J` switch tabs; `Left`/`Right`
//!   or `A`/`D` cycle tabs; `Up`/`Down` or `W`/`S` move list selection; `Q`/`E` cycle
//!   category sub-tabs (or toggle World/Local map); `Enter`/`Space` equips item / sets
//!   active spell / sets active quest; `X` drops selected item; `Tab`/`Esc` closes.

pub mod inventory;
pub mod journal_map;
pub mod magic;
pub mod stats;
pub mod style;
pub mod submenus;

#[cfg(test)]
mod tests;

use self::inventory::{InvActionButton, InvCategory, InvCategoryButton, InvRowButton};
use self::journal_map::{MapMode, MapModeButton, QuestFilter, QuestFilterButton, QuestRowButton};
use self::magic::{MagicFilter, MagicFilterButton, SpellRowButton};
use self::style::{
    body_text, spawn_parchment_shell, spawn_rule, spawn_title, OblivionUiKit, BACKDROP_SCRIM,
    BADGE_TEXT, BORDER_BRONZE, BORDER_WOOD, CRIMSON, GOLD_ACCENT, INK_DARK, INK_MUTED,
    PAGE_FILL_INNER, PAGE_HIGHLIGHT,
};
use crate::menu::model::{Command, Mode};
use crate::menu::{ActiveMenu, MenuInput, OpenInventory};
use crate::PlayState;
use bevy::image::CompressedImageFormatSupport;
use bevy::prelude::*;
use fnv_game::oblivion_magic::OblivionMagicData;
use fnv_game::oblivion_rpg::OblivionRpgData;
use fnv_sim::FormId;
use nvf_assets::GameData;

/// The 4 primary Oblivion parchment journal tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OblivionTab {
    Stats,
    #[default]
    Inventory,
    Magic,
    JournalMap,
}

impl OblivionTab {
    pub const ALL: [OblivionTab; 4] = [
        Self::Stats,
        Self::Inventory,
        Self::Magic,
        Self::JournalMap,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Stats => "STATS",
            Self::Inventory => "INVENTORY",
            Self::Magic => "MAGIC",
            Self::JournalMap => "MAP & QUESTS",
        }
    }

    pub const fn hotkey_hint(self) -> &'static str {
        match self {
            Self::Stats => "1",
            Self::Inventory => "2",
            Self::Magic => "3",
            Self::JournalMap => "4",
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

/// Interactive state for the Oblivion parchment journal.
#[derive(Resource, Debug, Default)]
pub struct OblivionMenuState {
    pub tab: OblivionTab,
    pub pending_tab: Option<OblivionTab>,
    pub inv_category: InvCategory,
    pub inv_selected: usize,
    pub magic_filter: MagicFilter,
    pub magic_selected: usize,
    pub active_spell: Option<FormId>,
    pub quest_filter: QuestFilter,
    pub quest_selected: usize,
    pub active_quest: Option<FormId>,
    pub map_mode: MapMode,
    /// Monotonic counter bumped on click/key actions to force an immediate UI redraw.
    pub revision: u64,
    /// Cached item FormID of the currently displayed inventory selection.
    pub selected_item_id: Option<FormId>,
}

impl OblivionMenuState {
    pub fn set_tab(&mut self, tab: OblivionTab) {
        if self.tab != tab {
            self.tab = tab;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub fn bump(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
}

/// Lazy-loaded TES4 `BSGN` / `CLAS` / `SKIL` / `SPEL` / `MGEF` definitions cached once
/// per run on the first Oblivion journal open (zero cost for FNV/TTW).
#[derive(Resource, Default)]
pub struct OblivionMenuCache {
    pub loaded: bool,
    pub rpg: OblivionRpgData,
    pub magic: OblivionMagicData,
}

impl OblivionMenuCache {
    pub fn ensure_loaded(&mut self, play: Option<&crate::PlayWorld>) {
        if self.loaded {
            return;
        }
        let Some(pw) = play else { return };
        self.loaded = true;
        if let Ok(rpg) = OblivionRpgData::load_from_load_order(pw.0.lo, pw.0.schema) {
            self.rpg = rpg;
        }
        if let Ok(magic) = OblivionMagicData::load_from_load_order(pw.0.lo) {
            self.magic = magic;
        }
    }
}

/// Root marker component for the Oblivion parchment journal overlay.
#[derive(Component)]
pub struct OblivionJournalRoot;

/// Bottom tab bar clickable marker.
#[derive(Component, Clone, Copy, Debug)]
pub struct JournalTabButton(pub OblivionTab);

/// Check whether Oblivion journal mode is active for this run.
#[inline]
pub fn is_oblivion() -> bool {
    nvf_assets::data::oblivion_game()
}

/// Register Oblivion journal resources and systems onto `PipBoyPlugin`'s `App`.
pub fn install(app: &mut App) {
    app.init_resource::<OblivionMenuState>()
        .init_resource::<OblivionMenuCache>()
        .init_resource::<OblivionUiKit>()
        .add_systems(
            Update,
            (
                open_hotkeys.run_if(is_oblivion).run_if(in_state(PlayState::Playing)),
                (journal_keys, draw_journal).chain().run_if(is_oblivion),
            )
                .in_set(crate::PlaySet::Ui),
        );
}

/// Direct journal tab hotkeys while playing (`F1` Stats, `F2`/`I` Inventory, `F3`/`M` Magic,
/// `F4`/`J` Map & Quests). Ignores keys when console is open.
fn open_hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    console: Option<Res<crate::console::Console>>,
    mut state: ResMut<OblivionMenuState>,
    mut open_inv: MessageWriter<OpenInventory>,
) {
    if console.is_some_and(|c| c.open) {
        return;
    }
    let target = if keys.just_pressed(KeyCode::F1) {
        Some(OblivionTab::Stats)
    } else if keys.any_just_pressed([KeyCode::F2, KeyCode::KeyI]) {
        Some(OblivionTab::Inventory)
    } else if keys.any_just_pressed([KeyCode::F3, KeyCode::KeyM]) {
        Some(OblivionTab::Magic)
    } else if keys.any_just_pressed([KeyCode::F4, KeyCode::KeyJ]) {
        Some(OblivionTab::JournalMap)
    } else {
        None
    };
    if let Some(tab) = target {
        state.pending_tab = Some(tab);
        state.set_tab(tab);
        open_inv.write(OpenInventory);
    }
}

/// Resolve tab navigation keys (`1`-`4`, `F1`-`F4`, `I`/`M`/`J`, `Left`/`Right`, `A`/`D`)
/// as a pure helper so it is directly unit-testable.
pub fn tab_key_action(current: OblivionTab, key: KeyCode) -> Option<OblivionTab> {
    match key {
        KeyCode::Digit1 | KeyCode::F1 => Some(OblivionTab::Stats),
        KeyCode::Digit2 | KeyCode::F2 | KeyCode::KeyI => Some(OblivionTab::Inventory),
        KeyCode::Digit3 | KeyCode::F3 | KeyCode::KeyM => Some(OblivionTab::Magic),
        KeyCode::Digit4 | KeyCode::F4 | KeyCode::KeyJ => Some(OblivionTab::JournalMap),
        KeyCode::ArrowLeft | KeyCode::KeyA => Some(current.step(-1)),
        KeyCode::ArrowRight | KeyCode::KeyD => Some(current.step(1)),
        _ => None,
    }
}

/// Keyboard input handler while the Oblivion parchment journal is open.
#[allow(clippy::too_many_arguments)]
fn journal_keys(
    keys: Res<ButtonInput<KeyCode>>,
    active: Res<ActiveMenu>,
    mut state: ResMut<OblivionMenuState>,
    mut sim: Option<ResMut<crate::sim::SimState>>,
    mut menu_out: MessageWriter<MenuInput>,
) {
    let is_open = active.0.as_ref().is_some_and(|m| m.mode == Mode::Inventory);
    if !is_open {
        return;
    }
    if let Some(pending) = state.pending_tab.take() {
        state.set_tab(pending);
    }

    if keys.any_just_pressed([KeyCode::Tab, KeyCode::Escape]) {
        menu_out.write(MenuInput(Command::Close));
        return;
    }

    for key in [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::F1,
        KeyCode::F2,
        KeyCode::F3,
        KeyCode::F4,
        KeyCode::KeyI,
        KeyCode::KeyM,
        KeyCode::KeyJ,
        KeyCode::ArrowLeft,
        KeyCode::ArrowRight,
        KeyCode::KeyA,
        KeyCode::KeyD,
    ] {
        if keys.just_pressed(key) {
            if let Some(next) = tab_key_action(state.tab, key) {
                state.set_tab(next);
                return;
            }
        }
    }

    // List movement.
    let step_y = if keys.any_just_pressed([KeyCode::ArrowUp, KeyCode::KeyW]) {
        -1i32
    } else if keys.any_just_pressed([KeyCode::ArrowDown, KeyCode::KeyS]) {
        1i32
    } else {
        0
    };
    if step_y != 0 {
        match state.tab {
            OblivionTab::Inventory => {
                state.inv_selected = (state.inv_selected as i32 + step_y).max(0) as usize;
                state.bump();
            }
            OblivionTab::Magic => {
                state.magic_selected = (state.magic_selected as i32 + step_y).max(0) as usize;
                state.bump();
            }
            OblivionTab::JournalMap => {
                state.quest_selected = (state.quest_selected as i32 + step_y).max(0) as usize;
                state.bump();
            }
            OblivionTab::Stats => {}
        }
    }

    // Sub-tab stepping (`Q` / `E`).
    let step_sub = if keys.just_pressed(KeyCode::KeyQ) {
        -1i32
    } else if keys.just_pressed(KeyCode::KeyE) {
        1i32
    } else {
        0
    };
    if step_sub != 0 {
        match state.tab {
            OblivionTab::Inventory => {
                state.inv_category = state.inv_category.step(step_sub);
                state.inv_selected = 0;
                state.bump();
            }
            OblivionTab::Magic => {
                state.magic_filter = state.magic_filter.step(step_sub);
                state.magic_selected = 0;
                state.bump();
            }
            OblivionTab::JournalMap => {
                state.map_mode = state.map_mode.toggle();
                state.bump();
            }
            OblivionTab::Stats => {}
        }
    }

    // Equip / Use item via real SimState inventory equip toggle.
    if keys.any_just_pressed([KeyCode::Enter, KeyCode::Space]) && state.tab == OblivionTab::Inventory {
        if let (Some(item_id), Some(sim_state)) = (state.selected_item_id, sim.as_deref_mut()) {
            let player = FormId::PLAYER_REF;
            let worn = sim_state
                .world
                .peek(player)
                .and_then(|r| r.inventory.as_ref())
                .is_some_and(|inv| inv.equipped().contains(&item_id));
            let _ = if worn {
                sim_state.world.unequip(player, item_id)
            } else {
                sim_state.world.equip(player, item_id).map(|_| true)
            };
            state.bump();
        }
    }

    if keys.just_pressed(KeyCode::KeyX) && state.tab == OblivionTab::Inventory {
        menu_out.write(MenuInput(Command::Drop));
        state.bump();
    }
}

/// Primary draw system for the Oblivion parchment tabbed journal overlay.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw_journal(
    mut commands: Commands,
    active: Res<ActiveMenu>,
    mut state: ResMut<OblivionMenuState>,
    mut cache: ResMut<OblivionMenuCache>,
    mut kit: ResMut<OblivionUiKit>,
    roots: Query<Entity, With<OblivionJournalRoot>>,
    data: Option<Res<GameData>>,
    mut images: ResMut<Assets<Image>>,
    formats: Option<Res<CompressedImageFormatSupport>>,
    play: Option<Res<crate::PlayWorld>>,
    mut sim: Option<ResMut<crate::sim::SimState>>,
    mut script: Option<ResMut<crate::script::ScriptState>>,
    combat: Option<Res<crate::combat::Combat>>,
    (location, player, data_state): (
        Option<Res<crate::Location>>,
        Option<Res<crate::player::Player>>,
        Option<Res<crate::pipboy::data::DataState>>,
    ),
    mut last_key: Local<Option<(OblivionTab, u64, usize)>>,
) {
    let is_open = active.0.as_ref().is_some_and(|m| m.mode == Mode::Inventory);
    if !is_open {
        if !roots.is_empty() {
            for e in &roots {
                commands.entity(e).despawn();
            }
            *last_key = None;
        }
        return;
    }

    cache.ensure_loaded(play.as_deref());
    kit.ensure_loaded(data.as_deref(), &mut images, formats.as_deref());

    let inv_len = sim
        .as_deref()
        .and_then(|s| s.world.peek(FormId::PLAYER_REF).and_then(|r| r.inventory.as_ref()))
        .map_or(0, |inv| inv.iter().count());
    let draw_key = (state.tab, state.revision, inv_len);
    if *last_key == Some(draw_key) && !roots.is_empty() {
        return;
    }
    *last_key = Some(draw_key);

    for e in &roots {
        commands.entity(e).despawn();
    }

    // Prepare tab data before spawning UI nodes.
    let stats_snap = (state.tab == OblivionTab::Stats)
        .then(|| stats::read_snapshot(sim.as_deref(), script.as_deref(), &cache));
    let inv_data = (state.tab == OblivionTab::Inventory).then(|| {
        inventory::read_snapshot(
            sim.as_deref_mut(),
            script.as_deref_mut(),
            combat.as_deref(),
            &cache,
            state.inv_category,
        )
    });
    if let Some((_, ref filtered)) = inv_data {
        let sel = state.inv_selected.min(filtered.len().saturating_sub(1));
        state.selected_item_id = filtered.get(sel).map(|r| r.id);
    } else {
        state.selected_item_id = None;
    }
    let magic_snap = (state.tab == OblivionTab::Magic)
        .then(|| magic::read_snapshot(script.as_deref(), &cache));
    let journal_snap = (state.tab == OblivionTab::JournalMap).then(|| {
        journal_map::read_snapshot(
            script.as_deref(),
            sim.as_deref(),
            play.as_deref(),
            location.as_deref(),
            player.as_deref(),
            data_state.as_deref(),
            state.active_quest,
        )
    });

    let tab = state.tab;
    let inv_cat = state.inv_category;
    let inv_sel = state.inv_selected;
    let magic_filter = state.magic_filter;
    let magic_sel = state.magic_selected;
    let active_spell = state.active_spell;
    let quest_filter = state.quest_filter;
    let quest_sel = state.quest_selected;
    let map_mode = state.map_mode;

    commands
        .spawn((
            OblivionJournalRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(BACKDROP_SCRIM),
            GlobalZIndex(95),
            Name::new("Oblivion parchment journal"),
        ))
        .with_children(|root| {
            spawn_parchment_shell(root, &kit, 90.0, 88.0, |page| {
                // Top ornamental header bar.
                page.spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    flex_shrink: 0.0,
                    ..default()
                })
                .with_children(|hdr| {
                    spawn_title(hdr, &kit, tab.title(), 28.0, INK_DARK);
                    hdr.spawn(body_text(
                        "Tabs: 1-4 / F1-F4 / Left-Right  |  Close: Tab / Esc",
                        12.5,
                        INK_MUTED,
                    ));
                });

                spawn_rule(page);

                // Active page content area.
                page.spawn(Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    min_height: Val::Px(0.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(8.0),
                    overflow: Overflow::clip(),
                    ..default()
                })
                .with_children(|body| match tab {
                    OblivionTab::Stats => {
                        if let Some(ref snap) = stats_snap {
                            stats::draw(body, &kit, snap);
                        }
                    }
                    OblivionTab::Inventory => {
                        if let Some((ref snap, ref filtered)) = inv_data {
                            inventory::draw(body, &kit, snap, filtered, inv_cat, inv_sel);
                        }
                    }
                    OblivionTab::Magic => {
                        if let Some(ref snap) = magic_snap {
                            magic::draw(body, &kit, snap, magic_filter, magic_sel, active_spell);
                        }
                    }
                    OblivionTab::JournalMap => {
                        if let Some(ref snap) = journal_snap {
                            journal_map::draw(body, &kit, snap, quest_filter, quest_sel, map_mode);
                        }
                    }
                });

                spawn_rule(page);

                // Bottom Oblivion journal tab bar (STATS | INVENTORY | MAGIC | MAP & QUESTS).
                page.spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(14.0),
                    flex_shrink: 0.0,
                    padding: UiRect::top(Val::Px(2.0)),
                    ..default()
                })
                .with_children(|bar| {
                    for t in OblivionTab::ALL {
                        let is_active = t == tab;
                        bar.spawn((
                            Node {
                                padding: UiRect::axes(Val::Px(22.0), Val::Px(7.0)),
                                border: UiRect::all(Val::Px(if is_active { 2.0 } else { 1.4 })),
                                border_radius: BorderRadius::all(Val::Px(4.0)),
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(6.0),
                                ..default()
                            },
                            BorderColor::all(if is_active { GOLD_ACCENT } else { BORDER_WOOD }),
                            BackgroundColor(if is_active { CRIMSON } else { PAGE_FILL_INNER }),
                            JournalTabButton(t),
                            Pickable::default(),
                        ))
                        .with_children(|btn| {
                            btn.spawn(body_text(
                                format!("[{}] {}", t.hotkey_hint(), t.title()),
                                15.0,
                                if is_active { BADGE_TEXT } else { INK_DARK },
                            ));
                        })
                        .observe(on_tab_click);
                    }
                });
            });
        });
}

// ---- Pointer observers for tabs, sub-tabs, rows & actions -------------------

fn on_tab_click(
    click: On<PointerClick>,
    btns: Query<&JournalTabButton>,
    mut state: ResMut<OblivionMenuState>,
) {
    if let Ok(b) = btns.get(click.entity) {
        state.set_tab(b.0);
    }
}

pub(crate) fn on_inv_category_click(
    click: On<PointerClick>,
    btns: Query<&InvCategoryButton>,
    mut state: ResMut<OblivionMenuState>,
) {
    if let Ok(b) = btns.get(click.entity) {
        state.inv_category = b.0;
        state.inv_selected = 0;
        state.bump();
    }
}

pub(crate) fn on_inv_row_click(
    click: On<PointerClick>,
    btns: Query<&InvRowButton>,
    mut state: ResMut<OblivionMenuState>,
) {
    if let Ok(b) = btns.get(click.entity) {
        state.inv_selected = b.0;
        state.bump();
    }
}

pub(crate) fn on_inv_action_click(
    click: On<PointerClick>,
    btns: Query<&InvActionButton>,
    mut state: ResMut<OblivionMenuState>,
    mut sim: Option<ResMut<crate::sim::SimState>>,
    mut menu_out: MessageWriter<MenuInput>,
) {
    let Ok(btn) = btns.get(click.entity) else { return };
    match *btn {
        InvActionButton::EquipUse => {
            if let (Some(item_id), Some(sim_state)) = (state.selected_item_id, sim.as_deref_mut()) {
                let player = FormId::PLAYER_REF;
                let worn = sim_state
                    .world
                    .peek(player)
                    .and_then(|r| r.inventory.as_ref())
                    .is_some_and(|inv| inv.equipped().contains(&item_id));
                let _ = if worn {
                    sim_state.world.unequip(player, item_id)
                } else {
                    sim_state.world.equip(player, item_id).map(|_| true)
                };
                state.bump();
            }
        }
        InvActionButton::Drop => {
            menu_out.write(MenuInput(Command::Drop));
            state.bump();
        }
        InvActionButton::Repair => {
            // Wave 5 opens the live Repair sub-menu from this button.
            state.bump();
        }
    }
}

pub(crate) fn on_magic_filter_click(
    click: On<PointerClick>,
    btns: Query<&MagicFilterButton>,
    mut state: ResMut<OblivionMenuState>,
) {
    if let Ok(b) = btns.get(click.entity) {
        state.magic_filter = b.0;
        state.magic_selected = 0;
        state.bump();
    }
}

pub(crate) fn on_spell_row_click(
    click: On<PointerClick>,
    btns: Query<&SpellRowButton>,
    mut state: ResMut<OblivionMenuState>,
) {
    if let Ok(b) = btns.get(click.entity) {
        state.magic_selected = b.1;
        state.active_spell = Some(b.0);
        state.bump();
    }
}

pub(crate) fn on_quest_filter_click(
    click: On<PointerClick>,
    btns: Query<&QuestFilterButton>,
    mut state: ResMut<OblivionMenuState>,
) {
    if let Ok(b) = btns.get(click.entity) {
        state.quest_filter = b.0;
        state.quest_selected = 0;
        state.bump();
    }
}

pub(crate) fn on_quest_row_click(
    click: On<PointerClick>,
    btns: Query<&QuestRowButton>,
    mut state: ResMut<OblivionMenuState>,
) {
    if let Ok(b) = btns.get(click.entity) {
        state.quest_selected = b.1;
        state.active_quest = Some(b.0);
        state.bump();
    }
}

pub(crate) fn on_map_mode_click(
    click: On<PointerClick>,
    btns: Query<&MapModeButton>,
    mut state: ResMut<OblivionMenuState>,
) {
    if let Ok(b) = btns.get(click.entity) {
        state.map_mode = b.0;
        state.bump();
    }
}

// Keep unused palette imports from producing warnings if layout shifts.
#[allow(dead_code)]
fn _palette_keep() {
    let _ = (BORDER_BRONZE, PAGE_HIGHLIGHT);
}
