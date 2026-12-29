#[path = "../../../../Tests/support/loopback.rs"]
mod loopback;
use sonori_macos_sys::{poll_fds, PollInterest};

#[path = "../../../../Tests/support/deadline.rs"]
mod deadline;
use super::*;
use crate::tiers::BroadcastTier;

#[test]
fn turn_two_plus_prunes_mission_and_history_for_decision_error_and_ack() {
    let ctx = "会话轮次=第3轮 | 立项初衷=重构桌面语音播报链路 | 已完成脉络=第1轮:协议定稿；第2轮:状态机 | 本轮指令=确认方案 | 执行动作=cargo test";
    let ask = plan_locally("全部单元测试跑通，是否按方案 A 合入？", Some(ctx), false);
    assert_eq!(ask.tier, BroadcastTier::ExecutiveBrief);
    assert_eq!(ask.angle, LeadAngle::DecisionFirst);
    assert!(!ask.include_mission);
    assert_eq!(
        ask.pruned_context.as_deref(),
        Some("会话轮次=第3轮 | 本轮指令=确认方案 | 执行动作=cargo test")
    );

    let err = plan_locally("编译失败，host_api 结构体缺少字段。", Some(ctx), false);
    assert_eq!(err.tier, BroadcastTier::EveningDesk);
    assert_eq!(err.angle, LeadAngle::BlockerFirst);
    assert!(!err.include_mission);
    assert!(!err.pruned_context.as_deref().unwrap_or("").contains("立项初衷="));

    let ack = plan_locally("已更新配置并校验通过。", Some(ctx), true);
    assert_eq!(ack.tier, BroadcastTier::WireFlash);
    assert_eq!(ack.angle, LeadAngle::FindingFirst);
    assert_eq!(ack.pace, NarrativePace::Terse);
    assert!(!ack.include_mission);
}

#[test]
fn turn_one_and_major_milestone_preserve_mission_context() {
    let turn1_ctx = "会话轮次=第1轮 | 立项初衷=重塑简报语气 | 本轮指令=开始调研";
    let kickoff = plan_locally("先盘点现有提示词模板和长度限制。", Some(turn1_ctx), false);
    assert_eq!(kickoff.tier, BroadcastTier::WireFlash);
    assert_eq!(kickoff.angle, LeadAngle::ProgressSummary);
    assert!(kickoff.include_mission);
    assert!(kickoff
        .pruned_context
        .as_deref()
        .unwrap_or("")
        .contains("立项初衷=重塑简报语气"));

    let turn4_ctx = "会话轮次=第4轮 | 立项初衷=重塑简报语气 | 已完成脉络=前三轮完成协议改造";
    let milestone = plan_locally(
        "里程碑总结：四家撰稿模型的请求体改造、预分诊开关、人设语调注入以及全量离线黄金测试均已完成验证，各模块行数与无障碍指标均在预算内，整体架构演进顺利收口。",
        Some(turn4_ctx),
        false,
    );
    assert_eq!(milestone.tier, BroadcastTier::XinwenLianbo);
    assert_eq!(milestone.angle, LeadAngle::ProgressSummary);
    assert!(milestone.include_mission);
    assert!(milestone
        .pruned_context
        .as_deref()
        .unwrap_or("")
        .contains("已完成脉络="));
}

#[test]
fn substantive_prose_and_breakthrough_triage() {
    let logs = "完成了核心逻辑修复。\n```bash\n$ cargo test -p sonori-audio\nrunning 18 tests\ntest triage::tests::roundtrip ... ok\ntest result: ok. 18 passed\n```\n全部通过。";
    let (chars, lines) = measure_substantive_prose(logs);
    assert!(chars < 40);
    assert_eq!(lines, 2);

    let turn2_ctx = "会话轮次=第2轮 | 本轮指令=排查死锁报错 | 执行动作=debug";
    let breakthrough = plan_locally("终于跑通，死锁已排清，全部测试通过！", Some(turn2_ctx), false);
    assert_eq!(breakthrough.tier, BroadcastTier::UpbeatBreakthrough);
    assert_eq!(breakthrough.angle, LeadAngle::FindingFirst);

    assert_eq!(plan_locally("已修复超时，测试通过。", None, false).tier, BroadcastTier::WireFlash);
    assert_eq!(
        plan_locally("已修复报错，全部测试通过！", Some("会话轮次=第2轮 | 本轮指令=排查报错"), false).tier,
        BroadcastTier::UpbeatBreakthrough
    );
}

#[test]
fn decision_api_request_and_response_roundtrip_with_clean_fallback() {
    let ctx = "会话轮次=第3轮 | 立项初衷=重塑体验 | 已完成脉络=第1轮:A | 本轮指令=继续";
    let (url, headers, body) =
        build_decision_triage_request("gm-key", "已补齐配置，待定文案风格。", Some(ctx), "sonori");
    assert_eq!(url, GEMINI_DECISIONS_URL);
    assert!(headers.contains(&("x-goog-api-key".to_string(), "gm-key".to_string())));
    let json: serde_json::Value = serde_json::from_slice(&body).expect("valid decision json");
    assert_eq!(json["model"], "gemini-decision-1");
    assert_eq!(json["questions"]["broadcast_tier"]["type"], "choice");
    assert_eq!(json["questions"]["include_mission"]["type"], "noul");

    let tier_resp = br#"{
        "answers": {
            "broadcast_tier": { "type": "choice", "choice": "upbeat_breakthrough", "confidence": 0.65 },
            "include_mission": { "type": "noul", "noul": 0.14, "confidence": 0.91 }
        }
    }"#;
    let parsed_downgrade = parse_decision_triage_response(200, tier_resp, Some(ctx)).unwrap();
    assert_eq!(parsed_downgrade.tier, BroadcastTier::WireFlash);

    let resp = br#"{
        "answers": {
            "lead_angle": { "type": "choice", "choice": "decision_first", "confidence": 0.92 },
            "pace": { "type": "choice", "choice": "terse", "confidence": 0.89 },
            "include_mission": { "type": "noul", "noul": 0.14, "confidence": 0.91 }
        }
    }"#;
    let parsed = parse_decision_triage_response(200, resp, Some(ctx)).expect("parsed decision");
    assert_eq!(parsed.tier, BroadcastTier::ExecutiveBrief);
    assert_eq!(parsed.angle, LeadAngle::DecisionFirst);
    assert_eq!(parsed.pace, NarrativePace::Terse);
    assert!(!parsed.include_mission);
    assert_eq!(
        parsed.pruned_context.as_deref(),
        Some("会话轮次=第3轮 | 本轮指令=继续")
    );

    assert!(parse_decision_triage_response(500, resp, Some(ctx)).is_none());
    assert!(parse_decision_triage_response(200, b"{not json", Some(ctx)).is_none());

    let fallback = resolve_editorial_plan("已补齐验证。", Some(ctx), false, "sonori", false, None);
    assert_eq!(fallback.angle, LeadAngle::FindingFirst);
}

#[cfg(target_os = "macos")]
#[test]
fn decision_triage_live_loopback_200_and_timeout_fallback() {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::time::Duration;

    fn read_http_request(stream: &mut TcpStream) -> (String, Vec<u8>) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let mut buf = Vec::new();
        let mut chunk = [0u8; 1024];
        let header_end;
        loop {
            let n = stream.read(&mut chunk).unwrap_or(0);
            if n == 0 {
                return (String::new(), Vec::new());
            }
            buf.extend_from_slice(&chunk[..n]);
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = pos + 4;
                break;
            }
        }
        let headers = String::from_utf8_lossy(&buf[..header_end]).into_owned();
        let content_len = headers
            .lines()
            .find_map(|line| {
                let (k, v) = line.split_once(':')?;
                k.trim()
                    .eq_ignore_ascii_case("content-length")
                    .then(|| v.trim().parse::<usize>().ok())
                    .flatten()
            })
            .unwrap_or(0);
        while buf.len() < header_end + content_len {
            let n = stream.read(&mut chunk).unwrap_or(0);
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
        }
        let body = buf[header_end..buf.len().min(header_end + content_len)].to_vec();
        (headers, body)
    }

    let ctx = "会话轮次=第3轮 | 立项初衷=重塑播报 | 已完成脉络=第1轮:A；第2轮:B | 本轮指令=联调";
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().unwrap().port();
    let srv = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept client");
        let (headers, body) = read_http_request(&mut stream);
        assert!(headers.starts_with("POST /v1beta/decisions "));
        assert!(headers
            .to_ascii_lowercase()
            .contains("x-goog-api-key: gm-live-key"));
        let req_json: serde_json::Value =
            serde_json::from_slice(&body).expect("valid decision json");
        assert_eq!(req_json["model"], "gemini-decision-1");

        let resp_body = br#"{"answers":{"lead_angle":{"type":"choice","choice":"blocker_first","confidence":0.95},"pace":{"type":"choice","choice":"thorough","confidence":0.90},"include_mission":{"type":"noul","noul":0.12,"confidence":0.93}}}"#;
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            resp_body.len()
        );
        stream.write_all(resp.as_bytes()).unwrap();
        stream.write_all(resp_body).unwrap();
    });

    let endpoint = format!("http://127.0.0.1:{port}/v1beta/decisions");
    let live_plan = resolve_editorial_plan_with_endpoint(
        TriageEndpoint {
            url: &endpoint,
            timeout_secs: 2.0,
        },
        "普通推进说明。",
        Some(ctx),
        false,
        "sonori",
        true,
        Some("gm-live-key"),
    );
    srv.join().unwrap();
    assert_eq!(
        live_plan,
        EditorialPlan {
            tier: BroadcastTier::EveningDesk,
            angle: LeadAngle::BlockerFirst,
            pace: NarrativePace::Thorough,
            include_mission: false,
            pruned_context: Some("会话轮次=第3轮 | 本轮指令=联调".to_string()),
        }
    );

    let slow_listener = TcpListener::bind("127.0.0.1:0").expect("bind slow loopback");
    let slow_port = slow_listener.local_addr().unwrap().port();
    let (release, hold) = std::sync::mpsc::channel::<()>();
    let slow_srv = std::thread::spawn(move || {
        let mut stream = loopback::accept(&slow_listener);
        let _ = read_http_request(&mut stream);
        let _ = hold.recv();
    });

    let slow_endpoint = format!("http://127.0.0.1:{slow_port}/v1beta/decisions");
    let raw_text = "普通推进说明，已完成联调。";
    let expected_local = plan_locally(raw_text, Some(ctx), false);
    let budget = deadline::Deadline::start(Duration::from_secs_f64(1.2));
    let timed_out_plan = resolve_editorial_plan_with_endpoint(
        TriageEndpoint {
            url: &slow_endpoint,
            timeout_secs: 0.2,
        },
        raw_text,
        Some(ctx),
        false,
        "sonori",
        true,
        Some("gm-timeout-key"),
    );
    budget.finish();
    drop(release);
    slow_srv.join().unwrap();
    assert_eq!(timed_out_plan, expected_local);
}
