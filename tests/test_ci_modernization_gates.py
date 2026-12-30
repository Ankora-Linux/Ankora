#!/usr/bin/env python3
"""Verify CI/ISO modernization gates: static APT repo, SBOM generation, and release rules."""
from __future__ import annotations

import json
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent


def check_workflows() -> None:
    build_iso = (ROOT / ".github/workflows/build-iso.yml").read_text(encoding="utf-8")
    required_tokens = [
        "dpkg-scanpackages",
        "apt-ftparchive",
        "ankora-apt-repo.tar.gz",
        "scripts/generate-sbom.py",
        "-sbom.json",
        "contains(github.ref_name, '-rc')",
    ]
    missing = [tok for tok in required_tokens if tok not in build_iso]
    if missing:
        raise AssertionError(f"build-iso.yml missing modernization tokens: {', '.join(missing)}")

    ci_yml = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
    if "test_ci_modernization_gates.py" not in ci_yml:
        raise AssertionError("ci.yml must run tests/test_ci_modernization_gates.py")


def check_sbom_generator() -> None:
    script = ROOT / "scripts/generate-sbom.py"
    if not script.is_file():
        raise AssertionError("scripts/generate-sbom.py is missing")

    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        manifest = tmp_path / "ayaz-manifest.txt"
        manifest.write_text("systemd:amd64 257.2-1\nayaz-de 5.2.0\n", encoding="utf-8")
        out = tmp_path / "sbom.json"
        subprocess.run(
            [
                sys.executable,
                str(script),
                "--version",
                "5.2.0",
                "--manifest",
                str(manifest),
                "--cargo-lock",
                str(ROOT / "src-tauri/Cargo.lock"),
                "--output",
                str(out),
            ],
            check=True,
        )
        data = json.loads(out.read_text(encoding="utf-8"))
        assert data.get("bomFormat") == "CycloneDX"
        assert data.get("specVersion") == "1.5"
        names = {c.get("name") for c in data.get("components", [])}
        assert "systemd" in names and "ayaz-de" in names, f"missing expected deb components: {names}"


def main() -> int:
    check_workflows()
    check_sbom_generator()
    print("[OK] CI/ISO modernization gates passed (APT repo, SBOM, release rule).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
