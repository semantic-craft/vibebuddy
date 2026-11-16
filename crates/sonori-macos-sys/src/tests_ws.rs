use super::*;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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

fn base64_std(input: &[u8]) -> String {
    const TBL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in input.chunks(3) {
        let b0 = c[0] as u32;
        let b1 = c.get(1).copied().unwrap_or(0) as u32;
        let b2 = c.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TBL[((n >> 18) & 63) as usize] as char);
        out.push(TBL[((n >> 12) & 63) as usize] as char);
        out.push(if c.len() > 1 { TBL[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if c.len() > 2 { TBL[(n & 63) as usize] as char } else { '=' });
    }
    out
}

fn accept_nonblocking(listener: &TcpListener, release: &AtomicBool) -> Option<TcpStream> {
    loop {
        if release.load(Ordering::SeqCst) {
            return None;
        }
        match listener.accept() {
            Ok((s, _)) => {
                let _ = s.set_nonblocking(false);
                let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
                return Some(s);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(_) => return None,
        }
    }
}

fn read_http_upgrade_headers(stream: &mut TcpStream) -> String {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 512];
    loop {
        let n = stream.read(&mut tmp).unwrap_or(0);
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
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

fn read_ws_client_frame(stream: &mut TcpStream) -> (u8, Vec<u8>) {
    let mut hdr = [0u8; 2];
    stream.read_exact(&mut hdr).unwrap();
    let opcode = hdr[0] & 0x0f;
    let masked = (hdr[1] & 0x80) != 0;
    let mut len = (hdr[1] & 0x7f) as usize;
    if len == 126 {
        let mut ext = [0u8; 2];
        stream.read_exact(&mut ext).unwrap();
        len = u16::from_be_bytes(ext) as usize;
    } else if len == 127 {
        let mut ext = [0u8; 8];
        stream.read_exact(&mut ext).unwrap();
        len = u64::from_be_bytes(ext) as usize;
    }
    let mut mask = [0u8; 4];
    if masked {
        stream.read_exact(&mut mask).unwrap();
    }
    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload).unwrap();
    if masked {
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= mask[i % 4];
        }
    }
    (opcode, payload)
}

fn complete_ws_handshake(stream: &mut TcpStream) {
    let req = read_http_upgrade_headers(stream);
    let key = req
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim().eq_ignore_ascii_case("sec-websocket-key").then(|| v.trim().to_string())
        })
        .expect("Sec-WebSocket-Key");
    let accept = base64_std(&sha1(format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes()));
    let resp = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    stream.write_all(resp.as_bytes()).unwrap();
}

#[test]
fn ws_client_rejects_nul_bytes_and_non_ws_schemes() {
    let bad_name = vec![("X-Bad\0Name".to_string(), "ok".to_string())];
    assert!(matches!(
        MacosWebSocket::connect("ws://127.0.0.1:1/", &bad_name, 1.0),
        Err(WsError::Transport(_))
    ));
    let bad_val = vec![("X-Good".to_string(), "bad\0value".to_string())];
    assert!(matches!(
        MacosWebSocket::connect("ws://127.0.0.1:1/", &bad_val, 1.0),
        Err(WsError::Transport(_))
    ));
    assert!(matches!(
        MacosWebSocket::connect("ws://127.0.0.1:1/\0bad", &[], 1.0),
        Err(WsError::Transport(_))
    ));
    assert!(matches!(
        MacosWebSocket::connect("https://127.0.0.1:1/", &[], 1.0),
        Err(WsError::Transport(_))
    ));
    for bad_timeout in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX, 1e30, -0.5] {
        assert!(matches!(
            MacosWebSocket::connect("ws://127.0.0.1:1/", &[], bad_timeout),
            Err(WsError::Transport(_))
        ));
    }
}

#[test]
fn ws_client_captures_403_status_and_date_header_on_upgrade_rejection() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let release = Arc::new(AtomicBool::new(false));
    let release_srv = Arc::clone(&release);
    let seen_req = Arc::new(Mutex::new(String::new()));
    let seen_req_srv = Arc::clone(&seen_req);
    let srv = std::thread::spawn(move || {
        let Some(mut stream) = accept_nonblocking(&listener, &release_srv) else {
            return;
        };
        let req = read_http_upgrade_headers(&mut stream);
        *seen_req_srv.lock().unwrap() = req;
        let resp = "HTTP/1.1 403 Forbidden\r\nDate: Sat, 14 Nov 2026 05:10:00 GMT\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        let _ = stream.write_all(resp.as_bytes());
    });

    let url = format!("ws://127.0.0.1:{port}/ws");
    let headers = vec![("Authorization".to_string(), "Bearer tok-403".to_string())];
    let err = MacosWebSocket::connect(&url, &headers, 5.0)
        .err()
        .expect("403 must return error");
    release.store(true, Ordering::SeqCst);
    srv.join().unwrap();

    match err {
        WsError::HttpStatus { status, headers, .. } => {
            assert_eq!(status, 403);
            assert_eq!(
                headers.get("date").map(String::as_str),
                Some("Sat, 14 Nov 2026 05:10:00 GMT")
            );
        }
        other => panic!("expected WsError::HttpStatus(403), got {other:?}"),
    }
    assert!(seen_req
        .lock()
        .unwrap()
        .contains("Authorization: Bearer tok-403"));
}

#[test]
fn ws_client_exchanges_text_binary_and_close_frames() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let release = Arc::new(AtomicBool::new(false));
    let release_srv = Arc::clone(&release);
    let srv = std::thread::spawn(move || {
        let Some(mut stream) = accept_nonblocking(&listener, &release_srv) else {
            return;
        };
        complete_ws_handshake(&mut stream);
        let (op, msg) = read_ws_client_frame(&mut stream);
        assert_eq!(op, 1);
        assert_eq!(msg, b"ping");
        write_ws_frame(&mut stream, 1, b"pong");
        write_ws_frame(&mut stream, 2, &[1, 2, 3, 4]);
        write_ws_frame(&mut stream, 8, &[0x03, 0xe8, b'o', b'k']);
    });

    let url = format!("ws://127.0.0.1:{port}/echo");
    let (ws, handshake) = MacosWebSocket::connect(&url, &[], 5.0).unwrap();
    assert_eq!(handshake.status, 101);
    ws.send_text("ping", 5.0).unwrap();
    assert_eq!(ws.receive(5.0).unwrap(), WsMessage::Text("pong".into()));
    assert_eq!(ws.receive(5.0).unwrap(), WsMessage::Binary(vec![1, 2, 3, 4]));
    assert_eq!(
        ws.receive(5.0).unwrap(),
        WsMessage::Closed {
            code: 1000,
            reason: "ok".into()
        }
    );
    release.store(true, Ordering::SeqCst);
    srv.join().unwrap();
}

#[test]
fn ws_client_cancels_stalled_receive_when_should_stop_flips() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let ready = Arc::new(AtomicBool::new(false));
    let release = Arc::new(AtomicBool::new(false));
    let ready_srv = Arc::clone(&ready);
    let release_srv = Arc::clone(&release);
    let srv = std::thread::spawn(move || {
        let Some(mut stream) = accept_nonblocking(&listener, &release_srv) else {
            return;
        };
        complete_ws_handshake(&mut stream);
        ready_srv.store(true, Ordering::SeqCst);
        while !release_srv.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(10));
        }
    });

    let stop = AtomicBool::new(false);
    let cancelled_at = Mutex::new(None);
    let url = format!("ws://127.0.0.1:{port}/stall");
    let (ws, _) = MacosWebSocket::connect(&url, &[], 5.0).unwrap();
    let res = std::thread::scope(|s| {
        s.spawn(|| {
            let wait_start = Instant::now();
            while !ready.load(Ordering::SeqCst) && wait_start.elapsed() < Duration::from_secs(3) {
                std::thread::sleep(Duration::from_millis(5));
            }
            std::thread::sleep(Duration::from_millis(20));
            *cancelled_at.lock().unwrap() = Some(Instant::now());
            stop.store(true, Ordering::SeqCst);
        });
        ws.receive_interruptible(15.0, || stop.load(Ordering::SeqCst))
    });
    let elapsed = cancelled_at.lock().unwrap().unwrap().elapsed();
    let post_cancel_started = Instant::now();
    let post_receive = ws.receive(5.0);
    let post_send = ws.send_text("after-cancel", 5.0);
    let post_elapsed = post_cancel_started.elapsed();
    release.store(true, Ordering::SeqCst);
    srv.join().unwrap();
    assert_eq!(res, Err(WsError::Cancelled));
    assert!(
        elapsed < Duration::from_millis(400),
        "WS cancellation took too long: {elapsed:?}"
    );
    assert!(
        matches!(post_receive, Err(WsError::Transport(_))),
        "got {post_receive:?}"
    );
    assert!(
        matches!(post_send, Err(WsError::Transport(_))),
        "got {post_send:?}"
    );
    assert!(
        post_elapsed < Duration::from_millis(100),
        "post-cancel reuse took too long: {post_elapsed:?}"
    );
}

#[test]
fn ws_client_receives_binary_frame_above_one_mib() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let release = Arc::new(AtomicBool::new(false));
    let release_srv = Arc::clone(&release);
    let large_payload: Vec<u8> = (0..1_300_000usize).map(|i| (i % 251) as u8).collect();
    let payload_srv = large_payload.clone();
    let srv = std::thread::spawn(move || {
        let Some(mut stream) = accept_nonblocking(&listener, &release_srv) else {
            return;
        };
        complete_ws_handshake(&mut stream);
        write_ws_frame(&mut stream, 2, &payload_srv);
        write_ws_frame(&mut stream, 8, &[0x03, 0xe8]);
    });

    let url = format!("ws://127.0.0.1:{port}/big");
    let (ws, _) = MacosWebSocket::connect(&url, &[], 5.0).unwrap();
    match ws.receive(5.0).unwrap() {
        WsMessage::Binary(received) => {
            assert_eq!(received.len(), 1_300_000);
            assert_eq!(received, large_payload);
        }
        other => panic!("expected WsMessage::Binary(1_300_000), got {other:?}"),
    }
    release.store(true, Ordering::SeqCst);
    srv.join().unwrap();
}

#[test]
fn ws_client_enforces_connect_timeout_when_upgrade_stalls() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let release = Arc::new(AtomicBool::new(false));
    let release_srv = Arc::clone(&release);
    let srv = std::thread::spawn(move || {
        let Some(mut stream) = accept_nonblocking(&listener, &release_srv) else {
            return;
        };
        let _ = read_http_upgrade_headers(&mut stream);
        while !release_srv.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(10));
        }
    });

    let started = Instant::now();
    let url = format!("ws://127.0.0.1:{port}/stall-upgrade");
    let err = MacosWebSocket::connect(&url, &[], 0.25)
        .err()
        .expect("stalled upgrade must time out");
    let elapsed = started.elapsed();
    release.store(true, Ordering::SeqCst);
    srv.join().unwrap();
    assert!(
        matches!(err, WsError::TimedOut(_)),
        "expected WsError::TimedOut, got {err:?}"
    );
    assert!(
        elapsed < Duration::from_secs(2),
        "WS connect timeout took too long: {elapsed:?}"
    );
}

#[test]
fn ws_client_receive_after_close_fails_fast_without_hanging() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let release = Arc::new(AtomicBool::new(false));
    let release_srv = Arc::clone(&release);
    let srv = std::thread::spawn(move || {
        let Some(mut stream) = accept_nonblocking(&listener, &release_srv) else {
            return;
        };
        complete_ws_handshake(&mut stream);
        write_ws_frame(&mut stream, 8, &[0x03, 0xe8, b'b', b'y', b'e']);
        while !release_srv.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(10));
        }
    });

    let url = format!("ws://127.0.0.1:{port}/closed");
    let (ws, _) = MacosWebSocket::connect(&url, &[], 5.0).unwrap();
    assert_eq!(
        ws.receive(5.0).unwrap(),
        WsMessage::Closed {
            code: 1000,
            reason: "bye".into()
        }
    );
    let started = Instant::now();
    let second = ws.receive_interruptible(5.0, || false);
    let elapsed = started.elapsed();
    let send_after_close = ws.send_text("late", 5.0);
    release.store(true, Ordering::SeqCst);
    srv.join().unwrap();
    assert!(matches!(second, Err(WsError::Transport(_))), "got {second:?}");
    assert!(
        matches!(send_after_close, Err(WsError::Transport(_))),
        "got {send_after_close:?}"
    );
    assert!(
        elapsed < Duration::from_millis(250),
        "post-close receive took too long: {elapsed:?}"
    );
}
