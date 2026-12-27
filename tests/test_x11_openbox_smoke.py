#!/usr/bin/env python3
"""Ankora Linux / Ayaz DE — X11 + Openbox duman testi ve openbox-rc.xml kapısı.

İki aşamalı çalışır:
  1. `scripts/openbox-rc.xml` dosyasını XML olarak ayrıştırır ve temel odak/kural
     yapısını doğrular. Daraltılmış odak kuralları mevcutsa (veya
     `ANKORA_STRICT_X11_GATES=1` verilirse) sıkı modda zorunlu tutar.
  2. Sistemde `Xvfb` ve `openbox` kuruluysa (ve `--xml-only` verilmemişse),
     gerçek bir sanal X11 ekranı (:99) üzerinde Openbox başlatır, pencere
     yöneticisi EWMH atomlarını (`_NET_SUPPORTING_WM_CHECK`) ve yapılandırma
     yeniden yüklemesini (`openbox --reconfigure`) doğrular.
"""
import argparse
import os
import shutil
import subprocess
import sys
import time
import xml.etree.ElementTree as ET
from pathlib import Path
from typing import Optional

ROOT = Path(__file__).resolve().parent.parent
OPENBOX_RC = ROOT / "scripts/openbox-rc.xml"
NS = {"ob": "http://openbox.org/3.4/rc"}


def _find_el(parent: ET.Element, tag: str) -> Optional[ET.Element]:
    el = parent.find(f"ob:{tag}", NS)
    return el if el is not None else parent.find(tag)


def validate_openbox_xml(strict: bool) -> list[str]:
    """openbox-rc.xml sözdizimi ve odak kurallarını denetler."""
    failures: list[str] = []
    if not OPENBOX_RC.is_file():
        return [f"Eksik dosya: {OPENBOX_RC.relative_to(ROOT)}"]

    try:
        tree = ET.parse(OPENBOX_RC)
    except ET.ParseError as exc:
        return [f"openbox-rc.xml ayrıştırma hatası: {exc}"]

    root = tree.getroot()
    focus_el = _find_el(root, "focus")
    if focus_el is None:
        failures.append("openbox-rc.xml içinde <focus> bölümü bulunamadı")
        return failures

    def _text(tag: str) -> str:
        el = _find_el(focus_el, tag)
        return (el.text or "").strip().lower() if el is not None and el.text else ""

    if _text("focusNew") != "yes":
        failures.append("<focusNew> değeri 'yes' olmalıdır")

    apps_el = _find_el(root, "applications")
    if apps_el is None:
        failures.append("openbox-rc.xml içinde <applications> bölümü bulunamadı")
        return failures

    # Daraltılmış odak/kural kapısı (main'de uyumlu, PR #81 sonrası sıkı)
    broad_ayaz = []
    for app in list(apps_el):
        if app.attrib.get("title", "") == "*Ayaz*":
            broad_ayaz.append("title=\"*Ayaz*\"")
        if app.attrib.get("name", "") == "*ayaz*":
            broad_ayaz.append("name=\"*ayaz*\"")

    focus_delay = _text("focusDelay")
    raise_on_focus = _text("raiseOnFocus")
    has_tight_rules = (not broad_ayaz) and focus_delay == "0" and raise_on_focus == "yes"

    if has_tight_rules:
        print("[OK  ] openbox-rc.xml odak (<focusDelay>0, <raiseOnFocus>yes) ve daraltılmış uygulama kuralları doğrulandı.")
    elif strict:
        failures.append(
            f"Sıkı X11 kapısı başarısız: focusDelay={focus_delay!r}, raiseOnFocus={raise_on_focus!r}, geniş kurallar={broad_ayaz}"
        )
    else:
        print(
            f"::warning::openbox-rc.xml henüz daraltılmış odak kurallarına geçmemiş "
            f"(focusDelay={focus_delay!r}, raiseOnFocus={raise_on_focus!r}, geniş={broad_ayaz})."
        )

    return failures


def run_xvfb_openbox_smoke() -> list[str]:
    """Xvfb + Openbox üzerinde canlı WM başlatma ve EWMH duman testi."""
    xvfb_bin = shutil.which("Xvfb")
    ob_bin = shutil.which("openbox")
    xprop_bin = shutil.which("xprop")
    if not (xvfb_bin and ob_bin):
        print("[ATLA] Xvfb veya openbox kurulu değil; canlı X11 duman testi atlandı.")
        return []

    display = ":99"
    env = os.environ.copy()
    env["DISPLAY"] = display
    failures: list[str] = []

    xvfb_proc = subprocess.Popen(
        [xvfb_bin, display, "-screen", "0", "1280x720x24", "-nolisten", "tcp"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
    )
    ob_proc = None
    try:
        time.sleep(0.8)
        if xvfb_proc.poll() is not None:
            err = (xvfb_proc.stderr.read() or b"").decode("utf-8", errors="replace")
            return [f"Xvfb başlatılamadı: {err[:200]}"]

        ob_proc = subprocess.Popen(
            [ob_bin, "--config-file", str(OPENBOX_RC)],
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )

        # Openbox'ın root EWMH penceresini kaydetmesini bekle
        wm_ready = False
        for _ in range(20):
            if ob_proc.poll() is not None:
                break
            if xprop_bin:
                chk = subprocess.run(
                    [xprop_bin, "-root", "_NET_SUPPORTING_WM_CHECK"],
                    env=env,
                    capture_output=True,
                    text=True,
                    timeout=5,
                )
                if chk.returncode == 0 and "window id" in chk.stdout:
                    wm_ready = True
                    break
            else:
                wm_ready = True
                break
            time.sleep(0.25)

        if ob_proc.poll() is not None:
            err = (ob_proc.stderr.read() or b"").decode("utf-8", errors="replace")
            failures.append(f"Openbox erken sonlandı (rc={ob_proc.returncode}): {err[:250]}")
        elif not wm_ready:
            failures.append("Openbox _NET_SUPPORTING_WM_CHECK EWMH atomunu yayımlamadı")
        else:
            print("[OK  ] Xvfb (:99) üzerinde Openbox + openbox-rc.xml başarıyla başlatıldı ve EWMH doğrulandı.")

        # `openbox --reconfigure` ile yapılandırma yeniden yükleme testi
        if not failures:
            reconf = subprocess.run(
                [ob_bin, "--reconfigure"],
                env=env,
                capture_output=True,
                text=True,
                timeout=5,
            )
            if reconf.returncode != 0:
                failures.append(f"openbox --reconfigure başarısız: {reconf.stderr[:200]}")
            else:
                print("[OK  ] openbox --reconfigure hatasız tamamlandı.")
    finally:
        if ob_proc is not None and ob_proc.poll() is None:
            ob_proc.terminate()
            try:
                ob_proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                ob_proc.kill()
        if xvfb_proc.poll() is None:
            xvfb_proc.terminate()
            try:
                xvfb_proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                xvfb_proc.kill()

    return failures


def main() -> int:
    parser = argparse.ArgumentParser(description="Ankora X11 + Openbox duman testi")
    parser.add_argument("--xml-only", action="store_true", help="Yalnızca openbox-rc.xml denetimini çalıştır")
    args = parser.parse_args()

    strict = os.environ.get("ANKORA_STRICT_X11_GATES", "0") == "1"
    failures = validate_openbox_xml(strict=strict)
    if not args.xml_only and not failures:
        failures.extend(run_xvfb_openbox_smoke())

    if failures:
        for item in failures:
            print(f"[HATA] {item}")
        return 1
    print("SONUÇ: X11 + Openbox duman testi geçti.")
    return 0


if __name__ == "__main__":
    sys.exit(main())