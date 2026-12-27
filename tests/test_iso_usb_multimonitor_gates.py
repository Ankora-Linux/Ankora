#!/usr/bin/env python3
"""Ankora Linux / Ayaz DE — ISO, USB (udisks2/polkit) ve çoklu monitör hazırlık kapısı.

Mevcut `main` dalını kırmadan kademeli çalışır:
  - Temel ISO USB paketleri (`udisks2`, `exfatprogs`, `ntfs-3g`) her zaman zorunludur.
  - Çoklu monitör (`src-tauri/src/display.rs`) ve olay güdümlü USB (`src-tauri/src/storage.rs`,
    `50-ankora-udisks.rules`) modülleri repoda mevcutsa (veya `ANKORA_STRICT_ISO_GATES=1`
    verilirse) sıkı doğrulama yapar; henüz birleştirilmediyse uyarı verir.
"""
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def read_iso_text() -> str:
    parts = [(ROOT / "scripts/build-iso.sh").read_text(encoding="utf-8", errors="replace")]
    stages = ROOT / "scripts/iso-stages"
    if stages.is_dir():
        for sf in sorted(stages.glob("*.sh")):
            parts.append(sf.read_text(encoding="utf-8", errors="replace"))
    return "\n".join(parts)


def read_rust_text() -> str:
    src_dir = ROOT / "src-tauri/src"
    return "\n".join(
        rf.read_text(encoding="utf-8", errors="replace")
        for rf in sorted(src_dir.rglob("*.rs"))
    )


def main() -> int:
    strict = os.environ.get("ANKORA_STRICT_ISO_GATES", "0") == "1"
    failures: list[str] = []

    iso_txt = read_iso_text()
    rust_txt = read_rust_text()

    # 1. Temel USB dosya sistemi ve udisks2 paket kapısı (her zaman zorunlu)
    missing_pkgs = [pkg for pkg in ("udisks2", "exfatprogs", "ntfs-3g") if pkg not in iso_txt]
    if missing_pkgs:
        failures.append(f"ISO paket listesinde eksik USB paketleri: {', '.join(missing_pkgs)}")
    else:
        print("[OK  ] ISO USB temel paketleri (udisks2, exfatprogs, ntfs-3g) mevcut.")

    # 2. Polkit udisks2 kuralı ve storage.rs olay güdümlü USB algılama kapısı
    has_polkit = "50-ankora-udisks.rules" in iso_txt
    storage_rs = ROOT / "src-tauri/src/storage.rs"
    if has_polkit:
        if not re.search(r"subject\.local\s*&&\s*subject\.active", iso_txt):
            failures.append("50-ankora-udisks.rules içinde 'subject.local && subject.active' kısıtı eksik")
        else:
            print("[OK  ] ISO polkit udisks2 kuralı (50-ankora-udisks.rules) en az yetkiyle doğrulandı.")
    elif strict:
        failures.append("ISO aşamalarında 50-ankora-udisks.rules polkit kuralı eksik")
    else:
        print("::warning::50-ankora-udisks.rules henüz main'de yok (çekirdek PR #81 birleşince etkinleşecek).")

    if storage_rs.is_file():
        st_txt = storage_rs.read_text(encoding="utf-8", errors="replace")
        if "udevadm" not in st_txt or "drives-changed" not in st_txt:
            failures.append("storage.rs içinde udevadm/drives-changed olay yayımı eksik")
        else:
            print("[OK  ] storage.rs olay güdümlü USB algılama modülü doğrulandı.")
    elif strict:
        failures.append("src-tauri/src/storage.rs modülü eksik")
    else:
        print("::warning::src-tauri/src/storage.rs henüz main'de yok (çekirdek PR #81 bekleniyor).")

    # 3. Çoklu monitör (display.rs) ve 4 yönlü Openbox kenar boşluğu kapısı
    display_rs = ROOT / "src-tauri/src/display.rs"
    if display_rs.is_file():
        dp_txt = display_rs.read_text(encoding="utf-8", errors="replace")
        needed = ("get_display_modes", "revert_display_mode", "display-topology-changed")
        missing_dp = [sym for sym in needed if sym not in dp_txt]
        if missing_dp:
            failures.append(f"display.rs içinde eksik semboller: {', '.join(missing_dp)}")
        else:
            print("[OK  ] display.rs çoklu monitör ve geri alma modülü doğrulandı.")
    elif strict:
        failures.append("src-tauri/src/display.rs modülü eksik")
    else:
        print("::warning::src-tauri/src/display.rs henüz main'de yok (çekirdek PR #81 bekleniyor).")

    if "set_openbox_margins" in rust_txt:
        print("[OK  ] Rust tarafında set_openbox_margins mevcut.")
    else:
        failures.append("Rust tarafında set_openbox_margins bulunamadı")

    if failures:
        for item in failures:
            print(f"[HATA] {item}")
        return 1
    print("SONUÇ: ISO, USB ve çoklu monitör kapıları geçti.")
    return 0


if __name__ == "__main__":
    sys.exit(main())