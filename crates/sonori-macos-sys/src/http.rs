use std::collections::BTreeMap;
use std::ffi::{CStr, CString};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub type RawHttpResponse = (u16, BTreeMap<String, String>, Vec<u8>);

pub struct MacosHttpClient;

impl MacosHttpClient {
    pub fn execute(
        url: &str,
        method: &str,
        headers: &[(String, String)],
        body: &[u8],
        timeout_secs: f64,
    ) -> Result<RawHttpResponse, String> {
        Self::execute_interruptible(url, method, headers, body, timeout_secs, || false)
    }

    pub fn execute_interruptible<F: Fn() -> bool>(
        url: &str,
        method: &str,
        headers: &[(String, String)],
        body: &[u8],
        timeout_secs: f64,
        should_stop: F,
    ) -> Result<RawHttpResponse, String> {
        if should_stop() {
            return Err("http request cancelled".to_string());
        }
        #[cfg(target_os = "macos")]
        {
            let c_url = CString::new(url).map_err(|_| "invalid URL string".to_string())?;
            let c_method = CString::new(method).map_err(|_| "invalid HTTP method".to_string())?;
            let mut c_headers_storage = Vec::with_capacity(headers.len());
            for (k, v) in headers {
                let ck = CString::new(k.as_str())
                    .map_err(|_| "invalid header name".to_string())?;
                let cv = CString::new(v.as_str())
                    .map_err(|_| "invalid header value".to_string())?;
                c_headers_storage.push((ck, cv));
            }
            let c_headers: Vec<SonoriHttpHeader> = c_headers_storage
                .iter()
                .map(|(k, v)| SonoriHttpHeader {
                    name: k.as_ptr(),
                    value: v.as_ptr(),
                })
                .collect();

            let (tx, rx) =
                mpsc::channel::<Result<RawHttpResponse, String>>();
            let context = Box::into_raw(Box::new(tx));
            let mut err_buf = [0u8; 512];
            let handle = unsafe {
                sonori_http_start(
                    c_url.as_ptr(),
                    c_method.as_ptr(),
                    c_headers.as_ptr(),
                    c_headers.len(),
                    if body.is_empty() {
                        std::ptr::null()
                    } else {
                        body.as_ptr()
                    },
                    body.len(),
                    timeout_secs,
                    context.cast(),
                    http_callback,
                    http_dispose,
                    err_buf.as_mut_ptr().cast(),
                    err_buf.len(),
                )
            };
            if handle.is_null() {
                drop(unsafe {
                    Box::from_raw(
                        context
                            .cast::<mpsc::Sender<Result<RawHttpResponse, String>>>(),
                    )
                });
                return Err(cstr_buf_to_string(
                    &err_buf,
                    "NSURLSession request failed to start",
                ));
            }

            let op = NativeHttpOperation(handle);
            let timeout_dur = Duration::from_secs_f64(
                if timeout_secs.is_finite() && timeout_secs > 0.0 {
                    timeout_secs
                } else {
                    30.0
                },
            );
            let op_deadline = Instant::now() + timeout_dur;
            let mut cancelling = false;
            let mut timed_out_cancel = false;
            let mut cancel_deadline: Option<Instant> = None;
            loop {
                if !cancelling && should_stop() {
                    unsafe { sonori_http_cancel(op.0) };
                    cancelling = true;
                    cancel_deadline = Some(Instant::now() + Duration::from_millis(120));
                } else if !cancelling && Instant::now() >= op_deadline {
                    unsafe { sonori_http_cancel(op.0) };
                    cancelling = true;
                    timed_out_cancel = true;
                    cancel_deadline = Some(Instant::now() + Duration::from_millis(50));
                }

                match rx.recv_timeout(Duration::from_millis(10)) {
                    Ok(Ok(response)) => {
                        if timed_out_cancel {
                            return Err("timedOut: HTTP request timed out".to_string());
                        }
                        if cancelling || should_stop() {
                            return Err("http request cancelled".to_string());
                        }
                        return Ok(response);
                    }
                    Ok(Err(err)) => {
                        if timed_out_cancel {
                            return Err("timedOut: HTTP request timed out".to_string());
                        }
                        return Err(err);
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        if timed_out_cancel {
                            return Err("timedOut: HTTP request timed out".to_string());
                        }
                        return Err("http request callback disconnected".to_string());
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if let Some(deadline) = cancel_deadline {
                            if Instant::now() >= deadline {
                                return Err(if timed_out_cancel {
                                    "timedOut: HTTP request timed out".to_string()
                                } else {
                                    "http request cancelled".to_string()
                                });
                            }
                        }
                    }
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (url, method, headers, body, timeout_secs, should_stop);
            Err("MacosHttpClient is only supported on macOS".to_string())
        }
    }
}

#[cfg(target_os = "macos")]
#[repr(C)]
pub(crate) struct SonoriHttpHeader {
    pub(crate) name: *const std::ffi::c_char,
    pub(crate) value: *const std::ffi::c_char,
}

#[cfg(target_os = "macos")]
pub(crate) unsafe fn headers_to_map(
    headers: *const SonoriHttpHeader,
    header_count: usize,
) -> BTreeMap<String, String> {
    let mut out_headers = BTreeMap::new();
    if !headers.is_null() && header_count > 0 {
        // SAFETY: Caller guarantees `headers` points to `header_count` valid `SonoriHttpHeader` entries.
        let slice = unsafe { std::slice::from_raw_parts(headers, header_count) };
        for hdr in slice {
            if !hdr.name.is_null() && !hdr.value.is_null() {
                // SAFETY: Non-null `hdr.name` and `hdr.value` are valid NUL-terminated C strings.
                let k = unsafe { CStr::from_ptr(hdr.name) }
                    .to_string_lossy()
                    .to_ascii_lowercase();
                let v = unsafe { CStr::from_ptr(hdr.value) }
                    .to_string_lossy()
                    .into_owned();
                out_headers.insert(k, v);
            }
        }
    }
    out_headers
}

#[cfg(target_os = "macos")]
struct NativeHttpOperation(*mut std::ffi::c_void);

#[cfg(target_os = "macos")]
impl Drop for NativeHttpOperation {
    fn drop(&mut self) {
        unsafe {
            sonori_http_release(self.0);
        }
    }
}

#[cfg(target_os = "macos")]
unsafe extern "C" fn http_callback(
    context: *mut std::ffi::c_void,
    status: u16,
    headers: *const SonoriHttpHeader,
    header_count: usize,
    body: *const u8,
    body_len: usize,
    cancelled: bool,
    timed_out: bool,
    error_message: *const std::ffi::c_char,
) {
    if context.is_null() {
        return;
    }
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        type Outcome = Result<RawHttpResponse, String>;
        // SAFETY: `context` is non-null and points to a live `mpsc::Sender<Outcome>` until `http_dispose`.
        let sender = unsafe { &*context.cast::<mpsc::Sender<Outcome>>() };
        let result = if cancelled {
            Err("http request cancelled".to_string())
        } else if timed_out {
            // SAFETY: `error_message` is either null or a valid NUL-terminated C string from ObjC shim.
            let msg = unsafe { cstr_to_string(error_message, "HTTP request timed out") };
            Err(format!("timedOut: {msg}"))
        } else if !error_message.is_null() {
            // SAFETY: `error_message` is non-null and NUL-terminated.
            Err(unsafe { cstr_to_string(error_message, "NSURLSession error") })
        } else {
            // SAFETY: `headers` / `body` are valid for `header_count` / `body_len` during this callback.
            let out_headers = unsafe { headers_to_map(headers, header_count) };
            let out_bytes = if body.is_null() || body_len == 0 {
                Vec::new()
            } else {
                unsafe { std::slice::from_raw_parts(body, body_len) }.to_vec()
            };
            Ok((status, out_headers, out_bytes))
        };
        let _ = sender.send(result);
    }));
}

#[cfg(target_os = "macos")]
pub(crate) fn cstr_buf_to_string(buf: &[u8], default: &str) -> String {
    let message = match CStr::from_bytes_until_nul(buf) {
        Ok(cstr) => cstr.to_string_lossy().into_owned(),
        Err(_) => String::from_utf8_lossy(buf).into_owned(),
    };
    if message.is_empty() {
        default.to_string()
    } else {
        message
    }
}

#[cfg(target_os = "macos")]
pub(crate) unsafe fn cstr_to_string(ptr: *const std::ffi::c_char, default: &str) -> String {
    if ptr.is_null() {
        default.to_string()
    } else {
        // SAFETY: Caller guarantees `ptr` is a valid NUL-terminated C string.
        let s = unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned();
        if s.is_empty() {
            default.to_string()
        } else {
            s
        }
    }
}

#[cfg(target_os = "macos")]
unsafe extern "C" fn http_dispose(context: *mut std::ffi::c_void) {
    if !context.is_null() {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            type Outcome = Result<RawHttpResponse, String>;
            // SAFETY: `context` was created with `Box::into_raw` and is disposed once.
            unsafe { drop(Box::from_raw(context.cast::<mpsc::Sender<Outcome>>())) };
        }));
    }
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn sonori_http_start(
        url: *const std::ffi::c_char,
        method: *const std::ffi::c_char,
        headers: *const SonoriHttpHeader,
        header_count: usize,
        body: *const u8,
        body_len: usize,
        timeout_secs: f64,
        context: *mut std::ffi::c_void,
        callback: unsafe extern "C" fn(
            *mut std::ffi::c_void,
            u16,
            *const SonoriHttpHeader,
            usize,
            *const u8,
            usize,
            bool,
            bool,
            *const std::ffi::c_char,
        ),
        dispose: unsafe extern "C" fn(*mut std::ffi::c_void),
        error_buf: *mut std::ffi::c_char,
        error_buf_len: usize,
    ) -> *mut std::ffi::c_void;
    fn sonori_http_cancel(handle: *mut std::ffi::c_void);
    fn sonori_http_release(handle: *mut std::ffi::c_void);
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    #[test]
    fn http_client_blocks_redirects_and_lowercases_headers() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        let hits = AtomicUsize::new(0);
        std::thread::scope(|s| {
            s.spawn(|| {
                let (mut stream, _) = listener.accept().unwrap();
                hits.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let redirect_url = format!("http://127.0.0.1:{port}/redirected");
                let resp = format!(
                    "HTTP/1.1 302 Found\r\nLocation: {redirect_url}\r\nX-Test-Header: MixedCase\r\nContent-Length: 4\r\nConnection: close\r\n\r\nnope"
                );
                stream.write_all(resp.as_bytes()).unwrap();
            });
            let url = format!("http://127.0.0.1:{port}/start");
            let (status, headers, body) =
                MacosHttpClient::execute(&url, "GET", &[], &[], 3.0).expect("302 response");
            assert_eq!(status, 302);
            assert_eq!(body, b"nope");
            assert_eq!(
                headers.get("x-test-header").map(String::as_str),
                Some("MixedCase")
            );
            assert!(headers.contains_key("location"));
        });
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn http_client_cancels_stalled_request_when_should_stop_flips() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let accepted = std::sync::Arc::new(AtomicBool::new(false));
        let release_server = std::sync::Arc::new(AtomicBool::new(false));
        let accepted_srv = accepted.clone();
        let release_clone = release_server.clone();
        let server_thread = std::thread::spawn(move || {
            let mut stream = loop {
                if release_clone.load(Ordering::SeqCst) {
                    return;
                }
                match listener.accept() {
                    Ok((s, _)) => break s,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => return,
                }
            };
            let _ = stream.set_nonblocking(false);
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            accepted_srv.store(true, Ordering::SeqCst);
            while !release_clone.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let stop = AtomicBool::new(false);
        let cancelled_at = std::sync::Mutex::new(None);
        let res = std::thread::scope(|s| {
            s.spawn(|| {
                let wait_start = Instant::now();
                while !accepted.load(Ordering::SeqCst) {
                    if wait_start.elapsed() > Duration::from_secs(3) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                std::thread::sleep(Duration::from_millis(20));
                *cancelled_at.lock().unwrap() = Some(Instant::now());
                stop.store(true, Ordering::SeqCst);
            });
            let url = format!("http://127.0.0.1:{port}/slow");
            MacosHttpClient::execute_interruptible(&url, "POST", &[], b"{}", 15.0, || {
                stop.load(Ordering::SeqCst)
            })
        });
        let elapsed = cancelled_at.lock().unwrap().unwrap().elapsed();
        release_server.store(true, Ordering::SeqCst);
        let _ = server_thread.join();
        assert!(res.is_err(), "expected cancellation error, got {res:?}");
        assert!(
            elapsed < Duration::from_millis(400),
            "cancellation took too long: {elapsed:?}"
        );
    }

    #[test]
    fn http_client_reuses_pooled_connections_for_keep_alive_requests() {
        use crate::{poll_fds, PollInterest};
        use std::os::fd::AsRawFd;

        // NSURLSession can open another socket while returning the previous one
        // to the pool. Require at least five requests on one connection and at
        // most two handshakes across the full batch.
        const REQUESTS: usize = 10;
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let accept_count = std::sync::Arc::new(AtomicUsize::new(0));
        let served_count = std::sync::Arc::new(AtomicUsize::new(0));
        let release = std::sync::Arc::new(AtomicBool::new(false));

        let accept_srv = std::sync::Arc::clone(&accept_count);
        let served_srv = std::sync::Arc::clone(&served_count);
        let release_srv = std::sync::Arc::clone(&release);
        let server_thread = std::thread::spawn(move || {
            let incoming = [PollInterest { fd: listener.as_raw_fd(), read: true, write: false }];
            std::thread::scope(|s| {
                while !release_srv.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            accept_srv.fetch_add(1, Ordering::SeqCst);
                            let served_conn = std::sync::Arc::clone(&served_srv);
                            let release_conn = std::sync::Arc::clone(&release_srv);
                            s.spawn(move || {
                                let _ = stream.set_nonblocking(false);
                                let _ = stream.set_read_timeout(Some(Duration::from_millis(25)));
                                let mut pending = Vec::new();
                                let mut tmp = [0u8; 512];
                                while !release_conn.load(Ordering::SeqCst) {
                                    let header_end = pending
                                        .windows(4)
                                        .position(|w| w == b"\r\n\r\n")
                                        .map(|pos| pos + 4);
                                    if let Some(end) = header_end {
                                        pending.drain(..end);
                                        let idx = served_conn.fetch_add(1, Ordering::SeqCst);
                                        let body = format!("reply-{idx}");
                                        let resp = format!(
                                            "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{}",
                                            body.len(),
                                            body
                                        );
                                        if stream.write_all(resp.as_bytes()).is_err()
                                            || stream.flush().is_err()
                                        {
                                            break;
                                        }
                                        continue;
                                    }
                                    match stream.read(&mut tmp) {
                                        Ok(0) => break,
                                        Ok(n) => pending.extend_from_slice(&tmp[..n]),
                                        Err(e)
                                            if matches!(
                                                e.kind(),
                                                std::io::ErrorKind::WouldBlock
                                                    | std::io::ErrorKind::TimedOut
                                            ) => {}
                                        Err(_) => break,
                                    }
                                }
                            });
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            poll_fds(&incoming, 25).expect("wait for a keep-alive connection");
                        }
                        Err(_) => break,
                    }
                }
            });
        });

        for i in 0..REQUESTS {
            let url = format!("http://127.0.0.1:{port}/keepalive/{i}");
            let (status, _, body) =
                MacosHttpClient::execute(&url, "GET", &[], &[], 3.0).expect("keep-alive 200");
            assert_eq!(status, 200);
            assert_eq!(body, format!("reply-{i}").into_bytes());
        }

        release.store(true, Ordering::SeqCst);
        server_thread.join().unwrap();
        assert_eq!(served_count.load(Ordering::SeqCst), REQUESTS);
        let connections = accept_count.load(Ordering::SeqCst);
        assert!(connections <= 2, "{connections} TCP connections for {REQUESTS} requests");
    }

    #[test]
    fn http_client_enforces_per_request_timeout_below_session_default() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let release = std::sync::Arc::new(AtomicBool::new(false));
        let release_srv = std::sync::Arc::clone(&release);
        let server_thread = std::thread::spawn(move || {
            let mut stream = loop {
                if release_srv.load(Ordering::SeqCst) {
                    return;
                }
                match listener.accept() {
                    Ok((s, _)) => break s,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => return,
                }
            };
            let _ = stream.set_nonblocking(false);
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut buf = [0u8; 512];
            let _ = stream.read(&mut buf);
            while !release_srv.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(10));
            }
        });

        let started = Instant::now();
        let url = format!("http://127.0.0.1:{port}/timeout");
        let err = MacosHttpClient::execute(&url, "GET", &[], &[], 0.25)
            .expect_err("stalled request must time out");
        let elapsed = started.elapsed();
        release.store(true, Ordering::SeqCst);
        server_thread.join().unwrap();
        assert!(err.starts_with("timedOut:"), "expected timedOut error, got {err}");
        assert!(
            elapsed < Duration::from_secs(3),
            "per-request timeout took too long: {elapsed:?}"
        );
    }

    #[test]
    fn http_client_enforces_total_wall_clock_timeout_on_drip_feed_response() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let release = std::sync::Arc::new(AtomicBool::new(false));
        let release_srv = std::sync::Arc::clone(&release);
        let server_thread = std::thread::spawn(move || {
            let mut stream = loop {
                if release_srv.load(Ordering::SeqCst) {
                    return;
                }
                match listener.accept() {
                    Ok((s, _)) => break s,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => return,
                }
            };
            let _ = stream.set_nonblocking(false);
            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
            let mut buf = [0u8; 512];
            let _ = stream.read(&mut buf);
            let head = b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: 10000\r\nConnection: close\r\n\r\n";
            if stream.write_all(head).is_err() || stream.flush().is_err() {
                return;
            }
            while !release_srv.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(80));
                if stream.write_all(b"x").is_err() || stream.flush().is_err() {
                    break;
                }
            }
        });

        let started = Instant::now();
        let url = format!("http://127.0.0.1:{port}/drip");
        let err = MacosHttpClient::execute(&url, "GET", &[], &[], 0.25)
            .expect_err("drip-fed response exceeding wall-clock timeout must fail");
        let elapsed = started.elapsed();
        release.store(true, Ordering::SeqCst);
        server_thread.join().unwrap();
        assert!(err.starts_with("timedOut:"), "expected timedOut error, got {err}");
        assert!(
            elapsed < Duration::from_secs(1),
            "drip-feed wall-clock timeout took too long: {elapsed:?}"
        );
    }

    #[test]
    fn http_client_rejects_nul_bytes_in_headers() {
        let bad_name = vec![("X-Bad\0Name".to_string(), "ok".to_string())];
        assert!(MacosHttpClient::execute("http://127.0.0.1:1/", "GET", &bad_name, &[], 1.0).is_err());
        let bad_val = vec![("X-Good".to_string(), "bad\0value".to_string())];
        assert!(MacosHttpClient::execute("http://127.0.0.1:1/", "GET", &bad_val, &[], 1.0).is_err());
    }

    #[test]
    fn http_ffi_callbacks_ignore_null_context_safely() {
        unsafe {
            http_callback(
                std::ptr::null_mut(),
                200,
                std::ptr::null(),
                0,
                std::ptr::null(),
                0,
                false,
                false,
                std::ptr::null(),
            );
            http_dispose(std::ptr::null_mut());
        }
    }
}
