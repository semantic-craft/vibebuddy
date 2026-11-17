use std::collections::BTreeMap;
use std::ffi::CString;
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
use crate::http::{cstr_buf_to_string, cstr_to_string, headers_to_map, SonoriHttpHeader};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WsHandshake {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WsMessage {
    Text(String),
    Binary(Vec<u8>),
    Closed { code: u16, reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WsError {
    HttpStatus {
        status: u16,
        headers: BTreeMap<String, String>,
        message: String,
    },
    Cancelled,
    TimedOut(String),
    Transport(String),
}

impl std::fmt::Display for WsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::HttpStatus { status, message, .. } => write!(f, "HTTP {status}: {message}"),
            Self::Cancelled => write!(f, "WebSocket operation cancelled"),
            Self::TimedOut(msg) => write!(f, "WebSocket timed out: {msg}"),
            Self::Transport(msg) => write!(f, "WebSocket transport error: {msg}"),
        }
    }
}

pub struct MacosWebSocket {
    #[cfg(target_os = "macos")]
    op: NativeWsOperation,
    #[cfg(target_os = "macos")]
    rx: mpsc::Receiver<WsNativeEvent>,
    #[cfg(target_os = "macos")]
    terminal_seen: std::sync::atomic::AtomicBool,
}

impl MacosWebSocket {
    pub fn connect(
        url: &str,
        headers: &[(String, String)],
        timeout_secs: f64,
    ) -> Result<(Self, WsHandshake), WsError> {
        Self::connect_interruptible(url, headers, timeout_secs, || false)
    }

    pub fn connect_interruptible<F: Fn() -> bool>(
        url: &str,
        headers: &[(String, String)],
        timeout_secs: f64,
        should_stop: F,
    ) -> Result<(Self, WsHandshake), WsError> {
        Self::validate_timeout(timeout_secs)?;
        if should_stop() {
            return Err(WsError::Cancelled);
        }
        let lower = url.trim().to_ascii_lowercase();
        if !lower.starts_with("ws://") && !lower.starts_with("wss://") {
            return Err(WsError::Transport(
                "WebSocket URL must use ws:// or wss://".to_string(),
            ));
        }
        #[cfg(target_os = "macos")]
        {
            let c_url = CString::new(url).map_err(|_| WsError::Transport("invalid URL string".into()))?;
            let mut c_headers_storage = Vec::with_capacity(headers.len());
            for (k, v) in headers {
                let ck = CString::new(k.as_str())
                    .map_err(|_| WsError::Transport("invalid header name".into()))?;
                let cv = CString::new(v.as_str())
                    .map_err(|_| WsError::Transport("invalid header value".into()))?;
                c_headers_storage.push((ck, cv));
            }
            let c_headers: Vec<SonoriHttpHeader> = c_headers_storage
                .iter()
                .map(|(k, v)| SonoriHttpHeader {
                    name: k.as_ptr(),
                    value: v.as_ptr(),
                })
                .collect();

            let (tx, rx) = mpsc::channel::<WsNativeEvent>();
            let context = Box::into_raw(Box::new(WsCallbackContext {
                sender: std::sync::Mutex::new(tx),
            }));
            let mut err_buf = [0u8; 512];
            let handle = unsafe {
                sonori_ws_connect(
                    c_url.as_ptr(),
                    if c_headers.is_empty() {
                        std::ptr::null()
                    } else {
                        c_headers.as_ptr()
                    },
                    c_headers.len(),
                    timeout_secs,
                    context.cast(),
                    ws_event_callback,
                    ws_dispose,
                    err_buf.as_mut_ptr().cast(),
                    err_buf.len(),
                )
            };
            if handle.is_null() {
                drop(unsafe { Box::from_raw(context) });
                return Err(WsError::Transport(cstr_buf_to_string(
                    &err_buf,
                    "NSURLSessionWebSocketTask failed to start",
                )));
            }

            let ws = Self {
                op: NativeWsOperation(handle),
                rx,
                terminal_seen: std::sync::atomic::AtomicBool::new(false),
            };
            match ws.wait_for_event(timeout_secs, &should_stop)? {
                WsNativeEvent::Open { status, headers } => Ok((ws, WsHandshake { status, headers })),
                WsNativeEvent::Failed {
                    status,
                    headers,
                    cancelled,
                    timed_out,
                    message,
                } => {
                    if cancelled || should_stop() {
                        Err(WsError::Cancelled)
                    } else if timed_out {
                        Err(WsError::TimedOut(message))
                    } else if status > 0 {
                        Err(WsError::HttpStatus {
                            status,
                            headers,
                            message,
                        })
                    } else {
                        Err(WsError::Transport(message))
                    }
                }
                WsNativeEvent::Closed { code, reason } => Err(WsError::Transport(format!(
                    "WebSocket closed during handshake ({code}): {reason}"
                ))),
                WsNativeEvent::SendOk | WsNativeEvent::Text(_) | WsNativeEvent::Binary(_) => {
                    Err(WsError::Transport(
                        "unexpected event during WebSocket handshake".to_string(),
                    ))
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (url, headers, timeout_secs, should_stop);
            Err(WsError::Transport(
                "MacosWebSocket is only supported on macOS".to_string(),
            ))
        }
    }

    fn validate_timeout(timeout_secs: f64) -> Result<Option<Duration>, WsError> {
        if !timeout_secs.is_finite() || timeout_secs < 0.0 {
            return Err(WsError::Transport(
                "WebSocket timeout must be finite and non-negative".to_string(),
            ));
        }
        if timeout_secs == 0.0 {
            return Ok(None);
        }
        let dur = Duration::try_from_secs_f64(timeout_secs)
            .map_err(|_| WsError::Transport("WebSocket timeout out of range".to_string()))?;
        if Instant::now().checked_add(dur).is_none() {
            return Err(WsError::Transport(
                "WebSocket timeout out of range".to_string(),
            ));
        }
        Ok(Some(dur))
    }

    #[cfg(target_os = "macos")]
    fn cancel_operation(&self) {
        self.terminal_seen
            .store(true, std::sync::atomic::Ordering::Release);
        unsafe { sonori_ws_cancel(self.op.0) };
    }

    #[cfg(target_os = "macos")]
    fn mark_terminal_if_needed(&self, ev: &WsNativeEvent) {
        if matches!(
            ev,
            WsNativeEvent::Closed { .. } | WsNativeEvent::Failed { .. }
        ) {
            self.terminal_seen
                .store(true, std::sync::atomic::Ordering::Release);
        }
    }

    fn preflight_interruptible<F: Fn() -> bool>(
        &self,
        timeout_secs: f64,
        should_stop: &F,
    ) -> Result<(), WsError> {
        Self::validate_timeout(timeout_secs)?;
        if should_stop() {
            #[cfg(target_os = "macos")]
            self.cancel_operation();
            return Err(WsError::Cancelled);
        }
        #[cfg(target_os = "macos")]
        if self.terminal_seen.load(std::sync::atomic::Ordering::Acquire) {
            return Err(WsError::Transport("WebSocket is not open".to_string()));
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn handle_rejected_op<T, F: Fn() -> bool, M>(
        &self,
        timeout_secs: f64,
        should_stop: &F,
        err_buf: &[u8],
        default_msg: &str,
        map_event: M,
    ) -> Result<T, WsError>
    where
        M: FnOnce(&Self, WsNativeEvent, &F) -> Result<T, WsError>,
    {
        if !self.terminal_seen.load(std::sync::atomic::Ordering::Acquire) {
            let wait_secs = if timeout_secs > 0.0 {
                timeout_secs.min(1.0)
            } else {
                1.0
            };
            let ev = self.wait_for_event(wait_secs, should_stop)?;
            return map_event(self, ev, should_stop);
        }
        Err(WsError::Transport(cstr_buf_to_string(err_buf, default_msg)))
    }

    pub fn send_text(&self, text: &str, timeout_secs: f64) -> Result<(), WsError> {
        self.send_text_interruptible(text, timeout_secs, || false)
    }

    pub fn send_text_interruptible<F: Fn() -> bool>(
        &self,
        text: &str,
        timeout_secs: f64,
        should_stop: F,
    ) -> Result<(), WsError> {
        self.preflight_interruptible(timeout_secs, &should_stop)?;
        #[cfg(target_os = "macos")]
        {
            let c_text = CString::new(text)
                .map_err(|_| WsError::Transport("WebSocket text frame contains NUL byte".into()))?;
            let mut err_buf = [0u8; 512];
            let ok = unsafe {
                sonori_ws_send_text(
                    self.op.0,
                    c_text.as_ptr(),
                    err_buf.as_mut_ptr().cast(),
                    err_buf.len(),
                )
            };
            if !ok {
                return self.handle_rejected_op(
                    timeout_secs,
                    &should_stop,
                    &err_buf,
                    "WebSocket send failed",
                    Self::map_send_event,
                );
            }
            let ev = self.wait_for_event(timeout_secs, &should_stop)?;
            self.map_send_event(ev, &should_stop)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (text, timeout_secs, should_stop);
            Err(WsError::Transport(
                "MacosWebSocket is only supported on macOS".to_string(),
            ))
        }
    }

    pub fn receive(&self, timeout_secs: f64) -> Result<WsMessage, WsError> {
        self.receive_interruptible(timeout_secs, || false)
    }

    pub fn receive_interruptible<F: Fn() -> bool>(
        &self,
        timeout_secs: f64,
        should_stop: F,
    ) -> Result<WsMessage, WsError> {
        self.preflight_interruptible(timeout_secs, &should_stop)?;
        #[cfg(target_os = "macos")]
        {
            if let Ok(ev) = self.rx.try_recv() {
                return self.map_receive_event(ev, &should_stop);
            }
            let mut err_buf = [0u8; 512];
            let ok = unsafe {
                sonori_ws_receive(self.op.0, err_buf.as_mut_ptr().cast(), err_buf.len())
            };
            if !ok {
                return self.handle_rejected_op(
                    timeout_secs,
                    &should_stop,
                    &err_buf,
                    "WebSocket receive failed",
                    Self::map_receive_event,
                );
            }
            let ev = self.wait_for_event(timeout_secs, &should_stop)?;
            self.map_receive_event(ev, &should_stop)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (timeout_secs, should_stop);
            Err(WsError::Transport(
                "MacosWebSocket is only supported on macOS".to_string(),
            ))
        }
    }

    #[cfg(target_os = "macos")]
    fn map_send_event<F: Fn() -> bool>(
        &self,
        ev: WsNativeEvent,
        should_stop: &F,
    ) -> Result<(), WsError> {
        self.mark_terminal_if_needed(&ev);
        match ev {
            WsNativeEvent::SendOk => Ok(()),
            WsNativeEvent::Closed { code, reason } => Err(WsError::Transport(format!(
                "WebSocket closed during send ({code}): {reason}"
            ))),
            WsNativeEvent::Failed {
                cancelled,
                timed_out,
                message,
                ..
            } => {
                if cancelled || should_stop() {
                    Err(WsError::Cancelled)
                } else if timed_out {
                    Err(WsError::TimedOut(message))
                } else {
                    Err(WsError::Transport(message))
                }
            }
            WsNativeEvent::Open { .. } | WsNativeEvent::Text(_) | WsNativeEvent::Binary(_) => Err(
                WsError::Transport("unexpected event while sending WebSocket frame".to_string()),
            ),
        }
    }

    #[cfg(target_os = "macos")]
    fn map_receive_event<F: Fn() -> bool>(
        &self,
        ev: WsNativeEvent,
        should_stop: &F,
    ) -> Result<WsMessage, WsError> {
        self.mark_terminal_if_needed(&ev);
        match ev {
            WsNativeEvent::Text(s) => Ok(WsMessage::Text(s)),
            WsNativeEvent::Binary(b) => Ok(WsMessage::Binary(b)),
            WsNativeEvent::Closed { code, reason } => Ok(WsMessage::Closed { code, reason }),
            WsNativeEvent::Failed {
                cancelled,
                timed_out,
                message,
                ..
            } => {
                if cancelled || should_stop() {
                    Err(WsError::Cancelled)
                } else if timed_out {
                    Err(WsError::TimedOut(message))
                } else {
                    Err(WsError::Transport(message))
                }
            }
            WsNativeEvent::Open { .. } | WsNativeEvent::SendOk => Err(WsError::Transport(
                "unexpected event while receiving WebSocket frame".to_string(),
            )),
        }
    }

    #[cfg(target_os = "macos")]
    fn wait_for_event<F: Fn() -> bool>(
        &self,
        timeout_secs: f64,
        should_stop: &F,
    ) -> Result<WsNativeEvent, WsError> {
        let timeout_dur = Self::validate_timeout(timeout_secs)?;
        let mut cancelling = false;
        let mut timed_out_cancel = false;
        let mut cancel_deadline: Option<Instant> = None;
        let op_deadline = timeout_dur.and_then(|dur| Instant::now().checked_add(dur));
        loop {
            if !cancelling && should_stop() {
                self.cancel_operation();
                cancelling = true;
                cancel_deadline = Some(Instant::now() + Duration::from_millis(120));
            } else if !cancelling {
                if let Some(dl) = op_deadline {
                    if Instant::now() >= dl {
                        self.cancel_operation();
                        cancelling = true;
                        timed_out_cancel = true;
                        cancel_deadline = Some(Instant::now() + Duration::from_millis(120));
                    }
                }
            }

            match self.rx.recv_timeout(Duration::from_millis(10)) {
                Ok(ev) => {
                    self.mark_terminal_if_needed(&ev);
                    if timed_out_cancel {
                        return Err(WsError::TimedOut(
                            "WebSocket operation timed out".to_string(),
                        ));
                    }
                    if cancelling || should_stop() {
                        if !cancelling {
                            self.cancel_operation();
                        }
                        return Err(WsError::Cancelled);
                    }
                    return Ok(ev);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    self.terminal_seen
                        .store(true, std::sync::atomic::Ordering::Release);
                    return Err(WsError::Transport(
                        "WebSocket callback disconnected".to_string(),
                    ));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if let Some(dl) = cancel_deadline {
                        if Instant::now() >= dl {
                            return Err(if timed_out_cancel {
                                WsError::TimedOut("WebSocket operation timed out".to_string())
                            } else {
                                WsError::Cancelled
                            });
                        }
                    }
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
struct NativeWsOperation(*mut std::ffi::c_void);

#[cfg(target_os = "macos")]
impl Drop for NativeWsOperation {
    fn drop(&mut self) {
        unsafe { sonori_ws_release(self.0) };
    }
}

#[cfg(target_os = "macos")]
enum WsNativeEvent {
    Open {
        status: u16,
        headers: BTreeMap<String, String>,
    },
    SendOk,
    Text(String),
    Binary(Vec<u8>),
    Closed {
        code: u16,
        reason: String,
    },
    Failed {
        status: u16,
        headers: BTreeMap<String, String>,
        cancelled: bool,
        timed_out: bool,
        message: String,
    },
}

#[cfg(target_os = "macos")]
const SONORI_WS_EVENT_OPEN: u32 = 1;
#[cfg(target_os = "macos")]
const SONORI_WS_EVENT_SEND_OK: u32 = 2;
#[cfg(target_os = "macos")]
const SONORI_WS_EVENT_TEXT: u32 = 3;
#[cfg(target_os = "macos")]
const SONORI_WS_EVENT_BINARY: u32 = 4;
#[cfg(target_os = "macos")]
const SONORI_WS_EVENT_CLOSED: u32 = 5;
#[cfg(target_os = "macos")]
const SONORI_WS_EVENT_FAILED: u32 = 6;

#[cfg(target_os = "macos")]
struct WsCallbackContext {
    sender: std::sync::Mutex<mpsc::Sender<WsNativeEvent>>,
}

#[cfg(target_os = "macos")]
unsafe extern "C" fn ws_event_callback(
    context: *mut std::ffi::c_void,
    kind: u32,
    status_or_close_code: u16,
    headers: *const SonoriHttpHeader,
    header_count: usize,
    payload: *const u8,
    payload_len: usize,
    cancelled: bool,
    timed_out: bool,
    error_message: *const std::ffi::c_char,
) {
    if context.is_null() {
        return;
    }
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // SAFETY: `context` is non-null and points to a live `WsCallbackContext` until `ws_dispose`.
        let ctx = unsafe { &*context.cast::<WsCallbackContext>() };
        let slice = if payload.is_null() || payload_len == 0 {
            &[][..]
        } else {
            // SAFETY: `payload` is valid for `payload_len` bytes during this callback.
            unsafe { std::slice::from_raw_parts(payload, payload_len) }
        };
        let ev = match kind {
            SONORI_WS_EVENT_OPEN => WsNativeEvent::Open {
                status: status_or_close_code,
                // SAFETY: `headers` is valid for `header_count` entries during this callback.
                headers: unsafe { headers_to_map(headers, header_count) },
            },
            SONORI_WS_EVENT_SEND_OK => WsNativeEvent::SendOk,
            SONORI_WS_EVENT_TEXT => WsNativeEvent::Text(String::from_utf8_lossy(slice).into_owned()),
            SONORI_WS_EVENT_BINARY => WsNativeEvent::Binary(slice.to_vec()),
            SONORI_WS_EVENT_CLOSED => WsNativeEvent::Closed {
                code: status_or_close_code,
                reason: String::from_utf8_lossy(slice).into_owned(),
            },
            SONORI_WS_EVENT_FAILED => WsNativeEvent::Failed {
                status: status_or_close_code,
                // SAFETY: `headers` is valid for `header_count` entries during this callback.
                headers: unsafe { headers_to_map(headers, header_count) },
                cancelled,
                timed_out,
                // SAFETY: `error_message` is null or a valid NUL-terminated C string.
                message: unsafe { cstr_to_string(error_message, "NSURLSessionWebSocketTask error") },
            },
            other => WsNativeEvent::Failed {
                status: 0,
                headers: BTreeMap::new(),
                cancelled: false,
                timed_out: false,
                message: format!("unknown WebSocket event kind {other}"),
            },
        };
        if let Ok(guard) = ctx.sender.lock() {
            let _ = guard.send(ev);
        }
    }));
}

#[cfg(target_os = "macos")]
unsafe extern "C" fn ws_dispose(context: *mut std::ffi::c_void) {
    if !context.is_null() {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // SAFETY: `context` was created with `Box::into_raw` and is disposed once.
            unsafe { drop(Box::from_raw(context.cast::<WsCallbackContext>())) };
        }));
    }
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn sonori_ws_connect(
        url: *const std::ffi::c_char,
        headers: *const SonoriHttpHeader,
        header_count: usize,
        timeout_secs: f64,
        context: *mut std::ffi::c_void,
        callback: unsafe extern "C" fn(
            *mut std::ffi::c_void,
            u32,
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
    fn sonori_ws_send_text(
        handle: *mut std::ffi::c_void,
        utf8_text: *const std::ffi::c_char,
        error_buf: *mut std::ffi::c_char,
        error_buf_len: usize,
    ) -> bool;
    fn sonori_ws_receive(
        handle: *mut std::ffi::c_void,
        error_buf: *mut std::ffi::c_char,
        error_buf_len: usize,
    ) -> bool;
    fn sonori_ws_cancel(handle: *mut std::ffi::c_void);
    fn sonori_ws_release(handle: *mut std::ffi::c_void);
}

#[cfg(all(test, target_os = "macos"))]
#[path = "tests_ws.rs"]
mod tests;

#[cfg(all(test, target_os = "macos"))]
mod callback_safety_tests {
    use super::*;

    #[test]
    fn ws_ffi_callbacks_ignore_null_context_safely() {
        unsafe {
            ws_event_callback(
                std::ptr::null_mut(),
                SONORI_WS_EVENT_OPEN,
                101,
                std::ptr::null(),
                0,
                std::ptr::null(),
                0,
                false,
                false,
                std::ptr::null(),
            );
            ws_dispose(std::ptr::null_mut());
        }
    }
}
