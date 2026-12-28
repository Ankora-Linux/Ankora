#!/usr/bin/env python3
"""Ankora Linux / Ayaz DE — Debian 13 (Trixie), systemd ve <=650 MB RAM hazırlık kapısı.

Mevcut `main` dalını kırmadan kademeli çalışır:
  - `scripts/build-iso.sh` içinde `DEBIAN_SUITE="trixie"` etkinleştiğinde (veya
    `ANKORA_STRICT_DEBIAN13_GATES=1` verildiğinde) Debian 13, systemd, Calamares
    `machineid.conf`, düşük RAM systemd ayarları (`02b-core-tuning.sh`) ve
    WebKitGTK bellek sınırlarını (`memory.rs` / `shell_surfaces.rs`) zorunlu kılar.
  - Geçiş PR'ı (#85) henüz birleştirilmediyse uyarı (`::warning::`) verip geçer.
"""
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def _read(rel: str) -> str:
    p = ROOT / rel
    return p.read_text(encoding="utf-8", errors="replace") if p.is_file() else ""


def main() -> int:
    strict = os.environ.get("ANKORA_STRICT_DEBIAN13_GATES", "0") == "1"
    build_iso = _read("scripts/build-iso.sh")
    stage1 = _read("scripts/iso-stages/01-debootstrap.sh")
    stage2 = _read("scripts/iso-stages/02-chroot-setup.sh")
    tuning = _read("scripts/iso-stages/02b-core-tuning.sh")
    machineid = _read("scripts/calamares/modules/machineid.conf")
    memory_rs = _read("src-tauri/src/memory.rs")
    surfaces_rs = _read("src-tauri/src/shell_surfaces.rs")

    trixie_active = 'DEBIAN_SUITE="trixie"' in build_iso
    if not trixie_active and not strict:
        print(
            "::warning::Debian 13 (trixie) + systemd geçişi henüz main dalında etkin değil "
            "(PR #85 birleştirildiğinde sıkı kapı otomatik devreye girecek)."
        )
        return 0

    failures: list[str] = []

    # 1. Debian 13 Trixie + resmi GPG anahtarlığı + systemd tabanı
    if 'DEBIAN_SUITE="trixie"' not in build_iso:
        failures.append("scripts/build-iso.sh içinde DEBIAN_SUITE=\"trixie\" eksik")
    if "debian-archive-keyring.gpg" not in stage1:
        failures.append("scripts/iso-stages/01-debootstrap.sh içinde debian-archive-keyring.gpg eksik")
    for pkg in ("systemd", "systemd-sysv", "libpam-systemd", "live-config-systemd"):
        if pkg not in stage1:
            failures.append(f"01-debootstrap.sh içinde zorunlu systemd paketi eksik: {pkg}")

    legacy_block = f"{stage1}\n{stage2}"
    for legacy in ("sysvinit-core", "live-config-sysvinit", "devuan-keyring"):
        if re.search(rf"(?<![#\w-]){re.escape(legacy)}(?![\w-])", legacy_block):
            failures.append(f"ISO aşamalarında eski SysVinit/Devuan paketi kalmış: {legacy}")

    # 2. Calamares systemd machine-id sözleşmesi
    if "systemd: true" not in machineid or "dbus-symlink: true" not in machineid:
        failures.append("scripts/calamares/modules/machineid.conf içinde systemd: true / dbus-symlink: true eksik")

    # 3. <= 650 MB RAM sistem optimizasyonları
    for token in ("RuntimeMaxUse=", "Storage=none", "earlyoom", "ankora-zram", "NAutoVTs=2"):
        if token not in tuning:
            failures.append(f"02b-core-tuning.sh içinde düşük RAM/systemd ayarı eksik: {token}")

    # 4. AyazDE / WebKitGTK bellek sınırları
    if "trim_process_heap" not in memory_rs or "trim_process_heap" not in surfaces_rs:
        failures.append("memory.rs veya shell_surfaces.rs içinde trim_process_heap bellek temizliği eksik")

    if failures:
        for item in failures:
            print(f"[HATA] {item}")
        return 1

    print("[OK  ] Debian 13 (Trixie), systemd, Calamares ve <=650 MB RAM optimizasyon kapıları geçti.")
    return 0


if __name__ == "__main__":
    sys.exit(main())