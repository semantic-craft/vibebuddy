use crate::editorial::resolve_spoken_tts_instructions;
use crate::{AsyncResidentRuntime, AsyncResidentRuntimeConfig, LiveHostSession, RuntimeCommand};
use sonori_audio::{
    build_broadcast_briefing_prompt, build_provider_request, plan_locally, BroadcastTier,
    ProviderSynthesisConfig, SummaryJob,
};
use sonori_contract::{
    persona_display_title, BroadcastMode, BroadcastStyle, CoreReducer, DomainCommand, DomainEffect,
    GenerationId, IngestEvent, ReportPlaybackState, SpeakerIdentity, SummaryForm, SummaryProvider,
    UserIntent, VoiceProvider,
};
use sonori_domain::CoreState;

#[test]
fn serious_persona_title_subtitle_preview_and_cloud_tts_instructions() {
    assert_eq!(persona_display_title(Some("serious")), "新闻联播");
    assert!(BroadcastStyle::Serious.subtitle().contains("中国《新闻联播》"));

    let core = CoreState::default();
    let runtime = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
        is_isolated: true,
        hook_port: None,
        hook_token_file: None,
        data_directory: None,
        preview_mode: true,
        source_preferences: core.settings.preferences.clone(),
        auto_check_updates: true,
    });
    let mut session = LiveHostSession::new(core, runtime, None);
    session.apply_user_intent(UserIntent::PreviewPersona {
        persona_id: "serious".to_string(),
    });

    let (preview_text, preview_instructions) = match session.preview_persona_command("serious") {
        RuntimeCommand::AuditionVoice {
            text,
            instructions: Some(instr),
            ..
        } => {
            assert_eq!(
                text,
                "据最新工作进展显示，当前工程各项重点改动已全面落地，全套自动化核验均顺利通过，整体运行平稳有序。"
            );
            assert!(instr.contains("《新闻联播》"));
            (text, instr)
        }
        other => panic!("expected AuditionVoice with instructions, got {other:?}"),
    };

    let openai_spec = build_provider_request(&ProviderSynthesisConfig {
        provider: VoiceProvider::Openai,
        voice_id: "marin".to_string(),
        text: preview_text.clone(),
        api_key: Some("sk-test".to_string()),
        target_language: "zh-CN".to_string(),
        catalog_voice_language: Some("zh-CN".to_string()),
        model: None,
        instructions: Some(preview_instructions.clone()),
        speed: 1.0,
        pitch_steps: 0,
        volume_percent: 100,
        qwen_endpoint: None,
        request_id: None,
        edge_now_unix_secs: None,
        edge_clock_skew_secs: None,
    })
    .expect("openai wire spec");
    assert_eq!(
        openai_spec.body_json.as_ref().unwrap()["instructions"],
        serde_json::Value::String(preview_instructions.clone())
    );

    let gemini_spec = build_provider_request(&ProviderSynthesisConfig {
        provider: VoiceProvider::Gemini,
        voice_id: "Kore".to_string(),
        text: preview_text,
        api_key: Some("gm-test".to_string()),
        target_language: "zh-CN".to_string(),
        catalog_voice_language: Some("zh-CN".to_string()),
        model: None,
        instructions: Some(preview_instructions.clone()),
        speed: 1.0,
        pitch_steps: 0,
        volume_percent: 100,
        qwen_endpoint: None,
        request_id: None,
        edge_now_unix_secs: None,
        edge_clock_skew_secs: None,
    })
    .expect("gemini wire spec");
    let gemini_ann =
        &gemini_spec.body_json.as_ref().unwrap()["input"][0]["content"][0]["annotations"][0];
    assert_eq!(gemini_ann["type"], "speech_metadata");
    assert_eq!(gemini_ann["style"], preview_instructions);

    let mut preview_samples = std::collections::BTreeSet::new();
    for style in BroadcastStyle::ALL {
        match session.preview_persona_command(style.slug()) {
            RuntimeCommand::AuditionVoice {
                text,
                instructions,
                ..
            } => {
                assert!(preview_samples.insert(text));
                assert_eq!(instructions.is_some(), style != BroadcastStyle::Standard);
            }
            other => panic!("expected AuditionVoice, got {other:?}"),
        }
    }
    for retired in ["coquettish", "sultry"] {
        match session.preview_persona_command(retired) {
            RuntimeCommand::AuditionVoice {
                text,
                instructions,
                ..
            } => {
                assert_eq!(text, BroadcastStyle::Standard.preview_sample());
                assert!(instructions.is_none());
            }
            other => panic!("expected AuditionVoice, got {other:?}"),
        }
    }

    let speaker = SpeakerIdentity::platform_speaker("codex");
    session.apply_user_intent(UserIntent::SetBulletinStyle {
        prompt: "先报耗时".to_string(),
    });
    session.apply_user_intent(UserIntent::SetSpeakerPersona {
        speaker: speaker.clone(),
        persona_id: Some("butler".to_string()),
    });
    session.apply_user_intent(UserIntent::SetCustomDeliveryCue {
        speaker: speaker.clone(),
        cue: "语速从容".to_string(),
    });
    let voice_effect = DomainEffect::SynthesizeAndSpeak {
        report_id: "rep-custom".to_string(),
        speaker,
        text: "测试全绿".to_string(),
        task_context: None,
        generation: GenerationId(2),
        prepared_status: false,
    };
    match session.runtime_command_for_effect(&voice_effect).unwrap() {
        RuntimeCommand::SynthesizeAndPlay {
            persona_id,
            style_prompt,
            custom_delivery_cue,
            instructions: Some(instr),
            ..
        } => {
            assert_eq!(persona_id.as_deref(), Some("butler"));
            assert_eq!(style_prompt, "先报耗时");
            assert_eq!(custom_delivery_cue, "语速从容");
            assert!(instr.contains("私邸管家"));
            assert!(instr.contains("先报耗时；语速从容"));
        }
        other => panic!("expected SynthesizeAndPlay, got {other:?}"),
    }

    match session.preview_persona_command("serious") {
        RuntimeCommand::AuditionVoice {
            instructions: Some(instr),
            ..
        } => {
            assert!(instr.contains("《新闻联播》"));
            assert!(instr.contains("先报耗时"));
        }
        other => panic!("expected AuditionVoice with style prompt, got {other:?}"),
    }

    session.shutdown();
}

#[test]
fn session_speaker_mute_and_overrides_apply_cleanly_in_voice_and_bulletin_modes() {
    let mut core = CoreState::default();
    let runtime = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
        is_isolated: true,
        hook_port: None,
        hook_token_file: None,
        data_directory: None,
        preview_mode: true,
        source_preferences: core.settings.preferences.clone(),
        auto_check_updates: true,
    });
    core.apply(
        DomainCommand::Intent(UserIntent::SetPlatformEnabled {
            platform_id: "codex".to_string(),
            enabled: true,
        }),
        100,
    );
    let mut session = LiveHostSession::new(core, runtime, None);

    let muted_agent = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "sess-muted|path:/Users/dev/sonori".to_string(),
    };
    let custom_agent = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "sess-custom|path:/Users/dev/sonori".to_string(),
    };

    session.apply_user_intent(UserIntent::SetSpeakerMuted {
        speaker: muted_agent.clone(),
        muted: true,
    });
    session.apply_user_intent(UserIntent::SetSpeakerPersona {
        speaker: custom_agent.clone(),
        persona_id: Some("reviewer".to_string()),
    });
    session.apply_user_intent(UserIntent::SetCustomDeliveryCue {
        speaker: custom_agent.clone(),
        cue: "只报阻塞点".to_string(),
    });
    session.apply_user_intent(UserIntent::SelectReadingShape {
        speaker: custom_agent.clone(),
        shape: SummaryForm::Short,
    });

    session.apply_user_intent(UserIntent::SetBroadcastMode {
        mode: BroadcastMode::VoiceAndBulletin,
    });
    let muted_vb_effects = session.core.apply(
        DomainCommand::Ingest(IngestEvent {
            report_id: "rep-muted-vb".to_string(),
            agent: muted_agent.clone(),
            is_opening: false,
            body_text: "静音会话在双模下仍入便签但不排入语音队列。".to_string(),
            task_context: None,
            locator: None,
            occurred_at_secs: 200,
            received_at_secs: 200,
            source_time_unknown: false,
            prepared_status: false,
        }),
        200,
    );
    assert_eq!(
        session.core.report_state("rep-muted-vb"),
        Some(ReportPlaybackState::Skipped)
    );
    assert!(session.core.ephemeral.queued_report_ids.is_empty());
    assert_eq!(muted_vb_effects.len(), 1);
    match session.runtime_command_for_effect(&muted_vb_effects[0]).unwrap() {
        RuntimeCommand::RunEditorial {
            request,
            voice_target,
            ..
        } => {
            assert!(!request.speak_audio);
            assert!(voice_target.is_none());
        }
        other => panic!("expected RunEditorial without voice_target, got {other:?}"),
    }

    let custom_vb_effects = session.core.apply(
        DomainCommand::Ingest(IngestEvent {
            report_id: "rep-custom-vb".to_string(),
            agent: custom_agent,
            is_opening: false,
            body_text: "自定义会话在双模下保持人设、篇幅与提示词一致。".to_string(),
            task_context: None,
            locator: None,
            occurred_at_secs: 201,
            received_at_secs: 201,
            source_time_unknown: false,
            prepared_status: false,
        }),
        201,
    );
    match session.runtime_command_for_effect(&custom_vb_effects[0]).unwrap() {
        RuntimeCommand::RunEditorial {
            summary_form,
            request,
            voice_target: Some(vt),
            ..
        } => {
            assert_eq!(summary_form, SummaryForm::Short);
            assert_eq!(request.persona_id.as_deref(), Some("reviewer"));
            assert_eq!(request.custom_delivery_cue, "只报阻塞点");
            let instr = vt.instructions.expect("voice instructions");
            assert!(instr.contains(BroadcastStyle::Reviewer.vocal_instruction().unwrap()));
            assert!(instr.contains("只报阻塞点"));
        }
        other => panic!("expected RunEditorial with session voice_target, got {other:?}"),
    }

    session.apply_user_intent(UserIntent::SetBroadcastMode {
        mode: BroadcastMode::Voice,
    });
    session.core.ephemeral.queued_report_ids.clear();
    let muted_voice_effects = session.core.apply(
        DomainCommand::Ingest(IngestEvent {
            report_id: "rep-muted-voice".to_string(),
            agent: muted_agent,
            is_opening: false,
            body_text: "纯语音模式下静音会话不得遗留待播项。".to_string(),
            task_context: None,
            locator: None,
            occurred_at_secs: 202,
            received_at_secs: 202,
            source_time_unknown: false,
            prepared_status: false,
        }),
        202,
    );
    assert!(muted_voice_effects.is_empty());
    assert_eq!(
        session.core.report_state("rep-muted-voice"),
        Some(ReportPlaybackState::Skipped)
    );
    assert!(session.core.ephemeral.queued_report_ids.is_empty());

    session.shutdown();
}

#[test]
fn five_broadcast_tiers_triage_prompt_and_tts_instructions_matrix() {
    let make_job = |text: &str, ctx: Option<&str>, persona: Option<&str>| {
        let plan = plan_locally(text, ctx, false);
        SummaryJob {
            report_id: "test-tier".to_string(),
            speaker_title: "sonori".to_string(),
            is_opening: false,
            manual_retry: false,
            raw_body: text.to_string(),
            task_context: ctx.unwrap_or("").to_string(),
            persona_prompt: String::new(),
            persona_id: persona.map(str::to_string),
            triage_plan: Some(plan),
            reading_mode_original_language: false,
            target_lang: "zh-CN".to_string(),
            voice_locale: Some("zh-CN".to_string()),
            form: SummaryForm::Standard,
            primary_provider: SummaryProvider::Openai,
            fallback_provider: None,
            cancelled: false,
        }
    };

    let wire_job = make_job("修改已提交。", None, None);
    assert_eq!(wire_job.triage_plan.as_ref().unwrap().tier, BroadcastTier::WireFlash);
    let wire_prompt = build_broadcast_briefing_prompt(&wire_job);
    assert!(wire_prompt.contains(BroadcastTier::WireFlash.display_name()));
    let wire_instr = resolve_spoken_tts_instructions(None, None, BroadcastTier::WireFlash);
    assert!(wire_instr.unwrap().contains("专业新闻主播与电台导播"));

    let exec_job = make_job("发现两个候选方案，请确认要采用哪一个？", None, None);
    assert_eq!(exec_job.triage_plan.as_ref().unwrap().tier, BroadcastTier::ExecutiveBrief);
    let exec_prompt = build_broadcast_briefing_prompt(&exec_job);
    assert!(exec_prompt.contains(BroadcastTier::ExecutiveBrief.display_name()));
    let exec_instr =
        resolve_spoken_tts_instructions(Some("action"), None, BroadcastTier::ExecutiveBrief);
    assert!(exec_instr.unwrap().contains("专业新闻主播与电台导播"));

    let mut action_tier_job = make_job("修改已提交。", None, Some("action"));
    assert!(build_broadcast_briefing_prompt(&action_tier_job)
        .contains(BroadcastTier::ExecutiveBrief.display_name()));
    action_tier_job.persona_id = Some("shape.action".to_string());
    assert!(build_broadcast_briefing_prompt(&action_tier_job).contains("电报式极简短句口播稿"));

    let bt_job = make_job(
        "报错已解决，卡点已解，全绿顺利通过！",
        Some("会话轮次=第2轮 | 本轮指令=排查报错"),
        None,
    );
    assert_eq!(bt_job.triage_plan.as_ref().unwrap().tier, BroadcastTier::UpbeatBreakthrough);
    let bt_prompt = build_broadcast_briefing_prompt(&bt_job);
    assert!(bt_prompt.contains(BroadcastTier::UpbeatBreakthrough.display_name()));
    let bt_instr =
        resolve_spoken_tts_instructions(Some("upbeat"), None, BroadcastTier::UpbeatBreakthrough);
    assert!(bt_instr.unwrap().contains("晨间科技捷报主播腔调"));

    let desk_job = make_job(
        "构建阻塞报错：连接后端服务超时，目前正在逐步排查网络路由与端口监听配置，已定位到初步诱因，但仍需进一步核验。",
        None,
        None,
    );
    assert_eq!(desk_job.triage_plan.as_ref().unwrap().tier, BroadcastTier::EveningDesk);
    let desk_prompt = build_broadcast_briefing_prompt(&desk_job);
    assert!(desk_prompt.contains(BroadcastTier::EveningDesk.display_name()));
    let desk_instr =
        resolve_spoken_tts_instructions(Some("desk"), None, BroadcastTier::EveningDesk);
    assert!(desk_instr.unwrap().contains("专业新闻主播与电台导播"));

    let milestone_text = "里程碑总结：四家撰稿模型的请求体改造、预分诊开关、人设语调注入以及全量离线黄金测试均已完成验证，各模块行数与无障碍指标均在预算内，整体架构演进顺利收口。";
    let lianbo_job = make_job(milestone_text, Some("会话轮次=第4轮 | 立项初衷=重构播报"), None);
    assert_eq!(lianbo_job.triage_plan.as_ref().unwrap().tier, BroadcastTier::XinwenLianbo);
    let lianbo_prompt = build_broadcast_briefing_prompt(&lianbo_job);
    assert!(lianbo_prompt.contains("《新闻联播》"));
    assert!(lianbo_prompt.contains("四字格节奏"));
    let lianbo_instr =
        resolve_spoken_tts_instructions(Some("serious"), None, BroadcastTier::XinwenLianbo);
    assert!(lianbo_instr.unwrap().contains("《新闻联播》资深男女主播"));

    let std_custom = sonori_contract::resolve_voice_style_instructions(None, "语速沉稳");
    let combined_std = resolve_spoken_tts_instructions(
        None,
        std_custom,
        BroadcastTier::UpbeatBreakthrough,
    )
    .expect("auto tier + custom cue");
    assert!(combined_std.contains("晨间科技捷报主播腔调"));
    assert!(combined_std.contains("补充风格要求：语速沉稳"));

    let combined_legacy_prefix = resolve_spoken_tts_instructions(
        Some("coquettish"),
        Some("补充演绎要求：先报数字".to_string()),
        BroadcastTier::WireFlash,
    )
    .expect("retired persona + custom cue");
    assert!(combined_legacy_prefix.contains("专业新闻主播与电台导播"));
    assert!(combined_legacy_prefix.contains("补充演绎要求：先报数字"));

    let huola_instr_none =
        resolve_spoken_tts_instructions(Some("huola"), None, BroadcastTier::XinwenLianbo);
    assert_eq!(huola_instr_none, None);

    let huola_instr_custom = resolve_spoken_tts_instructions(
        Some("huola"),
        Some("火辣热情口吻".to_string()),
        BroadcastTier::UpbeatBreakthrough,
    );
    assert_eq!(huola_instr_custom.as_deref(), Some("火辣热情口吻"));
}
