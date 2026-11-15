use crate::style_specs::{explicit_style_spec, xinwen_lianbo_spec};
use crate::summary::SummaryJob;
use crate::tiers::{pinned_tier_for_persona, BroadcastTier};
use crate::triage::{plan_locally, EditorialPlan};
use sonori_contract::{BroadcastStyle, SummaryForm};
use sonori_macos_sys::TextLanguageCheck;

pub const EDITORIAL_PAYLOAD_MARKER: &str = "\n\n=== 回报材料 ===\n";

pub fn split_editorial_prompt(prompt: &str) -> (Option<&str>, &str) {
    match prompt.split_once(EDITORIAL_PAYLOAD_MARKER) {
        Some((system, user)) if !system.trim().is_empty() => (Some(system.trim()), user.trim()),
        _ => (None, prompt),
    }
}

fn append_custom_hint(base: &str, custom: &str) -> String {
    let trimmed = custom.trim();
    if trimmed.is_empty() {
        base.to_string()
    } else {
        format!("{base}\n补充风格要求：{trimmed}")
    }
}

pub fn build_broadcast_briefing_prompt(job: &SummaryJob) -> String {
    let workspace_hint = if job.speaker_title.trim().is_empty() {
        "桌面工程事项"
    } else {
        job.speaker_title.trim()
    };
    let computed_plan;
    let plan: &EditorialPlan = if let Some(ref existing) = job.triage_plan {
        existing
    } else {
        let raw_ctx = (!job.task_context.trim().is_empty()).then_some(job.task_context.as_str());
        computed_plan = plan_locally(&job.raw_body, raw_ctx, false);
        &computed_plan
    };

    let style = BroadcastStyle::from_persisted_opt(job.persona_id.as_deref());
    let effective_tier = pinned_tier_for_persona(job.persona_id.as_deref()).unwrap_or(plan.tier);
    let active_spec = explicit_style_spec(style).or_else(|| {
        (effective_tier == BroadcastTier::XinwenLianbo).then_some(xinwen_lianbo_spec())
    });
    let context_line = match plan.pruned_context.as_deref() {
        Some(ctx) => format!("对话脉络：{ctx}\n"),
        None => String::new(),
    };
    let primary = TextLanguageCheck::normalize_primary_subtag(&job.target_lang).unwrap_or_default();

    if primary == "ja" {
        let ja_budget = match job.form {
            SummaryForm::Short => "2文以内かつ合計150文字以内",
            SummaryForm::Standard => "3文以内かつ合計360文字以内",
            SummaryForm::Detailed => "5文以内かつ合計800文字以内",
        };
        let (role_frame, style_cue) = match active_spec {
            Some(spec) => (
                spec.spoken_role_frame.to_string(),
                append_custom_hint(spec.spoken_style_cue, &job.persona_prompt),
            ),
            None => (
                format!(
                    "你是现代专业新闻主播与电台案头编辑（当前台阶：{}）。",
                    effective_tier.display_name()
                ),
                append_custom_hint(effective_tier.spoken_editorial_directive(), &job.persona_prompt),
            ),
        };
        return format!(
            "{role_frame}\n\
次の報告を {ja_budget} の自然な日本語の話し言葉で出力してください（下記の文体・口調設定を日本語の語気と語彙に反映すること）。\n\
{style_cue}\n\
{}\n{}\n\
ディレクトリ名・ファイル名・コード識別子やAIアシスタント名（Antigravity、Codex、Claude、Gemini、Agent等）は読み上げず、「速報：」などの前置きやMarkdown・JSONは出力しないでください。確認待ちがあれば文末で確認を促してください。{EDITORIAL_PAYLOAD_MARKER}\
工作区线索：{workspace_hint}\n目标语言：{}\n{context_line}本轮回报原文：\n{}",
            plan.angle.guidance(),
            plan.pace.guidance(),
            job.target_lang,
            job.raw_body
        );
    }

    if let Some(spec) = active_spec {
        let length_budget = if effective_tier == BroadcastTier::XinwenLianbo {
            match job.form {
                SummaryForm::Short => {
                    "篇幅紧凑凝练（1 至 2 句简讯快报，中文约 50 至 130 字，直切核心进展或待审定事项）"
                }
                SummaryForm::Standard => BroadcastTier::XinwenLianbo.length_budget_directive(),
                SummaryForm::Detailed => {
                    "篇幅充分有条理（4 至 6 句展开，中文约 180 至 320 字，覆盖全局成效、依据与待部署规划）"
                }
            }
        } else {
            match job.form {
                SummaryForm::Short => {
                    "篇幅紧凑自然（通常 1 至 3 句，中文约 40 至 140 字，说清重点即可，不硬凑字数）"
                }
                SummaryForm::Standard => {
                    "篇幅适中连贯（2 至 4 句自然口语，中文约 70 至 200 字，交代结论与依据）"
                }
                SummaryForm::Detailed => {
                    "篇幅充分有条理（3 至 6 句展开，中文约 140 至 340 字，覆盖结论、依据与风险边界）"
                }
            }
        };
        let style_cue = append_custom_hint(spec.spoken_style_cue, &job.persona_prompt);
        let mission_cue = if plan.include_mission {
            spec.spoken_mission_turn1
        } else {
            spec.spoken_mission_followup
        };
        return format!(
            "{}\n\
{length_budget}\n\
{style_cue}\n\
{}\n{}\n{mission_cue}\n\
表达准则：\n\
{}{EDITORIAL_PAYLOAD_MARKER}\
工作区线索：{workspace_hint}\n目标语言：{}\n{context_line}本轮回报原文：\n{}",
            spec.spoken_role_frame,
            plan.angle.guidance(),
            plan.pace.guidance(),
            spec.spoken_rules,
            job.target_lang,
            job.raw_body
        );
    }

    let length_budget = match job.form {
        SummaryForm::Short => match effective_tier {
            BroadcastTier::WireFlash
            | BroadcastTier::ExecutiveBrief
            | BroadcastTier::UpbeatBreakthrough => effective_tier.length_budget_directive(),
            BroadcastTier::EveningDesk | BroadcastTier::XinwenLianbo => {
                "篇幅紧凑自然（简短档：压在 1 至 2 句，中文约 40 至 120 字，直报核心结论与边界）"
            }
        },
        SummaryForm::Standard => effective_tier.length_budget_directive(),
        SummaryForm::Detailed => {
            "篇幅充分有条理（3 至 6 句展开，中文约 140 至 340 字，覆盖结论、依据与风险边界）"
        }
    };
    let tier_cue = append_custom_hint(effective_tier.spoken_editorial_directive(), &job.persona_prompt);
    let mission_cue = if plan.include_mission {
        "背景承接：当前为启动或阶段总结节点，可顺带一句话点明整体推进脉络或立意。"
    } else {
        "背景承接：已进入后续推进回合，直接切入本轮新结论、卡点或待确认问题，勿复述早期背景。"
    };
    let breakthrough_cue = if effective_tier == BroadcastTier::UpbeatBreakthrough {
        "\n- 攻坚捷报：以朝气昂扬的积极精气神报道突破进展，严禁使用机械的「围绕……」固定套路开头，绝不捏造未运行的测试；若仍有排查事项，以积极进取口吻呈现。"
    } else {
        ""
    };

    format!(
        "你是现代专业新闻主播与电台案头编辑。请将回报材料编撰为适合直读口播的专业新闻台阶播报稿（当前台阶：{}）。\n\
{length_budget}\n\
{tier_cue}\n\
{}\n{}\n{mission_cue}\n\
表达准则：\n\
- 起首句式直奔核心（最新结果、突破成果、卡点或待拍板事项），随内容自然变化，切忌机械套用固定开头，严禁在句首添加「本台消息：」「快讯：」等标签，禁用「我已为您……」「很高兴为您……」「简报如下」等客服腔套话。\n\
- 遇到需要用户确认或选择方案时，结尾可自然带上一句「等你拍板」或给出明确行动建议；遇到阻塞或报错时客观交代边界。{breakthrough_cue}\n\
- 将原始目录名、文件名、函数/类型标识符与命令参数转译为自然业务或工程表述，不提 Antigravity、Codex、Claude、Gemini、Agent、智能体、助手。\n\
- 严格区分已验证事实与设想，仅输出纯文本口播稿，禁用 Markdown、列表符号、反引号或 JSON。{EDITORIAL_PAYLOAD_MARKER}\
工作区线索：{workspace_hint}\n目标语言：{}\n{context_line}本轮回报原文：\n{}",
        effective_tier.display_name(),
        plan.angle.guidance(),
        plan.pace.guidance(),
        job.target_lang,
        job.raw_body
    )
}

pub fn sanitize_spoken_briefing(raw_text: &str, max_sentences: usize, max_chars: usize) -> String {
    let without_fences = strip_fenced_code_blocks(raw_text);
    let mut cleaned_lines = Vec::new();
    for line in without_fences.lines() {
        let mut s = line.trim();
        for marker in ["### ", "## ", "# ", "- ", "* "] {
            if let Some(rest) = s.strip_prefix(marker) {
                s = rest.trim_start();
                break;
            }
        }
        if !s.is_empty() {
            cleaned_lines.push(s);
        }
    }
    let inline_clean = cleaned_lines.join(" ").replace("**", "").replace('`', "");
    let collapsed = inline_clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let stripped = strip_mechanical_prefixes(&collapsed);
    if stripped.is_empty() {
        return "本轮事项已处理完毕。".to_string();
    }

    let sentences: Vec<String> = split_spoken_sentences(stripped)
        .into_iter()
        .take(max_sentences.max(1))
        .collect();
    if sentences.is_empty() {
        return "本轮事项已处理完毕。".to_string();
    }

    let joined = join_spoken_sentences(&sentences);
    let char_budget = max_chars.max(16);
    if joined.chars().count() <= char_budget {
        return joined;
    }

    let mut fitted = Vec::new();
    for sentence in &sentences {
        let mut next = fitted.clone();
        next.push(sentence.clone());
        if join_spoken_sentences(&next).chars().count() <= char_budget {
            fitted.push(sentence.clone());
        } else {
            break;
        }
    }
    if !fitted.is_empty() {
        return join_spoken_sentences(&fitted);
    }

    let mut truncated: String = sentences[0].chars().take(char_budget.saturating_sub(1)).collect();
    while truncated
        .chars()
        .last()
        .is_some_and(|c| c.is_whitespace() || matches!(c, '，' | ',' | '、' | '；' | ';'))
    {
        truncated.pop();
    }
    if truncated.is_empty() {
        return "本轮事项已处理完毕。".to_string();
    }
    let term = if contains_cjk(&truncated) { '。' } else { '.' };
    if !truncated.ends_with(['。', '！', '？', '.', '!', '?']) {
        truncated.push(term);
    }
    truncated
}

fn strip_fenced_code_blocks(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(open_idx) = rest.find("```") {
        out.push_str(&rest[..open_idx]);
        let after_open = &rest[open_idx + 3..];
        let Some(close_idx) = after_open.find("```") else { return out };
        out.push(' ');
        rest = &after_open[close_idx + 3..];
    }
    out.push_str(rest);
    out
}

fn strip_mechanical_prefixes(mut text: &str) -> &str {
    loop {
        let trimmed = text.trim();
        let mut next_opt: Option<&str> = None;
        for label in ["本台消息", "快讯", "简报", "播报"] {
            if let Some(after) = trimmed.strip_prefix(label) {
                if let Some(rest) = after.trim_start().strip_prefix(['：', ':', '，', ',']) {
                    next_opt = Some(rest.trim_start());
                    break;
                }
            }
        }
        if next_opt.is_none() {
            for tag in ["快讯", "简报"] {
                if let Some(pos) = trimmed.find(tag) {
                    let lead = trimmed[..pos].trim();
                    let after = &trimmed[pos + tag.len()..];
                    let lead_chars = lead.chars().count();
                    if (1..=28).contains(&lead_chars)
                        && !lead.contains(['。', '！', '？', '，', ',', '.', '!', '?'])
                    {
                        if let Some(rest) = after.strip_prefix(['，', ',', '：', ':']) {
                            next_opt = Some(rest.trim_start());
                            break;
                        }
                    }
                }
            }
        }
        match next_opt {
            Some(rest) if rest.len() < trimmed.len() => text = rest,
            _ => return trimmed,
        }
    }
}

fn split_spoken_sentences(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut sentences = Vec::new();
    let mut current = String::new();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        current.push(ch);
        let is_cjk_end = matches!(ch, '。' | '！' | '？' | '!' | '?');
        let is_ascii_dot_end =
            ch == '.' && chars.get(i + 1).is_none_or(|next| next.is_whitespace());
        if is_cjk_end || is_ascii_dot_end {
            while let Some(&quote) = chars.get(i + 1) {
                if matches!(quote, '”' | '」' | '』' | '"' | '\'') {
                    current.push(quote);
                    i += 1;
                } else {
                    break;
                }
            }
            let seg = current.trim();
            if !seg.is_empty() {
                sentences.push(seg.to_string());
            }
            current.clear();
        }
        i += 1;
    }
    let tail = current.trim();
    if !tail.is_empty() {
        let mut owned = tail.to_string();
        owned.push(if contains_cjk(&owned) { '。' } else { '.' });
        sentences.push(owned);
    }
    sentences
}

fn join_spoken_sentences(sentences: &[String]) -> String {
    let mut out = String::new();
    for s in sentences {
        if !out.is_empty()
            && out.ends_with(['.', '!', '?'])
            && s.chars().next().is_some_and(|c| c.is_ascii())
        {
            out.push(' ');
        }
        out.push_str(s);
    }
    out
}

fn contains_cjk(text: &str) -> bool {
    text.chars().any(|c| {
        ('\u{3040}'..='\u{30FF}').contains(&c)
            || ('\u{3400}'..='\u{9FFF}').contains(&c)
            || ('\u{AC00}'..='\u{D7AF}').contains(&c)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::triage::{LeadAngle, NarrativePace};
    use sonori_contract::SummaryProvider;

    fn sample_job(
        persona_id: Option<&str>,
        task_context: &str,
        triage_plan: Option<EditorialPlan>,
    ) -> SummaryJob {
        SummaryJob {
            report_id: "rep-serious".into(),
            speaker_title: "桌面语音工程".into(),
            is_opening: false,
            manual_retry: false,
            raw_body: "已完成核心链路改造，备选方案待确认。".into(),
            task_context: task_context.into(),
            persona_prompt: String::new(),
            persona_id: persona_id.map(str::to_string),
            triage_plan,
            reading_mode_original_language: false,
            target_lang: "zh-CN".into(),
            voice_locale: Some("zh-CN".into()),
            form: SummaryForm::Standard,
            primary_provider: SummaryProvider::Openai,
            fallback_provider: None,
            cancelled: false,
        }
    }

    #[test]
    fn serious_persona_uses_authentic_xinwen_lianbo_turn1_and_followup_prompts() {
        let turn1_ctx = "会话轮次=第1轮 | 立项初衷=重塑新闻播报风格 | 本轮指令=启动改造";
        let turn1_plan = EditorialPlan {
            tier: BroadcastTier::XinwenLianbo,
            angle: LeadAngle::ProgressSummary,
            pace: NarrativePace::Conversational,
            include_mission: true,
            pruned_context: Some(turn1_ctx.into()),
        };
        let prompt1 =
            build_broadcast_briefing_prompt(&sample_job(Some("serious"), turn1_ctx, Some(turn1_plan)));
        let (sys1, user1) = split_editorial_prompt(&prompt1);
        let sys1 = sys1.expect("system prompt");
        assert!(sys1.contains("《新闻联播》"));
        assert!(sys1.contains("四字格节奏"));
        assert!(sys1.contains("严禁出现"));
        assert!(sys1.contains("第三人称宏观叙事"));
        assert!(!sys1.contains("带上一句「等你拍板」"));
        assert!(user1.contains("立项初衷=重塑新闻播报风格"));

        let turn3_ctx = "会话轮次=第3轮 | 立项初衷=重塑新闻播报风格 | 已完成脉络=第1轮:定稿；第2轮:联调 | 本轮指令=确认方案";
        let turn3_plan =
            plan_locally("已完成备选方案比选，是否按方案 A 部署？", Some(turn3_ctx), false);
        assert_eq!(turn3_plan.angle, LeadAngle::DecisionFirst);
        assert!(!turn3_plan.include_mission);
        let prompt3 =
            build_broadcast_briefing_prompt(&sample_job(Some("serious"), turn3_ctx, Some(turn3_plan)));
        let (sys3, user3) = split_editorial_prompt(&prompt3);
        let sys3 = sys3.expect("system prompt");
        assert!(sys3.contains("简讯快报"));
        assert!(sys3.contains("仍有待进一步审定部署"));
        assert!(!sys3.contains("带上一句「等你拍板」"));
        assert!(!user3.contains("立项初衷="));
        assert!(!user3.contains("已完成脉络="));
    }

    #[test]
    fn broadcast_tier_prompts_and_character_preservation() {
        let mut job_wire = sample_job(None, "", Some(plan_locally("更新完成。", None, true)));
        job_wire.persona_prompt = "先说结论".into();
        let prompt_wire = build_broadcast_briefing_prompt(&job_wire);
        assert!(prompt_wire.contains(BroadcastTier::WireFlash.display_name()));
        assert!(prompt_wire.contains("补充风格要求：先说结论"));

        let job_breakthrough = sample_job(
            Some("breakthrough"),
            "会话轮次=第2轮 | 本轮指令=修复报错",
            Some(plan_locally(
                "报错已解决，全绿通过！",
                Some("会话轮次=第2轮 | 本轮指令=修复报错"),
                false,
            )),
        );
        let prompt_bt = build_broadcast_briefing_prompt(&job_breakthrough);
        assert!(prompt_bt.contains(BroadcastTier::UpbeatBreakthrough.display_name()));
        assert!(prompt_bt.contains("攻坚捷报"));

        let job_reviewer = sample_job(Some("reviewer"), "", None);
        let prompt_rev = build_broadcast_briefing_prompt(&job_reviewer);
        assert!(prompt_rev.contains("代码评审专家"));
        assert!(prompt_rev.contains("毒舌主审"));
        assert!(!prompt_rev.contains("《新闻联播》"));

        let job_butler = sample_job(Some("butler"), "", None);
        let prompt_butler = build_broadcast_briefing_prompt(&job_butler);
        assert!(prompt_butler.contains("高级事务管家"));
        assert!(prompt_butler.contains("体面管家"));

        let job_huola = sample_job(Some("huola"), "", None);
        let prompt_huola = build_broadcast_briefing_prompt(&job_huola);
        assert!(prompt_huola.contains("直率火辣"));
        assert!(prompt_huola.contains("干练掌柜"));
    }

    #[test]
    fn sanitize_spoken_briefing_strips_mechanical_prefix_and_keeps_xinwen_prose() {
        let raw = "本台消息：据最新工作进展显示，当前工程各项重点改造已全面落地，整体运行平稳有序。";
        let cleaned = sanitize_spoken_briefing(raw, 4, 200);
        assert!(!cleaned.contains("本台消息："));
        assert_eq!(
            cleaned,
            "据最新工作进展显示，当前工程各项重点改造已全面落地，整体运行平稳有序。"
        );
    }

    #[test]
    fn all_seven_styles_render_distinct_spoken_frames_and_inject_custom_hint() {
        let mut seen = std::collections::BTreeSet::new();
        for style in sonori_contract::BroadcastStyle::ALL {
            let mut job = sample_job(Some(style.slug()), "", None);
            job.persona_prompt = "先说风险再说耗时".into();
            let prompt = build_broadcast_briefing_prompt(&job);
            let (sys, _) = split_editorial_prompt(&prompt);
            let sys = sys.expect("system prompt").to_string();
            assert!(sys.contains("补充风格要求：先说风险再说耗时"));
            assert!(seen.insert(sys), "duplicate spoken frame for {:?}", style);
        }
        assert_eq!(seen.len(), 7);
    }

    #[test]
    fn japanese_briefing_prompt_reflects_all_seven_styles_custom_hint_and_budget() {
        let mut seen = std::collections::BTreeSet::new();
        for style in sonori_contract::BroadcastStyle::ALL {
            let mut job = sample_job(Some(style.slug()), "", None);
            job.target_lang = "ja-JP".into();
            job.form = SummaryForm::Short;
            job.persona_prompt = "リスクを先に伝える".into();
            let prompt = build_broadcast_briefing_prompt(&job);
            let (sys, _) = split_editorial_prompt(&prompt);
            let sys = sys.expect("ja system prompt").to_string();
            assert!(sys.contains("2文以内かつ合計150文字以内"));
            assert!(sys.contains("补充风格要求：リスクを先に伝える"));
            assert!(seen.insert(sys), "duplicate ja frame for {:?}", style);
        }
        assert_eq!(seen.len(), 7);
    }
}
