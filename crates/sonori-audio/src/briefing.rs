use crate::summary::SummaryJob;
use crate::triage::{plan_locally, EditorialPlan};
use sonori_contract::SummaryForm;
use sonori_macos_sys::TextLanguageCheck;

pub const EDITORIAL_PAYLOAD_MARKER: &str = "\n\n=== 回报材料 ===\n";

pub fn split_editorial_prompt(prompt: &str) -> (Option<&str>, &str) {
    match prompt.split_once(EDITORIAL_PAYLOAD_MARKER) {
        Some((system, user)) if !system.trim().is_empty() => (Some(system.trim()), user.trim()),
        _ => (None, prompt),
    }
}

pub fn is_xinwen_lianbo_persona(persona_id: Option<&str>) -> bool {
    matches!(persona_id.map(str::trim), Some("serious"))
}

pub fn persona_editorial_cue(persona_id: Option<&str>, custom_hint: &str) -> String {
    let custom = custom_hint.trim();
    let base = match persona_id.map(str::trim).filter(|s| !s.is_empty()) {
        None | Some("standard") | Some("default") => "",
        Some("serious") => "播音人设：中国中央电视台《新闻联播》资深主播与主任编辑——端庄宏阔、字正腔圆、庄重铿锵、客观权威，用凝练典雅的广播书面语播报进展。",
        Some("sajiao") => "人设语气：带点软糯撒娇求夸的小语气，轻松亲近、尾音活泼，但不含糊结论与风险。",
        Some("coquettish") => "人设语气：清甜轻快、带一点小俏皮的搭档口吻，点到为止，结论照样干净利落。",
        Some("sultry") => "人设语气：慵懒松弛、温和带点轻熟俏皮的私聊口吻，语速从容不拖沓。",
        Some("huola") => "人设语气：直率火辣、热情果断、带点打趣的热切口吻，直击重点不绕弯。",
        Some("shape.action") | Some("shape-action") => "人设语气：行动优先，第一句话就直接点明用户接下来能做的动作或要拍板的选项。",
        Some(other) => {
            if custom.is_empty() {
                return format!("人设语气：体现「{other}」性格色彩的自然中文口语，事实务必准确。");
            }
            ""
        }
    };

    match (base.is_empty(), custom.is_empty()) {
        (true, true) => "人设语气：像并肩推进工作的中文伙伴兼案头编辑，自然、清醒、干脆。".to_string(),
        (false, true) => base.to_string(),
        (true, false) => format!("人设语气：{custom}"),
        (false, false) => format!("{base} 补充风格：{custom}"),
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

    let persona_cue = persona_editorial_cue(job.persona_id.as_deref(), &job.persona_prompt);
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
        return format!(
            "あなたは作業パートナー兼デスク編集者です。次の報告を {ja_budget} の自然な日本語の話し言葉で出力してください。\n\
{}\n{}\n\
ディレクトリ名・ファイル名・コード識別子やAIアシスタント名（Antigravity、Codex、Claude、Gemini、Agent等）は読み上げず、「速報：」などの前置きやMarkdown・JSONは出力しないでください。確認待ちがあれば文末で確認を促してください。{EDITORIAL_PAYLOAD_MARKER}\
工作区线索：{workspace_hint}\n目标语言：{}\n{context_line}本轮回报原文：\n{}",
            plan.angle.guidance(),
            plan.pace.guidance(),
            job.target_lang,
            job.raw_body
        );
    }

    let length_budget = match job.form {
        SummaryForm::Short => "篇幅紧凑自然（通常 1 至 3 句，中文约 40 至 140 字，说清重点即可，不硬凑字数）",
        SummaryForm::Standard => "篇幅适中连贯（2 至 4 句自然口语，中文约 70 至 200 字，交代结论与依据）",
        SummaryForm::Detailed => "篇幅充分有条理（3 至 6 句展开，中文约 140 至 340 字，覆盖结论、依据与风险边界）",
    };
    if is_xinwen_lianbo_persona(job.persona_id.as_deref()) {
        let mission_cue = if plan.include_mission {
            "背景承接：当前为重要启动节点或阶段性收官汇总，导语须高屋建瓴点明工程总体目标与全局进展，展现扎实推进态势。"
        } else {
            "背景承接：当前为后续推进回合，按《新闻联播》简讯快报规格直切本轮最新进展、关键突破或待审定事项，不重复前期立项背景。"
        };
        return format!(
            "你是中国中央电视台《新闻联播》资深整点播音员与主任编辑。请将当前工程回报编撰成端庄大气、字正腔圆、可直接整点口播的《新闻联播》风格纯文本播报稿。\n\
{length_budget}\n\
{persona_cue}\n\
{}\n{}\n{mission_cue}\n\
表达准则：\n\
- 自然运用《新闻联播》庄重典雅的广播书面语与四字格节奏（如「据最新工作进展显示」「最新核验结果表明」「各项重点改造全面落地」「整体运行平稳有序」「取得阶段性积极成效」「各项指标均符合预期」），起首句式应随内容自然变化，切忌每条都机械套用同一个开头，也禁止在句首加带冒号的「本台消息：」「快讯：」标签。\n\
- 全程使用客观庄重的第三人称宏观叙事，严禁出现「我」「你」「咱们」「搞定啦」「等你拍板」「我已为您……」等私聊搭档词或客服腔。\n\
- 遇到报错或阻塞时客观沉稳通报（「核查发现，当前某环节仍存在异常阻滞，相关排查处置工作正抓紧推进」）；需要用户确认或选择方案时，以庄重审定语收束（「目前相关备选方案已完成论证比选，下一步具体实施路径仍有待进一步审定部署」）。\n\
- 将原始目录名、文件名、函数/类型标识符与命令参数化为典雅自然的中文工程表述，不提 Antigravity、Codex、Claude、Gemini、Agent、智能体、助手；严格区分已验证事实与后续规划，仅输出纯文本播报稿，禁用 Markdown、列表符号、反引号或 JSON。{EDITORIAL_PAYLOAD_MARKER}\
工作区线索：{workspace_hint}\n目标语言：{}\n{context_line}本轮回报原文：\n{}",
            plan.angle.guidance(),
            plan.pace.guidance(),
            job.target_lang,
            job.raw_body
        );
    }
    let mission_cue = if plan.include_mission {
        "背景承接：当前为启动或阶段总结节点，可顺带一句话点明整体推进脉络或立意。"
    } else {
        "背景承接：已进入后续推进回合，直接切入本轮新结论、卡点或待确认问题，勿复述早期背景。"
    };

    format!(
        "你是用户并肩推进工作时的中文口语搭档兼案头编辑。请将回报材料转成好听、自然、直接能念出来的纯文本口播稿。\n\
{length_budget}\n\
{persona_cue}\n\
{}\n{}\n{mission_cue}\n\
表达准则：\n\
- 第一句直接给出结论、发现或待决策问题；禁用「我已为您……」「很高兴为您……」「本台消息」「简报如下」「快讯：」等客服腔或播音腔套话。\n\
- 若需要用户确认或做选择，结尾可以自然带上一句「等你拍板」或直接抛给用户决定。\n\
- 将原始目录名、文件名、函数/类型标识符与命令参数转译为自然业务或工程意思，不提 Antigravity、Codex、Claude、Gemini、Agent、智能体、助手。\n\
- 严格区分已验证事实与设想，仅输出纯文本播报稿，禁用 Markdown、列表符号、反引号或 JSON。{EDITORIAL_PAYLOAD_MARKER}\
工作区线索：{workspace_hint}\n目标语言：{}\n{context_line}本轮回报原文：\n{}",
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

    fn sample_job(persona_id: Option<&str>, task_context: &str, triage_plan: Option<EditorialPlan>) -> SummaryJob {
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
            angle: LeadAngle::ProgressSummary,
            pace: NarrativePace::Conversational,
            include_mission: true,
            pruned_context: Some(turn1_ctx.into()),
        };
        let prompt1 = build_broadcast_briefing_prompt(&sample_job(Some("serious"), turn1_ctx, Some(turn1_plan)));
        let (sys1, user1) = split_editorial_prompt(&prompt1);
        let sys1 = sys1.expect("system prompt");
        assert!(sys1.contains("《新闻联播》"));
        assert!(sys1.contains("四字格节奏"));
        assert!(sys1.contains("严禁出现"));
        assert!(sys1.contains("第三人称宏观叙事"));
        assert!(!sys1.contains("带上一句「等你拍板」"));
        assert!(user1.contains("立项初衷=重塑新闻播报风格"));

        let turn3_ctx = "会话轮次=第3轮 | 立项初衷=重塑新闻播报风格 | 已完成脉络=第1轮:定稿；第2轮:联调 | 本轮指令=确认方案";
        let turn3_plan = plan_locally("已完成备选方案比选，是否按方案 A 部署？", Some(turn3_ctx), false);
        assert_eq!(turn3_plan.angle, LeadAngle::DecisionFirst);
        assert!(!turn3_plan.include_mission);
        let prompt3 = build_broadcast_briefing_prompt(&sample_job(Some("serious"), turn3_ctx, Some(turn3_plan)));
        let (sys3, user3) = split_editorial_prompt(&prompt3);
        let sys3 = sys3.expect("system prompt");
        assert!(sys3.contains("简讯快报"));
        assert!(sys3.contains("仍有待进一步审定部署"));
        assert!(!sys3.contains("带上一句「等你拍板」"));
        assert!(!user3.contains("立项初衷="));
        assert!(!user3.contains("已完成脉络="));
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
}
