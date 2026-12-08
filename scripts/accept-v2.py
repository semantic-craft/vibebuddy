#!/usr/bin/env python3
"""Single-command VibeBuddy 2.0 verification and System 1 acceptance card generator.

Runs all deterministic gates (Mac + Rust + migration + App Store audit + iOS Simulator
unit tests, screenshots, and reviewer video) and emits a single-screen HTML acceptance
card outside the repository tree.
"""
from __future__ import annotations

import argparse
import html
import json
from pathlib import Path
import subprocess
import sys
import time

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parent.parent


def run_step(name: str, cmd: list[str], cwd: Path = ROOT) -> dict:
    start = time.monotonic()
    proc = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, check=False)
    elapsed = round(time.monotonic() - start, 1)
    return {
        "name": name,
        "ok": proc.returncode == 0,
        "returncode": proc.returncode,
        "elapsedSeconds": elapsed,
        "stdoutTail": "\n".join(proc.stdout.splitlines()[-15:]),
        "stderrTail": "\n".join(proc.stderr.splitlines()[-15:]),
    }


def extract_listing_summary(path: Path) -> str:
    if not path.is_file():
        return "(missing)"
    lines = [line.strip() for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]
    return "\n".join(lines[:14])


def render_html(
    *,
    all_ok: bool,
    gates: list[dict],
    audit_data: dict,
    ios_data: dict,
    out_dir: Path,
) -> str:
    badge_bg = "#15803d" if all_ok else "#b91c1c"
    badge_text = "ALL AUTOMATED GATES PASSED · READY FOR 90s HUMAN CHECK" if all_ok else "GATE FAILED · DO NOT SHIP"

    gate_rows = []
    for g in gates:
        pill_bg = "#dcfce7" if g["ok"] else "#fee2e2"
        pill_fg = "#166534" if g["ok"] else "#991b1b"
        pill_txt = "PASS" if g["ok"] else f"FAIL ({g['returncode']})"
        gate_rows.append(
            f"<tr><td>{html.escape(g['name'])}</td>"
            f"<td><span class='pill' style='background:{pill_bg};color:{pill_fg}'>{pill_txt}</span></td>"
            f"<td>{g['elapsedSeconds']}s</td></tr>"
        )

    shots = ios_data.get("screenshots", {}) or {}
    shot_cards = []
    for key, label in (("feed", "01 播报流与迷你播放器"), ("detail", "02 简报详情与口播文稿"), ("settings", "03 设置与 iCloud 同步")):
        shot_path = shots.get(key)
        if shot_path and Path(shot_path).is_file():
            rel = Path(shot_path).name
            shot_cards.append(
                f"<div class='shot'><img src='{html.escape(rel)}' alt='{html.escape(label)}'/>"
                f"<div class='caption'>{html.escape(label)}</div></div>"
            )

    video_rel = ""
    if ios_data.get("video") and Path(str(ios_data["video"])).is_file():
        video_rel = Path(str(ios_data["video"])).name

    audit_passed = audit_data.get("passedCount", 0)
    audit_total = audit_data.get("totalCount", 0)
    zh_copy = extract_listing_summary(ROOT / "platforms" / "ios" / "AppStore" / "listing-zh-Hans.md")
    en_copy = extract_listing_summary(ROOT / "platforms" / "ios" / "AppStore" / "listing-en-US.md")

    video_html = (
        f"<p class='meta'>审核演示视频：<a href='{html.escape(video_rel)}'>{html.escape(video_rel)}</a></p>"
        if video_rel
        else ""
    )

    return f"""<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width,initial-scale=1"/>
<title>VibeBuddy 2.0 验收卡片</title>
<style>
  body {{ font-family: -apple-system, BlinkMacSystemFont, "SF Pro Text", sans-serif; margin: 0; padding: 24px; background: #f8fafc; color: #0f172a; }}
  .wrap {{ max-width: 1080px; margin: 0 auto; }}
  .banner {{ background: {badge_bg}; color: #fff; border-radius: 14px; padding: 20px 24px; font-weight: 700; font-size: 20px; letter-spacing: 0.2px; margin-bottom: 20px; }}
  .grid {{ display: grid; grid-template-columns: 1fr 1fr; gap: 16px; margin-bottom: 20px; }}
  .card {{ background: #fff; border: 1px solid #e2e8f0; border-radius: 12px; padding: 18px 20px; }}
  h2 {{ margin: 0 0 12px 0; font-size: 16px; }}
  table {{ width: 100%; border-collapse: collapse; font-size: 14px; }}
  td {{ padding: 8px 4px; border-bottom: 1px solid #f1f5f9; }}
  .pill {{ display: inline-block; padding: 2px 10px; border-radius: 999px; font-weight: 600; font-size: 12px; }}
  .shots {{ display: grid; grid-template-columns: repeat(3, 1fr); gap: 16px; margin-top: 12px; }}
  .shot {{ text-align: center; }}
  .shot img {{ width: 100%; border-radius: 16px; border: 1px solid #cbd5e1; box-shadow: 0 4px 16px rgba(15,23,42,0.08); }}
  .caption {{ margin-top: 8px; font-size: 13px; color: #475569; }}
  ol.ritual {{ margin: 0; padding-left: 20px; line-height: 1.7; font-size: 14px; }}
  pre {{ background: #f1f5f9; padding: 12px; border-radius: 8px; font-size: 12px; white-space: pre-wrap; margin: 0; max-height: 220px; overflow: auto; }}
  .meta {{ font-size: 13px; color: #475569; margin: 8px 0 0 0; }}
</style>
</head>
<body>
<div class="wrap">
  <div class="banner">{html.escape(badge_text)}</div>
  <div class="grid">
    <div class="card">
      <h2>机器自动化门禁</h2>
      <table>{"".join(gate_rows)}</table>
      <p class="meta">App Store 静态合规审计：{audit_passed}/{audit_total} 项通过 · 模拟器：{html.escape(str(ios_data.get("device", "")))}</p>
      {video_html}
    </div>
    <div class="card">
      <h2>你的 90 秒 System 1 感官终审</h2>
      <ol class="ritual">
        <li><strong>20 秒扫图：</strong>核对下方 3 张 2.0 商店截图与中英文文案顺眼。</li>
        <li><strong>30 秒演示模式听感：</strong>在真机 iPhone 点开「演示模式 ▶」并按电源键锁屏，听语音续播并点一下锁屏下一条（验证 4.2 + 2.5.4）。</li>
        <li><strong>40 秒 Mac 到手机闭环：</strong>手机锁屏放桌上，在 VibeBuddy Mac 设置点「发送测试播报」，2 到 4 秒内亮屏点开听到同音色语音。</li>
      </ol>
    </div>
  </div>
  <div class="card" style="margin-bottom:20px;">
    <h2>iOS 2.0 实机/模拟器核心三屏（演示模式）</h2>
    <div class="shots">{"".join(shot_cards)}</div>
  </div>
  <div class="grid">
    <div class="card"><h2>中文商店文案摘要</h2><pre>{html.escape(zh_copy)}</pre></div>
    <div class="card"><h2>英文商店文案摘要</h2><pre>{html.escape(en_copy)}</pre></div>
  </div>
</div>
</body>
</html>
"""


def main() -> int:
    parser = argparse.ArgumentParser(description="Run all VibeBuddy 2.0 gates and emit System 1 acceptance card.")
    parser.add_argument("--out-dir", type=Path, required=True, help="Output directory outside repo")
    parser.add_argument("--device", default="iPhone 17", help="iOS Simulator name")
    parser.add_argument("--skip-video", action="store_true", help="Skip MP4 reviewer video capture")
    args = parser.parse_args()

    out_dir = args.out_dir.resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    audit_json = out_dir / "audit-appstore.json"

    gates = [
        run_step("Mac + Rust + Migration + Architecture (`scripts/check`)", ["bash", "scripts/check"]),
        run_step("App Store 2.0 Compliance Audit (`scripts/audit-appstore.py`)", ["python3", "-I", "-B", "scripts/audit-appstore.py", "--json", str(audit_json)]),
        run_step(
            "iOS 2.0 Simulator Tests & Demo Captures (`scripts/accept-ios-sim.py`)",
            ["python3", "-I", "-B", "scripts/accept-ios-sim.py", "--out-dir", str(out_dir), "--device", args.device]
            + (["--skip-video"] if args.skip_video else []),
        ),
    ]

    all_ok = all(g["ok"] for g in gates)
    audit_data = json.loads(audit_json.read_text(encoding="utf-8")) if audit_json.is_file() else {}
    ios_json = out_dir / "ios-sim-report.json"
    ios_data = json.loads(ios_json.read_text(encoding="utf-8")) if ios_json.is_file() else {}

    card_path = out_dir / "acceptance-card.html"
    card_path.write_text(
        render_html(all_ok=all_ok, gates=gates, audit_data=audit_data, ios_data=ios_data, out_dir=out_dir),
        encoding="utf-8",
    )

    summary = {"passed": all_ok, "card": str(card_path), "gates": gates}
    (out_dir / "accept-v2-summary.json").write_text(
        json.dumps(summary, indent=2, ensure_ascii=False),
        encoding="utf-8",
    )

    for g in gates:
        print(f"[{'PASS' if g['ok'] else 'FAIL'}] {g['name']} ({g['elapsedSeconds']}s)")
        if not g["ok"]:
            print(g["stdoutTail"])
            print(g["stderrTail"])
    print(f"acceptance-card: {card_path}")
    return 0 if all_ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
