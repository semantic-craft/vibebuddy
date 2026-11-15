use crate::briefing::{sanitize_spoken_briefing, EDITORIAL_PAYLOAD_MARKER};
use crate::style_specs::{explicit_style_spec, xinwen_lianbo_spec};
use crate::summary::{SummaryCompletionEnvelope, SummaryError, SummaryPipeline, SummaryTransport};
use crate::tiers::{
    effective_cache_tier, pinned_tier_for_persona, spoken_sanitize_limits, BroadcastTier,
};
use crate::triage::{plan_locally, EditorialPlan};
use sonori_contract::{
    BroadcastStyle, BulletinContent, SummaryForm, SummaryProvider, MAX_BULLETIN_HEADLINE_CHARS,
    MAX_BULLETIN_HIGHLIGHTS, MAX_BULLETIN_HIGHLIGHT_CHARS, MAX_BULLETIN_LEAD_CHARS,
};
use sonori_macos_sys::TextLanguageCheck;
use std::collections::VecDeque;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BulletinCacheKey {
    pub report_id: String,
    pub target_lang: String,
    pub form: SummaryForm,
    pub style_prompt: String,
    pub style: BroadcastStyle,
    pub tier: Option<BroadcastTier>,
    pub provider: SummaryProvider,
    pub include_mission: Option<bool>,
    pub speak_audio: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulletinJob {
    pub report_id: String,
    pub project_name: String,
    pub raw_body: String,
    pub task_context: Option<String>,
    pub persona_id: Option<String>,
    pub triage_plan: Option<EditorialPlan>,
    pub speak_audio: bool,
    pub target_lang: String,
    pub form: SummaryForm,
    pub style_prompt: String,
    pub provider: SummaryProvider,
}

#[derive(Default)]
pub struct BulletinPipeline {
    cache: VecDeque<(BulletinCacheKey, BulletinContent)>,
    pub spoken_summary: SummaryPipeline,
}

fn clamp_chars(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn strip_label_prefix<'a>(line: &'a str, labels: &[&str]) -> Option<&'a str> {
    labels.iter().find_map(|lbl| line.strip_prefix(lbl).map(str::trim))
}

impl BulletinPipeline {
    pub const CACHE_CAPACITY: usize = 128;

    pub const fn spoken_limits(form: SummaryForm) -> (usize, usize) {
        match form {
            SummaryForm::Short => (2, 140),
            SummaryForm::Standard => (4, 240),
            SummaryForm::Detailed => (6, 340),
        }
    }

    const fn max_highlights(form: SummaryForm) -> usize {
        match form {
            SummaryForm::Short => 1,
            SummaryForm::Standard => MAX_BULLETIN_HIGHLIGHTS,
            SummaryForm::Detailed => 3,
        }
    }

    const fn form_directive(form: SummaryForm) -> &'static str {
        match form {
            SummaryForm::Short => "篇幅档位：简短（导语 1 句核心结论、要点至多 1 条、口播 1-2 句 120 字内）",
            SummaryForm::Standard => "篇幅档位：标准（导语 1-2 句、要点 1-2 条、口播 2-3 句 200 字内）",
            SummaryForm::Detailed => {
                "篇幅档位：详尽（导语 2 句、要点 2-3 条覆盖背景与风险边界、口播 3-5 句 320 字内）"
            }
        }
    }

    pub fn build_prompt(job: &BulletinJob) -> String {
        let computed_plan;
        let plan: &EditorialPlan = if let Some(ref existing) = job.triage_plan {
            existing
        } else {
            computed_plan = plan_locally(&job.raw_body, job.task_context.as_deref(), false);
            &computed_plan
        };
        let context_line = match plan.pruned_context.as_deref() {
            Some(ctx) => format!("对话脉络：{ctx}\n"),
            None => String::new(),
        };
        let style = BroadcastStyle::from_persisted_opt(job.persona_id.as_deref());
        let effective_tier = pinned_tier_for_persona(job.persona_id.as_deref()).unwrap_or(plan.tier);
        let active_spec = explicit_style_spec(style).or_else(|| {
            (effective_tier == BroadcastTier::XinwenLianbo).then_some(xinwen_lianbo_spec())
        });
        let custom = job.style_prompt.trim();

        if let Some(spec) = active_spec {
            let style_block = if custom.is_empty() {
                spec.bulletin_style_directive.to_string()
            } else {
                format!("{}\n补充风格要求：{custom}", spec.bulletin_style_directive)
            };
            let mission_cue = if plan.include_mission {
                spec.bulletin_mission_turn1
            } else {
                spec.bulletin_mission_followup
            };
            let spoken_line_spec = if job.speak_audio {
                spec.bulletin_spoken_spec
            } else {
                ""
            };
            return format!(
                "{}\n\
{}\n\
文风要求：{style_block}\n\
{}\n\
{}\n{}\n{mission_cue}\n\
表达禁忌：{}\n\
输出格式（只输出以下标签行）：\n\
{}{spoken_line_spec}{EDITORIAL_PAYLOAD_MARKER}\
工作区线索：{}\n目标语言：{}\n{context_line}原始回报：\n{}",
                spec.bulletin_role_frame,
                Self::form_directive(job.form),
                spec.spoken_style_cue,
                plan.angle.guidance(),
                plan.pace.guidance(),
                spec.bulletin_rules,
                spec.bulletin_format_lines,
                job.project_name,
                job.target_lang,
                job.raw_body
            );
        }

        let style_block = if custom.is_empty() {
            effective_tier.bulletin_editorial_directive().to_string()
        } else {
            format!(
                "{}\n补充风格要求：{custom}",
                effective_tier.bulletin_editorial_directive()
            )
        };
        let mission_cue = if plan.include_mission {
            "背景承接：当前为启动或阶段汇总节点，可一句话带出立意或整体进展。"
        } else {
            "背景承接：当前为后续推进回合，直奔本轮结论、卡点或待决问题，不重复开题立意。"
        };
        let spoken_line_spec = if job.speak_audio {
            format!(
                "\n口播：<可选，用于语音直读的口播稿，符合{}风格，{}，无则省略此行>",
                effective_tier.display_name(),
                effective_tier.length_budget_directive()
            )
        } else {
            String::new()
        };

        format!(
            "你是桌面工程简报的案头编辑与导播。请将回报材料整理为符合台阶风格的纯文本简报（当前台阶：{}）。\n\
{}\n\
文风要求：{style_block}\n\
{}\n\
{}\n{}\n{mission_cue}\n\
表达禁忌：直陈要点与真实结果，杜绝固定模板与机械开头，禁用「我已为您……」「很高兴为您……」「本台消息」「快讯：」等套话；将原始目录名、仓库英文名、文件名、代码标识符转为自然中文意思，不提 Antigravity、Codex、Claude、Gemini、Agent、智能体、助手；严格区分已验证事实与计划设想，禁止代码块、反引号或 JSON。\n\
输出格式（只输出以下标签行）：\n\
标题：<36字以内单行标题，直接点明核心结论或待决事项>\n\
导语：<1至3句清晰可读的卡片导语，不超过160字>\n\
要点：<可选，一句话说明待确认事项、风险或关键边界，不超过56字；无则省略此行>{spoken_line_spec}{EDITORIAL_PAYLOAD_MARKER}\
工作区线索：{}\n目标语言：{}\n{context_line}原始回报：\n{}",
            effective_tier.display_name(),
            Self::form_directive(job.form),
            effective_tier.spoken_editorial_directive(),
            plan.angle.guidance(),
            plan.pace.guidance(),
            job.project_name,
            job.target_lang,
            job.raw_body
        )
    }

    pub fn extract_envelope_text(env: &SummaryCompletionEnvelope) -> Result<String, SummaryError> {
        if env.http_status != 200 { return Err(SummaryError::HttpError(env.http_status)); }
        if env.has_tool_calls { return Err(SummaryError::ToolCallUnexpected); }
        if let Some(reason) = env.finish_reason.as_deref() {
            let lower = reason.trim().to_ascii_lowercase();
            if matches!(lower.as_str(), "length" | "max_tokens") {
                return Err(SummaryError::Truncated(reason.trim().to_string()));
            }
            if matches!(lower.as_str(), "safety" | "recitation" | "content_filter" | "refusal") {
                return Err(SummaryError::Refused(reason.trim().to_string()));
            }
        }
        let raw = env.text.as_deref().map(str::trim).filter(|s| !s.is_empty()).ok_or(SummaryError::EmptyResponse)?;
        if raw.contains("```") || (raw.starts_with('{') && raw.ends_with('}')) || (raw.starts_with('[') && raw.ends_with(']')) {
            return Err(SummaryError::MalformedWrapper);
        }
        Ok(raw.to_string())
    }

    pub fn parse_labeled_bulletin(
        _project_name: &str,
        raw_completion: &str,
        target_lang: &str,
        form: SummaryForm,
    ) -> Result<BulletinContent, SummaryError> {
        let mut headline = None;
        let mut lead = None;
        let mut highlights = Vec::new();
        let mut spoken = None;
        let max_hl = Self::max_highlights(form);
        let (max_spoken_sentences, max_spoken_chars) = Self::spoken_limits(form);

        for line in raw_completion.lines() {
            let clean = line.trim().replace("**", "").replace('`', "");
            let clean = clean.trim();
            if clean.is_empty() { continue; }
            if let Some(h) = strip_label_prefix(clean, &["标题：", "标题:", "Headline:"]) {
                if !h.is_empty() { headline = Some(clamp_chars(h, MAX_BULLETIN_HEADLINE_CHARS)); }
            } else if let Some(l) = strip_label_prefix(clean, &["导语：", "导语:", "Lead:"]) {
                if !l.is_empty() { lead = Some(clamp_chars(l, MAX_BULLETIN_LEAD_CHARS)); }
            } else if let Some(pt) = strip_label_prefix(clean, &["要点：", "要点:", "Highlight:"]) {
                if !pt.is_empty() && highlights.len() < max_hl {
                    highlights.push(clamp_chars(pt, MAX_BULLETIN_HIGHLIGHT_CHARS));
                }
            } else if let Some(sp) = strip_label_prefix(clean, &["口播：", "口播:", "Spoken:"]) {
                if !sp.is_empty() {
                    let sanitized =
                        sanitize_spoken_briefing(sp, max_spoken_sentences, max_spoken_chars);
                    if !sanitized.is_empty() {
                        spoken = Some(sanitized);
                    }
                }
            }
        }

        let content = if let (Some(headline), Some(lead)) = (headline, lead) {
            BulletinContent { headline, lead, highlights, spoken }
        } else {
            let single = raw_completion.lines().map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
            let clauses: Vec<&str> = single.split(['。', '！', '？', '!', '?']).map(str::trim).filter(|s| !s.is_empty()).collect();
            let Some(&first) = clauses.first() else { return Err(SummaryError::EmptyResponse); };
            let head_raw = first.to_string();
            let lead_joined = format!("{}。", clauses.iter().take(3).copied().collect::<Vec<_>>().join("。"));
            BulletinContent {
                headline: clamp_chars(&head_raw, MAX_BULLETIN_HEADLINE_CHARS),
                lead: clamp_chars(&lead_joined, MAX_BULLETIN_LEAD_CHARS),
                highlights,
                spoken: None,
            }
        };

        let lang_eval = TextLanguageCheck::evaluate(&format!("{} {}", content.headline, content.lead), target_lang);
        if !lang_eval.accepted {
            return Err(SummaryError::LanguageMismatch {
                detected: lang_eval.retry_language.or(lang_eval.initial_language),
                target: lang_eval.target_language,
            });
        }
        Ok(content)
    }

    pub fn refine(
        &mut self,
        job: &BulletinJob,
        transport: &mut dyn SummaryTransport,
    ) -> Result<BulletinContent, SummaryError> {
        let key = BulletinCacheKey {
            report_id: job.report_id.clone(),
            target_lang: job.target_lang.clone(),
            form: job.form,
            style_prompt: job.style_prompt.trim().to_string(),
            style: BroadcastStyle::from_persisted_opt(job.persona_id.as_deref()),
            tier: effective_cache_tier(
                job.persona_id.as_deref(),
                job.triage_plan.as_ref().map(|p| p.tier),
            ),
            provider: job.provider,
            include_mission: job.triage_plan.as_ref().map(|p| p.include_mission),
            speak_audio: job.speak_audio,
        };
        if let Some((_, cached)) = self.cache.iter().find(|(k, _)| k == &key) {
            return Ok(cached.clone());
        }
        let raw = Self::extract_envelope_text(&transport.complete(job.provider, &Self::build_prompt(job), false))?;
        let parsed = Self::parse_labeled_bulletin(&job.project_name, &raw, &job.target_lang, job.form)?;
        if self.cache.len() >= Self::CACHE_CAPACITY { self.cache.pop_front(); }
        self.cache.push_back((key, parsed.clone()));
        Ok(parsed)
    }

    fn spoken_source(content: &BulletinContent) -> &str {
        content
            .spoken
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&content.lead)
    }

    pub fn compose_spoken_script_for_tier(
        _project_name: &str,
        content: &BulletinContent,
        tier: BroadcastTier,
    ) -> String {
        let (max_sentences, max_chars) = tier.sanitize_limits();
        sanitize_spoken_briefing(Self::spoken_source(content), max_sentences, max_chars)
    }

    pub fn compose_spoken_script(
        _project_name: &str,
        content: &BulletinContent,
        form: SummaryForm,
    ) -> String {
        let (max_sentences, max_chars) = Self::spoken_limits(form);
        sanitize_spoken_briefing(Self::spoken_source(content), max_sentences, max_chars)
    }

    pub fn compose_spoken_script_for_persona_and_tier(
        _project_name: &str,
        content: &BulletinContent,
        persona_id: Option<&str>,
        tier: BroadcastTier,
        form: SummaryForm,
    ) -> String {
        let (max_sentences, max_chars) = spoken_sanitize_limits(persona_id, tier, form);
        sanitize_spoken_briefing(Self::spoken_source(content), max_sentences, max_chars)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::briefing::split_editorial_prompt;
    use crate::triage::{LeadAngle, NarrativePace};

    struct StubTransport {
        prompts_seen: Vec<String>,
        reply: String,
    }

    impl SummaryTransport for StubTransport {
        fn complete(&mut self, _provider: SummaryProvider, prompt: &str, _is_rewrite: bool) -> SummaryCompletionEnvelope {
            self.prompts_seen.push(prompt.to_string());
            SummaryCompletionEnvelope {
                http_status: 200,
                finish_reason: Some("stop".to_string()),
                has_tool_calls: false,
                text: Some(self.reply.clone()),
            }
        }
    }

    #[test]
    fn parses_structured_ab_bulletin_and_caches_by_style_prompt() {
        let mut pipeline = BulletinPipeline::default();
        let mut transport = StubTransport {
            prompts_seen: Vec::new(),
            reply: "标题：静音简报内核与定位器已就绪\n导语：撰稿与合成链路已经解耦，全部离线回归检查顺利通过。\n要点：待确认刘海折叠宽度参数\n口播：搞定啦！桌面简报链路已经切好并全量跑通，就剩刘海折叠宽度等你拍板！".to_string(),
        };
        let job = BulletinJob {
            report_id: "rep-1".to_string(),
            project_name: "sonori".to_string(),
            raw_body: "完成了状态机与测试，待确认宽度。".to_string(),
            task_context: Some("会话轮次=第3轮 | 立项初衷=重构简报 | 本轮指令=加静音模式".to_string()),
            persona_id: Some("huola".to_string()),
            triage_plan: Some(EditorialPlan {
                tier: BroadcastTier::ExecutiveBrief,
                angle: LeadAngle::DecisionFirst,
                pace: NarrativePace::Terse,
                include_mission: false,
                pruned_context: Some("会话轮次=第3轮 | 本轮指令=加静音模式".to_string()),
            }),
            speak_audio: true,
            target_lang: "zh-CN".to_string(),
            form: SummaryForm::Standard,
            style_prompt: "先写风险与待确认事项".to_string(),
            provider: SummaryProvider::Gemini,
        };
        let first = pipeline.refine(&job, &mut transport).expect("valid bulletin");
        assert_eq!(first.headline, "静音简报内核与定位器已就绪");
        assert_eq!(first.highlights, vec!["待确认刘海折叠宽度参数"]);
        assert_eq!(
            first.spoken.as_deref(),
            Some("搞定啦！桌面简报链路已经切好并全量跑通，就剩刘海折叠宽度等你拍板！")
        );
        assert_eq!(transport.prompts_seen.len(), 1);
        let (sys, user) = split_editorial_prompt(&transport.prompts_seen[0]);
        let sys_str = sys.expect("system split");
        assert!(sys_str.contains("先写风险与待确认事项"));
        assert!(sys_str.contains("干练掌柜"));
        assert!(sys_str.contains("直率火辣"));
        assert!(sys_str.contains("口播："));
        assert!(!user.contains("立项初衷="));

        let spoken = BulletinPipeline::compose_spoken_script("sonori", &first, SummaryForm::Standard);
        assert!(!spoken.contains("sonori"));
        assert!(!spoken.contains("快讯"));
        assert!(spoken.contains("等你拍板"));

        let fallback = BulletinPipeline::parse_labeled_bulletin(
            "sonori",
            "桌面播报的链路改造已完成首阶段。全部回归检查均已通过。",
            "zh-CN",
            SummaryForm::Standard,
        )
        .expect("unlabeled fallback");
        assert_eq!(fallback.headline, "桌面播报的链路改造已完成首阶段");
        assert_eq!(fallback.spoken, None);
        assert!(!fallback.headline.contains("sonori"));

        let cached = pipeline.refine(&job, &mut transport).expect("cached");
        assert_eq!(cached, first);
        assert_eq!(transport.prompts_seen.len(), 1);
    }

    #[test]
    fn serious_bulletin_uses_xinwen_lianbo_prompt_and_separate_cache_key() {
        let mut pipeline = BulletinPipeline::default();
        let mut transport = StubTransport {
            prompts_seen: Vec::new(),
            reply: "标题：核心播报链路改造全面落地运行平稳\n导语：据最新工作进展显示，桌面语音工程重点改造取得阶段性积极成效，全套核验指标均符合预期。\n要点：下一步具体实施路径仍有待进一步审定部署\n口播：据最新工作进展显示，当前工程各项重点改造全面落地，整体运行平稳有序，下一步具体实施路径仍有待进一步审定部署。".to_string(),
        };
        let mut job = BulletinJob {
            report_id: "rep-serious-1".to_string(),
            project_name: "sonori".to_string(),
            raw_body: "完成核心改造，下一步方案待审定。".to_string(),
            task_context: Some("会话轮次=第3轮 | 立项初衷=统一风格 | 本轮指令=联调".to_string()),
            persona_id: Some("serious".to_string()),
            triage_plan: Some(EditorialPlan {
                tier: BroadcastTier::XinwenLianbo,
                angle: LeadAngle::DecisionFirst,
                pace: NarrativePace::Conversational,
                include_mission: false,
                pruned_context: Some("会话轮次=第3轮 | 本轮指令=联调".to_string()),
            }),
            speak_audio: true,
            target_lang: "zh-CN".to_string(),
            form: SummaryForm::Standard,
            style_prompt: String::new(),
            provider: SummaryProvider::Openai,
        };

        let serious = pipeline.refine(&job, &mut transport).expect("serious bulletin");
        assert_eq!(
            serious.spoken.as_deref(),
            Some("据最新工作进展显示，当前工程各项重点改造全面落地，整体运行平稳有序，下一步具体实施路径仍有待进一步审定部署。")
        );
        assert_eq!(transport.prompts_seen.len(), 1);
        let (sys, user) = split_editorial_prompt(&transport.prompts_seen[0]);
        let sys = sys.expect("system prompt");
        assert!(sys.contains("《新闻联播》"));
        assert!(sys.contains("新闻联播体卡片导语"));
        assert!(sys.contains("口播："));
        assert!(sys.contains("仍有待进一步审定部署"));
        assert!(!sys.contains("带一句「等你拍板」"));
        assert!(!user.contains("立项初衷="));

        job.persona_id = Some("huola".to_string());
        let _ = pipeline.refine(&job, &mut transport).expect("huola bulletin");
        assert_eq!(transport.prompts_seen.len(), 2);
        let (huola_sys, _) = split_editorial_prompt(&transport.prompts_seen[1]);
        let huola_sys = huola_sys.expect("huola system");
        assert!(huola_sys.contains("干练掌柜"));
        assert!(huola_sys.contains("直率火辣"));
    }

    #[test]
    fn all_seven_broadcast_styles_build_distinct_bulletin_frames() {
        let mut seen = std::collections::BTreeSet::new();
        for style in sonori_contract::BroadcastStyle::ALL {
            let job = BulletinJob {
                report_id: format!("rep-{}", style.slug()),
                project_name: "sonori".to_string(),
                raw_body: "已完成测试，等待确认。".to_string(),
                task_context: None,
                persona_id: Some(style.slug().to_string()),
                triage_plan: None,
                speak_audio: true,
                target_lang: "zh-CN".to_string(),
                form: SummaryForm::Standard,
                style_prompt: String::new(),
                provider: SummaryProvider::Openai,
            };
            let prompt = BulletinPipeline::build_prompt(&job);
            let (sys, _) = split_editorial_prompt(&prompt);
            let sys = sys.expect("system prompt").to_string();
            assert!(
                seen.insert(sys),
                "duplicate bulletin system prompt for {:?}",
                style
            );
        }
        assert_eq!(seen.len(), 7);
    }

    #[test]
    fn bulletin_honors_summary_form_budgets_and_canonicalizes_cache_key() {
        let raw_reply = "标题：链路收口完成\n导语：核心流程已完成验证。次要分支一并核对完毕。\n要点：第一条风险提示\n要点：第二条边界说明\n要点：第三条补充背景\n口播：第一句交代结论。第二句说明耗时。第三句提示风险。第四句补充背景。第五句留作扩展。";

        let short_parsed =
            BulletinPipeline::parse_labeled_bulletin("sonori", raw_reply, "zh-CN", SummaryForm::Short)
                .expect("short bulletin");
        let detailed_parsed = BulletinPipeline::parse_labeled_bulletin(
            "sonori",
            raw_reply,
            "zh-CN",
            SummaryForm::Detailed,
        )
        .expect("detailed bulletin");
        assert_eq!(short_parsed.highlights.len(), 1);
        assert_eq!(detailed_parsed.highlights.len(), 3);
        let short_spoken = short_parsed.spoken.as_deref().expect("short spoken");
        let detailed_spoken = detailed_parsed.spoken.as_deref().expect("detailed spoken");
        assert!(!short_spoken.contains("第三句"));
        assert!(detailed_spoken.contains("第五句"));

        let mut pipeline = BulletinPipeline::default();
        let mut transport = StubTransport {
            prompts_seen: Vec::new(),
            reply: raw_reply.to_string(),
        };
        let mut job = BulletinJob {
            report_id: "rep-cache-canon".to_string(),
            project_name: "sonori".to_string(),
            raw_body: "完成测试。".to_string(),
            task_context: None,
            persona_id: None,
            triage_plan: None,
            speak_audio: true,
            target_lang: "zh-CN".to_string(),
            form: SummaryForm::Short,
            style_prompt: "  保留数字  ".to_string(),
            provider: SummaryProvider::Openai,
        };
        let _ = pipeline.refine(&job, &mut transport).expect("initial refine");
        assert_eq!(transport.prompts_seen.len(), 1);
        assert!(transport.prompts_seen[0].contains("篇幅档位：简短"));

        job.persona_id = Some("standard".to_string());
        job.style_prompt = "保留数字".to_string();
        let _ = pipeline.refine(&job, &mut transport).expect("canonical standard hit");
        assert_eq!(transport.prompts_seen.len(), 1);

        job.persona_id = Some("coquettish".to_string());
        let _ = pipeline.refine(&job, &mut transport).expect("retired alias hit");
        assert_eq!(transport.prompts_seen.len(), 1);

        job.provider = SummaryProvider::Gemini;
        let _ = pipeline.refine(&job, &mut transport).expect("provider miss");
        assert_eq!(transport.prompts_seen.len(), 2);

        job.form = SummaryForm::Detailed;
        let _ = pipeline.refine(&job, &mut transport).expect("form miss");
        assert_eq!(transport.prompts_seen.len(), 3);
        assert!(transport.prompts_seen[2].contains("篇幅档位：详尽"));
    }

    #[test]
    fn executive_brief_and_upbeat_breakthrough_bulletins_and_cache_key_tier() {
        let plan_exec = plan_locally("已完成对比，请确认方案 A 还是方案 B？", None, false);
        let job_exec = BulletinJob {
            report_id: "rep-tier-1".to_string(),
            project_name: "sonori".to_string(),
            raw_body: "已完成对比，请确认方案 A 还是方案 B？".to_string(),
            task_context: None,
            persona_id: None,
            triage_plan: Some(plan_exec),
            speak_audio: true,
            target_lang: "zh-CN".to_string(),
            form: SummaryForm::Standard,
            style_prompt: "保留定量数字".to_string(),
            provider: SummaryProvider::Openai,
        };
        let prompt_exec = BulletinPipeline::build_prompt(&job_exec);
        assert!(prompt_exec.contains(BroadcastTier::ExecutiveBrief.display_name()));
        assert!(prompt_exec.contains("补充风格要求：保留定量数字"));

        let plan_upbeat =
            plan_locally("终于跑通，全部测试通过！", Some("会话轮次=第2轮 | 本轮指令=排障"), false);
        let mut job_upbeat = job_exec.clone();
        job_upbeat.triage_plan = Some(plan_upbeat);
        let prompt_upbeat = BulletinPipeline::build_prompt(&job_upbeat);
        assert!(prompt_upbeat.contains(BroadcastTier::UpbeatBreakthrough.display_name()));

        let content = BulletinContent {
            headline: "标题".to_string(),
            lead: "导语第一句。导语第二句。导语第三句。导语第四句。".to_string(),
            highlights: vec![],
            spoken: None,
        };
        let wire_spoken = BulletinPipeline::compose_spoken_script_for_tier(
            "sonori",
            &content,
            BroadcastTier::WireFlash,
        );
        let (wire_sent, wire_chars) = BroadcastTier::WireFlash.sanitize_limits();
        assert!(wire_spoken.chars().count() <= wire_chars);
        assert!(wire_spoken.split('。').filter(|s| !s.is_empty()).count() <= wire_sent);
    }
}
