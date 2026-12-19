//! Oblivion Magic Journal tab: Category sub-tabs (All | Target | Touch | Self | Active Effects),
//! real known spells from `OblivionCharacterState` / `ActorDef::spells` + `OblivionMagicData`,
//! dominant school, skill-scaled Magicka cost, Mastery tier, Range, Active Spell wax badge,
//! and live Active Effects view.

use super::style::{
    body_text, spawn_badge, spawn_card, spawn_meter, spawn_rule, spawn_title, OblivionUiKit,
    BADGE_TEXT, BORDER_BRONZE, BORDER_WOOD, CRIMSON, INK_BODY, INK_DARK, INK_MUTED,
    MAGICKA_BLUE, PAGE_FILL_INNER, PAGE_HIGHLIGHT, ROW_ALT, ROW_SELECTED,
};
use super::OblivionMenuCache;
use bevy::prelude::*;
use fnv_game::oblivion_magic::{
    armor_spell_effectiveness, scaled_spell_cost, spell_dominant_school_and_base_cost,
};
use fnv_game::oblivion_magic::{CastDelivery, MagicSchool};
use fnv_game::oblivion_rpg::{MasteryTier, OblivionCharacterState};
use fnv_sim::FormId;

const PLAYER_BASE: FormId = FormId(0x0000_0007);

/// Oblivion magic journal sub-tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MagicFilter {
    #[default]
    All,
    Target,
    Touch,
    SelfOnly,
    ActiveEffects,
}

impl MagicFilter {
    pub const ALL: [MagicFilter; 5] = [
        Self::All,
        Self::Target,
        Self::Touch,
        Self::SelfOnly,
        Self::ActiveEffects,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Target => "Target",
            Self::Touch => "Touch",
            Self::SelfOnly => "Self",
            Self::ActiveEffects => "Active Effects",
        }
    }

    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn matches_delivery(self, delivery: CastDelivery) -> bool {
        match self {
            Self::All => true,
            Self::Target => delivery == CastDelivery::OnTarget,
            Self::Touch => delivery == CastDelivery::OnTouch,
            Self::SelfOnly => delivery == CastDelivery::OnSelf,
            Self::ActiveEffects => false,
        }
    }

    pub fn step(self, delta: i32) -> Self {
        let idx = (self.index() as i32 + delta).rem_euclid(Self::ALL.len() as i32) as usize;
        Self::ALL[idx]
    }
}

/// One spell row pulled from live `OblivionMagicData` + `OblivionCharacterState`.
#[derive(Clone, Debug, PartialEq)]
pub struct SpellRow {
    pub id: FormId,
    pub name: String,
    pub school: MagicSchool,
    pub delivery: CastDelivery,
    pub mastery: MasteryTier,
    pub cost: u32,
    pub summary: String,
}

impl SpellRow {
    pub const fn range_label(&self) -> &'static str {
        match self.delivery {
            CastDelivery::OnTarget => "Target",
            CastDelivery::OnTouch => "Touch",
            CastDelivery::OnSelf => "Self",
        }
    }
}

/// One active timed/permanent effect on the player.
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveEffectRow {
    pub name: String,
    pub school: MagicSchool,
    pub magnitude: f32,
    pub remaining: String,
    pub hostile: bool,
}

/// Snapshot of the Magic tab.
#[derive(Clone, Debug)]
pub struct MagicSnapshot {
    pub spells: Vec<SpellRow>,
    pub active_effects: Vec<ActiveEffectRow>,
    pub magicka: f32,
    pub max_magicka: f32,
    pub spell_effectiveness: f32,
}

impl Default for MagicSnapshot {
    fn default() -> Self {
        let ch = OblivionCharacterState::default();
        Self {
            spells: Vec::new(),
            active_effects: Vec::new(),
            magicka: ch.magicka,
            max_magicka: ch.max_magicka().max(1.0),
            spell_effectiveness: 1.0,
        }
    }
}

impl MagicSnapshot {
    pub fn filtered_spells(&self, filter: MagicFilter) -> Vec<&SpellRow> {
        self.spells
            .iter()
            .filter(|s| filter.matches_delivery(s.delivery))
            .collect()
    }
}

/// Gather known spells & active effects from `Game` + cached `OblivionMagicData`.
pub fn read_snapshot(
    script: Option<&crate::script::ScriptState>,
    cache: &OblivionMenuCache,
) -> MagicSnapshot {
    let mut snap = MagicSnapshot::default();
    let Some(rt) = script.and_then(|s| s.rt.as_ref()) else {
        return snap;
    };
    let g = &rt.game;
    let ch = g.player.oblivion.as_ref();
    let default_ch = OblivionCharacterState::default();
    let ch_ref = ch.unwrap_or(&default_ch);

    snap.magicka = ch_ref.magicka;
    snap.max_magicka = ch_ref.max_magicka().max(1.0);
    snap.spell_effectiveness = armor_spell_effectiveness(false, false, ch_ref.skill(fnv_game::oblivion_rpg::OblivionSkill::HeavyArmor), ch_ref.skill(fnv_game::oblivion_rpg::OblivionSkill::LightArmor));

    // Union of player's known spells + base actor SPLO entries (e.g. Flare / Heal Minor Wounds).
    let mut ids: Vec<FormId> = Vec::new();
    if let Some(c) = ch {
        for &id in &c.known_spells {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    if let Some(actor) = g.data.actors.get(&PLAYER_BASE) {
        for &id in &actor.spells {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }

    for id in ids {
        if let Some(sp) = cache.magic.spells.get(&id) {
            let (school, base_cost) = spell_dominant_school_and_base_cost(sp, &cache.magic);
            let skill_val = ch_ref.skill(school.as_skill());
            let cost = scaled_spell_cost(base_cost, skill_val).round() as u32;
            let delivery = sp
                .effects
                .first()
                .map(|e| e.delivery)
                .unwrap_or(CastDelivery::OnSelf);
            let summary = if sp.effects.is_empty() {
                "No spell effects decoded.".to_string()
            } else {
                sp.effects
                    .iter()
                    .take(3)
                    .map(|e| {
                        let eff_name = cache
                            .magic
                            .effect_by_sig(e.effect_sig)
                            .map(|m| m.name.clone())
                            .filter(|n| !n.trim().is_empty())
                            .unwrap_or_else(|| e.sig_str());
                        if e.duration > 0 {
                            format!("{eff_name} {} pt for {}s", e.magnitude, e.duration)
                        } else {
                            format!("{eff_name} {} pt", e.magnitude)
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("; ")
            };
            snap.spells.push(SpellRow {
                id,
                name: if sp.name.trim().is_empty() {
                    sp.edid.clone()
                } else {
                    sp.name.clone()
                },
                school,
                delivery,
                mastery: sp.mastery,
                cost,
                summary,
            });
        }
    }
    snap.spells.sort_by(|a, b| a.school.cmp(&b.school).then_with(|| a.name.cmp(&b.name)));

    if let Some(magic_state) = g.player.oblivion_magic.as_ref() {
        for eff in &magic_state.active_effects {
            let eff_name = cache
                .magic
                .effect_by_sig(eff.effect_sig)
                .map(|m| m.name.clone())
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| String::from_utf8_lossy(&eff.effect_sig).into_owned());
            let remaining = if eff.permanent {
                "Permanent".to_string()
            } else {
                format!("{:.0}s", eff.remaining_secs.max(0.0))
            };
            snap.active_effects.push(ActiveEffectRow {
                name: eff_name,
                school: eff.school,
                magnitude: eff.magnitude,
                remaining,
                hostile: eff.is_hostile,
            });
        }
    }

    snap
}

/// Clickable marker for magic sub-tab buttons.
#[derive(Component, Clone, Copy, Debug)]
pub struct MagicFilterButton(pub MagicFilter);

/// Clickable marker for spell rows (click to equip Active Spell).
#[derive(Component, Clone, Copy, Debug)]
pub struct SpellRowButton(pub FormId, pub usize);

/// Draw the Oblivion parchment Magic journal tab.
pub fn draw(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    snap: &MagicSnapshot,
    filter: MagicFilter,
    selected: usize,
    active_spell: Option<FormId>,
) {
    // 1. Sub-tab bar.
    p.spawn(Node {
        width: Val::Percent(100.0),
        column_gap: Val::Px(6.0),
        align_items: AlignItems::Center,
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(|tabs| {
        for f in MagicFilter::ALL {
            let is_active = f == filter;
            let count = if f == MagicFilter::ActiveEffects {
                snap.active_effects.len()
            } else {
                snap.filtered_spells(f).len()
            };
            tabs.spawn((
                Node {
                    padding: UiRect::axes(Val::Px(11.0), Val::Px(5.0)),
                    border: UiRect::all(Val::Px(1.5)),
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    ..default()
                },
                BorderColor::all(if is_active { BORDER_WOOD } else { BORDER_BRONZE }),
                BackgroundColor(if is_active { MAGICKA_BLUE } else { PAGE_FILL_INNER }),
                MagicFilterButton(f),
                Pickable::default(),
            ))
            .with_children(|b| {
                b.spawn(body_text(
                    format!("{} ({count})", f.label()),
                    13.5,
                    if is_active { BADGE_TEXT } else { INK_DARK },
                ));
            })
            .observe(super::on_magic_filter_click);
        }
    });

    // 2. Main split: Spells/Effects list + Details card.
    let filtered = snap.filtered_spells(filter);
    p.spawn(Node {
        width: Val::Percent(100.0),
        flex_grow: 1.0,
        min_height: Val::Px(0.0),
        column_gap: Val::Px(12.0),
        overflow: Overflow::clip(),
        ..default()
    })
    .with_children(|split| {
        spawn_card(split, Val::Percent(60.0), PAGE_FILL_INNER, |list| {
            if filter == MagicFilter::ActiveEffects {
                spawn_title(list, kit, "Active Magical Effects", 20.0, INK_DARK);
                spawn_rule(list);
                if snap.active_effects.is_empty() {
                    list.spawn(body_text(
                        "No active spells, blessings, poisons, or enchantments are currently affecting you.",
                        14.0,
                        INK_MUTED,
                    ));
                } else {
                    for (i, eff) in snap.active_effects.iter().enumerate() {
                        list.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                                ..default()
                            },
                            BackgroundColor(if i % 2 == 1 { ROW_ALT } else { Color::NONE }),
                        ))
                        .with_children(|r| {
                            r.spawn(body_text(
                                format!("{} ({})", eff.name, eff.school.name()),
                                14.0,
                                if eff.hostile { CRIMSON } else { INK_DARK },
                            ));
                            r.spawn(body_text(
                                format!("{:.0} pt  |  {}", eff.magnitude, eff.remaining),
                                13.5,
                                INK_MUTED,
                            ));
                        });
                    }
                }
            } else {
                list.spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::SpaceBetween,
                    padding: UiRect::bottom(Val::Px(4.0)),
                    border: UiRect::bottom(Val::Px(1.2)),
                    ..default()
                })
                .insert(BorderColor::all(BORDER_BRONZE))
                .with_children(|hdr| {
                    hdr.spawn(body_text("Spell", 14.0, INK_DARK));
                    hdr.spawn(body_text("School  |  Tier  |  Cost", 13.0, INK_MUTED));
                });

                if filtered.is_empty() {
                    list.spawn(Node {
                        width: Val::Percent(100.0),
                        flex_grow: 1.0,
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        row_gap: Val::Px(6.0),
                        padding: UiRect::all(Val::Px(20.0)),
                        ..default()
                    })
                    .with_children(|empty| {
                        spawn_title(empty, kit, "No Known Spells", 22.0, INK_MUTED);
                        empty.spawn(body_text(
                            "Learn spells from Mages Guild vendors, birthsigns, or spellmaking altars.",
                            14.0,
                            INK_MUTED,
                        ));
                    });
                } else {
                    const VISIBLE: usize = 11;
                    let clamped_sel = selected.min(filtered.len() - 1);
                    let start = if clamped_sel >= VISIBLE {
                        clamped_sel + 1 - VISIBLE
                    } else {
                        0
                    };
                    for (idx, sp) in filtered.iter().enumerate().skip(start).take(VISIBLE) {
                        let is_sel = idx == clamped_sel;
                        let is_equipped = active_spell == Some(sp.id);
                        let bg = if is_sel {
                            ROW_SELECTED
                        } else if idx % 2 == 1 {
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
                            SpellRowButton(sp.id, idx),
                            Pickable::default(),
                        ))
                        .with_children(|r| {
                            let mark = if is_equipped { "◆ " } else { "" };
                            r.spawn(body_text(
                                format!("{mark}{}", sp.name),
                                14.5,
                                if is_equipped { CRIMSON } else { INK_DARK },
                            ));
                            r.spawn(body_text(
                                format!(
                                    "{}  |  {}  |  {} MP",
                                    sp.school.name(),
                                    sp.mastery.name(),
                                    sp.cost
                                ),
                                13.0,
                                MAGICKA_BLUE,
                            ));
                        })
                        .observe(super::on_spell_row_click);
                    }
                }
            }
        });

        // Right: Selected Spell detail & Magicka readout.
        spawn_card(split, Val::Percent(40.0), PAGE_HIGHLIGHT, |detail| {
            if let Some(sp) = filtered
                .get(selected.min(filtered.len().saturating_sub(1)))
                .filter(|_| filter != MagicFilter::ActiveEffects)
            {
                let is_equipped = active_spell == Some(sp.id);
                detail
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|hdr| {
                        spawn_title(hdr, kit, &sp.name, 22.0, INK_DARK);
                        if is_equipped {
                            spawn_badge(hdr, "ACTIVE", CRIMSON, BADGE_TEXT);
                        }
                    });
                detail.spawn(body_text(
                    format!("School of {}", sp.school.name()),
                    13.5,
                    MAGICKA_BLUE,
                ));
                spawn_rule(detail);
                detail.spawn(body_text(format!("Magicka Cost: {}", sp.cost), 14.5, MAGICKA_BLUE));
                detail.spawn(body_text(format!("Mastery Required: {}", sp.mastery.name()), 14.0, INK_DARK));
                detail.spawn(body_text(format!("Range: {}", sp.range_label()), 14.0, INK_DARK));
                spawn_rule(detail);
                detail.spawn(body_text("Effects", 14.0, INK_DARK));
                detail.spawn(body_text(&sp.summary, 13.5, INK_BODY));
                detail.spawn(body_text(
                    "Click a spell or press Enter to set it as your Active Spell.",
                    12.5,
                    INK_MUTED,
                ));
            } else {
                spawn_title(detail, kit, "Arcane Grimoire", 22.0, INK_DARK);
                spawn_rule(detail);
                detail.spawn(body_text(
                    "All spells scale Magicka cost with your skill in their school. Wearing armor slightly reduces Spell Effectiveness (85%-95%).",
                    14.0,
                    INK_MUTED,
                ));
            }

            spawn_rule(detail);
            spawn_meter(
                detail,
                "Magicka",
                &format!("{:.0} / {:.0}", snap.magicka, snap.max_magicka),
                snap.magicka / snap.max_magicka.max(1.0),
                MAGICKA_BLUE,
                11.0,
            );
            detail.spawn(body_text(
                format!("Spell Effectiveness: {:.0}%", snap.spell_effectiveness * 100.0),
                13.5,
                INK_DARK,
            ));
        });
    });

    // 3. Footer bar showing Active Spell status.
    let active_name = active_spell
        .and_then(|id| snap.spells.iter().find(|s| s.id == id))
        .map(|s| format!("{} ({} MP)", s.name, s.cost))
        .unwrap_or_else(|| "None".to_string());
    p.spawn((
        Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
            border: UiRect::all(Val::Px(1.5)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            flex_shrink: 0.0,
            ..default()
        },
        BorderColor::all(BORDER_BRONZE),
        BackgroundColor(PAGE_HIGHLIGHT),
    ))
    .with_children(|foot| {
        foot.spawn(body_text(format!("Active Spell: {active_name}"), 13.5, CRIMSON));
        foot.spawn(body_text(
            "Sub-tabs: Q / E  |  Equip Spell: Click / Enter",
            13.0,
            INK_MUTED,
        ));
    });
}
