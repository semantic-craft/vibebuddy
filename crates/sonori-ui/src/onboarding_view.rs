use crate::brand::{BrandMark, BrandTile};
use crate::lineup_wall::StatusDot;
use crate::theme::{AppearanceMode, Font, Opacity, Radius, Size, Space, Surface, Theme};
use crate::{
    AccessibilityNode, LineupVoiceDrawer, LineupWallActionOutcome, OnboardingBannerMode,
    OnboardingInteraction, OnboardingWizard, OnboardingWizardState, UiShellProjection,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::separator::Separator;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _, Disableable as _, Sizable as _};
use gpui_kit::{
    actions, div, prelude::FluentBuilder as _, px, rgb, AnyWindowHandle, App, AppContext as _,
    Bounds, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyBinding,
    MouseButton, ParentElement, Point, Render, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled, TitlebarOptions, Window, WindowBounds, WindowKind,
    WindowOptions,
};
use serde::{Deserialize, Serialize};
use sonori_contract::{
    canonical_platforms, AxIdentifier, HostTransition, OnboardingHookState, OnboardingStep,
    ReportPlaybackState, ShellWindowId, UserIntent,
};
use std::rc::Rc;

actions!(sonori_onboarding_view, [CloseOnboardingWindow]);

pub fn bind_onboarding_view_keys(cx: &mut App) {
    let ctx = Some(OnboardingView::KEY_CONTEXT);
    cx.bind_keys([KeyBinding::new("cmd-w", CloseOnboardingWindow, ctx)]);
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingViewSnapshot {
    pub step: OnboardingStep,
    pub step_index: usize,
    pub step_title: String,
    pub banner_mode: OnboardingBannerMode,
    pub banner_text: Option<String>,
    pub wizard: OnboardingWizardState,
    pub can_advance_sources: bool,
    pub can_confirm_voice: bool,
    pub can_finish: bool,
    pub verification_prompt: String,
    pub copied_prompt_feedback: bool,
    pub appearance: AppearanceMode,
    pub reduce_motion: bool,
    pub ax_root: AccessibilityNode,
}

impl OnboardingViewSnapshot {
    pub const WINDOW_WIDTH_PT: f32 = Size::ONBOARDING_WIDTH;
    pub const WINDOW_HEIGHT_PT: f32 = Size::ONBOARDING_HEIGHT;
    pub const SOURCE_LABEL_WIDTH_PT: f32 = Size::ONBOARDING_SOURCE_LABEL;
    pub const VERIFICATION_PROMPT_TEXT: &'static str = OnboardingWizard::TEST_PROMPT_SNIPPET;

    pub fn project_from_shell(shell: &UiShellProjection, copied_prompt_feedback: bool) -> Self {
        let wizard = shell.onboarding_wizard.clone();
        let step = wizard.step;
        let step_index = match step {
            OnboardingStep::Sources => 0,
            OnboardingStep::Voice => 1,
            OnboardingStep::Report => 2,
        };
        let step_title = step.title().to_string();
        let banner_mode = wizard.banner_mode;
        let banner_text = banner_mode.banner_text().map(str::to_string);
        let can_advance_sources = wizard.any_source_ready();
        let can_confirm_voice = wizard.can_confirm_voice();
        let can_finish = step == OnboardingStep::Report && wizard.verified_report.is_some();
        let chrome = shell.project_onboarding_window();

        Self {
            step,
            step_index,
            step_title,
            banner_mode,
            banner_text,
            wizard,
            can_advance_sources,
            can_confirm_voice,
            can_finish,
            verification_prompt: Self::VERIFICATION_PROMPT_TEXT.to_string(),
            copied_prompt_feedback,
            appearance: AppearanceMode::Aqua,
            reduce_motion: false,
            ax_root: chrome.ax_root,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", content = "payload", rename_all = "camelCase")]
pub enum OnboardingViewAction {
    StepWizard(OnboardingInteraction),
    CopyVerificationPrompt,
    CloseWindow,
}

impl UiShellProjection {
    pub fn apply_onboarding_view_action(
        &mut self,
        action: OnboardingViewAction,
    ) -> LineupWallActionOutcome {
        let mut outcome = LineupWallActionOutcome::default();

        match action {
            OnboardingViewAction::StepWizard(interaction) => {
                let is_audition = matches!(
                    interaction,
                    OnboardingInteraction::RequestAudition {
                        playback_accepted: true
                    }
                );
                let mut intents = self.step_onboarding(interaction);
                if is_audition {
                    intents.push(UserIntent::PreviewAnnouncementSample);
                }
                for intent in &intents {
                    match intent {
                        UserIntent::OpenWindow { window } => {
                            outcome
                                .host_transitions
                                .push(HostTransition::OpenWindow { window: *window });
                        }
                        UserIntent::CloseWindow { window } => {
                            outcome
                                .host_transitions
                                .push(HostTransition::CloseWindow { window: *window });
                        }
                        _ => {}
                    }
                }
                outcome.intents = intents;
            }
            OnboardingViewAction::CopyVerificationPrompt => {}
            OnboardingViewAction::CloseWindow => {
                let intents = self.step_onboarding(OnboardingInteraction::DeferSetup);
                outcome
                    .host_transitions
                    .push(HostTransition::CloseWindow {
                        window: ShellWindowId::Onboarding,
                    });
                outcome.intents = intents;
            }
        }

        outcome
    }
}

pub type OnboardingActionCallback = Rc<dyn Fn(OnboardingViewAction, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct OnboardingViewElement {
    pub snapshot: OnboardingViewSnapshot,
    pub on_action: Option<OnboardingActionCallback>,
}

impl OnboardingViewElement {
    pub fn new(snapshot: OnboardingViewSnapshot) -> Self {
        Self {
            snapshot,
            on_action: None,
        }
    }

    pub fn with_action_callback(mut self, callback: Option<OnboardingActionCallback>) -> Self {
        self.on_action = callback;
        self
    }

    fn render_sources_step(
        snapshot: &OnboardingViewSnapshot,
        on_action: Option<OnboardingActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        let mut list = v_flex().w_full().gap(Space::xs());
        for p in canonical_platforms() {
            let pid = p.id.clone();
            let pid_btn = pid.clone();
            let mark = BrandMark::platform(&pid);
            let st = snapshot
                .wizard
                .hook_states
                .get(&pid)
                .copied()
                .unwrap_or(OnboardingHookState::Missing);
            let is_ready = st.is_ready();
            let cb_install = on_action.clone();

            let action_control = match st {
                OnboardingHookState::Missing => Button::new(SharedString::from(format!(
                    "sonori.onboarding.install.{pid}"
                )))
                .secondary()
                .xsmall()
                .label("一键安装 Hook")
                .on_click(move |_, window, cx| {
                    if let Some(cb) = &cb_install {
                        cb(
                            OnboardingViewAction::StepWizard(OnboardingInteraction::InstallHook {
                                platform_id: pid_btn.clone(),
                            }),
                            window,
                            cx,
                        );
                    }
                })
                .into_any_element(),
                OnboardingHookState::Installed => Button::new(SharedString::from(format!(
                    "sonori.onboarding.uninstall.{pid}"
                )))
                .ghost()
                .xsmall()
                .label("已安装 · 移除")
                .on_click(move |_, window, cx| {
                    if let Some(cb) = &cb_install {
                        cb(
                            OnboardingViewAction::StepWizard(
                                OnboardingInteraction::UninstallHook {
                                    platform_id: pid_btn.clone(),
                                },
                            ),
                            window,
                            cx,
                        );
                    }
                })
                .into_any_element(),
                _ => Tag::secondary()
                    .outline()
                    .small()
                    .child(st.label())
                    .into_any_element(),
            };

            list = list.child(
                h_flex()
                    .id(SharedString::from(format!(
                        "sonori.onboarding.sourcePath.{pid}"
                    )))
                    .w_full()
                    .px(Space::md())
                    .py(Space::xs())
                    .rounded(Radius::base())
                    .bg(cx.theme().group_box)
                    .border_1()
                    .border_color(cx.theme().border)
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .items_center()
                            .gap(Space::sm())
                            .child(BrandTile::inline(mark))
                            .child(
                                div()
                                    .w(px(Size::ONBOARDING_SOURCE_LABEL))
                                    .whitespace_nowrap()
                                    .text_size(Font::BODY.size())
                                    .font_weight(Font::ROW_TITLE.weight)
                                    .text_color(cx.theme().foreground)
                                    .child(p.name),
                            )
                            .child(StatusDot::from_bool(is_ready))
                            .child(
                                div()
                                    .text_size(Font::META.size())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(st.label()),
                            ),
                    )
                    .child(action_control),
            );
        }

        let cb_next = on_action;
        let next_label = if snapshot.can_advance_sources {
            "下一步：选择声音"
        } else {
            "先试听声音"
        };

        v_flex()
            .w_full()
            .gap(Space::md())
            .child(list)
            .child(
                h_flex()
                    .w_full()
                    .justify_end()
                    .child(
                        Button::new(AxIdentifier::ONBOARDING_NEXT_VOICE)
                            .primary()
                            .small()
                            .label(next_label)
                            .on_click(move |_, window, cx| {
                                if let Some(cb) = &cb_next {
                                    cb(
                                        OnboardingViewAction::StepWizard(
                                            OnboardingInteraction::AdvanceFromSources,
                                        ),
                                        window,
                                        cx,
                                    );
                                }
                            }),
                    ),
            )
    }

    fn render_voice_step(
        snapshot: &OnboardingViewSnapshot,
        on_action: Option<OnboardingActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        let voices = [
            ("zh-CN-XiaoxiaoNeural", "晓晓", "温柔自然 · 中文女声", true),
            ("zh-CN-YunxiNeural", "云希", "清朗少年 · 中文男声", true),
            ("qwen-cherry", "芊悦 Cherry", "灵动俏皮 · 支持角色语气", true),
            ("openai-alloy", "Alloy", "Balanced & warm · English", true),
        ];

        let mut voice_cards = v_flex().w_full().gap(Space::xs());
        for (vid, vname, vdesc, compat) in voices {
            let is_selected = snapshot.wizard.selected_voice_id == vid;
            let vid_str = vid.to_string();
            let vname_str = vname.to_string();
            let cb_sel = on_action.clone();

            voice_cards = voice_cards.child(
                h_flex()
                    .id(SharedString::from(format!("sonori.onboarding.voice.{vid}")))
                    .w_full()
                    .px(Space::md())
                    .py(Space::xs())
                    .rounded(Radius::base())
                    .bg(if is_selected {
                        cx.theme().accent.opacity(Opacity::SELECTED)
                    } else {
                        cx.theme().group_box
                    })
                    .border_1()
                    .border_color(cx.theme().border)
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(0x888888).opacity(Opacity::HOVER)))
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        if let Some(cb) = &cb_sel {
                            cb(
                                OnboardingViewAction::StepWizard(
                                    OnboardingInteraction::SelectVoice {
                                        voice_id: vid_str.clone(),
                                        voice_display_name: vname_str.clone(),
                                        language_compatible: compat,
                                    },
                                ),
                                window,
                                cx,
                            );
                        }
                    })
                    .child(
                        v_flex()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(Font::BODY.size())
                                    .font_weight(Font::ROW_TITLE.weight)
                                    .text_color(cx.theme().foreground)
                                    .child(vname),
                            )
                            .child(
                                div()
                                    .text_size(Font::META.size())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(vdesc),
                            ),
                    )
                    .when(is_selected, |r| {
                        r.child(Tag::primary().small().child("当前选用"))
                    }),
            );
        }

        let cb_preview = on_action.clone();
        let cb_heard = on_action.clone();
        let cb_confirm = on_action.clone();
        let cb_defer = on_action;

        let baseline = snapshot.wizard.baseline_report_ids.clone();

        v_flex()
            .w_full()
            .gap(Space::md())
            .when(!snapshot.can_advance_sources, |col| {
                col.child(
                    div()
                        .id(AxIdentifier::ONBOARDING_NO_SOURCES)
                        .w_full()
                        .p(Space::sm())
                        .rounded(Radius::base())
                        .bg(cx.theme().group_box)
                        .text_size(Font::META.size())
                        .text_color(cx.theme().muted_foreground)
                        .child("尚未接入平台，你可以先试听声音，稍后接入。"),
                )
            })
            .when(!snapshot.wizard.language_compatible, |col| {
                col.child(
                    div()
                        .id(AxIdentifier::LANGUAGE_WARNING)
                        .w_full()
                        .p(Space::sm())
                        .rounded(Radius::base())
                        .bg(Surface::caution(snapshot.appearance).opacity(0.16))
                        .text_size(Font::META.size())
                        .text_color(Surface::caution(snapshot.appearance))
                        .child(LineupVoiceDrawer::LANGUAGE_WARNING_TEXT),
                )
            })
            .child(voice_cards)
            .child(
                h_flex()
                    .w_full()
                    .p(Space::md())
                    .rounded(Radius::lg())
                    .bg(cx.theme().group_box)
                    .border_1()
                    .border_color(cx.theme().border)
                    .items_center()
                    .justify_between()
                    .child(
                        Button::new(AxIdentifier::ONBOARDING_PREVIEW_VOICE)
                            .secondary()
                            .small()
                            .label(if snapshot.wizard.auditioned {
                                "再次试听"
                            } else {
                                "试听"
                            })
                            .on_click(move |_, window, cx| {
                                if let Some(cb) = &cb_preview {
                                    cb(
                                        OnboardingViewAction::StepWizard(
                                            OnboardingInteraction::RequestAudition {
                                                playback_accepted: true,
                                            },
                                        ),
                                        window,
                                        cx,
                                    );
                                }
                            }),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap(Space::xs())
                            .child(
                                div()
                                    .text_size(Font::BODY.size())
                                    .text_color(cx.theme().foreground)
                                    .child("我已听到所选声音"),
                            )
                            .child(
                                Switch::new("sonori.onboarding.heardSwitch")
                                    .disabled(!snapshot.wizard.auditioned)
                                    .checked(snapshot.wizard.heard)
                                    .on_click(move |&checked, window, cx| {
                                        if let Some(cb) = &cb_heard {
                                            cb(
                                                OnboardingViewAction::StepWizard(
                                                    OnboardingInteraction::SetHeard(checked),
                                                ),
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .justify_end()
                    .child(if snapshot.can_advance_sources {
                        Button::new(AxIdentifier::ONBOARDING_WAIT_REPORT)
                            .primary()
                            .small()
                            .disabled(!snapshot.can_confirm_voice)
                            .label("用这个声音，下一步")
                            .on_click(move |_, window, cx| {
                                if let Some(cb) = &cb_confirm {
                                    cb(
                                        OnboardingViewAction::StepWizard(
                                            OnboardingInteraction::ConfirmVoiceAndWaitReport {
                                                existing_report_ids: baseline.clone(),
                                            },
                                        ),
                                        window,
                                        cx,
                                    );
                                }
                            })
                            .into_any_element()
                    } else {
                        Button::new(AxIdentifier::ONBOARDING_DEFER_SOURCES)
                            .secondary()
                            .small()
                            .label("稍后接入平台")
                            .on_click(move |_, window, cx| {
                                if let Some(cb) = &cb_defer {
                                    cb(
                                        OnboardingViewAction::StepWizard(
                                            OnboardingInteraction::DeferSetup,
                                        ),
                                        window,
                                        cx,
                                    );
                                }
                            })
                            .into_any_element()
                    }),
            )
    }

    fn render_report_step(
        snapshot: &OnboardingViewSnapshot,
        on_action: Option<OnboardingActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        let cb_copy = on_action.clone();
        let cb_finish = on_action;

        let status_card = if let Some(verified) = &snapshot.wizard.verified_report {
            let note = if verified.playback_state == ReportPlaybackState::Failed {
                "已收到测试回报（语音合成失败可稍后调整）"
            } else {
                "已收到并播报测试回报"
            };
            v_flex()
                .id("sonori.onboarding.verifiedReport")
                .w_full()
                .p(Space::md())
                .gap(Space::xs())
                .rounded(Radius::lg())
                .bg(cx.theme().accent.opacity(Opacity::SELECTED))
                .border_1()
                .border_color(cx.theme().accent)
                .child(
                    div()
                        .text_size(Font::HEADLINE.size())
                        .font_weight(Font::HEADLINE.weight)
                        .text_color(cx.theme().foreground)
                        .child(note),
                )
                .child(
                    div()
                        .text_size(Font::BODY.size())
                        .text_color(cx.theme().foreground)
                        .child(verified.body_text.clone()),
                )
        } else {
            v_flex()
                .id("sonori.onboarding.waitingReport")
                .w_full()
                .p(Space::md())
                .gap(Space::xs())
                .rounded(Radius::lg())
                .bg(cx.theme().group_box)
                .border_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .text_size(Font::HEADLINE.size())
                        .font_weight(Font::HEADLINE.weight)
                        .text_color(cx.theme().foreground)
                        .child("正在等待新回报到达…"),
                )
                .child(
                    div()
                        .text_size(Font::META.size())
                        .text_color(cx.theme().muted_foreground)
                        .child("在已接入的智能体终端粘贴上方测试指令并回车，收到首条真实完成回报后即可完成引导。"),
                )
        };

        v_flex()
            .w_full()
            .gap(Space::md())
            .child(
                v_flex()
                    .w_full()
                    .p(Space::md())
                    .gap(Space::sm())
                    .rounded(Radius::lg())
                    .bg(cx.theme().group_box)
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .text_size(Font::META.size())
                            .text_color(cx.theme().muted_foreground)
                            .child("复制以下测试指令发送给智能体："),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap(Space::sm())
                            .child(
                                div()
                                    .id("sonori.onboarding.testPrompt")
                                    .text_size(Font::MONO.size())
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_color(cx.theme().foreground)
                                    .child(snapshot.verification_prompt.clone()),
                            )
                            .child(
                                Button::new("sonori.onboarding.copyPrompt")
                                    .secondary()
                                    .xsmall()
                                    .label(if snapshot.copied_prompt_feedback {
                                        "已复制"
                                    } else {
                                        "复制指令"
                                    })
                                    .on_click(move |_, window, cx| {
                                        if let Some(cb) = &cb_copy {
                                            cb(
                                                OnboardingViewAction::CopyVerificationPrompt,
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                            ),
                    ),
            )
            .child(status_card)
            .when(snapshot.can_finish, |col| {
                col.child(
                    h_flex().w_full().justify_end().child(
                        Button::new(AxIdentifier::ONBOARDING_FINISH)
                            .primary()
                            .small()
                            .label("完成并打开阵容")
                            .on_click(move |_, window, cx| {
                                if let Some(cb) = &cb_finish {
                                    cb(
                                        OnboardingViewAction::StepWizard(
                                            OnboardingInteraction::Finish,
                                        ),
                                        window,
                                        cx,
                                    );
                                }
                            }),
                    ),
                )
            })
    }
}

impl RenderOnce for OnboardingViewElement {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mode = AppearanceMode::from_window_appearance(window.appearance());
        Theme::apply(mode, cx);

        let steps = [
            OnboardingStep::Sources,
            OnboardingStep::Voice,
            OnboardingStep::Report,
        ];
        let mut step_bar = TabBar::new("sonori.onboarding.steps")
            .segmented()
            .small()
            .selected_index(self.snapshot.step_index);
        for st in steps {
            step_bar = step_bar.child(Tab::new().label(st.title()));
        }

        let body = match self.snapshot.step {
            OnboardingStep::Sources => {
                Self::render_sources_step(&self.snapshot, self.on_action.clone(), cx)
                    .into_any_element()
            }
            OnboardingStep::Voice => {
                Self::render_voice_step(&self.snapshot, self.on_action.clone(), cx)
                    .into_any_element()
            }
            OnboardingStep::Report => {
                Self::render_report_step(&self.snapshot, self.on_action.clone(), cx)
                    .into_any_element()
            }
        };

        let cb_later = self.on_action;

        v_flex()
            .id(ShellWindowId::Onboarding.ax_identifier())
            .size_full()
            .px(Space::lg())
            .pb(Space::lg())
            .pt(px(40.0))
            .gap(Space::md())
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .when_some(self.snapshot.banner_text.clone(), |col, banner| {
                col.child(
                    div()
                        .id(AxIdentifier::ONBOARDING_CAUTION_BANNER)
                        .w_full()
                        .px(Space::md())
                        .py(Space::xs())
                        .rounded(Radius::base())
                        .bg(Surface::caution(mode).opacity(0.16))
                        .border_1()
                        .border_color(Surface::caution(mode))
                        .text_size(Font::META.size())
                        .text_color(Surface::caution(mode))
                        .child(banner),
                )
            })
            .child(
                v_flex()
                    .w_full()
                    .gap(Space::xs())
                    .child(
                        div()
                            .text_size(Font::TITLE.size())
                            .font_weight(Font::HEADLINE.weight)
                            .text_color(cx.theme().foreground)
                            .child("欢迎使用 Sonori"),
                    )
                    .child(step_bar),
            )
            .child(Separator::horizontal())
            .child(
                div()
                    .id("sonori.onboarding.stepBodyScroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .child(body),
            )
            .child(Separator::horizontal())
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        Button::new(AxIdentifier::ONBOARDING_LATER)
                            .ghost()
                            .small()
                            .label("稍后设置")
                            .on_click(move |_, window, cx| {
                                if let Some(cb) = &cb_later {
                                    cb(
                                        OnboardingViewAction::StepWizard(
                                            OnboardingInteraction::DeferSetup,
                                        ),
                                        window,
                                        cx,
                                    );
                                }
                            }),
                    )
                    .child(
                        div()
                            .text_size(Font::META.size())
                            .text_color(cx.theme().muted_foreground)
                            .child(self.snapshot.step_title),
                    ),
            )
    }
}

pub struct OnboardingView {
    pub snapshot: OnboardingViewSnapshot,
    focus_handle: FocusHandle,
    on_action: Option<OnboardingActionCallback>,
}

impl OnboardingView {
    pub const KEY_CONTEXT: &'static str = "SonoriOnboardingView";

    pub fn new(
        snapshot: OnboardingViewSnapshot,
        on_action: Option<OnboardingActionCallback>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            snapshot,
            focus_handle: cx.focus_handle(),
            on_action,
        }
    }

    pub fn update_snapshot(
        &mut self,
        snapshot: OnboardingViewSnapshot,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.snapshot = snapshot;
        cx.notify();
    }

    fn dispatch(
        &mut self,
        action: OnboardingViewAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if action == OnboardingViewAction::CopyVerificationPrompt {
            self.snapshot.copied_prompt_feedback = true;
        }
        if let Some(cb) = &self.on_action {
            let cb = cb.clone();
            cb(action, window, cx);
        }
        cx.notify();
    }
}

impl Focusable for OnboardingView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for OnboardingView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = AppearanceMode::from_window_appearance(window.appearance());
        Theme::apply(mode, cx);

        let view_entity = cx.entity().clone();
        let user_cb = self.on_action.clone();
        let callback: OnboardingActionCallback = Rc::new(move |action, window, cx| {
            if action == OnboardingViewAction::CopyVerificationPrompt {
                let _ = view_entity.update(cx, |this, cx| {
                    this.snapshot.copied_prompt_feedback = true;
                    cx.notify();
                });
            }
            if let Some(cb) = &user_cb {
                cb(action, window, cx);
            }
        });

        div()
            .size_full()
            .key_context(Self::KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &CloseOnboardingWindow, window, cx| {
                this.dispatch(OnboardingViewAction::CloseWindow, window, cx);
                window.remove_window();
            }))
            .child(
                OnboardingViewElement::new(self.snapshot.clone())
                    .with_action_callback(Some(callback)),
            )
    }
}

pub struct OnboardingWindowController {
    window_handle: Option<AnyWindowHandle>,
    view: Option<Entity<OnboardingView>>,
}

impl Default for OnboardingWindowController {
    fn default() -> Self {
        Self::new()
    }
}

impl OnboardingWindowController {
    pub const fn new() -> Self {
        Self {
            window_handle: None,
            view: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.window_handle.is_some()
    }

    pub fn window_options(title: &str, cx: &App) -> WindowOptions {
        let size = gpui_kit::size(px(Size::ONBOARDING_WIDTH), px(Size::ONBOARDING_HEIGHT));
        let bounds = Bounds::centered(None, size, cx);
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(SharedString::from(title.to_string())),
                appears_transparent: true,
                traffic_light_position: Some(Point::new(px(14.0), px(14.0))),
            }),
            focus: true,
            show: true,
            kind: WindowKind::Normal,
            is_movable: true,
            is_resizable: false,
            is_minimizable: true,
            ..Default::default()
        }
    }

    pub fn open_or_focus(
        &mut self,
        snapshot: OnboardingViewSnapshot,
        on_action: Option<OnboardingActionCallback>,
        cx: &mut App,
    ) -> gpui_kit::Result<()> {
        if let Some(handle) = self.window_handle {
            let still_alive = cx.windows().contains(&handle);
            let view = self.view.clone();
            let snap_now = snapshot.clone();
            let synced = handle.update(cx, |_, window, cx| {
                window.activate_window();
                if let Some(v) = &view {
                    v.update(cx, |this, cx| {
                        this.update_snapshot(snap_now, window, cx);
                    });
                }
            });
            if synced.is_ok() {
                return Ok(());
            }
            if still_alive {
                let view = self.view.clone();
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, window, cx| {
                        window.activate_window();
                        if let Some(v) = &view {
                            v.update(cx, |this, cx| {
                                this.update_snapshot(snapshot, window, cx);
                            });
                        }
                    });
                });
                return Ok(());
            }
            self.window_handle = None;
            self.view = None;
        }

        let options = Self::window_options(&snapshot.step_title, cx);
        let (handle, view) = gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| OnboardingView::new(snapshot, on_action, window, cx))
        })?;
        self.window_handle = Some(handle);
        self.view = Some(view);
        Ok(())
    }

    pub fn close(&mut self, cx: &mut App) -> bool {
        self.view = None;
        if let Some(handle) = self.window_handle.take() {
            if handle
                .update(cx, |_, window, _| {
                    window.remove_window();
                })
                .is_err()
            {
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, window, _| {
                        window.remove_window();
                    });
                });
            }
            true
        } else {
            false
        }
    }

    pub fn sync_snapshot(&mut self, snapshot: OnboardingViewSnapshot, cx: &mut App) {
        if let Some(handle) = self.window_handle {
            let view = self.view.clone();
            let snap_now = snapshot.clone();
            let res = handle.update(cx, |_, window, cx| {
                if let Some(v) = &view {
                    v.update(cx, |this, cx| {
                        this.update_snapshot(snap_now, window, cx);
                    });
                }
            });
            if res.is_err() {
                let view = self.view.clone();
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, window, cx| {
                        if let Some(v) = &view {
                            v.update(cx, |this, cx| {
                                this.update_snapshot(snapshot, window, cx);
                            });
                        }
                    });
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OnboardingReportCandidate;
    use sonori_contract::SpeakerIdentity;
    use std::collections::BTreeSet;

    #[test]
    fn onboarding_view_geometry_and_three_step_progression_work_end_to_end() {
        assert_eq!(
            (
                OnboardingViewSnapshot::WINDOW_WIDTH_PT,
                OnboardingViewSnapshot::WINDOW_HEIGHT_PT,
                OnboardingViewSnapshot::SOURCE_LABEL_WIDTH_PT
            ),
            (720.0, 620.0, 156.0)
        );

        let mut shell = UiShellProjection::default();
        shell.onboarding_wizard.banner_mode = OnboardingBannerMode::OnboardingPreview;

        let snap0 = OnboardingViewSnapshot::project_from_shell(&shell, false);
        assert_eq!(snap0.step, OnboardingStep::Sources);
        assert_eq!(snap0.step_index, 0);
        assert!(snap0.banner_text.is_some());
        assert!(snap0
            .ax_root
            .collect_identifiers()
            .contains(AxIdentifier::ONBOARDING_CAUTION_BANNER));

        shell.apply_onboarding_view_action(OnboardingViewAction::StepWizard(
            OnboardingInteraction::InstallHook {
                platform_id: "claude-code".to_string(),
            },
        ));
        shell.apply_onboarding_view_action(OnboardingViewAction::StepWizard(
            OnboardingInteraction::SelectSourcePlatform {
                platform_id: Some("claude-code".to_string()),
                speaker: None,
            },
        ));
        shell.apply_onboarding_view_action(OnboardingViewAction::StepWizard(
            OnboardingInteraction::AdvanceFromSources,
        ));

        let snap1 = OnboardingViewSnapshot::project_from_shell(&shell, false);
        assert_eq!(snap1.step, OnboardingStep::Voice);
        assert_eq!(snap1.step_index, 1);
        assert!(!snap1.can_confirm_voice);

        let audition_outcome = shell.apply_onboarding_view_action(OnboardingViewAction::StepWizard(
            OnboardingInteraction::RequestAudition {
                playback_accepted: true,
            },
        ));
        assert!(audition_outcome
            .intents
            .contains(&UserIntent::PreviewAnnouncementSample));
        shell.apply_onboarding_view_action(OnboardingViewAction::StepWizard(
            OnboardingInteraction::SetHeard(true),
        ));
        let snap1_ready = OnboardingViewSnapshot::project_from_shell(&shell, false);
        assert!(snap1_ready.can_confirm_voice);

        shell.apply_onboarding_view_action(OnboardingViewAction::StepWizard(
            OnboardingInteraction::ConfirmVoiceAndWaitReport {
                existing_report_ids: BTreeSet::from(["old-r1".to_string()]),
            },
        ));

        let snap2 = OnboardingViewSnapshot::project_from_shell(&shell, true);
        assert_eq!(snap2.step, OnboardingStep::Report);
        assert_eq!(snap2.step_index, 2);
        assert!(snap2.copied_prompt_feedback);
        assert!(!snap2.can_finish);

        shell.apply_onboarding_view_action(OnboardingViewAction::StepWizard(
            OnboardingInteraction::IngestReportCandidate(OnboardingReportCandidate {
                report_id: "live-r2".to_string(),
                speaker: SpeakerIdentity {
                    source: "claude-code".to_string(),
                    session_id: "project:/fixture/sonori".to_string(),
                },
                is_opening: false,
                is_live_receipt: true,
                playback_state: ReportPlaybackState::Played,
                body_text: "Sonori 接入测试完成。".to_string(),
            }),
        ));

        let snap2_verified = OnboardingViewSnapshot::project_from_shell(&shell, true);
        assert!(snap2_verified.can_finish);

        let finish_outcome = shell.apply_onboarding_view_action(
            OnboardingViewAction::StepWizard(OnboardingInteraction::Finish),
        );
        assert!(finish_outcome
            .intents
            .contains(&UserIntent::CompleteOnboarding));
        assert!(finish_outcome.host_transitions.contains(
            &HostTransition::OpenWindow {
                window: ShellWindowId::Lineup
            }
        ));
    }
}
