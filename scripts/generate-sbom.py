#!/usr/bin/env python3
"""Generate a CycloneDX 1.5 JSON SBOM from ISO manifest, Cargo.lock, and package-lock.json."""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import re
import sys


def parse_dpkg_manifest(path: Path) -> list[dict]:
    """Parse dpkg-query style 'name version' or 'name:arch version' lines."""
    components = []
    if not path.is_file():
        return components
    for raw in path.read_text(encoding="utf-8", errors="replace").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split()
        if len(parts) < 2:
            continue
        name = parts[0].split(":", 1)[0]
        version = parts[1]
        components.append({
            "type": "library",
            "name": name,
            "version": version,
            "purl": f"pkg:deb/debian/{name}@{version}",
        })
    return components


def parse_cargo_lock(path: Path) -> list[dict]:
    """Parse Cargo.lock [[package]] blocks without external TOML dependencies."""
    components = []
    if not path.is_file():
        return components
    name = None
    version = None
    for raw in path.read_text(encoding="utf-8", errors="replace").splitlines():
        line = raw.strip()
        if line == "[[package]]":
            if name and version:
                components.append({
                    "type": "library",
                    "name": name,
                    "version": version,
                    "purl": f"pkg:cargo/{name}@{version}",
                })
            name = None
            version = None
            continue
        m_name = re.match(r'^name\s*=\s*"([^"]+)"$', line)
        if m_name:
            name = m_name.group(1)
            continue
        m_ver = re.match(r'^version\s*=\s*"([^"]+)"$', line)
        if m_ver:
            version = m_ver.group(1)
    if name and version:
        components.append({
            "type": "library",
            "name": name,
            "version": version,
            "purl": f"pkg:cargo/{name}@{version}",
        })
    return components


def parse_npm_lock(path: Path) -> list[dict]:
    """Parse npm package-lock.json packages if present."""
    components = []
    if not path.is_file():
        return components
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return components
    packages = data.get("packages", {})
    if not isinstance(packages, dict):
        return components
    for key, info in packages.items():
        if not key or not isinstance(info, dict):
            continue
        version = info.get("version")
        if not version:
            continue
        name = key.split("node_modules/")[-1]
        components.append({
            "type": "library",
            "name": name,
            "version": str(version),
            "purl": f"pkg:npm/{name}@{version}",
        })
    return components


def build_sbom(version: str, manifest: Path | None, cargo_lock: Path | None, npm_lock: Path | None) -> dict:
    """Assemble CycloneDX 1.5 JSON structure."""
    components: list[dict] = []
    if manifest:
        components.extend(parse_dpkg_manifest(manifest))
    if cargo_lock:
        components.extend(parse_cargo_lock(cargo_lock))
    if npm_lock:
        components.extend(parse_npm_lock(npm_lock))

    return {
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "version": 1,
        "metadata": {
            "timestamp": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
            "component": {
                "type": "operating-system",
                "name": "ankora-linux",
                "version": version,
            },
        },
        "components": components,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Generate CycloneDX SBOM for Ankora Linux.")
    parser.add_argument("--version", required=True, help="Ankora Linux version string")
    parser.add_argument("--manifest", type=Path, default=None, help="Path to ayaz-manifest.txt")
    parser.add_argument("--cargo-lock", type=Path, default=Path("src-tauri/Cargo.lock"))
    parser.add_argument("--npm-lock", type=Path, default=Path("package-lock.json"))
    parser.add_argument("--output", type=Path, required=True, help="Output SBOM JSON path")
    args = parser.parse_args()

    sbom = build_sbom(args.version, args.manifest, args.cargo_lock, args.npm_lock)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(sbom, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"[SBOM] {args.output} ({len(sbom['components'])} components)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
