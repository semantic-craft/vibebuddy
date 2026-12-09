#!/usr/bin/env python3
"""End-to-end automated verification for Antigravity hook pipeline, REA-discovered
notification/action-needed triggers, and subagent suppression."""
from __future__ import annotations

import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
sys.dont_write_bytecode = True
import tempfile
import time

ROOT = Path(__file__).resolve().parent.parent
APP = ROOT / "dist/VibeBuddy.app"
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


def main() -> int:
    for retired in ("claude-code", "zcode"):
        with tempfile.TemporaryDirectory(prefix="sonori-retired-") as tmp_retired:
            proc = subprocess.run(
                [
                    sys.executable,
                    "-B",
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
    child = None
    try:
        subprocess.run(
            [
                sys.executable,
                "-B",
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
        if sorted(hooks_cfg.get("vibebuddy", {}).keys()) != ["Stop"]:
            raise RuntimeError(f"unexpected Antigravity hooks.json: {hooks_cfg!r}")

        token_file = data / "Library/Application Support/VibeBuddy/hook-token"
        hook_script = data / "Library/Application Support/VibeBuddy/bin/vibebuddy-hook.sh"
        if not token_file.is_file() or not hook_script.is_file():
            raise RuntimeError("sonori-hooks.py did not create hook-token and vibebuddy-hook.sh")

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
                "-B",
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

        print(
            json.dumps(
                {
                    "status": "passed",
                    "reports": final_status.get("reports"),
                    "queue": final_status.get("queue"),
                    "reportList": rlist,
                },
                ensure_ascii=False,
            )
        )
        return 0
    finally:
        if child is not None and child.poll() is None:
            child.terminate()
            try:
                child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()
        shutil.rmtree(data, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
