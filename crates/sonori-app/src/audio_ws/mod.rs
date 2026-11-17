#[cfg(test)]
mod tests;

use crate::audio_worker::SynthesisJob;
use crate::voice_locale::resolve_voice_language;
use sonori_audio::{
    build_provider_request, extract_edge_ws_audio_payload, parse_provider_response_owned,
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
    resp.ws_binary_frames.push(bytes);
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
                    ..ProviderWireResponse::default()
                });
            }
            Err(err) => return Err(map_ws_err(&err, should_stop)),
        };

    let mut resp = ProviderWireResponse {
        http_status: handshake.status,
        date_header: handshake.headers.get("date").cloned(),
        ..ProviderWireResponse::default()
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
    let resolved_lang = resolve_voice_language(Some(provider), job.voice_id);
    let target_language = resolved_lang.unwrap_or("zh-CN").to_string();
    let catalog_voice_language = resolved_lang.map(str::to_string);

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
                target_language: target_language.clone(),
                catalog_voice_language: catalog_voice_language.clone(),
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
        let audio = parse_provider_response_owned(provider, response)
            .map_err(|e| e.code.as_str().to_string())?;
        if (job.should_stop)() || !play(&audio, player_rate)? {
            return Ok(false);
        }
    }
    Ok(true)
}
