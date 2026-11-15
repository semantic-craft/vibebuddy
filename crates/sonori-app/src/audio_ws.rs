use crate::audio_worker::SynthesisJob;
use sonori_audio::{
    base64_encode, build_provider_request, extract_edge_ws_audio_payload, parse_provider_response,
    split_speech_chunks, EdgeSecMsGecClock, ProviderSynthesisConfig, ProviderWireResponse,
    ProviderWireSpec, SINGLE_CHUNK_MAX_AUDIO_BYTES,
};
use sonori_contract::{SpeechErrorCode, VoiceProvider};
use sonori_macos_sys::{MacosWebSocket, WsError, WsMessage};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const WS_TIMEOUT_SECS: f64 = 15.0;
static EDGE_CLOCK_SKEW_SECS: Mutex<f64> = Mutex::new(0.0);

pub fn edge_clock_skew_lock() -> &'static Mutex<f64> {
    &EDGE_CLOCK_SKEW_SECS
}

pub fn current_unix_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

fn map_ws_err(err: &WsError, should_stop: &dyn Fn() -> bool) -> String {
    if should_stop() || matches!(err, WsError::Cancelled) {
        SpeechErrorCode::Cancelled.as_str().to_string()
    } else if matches!(err, WsError::TimedOut(_)) {
        SpeechErrorCode::TimedOut.as_str().to_string()
    } else {
        SpeechErrorCode::Transport.as_str().to_string()
    }
}

fn send_ws_frame(
    ws: &MacosWebSocket,
    frame: &str,
    should_stop: &dyn Fn() -> bool,
) -> Result<(), String> {
    ws.send_text_interruptible(frame, WS_TIMEOUT_SECS, should_stop)
        .map_err(|e| map_ws_err(&e, should_stop))
}

fn record_ws_binary_frame(
    provider: VoiceProvider,
    bytes: Vec<u8>,
    audio_bytes: &mut usize,
    resp: &mut ProviderWireResponse,
) -> Result<(), String> {
    if bytes.len() > SINGLE_CHUNK_MAX_AUDIO_BYTES + 65_536 {
        return Err(SpeechErrorCode::ExcessiveAudio.as_str().to_string());
    }
    let added = if provider == VoiceProvider::EdgeTTS {
        match extract_edge_ws_audio_payload(&bytes) {
            Ok(Some(payload)) => payload.len(),
            Ok(None) => 0,
            Err(e) => return Err(e.code.as_str().to_string()),
        }
    } else {
        bytes.len()
    };
    *audio_bytes = audio_bytes.saturating_add(added);
    if *audio_bytes > SINGLE_CHUNK_MAX_AUDIO_BYTES {
        return Err(SpeechErrorCode::ExcessiveAudio.as_str().to_string());
    }
    resp.ws_binary_frames_base64.push(base64_encode(&bytes));
    Ok(())
}

fn collect_ws_until(
    ws: &MacosWebSocket,
    provider: VoiceProvider,
    should_stop: &dyn Fn() -> bool,
    audio_bytes: &mut usize,
    resp: &mut ProviderWireResponse,
    is_terminal_text: impl Fn(&str) -> bool,
) -> Result<(), String> {
    loop {
        match ws.receive_interruptible(WS_TIMEOUT_SECS, should_stop) {
            Ok(WsMessage::Text(txt)) => {
                let done = is_terminal_text(&txt);
                resp.ws_text_events.push(txt);
                if done {
                    return Ok(());
                }
            }
            Ok(WsMessage::Binary(bytes)) => {
                record_ws_binary_frame(provider, bytes, audio_bytes, resp)?;
            }
            Ok(WsMessage::Closed { .. }) => return Ok(()),
            Err(err) => return Err(map_ws_err(&err, should_stop)),
        }
    }
}

pub fn execute_ws_wire_request(
    url: &str,
    spec: &ProviderWireSpec,
    should_stop: &dyn Fn() -> bool,
) -> Result<ProviderWireResponse, String> {
    if should_stop() {
        return Err(SpeechErrorCode::Cancelled.as_str().to_string());
    }
    let headers_vec: Vec<(String, String)> = spec
        .headers
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let (ws, handshake) =
        match MacosWebSocket::connect_interruptible(url, &headers_vec, WS_TIMEOUT_SECS, should_stop)
        {
            Ok(conn) => conn,
            Err(WsError::HttpStatus {
                status, headers, ..
            }) => {
                return Ok(ProviderWireResponse {
                    http_status: status,
                    date_header: headers.get("date").cloned(),
                    body_text: None,
                    body_base64: None,
                    ws_text_events: Vec::new(),
                    ws_binary_frames_base64: Vec::new(),
                });
            }
            Err(err) => return Err(map_ws_err(&err, should_stop)),
        };

    let mut resp = ProviderWireResponse {
        http_status: handshake.status,
        date_header: handshake.headers.get("date").cloned(),
        body_text: None,
        body_base64: None,
        ws_text_events: Vec::new(),
        ws_binary_frames_base64: Vec::new(),
    };
    let mut audio_bytes = 0usize;

    if spec.provider == VoiceProvider::Qwen {
        if spec.ws_text_frames.len() < 3 {
            return Err(SpeechErrorCode::Configuration.as_str().to_string());
        }
        send_ws_frame(&ws, &spec.ws_text_frames[0], should_stop)?;
        let mut started = false;
        let mut early_stop = false;
        while !started {
            match ws.receive_interruptible(WS_TIMEOUT_SECS, should_stop) {
                Ok(WsMessage::Text(txt)) => {
                    let is_failed = txt.contains("task-failed");
                    let is_finished = txt.contains("task-finished");
                    let is_started = txt.contains("task-started");
                    resp.ws_text_events.push(txt);
                    if is_failed || is_finished {
                        early_stop = true;
                        break;
                    }
                    if is_started {
                        started = true;
                    }
                }
                Ok(WsMessage::Binary(bytes)) => {
                    record_ws_binary_frame(spec.provider, bytes, &mut audio_bytes, &mut resp)?;
                }
                Ok(WsMessage::Closed { .. }) => {
                    early_stop = true;
                    break;
                }
                Err(err) => return Err(map_ws_err(&err, should_stop)),
            }
        }
        if early_stop {
            return Ok(resp);
        }
        send_ws_frame(&ws, &spec.ws_text_frames[1], should_stop)?;
        send_ws_frame(&ws, &spec.ws_text_frames[2], should_stop)?;
        collect_ws_until(
            &ws,
            spec.provider,
            should_stop,
            &mut audio_bytes,
            &mut resp,
            |txt| txt.contains("task-finished") || txt.contains("task-failed"),
        )?;
        return Ok(resp);
    }

    for frame in &spec.ws_text_frames {
        send_ws_frame(&ws, frame, should_stop)?;
    }
    collect_ws_until(
        &ws,
        spec.provider,
        should_stop,
        &mut audio_bytes,
        &mut resp,
        |txt| txt.contains("Path:turn.end"),
    )?;
    Ok(resp)
}

pub(crate) fn execute_cloud_tts_job_with_clock<F: Fn() -> bool>(
    provider: VoiceProvider,
    job: &SynthesisJob<'_, F>,
    edge_clock_skew: &Mutex<f64>,
    now_fn: impl Fn() -> f64,
    mut synthesize: impl FnMut(&ProviderWireSpec, &F) -> Result<ProviderWireResponse, String>,
    mut play: impl FnMut(&[u8], f32) -> Result<bool, String>,
) -> Result<bool, String> {
    let chunks = split_speech_chunks(job.text).map_err(|e| e.code.as_str().to_string())?;
    let resolved_rate = if provider == VoiceProvider::Deepseek {
        1.0
    } else {
        job.rate.clamp(0.5, 2.0)
    };
    let player_rate = match provider {
        VoiceProvider::Gemini | VoiceProvider::Mimo => resolved_rate,
        VoiceProvider::Openai
        | VoiceProvider::Grok
        | VoiceProvider::Minimax
        | VoiceProvider::Doubao
        | VoiceProvider::Deepseek
        | VoiceProvider::Qwen
        | VoiceProvider::EdgeTTS => 1.0,
    };
    let volume_percent = (job.volume.clamp(0.0, 2.0) * 100.0).round() as u8;
    for (chunk_idx, text) in chunks.into_iter().enumerate() {
        let request_id = format!("gen-{}-{}", job.generation.0, chunk_idx);
        let mut edge_now = (provider == VoiceProvider::EdgeTTS).then(&now_fn);
        let mut retried_edge_403 = false;
        let response = loop {
            if (job.should_stop)() {
                return Ok(false);
            }
            let skew_secs = (provider == VoiceProvider::EdgeTTS)
                .then(|| *edge_clock_skew.lock().unwrap_or_else(|e| e.into_inner()));
            let cfg = ProviderSynthesisConfig {
                provider,
                voice_id: job.voice_id.to_string(),
                text: text.clone(),
                api_key: job.api_key.map(str::to_string),
                target_language: "zh-CN".to_string(),
                catalog_voice_language: Some("zh-CN".to_string()),
                model: None,
                instructions: job.instructions.map(str::to_string),
                speed: resolved_rate,
                pitch_steps: 0,
                volume_percent,
                qwen_endpoint: None,
                request_id: Some(request_id.clone()),
                edge_now_unix_secs: edge_now,
                edge_clock_skew_secs: skew_secs,
            };
            let spec = build_provider_request(&cfg).map_err(|e| e.code.as_str().to_string())?;
            if spec.transport_protocol != "https" && spec.transport_protocol != "wss" {
                return Err(SpeechErrorCode::UnsupportedProvider.as_str().to_string());
            }
            let resp = match synthesize(&spec, job.should_stop) {
                Ok(resp) => resp,
                Err(err) => {
                    if (job.should_stop)() {
                        return Ok(false);
                    }
                    return Err(err);
                }
            };
            if provider == VoiceProvider::EdgeTTS && resp.http_status == 403 && !retried_edge_403 {
                if let Some(date_hdr) = resp.date_header.as_deref() {
                    let used_now = edge_now.unwrap_or_else(&now_fn);
                    let mut guard = edge_clock_skew.lock().unwrap_or_else(|e| e.into_inner());
                    let mut clock = EdgeSecMsGecClock { skew_secs: *guard };
                    if clock.apply_server_date_header(date_hdr, used_now) {
                        *guard = clock.skew_secs;
                        drop(guard);
                        edge_now = Some(now_fn());
                        retried_edge_403 = true;
                        continue;
                    }
                }
            }
            break resp;
        };
        if (job.should_stop)() {
            return Ok(false);
        }
        let audio =
            parse_provider_response(provider, &response).map_err(|e| e.code.as_str().to_string())?;
        if (job.should_stop)() || !play(&audio, player_rate)? {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonori_contract::GenerationId;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    fn sha1(data: &[u8]) -> [u8; 20] {
        let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
        let bit_len = (data.len() as u64) * 8;
        let mut msg = data.to_vec();
        msg.push(0x80);
        while (msg.len() + 8) % 64 != 0 {
            msg.push(0);
        }
        msg.extend_from_slice(&bit_len.to_be_bytes());
        for chunk in msg.chunks_exact(64) {
            let mut w = [0u32; 80];
            for i in 0..16 {
                w[i] = u32::from_be_bytes([
                    chunk[i * 4],
                    chunk[i * 4 + 1],
                    chunk[i * 4 + 2],
                    chunk[i * 4 + 3],
                ]);
            }
            for i in 16..80 {
                w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
            }
            let [mut a, mut b, mut c, mut d, mut e] = h;
            for (i, &wi) in w.iter().enumerate() {
                let (f, k) = match i {
                    0..=19 => ((b & c) | ((!b) & d), 0x5A827999),
                    20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                    40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                    _ => (b ^ c ^ d, 0xCA62C1D6),
                };
                let temp = a
                    .rotate_left(5)
                    .wrapping_add(f)
                    .wrapping_add(e)
                    .wrapping_add(k)
                    .wrapping_add(wi);
                e = d;
                d = c;
                c = b.rotate_left(30);
                b = a;
                a = temp;
            }
            h[0] = h[0].wrapping_add(a);
            h[1] = h[1].wrapping_add(b);
            h[2] = h[2].wrapping_add(c);
            h[3] = h[3].wrapping_add(d);
            h[4] = h[4].wrapping_add(e);
        }
        let mut out = [0u8; 20];
        for (i, word) in h.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    fn accept_ws_nonblocking(listener: &TcpListener, release: &AtomicBool) -> Option<TcpStream> {
        loop {
            if release.load(Ordering::SeqCst) {
                return None;
            }
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 512];
                    while !release.load(Ordering::SeqCst) {
                        let n = stream.read(&mut tmp).unwrap_or(0);
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                            break;
                        }
                    }
                    let req = String::from_utf8_lossy(&buf);
                    let key = req.lines().find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.trim()
                            .eq_ignore_ascii_case("sec-websocket-key")
                            .then(|| v.trim().to_string())
                    })?;
                    let accept = base64_encode(&sha1(
                        format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes(),
                    ));
                    let resp = format!(
                        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    return Some(stream);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(_) => return None,
            }
        }
    }

    fn write_ws_frame(stream: &mut TcpStream, opcode: u8, payload: &[u8]) {
        let mut frame = vec![0x80 | (opcode & 0x0f)];
        if payload.len() < 126 {
            frame.push(payload.len() as u8);
        } else if payload.len() <= u16::MAX as usize {
            frame.push(126);
            frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        } else {
            frame.push(127);
            frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
        }
        frame.extend_from_slice(payload);
        let _ = stream.write_all(&frame);
    }

    fn read_ws_frame_text(stream: &mut TcpStream) -> Option<String> {
        let mut hdr = [0u8; 2];
        stream.read_exact(&mut hdr).ok()?;
        let opcode = hdr[0] & 0x0f;
        let masked = (hdr[1] & 0x80) != 0;
        let mut len = (hdr[1] & 0x7f) as usize;
        if len == 126 {
            let mut ext = [0u8; 2];
            stream.read_exact(&mut ext).ok()?;
            len = u16::from_be_bytes(ext) as usize;
        } else if len == 127 {
            let mut ext = [0u8; 8];
            stream.read_exact(&mut ext).ok()?;
            len = u64::from_be_bytes(ext) as usize;
        }
        let mut mask = [0u8; 4];
        if masked {
            stream.read_exact(&mut mask).ok()?;
        }
        let mut payload = vec![0u8; len];
        stream.read_exact(&mut payload).ok()?;
        if opcode == 8 {
            return None;
        }
        if masked {
            for (i, b) in payload.iter_mut().enumerate() {
                *b ^= mask[i % 4];
            }
        }
        Some(String::from_utf8_lossy(&payload).into_owned())
    }

    #[test]
    fn edge_403_retries_at_most_once_and_persists_learned_clock_skew() {
        let skew = Mutex::new(0.0);
        let client_now = 1_794_103_200.0_f64;
        let server_date = "Sun, 08 Nov 2026 02:10:00 GMT";
        let expected_gec = EdgeSecMsGecClock { skew_secs: 600.0 }.generate_sec_ms_gec(client_now);

        let job = SynthesisJob {
            provider: Some(VoiceProvider::EdgeTTS),
            voice_id: "zh-CN-XiaoxiaoNeural",
            instructions: None,
            text: "First check",
            rate: 1.25,
            volume: 1.0,
            generation: GenerationId(3),
            api_key: None,
            is_isolated: false,
            should_stop: &|| false,
        };
        let mut seen_urls = Vec::new();
        let res = execute_cloud_tts_job_with_clock(
            VoiceProvider::EdgeTTS,
            &job,
            &skew,
            || client_now,
            |spec, _| {
                seen_urls.push(spec.url.clone());
                if seen_urls.len() == 1 {
                    Ok(ProviderWireResponse {
                        http_status: 403,
                        date_header: Some(server_date.to_string()),
                        body_text: None,
                        body_base64: None,
                        ws_text_events: vec![],
                        ws_binary_frames_base64: vec![],
                    })
                } else {
                    assert!(spec.url.contains(&format!("Sec-MS-GEC={expected_gec}")));
                    let hdr = b"Content-Type:audio/mpeg\r\nPath:audio\r\n";
                    let mut frame = (hdr.len() as u16).to_be_bytes().to_vec();
                    frame.extend_from_slice(hdr);
                    frame.extend_from_slice(b"RIFFdata");
                    Ok(ProviderWireResponse {
                        http_status: 101,
                        date_header: None,
                        body_text: None,
                        body_base64: None,
                        ws_text_events: vec!["Path:turn.end\r\n".to_string()],
                        ws_binary_frames_base64: vec![base64_encode(&frame)],
                    })
                }
            },
            |audio, rate| {
                assert_eq!(audio, b"RIFFdata");
                assert!((rate - 1.0).abs() < f32::EPSILON);
                Ok(true)
            },
        );
        assert_eq!(res, Ok(true));
        assert_eq!(seen_urls.len(), 2);
        assert_ne!(seen_urls[0], seen_urls[1]);
        assert!((*skew.lock().unwrap() - 600.0).abs() < 1e-6);

        let mut retry_urls = Vec::new();
        let second = execute_cloud_tts_job_with_clock(
            VoiceProvider::EdgeTTS,
            &job,
            &skew,
            || client_now,
            |spec, _| {
                assert!(spec.url.contains(&format!("Sec-MS-GEC={expected_gec}")));
                retry_urls.push(spec.url.clone());
                Ok(ProviderWireResponse {
                    http_status: 403,
                    date_header: Some(server_date.to_string()),
                    body_text: None,
                    body_base64: None,
                    ws_text_events: vec![],
                    ws_binary_frames_base64: vec![],
                })
            },
            |_, _| panic!("rejected 403 retry must not play"),
        );
        assert_eq!(second, Err("rejected".into()));
        assert_eq!(retry_urls.len(), 2);
    }

    #[test]
    fn qwen_ws_early_task_failed_stops_before_continue_task() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let release = Arc::new(AtomicBool::new(false));
        let release_srv = Arc::clone(&release);
        let frames_seen = Arc::new(Mutex::new(Vec::new()));
        let frames_srv = Arc::clone(&frames_seen);
        let srv = std::thread::spawn(move || {
            let Some(mut stream) = accept_ws_nonblocking(&listener, &release_srv) else {
                return;
            };
            if let Some(first) = read_ws_frame_text(&mut stream) {
                frames_srv.lock().unwrap().push(first);
                write_ws_frame(&mut stream, 1, br#"{"header":{"event":"task-failed"}}"#);
            }
            let _ = stream.set_read_timeout(Some(Duration::from_millis(80)));
            if let Some(extra) = read_ws_frame_text(&mut stream) {
                frames_srv.lock().unwrap().push(extra);
            }
        });

        let cfg = ProviderSynthesisConfig {
            provider: VoiceProvider::Qwen,
            voice_id: "Cherry".into(),
            text: "Hello Qwen".into(),
            api_key: Some("sk-qwen".into()),
            target_language: "zh-CN".into(),
            catalog_voice_language: Some("zh-CN".into()),
            model: None,
            instructions: None,
            speed: 1.0,
            pitch_steps: 0,
            volume_percent: 100,
            qwen_endpoint: None,
            request_id: Some("gen-9-0".into()),
            edge_now_unix_secs: None,
            edge_clock_skew_secs: None,
        };
        let spec = build_provider_request(&cfg).unwrap();
        let url = format!("ws://127.0.0.1:{port}/api-ws/v1/inference");
        let resp = execute_ws_wire_request(&url, &spec, &|| false).unwrap();
        release.store(true, Ordering::SeqCst);
        srv.join().unwrap();

        let err = parse_provider_response(VoiceProvider::Qwen, &resp).unwrap_err();
        assert_eq!(err.code, SpeechErrorCode::Rejected);
        let recorded = frames_seen.lock().unwrap();
        assert_eq!(recorded.len(), 1);
        assert!(recorded[0].contains("run-task"));
        assert!(recorded[0].contains("gen-9-0"));
    }

    #[test]
    fn qwen_ws_aborts_when_binary_audio_exceeds_single_chunk_limit() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let release = Arc::new(AtomicBool::new(false));
        let release_srv = Arc::clone(&release);
        let srv = std::thread::spawn(move || {
            let Some(mut stream) = accept_ws_nonblocking(&listener, &release_srv) else {
                return;
            };
            let _ = read_ws_frame_text(&mut stream);
            write_ws_frame(&mut stream, 1, br#"{"header":{"event":"task-started"}}"#);
            let _ = read_ws_frame_text(&mut stream);
            let _ = read_ws_frame_text(&mut stream);
            let chunk = vec![0xAAu8; 600_000];
            for _ in 0..4 {
                write_ws_frame(&mut stream, 2, &chunk);
            }
            write_ws_frame(&mut stream, 1, br#"{"header":{"event":"task-finished"}}"#);
        });

        let cfg = ProviderSynthesisConfig {
            provider: VoiceProvider::Qwen,
            voice_id: "Cherry".into(),
            text: "Hello".into(),
            api_key: Some("sk-qwen".into()),
            target_language: "zh-CN".into(),
            catalog_voice_language: Some("zh-CN".into()),
            model: None,
            instructions: None,
            speed: 1.0,
            pitch_steps: 0,
            volume_percent: 100,
            qwen_endpoint: None,
            request_id: Some("gen-10-0".into()),
            edge_now_unix_secs: None,
            edge_clock_skew_secs: None,
        };
        let spec = build_provider_request(&cfg).unwrap();
        let url = format!("ws://127.0.0.1:{port}/api-ws/v1/inference");
        let res = execute_ws_wire_request(&url, &spec, &|| false);
        release.store(true, Ordering::SeqCst);
        srv.join().unwrap();

        assert_eq!(res, Err("excessiveAudio".into()));
    }

    #[test]
    fn qwen_multi_chunk_assigns_unique_per_chunk_request_ids() {
        let skew = Mutex::new(0.0);
        let long_text = "First Qwen chunk sentence. ".repeat(14);
        let job = SynthesisJob {
            provider: Some(VoiceProvider::Qwen),
            voice_id: "Cherry",
            instructions: None,
            text: &long_text,
            rate: 1.5,
            volume: 1.0,
            generation: GenerationId(42),
            api_key: Some("sk-qwen"),
            is_isolated: false,
            should_stop: &|| false,
        };
        let mut seen_ids = Vec::new();
        let res = execute_cloud_tts_job_with_clock(
            VoiceProvider::Qwen,
            &job,
            &skew,
            || 0.0,
            |spec, _| {
                let run_task: serde_json::Value =
                    serde_json::from_str(&spec.ws_text_frames[0]).unwrap();
                seen_ids.push(run_task["header"]["task_id"].as_str().unwrap().to_string());
                Ok(ProviderWireResponse {
                    http_status: 101,
                    date_header: None,
                    body_text: None,
                    body_base64: None,
                    ws_text_events: vec![r#"{"header":{"event":"task-finished"}}"#.to_string()],
                    ws_binary_frames_base64: vec![base64_encode(b"RIFF")],
                })
            },
            |_, rate| {
                assert!((rate - 1.0).abs() < f32::EPSILON);
                Ok(true)
            },
        );
        assert_eq!(res, Ok(true));
        assert_eq!(
            seen_ids,
            vec![
                "gen-42-0".to_string(),
                "gen-42-1".to_string(),
                "gen-42-2".to_string()
            ]
        );
    }

    #[test]
    fn abrupt_tcp_drop_propagates_transport_error_instead_of_stream_interrupted() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let release = Arc::new(AtomicBool::new(false));
        let release_srv = Arc::clone(&release);
        let srv = std::thread::spawn(move || {
            let Some(mut stream) = accept_ws_nonblocking(&listener, &release_srv) else {
                return;
            };
            let _ = read_ws_frame_text(&mut stream);
            let _ = read_ws_frame_text(&mut stream);
            drop(stream);
        });

        let cfg = ProviderSynthesisConfig {
            provider: VoiceProvider::EdgeTTS,
            voice_id: "zh-CN-XiaoxiaoNeural".into(),
            text: "Abrupt drop".into(),
            api_key: None,
            target_language: "zh-CN".into(),
            catalog_voice_language: Some("zh-CN".into()),
            model: None,
            instructions: None,
            speed: 1.0,
            pitch_steps: 0,
            volume_percent: 100,
            qwen_endpoint: None,
            request_id: Some("gen-43-0".into()),
            edge_now_unix_secs: Some(1_794_103_200.0),
            edge_clock_skew_secs: Some(0.0),
        };
        let spec = build_provider_request(&cfg).unwrap();
        let url = format!("ws://127.0.0.1:{port}/edge");
        let res = execute_ws_wire_request(&url, &spec, &|| false);
        release.store(true, Ordering::SeqCst);
        srv.join().unwrap();

        assert_eq!(res, Err("transport".into()));
    }
}
