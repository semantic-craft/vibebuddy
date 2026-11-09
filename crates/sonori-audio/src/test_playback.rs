use crate::codec::{
    base64_decode, drop_id3v2, pcm16_from_wav, split_speech_chunks, SpeechSynthesisError,
};
use crate::providers::edge::EdgeSecMsGecClock;
use crate::providers::wire::{
    build_provider_request, ProviderSynthesisConfig, ProviderWireResponse, ProviderWireSpec,
};
use crate::providers::wire_parse::parse_provider_response;
use crate::queue::{PlaybackGateState, QueuePlaybackState};
use crate::session::PlaybackSessionMachine;
use crate::session_pool::{FallbackStage, SpeakerVoiceContext, SpeechTransport};
use serde::Deserialize;
use sonori_contract::{
    DomainEffect, GenerationId, PlaybackTransition, SpeechErrorCode, VoiceProvider,
};
use sonori_macos_sys::{RecordingSystemSpeechBackend, SystemVoiceParams};
use std::collections::{BTreeMap, VecDeque};

#[derive(Debug, Deserialize)]
struct GoldenSliceE {
    provider_wire_cases: Vec<GoldenProviderWireCase>,
    edge_drm_cases: Vec<GoldenEdgeDrmCase>,
    chunking_and_framing_cases: Vec<GoldenChunkingCase>,
    playback_session_cases: Vec<GoldenPlaybackSessionCase>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenProviderWireCase {
    description: String,
    config: ProviderSynthesisConfig,
    expected_request_error: Option<SpeechErrorCode>,
    expected_transport_protocol: Option<String>,
    expected_method: Option<String>,
    expected_url: Option<String>,
    #[serde(default)]
    expected_headers_contain: BTreeMap<String, String>,
    #[serde(default)]
    expected_headers_absent: Vec<String>,
    #[serde(default)]
    expected_body_pointers: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    expected_body_absent_pointers: Vec<String>,
    #[serde(default)]
    expected_ws_frame_count: usize,
    #[serde(default)]
    expected_ws_substrings: Vec<String>,
    mock_response: Option<ProviderWireResponse>,
    expected_response_error: Option<SpeechErrorCode>,
    expected_audio_bytes_len: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenEdgeDrmCase {
    description: String,
    client_now_unix_secs: f64,
    initial_skew_secs: f64,
    server_date_header: Option<String>,
    expected_applied_date_header: bool,
    expected_skew_secs: f64,
    expected_sec_ms_gec: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenChunkingCase {
    description: String,
    kind: String,
    #[serde(default)]
    input_text: Option<String>,
    #[serde(default)]
    repeat_count: Option<usize>,
    #[serde(default)]
    input_base64: Option<String>,
    #[serde(default)]
    expected_output_base64: Option<String>,
    #[serde(default)]
    expected_samples: Option<Vec<i16>>,
    #[serde(default)]
    expected_error: Option<SpeechErrorCode>,
    #[serde(default)]
    expected_chunk_count: Option<usize>,
    #[serde(default)]
    expected_max_chunk_chars: Option<usize>,
    #[serde(default)]
    speed: Option<f32>,
    #[serde(default)]
    pitch_steps: Option<i32>,
    #[serde(default)]
    volume_percent: Option<u8>,
    #[serde(default)]
    expected_rate: Option<f32>,
    #[serde(default)]
    expected_pitch_multiplier: Option<f32>,
    #[serde(default)]
    expected_volume: Option<f32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenPlaybackSessionCase {
    description: String,
    effect: DomainEffect,
    context: SpeakerVoiceContext,
    #[serde(default)]
    scripted_responses: BTreeMap<FallbackStage, Vec<ProviderWireResponse>>,
    #[serde(default)]
    verify_drain_and_gate: bool,
    expected_final_stage: Option<FallbackStage>,
    expected_error_code: Option<SpeechErrorCode>,
    expected_chunks_synthesized: usize,
    expected_pcm_samples_queued: usize,
    expected_player_init_count: usize,
    expected_max_concurrency_used: usize,
    expected_edge_clock_recalibrated: bool,
    expected_used_edge_fallback: bool,
    expected_used_system_voice_fallback: bool,
    expected_showed_capsule: bool,
    expected_transition_kinds: Vec<String>,
}

struct ScriptedSpeechTransport {
    queues: BTreeMap<FallbackStage, VecDeque<ProviderWireResponse>>,
    recorded_calls: Vec<(FallbackStage, usize, usize, ProviderWireSpec)>,
}

impl ScriptedSpeechTransport {
    fn new(scripted: BTreeMap<FallbackStage, Vec<ProviderWireResponse>>) -> Self {
        let queues = scripted
            .into_iter()
            .map(|(k, v)| (k, VecDeque::from(v)))
            .collect();
        Self {
            queues,
            recorded_calls: Vec::new(),
        }
    }
}

impl SpeechTransport for ScriptedSpeechTransport {
    fn synthesize_chunk(
        &mut self,
        stage: FallbackStage,
        chunk_index: usize,
        concurrency_limit: usize,
        spec: &ProviderWireSpec,
    ) -> Result<ProviderWireResponse, SpeechSynthesisError> {
        self.recorded_calls
            .push((stage, chunk_index, concurrency_limit, spec.clone()));
        let resp = self
            .queues
            .get_mut(&stage)
            .and_then(VecDeque::pop_front)
            .unwrap_or(ProviderWireResponse {
                http_status: 500,
                date_header: None,
                body_text: None,
                body_base64: None,
                ws_text_events: Vec::new(),
                ws_binary_frames_base64: Vec::new(),
            });
        Ok(resp)
    }
}

fn load_golden_slice_e() -> GoldenSliceE {
    let raw = include_str!("../../../Tests/golden/tts_playback_queue.json");
    serde_json::from_str(raw).expect("valid tts_playback_queue.json")
}

#[test]
fn golden_tts_playback_queue_all_thirty_five_vectors_pass() {
    let golden = load_golden_slice_e();
    let total_vectors = golden.provider_wire_cases.len()
        + golden.edge_drm_cases.len()
        + golden.chunking_and_framing_cases.len()
        + golden.playback_session_cases.len();
    assert!(
        total_vectors >= 34,
        "expected at least 34 golden vectors in tts_playback_queue.json, got {total_vectors}"
    );

    for case in &golden.provider_wire_cases {
        let req_res = build_provider_request(&case.config);
        if let Some(expected_req_err) = case.expected_request_error {
            let err = req_res.expect_err(&format!(
                "expected request error in {}",
                case.description
            ));
            assert_eq!(err.code, expected_req_err, "{}", case.description);
            continue;
        }
        let spec = req_res.expect(&format!("valid request in {}", case.description));
        assert!(
            !spec.allows_redirects,
            "redirects must be disabled in {}",
            case.description
        );
        if let Some(proto) = &case.expected_transport_protocol {
            assert_eq!(&spec.transport_protocol, proto, "{}", case.description);
        }
        if let Some(method) = &case.expected_method {
            assert_eq!(&spec.method, method, "{}", case.description);
        }
        if let Some(url) = &case.expected_url {
            assert_eq!(&spec.url, url, "{}", case.description);
        }
        for (hk, hv) in &case.expected_headers_contain {
            assert_eq!(
                spec.headers.get(hk).map(String::as_str),
                Some(hv.as_str()),
                "header {hk} in {}",
                case.description
            );
        }
        for absent_h in &case.expected_headers_absent {
            assert!(
                !spec.headers.contains_key(absent_h),
                "header {absent_h} must be absent in {}",
                case.description
            );
        }
        if !case.expected_body_pointers.is_empty()
            || !case.expected_body_absent_pointers.is_empty()
        {
            let body = spec
                .body_json
                .as_ref()
                .expect(&format!("expected JSON body in {}", case.description));
            for (ptr, expected_val) in &case.expected_body_pointers {
                let actual_val = body.pointer(ptr).unwrap_or(&serde_json::Value::Null);
                assert_eq!(
                    actual_val, expected_val,
                    "pointer {ptr} mismatch in {}",
                    case.description
                );
            }
            for absent_ptr in &case.expected_body_absent_pointers {
                assert!(
                    body.pointer(absent_ptr).is_none(),
                    "pointer {absent_ptr} must be absent in {}",
                    case.description
                );
            }
            if case.config.provider == VoiceProvider::Doubao {
                let additions_str = body
                    .pointer("/req_params/additions")
                    .and_then(|v| v.as_str())
                    .expect("Doubao additions must be a stringified JSON field");
                let parsed_additions: serde_json::Value =
                    serde_json::from_str(additions_str).expect("valid Doubao additions JSON");
                assert_eq!(parsed_additions["explicit_language"], "zh");
            }
        }
        assert_eq!(
            spec.ws_text_frames.len(),
            case.expected_ws_frame_count,
            "ws frame count in {}",
            case.description
        );
        let joined_ws = spec.ws_text_frames.join("\n");
        for sub in &case.expected_ws_substrings {
            assert!(
                joined_ws.contains(sub),
                "expected WS substring {sub:?} in {}",
                case.description
            );
        }

        if let Some(mock_resp) = &case.mock_response {
            let parsed = parse_provider_response(case.config.provider, mock_resp);
            if let Some(expected_resp_err) = case.expected_response_error {
                let err = parsed.expect_err(&format!(
                    "expected response error in {}",
                    case.description
                ));
                assert_eq!(err.code, expected_resp_err, "{}", case.description);
            } else {
                let audio =
                    parsed.expect(&format!("expected valid audio in {}", case.description));
                if let Some(expected_len) = case.expected_audio_bytes_len {
                    assert_eq!(
                        audio.len(),
                        expected_len,
                        "audio byte length in {}",
                        case.description
                    );
                }
            }
        }
    }

    for case in &golden.edge_drm_cases {
        let mut clock = EdgeSecMsGecClock {
            skew_secs: case.initial_skew_secs,
        };
        if let Some(hdr) = &case.server_date_header {
            let applied = clock.apply_server_date_header(hdr, case.client_now_unix_secs);
            assert_eq!(
                applied, case.expected_applied_date_header,
                "{}",
                case.description
            );
        }
        assert!(
            (clock.skew_secs - case.expected_skew_secs).abs() < 1e-6,
            "skew mismatch in {}",
            case.description
        );
        let token = clock.generate_sec_ms_gec(case.client_now_unix_secs);
        assert_eq!(token.len(), 64, "{}", case.description);
        assert!(
            token
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase()),
            "Sec-MS-GEC must be 64 uppercase hex chars in {}",
            case.description
        );
        assert_eq!(token, case.expected_sec_ms_gec, "{}", case.description);
    }

    for case in &golden.chunking_and_framing_cases {
        match case.kind.as_str() {
            "split_speech_chunks" => {
                let base = case.input_text.as_deref().unwrap_or("");
                let count = case.repeat_count.unwrap_or(1);
                let full_text = base.repeat(count);
                let res = split_speech_chunks(&full_text);
                if let Some(expected_err) = case.expected_error {
                    assert_eq!(res.unwrap_err().code, expected_err, "{}", case.description);
                } else {
                    let chunks = res.expect(&case.description);
                    assert_eq!(
                        chunks.len(),
                        case.expected_chunk_count.unwrap(),
                        "{}",
                        case.description
                    );
                    let max_chars = case.expected_max_chunk_chars.unwrap();
                    for c in &chunks {
                        assert!(
                            c.chars().count() <= max_chars,
                            "chunk exceeded {max_chars} chars in {}",
                            case.description
                        );
                    }
                }
            }
            "drop_id3v2" => {
                let raw = base64_decode(case.input_base64.as_deref().unwrap()).unwrap();
                let expected =
                    base64_decode(case.expected_output_base64.as_deref().unwrap()).unwrap();
                assert_eq!(drop_id3v2(&raw), expected.as_slice(), "{}", case.description);
            }
            "wav_to_pcm16" => {
                let raw = base64_decode(case.input_base64.as_deref().unwrap()).unwrap();
                let samples = pcm16_from_wav(&raw).expect(&case.description);
                assert_eq!(
                    &samples,
                    case.expected_samples.as_ref().unwrap(),
                    "{}",
                    case.description
                );
            }
            "system_voice_params" => {
                let base = case.input_text.as_deref().unwrap_or("");
                let full_text = base.repeat(case.repeat_count.unwrap_or(1));
                let params = SystemVoiceParams::build(
                    "zh-CN",
                    &full_text,
                    case.speed.unwrap_or(1.0),
                    case.pitch_steps.unwrap_or(0),
                    case.volume_percent.unwrap_or(100),
                )
                .expect(&case.description);
                assert_eq!(
                    params.chunks.len(),
                    case.expected_chunk_count.unwrap(),
                    "{}",
                    case.description
                );
                for c in &params.chunks {
                    assert!(
                        c.chars().count() <= case.expected_max_chunk_chars.unwrap(),
                        "{}",
                        case.description
                    );
                }
                assert!(
                    (params.rate - case.expected_rate.unwrap()).abs() < 1e-5,
                    "{}",
                    case.description
                );
                assert!(
                    (params.pitch_multiplier - case.expected_pitch_multiplier.unwrap()).abs()
                        < 1e-5,
                    "{}",
                    case.description
                );
                assert!(
                    (params.volume - case.expected_volume.unwrap()).abs() < 1e-5,
                    "{}",
                    case.description
                );
            }
            other => panic!("unknown chunking case kind: {other}"),
        }
    }

    for case in &golden.playback_session_cases {
        let sys_backend = RecordingSystemSpeechBackend::new();
        let mut machine = PlaybackSessionMachine::new(GenerationId(1), sys_backend);
        let mut transport = ScriptedSpeechTransport::new(case.scripted_responses.clone());

        let outcome = machine.execute_effect(&case.effect, &case.context, &mut transport);

        assert_eq!(
            outcome.final_stage, case.expected_final_stage,
            "final_stage mismatch in {}",
            case.description
        );
        assert_eq!(
            outcome.error_code, case.expected_error_code,
            "error_code mismatch in {}",
            case.description
        );
        assert_eq!(
            outcome.chunks_synthesized, case.expected_chunks_synthesized,
            "chunks_synthesized mismatch in {}",
            case.description
        );
        assert_eq!(
            outcome.pcm_samples_queued, case.expected_pcm_samples_queued,
            "pcm_samples_queued mismatch in {}",
            case.description
        );
        assert_eq!(
            machine.queue.player_init_count, case.expected_player_init_count,
            "player_init_count mismatch in {}",
            case.description
        );
        assert_eq!(
            outcome.max_concurrency_used, case.expected_max_concurrency_used,
            "max_concurrency_used mismatch in {}",
            case.description
        );
        assert_eq!(
            outcome.edge_clock_recalibrated, case.expected_edge_clock_recalibrated,
            "edge_clock_recalibrated mismatch in {}",
            case.description
        );
        assert_eq!(
            outcome.used_edge_fallback, case.expected_used_edge_fallback,
            "used_edge_fallback mismatch in {}",
            case.description
        );
        assert_eq!(
            outcome.used_system_voice_fallback, case.expected_used_system_voice_fallback,
            "used_system_voice_fallback mismatch in {}",
            case.description
        );
        assert_eq!(
            outcome.showed_capsule, case.expected_showed_capsule,
            "showed_capsule mismatch in {}",
            case.description
        );

        let actual_kinds: Vec<String> = outcome
            .transitions
            .iter()
            .map(|t| match t {
                PlaybackTransition::Started { .. } => "started".to_string(),
                PlaybackTransition::Finished { .. } => "finished".to_string(),
                PlaybackTransition::Failed { .. } => "failed".to_string(),
            })
            .collect();
        assert_eq!(
            actual_kinds, case.expected_transition_kinds,
            "transition kinds mismatch in {}",
            case.description
        );

        if case.context.cancelled_at_chunk.is_some() {
            assert!(
                machine.queue.samples.is_empty(),
                "superseded generation must flush queued PCM samples in {}",
                case.description
            );
        }

        if case.verify_drain_and_gate {
            assert_eq!(machine.queue.state, QueuePlaybackState::Playing);
            assert!(!machine.queue.update_gate(PlaybackGateState {
                paused: true,
                dnd_blocked: false,
            }));
            assert!(machine.queue.needs_resume());
            assert!(machine.queue.update_gate(PlaybackGateState {
                paused: false,
                dnd_blocked: false,
            }));
            assert_eq!(machine.queue.state, QueuePlaybackState::Playing);

            let mut drain_buf = vec![0i16; 64];
            let pulled = machine.queue.pull_samples(&mut drain_buf);
            assert!(pulled > 0);
            assert_eq!(machine.queue.state, QueuePlaybackState::Idle);

            assert!(!machine.queue.update_gate(PlaybackGateState {
                paused: true,
                dnd_blocked: false,
            }));
            assert!(!machine.queue.needs_resume());
            assert_eq!(machine.queue.state, QueuePlaybackState::Idle);
            assert!(!machine.queue.update_gate(PlaybackGateState {
                paused: false,
                dnd_blocked: false,
            }));
            assert_eq!(machine.queue.state, QueuePlaybackState::Idle);
        }
    }
}

