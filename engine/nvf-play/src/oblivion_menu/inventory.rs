//! Oblivion Inventory Journal tab: Category sub-tabs (All | Weapons | Armor & Clothing |
//! Alchemy & Potions | Misc & Keys), live player inventory rows from `SimState`, item
//! detail pane (Weight, Value, Damage / AR, Condition %, Charges / Effects), and footer
//! strip (Encumbrance, Gold, AR, HP, Equip / Use / Drop / Repair hints).

use super::style::{
    self, body_text, spawn_badge, spawn_card, spawn_meter, spawn_rule, spawn_title,
    OblivionUiKit, BADGE_TEXT, BORDER_BRONZE, BORDER_WOOD, CRIMSON, FATIGUE_GREEN,
    GOLD_ACCENT, HEALTH_RED, INK_BODY, INK_DARK, INK_MUTED, PAGE_FILL_INNER,
    PAGE_HIGHLIGHT, ROW_ALT, ROW_SELECTED,
};
use super::OblivionMenuCache;
use bevy::prelude::*;
use fnv_game::oblivion_scripts::GOLD_001;
use fnv_sim::forms::ItemKind;
use fnv_sim::FormId;

/// Oblivion inventory sub-tab categories.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InvCategory {
    #[default]
    All,
    Weapons,
    ArmorClothing,
    AlchemyPotions,
    MiscKeys,
}

impl InvCategory {
    pub const ALL: [InvCategory; 5] = [
        Self::All,
        Self::Weapons,
        Self::ArmorClothing,
        Self::AlchemyPotions,
        Self::MiscKeys,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Weapons => "Weapons",
            Self::ArmorClothing => "Armor & Clothing",
            Self::AlchemyPotions => "Alchemy & Potions",
            Self::MiscKeys => "Misc & Keys",
        }
    }

    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn matches(self, kind: Option<ItemKind>) -> bool {
        match self {
            Self::All => true,
            Self::Weapons => matches!(kind, Some(ItemKind::Weapon | ItemKind::Ammo)),
            Self::ArmorClothing => matches!(kind, Some(ItemKind::Armor)),
            Self::AlchemyPotions => matches!(kind, Some(ItemKind::Aid)),
            Self::MiscKeys => matches!(
                kind,
                Some(
                    ItemKind::Misc
                        | ItemKind::Key
                        | ItemKind::Book
                        | ItemKind::Note
                        | ItemKind::Light
                        | ItemKind::ItemMod
                        | ItemKind::CasinoChip
                        | ItemKind::CaravanCard
                        | ItemKind::CaravanMoney
                ) | None
            ),
        }
    }

    pub fn step(self, delta: i32) -> Self {
        let idx = (self.index() as i32 + delta).rem_euclid(Self::ALL.len() as i32) as usize;
        Self::ALL[idx]
    }
}

/// One live inventory row rendered in the Oblivion parchment list.
#[derive(Clone, Debug, PartialEq)]
pub struct InvItemRow {
    pub id: FormId,
    pub name: String,
    pub count: i32,
    pub kind: Option<ItemKind>,
    pub equipped: bool,
    pub weight: f32,
    pub value: i32,
    pub damage: Option<i32>,
    pub armor_rating: Option<f32>,
    pub condition: Option<f32>,
    pub charges: Option<String>,
    pub effects: Option<String>,
}

impl InvItemRow {
    pub fn kind_label(&self) -> &'static str {
        match self.kind {
            Some(ItemKind::Weapon) => "Weapon",
            Some(ItemKind::Armor) => "Armor / Clothing",
            Some(ItemKind::Ammo) => "Arrows",
            Some(ItemKind::Aid) => "Potion / Ingredient",
            Some(ItemKind::Book) => "Book / Scroll",
            Some(ItemKind::Key) => "Key",
            Some(ItemKind::Light) => "Torch / Light",
            Some(ItemKind::Note) => "Note",
            _ => "Miscellaneous",
        }
    }

    pub fn display_name(&self) -> String {
        if self.count > 1 {
            format!("{} ({})", self.name, self.count)
        } else {
            self.name.clone()
        }
    }
}

/// Complete snapshot of the player's Oblivion inventory tab.
#[derive(Clone, Debug)]
pub struct InventorySnapshot {
    pub rows: Vec<InvItemRow>,
    pub total_weight: f64,
    pub max_weight: f64,
    pub gold: i32,
    pub armor_rating: f32,
    pub hp: f32,
    pub max_hp: f32,
}

impl Default for InventorySnapshot {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            total_weight: 0.0,
            max_weight: 200.0,
            gold: 0,
            armor_rating: 0.0,
            hp: 80.0,
            max_hp: 80.0,
        }
    }
}

impl InventorySnapshot {
    pub fn filtered(&self, category: InvCategory) -> Vec<&InvItemRow> {
        self.rows
            .iter()
            .filter(|r| category.matches(r.kind))
            .collect()
    }

    pub fn encumbrance_text(&self) -> String {
        format!("{:.0} / {:.0}", self.total_weight, self.max_weight)
    }
}

/// Read live inventory rows directly from `SimState::world` so every carried `TES4`
/// weapon, armor, clothing (`CLOT`), potion (`ALCH`), book, key, and misc item appears
/// regardless of FNV's active Pip-Boy category filter.
pub fn read_snapshot(
    sim: Option<&mut crate::sim::SimState>,
    script: Option<&mut crate::script::ScriptState>,
    combat: Option<&crate::combat::Combat>,
    cache: &OblivionMenuCache,
    category: InvCategory,
) -> (InventorySnapshot, Vec<InvItemRow>) {
    let mut snap = InventorySnapshot::default();

    // Read HP from OblivionCharacterState when initialized, else player_hp.
    let mut has_obl_hp = false;
    if let Some(ch) = script
        .as_deref()
        .and_then(|s| s.rt.as_ref())
        .and_then(|rt| rt.game.player.oblivion.as_ref())
    {
        snap.hp = ch.health;
        snap.max_hp = ch.max_health.max(1.0);
        has_obl_hp = true;
    }

    if let Some(sim_state) = sim {
        let player = FormId::PLAYER_REF;
        if let Ok(enc) = sim_state.world.encumbrance(player) {
            snap.total_weight = enc.weight;
            snap.max_weight = enc.capacity;
        }
        snap.gold = sim_state.world.item_count(player, GOLD_001).unwrap_or(0);

        if !has_obl_hp {
            if let Some((cur, max)) = crate::pipboy::stats::read::player_hp(sim_state, script) {
                snap.hp = cur as f32;
                snap.max_hp = (max as f32).max(1.0);
            }
        }

        let mut total_ar = 0.0f32;
        if let Some(inv) = sim_state.world.peek(player).and_then(|r| r.inventory.as_ref()) {
            let equipped = inv.equipped();
            for (id, count) in inv.iter() {
                if count <= 0 || id == GOLD_001 {
                    continue;
                }
                let Some(item) = sim_state.forms.item(id) else {
                    continue;
                };
                if item.non_playable && item.kind == ItemKind::Armor {
                    continue;
                }
                let name = sim_state
                    .name(id)
                    .map(std::borrow::Cow::into_owned)
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| format!("Item {:08X}", id.0));
                let is_eq = equipped.contains(&id);
                let condition = inv.condition_in_use(id);

                let damage = combat
                    .and_then(|c| c.forms.weapons.get(&id))
                    .map(|w| w.base_damage);
                let armor_rating = combat
                    .and_then(|c| c.forms.armor.get(&id))
                    .map(|a| a.dt);
                if is_eq {
                    if let Some(ar) = armor_rating {
                        total_ar += ar;
                    }
                }

                // Pull Oblivion potion/enchantment effect summary if decoded.
                let effects = cache.magic.potions.get(&id).and_then(|pot| {
                    if pot.effects.is_empty() {
                        return None;
                    }
                    let summary: Vec<String> = pot
                        .effects
                        .iter()
                        .take(2)
                        .map(|e| {
                            let name = cache
                                .magic
                                .effect_by_sig(e.effect_sig)
                                .map(|m| m.name.clone())
                                .unwrap_or_else(|| e.sig_str());
                            if e.magnitude > 0 {
                                format!("{name} {} pt", e.magnitude)
                            } else {
                                name
                            }
                        })
                        .collect();
                    Some(summary.join(", "))
                });

                let charges = cache
                    .magic
                    .enchantments
                    .get(&id)
                    .map(|e| format!("{} charge", e.charge_amount));

                snap.rows.push(InvItemRow {
                    id,
                    name,
                    count,
                    kind: Some(item.kind),
                    equipped: is_eq,
                    weight: item.weight.unwrap_or(0.0),
                    value: item.value.unwrap_or(0),
                    damage,
                    armor_rating,
                    condition,
                    charges,
                    effects,
                });
            }
        }
        snap.armor_rating = total_ar;
    }

    if snap.total_weight <= 0.0 && !snap.rows.is_empty() {
        snap.total_weight = snap
            .rows
            .iter()
            .map(|r| f64::from(r.weight) * f64::from(r.count.max(0)))
            .sum();
    }
    snap.rows.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.0.cmp(&b.id.0)));
    let filtered = snap.filtered(category).into_iter().cloned().collect();
    (snap, filtered)
}

/// Clickable marker for inventory category sub-tabs.
#[derive(Component, Clone, Copy, Debug)]
pub struct InvCategoryButton(pub InvCategory);

/// Clickable marker for inventory item list rows.
#[derive(Component, Clone, Copy, Debug)]
pub struct InvRowButton(pub usize);

/// Clickable marker for inventory action buttons.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvActionButton {
    EquipUse,
    Drop,
    Repair,
}

/// Draw the Oblivion parchment Inventory journal tab.
pub fn draw(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    snap: &InventorySnapshot,
    filtered: &[InvItemRow],
    category: InvCategory,
    selected: usize,
) {
    // 1. Category sub-tab bar.
    p.spawn(Node {
        width: Val::Percent(100.0),
        column_gap: Val::Px(6.0),
        align_items: AlignItems::Center,
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(|tabs| {
        for cat in InvCategory::ALL {
            let active = cat == category;
            let count = snap.filtered(cat).len();
            tabs.spawn((
                Node {
                    padding: UiRect::axes(Val::Px(11.0), Val::Px(5.0)),
                    border: UiRect::all(Val::Px(1.5)),
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    align_items: AlignItems::Center,
                    ..default()
                },
                BorderColor::all(if active { BORDER_WOOD } else { BORDER_BRONZE }),
                BackgroundColor(if active { CRIMSON } else { PAGE_FILL_INNER }),
                InvCategoryButton(cat),
                Pickable::default(),
            ))
            .with_children(|b| {
                b.spawn(body_text(
                    format!("{} ({count})", cat.label()),
                    13.5,
                    if active { BADGE_TEXT } else { INK_DARK },
                ));
            })
            .observe(super::on_inv_category_click);
        }
    });

    // 2. Main split: left scrollable item list + right item detail parchment card.
    p.spawn(Node {
        width: Val::Percent(100.0),
        flex_grow: 1.0,
        min_height: Val::Px(0.0),
        column_gap: Val::Px(12.0),
        overflow: Overflow::clip(),
        ..default()
    })
    .with_children(|split| {
        // Left: Item list ledger.
        spawn_card(split, Val::Percent(58.0), PAGE_FILL_INNER, |list| {
            list.spawn(Node {
                width: Val::Percent(100.0),
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::bottom(Val::Px(4.0)),
                border: UiRect::bottom(Val::Px(1.2)),
                ..default()
            })
            .insert(BorderColor::all(BORDER_BRONZE))
            .with_children(|hdr| {
                hdr.spawn(body_text("Item", 14.0, INK_DARK));
                hdr.spawn(body_text("Wt  |  Val", 13.5, INK_MUTED));
            });

            if filtered.is_empty() {
                list.spawn(Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    row_gap: Val::Px(8.0),
                    padding: UiRect::all(Val::Px(20.0)),
                    ..default()
                })
                .with_children(|empty| {
                    spawn_title(empty, kit, "Empty Satchel", 22.0, INK_MUTED);
                    let msg = if snap.rows.is_empty() {
                        "You are not carrying any items yet. Loot containers, crates, or fallen foes to fill your pack."
                    } else {
                        "No items match this category filter. Switch sub-tabs with Q / E or click a category above."
                    };
                    empty.spawn(body_text(msg, 14.0, INK_MUTED));
                });
            } else {
                const VISIBLE: usize = 11;
                let clamped_sel = selected.min(filtered.len() - 1);
                let start = if clamped_sel >= VISIBLE {
                    clamped_sel + 1 - VISIBLE
                } else {
                    0
                };
                for (offset, row) in filtered.iter().enumerate().skip(start).take(VISIBLE) {
                    let is_sel = offset == clamped_sel;
                    let bg = if is_sel {
                        ROW_SELECTED
                    } else if offset % 2 == 1 {
                        ROW_ALT
                    } else {
                        Color::NONE
                    };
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
                        BackgroundColor(bg),
                        InvRowButton(offset),
                        Pickable::default(),
                    ))
                    .with_children(|r| {
                        let prefix = if row.equipped { "◆ " } else { "" };
                        r.spawn(body_text(
                            format!("{prefix}{}", row.display_name()),
                            14.5,
                            if row.equipped { CRIMSON } else { INK_DARK },
                        ));
                        r.spawn(body_text(
                            format!("{:.1}  |  {}g", row.weight, row.value),
                            13.5,
                            INK_MUTED,
                        ));
                    })
                    .observe(super::on_inv_row_click);
                }
            }
        });

        // Right: Selected item detail pane.
        spawn_card(split, Val::Percent(42.0), PAGE_HIGHLIGHT, |detail| {
            if let Some(item) = filtered.get(selected.min(filtered.len().saturating_sub(1))) {
                detail
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|hdr| {
                        spawn_title(hdr, kit, &item.name, 22.0, INK_DARK);
                        if item.equipped {
                            spawn_badge(hdr, "EQUIPPED", CRIMSON, BADGE_TEXT);
                        }
                    });
                detail.spawn(body_text(item.kind_label(), 13.5, INK_MUTED));
                spawn_rule(detail);

                // Key-value stats grid.
                for (label, val) in [
                    ("Weight", format!("{:.1}", item.weight)),
                    ("Value", format!("{} septims", item.value)),
                    ("Quantity", item.count.to_string()),
                ] {
                    detail_row(detail, label, &val, INK_DARK);
                }
                if let Some(dmg) = item.damage {
                    detail_row(detail, "Damage", &dmg.to_string(), CRIMSON);
                }
                if let Some(ar) = item.armor_rating {
                    detail_row(detail, "Armor Rating", &format!("{ar:.1}"), INK_DARK);
                }
                if let Some(cond) = item.condition {
                    spawn_meter(
                        detail,
                        "Condition",
                        &format!("{:.0}%", cond * 100.0),
                        cond,
                        if cond < 0.35 { CRIMSON } else { FATIGUE_GREEN },
                        10.0,
                    );
                }
                if let Some(ch) = &item.charges {
                    detail_row(detail, "Charges", ch, style::MAGICKA_BLUE);
                }
                spawn_rule(detail);
                detail.spawn(body_text("Effects", 14.0, INK_DARK));
                detail.spawn(body_text(
                    item.effects.as_deref().unwrap_or("No active enchantment or alchemy effects."),
                    13.5,
                    INK_BODY,
                ));
            } else {
                spawn_title(detail, kit, "Item Ledger", 22.0, INK_DARK);
                spawn_rule(detail);
                detail.spawn(body_text(
                    "Select an item from your satchel to inspect its weight, septim value, damage or armor rating, condition, charges, and magical effects.",
                    14.0,
                    INK_MUTED,
                ));
                spawn_rule(detail);
                detail_row(detail, "Total Items", &snap.rows.len().to_string(), INK_DARK);
                detail_row(detail, "Carry Weight", &snap.encumbrance_text(), INK_DARK);
                detail_row(detail, "Gold", &format!("{} septims", snap.gold), GOLD_ACCENT);
                detail_row(detail, "Armor Rating", &format!("{:.1}", snap.armor_rating), INK_DARK);
            }
        });
    });

    // 3. Footer strip: Encumbrance | Gold | AR | HP + crisp non-overflowing action buttons.
    p.spawn((
        Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
            border: UiRect::all(Val::Px(1.5)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            flex_shrink: 0.0,
            column_gap: Val::Px(10.0),
            ..default()
        },
        BorderColor::all(BORDER_BRONZE),
        BackgroundColor(PAGE_HIGHLIGHT),
    ))
    .with_children(|foot| {
        foot.spawn(Node {
            align_items: AlignItems::Center,
            column_gap: Val::Px(16.0),
            ..default()
        })
        .with_children(|stats| {
            stats.spawn(body_text(
                format!("Encumbrance: {}", snap.encumbrance_text()),
                13.5,
                if snap.total_weight > snap.max_weight { CRIMSON } else { INK_DARK },
            ));
            stats.spawn(body_text(format!("Gold: {}", snap.gold), 13.5, GOLD_ACCENT));
            stats.spawn(body_text(format!("AR: {:.1}", snap.armor_rating), 13.5, INK_DARK));
            stats.spawn(body_text(
                format!("HP: {:.0}/{:.0}", snap.hp, snap.max_hp),
                13.5,
                HEALTH_RED,
            ));
        });

        foot.spawn(Node {
            align_items: AlignItems::Center,
            column_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(|btns| {
            for (label, action) in [
                ("Equip / Use [Enter]", InvActionButton::EquipUse),
                ("Drop [X]", InvActionButton::Drop),
                ("Repair [R]", InvActionButton::Repair),
            ] {
                btns.spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(9.0), Val::Px(3.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(2.0)),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    BorderColor::all(BORDER_WOOD),
                    BackgroundColor(PAGE_FILL_INNER),
                    action,
                    Pickable::default(),
                ))
                .with_children(|b| {
                    b.spawn(body_text(label, 12.5, INK_DARK));
                })
                .observe(super::on_inv_action_click);
            }
        });
    });
}

fn detail_row(p: &mut ChildSpawnerCommands, label: &str, value: &str, value_color: Color) {
    p.spawn(Node {
        width: Val::Percent(100.0),
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        padding: UiRect::axes(Val::Px(4.0), Val::Px(2.0)),
        ..default()
    })
    .with_children(|r| {
        r.spawn(body_text(label, 14.0, INK_MUTED));
        r.spawn(body_text(value, 14.5, value_color));
    });
}
