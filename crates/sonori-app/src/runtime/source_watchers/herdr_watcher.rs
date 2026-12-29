use crate::messages::{EventSender, RuntimeEvent, SourceRunState};
use super::watcher::{
    emit_state, find_non_symlink_ancestor, send_status, should_stop, unix_now_ms, unix_now_secs,
    WatchMode,
};
use serde_json::{json, Value};
use sonori_ingest::{has_symlink_component, HerdrFeed, MAX_HERDR_LINE_BYTES};
use sonori_macos_sys::{poll_fds, MacosFsEventWatcher, PollInterest, PollResult, WakePipe, WakeSender};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::FileTypeExt;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

const BACKOFF_MS: [i32; 4] = [100, 250, 500, 1000];

enum ConnError { Protocol, Io }

struct HerdrConn {
    stream: UnixStream,
    read_buf: Vec<u8>,
    write_buf: Vec<u8>,
    write_pos: usize,
}

impl HerdrConn {
    fn connect(socket_path: &Path) -> io::Result<Self> {
        let stream = UnixStream::connect(socket_path)?;
        stream.set_nonblocking(true)?;
        Ok(Self { stream, read_buf: Vec::new(), write_buf: Vec::new(), write_pos: 0 })
    }

    fn queue_json(&mut self, value: &Value) -> bool {
        let Ok(bytes) = serde_json::to_vec(value) else { return false; };
        if self.write_pos == self.write_buf.len() {
            self.write_buf.clear();
            self.write_pos = 0;
        }
        self.write_buf.extend_from_slice(&bytes);
        self.write_buf.push(b'\n');
        self.flush_write().is_ok()
    }

    fn interest(&self) -> PollInterest {
        PollInterest {
            fd: self.stream.as_raw_fd(),
            read: true,
            write: self.write_pos < self.write_buf.len(),
        }
    }

    fn flush_write(&mut self) -> Result<(), ConnError> {
        while self.write_pos < self.write_buf.len() {
            match self.stream.write(&self.write_buf[self.write_pos..]) {
                Ok(0) => return Err(ConnError::Protocol),
                Ok(n) => self.write_pos += n,
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(_) => return Err(ConnError::Io),
            }
        }
        if self.write_pos == self.write_buf.len() {
            self.write_buf.clear();
            self.write_pos = 0;
        }
        Ok(())
    }

    fn read_available(&mut self) -> Result<(Vec<Vec<u8>>, bool), ConnError> {
        let mut lines = Vec::new();
        let mut buf = [0u8; 8192];
        let mut eof = false;
        loop {
            match self.stream.read(&mut buf) {
                Ok(0) => { eof = true; break; }
                Ok(n) => {
                    if self.read_buf.len().saturating_add(n) > MAX_HERDR_LINE_BYTES.saturating_mul(2) {
                        return Err(ConnError::Protocol);
                    }
                    self.read_buf.extend_from_slice(&buf[..n]);
                    while let Some(pos) = self.read_buf.iter().position(|&b| b == b'\n') {
                        if pos > MAX_HERDR_LINE_BYTES { return Err(ConnError::Protocol); }
                        let mut line = self.read_buf[..pos].to_vec();
                        if line.last() == Some(&b'\r') { line.pop(); }
                        self.read_buf.drain(..=pos);
                        lines.push(line);
                    }
                    if self.read_buf.len() > MAX_HERDR_LINE_BYTES { return Err(ConnError::Protocol); }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(_) => return Err(ConnError::Io),
            }
        }
        if eof && !self.read_buf.is_empty() { return Err(ConnError::Protocol); }
        Ok((lines, eof))
    }

    fn step(&mut self, res: PollResult) -> Result<(Vec<Vec<u8>>, bool), ()> {
        if res.writable && self.flush_write().is_err() {
            return Err(());
        }
        if res.readable || res.hangup_or_err {
            return self.read_available().map_err(|_| ());
        }
        Ok((Vec::new(), false))
    }
}

fn check_socket(socket_path: &Path, home_base: Option<&Path>) -> Result<(), Option<String>> {
    if home_base.is_some_and(|base| socket_path.starts_with(base) && has_symlink_component(base, socket_path)) {
        return Err(Some("Herdr 套接字路径包含符号链接".to_string()));
    }
    match fs::symlink_metadata(socket_path) {
        Err(err) if err.kind() == ErrorKind::NotFound => Err(None),
        Err(err) => Err(Some(format!("无法读取 Herdr 套接字: {err}"))),
        Ok(meta) if meta.file_type().is_symlink() || !meta.file_type().is_socket() => Err(Some("Herdr 套接字无效".to_string())),
        Ok(_) => Ok(()),
    }
}

fn has_non_null_error(val: &Value) -> bool {
    val.as_object().and_then(|o| o.get("error")).is_some_and(|e| !e.is_null())
}

fn error_code(val: &Value) -> Option<&str> {
    val.as_object()?.get("error").filter(|e| !e.is_null())?.as_object()?.get("code")?.as_str()
}

struct ReadyConnections {
    lifecycle: PollResult,
    list: Option<PollResult>,
    panes: Vec<(String, PollResult)>,
}

struct WatcherSession {
    lifecycle: Option<HerdrConn>,
    list_conn: Option<HerdrConn>,
    status_conns: BTreeMap<String, HerdrConn>,
    feed: Option<HerdrFeed>,
    relist_needed: bool,
    seq: u64,
    backoff_idx: usize,
    ancestor_watch: WatchMode,
    last: Option<SourceRunState>,
}

impl WatcherSession {
    fn new() -> Self {
        Self {
            lifecycle: None, list_conn: None, status_conns: BTreeMap::new(), feed: None,
            relist_needed: false, seq: 0, backoff_idx: 0, ancestor_watch: WatchMode::None, last: None,
        }
    }

    fn reset_connections(&mut self) {
        self.lifecycle = None;
        self.list_conn = None;
        self.status_conns.clear();
        self.feed = None;
        self.relist_needed = false;
    }

    fn ensure_ancestor_watch(&mut self, socket_path: &Path, home_base: Option<&Path>, wake_sender: &WakeSender) -> Result<bool, String> {
        let Some(anc) = find_non_symlink_ancestor(socket_path, home_base) else {
            self.ancestor_watch.clear();
            return Ok(false);
        };
        if matches!(&self.ancestor_watch, WatchMode::Ancestor(cur, _) if cur.as_path() == anc) {
            return Ok(false);
        }
        self.ancestor_watch.clear();
        let sender = wake_sender.clone();
        let watcher = MacosFsEventWatcher::start(anc, move || sender.wake())?;
        self.ancestor_watch = WatchMode::Ancestor(anc.to_path_buf(), watcher);
        Ok(true)
    }

    fn wait_missing_or_invalid(
        &mut self, socket_path: &Path, home_base: Option<&Path>, invalid_detail: Option<String>,
        epoch: u64, wake_pipe: &WakePipe, tx: &EventSender,
    ) {
        self.reset_connections();
        self.backoff_idx = 0;
        let state = invalid_detail
            .or_else(|| find_non_symlink_ancestor(socket_path, home_base).is_none().then(|| "无法定位上级目录进行监听".to_string()))
            .map_or_else(
                || SourceRunState::MissingSource { detail: "Herdr 服务未运行".to_string() },
                |detail| SourceRunState::Failed { detail },
            );
        emit_state(tx, "herdr", epoch, &mut self.last, state);
        match self.ensure_ancestor_watch(socket_path, home_base, &wake_pipe.sender()) {
            Ok(true) if check_socket(socket_path, home_base).is_ok() => return,
            Ok(_) => {}
            Err(detail) => emit_state(tx, "herdr", epoch, &mut self.last, SourceRunState::Failed { detail }),
        }
        let _ = poll_fds(&[PollInterest { fd: wake_pipe.read_raw_fd(), read: true, write: false }], -1);
    }

    fn handle_connection_drop(
        &mut self, socket_path: &Path, home_base: Option<&Path>,
        epoch: u64, wake_pipe: &WakePipe, tx: &EventSender,
    ) {
        self.reset_connections();
        if let Err(invalid_detail) = check_socket(socket_path, home_base) {
            self.wait_missing_or_invalid(socket_path, home_base, invalid_detail, epoch, wake_pipe, tx);
            return;
        }
        emit_state(tx, "herdr", epoch, &mut self.last, SourceRunState::Disconnected { detail: "Herdr 通信连接断开，等待重连".to_string() });
        let _ = self.ensure_ancestor_watch(socket_path, home_base, &wake_pipe.sender());
        let timeout_ms = BACKOFF_MS[self.backoff_idx.min(BACKOFF_MS.len() - 1)];
        self.backoff_idx = (self.backoff_idx + 1).min(BACKOFF_MS.len() - 1);
        let _ = poll_fds(&[PollInterest { fd: wake_pipe.read_raw_fd(), read: true, write: false }], timeout_ms);
    }

    fn ensure_connected(
        &mut self, socket_path: &Path, home_base: Option<&Path>,
        epoch: u64, wake_pipe: &WakePipe, tx: &EventSender,
    ) -> bool {
        if self.lifecycle.is_some() {
            return true;
        }
        if let Err(detail) = check_socket(socket_path, home_base) {
            self.wait_missing_or_invalid(socket_path, home_base, detail, epoch, wake_pipe, tx);
            return false;
        }
        if self.connect_lifecycle(socket_path).is_err() {
            self.handle_connection_drop(socket_path, home_base, epoch, wake_pipe, tx);
            return false;
        }
        true
    }

    fn poll(&self, wake_pipe: &WakePipe) -> Result<ReadyConnections, ()> {
        let mut interests = vec![
            PollInterest { fd: wake_pipe.read_raw_fd(), read: true, write: false },
            self.lifecycle.as_ref().ok_or(())?.interest(),
        ];
        interests.extend(self.list_conn.iter().map(HerdrConn::interest));
        interests.extend(self.status_conns.values().map(HerdrConn::interest));
        let mut ready = poll_fds(&interests, -1).map_err(|_| ())?.into_iter().skip(1);
        let lifecycle = ready.next().ok_or(())?;
        let list = self.list_conn.as_ref().and_then(|_| ready.next());
        // Bind readiness to the original pane IDs before a list reply changes the map.
        let panes = self.status_conns.keys().cloned().zip(ready).collect();
        Ok(ReadyConnections { lifecycle, list, panes })
    }

    fn process_ready(
        &mut self, ready: ReadyConnections, socket_path: &Path,
        socket_str: &str, epoch: u64, tx: &EventSender,
    ) -> Result<(), ()> {
        let (lines, eof) = self.lifecycle.as_mut().ok_or(())?.step(ready.lifecycle)?;
        for line in lines {
            let value: Value = serde_json::from_slice(&line).map_err(|_| ())?;
            if !value.is_object() || has_non_null_error(&value) { return Err(()); }
            self.request_agent_list(socket_path)?;
        }
        if eof { return Err(()); }

        if let Some(result) = ready.list {
            let (lines, eof) = self.list_conn.as_mut().ok_or(())?.step(result)?;
            if lines.is_empty() && eof { return Err(()); }
            for line in lines {
                self.handle_agent_list_line(&line, socket_path, socket_str, epoch, tx)?;
            }
        }
        for (pane, result) in ready.panes {
            self.process_status_pane(&pane, result, socket_path, epoch, tx)?;
        }
        Ok(())
    }

    fn connect_lifecycle(&mut self, socket_path: &Path) -> Result<(), ()> {
        let mut conn = HerdrConn::connect(socket_path).map_err(|_| ())?;
        let req = json!({
            "id": "sonori-lifecycle-1",
            "method": "events.subscribe",
            "params": { "subscriptions": [{ "type": "pane.created" }, { "type": "pane.closed" }, { "type": "pane.exited" }, { "type": "pane.agent_detected" }] }
        });
        if !conn.queue_json(&req) { return Err(()); }
        self.ancestor_watch.clear();
        self.backoff_idx = 0;
        self.lifecycle = Some(conn);
        Ok(())
    }

    fn request_agent_list(&mut self, socket_path: &Path) -> Result<(), ()> {
        if self.list_conn.is_some() {
            self.relist_needed = true;
            return Ok(());
        }
        self.seq = self.seq.saturating_add(1);
        let req = json!({ "id": format!("sonori-list-{}", self.seq), "method": "agent.list", "params": {} });
        let mut conn = HerdrConn::connect(socket_path).map_err(|_| ())?;
        if !conn.queue_json(&req) { return Err(()); }
        self.list_conn = Some(conn);
        Ok(())
    }

    fn handle_agent_list_line(
        &mut self, line: &[u8], socket_path: &Path, socket_str: &str,
        epoch: u64, tx: &EventSender,
    ) -> Result<(), ()> {
        let val: Value = serde_json::from_slice(line).map_err(|_| ())?;
        if !val.is_object() || has_non_null_error(&val) { return Err(()); }
        let agents = val.get("result").and_then(Value::as_object).and_then(|r| r.get("agents")).and_then(Value::as_array).ok_or(())?;

        let mut seen_eligible = BTreeSet::new();
        for item in agents {
            let Some(obj) = item.as_object() else { continue; };
            let Some(pane_id) = obj.get("pane_id").and_then(Value::as_str) else { continue; };
            if !HerdrFeed::is_subagent_record(obj) && HerdrFeed::speaks_for_agent(obj.get("agent").and_then(Value::as_str)) {
                seen_eligible.insert(pane_id.to_string());
            }
        }

        let feed = self.feed.get_or_insert_with(|| HerdrFeed::with_socket_path("local:default", Some(socket_str.to_string())));
        feed.ingest_ndjson_line(line, unix_now_ms(), unix_now_secs()).map_err(|_| ())?;
        for id in feed.active_pane_ids() {
            if !seen_eligible.contains(&id) { feed.remove_pane(&id); }
        }
        self.status_conns.retain(|pane_id, _| feed.contains_pane(pane_id));

        for pane_id in feed.active_pane_ids() {
            if !self.status_conns.contains_key(&pane_id) {
                self.seq = self.seq.saturating_add(1);
                let sub = json!({
                    "id": format!("sonori-status-{}", self.seq),
                    "method": "events.subscribe",
                    "params": { "subscriptions": [{ "type": "pane.agent_status_changed", "pane_id": pane_id }] }
                });
                let mut conn = HerdrConn::connect(socket_path).map_err(|_| ())?;
                if !conn.queue_json(&sub) { return Err(()); }
                self.status_conns.insert(pane_id, conn);
            }
        }

        self.list_conn = None;
        emit_state(tx, "herdr", epoch, &mut self.last, SourceRunState::Ready);
        if self.relist_needed {
            self.relist_needed = false;
            self.request_agent_list(socket_path)?;
        }
        Ok(())
    }

    fn process_status_pane(
        &mut self, pane_id: &str, res: PollResult, socket_path: &Path,
        epoch: u64, tx: &EventSender,
    ) -> Result<(), ()> {
        let Some(conn) = self.status_conns.get_mut(pane_id) else { return Ok(()); };
        if res.writable && conn.flush_write().is_err() {
            self.status_conns.remove(pane_id);
            if let Some(feed) = self.feed.as_mut() { feed.remove_pane(pane_id); }
            return self.request_agent_list(socket_path);
        }
        if !res.readable && !res.hangup_or_err { return Ok(()); }
        let (lines, eof) = conn.read_available().map_err(|_| ())?;
        for line in lines {
            let val: Value = serde_json::from_slice(&line).map_err(|_| ())?;
            if !val.is_object() { return Err(()); }
            if has_non_null_error(&val) {
                if error_code(&val) == Some("events_lost") {
                    self.status_conns.remove(pane_id);
                    if let Some(feed) = self.feed.as_mut() { feed.remove_pane(pane_id); }
                    return self.request_agent_list(socket_path);
                }
                return Err(());
            }
            let feed = self.feed.as_mut().ok_or(())?;
            let events = feed.ingest_ndjson_line(&line, unix_now_ms(), unix_now_secs()).map_err(|_| ())?;
            if !feed.contains_pane(pane_id) {
                self.status_conns.remove(pane_id);
                return Ok(());
            }
            if !events.is_empty() {
                let _ = tx.send(RuntimeEvent::SourceIngest { platform_id: "herdr".to_string(), epoch, events });
            }
        }
        if eof && self.status_conns.contains_key(pane_id) {
            self.status_conns.remove(pane_id);
            if let Some(feed) = self.feed.as_mut() { feed.remove_pane(pane_id); }
            return self.request_agent_list(socket_path);
        }
        Ok(())
    }
}

pub(super) fn run_watcher_loop(
    socket_path: &Path, home_base: Option<&Path>, epoch: u64,
    stop: &AtomicBool, global: &AtomicBool, stop_waker: &Arc<Mutex<Option<WakeSender>>>,
    tx: &EventSender,
) {
    let mut session = WatcherSession::new();
    let Ok(wake_pipe) = WakePipe::new() else {
        send_status(tx, "herdr", epoch, SourceRunState::Failed { detail: "无法创建事件唤醒管道".to_string() });
        return;
    };
    if let Ok(mut guard) = stop_waker.lock() { *guard = Some(wake_pipe.sender()); }
    let socket_str = socket_path.to_string_lossy().into_owned();

    while !should_stop(stop, global) {
        wake_pipe.drain();
        if should_stop(stop, global) { break; }
        if !session.ensure_connected(socket_path, home_base, epoch, &wake_pipe, tx) {
            continue;
        }
        let ready = session.poll(&wake_pipe);
        if should_stop(stop, global) { break; }
        if ready.and_then(|batch| session.process_ready(batch, socket_path, &socket_str, epoch, tx)).is_err() {
            session.handle_connection_drop(socket_path, home_base, epoch, &wake_pipe, tx);
        }
    }

    if let Ok(mut guard) = stop_waker.lock() { *guard = None; }
}
