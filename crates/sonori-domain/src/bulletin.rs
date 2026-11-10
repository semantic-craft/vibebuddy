use sonori_contract::{
    BulletinCapacity, BulletinContent, BulletinStage, ConversationKey, GenerationId, IngestEvent,
    JumpFailureReason, RetentionLimits, SessionLocator, SlipReadState, SpeakerIdentity,
    MAX_BULLETIN_HEADLINE_CHARS, MAX_BULLETIN_HIGHLIGHTS, MAX_BULLETIN_HIGHLIGHT_CHARS,
    MAX_BULLETIN_LEAD_CHARS,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulletinSlip {
    pub conversation_key: ConversationKey,
    pub report_id: String,
    pub speaker: SpeakerIdentity,
    pub project_title: String,
    pub content: BulletinContent,
    pub stage: BulletinStage,
    pub read_state: SlipReadState,
    pub turn_count: u32,
    pub updated_at_secs: i64,
    pub generation: GenerationId,
    pub locator: SessionLocator,
    pub last_jump_failure: Option<JumpFailureReason>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulletinPartition<'a> {
    pub visible: Vec<&'a BulletinSlip>,
    pub overflow_total: usize,
    pub overflow_unread: usize,
    pub total_unread: usize,
    pub total_visited: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BulletinBoard {
    pub entries: Vec<BulletinSlip>,
    pub notch_expanded: bool,
    pub overflow_expanded: bool,
}

pub fn project_title_for_speaker(speaker: &SpeakerIdentity) -> String {
    if let Some(rest) = speaker.session_id.strip_prefix("project:") {
        let name = rest.rsplit('/').find(|s| !s.is_empty()).unwrap_or(rest);
        if !name.is_empty() {
            return name.to_string();
        }
    }
    if let Some((agent, proj)) = speaker.session_id.split_once('|') {
        let label = proj
            .strip_prefix("path:")
            .and_then(|p| p.rsplit('/').find(|s| !s.is_empty()))
            .unwrap_or(proj);
        return format!("{agent} · {label}");
    }
    if let Some(bot) = speaker.session_id.strip_prefix("bot:") {
        return bot.to_string();
    }
    match speaker.source.as_str() {
        "codex" => "Codex",
        "antigravity" => "Antigravity",
        "deepseek-harness" => "DeepSeek",
        "cindy" => "Cindy",
        "grok-bot" => "Grok Bot",
        "herdr" => "Herdr",
        other => other,
    }
    .to_string()
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

impl BulletinBoard {
    pub fn effective_locator(event: &IngestEvent) -> SessionLocator {
        if let Some(loc) = event
            .locator
            .as_ref()
            .filter(|l| !l.conversation_key.session_key.is_empty())
        {
            return loc.clone();
        }
        SessionLocator {
            conversation_key: ConversationKey::new(
                event.agent.source.clone(),
                event.agent.session_id.clone(),
            ),
            cwd: event.agent.session_id.strip_prefix("project:").map(str::to_string),
            ..Default::default()
        }
    }

    pub fn instant_content(
        project_title: &str,
        raw_body: &str,
        task_context: Option<&str>,
    ) -> BulletinContent {
        let mut cleaned_lines = Vec::new();
        let mut in_fence = false;
        for line in raw_body.lines() {
            let t = line.trim();
            if t.starts_with("```") {
                in_fence = !in_fence;
                continue;
            }
            if !in_fence && !t.is_empty() {
                let s = t
                    .trim_start_matches('#')
                    .trim_start_matches("- ")
                    .trim_start_matches("* ")
                    .replace('`', "");
                if !s.trim().is_empty() {
                    cleaned_lines.push(s.trim().to_string());
                }
            }
        }
        let joined = cleaned_lines.join(" ");
        let clauses: Vec<&str> = joined
            .split(['。', '！', '？', '!', '?', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();

        let first = clauses.first().copied().unwrap_or("本轮任务已处理完毕");
        let head_raw = if first.to_ascii_lowercase().contains(&project_title.to_ascii_lowercase()) {
            first.to_string()
        } else {
            format!("{project_title} · {first}")
        };
        let lead_raw = if clauses.is_empty() {
            "本轮会话已完成。".to_string()
        } else {
            format!("{}。", clauses.iter().take(2).copied().collect::<Vec<_>>().join("。"))
        };
        let highlights = task_context
            .into_iter()
            .flat_map(|ctx| ctx.split('|'))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .take(MAX_BULLETIN_HIGHLIGHTS)
            .map(|seg| truncate_chars(seg, MAX_BULLETIN_HIGHLIGHT_CHARS))
            .collect();

        BulletinContent {
            headline: truncate_chars(&head_raw, MAX_BULLETIN_HEADLINE_CHARS),
            lead: truncate_chars(&lead_raw, MAX_BULLETIN_LEAD_CHARS),
            highlights,
        }
    }

    pub fn admit_or_supersede(
        &mut self,
        event: &IngestEvent,
        resolved_speaker: SpeakerIdentity,
        capacity: BulletinCapacity,
        generation: GenerationId,
    ) -> SessionLocator {
        let locator = Self::effective_locator(event);
        let key = locator.conversation_key.clone();
        let project_title = project_title_for_speaker(&resolved_speaker);
        let content = Self::instant_content(
            &project_title,
            &event.body_text,
            event.task_context.as_deref(),
        );
        let max_vis = capacity.max_visible();
        let existing_pos = self.entries.iter().position(|s| s.conversation_key == key);
        let turn_count = existing_pos
            .map(|i| self.entries[i].turn_count.saturating_add(1))
            .unwrap_or(1);

        let slip = BulletinSlip {
            conversation_key: key,
            report_id: event.report_id.clone(),
            speaker: resolved_speaker,
            project_title,
            content,
            stage: BulletinStage::Instant,
            read_state: SlipReadState::Unread,
            turn_count,
            updated_at_secs: event.occurred_at_secs,
            generation,
            locator: locator.clone(),
            last_jump_failure: None,
        };

        if let Some(idx) = existing_pos {
            if idx < max_vis {
                self.entries[idx] = slip;
                return locator;
            }
            self.entries.remove(idx);
        }
        self.insert_fresh_slip(slip, max_vis);
        self.evict_excess(RetentionLimits::LIVE.sessions);
        locator
    }

    fn insert_fresh_slip(&mut self, slip: BulletinSlip, max_vis: usize) {
        if self.entries.len() >= max_vis {
            let visible_end = self.entries.len().min(max_vis);
            if let Some(vis_idx) = self.entries[..visible_end]
                .iter()
                .rposition(|s| s.read_state == SlipReadState::Visited)
            {
                let demoted = self.entries.remove(vis_idx);
                let overflow_pos = self.entries.len().min(max_vis.saturating_sub(1));
                self.entries.insert(overflow_pos, demoted);
            }
        }
        self.entries.insert(0, slip);
    }

    fn evict_excess(&mut self, max_sessions: usize) {
        while self.entries.len() > max_sessions {
            if let Some(pos) = self.entries.iter().rposition(|s| s.read_state == SlipReadState::Visited) {
                self.entries.remove(pos);
            } else {
                self.entries.pop();
            }
        }
    }

    pub fn apply_refinement(
        &mut self,
        conversation_key: &ConversationKey,
        report_id: &str,
        generation: GenerationId,
        content: BulletinContent,
    ) -> bool {
        let Some(slip) = self.entries.iter_mut().find(|s| &s.conversation_key == conversation_key) else {
            return false;
        };
        if slip.report_id != report_id || slip.generation != generation {
            return false;
        }
        slip.content = content;
        slip.stage = BulletinStage::Refined;
        true
    }

    pub fn mark_visited(&mut self, conversation_key: &ConversationKey) -> Option<SessionLocator> {
        let slip = self.entries.iter_mut().find(|s| &s.conversation_key == conversation_key)?;
        slip.read_state = SlipReadState::Visited;
        slip.last_jump_failure = None;
        Some(slip.locator.clone())
    }

    pub fn record_jump_failure(
        &mut self,
        conversation_key: &ConversationKey,
        failure: Option<JumpFailureReason>,
    ) {
        if let Some(slip) = self.entries.iter_mut().find(|s| &s.conversation_key == conversation_key) {
            slip.last_jump_failure = failure;
        }
    }

    pub fn dismiss(&mut self, conversation_key: &ConversationKey) -> bool {
        let Some(pos) = self.entries.iter().position(|s| &s.conversation_key == conversation_key) else {
            return false;
        };
        self.entries.remove(pos);
        if self.entries.is_empty() {
            self.overflow_expanded = false;
            self.notch_expanded = false;
        }
        true
    }

    pub fn clear_visited(&mut self) -> usize {
        let before = self.entries.len();
        self.entries.retain(|s| s.read_state == SlipReadState::Unread);
        if self.entries.is_empty() {
            self.overflow_expanded = false;
            self.notch_expanded = false;
        }
        before - self.entries.len()
    }

    pub fn clear_all(&mut self) {
        self.entries.clear();
        self.overflow_expanded = false;
        self.notch_expanded = false;
    }

    pub fn unread_count(&self) -> usize {
        self.entries.iter().filter(|s| s.read_state == SlipReadState::Unread).count()
    }

    pub fn partition(&self, capacity: BulletinCapacity) -> BulletinPartition<'_> {
        let cap = capacity.max_visible();
        let split = if self.overflow_expanded { self.entries.len() } else { self.entries.len().min(cap) };
        let overflow_slice = if self.entries.len() > cap { &self.entries[cap..] } else { &[] };
        let total_unread = self.unread_count();
        BulletinPartition {
            visible: self.entries[..split].iter().collect(),
            overflow_total: overflow_slice.len(),
            overflow_unread: overflow_slice.iter().filter(|s| s.read_state == SlipReadState::Unread).count(),
            total_unread,
            total_visited: self.entries.len().saturating_sub(total_unread),
        }
    }
}
