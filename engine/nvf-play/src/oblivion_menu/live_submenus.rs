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
    spawn_quest_updated_popup_bsa, spawn_recharge_panel_bsa,
    spawn_spellmaking_altar_bsa, spawn_text_input_bsa, AlchemyIngredientChoice, AlchemyView,
    AltarEffectConfig, AltarEffectRow, BarterMenuView, BookReaderView, ContainerItemRow,
    ContainerSection, EnchantingView, LoadingScreenView, OblivionDialogServiceButton,
    OblivionServiceKind, PersuasionWheelView, QuestUpdatedPopupView, RechargeView, RepairView,
    SpellmakingView, TextInputView,
};
use super::{is_oblivion, OblivionMenuCache};
use crate::dialogue::ViewInput;
use crate::dialogue_menu::{live_oblivion_disposition, DialogueMenu};
use crate::oblivion_gmsts::OblivionGmsts;
use crate::ui_sounds::PlayOblivionUiSfx;
use bevy::image::CompressedImageFormatSupport;
use bevy::prelude::*;
use fnv_game::oblivion_chargen::MISC_REPAIR_HAMMER;
use fnv_game::oblivion_gmst::{BarterGmsts, PersuasionBribeGmsts, TrainingAndLuckGmsts};
use fnv_game::oblivion_magic::{
    create_custom_spell, enchant_item, preview_craft_alchemy, recharge_weapon_with_gem,
    visible_ingredient_effects, ApparatusLoadout, ApparatusType, CastDelivery, CraftedKind,
    EffectItemDef, EnchantSource, EnchantTarget, EnchantmentDef, EnchantmentType, IngredientDef,
    InventorySoulGem, MagicSchool, OblivionMagicData, OblivionMagicEffectDef, SoulLevel, SpellDef,
    SpellType, MGEF_FLAG_ENCHANTING, MGEF_FLAG_SPELLMAKING,
};
use fnv_game::oblivion_rpg::{MasteryTier, OblivionAttribute, OblivionSkill};
use fnv_game::oblivion_scripts::GOLD_001;
use fnv_game::oblivion_systems::{
    award_speechcraft_xp, NpcPersonality, PersuasionAction, PersuasionWheel, ReactionLevel,
    MAX_TRAINING_PER_LEVEL,
};
use fnv_sim::forms::ItemKind;
use fnv_sim::inventory::Extra;
use fnv_sim::FormId;
use std::collections::BTreeSet;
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
    pub merchant_mercantile: u8,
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
    pub offers_training: bool,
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
    pub added_sigs: Vec<[u8; 4]>,
    pub added_meta: Vec<(CastDelivery, i32)>,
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
    pub added_sigs: Vec<[u8; 4]>,
    pub added_meta: Vec<(CastDelivery, i32)>,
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
    pub target_charge: f32,
    pub target_max_charge: f32,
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
    AltarCycleAttribute,
    AltarCycleRange,
    AltarConfigDelta { field: u8, delta: i32 },
    AltarConfigOk,
    AltarConfigCancel,
    AltarOpenNameInput,
    AltarCreate,
    EnchantCycleItem,
    EnchantCycleSoulGem,
    // Recharge / Repair
    RechargeSelect(usize),
    RechargeApply,
    RepairSelect(usize),
    RepairAll,
    // TextInput
    TextConfirm,
}

/// Tracks last seen `RefreshTopicList` counter for dialogue topic cache invalidation.
#[derive(Resource, Default)]
struct DialogueTopicSyncState {
    last_refresh_count: u32,
}

/// Live system consuming `actor_suppresses_rumors` (`SetNoRumors`) and
/// `topic_list_refresh_count` (`RefreshTopicList`) against the active `DialogueMenu`.
fn sync_dialogue_rumors_and_refresh(
    mut sync_state: ResMut<DialogueTopicSyncState>,
    mut menu: Option<ResMut<DialogueMenu>>,
    svc_btns: Query<&OblivionDialogServiceButton>,
    script: Option<Res<crate::script::ScriptState>>,
    mut overlay: ResMut<OblivionSubmenuOverlay>,
) {
    let Some(g) = script
        .as_deref()
        .and_then(|s| s.rt.as_ref())
        .map(|rt| &rt.game)
    else {
        return;
    };
    let refresh_count = topic_list_refresh_count(g);
    if refresh_count != sync_state.last_refresh_count {
        sync_state.last_refresh_count = refresh_count;
        overlay.bump();
    }
    if let Some(dlg) = menu.as_deref_mut() {
        let speaker_actor = svc_btns.iter().next().map(|b| b.actor);
        if let Some(actor) = speaker_actor {
            if actor_suppresses_rumors(g, actor) {
                if let Some(view) = dlg.view.as_mut() {
                    let before = view.choices.len();
                    view.choices
                        .retain(|c| !c.label.trim().eq_ignore_ascii_case("Rumors"));
                    if view.choices.len() != before {
                        if dlg.selected >= view.choices.len() {
                            dlg.selected = view.choices.len().saturating_sub(1);
                        }
                        overlay.bump();
                    }
                }
            }
        }
    }
}

pub fn install(app: &mut App) {
    app.init_resource::<OblivionSubmenuOverlay>()
        .init_resource::<OblUiTestAid>()
        .init_resource::<DialogueTopicSyncState>()
        .add_message::<OpenOblivionSubmenu>()
        .add_observer(on_dialogue_service_click)
        .add_observer(on_submenu_action_click)
        .add_systems(
            Update,
            (
                run_obl_ui_test_aid,
                open_submenus,
                sync_dialogue_rumors_and_refresh,
                tick_submenus,
                draw_submenu_overlay,
            )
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

/// Splits cleaned book text into balanced facing pages using a measured line budget
/// (`max_chars_per_line` × `max_lines_per_page`, reserving space for paragraph breaks and
/// the title heading on page 1) instead of arbitrary raw character cuts (`ref_31.jpg`, `T107`).
fn split_book_pages(text: &str, _max_chars_legacy: usize) -> Vec<String> {
    const LINE_CHARS: usize = 36;
    const LINES_PER_PAGE: usize = 16;
    const PAGE1_LINES: usize = 13;

    let clean = crate::book_menu::parse_book_text(text);
    if clean.trim().is_empty() {
        return vec![String::new()];
    }
    let mut pages = Vec::new();
    let mut cur = String::new();
    let mut used_lines = 0usize;
    let mut cur_line_len = 0usize;

    let line_cap = |page_count: usize| {
        if page_count == 0 {
            PAGE1_LINES
        } else {
            LINES_PER_PAGE
        }
    };

    for para in clean.split("\n\n") {
        let p = para.trim();
        if p.is_empty() {
            continue;
        }
        if !cur.is_empty() {
            if used_lines + 2 >= line_cap(pages.len()) {
                pages.push(std::mem::take(&mut cur).trim_end().to_string());
                used_lines = 0;
                cur_line_len = 0;
            } else {
                cur.push_str("\n\n");
                used_lines += 2;
                cur_line_len = 0;
            }
        }
        for word in p.split_whitespace() {
            let wlen = word.chars().count();
            let add_space = usize::from(cur_line_len > 0);
            if cur_line_len > 0 && cur_line_len + add_space + wlen > LINE_CHARS {
                if used_lines + 1 >= line_cap(pages.len()) {
                    pages.push(std::mem::take(&mut cur).trim_end().to_string());
                    used_lines = 0;
                    cur_line_len = 0;
                } else {
                    cur.push(' ');
                    used_lines += 1;
                    cur_line_len = 0;
                }
            } else if cur_line_len > 0 {
                cur.push(' ');
                cur_line_len += 1;
            }
            cur.push_str(word);
            cur_line_len += wlen;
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
    mut open_container: MessageWriter<crate::OpenContainer>,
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
            "map" => {
                super::journal_map::set_journal_sub_tab(super::journal_map::JournalSubTab::WorldMap);
                menu_state.pending_tab = Some(super::OblivionTab::JournalMap);
                menu_state.set_tab(super::OblivionTab::JournalMap);
                open_inv.write(super::OpenInventory);
            }
            "stats" => {
                menu_state.pending_tab = Some(super::OblivionTab::Stats);
                menu_state.set_tab(super::OblivionTab::Stats);
                open_inv.write(super::OpenInventory);
            }
            "spellmaking" => {
                open_sub.write(OpenOblivionSubmenu::Spellmaking);
            }
            "alchemy" => {
                let mortar_tier = sim
                    .as_deref()
                    .and_then(|s| {
                        let inv = s.world.peek(FormId::PLAYER_REF)?.inventory.as_ref()?;
                        inv.iter()
                            .filter(|&(_, c)| c > 0)
                            .find_map(|(id, _)| {
                                s.forms.get(id).and_then(|b| match &b.data {
                                    fnv_sim::forms::BaseData::Item(it)
                                        if it.kind == ItemKind::Apparatus =>
                                    {
                                        b.name.clone().or_else(|| b.edid.clone())
                                    }
                                    _ => None,
                                })
                            })
                    })
                    .unwrap_or_else(|| "Mortar & Pestle".to_string());
                open_sub.write(OpenOblivionSubmenu::Alchemy { mortar_tier });
            }
            "container" => {
                // Find the first real placed CONT reference in the player's current cell.
                let found = sim.as_deref().and_then(|s| {
                    let player_cell = s.world.peek(FormId::PLAYER_REF).and_then(|p| p.cell);
                    s.refs.iter().find_map(|(&rid, placed)| {
                        if player_cell.is_some() && placed.cell != player_cell {
                            return None;
                        }
                        if s.forms.sig(placed.base) == Some(*b"CONT") {
                            Some(rid)
                        } else {
                            None
                        }
                    })
                });
                if let Some(cont_id) = found {
                    open_container.write(crate::OpenContainer { container: cont_id.0 });
                } else {
                    warn!("test aid NVF_PLAY_TEST_OBL_UI: no CONT reference found in current cell");
                }
            }
            // Handled by the desktop test aid in test_aid.rs.
            "race_only" | "birthsign" | "class" | "sewer_review" | "long_toast" => {}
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

/// Canonical gold-recharge rate per point derived from `fRechargeGoldMult` GMST.
pub(crate) fn recharge_gold_rate(enchant_g: fnv_game::oblivion_gmst::EnchantingGmsts) -> f32 {
    if enchant_g.recharge_gold_mult.is_finite() {
        enchant_g.recharge_gold_mult.max(0.0)
    } else {
        1.0
    }
}

/// Canonical gold-recharge total cost sharing [`recharge_gold_rate`] and `.max(0.0)` floor.
pub(crate) fn recharge_gold_cost(
    missing_charge: f32,
    enchant_g: fnv_game::oblivion_gmst::EnchantingGmsts,
) -> i32 {
    let missing = missing_charge.max(0.0);
    if missing <= 0.0 {
        return 0;
    }
    (missing * recharge_gold_rate(enchant_g)).ceil().max(0.0) as i32
}

fn format_recharge_rate_label(enchant_g: fnv_game::oblivion_gmst::EnchantingGmsts) -> String {
    let rate = recharge_gold_rate(enchant_g);
    if (rate - rate.round()).abs() < 0.005 {
        format!("{:.0}g/pt", rate)
    } else {
        format!("{rate:.2}g/pt")
    }
}

/// Global click observer for the 6 Oblivion Dialogue service icons + Goodbye button.
fn on_dialogue_service_click(
    click: On<PointerClick>,
    btns: Query<&OblivionDialogServiceButton>,
    menu: Res<DialogueMenu>,
    mut view_input: Option<ResMut<ViewInput>>,
    gmsts: Option<Res<OblivionGmsts>>,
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
            let enchant_g = gmsts
                .as_deref()
                .map_or_else(|| OblivionGmsts::default().enchanting(), OblivionGmsts::enchanting);
            open_sub.write(OpenOblivionSubmenu::Recharge {
                actor: Some(btn.actor),
                soul_gem: None,
                name: format!("{speaker} — Recharge ({})", format_recharge_rate_label(enchant_g)),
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

/// Returns `true` when `SetNoRumors` (`0x1141`) is currently active on `actor`
/// [documented: UESP CS SetNoRumors]. Consumed by dialogue topic filtering.
pub fn actor_suppresses_rumors(g: &fnv_game::game::Game<'_>, actor: FormId) -> bool {
    g.oblivion_scripts.no_rumors_actors.contains(&actor)
}

/// Returns the monotonic `RefreshTopicList` (`0x1145`) invalidation counter
/// [documented: UESP CS RefreshTopicList]. Consumed by dialogue topic caching.
pub fn topic_list_refresh_count(g: &fnv_game::game::Game<'_>) -> u32 {
    g.oblivion_scripts.refresh_topic_list_count
}

fn actor_base_form(g: &fnv_game::game::Game<'_>, actor: FormId) -> FormId {
    g.world.placed.get(actor).map(|p| p.base).unwrap_or(actor)
}

fn actor_level_for_service(g: &fnv_game::game::Game<'_>, actor: FormId) -> u32 {
    let base = actor_base_form(g, actor);
    let Some(def) = g.data.actors.get(&base) else {
        return 1;
    };
    if def.pc_level_mult {
        let player_level = g.player.oblivion.as_ref().map_or(1, |o| o.level).max(1);
        let scaled = (f64::from(player_level) * (def.level_raw as f64 / 1000.0)).round() as i64;
        let lo = def.calc_min.max(1);
        let hi = if def.calc_max > 0 { def.calc_max.max(lo) } else { scaled.max(lo) };
        scaled.clamp(lo, hi) as u32
    } else {
        def.level_raw.max(1) as u32
    }
}

fn merchant_caps_for_actor(
    g: &fnv_game::game::Game<'_>,
    actor: FormId,
    player_mercantile: u8,
    extra_barter_gold: u32,
) -> (u32, u8) {
    let lvl = actor_level_for_service(g, actor);
    let svc = g.services(actor);
    // [design] GameData does not currently decode TES4 NPC_.AIDT.barter_gold directly;
    // scale per-transaction cap by actor level + active service flags + invested gold.
    let base_cap = if svc == 0 {
        50u32
    } else {
        (50u32 + lvl.saturating_mul(25)).clamp(100, 1200)
    };
    let invested = g.oblivion_scripts.investment_gold.max(0) as u32;
    let master_bonus = if player_mercantile >= 100 { extra_barter_gold } else { 0 };
    let merchant_merc = (15u32 + lvl.saturating_mul(3)).min(95) as u8;
    (base_cap.saturating_add(invested).saturating_add(master_bonus), merchant_merc)
}

fn actor_spell_list_for_sale(
    g: Option<&fnv_game::game::Game<'_>>,
    actor: FormId,
    magic: &OblivionMagicData,
) -> Vec<(FormId, String, i32)> {
    let Some(g) = g else {
        return Vec::new();
    };
    let base = actor_base_form(g, actor);
    let Some(def) = g.data.actors.get(&base) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for &sid in &def.spells {
        if let Some(sp) = magic.spells.get(&sid) {
            // [documented: UESP Oblivion:Spells] Spell purchase gold scales with base magicka cost.
            out.push((sid, sp.name.clone(), (sp.cost.max(10) * 3) as i32));
        }
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

fn collect_apparatus_loadout(sim: &crate::sim::SimState, magic: &OblivionMagicData) -> ApparatusLoadout {
    let mut out = ApparatusLoadout::default();
    let Some(inv) = sim.world.peek(FormId::PLAYER_REF).and_then(|r| r.inventory.as_ref()) else {
        return out;
    };
    for (id, count) in inv.iter() {
        if count <= 0 {
            continue;
        }
        let Some(app) = magic.apparatus.get(&id) else {
            continue;
        };
        let slot = match app.apparatus_type {
            ApparatusType::MortarAndPestle => &mut out.mortar_and_pestle,
            ApparatusType::Alembic => &mut out.alembic,
            ApparatusType::Calcinator => &mut out.calcinator,
            ApparatusType::Retort => &mut out.retort,
        };
        if slot.is_none_or(|cur| app.quality > cur) {
            *slot = Some(app.quality);
        }
    }
    out
}

/// Returns `(icons, names)` for the player's best carried Mortar & Pestle, Alembic,
/// Calcinator, and Retort using real TES4 `ICON` DDS paths from `SimState::forms`.
fn collect_apparatus_visuals(
    sim: &crate::sim::SimState,
    magic: &OblivionMagicData,
) -> ([Option<String>; 4], [Option<String>; 4]) {
    let mut best_q = [None::<f32>; 4];
    let mut icons: [Option<String>; 4] = [None, None, None, None];
    let mut names: [Option<String>; 4] = [None, None, None, None];
    let Some(inv) = sim.world.peek(FormId::PLAYER_REF).and_then(|r| r.inventory.as_ref()) else {
        return (icons, names);
    };
    for (id, count) in inv.iter() {
        if count <= 0 {
            continue;
        }
        let Some(app) = magic.apparatus.get(&id) else {
            continue;
        };
        let idx = match app.apparatus_type {
            ApparatusType::MortarAndPestle => 0,
            ApparatusType::Alembic => 1,
            ApparatusType::Calcinator => 2,
            ApparatusType::Retort => 3,
        };
        if best_q[idx].is_none_or(|cur| app.quality > cur) {
            best_q[idx] = Some(app.quality);
            names[idx] = Some(if app.name.is_empty() {
                app.edid.clone()
            } else {
                app.name.clone()
            });
            icons[idx] = sim.forms.get(id).and_then(|b| match &b.data {
                fnv_sim::forms::BaseData::Item(it) => it.icon.clone(),
                _ => None,
            });
        }
    }
    (icons, names)
}

/// Resolves a player-carried soul gem's actual captured soul level, preferring filled
/// runtime slots in `OblivionMagicRuntime::soul_gems` over the empty ESM base template.
fn resolve_captured_soul_gem(
    gem_id: FormId,
    magic: &OblivionMagicData,
    magic_rt: Option<&crate::oblivion_magic::OblivionMagicRuntime>,
) -> Option<(SoulLevel, bool, Option<usize>)> {
    if let Some(rt) = magic_rt {
        if let Some((idx, slot)) = rt
            .soul_gems
            .iter()
            .enumerate()
            .find(|(_, g)| g.form_id == gem_id && g.soul != SoulLevel::None)
        {
            return Some((slot.soul, slot.is_reusable, Some(idx)));
        }
    }
    magic
        .soul_gems
        .get(&gem_id)
        .filter(|g| g.soul != SoulLevel::None)
        .map(|g| (g.soul, g.is_reusable, None))
}

fn enchantable_player_items(sim: &crate::sim::SimState) -> Vec<(FormId, String)> {
    let mut out = Vec::new();
    let Some(inv) = sim.world.peek(FormId::PLAYER_REF).and_then(|r| r.inventory.as_ref()) else {
        return out;
    };
    for (id, count) in inv.iter() {
        if count <= 0 {
            continue;
        }
        let Some(base) = sim.forms.get(id) else {
            continue;
        };
        let fnv_sim::forms::BaseData::Item(it) = &base.data else {
            continue;
        };
        if !matches!(it.kind, ItemKind::Weapon | ItemKind::Armor) {
            continue;
        }
        let name = base
            .name
            .clone()
            .or_else(|| base.edid.clone())
            .unwrap_or_else(|| format!("{:08X}", id.0));
        out.push((id, name));
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out.dedup_by_key(|(id, _)| *id);
    out
}

fn available_soul_sources(
    sim: &crate::sim::SimState,
    magic: &OblivionMagicData,
    magic_rt: Option<&crate::oblivion_magic::OblivionMagicRuntime>,
) -> Vec<(FormId, String)> {
    let mut out = Vec::new();
    let Some(inv) = sim.world.peek(FormId::PLAYER_REF).and_then(|r| r.inventory.as_ref()) else {
        return out;
    };
    let mut seen = BTreeSet::new();
    for (id, count) in inv.iter() {
        if count <= 0 || !seen.insert(id) {
            continue;
        }
        if let Some(sigil) = magic.sigil_stones.get(&id) {
            out.push((id, sigil.name.clone()));
            continue;
        }
        if let Some((soul, _, _)) = resolve_captured_soul_gem(id, magic, magic_rt) {
            let base_name = magic
                .soul_gems
                .get(&id)
                .map(|g| g.name.clone())
                .or_else(|| sim.name(id).map(|n| n.into_owned()))
                .unwrap_or_else(|| "Soul Gem".to_string());
            out.push((id, format!("{base_name} ({soul:?})")));
        }
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

const ALTAR_ATTRIBUTES: [&str; 8] = [
    "Strength",
    "Intelligence",
    "Willpower",
    "Agility",
    "Speed",
    "Endurance",
    "Personality",
    "Luck",
];

fn range_label_to_delivery(label: &str) -> CastDelivery {
    match label {
        "Self" => CastDelivery::OnSelf,
        "Touch" => CastDelivery::OnTouch,
        _ => CastDelivery::OnTarget,
    }
}

fn attr_label_to_av(label: &str) -> i32 {
    match label {
        "Strength" => 0,
        "Intelligence" => 1,
        "Willpower" => 2,
        "Agility" => 3,
        "Speed" => 4,
        "Endurance" => 5,
        "Personality" => 6,
        "Luck" => 7,
        _ => 0,
    }
}

fn preview_alchemy_shared_effects(
    picked: &[FormId],
    alchemy_skill: u8,
    magic: &OblivionMagicData,
) -> (Vec<String>, bool) {
    let tier = MasteryTier::from_skill_level(alchemy_skill);
    let min_ing = if tier == MasteryTier::Master { 1 } else { 2 };
    if picked.len() < min_ing {
        return (Vec::new(), false);
    }
    let visible = visible_ingredient_effects(alchemy_skill);
    let mut counts: std::collections::BTreeMap<[u8; 4], usize> = std::collections::BTreeMap::new();
    for id in picked {
        let Some(ing) = magic.ingredients.get(id) else {
            return (Vec::new(), false);
        };
        let mut seen = BTreeSet::new();
        for eff in ing.effects.iter().take(visible) {
            if seen.insert(eff.effect_sig) {
                *counts.entry(eff.effect_sig).or_insert(0) += 1;
            }
        }
    }
    let matched: Vec<[u8; 4]> = if picked.len() == 1 && tier == MasteryTier::Master {
        counts.keys().copied().take(1).collect()
    } else {
        counts.into_iter().filter_map(|(sig, n)| (n >= 2).then_some(sig)).collect()
    };
    if matched.is_empty() {
        return (Vec::new(), false);
    }
    let all_harmful = matched
        .iter()
        .all(|&sig| magic.effect_by_sig(sig).is_some_and(OblivionMagicEffectDef::is_harmful));
    let names = matched
        .into_iter()
        .map(|sig| {
            magic
                .effect_by_sig(sig)
                .map(|e| e.name.clone())
                .unwrap_or_else(|| String::from_utf8_lossy(&sig).into_owned())
        })
        .collect();
    (names, all_harmful)
}

fn known_effect_sigs_for_player(
    g: Option<&fnv_game::game::Game<'_>>,
    magic: &OblivionMagicData,
) -> BTreeSet<[u8; 4]> {
    let mut out = BTreeSet::new();
    let Some(obl) = g.and_then(|g| g.player.oblivion.as_ref()) else {
        return out;
    };
    for &sid in &obl.known_spells {
        if let Some(sp) = magic.spells.get(&sid) {
            for eff in &sp.effects {
                out.insert(eff.effect_sig);
            }
        }
    }
    out
}

fn find_matching_output_potion(
    sim: &crate::sim::SimState,
    magic: &OblivionMagicData,
    primary_sig: [u8; 4],
    is_poison: bool,
) -> Option<FormId> {
    let mut fallback_kind: Option<FormId> = None;
    for (&pid, def) in &magic.potions {
        if sim.forms.get(pid).is_none() {
            continue;
        }
        let def_poison = !def.effects.is_empty()
            && def
                .effects
                .iter()
                .all(|e| magic.effect_by_sig(e.effect_sig).is_some_and(OblivionMagicEffectDef::is_harmful));
        if def_poison == is_poison {
            if def.effects.iter().any(|e| e.effect_sig == primary_sig) {
                return Some(pid);
            }
            if fallback_kind.is_none() {
                fallback_kind = Some(pid);
            }
        }
    }
    fallback_kind
}

fn damaged_player_items(sim: &crate::sim::SimState) -> Vec<(FormId, String, Extra, f32)> {
    let mut out = Vec::new();
    let Some(inv) = sim.world.peek(FormId::PLAYER_REF).and_then(|r| r.inventory.as_ref()) else {
        return out;
    };
    for (id, extra, count) in inv.groups() {
        if count <= 0 {
            continue;
        }
        let cond = extra.condition.unwrap_or(1.0);
        if cond >= 0.999 {
            continue;
        }
        let Some(base) = sim.forms.get(id) else {
            continue;
        };
        let fnv_sim::forms::BaseData::Item(it) = &base.data else {
            continue;
        };
        if !matches!(it.kind, ItemKind::Weapon | ItemKind::Armor) {
            continue;
        }
        let name = base
            .name
            .clone()
            .or_else(|| base.edid.clone())
            .unwrap_or_else(|| format!("{:08X}", id.0));
        out.push((id, name, extra, cond));
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn open_submenus(
    mut requests: MessageReader<OpenOblivionSubmenu>,
    mut overlay: ResMut<OblivionSubmenuOverlay>,
    script: Option<Res<crate::script::ScriptState>>,
    sim: Option<Res<crate::sim::SimState>>,
    magic_rt: Option<Res<crate::oblivion_magic::OblivionMagicRuntime>>,
    cache: Res<OblivionMenuCache>,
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
            let npc_level = g.map_or(1, |g| actor_level_for_service(g, actor));
            let wheel = PersuasionWheel::new(disp, personality_for_actor(actor), speechcraft, personality);
            ActiveOblivionSubmenu::Persuasion(PersuasionLive {
                actor,
                npc_name: name,
                wheel,
                speechcraft,
                personality,
                npc_level,
                used_this_round: [false; 4],
                decay_accum: 0.0,
                status: None,
            })
        }
        OpenOblivionSubmenu::Barter { actor, name } => {
            let disp = g.map_or(50, |g| live_oblivion_disposition(g, actor));
            let (merchant_gold_cap, merchant_mercantile) = g.map_or(
                (if mercantile >= 100 { 100 + extra_barter_gold } else { 100 }, 25),
                |g| merchant_caps_for_actor(g, actor, mercantile, extra_barter_gold),
            );
            ActiveOblivionSubmenu::Barter(BarterLive {
                actor,
                merchant_name: name,
                merchant_gold_cap,
                merchant_mercantile,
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
            let offers_training = g.is_some_and(|g| (g.services(actor) & fnv_game::services::TRAINING) != 0);
            let npc_level = g.map_or(1, |g| actor_level_for_service(g, actor));
            let trainer_max = match npc_level {
                0..=4 => 40,
                5..=12 => 70,
                _ => 100,
            };
            // [design] Derive training skill from actor class/record when available,
            // falling back to deterministic actor index until AIDT.teaches is decoded in GameData.
            let skill = OblivionSkill::ALL[(actor.0 as usize) % OblivionSkill::ALL.len()];
            ActiveOblivionSubmenu::Training(TrainingLive {
                actor,
                trainer_name: name,
                skill,
                trainer_max,
                offers_training,
                status: if offers_training {
                    None
                } else {
                    Some("This NPC does not offer training.".to_string())
                },
            })
        }
        OpenOblivionSubmenu::Recharge { actor, soul_gem, name } => {
            let charge_pool = soul_gem
                .and_then(|id| resolve_captured_soul_gem(id, &cache.magic, magic_rt.as_deref()))
                .map_or(0, |(soul, _, _)| soul.charge_value());
            let (target_charge, target_max_charge) = magic_rt
                .as_deref()
                .and_then(|rt| rt.equipped_weapon_enchant.as_ref())
                .map_or((0.0, 0.0), |w| (w.current_charge, w.max_charge));
            let status = if target_max_charge <= 0.0 {
                Some("No enchanted weapon equipped to recharge.".to_string())
            } else {
                match soul_gem {
                    Some(id)
                        if resolve_captured_soul_gem(id, &cache.magic, magic_rt.as_deref()).is_none() =>
                    {
                        Some("Selected soul gem is empty.".to_string())
                    }
                    _ => None,
                }
            };
            ActiveOblivionSubmenu::Recharge(RechargeLive {
                actor,
                soul_gem,
                header_name: name,
                charge_pool,
                selected: 0,
                target_charge,
                target_max_charge,
                status,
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
                added_sigs: Vec::new(),
                added_meta: Vec::new(),
                selected_known: 0,
                editing: None,
                status: None,
            })
        }
        OpenOblivionSubmenu::Enchanting { sigil_stone } => {
            let gem_name = sigil_stone
                .and_then(|id| {
                    cache
                        .magic
                        .sigil_stones
                        .get(&id)
                        .map(|s| s.name.clone())
                        .or_else(|| {
                            resolve_captured_soul_gem(id, &cache.magic, magic_rt.as_deref()).map(|(soul, _, _)| {
                                let base = cache
                                    .magic
                                    .soul_gems
                                    .get(&id)
                                    .map(|g| g.name.clone())
                                    .or_else(|| sim.as_deref().and_then(|s| s.name(id)).map(|n| n.into_owned()))
                                    .unwrap_or_else(|| "Soul Gem".to_string());
                                format!("{base} ({soul:?})")
                            })
                        })
                        .or_else(|| sim.as_deref().and_then(|s| s.name(id)).map(|n| n.into_owned()))
                })
                .unwrap_or_else(|| "No Soul Gem Selected".to_string());
            ActiveOblivionSubmenu::Enchanting(EnchantingLive {
                item_name: "Enchanted Item".to_string(),
                item_id: None,
                soul_gem_name: gem_name,
                soul_gem_id: sigil_stone,
                added: Vec::new(),
                added_sigs: Vec::new(),
                added_meta: Vec::new(),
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
            if keys.just_pressed(KeyCode::KeyR) {
                p.wheel.wedges.rotate_right(1);
                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::PersuasionRotate));
                p.status = Some("Rotated wheel".to_string());
                changed = true;
            }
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
    mut magic_rt: Option<ResMut<crate::oblivion_magic::OblivionMagicRuntime>>,
    mut cache: ResMut<OblivionMenuCache>,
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
                    g.oblivion_scripts.last_persuasion_delta = res.disposition_delta;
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
                    let paid = sim
                        .as_deref_mut()
                        .and_then(|s| s.world.remove_item(FormId::PLAYER_REF, GOLD_001, res.gold_spent).ok())
                        == Some(res.gold_spent);
                    if !paid {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        if let Some(g) = script.as_deref_mut().and_then(|s| s.rt.as_mut()).map(|rt| &mut rt.game) {
                            g.oblivion_scripts.service_refusal_reason = 1;
                        }
                        p.status = Some("Gold payment failed; bribe cancelled.".to_string());
                        overlay.revision = overlay.revision.wrapping_add(1);
                        return;
                    }
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::GoldCoinDown));
                    if let Some(g) = script.as_deref_mut().and_then(|s| s.rt.as_mut()).map(|rt| &mut rt.game) {
                        g.extra
                            .entry(p.actor)
                            .or_default()
                            .dispositions
                            .insert(FormId::PLAYER_REF, f64::from(res.new_disposition));
                        g.oblivion_scripts.last_persuasion_delta = res.disposition_delta;
                        g.oblivion_scripts.service_refusal_reason = 0;
                    }
                    p.status = Some(format!(
                        "Bribed {}g: {:+} Disp (now {})",
                        res.gold_spent, res.disposition_delta, res.new_disposition
                    ));
                } else {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    if let Some(g) = script.as_deref_mut().and_then(|s| s.rt.as_mut()).map(|rt| &mut rt.game) {
                        g.oblivion_scripts.service_refusal_reason = 1;
                    }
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
                let accepted = uesp_haggle_accepted_with_gmst(p_merc, p_luck, b.merchant_mercantile, 50, b.disposition, b.haggle_slider, barter_g);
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
                        g.oblivion_scripts.service_refusal_reason = 2;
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
                                if let Some(g) = script.as_deref_mut().and_then(|sc| sc.rt.as_mut()).map(|rt| &mut rt.game) {
                                    g.oblivion_scripts.service_refusal_reason = 1;
                                }
                                b.status = Some(format!("Need {price}g (have {have}g)"));
                            } else if s.world.remove_item(FormId::PLAYER_REF, GOLD_001, price).ok() != Some(price) {
                                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                                b.status = Some("Gold transfer failed.".to_string());
                            } else if s.world.remove_item(source, item_id, 1).ok() != Some(1) {
                                let _ = s.world.add_item(FormId::PLAYER_REF, GOLD_001, price);
                                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                                b.status = Some(format!("{name} is no longer in stock."));
                            } else if s.world.add_item(dest, item_id, 1).is_err() {
                                let _ = s.world.add_item(source, item_id, 1);
                                let _ = s.world.add_item(FormId::PLAYER_REF, GOLD_001, price);
                                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                                b.status = Some(format!("Failed to add {name}; refunded."));
                            } else {
                                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::GoldCoinDown));
                                let disp_gain = (price / 100) as u8;
                                b.disposition = b.disposition.saturating_add(disp_gain).min(100);
                                if let Some(g) = script.as_deref_mut().and_then(|sc| sc.rt.as_mut()).map(|rt| &mut rt.game) {
                                    g.extra
                                        .entry(b.actor)
                                        .or_default()
                                        .dispositions
                                        .insert(FormId::PLAYER_REF, f64::from(b.disposition));
                                    g.oblivion_scripts.service_refusal_reason = 0;
                                    if let Some(obl) = g.player.oblivion.as_mut() {
                                        obl.add_skill_xp(OblivionSkill::Mercantile, 1.5);
                                    }
                                }
                                b.status = Some(format!("Bought {name} for {price}g"));
                            }
                        } else if s.world.remove_item(source, item_id, 1).ok() != Some(1) {
                            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                            b.status = Some(format!("You no longer carry {name}."));
                        } else if s.world.add_item(dest, item_id, 1).is_err() {
                            let _ = s.world.add_item(source, item_id, 1);
                            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                            b.status = Some(format!("Merchant could not accept {name}."));
                        } else if s.world.add_item(FormId::PLAYER_REF, GOLD_001, price).is_err() {
                            let _ = s.world.remove_item(dest, item_id, 1);
                            let _ = s.world.add_item(source, item_id, 1);
                            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                            b.status = Some(format!("Gold payout failed; {name} returned."));
                        } else {
                            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::GoldCoinUp));
                            // UESP: merchant_gold_cap is per-transaction and NEVER depletes!
                            let disp_gain = (price / 100) as u8;
                            b.disposition = b.disposition.saturating_add(disp_gain).min(100);
                            if let Some(g) = script.as_deref_mut().and_then(|sc| sc.rt.as_mut()).map(|rt| &mut rt.game) {
                                g.extra
                                    .entry(b.actor)
                                    .or_default()
                                    .dispositions
                                    .insert(FormId::PLAYER_REF, f64::from(b.disposition));
                                g.oblivion_scripts.service_refusal_reason = 0;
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
                let already_known = script
                    .as_deref()
                    .and_then(|s| s.rt.as_ref())
                    .is_some_and(|rt| {
                        rt.game
                            .player
                            .oblivion
                            .as_ref()
                            .is_some_and(|o| o.known_spells.contains(&spell_id))
                            || rt
                                .game
                                .extra
                                .get(&FormId::PLAYER_REF)
                                .is_some_and(|e| e.spells.contains(&spell_id))
                    });
                if already_known {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    sp.status = Some(format!("You already know '{name}' (0g charged)."));
                    overlay.revision = overlay.revision.wrapping_add(1);
                    return;
                }
                let have = player_gold_peek(sim.as_deref());
                if have < cost {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    // UESP: rejected Spell Purchase causes 0 disposition loss!
                    sp.status = Some(format!("Not enough gold for {name} (need {cost}g, 0 Disp penalty)"));
                } else if sim
                    .as_deref_mut()
                    .and_then(|s| s.world.remove_item(FormId::PLAYER_REF, GOLD_001, cost).ok())
                    != Some(cost)
                {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    sp.status = Some(format!("Payment failed for {name} (0g charged)."));
                } else {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::GoldCoinDown));
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::SkillUpChime));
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
                if !tr.offers_training {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    if let Some(g) = script.as_deref_mut().and_then(|s| s.rt.as_mut()).map(|rt| &mut rt.game) {
                        g.oblivion_scripts.service_refusal_reason = 3;
                    }
                    tr.status = Some("This NPC does not offer training.".to_string());
                    overlay.revision = overlay.revision.wrapping_add(1);
                    return;
                }
                if let (Some(sc), Some(s)) = (script.as_deref_mut(), sim.as_deref_mut()) {
                    if let Some(rt) = sc.rt.as_mut() {
                        let used = rt.game.oblivion_scripts.training_sessions_this_level;
                        let max_train = train_g.trainings_per_level.max(1).min(u8::MAX as u32) as u8;
                        if used >= max_train {
                            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                            rt.game.oblivion_scripts.service_refusal_reason = 3;
                            tr.status = Some(format!(
                                "Training cap reached ({used}/{max_train} this level)"
                            ));
                        } else if let Some(obl) = rt.game.player.oblivion.as_ref() {
                            let cur = obl.skill(tr.skill);
                            if cur >= tr.trainer_max {
                                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                                rt.game.oblivion_scripts.service_refusal_reason = 3;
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
                                    rt.game.oblivion_scripts.service_refusal_reason = 1;
                                    tr.status = Some(format!("Need {cost}g (have {have}g)"));
                                } else if s.world.remove_item(FormId::PLAYER_REF, GOLD_001, cost).ok() != Some(cost) {
                                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                                    rt.game.oblivion_scripts.service_refusal_reason = 1;
                                    tr.status = Some("Gold payment failed; training cancelled.".to_string());
                                } else {
                                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::GoldCoinDown));
                                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::SkillUpChime));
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
                                        rt.game.oblivion_scripts.service_refusal_reason = 0;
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
                let ing_defs: Vec<&IngredientDef> = picked
                    .iter()
                    .filter_map(|id| cache.magic.ingredients.get(id))
                    .collect();
                if ing_defs.len() != picked.len() || picked.is_empty() {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    al.status = Some("Select valid alchemy ingredients (INGR records only).".to_string());
                    overlay.revision = overlay.revision.wrapping_add(1);
                    return;
                }
                let Some(s) = sim.as_deref_mut() else {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    al.status = Some("Inventory unavailable.".to_string());
                    overlay.revision = overlay.revision.wrapping_add(1);
                    return;
                };
                if picked.iter().any(|id| s.world.item_count(FormId::PLAYER_REF, *id).unwrap_or(0) < 1) {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    al.status = Some("Missing selected ingredient in inventory.".to_string());
                    overlay.revision = overlay.revision.wrapping_add(1);
                    return;
                }
                let loadout = collect_apparatus_loadout(s, &cache.magic);
                let Some(obl) = script
                    .as_deref_mut()
                    .and_then(|sc| sc.rt.as_mut())
                    .and_then(|rt| rt.game.player.oblivion.as_mut())
                else {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    al.status = Some("Character state unavailable.".to_string());
                    overlay.revision = overlay.revision.wrapping_add(1);
                    return;
                };
                // Validate Mortar & Pestle, skill-tier ingredient count, and shared effects WITHOUT
                // awarding Alchemy XP before the output item is persisted (`P1-09`).
                let crafted = match preview_craft_alchemy(obl, &ing_defs, &loadout, &cache.magic) {
                    Ok(c) => c,
                    Err(err) => {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        al.status = Some(err.to_string());
                        overlay.revision = overlay.revision.wrapping_add(1);
                        return;
                    }
                };
                let is_poison = crafted.kind == CraftedKind::Poison;
                let primary_sig = crafted.effects[0].effect_sig;
                let Some(out_id) = find_matching_output_potion(s, &cache.magic, primary_sig, is_poison) else {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    al.status = Some("No matching ALCH output template loaded; nothing consumed.".to_string());
                    overlay.revision = overlay.revision.wrapping_add(1);
                    return;
                };
                let mut removed = Vec::with_capacity(picked.len());
                for id in &picked {
                    if s.world.remove_item(FormId::PLAYER_REF, *id, 1).ok() != Some(1) {
                        for prev in removed {
                            let _ = s.world.add_item(FormId::PLAYER_REF, prev, 1);
                        }
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        al.status = Some("Ingredient removal failed; aborting.".to_string());
                        overlay.revision = overlay.revision.wrapping_add(1);
                        return;
                    }
                    removed.push(*id);
                }
                if s.world.add_item(FormId::PLAYER_REF, out_id, 1).is_err() {
                    for prev in removed {
                        let _ = s.world.add_item(FormId::PLAYER_REF, prev, 1);
                    }
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    al.status = Some("Could not add brewed item to inventory; ingredients returned.".to_string());
                    overlay.revision = overlay.revision.wrapping_add(1);
                    return;
                }
                // Award Alchemy XP ONLY after output item is persisted in inventory.
                let _ = obl.add_skill_xp(OblivionSkill::Alchemy, crafted.xp_awarded);
                let out_name = cache
                    .magic
                    .potions
                    .get(&out_id)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| if is_poison { "Custom Poison".to_string() } else { "Custom Potion".to_string() });
                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::AlchemyPotionCreate));
                al.slots = [None, None, None, None];
                al.status = Some(format!(
                    "Brewed {out_name} (val {}g, +{} Alchemy XP)!",
                    crafted.value, crafted.xp_awarded
                ));
            }
        }
        SubmenuAction::AltarAddEffect(name, school) => {
            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuClick));
            let cfg = AltarEffectConfig {
                effect_name: name,
                school,
                attribute_label: "Strength".to_string(),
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
        SubmenuAction::AltarCycleAttribute => {
            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuPrevNext));
            let cfg_opt = match overlay.active.as_mut() {
                Some(ActiveOblivionSubmenu::Spellmaking(sm)) => sm.editing.as_mut(),
                Some(ActiveOblivionSubmenu::Enchanting(en)) => en.editing.as_mut(),
                _ => None,
            };
            if let Some(cfg) = cfg_opt {
                let idx = ALTAR_ATTRIBUTES
                    .iter()
                    .position(|&a| a == cfg.attribute_label)
                    .unwrap_or(0);
                cfg.attribute_label = ALTAR_ATTRIBUTES[(idx + 1) % ALTAR_ATTRIBUTES.len()].to_string();
            }
        }
        SubmenuAction::AltarCycleRange => {
            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuPrevNext));
            let cfg_opt = match overlay.active.as_mut() {
                Some(ActiveOblivionSubmenu::Spellmaking(sm)) => sm.editing.as_mut(),
                Some(ActiveOblivionSubmenu::Enchanting(en)) => en.editing.as_mut(),
                _ => None,
            };
            if let Some(cfg) = cfg_opt {
                cfg.range_label = match cfg.range_label.as_str() {
                    "Self" => "Touch",
                    "Touch" => "Target",
                    _ => "Self",
                }
                .to_string();
            }
        }
        SubmenuAction::EnchantCycleItem => {
            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuPrevNext));
            if let (Some(ActiveOblivionSubmenu::Enchanting(en)), Some(s)) =
                (overlay.active.as_mut(), sim.as_deref())
            {
                let items = enchantable_player_items(s);
                if items.is_empty() {
                    en.status = Some("No weapon or armor items to enchant.".to_string());
                } else {
                    let next_idx = en
                        .item_id
                        .and_then(|cur| items.iter().position(|(id, _)| *id == cur))
                        .map_or(0, |i| (i + 1) % items.len());
                    let (id, name) = items[next_idx].clone();
                    en.item_id = Some(id);
                    en.item_name = name;
                    en.status = None;
                }
            }
        }
        SubmenuAction::EnchantCycleSoulGem => {
            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuPrevNext));
            if let (Some(ActiveOblivionSubmenu::Enchanting(en)), Some(s)) =
                (overlay.active.as_mut(), sim.as_deref())
            {
                let gems = available_soul_sources(s, &cache.magic, magic_rt.as_deref());
                if gems.is_empty() {
                    en.status = Some("No filled soul gems or sigil stones carried.".to_string());
                } else {
                    let next_idx = en
                        .soul_gem_id
                        .and_then(|cur| gems.iter().position(|(id, _)| *id == cur))
                        .map_or(0, |i| (i + 1) % gems.len());
                    let (id, name) = gems[next_idx].clone();
                    en.soul_gem_id = Some(id);
                    en.soul_gem_name = name;
                    en.status = None;
                }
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
                        let sig = cache
                            .magic
                            .magic_effects
                            .values()
                            .find(|e| e.name.eq_ignore_ascii_case(&cfg.effect_name))
                            .map(|e| e.sig);
                        if let Some(s) = sig {
                            sm.added.push((cfg.effect_name, cfg.school, cfg.magnitude, cfg.area, cfg.duration));
                            sm.added_sigs.push(s);
                            sm.added_meta.push((
                                range_label_to_delivery(&cfg.range_label),
                                attr_label_to_av(&cfg.attribute_label),
                            ));
                        } else {
                            sm.status = Some(format!("Unknown effect '{}'.", cfg.effect_name));
                        }
                    }
                }
                Some(ActiveOblivionSubmenu::Enchanting(en)) => {
                    if let Some(cfg) = en.editing.take() {
                        let sig = cache
                            .magic
                            .magic_effects
                            .values()
                            .find(|e| e.name.eq_ignore_ascii_case(&cfg.effect_name))
                            .map(|e| e.sig);
                        if let Some(s) = sig {
                            en.added.push((cfg.effect_name, cfg.school, cfg.magnitude, cfg.area, cfg.duration));
                            en.added_sigs.push(s);
                            en.added_meta.push((
                                range_label_to_delivery(&cfg.range_label),
                                attr_label_to_av(&cfg.attribute_label),
                            ));
                        } else {
                            en.status = Some(format!("Unknown effect '{}'.", cfg.effect_name));
                        }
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
                    let g = script.as_deref().and_then(|s| s.rt.as_ref()).map(|rt| &rt.game);
                    let known_sigs = known_effect_sigs_for_player(g, &cache.magic);
                    let effects: Vec<EffectItemDef> = sm
                        .added
                        .iter()
                        .zip(sm.added_sigs.iter())
                        .enumerate()
                        .map(|(idx, ((_, _, m, a, d), &sig))| {
                            let (delivery, actor_value) = sm
                                .added_meta
                                .get(idx)
                                .copied()
                                .unwrap_or((CastDelivery::OnTarget, 0));
                            EffectItemDef {
                                effect_sig: sig,
                                magnitude: *m,
                                area: *a,
                                duration: *d,
                                delivery,
                                actor_value,
                            }
                        })
                        .collect();
                    let created = match create_custom_spell(true, &known_sigs, sm.spell_name.clone(), effects, &cache.magic) {
                        Ok(c) => c,
                        Err(err) => {
                            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                            sm.status = Some(err.to_string());
                            overlay.revision = overlay.revision.wrapping_add(1);
                            return;
                        }
                    };
                    let cost = created.gold_cost as i32;
                    let have = player_gold_peek(sim.as_deref());
                    if have < cost {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        sm.status = Some(format!("Need {cost}g to craft '{}' (have {have}g).", sm.spell_name));
                        overlay.revision = overlay.revision.wrapping_add(1);
                        return;
                    }
                    if sim
                        .as_deref_mut()
                        .and_then(|s| s.world.remove_item(FormId::PLAYER_REF, GOLD_001, cost).ok())
                        != Some(cost)
                    {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        sm.status = Some("Gold payment failed; spell not created.".to_string());
                        overlay.revision = overlay.revision.wrapping_add(1);
                        return;
                    }
                    // Allocate a unique persistent SPEL FormID in 0xFD00_0001.. range (outside 0xFE sentinel space).
                    let mut next_id = crate::oblivion_magic::CUSTOM_SPELL_ID_BASE;
                    while cache.magic.spells.contains_key(&FormId(next_id))
                        || magic_rt.as_deref().is_some_and(|rt| {
                            rt.custom_spells.contains_key(&FormId(next_id))
                                || rt.data.as_ref().is_some_and(|d| d.spells.contains_key(&FormId(next_id)))
                        })
                    {
                        next_id = next_id.wrapping_add(1);
                    }
                    let spell_id = FormId(next_id);
                    let spell_def = SpellDef {
                        form_id: spell_id,
                        edid: format!("CustomSpell{next_id:08X}"),
                        name: created.name.clone(),
                        spell_type: SpellType::Spell,
                        cost: created.base_cost.round().max(1.0) as u32,
                        mastery: created.required_mastery,
                        flags: 0,
                        effects: created.effects.clone(),
                    };
                    cache.magic.spells.insert(spell_id, spell_def.clone());
                    // Propagate into persistent custom table & live casting catalog!
                    if let Some(rt) = magic_rt.as_deref_mut() {
                        rt.custom_spells.insert(spell_id, spell_def.clone());
                        if let Some(d) = rt.data.as_mut() {
                            d.spells.insert(spell_id, spell_def);
                        }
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
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::SoulGemRecharge));
                    sm.status = Some(format!("Created & learned '{}' ({cost}g)!", created.name));
                    sm.added.clear();
                    sm.added_sigs.clear();
                    sm.added_meta.clear();
                }
                Some(ActiveOblivionSubmenu::Enchanting(en)) => {
                    let Some(source_id) = en.soul_gem_id else {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        en.status = Some("Select a filled Soul Gem or Sigil Stone first.".to_string());
                        overlay.revision = overlay.revision.wrapping_add(1);
                        return;
                    };
                    let Some(target_id) = en.item_id else {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        en.status = Some("Select a target Weapon or Armor piece first.".to_string());
                        overlay.revision = overlay.revision.wrapping_add(1);
                        return;
                    };
                    let Some(s) = sim.as_deref_mut() else {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        en.status = Some("Inventory unavailable.".to_string());
                        overlay.revision = overlay.revision.wrapping_add(1);
                        return;
                    };
                    let target_kind = match s.forms.get(target_id).and_then(|b| match &b.data {
                        fnv_sim::forms::BaseData::Item(it) => Some(it.kind),
                        _ => None,
                    }) {
                        Some(ItemKind::Weapon) => EnchantTarget::Weapon,
                        Some(ItemKind::Armor) => EnchantTarget::Apparel,
                        _ => {
                            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                            en.status = Some("Target must be a Weapon or Armor item.".to_string());
                            overlay.revision = overlay.revision.wrapping_add(1);
                            return;
                        }
                    };
                    if s.world.item_count(FormId::PLAYER_REF, source_id).unwrap_or(0) < 1
                        || s.world.item_count(FormId::PLAYER_REF, target_id).unwrap_or(0) < 1
                    {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        en.status = Some("Missing target item or soul source in inventory.".to_string());
                        overlay.revision = overlay.revision.wrapping_add(1);
                        return;
                    }
                    let (source, consume_source, consumed_soul_idx) =
                        if let Some(sigil) = cache.magic.sigil_stones.get(&source_id) {
                            let Some(&eff) = sigil.effects.first() else {
                                ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                                en.status = Some("Sigil Stone has no usable effect.".to_string());
                                overlay.revision = overlay.revision.wrapping_add(1);
                                return;
                            };
                            (EnchantSource::SigilStone { uses: sigil.uses, effect: eff }, true, None)
                        } else if let Some((soul, is_reusable, slot_idx)) =
                            resolve_captured_soul_gem(source_id, &cache.magic, magic_rt.as_deref())
                        {
                            (EnchantSource::SoulGem(soul), !is_reusable, slot_idx)
                        } else {
                            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                            en.status = Some("Source is not a filled Soul Gem or Sigil Stone.".to_string());
                            overlay.revision = overlay.revision.wrapping_add(1);
                            return;
                        };
                    let effects: Vec<EffectItemDef> = en
                        .added
                        .iter()
                        .zip(en.added_sigs.iter())
                        .enumerate()
                        .map(|(idx, ((_, _, m, a, d), &sig))| {
                            let (delivery, actor_value) = en
                                .added_meta
                                .get(idx)
                                .copied()
                                .unwrap_or((CastDelivery::OnTouch, 0));
                            EffectItemDef {
                                effect_sig: sig,
                                magnitude: *m,
                                area: *a,
                                duration: *d,
                                delivery,
                                actor_value,
                            }
                        })
                        .collect();
                    let created = match enchant_item(true, target_kind, &source, en.item_name.clone(), effects, &cache.magic) {
                        Ok(c) => c,
                        Err(err) => {
                            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                            en.status = Some(err.to_string());
                            overlay.revision = overlay.revision.wrapping_add(1);
                            return;
                        }
                    };
                    let cost = created.gold_cost as i32;
                    // Refuse BEFORE debiting gold/soul source if live magic runtime cannot persist it.
                    if magic_rt.as_deref().and_then(|rt| rt.data.as_ref()).is_none() {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        en.status = Some("Magic runtime unavailable; nothing consumed.".to_string());
                        overlay.revision = overlay.revision.wrapping_add(1);
                        return;
                    }
                    if cost > 0 && s.world.item_count(FormId::PLAYER_REF, GOLD_001).unwrap_or(0) < cost {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        if let Some(g) = script.as_deref_mut().and_then(|sc| sc.rt.as_mut()).map(|rt| &mut rt.game) {
                            g.oblivion_scripts.service_refusal_reason = 1;
                        }
                        en.status = Some(format!("Need {cost}g to enchant '{}'.", en.item_name));
                        overlay.revision = overlay.revision.wrapping_add(1);
                        return;
                    }
                    if cost > 0 && s.world.remove_item(FormId::PLAYER_REF, GOLD_001, cost).ok() != Some(cost) {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        en.status = Some("Gold payment failed; item not enchanted.".to_string());
                        overlay.revision = overlay.revision.wrapping_add(1);
                        return;
                    }
                    if consume_source && s.world.remove_item(FormId::PLAYER_REF, source_id, 1).ok() != Some(1) {
                        if cost > 0 {
                            let _ = s.world.add_item(FormId::PLAYER_REF, GOLD_001, cost);
                        }
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        en.status = Some("Soul source removal failed; refunded.".to_string());
                        overlay.revision = overlay.revision.wrapping_add(1);
                        return;
                    }
                    // Persist created ENCH definition into menu cache, persistent custom table, AND live magic runtime.
                    let mut next_eid = crate::oblivion_magic::CUSTOM_ENCHANT_ID_BASE;
                    while cache.magic.enchantments.contains_key(&FormId(next_eid))
                        || magic_rt.as_deref().is_some_and(|rt| {
                            rt.custom_enchantments.contains_key(&FormId(next_eid))
                                || rt
                                    .data
                                    .as_ref()
                                    .is_some_and(|d| d.enchantments.contains_key(&FormId(next_eid)))
                        })
                    {
                        next_eid = next_eid.wrapping_add(1);
                    }
                    let ench_id = FormId(next_eid);
                    let is_apparel = target_kind == EnchantTarget::Apparel;
                    let max_charge = created.max_charge.max(1.0);
                    let ench_def = EnchantmentDef {
                        form_id: ench_id,
                        edid: format!("CustomEnch{next_eid:08X}"),
                        enchantment_type: if is_apparel {
                            EnchantmentType::Apparel
                        } else {
                            EnchantmentType::Weapon
                        },
                        charge_amount: max_charge.round() as u32,
                        enchant_cost: created.cost_per_use.round().max(1.0) as u32,
                        flags: 0,
                        effects: created.effects.clone(),
                    };
                    cache.magic.enchantments.insert(ench_id, ench_def.clone());
                    if let Some(rt) = magic_rt.as_deref_mut() {
                        if let Some(slot_idx) = consumed_soul_idx {
                            if consume_source {
                                if slot_idx < rt.soul_gems.len() {
                                    rt.soul_gems.remove(slot_idx);
                                }
                            } else if let Some(slot) = rt.soul_gems.get_mut(slot_idx) {
                                slot.soul = SoulLevel::None;
                            }
                        }
                        rt.custom_enchantments.insert(ench_id, ench_def.clone());
                        if let Some(d) = rt.data.as_mut() {
                            d.enchantments.insert(ench_id, ench_def.clone());
                        }
                        rt.custom_item_enchants.insert(
                            target_id,
                            crate::oblivion_magic::CustomEnchantAttachment {
                                enchant_id: ench_id,
                                is_apparel,
                                max_charge,
                            },
                        );
                        if !is_apparel {
                            rt.item_charges.insert(target_id, max_charge);
                        }
                        let is_equipped = s
                            .world
                            .peek(FormId::PLAYER_REF)
                            .and_then(|r| r.inventory.as_ref())
                            .is_some_and(|inv| inv.equipped().contains(&target_id));
                        if is_equipped {
                            if is_apparel {
                                rt.equipped_apparel_enchants.insert(target_id, ench_def);
                                crate::oblivion_magic::recompute_oblivion_apparel_enchants(rt);
                            } else {
                                rt.equipped_weapon_enchant =
                                    Some(crate::oblivion_magic::EquippedEnchantedItem {
                                        form_id: target_id,
                                        enchantment: ench_def,
                                        current_charge: max_charge,
                                        max_charge,
                                    });
                            }
                        }
                        rt.last_synced_equip_hash = 0;
                    }
                    if created.resets_condition_to_full {
                        if let Ok(inv) = s.world.inventory_mut(FormId::PLAYER_REF) {
                            let first = inv.groups().find(|(id, _, c)| *id == target_id && *c > 0).map(|(_, ex, _)| ex);
                            if let Some(ex) = first {
                                let _ = inv.set_condition_one(target_id, ex, 1.0);
                            }
                        }
                    }
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::SoulGemRecharge));
                    en.status = Some(format!(
                        "Enchanted '{}' ({} max charge, {cost}g)!",
                        created.name, created.max_charge as u32
                    ));
                    en.added.clear();
                    en.added_sigs.clear();
                    en.added_meta.clear();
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
                let Some(rt) = magic_rt.as_deref_mut() else {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    rc.status = Some("Magic runtime unavailable.".to_string());
                    overlay.revision = overlay.revision.wrapping_add(1);
                    return;
                };
                let Some((weapon_id, cur_charge, max_charge)) = rt
                    .equipped_weapon_enchant
                    .as_ref()
                    .map(|w| (w.form_id, w.current_charge, w.max_charge))
                else {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    rc.status = Some("No enchanted weapon equipped to recharge.".to_string());
                    overlay.revision = overlay.revision.wrapping_add(1);
                    return;
                };
                rc.target_charge = cur_charge;
                rc.target_max_charge = max_charge;
                if max_charge <= 0.0 || cur_charge >= max_charge - 1e-4 {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    rc.status = Some("Item is already fully charged.".to_string());
                    overlay.revision = overlay.revision.wrapping_add(1);
                    return;
                }
                let Some(s) = sim.as_deref_mut() else {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    rc.status = Some("Inventory unavailable.".to_string());
                    overlay.revision = overlay.revision.wrapping_add(1);
                    return;
                };
                if let Some(gem_id) = rc.soul_gem {
                    let Some((soul, is_reusable, slot_idx)) =
                        resolve_captured_soul_gem(gem_id, &cache.magic, Some(&*rt))
                    else {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        rc.status = Some("Selected soul gem is empty or invalid.".to_string());
                        overlay.revision = overlay.revision.wrapping_add(1);
                        return;
                    };
                    if s.world.item_count(FormId::PLAYER_REF, gem_id).unwrap_or(0) < 1 {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        rc.status = Some("Soul gem is no longer in inventory.".to_string());
                        overlay.revision = overlay.revision.wrapping_add(1);
                        return;
                    }
                    let mut gem = slot_idx
                        .and_then(|idx| rt.soul_gems.get(idx).copied())
                        .unwrap_or_else(|| InventorySoulGem {
                            form_id: gem_id,
                            soul,
                            capacity: soul,
                            is_reusable,
                            is_black: cache.magic.soul_gems.get(&gem_id).is_some_and(|g| g.is_black),
                        });
                    let Some(outcome) = recharge_weapon_with_gem(cur_charge, max_charge, &mut gem) else {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        rc.status = Some("No charge needed.".to_string());
                        overlay.revision = overlay.revision.wrapping_add(1);
                        return;
                    };
                    if outcome.gem_consumed {
                        if s.world.remove_item(FormId::PLAYER_REF, gem_id, 1).ok() != Some(1) {
                            ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                            rc.status = Some("Soul gem consumption failed.".to_string());
                            overlay.revision = overlay.revision.wrapping_add(1);
                            return;
                        }
                        if let Some(idx) = slot_idx {
                            if idx < rt.soul_gems.len() {
                                rt.soul_gems.remove(idx);
                            }
                        }
                        rc.soul_gem = None;
                    } else if let Some(idx) = slot_idx {
                        if let Some(slot) = rt.soul_gems.get_mut(idx) {
                            slot.soul = SoulLevel::None;
                        }
                    }
                    if let Some(w) = rt.equipped_weapon_enchant.as_mut() {
                        w.current_charge = outcome.new_charge;
                    }
                    rt.item_charges.insert(weapon_id, outcome.new_charge);
                    rc.target_charge = outcome.new_charge;
                    rc.charge_pool = outcome.new_charge.round() as u32;
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::SoulGemRecharge));
                    rc.status = Some(format!(
                        "Recharged +{} pts ({}/{})!",
                        outcome.charge_restored.round() as u32,
                        rc.target_charge.round() as u32,
                        rc.target_max_charge.round() as u32
                    ));
                } else {
                    let missing = (max_charge - cur_charge).max(0.0);
                    let cost = recharge_gold_cost(missing, enchant_g);
                    let have = s.world.item_count(FormId::PLAYER_REF, GOLD_001).unwrap_or(0);
                    if have < cost {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        if let Some(g) = script.as_deref_mut().and_then(|sc| sc.rt.as_mut()).map(|rt| &mut rt.game) {
                            g.oblivion_scripts.service_refusal_reason = 1;
                        }
                        rc.status = Some(format!("Need {cost}g to recharge (have {have}g)."));
                    } else if cost > 0 && s.world.remove_item(FormId::PLAYER_REF, GOLD_001, cost).ok() != Some(cost) {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        rc.status = Some("Gold payment failed.".to_string());
                    } else {
                        if let Some(w) = rt.equipped_weapon_enchant.as_mut() {
                            w.current_charge = max_charge;
                        }
                        rt.item_charges.insert(weapon_id, max_charge);
                        rc.target_charge = max_charge;
                        rc.charge_pool = max_charge.round() as u32;
                        if let Some(g) = script.as_deref_mut().and_then(|sc| sc.rt.as_mut()).map(|rt| &mut rt.game) {
                            g.oblivion_scripts.service_refusal_reason = 0;
                        }
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::SoulGemRecharge));
                        rc.status = Some(format!("Recharged +{} pts for {cost}g!", missing.round() as u32));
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
                let Some(s) = sim.as_deref_mut() else {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    rp.status = Some("Inventory unavailable.".to_string());
                    overlay.revision = overlay.revision.wrapping_add(1);
                    return;
                };
                let damaged = damaged_player_items(s);
                if damaged.is_empty() {
                    ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                    rp.status = Some("Nothing needs repair.".to_string());
                    overlay.revision = overlay.revision.wrapping_add(1);
                    return;
                }
                if rp.actor.is_none() {
                    let hammers = s.world.item_count(FormId::PLAYER_REF, MISC_REPAIR_HAMMER).unwrap_or(0);
                    if hammers < 1 {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        rp.status = Some("Need a Repair Hammer.".to_string());
                        overlay.revision = overlay.revision.wrapping_add(1);
                        return;
                    }
                    let armorer = script
                        .as_deref()
                        .and_then(|sc| sc.rt.as_ref())
                        .and_then(|rt| rt.game.player.oblivion.as_ref())
                        .map_or(25, |o| o.skill(OblivionSkill::Armorer));
                    let max_cond = if armorer >= 75 { 1.25 } else { 1.0 };
                    let restore_frac = ((20.0 + f32::from(armorer) * 0.8) / 100.0).clamp(0.2, 1.0);
                    let mut repaired = 0usize;
                    if let Ok(inv) = s.world.inventory_mut(FormId::PLAYER_REF) {
                        for (id, _, extra, cond) in damaged {
                            let target = (cond + restore_frac).min(max_cond);
                            if target > cond + 1e-4 && inv.set_condition_one(id, extra, target) {
                                repaired += 1;
                            }
                        }
                    }
                    if repaired > 0 {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::RepairHammer));
                        if let Some(obl) = script
                            .as_deref_mut()
                            .and_then(|sc| sc.rt.as_mut())
                            .and_then(|rt| rt.game.player.oblivion.as_mut())
                        {
                            obl.add_skill_xp(OblivionSkill::Armorer, 1.5 * repaired as f32);
                        }
                        rp.status = Some(format!("Repaired {repaired} item(s) (+Armorer XP)!"));
                    } else {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        rp.status = Some("No items could be repaired.".to_string());
                    }
                } else {
                    let mut total_cost = 0i32;
                    for (id, _, _, cond) in &damaged {
                        let base_val = s
                            .forms
                            .get(*id)
                            .and_then(|b| match &b.data {
                                fnv_sim::forms::BaseData::Item(it) => it.value,
                                _ => None,
                            })
                            .unwrap_or(10)
                            .max(1);
                        let missing = (1.0 - cond.clamp(0.0, 1.0)).max(0.0);
                        total_cost += ((base_val as f32) * 0.5 * missing).round().max(1.0) as i32;
                    }
                    let have = s.world.item_count(FormId::PLAYER_REF, GOLD_001).unwrap_or(0);
                    if have < total_cost {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        rp.status = Some(format!("Need {total_cost}g to repair (have {have}g)."));
                    } else if s.world.remove_item(FormId::PLAYER_REF, GOLD_001, total_cost).ok() != Some(total_cost) {
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::MenuCancel));
                        rp.status = Some("Gold payment failed.".to_string());
                    } else {
                        let mut repaired = 0usize;
                        if let Ok(inv) = s.world.inventory_mut(FormId::PLAYER_REF) {
                            for (id, _, extra, _) in damaged {
                                if inv.set_condition_one(id, extra, 1.0) {
                                    repaired += 1;
                                }
                            }
                        }
                        ui_sfx.write(PlayOblivionUiSfx::cue(OblivionUiSfx::RepairHammer));
                        rp.status = Some(format!("Repaired {repaired} item(s) for {total_cost}g!"));
                    }
                }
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
                let g = script.as_deref().and_then(|s| s.rt.as_ref()).map(|rt| &rt.game);
                let spells = actor_spell_list_for_sale(g, sp.actor, &cache.magic);
                spawn_simple_parchment_card(
                    root,
                    kit_ref,
                    bsa_ref,
                    &format!("{} — Spells ({}g)", sp.merchant_name, player_gold),
                    sp.status.as_deref(),
                    |body| {
                        if spells.is_empty() {
                            body.spawn(body_text("No spells for sale.", 14.0, INK_MUTED));
                        }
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
                let alchemy_skill = script
                    .as_deref()
                    .and_then(|s| s.rt.as_ref())
                    .and_then(|rt| rt.game.player.oblivion.as_ref())
                    .map_or(25, |o| o.skill(OblivionSkill::Alchemy));
                let picked_ids: Vec<FormId> = al
                    .slots
                    .iter()
                    .filter_map(|s| s.as_ref().map(|(id, _)| *id))
                    .collect();
                let (shared_effects, all_harmful) =
                    preview_alchemy_shared_effects(&picked_ids, alchemy_skill, &cache.magic);
                let result_name = (!shared_effects.is_empty()).then(|| {
                    if all_harmful {
                        "Custom Poison".to_string()
                    } else {
                        "Custom Potion".to_string()
                    }
                });
                let (apparatus_icons, apparatus_names) = sim
                    .as_deref()
                    .map(|s| collect_apparatus_visuals(s, &cache.magic))
                    .unwrap_or(([None, None, None, None], [None, None, None, None]));
                let mut available_ingredients = Vec::new();
                if let Some(s) = sim.as_deref() {
                    if let Some(inv) = s.world.peek(FormId::PLAYER_REF).and_then(|r| r.inventory.as_ref()) {
                        for (id, c) in inv.iter() {
                            if c <= 0 {
                                continue;
                            }
                            if let Some(ing) = cache.magic.ingredients.get(&id) {
                                let name = if ing.name.is_empty() {
                                    ing.edid.clone()
                                } else {
                                    ing.name.clone()
                                };
                                let icon_raw = s.forms.get(id).and_then(|b| match &b.data {
                                    fnv_sim::forms::BaseData::Item(it) => it.icon.clone(),
                                    _ => None,
                                });
                                available_ingredients.push(AlchemyIngredientChoice {
                                    id,
                                    name,
                                    count: c as u32,
                                    icon_raw,
                                    selected: picked_ids.contains(&id),
                                });
                            }
                        }
                    }
                }
                available_ingredients.sort_by(|a, b| a.name.cmp(&b.name));
                let view = AlchemyView {
                    mortar_tier: al.mortar_tier.clone(),
                    apparatus_icons,
                    apparatus_names,
                    ingredients: std::array::from_fn(|i| al.slots[i].as_ref().map(|(_, n)| n.clone())),
                    available_ingredients,
                    result_name,
                    result_effects: shared_effects,
                    status: al.status.clone(),
                };
                // All Alchemy controls (`ToggleIngredient`, `Create`, `Exit`) live inside the frame — no duplicate bottom strip (`T113 P0`).
                spawn_alchemy_panel_bsa(root, kit_ref, bsa_ref, &view);
            }
            ActiveOblivionSubmenu::Spellmaking(sm) => {
                let g = script.as_deref().and_then(|s| s.rt.as_ref()).map(|rt| &rt.game);
                let known = known_altar_effects(g, &cache.magic, MGEF_FLAG_SPELLMAKING);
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
                let status_msg = if known.is_empty() && sm.status.is_none() {
                    Some("No known spellmaking effects.")
                } else {
                    sm.status.as_deref()
                };
                let view = SpellmakingView {
                    spell_name: sm.spell_name.clone(),
                    magicka_cost: cost / 2,
                    spell_value: cost,
                    player_gold,
                    known_effects: known,
                    added_effects: added,
                    active_config: sm.editing.clone(),
                    notice: if sm.editing.is_none() {
                        status_msg.map(str::to_string)
                    } else {
                        None
                    },
                };
                spawn_spellmaking_altar_bsa(root, kit_ref, bsa_ref, &view);
            }
            ActiveOblivionSubmenu::Enchanting(en) => {
                let g = script.as_deref().and_then(|s| s.rt.as_ref()).map(|rt| &rt.game);
                let known = known_altar_effects(g, &cache.magic, MGEF_FLAG_ENCHANTING);
                let added: Vec<AltarEffectRow> = en
                    .added
                    .iter()
                    .map(|(n, sc, m, a, d)| AltarEffectRow {
                        name: n.clone(),
                        school: *sc,
                        summary: format!("{m} pts, {a} ft, {d}s"),
                    })
                    .collect();
                let icon = |id| {
                    let base = sim.as_deref()?.forms.get(id)?;
                    match &base.data {
                        fnv_sim::forms::BaseData::Item(item) => item.icon.clone(),
                        _ => None,
                    }
                };
                let stone = en.soul_gem_id.and_then(|id| cache.magic.sigil_stones.get(&id));
                let (known, added) = if let Some(stone) = stone {
                    let rows = stone.effects.iter().filter_map(|effect| {
                        let def = cache.magic.effect_by_sig(effect.effect_sig)?;
                        Some(AltarEffectRow {
                            name: def.name.clone(),
                            school: def.school,
                            summary: format!("{} pts, {}s", effect.magnitude, effect.duration),
                        })
                    }).collect::<Vec<_>>();
                    let applied = rows.first().cloned().into_iter().collect();
                    (rows, applied)
                } else { (known, added) };
                let view = EnchantingView {
                    item_icon: en.item_id.and_then(icon),
                    source_icon: en.soul_gem_id.and_then(icon),
                    item_label: en.item_id.and_then(|id| sim.as_deref()?.name(id).map(|n| n.into_owned())),
                    sigil_uses: stone.map(|s| u32::from(s.uses)),
                    item_name: if en.item_id.is_some() || en.item_name != "Enchanted Item" { en.item_name.clone() } else { String::new() },
                    soul_gem_name: en.soul_gem_id.map(|_| en.soul_gem_name.clone()).unwrap_or_default(),
                    charge_cost: added.len() as u32 * 40,
                    enchant_cost: added.len() as u32 * 250,
                    player_gold,
                    known_effects: known,
                    added_effects: added,
                    active_config: en.editing.clone(),
                };
                spawn_enchanting_altar_bsa(root, kit_ref, bsa_ref, &view);
            }
            ActiveOblivionSubmenu::Recharge(rc) => {
                let ratio = if rc.target_max_charge > 0.0 {
                    (rc.target_charge / rc.target_max_charge).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let items: Vec<(String, f32)> = sim
                    .as_deref()
                    .and_then(|s| {
                        let inv = s.world.peek(FormId::PLAYER_REF)?.inventory.as_ref()?;
                        Some(
                            inv.iter()
                                .filter(|(id, c)| {
                                    *c > 0
                                        && s.forms.get(*id).is_some_and(|b| {
                                            matches!(
                                                &b.data,
                                                fnv_sim::forms::BaseData::Item(it) if it.kind == ItemKind::Weapon
                                            )
                                        })
                                })
                                .filter_map(|(id, _)| Some((s.name(id)?.into_owned(), ratio)))
                                .collect(),
                        )
                    })
                    .unwrap_or_default();
                let view = RechargeView {
                    soul_gem_name: rc.header_name.clone(),
                    soul_charge: rc.charge_pool,
                    items,
                };
                spawn_recharge_panel_bsa(root, kit_ref, bsa_ref, &view);
                if let Some(msg) = rc.status.as_deref() {
                    spawn_action_bar(root, bsa_ref, Some(msg), &[]);
                }
            }
            ActiveOblivionSubmenu::Repair(rp) => {
                let armorer = script
                    .as_deref()
                    .and_then(|s| s.rt.as_ref())
                    .and_then(|rt| rt.game.player.oblivion.as_ref())
                    .map_or(25, |o| o.skill(OblivionSkill::Armorer));
                let hammer_count = sim
                    .as_deref()
                    .and_then(|s| {
                        s.world
                            .peek(FormId::PLAYER_REF)?
                            .inventory
                            .as_ref()
                            .map(|inv| inv.count(MISC_REPAIR_HAMMER).max(0) as u32)
                    })
                    .unwrap_or(0);
                let items: Vec<(String, f32)> = sim
                    .as_deref()
                    .map(|s| {
                        damaged_player_items(s)
                            .into_iter()
                            .map(|(_, name, _, cond)| (name, cond))
                            .collect()
                    })
                    .unwrap_or_default();
                let view = RepairView {
                    hammer_count,
                    armorer_skill: armorer,
                    items,
                };
                super::submenus::spawn_repair_panel_with_status_bsa(
                    root,
                    kit_ref,
                    bsa_ref,
                    &view,
                    rp.status.as_deref(),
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

/// Derives Altar Spellmaking/Enchanting effect rows strictly from effects the player
/// actually knows and that carry `required_flag` (`MGEF_FLAG_SPELLMAKING` / `MGEF_FLAG_ENCHANTING`).
fn known_altar_effects(
    g: Option<&fnv_game::game::Game<'_>>,
    magic: &OblivionMagicData,
    required_flag: u32,
) -> Vec<AltarEffectRow> {
    let known_sigs = known_effect_sigs_for_player(g, magic);
    let mut rows: Vec<AltarEffectRow> = known_sigs
        .into_iter()
        .filter_map(|sig| magic.effect_by_sig(sig))
        .filter(|e| e.has_flag(required_flag))
        .map(|e| AltarEffectRow {
            name: e.name.clone(),
            school: e.school,
            summary: format!("Base {:.1}", e.base_cost),
        })
        .collect();
    rows.sort_by(|a, b| a.name.cmp(&b.name));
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

    #[test]
    fn recharge_quote_and_debit_share_gmst_floor() {
        let mut g = OblivionGmsts::default().enchanting();
        g.recharge_gold_mult = 0.0;
        assert_eq!(recharge_gold_rate(g), 0.0);
        assert_eq!(recharge_gold_cost(250.0, g), 0);
        assert_eq!(format_recharge_rate_label(g), "0g/pt");

        g.recharge_gold_mult = 1.5;
        assert_eq!(recharge_gold_rate(g), 1.5);
        assert_eq!(recharge_gold_cost(10.0, g), 15);
        assert_eq!(recharge_gold_cost(0.0, g), 0);
        assert_eq!(format_recharge_rate_label(g), "1.50g/pt");

        g.recharge_gold_mult = f32::NAN;
        assert_eq!(recharge_gold_rate(g), 1.0);
        assert_eq!(recharge_gold_cost(10.0, g), 10);
        assert_eq!(format_recharge_rate_label(g), "1g/pt");
    }
}
