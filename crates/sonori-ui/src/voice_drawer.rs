use crate::brand::{BrandMark, BrandTile};
use crate::lineup_wall::StatusDot;
use crate::theme::{AppearanceMode, Font, Radius, Size, Space, Theme};
use crate::{
    AccessibilityNode, ComboField, DrawerInteraction, GpuiComponentBinding,
    LineupSpeakerCandidate, LineupVoiceDrawer, LineupVoiceDrawerProjection, LineupVoiceDrawerState,
    LineupWallActionOutcome, MutedSpeakerEntry, PersonaCardSpec, PersonasPanelState,
    UiShellProjection, VoiceDrawerContext, VoiceDrawerTab, VoicesPanelState,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::collapsible::Collapsible;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui_kit::component::separator::Separator;
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, Disableable as _, IndexPath, Sizable as _,
};
use gpui_kit::{
    div, prelude::FluentBuilder as _, px, App, AppContext as _, Context, Entity, FocusHandle,
    Focusable, InteractiveElement, IntoElement, MouseButton, ParentElement, Render, RenderOnce,
    SharedString, Styled, Subscription, Window,
};
use serde::{Deserialize, Serialize};
use sonori_contract::{
    HostTransition, OverriddenField, PrefixMode, ProviderAction,
    ProviderConnectionState, QuickPresetId, SettingsPanelId, ShellShortcut, ShellWindowId,
    SpeakerIdentity, SummaryForm, UserIntent, VoiceProvider, VoiceSource,
};
use std::collections::BTreeSet;
use std::rc::Rc;

pub mod drawer_ax_id {
    use crate::{ComboField, ContentStyleId, DeliveryPresetId};
    use sonori_contract::QuickPresetId;

    pub const NAME_INPUT: &str = "inspector.name";
    pub const CLOSE_BUTTON: &str = "inspector.close";
    pub const SCOPE_LABEL: &str = "inspector.scope";
    pub const TABS: &str = "inspector.tabs";
    pub const COMBO_TITLE: &str = "inspector.combo.title";
    pub const INHERITANCE_RESET: &str = "inspector.inheritance";
    pub const SETTING_SUMMARY: &str = "inspector.settingSummary";
    pub const CURRENT_VOICE: &str = "inspector.currentVoice";
    pub const FOLLOW_VOICE: &str = "inspector.followVoice";
    pub const VOICE_SEARCH: &str = "inspector.search";
    pub const VOICE_DISCLOSURE: &str = "inspector.voiceDisclosure";
    pub const VOICE_LANGUAGE: &str = "inspector.voiceLanguage";
    pub const RESET_VOICES: &str = "inspector.resetVoices";
    pub const STYLE_CHIPS: &str = "inspector.style";
    pub const STYLE_NONE: &str = "inspector.style.none";
    pub const DELIVERY_CHIPS: &str = "inspector.delivery";
    pub const DELIVERY_CUE: &str = "inspector.deliveryCue";
    pub const DELIVERY_LIMIT: &str = "inspector.deliveryLimit";
    pub const COMPARE_CURRENT: &str = "inspector.compareCurrent";
    pub const COMPARE_CHIPS: &str = "inspector.compare";
    pub const SHAPE_CHIPS: &str = "inspector.shape";
    pub const STYLE_NOTE: &str = "inspector.styleNote";
    pub const RATE_SLIDER: &str = "inspector.rate";
    pub const VOLUME_SLIDER: &str = "inspector.volume";
    pub const RESOLVE_ERROR: &str = "inspector.resolveError";
    pub const PRESET_GRID: &str = "inspector.preset";
    pub const SAMPLE_SECTION: &str = "inspector.sample";
    pub const SAMPLE_COUNT: &str = "inspector.sample.count";
    pub const SAMPLE_TEXT: &str = "inspector.sample.text";
    pub const PREVIEW_BUTTON: &str = "inspector.preview";
    pub const SAMPLE_INSTRUCTION: &str = "inspector.sample.instruction";
    pub const PREFIX_INPUT: &str = "inspector.prefix";
    pub const INTRODUCE_SWITCH: &str = "inspector.introduce";
    pub const INTRODUCE_FOLLOW: &str = "inspector.introduceFollow";
    pub const RULE_SELECT: &str = "inspector.rule";
    pub const KEYWORDS_INPUT: &str = "inspector.keywords";
    pub const READING_MODE_SELECT: &str = "inspector.readingMode";
    pub const READING_LANGUAGE_SELECT: &str = "inspector.readingLanguage";
    pub const LANGUAGE_WARNING: &str = "inspector.languageWarning";
    pub const SESSIONS_DISCLOSURE: &str = "inspector.sessions";
    pub const ADVANCED_SECTION: &str = "inspector.advanced";
    pub const FALLBACK_SWITCH: &str = "inspector.fallback";
    pub const FALLBACK_HELP: &str = "inspector.fallbackHelp";
    pub const PIN_SWITCH: &str = "inspector.pin";
    pub const PIN_HELP: &str = "inspector.pinHelp";
    pub const RAW_IDENTITY: &str = "inspector.identity";

    pub fn combo_row(field: ComboField) -> String {
        format!("inspector.{}", field.container_ax_id())
    }

    pub fn combo_toggle(field: ComboField) -> String {
        format!("inspector.{}", field.toggle_ax_id())
    }

    pub fn connect_provider(slug: &str) -> String {
        format!("inspector.connect.{slug}")
    }

    pub fn voice_card(voice_id: &str) -> String {
        format!("inspector.voice.{voice_id}")
    }

    pub fn voice_preview(voice_id: &str) -> String {
        format!("inspector.voice.preview.{voice_id}")
    }

    pub fn voice_favorite(voice_id: &str) -> String {
        format!("inspector.voice.favorite.{voice_id}")
    }

    pub fn persona_chip(persona_id: &str) -> String {
        format!("inspector.style.{persona_id}")
    }

    pub fn delivery_chip(preset: DeliveryPresetId) -> String {
        format!("inspector.delivery.{}", preset.slug())
    }

    pub fn compare_chip(preset: DeliveryPresetId) -> String {
        format!("inspector.compare.{}", preset.slug())
    }

    pub fn shape_chip(style: ContentStyleId) -> String {
        format!("inspector.shape.{}", style.slug())
    }

    pub fn preset_card(preset: QuickPresetId) -> String {
        format!("inspector.{}", preset.ax_id())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VoiceLanguageTab {
    #[default]
    Chinese,
    English,
    Japanese,
    Korean,
}

impl VoiceLanguageTab {
    pub const ALL: [Self; 4] = [Self::Chinese, Self::English, Self::Japanese, Self::Korean];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Chinese => "中文",
            Self::English => "英文",
            Self::Japanese => "日文",
            Self::Korean => "韩语",
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::Chinese => "zh",
            Self::English => "en",
            Self::Japanese => "ja",
            Self::Korean => "ko",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "provider", rename_all = "camelCase")]
pub enum VoiceProviderFilter {
    Favorites,
    System,
    Provider(VoiceProvider),
    EdgeTts,
}

impl VoiceProviderFilter {
    pub const ALL: [Self; 11] = [
        Self::Favorites,
        Self::System,
        Self::Provider(VoiceProvider::Grok),
        Self::Provider(VoiceProvider::Qwen),
        Self::Provider(VoiceProvider::Openai),
        Self::Provider(VoiceProvider::Doubao),
        Self::Provider(VoiceProvider::Minimax),
        Self::Provider(VoiceProvider::Gemini),
        Self::Provider(VoiceProvider::Mimo),
        Self::Provider(VoiceProvider::Deepseek),
        Self::EdgeTts,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::Favorites => "favorites",
            Self::System => "system",
            Self::Provider(p) => p.slug(),
            Self::EdgeTts => "edge-tts",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Favorites => "收藏",
            Self::System => "系统",
            Self::Provider(VoiceProvider::Grok) => "Grok",
            Self::Provider(VoiceProvider::Qwen) => "千问",
            Self::Provider(VoiceProvider::Openai) => "OpenAI",
            Self::Provider(VoiceProvider::Doubao) => "豆包",
            Self::Provider(VoiceProvider::Minimax) => "MiniMax",
            Self::Provider(VoiceProvider::Gemini) => "Gemini",
            Self::Provider(VoiceProvider::Mimo) => "MiMo",
            Self::Provider(VoiceProvider::Deepseek) => "DeepSeek",
            Self::Provider(VoiceProvider::EdgeTTS) | Self::EdgeTts => "Edge 朗读",
        }
    }

    pub const fn backing_provider(self) -> Option<VoiceProvider> {
        match self {
            Self::Favorites | Self::System => None,
            Self::Provider(p) => Some(p),
            Self::EdgeTts => Some(VoiceProvider::EdgeTTS),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DeliveryPresetId {
    #[default]
    FollowPersona,
    Natural,
    Mature,
    Lively,
    Soft,
    Custom,
}

impl DeliveryPresetId {
    /// Qwen TTS caps custom voice instructions at 50 Unicode scalar characters.
    pub const CUSTOM_CUE_MAX_CHARS: usize = 50;

    pub const ALL: [Self; 6] = [
        Self::FollowPersona,
        Self::Natural,
        Self::Mature,
        Self::Lively,
        Self::Soft,
        Self::Custom,
    ];

    pub const COMPARE_CHIPS: [Self; 4] = [Self::Natural, Self::Mature, Self::Lively, Self::Soft];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::FollowPersona => "followPersona",
            Self::Natural => "natural",
            Self::Mature => "mature",
            Self::Lively => "lively",
            Self::Soft => "soft",
            Self::Custom => "custom",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::FollowPersona => "跟随人设",
            Self::Natural => "自然",
            Self::Mature => "沉稳成熟",
            Self::Lively => "活泼",
            Self::Soft => "轻声",
            Self::Custom => "自定义指令",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::FollowPersona => "沿用当前人设的默认语气与节奏",
            Self::Natural => "平稳清晰，接近日常交谈",
            Self::Mature => "低沉稳重，适合严肃技术汇报",
            Self::Lively => "语调轻快上扬，富有感染力",
            Self::Soft => "放慢语速、压低声线，夜间不惊扰",
            Self::Custom => "输入自定义语气指令（限 50 字）",
        }
    }

    pub const fn default_cue(self) -> &'static str {
        match self {
            Self::FollowPersona => "跟随人设语气",
            Self::Natural => "自然平稳地播报",
            Self::Mature => "以沉稳成熟的声线播报",
            Self::Lively => "以轻快活泼的语气播报",
            Self::Soft => "以轻柔低缓的声音播报",
            Self::Custom => "",
        }
    }

    pub fn truncate_custom_cue(s: &str) -> String {
        s.chars().take(Self::CUSTOM_CUE_MAX_CHARS).collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ContentStyleId {
    Original,
    #[default]
    Concise,
    Detailed,
    Action,
    Custom,
}

impl ContentStyleId {
    pub const ALL: [Self; 5] = [
        Self::Original,
        Self::Concise,
        Self::Detailed,
        Self::Action,
        Self::Custom,
    ];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Concise => "concise",
            Self::Detailed => "detailed",
            Self::Action => "action",
            Self::Custom => "custom",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Original => "读原文",
            Self::Concise => "简短",
            Self::Detailed => "详细",
            Self::Action => "行动优先",
            Self::Custom => "自定义",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Original => "不经摘要重写，直接朗读智能体回报原文",
            Self::Concise => "提炼一两句核心结论，省去过程细节",
            Self::Detailed => "保留背景、改动点与验证结果",
            Self::Action => "第一句直说结果与你下一步能做的事",
            Self::Custom => "使用自定义播报模板整形",
        }
    }

    pub const fn word_limit(self) -> Option<usize> {
        match self {
            Self::Original => None,
            Self::Concise => Some(60),
            Self::Detailed => Some(160),
            Self::Action => Some(90),
            Self::Custom => Some(120),
        }
    }

    pub const fn to_summary_form(self) -> Option<SummaryForm> {
        match self {
            Self::Original => None,
            Self::Concise => Some(SummaryForm::Short),
            Self::Detailed => Some(SummaryForm::Detailed),
            Self::Action | Self::Custom => Some(SummaryForm::Standard),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AnnouncementRuleKind {
    #[default]
    All,
    Milestones,
    Muted,
}

impl AnnouncementRuleKind {
    pub const ALL: [Self; 3] = [Self::All, Self::Milestones, Self::Muted];

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "全部播报",
            Self::Milestones => "仅关键节点",
            Self::Muted => "静音",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.label() == label)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReadingModeKind {
    Original,
    #[default]
    Summary,
}

impl ReadingModeKind {
    pub const ALL: [Self; 2] = [Self::Original, Self::Summary];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Original => "读原文",
            Self::Summary => "读摘要",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.label() == label)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReadingLanguageKind {
    #[default]
    Source,
    Chinese,
    English,
    Japanese,
    Korean,
}

impl ReadingLanguageKind {
    pub const ALL: [Self; 5] = [
        Self::Source,
        Self::Chinese,
        Self::English,
        Self::Japanese,
        Self::Korean,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Source => "原文语言",
            Self::Chinese => "中文",
            Self::English => "英文",
            Self::Japanese => "日文",
            Self::Korean => "韩语",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.label() == label)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceDrawerHeaderSnapshot {
    pub speaker: SpeakerIdentity,
    pub platform_id: String,
    pub platform_name: String,
    pub display_name_draft: String,
    pub scope_copy: String,
    pub visible_tabs: Vec<VoiceDrawerTab>,
    pub selected_tab: VoiceDrawerTab,
    pub selected_tab_index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceCatalogEntry {
    pub voice_id: String,
    pub display_name: String,
    pub subtitle: String,
    pub provider_filter: VoiceProviderFilter,
    pub provider_label: String,
    pub language: VoiceLanguageTab,
    pub is_selected: bool,
    pub is_favorite: bool,
    pub is_previewing: bool,
    pub card_ax_id: String,
    pub preview_ax_id: String,
    pub favorite_ax_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceProviderTileSnapshot {
    pub filter: VoiceProviderFilter,
    pub label: String,
    pub is_selected: bool,
    pub is_connected: bool,
    pub voice_count: usize,
    pub connect_ax_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoicePickerModel {
    pub is_open: bool,
    pub disclosure_label: String,
    pub search_query: String,
    pub selected_language: VoiceLanguageTab,
    pub selected_provider_filter: Option<VoiceProviderFilter>,
    pub provider_tiles: Vec<VoiceProviderTileSnapshot>,
    pub filtered_voices: Vec<VoiceCatalogEntry>,
    pub favorite_voice_ids: BTreeSet<String>,
    pub unconfigured_provider_notice: Option<String>,
    pub unconfigured_provider_connect_ax_id: Option<String>,
    pub unconfigured_provider: Option<VoiceProvider>,
    pub is_empty_search_result: bool,
}

impl VoicePickerModel {
    pub fn canonical_catalog() -> Vec<(String, String, String, VoiceProviderFilter, VoiceLanguageTab)> {
        vec![
            (
                "zh-CN-XiaoxiaoNeural".to_string(),
                "晓晓".to_string(),
                "温柔自然 · 女声".to_string(),
                VoiceProviderFilter::EdgeTts,
                VoiceLanguageTab::Chinese,
            ),
            (
                "zh-CN-YunxiNeural".to_string(),
                "云希".to_string(),
                "清朗少年 · 男声".to_string(),
                VoiceProviderFilter::EdgeTts,
                VoiceLanguageTab::Chinese,
            ),
            (
                "qwen-cherry".to_string(),
                "芊悦 Cherry".to_string(),
                "千问灵动女声 · 支持语气指令".to_string(),
                VoiceProviderFilter::Provider(VoiceProvider::Qwen),
                VoiceLanguageTab::Chinese,
            ),
            (
                "qwen-ethan".to_string(),
                "晨煦 Ethan".to_string(),
                "千问沉稳男声 · 支持语气指令".to_string(),
                VoiceProviderFilter::Provider(VoiceProvider::Qwen),
                VoiceLanguageTab::Chinese,
            ),
            (
                "doubao-vv".to_string(),
                "灿灿".to_string(),
                "豆包自然女声".to_string(),
                VoiceProviderFilter::Provider(VoiceProvider::Doubao),
                VoiceLanguageTab::Chinese,
            ),
            (
                "openai-alloy".to_string(),
                "Alloy".to_string(),
                "Balanced & warm".to_string(),
                VoiceProviderFilter::Provider(VoiceProvider::Openai),
                VoiceLanguageTab::English,
            ),
            (
                "grok-eve".to_string(),
                "Eve".to_string(),
                "Expressive conversational voice".to_string(),
                VoiceProviderFilter::Provider(VoiceProvider::Grok),
                VoiceLanguageTab::English,
            ),
            (
                "ja-JP-NanamiNeural".to_string(),
                "Nanami 七海".to_string(),
                "クリアな日本語女性音声".to_string(),
                VoiceProviderFilter::EdgeTts,
                VoiceLanguageTab::Japanese,
            ),
            (
                "ko-KR-SunHiNeural".to_string(),
                "SunHi 선희".to_string(),
                "자연스러운 한국어 여성 음성".to_string(),
                VoiceProviderFilter::EdgeTts,
                VoiceLanguageTab::Korean,
            ),
            (
                "system-tingting".to_string(),
                "婷婷 (macOS)".to_string(),
                "系统内置离线中文语音".to_string(),
                VoiceProviderFilter::System,
                VoiceLanguageTab::Chinese,
            ),
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonaChipItem {
    pub id: Option<String>,
    pub name: String,
    pub summary: String,
    pub is_selected: bool,
    pub ax_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryChipItem {
    pub preset: DeliveryPresetId,
    pub label: String,
    pub description: String,
    pub is_selected: bool,
    pub is_comparing: bool,
    pub chip_ax_id: String,
    pub compare_ax_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentStyleChipItem {
    pub style: ContentStyleId,
    pub label: String,
    pub description: String,
    pub is_selected: bool,
    pub ax_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ComboRowBodySnapshot {
    Voice {
        current_voice_summary: String,
        can_restore_default: bool,
        picker: VoicePickerModel,
    },
    Persona {
        selected_persona_id: Option<String>,
        selected_summary: String,
        chips: Vec<PersonaChipItem>,
    },
    Delivery {
        selected_preset: DeliveryPresetId,
        selected_description: String,
        custom_cue: String,
        custom_cue_char_count: usize,
        custom_cue_limit_label: String,
        comparing_preset: Option<DeliveryPresetId>,
        compare_current_label: String,
        chips: Vec<DeliveryChipItem>,
        compare_chips: Vec<DeliveryChipItem>,
    },
    Shape {
        selected_style: ContentStyleId,
        style_note: String,
        chips: Vec<ContentStyleChipItem>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComboRowSnapshot {
    pub field: ComboField,
    pub title: String,
    pub collapsed_summary: String,
    pub badge: crate::SourceBadge,
    pub badge_label: Option<String>,
    pub is_expanded: bool,
    pub row_ax_id: String,
    pub toggle_ax_id: String,
    pub body: ComboRowBodySnapshot,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickPresetCardSnapshot {
    pub preset: QuickPresetId,
    pub title: String,
    pub subtitle: String,
    pub fill_button_label: String,
    pub is_active: bool,
    pub active_badge_label: Option<String>,
    pub ax_id: String,
}

pub struct ComboSample;

impl ComboSample {
    pub fn resolve(
        speaker_display_name: &str,
        persona_id: Option<&str>,
        delivery: DeliveryPresetId,
        custom_cue: &str,
        style: ContentStyleId,
    ) -> ComboSampleSnapshot {
        let base_text = match (persona_id, style) {
            (_, ContentStyleId::Original) => format!(
                "{speaker_display_name}：已完成 crates/sonori-ui/src/voice_drawer.rs 的四段手风琴重构，42 项回归测试全部通过，耗时 1.8 秒。"
            ),
            (_, ContentStyleId::Action) => format!(
                "{speaker_display_name} 已跑通声音抽屉全部门禁；你现在可以直接打开阵容墙点击右侧预设卡试听。"
            ),
            (Some("sajiao"), _) => format!(
                "{speaker_display_name} 已经乖乖把声音抽屉和试听卡片都修好啦，测试全都绿油油的，快夸夸我嘛！"
            ),
            (Some("serious"), _) => format!(
                "{speaker_display_name} 报告：右侧检查器四段折叠与预设联动已通过全部单元测试，状态正常。"
            ),
            (Some("coquettish"), _) => format!(
                "{speaker_display_name} 搞定啦，四段手风琴切起来超顺滑，要不要现在点一下试听呀？"
            ),
            (Some("sultry"), _) => format!(
                "{speaker_display_name} 慢慢把你的声音抽屉调好了，每一档语速都刚刚好，来听听看吧。"
            ),
            (Some("huola"), _) => format!(
                "{speaker_display_name} 三下五除二把检查器给你整明白了，干脆利落，直接验收吧！"
            ),
            (_, ContentStyleId::Concise) => {
                format!("{speaker_display_name}：已完成声音抽屉改造并通过验证。")
            }
            (_, ContentStyleId::Detailed | ContentStyleId::Custom) => format!(
                "{speaker_display_name}：已完成四段手风琴、音色挑选器、6 张预设卡与试听示例区的绑定，全部验证通过。"
            ),
        };

        let char_count = base_text.chars().count();
        let count_label = match style.word_limit() {
            None => format!("读原文（{char_count} 字）"),
            Some(limit) => format!("{char_count} 字（上限 {limit} 字）"),
        };

        let cue_summary = if delivery == DeliveryPresetId::Custom {
            let trimmed = custom_cue.trim();
            if trimmed.is_empty() {
                "自定义指令（未填写）".to_string()
            } else {
                format!("自定义指令：{trimmed}")
            }
        } else {
            format!("语气：{}", delivery. default_cue())
        };

        ComboSampleSnapshot {
            sample_text: base_text,
            count_label,
            preview_button_label: "试听当前组合".to_string(),
            is_previewing_sample: false,
            instruction_line: cue_summary,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComboSampleSnapshot {
    pub sample_text: String,
    pub count_label: String,
    pub preview_button_label: String,
    pub is_previewing_sample: bool,
    pub instruction_line: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnouncementFormSnapshot {
    pub prefix_draft: String,
    pub prefix_placeholder: String,
    pub prefix_footnote: String,
    pub introduce_new_session: bool,
    pub introduce_value_label: String,
    pub introduce_overridden: bool,
    pub rule: AnnouncementRuleKind,
    pub keywords_draft: String,
    pub keywords_enabled: bool,
    pub reading_mode: ReadingModeKind,
    pub reading_language: ReadingLanguageKind,
    pub language_warning: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawerSessionEntry {
    pub session_id: String,
    pub title: String,
    pub relative_time: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionsFormSnapshot {
    pub is_visible: bool,
    pub section_title: String,
    pub description_copy: String,
    pub inline_sessions: Vec<DrawerSessionEntry>,
    pub overflow_sessions: Vec<DrawerSessionEntry>,
    pub overflow_disclosure_label: Option<String>,
    pub is_overflow_expanded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdvancedFormSnapshot {
    pub allow_fallback_voices: bool,
    pub fallback_help_copy: String,
    pub is_pinned: bool,
    pub pin_help_copy: String,
    pub raw_identity_token: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceDrawerSnapshot {
    pub core_projection: LineupVoiceDrawerProjection,
    pub header: VoiceDrawerHeaderSnapshot,
    pub combo_section_title: String,
    pub setting_summary: String,
    pub can_reset_inheritance: bool,
    pub combo_rows: [ComboRowSnapshot; 4],
    pub rate_milli: u16,
    pub formatted_rate: String,
    pub volume_milli: u16,
    pub formatted_volume: String,
    pub voice_service_error: Option<String>,
    pub quick_presets: [QuickPresetCardSnapshot; 6],
    pub combo_sample: ComboSampleSnapshot,
    pub announcement: AnnouncementFormSnapshot,
    pub sessions: SessionsFormSnapshot,
    pub advanced: AdvancedFormSnapshot,
    pub ax_root: AccessibilityNode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceDrawerExtras {
    pub display_name_draft: String,
    pub selected_voice_id: String,
    pub voice_search_query: String,
    pub selected_voice_language: VoiceLanguageTab,
    pub selected_provider_filter: Option<VoiceProviderFilter>,
    pub favorite_voice_ids: BTreeSet<String>,
    pub previewing_voice_id: Option<String>,
    pub selected_persona_id: Option<String>,
    pub delivery_preset: DeliveryPresetId,
    pub custom_delivery_cue: String,
    pub comparing_delivery_preset: Option<DeliveryPresetId>,
    pub content_style: ContentStyleId,
    pub is_previewing_sample: bool,
    pub voice_service_error: Option<String>,
    pub opening_prefix_draft: String,
    pub introduce_new_session: bool,
    pub introduce_overridden: bool,
    pub announcement_rule: AnnouncementRuleKind,
    pub milestone_keywords: String,
    pub reading_mode: ReadingModeKind,
    pub reading_language: ReadingLanguageKind,
    pub session_entries: Vec<DrawerSessionEntry>,
    pub sessions_overflow_expanded: bool,
    pub allow_fallback_voices: bool,
    pub is_pinned: bool,
}

impl Default for VoiceDrawerExtras {
    fn default() -> Self {
        let mut favorite_voice_ids = BTreeSet::new();
        favorite_voice_ids.insert("zh-CN-XiaoxiaoNeural".to_string());

        let session_entries = (1..=10)
            .map(|idx| DrawerSessionEntry {
                session_id: format!("sess-{idx}"),
                title: format!("重构与验证会话 #{idx}"),
                relative_time: if idx <= 2 {
                    "刚刚".to_string()
                } else {
                    format!("{idx} 分钟前")
                },
                is_active: idx <= 3,
            })
            .collect();

        Self {
            display_name_draft: String::new(),
            selected_voice_id: "zh-CN-XiaoxiaoNeural".to_string(),
            voice_search_query: String::new(),
            selected_voice_language: VoiceLanguageTab::Chinese,
            selected_provider_filter: None,
            favorite_voice_ids,
            previewing_voice_id: None,
            selected_persona_id: Some("sajiao".to_string()),
            delivery_preset: DeliveryPresetId::FollowPersona,
            custom_delivery_cue: String::new(),
            comparing_delivery_preset: None,
            content_style: ContentStyleId::Concise,
            is_previewing_sample: false,
            voice_service_error: None,
            opening_prefix_draft: String::new(),
            introduce_new_session: true,
            introduce_overridden: false,
            announcement_rule: AnnouncementRuleKind::All,
            milestone_keywords: "完成, 失败, 阻塞".to_string(),
            reading_mode: ReadingModeKind::Summary,
            reading_language: ReadingLanguageKind::Source,
            session_entries,
            sessions_overflow_expanded: false,
            allow_fallback_voices: true,
            is_pinned: false,
        }
    }
}

impl VoiceDrawerExtras {
    pub fn sync_for_speaker(
        &mut self,
        speaker: &SpeakerIdentity,
        platform_name: &str,
        candidate: Option<&LineupSpeakerCandidate>,
    ) {
        self.display_name_draft = candidate
            .map(|c| c.display_name.clone())
            .unwrap_or_else(|| {
                if speaker.is_platform_speaker() {
                    platform_name.to_string()
                } else {
                    speaker.session_id.clone()
                }
            });
        self.opening_prefix_draft = candidate
            .and_then(|c| c.opening_prefix.clone())
            .unwrap_or_default();
        self.is_pinned = candidate.is_some_and(|c| c.is_pinned);
        self.announcement_rule = if candidate.is_some_and(|c| c.is_muted) {
            AnnouncementRuleKind::Muted
        } else {
            AnnouncementRuleKind::All
        };
        self.comparing_delivery_preset = None;
        self.is_previewing_sample = false;
        self.previewing_voice_id = None;
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", content = "payload", rename_all = "camelCase")]
pub enum VoiceDrawerAction {
    Core(DrawerInteraction),
    Close,
    EditSpeakerName { display_name: String },
    SetVoiceSearchQuery { query: String },
    ClearVoiceSearchQuery,
    SelectVoiceLanguage(VoiceLanguageTab),
    SelectVoiceProviderFilter(Option<VoiceProviderFilter>),
    ToggleFavoriteVoice { voice_id: String },
    PreviewVoiceCandidate { voice_id: String },
    ConnectVoiceProvider(VoiceProvider),
    SelectPersona(Option<String>),
    SelectDeliveryPreset(DeliveryPresetId),
    EditCustomDeliveryCue { cue: String },
    AuditionDeliveryCompare(DeliveryPresetId),
    StopComparisonAudition,
    SelectContentStyle(ContentStyleId),
    ToggleSamplePreview,
    ResolveVoiceServiceError,
    EditOpeningPrefix { prefix: String },
    ToggleIntroduceNewSession(bool),
    ResetIntroduceDefault,
    SelectAnnouncementRule(AnnouncementRuleKind),
    EditMilestoneKeywords { keywords: String },
    SelectReadingMode(ReadingModeKind),
    SelectReadingLanguage(ReadingLanguageKind),
    ToggleSessionsOverflow,
    ToggleAllowFallbackVoices(bool),
    ToggleSpeakerPin(bool),
}

impl LineupVoiceDrawer {
    pub fn resolve_source_badge(
        state: &LineupVoiceDrawerState,
        ctx: &VoiceDrawerContext,
        field: ComboField,
    ) -> crate::SourceBadge {
        if state.edited_combo_fields.contains(&field) {
            crate::SourceBadge::Edited
        } else if let Some(preset) = state.active_preset {
            if preset == QuickPresetId::ShapeAction && field != ComboField::Shape {
                crate::SourceBadge::Inherited
            } else {
                crate::SourceBadge::Preset(preset.title().to_string())
            }
        } else if field == ComboField::Voice && matches!(ctx.voice_source, VoiceSource::Own) {
            crate::SourceBadge::Custom
        } else {
            crate::SourceBadge::Inherited
        }
    }

    pub fn project_snapshot(
        state: &LineupVoiceDrawerState,
        ctx: &VoiceDrawerContext,
        extras: &VoiceDrawerExtras,
        voices_panel: &VoicesPanelState,
        personas_panel: &PersonasPanelState,
        speaker_display_name: &str,
    ) -> VoiceDrawerSnapshot {
        let core_projection = Self::project(state, ctx);
        let visible_tabs = core_projection.visible_tabs.clone();
        let selected_tab = core_projection.selected_tab;
        let selected_tab_index = visible_tabs
            .iter()
            .position(|t| *t == selected_tab)
            .unwrap_or(0);

        let display_name_draft = if extras.display_name_draft.trim().is_empty() {
            speaker_display_name.to_string()
        } else {
            extras.display_name_draft.clone()
        };

        let scope_copy = if state.speaker.is_platform_speaker() {
            format!("{} 平台默认配置 · 新项目与会话默认继承此设置", ctx.platform_name)
        } else if state.speaker.is_project_speaker() {
            format!(
                "{} 项目配置 · 会话未单独覆盖时跟随此项目",
                ctx.platform_name
            )
        } else {
            format!("{} 独立会话配置 · 仅作用于当前对话", ctx.platform_name)
        };

        let header = VoiceDrawerHeaderSnapshot {
            speaker: state.speaker.clone(),
            platform_id: state.speaker.source.clone(),
            platform_name: ctx.platform_name.clone(),
            display_name_draft: display_name_draft.clone(),
            scope_copy: scope_copy.clone(),
            visible_tabs,
            selected_tab,
            selected_tab_index,
        };

        let catalog = VoicePickerModel::canonical_catalog();
        let needle = extras.voice_search_query.trim().to_lowercase();

        let provider_tiles: Vec<VoiceProviderTileSnapshot> = VoiceProviderFilter::ALL
            .into_iter()
            .map(|filter| {
                let is_connected = match filter.backing_provider() {
                    None => true,
                    Some(VoiceProvider::EdgeTTS) => true,
                    Some(p) => voices_panel
                        .provider_states
                        .get(&p)
                        .is_some_and(ProviderConnectionState::has_stored_key),
                };
                let voice_count = match filter {
                    VoiceProviderFilter::Favorites => extras.favorite_voice_ids.len(),
                    _ => catalog
                        .iter()
                        .filter(|(_, _, _, pf, lang)| {
                            *pf == filter && *lang == extras.selected_voice_language
                        })
                        .count(),
                };
                let connect_ax_id = (!is_connected)
                    .then(|| drawer_ax_id::connect_provider(filter.slug()));
                VoiceProviderTileSnapshot {
                    filter,
                    label: filter.label().to_string(),
                    is_selected: extras.selected_provider_filter == Some(filter),
                    is_connected,
                    voice_count,
                    connect_ax_id,
                }
            })
            .collect();

        let (unconfigured_provider, unconfigured_provider_notice, unconfigured_provider_connect_ax_id) =
            match extras.selected_provider_filter.and_then(|f| f.backing_provider()) {
                Some(provider)
                    if provider != VoiceProvider::EdgeTTS
                        && !voices_panel
                            .provider_states
                            .get(&provider)
                            .is_some_and(ProviderConnectionState::has_stored_key) =>
                {
                    let label = VoiceProviderFilter::Provider(provider).label();
                    (
                        Some(provider),
                        Some(format!("尚未连接 {label} 语音服务，连接后即可试听与选用。")),
                        Some(drawer_ax_id::connect_provider(provider.slug())),
                    )
                }
                _ => (None, None, None),
            };

        let filtered_voices: Vec<VoiceCatalogEntry> = catalog
            .into_iter()
            .filter(|(vid, name, sub, pf, lang)| {
                if *lang != extras.selected_voice_language {
                    return false;
                }
                if let Some(active_filter) = extras.selected_provider_filter {
                    match active_filter {
                        VoiceProviderFilter::Favorites => {
                            if !extras.favorite_voice_ids.contains(vid) {
                                return false;
                            }
                        }
                        other => {
                            if *pf != other {
                                return false;
                            }
                        }
                    }
                }
                if !needle.is_empty() {
                    let matches_text = vid.to_lowercase().contains(&needle)
                        || name.to_lowercase().contains(&needle)
                        || sub.to_lowercase().contains(&needle)
                        || pf.label().to_lowercase().contains(&needle);
                    if !matches_text {
                        return false;
                    }
                }
                true
            })
            .map(|(vid, name, sub, pf, lang)| {
                let is_selected = vid == extras.selected_voice_id
                    || name == ctx.voice_display_name
                    || vid == ctx.voice_display_name;
                let is_favorite = extras.favorite_voice_ids.contains(&vid);
                let is_previewing = extras.previewing_voice_id.as_deref() == Some(vid.as_str());
                VoiceCatalogEntry {
                    card_ax_id: drawer_ax_id::voice_card(&vid),
                    preview_ax_id: drawer_ax_id::voice_preview(&vid),
                    favorite_ax_id: drawer_ax_id::voice_favorite(&vid),
                    voice_id: vid,
                    display_name: name,
                    subtitle: sub,
                    provider_filter: pf,
                    provider_label: pf.label().to_string(),
                    language: lang,
                    is_selected,
                    is_favorite,
                    is_previewing,
                }
            })
            .collect();

        let is_empty_search_result =
            filtered_voices.is_empty() && unconfigured_provider_notice.is_none();

        let picker = VoicePickerModel {
            is_open: state.choosing_voice,
            disclosure_label: if state.choosing_voice {
                "收起音色库".to_string()
            } else {
                "更换音色…".to_string()
            },
            search_query: extras.voice_search_query.clone(),
            selected_language: extras.selected_voice_language,
            selected_provider_filter: extras.selected_provider_filter,
            provider_tiles,
            filtered_voices,
            favorite_voice_ids: extras.favorite_voice_ids.clone(),
            unconfigured_provider_notice,
            unconfigured_provider_connect_ax_id,
            unconfigured_provider,
            is_empty_search_result,
        };

        let mut persona_chips = Vec::with_capacity(personas_panel.personas.len() + 1);
        persona_chips.push(PersonaChipItem {
            id: None,
            name: "无人设".to_string(),
            summary: "直接播报，不附加角色语气".to_string(),
            is_selected: extras.selected_persona_id.is_none(),
            ax_id: drawer_ax_id::STYLE_NONE.to_string(),
        });
        for PersonaCardSpec {
            id, name, summary, ..
        } in &personas_panel.personas
        {
            persona_chips.push(PersonaChipItem {
                id: Some(id.clone()),
                name: name.clone(),
                summary: summary.clone(),
                is_selected: extras.selected_persona_id.as_deref() == Some(id.as_str()),
                ax_id: drawer_ax_id::persona_chip(id),
            });
        }

        let selected_persona_chip = persona_chips
            .iter()
            .find(|c| c.is_selected)
            .cloned()
            .unwrap_or_else(|| persona_chips[0].clone());

        let delivery_chips: Vec<DeliveryChipItem> = DeliveryPresetId::ALL
            .into_iter()
            .map(|preset| DeliveryChipItem {
                preset,
                label: preset.label().to_string(),
                description: preset.description().to_string(),
                is_selected: extras.delivery_preset == preset,
                is_comparing: extras.comparing_delivery_preset == Some(preset),
                chip_ax_id: drawer_ax_id::delivery_chip(preset),
                compare_ax_id: drawer_ax_id::compare_chip(preset),
            })
            .collect();

        let compare_chips: Vec<DeliveryChipItem> = DeliveryPresetId::COMPARE_CHIPS
            .into_iter()
            .map(|preset| DeliveryChipItem {
                preset,
                label: preset.label().to_string(),
                description: preset.description().to_string(),
                is_selected: extras.delivery_preset == preset,
                is_comparing: extras.comparing_delivery_preset == Some(preset),
                chip_ax_id: drawer_ax_id::delivery_chip(preset),
                compare_ax_id: drawer_ax_id::compare_chip(preset),
            })
            .collect();

        let truncated_cue = DeliveryPresetId::truncate_custom_cue(&extras.custom_delivery_cue);
        let cue_char_count = truncated_cue.chars().count();
        let custom_cue_limit_label = format!(
            "{cue_char_count}/{} 字",
            DeliveryPresetId::CUSTOM_CUE_MAX_CHARS
        );
        let compare_current_label = match extras.comparing_delivery_preset {
            Some(comparing) => format!(
                "正在对比试听「{}」（当前保存：{}）",
                comparing.label(),
                extras.delivery_preset.label()
            ),
            None => format!("对比试听（当前保存：{}）", extras.delivery_preset.label()),
        };

        let shape_chips: Vec<ContentStyleChipItem> = ContentStyleId::ALL
            .into_iter()
            .map(|style| ContentStyleChipItem {
                style,
                label: style.label().to_string(),
                description: style.description().to_string(),
                is_selected: extras.content_style == style,
                ax_id: drawer_ax_id::shape_chip(style),
            })
            .collect();

        let make_row = |field: ComboField,
                        collapsed_summary: String,
                        body: ComboRowBodySnapshot|
         -> ComboRowSnapshot {
            let badge = Self::resolve_source_badge(state, ctx, field);
            let badge_label = badge.label();
            ComboRowSnapshot {
                field,
                title: field.title().to_string(),
                collapsed_summary,
                badge,
                badge_label,
                is_expanded: state.expanded_field == Some(field),
                row_ax_id: drawer_ax_id::combo_row(field),
                toggle_ax_id: drawer_ax_id::combo_toggle(field),
                body,
            }
        };

        let voice_row = make_row(
            ComboField::Voice,
            core_projection.current_voice_summary.clone(),
            ComboRowBodySnapshot::Voice {
                current_voice_summary: core_projection.current_voice_summary.clone(),
                can_restore_default: matches!(ctx.voice_source, VoiceSource::Own),
                picker,
            },
        );

        let persona_row = make_row(
            ComboField::Persona,
            selected_persona_chip.name.clone(),
            ComboRowBodySnapshot::Persona {
                selected_persona_id: extras.selected_persona_id.clone(),
                selected_summary: selected_persona_chip.summary,
                chips: persona_chips,
            },
        );

        let delivery_summary = if extras.delivery_preset == DeliveryPresetId::Custom
            && !truncated_cue.trim().is_empty()
        {
            format!("自定义：{}", truncated_cue.trim())
        } else {
            extras.delivery_preset.label().to_string()
        };
        let delivery_row = make_row(
            ComboField::Delivery,
            delivery_summary,
            ComboRowBodySnapshot::Delivery {
                selected_preset: extras.delivery_preset,
                selected_description: extras.delivery_preset.description().to_string(),
                custom_cue: truncated_cue.clone(),
                custom_cue_char_count: cue_char_count,
                custom_cue_limit_label,
                comparing_preset: extras.comparing_delivery_preset,
                compare_current_label,
                chips: delivery_chips,
                compare_chips,
            },
        );

        let shape_row = make_row(
            ComboField::Shape,
            extras.content_style.label().to_string(),
            ComboRowBodySnapshot::Shape {
                selected_style: extras.content_style,
                style_note: extras.content_style.description().to_string(),
                chips: shape_chips,
            },
        );

        let combo_rows = [voice_row, persona_row, delivery_row, shape_row];

        let quick_presets = QuickPresetId::ALL.map(|preset| {
            let is_active = state.active_preset == Some(preset);
            QuickPresetCardSnapshot {
                preset,
                title: preset.title().to_string(),
                subtitle: preset.subtitle().to_string(),
                fill_button_label: "填入".to_string(),
                is_active,
                active_badge_label: is_active.then(|| "当前预设".to_string()),
                ax_id: drawer_ax_id::preset_card(preset),
            }
        });

        let mut combo_sample = ComboSample::resolve(
            &display_name_draft,
            extras.selected_persona_id.as_deref(),
            extras.delivery_preset,
            &truncated_cue,
            extras.content_style,
        );
        combo_sample.is_previewing_sample = extras.is_previewing_sample;
        combo_sample.preview_button_label = if extras.is_previewing_sample {
            "停止试听".to_string()
        } else {
            "试听当前组合".to_string()
        };

        let announcement = AnnouncementFormSnapshot {
            prefix_draft: extras.opening_prefix_draft.clone(),
            prefix_placeholder: format!("例如：{} 报告", display_name_draft),
            prefix_footnote: "留空时沿用全局开场白规则。".to_string(),
            introduce_new_session: extras.introduce_new_session,
            introduce_value_label: if extras.introduce_overridden {
                if extras.introduce_new_session {
                    "开启（已单独设置）".to_string()
                } else {
                    "关闭（已单独设置）".to_string()
                }
            } else {
                "跟随默认".to_string()
            },
            introduce_overridden: extras.introduce_overridden,
            rule: extras.announcement_rule,
            keywords_draft: extras.milestone_keywords.clone(),
            keywords_enabled: extras.announcement_rule == AnnouncementRuleKind::Milestones,
            reading_mode: extras.reading_mode,
            reading_language: extras.reading_language,
            language_warning: core_projection.language_warning.clone(),
        };

        let sessions_visible =
            state.speaker.is_platform_speaker() || state.speaker.is_project_speaker();
        let inline_limit = extras.session_entries.len().min(8);
        let inline_sessions = extras.session_entries[..inline_limit].to_vec();
        let overflow_sessions = if extras.session_entries.len() > 8 {
            extras.session_entries[8..].to_vec()
        } else {
            Vec::new()
        };
        let overflow_disclosure_label = (!overflow_sessions.is_empty()).then(|| {
            if extras.sessions_overflow_expanded {
                "收起较早对话".to_string()
            } else {
                format!("展开另外 {} 个对话", overflow_sessions.len())
            }
        });

        let sessions = SessionsFormSnapshot {
            is_visible: sessions_visible,
            section_title: format!("最近对话 ({})", extras.session_entries.len()),
            description_copy: if state.speaker.is_platform_speaker() {
                "以下对话未单独配置声音时，均继承本平台的默认声音与播报规则。".to_string()
            } else {
                "以下对话归属当前项目，默认继承本项目的声音与播报设置。".to_string()
            },
            inline_sessions,
            overflow_sessions,
            overflow_disclosure_label,
            is_overflow_expanded: extras.sessions_overflow_expanded,
        };

        let advanced = AdvancedFormSnapshot {
            allow_fallback_voices: extras.allow_fallback_voices,
            fallback_help_copy: "首选云端音色不可用或额度耗尽时，自动回退到 Edge 朗读或系统语音。"
                .to_string(),
            is_pinned: extras.is_pinned,
            pin_help_copy: "固定在所属平台分组顶部，不随会话结束归入「不活跃」。".to_string(),
            raw_identity_token: state.speaker.drag_token(),
        };

        let ax_root = Self::build_full_ax_tree(
            &core_projection,
            &header,
            &combo_rows,
            &quick_presets,
            &combo_sample,
            &announcement,
            &sessions,
            &advanced,
            extras.voice_service_error.as_deref(),
        );

        VoiceDrawerSnapshot {
            combo_section_title: core_projection.combo_section_title.clone(),
            setting_summary: core_projection.setting_summary.clone(),
            can_reset_inheritance: !ctx.overridden_fields.is_empty(),
            rate_milli: state.rate_milli,
            formatted_rate: core_projection.formatted_rate.clone(),
            volume_milli: state.volume_milli,
            formatted_volume: core_projection.formatted_volume.clone(),
            voice_service_error: extras.voice_service_error.clone(),
            core_projection,
            header,
            combo_rows,
            quick_presets,
            combo_sample,
            announcement,
            sessions,
            advanced,
            ax_root,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn build_full_ax_tree(
        core_projection: &LineupVoiceDrawerProjection,
        header: &VoiceDrawerHeaderSnapshot,
        combo_rows: &[ComboRowSnapshot; 4],
        quick_presets: &[QuickPresetCardSnapshot; 6],
        combo_sample: &ComboSampleSnapshot,
        announcement: &AnnouncementFormSnapshot,
        sessions: &SessionsFormSnapshot,
        advanced: &AdvancedFormSnapshot,
        voice_service_error: Option<&str>,
    ) -> AccessibilityNode {
        let mut children = core_projection.ax_root.children.clone();

        children.push(AccessibilityNode {
            identifier: Some(drawer_ax_id::NAME_INPUT.to_string()),
            role: "AXTextField".to_string(),
            label: "说话者名称".to_string(),
            value: Some(header.display_name_draft.clone()),
            enabled: true,
            focusable: true,
            focus_effect_disabled: false,
            component_binding: None,
            children: Vec::new(),
        });
        children.push(AccessibilityNode::simple(
            Some(drawer_ax_id::CLOSE_BUTTON),
            "AXButton",
            "完成",
            true,
            Vec::new(),
        ));
        children.push(AccessibilityNode::simple(
            Some(drawer_ax_id::SCOPE_LABEL),
            "AXStaticText",
            header.scope_copy.clone(),
            true,
            Vec::new(),
        ));
        children.push(AccessibilityNode {
            identifier: Some(drawer_ax_id::TABS.to_string()),
            role: "AXTabGroup".to_string(),
            label: "检查器标签页".to_string(),
            value: Some(header.selected_tab.title().to_string()),
            enabled: true,
            focusable: true,
            focus_effect_disabled: false,
            component_binding: Some(GpuiComponentBinding::SegmentedTabs {
                active_tab: header.selected_tab.title().to_string(),
                tabs: header
                    .visible_tabs
                    .iter()
                    .map(|t| t.title().to_string())
                    .collect(),
            }),
            children: Vec::new(),
        });
        children.push(AccessibilityNode::simple(
            Some(drawer_ax_id::COMBO_TITLE),
            "AXStaticText",
            core_projection.combo_section_title.clone(),
            true,
            Vec::new(),
        ));
        children.push(AccessibilityNode::simple(
            Some(drawer_ax_id::SETTING_SUMMARY),
            "AXStaticText",
            core_projection.setting_summary.clone(),
            true,
            Vec::new(),
        ));
        children.push(AccessibilityNode::simple(
            Some(drawer_ax_id::INHERITANCE_RESET),
            "AXButton",
            core_projection.setting_summary.clone(),
            !core_projection.setting_summary.starts_with("跟随"),
            Vec::new(),
        ));

        for row in combo_rows {
            let mut row_children = vec![AccessibilityNode {
                identifier: Some(row.toggle_ax_id.clone()),
                role: "AXButton".to_string(),
                label: row.title.clone(),
                value: row.badge_label.clone(),
                enabled: true,
                focusable: true,
                focus_effect_disabled: false,
                component_binding: Some(GpuiComponentBinding::AccordionHeaderButton {
                    field_id: row.row_ax_id.clone(),
                    expanded: row.is_expanded,
                }),
                children: Vec::new(),
            }];

            if row.is_expanded {
                match &row.body {
                    ComboRowBodySnapshot::Voice {
                        current_voice_summary,
                        can_restore_default,
                        picker,
                    } => {
                        row_children.push(AccessibilityNode::simple(
                            Some(drawer_ax_id::CURRENT_VOICE),
                            "AXStaticText",
                            current_voice_summary.clone(),
                            true,
                            Vec::new(),
                        ));
                        row_children.push(AccessibilityNode::simple(
                            Some(drawer_ax_id::FOLLOW_VOICE),
                            "AXButton",
                            "恢复默认",
                            *can_restore_default,
                            Vec::new(),
                        ));
                        row_children.push(AccessibilityNode {
                            identifier: Some(drawer_ax_id::VOICE_DISCLOSURE.to_string()),
                            role: "AXButton".to_string(),
                            label: picker.disclosure_label.clone(),
                            value: Some(if picker.is_open { "1" } else { "0" }.to_string()),
                            enabled: true,
                            focusable: true,
                            focus_effect_disabled: false,
                            component_binding: Some(GpuiComponentBinding::InnerDisclosureButton {
                                expanded: picker.is_open,
                            }),
                            children: Vec::new(),
                        });
                        if picker.is_open {
                            row_children.push(AccessibilityNode {
                                identifier: Some(drawer_ax_id::VOICE_SEARCH.to_string()),
                                role: "AXTextField".to_string(),
                                label: "搜索音色".to_string(),
                                value: Some(picker.search_query.clone()),
                                enabled: true,
                                focusable: true,
                                focus_effect_disabled: false,
                                component_binding: Some(GpuiComponentBinding::SearchInput {
                                    query: picker.search_query.clone(),
                                }),
                                children: Vec::new(),
                            });
                            row_children.push(AccessibilityNode::simple(
                                Some(drawer_ax_id::VOICE_LANGUAGE),
                                "AXTabGroup",
                                picker.selected_language.label(),
                                true,
                                Vec::new(),
                            ));
                            if let Some(connect_id) = &picker.unconfigured_provider_connect_ax_id {
                                row_children.push(AccessibilityNode::simple(
                                    Some(connect_id.clone()),
                                    "AXButton",
                                    "连接…",
                                    true,
                                    Vec::new(),
                                ));
                            }
                            if picker.is_empty_search_result {
                                row_children.push(AccessibilityNode::simple(
                                    Some(drawer_ax_id::RESET_VOICES),
                                    "AXButton",
                                    "清除搜索",
                                    true,
                                    Vec::new(),
                                ));
                            }
                        }
                    }
                    ComboRowBodySnapshot::Persona { chips, .. } => {
                        let chip_nodes = chips
                            .iter()
                            .map(|c| {
                                AccessibilityNode::simple(
                                    Some(c.ax_id.clone()),
                                    "AXButton",
                                    c.name.clone(),
                                    true,
                                    Vec::new(),
                                )
                            })
                            .collect();
                        row_children.push(AccessibilityNode::simple(
                            Some(drawer_ax_id::STYLE_CHIPS),
                            "AXGroup",
                            "人设选项",
                            true,
                            chip_nodes,
                        ));
                    }
                    ComboRowBodySnapshot::Delivery {
                        selected_preset,
                        custom_cue,
                        custom_cue_limit_label,
                        compare_current_label,
                        chips,
                        compare_chips,
                        ..
                    } => {
                        let chip_nodes = chips
                            .iter()
                            .map(|c| {
                                AccessibilityNode::simple(
                                    Some(c.chip_ax_id.clone()),
                                    "AXButton",
                                    c.label.clone(),
                                    true,
                                    Vec::new(),
                                )
                            })
                            .collect();
                        row_children.push(AccessibilityNode::simple(
                            Some(drawer_ax_id::DELIVERY_CHIPS),
                            "AXGroup",
                            "演绎方式",
                            true,
                            chip_nodes,
                        ));
                        if *selected_preset == DeliveryPresetId::Custom {
                            row_children.push(AccessibilityNode {
                                identifier: Some(drawer_ax_id::DELIVERY_CUE.to_string()),
                                role: "AXTextField".to_string(),
                                label: "自定义语气指令".to_string(),
                                value: Some(custom_cue.clone()),
                                enabled: true,
                                focusable: true,
                                focus_effect_disabled: false,
                                component_binding: None,
                                children: Vec::new(),
                            });
                            row_children.push(AccessibilityNode::simple(
                                Some(drawer_ax_id::DELIVERY_LIMIT),
                                "AXStaticText",
                                custom_cue_limit_label.clone(),
                                true,
                                Vec::new(),
                            ));
                        }
                        row_children.push(AccessibilityNode::simple(
                            Some(drawer_ax_id::COMPARE_CURRENT),
                            "AXStaticText",
                            compare_current_label.clone(),
                            true,
                            Vec::new(),
                        ));
                        let compare_nodes = compare_chips
                            .iter()
                            .map(|c| {
                                AccessibilityNode::simple(
                                    Some(c.compare_ax_id.clone()),
                                    "AXButton",
                                    c.label.clone(),
                                    true,
                                    Vec::new(),
                                )
                            })
                            .collect();
                        row_children.push(AccessibilityNode::simple(
                            Some(drawer_ax_id::COMPARE_CHIPS),
                            "AXGroup",
                            "对比试听",
                            true,
                            compare_nodes,
                        ));
                    }
                    ComboRowBodySnapshot::Shape {
                        style_note, chips, ..
                    } => {
                        let chip_nodes = chips
                            .iter()
                            .map(|c| {
                                AccessibilityNode::simple(
                                    Some(c.ax_id.clone()),
                                    "AXButton",
                                    c.label.clone(),
                                    true,
                                    Vec::new(),
                                )
                            })
                            .collect();
                        row_children.push(AccessibilityNode::simple(
                            Some(drawer_ax_id::SHAPE_CHIPS),
                            "AXGroup",
                            "播报内容选项",
                            true,
                            chip_nodes,
                        ));
                        row_children.push(AccessibilityNode::simple(
                            Some(drawer_ax_id::STYLE_NOTE),
                            "AXStaticText",
                            style_note.clone(),
                            true,
                            Vec::new(),
                        ));
                    }
                }
            }

            children.push(AccessibilityNode::simple(
                Some(row.row_ax_id.clone()),
                "AXGroup",
                row.title.clone(),
                true,
                row_children,
            ));
        }

        children.push(AccessibilityNode {
            identifier: Some(drawer_ax_id::RATE_SLIDER.to_string()),
            role: "AXSlider".to_string(),
            label: "语速".to_string(),
            value: Some(core_projection.formatted_rate.clone()),
            enabled: true,
            focusable: true,
            focus_effect_disabled: false,
            component_binding: None,
            children: Vec::new(),
        });
        children.push(AccessibilityNode {
            identifier: Some(drawer_ax_id::VOLUME_SLIDER.to_string()),
            role: "AXSlider".to_string(),
            label: "音量".to_string(),
            value: Some(core_projection.formatted_volume.clone()),
            enabled: true,
            focusable: true,
            focus_effect_disabled: false,
            component_binding: None,
            children: Vec::new(),
        });

        if let Some(err) = voice_service_error {
            children.push(AccessibilityNode::simple(
                Some(drawer_ax_id::RESOLVE_ERROR),
                "AXButton",
                err.to_string(),
                true,
                Vec::new(),
            ));
        }

        let preset_nodes = quick_presets
            .iter()
            .map(|p| AccessibilityNode {
                identifier: Some(p.ax_id.clone()),
                role: "AXButton".to_string(),
                label: p.title.clone(),
                value: Some(p.fill_button_label.clone()),
                enabled: true,
                focusable: true,
                focus_effect_disabled: false,
                component_binding: Some(GpuiComponentBinding::QuickPresetCard {
                    preset: p.preset,
                    active: p.is_active,
                }),
                children: Vec::new(),
            })
            .collect();
        children.push(AccessibilityNode::simple(
            Some(drawer_ax_id::PRESET_GRID),
            "AXGroup",
            "快捷预设",
            true,
            preset_nodes,
        ));

        children.push(AccessibilityNode::simple(
            Some(drawer_ax_id::SAMPLE_SECTION),
            "AXGroup",
            "试听与示例",
            true,
            vec![
                AccessibilityNode::simple(
                    Some(drawer_ax_id::SAMPLE_COUNT),
                    "AXStaticText",
                    combo_sample.count_label.clone(),
                    true,
                    Vec::new(),
                ),
                AccessibilityNode::simple(
                    Some(drawer_ax_id::SAMPLE_TEXT),
                    "AXStaticText",
                    combo_sample.sample_text.clone(),
                    true,
                    Vec::new(),
                ),
                AccessibilityNode::simple(
                    Some(drawer_ax_id::PREVIEW_BUTTON),
                    "AXButton",
                    combo_sample.preview_button_label.clone(),
                    true,
                    Vec::new(),
                ),
                AccessibilityNode::simple(
                    Some(drawer_ax_id::SAMPLE_INSTRUCTION),
                    "AXStaticText",
                    combo_sample.instruction_line.clone(),
                    true,
                    Vec::new(),
                ),
            ],
        ));

        children.push(AccessibilityNode {
            identifier: Some(drawer_ax_id::PREFIX_INPUT.to_string()),
            role: "AXTextField".to_string(),
            label: "开场白前缀".to_string(),
            value: Some(announcement.prefix_draft.clone()),
            enabled: true,
            focusable: true,
            focus_effect_disabled: false,
            component_binding: None,
            children: Vec::new(),
        });
        children.push(AccessibilityNode {
            identifier: Some(drawer_ax_id::INTRODUCE_SWITCH.to_string()),
            role: "AXCheckBox".to_string(),
            label: "新会话自我介绍".to_string(),
            value: Some(announcement.introduce_value_label.clone()),
            enabled: true,
            focusable: true,
            focus_effect_disabled: false,
            component_binding: None,
            children: Vec::new(),
        });
        if announcement.introduce_overridden {
            children.push(AccessibilityNode::simple(
                Some(drawer_ax_id::INTRODUCE_FOLLOW),
                "AXButton",
                "恢复默认",
                true,
                Vec::new(),
            ));
        }
        children.push(AccessibilityNode {
            identifier: Some(drawer_ax_id::RULE_SELECT.to_string()),
            role: "AXPopUpButton".to_string(),
            label: "提示规则".to_string(),
            value: Some(announcement.rule.label().to_string()),
            enabled: true,
            focusable: true,
            focus_effect_disabled: false,
            component_binding: None,
            children: Vec::new(),
        });
        children.push(AccessibilityNode {
            identifier: Some(drawer_ax_id::KEYWORDS_INPUT.to_string()),
            role: "AXTextField".to_string(),
            label: "关键节点词".to_string(),
            value: Some(announcement.keywords_draft.clone()),
            enabled: announcement.keywords_enabled,
            focusable: announcement.keywords_enabled,
            focus_effect_disabled: false,
            component_binding: None,
            children: Vec::new(),
        });
        children.push(AccessibilityNode {
            identifier: Some(drawer_ax_id::READING_MODE_SELECT.to_string()),
            role: "AXPopUpButton".to_string(),
            label: "朗读内容".to_string(),
            value: Some(announcement.reading_mode.label().to_string()),
            enabled: true,
            focusable: true,
            focus_effect_disabled: false,
            component_binding: None,
            children: Vec::new(),
        });
        children.push(AccessibilityNode {
            identifier: Some(drawer_ax_id::READING_LANGUAGE_SELECT.to_string()),
            role: "AXPopUpButton".to_string(),
            label: "朗读语言".to_string(),
            value: Some(announcement.reading_language.label().to_string()),
            enabled: true,
            focusable: true,
            focus_effect_disabled: false,
            component_binding: None,
            children: Vec::new(),
        });
        if let Some(warn) = &announcement.language_warning {
            children.push(AccessibilityNode::simple(
                Some(drawer_ax_id::LANGUAGE_WARNING),
                "AXStaticText",
                warn.clone(),
                true,
                Vec::new(),
            ));
        }

        if sessions.is_visible {
            children.push(AccessibilityNode::simple(
                Some(drawer_ax_id::SESSIONS_DISCLOSURE),
                "AXGroup",
                sessions.section_title.clone(),
                true,
                Vec::new(),
            ));
        }

        children.push(AccessibilityNode::simple(
            Some(drawer_ax_id::ADVANCED_SECTION),
            "AXGroup",
            "高级设置",
            true,
            vec![
                AccessibilityNode {
                    identifier: Some(drawer_ax_id::FALLBACK_SWITCH.to_string()),
                    role: "AXCheckBox".to_string(),
                    label: "允许使用备用声音".to_string(),
                    value: Some(
                        if advanced.allow_fallback_voices {
                            "1"
                        } else {
                            "0"
                        }
                        .to_string(),
                    ),
                    enabled: true,
                    focusable: true,
                    focus_effect_disabled: false,
                    component_binding: None,
                    children: Vec::new(),
                },
                AccessibilityNode::simple(
                    Some(drawer_ax_id::FALLBACK_HELP),
                    "AXStaticText",
                    advanced.fallback_help_copy.clone(),
                    true,
                    Vec::new(),
                ),
                AccessibilityNode {
                    identifier: Some(drawer_ax_id::PIN_SWITCH.to_string()),
                    role: "AXCheckBox".to_string(),
                    label: "固定在分组顶部".to_string(),
                    value: Some(if advanced.is_pinned { "1" } else { "0" }.to_string()),
                    enabled: true,
                    focusable: true,
                    focus_effect_disabled: false,
                    component_binding: None,
                    children: Vec::new(),
                },
                AccessibilityNode::simple(
                    Some(drawer_ax_id::PIN_HELP),
                    "AXStaticText",
                    advanced.pin_help_copy.clone(),
                    true,
                    Vec::new(),
                ),
                AccessibilityNode::simple(
                    Some(drawer_ax_id::RAW_IDENTITY),
                    "AXStaticText",
                    advanced.raw_identity_token.clone(),
                    true,
                    Vec::new(),
                ),
            ],
        ));

        AccessibilityNode::simple(
            Some("lineupVoiceDrawer"),
            "AXGroup",
            "声音抽屉",
            true,
            children,
        )
    }
}

impl UiShellProjection {
    pub fn apply_voice_drawer_action(
        &mut self,
        action: VoiceDrawerAction,
    ) -> LineupWallActionOutcome {
        let mut outcome = LineupWallActionOutcome::default();

        match action {
            VoiceDrawerAction::Close => {
                self.voice_drawer = None;
                self.voice_drawer_extras.comparing_delivery_preset = None;
                self.voice_drawer_extras.is_previewing_sample = false;
                self.voice_drawer_extras.previewing_voice_id = None;
            }
            VoiceDrawerAction::Core(interaction) => {
                if let Some((drawer_state, drawer_ctx)) = &mut self.voice_drawer {
                    let speaker_id = drawer_state.speaker.clone();
                    match &interaction {
                        DrawerInteraction::PickCustomVoice { voice_id } => {
                            let catalog_name = VoicePickerModel::canonical_catalog()
                                .into_iter()
                                .find(|(vid, _, _, _, _)| vid == voice_id)
                                .map(|(_, name, _, _, _)| name)
                                .unwrap_or_else(|| voice_id.clone());
                            self.voice_drawer_extras.selected_voice_id = voice_id.clone();
                            drawer_ctx.voice_source = VoiceSource::Own;
                            drawer_ctx.voice_display_name = catalog_name.clone();
                            drawer_ctx.overridden_fields.insert(OverriddenField::Voice);
                            if let Some(fixture) = &mut self.lineup_preview {
                                if let Some(cand) = fixture
                                    .candidates
                                    .iter_mut()
                                    .find(|c| c.identity == speaker_id)
                                {
                                    cand.voice_source = VoiceSource::Own;
                                    cand.voice_display_name = catalog_name;
                                }
                            }
                        }
                        DrawerInteraction::RestoreDefaultVoice => {
                            let plat_spk =
                                SpeakerIdentity::platform_speaker(speaker_id.source.clone());
                            drawer_ctx.voice_source = VoiceSource::Speaker(plat_spk.clone());
                            drawer_ctx.overridden_fields.remove(&OverriddenField::Voice);
                            self.voice_drawer_extras.selected_voice_id =
                                "zh-CN-XiaoxiaoNeural".to_string();
                            if let Some(fixture) = &mut self.lineup_preview {
                                if let Some(cand) = fixture
                                    .candidates
                                    .iter_mut()
                                    .find(|c| c.identity == speaker_id)
                                {
                                    cand.voice_source = VoiceSource::Speaker(plat_spk);
                                }
                            }
                        }
                        DrawerInteraction::SelectQuickPreset(preset) => {
                            if *preset == QuickPresetId::ShapeAction {
                                self.voice_drawer_extras.content_style = ContentStyleId::Action;
                                drawer_ctx
                                    .overridden_fields
                                    .insert(OverriddenField::ReadingMode);
                            } else {
                                self.voice_drawer_extras.selected_persona_id =
                                    Some(preset.slug().to_string());
                                self.voice_drawer_extras.delivery_preset =
                                    DeliveryPresetId::FollowPersona;
                                drawer_ctx.voice_source = VoiceSource::Own;
                                drawer_ctx.overridden_fields.insert(OverriddenField::Voice);
                                drawer_ctx
                                    .overridden_fields
                                    .insert(OverriddenField::Persona);
                            }
                        }
                        DrawerInteraction::SetRateMilli(_)
                        | DrawerInteraction::SetVolumeMilli(_) => {
                            drawer_ctx
                                .overridden_fields
                                .insert(OverriddenField::Delivery);
                        }
                        _ => {}
                    }
                    let intents = LineupVoiceDrawer::step(drawer_state, interaction);
                    outcome.intents.extend(intents);
                }
            }
            VoiceDrawerAction::EditSpeakerName { display_name } => {
                self.voice_drawer_extras.display_name_draft = display_name.clone();
                if let Some((drawer_state, _)) = &self.voice_drawer {
                    let spk = drawer_state.speaker.clone();
                    if let Some(fixture) = &mut self.lineup_preview {
                        if let Some(cand) =
                            fixture.candidates.iter_mut().find(|c| c.identity == spk)
                        {
                            let trimmed = display_name.trim();
                            if !trimmed.is_empty() {
                                cand.display_name = trimmed.to_string();
                            }
                        }
                    }
                }
            }
            VoiceDrawerAction::SetVoiceSearchQuery { query } => {
                self.voice_drawer_extras.voice_search_query = query;
            }
            VoiceDrawerAction::ClearVoiceSearchQuery => {
                self.voice_drawer_extras.voice_search_query.clear();
                self.voice_drawer_extras.selected_provider_filter = None;
            }
            VoiceDrawerAction::SelectVoiceLanguage(lang) => {
                self.voice_drawer_extras.selected_voice_language = lang;
            }
            VoiceDrawerAction::SelectVoiceProviderFilter(filter) => {
                if self.voice_drawer_extras.selected_provider_filter == filter {
                    self.voice_drawer_extras.selected_provider_filter = None;
                } else {
                    self.voice_drawer_extras.selected_provider_filter = filter;
                }
            }
            VoiceDrawerAction::ToggleFavoriteVoice { voice_id } => {
                if !self.voice_drawer_extras.favorite_voice_ids.remove(&voice_id) {
                    self.voice_drawer_extras.favorite_voice_ids.insert(voice_id);
                }
            }
            VoiceDrawerAction::PreviewVoiceCandidate { voice_id } => {
                if self.voice_drawer_extras.previewing_voice_id.as_deref()
                    == Some(voice_id.as_str())
                {
                    self.voice_drawer_extras.previewing_voice_id = None;
                    outcome.intents.push(UserIntent::SkipPlayback);
                    outcome.host_transitions.push(HostTransition::TriggerShortcut {
                        shortcut: ShellShortcut::PlaybackSkip,
                    });
                } else {
                    self.voice_drawer_extras.previewing_voice_id = Some(voice_id);
                    outcome.intents.push(UserIntent::PreviewAnnouncementSample);
                }
            }
            VoiceDrawerAction::ConnectVoiceProvider(provider) => {
                self.active_settings_panel = SettingsPanelId::Voices;
                outcome.intents.extend([
                    UserIntent::SelectSettingsPanel {
                        panel: SettingsPanelId::Voices,
                    },
                    UserIntent::OpenWindow {
                        window: ShellWindowId::Settings,
                    },
                    UserIntent::TriggerVoiceProviderAction {
                        provider,
                        action: ProviderAction::Connect,
                    },
                ]);
                outcome.host_transitions.extend([
                    HostTransition::SelectSettingsPanel {
                        panel: SettingsPanelId::Voices,
                    },
                    HostTransition::OpenWindow {
                        window: ShellWindowId::Settings,
                    },
                ]);
            }
            VoiceDrawerAction::SelectPersona(persona_id) => {
                self.voice_drawer_extras.selected_persona_id = persona_id.clone();
                if let Some((drawer_state, drawer_ctx)) = &mut self.voice_drawer {
                    if drawer_state.active_preset.is_some() {
                        drawer_state.edited_combo_fields.insert(ComboField::Persona);
                    }
                    if persona_id.is_some() {
                        drawer_ctx
                            .overridden_fields
                            .insert(OverriddenField::Persona);
                    } else {
                        drawer_ctx
                            .overridden_fields
                            .remove(&OverriddenField::Persona);
                    }
                }
                outcome
                    .intents
                    .push(UserIntent::SetGlobalPersona { persona_id });
            }
            VoiceDrawerAction::SelectDeliveryPreset(preset) => {
                self.voice_drawer_extras.delivery_preset = preset;
                self.voice_drawer_extras.comparing_delivery_preset = None;
                if let Some((drawer_state, drawer_ctx)) = &mut self.voice_drawer {
                    if drawer_state.active_preset.is_some() {
                        drawer_state
                            .edited_combo_fields
                            .insert(ComboField::Delivery);
                    }
                    if preset == DeliveryPresetId::FollowPersona {
                        drawer_ctx
                            .overridden_fields
                            .remove(&OverriddenField::Delivery);
                    } else {
                        drawer_ctx
                            .overridden_fields
                            .insert(OverriddenField::Delivery);
                    }
                }
            }
            VoiceDrawerAction::EditCustomDeliveryCue { cue } => {
                let truncated = DeliveryPresetId::truncate_custom_cue(&cue);
                self.voice_drawer_extras.custom_delivery_cue = truncated;
                self.voice_drawer_extras.delivery_preset = DeliveryPresetId::Custom;
                if let Some((drawer_state, drawer_ctx)) = &mut self.voice_drawer {
                    if drawer_state.active_preset.is_some() {
                        drawer_state
                            .edited_combo_fields
                            .insert(ComboField::Delivery);
                    }
                    drawer_ctx
                        .overridden_fields
                        .insert(OverriddenField::Delivery);
                }
            }
            VoiceDrawerAction::AuditionDeliveryCompare(preset) => {
                if self.voice_drawer_extras.comparing_delivery_preset == Some(preset) {
                    self.voice_drawer_extras.comparing_delivery_preset = None;
                    outcome.intents.push(UserIntent::SkipPlayback);
                    outcome.host_transitions.push(HostTransition::TriggerShortcut {
                        shortcut: ShellShortcut::PlaybackSkip,
                    });
                } else {
                    self.voice_drawer_extras.comparing_delivery_preset = Some(preset);
                    outcome.intents.push(UserIntent::PreviewAnnouncementSample);
                }
            }
            VoiceDrawerAction::StopComparisonAudition => {
                if self.voice_drawer_extras.comparing_delivery_preset.is_some() {
                    self.voice_drawer_extras.comparing_delivery_preset = None;
                    outcome.intents.push(UserIntent::SkipPlayback);
                    outcome.host_transitions.push(HostTransition::TriggerShortcut {
                        shortcut: ShellShortcut::PlaybackSkip,
                    });
                }
            }
            VoiceDrawerAction::SelectContentStyle(style) => {
                self.voice_drawer_extras.content_style = style;
                self.voice_drawer_extras.reading_mode = if style == ContentStyleId::Original {
                    ReadingModeKind::Original
                } else {
                    ReadingModeKind::Summary
                };
                if let Some((drawer_state, drawer_ctx)) = &mut self.voice_drawer {
                    if drawer_state.active_preset.is_some() {
                        drawer_state.edited_combo_fields.insert(ComboField::Shape);
                    }
                    drawer_ctx
                        .overridden_fields
                        .insert(OverriddenField::ReadingMode);
                }
                if let Some(form) = style.to_summary_form() {
                    outcome
                        .intents
                        .push(UserIntent::SelectSummaryForm { form });
                }
            }
            VoiceDrawerAction::ToggleSamplePreview => {
                if self.voice_drawer_extras.is_previewing_sample {
                    self.voice_drawer_extras.is_previewing_sample = false;
                    outcome.intents.push(UserIntent::SkipPlayback);
                    outcome.host_transitions.push(HostTransition::TriggerShortcut {
                        shortcut: ShellShortcut::PlaybackSkip,
                    });
                } else {
                    self.voice_drawer_extras.is_previewing_sample = true;
                    outcome.intents.push(UserIntent::PreviewAnnouncementSample);
                }
            }
            VoiceDrawerAction::ResolveVoiceServiceError => {
                self.active_settings_panel = SettingsPanelId::Voices;
                outcome.intents.extend([
                    UserIntent::SelectSettingsPanel {
                        panel: SettingsPanelId::Voices,
                    },
                    UserIntent::OpenWindow {
                        window: ShellWindowId::Settings,
                    },
                ]);
                outcome.host_transitions.extend([
                    HostTransition::SelectSettingsPanel {
                        panel: SettingsPanelId::Voices,
                    },
                    HostTransition::OpenWindow {
                        window: ShellWindowId::Settings,
                    },
                ]);
            }
            VoiceDrawerAction::EditOpeningPrefix { prefix } => {
                self.voice_drawer_extras.opening_prefix_draft = prefix.clone();
                if let Some((drawer_state, _)) = &self.voice_drawer {
                    let spk = drawer_state.speaker.clone();
                    if let Some(fixture) = &mut self.lineup_preview {
                        if let Some(cand) =
                            fixture.candidates.iter_mut().find(|c| c.identity == spk)
                        {
                            let trimmed = prefix.trim();
                            cand.opening_prefix =
                                (!trimmed.is_empty()).then(|| trimmed.to_string());
                        }
                    }
                }
                let mode = if prefix.trim().is_empty() {
                    PrefixMode::PlatformProject
                } else {
                    PrefixMode::Custom
                };
                outcome.intents.push(UserIntent::SetPrefixMode {
                    mode,
                    custom_prefix: prefix,
                });
            }
            VoiceDrawerAction::ToggleIntroduceNewSession(enabled) => {
                self.voice_drawer_extras.introduce_new_session = enabled;
                self.voice_drawer_extras.introduce_overridden = true;
                outcome
                    .intents
                    .push(UserIntent::SetIntroducesSessions { enabled });
            }
            VoiceDrawerAction::ResetIntroduceDefault => {
                self.voice_drawer_extras.introduce_overridden = false;
                self.voice_drawer_extras.introduce_new_session =
                    self.settings_state.general.introduces_sessions;
            }
            VoiceDrawerAction::SelectAnnouncementRule(rule) => {
                self.voice_drawer_extras.announcement_rule = rule;
                if let Some((drawer_state, drawer_ctx)) = &mut self.voice_drawer {
                    if rule == AnnouncementRuleKind::All {
                        drawer_ctx
                            .overridden_fields
                            .remove(&OverriddenField::PromptRule);
                    } else {
                        drawer_ctx
                            .overridden_fields
                            .insert(OverriddenField::PromptRule);
                    }
                    let speaker = drawer_state.speaker.clone();
                    let muted = rule == AnnouncementRuleKind::Muted;
                    if let Some(fixture) = &mut self.lineup_preview {
                        if let Some(cand) = fixture
                            .candidates
                            .iter_mut()
                            .find(|c| c.identity == speaker)
                        {
                            cand.is_muted = muted;
                        }
                    }
                    if muted {
                        if !self
                            .settings_state
                            .general
                            .muted_projects
                            .iter()
                            .any(|e| e.identity == speaker)
                        {
                            self.settings_state
                                .general
                                .muted_projects
                                .push(MutedSpeakerEntry {
                                    identity: speaker.clone(),
                                    display_name: self
                                        .voice_drawer_extras
                                        .display_name_draft
                                        .clone(),
                                });
                        }
                    } else {
                        self.settings_state
                            .general
                            .muted_projects
                            .retain(|e| e.identity != speaker);
                    }
                    outcome
                        .intents
                        .push(UserIntent::SetSpeakerMuted { speaker, muted });
                }
            }
            VoiceDrawerAction::EditMilestoneKeywords { keywords } => {
                self.voice_drawer_extras.milestone_keywords = keywords;
            }
            VoiceDrawerAction::SelectReadingMode(mode) => {
                self.voice_drawer_extras.reading_mode = mode;
                self.voice_drawer_extras.content_style = match mode {
                    ReadingModeKind::Original => ContentStyleId::Original,
                    ReadingModeKind::Summary => ContentStyleId::Concise,
                };
                if let Some((_, drawer_ctx)) = &mut self.voice_drawer {
                    drawer_ctx
                        .overridden_fields
                        .insert(OverriddenField::ReadingMode);
                }
            }
            VoiceDrawerAction::SelectReadingLanguage(lang) => {
                self.voice_drawer_extras.reading_language = lang;
                if let Some((_, drawer_ctx)) = &mut self.voice_drawer {
                    let voice_is_zh = self.voice_drawer_extras.selected_voice_language
                        == VoiceLanguageTab::Chinese;
                    drawer_ctx.language_incompatible = matches!(
                        lang,
                        ReadingLanguageKind::Japanese | ReadingLanguageKind::Korean
                    ) && voice_is_zh;
                }
            }
            VoiceDrawerAction::ToggleSessionsOverflow => {
                self.voice_drawer_extras.sessions_overflow_expanded =
                    !self.voice_drawer_extras.sessions_overflow_expanded;
            }
            VoiceDrawerAction::ToggleAllowFallbackVoices(allow) => {
                self.voice_drawer_extras.allow_fallback_voices = allow;
            }
            VoiceDrawerAction::ToggleSpeakerPin(pinned) => {
                self.voice_drawer_extras.is_pinned = pinned;
                if let Some((drawer_state, _)) = &self.voice_drawer {
                    let speaker = drawer_state.speaker.clone();
                    if let Some(fixture) = &mut self.lineup_preview {
                        if let Some(cand) = fixture
                            .candidates
                            .iter_mut()
                            .find(|c| c.identity == speaker)
                        {
                            cand.is_pinned = pinned;
                        }
                    }
                    outcome
                        .intents
                        .push(UserIntent::PinSpeaker { speaker, pinned });
                }
            }
        }

        self.pending_intents.extend(outcome.intents.clone());
        outcome
    }
}

pub type VoiceDrawerActionCallback = Rc<dyn Fn(VoiceDrawerAction, &mut Window, &mut App)>;

#[derive(Clone, Default)]
pub struct VoiceDrawerWidgets {
    pub speaker_name_input: Option<Entity<InputState>>,
    pub voice_search_input: Option<Entity<InputState>>,
    pub delivery_cue_input: Option<Entity<InputState>>,
    pub prefix_input: Option<Entity<InputState>>,
    pub keywords_input: Option<Entity<InputState>>,
    pub rate_slider: Option<Entity<SliderState>>,
    pub volume_slider: Option<Entity<SliderState>>,
    pub rule_select: Option<Entity<SelectState<SearchableVec<SharedString>>>>,
    pub reading_mode_select: Option<Entity<SelectState<SearchableVec<SharedString>>>>,
    pub reading_language_select: Option<Entity<SelectState<SearchableVec<SharedString>>>>,
}

impl VoiceDrawerWidgets {
    pub fn new_with_subscriptions<V: 'static>(
        initial: Option<&VoiceDrawerSnapshot>,
        window: &mut Window,
        cx: &mut Context<V>,
        dispatch: impl Fn(&mut V, VoiceDrawerAction, &mut Window, &mut Context<V>) + Clone + 'static,
    ) -> (Self, Vec<Subscription>) {
        let initial_name = initial
            .map(|s| s.header.display_name_draft.clone())
            .unwrap_or_default();
        let speaker_name_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder("说话者名称");
            if !initial_name.is_empty() {
                st.set_value(initial_name, window, cx);
            }
            st
        });

        let initial_search = initial
            .and_then(|s| match &s.combo_rows[0].body {
                ComboRowBodySnapshot::Voice { picker, .. } => Some(picker.search_query.clone()),
                _ => None,
            })
            .unwrap_or_default();
        let voice_search_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder("搜索音色名称或标签…");
            if !initial_search.is_empty() {
                st.set_value(initial_search, window, cx);
            }
            st
        });

        let initial_cue = initial
            .and_then(|s| match &s.combo_rows[2].body {
                ComboRowBodySnapshot::Delivery { custom_cue, .. } => Some(custom_cue.clone()),
                _ => None,
            })
            .unwrap_or_default();
        let delivery_cue_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder("50 字内描述语气（例如：像深夜电台主持人）");
            if !initial_cue.is_empty() {
                st.set_value(initial_cue, window, cx);
            }
            st
        });

        let (initial_prefix, prefix_placeholder, initial_keywords) = initial
            .map(|s| {
                (
                    s.announcement.prefix_draft.clone(),
                    s.announcement.prefix_placeholder.clone(),
                    s.announcement.keywords_draft.clone(),
                )
            })
            .unwrap_or_else(|| {
                (
                    String::new(),
                    "例如：Codex 报告".to_string(),
                    "完成, 失败, 阻塞".to_string(),
                )
            });

        let prefix_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder(prefix_placeholder);
            if !initial_prefix.is_empty() {
                st.set_value(initial_prefix, window, cx);
            }
            st
        });

        let keywords_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder("逗号分隔，例如：完成, 失败, 阻塞");
            if !initial_keywords.is_empty() {
                st.set_value(initial_keywords, window, cx);
            }
            st
        });

        let initial_rate = initial.map(|s| s.rate_milli as f32).unwrap_or(500.0);
        let rate_slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(1000.0)
                .step(10.0)
                .default_value(initial_rate)
        });

        let initial_volume = initial.map(|s| s.volume_milli as f32).unwrap_or(800.0);
        let volume_slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(1000.0)
                .step(10.0)
                .default_value(initial_volume)
        });

        let rule_items: Vec<SharedString> = AnnouncementRuleKind::ALL
            .into_iter()
            .map(|r| SharedString::from(r.label()))
            .collect();
        let rule_idx = initial
            .and_then(|s| {
                AnnouncementRuleKind::ALL
                    .iter()
                    .position(|r| *r == s.announcement.rule)
            })
            .unwrap_or(0);
        let rule_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(rule_items),
                Some(IndexPath::default().row(rule_idx)),
                window,
                cx,
            )
        });

        let mode_items: Vec<SharedString> = ReadingModeKind::ALL
            .into_iter()
            .map(|m| SharedString::from(m.label()))
            .collect();
        let mode_idx = initial
            .and_then(|s| {
                ReadingModeKind::ALL
                    .iter()
                    .position(|m| *m == s.announcement.reading_mode)
            })
            .unwrap_or(0);
        let reading_mode_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(mode_items),
                Some(IndexPath::default().row(mode_idx)),
                window,
                cx,
            )
        });

        let lang_items: Vec<SharedString> = ReadingLanguageKind::ALL
            .into_iter()
            .map(|l| SharedString::from(l.label()))
            .collect();
        let lang_idx = initial
            .and_then(|s| {
                ReadingLanguageKind::ALL
                    .iter()
                    .position(|l| *l == s.announcement.reading_language)
            })
            .unwrap_or(0);
        let reading_language_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(lang_items),
                Some(IndexPath::default().row(lang_idx)),
                window,
                cx,
            )
        });

        let d_name = dispatch.clone();
        let sub_name = cx.subscribe_in(&speaker_name_input, window, move |this, state, ev, window, cx| {
            if matches!(
                ev,
                InputEvent::Change | InputEvent::Blur | InputEvent::PressEnter { .. }
            ) {
                let display_name = state.read(cx).value().to_string();
                d_name(
                    this,
                    VoiceDrawerAction::EditSpeakerName { display_name },
                    window,
                    cx,
                );
            }
        });

        let d_search = dispatch.clone();
        let sub_search =
            cx.subscribe_in(&voice_search_input, window, move |this, state, ev, window, cx| {
                if matches!(ev, InputEvent::Change) {
                    let query = state.read(cx).value().to_string();
                    d_search(
                        this,
                        VoiceDrawerAction::SetVoiceSearchQuery { query },
                        window,
                        cx,
                    );
                }
            });

        let d_cue = dispatch.clone();
        let sub_cue =
            cx.subscribe_in(&delivery_cue_input, window, move |this, state, ev, window, cx| {
                if matches!(ev, InputEvent::Change) {
                    let raw = state.read(cx).value().to_string();
                    let truncated = DeliveryPresetId::truncate_custom_cue(&raw);
                    if truncated != raw {
                        state.update(cx, |st, cx| {
                            st.set_value(truncated.clone(), window, cx);
                        });
                    }
                    d_cue(
                        this,
                        VoiceDrawerAction::EditCustomDeliveryCue { cue: truncated },
                        window,
                        cx,
                    );
                }
            });

        let d_prefix = dispatch.clone();
        let sub_prefix = cx.subscribe_in(&prefix_input, window, move |this, state, ev, window, cx| {
            if matches!(ev, InputEvent::Change) {
                let prefix = state.read(cx).value().to_string();
                d_prefix(
                    this,
                    VoiceDrawerAction::EditOpeningPrefix { prefix },
                    window,
                    cx,
                );
            }
        });

        let d_keywords = dispatch.clone();
        let sub_keywords =
            cx.subscribe_in(&keywords_input, window, move |this, state, ev, window, cx| {
                if matches!(ev, InputEvent::Change) {
                    let keywords = state.read(cx).value().to_string();
                    d_keywords(
                        this,
                        VoiceDrawerAction::EditMilestoneKeywords { keywords },
                        window,
                        cx,
                    );
                }
            });

        let d_rate = dispatch.clone();
        let sub_rate = cx.subscribe_in(&rate_slider, window, move |this, _, ev, window, cx| {
            match ev {
                SliderEvent::Change(val) | SliderEvent::Release(val) => {
                    let milli = val.start().round().clamp(0.0, 1000.0) as u16;
                    d_rate(
                        this,
                        VoiceDrawerAction::Core(DrawerInteraction::SetRateMilli(milli)),
                        window,
                        cx,
                    );
                }
            }
        });

        let d_vol = dispatch.clone();
        let sub_vol = cx.subscribe_in(&volume_slider, window, move |this, _, ev, window, cx| {
            match ev {
                SliderEvent::Change(val) | SliderEvent::Release(val) => {
                    let milli = val.start().round().clamp(0.0, 1000.0) as u16;
                    d_vol(
                        this,
                        VoiceDrawerAction::Core(DrawerInteraction::SetVolumeMilli(milli)),
                        window,
                        cx,
                    );
                }
            }
        });

        let d_rule = dispatch.clone();
        let sub_rule = cx.subscribe_in(&rule_select, window, move |this, _, ev, window, cx| {
            if let SelectEvent::Confirm(Some(val)) = ev {
                if let Some(kind) = AnnouncementRuleKind::from_label(val.as_ref()) {
                    d_rule(
                        this,
                        VoiceDrawerAction::SelectAnnouncementRule(kind),
                        window,
                        cx,
                    );
                }
            }
        });

        let d_mode = dispatch.clone();
        let sub_mode =
            cx.subscribe_in(&reading_mode_select, window, move |this, _, ev, window, cx| {
                if let SelectEvent::Confirm(Some(val)) = ev {
                    if let Some(mode) = ReadingModeKind::from_label(val.as_ref()) {
                        d_mode(
                            this,
                            VoiceDrawerAction::SelectReadingMode(mode),
                            window,
                            cx,
                        );
                    }
                }
            });

        let d_lang = dispatch;
        let sub_lang = cx.subscribe_in(
            &reading_language_select,
            window,
            move |this, _, ev, window, cx| {
                if let SelectEvent::Confirm(Some(val)) = ev {
                    if let Some(lang) = ReadingLanguageKind::from_label(val.as_ref()) {
                        d_lang(
                            this,
                            VoiceDrawerAction::SelectReadingLanguage(lang),
                            window,
                            cx,
                        );
                    }
                }
            },
        );

        (
            Self {
                speaker_name_input: Some(speaker_name_input),
                voice_search_input: Some(voice_search_input),
                delivery_cue_input: Some(delivery_cue_input),
                prefix_input: Some(prefix_input),
                keywords_input: Some(keywords_input),
                rate_slider: Some(rate_slider),
                volume_slider: Some(volume_slider),
                rule_select: Some(rule_select),
                reading_mode_select: Some(reading_mode_select),
                reading_language_select: Some(reading_language_select),
            },
            vec![
                sub_name,
                sub_search,
                sub_cue,
                sub_prefix,
                sub_keywords,
                sub_rate,
                sub_vol,
                sub_rule,
                sub_mode,
                sub_lang,
            ],
        )
    }

    pub fn sync_from_snapshot(
        &self,
        snapshot: &VoiceDrawerSnapshot,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(input) = &self.speaker_name_input {
            if input.read(cx).value().as_ref() != snapshot.header.display_name_draft {
                let v = snapshot.header.display_name_draft.clone();
                input.update(cx, |st, cx| st.set_value(v, window, cx));
            }
        }
        if let Some(input) = &self.voice_search_input {
            if let ComboRowBodySnapshot::Voice { picker, .. } = &snapshot.combo_rows[0].body {
                if input.read(cx).value().as_ref() != picker.search_query {
                    let v = picker.search_query.clone();
                    input.update(cx, |st, cx| st.set_value(v, window, cx));
                }
            }
        }
        if let Some(input) = &self.delivery_cue_input {
            if let ComboRowBodySnapshot::Delivery { custom_cue, .. } = &snapshot.combo_rows[2].body
            {
                if input.read(cx).value().as_ref() != custom_cue {
                    let v = custom_cue.clone();
                    input.update(cx, |st, cx| st.set_value(v, window, cx));
                }
            }
        }
        if let Some(input) = &self.prefix_input {
            if input.read(cx).value().as_ref() != snapshot.announcement.prefix_draft {
                let v = snapshot.announcement.prefix_draft.clone();
                input.update(cx, |st, cx| st.set_value(v, window, cx));
            }
        }
        if let Some(input) = &self.keywords_input {
            if input.read(cx).value().as_ref() != snapshot.announcement.keywords_draft {
                let v = snapshot.announcement.keywords_draft.clone();
                input.update(cx, |st, cx| st.set_value(v, window, cx));
            }
        }
        if let Some(slider) = &self.rate_slider {
            let target = snapshot.rate_milli as f32;
            if (slider.read(cx).value().start() - target).abs() > 0.5 {
                slider.update(cx, |st, cx| st.set_value(target, window, cx));
            }
        }
        if let Some(slider) = &self.volume_slider {
            let target = snapshot.volume_milli as f32;
            if (slider.read(cx).value().start() - target).abs() > 0.5 {
                slider.update(cx, |st, cx| st.set_value(target, window, cx));
            }
        }
        if let Some(sel) = &self.rule_select {
            let target = SharedString::from(snapshot.announcement.rule.label());
            if sel.read(cx).selected_value() != Some(&target) {
                sel.update(cx, |st, cx| st.set_selected_value(&target, window, cx));
            }
        }
        if let Some(sel) = &self.reading_mode_select {
            let target = SharedString::from(snapshot.announcement.reading_mode.label());
            if sel.read(cx).selected_value() != Some(&target) {
                sel.update(cx, |st, cx| st.set_selected_value(&target, window, cx));
            }
        }
        if let Some(sel) = &self.reading_language_select {
            let target = SharedString::from(snapshot.announcement.reading_language.label());
            if sel.read(cx).selected_value() != Some(&target) {
                sel.update(cx, |st, cx| st.set_selected_value(&target, window, cx));
            }
        }
    }
}

#[derive(IntoElement)]
pub struct LineupVoiceDrawerElement {
    snapshot: VoiceDrawerSnapshot,
    theme: Theme,
    reduce_motion: bool,
    widgets: VoiceDrawerWidgets,
    on_action: Option<VoiceDrawerActionCallback>,
}

impl LineupVoiceDrawerElement {
    pub fn new(snapshot: VoiceDrawerSnapshot) -> Self {
        Self {
            snapshot,
            theme: Theme::default(),
            reduce_motion: false,
            widgets: VoiceDrawerWidgets::default(),
            on_action: None,
        }
    }

    pub fn theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }

    pub fn reduce_motion(mut self, reduce_motion: bool) -> Self {
        self.reduce_motion = reduce_motion;
        self
    }

    pub fn widgets(mut self, widgets: VoiceDrawerWidgets) -> Self {
        self.widgets = widgets;
        self
    }

    pub fn on_action(mut self, callback: VoiceDrawerActionCallback) -> Self {
        self.on_action = Some(callback);
        self
    }

    pub fn with_action_callback(mut self, callback: Option<VoiceDrawerActionCallback>) -> Self {
        self.on_action = callback;
        self
    }

    fn render_source_badge_tag(badge: &crate::SourceBadge) -> Option<Tag> {
        let label = badge.label()?;
        match badge {
            crate::SourceBadge::Edited => Some(Tag::primary().small().child(label)),
            crate::SourceBadge::Preset(_)
            | crate::SourceBadge::Custom
            | crate::SourceBadge::Inherited => {
                Some(Tag::secondary().outline().small().child(label))
            }
        }
    }

    fn render_header(
        snapshot: &VoiceDrawerSnapshot,
        widgets: &VoiceDrawerWidgets,
        on_action: Option<VoiceDrawerActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        let mark = BrandMark::platform(&snapshot.header.platform_id);
        let cb_close = on_action.clone();
        let cb_tabs = on_action;
        let visible_tabs = snapshot.header.visible_tabs.clone();
        let draft_name = snapshot.header.display_name_draft.clone();

        let mut tab_bar = TabBar::new(drawer_ax_id::TABS)
            .segmented()
            .small()
            .selected_index(snapshot.header.selected_tab_index);
        for tab in &snapshot.header.visible_tabs {
            tab_bar = tab_bar.child(Tab::new().label(tab.title()));
        }
        tab_bar = tab_bar.on_click(move |&idx, window, cx| {
            if let Some(&tab) = visible_tabs.get(idx) {
                if let Some(cb) = &cb_tabs {
                    cb(
                        VoiceDrawerAction::Core(DrawerInteraction::SelectTab(tab)),
                        window,
                        cx,
                    );
                }
            }
        });

        v_flex()
            .w_full()
            .p(Space::md())
            .gap(Space::xs())
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(Space::xs())
                    .child(
                        h_flex()
                            .flex_1()
                            .items_center()
                            .gap(Space::xs())
                            .child(BrandTile::sidebar(mark))
                            .child(
                                div()
                                    .id(drawer_ax_id::NAME_INPUT)
                                    .flex_1()
                                    .map(|d| match &widgets.speaker_name_input {
                                        Some(entity) => d.child(
                                            Input::new(entity)
                                                .small()
                                                .cleanable(true)
                                                .accessibility_id(drawer_ax_id::NAME_INPUT)
                                                .aria_label("说话者名称"),
                                        ),
                                        None => d.child(
                                            div()
                                                .text_size(Font::HEADLINE.size())
                                                .font_weight(Font::HEADLINE.weight)
                                                .text_color(cx.theme().foreground)
                                                .child(draft_name),
                                        ),
                                    }),
                            ),
                    )
                    .child(
                        Button::new(drawer_ax_id::CLOSE_BUTTON)
                            .ghost()
                            .xsmall()
                            .label("完成")
                            .on_click(move |_, window, cx| {
                                if let Some(cb) = &cb_close {
                                    cb(VoiceDrawerAction::Close, window, cx);
                                }
                            }),
                    ),
            )
            .child(
                div()
                    .id(drawer_ax_id::SCOPE_LABEL)
                    .text_size(Font::META.size())
                    .text_color(cx.theme().muted_foreground)
                    .child(snapshot.header.scope_copy.clone()),
            )
            .child(tab_bar)
    }

    fn render_voice_picker(
        picker: &VoicePickerModel,
        widgets: &VoiceDrawerWidgets,
        on_action: Option<VoiceDrawerActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        let cb_disclosure = on_action.clone();
        let cb_lang = on_action.clone();
        let cb_tiles = on_action.clone();
        let cb_connect_callout = on_action.clone();
        let cb_clear_search = on_action.clone();
        let cb_cards = on_action;

        let lang_idx = VoiceLanguageTab::ALL
            .iter()
            .position(|l| *l == picker.selected_language)
            .unwrap_or(0);
        let mut lang_tabs = TabBar::new(drawer_ax_id::VOICE_LANGUAGE)
            .segmented()
            .xsmall()
            .selected_index(lang_idx);
        for lang in VoiceLanguageTab::ALL {
            lang_tabs = lang_tabs.child(Tab::new().label(lang.label()));
        }
        lang_tabs = lang_tabs.on_click(move |&idx, window, cx| {
            if let Some(&lang) = VoiceLanguageTab::ALL.get(idx) {
                if let Some(cb) = &cb_lang {
                    cb(VoiceDrawerAction::SelectVoiceLanguage(lang), window, cx);
                }
            }
        });

        let mut tile_strip = h_flex().w_full().flex_wrap().gap(Space::xxs());
        for tile in &picker.provider_tiles {
            let filter = tile.filter;
            let is_selected = tile.is_selected;
            let is_connected = tile.is_connected;
            let label = tile.label.clone();
            let count = tile.voice_count;
            let connect_ax_id = tile.connect_ax_id.clone();
            let backing_provider = filter.backing_provider();
            let cb_tile = cb_tiles.clone();
            let cb_conn = cb_tiles.clone();

            tile_strip = tile_strip.child(
                h_flex()
                    .id(SharedString::from(format!(
                        "inspector.providerTile.{}",
                        filter.slug()
                    )))
                    .px(Space::xs())
                    .py(px(3.0))
                    .rounded(Radius::sm())
                    .border_1()
                    .border_color(if is_selected {
                        cx.theme().accent
                    } else {
                        cx.theme().border
                    })
                    .bg(if is_selected {
                        cx.theme().background
                    } else {
                        cx.theme().secondary
                    })
                    .items_center()
                    .gap(px(4.0))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        if let Some(cb) = &cb_tile {
                            let next = if is_selected { None } else { Some(filter) };
                            cb(
                                VoiceDrawerAction::SelectVoiceProviderFilter(next),
                                window,
                                cx,
                            );
                        }
                    })
                    .when_some(backing_provider, |row, p| {
                        row.child(BrandTile::inline(BrandMark::provider(p.slug())))
                            .child(StatusDot::from_bool(is_connected))
                    })
                    .child(
                        div()
                            .text_size(Font::META.size())
                            .text_color(cx.theme().foreground)
                            .child(label),
                    )
                    .child(
                        div()
                            .text_size(Font::META.size())
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(cx.theme().muted_foreground)
                            .child(count.to_string()),
                    )
                    .when_some(
                        connect_ax_id.zip(backing_provider),
                        |row, (conn_id, provider)| {
                            row.child(
                                Button::new(SharedString::from(conn_id))
                                    .ghost()
                                    .xsmall()
                                    .label("连接…")
                                    .on_click(move |_, window, cx| {
                                        if let Some(cb) = &cb_conn {
                                            cb(
                                                VoiceDrawerAction::ConnectVoiceProvider(provider),
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                            )
                        },
                    ),
            );
        }

        let mut voice_cards = v_flex().w_full().gap(Space::xxs());
        for voice in &picker.filtered_voices {
            let vid_pick = voice.voice_id.clone();
            let vid_prev = voice.voice_id.clone();
            let vid_fav = voice.voice_id.clone();
            let card_ax_id = voice.card_ax_id.clone();
            let prev_ax_id = voice.preview_ax_id.clone();
            let fav_ax_id = voice.favorite_ax_id.clone();
            let is_selected = voice.is_selected;
            let is_favorite = voice.is_favorite;
            let is_previewing = voice.is_previewing;
            let cb_pick = cb_cards.clone();
            let cb_prev = cb_cards.clone();
            let cb_fav = cb_cards.clone();

            voice_cards = voice_cards.child(
                h_flex()
                    .id(SharedString::from(card_ax_id))
                    .w_full()
                    .p(Space::xs())
                    .rounded(Radius::sm())
                    .border_1()
                    .border_color(if is_selected {
                        cx.theme().accent
                    } else {
                        cx.theme().border
                    })
                    .bg(cx.theme().background)
                    .items_center()
                    .justify_between()
                    .gap(Space::xs())
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        if let Some(cb) = &cb_pick {
                            cb(
                                VoiceDrawerAction::Core(DrawerInteraction::PickCustomVoice {
                                    voice_id: vid_pick.clone(),
                                }),
                                window,
                                cx,
                            );
                        }
                    })
                    .child(
                        v_flex()
                            .flex_1()
                            .gap(px(1.0))
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap(Space::xs())
                                    .child(
                                        div()
                                            .text_size(Font::BODY.size())
                                            .font_weight(Font::HEADLINE.weight)
                                            .text_color(cx.theme().foreground)
                                            .child(voice.display_name.clone()),
                                    )
                                    .child(
                                        Tag::secondary()
                                            .outline()
                                            .small()
                                            .child(voice.provider_label.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(Font::META.size())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(voice.subtitle.clone()),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap(Space::xxs())
                            .child(
                                Button::new(SharedString::from(prev_ax_id))
                                    .ghost()
                                    .xsmall()
                                    .label(if is_previewing { "停止" } else { "试听" })
                                    .on_click(move |_, window, cx| {
                                        if let Some(cb) = &cb_prev {
                                            cb(
                                                VoiceDrawerAction::PreviewVoiceCandidate {
                                                    voice_id: vid_prev.clone(),
                                                },
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                            )
                            .child(
                                Button::new(SharedString::from(fav_ax_id))
                                    .ghost()
                                    .xsmall()
                                    .label(if is_favorite { "★" } else { "☆" })
                                    .on_click(move |_, window, cx| {
                                        if let Some(cb) = &cb_fav {
                                            cb(
                                                VoiceDrawerAction::ToggleFavoriteVoice {
                                                    voice_id: vid_fav.clone(),
                                                },
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                            ),
                    ),
            );
        }

        let search_query = picker.search_query.clone();
        let picker_content = v_flex()
            .w_full()
            .pt(Space::xs())
            .gap(Space::xs())
            .child(
                div()
                    .id(drawer_ax_id::VOICE_SEARCH)
                    .w_full()
                    .map(|d| match &widgets.voice_search_input {
                        Some(entity) => d.child(
                            Input::new(entity)
                                .small()
                                .cleanable(true)
                                .accessibility_id(drawer_ax_id::VOICE_SEARCH)
                                .aria_label("搜索音色"),
                        ),
                        None => d.child(
                            div()
                                .px(Space::sm())
                                .py(px(4.0))
                                .rounded(Radius::sm())
                                .border_1()
                                .border_color(cx.theme().border)
                                .bg(cx.theme().background)
                                .text_size(Font::META.size())
                                .text_color(if search_query.is_empty() {
                                    cx.theme().muted_foreground
                                } else {
                                    cx.theme().foreground
                                })
                                .child(if search_query.is_empty() {
                                    "搜索音色名称或标签…".to_string()
                                } else {
                                    search_query
                                }),
                        ),
                    }),
            )
            .child(lang_tabs)
            .child(tile_strip)
            .when_some(
                picker
                    .unconfigured_provider_notice
                    .clone()
                    .zip(picker.unconfigured_provider_connect_ax_id.clone())
                    .zip(picker.unconfigured_provider),
                |col, ((notice, conn_id), provider)| {
                    col.child(
                        h_flex()
                            .w_full()
                            .p(Space::xs())
                            .rounded(Radius::sm())
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().background)
                            .items_center()
                            .justify_between()
                            .gap(Space::xs())
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(Font::META.size())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(notice),
                            )
                            .child(
                                Button::new(SharedString::from(conn_id))
                                    .primary()
                                    .xsmall()
                                    .label("去连接服务商…")
                                    .on_click(move |_, window, cx| {
                                        if let Some(cb) = &cb_connect_callout {
                                            cb(
                                                VoiceDrawerAction::ConnectVoiceProvider(provider),
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                            ),
                    )
                },
            )
            .when(picker.is_empty_search_result, |col| {
                col.child(
                    h_flex()
                        .w_full()
                        .p(Space::xs())
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(Font::META.size())
                                .text_color(cx.theme().muted_foreground)
                                .child("未找到匹配的音色"),
                        )
                        .child(
                            Button::new(drawer_ax_id::RESET_VOICES)
                                .outline()
                                .xsmall()
                                .label("清除搜索")
                                .on_click(move |_, window, cx| {
                                    if let Some(cb) = &cb_clear_search {
                                        cb(VoiceDrawerAction::ClearVoiceSearchQuery, window, cx);
                                    }
                                }),
                        ),
                )
            })
            .child(voice_cards);

        Collapsible::new()
            .open(picker.is_open)
            .motion_id(drawer_ax_id::VOICE_DISCLOSURE)
            .w_full()
            .child(
                Button::new(drawer_ax_id::VOICE_DISCLOSURE)
                    .outline()
                    .xsmall()
                    .label(picker.disclosure_label.clone())
                    .on_click(move |_, window, cx| {
                        if let Some(cb) = &cb_disclosure {
                            cb(
                                VoiceDrawerAction::Core(DrawerInteraction::ToggleInnerVoicePicker),
                                window,
                                cx,
                            );
                        }
                    }),
            )
            .content(picker_content)
    }

    fn render_combo_row(
        row: &ComboRowSnapshot,
        widgets: &VoiceDrawerWidgets,
        on_action: Option<VoiceDrawerActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        let field = row.field;
        let cb_toggle = on_action.clone();
        let badge_tag = Self::render_source_badge_tag(&row.badge);

        let trigger = h_flex()
            .id(SharedString::from(row.toggle_ax_id.clone()))
            .w_full()
            .items_center()
            .justify_between()
            .gap(Space::xs())
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                if let Some(cb) = &cb_toggle {
                    cb(
                        VoiceDrawerAction::Core(DrawerInteraction::ToggleComboField(field)),
                        window,
                        cx,
                    );
                }
            })
            .child(
                v_flex()
                    .flex_1()
                    .gap(px(1.0))
                    .child(
                        div()
                            .text_size(Font::HEADLINE.size())
                            .font_weight(Font::HEADLINE.weight)
                            .text_color(cx.theme().foreground)
                            .child(row.title.clone()),
                    )
                    .child(
                        div()
                            .text_size(Font::META.size())
                            .text_color(cx.theme().muted_foreground)
                            .child(row.collapsed_summary.clone()),
                    ),
            )
            .when_some(badge_tag, |hdr, tag| hdr.child(tag));

        let body_element = match &row.body {
            ComboRowBodySnapshot::Voice {
                current_voice_summary,
                can_restore_default,
                picker,
            } => {
                let cb_follow = on_action.clone();
                v_flex()
                    .w_full()
                    .pt(Space::xs())
                    .gap(Space::xs())
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap(Space::xs())
                            .child(
                                div()
                                    .id(drawer_ax_id::CURRENT_VOICE)
                                    .text_size(Font::BODY.size())
                                    .text_color(cx.theme().foreground)
                                    .child(current_voice_summary.clone()),
                            )
                            .child(
                                Button::new(drawer_ax_id::FOLLOW_VOICE)
                                    .ghost()
                                    .xsmall()
                                    .disabled(!can_restore_default)
                                    .label("恢复默认")
                                    .on_click(move |_, window, cx| {
                                        if let Some(cb) = &cb_follow {
                                            cb(
                                                VoiceDrawerAction::Core(
                                                    DrawerInteraction::RestoreDefaultVoice,
                                                ),
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                            ),
                    )
                    .child(Self::render_voice_picker(picker, widgets, on_action, cx))
                    .into_any_element()
            }
            ComboRowBodySnapshot::Persona {
                selected_summary,
                chips,
                ..
            } => {
                let mut chip_row = h_flex()
                    .id(drawer_ax_id::STYLE_CHIPS)
                    .w_full()
                    .flex_wrap()
                    .gap(Space::xxs());
                for chip in chips {
                    let pid = chip.id.clone();
                    let ax_id = chip.ax_id.clone();
                    let label = chip.name.clone();
                    let is_selected = chip.is_selected;
                    let cb_chip = on_action.clone();
                    chip_row = chip_row.child(
                        div()
                            .id(SharedString::from(ax_id))
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                if let Some(cb) = &cb_chip {
                                    cb(VoiceDrawerAction::SelectPersona(pid.clone()), window, cx);
                                }
                            })
                            .child(if is_selected {
                                Tag::primary().small().child(label)
                            } else {
                                Tag::secondary().outline().small().child(label)
                            }),
                    );
                }
                v_flex()
                    .w_full()
                    .pt(Space::xs())
                    .gap(Space::xs())
                    .child(chip_row)
                    .child(
                        div()
                            .text_size(Font::META.size())
                            .text_color(cx.theme().muted_foreground)
                            .child(selected_summary.clone()),
                    )
                    .into_any_element()
            }
            ComboRowBodySnapshot::Delivery {
                selected_preset,
                selected_description,
                custom_cue,
                custom_cue_limit_label,
                comparing_preset,
                compare_current_label,
                chips,
                compare_chips,
                ..
            } => {
                let mut delivery_strip = h_flex()
                    .id(drawer_ax_id::DELIVERY_CHIPS)
                    .w_full()
                    .flex_wrap()
                    .gap(Space::xxs());
                for chip in chips {
                    let preset = chip.preset;
                    let ax_id = chip.chip_ax_id.clone();
                    let label = chip.label.clone();
                    let is_selected = chip.is_selected;
                    let cb_d = on_action.clone();
                    delivery_strip = delivery_strip.child(
                        div()
                            .id(SharedString::from(ax_id))
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                if let Some(cb) = &cb_d {
                                    cb(VoiceDrawerAction::SelectDeliveryPreset(preset), window, cx);
                                }
                            })
                            .child(if is_selected {
                                Tag::primary().small().child(label)
                            } else {
                                Tag::secondary().outline().small().child(label)
                            }),
                    );
                }

                let mut compare_strip = h_flex()
                    .id(drawer_ax_id::COMPARE_CHIPS)
                    .w_full()
                    .flex_wrap()
                    .gap(Space::xxs());
                for chip in compare_chips {
                    let preset = chip.preset;
                    let ax_id = chip.compare_ax_id.clone();
                    let label = chip.label.clone();
                    let is_comparing = chip.is_comparing;
                    let cb_c = on_action.clone();
                    compare_strip = compare_strip.child(
                        div()
                            .id(SharedString::from(ax_id))
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                if let Some(cb) = &cb_c {
                                    cb(
                                        VoiceDrawerAction::AuditionDeliveryCompare(preset),
                                        window,
                                        cx,
                                    );
                                }
                            })
                            .child(if is_comparing {
                                Tag::primary().small().child(format!("▶ {label}"))
                            } else {
                                Tag::secondary().outline().small().child(label)
                            }),
                    );
                }

                let cue_text = custom_cue.clone();
                let limit_label = custom_cue_limit_label.clone();
                let is_custom = *selected_preset == DeliveryPresetId::Custom;
                let has_comparing = comparing_preset.is_some();
                let cb_stop_cmp = on_action;

                v_flex()
                    .w_full()
                    .pt(Space::xs())
                    .gap(Space::xs())
                    .child(delivery_strip)
                    .child(
                        div()
                            .text_size(Font::META.size())
                            .text_color(cx.theme().muted_foreground)
                            .child(selected_description.clone()),
                    )
                    .when(is_custom, |col| {
                        col.child(
                            v_flex()
                                .w_full()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .id(drawer_ax_id::DELIVERY_CUE)
                                        .w_full()
                                        .map(|d| match &widgets.delivery_cue_input {
                                            Some(entity) => d.child(
                                                Input::new(entity)
                                                    .small()
                                                    .cleanable(true)
                                                    .accessibility_id(drawer_ax_id::DELIVERY_CUE)
                                                    .aria_label("自定义语气指令"),
                                            ),
                                            None => d.child(
                                                div()
                                                    .px(Space::sm())
                                                    .py(px(4.0))
                                                    .rounded(Radius::sm())
                                                    .border_1()
                                                    .border_color(cx.theme().border)
                                                    .text_size(Font::META.size())
                                                    .child(if cue_text.is_empty() {
                                                        "50 字内描述语气…".to_string()
                                                    } else {
                                                        cue_text
                                                    }),
                                            ),
                                        }),
                                )
                                .child(
                                    div()
                                        .id(drawer_ax_id::DELIVERY_LIMIT)
                                        .text_size(Font::META.size())
                                        .font_family(cx.theme().mono_font_family.clone())
                                        .text_color(cx.theme().muted_foreground)
                                        .child(limit_label),
                                ),
                        )
                    })
                    .child(
                        v_flex()
                            .w_full()
                            .p(Space::xs())
                            .gap(Space::xxs())
                            .rounded(Radius::sm())
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(cx.theme().border)
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .id(drawer_ax_id::COMPARE_CURRENT)
                                            .text_size(Font::META.size())
                                            .text_color(cx.theme().muted_foreground)
                                            .child(compare_current_label.clone()),
                                    )
                                    .when(has_comparing, |hdr| {
                                        hdr.child(
                                            Button::new("inspector.compare.stop")
                                                .ghost()
                                                .xsmall()
                                                .label("停止对比")
                                                .on_click(move |_, window, cx| {
                                                    if let Some(cb) = &cb_stop_cmp {
                                                        cb(
                                                            VoiceDrawerAction::StopComparisonAudition,
                                                            window,
                                                            cx,
                                                        );
                                                    }
                                                }),
                                        )
                                    }),
                            )
                            .child(compare_strip),
                    )
                    .into_any_element()
            }
            ComboRowBodySnapshot::Shape {
                style_note, chips, ..
            } => {
                let mut shape_strip = h_flex()
                    .id(drawer_ax_id::SHAPE_CHIPS)
                    .w_full()
                    .flex_wrap()
                    .gap(Space::xxs());
                for chip in chips {
                    let style = chip.style;
                    let ax_id = chip.ax_id.clone();
                    let label = chip.label.clone();
                    let is_selected = chip.is_selected;
                    let cb_s = on_action.clone();
                    shape_strip = shape_strip.child(
                        div()
                            .id(SharedString::from(ax_id))
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                if let Some(cb) = &cb_s {
                                    cb(VoiceDrawerAction::SelectContentStyle(style), window, cx);
                                }
                            })
                            .child(if is_selected {
                                Tag::primary().small().child(label)
                            } else {
                                Tag::secondary().outline().small().child(label)
                            }),
                    );
                }

                v_flex()
                    .w_full()
                    .pt(Space::xs())
                    .gap(Space::xs())
                    .child(shape_strip)
                    .child(
                        div()
                            .id(drawer_ax_id::STYLE_NOTE)
                            .text_size(Font::META.size())
                            .text_color(cx.theme().muted_foreground)
                            .child(style_note.clone()),
                    )
                    .into_any_element()
            }
        };

        div()
            .id(SharedString::from(row.row_ax_id.clone()))
            .w_full()
            .p(Space::sm())
            .rounded(Radius::base())
            .border_1()
            .border_color(if row.is_expanded {
                cx.theme().accent
            } else {
                cx.theme().border
            })
            .bg(cx.theme().secondary)
            .child(
                Collapsible::new()
                    .open(row.is_expanded)
                    .motion_id(SharedString::from(row.row_ax_id.clone()))
                    .w_full()
                    .child(trigger)
                    .content(body_element),
            )
    }

    fn render_voice_tab(
        snapshot: &VoiceDrawerSnapshot,
        widgets: &VoiceDrawerWidgets,
        on_action: Option<VoiceDrawerActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        let cb_reset_inheritance = on_action.clone();
        let cb_error = on_action.clone();
        let cb_presets = on_action.clone();
        let cb_sample = on_action.clone();

        let mut accordion_list = v_flex().w_full().gap(Space::xs());
        for row in &snapshot.combo_rows {
            accordion_list = accordion_list.child(Self::render_combo_row(
                row,
                widgets,
                on_action.clone(),
                cx,
            ));
        }

        let mut preset_grid = v_flex()
            .id(drawer_ax_id::PRESET_GRID)
            .w_full()
            .gap(Space::xs());
        for pair in snapshot.quick_presets.chunks(2) {
            let mut row_el = h_flex().w_full().gap(Space::xs());
            for card in pair {
                let preset = card.preset;
                let ax_id = card.ax_id.clone();
                let title = card.title.clone();
                let subtitle = card.subtitle.clone();
                let fill_label = card.fill_button_label.clone();
                let is_active = card.is_active;
                let active_badge = card.active_badge_label.clone();
                let cb_fill = cb_presets.clone();

                row_el = row_el.child(
                    v_flex()
                        .id(SharedString::from(ax_id.clone()))
                        .flex_1()
                        .p(Space::xs())
                        .gap(px(3.0))
                        .rounded(Radius::base())
                        .border_1()
                        .border_color(if is_active {
                            cx.theme().accent
                        } else {
                            cx.theme().border
                        })
                        .bg(cx.theme().secondary)
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .gap(Space::xxs())
                                .child(
                                    div()
                                        .text_size(Font::BODY.size())
                                        .font_weight(Font::HEADLINE.weight)
                                        .text_color(cx.theme().foreground)
                                        .child(title),
                                )
                                .child(if let Some(badge) = active_badge {
                                    Tag::primary().small().child(badge).into_any_element()
                                } else {
                                    Button::new(SharedString::from(format!("{ax_id}.fill")))
                                        .ghost()
                                        .xsmall()
                                        .label(fill_label)
                                        .on_click(move |_, window, cx| {
                                            if let Some(cb) = &cb_fill {
                                                cb(
                                                    VoiceDrawerAction::Core(
                                                        DrawerInteraction::SelectQuickPreset(
                                                            preset,
                                                        ),
                                                    ),
                                                    window,
                                                    cx,
                                                );
                                            }
                                        })
                                        .into_any_element()
                                }),
                        )
                        .child(
                            div()
                                .text_size(Font::META.size())
                                .text_color(cx.theme().muted_foreground)
                                .child(subtitle),
                        ),
                );
            }
            preset_grid = preset_grid.child(row_el);
        }

        let formatted_rate = snapshot.formatted_rate.clone();
        let formatted_volume = snapshot.formatted_volume.clone();

        v_flex()
            .w_full()
            .gap(Space::md())
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(Space::xs())
                    .child(
                        div()
                            .id(drawer_ax_id::COMBO_TITLE)
                            .text_size(Font::HEADLINE.size())
                            .font_weight(Font::HEADLINE.weight)
                            .text_color(cx.theme().foreground)
                            .child(snapshot.combo_section_title.clone()),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap(Space::xxs())
                            .child(
                                div()
                                    .id(drawer_ax_id::SETTING_SUMMARY)
                                    .text_size(Font::META.size())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(snapshot.setting_summary.clone()),
                            )
                            .child(
                                Button::new(drawer_ax_id::INHERITANCE_RESET)
                                    .ghost()
                                    .xsmall()
                                    .disabled(!snapshot.can_reset_inheritance)
                                    .label("跟随默认")
                                    .on_click(move |_, window, cx| {
                                        if let Some(cb) = &cb_reset_inheritance {
                                            cb(
                                                VoiceDrawerAction::Core(
                                                    DrawerInteraction::RestoreDefaultVoice,
                                                ),
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                            ),
                    ),
            )
            .child(accordion_list)
            .child(
                v_flex()
                    .w_full()
                    .gap(Space::xs())
                    .child(
                        h_flex()
                            .id(drawer_ax_id::RATE_SLIDER)
                            .w_full()
                            .items_center()
                            .gap(Space::sm())
                            .child(
                                div()
                                    .w(px(36.0))
                                    .text_size(Font::META.size())
                                    .text_color(cx.theme().muted_foreground)
                                    .child("语速"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .map(|d| match &widgets.rate_slider {
                                        Some(entity) => d.child(
                                            Slider::new(entity)
                                                .horizontal()
                                                .accessibility_label("语速"),
                                        ),
                                        None => d.child(
                                            div()
                                                .w_full()
                                                .h(px(6.0))
                                                .rounded(px(999.0))
                                                .bg(cx.theme().secondary),
                                        ),
                                    }),
                            )
                            .child(
                                div()
                                    .w(px(44.0))
                                    .text_size(Font::MONO.size())
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_color(cx.theme().foreground)
                                    .child(formatted_rate),
                            ),
                    )
                    .child(
                        h_flex()
                            .id(drawer_ax_id::VOLUME_SLIDER)
                            .w_full()
                            .items_center()
                            .gap(Space::sm())
                            .child(
                                div()
                                    .w(px(36.0))
                                    .text_size(Font::META.size())
                                    .text_color(cx.theme().muted_foreground)
                                    .child("音量"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .map(|d| match &widgets.volume_slider {
                                        Some(entity) => d.child(
                                            Slider::new(entity)
                                                .horizontal()
                                                .accessibility_label("音量"),
                                        ),
                                        None => d.child(
                                            div()
                                                .w_full()
                                                .h(px(6.0))
                                                .rounded(px(999.0))
                                                .bg(cx.theme().secondary),
                                        ),
                                    }),
                            )
                            .child(
                                div()
                                    .w(px(44.0))
                                    .text_size(Font::MONO.size())
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_color(cx.theme().foreground)
                                    .child(formatted_volume),
                            ),
                    ),
            )
            .when_some(snapshot.voice_service_error.clone(), |col, err_msg| {
                col.child(
                    h_flex()
                        .w_full()
                        .p(Space::xs())
                        .rounded(Radius::sm())
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().secondary)
                        .items_center()
                        .justify_between()
                        .gap(Space::xs())
                        .child(
                            div()
                                .flex_1()
                                .text_size(Font::META.size())
                                .text_color(cx.theme().foreground)
                                .child(err_msg),
                        )
                        .child(
                            Button::new(drawer_ax_id::RESOLVE_ERROR)
                                .outline()
                                .xsmall()
                                .label("处理语音服务问题…")
                                .on_click(move |_, window, cx| {
                                    if let Some(cb) = &cb_error {
                                        cb(VoiceDrawerAction::ResolveVoiceServiceError, window, cx);
                                    }
                                }),
                        ),
                )
            })
            .child(Separator::horizontal())
            .child(
                v_flex()
                    .w_full()
                    .gap(Space::xs())
                    .child(
                        div()
                            .text_size(Font::HEADLINE.size())
                            .font_weight(Font::HEADLINE.weight)
                            .text_color(cx.theme().foreground)
                            .child("快捷预设"),
                    )
                    .child(preset_grid),
            )
            .child(Separator::horizontal())
            .child(
                v_flex()
                    .id(drawer_ax_id::SAMPLE_SECTION)
                    .w_full()
                    .p(Space::sm())
                    .gap(Space::xs())
                    .rounded(Radius::base())
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary)
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(Font::HEADLINE.size())
                                    .font_weight(Font::HEADLINE.weight)
                                    .text_color(cx.theme().foreground)
                                    .child("试听与示例"),
                            )
                            .child(
                                div()
                                    .id(drawer_ax_id::SAMPLE_COUNT)
                                    .text_size(Font::META.size())
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(snapshot.combo_sample.count_label.clone()),
                            ),
                    )
                    .child(
                        div()
                            .id(drawer_ax_id::SAMPLE_TEXT)
                            .text_size(Font::BODY.size())
                            .text_color(cx.theme().foreground)
                            .child(snapshot.combo_sample.sample_text.clone()),
                    )
                    .when(!snapshot.combo_sample.instruction_line.is_empty(), |col| {
                        col.child(
                            div()
                                .id(drawer_ax_id::SAMPLE_INSTRUCTION)
                                .text_size(Font::META.size())
                                .text_color(cx.theme().muted_foreground)
                                .child(snapshot.combo_sample.instruction_line.clone()),
                        )
                    })
                    .child(
                        h_flex()
                            .w_full()
                            .justify_end()
                            .child(
                                Button::new(drawer_ax_id::PREVIEW_BUTTON)
                                    .primary()
                                    .small()
                                    .label(snapshot.combo_sample.preview_button_label.clone())
                                    .on_click(move |_, window, cx| {
                                        if let Some(cb) = &cb_sample {
                                            cb(VoiceDrawerAction::ToggleSamplePreview, window, cx);
                                        }
                                    }),
                            ),
                    ),
            )
    }

    fn render_announcement_tab(
        snapshot: &VoiceDrawerSnapshot,
        widgets: &VoiceDrawerWidgets,
        on_action: Option<VoiceDrawerActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        let ann = &snapshot.announcement;
        let cb_intro_switch = on_action.clone();
        let cb_intro_reset = on_action;
        let prefix_draft = ann.prefix_draft.clone();
        let prefix_placeholder = ann.prefix_placeholder.clone();
        let keywords_draft = ann.keywords_draft.clone();
        let keywords_enabled = ann.keywords_enabled;

        v_flex()
            .w_full()
            .gap(Space::md())
            .child(
                v_flex()
                    .w_full()
                    .gap(Space::xs())
                    .child(
                        div()
                            .text_size(Font::HEADLINE.size())
                            .font_weight(Font::HEADLINE.weight)
                            .text_color(cx.theme().foreground)
                            .child("开场白"),
                    )
                    .child(
                        div()
                            .id(drawer_ax_id::PREFIX_INPUT)
                            .w_full()
                            .map(|d| match &widgets.prefix_input {
                                Some(entity) => d.child(
                                    Input::new(entity)
                                        .small()
                                        .cleanable(true)
                                        .accessibility_id(drawer_ax_id::PREFIX_INPUT)
                                        .aria_label("开场白前缀"),
                                ),
                                None => d.child(
                                    div()
                                        .px(Space::sm())
                                        .py(px(4.0))
                                        .rounded(Radius::sm())
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .text_size(Font::META.size())
                                        .child(if prefix_draft.is_empty() {
                                            prefix_placeholder
                                        } else {
                                            prefix_draft
                                        }),
                                ),
                            }),
                    )
                    .child(
                        div()
                            .text_size(Font::META.size())
                            .text_color(cx.theme().muted_foreground)
                            .child(ann.prefix_footnote.clone()),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap(Space::xs())
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap(Space::xs())
                                    .child(
                                        Switch::new(drawer_ax_id::INTRODUCE_SWITCH)
                                            .small()
                                            .checked(ann.introduce_new_session)
                                            .accessibility_label("新会话自我介绍")
                                            .on_click(move |&checked, window, cx| {
                                                if let Some(cb) = &cb_intro_switch {
                                                    cb(
                                                        VoiceDrawerAction::ToggleIntroduceNewSession(
                                                            checked,
                                                        ),
                                                        window,
                                                        cx,
                                                    );
                                                }
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(Font::BODY.size())
                                            .text_color(cx.theme().foreground)
                                            .child("新会话自我介绍"),
                                    )
                                    .child(
                                        Tag::secondary()
                                            .outline()
                                            .small()
                                            .child(ann.introduce_value_label.clone()),
                                    ),
                            )
                            .child(
                                Button::new(drawer_ax_id::INTRODUCE_FOLLOW)
                                    .ghost()
                                    .xsmall()
                                    .disabled(!ann.introduce_overridden)
                                    .label("恢复默认")
                                    .on_click(move |_, window, cx| {
                                        if let Some(cb) = &cb_intro_reset {
                                            cb(
                                                VoiceDrawerAction::ResetIntroduceDefault,
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                            ),
                    ),
            )
            .child(Separator::horizontal())
            .child(
                v_flex()
                    .w_full()
                    .gap(Space::xs())
                    .child(
                        div()
                            .text_size(Font::HEADLINE.size())
                            .font_weight(Font::HEADLINE.weight)
                            .text_color(cx.theme().foreground)
                            .child("播报时机"),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap(Space::sm())
                            .child(
                                div()
                                    .text_size(Font::BODY.size())
                                    .text_color(cx.theme().foreground)
                                    .child("提示规则"),
                            )
                            .child(
                                div()
                                    .id(drawer_ax_id::RULE_SELECT)
                                    .w(px(180.0))
                                    .map(|d| match &widgets.rule_select {
                                        Some(entity) => d.child(
                                            Select::new(entity)
                                                .id(drawer_ax_id::RULE_SELECT)
                                                .small()
                                                .accessibility_label("提示规则"),
                                        ),
                                        None => d.child(
                                            Tag::secondary()
                                                .outline()
                                                .small()
                                                .child(ann.rule.label()),
                                        ),
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id(drawer_ax_id::KEYWORDS_INPUT)
                            .w_full()
                            .map(|d| match &widgets.keywords_input {
                                Some(entity) => d.child(
                                    Input::new(entity)
                                        .small()
                                        .disabled(!keywords_enabled)
                                        .accessibility_id(drawer_ax_id::KEYWORDS_INPUT)
                                        .aria_label("关键节点词"),
                                ),
                                None => d.child(
                                    div()
                                        .px(Space::sm())
                                        .py(px(4.0))
                                        .rounded(Radius::sm())
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .text_size(Font::META.size())
                                        .text_color(cx.theme().muted_foreground)
                                        .child(keywords_draft),
                                ),
                            }),
                    ),
            )
            .child(Separator::horizontal())
            .child(
                v_flex()
                    .w_full()
                    .gap(Space::xs())
                    .child(
                        div()
                            .text_size(Font::HEADLINE.size())
                            .font_weight(Font::HEADLINE.weight)
                            .text_color(cx.theme().foreground)
                            .child("播报方式"),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap(Space::sm())
                            .child(
                                div()
                                    .text_size(Font::BODY.size())
                                    .text_color(cx.theme().foreground)
                                    .child("内容"),
                            )
                            .child(
                                div()
                                    .id(drawer_ax_id::READING_MODE_SELECT)
                                    .w(px(180.0))
                                    .map(|d| match &widgets.reading_mode_select {
                                        Some(entity) => d.child(
                                            Select::new(entity)
                                                .id(drawer_ax_id::READING_MODE_SELECT)
                                                .small()
                                                .accessibility_label("播报内容"),
                                        ),
                                        None => d.child(
                                            Tag::secondary()
                                                .outline()
                                                .small()
                                                .child(ann.reading_mode.label()),
                                        ),
                                    }),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap(Space::sm())
                            .child(
                                div()
                                    .text_size(Font::BODY.size())
                                    .text_color(cx.theme().foreground)
                                    .child("语言"),
                            )
                            .child(
                                div()
                                    .id(drawer_ax_id::READING_LANGUAGE_SELECT)
                                    .w(px(180.0))
                                    .map(|d| match &widgets.reading_language_select {
                                        Some(entity) => d.child(
                                            Select::new(entity)
                                                .id(drawer_ax_id::READING_LANGUAGE_SELECT)
                                                .small()
                                                .accessibility_label("播报语言"),
                                        ),
                                        None => d.child(
                                            Tag::secondary()
                                                .outline()
                                                .small()
                                                .child(ann.reading_language.label()),
                                        ),
                                    }),
                            ),
                    )
                    .when_some(ann.language_warning.clone(), |col, warning| {
                        col.child(
                            div()
                                .id(drawer_ax_id::LANGUAGE_WARNING)
                                .w_full()
                                .p(Space::xs())
                                .rounded(Radius::sm())
                                .border_1()
                                .border_color(cx.theme().border)
                                .bg(cx.theme().secondary)
                                .text_size(Font::META.size())
                                .text_color(cx.theme().foreground)
                                .child(warning),
                        )
                    }),
            )
    }

    fn render_session_entry_row(entry: &DrawerSessionEntry, cx: &App) -> impl IntoElement {
        h_flex()
            .id(SharedString::from(format!(
                "inspector.session.{}",
                entry.session_id
            )))
            .w_full()
            .px(Space::xs())
            .py(px(4.0))
            .rounded(Radius::sm())
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary)
            .items_center()
            .justify_between()
            .gap(Space::xs())
            .child(
                h_flex()
                    .items_center()
                    .gap(Space::xs())
                    .child(StatusDot::from_bool(entry.is_active))
                    .child(
                        div()
                            .text_size(Font::BODY.size())
                            .text_color(cx.theme().foreground)
                            .child(entry.title.clone()),
                    ),
            )
            .child(
                div()
                    .text_size(Font::META.size())
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(cx.theme().muted_foreground)
                    .child(entry.relative_time.clone()),
            )
    }

    fn render_sessions_tab(
        snapshot: &VoiceDrawerSnapshot,
        on_action: Option<VoiceDrawerActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        let sess = &snapshot.sessions;
        let cb_overflow = on_action;

        let mut inline_list = v_flex().w_full().gap(Space::xxs());
        for entry in &sess.inline_sessions {
            inline_list = inline_list.child(Self::render_session_entry_row(entry, cx));
        }

        let mut overflow_list = v_flex().w_full().pt(Space::xxs()).gap(Space::xxs());
        for entry in &sess.overflow_sessions {
            overflow_list = overflow_list.child(Self::render_session_entry_row(entry, cx));
        }

        v_flex()
            .w_full()
            .gap(Space::sm())
            .child(
                div()
                    .text_size(Font::HEADLINE.size())
                    .font_weight(Font::HEADLINE.weight)
                    .text_color(cx.theme().foreground)
                    .child(sess.section_title.clone()),
            )
            .child(
                div()
                    .text_size(Font::META.size())
                    .text_color(cx.theme().muted_foreground)
                    .child(sess.description_copy.clone()),
            )
            .child(inline_list)
            .when_some(sess.overflow_disclosure_label.clone(), |col, label| {
                col.child(
                    Collapsible::new()
                        .open(sess.is_overflow_expanded)
                        .motion_id(drawer_ax_id::SESSIONS_DISCLOSURE)
                        .w_full()
                        .child(
                            Button::new(drawer_ax_id::SESSIONS_DISCLOSURE)
                                .ghost()
                                .xsmall()
                                .label(label)
                                .on_click(move |_, window, cx| {
                                    if let Some(cb) = &cb_overflow {
                                        cb(VoiceDrawerAction::ToggleSessionsOverflow, window, cx);
                                    }
                                }),
                        )
                        .content(overflow_list),
                )
            })
    }

    fn render_advanced_tab(
        snapshot: &VoiceDrawerSnapshot,
        on_action: Option<VoiceDrawerActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        let adv = &snapshot.advanced;
        let cb_fallback = on_action.clone();
        let cb_pin = on_action;

        v_flex()
            .id(drawer_ax_id::ADVANCED_SECTION)
            .w_full()
            .gap(Space::md())
            .child(
                v_flex()
                    .w_full()
                    .gap(px(4.0))
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(Font::BODY.size())
                                    .font_weight(Font::HEADLINE.weight)
                                    .text_color(cx.theme().foreground)
                                    .child("允许备用声音"),
                            )
                            .child(
                                Switch::new(drawer_ax_id::FALLBACK_SWITCH)
                                    .small()
                                    .checked(adv.allow_fallback_voices)
                                    .accessibility_label("允许备用声音")
                                    .on_click(move |&checked, window, cx| {
                                        if let Some(cb) = &cb_fallback {
                                            cb(
                                                VoiceDrawerAction::ToggleAllowFallbackVoices(
                                                    checked,
                                                ),
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id(drawer_ax_id::FALLBACK_HELP)
                            .text_size(Font::META.size())
                            .text_color(cx.theme().muted_foreground)
                            .child(adv.fallback_help_copy.clone()),
                    ),
            )
            .child(Separator::horizontal())
            .child(
                v_flex()
                    .w_full()
                    .gap(px(4.0))
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(Font::BODY.size())
                                    .font_weight(Font::HEADLINE.weight)
                                    .text_color(cx.theme().foreground)
                                    .child("钉住说话者"),
                            )
                            .child(
                                Switch::new(drawer_ax_id::PIN_SWITCH)
                                    .small()
                                    .checked(adv.is_pinned)
                                    .accessibility_label("钉住说话者")
                                    .on_click(move |&checked, window, cx| {
                                        if let Some(cb) = &cb_pin {
                                            cb(
                                                VoiceDrawerAction::ToggleSpeakerPin(checked),
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id(drawer_ax_id::PIN_HELP)
                            .text_size(Font::META.size())
                            .text_color(cx.theme().muted_foreground)
                            .child(adv.pin_help_copy.clone()),
                    ),
            )
            .child(Separator::horizontal())
            .child(
                v_flex()
                    .w_full()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(Font::META.size())
                            .text_color(cx.theme().muted_foreground)
                            .child("身份标识（只读）"),
                    )
                    .child(
                        div()
                            .id(drawer_ax_id::RAW_IDENTITY)
                            .w_full()
                            .px(Space::xs())
                            .py(px(4.0))
                            .rounded(Radius::sm())
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().secondary)
                            .text_size(Font::META.size())
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(cx.theme().foreground)
                            .child(adv.raw_identity_token.clone()),
                    ),
            )
    }
}

impl RenderOnce for LineupVoiceDrawerElement {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mode = AppearanceMode::from_window_appearance(window.appearance());
        Theme::apply(mode, cx);

        let header = Self::render_header(
            &self.snapshot,
            &self.widgets,
            self.on_action.clone(),
            cx,
        );
        let tab_body = match self.snapshot.header.selected_tab {
            VoiceDrawerTab::Voice => Self::render_voice_tab(
                &self.snapshot,
                &self.widgets,
                self.on_action.clone(),
                cx,
            )
            .into_any_element(),
            VoiceDrawerTab::Announcement => Self::render_announcement_tab(
                &self.snapshot,
                &self.widgets,
                self.on_action.clone(),
                cx,
            )
            .into_any_element(),
            VoiceDrawerTab::Sessions => {
                Self::render_sessions_tab(&self.snapshot, self.on_action.clone(), cx)
                    .into_any_element()
            }
            VoiceDrawerTab::Advanced => {
                Self::render_advanced_tab(&self.snapshot, self.on_action.clone(), cx)
                    .into_any_element()
            }
        };

        v_flex()
            .id("inspector.drawer")
            .w(px(Size::INSPECTOR_IDEAL))
            .min_w(px(Size::INSPECTOR_MIN))
            .max_w(px(Size::INSPECTOR_MAX))
            .h_full()
            .bg(cx.theme().background)
            .border_l_1()
            .border_color(cx.theme().border)
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .p(Space::md())
                    .child(tab_body),
            )
    }
}

pub struct LineupVoiceDrawerView {
    pub snapshot: VoiceDrawerSnapshot,
    pub theme: Theme,
    pub reduce_motion: bool,
    focus_handle: FocusHandle,
    widgets: VoiceDrawerWidgets,
    on_action: Option<VoiceDrawerActionCallback>,
    _subscriptions: Vec<Subscription>,
}

impl LineupVoiceDrawerView {
    pub const KEY_CONTEXT: &'static str = "SonoriVoiceDrawer";

    pub fn new(
        snapshot: VoiceDrawerSnapshot,
        on_action: Option<VoiceDrawerActionCallback>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let (widgets, subscriptions) = VoiceDrawerWidgets::new_with_subscriptions(
            Some(&snapshot),
            window,
            cx,
            |this, action, window, cx| {
                this.dispatch(action, window, cx);
            },
        );

        Self {
            snapshot,
            theme: Theme::default(),
            reduce_motion: false,
            focus_handle,
            widgets,
            on_action,
            _subscriptions: subscriptions,
        }
    }

    pub fn update_snapshot(
        &mut self,
        snapshot: VoiceDrawerSnapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.widgets.sync_from_snapshot(&snapshot, window, cx);
        self.snapshot = snapshot;
        cx.notify();
    }

    pub fn widgets(&self) -> &VoiceDrawerWidgets {
        &self.widgets
    }

    fn dispatch(&mut self, action: VoiceDrawerAction, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(cb) = &self.on_action {
            let cb = cb.clone();
            cb(action, window, cx);
        }
        cx.notify();
    }
}

impl Focusable for LineupVoiceDrawerView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for LineupVoiceDrawerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = AppearanceMode::from_window_appearance(window.appearance());
        Theme::apply(mode, cx);

        let view_entity = cx.entity().clone();
        let callback: VoiceDrawerActionCallback = Rc::new(move |action, window, cx| {
            view_entity.update(cx, |this, cx| {
                this.dispatch(action, window, cx);
            });
        });

        div()
            .key_context(Self::KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .size_full()
            .child(
                LineupVoiceDrawerElement::new(self.snapshot.clone())
                    .theme(self.theme)
                    .reduce_motion(self.reduce_motion)
                    .widgets(self.widgets.clone())
                    .on_action(callback),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LineupWallAction, LineupWallSnapshot, PanelStatusInput};
    use sonori_contract::{PlaybackPhase, QuietMode};

    fn idle_status() -> PanelStatusInput {
        PanelStatusInput {
            reading: false,
            phase: PlaybackPhase::Idle,
            playing_voice_label: None,
            failure_message: None,
            failure_report_id: None,
            is_paused: false,
            pending: 0,
            quiet: QuietMode::Off,
            quiet_until_hour: None,
            now_secs: 1_700_000_000,
        }
    }

    fn seeded_shell_with_speaker(speaker: SpeakerIdentity) -> UiShellProjection {
        let mut shell = UiShellProjection {
            lineup_preview: Some(crate::LineupPreviewFixture::seed()),
            ..UiShellProjection::default()
        };
        shell.apply_lineup_wall_action(LineupWallAction::SelectSpeakerRow { speaker });
        shell
    }

    #[test]
    fn four_tabs_for_project_and_platform_vs_three_tabs_for_individual_session() {
        let project_spk = SpeakerIdentity {
            source: "codex".to_string(),
            session_id: "project:/fixture/sonori".to_string(),
        };
        let mut shell = seeded_shell_with_speaker(project_spk);
        let snap = LineupWallSnapshot::project_from_shell(&shell, &idle_status());
        let inspector = snap.inspector.as_ref().expect("inspector open");
        assert_eq!(
            inspector.snapshot.header.visible_tabs,
            vec![
                VoiceDrawerTab::Voice,
                VoiceDrawerTab::Announcement,
                VoiceDrawerTab::Sessions,
                VoiceDrawerTab::Advanced,
            ]
        );
        assert!(inspector.snapshot.sessions.is_visible);

        for (idx, tab) in [
            VoiceDrawerTab::Announcement,
            VoiceDrawerTab::Sessions,
            VoiceDrawerTab::Advanced,
            VoiceDrawerTab::Voice,
        ]
        .into_iter()
        .enumerate()
        {
            shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
                VoiceDrawerAction::Core(DrawerInteraction::SelectTab(tab)),
            ));
            let next_snap = LineupWallSnapshot::project_from_shell(&shell, &idle_status());
            let next_insp = next_snap.inspector.as_ref().unwrap();
            assert_eq!(
                next_insp.snapshot.header.selected_tab, tab,
                "tab step {idx} failed"
            );
        }

        let session_spk = SpeakerIdentity {
            source: "claude-code".to_string(),
            session_id: "sess-individual-42".to_string(),
        };
        let mut session_shell = seeded_shell_with_speaker(session_spk);
        let session_snap = LineupWallSnapshot::project_from_shell(&session_shell, &idle_status());
        let session_insp = session_snap.inspector.as_ref().unwrap();
        assert_eq!(
            session_insp.snapshot.header.visible_tabs,
            vec![
                VoiceDrawerTab::Voice,
                VoiceDrawerTab::Announcement,
                VoiceDrawerTab::Advanced,
            ]
        );
        assert!(!session_insp.snapshot.sessions.is_visible);

        session_shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::Core(DrawerInteraction::SelectTab(VoiceDrawerTab::Sessions)),
        ));
        let unchanged = LineupWallSnapshot::project_from_shell(&session_shell, &idle_status());
        assert_eq!(
            unchanged.inspector.unwrap().snapshot.header.selected_tab,
            VoiceDrawerTab::Voice
        );
    }

    #[test]
    fn mutually_exclusive_accordion_and_inner_voice_picker_371_invariants() {
        let project_spk = SpeakerIdentity {
            source: "codex".to_string(),
            session_id: "project:/fixture/sonori".to_string(),
        };
        let mut shell = seeded_shell_with_speaker(project_spk);

        let initial = LineupWallSnapshot::project_from_shell(&shell, &idle_status())
            .inspector
            .unwrap()
            .snapshot;
        assert!(initial.combo_rows[0].is_expanded);
        assert!(!initial.combo_rows[1].is_expanded);
        assert!(!initial.combo_rows[2].is_expanded);
        assert!(!initial.combo_rows[3].is_expanded);

        for (expected_idx, field) in [
            (1, ComboField::Persona),
            (2, ComboField::Delivery),
            (3, ComboField::Shape),
            (0, ComboField::Voice),
        ] {
            shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
                VoiceDrawerAction::Core(DrawerInteraction::ToggleComboField(field)),
            ));
            let snap = LineupWallSnapshot::project_from_shell(&shell, &idle_status())
                .inspector
                .unwrap()
                .snapshot;
            let expanded_count = snap.combo_rows.iter().filter(|r| r.is_expanded).count();
            assert_eq!(
                expanded_count, 1,
                "at most one comboRow may be expanded at a time"
            );
            assert!(snap.combo_rows[expected_idx].is_expanded);
        }

        shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::Core(DrawerInteraction::ToggleInnerVoicePicker),
        ));
        let after_inner_toggle = LineupWallSnapshot::project_from_shell(&shell, &idle_status())
            .inspector
            .unwrap()
            .snapshot;
        assert!(
            after_inner_toggle.combo_rows[0].is_expanded,
            "#371: outer ComboField::Voice must stay expanded when inner VoicePicker collapses"
        );
        if let ComboRowBodySnapshot::Voice { picker, .. } = &after_inner_toggle.combo_rows[0].body {
            assert!(!picker.is_open);
            assert_eq!(picker.disclosure_label, "更换音色…");
        } else {
            panic!("expected Voice body");
        }

        shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::Core(DrawerInteraction::ToggleInnerVoicePicker),
        ));
        shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::SetVoiceSearchQuery {
                query: "no-such-voice-999".to_string(),
            },
        ));
        let empty_search = LineupWallSnapshot::project_from_shell(&shell, &idle_status())
            .inspector
            .unwrap()
            .snapshot;
        if let ComboRowBodySnapshot::Voice { picker, .. } = &empty_search.combo_rows[0].body {
            assert!(picker.is_empty_search_result);
            assert!(picker.filtered_voices.is_empty());
        } else {
            panic!("expected Voice body");
        }

        shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::ClearVoiceSearchQuery,
        ));
        shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::SelectVoiceProviderFilter(Some(VoiceProviderFilter::Provider(
                VoiceProvider::Qwen,
            ))),
        ));
        let unconn_qwen = LineupWallSnapshot::project_from_shell(&shell, &idle_status())
            .inspector
            .unwrap()
            .snapshot;
        if let ComboRowBodySnapshot::Voice { picker, .. } = &unconn_qwen.combo_rows[0].body {
            assert!(picker.unconfigured_provider_notice.is_some());
            assert_eq!(
                picker.unconfigured_provider_connect_ax_id.as_deref(),
                Some("inspector.connect.qwen")
            );
        } else {
            panic!("expected Voice body");
        }
    }

    #[test]
    fn quick_presets_source_badges_and_monospaced_rate_volume_sliders() {
        let project_spk = SpeakerIdentity {
            source: "codex".to_string(),
            session_id: "project:/fixture/sonori".to_string(),
        };
        let mut shell = seeded_shell_with_speaker(project_spk.clone());

        shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::Core(DrawerInteraction::SelectQuickPreset(QuickPresetId::Sajiao)),
        ));
        let sajiao_snap = LineupWallSnapshot::project_from_shell(&shell, &idle_status())
            .inspector
            .unwrap()
            .snapshot;
        assert_eq!(sajiao_snap.combo_section_title, "当前组合（来自 撒娇少女）");
        for row in &sajiao_snap.combo_rows {
            assert_eq!(row.badge_label.as_deref(), Some("来自撒娇少女"));
        }
        assert!(sajiao_snap.quick_presets[1].is_active);
        assert_eq!(
            sajiao_snap.quick_presets[1].active_badge_label.as_deref(),
            Some("当前预设")
        );
        assert_eq!(sajiao_snap.quick_presets[1].fill_button_label, "填入");

        shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::Core(DrawerInteraction::PickCustomVoice {
                voice_id: "zh-CN-YunxiNeural".to_string(),
            }),
        ));
        let edited_snap = LineupWallSnapshot::project_from_shell(&shell, &idle_status())
            .inspector
            .unwrap()
            .snapshot;
        assert_eq!(
            edited_snap.combo_section_title,
            "当前组合（来自 撒娇少女（已改 1 项））"
        );
        assert_eq!(
            edited_snap.combo_rows[0].badge_label.as_deref(),
            Some("已单独改")
        );
        assert_eq!(
            edited_snap.combo_rows[1].badge_label.as_deref(),
            Some("来自撒娇少女")
        );

        shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::Core(DrawerInteraction::SelectQuickPreset(
                QuickPresetId::ShapeAction,
            )),
        ));
        let shape_only = LineupWallSnapshot::project_from_shell(&shell, &idle_status())
            .inspector
            .unwrap()
            .snapshot;
        assert_eq!(
            shape_only.combo_rows[0].badge_label.as_deref(),
            Some("跟随")
        );
        assert_eq!(
            shape_only.combo_rows[1].badge_label.as_deref(),
            Some("跟随")
        );
        assert_eq!(
            shape_only.combo_rows[2].badge_label.as_deref(),
            Some("跟随")
        );
        assert_eq!(
            shape_only.combo_rows[3].badge_label.as_deref(),
            Some("来自行动优先")
        );

        let rate_out = shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::Core(DrawerInteraction::SetRateMilli(750)),
        ));
        assert_eq!(
            rate_out.intents,
            vec![UserIntent::SetSpeakerRate {
                speaker: project_spk.clone(),
                rate_milli: 750,
            }]
        );
        let vol_out = shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::Core(DrawerInteraction::SetVolumeMilli(350)),
        ));
        assert_eq!(
            vol_out.intents,
            vec![UserIntent::SetSpeakerVolume {
                speaker: project_spk,
                volume_milli: 350,
            }]
        );
        let slider_snap = LineupWallSnapshot::project_from_shell(&shell, &idle_status())
            .inspector
            .unwrap()
            .snapshot;
        assert_eq!(slider_snap.formatted_rate, "1.5\u{00d7}");
        assert_eq!(slider_snap.formatted_volume, "35%");
    }

    #[test]
    fn non_destructive_delivery_compare_50_char_cue_truncation_sample_and_secondary_tabs() {
        let project_spk = SpeakerIdentity {
            source: "codex".to_string(),
            session_id: "project:/fixture/sonori".to_string(),
        };
        let mut shell = seeded_shell_with_speaker(project_spk.clone());

        shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::SelectDeliveryPreset(DeliveryPresetId::Natural),
        ));
        shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::Core(DrawerInteraction::SelectQuickPreset(QuickPresetId::Serious)),
        ));

        let compare_out = shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::AuditionDeliveryCompare(DeliveryPresetId::Lively),
        ));
        assert_eq!(
            compare_out.intents,
            vec![UserIntent::PreviewAnnouncementSample]
        );
        let comparing_snap = LineupWallSnapshot::project_from_shell(&shell, &idle_status())
            .inspector
            .unwrap()
            .snapshot;
        assert!(
            comparing_snap
                .core_projection
                .field_badges
                .get(&ComboField::Delivery)
                .and_then(|b| b.as_deref())
                == Some("来自严肃播报"),
            "comparison audition must never mark Delivery as edited"
        );
        if let ComboRowBodySnapshot::Delivery {
            selected_preset,
            comparing_preset,
            ..
        } = &comparing_snap.combo_rows[2].body
        {
            assert_eq!(*selected_preset, DeliveryPresetId::FollowPersona);
            assert_eq!(*comparing_preset, Some(DeliveryPresetId::Lively));
        } else {
            panic!("expected Delivery body");
        }

        let stop_compare = shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::AuditionDeliveryCompare(DeliveryPresetId::Lively),
        ));
        assert_eq!(stop_compare.intents, vec![UserIntent::SkipPlayback]);
        assert_eq!(shell.voice_drawer_extras.comparing_delivery_preset, None);

        let overlong_cue = "轻声细语地播报".repeat(10);
        shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::EditCustomDeliveryCue { cue: overlong_cue },
        ));
        let cue_snap = LineupWallSnapshot::project_from_shell(&shell, &idle_status())
            .inspector
            .unwrap()
            .snapshot;
        if let ComboRowBodySnapshot::Delivery {
            custom_cue,
            custom_cue_char_count,
            custom_cue_limit_label,
            ..
        } = &cue_snap.combo_rows[2].body
        {
            assert_eq!(*custom_cue_char_count, 50);
            assert_eq!(custom_cue.chars().count(), 50);
            assert_eq!(custom_cue_limit_label, "50/50 字");
        } else {
            panic!("expected Delivery body");
        }

        shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::SelectContentStyle(ContentStyleId::Original),
        ));
        let orig_snap = LineupWallSnapshot::project_from_shell(&shell, &idle_status())
            .inspector
            .unwrap()
            .snapshot;
        assert!(orig_snap.combo_sample.count_label.starts_with("读原文（"));

        let sample_play = shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::ToggleSamplePreview,
        ));
        assert_eq!(
            sample_play.intents,
            vec![UserIntent::PreviewAnnouncementSample]
        );
        let playing_sample = LineupWallSnapshot::project_from_shell(&shell, &idle_status())
            .inspector
            .unwrap()
            .snapshot;
        assert!(playing_sample.combo_sample.is_previewing_sample);
        assert_eq!(playing_sample.combo_sample.preview_button_label, "停止试听");

        shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::SelectAnnouncementRule(AnnouncementRuleKind::Milestones),
        ));
        shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::ToggleIntroduceNewSession(false),
        ));
        shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::SelectReadingLanguage(ReadingLanguageKind::Japanese),
        ));
        shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::ToggleSessionsOverflow,
        ));
        let pin_out = shell.apply_lineup_wall_action(LineupWallAction::DispatchVoiceDrawer(
            VoiceDrawerAction::ToggleSpeakerPin(false),
        ));
        assert_eq!(
            pin_out.intents,
            vec![UserIntent::PinSpeaker {
                speaker: project_spk,
                pinned: false,
            }]
        );

        let final_snap = LineupWallSnapshot::project_from_shell(&shell, &idle_status())
            .inspector
            .unwrap()
            .snapshot;
        assert!(final_snap.announcement.keywords_enabled);
        assert!(final_snap.announcement.introduce_overridden);
        assert!(final_snap.announcement.language_warning.is_some());
        assert!(final_snap.sessions.is_overflow_expanded);
        assert_eq!(final_snap.sessions.inline_sessions.len(), 8);
        assert_eq!(final_snap.sessions.overflow_sessions.len(), 2);
        assert!(!final_snap.advanced.is_pinned);
    }
}
