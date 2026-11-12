use crate::summary::{SummaryCompletionEnvelope, SummaryError, SummaryPipeline, SummaryTransport};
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulletinJob {
    pub report_id: String,
    pub project_name: String,
    pub raw_body: String,
    pub task_context: Option<String>,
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
        format!(
            "你是桌面工程广播简报编辑。请结合工作区线索与跨轮次对话脉络，将本轮回报整理为结构化纯文本简报，自然串联正在推进什么事项、追求什么目标（立项初衷）、整体进展如何以及刚刚完成哪一步（或待确认事项）。\n工作区线索：{}\n目标语言：{}\n对话脉络：{}\n文风要求：{}\n播报禁忌：严禁出现原始目录名、仓库英文名、文件名、代码标识符，严禁出现 Antigravity、反重力、Codex、Claude、Gemini、Agent、智能体、助手等称谓，严禁前置「快讯：」等机械标签；严格区分已验证结果与计划设想，禁止输出代码块、反引号或 JSON。\n输出格式（只输出以下 2 至 4 行纯文本，每行以固定标签开头）：\n标题：<36字以内单行新闻标题，点明所做事项与核心进展，不含原始目录名或智能体名>\n导语：<2至3句自然口语播报稿，交代事项、目标初衷、整体态势与刚完成步骤，不超过160字>\n要点：<可选，一句话说明待确认事项、风险或关键边界，不超过56字；无则省略此行>\n\n原始回报：\n{}",
            job.project_name,
            job.target_lang,
            job.task_context.as_deref().unwrap_or("单轮会话"),
            style_block,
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
            }
        }

        let content = if let (Some(headline), Some(lead)) = (headline, lead) {
            BulletinContent { headline, lead, highlights }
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
            style_preset: job.style_preset,
            style_prompt: job.style_prompt.clone(),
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

    pub fn compose_spoken_script(_project_name: &str, content: &BulletinContent) -> String {
        crate::briefing::sanitize_spoken_briefing(
            &content.lead,
            crate::summary::SummaryLengthValidator::MAX_NEWS_SENTENCES,
            240,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            reply: "标题：完成静音简报内核与定位器改造\n导语：围绕桌面播报体验的静音简报改造已完成撰稿与合成解耦，全部回归检查顺利通过。\n要点：待确认刘海折叠宽度参数".to_string(),
        };
        let job = BulletinJob {
            report_id: "rep-1".to_string(),
            project_name: "sonori".to_string(),
            raw_body: "完成了状态机与测试。".to_string(),
            task_context: Some("本轮指令=加静音模式".to_string()),
            target_lang: "zh-CN".to_string(),
            form: SummaryForm::Standard,
            style_preset: BulletinStylePreset::Custom,
            style_prompt: "先写风险与待确认事项".to_string(),
            provider: SummaryProvider::Gemini,
        };
        let first = pipeline.refine(&job, &mut transport).expect("valid bulletin");
        assert_eq!(first.headline, "完成静音简报内核与定位器改造");
        assert_eq!(first.highlights, vec!["待确认刘海折叠宽度参数"]);
        assert_eq!(transport.prompts_seen.len(), 1);
        assert!(transport.prompts_seen[0].contains("先写风险与待确认事项"));

        let spoken = BulletinPipeline::compose_spoken_script("sonori", &first);
        assert!(!spoken.contains("sonori"));
        assert!(!spoken.contains("快讯"));

        let fallback = BulletinPipeline::parse_labeled_bulletin(
            "sonori",
            "围绕桌面播报的链路改造已完成首阶段。全部回归检查均已通过。",
            "zh-CN",
        )
        .expect("unlabeled fallback");
        assert_eq!(fallback.headline, "围绕桌面播报的链路改造已完成首阶段");
        assert!(!fallback.headline.contains("sonori"));

        let cached = pipeline.refine(&job, &mut transport).expect("cached");
        assert_eq!(cached, first);
        assert_eq!(transport.prompts_seen.len(), 1);
    }
}
