use crate::codec::{drop_id3v2, pcm16_from_wav, wrap_pcm16_as_wav};
use crate::providers::edge::{build_edge_ssml, EdgeSecMsGecClock};
use crate::providers::wire::{build_provider_request, ProviderSynthesisConfig};
use sonori_contract::{SpeechErrorCode, VoiceProvider};

#[test]
fn codecs_id3v2_wav_and_edge_drm_primitives_honor_wire_contracts() {
    let samples = vec![1200i16, -1200, 3400, -3400];
    let wav = wrap_pcm16_as_wav(&samples, 24_000);
    assert_eq!(wav.len(), 44 + 8);
    let decoded = pcm16_from_wav(&wav).expect("valid 24kHz mono wav");
    assert_eq!(decoded, samples);

    let bad_rate_wav = wrap_pcm16_as_wav(&samples, 16_000);
    assert_eq!(
        pcm16_from_wav(&bad_rate_wav).unwrap_err().code,
        SpeechErrorCode::InvalidAudio
    );

    let mut id3_mp3 = vec![b'I', b'D', b'3', 4, 0, 0x10, 0, 0, 0, 5];
    id3_mp3.extend_from_slice(&[0u8; 15]);
    id3_mp3.extend_from_slice(&[0xFF, 0xFB, 0x90, 0x64]);
    assert_eq!(drop_id3v2(&id3_mp3), &[0xFF, 0xFB, 0x90, 0x64]);

    let mut clock = EdgeSecMsGecClock::new();
    let gec_a = clock.generate_sec_ms_gec(1_794_103_200.0);
    let gec_b = clock.generate_sec_ms_gec(1_794_103_399.0);
    assert_eq!(gec_a, gec_b);
    assert_eq!(gec_a.len(), 64);
    assert!(clock.apply_server_date_header("Sun, 08 Nov 2026 02:10:00 GMT", 1_794_103_200.0));
    assert!((clock.skew_secs - 600.0).abs() < 1e-6);
    assert_ne!(clock.generate_sec_ms_gec(1_794_103_200.0), gec_a);

    let ssml = build_edge_ssml(
        "zh-CN-XiaoxiaoNeural",
        "zh-CN",
        "A & B < C\x07",
        1.2,
        -5,
        80,
    );
    assert!(ssml.contains("rate='+20%'"));
    assert!(ssml.contains("pitch='-5Hz'"));
    assert!(ssml.contains("volume='-20%'"));
    assert!(ssml.contains("A &amp; B &lt; C "));
}

#[test]
fn all_nine_providers_build_requests_and_parse_responses() {
    let mut base_cfg = ProviderSynthesisConfig {
        provider: VoiceProvider::Openai,
        voice_id: "alloy".into(),
        text: "测试语音合成。".into(),
        api_key: Some("sk-test".into()),
        target_language: "zh-CN".into(),
        catalog_voice_language: None,
        model: None,
        instructions: Some("Calm tone".into()),
        speed: 1.0,
        pitch_steps: 0,
        volume_percent: 100,
        qwen_endpoint: None,
        request_id: Some("req-1".into()),
        edge_now_unix_secs: Some(1_794_103_200.0),
        edge_clock_skew_secs: Some(0.0),
    };

    let openai_req = build_provider_request(&base_cfg).unwrap();
    assert_eq!(openai_req.url, "https://api.openai.com/v1/audio/speech");
    assert!(!openai_req.allows_redirects);

    base_cfg.provider = VoiceProvider::Grok;
    base_cfg.voice_id = "ara".into();
    base_cfg.target_language = "ja-JP".into();
    base_cfg.speed = 2.0;
    let grok_req = build_provider_request(&base_cfg).unwrap();
    let grok_body = grok_req.body_json.unwrap();
    assert!(grok_body.get("model").is_none());
    assert_eq!(grok_body["language"], "ja");
    assert_eq!(grok_body["speed"], 1.5);

    base_cfg.provider = VoiceProvider::Mimo;
    let mimo_req = build_provider_request(&base_cfg).unwrap();
    assert_eq!(
        mimo_req.headers.get("api-key").map(String::as_str),
        Some("sk-test")
    );
    assert!(!mimo_req.headers.contains_key("Authorization"));

    base_cfg.provider = VoiceProvider::Deepseek;
    base_cfg.voice_id = "stella".into();
    let deepseek_req = build_provider_request(&base_cfg).unwrap();
    assert_eq!(deepseek_req.url, "https://api.deepseek.com/v1/tools/tts");

    base_cfg.provider = VoiceProvider::EdgeTTS;
    base_cfg.api_key = None;
    let edge_req = build_provider_request(&base_cfg).unwrap();
    assert!(edge_req.url.contains("Sec-MS-GEC="));
    assert_eq!(edge_req.ws_text_frames.len(), 2);
}

#[test]
fn deepseek_tts_decodes_pcm_and_reports_service_failures() {
    use crate::codec::{base64_encode, decode_audio_to_pcm24k_mono};
    use crate::providers::wire::ProviderWireResponse;
    use crate::providers::wire_parse::parse_provider_response;

    let response = ProviderWireResponse {
        http_status: 200,
        date_header: None,
        body_text: None,
        body_base64: Some(base64_encode(&[0xB0, 0x04, 0x50, 0xFB])),
        ws_text_events: vec![],
        ws_binary_frames_base64: vec![],
    };
    let audio = parse_provider_response(VoiceProvider::Deepseek, &response).unwrap();
    assert_eq!(
        decode_audio_to_pcm24k_mono(VoiceProvider::Deepseek, &audio).unwrap(),
        vec![1200, -1200]
    );
    assert_eq!(
        decode_audio_to_pcm24k_mono(VoiceProvider::Openai, &[0xFF, 0xFB, 0x90, 0x64])
            .unwrap_err()
            .code,
        SpeechErrorCode::InvalidAudio
    );
    for (status, code) in [
        (400, SpeechErrorCode::Rejected),
        (401, SpeechErrorCode::Credentials),
        (402, SpeechErrorCode::QuotaExceeded),
        (429, SpeechErrorCode::RateLimited),
        (503, SpeechErrorCode::Transport),
        (504, SpeechErrorCode::TimedOut),
    ] {
        let mut failed = response.clone();
        failed.http_status = status;
        assert_eq!(
            parse_provider_response(VoiceProvider::Deepseek, &failed)
                .unwrap_err()
                .code,
            code
        );
    }
    for bytes in [&[][..], &[0x01][..]] {
        let mut truncated = response.clone();
        truncated.body_base64 = Some(base64_encode(bytes));
        assert_eq!(
            parse_provider_response(VoiceProvider::Deepseek, &truncated)
                .unwrap_err()
                .code,
            SpeechErrorCode::InvalidAudio
        );
    }
}
