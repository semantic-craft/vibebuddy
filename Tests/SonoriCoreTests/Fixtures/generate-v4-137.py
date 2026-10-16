#!/usr/bin/env python3
"""Synthetic v4 inbox for the SQLite migration tests (#137). No real data.

Writes inbox-v4-137.json (manifest) and inbox-v4-137.bodies.json (body
generation). Tests copy them into a temporary folder as `inbox-v1.json` and the
content-addressed `inbox-v1.json.bodies-<sha256>.json` the manifest names.
Covers body generations, pending jobs (one prepared, one with its own text),
pinned-speaker history older than the 30-day window, disconnected sessions,
aliases, source switches and connections."""
import hashlib, json, pathlib

here = pathlib.Path(__file__).resolve().parent
T = 815_000_000.0  # seconds since 2001-01-01 (JSONEncoder's default date encoding)

def ident(source, scope, agent):
    return {"source": source, "accountScope": scope, "stableAgentID": agent}

def report_id(i, native):
    return "".join(f"{len(p.encode())}:{p}" for p in (i["source"], i["accountScope"], i["stableAgentID"], native))

def voice(vid, rate=0.5, provider="system"):
    return {"provider": provider, "allowsFallback": False, "voiceID": vid, "language": "zh-CN", "rate": rate, "volume": 1}

ordinary = ident("codex", "fixture-account", "session-ordinary")
pinned = ident("codex", "fixture-account", "session-pinned")
gone = ident("cursor", "fixture-account", "session-disconnected")

agents = [
    {"id": ordinary, "name": "Ordinary", "voice": voice("fixture-voice-a"), "automatic": True, "department": "未分组", "avatar": "", "chime": "bell"},
    {"id": pinned, "name": "Pinned speaker", "voice": voice("fixture-voice-b", rate=0.55, provider="edge"), "automatic": False,
     "department": "Fixture team", "avatar": "", "chime": "chime", "retainsSession": True, "overridesDefaults": True},
]

def report(i, native, text, at, *, read=False, playback="unplayed", context=None, extra=None):
    r = {"id": report_id(i, native), "nativeID": native, "agent": i, "text": "", "occurredAt": at, "receivedAt": at,
         "sourceStatus": "回报", "isRead": read, "playback": playback, "speakerName": "Fixture"}
    r.update(extra or {})
    return r, {"id": r["id"], "text": text, **({"requirementContext": context} if context else {})}

rows = [
    report(ordinary, "turn-1", "合成回报一：构建通过，尚未上线。", T, read=True, playback="played"),
    report(ordinary, "turn-2", "合成回报二：等待评审。\n第二行包含换行与引号 \"quoted\"。", T + 60, playback="queued",
           context="需求：合成需求上下文。", extra={"tier": "milestone", "isLiveReceipt": True}),
    report(ordinary, "turn-3", "合成回报三：准备朗读的文本。", T + 120, playback="queued",
           extra={"summary": "合成摘要", "textFailure": None}),
    report(pinned, "old-turn", "置顶说话人 60 天前的历史，迁移不清理。", T - 60 * 86_400, read=True, playback="played"),
    report(gone, "turn-x", "已断开会话的最后一条回报。", T + 30),
]
metadata = [r for r, _ in rows]
bodies = [b for _, b in rows]

queue = [
    {"id": "5D2A0C55-1B2C-4D3E-8F90-0123456789AB", "reportID": metadata[1]["id"], "source": "codex", "name": "Ordinary",
     "text": bodies[1]["text"], "voice": voice("fixture-voice-a"), "requirementContext": "需求：合成需求上下文。", "tier": "milestone"},
    {"id": "6E3B1D66-2C3D-4E4F-9A01-123456789ABC", "reportID": metadata[2]["id"], "source": "codex", "name": "Ordinary",
     "text": "排队时的旧文本，与回报正文不同。", "voice": voice("fixture-voice-a"), "preparedText": "合成准备好的朗读文本。"},
]

snapshot = {
    "version": 3, "agents": agents, "reports": metadata, "queue": queue,
    "connections": [
        {"path": "/fixture/codex/session-ordinary.jsonl", "source": "codex", "scope": "fixture-account", "sessionID": "session-ordinary", "createdAt": T - 3600},
        {"path": "/fixture/cursor/session-disconnected.jsonl", "source": "cursor", "scope": "fixture-account", "sessionID": "session-disconnected"},
    ],
    "paused": True, "automatic": True, "quietHoursEnabled": True, "quietStart": 23, "quietEnd": 7,
    "favoriteVoices": ["fixture-voice-b"], "lineupDepartments": ["Fixture team"],
    "sourceReportAliases": {report_id(ordinary, "hook-turn-1"): metadata[0]["id"]},
    "sourcePreferences": {"automaticDiscovery": False, "disabledSources": ["antigravity"], "enabledSources": ["grok-build"],
                          "hookDisabledSources": ["opencode"], "autoReceive": {"cursor": False},
                          "disconnectedSessions": [gone]},
}

body_data = json.dumps(bodies, ensure_ascii=False, sort_keys=True, separators=(",", ":")).encode()
name = "inbox-v1.json.bodies-" + hashlib.sha256(body_data).hexdigest() + ".json"
manifest = {"version": 4, "bodies": name, "snapshot": snapshot}
(here / "inbox-v4-137.bodies.json").write_bytes(body_data)
(here / "inbox-v4-137.json").write_text(json.dumps(manifest, ensure_ascii=False, sort_keys=True, indent=1) + "\n")
print(name)
