#[cfg(target_os = "macos")]
#[path = "../../../Tests/support/loopback.rs"]
mod loopback;
#[cfg(target_os = "macos")]
use sonori_macos_sys::{poll_fds, PollInterest};

#[cfg(target_os = "macos")]
#[path = "../../../Tests/support/main_loop.rs"]
mod main_loop;

#[cfg(target_os = "macos")]
fn main() {
    use sonori_app::audio_worker::{
        execute_synthesis_job_with_clock, execute_synthesis_job_with_transport,
        execute_wire_request, SynthesisJob,
    };
    use sonori_app::audio_ws::edge_clock_skew_lock;
    use sonori_audio::base64_encode;
    use sonori_contract::{GenerationId, VoiceProvider};
    use sonori_macos_sys::AvSpeechEngine;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc, Mutex,
    };
    use std::time::Duration;

    fn minimal_wav_24k_mono(duration_ms: u32) -> Vec<u8> {
        let num_samples = 24_000u32 * duration_ms / 1000;
        let data_bytes = num_samples * 2;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&24_000u32.to_le_bytes());
        wav.extend_from_slice(&(24_000u32 * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        wav.resize(44 + data_bytes as usize, 0);
        wav
    }

    fn sha1(data: &[u8]) -> [u8; 20] {
        let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
        let bit_len = (data.len() as u64) * 8;
        let mut msg = data.to_vec();
        msg.push(0x80);
        while !(msg.len() + 8).is_multiple_of(64) {
            msg.push(0);
        }
        msg.extend_from_slice(&bit_len.to_be_bytes());
        for chunk in msg.as_chunks::<64>().0 {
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

    const CLIENT_TIME: f64 = 1_794_103_200.0; // 2026-11-08 02:00 UTC

    fn read_http_upgrade_headers(stream: &mut TcpStream) -> String {
        let mut buf = Vec::new();
        let mut tmp = [0u8; 512];
        while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = stream.read(&mut tmp).unwrap();
            assert_ne!(n, 0, "incomplete WebSocket upgrade");
            buf.extend_from_slice(&tmp[..n]);
        }
        String::from_utf8(buf).unwrap()
    }

    fn send_ws_101(stream: &mut TcpStream, req: &str) {
        let key = req
            .lines()
            .find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.trim()
                    .eq_ignore_ascii_case("sec-websocket-key")
                    .then(|| v.trim().to_string())
            })
            .expect("Sec-WebSocket-Key");
        let accept = base64_encode(&sha1(
            format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes(),
        ));
        let resp = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
        );
        stream.write_all(resp.as_bytes()).unwrap();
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

    fn read_ws_text_frame(stream: &mut TcpStream) -> Option<String> {
        loop {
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
            if masked {
                for (i, b) in payload.iter_mut().enumerate() {
                    *b ^= mask[i % 4];
                }
            }
            if opcode == 8 {
                return None;
            }
            if opcode == 1 {
                return Some(String::from_utf8_lossy(&payload).into_owned());
            }
        }
    }

    fn rewrite_wss_to_local(spec_url: &str, port: u16) -> String {
        let without_scheme = spec_url
            .strip_prefix("wss://")
            .or_else(|| spec_url.strip_prefix("https://"))
            .unwrap_or(spec_url);
        let path_and_query = match without_scheme.split_once('/') {
            Some((_, rest)) => rest,
            None => "",
        };
        format!("ws://127.0.0.1:{port}/{path_and_query}")
    }

    use main_loop::pump_until;

    let wav = minimal_wav_24k_mono(50);

    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let wav_srv = wav.clone();
        let seen_actions = Arc::new(Mutex::new(Vec::<String>::new()));
        let actions_srv = Arc::clone(&seen_actions);
        let srv = std::thread::spawn(move || {
            let mut stream = loopback::accept(&listener);
            let req = read_http_upgrade_headers(&mut stream);
            assert!(req.contains("Authorization: Bearer sk-qwen-fixture"));
            send_ws_101(&mut stream, &req);

            let run_task = read_ws_text_frame(&mut stream).unwrap();
            let run_json: serde_json::Value = serde_json::from_str(&run_task).unwrap();
            assert_eq!(run_json["header"]["task_id"], "gen-21-0");
            let wire_rate = run_json["payload"]["parameters"]["rate"].as_f64().unwrap();
            assert!((wire_rate - 1.4).abs() < 1e-4, "unexpected Qwen rate: {wire_rate}");
            actions_srv
                .lock()
                .unwrap()
                .push(run_json["header"]["action"].as_str().unwrap().to_string());

            write_ws_frame(&mut stream, 1, br#"{"header":{"event":"task-started"}}"#);

            let cont = read_ws_text_frame(&mut stream).unwrap();
            let cont_json: serde_json::Value = serde_json::from_str(&cont).unwrap();
            actions_srv
                .lock()
                .unwrap()
                .push(cont_json["header"]["action"].as_str().unwrap().to_string());

            let fin = read_ws_text_frame(&mut stream).unwrap();
            let fin_json: serde_json::Value = serde_json::from_str(&fin).unwrap();
            actions_srv
                .lock()
                .unwrap()
                .push(fin_json["header"]["action"].as_str().unwrap().to_string());

            write_ws_frame(&mut stream, 2, &wav_srv);
            write_ws_frame(&mut stream, 1, br#"{"header":{"event":"task-finished"}}"#);
        });

        let started = Arc::new(AtomicUsize::new(0));
        let started_worker = Arc::clone(&started);
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut av = AvSpeechEngine::new();
            let job = SynthesisJob {
                provider: Some(VoiceProvider::Qwen),
                voice_id: "Cherry",
                instructions: None,
                text: "Qwen runtime playback check.",
                rate: 1.4,
                volume: 0.0,
                generation: GenerationId(21),
                api_key: Some("sk-qwen-fixture"),
                is_isolated: false,
                should_stop: &|| false,
            };
            tx.send(execute_synthesis_job_with_transport(
                &mut av,
                &job,
                || {
                    started_worker.fetch_add(1, Ordering::SeqCst);
                },
                |spec, stop| {
                    let local = rewrite_wss_to_local(&spec.url, port);
                    execute_wire_request(&local, spec, stop)
                },
            ))
            .unwrap();
        });
        let res = pump_until(&rx, Duration::from_secs(10));
        worker.join().unwrap();
        srv.join().unwrap();
        assert_eq!(res, Ok(true));
        assert_eq!(started.load(Ordering::SeqCst), 1);
        assert_eq!(
            *seen_actions.lock().unwrap(),
            vec!["run-task", "continue-task", "finish-task"]
        );
        println!("PASS (1) Qwen WS happy path sequenced lifecycle, streamed WAV, and fired on_started once");
    }

    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let wav_srv = wav.clone();
        let server_date_srv = "Sun, 08 Nov 2026 04:00:00 GMT";
        let seen_gecs = Arc::new(Mutex::new(Vec::<String>::new()));
        let gecs_srv = Arc::clone(&seen_gecs);
        let srv = std::thread::spawn(move || {
            for attempt in 0..2 {
                let mut stream = loopback::accept(&listener);
                let req = read_http_upgrade_headers(&mut stream);
                let gec = req
                    .lines()
                    .next()
                    .and_then(|line| line.split("Sec-MS-GEC=").nth(1))
                    .and_then(|tail| tail.split(['&', ' ']).next())
                    .unwrap_or("")
                    .to_string();
                gecs_srv.lock().unwrap().push(gec);
                if attempt == 0 {
                    let resp = format!(
                        "HTTP/1.1 403 Forbidden\r\nDate: {server_date_srv}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = stream.write_all(resp.as_bytes());
                } else {
                    send_ws_101(&mut stream, &req);
                    let cfg_frame = read_ws_text_frame(&mut stream).unwrap();
                    let ssml_frame = read_ws_text_frame(&mut stream).unwrap();
                    assert!(cfg_frame.contains("Path:speech.config"));
                    assert!(ssml_frame.contains("Path:ssml"));
                    let hdr = b"Content-Type:audio/mpeg\r\nPath:audio\r\n";
                    let mut frame = (hdr.len() as u16).to_be_bytes().to_vec();
                    frame.extend_from_slice(hdr);
                    frame.extend_from_slice(&wav_srv);
                    write_ws_frame(&mut stream, 2, &frame);
                    write_ws_frame(&mut stream, 1, b"X-RequestId:gen-22-0\r\nPath:turn.end\r\n\r\n{}");
                }
            }
        });

        let started = Arc::new(AtomicUsize::new(0));
        let started_worker = Arc::clone(&started);
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut av = AvSpeechEngine::new();
            let job = SynthesisJob {
                provider: Some(VoiceProvider::EdgeTTS),
                voice_id: "zh-CN-XiaoxiaoNeural",
                instructions: None,
                text: "Edge skew retry check.",
                rate: 1.2,
                volume: 0.0,
                generation: GenerationId(22),
                api_key: None,
                is_isolated: false,
                should_stop: &|| false,
            };
            tx.send(execute_synthesis_job_with_clock(
                &mut av,
                &job,
                |_| {
                    started_worker.fetch_add(1, Ordering::SeqCst);
                },
                |spec, stop| {
                    let local = rewrite_wss_to_local(&spec.url, port);
                    execute_wire_request(&local, spec, stop)
                },
                || CLIENT_TIME,
            ))
            .unwrap();
        });
        let res = pump_until(&rx, Duration::from_secs(10));
        worker.join().unwrap();
        srv.join().unwrap();
        assert_eq!(res, Ok(true));
        assert_eq!(started.load(Ordering::SeqCst), 1);
        let gecs = seen_gecs.lock().unwrap();
        assert_eq!(gecs.len(), 2);
        assert_ne!(gecs[0], gecs[1]);
        assert_eq!(*edge_clock_skew_lock().lock().unwrap(), 7200.0);
        println!("PASS (2) Edge WS 403 Date header updated clock skew, retried once with fresh Sec-MS-GEC, and played audio");
    }

    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let wav_srv = wav.clone();
        let srv = std::thread::spawn(move || {
            let mut stream = loopback::accept(&listener);
            let req = read_http_upgrade_headers(&mut stream);
            send_ws_101(&mut stream, &req);
            let _ = read_ws_text_frame(&mut stream);
            let _ = read_ws_text_frame(&mut stream);
            let hdr = b"Content-Type:audio/mpeg\r\nPath:audio\r\n";
            let mut frame = (hdr.len() as u16).to_be_bytes().to_vec();
            frame.extend_from_slice(hdr);
            frame.extend_from_slice(&wav_srv);
            write_ws_frame(&mut stream, 2, &frame);
            write_ws_frame(&mut stream, 8, &[0x03, 0xe8]);
        });

        let started = Arc::new(AtomicUsize::new(0));
        let started_worker = Arc::clone(&started);
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut av = AvSpeechEngine::new();
            let job = SynthesisJob {
                provider: Some(VoiceProvider::EdgeTTS),
                voice_id: "zh-CN-XiaoxiaoNeural",
                instructions: None,
                text: "Truncated stream.",
                rate: 1.0,
                volume: 0.0,
                generation: GenerationId(23),
                api_key: None,
                is_isolated: false,
                should_stop: &|| false,
            };
            tx.send(execute_synthesis_job_with_clock(
                &mut av,
                &job,
                |_| {
                    started_worker.fetch_add(1, Ordering::SeqCst);
                },
                |spec, stop| {
                    let local = rewrite_wss_to_local(&spec.url, port);
                    execute_wire_request(&local, spec, stop)
                },
                || CLIENT_TIME,
            ))
            .unwrap();
        });
        let res = pump_until(&rx, Duration::from_secs(10));
        worker.join().unwrap();
        srv.join().unwrap();
        assert_eq!(res, Err("streamInterrupted".into()));
        assert_eq!(started.load(Ordering::SeqCst), 0);
        println!("PASS (3) Edge WS close before Path:turn.end failed with streamInterrupted and zero system-speech fallback");
    }

    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (request, accepted) = mpsc::channel();
        let (finish, hold) = mpsc::channel();
        let srv = std::thread::spawn(move || {
            let mut stream = loopback::accept(&listener);
            let req = read_http_upgrade_headers(&mut stream);
            send_ws_101(&mut stream, &req);
            read_ws_text_frame(&mut stream).expect("client text frame");
            request.send(()).unwrap();
            let _ = hold.recv();
        });

        let stop = Arc::new(AtomicBool::new(false));
        let stop_worker = Arc::clone(&stop);
        let started = Arc::new(AtomicUsize::new(0));
        let started_worker = Arc::clone(&started);
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut av = AvSpeechEngine::new();
            let job = SynthesisJob {
                provider: Some(VoiceProvider::Qwen),
                voice_id: "Cherry",
                instructions: None,
                text: "Stalled WS.",
                rate: 1.0,
                volume: 0.0,
                generation: GenerationId(24),
                api_key: Some("sk-qwen"),
                is_isolated: false,
                should_stop: &|| stop_worker.load(Ordering::SeqCst),
            };
            tx.send(execute_synthesis_job_with_transport(
                &mut av,
                &job,
                || {
                    started_worker.fetch_add(1, Ordering::SeqCst);
                },
                |spec, stop| {
                    let local = rewrite_wss_to_local(&spec.url, port);
                    execute_wire_request(&local, spec, stop)
                },
            ))
            .unwrap();
        });
        pump_until(&accepted, Duration::from_secs(3));
        stop.store(true, Ordering::SeqCst);
        let res = pump_until(&rx, Duration::from_millis(250));
        worker.join().unwrap();
        finish.send(()).unwrap();
        srv.join().unwrap();
        assert_eq!(res, Ok(false));
        assert_eq!(started.load(Ordering::SeqCst), 0);
        println!("PASS stalled WS cancellation");
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {}
