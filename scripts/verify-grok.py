#!/usr/bin/env python3
"""Opt-in paid API acceptance; synthetic speech only, no credentials in output."""
import argparse
import json
import os
from pathlib import Path
import sys
import urllib.error
import urllib.request
import uuid

parser = argparse.ArgumentParser()
parser.add_argument("--output", required=True)
args = parser.parse_args()
key = os.environ.get("XAI_API_KEY", "")
if not key:
    sys.exit("Missing XAI_API_KEY")
out = Path(args.output)
out.mkdir(parents=True, exist_ok=True)

def request(path, data=None, content_type=None):
    headers = {"Authorization": "Bearer " + key}
    if content_type:
        headers["Content-Type"] = content_type
    req = urllib.request.Request("https://api.x.ai/v1/" + path, data=data, headers=headers)
    with urllib.request.urlopen(req, timeout=90) as response:
        return response.status, response.headers.get("Content-Type"), response.read()

results = {"voices": [], "tts": [], "asr": None}
try:
    _, _, data = request("tts/voices")
    voices = json.loads(data)["voices"]
    results["voices"] = [{"voice_id": v["voice_id"], "name": v["name"]} for v in voices]
    for v in voices:
        voice = v["voice_id"]
        status, mime, audio = request("tts", json.dumps({"text": "Hello. The Sonori voice test is complete.", "voice_id": voice, "language": "en"}).encode(), "application/json")
        valid = bool(audio) and (mime or "").startswith("audio/")
        results["tts"].append({"voice": voice, "status": status, "contentType": mime, "bytes": len(audio), "audio": valid})
        print(json.dumps(results["tts"][-1]), flush=True)
        if not valid:
            raise ValueError("Expected audio")
        if voice == "helix":
            (out / "helix.mp3").write_bytes(audio)
    audio = (out / "helix.mp3").read_bytes()
    boundary = "Sonori" + uuid.uuid4().hex
    parts = []
    for name, value in [("model", "grok-voice-transcribe-2.0"), ("language", "en")]:
        parts.append(f'--{boundary}\r\nContent-Disposition: form-data; name="{name}"\r\n\r\n{value}\r\n'.encode())
    parts.append(f'--{boundary}\r\nContent-Disposition: form-data; name="file"; filename="helix.mp3"\r\nContent-Type: audio/mpeg\r\n\r\n'.encode() + audio + b"\r\n")
    parts.append(f"--{boundary}--\r\n".encode())
    status, _, data = request("stt", b"".join(parts), "multipart/form-data; boundary=" + boundary)
    transcript = json.loads(data).get("text", "")
    results["asr"] = {"status": status, "text": transcript, "matched": "voice test is complete" in transcript.lower()}
    print(json.dumps(results["asr"]), flush=True)
except urllib.error.HTTPError as e:
    results["failure"] = {"httpStatus": e.code}
except Exception as e:
    results["failure"] = {"type": type(e).__name__}
finally:
    (out / "results.json").write_text(json.dumps(results, ensure_ascii=False, indent=2))
if "failure" in results or not (results["asr"] or {}).get("matched"):
    sys.exit(1)
