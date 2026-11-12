use crate::summary::SummaryJob;
use sonori_contract::SummaryForm;
use sonori_macos_sys::TextLanguageCheck;

pub fn build_broadcast_briefing_prompt(job: &SummaryJob) -> String {
    let workspace_hint = if job.speaker_title.trim().is_empty() {
        "桌面工程事项"
    } else {
        job.speaker_title.trim()
    };
    let persona_hint = if job.persona_prompt.trim().is_empty() {
        "标准整点新闻主播，沉稳克制、条理清晰"
    } else {
        job.persona_prompt.trim()
    };
    let context_hint = if job.task_context.trim().is_empty() {
        "单轮会话"
    } else {
        job.task_context.trim()
    };
    let primary = TextLanguageCheck::normalize_primary_subtag(&job.target_lang).unwrap_or_default();

    if primary == "ja" {
        let ja_budget = match job.form {
            SummaryForm::Short => "2文以内かつ合計150文字以内",
            SummaryForm::Standard => "3文以内かつ合計360文字以内",
            SummaryForm::Detailed => "5文以内かつ合計800文字以内",
        };
        return format!(
            "工作区线索：{workspace_hint}\n目标语言：{}\n篇幅档位：{:?}\n人设提示：{persona_hint}\n对话脉络：{context_hint}\n\
日本語のニュース速報形式で、{ja_budget}で簡潔に伝えてください。\
リポジトリのディレクトリ名・ファイル名・拡張子・コード識別子や、エージェント名（Antigravity、反重力、Codex、Claude、Gemini、Agent、アシスタント等）、一人称・二人称、「速報：」などの機械的な前置きは一切読み上げないでください。\
何の取り組みか、目指している目的（立项初衷）、会話全体の進捗状況、直近で完了したステップ（または確認待ち事項）を自然な話し言葉のプレーンテキストのみで出力してください（Markdown・コードブロック・箇条書き厳禁）。\n\n本轮回报原文：\n{}",
            job.target_lang, job.form, job.raw_body
        );
    }

    let length_budget = match job.form {
        SummaryForm::Short => "2至3句自然口语播报（中文约75至135字；简单事项可2句收束，严禁超过3句）",
        SummaryForm::Standard => "2至3句自然口语播报（中文约90至175字，严禁超过3句）",
        SummaryForm::Detailed => "3至5句自然口语播报（中文约150至320字，严禁超过6句）",
    };

    format!(
        "工作区线索：{workspace_hint}\n目标语言：{}\n篇幅档位：{:?}\n人设提示：{persona_hint}\n对话脉络：{context_hint}\n\n\
请融合新闻联播快讯的全局立意与 BBC、NPR 整点简讯的克制口语叙事，将以下跨轮次工作脉络与本轮回报改写为 {length_budget}。\n\
播报内容必须自然串联四项核心要素（严禁机械列序号）：\n\
1. 正在做什么事：结合工作区线索与对话脉络，用平实具体的工程或业务口语点明当前推进的事项，让听众一听即知所属工作线，但严禁念出原始目录名、仓库英文名、文件名、扩展名、函数或类型标识符及命令行参数。\n\
2. 追求的目标或目的：点明这项工作要解决什么问题或达成什么效果（优先锚定对话脉络中的「立项初衷」，即便本轮指令只是「继续」也要交代初衷）。\n\
3. 现在做得怎么样了：结合「会话轮次」与「已完成脉络」，概括跨轮次的整体推进阶段与态势。\n\
4. 完成了哪一步：明确刚刚落地的具体步骤与真实核验结果；若对话脉络含「待确认事项」，须在末句清晰点明等待拍板的问题。\n\
播报禁忌：\n\
- 严禁出现任何平台或智能体称谓（Antigravity、反重力、Codex、Claude、Gemini、Agent、智能体、助手），严禁使用第一或第二人称代词（我、我们、你、您）。\n\
- 严禁前置「快讯：」「简报：」「本台消息」「某某快讯」等机械标签。\n\
- 起句须随语境自然变化（如「围绕……」「针对……」「面向……的改造工作」「在……方面」等），避免固定套用同一句式。\n\
- 严格区分「计划设想」与「已验证事实」，不夸大未实际跑通的验证。\n\
- 只输出可直接朗读的纯文本播报稿（严格使用目标语言），严禁包含 Markdown 标题、粗体、反引号、代码块、列表符号或 JSON。\n\n\
本轮回报原文：\n{}",
        job.target_lang, job.form, job.raw_body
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
