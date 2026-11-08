#!/usr/bin/env python3
"""Offline regression checks for scripts/check: its steps run on stub tools, never real keys."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

CHECK = Path(__file__).resolve().with_name("check")


class CheckTests(unittest.TestCase):
    def test_steps_never_see_inherited_development_credentials(self):
        with tempfile.TemporaryDirectory() as temp:
            stubs = Path(temp)
            names = stubs / "names"
            # Stand-ins for every tool check runs; they record variable names only, never values.
            for tool in ("cargo", "python3", "node"):
                stub = stubs / tool
                stub.write_text(f"#!/bin/sh\nenv | sed 's/=.*//' >> '{names}'\n")
                stub.chmod(0o755)
            environment = dict(os.environ, PATH=f"{stubs}:{os.environ['PATH']}",
                               SONORI_DEVELOPMENT_CREDENTIALS="1", XAI_API_KEY="fixture", GEMINI_API_KEY="fixture")
            subprocess.run([str(CHECK)], env=environment, check=True, capture_output=True)
            seen = set(names.read_text().split())
            self.assertIn("PATH", seen)
            self.assertEqual({"SONORI_DEVELOPMENT_CREDENTIALS", "XAI_API_KEY", "GEMINI_API_KEY"} & seen, set())


if __name__ == "__main__":
    unittest.main()
