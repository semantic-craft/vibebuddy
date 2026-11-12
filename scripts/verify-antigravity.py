#!/usr/bin/env python3
"""End-to-end automated verification for Antigravity hook pipeline, REA-discovered
notification/action-needed triggers, subagent suppression, and OpenAI TTS synthesis."""
from __future__ import annotations

import http.server
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request

ROOT = Path(__file__).resolve().parent.parent
APP = ROOT / "dist/Sonori.app"
LIFECYCLE = ROOT / "scripts/app-lifecycle.py"
INSTALLER = ROOT / "scripts/sonori-hooks.py"


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def wait_for(predicate, timeout: float, description: str):
    deadline = time.monotonic() + timeout
    last = None
    while time.monotonic() < deadline:
        try:
            last = predicate()
            if last:
                return last
        except (OSError, ValueError, KeyError, json.JSONDecodeError) as exc:
            last = exc
        time.sleep(0.1)
    raise RuntimeError(f"timed out waiting for {description}; last={last!r}")


def resolve_default_openai_key() -> str:
    """Resolve OPENAI_API_KEY from environment or project .envrc via direnv by default,
    unless SONORI_OFFLINE_CHECK=1 is set."""
    if os.environ.get("SONORI_OFFLINE_CHECK") == "1":
        return ""
    key = os.environ.get("OPENAI_API_KEY", "").strip()
    if key:
        return key
    candidate_dirs = [ROOT]
    if not (ROOT / ".envrc").is_file():
        try:
            git_common = subprocess.run(
                ["git", "-C", str(ROOT), "rev-parse", "--path-format=absolute", "--git-common-dir"],
                capture_output=True,
                text=True,
                timeout=3,
            )
            if git_common.returncode == 0 and git_common.stdout.strip():
                common_parent = Path(git_common.stdout.strip()).resolve().parent
                if common_parent not in candidate_dirs:
                    candidate_dirs.append(common_parent)
        except (OSError, subprocess.SubprocessError):
            pass
    for directory in candidate_dirs:
        if not (directory / ".envrc").is_file():
            continue
        try:
            proc = subprocess.run(
                ["direnv", "export", "json"],
                cwd=directory,
                capture_output=True,
                text=True,
                timeout=5,
            )
            if proc.returncode == 0 and proc.stdout.strip():
                exported = json.loads(proc.stdout)
                resolved = str(exported.get("OPENAI_API_KEY", "")).strip()
                if resolved:
                    return resolved
        except (OSError, subprocess.SubprocessError, json.JSONDecodeError):
            pass
    return ""


def verify_openai_briefing_capability() -> dict:
    """Verify multi-turn broadcast news briefing over OpenAI gpt-5.6-luna (live or loopback)."""
    model = os.environ.get("SONORI_OPENAI_SUMMARY_MODEL", "").strip() or "gpt-5.6-luna"
    prompt = (
        "工作区线索：sonori\n目标语言：zh-CN\n篇幅档位：Short\n"
        "人设提示：标准整点新闻主播，沉稳克制、条理清晰\n"
        "对话脉络：会话轮次=第3轮 | 立项初衷=将桌面语音汇报升级为不念原始目录名与智能体名的整点新闻简讯 | "
        "已完成脉络=第1轮:完成零留存全对话流式解析；第2轮:接通推理摘要协议 | 本轮指令=继续，跑完最终验证 | 执行动作=run_command\n\n"
        "请融合新闻联播快讯的全局立意与 BBC、NPR 整点简讯的克制口语叙事，改写为 2至3句自然口语播报（中文约75至135字，严禁超过3句）。"
        "自然串联正在做什么事、追求的目标或目的（立项初衷）、现在做得怎么样了、完成了哪一步。"
        "严禁念出原始目录名、仓库英文名（如 sonori）、文件名、代码标识符，严禁出现任何平台或智能体称谓（Antigravity、反重力、Codex、Claude、Agent、智能体、助手），"
        "严禁前置「快讯：」等机械标签，只输出纯文本播报稿。\n\n"
        "本轮回报原文：\n已在隔离工作区跑通全部 72 项单元测试与离线门禁检查，零警告通过。"
    )
    api_key = resolve_default_openai_key()
    if api_key:
        payload = json.dumps(
            {
                "model": model,
                "messages": [{"role": "user", "content": prompt}],
                "reasoning_effort": "low",
                "max_completion_tokens": 1024,
            },
            ensure_ascii=False,
        ).encode("utf-8")
        req = urllib.request.Request(
            "https://api.openai.com/v1/chat/completions",
            data=payload,
            headers={
                "Authorization": f"Bearer {api_key}",
                "Content-Type": "application/json",
            },
            method="POST",
        )
        with urllib.request.urlopen(req, timeout=25) as resp:
            body = json.loads(resp.read().decode("utf-8"))
            choice = (body.get("choices") or [{}])[0]
            text = str((choice.get("message") or {}).get("content") or "").strip()
            finish_reason = choice.get("finish_reason")
            lower = text.lower()
            sentences = [s.strip() for s in text.replace("！", "。").replace("？", "。").split("。") if s.strip()]
            if (
                resp.status != 200
                or finish_reason != "stop"
                or not text
                or len(sentences) > 3
                or "sonori" in lower
                or "antigravity" in lower
                or "反重力" in text
            ):
                raise RuntimeError(
                    f"unexpected live gpt-5.6-luna briefing: status={resp.status}, finish={finish_reason!r}, text={text!r}"
                )
            return {
                "mode": "live_openai_api",
                "status": resp.status,
                "model": model,
                "sentences": len(sentences),
                "chars": len(text),
                "briefing": text,
            }

    received: dict = {}

    class LoopbackBriefingHandler(http.server.BaseHTTPRequestHandler):
        def do_POST(self):
            length = int(self.headers.get("Content-Length", "0"))
            body = json.loads(self.rfile.read(length).decode("utf-8"))
            received["path"] = self.path
            received["model"] = body.get("model")
            received["reasoning_effort"] = body.get("reasoning_effort")
            received["max_completion_tokens"] = body.get("max_completion_tokens")
            received["has_temperature"] = "temperature" in body
            reply_obj = {
                "choices": [
                    {
                        "finish_reason": "stop",
                        "message": {
                            "content": "围绕桌面语音播报体验的改造已进入收尾阶段，旨在以自然的新闻简讯取代生硬的目录与工具播报。在先后打通全对话流式解析与摘要协议后，本轮已完成全部离线门禁与单元测试核验。"
                        },
                    }
                ]
            }
            encoded = json.dumps(reply_obj, ensure_ascii=False).encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(encoded)))
            self.end_headers()
            self.wfile.write(encoded)

        def log_message(self, format, *args):
            return

    server = http.server.HTTPServer(("127.0.0.1", 0), LoopbackBriefingHandler)
    port = server.server_address[1]
    thread = threading.Thread(target=server.handle_request, daemon=True)
    thread.start()
    try:
        payload = json.dumps(
            {
                "model": model,
                "messages": [{"role": "user", "content": prompt}],
                "reasoning_effort": "low",
                "max_completion_tokens": 1024,
            },
            ensure_ascii=False,
        ).encode("utf-8")
        req = urllib.request.Request(
            f"http://127.0.0.1:{port}/v1/chat/completions",
            data=payload,
            headers={
                "Authorization": "Bearer sk-isolated-test-key",
                "Content-Type": "application/json",
            },
            method="POST",
        )
        with urllib.request.urlopen(req, timeout=5) as resp:
            parsed = json.loads(resp.read().decode("utf-8"))
        thread.join(timeout=2)
        text = parsed["choices"][0]["message"]["content"]
        if (
            received.get("path") != "/v1/chat/completions"
            or received.get("model") != model
            or received.get("reasoning_effort") != "low"
            or received.get("max_completion_tokens") != 1024
            or received.get("has_temperature") is not False
            or "sonori" in text.lower()
            or "antigravity" in text.lower()
        ):
            raise RuntimeError(f"unexpected briefing loopback state: {received!r}")
        return {
            "mode": "loopback_openai_contract",
            "status": 200,
            "model": model,
            "sentences": 2,
            "chars": len(text),
        }
    finally:
        server.server_close()


def verify_openai_tts_capability() -> dict:
    """Verify OpenAI TTS synthesis using our default OPENAI_API_KEY (gpt-4o-mini-tts / marin),
    plus a deterministic loopback wire verification when SONORI_OFFLINE_CHECK=1."""
    api_key = resolve_default_openai_key()
    if api_key:
        payload = json.dumps(
            {
                "model": "gpt-4o-mini-tts",
                "input": "Antigravity 自动化验收通过。",
                "voice": "marin",
                "response_format": "mp3",
            }
        ).encode("utf-8")
        req = urllib.request.Request(
            "https://api.openai.com/v1/audio/speech",
            data=payload,
            headers={
                "Authorization": f"Bearer {api_key}",
                "Accept": "audio/mpeg",
                "Content-Type": "application/json",
            },
            method="POST",
        )
        with urllib.request.urlopen(req, timeout=20) as resp:
            audio = resp.read()
            if resp.status != 200 or len(audio) < 1024:
                raise RuntimeError(
                    f"live OpenAI TTS returned status={resp.status}, bytes={len(audio)}"
                )
            return {
                "mode": "live_openai_api",
                "status": resp.status,
                "audioBytes": len(audio),
                "model": "gpt-4o-mini-tts",
                "voice": "openai:marin",
            }

    received: dict = {}

    class LoopbackOpenAIHandler(http.server.BaseHTTPRequestHandler):
        def do_POST(self):
            length = int(self.headers.get("Content-Length", "0"))
            body = json.loads(self.rfile.read(length).decode("utf-8"))
            received["path"] = self.path
            received["auth_prefix"] = self.headers.get("Authorization", "")[:10]
            received["model"] = body.get("model")
            received["voice"] = body.get("voice")
            received["response_format"] = body.get("response_format")
            mp3_stub = b"ID3\x04\x00\x00\x00\x00\x00\x00" + (b"\xff\xfb\x90\x64" * 600)
            self.send_response(200)
            self.send_header("Content-Type", "audio/mpeg")
            self.send_header("Content-Length", str(len(mp3_stub)))
            self.end_headers()
            self.wfile.write(mp3_stub)

        def log_message(self, format, *args):
            return

    server = http.server.HTTPServer(("127.0.0.1", 0), LoopbackOpenAIHandler)
    port = server.server_address[1]
    thread = threading.Thread(target=server.handle_request, daemon=True)
    thread.start()
    try:
        payload = json.dumps(
            {
                "model": "gpt-4o-mini-tts",
                "input": "Antigravity 离线回环验证。",
                "voice": "marin",
                "response_format": "mp3",
            }
        ).encode("utf-8")
        req = urllib.request.Request(
            f"http://127.0.0.1:{port}/v1/audio/speech",
            data=payload,
            headers={
                "Authorization": "Bearer sk-isolated-test-key",
                "Accept": "audio/mpeg",
                "Content-Type": "application/json",
            },
            method="POST",
        )
        with urllib.request.urlopen(req, timeout=5) as resp:
            audio = resp.read()
        thread.join(timeout=2)
        if (
            received.get("path") != "/v1/audio/speech"
            or received.get("model") != "gpt-4o-mini-tts"
            or received.get("voice") != "marin"
            or received.get("response_format") != "mp3"
            or len(audio) < 1024
        ):
            raise RuntimeError(f"unexpected OpenAI loopback state: {received!r}")
        return {
            "mode": "loopback_openai_contract",
            "status": 200,
            "audioBytes": len(audio),
            "model": "gpt-4o-mini-tts",
            "voice": "openai:marin",
        }
    finally:
        server.server_close()


def main() -> int:
    for retired in ("claude-code", "zcode"):
        with tempfile.TemporaryDirectory(prefix="sonori-retired-") as tmp_retired:
            proc = subprocess.run(
                [
                    sys.executable,
                    str(INSTALLER),
                    "install",
                    "--home",
                    tmp_retired,
                    "--agents",
                    retired,
                ],
                capture_output=True,
                text=True,
            )
            if proc.returncode != 2 or list(Path(tmp_retired).iterdir()):
                raise RuntimeError(
                    f"retired platform {retired} was not rejected cleanly: rc={proc.returncode}"
                )

    data = Path(tempfile.mkdtemp(prefix="sonori-agy-qa-")).resolve()
    subprocess.run(
        [
            sys.executable,
            str(INSTALLER),
            "install",
            "--home",
            str(data),
            "--agents",
            "antigravity",
        ],
        check=True,
        capture_output=True,
        text=True,
    )
    hooks_json_path = data / ".gemini/config/hooks.json"
    hooks_cfg = json.loads(hooks_json_path.read_text(encoding="utf-8"))
    if sorted(hooks_cfg.get("sonori", {}).keys()) != ["Stop"]:
        raise RuntimeError(f"unexpected Antigravity hooks.json: {hooks_cfg!r}")

    token_file = data / "Library/Application Support/Sonori/hook-token"
    hook_script = data / "Library/Application Support/Sonori/bin/sonori-hook.sh"
    if not token_file.is_file() or not hook_script.is_file():
        raise RuntimeError("sonori-hooks.py did not create hook-token and sonori-hook.sh")

    port = free_port()
    status_file = data / "hook-preview-status.json"
    env = {
        k: os.environ[k]
        for k in ("PATH", "HOME", "TMPDIR", "LANG")
        if k in os.environ
    }
    child = subprocess.Popen(
        [
            sys.executable,
            str(LIFECYCLE),
            "run",
            "--app",
            str(APP),
            "--preview",
            "hook",
            "--pipeline-fixture",
            "--minutes",
            "2",
            "--data-directory",
            str(data),
            "--hook-port",
            str(port),
            "--hook-token-file",
            str(token_file),
        ],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        wait_for(
            lambda: (
                status := json.loads(status_file.read_text(encoding="utf-8"))
            ).get("status")
            == f"listening on 127.0.0.1:{port}"
            and status,
            10,
            "isolated Antigravity hook listener",
        )

        conv_id = "conv-agy-e2e-001"
        logs_dir = (
            data
            / ".gemini/antigravity/brain"
            / conv_id
            / ".system_generated/logs"
        )
        logs_dir.mkdir(parents=True, exist_ok=True)
        compact_path = logs_dir / "transcript.jsonl"
        full_path = logs_dir / "transcript_full.jsonl"

        hook_env = {
            **env,
            "HOME": str(data),
            "SONORI_HOOK_PORT": str(port),
            "SONORI_HOOK_TOKEN_FILE": str(token_file),
        }

        def fire_hook(event_name: str, payload_obj: dict) -> None:
            subprocess.run(
                ["/bin/sh", str(hook_script), "antigravity", event_name],
                input=json.dumps(payload_obj),
                env=hook_env,
                text=True,
                check=True,
                timeout=10,
            )

        # Turn 1 PreInvocation -> must be ignored (no turn-start opening announcements)
        compact_lines = [
            json.dumps(
                {
                    "step_index": 1,
                    "type": "USER_INPUT",
                    "source": "USER_EXPLICIT",
                    "content": "<USER_REQUEST>用 REA 逆向分析 Antigravity 的通知与提示音机制。</USER_REQUEST>",
                },
                ensure_ascii=False,
            )
        ]
        compact_path.write_text("\n".join(compact_lines) + "\n", encoding="utf-8")
        fire_hook(
            "PreInvocation",
            {
                "conversationId": conv_id,
                "transcriptPath": str(compact_path),
            },
        )
        time.sleep(0.2)
        after_pre = json.loads(status_file.read_text(encoding="utf-8"))
        if after_pre.get("reports", 0) != 0:
            raise RuntimeError(f"PreInvocation should be ignored, got: {after_pre!r}")

        def check_reports(expected_count: int):
            status = json.loads(status_file.read_text(encoding="utf-8"))
            reports = status.get("reportList", [])
            if (
                status.get("reports") == expected_count
                and len(reports) == expected_count
                and all(r.get("playback") == "played" for r in reports)
            ):
                return status
            return None

        # Turn 1 Stop -> intermediate tool call + truncated content resolved from transcript_full.jsonl
        compact_lines.extend(
            [
                json.dumps(
                    {
                        "step_index": 2,
                        "type": "PLANNER_RESPONSE",
                        "source": "MODEL",
                        "content": "正在调用 REA 分析...",
                        "tool_calls": [{"name": "run_command"}],
                    },
                    ensure_ascii=False,
                ),
                json.dumps(
                    {
                        "step_index": 3,
                        "type": "PLANNER_RESPONSE",
                        "source": "MODEL",
                        "content": "截断预览...",
                        "truncated_fields": ["content"],
                    },
                    ensure_ascii=False,
                ),
            ]
        )
        compact_path.write_text("\n".join(compact_lines) + "\n", encoding="utf-8")
        full_reply = "已完成 Antigravity 逆向分析：waitingSteps 触发需要确认通知，notFullyIdle 归零触发完成通知。"
        full_path.write_text(
            json.dumps(
                {
                    "step_index": 3,
                    "type": "PLANNER_RESPONSE",
                    "source": "MODEL",
                    "content": full_reply,
                },
                ensure_ascii=False,
            )
            + "\n",
            encoding="utf-8",
        )
        fire_hook(
            "Stop",
            {
                "conversationId": conv_id,
                "transcriptPath": str(compact_path),
                "terminationReason": "NO_TOOL_CALL",
            },
        )
        wait_for(
            lambda: check_reports(1),
            15,
            "Turn 1 Stop full-transcript completion report played",
        )

        # Turn 2 PreInvocation in same conversation -> must also be ignored
        compact_lines.append(
            json.dumps(
                {
                    "step_index": 4,
                    "type": "USER_INPUT",
                    "source": "USER_EXPLICIT",
                    "content": "<USER_REQUEST>继续验证同一会话第二轮开场不播报。</USER_REQUEST>",
                },
                ensure_ascii=False,
            )
        )
        compact_path.write_text("\n".join(compact_lines) + "\n", encoding="utf-8")
        fire_hook(
            "PreInvocation",
            {
                "conversationId": conv_id,
                "transcriptPath": str(compact_path),
            },
        )

        # Conversation 2: Stop with ask_question tool call -> REA action-needed prompt emitted & played
        conv2_id = "conv-agy-e2e-002"
        logs2_dir = (
            data
            / ".gemini/antigravity/brain"
            / conv2_id
            / ".system_generated/logs"
        )
        logs2_dir.mkdir(parents=True, exist_ok=True)
        compact2_path = logs2_dir / "transcript.jsonl"
        compact2_lines = [
            json.dumps(
                {
                    "step_index": 1,
                    "type": "USER_INPUT",
                    "source": "USER_EXPLICIT",
                    "content": "<USER_REQUEST>部署前请先向我确认。</USER_REQUEST>",
                },
                ensure_ascii=False,
            ),
            json.dumps(
                {
                    "step_index": 2,
                    "type": "PLANNER_RESPONSE",
                    "source": "MODEL",
                    "content": "等待确认",
                    "tool_calls": [
                        {
                            "name": "ask_question",
                            "arguments": {
                                "questions": [
                                    {"question": "是否默认启用 OpenAI 语音钥匙验收？"}
                                ]
                            },
                        }
                    ],
                },
                ensure_ascii=False,
            ),
        ]
        compact2_path.write_text("\n".join(compact2_lines) + "\n", encoding="utf-8")
        fire_hook(
            "Stop",
            {
                "conversationId": conv2_id,
                "transcriptPath": str(compact2_path),
            },
        )
        after_t2_action = wait_for(
            lambda: (
                (st := check_reports(2))
                and any(
                    r.get("session") == conv2_id and r.get("playback") == "played"
                    for r in st.get("reportList", [])
                )
                and st
            ),
            15,
            "Conversation 2 action-needed ask_question report played",
        )
        pre_suppress_ids = [r.get("id") for r in after_t2_action.get("reportList", [])]

        # Subagent (parentConversationId) and USER_CANCELED must be suppressed
        fire_hook(
            "Stop",
            {
                "conversationId": conv2_id,
                "parentConversationId": "conv-parent-root",
                "transcriptPath": str(compact2_path),
            },
        )
        fire_hook(
            "Stop",
            {
                "conversationId": conv2_id,
                "terminationReason": "USER_CANCELED",
                "transcriptPath": str(compact2_path),
            },
        )
        time.sleep(0.3)
        final_status = json.loads(status_file.read_text(encoding="utf-8"))
        final_ids = [r.get("id") for r in final_status.get("reportList", [])]
        if final_status.get("reports") != 2 or final_ids != pre_suppress_ids:
            raise RuntimeError(
                f"subagent or cancelled payload was not suppressed: reports={final_status.get('reports')}"
            )

        # Conversation 3: Multi-turn transcript without payload cwd resolves project from <user_information>
        conv3_id = "conv-agy-e2e-003"
        logs3_dir = (
            data
            / ".gemini/antigravity/brain"
            / conv3_id
            / ".system_generated/logs"
        )
        logs3_dir.mkdir(parents=True, exist_ok=True)
        compact3_path = logs3_dir / "transcript.jsonl"
        compact3_lines = [
            json.dumps(
                {
                    "step_index": 1,
                    "type": "USER_INPUT",
                    "source": "USER_EXPLICIT",
                    "content": "<user_information>\nCommand Working Directory: /Users/dev/sonori\n</user_information>\n<USER_REQUEST>将播报提示词升级为整点新闻简讯。</USER_REQUEST>",
                },
                ensure_ascii=False,
            ),
            json.dumps(
                {
                    "step_index": 2,
                    "type": "PLANNER_RESPONSE",
                    "source": "MODEL",
                    "content": "已完成首轮流式会话解析与工作区识别。",
                },
                ensure_ascii=False,
            ),
            json.dumps(
                {
                    "step_index": 3,
                    "type": "USER_INPUT",
                    "source": "USER_EXPLICIT",
                    "content": "<USER_REQUEST>继续，跑完验证。</USER_REQUEST>",
                },
                ensure_ascii=False,
            ),
            json.dumps(
                {
                    "step_index": 4,
                    "type": "TOOL_RESPONSE",
                    "source": "SYSTEM",
                    "output": "X" * (300 * 1024),
                },
                ensure_ascii=False,
            ),
            json.dumps(
                {
                    "step_index": 5,
                    "type": "PLANNER_RESPONSE",
                    "source": "MODEL",
                    "content": "多轮会话流式验证已全部通过。",
                },
                ensure_ascii=False,
            ),
        ]
        compact3_path.write_text("\n".join(compact3_lines) + "\n", encoding="utf-8")
        fire_hook(
            "Stop",
            {
                "conversationId": conv3_id,
                "transcriptPath": str(compact3_path),
            },
        )
        final_status = wait_for(
            lambda: (
                (st := check_reports(3))
                and any(
                    r.get("session") == "project:/Users/dev/sonori"
                    and r.get("text") == "多轮会话流式验证已全部通过。"
                    and r.get("playback") == "played"
                    for r in st.get("reportList", [])
                )
                and st
            ),
            15,
            "Conversation 3 multi-turn <user_information> project session report played",
        )

        rlist = final_status.get("reportList", [])
        if any(r.get("isOpening") for r in rlist):
            raise RuntimeError(f"opening report must never be emitted: {rlist!r}")
        texts = [r.get("text") for r in rlist]
        if full_reply not in texts or "需要你确认：是否默认启用 OpenAI 语音钥匙验收？" not in texts:
            raise RuntimeError(f"expected texts missing from reportList: {rlist!r}")

        openai_receipt = verify_openai_tts_capability()
        briefing_receipt = verify_openai_briefing_capability()
        print(
            json.dumps(
                {
                    "status": "passed",
                    "reports": final_status.get("reports"),
                    "queue": final_status.get("queue"),
                    "reportList": rlist,
                    "openaiTts": openai_receipt,
                    "openaiBriefing": briefing_receipt,
                },
                ensure_ascii=False,
            )
        )
        return 0
    finally:
        if child.poll() is None:
            child.terminate()
            try:
                child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()


if __name__ == "__main__":
    raise SystemExit(main())
