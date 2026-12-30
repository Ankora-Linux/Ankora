#!/usr/bin/env python3
"""Ankora Linux PR/commit ikili dosya, .b64 varlik butunlugu ve gizli dosya kapisi."""

from __future__ import annotations

import base64
import hashlib
import os
import subprocess
import sys
from pathlib import Path

FORBIDDEN_EXACT_NAMES = {
    ".env",
    "id_rsa",
    "id_ed25519",
    "id_ecdsa",
    "id_dsa",
}
FORBIDDEN_SUFFIXES = (".pem", ".key", ".p12", ".pfx", ".jks", ".kdbx")
BINARY_EXTS = (
    ".png",
    ".jpg",
    ".jpeg",
    ".webp",
    ".gif",
    ".ico",
    ".pdf",
    ".deb",
    ".iso",
    ".bin",
    ".so",
    ".wasm",
    ".exe",
    ".dll",
    ".zip",
    ".gz",
    ".xz",
    ".tar",
)
EXEC_MAGICS = (
    (b"\x7fELF", "ELF executable"),
    (b"MZ", "PE/MZ executable"),
    (b"\xfe\xed\xfa\xce", "Mach-O 32-bit"),
    (b"\xfe\xed\xfa\xcf", "Mach-O 64-bit"),
    (b"\xcf\xfa\xed\xfe", "Mach-O 64-bit LE"),
    (b"\xce\xfa\xed\xfe", "Mach-O 32-bit LE"),
    (b"#!", "Script shebang"),
)

MAX_B64_DECODED_BYTES = 2 * 1024 * 1024
MAX_BINARY_BYTES = 10 * 1024 * 1024


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def get_changed_files() -> list[str]:
    base = os.environ.get("GATE_BASE_SHA", "").strip()
    head = os.environ.get("GATE_HEAD_SHA", "").strip()
    zero_sha = "0" * 40
    if base and head and base != zero_sha:
        cmd = ["git", "diff", "--name-only", "--diff-filter=ACMR", f"{base}..{head}"]
    else:
        cmd = ["git", "ls-files"]
    out = subprocess.check_output(cmd, text=True, stderr=subprocess.STDOUT)
    return [line.strip() for line in out.splitlines() if line.strip()]


def is_forbidden_name(rel_path: str) -> bool:
    name = Path(rel_path).name.lower()
    if name in FORBIDDEN_EXACT_NAMES:
        return True
    if name.startswith(".env.") and name != ".env.example":
        return True
    return name.endswith(FORBIDDEN_SUFFIXES)


def main() -> int:
    errors: list[str] = []
    warnings: list[str] = []
    rows: list[tuple[str, str, int, str]] = []

    files = get_changed_files()
    for rel in files:
        p = Path(rel)
        if not p.is_file():
            continue

        if is_forbidden_name(rel):
            errors.append(f"Yasakli hassas dosya/uzanti tespit edildi: {rel}")
            continue

        lower = rel.lower()
        if lower.endswith(".b64"):
            raw = p.read_bytes()
            compact = b"".join(raw.split())
            try:
                decoded = base64.b64decode(compact, validate=True)
            except Exception as exc:
                errors.append(f"Gecersiz Base64 (.b64): {rel} ({exc})")
                continue

            for magic, label in EXEC_MAGICS:
                if decoded.startswith(magic):
                    errors.append(f".b64 icinde yasakli yurutulebilir icerik ({label}): {rel}")

            if len(decoded) > MAX_B64_DECODED_BYTES:
                warnings.append(
                    f".b64 cozumlenmis boyut 2 MiB ustunde ({len(decoded)} bayt): {rel}"
                )

            rows.append((rel, "b64->decoded", len(decoded), sha256_bytes(decoded)[:16]))
            continue

        if lower.endswith(BINARY_EXTS):
            data = p.read_bytes()
            if len(data) > MAX_BINARY_BYTES:
                errors.append(
                    f"Ikili dosya 10 MiB sinirini asiyor ({len(data)} bayt), GitHub Release kullanin: {rel}"
                )
            rows.append((rel, "binary", len(data), sha256_bytes(data)[:16]))

    summary_path = os.environ.get("GITHUB_STEP_SUMMARY")
    lines = ["### Ankora Varlik ve Gizli Dosya Guvenlik Kapisi", ""]
    if rows:
        lines.append("| Dosya | Tur | Boyut (bayt) | SHA-256 (ilk 16) |")
        lines.append("| :--- | :--- | ---: | :--- |")
        for rel, kind, size, digest in rows:
            lines.append(f"| `{rel}` | `{kind}` | {size} | `{digest}` |")
    else:
        lines.append("Bu degisiklikte incelenecek `.b64` veya ikili varlik bulunmadi.")

    if warnings:
        lines.extend(["", "**Uyarilar:**"])
        for w in warnings:
            lines.append(f"- {w}")

    if errors:
        lines.extend(["", "**Engelleyici Bulgular:**"])
        for e in errors:
            lines.append(f"- {e}")

    report = "\n".join(lines) + "\n"
    print(report)
    if summary_path:
        with open(summary_path, "a", encoding="utf-8") as fh:
            fh.write(report)

    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
