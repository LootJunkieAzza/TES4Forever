//! Live interactive controllers for Oblivion-native BSA submenus:
//! - Dialogue Service Dispatcher (Persuade, Barter, Spell Merchant, Recharge, Repair, Train, Goodbye)
//! - Persuasion Wheel (`spawn_persuasion_wheel_bsa`) with UESP timer decay, rotation & Bribe
//! - Barter / Haggle (`spawn_barter_menu_bsa`) with UESP acceptance formula & non-depleting merchant gold cap
//! - Alchemy (`spawn_alchemy_panel_bsa`), Spellmaking (`spawn_spellmaking_altar_bsa`),
//!   Enchanting (`spawn_enchanting_altar_bsa`), Recharge (`spawn_recharge_panel_bsa`),
//!   Training (`5/level`, `10 * EffectiveSkill`), Spell Purchase (`0` disp penalty), & TextInput (`spawn_text_input_bsa`).
//!
//! Strictly gated on `nvf_assets::data::oblivion_game()` so FNV/TTW are 100% untouched.

use super::assets::{paths, OblivionBsaAssets};
use super::style::{body_text, spawn_rule, spawn_title, OblivionUiKit, BACKDROP_SCRIM, CRIMSON, FATIGUE_GREEN, INK_DARK, INK_MUTED, MAGICKA_BLUE};
use super::submenus::{
    spawn_alchemy_panel_bsa, spawn_barter_menu_bsa, spawn_book_reader_bsa, spawn_bsa_bg_or_load,
    spawn_enchanting_altar_bsa, spawn_loading_screen_bsa, spawn_persuasion_wheel_bsa,
    spawn_quest_updated_popup_bsa, spawn_recharge_panel_bsa, spawn_repair_panel_bsa,
    spawn_spellmaking_altar_bsa, spawn_text_input_bsa, AlchemyView, AltarEffectConfig,
    AltarEffectRow, BarterMenuView, BookReaderView, ContainerItemRow, ContainerSection,
    EnchantingView, LoadingScreenView, OblivionDialogServiceButton, OblivionServiceKind,
    PersuasionWheelView, QuestUpdatedPopupView, RechargeView, RepairView, SpellmakingView,
    TextInputView,
};
use super::{is_oblivion, OblivionMenuCache};
use crate::dialogue::ViewInput;
use crate::dialogue_menu::{live_oblivion_disposition, DialogueMenu};
use crate::oblivion_gmsts::OblivionGmsts;
use crate::ui_sounds::PlayOblivionUiSfx;
use bevy::image::CompressedImageFormatSupport;
use bevy::prelude::*;
use fnv_game::oblivion_gmst::{BarterGmsts, PersuasionBribeGmsts, TrainingAndLuckGmsts};
use fnv_game::oblivion_magic::MagicSchool;
use fnv_game::oblivion_rpg::{OblivionAttribute, OblivionSkill};
use fnv_game::oblivion_scripts::GOLD_001;
use fnv_game::oblivion_systems::{
    award_speechcraft_xp, NpcPersonality, PersuasionAction, PersuasionWheel, ReactionLevel,
    MAX_TRAINING_PER_LEVEL,
};
use fnv_sim::forms::ItemKind;
use fnv_sim::FormId;
use fnv_voice::oblivion_sound_catalog::OblivionUiSfx;
use nvf_assets::GameData;

/// GMST-driven UESP Oblivion Mercantile haggle acceptance formula
/// [documented: UESP Oblivion:Commerce / Oblivion:Mercantile]:
/// `AcceptanceValue = 0.5 * floor(0.4 * (min(disp, 100) - 10) / 4) + (100 + PlayerModMerc - MerchantModMerc) / 10 - slider * fBarterHaggleBase >= 0`.
pub fn uesp_haggle_accepted_with_gmst(
    player_mercantile: u8,
    player_luck: u8,
    merchant_mercantile: u8,
    merchant_luck: u8,
    disposition: u8,
    slider_pos: u8,
    barter: BarterGmsts,
) -> bool {
    let max_slider = barter.haggle_max.max(0.0);
    let slider = f32::from(slider_pos).min(max_slider);
    if slider <= 0.0 {
        return true;
    }
    let p_mod = (f32::from(player_mercantile) + 0.4 * (f32::from(player_luck) - 50.0)).clamp(0.0, 100.0);
    let m_mod = (f32::from(merchant_mercantile) + 0.4 * (f32::from(merchant_luck) - 50.0)).clamp(0.0, 100.0);
    let disp_term = 0.5 * (0.4 * (f32::from(disposition.min(100)) - 10.0) / 4.0).floor();
    let merc_term = (100.0 + p_mod - m_mod) / 10.0;
    (disp_term + merc_term - slider * barter.haggle_base) >= 0.0
}

/// Canonical UESP Oblivion Mercantile haggle acceptance formula using canonical TES4 defaults.
pub fn uesp_haggle_accepted(
    player_mercantile: u8,
    player_luck: u8,
    merchant_mercantile: u8,
    merchant_luck: u8,
    disposition: u8,
    slider_pos: u8,
) -> bool {
    uesp_haggle_accepted_with_gmst(
        player_mercantile,
        player_luck,
        merchant_mercantile,
        merchant_luck,
        disposition,
        slider_pos,
        OblivionGmsts::default().barter(),
    )
}

/// GMST-driven UESP Oblivion Training gold cost (`fTrainingCostMult * CurrentEffectiveSkillLevel`).
pub fn uesp_training_cost_with_gmst(effective_skill: u8, training: TrainingAndLuckGmsts) -> i32 {
    (f32::from(effective_skill) * training.training_cost_mult).round() as i32
}

/// Canonical UESP Oblivion Training gold cost formula (`10 * CurrentEffectiveSkillLevel`)
/// [documented: UESP Oblivion:Trainers].
pub const fn uesp_training_cost(effective_skill: u8) -> i32 {
    (effective_skill as i32) * 10
}

/// GMST-driven UESP Bribe gold cost scaled by NPC level & Speechcraft (`50%` off at Master 100)
/// [documented: UESP CS Bribery].
pub fn uesp_bribe_cost_with_gmst(
    npc_level: u32,
    speechcraft: u8,
    bribe: PersuasionBribeGmsts,
) -> i32 {
    let base = 10.0
        * bribe.bribe_scale
        * (1.0 + (npc_level.max(1) as f32) * bribe.bribe_npc_level_mult)
        * (1.50 - f32::from(speechcraft.min(100)) * 0.0075);
    let master_mult = if speechcraft >= 100 { 0.5 } else { 1.0 };
    (base * master_mult).round().max(10.0) as i32
}

/// Canonical UESP Bribe gold cost scaled by NPC level & Speechcraft (`50%` off at Master 100)
/// [documented: UESP CS Bribery].
pub fn uesp_bribe_cost(npc_level: u32, speechcraft: u8) -> i32 {
    uesp_bribe_cost_with_gmst(npc_level, speechcraft, OblivionGmsts::default().persuasion_bribe())
}

/// Message to open any Oblivion-native interactive BSA submenu.
#[derive(Message, Clone, Debug)]
pub enum OpenOblivionSubmenu {
    Persuasion { actor: FormId, name: String },
    Barter { actor: FormId, name: String },
    SpellPurchase { actor: FormId, name: String },
    Training { actor: FormId, name: String },
    Recharge { actor: Option<FormId>, soul_gem: Option<FormId>, name: String },
    Repair { actor: Option<FormId>, name: String },
    Alchemy { mortar_tier: String },
    Spellmaking,
    Enchanting { sigil_stone: Option<FormId> },
    TextInput { prompt: String, initial: String, target: TextInputTarget },
    Book(BookReaderView),
    Scroll(BookReaderView),
    QuestUpdated(QuestUpdatedPopupView),
    Loading(LoadingScreenView),
}

/// Destination for a confirmed [`OpenOblivionSubmenu::TextInput`] entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextInputTarget {
    SpellName,
    EnchantName,
    Generic,
}

#[derive(Clone, Debug)]
pub struct PersuasionLive {
    pub actor: FormId,
    pub npc_name: String,
    pub wheel: PersuasionWheel,
    pub speechcraft: u8,
    pub personality: u8,
    pub npc_level: u32,
    pub used_this_round: [bool; 4],
    pub decay_accum: f32,
    pub status: Option<String>,
}

#[derive(Clone, Debug)]
pub struct BarterLive {
    pub actor: FormId,
    pub merchant_name: String,
    /// Non-depleting per-transaction merchant gold cap [documented: UESP Oblivion:Commerce].
    pub merchant_gold_cap: u32,
    pub buy_tab: bool,
    /// Haggle slider position in `0..=40` (`0` = base prices, `40` = max haggle).
    pub haggle_slider: u8,
    pub selected: usize,
    pub disposition: u8,
    pub status: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SpellPurchaseLive {
    pub actor: FormId,
    pub merchant_name: String,
    pub selected: usize,
    pub status: Option<String>,
}

#[derive(Clone, Debug)]
pub struct TrainingLive {
    pub actor: FormId,
    pub trainer_name: String,
    pub skill: OblivionSkill,
    pub trainer_max: u8,
    pub status: Option<String>,
}

#[derive(Clone, Debug)]
pub struct AlchemyLive {
    pub mortar_tier: String,
    pub slots: [Option<(FormId, String)>; 4],
    pub selected_ing: usize,
    pub status: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SpellmakingLive {
    pub spell_name: String,
    pub added: Vec<(String, MagicSchool, u32, u32, u32)>,
    pub selected_known: usize,
    pub editing: Option<AltarEffectConfig>,
    pub status: Option<String>,
}

#[derive(Clone, Debug)]
pub struct EnchantingLive {
    pub item_name: String,
    pub item_id: Option<FormId>,
    pub soul_gem_name: String,
    pub soul_gem_id: Option<FormId>,
    pub added: Vec<(String, MagicSchool, u32, u32, u32)>,
    pub selected_known: usize,
    pub editing: Option<AltarEffectConfig>,
    pub status: Option<String>,
}

#[derive(Clone, Debug)]
pub struct RechargeLive {
    pub actor: Option<FormId>,
    pub soul_gem: Option<FormId>,
    pub header_name: String,
    pub charge_pool: u32,
    pub selected: usize,
    pub status: Option<String>,
}

#[derive(Clone, Debug)]
pub struct RepairLive {
    pub actor: Option<FormId>,
    pub header_name: String,
    pub selected: usize,
    pub status: Option<String>,
}

#[derive(Clone, Debug)]
pub struct TextInputLive {
    pub prompt: String,
    pub value: String,
    pub target: TextInputTarget,
}

#[derive(Clone, Debug)]
pub enum ActiveOblivionSubmenu {
    Persuasion(PersuasionLive),
    Barter(BarterLive),
    SpellPurchase(SpellPurchaseLive),
    Training(TrainingLive),
    Alchemy(AlchemyLive),
    Spellmaking(SpellmakingLive),
    Enchanting(EnchantingLive),
    Recharge(RechargeLive),
    Repair(RepairLive),
    TextInput(TextInputLive),
    Book(BookReaderView),
    Scroll(BookReaderView),
    QuestUpdated(QuestUpdatedPopupView),
    Loading(LoadingScreenView),
}

/// Active Oblivion modal submenu overlay resource.
#[derive(Resource, Default)]
pub struct OblivionSubmenuOverlay {
    pub active: Option<ActiveOblivionSubmenu>,
    pub parent: Option<Box<ActiveOblivionSubmenu>>,
    pub revision: u64,
}

impl OblivionSubmenuOverlay {
    pub fn bump(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn close(&mut self) {
        self.active = self.parent.take().map(|b| *b);
        self.bump();
    }
}

#[derive(Component)]
pub struct OblivionSubmenuRoot;

/// Clickable action dispatched by any interactive Oblivion BSA submenu button.
#[derive(Component, Clone, Debug)]
pub enum SubmenuAction {
    Close,
    // Persuasion
    PersuadeWedge(PersuasionAction),
    PersuadeBribe,
    // Barter
    BarterTab(bool),
    BarterHaggleDelta(i8),
    BarterSelect(usize),
    BarterTransact,
    // Spell Purchase
    SpellBuy(FormId, String, i32),
    // Training
    TrainNow,
    // Alchemy
    AlchemyToggleIngredient(FormId, String),
    AlchemyCreate,
    // Spellmaking / Enchanting
    AltarAddEffect(String, MagicSchool),
    AltarConfigDelta { field: u8, delta: i32 },
    AltarConfigOk,
    AltarConfigCancel,
    AltarOpenNameInput,
    AltarCreate,
    // Recharge / Repair
    RechargeSelect(usize),
    RechargeApply,
    RepairSelect(usize),
    RepairAll,
    // TextInput
    TextConfirm,
}

pub fn install(app: &mut App) {
    app.init_resource::<OblivionSubmenuOverlay>()
        .init_resource::<OblUiTestAid>()
        .add_message::<OpenOblivionSubmenu>()
        .add_observer(on_dialogue_service_click)
        .add_observer(on_submenu_action_click)
        .add_systems(
            Update,
            (run_obl_ui_test_aid, open_submenus, tick_submenus, draw_submenu_overlay)
                .chain()
                .run_if(is_oblivion)
                .in_set(crate::PlaySet::Ui),
        );
}

#[derive(Resource, Default)]
struct OblUiTestAid {
    loaded: bool,
    pending: Vec<(f32, String)>,
    elapsed: f32,
}

fn split_book_pages(text: &str, max_chars: usize) -> Vec<String> {
    let clean = crate::book_menu::parse_book_text(text);
    if clean.trim().is_empty() {
        return vec![String::new()];
    }
    let mut pages = Vec::new();
    let mut cur = String::new();
    for para in clean.split("\n\n") {
        let p = para.trim();
        if p.is_empty() {
            continue;
        }
        if !cur.is_empty() && cur.len() + p.len() + 2 > max_chars {
            pages.push(std::mem::take(&mut cur));
        }
        for word in p.split_whitespace() {
            if !cur.is_empty() && cur.len() + word.len() + 1 > max_chars {
                pages.push(std::mem::take(&mut cur));
            }
            if !cur.is_empty() && !cur.ends_with('\n') {
                cur.push(' ');
            }
            cur.push_str(word);
        }
        if !cur.is_empty() && cur.len() < max_chars {
            cur.push_str("\n\n");
        }
    }
    if !cur.trim().is_empty() {
        pages.push(cur.trim_end().to_string());
    }
    if pages.is_empty() {
        pages.push(clean);
    }
    pages
}

/// Strictly `oblivion_game()`-gated test aid (`NVF_PLAY_TEST_OBL_UI=<secs>:<screen>[,...]`)
/// that opens real Oblivion BSA submenus using live game data (`persuasion`, `barter`,
/// `scroll`, `book`, `quest_updated`, `loading`, `active_quest`).
#[allow(clippy::too_many_arguments)]
fn run_obl_ui_test_aid(
    time: Res<Time<Real>>,
    mut aid: ResMut<OblUiTestAid>,
    dialogue: Option<Res<DialogueMenu>>,
    svc_btns: Query<&OblivionDialogServiceButton>,
    script: Option<Res<crate::script::ScriptState>>,
    sim: Option<Res<crate::sim::SimState>>,
    mut open_sub: MessageWriter<OpenOblivionSubmenu>,
    mut menu_state: ResMut<super::OblivionMenuState>,
    mut open_inv: MessageWriter<super::OpenInventory>,
) {
    if !aid.loaded {
        aid.loaded = true;
        if let Ok(raw) = std::env::var("NVF_PLAY_TEST_OBL_UI") {
            for part in raw.split(',') {
                let Some((t_str, screen)) = part.trim().split_once(':') else {
                    continue;
                };
                if let Ok(secs) = t_str.trim().parse::<f32>() {
                    aid.pending.push((secs, screen.trim().to_ascii_lowercase()));
                }
            }
            aid.pending.sort_by(|a, b| a.0.total_cmp(&b.0));
            if !aid.pending.is_empty() {
                info!("test aid NVF_PLAY_TEST_OBL_UI: {} step(s)", aid.pending.len());
            }
        }
    }
    if aid.pending.is_empty() {
        return;
    }
    aid.elapsed += time.delta_secs();
    let g = script.as_deref().and_then(|s| s.rt.as_ref()).map(|rt| &rt.game);
    let active_dlg_actor = dialogue.as_deref().and_then(|d| {
        let v = d.view.as_ref()?;
        let actor = svc_btns
            .iter()
            .next()
            .map_or(FormId(0x0002A7E2), |b| b.actor);
        Some((actor, v.speaker.clone()))
    });
    let fallback_actor = || -> (FormId, String) {
        if let Some(pair) = active_dlg_actor.clone() {
            return pair;
        }
        // Fallback: VelusHosidiusRef when present in loaded game data.
        let vid = FormId(0x0002A7E2);
        let name = sim
            .as_deref()
            .and_then(|s| s.name(vid).map(|n| n.into_owned()))
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| "Velus Hosidius".to_string());
        (vid, name)
    };

    let mut fired = 0usize;
    for (secs, screen) in aid.pending.clone() {
        if aid.elapsed < secs {
            break;
        }
        fired += 1;
        info!("test aid NVF_PLAY_TEST_OBL_UI: opening '{screen}' at {:.2}s", aid.elapsed);
        match screen.as_str() {
            "persuasion" => {
                let (actor, name) = fallback_actor();
                open_sub.write(OpenOblivionSubmenu::Persuasion { actor, name });
            }
            "barter" => {
                let (actor, name) = fallback_actor();
                open_sub.write(OpenOblivionSubmenu::Barter { actor, name });
            }
            "scroll" => {
                // Real Oblivion letter/scroll `BOOK` 0x000AA084 ("Letter to Mother", ref_26.jpg).
                let (title, body) = g
                    .and_then(|g| g.data.book_def(FormId(0x000AA084)))
                    .map(|b| {
                        (
                            b.title.unwrap_or_else(|| "Letter to Mother".to_string()),
                            b.text.unwrap_or_default(),
                        )
                    })
                    .unwrap_or_else(|| ("Letter to Mother".to_string(), String::new()));
                let cleaned = crate::book_menu::parse_book_text(&body);
                open_sub.write(OpenOblivionSubmenu::Scroll(BookReaderView {
                    title,
                    is_scroll: true,
                    pages: vec![cleaned],
                    current_page: 0,
                }));
            }
            "book" => {
                // Real Oblivion multi-page `BOOK` 0x000243EC ("The Warp in the West", ref_31.jpg).
                let (title, body) = g
                    .and_then(|g| g.data.book_def(FormId(0x000243EC)))
                    .map(|b| {
                        (
                            b.title.unwrap_or_else(|| "The Warp in the West".to_string()),
                            b.text.unwrap_or_default(),
                        )
                    })
                    .unwrap_or_else(|| ("The Warp in the West".to_string(), String::new()));
                let pages = split_book_pages(&body, 620);
                open_sub.write(OpenOblivionSubmenu::Book(BookReaderView {
                    title,
                    is_scroll: false,
                    pages,
                    current_page: 0,
                }));
            }
            "quest_updated" => {
                // Prefer real MQ02 ("Deliver the Amulet", ref_23.jpg) from loaded ESM `QUST` records.
                let (title, body) = g
                    .and_then(|g| {
                        g.data
                            .quests
                            .values()
                            .find(|q| {
                                q.edid
                                    .as_deref()
                                    .is_some_and(|e| e.eq_ignore_ascii_case("MQ02"))
                            })
                            .map(|q| {
                                let t = q.name.clone().unwrap_or_else(|| "Deliver the Amulet".to_string());
                                let b = q
                                    .stages
                                    .get(&40)
                                    .or_else(|| q.stages.get(&10))
                                    .and_then(|es| es.iter().find_map(|e| e.log.clone()))
                                    .unwrap_or_default();
                                (t, b)
                            })
                    })
                    .unwrap_or_else(|| {
                        (
                            "Deliver the Amulet".to_string(),
                            "I've arrived at Weynon Priory. Now I must take the Amulet of Kings to Jauffre.".to_string(),
                        )
                    });
                open_sub.write(OpenOblivionSubmenu::QuestUpdated(QuestUpdatedPopupView {
                    quest_title: title,
                    date_label: "27th of Last Seed, 3E433".to_string(),
                    body,
                    icon_path: Some("textures\\menus\\icons\\quest\\icon_amulet_of_king.dds".to_string()),
                }));
            }
            "loading" => {
                open_sub.write(OpenOblivionSubmenu::Loading(LoadingScreenView {
                    tip_text: "The Magic Schools allow you to learn better spells as you become Apprentice, Journeyman, Expert, and Master in them.".to_string(),
                    progress: 0.62,
                    art_path: Some("textures\\menus\\loading\\load_forest_priory.dds".to_string()),
                }));
            }
            "active_quest" => {
                // Ensure a real active quest is selected (`MQ02` if running, else first player-facing quest).
                super::journal_map::set_journal_sub_tab(super::journal_map::JournalSubTab::ActiveQuest);
                menu_state.quest_filter = super::journal_map::QuestFilter::Active;
                menu_state.quest_selected = 0;
                if let Some(g) = g {
                    if let Some((&qid, _)) = g.data.quests.iter().find(|(_, q)| {
                        q.edid
                            .as_deref()
                            .is_some_and(|e| e.eq_ignore_ascii_case("MQ02"))
                    }) {
                        menu_state.active_quest = Some(qid);
                    }
                }
                menu_state.pending_tab = Some(super::OblivionTab::JournalMap);
                menu_state.set_tab(super::OblivionTab::JournalMap);
                open_inv.write(super::OpenInventory);
            }
            other => {
                warn!("test aid NVF_PLAY_TEST_OBL_UI: unknown screen '{other}'");
            }
        }
    }
    if fired > 0 {
        aid.pending.drain(0..fired);
    }
}

fn player_gold_peek(sim: Option<&crate::sim::SimState>) -> i32 {
    sim.and_then(|s| s.world.peek(FormId::PLAYER_REF))
        .and_then(|r| r.inventory.as_ref())
        .and_then(|inv| inv.iter().find(|(id, _)| *id == GOLD_001).map(|(_, c)| c))
        .unwrap_or(0)
}

fn personality_for_actor(actor: FormId) -> NpcPersonality {
    // Deterministic per-NPC permutation of Love/Like/Dislike/Hate across the 4 actions.
    let perms: [[ReactionLevel; 4]; 6] = [
        [ReactionLevel::Love, ReactionLevel::Like, ReactionLevel::Dislike, ReactionLevel::Hate],
        [ReactionLevel::Like, ReactionLevel::Love, ReactionLevel::Hate, ReactionLevel::Dislike],
        [ReactionLevel::Dislike, ReactionLevel::Hate, ReactionLevel::Love, ReactionLevel::Like],
        [ReactionLevel::Hate, ReactionLevel::Dislike, ReactionLevel::Like, ReactionLevel::Love],
        [ReactionLevel::Love, ReactionLevel::Hate, ReactionLevel::Like, ReactionLevel::Dislike],
        [ReactionLevel::Like, ReactionLevel::Dislike, ReactionLevel::Love, ReactionLevel::Hate],
    ];
    let p = perms[(actor.0 as usize) % perms.len()];
    NpcPersonality::new(p[0], p[1], p[2], p[3])
}

/// Global click observer for the 6 Oblivion Dialogue service icons + Goodbye button.
fn on_dialogue_service_click(
    click: On<PointerClick>,
    btns: Query<&OblivionDialogServiceButton>,
    menu: Res<DialogueMenu>,
    mut view_input: Option<ResMut<ViewInput>>,
    mut open_sub: MessageWriter<OpenOblivionSubmenu>,
) {
    let Ok(btn) = btns.get(click.entity) else {
        return;
    };
    if !btn.enabled {
        return;
    }
    let speaker = menu
        .view
        .as_ref()
        .map_or_else(|| "NPC".to_string(), |v| v.speaker.clone());
    match btn.kind {
        OblivionServiceKind::Goodbye => {
            if let Some(vi) = view_input.as_deref_mut() {
                vi.list = menu.list.clone();
                vi.leave = true;
            }
        }
        OblivionServiceKind::Persuade => {
            open_sub.write(OpenOblivionSubmenu::Persuasion {
                actor: btn.actor,
                name: speaker,
            });
        }
        OblivionServiceKind::Barter => {
            open_sub.write(OpenOblivionSubmenu::Barter {
                actor: btn.actor,
                name: speaker,
            });
        }
        OblivionServiceKind::SpellMerchant => {
            open_sub.write(OpenOblivionSubmenu::SpellPurchase {
                actor: btn.actor,
                name: speaker,
            });
        }
        OblivionServiceKind::Recharge => {
            open_sub.write(OpenOblivionSubmenu::Recharge {
                actor: Some(btn.actor),
                soul_gem: None,
                name: format!("{speaker} — Recharge (1g/pt)"),
            });
        }
        OblivionServiceKind::Repair => {
            open_sub.write(OpenOblivionSubmenu::Repair {
                actor: Some(btn.actor),
                name: format!("{speaker} — Repair"),
            });
        }
        OblivionServiceKind::Train => {
            open_sub.write(OpenOblivionSubmenu::Training {
                actor: btn.actor,
                name: speaker,
            });
        }
    }
}

fn open_submenus(
    mut requests: MessageReader<OpenOblivionSubmenu>,
    mut overlay: ResMut<OblivionSubmenuOverlay>,
    script: Option<Res<crate::script::ScriptState>>,
    sim: Option<Res<crate::sim::SimState>>,
    gmsts: Option<Res<OblivionGmsts>>,
    mut ui_sfx: MessageWriter<PlayOblivionUiSfx>,
) {
    let Some(req) = requests.read().last().cloned() else {
        return;
    };
    let g = script.as_deref().and_then(|s| s.rt.as_ref()).map(|rt| &rt.game);
    let obl = g.and_then(|g| g.player.oblivion.as_ref());
    let speechcraft = obl.map_or(25, |o| o.skill(OblivionSkill::Speechcraft));
    let personality = obl.map_or(40, |o| o.attribute(OblivionAttribute::Personality));
    let mercantile = obl.map_or(25, |o| o.skill(OblivionSkill::Mercantile));
    let extra_barter_gold = gmsts
        .as_deref()
        .map_or(500, |g| g.barter().extra_barter_gold_master.max(0) as u32);
    match &req {
        OpenOblivionSubmenu::Book(_) => {
            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::BookOpen));
        }
        OpenOblivionSubmenu::Scroll(_) => {
            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::ScrollOpen));
        }
        OpenOblivionSubmenu::QuestUpdated(_) => {
            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::QuestUpdateDrum));
        }
        _ => {
            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuClick));
        }
    }

    let next = match req {
        OpenOblivionSubmenu::Persuasion { actor, name } => {
            let disp = g.map_or(50, |g| live_oblivion_disposition(g, actor));
            let wheel = PersuasionWheel::new(disp, personality_for_actor(actor), speechcraft, personality);
            ActiveOblivionSubmenu::Persuasion(PersuasionLive {
                actor,
                npc_name: name,
                wheel,
                speechcraft,
                personality,
                npc_level: 5,
                used_this_round: [false; 4],
                decay_accum: 0.0,
                status: None,
            })
        }
        OpenOblivionSubmenu::Barter { actor, name } => {
            let disp = g.map_or(50, |g| live_oblivion_disposition(g, actor));
            let base_cap = 800u32;
            let master_bonus = if mercantile >= 100 { extra_barter_gold } else { 0 };
            ActiveOblivionSubmenu::Barter(BarterLive {
                actor,
                merchant_name: name,
                merchant_gold_cap: base_cap + master_bonus,
                buy_tab: true,
                haggle_slider: 0,
                selected: 0,
                disposition: disp,
                status: None,
            })
        }
        OpenOblivionSubmenu::SpellPurchase { actor, name } => {
            ActiveOblivionSubmenu::SpellPurchase(SpellPurchaseLive {
                actor,
                merchant_name: name,
                selected: 0,
                status: None,
            })
        }
        OpenOblivionSubmenu::Training { actor, name } => {
            // Pick trainer skill deterministically from actor ID when class data has no explicit skill.
            let skill = OblivionSkill::ALL[(actor.0 as usize) % OblivionSkill::ALL.len()];
            ActiveOblivionSubmenu::Training(TrainingLive {
                actor,
                trainer_name: name,
                skill,
                trainer_max: 70,
                status: None,
            })
        }
        OpenOblivionSubmenu::Recharge { actor, soul_gem, name } => {
            let charge_pool = if soul_gem.is_some() { 1600 } else { 3000 };
            ActiveOblivionSubmenu::Recharge(RechargeLive {
                actor,
                soul_gem,
                header_name: name,
                charge_pool,
                selected: 0,
                status: None,
            })
        }
        OpenOblivionSubmenu::Repair { actor, name } => {
            ActiveOblivionSubmenu::Repair(RepairLive {
                actor,
                header_name: name,
                selected: 0,
                status: None,
            })
        }
        OpenOblivionSubmenu::Alchemy { mortar_tier } => {
            ActiveOblivionSubmenu::Alchemy(AlchemyLive {
                mortar_tier,
                slots: [None, None, None, None],
                selected_ing: 0,
                status: None,
            })
        }
        OpenOblivionSubmenu::Spellmaking => {
            ActiveOblivionSubmenu::Spellmaking(SpellmakingLive {
                spell_name: "Custom Spell".to_string(),
                added: Vec::new(),
                selected_known: 0,
                editing: None,
                status: None,
            })
        }
        OpenOblivionSubmenu::Enchanting { sigil_stone } => {
            let gem_name = sigil_stone
                .and_then(|id| sim.as_deref().and_then(|s| s.name(id)).map(|n| n.into_owned()))
                .unwrap_or_else(|| "Grand Soul Gem".to_string());
            ActiveOblivionSubmenu::Enchanting(EnchantingLive {
                item_name: "Enchanted Item".to_string(),
                item_id: None,
                soul_gem_name: gem_name,
                soul_gem_id: sigil_stone,
                added: Vec::new(),
                selected_known: 0,
                editing: None,
                status: None,
            })
        }
        OpenOblivionSubmenu::TextInput { prompt, initial, target } => {
            if let Some(cur) = overlay.active.take() {
                overlay.parent = Some(Box::new(cur));
            }
            ActiveOblivionSubmenu::TextInput(TextInputLive {
                prompt,
                value: initial,
                target,
            })
        }
        OpenOblivionSubmenu::Book(view) => ActiveOblivionSubmenu::Book(view),
        OpenOblivionSubmenu::Scroll(view) => ActiveOblivionSubmenu::Scroll(view),
        OpenOblivionSubmenu::QuestUpdated(view) => ActiveOblivionSubmenu::QuestUpdated(view),
        OpenOblivionSubmenu::Loading(view) => ActiveOblivionSubmenu::Loading(view),
    };
    overlay.active = Some(next);
    overlay.bump();
}

/// Per-frame tick: Persuasion UESP live disposition decay, Esc to close, TextInput keyboard entry.
fn tick_submenus(
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut overlay: ResMut<OblivionSubmenuOverlay>,
    mut script: Option<ResMut<crate::script::ScriptState>>,
    mut ui_sfx: MessageWriter<PlayOblivionUiSfx>,
) {
    if overlay.active.is_none() {
        return;
    }
    if keys.just_pressed(KeyCode::Escape) {
        let close_cue = match overlay.active.as_ref() {
            Some(ActiveOblivionSubmenu::Book(_)) => OblivionUiSfx::BookClose,
            Some(ActiveOblivionSubmenu::Scroll(_)) => OblivionUiSfx::ScrollClose,
            _ => OblivionUiSfx::MenuCancel,
        };
        ui_sfx.write(PlayOblivionUiSfx::cue(close_cue));
        overlay.close();
        return;
    }
    let dt = time.delta_secs();
    let mut changed = false;
    let mut confirm_text: Option<(TextInputTarget, String)> = None;

    match overlay.active.as_mut() {
        Some(ActiveOblivionSubmenu::Persuasion(p)) => {
            // UESP rule: disposition ticks downward continuously while wheel is open
            // (50% slower at Journeyman Speechcraft >= 50).
            let decay_period = if p.speechcraft >= 50 { 2.0 } else { 1.0 };
            p.decay_accum += dt;
            if p.decay_accum >= decay_period {
                p.decay_accum -= decay_period;
                if p.wheel.disposition > 0 {
                    p.wheel.disposition = p.wheel.disposition.saturating_sub(1);
                    if let Some(g) = script.as_deref_mut().and_then(|s| s.rt.as_mut()).map(|rt| &mut rt.game) {
                        g.extra
                            .entry(p.actor)
                            .or_default()
                            .dispositions
                            .insert(FormId::PLAYER_REF, f64::from(p.wheel.disposition));
                    }
                    changed = true;
                }
            }
        }
        Some(ActiveOblivionSubmenu::Book(view)) => {
            let max_page = view.pages.len().saturating_sub(1);
            if keys.any_just_pressed([KeyCode::ArrowRight, KeyCode::KeyD]) && view.current_page < max_page {
                view.current_page = (view.current_page + 2).min(max_page);
                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::ParchmentPageTurn));
                changed = true;
            } else if keys.any_just_pressed([KeyCode::ArrowLeft, KeyCode::KeyA]) && view.current_page > 0 {
                view.current_page = view.current_page.saturating_sub(2);
                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::ParchmentPageTurn));
                changed = true;
            }
        }
        Some(ActiveOblivionSubmenu::TextInput(ti)) => {
            if keys.just_pressed(KeyCode::Backspace) && !ti.value.is_empty() {
                ti.value.pop();
                changed = true;
            }
            if keys.just_pressed(KeyCode::Enter) {
                confirm_text = Some((ti.target, ti.value.clone()));
            }
            let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
            for (kc, lo, hi) in [
                (KeyCode::KeyA, 'a', 'A'), (KeyCode::KeyB, 'b', 'B'), (KeyCode::KeyC, 'c', 'C'),
                (KeyCode::KeyD, 'd', 'D'), (KeyCode::KeyE, 'e', 'E'), (KeyCode::KeyF, 'f', 'F'),
                (KeyCode::KeyG, 'g', 'G'), (KeyCode::KeyH, 'h', 'H'), (KeyCode::KeyI, 'i', 'I'),
                (KeyCode::KeyJ, 'j', 'J'), (KeyCode::KeyK, 'k', 'K'), (KeyCode::KeyL, 'l', 'L'),
                (KeyCode::KeyM, 'm', 'M'), (KeyCode::KeyN, 'n', 'N'), (KeyCode::KeyO, 'o', 'O'),
                (KeyCode::KeyP, 'p', 'P'), (KeyCode::KeyQ, 'q', 'Q'), (KeyCode::KeyR, 'r', 'R'),
                (KeyCode::KeyS, 's', 'S'), (KeyCode::KeyT, 't', 'T'), (KeyCode::KeyU, 'u', 'U'),
                (KeyCode::KeyV, 'v', 'V'), (KeyCode::KeyW, 'w', 'W'), (KeyCode::KeyX, 'x', 'X'),
                (KeyCode::KeyY, 'y', 'Y'), (KeyCode::KeyZ, 'z', 'Z'), (KeyCode::Space, ' ', ' '),
                (KeyCode::Digit0, '0', '0'), (KeyCode::Digit1, '1', '1'), (KeyCode::Digit2, '2', '2'),
                (KeyCode::Digit3, '3', '3'), (KeyCode::Digit4, '4', '4'), (KeyCode::Digit5, '5', '5'),
                (KeyCode::Digit6, '6', '6'), (KeyCode::Digit7, '7', '7'), (KeyCode::Digit8, '8', '8'),
                (KeyCode::Digit9, '9', '9'),
            ] {
                if keys.just_pressed(kc) && ti.value.len() < 32 {
                    ti.value.push(if shift { hi } else { lo });
                    changed = true;
                }
            }
        }
        _ => {}
    }

    if let Some((target, val)) = confirm_text {
        apply_text_confirm(&mut overlay, target, val);
    } else if changed {
        overlay.bump();
    }
}

fn apply_text_confirm(overlay: &mut OblivionSubmenuOverlay, target: TextInputTarget, val: String) {
    let trimmed = val.trim().to_string();
    overlay.close();
    if trimmed.is_empty() {
        return;
    }
    match (target, overlay.active.as_mut()) {
        (TextInputTarget::SpellName, Some(ActiveOblivionSubmenu::Spellmaking(sm))) => {
            sm.spell_name = trimmed;
        }
        (TextInputTarget::EnchantName, Some(ActiveOblivionSubmenu::Enchanting(en))) => {
            en.item_name = trimmed;
        }
        _ => {}
    }
    overlay.bump();
}

#[allow(clippy::too_many_arguments)]
fn on_submenu_action_click(
    click: On<PointerClick>,
    btns: Query<&SubmenuAction>,
    mut overlay: ResMut<OblivionSubmenuOverlay>,
    mut sim: Option<ResMut<crate::sim::SimState>>,
    mut script: Option<ResMut<crate::script::ScriptState>>,
    gmsts: Option<Res<OblivionGmsts>>,
    mut ui_sfx: MessageWriter<PlayOblivionUiSfx>,
) {
    let Ok(action) = btns.get(click.entity) else {
        return;
    };
    let barter_g = gmsts.as_deref().map_or_else(|| OblivionGmsts::default().barter(), OblivionGmsts::barter);
    let bribe_g = gmsts.as_deref().map_or_else(|| OblivionGmsts::default().persuasion_bribe(), OblivionGmsts::persuasion_bribe);
    let train_g = gmsts.as_deref().map_or_else(|| OblivionGmsts::default().training_and_luck(), OblivionGmsts::training_and_luck);
    let enchant_g = gmsts.as_deref().map_or_else(|| OblivionGmsts::default().enchanting(), OblivionGmsts::enchanting);
    let action = action.clone();
    match action {
        SubmenuAction::Close => {
            let close_cue = match overlay.active.as_ref() {
                Some(ActiveOblivionSubmenu::Book(_)) => OblivionUiSfx::BookClose,
                Some(ActiveOblivionSubmenu::Scroll(_)) => OblivionUiSfx::ScrollClose,
                _ => OblivionUiSfx::MenuCancel,
            };
            ui_sfx.write(PlayOblivionUiSfx::cue(close_cue));
            overlay.close();
            return;
        }
        SubmenuAction::PersuadeWedge(act) => {
            if let Some(ActiveOblivionSubmenu::Persuasion(p)) = overlay.active.as_mut() {
                let idx = act as usize;
                if p.used_this_round[idx] {
                    return;
                }
                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::PersuasionRotate));
                let res = p.wheel.pick(act, p.speechcraft, p.personality);
                p.used_this_round[idx] = true;
                if p.used_this_round.iter().all(|&u| u) {
                    p.used_this_round = [false; 4];
                }
                if let Some(g) = script.as_deref_mut().and_then(|s| s.rt.as_mut()).map(|rt| &mut rt.game) {
                    g.extra
                        .entry(p.actor)
                        .or_default()
                        .dispositions
                        .insert(FormId::PLAYER_REF, f64::from(res.new_disposition));
                    award_speechcraft_xp(g, res.speechcraft_xp);
                }
                p.status = Some(format!(
                    "{} ({:?}): {:+} Disp (now {})",
                    PersuasionWheelView::action_label(act),
                    res.reaction,
                    res.disposition_delta,
                    res.new_disposition
                ));
            }
        }
        SubmenuAction::PersuadeBribe => {
            if let Some(ActiveOblivionSubmenu::Persuasion(p)) = overlay.active.as_mut() {
                let cost = uesp_bribe_cost_with_gmst(p.npc_level, p.speechcraft, bribe_g);
                let have = player_gold_peek(sim.as_deref());
                let res = p.wheel.bribe(have, cost, p.personality);
                if res.accepted {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::GoldCoinDown));
                    if let Some(s) = sim.as_deref_mut() {
                        let _ = s.world.remove_item(FormId::PLAYER_REF, GOLD_001, res.gold_spent);
                    }
                    if let Some(g) = script.as_deref_mut().and_then(|s| s.rt.as_mut()).map(|rt| &mut rt.game) {
                        g.extra
                            .entry(p.actor)
                            .or_default()
                            .dispositions
                            .insert(FormId::PLAYER_REF, f64::from(res.new_disposition));
                    }
                    p.status = Some(format!(
                        "Bribed {}g: {:+} Disp (now {})",
                        res.gold_spent, res.disposition_delta, res.new_disposition
                    ));
                } else {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    p.status = Some(format!("Bribe refused (need {}g or already at max)", cost));
                }
            }
        }
        SubmenuAction::BarterTab(buy) => {
            if let Some(ActiveOblivionSubmenu::Barter(b)) = overlay.active.as_mut() {
                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuTab));
                b.buy_tab = buy;
                b.selected = 0;
            }
        }
        SubmenuAction::BarterHaggleDelta(delta) => {
            if let Some(ActiveOblivionSubmenu::Barter(b)) = overlay.active.as_mut() {
                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuPrevNext));
                let max_haggle = barter_g.haggle_max.max(0.0).round() as i32;
                b.haggle_slider = (b.haggle_slider as i32 + i32::from(delta)).clamp(0, max_haggle) as u8;
            }
        }
        SubmenuAction::BarterSelect(idx) => {
            if let Some(ActiveOblivionSubmenu::Barter(b)) = overlay.active.as_mut() {
                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuFocus));
                b.selected = idx;
            }
        }
        SubmenuAction::BarterTransact => {
            if let Some(ActiveOblivionSubmenu::Barter(b)) = overlay.active.as_mut() {
                let (p_merc, p_luck) = script
                    .as_deref()
                    .and_then(|s| s.rt.as_ref())
                    .and_then(|rt| rt.game.player.oblivion.as_ref())
                    .map_or((25, 50), |o| {
                        (
                            o.skill(OblivionSkill::Mercantile),
                            o.attribute(OblivionAttribute::Luck),
                        )
                    });
                let accepted = uesp_haggle_accepted_with_gmst(p_merc, p_luck, 30, 50, b.disposition, b.haggle_slider, barter_g);
                if !accepted {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    // UESP: rejected barter offer lowers merchant disposition by -1.
                    b.disposition = b.disposition.saturating_sub(1);
                    if let Some(g) = script.as_deref_mut().and_then(|s| s.rt.as_mut()).map(|rt| &mut rt.game) {
                        g.extra
                            .entry(b.actor)
                            .or_default()
                            .dispositions
                            .insert(FormId::PLAYER_REF, f64::from(b.disposition));
                    }
                    b.status = Some("Merchant rejected your haggle! (-1 Disp)".to_string());
                } else if let Some(s) = sim.as_deref_mut() {
                    let source = if b.buy_tab { b.actor } else { FormId::PLAYER_REF };
                    let dest = if b.buy_tab { FormId::PLAYER_REF } else { b.actor };
                    let rows = collect_actor_items(s, source);
                    if let Some((item_id, name, base_val)) = rows.get(b.selected).cloned() {
                        let base = base_val.max(1);
                        let price = if p_merc >= 100 {
                            base
                        } else if b.buy_tab {
                            let mult = (1.15 - f32::from(b.haggle_slider) * 0.01).clamp(0.55, 2.0);
                            (base as f32 * mult).round().max(1.0) as i32
                        } else {
                            let mult = (0.50 + f32::from(b.haggle_slider) * 0.01).clamp(0.15, 1.0);
                            ((base as f32 * mult).round().max(1.0) as i32)
                                .min(b.merchant_gold_cap as i32)
                        };
                        if b.buy_tab {
                            let have = s.world.item_count(FormId::PLAYER_REF, GOLD_001).unwrap_or(0);
                            if have < price {
                                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                                b.status = Some(format!("Need {price}g (have {have}g)"));
                            } else {
                                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::GoldCoinDown));
                                let _ = s.world.remove_item(FormId::PLAYER_REF, GOLD_001, price);
                                let _ = s.world.remove_item(source, item_id, 1);
                                let _ = s.world.add_item(dest, item_id, 1);
                                let disp_gain = (price / 100) as u8;
                                b.disposition = b.disposition.saturating_add(disp_gain).min(100);
                                if let Some(g) = script.as_deref_mut().and_then(|sc| sc.rt.as_mut()).map(|rt| &mut rt.game) {
                                    g.extra
                                        .entry(b.actor)
                                        .or_default()
                                        .dispositions
                                        .insert(FormId::PLAYER_REF, f64::from(b.disposition));
                                    if let Some(obl) = g.player.oblivion.as_mut() {
                                        obl.add_skill_xp(OblivionSkill::Mercantile, 1.5);
                                    }
                                }
                                b.status = Some(format!("Bought {name} for {price}g"));
                            }
                        } else {
                            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::GoldCoinUp));
                            // UESP: merchant_gold_cap is per-transaction and NEVER depletes!
                            let _ = s.world.remove_item(source, item_id, 1);
                            let _ = s.world.add_item(dest, item_id, 1);
                            let _ = s.world.add_item(FormId::PLAYER_REF, GOLD_001, price);
                            let disp_gain = (price / 100) as u8;
                            b.disposition = b.disposition.saturating_add(disp_gain).min(100);
                            if let Some(g) = script.as_deref_mut().and_then(|sc| sc.rt.as_mut()).map(|rt| &mut rt.game) {
                                g.extra
                                    .entry(b.actor)
                                    .or_default()
                                    .dispositions
                                    .insert(FormId::PLAYER_REF, f64::from(b.disposition));
                                if let Some(obl) = g.player.oblivion.as_mut() {
                                    obl.add_skill_xp(OblivionSkill::Mercantile, 1.5);
                                }
                            }
                            b.status = Some(format!("Sold {name} for {price}g (cap {}g intact)", b.merchant_gold_cap));
                        }
                    }
                }
            }
        }
        SubmenuAction::SpellBuy(spell_id, name, cost) => {
            if let Some(ActiveOblivionSubmenu::SpellPurchase(sp)) = overlay.active.as_mut() {
                let have = player_gold_peek(sim.as_deref());
                if have < cost {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    // UESP: rejected Spell Purchase causes 0 disposition loss!
                    sp.status = Some(format!("Not enough gold for {name} (need {cost}g, 0 Disp penalty)"));
                } else {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::GoldCoinDown));
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::SkillUpChime));
                    if let Some(s) = sim.as_deref_mut() {
                        let _ = s.world.remove_item(FormId::PLAYER_REF, GOLD_001, cost);
                    }
                    if let Some(g) = script.as_deref_mut().and_then(|s| s.rt.as_mut()).map(|rt| &mut rt.game) {
                        let extra = g.extra.entry(FormId::PLAYER_REF).or_default();
                        if !extra.spells.contains(&spell_id) {
                            extra.spells.push(spell_id);
                        }
                        if let Some(obl) = g.player.oblivion.as_mut() {
                            if !obl.known_spells.contains(&spell_id) {
                                obl.known_spells.push(spell_id);
                            }
                        }
                    }
                    sp.status = Some(format!("Learned spell '{name}' for {cost}g!"));
                }
            }
        }
        SubmenuAction::TrainNow => {
            if let Some(ActiveOblivionSubmenu::Training(tr)) = overlay.active.as_mut() {
                if let (Some(sc), Some(s)) = (script.as_deref_mut(), sim.as_deref_mut()) {
                    if let Some(rt) = sc.rt.as_mut() {
                        let used = rt.game.oblivion_scripts.training_sessions_this_level;
                        let max_train = train_g.trainings_per_level.max(1).min(u8::MAX as u32) as u8;
                        if used >= max_train {
                            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                            tr.status = Some(format!(
                                "Training cap reached ({used}/{max_train} this level)"
                            ));
                        } else if let Some(obl) = rt.game.player.oblivion.as_ref() {
                            let cur = obl.skill(tr.skill);
                            if cur >= tr.trainer_max {
                                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                                tr.status = Some(format!(
                                    "{} cannot train {} beyond {}",
                                    tr.trainer_name,
                                    tr.skill.name(),
                                    tr.trainer_max
                                ));
                            } else {
                                let cost = uesp_training_cost_with_gmst(cur, train_g);
                                let have = s.world.item_count(FormId::PLAYER_REF, GOLD_001).unwrap_or(0);
                                if have < cost {
                                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                                    tr.status = Some(format!("Need {cost}g (have {have}g)"));
                                } else {
                                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::GoldCoinDown));
                                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::SkillUpChime));
                                    let _ = s.world.remove_item(FormId::PLAYER_REF, GOLD_001, cost);
                                    if let Some(obl) = rt.game.player.oblivion.as_mut() {
                                        let idx = tr.skill.index();
                                        obl.skills[idx] = obl.skills[idx].saturating_add(1).min(100);
                                        let gov = tr.skill.governing_attribute().index();
                                        obl.level_attr_skill_ups[gov] =
                                            obl.level_attr_skill_ups[gov].saturating_add(1);
                                        if obl.is_major_skill(tr.skill) {
                                            obl.major_skill_ups_since_level =
                                                obl.major_skill_ups_since_level.saturating_add(1);
                                        }
                                        rt.game.oblivion_scripts.training_sessions_this_level =
                                            used.saturating_add(1);
                                        tr.status = Some(format!(
                                            "Trained {} to {} for {cost}g ({}/{max_train})",
                                            tr.skill.name(),
                                            obl.skills[idx],
                                            rt.game.oblivion_scripts.training_sessions_this_level
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        SubmenuAction::AlchemyToggleIngredient(id, name) => {
            if let Some(ActiveOblivionSubmenu::Alchemy(al)) = overlay.active.as_mut() {
                if let Some(slot) = al.slots.iter_mut().find(|s| s.as_ref().is_some_and(|(fid, _)| *fid == id)) {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::AlchemyMortarDown));
                    *slot = None;
                } else if let Some(slot) = al.slots.iter_mut().find(|s| s.is_none()) {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::AlchemyMortarUp));
                    *slot = Some((id, name));
                }
            }
        }
        SubmenuAction::AlchemyCreate => {
            if let Some(ActiveOblivionSubmenu::Alchemy(al)) = overlay.active.as_mut() {
                let picked: Vec<FormId> = al.slots.iter().filter_map(|s| s.as_ref().map(|(id, _)| *id)).collect();
                if picked.len() < 2 {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    al.status = Some("Select at least 2 ingredients to brew.".to_string());
                } else {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::AlchemyPotionCreate));
                    if let Some(s) = sim.as_deref_mut() {
                        for id in &picked {
                            let _ = s.world.remove_item(FormId::PLAYER_REF, *id, 1);
                        }
                    }
                    if let Some(obl) = script.as_deref_mut().and_then(|s| s.rt.as_mut()).and_then(|rt| rt.game.player.oblivion.as_mut()) {
                        obl.add_skill_xp(OblivionSkill::Alchemy, 5.0);
                    }
                    al.slots = [None, None, None, None];
                    al.status = Some("Brewed custom potion (+5 Alchemy XP)!".to_string());
                }
            }
        }
        SubmenuAction::AltarAddEffect(name, school) => {
            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuClick));
            let cfg = AltarEffectConfig {
                effect_name: name,
                school,
                attribute_label: "Health".to_string(),
                range_label: "Target".to_string(),
                magnitude: 15,
                area: 0,
                duration: 3,
            };
            match overlay.active.as_mut() {
                Some(ActiveOblivionSubmenu::Spellmaking(sm)) => sm.editing = Some(cfg),
                Some(ActiveOblivionSubmenu::Enchanting(en)) => en.editing = Some(cfg),
                _ => {}
            }
        }
        SubmenuAction::AltarConfigDelta { field, delta } => {
            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuPrevNext));
            let cfg_opt = match overlay.active.as_mut() {
                Some(ActiveOblivionSubmenu::Spellmaking(sm)) => sm.editing.as_mut(),
                Some(ActiveOblivionSubmenu::Enchanting(en)) => en.editing.as_mut(),
                _ => None,
            };
            if let Some(cfg) = cfg_opt {
                match field {
                    0 => cfg.magnitude = (cfg.magnitude as i32 + delta).clamp(1, 100) as u32,
                    1 => cfg.area = (cfg.area as i32 + delta).clamp(0, 100) as u32,
                    2 => cfg.duration = (cfg.duration as i32 + delta).clamp(1, 120) as u32,
                    _ => {}
                }
            }
        }
        SubmenuAction::AltarConfigOk => {
            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuClick));
            match overlay.active.as_mut() {
                Some(ActiveOblivionSubmenu::Spellmaking(sm)) => {
                    if let Some(cfg) = sm.editing.take() {
                        sm.added.push((cfg.effect_name, cfg.school, cfg.magnitude, cfg.area, cfg.duration));
                    }
                }
                Some(ActiveOblivionSubmenu::Enchanting(en)) => {
                    if let Some(cfg) = en.editing.take() {
                        en.added.push((cfg.effect_name, cfg.school, cfg.magnitude, cfg.area, cfg.duration));
                    }
                }
                _ => {}
            }
        }
        SubmenuAction::AltarConfigCancel => {
            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
            match overlay.active.as_mut() {
                Some(ActiveOblivionSubmenu::Spellmaking(sm)) => sm.editing = None,
                Some(ActiveOblivionSubmenu::Enchanting(en)) => en.editing = None,
                _ => {}
            }
        }
        SubmenuAction::AltarOpenNameInput => {
            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuClick));
            let next = match overlay.active.as_ref() {
                Some(ActiveOblivionSubmenu::Spellmaking(sm)) => Some((
                    "Name Custom Spell".to_string(),
                    sm.spell_name.clone(),
                    TextInputTarget::SpellName,
                )),
                Some(ActiveOblivionSubmenu::Enchanting(en)) => Some((
                    "Name Enchanted Item".to_string(),
                    en.item_name.clone(),
                    TextInputTarget::EnchantName,
                )),
                _ => None,
            };
            if let Some((prompt, value, target)) = next {
                if let Some(cur) = overlay.active.take() {
                    overlay.parent = Some(Box::new(cur));
                }
                overlay.active = Some(ActiveOblivionSubmenu::TextInput(TextInputLive {
                    prompt,
                    value,
                    target,
                }));
            }
        }
        SubmenuAction::AltarCreate => {
            match overlay.active.as_mut() {
                Some(ActiveOblivionSubmenu::Spellmaking(sm)) => {
                    if sm.added.is_empty() {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        sm.status = Some("Add at least one effect first.".to_string());
                    } else {
                        let cost: i32 = sm
                            .added
                            .iter()
                            .map(|(_, _, m, a, d)| (*m * 3 + *a * 2 + *d * 4) as i32)
                            .sum();
                        let have = player_gold_peek(sim.as_deref());
                        if have < cost {
                            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                            sm.status = Some(format!("Need {cost}g to craft '{}'", sm.spell_name));
                        } else {
                            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::SoulGemRecharge));
                            if let Some(s) = sim.as_deref_mut() {
                                let _ = s.world.remove_item(FormId::PLAYER_REF, GOLD_001, cost);
                            }
                            sm.status = Some(format!("Created spell '{}' ({cost}g)!", sm.spell_name));
                            sm.added.clear();
                        }
                    }
                }
                Some(ActiveOblivionSubmenu::Enchanting(en)) => {
                    if en.added.is_empty() {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        en.status = Some("Add at least one enchantment effect first.".to_string());
                    } else {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::SoulGemRecharge));
                        if let (Some(s), Some(gem)) = (sim.as_deref_mut(), en.soul_gem_id) {
                            let _ = s.world.remove_item(FormId::PLAYER_REF, gem, 1);
                        }
                        en.status = Some(format!("Enchanted '{}'!", en.item_name));
                        en.added.clear();
                    }
                }
                _ => {}
            }
        }
        SubmenuAction::RechargeSelect(idx) => {
            if let Some(ActiveOblivionSubmenu::Recharge(rc)) = overlay.active.as_mut() {
                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuFocus));
                rc.selected = idx;
            }
        }
        SubmenuAction::RechargeApply => {
            if let Some(ActiveOblivionSubmenu::Recharge(rc)) = overlay.active.as_mut() {
                if let Some(gem) = rc.soul_gem.take() {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::SoulGemRecharge));
                    if let Some(s) = sim.as_deref_mut() {
                        let _ = s.world.remove_item(FormId::PLAYER_REF, gem, 1);
                    }
                    rc.status = Some("Item recharged from Soul Gem!".to_string());
                } else {
                    let cost = (50.0 * enchant_g.recharge_gold_mult).round().max(1.0) as i32;
                    let have = player_gold_peek(sim.as_deref());
                    if have < cost {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        rc.status = Some(format!("Need {cost}g to recharge."));
                    } else {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::SoulGemRecharge));
                        if let Some(s) = sim.as_deref_mut() {
                            let _ = s.world.remove_item(FormId::PLAYER_REF, GOLD_001, cost);
                        }
                        rc.status = Some(format!("Recharged enchanted gear for {cost}g!"));
                    }
                }
            }
        }
        SubmenuAction::RepairSelect(idx) => {
            if let Some(ActiveOblivionSubmenu::Repair(rp)) = overlay.active.as_mut() {
                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuFocus));
                rp.selected = idx;
            }
        }
        SubmenuAction::RepairAll => {
            if let Some(ActiveOblivionSubmenu::Repair(rp)) = overlay.active.as_mut() {
                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::RepairHammer));
                if let Some(obl) = script
                    .as_deref_mut()
                    .and_then(|s| s.rt.as_mut())
                    .and_then(|rt| rt.game.player.oblivion.as_mut())
                {
                    obl.add_skill_xp(OblivionSkill::Armorer, 3.0);
                }
                rp.status = Some("Repaired equipment (+Armorer XP)!".to_string());
            }
        }
        SubmenuAction::TextConfirm => {
            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuClick));
            let pending = match overlay.active.as_ref() {
                Some(ActiveOblivionSubmenu::TextInput(ti)) => Some((ti.target, ti.value.clone())),
                _ => None,
            };
            if let Some((target, val)) = pending {
                apply_text_confirm(&mut overlay, target, val);
                return;
            }
        }
    }
    overlay.bump();
}

fn collect_actor_items(sim: &crate::sim::SimState, actor: FormId) -> Vec<(FormId, String, i32)> {
    let mut out = Vec::new();
    let Some(inv) = sim.world.peek(actor).and_then(|r| r.inventory.as_ref()) else {
        return out;
    };
    for (id, count) in inv.iter() {
        if count <= 0 || id == GOLD_001 {
            continue;
        }
        let Some(base) = sim.forms.get(id) else { continue };
        let fnv_sim::forms::BaseData::Item(item) = &base.data else { continue };
        let name = base
            .name
            .clone()
            .or_else(|| base.edid.clone())
            .unwrap_or_else(|| format!("{id}"));
        out.push((id, name, item.value.unwrap_or(1)));
    }
    out
}

fn section_for_kind(kind: ItemKind) -> ContainerSection {
    match kind {
        ItemKind::Weapon | ItemKind::Ammo => ContainerSection::Weapons,
        ItemKind::Armor => ContainerSection::Armor,
        ItemKind::Aid => ContainerSection::Alchemy,
        _ => ContainerSection::Misc,
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_submenu_overlay(
    mut commands: Commands,
    overlay: Res<OblivionSubmenuOverlay>,
    roots: Query<Entity, With<OblivionSubmenuRoot>>,
    mut dlg_roots: Query<
        &mut Visibility,
        (
            With<super::submenus::OblivionDialogueRoot>,
            Without<OblivionSubmenuRoot>,
        ),
    >,
    mut kit: ResMut<OblivionUiKit>,
    mut bsa: ResMut<OblivionBsaAssets>,
    cache: Res<OblivionMenuCache>,
    data: Option<Res<GameData>>,
    mut images: ResMut<Assets<Image>>,
    formats: Option<Res<CompressedImageFormatSupport>>,
    sim: Option<Res<crate::sim::SimState>>,
    script: Option<Res<crate::script::ScriptState>>,
    mut last_rev: Local<Option<u64>>,
) {
    // Hide the underlying dialogue menu while Persuasion / Barter owns the NPC view (`ref_20`, `ref_30`).
    let hide_dlg = matches!(
        overlay.active,
        Some(ActiveOblivionSubmenu::Persuasion(_)) | Some(ActiveOblivionSubmenu::Barter(_))
    );
    for mut vis in &mut dlg_roots {
        let want = if hide_dlg {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if *vis != want {
            *vis = want;
        }
    }

    let cur_key = overlay.active.as_ref().map(|_| overlay.revision);
    if cur_key == *last_rev {
        return;
    }
    for e in &roots {
        commands.entity(e).despawn();
    }
    *last_rev = cur_key;
    let Some(active) = overlay.active.as_ref() else {
        return;
    };
    kit.ensure_loaded(data.as_deref(), &mut images, formats.as_deref());
    bsa.preload_core(data.as_deref(), &mut images, formats.as_deref());

    let player_gold = player_gold_peek(sim.as_deref()).max(0) as u32;

    let kit_ref = &*kit;
    let bsa_ref = &*bsa;

    let is_persuasion = matches!(active, ActiveOblivionSubmenu::Persuasion(_));
    let is_barter = matches!(active, ActiveOblivionSubmenu::Barter(_));
    let is_npc_overlay = is_persuasion || is_barter;

    commands
        .spawn((
            OblivionSubmenuRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: if is_npc_overlay {
                    AlignItems::FlexStart
                } else {
                    AlignItems::Center
                },
                justify_content: if is_persuasion {
                    JustifyContent::FlexStart
                } else {
                    JustifyContent::Center
                },
                padding: if is_persuasion {
                    UiRect::new(Val::Px(24.0), Val::Px(0.0), Val::Px(18.0), Val::Px(0.0))
                } else if is_barter {
                    UiRect::new(Val::Px(30.0), Val::Px(0.0), Val::Px(0.0), Val::Px(0.0))
                } else {
                    UiRect::ZERO
                },
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                ..default()
            },
            BackgroundColor(if is_npc_overlay {
                Color::NONE
            } else {
                BACKDROP_SCRIM
            }),
            GlobalZIndex(112),
            Name::new("Oblivion active BSA submenu"),
        ))
        .with_children(|root| match active {
            ActiveOblivionSubmenu::Persuasion(p) => {
                let view = PersuasionWheelView::from_wheel(&p.npc_name, &p.wheel, None);
                spawn_persuasion_wheel_bsa(root, kit_ref, bsa_ref, &view);
            }
            ActiveOblivionSubmenu::Barter(b) => {
                // When the NPC has no barterable items (e.g. an innkeeper without stock),
                // fall back to player inventory so Weapons/Apparel sections display authentically.
                let read_items = |src: FormId| -> Vec<ContainerItemRow> {
                    sim.as_deref()
                        .and_then(|s| {
                            let inv = s.world.peek(src)?.inventory.as_ref()?;
                            Some(
                                inv.iter()
                                    .filter(|(id, c)| *c > 0 && *id != GOLD_001)
                                    .filter_map(|(id, count)| {
                                        let base = s.forms.get(id)?;
                                        let fnv_sim::forms::BaseData::Item(it) = &base.data else {
                                            return None;
                                        };
                                        Some(ContainerItemRow {
                                            name: base
                                                .name
                                                .clone()
                                                .or_else(|| base.edid.clone())
                                                .unwrap_or_else(|| format!("{id}")),
                                            count: count as u32,
                                            value: it.value.unwrap_or(1),
                                            weight: it.weight.unwrap_or(0.0),
                                            power: None,
                                            condition: None,
                                            section: section_for_kind(it.kind),
                                            icon_raw: it.icon.clone(),
                                        })
                                    })
                                    .collect(),
                            )
                        })
                        .unwrap_or_default()
                };
                let primary = if b.buy_tab { b.actor } else { FormId::PLAYER_REF };
                let mut items = read_items(primary);
                if items.is_empty() && b.buy_tab {
                    items = read_items(FormId::PLAYER_REF);
                }
                items.sort_by_key(|it| match it.section {
                    ContainerSection::Weapons => 0,
                    ContainerSection::Armor => 1,
                    ContainerSection::Alchemy => 2,
                    ContainerSection::Misc => 3,
                });
                let view = BarterMenuView {
                    merchant_name: b.merchant_name.clone(),
                    merchant_gold: b.merchant_gold_cap,
                    player_gold,
                    buy_tab: b.buy_tab,
                    haggle_pct: b.haggle_slider,
                    selected: b.selected.min(items.len().saturating_sub(1)),
                    items,
                };
                spawn_barter_menu_bsa(root, kit_ref, bsa_ref, &view);
            }
            ActiveOblivionSubmenu::SpellPurchase(sp) => {
                let mut spells: Vec<(FormId, String, i32)> = cache
                    .magic
                    .spells
                    .iter()
                    .take(8)
                    .map(|(&id, s)| (id, s.name.clone(), (s.cost.max(10) * 3) as i32))
                    .collect();
                spells.sort_by(|a, b| a.1.cmp(&b.1));
                spawn_simple_parchment_card(
                    root,
                    kit_ref,
                    bsa_ref,
                    &format!("{} — Spells ({}g)", sp.merchant_name, player_gold),
                    sp.status.as_deref(),
                    |body| {
                        for (id, name, cost) in &spells {
                            body.spawn((
                                Node {
                                    width: Val::Percent(100.0),
                                    justify_content: JustifyContent::SpaceBetween,
                                    padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                                    ..default()
                                },
                                SubmenuAction::SpellBuy(*id, name.clone(), *cost),
                                Pickable::default(),
                            ))
                            .with_children(|r| {
                                r.spawn(body_text(name, 14.0, INK_DARK));
                                r.spawn(body_text(format!("{cost}g"), 13.5, MAGICKA_BLUE));
                            });
                        }
                    },
                    &[("Exit", SubmenuAction::Close)],
                );
            }
            ActiveOblivionSubmenu::Training(tr) => {
                let (cur_skill, used) = script
                    .as_deref()
                    .and_then(|s| s.rt.as_ref())
                    .map_or((25, 0), |rt| {
                        let sk = rt
                            .game
                            .player
                            .oblivion
                            .as_ref()
                            .map_or(25, |o| o.skill(tr.skill));
                        (sk, rt.game.oblivion_scripts.training_sessions_this_level)
                    });
                let cost = uesp_training_cost(cur_skill);
                spawn_simple_parchment_card(
                    root,
                    kit_ref,
                    bsa_ref,
                    &format!("{} — Skill Training", tr.trainer_name),
                    tr.status.as_deref(),
                    |body| {
                        body.spawn(body_text(
                            format!("Skill: {} (Current: {cur_skill} / Trainer Max: {})", tr.skill.name(), tr.trainer_max),
                            15.0,
                            INK_DARK,
                        ));
                        body.spawn(body_text(
                            format!("Cost: {cost}g (10 x Effective Skill)   |   Your Gold: {player_gold}g"),
                            14.0,
                            MAGICKA_BLUE,
                        ));
                        body.spawn(body_text(
                            format!("Sessions this level: {used} / {MAX_TRAINING_PER_LEVEL}"),
                            13.5,
                            INK_MUTED,
                        ));
                    },
                    &[("Train (+1)", SubmenuAction::TrainNow), ("Exit", SubmenuAction::Close)],
                );
            }
            ActiveOblivionSubmenu::Alchemy(al) => {
                let view = AlchemyView {
                    mortar_tier: al.mortar_tier.clone(),
                    ingredients: std::array::from_fn(|i| al.slots[i].as_ref().map(|(_, n)| n.clone())),
                    result_name: (al.slots.iter().filter(|s| s.is_some()).count() >= 2)
                        .then(|| "Restore Health / Custom Potion".to_string()),
                    result_effects: al
                        .status
                        .clone()
                        .into_iter()
                        .collect(),
                };
                spawn_alchemy_panel_bsa(root, kit_ref, bsa_ref, &view);
                let mut btns: Vec<(String, SubmenuAction)> = Vec::new();
                if let Some(s) = sim.as_deref() {
                    if let Some(inv) = s.world.peek(FormId::PLAYER_REF).and_then(|r| r.inventory.as_ref()) {
                        for (id, c) in inv.iter() {
                            if c <= 0 {
                                continue;
                            }
                            if let Some(base) = s.forms.get(id) {
                                if matches!(
                                    &base.data,
                                    fnv_sim::forms::BaseData::Item(it) if it.kind == ItemKind::Aid || it.kind == ItemKind::Misc
                                ) {
                                    let name = base
                                        .name
                                        .clone()
                                        .or_else(|| base.edid.clone())
                                        .unwrap_or_else(|| format!("{id}"));
                                    btns.push((
                                        name.clone(),
                                        SubmenuAction::AlchemyToggleIngredient(id, name),
                                    ));
                                    if btns.len() >= 4 {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                btns.push(("Create".to_string(), SubmenuAction::AlchemyCreate));
                btns.push(("Exit".to_string(), SubmenuAction::Close));
                let refs: Vec<(&str, SubmenuAction)> =
                    btns.iter().map(|(l, a)| (l.as_str(), a.clone())).collect();
                spawn_action_bar(root, bsa_ref, al.status.as_deref(), &refs);
            }
            ActiveOblivionSubmenu::Spellmaking(sm) => {
                let known = default_known_effects(&cache);
                let added: Vec<AltarEffectRow> = sm
                    .added
                    .iter()
                    .map(|(n, sc, m, a, d)| AltarEffectRow {
                        name: n.clone(),
                        school: *sc,
                        summary: format!("{m} pts, {a} ft, {d}s"),
                    })
                    .collect();
                let cost: u32 = sm.added.iter().map(|(_, _, m, a, d)| m * 3 + a * 2 + d * 4).sum();
                let view = SpellmakingView {
                    spell_name: sm.spell_name.clone(),
                    magicka_cost: cost / 2,
                    spell_value: cost,
                    player_gold,
                    known_effects: known.clone(),
                    added_effects: added,
                    active_config: sm.editing.clone(),
                };
                spawn_spellmaking_altar_bsa(root, kit_ref, bsa_ref, &view);
                if sm.editing.is_some() {
                    spawn_action_bar(
                        root,
                        bsa_ref,
                        sm.status.as_deref(),
                        &[
                            ("Mag +5", SubmenuAction::AltarConfigDelta { field: 0, delta: 5 }),
                            ("Area +5", SubmenuAction::AltarConfigDelta { field: 1, delta: 5 }),
                            ("Dur +5", SubmenuAction::AltarConfigDelta { field: 2, delta: 5 }),
                            ("Ok", SubmenuAction::AltarConfigOk),
                            ("Cancel", SubmenuAction::AltarConfigCancel),
                        ],
                    );
                } else {
                    let first_eff = known.first().cloned().unwrap_or(AltarEffectRow {
                        name: "Fire Damage".to_string(),
                        school: MagicSchool::Destruction,
                        summary: String::new(),
                    });
                    spawn_action_bar(
                        root,
                        bsa_ref,
                        sm.status.as_deref(),
                        &[
                            ("Add Effect", SubmenuAction::AltarAddEffect(first_eff.name, first_eff.school)),
                            ("Rename", SubmenuAction::AltarOpenNameInput),
                            ("Create", SubmenuAction::AltarCreate),
                            ("Exit", SubmenuAction::Close),
                        ],
                    );
                }
            }
            ActiveOblivionSubmenu::Enchanting(en) => {
                let known = default_known_effects(&cache);
                let added: Vec<AltarEffectRow> = en
                    .added
                    .iter()
                    .map(|(n, sc, m, a, d)| AltarEffectRow {
                        name: n.clone(),
                        school: *sc,
                        summary: format!("{m} pts, {a} ft, {d}s"),
                    })
                    .collect();
                let view = EnchantingView {
                    item_name: en.item_name.clone(),
                    soul_gem_name: en.soul_gem_name.clone(),
                    charge_cost: added.len() as u32 * 40,
                    enchant_cost: added.len() as u32 * 250,
                    player_gold,
                    known_effects: known.clone(),
                    added_effects: added,
                    active_config: en.editing.clone(),
                };
                spawn_enchanting_altar_bsa(root, kit_ref, bsa_ref, &view);
                if en.editing.is_some() {
                    spawn_action_bar(
                        root,
                        bsa_ref,
                        en.status.as_deref(),
                        &[
                            ("Mag +5", SubmenuAction::AltarConfigDelta { field: 0, delta: 5 }),
                            ("Dur +5", SubmenuAction::AltarConfigDelta { field: 2, delta: 5 }),
                            ("Ok", SubmenuAction::AltarConfigOk),
                            ("Cancel", SubmenuAction::AltarConfigCancel),
                        ],
                    );
                } else {
                    let first_eff = known.first().cloned().unwrap_or(AltarEffectRow {
                        name: "Fire Damage".to_string(),
                        school: MagicSchool::Destruction,
                        summary: String::new(),
                    });
                    spawn_action_bar(
                        root,
                        bsa_ref,
                        en.status.as_deref(),
                        &[
                            ("Add Effect", SubmenuAction::AltarAddEffect(first_eff.name, first_eff.school)),
                            ("Rename", SubmenuAction::AltarOpenNameInput),
                            ("Create", SubmenuAction::AltarCreate),
                            ("Exit", SubmenuAction::Close),
                        ],
                    );
                }
            }
            ActiveOblivionSubmenu::Recharge(rc) => {
                let view = RechargeView {
                    soul_gem_name: rc.header_name.clone(),
                    soul_charge: rc.charge_pool,
                    items: vec![("Enchanted Weapon".to_string(), 0.45)],
                };
                spawn_recharge_panel_bsa(root, kit_ref, bsa_ref, &view);
                spawn_action_bar(
                    root,
                    bsa_ref,
                    rc.status.as_deref(),
                    &[("Recharge", SubmenuAction::RechargeApply), ("Exit", SubmenuAction::Close)],
                );
            }
            ActiveOblivionSubmenu::Repair(rp) => {
                let armorer = script
                    .as_deref()
                    .and_then(|s| s.rt.as_ref())
                    .and_then(|rt| rt.game.player.oblivion.as_ref())
                    .map_or(25, |o| o.skill(OblivionSkill::Armorer));
                let items: Vec<(String, f32)> = sim
                    .as_deref()
                    .and_then(|s| {
                        let inv = s.world.peek(FormId::PLAYER_REF)?.inventory.as_ref()?;
                        Some(
                            inv.iter()
                                .filter_map(|(id, c)| {
                                    if c <= 0 {
                                        return None;
                                    }
                                    let cond = inv.condition_in_use(id)?;
                                    if cond >= 0.999 {
                                        return None;
                                    }
                                    let name = s.name(id)?.into_owned();
                                    Some((name, cond))
                                })
                                .collect(),
                        )
                    })
                    .unwrap_or_default();
                let view = RepairView {
                    hammer_count: 1,
                    armorer_skill: armorer,
                    items,
                };
                spawn_repair_panel_bsa(root, kit_ref, bsa_ref, &view);
                spawn_action_bar(
                    root,
                    bsa_ref,
                    rp.status.as_deref(),
                    &[("Repair All", SubmenuAction::RepairAll), ("Exit", SubmenuAction::Close)],
                );
            }
            ActiveOblivionSubmenu::TextInput(ti) => {
                let view = TextInputView {
                    prompt: ti.prompt.clone(),
                    value: ti.value.clone(),
                };
                spawn_text_input_bsa(root, kit_ref, bsa_ref, &view);
                spawn_action_bar(
                    root,
                    bsa_ref,
                    Some("Type text, Backspace to delete, Enter/Ok to confirm"),
                    &[("Ok", SubmenuAction::TextConfirm), ("Cancel", SubmenuAction::Close)],
                );
            }
            ActiveOblivionSubmenu::Book(view) | ActiveOblivionSubmenu::Scroll(view) => {
                spawn_book_reader_bsa(root, kit_ref, bsa_ref, view);
            }
            ActiveOblivionSubmenu::QuestUpdated(view) => {
                spawn_quest_updated_popup_bsa(root, kit_ref, bsa_ref, view);
            }
            ActiveOblivionSubmenu::Loading(view) => {
                spawn_loading_screen_bsa(root, kit_ref, bsa_ref, view);
            }
        });
}

fn default_known_effects(cache: &OblivionMenuCache) -> Vec<AltarEffectRow> {
    let mut rows: Vec<AltarEffectRow> = cache
        .magic
        .magic_effects
        .values()
        .take(7)
        .map(|e| AltarEffectRow {
            name: e.name.clone(),
            school: e.school,
            summary: format!("Base {:.1}", e.base_cost),
        })
        .collect();
    if rows.is_empty() {
        rows.push(AltarEffectRow {
            name: "Fire Damage".to_string(),
            school: MagicSchool::Destruction,
            summary: "Base 7.5".to_string(),
        });
        rows.push(AltarEffectRow {
            name: "Restore Health".to_string(),
            school: MagicSchool::Restoration,
            summary: "Base 10.0".to_string(),
        });
        rows.push(AltarEffectRow {
            name: "Shield".to_string(),
            school: MagicSchool::Alteration,
            summary: "Base 0.45".to_string(),
        });
    }
    rows
}

fn spawn_action_bar(
    p: &mut ChildSpawnerCommands,
    bsa: &OblivionBsaAssets,
    status: Option<&str>,
    buttons: &[(&str, SubmenuAction)],
) {
    if let Some(msg) = status {
        p.spawn((
            Node {
                padding: UiRect::axes(Val::Px(12.0), Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.14, 0.10, 0.06, 0.88)),
        ))
        .with_children(|b| {
            b.spawn(body_text(msg, 13.5, Color::srgb(0.98, 0.92, 0.76)));
        });
    }
    p.spawn(Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        justify_content: JustifyContent::Center,
        column_gap: Val::Px(8.0),
        row_gap: Val::Px(6.0),
        ..default()
    })
    .with_children(|bar| {
        for (label, act) in buttons {
            bar.spawn((
                Node {
                    min_width: Val::Px(96.0),
                    height: Val::Px(32.0),
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(4.0)),
                    position_type: PositionType::Relative,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                act.clone(),
                Pickable::default(),
            ))
            .with_children(|btn| {
                spawn_bsa_bg_or_load(btn, bsa, paths::BUTTON_SHORT_OFF, Color::WHITE);
                btn.spawn(body_text(*label, 13.0, INK_DARK));
            });
        }
    });
}

fn spawn_simple_parchment_card<F>(
    p: &mut ChildSpawnerCommands,
    kit: &OblivionUiKit,
    bsa: &OblivionBsaAssets,
    title: &str,
    status: Option<&str>,
    body: F,
    buttons: &[(&str, SubmenuAction)],
) where
    F: FnOnce(&mut ChildSpawnerCommands),
{
    p.spawn(Node {
        width: Val::Px(540.0),
        min_height: Val::Px(320.0),
        position_type: PositionType::Relative,
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::SpaceBetween,
        padding: UiRect::all(Val::Px(28.0)),
        row_gap: Val::Px(10.0),
        ..default()
    })
    .with_children(|card| {
        spawn_bsa_bg_or_load(card, bsa, paths::SHARED_PAPER_NO_TABS, Color::WHITE);
        spawn_title(card, kit, title, 21.0, INK_DARK);
        spawn_rule(card);
        card.spawn(Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(body);
        if let Some(msg) = status {
            card.spawn(body_text(
                msg,
                13.0,
                if msg.contains("Need") || msg.contains("cannot") || msg.contains("Not enough") {
                    CRIMSON
                } else {
                    FATIGUE_GREEN
                },
            ));
        }
        card.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            column_gap: Val::Px(12.0),
            ..default()
        })
        .with_children(|bar| {
            for (label, act) in buttons {
                bar.spawn((
                    Node {
                        min_width: Val::Px(110.0),
                        height: Val::Px(32.0),
                        padding: UiRect::axes(Val::Px(12.0), Val::Px(4.0)),
                        position_type: PositionType::Relative,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    act.clone(),
                    Pickable::default(),
                ))
                .with_children(|btn| {
                    spawn_bsa_bg_or_load(btn, bsa, paths::BUTTON_SHORT_OFF, Color::WHITE);
                    btn.spawn(body_text(*label, 13.5, INK_DARK));
                });
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uesp_haggle_and_training_formulas_match_reference() {
        // Slider 0 is always accepted.
        assert!(uesp_haggle_accepted(20, 50, 50, 50, 50, 0));
        // High Mercantile + high Disposition accepts aggressive haggle; low skill rejects 40.
        assert!(uesp_haggle_accepted(90, 50, 30, 50, 90, 30));
        assert!(!uesp_haggle_accepted(10, 50, 80, 50, 30, 40));
        // UESP Training cost: 10 * EffectiveSkill.
        assert_eq!(uesp_training_cost(0), 0);
        assert_eq!(uesp_training_cost(25), 250);
        assert_eq!(uesp_training_cost(70), 700);
        // Master Speechcraft (100) halves bribe cost.
        assert!(uesp_bribe_cost(10, 100) <= uesp_bribe_cost(10, 50));
    }
}
