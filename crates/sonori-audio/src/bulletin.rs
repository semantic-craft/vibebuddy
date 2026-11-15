use crate::briefing::{
    persona_editorial_cue, sanitize_spoken_briefing, EDITORIAL_PAYLOAD_MARKER,
};
use crate::summary::{SummaryCompletionEnvelope, SummaryError, SummaryPipeline, SummaryTransport};
use crate::tiers::{is_auto_news_desk_persona, pinned_tier_for_persona, BroadcastTier};
use crate::triage::{plan_locally, EditorialPlan};
use sonori_contract::{
    BulletinContent, BulletinStylePreset, SummaryForm, SummaryProvider,
    MAX_BULLETIN_HEADLINE_CHARS, MAX_BULLETIN_HIGHLIGHTS, MAX_BULLETIN_HIGHLIGHT_CHARS,
    MAX_BULLETIN_LEAD_CHARS,
};
use sonori_macos_sys::TextLanguageCheck;
use std::collections::VecDeque;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BulletinCacheKey {
    pub report_id: String,
    pub target_lang: String,
    pub form: SummaryForm,
    pub style_preset: BulletinStylePreset,
    pub style_prompt: String,
    pub persona_id: Option<String>,
    pub tier: Option<BroadcastTier>,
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
    pub style_preset: BulletinStylePreset,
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

    pub fn build_prompt(job: &BulletinJob) -> String {
        let custom = job.style_prompt.trim();
        let style_block = if custom.is_empty() {
            job.style_preset.directive().to_string()
        } else {
            format!("{} 附加偏好：{}", job.style_preset.directive(), custom)
        };
        let computed_plan;
        let plan: &EditorialPlan = if let Some(ref existing) = job.triage_plan {
            existing
        } else {
            computed_plan = plan_locally(&job.raw_body, job.task_context.as_deref(), false);
            &computed_plan
        };
        let persona_cue = persona_editorial_cue(job.persona_id.as_deref(), "");
        let context_line = match plan.pruned_context.as_deref() {
            Some(ctx) => format!("对话脉络：{ctx}\n"),
            None => String::new(),
        };
        let effective_tier = pinned_tier_for_persona(job.persona_id.as_deref()).unwrap_or(plan.tier);
        let uses_news_tier_voice = is_auto_news_desk_persona(job.persona_id.as_deref())
            || pinned_tier_for_persona(job.persona_id.as_deref()).is_some();

        if uses_news_tier_voice && effective_tier == BroadcastTier::XinwenLianbo {
            let mission_cue = if plan.include_mission {
                "背景承接：当前为重要启动节点或阶段性收官汇总，导语须高屋建瓴点明工程总体目标与全局进展，展现扎实推进态势。"
            } else {
                "背景承接：当前为后续推进回合，按《新闻联播》简讯快报规格直奔本轮最新进展、关键突破或待审定事项，不重复开题立意。"
            };
            let spoken_line_spec = if job.speak_audio {
                "\n口播：<中国《新闻联播》整点口播稿，端庄大气、字正腔圆、第三人称客观播报，待决策时以「仍有待进一步审定部署」收束，不使用「本台消息：」前缀，不超过220字>"
            } else {
                ""
            };
            return format!(
                "你是中国中央电视台《新闻联播》桌面要闻总编室主任。请将回报材料编撰为庄重严谨、字正腔圆的《新闻联播》风格纯文本简报。\n\
文风要求：{style_block}\n\
{persona_cue}\n\
{}\n{}\n{mission_cue}\n\
表达禁忌：全程采用客观庄重的第三人称广播书面语与四字格节奏（如「据最新工作进展显示」「各项重点改造全面落地」「整体运行平稳有序」），严禁出现「我」「你」「咱们」「搞定」「等你拍板」「我已为您……」及带冒号的「本台消息：」「快讯：」标签；待决策事项以「仍有待进一步审定部署」收束；将原始目录名、仓库英文名、文件名、代码标识符转为自然中文意思，不提 Antigravity、Codex、Claude、Gemini、Agent、智能体、助手；严格区分已验证事实与计划设想，禁止代码块、反引号或 JSON。\n\
输出格式（只输出以下标签行）：\n\
标题：<36字以内《新闻联播》要闻式单行标题，凝练庄重，直接点明核心进展或待审定事项>\n\
导语：<1至3句庄重凝练的新闻联播体卡片导语，不超过160字>\n\
要点：<可选，一句话说明待审定事项、风险排查或关键边界，不超过56字；无则省略此行>{spoken_line_spec}{EDITORIAL_PAYLOAD_MARKER}\
工作区线索：{}\n目标语言：{}\n{context_line}原始回报：\n{}",
                plan.angle.guidance(),
                plan.pace.guidance(),
                job.project_name,
                job.target_lang,
                job.raw_body
            );
        }

        if uses_news_tier_voice {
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
            return format!(
                "你是桌面工程简报的案头编辑与导播。请将回报材料整理为符合台阶风格的纯文本简报（当前台阶：{}）。\n\
文风要求：{style_block}\n\
{}\n\
{}\n\
{}\n{}\n{mission_cue}\n\
表达禁忌：直陈要点与真实结果，杜绝固定模板与机械开头，禁用「我已为您……」「很高兴为您……」「本台消息」「快讯：」等套话；将原始目录名、仓库英文名、文件名、代码标识符转为自然中文意思，不提 Antigravity、Codex、Claude、Gemini、Agent、智能体、助手；严格区分已验证事实与计划设想，禁止代码块、反引号或 JSON。\n\
输出格式（只输出以下标签行）：\n\
标题：<36字以内单行标题，直接点明核心结论或待决事项>\n\
导语：<1至3句清晰可读的卡片导语，不超过160字>\n\
要点：<可选，一句话说明待确认事项、风险或关键边界，不超过56字；无则省略此行>{spoken_line_spec}{EDITORIAL_PAYLOAD_MARKER}\
工作区线索：{}\n目标语言：{}\n{context_line}原始回报：\n{}",
                effective_tier.display_name(),
                effective_tier.bulletin_editorial_directive(),
                effective_tier.length_budget_directive(),
                plan.angle.guidance(),
                plan.pace.guidance(),
                job.project_name,
                job.target_lang,
                job.raw_body
            );
        }
        let mission_cue = if plan.include_mission {
            "背景承接：当前为启动或阶段汇总节点，可一句话带出立意或整体进展。"
        } else {
            "背景承接：当前为后续推进回合，直奔本轮结论、卡点或待决问题，不重复开题立意。"
        };
        let spoken_line_spec = if job.speak_audio {
            "\n口播：<可选，用于语音直读的自然口语版；标题与导语保持简明易扫读，口播可自然融入人设口吻并在待拍板时带一句「等你拍板」，不超过220字>"
        } else {
            ""
        };

        format!(
            "你是桌面工程简报的中文案头编辑与搭档。请将回报材料整理为简洁清晰的纯文本简报。\n\
文风要求：{style_block}\n\
{persona_cue}\n\
{}\n{}\n{mission_cue}\n\
表达禁忌：直陈要点与真实结果，禁用「我已为您……」「很高兴为您……」「本台消息」「快讯：」等套话；将原始目录名、仓库英文名、文件名、代码标识符转为自然中文意思，不提 Antigravity、Codex、Claude、Gemini、Agent、智能体、助手；严格区分已验证事实与计划设想，禁止代码块、反引号或 JSON。\n\
输出格式（只输出以下标签行）：\n\
标题：<36字以内单行标题，直接点明结论或待决事项>\n\
导语：<1至3句清晰可读的卡片导语，不超过160字>\n\
要点：<可选，一句话说明待确认事项、风险或关键边界，不超过56字；无则省略此行>{spoken_line_spec}{EDITORIAL_PAYLOAD_MARKER}\
工作区线索：{}\n目标语言：{}\n{context_line}原始回报：\n{}",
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
    ) -> Result<BulletinContent, SummaryError> {
        let mut headline = None;
        let mut lead = None;
        let mut highlights = Vec::new();
        let mut spoken = None;

        for line in raw_completion.lines() {
            let clean = line.trim().replace("**", "").replace('`', "");
            let clean = clean.trim();
            if clean.is_empty() { continue; }
            if let Some(h) = strip_label_prefix(clean, &["标题：", "标题:", "Headline:"]) {
                if !h.is_empty() { headline = Some(clamp_chars(h, MAX_BULLETIN_HEADLINE_CHARS)); }
            } else if let Some(l) = strip_label_prefix(clean, &["导语：", "导语:", "Lead:"]) {
                if !l.is_empty() { lead = Some(clamp_chars(l, MAX_BULLETIN_LEAD_CHARS)); }
            } else if let Some(pt) = strip_label_prefix(clean, &["要点：", "要点:", "Highlight:"]) {
                if !pt.is_empty() && highlights.len() < MAX_BULLETIN_HIGHLIGHTS {
                    highlights.push(clamp_chars(pt, MAX_BULLETIN_HIGHLIGHT_CHARS));
                }
            } else if let Some(sp) = strip_label_prefix(clean, &["口播：", "口播:", "Spoken:"]) {
                if !sp.is_empty() {
                    let sanitized = sanitize_spoken_briefing(sp, 4, 240);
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
        let effective_tier = pinned_tier_for_persona(job.persona_id.as_deref())
            .or_else(|| job.triage_plan.as_ref().map(|p| p.tier))
            .unwrap_or(BroadcastTier::WireFlash);
        let key = BulletinCacheKey {
            report_id: job.report_id.clone(),
            target_lang: job.target_lang.clone(),
            form: job.form,
            style_preset: job.style_preset,
            style_prompt: job.style_prompt.clone(),
            persona_id: job.persona_id.clone(),
            tier: Some(effective_tier),
            include_mission: job.triage_plan.as_ref().map(|p| p.include_mission),
            speak_audio: job.speak_audio,
        };
        if let Some((_, cached)) = self.cache.iter().find(|(k, _)| k == &key) {
            return Ok(cached.clone());
        }
        let raw = Self::extract_envelope_text(&transport.complete(job.provider, &Self::build_prompt(job), false))?;
        let parsed = Self::parse_labeled_bulletin(&job.project_name, &raw, &job.target_lang)?;
        if self.cache.len() >= Self::CACHE_CAPACITY { self.cache.pop_front(); }
        self.cache.push_back((key, parsed.clone()));
        Ok(parsed)
    }

    pub fn compose_spoken_script_for_tier(
        _project_name: &str,
        content: &BulletinContent,
        tier: BroadcastTier,
    ) -> String {
        let source = content
            .spoken
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&content.lead);
        let (max_sentences, max_chars) = tier.sanitize_limits();
        sanitize_spoken_briefing(source, max_sentences, max_chars)
    }

    pub fn compose_spoken_script(project_name: &str, content: &BulletinContent) -> String {
        Self::compose_spoken_script_for_tier(project_name, content, BroadcastTier::XinwenLianbo)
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
            style_preset: BulletinStylePreset::Custom,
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
        assert!(sys.expect("system split").contains("先写风险与待确认事项"));
        assert!(sys.expect("persona split").contains("直率火辣"));
        assert!(sys.expect("spoken split").contains("口播："));
        assert!(!user.contains("立项初衷="));

        let spoken = BulletinPipeline::compose_spoken_script("sonori", &first);
        assert!(!spoken.contains("sonori"));
        assert!(!spoken.contains("快讯"));
        assert!(spoken.contains("等你拍板"));

        let fallback = BulletinPipeline::parse_labeled_bulletin(
            "sonori",
            "桌面播报的链路改造已完成首阶段。全部回归检查均已通过。",
            "zh-CN",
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
            style_preset: BulletinStylePreset::Wire,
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
        assert!(huola_sys.expect("huola system").contains("直率火辣"));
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
            style_preset: BulletinStylePreset::ActionBrief,
            style_prompt: String::new(),
            provider: SummaryProvider::Openai,
        };
        let prompt_exec = BulletinPipeline::build_prompt(&job_exec);
        assert!(prompt_exec.contains(BroadcastTier::ExecutiveBrief.display_name()));

        let plan_upbeat = plan_locally("终于跑通，全部测试通过！", Some("会话轮次=第2轮 | 本轮指令=排障"), false);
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
        let wire_spoken = BulletinPipeline::compose_spoken_script_for_tier("sonori", &content, BroadcastTier::WireFlash);
        let (wire_sent, wire_chars) = BroadcastTier::WireFlash.sanitize_limits();
        assert!(wire_spoken.chars().count() <= wire_chars);
        assert!(wire_spoken.split('。').filter(|s| !s.is_empty()).count() <= wire_sent);
    }
}
