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
fn all_seven_providers_build_requests_and_parse_responses() {
    let mut base_cfg = ProviderSynthesisConfig {
        provider: VoiceProvider::Openai,
        voice_id: "alloy".into(),
        text: "测试语音合成。".into(),
        api_key: Some("sk-test".into()),
        target_language: "zh-CN".into(),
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

    base_cfg.provider = VoiceProvider::Gemini;
    base_cfg.voice_id = "Kore".into();
    let gemini_req = build_provider_request(&base_cfg).unwrap();
    assert_eq!(
        gemini_req.headers.get("x-goog-api-key").map(String::as_str),
        Some("sk-test")
    );
    assert!(!gemini_req.headers.contains_key("Authorization"));

    base_cfg.provider = VoiceProvider::Minimax;
    base_cfg.voice_id = "female-shaonv".into();
    base_cfg.target_language = "ko-KR".into();
    let minimax_req = build_provider_request(&base_cfg).unwrap();
    let minimax_body = minimax_req.body_json.unwrap();
    assert_eq!(minimax_body["language_boost"], "Korean");

    base_cfg.provider = VoiceProvider::Qwen;
    base_cfg.voice_id = "Cherry".into();
    let qwen_req = build_provider_request(&base_cfg).unwrap();
    assert_eq!(qwen_req.ws_text_frames.len(), 3);

    base_cfg.provider = VoiceProvider::Doubao;
    base_cfg.voice_id = "zh_female_vv_uranus_bigtts".into();
    let doubao_req = build_provider_request(&base_cfg).unwrap();
    assert_eq!(
        doubao_req.headers.get("X-Api-Key").map(String::as_str),
        Some("sk-test")
    );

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
        body_base64: Some(base64_encode(&[0xB0, 0x04, 0x50, 0xFB])),
        ..ProviderWireResponse::default()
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

#[test]
fn binary_providers_parse_raw_bytes_and_frames_without_base64() {
    use crate::codec::decode_audio_to_pcm24k_mono;
    use crate::providers::wire::ProviderWireResponse;
    use crate::providers::wire_parse::{parse_provider_response, parse_provider_response_owned};

    let raw_mp3 = vec![0xFF, 0xFB, 0x90, 0x64, 0x11, 0x22];
    let raw_ptr = raw_mp3.as_ptr();
    let resp = ProviderWireResponse {
        http_status: 200,
        body_bytes: Some(raw_mp3.clone()),
        ..ProviderWireResponse::default()
    };
    assert!(resp.body_base64.is_none());
    assert!(resp.ws_binary_frames_base64.is_empty());
    assert_eq!(parse_provider_response(VoiceProvider::Openai, &resp).unwrap(), raw_mp3);

    let owned_resp = ProviderWireResponse {
        http_status: 200,
        body_bytes: Some(raw_mp3),
        ..ProviderWireResponse::default()
    };
    let moved = parse_provider_response_owned(VoiceProvider::Openai, owned_resp).unwrap();
    assert_eq!(moved.as_ptr(), raw_ptr);
    assert_eq!(moved, vec![0xFF, 0xFB, 0x90, 0x64, 0x11, 0x22]);

    let deepseek_resp = ProviderWireResponse {
        http_status: 200,
        body_bytes: Some(vec![0xB0, 0x04, 0x50, 0xFB]),
        ..ProviderWireResponse::default()
    };
    assert!(deepseek_resp.body_base64.is_none());
    let deepseek_wav =
        parse_provider_response_owned(VoiceProvider::Deepseek, deepseek_resp.clone()).unwrap();
    assert_eq!(
        parse_provider_response(VoiceProvider::Deepseek, &deepseek_resp).unwrap(),
        deepseek_wav
    );
    assert_eq!(
        decode_audio_to_pcm24k_mono(VoiceProvider::Deepseek, &deepseek_wav).unwrap(),
        vec![1200, -1200]
    );

    let qwen_resp = ProviderWireResponse {
        http_status: 101,
        ws_text_events: vec![r#"{"header":{"event":"task-finished"}}"#.into()],
        ws_binary_frames: vec![b"MP3-A-".to_vec(), b"MP3-B".to_vec()],
        ..ProviderWireResponse::default()
    };
    assert!(qwen_resp.body_base64.is_none());
    assert!(qwen_resp.ws_binary_frames_base64.is_empty());
    assert_eq!(
        parse_provider_response(VoiceProvider::Qwen, &qwen_resp).unwrap(),
        b"MP3-A-MP3-B"
    );
    assert_eq!(
        parse_provider_response_owned(VoiceProvider::Qwen, qwen_resp).unwrap(),
        b"MP3-A-MP3-B"
    );

    let build_edge_frame = |audio: &[u8]| {
        let hdr = b"Content-Type:audio/mpeg\r\nPath:audio\r\n";
        let mut frame = (hdr.len() as u16).to_be_bytes().to_vec();
        frame.extend_from_slice(hdr);
        frame.extend_from_slice(audio);
        frame
    };
    let meta_hdr = b"Content-Type:application/json\r\nPath:audio.metadata\r\n";
    let mut meta_frame = (meta_hdr.len() as u16).to_be_bytes().to_vec();
    meta_frame.extend_from_slice(meta_hdr);
    meta_frame.extend_from_slice(br#"{"Metadata":[]}"#);

    let edge_resp = ProviderWireResponse {
        http_status: 101,
        ws_text_events: vec!["Path:turn.end\r\n".into()],
        ws_binary_frames: vec![
            meta_frame,
            build_edge_frame(b"EDGE-1-"),
            build_edge_frame(b"EDGE-2"),
        ],
        ..ProviderWireResponse::default()
    };
    assert!(edge_resp.body_base64.is_none());
    assert!(edge_resp.ws_binary_frames_base64.is_empty());
    assert_eq!(
        parse_provider_response(VoiceProvider::EdgeTTS, &edge_resp).unwrap(),
        b"EDGE-1-EDGE-2"
    );
    assert_eq!(
        parse_provider_response_owned(VoiceProvider::EdgeTTS, edge_resp).unwrap(),
        b"EDGE-1-EDGE-2"
    );
}
