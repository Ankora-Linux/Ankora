#!/usr/bin/env python3
"""Ankora Linux / Ayaz DE — Derleme öncesi bütünlük ve güvenlik denetimi.

CI (`ci.yml` ve `build-iso.yml`) bu betiği çağırır. Herhangi bir denetim
başarısız olursa çıkış kodu 1 döner ve derleme durur.
Denetlenenler:
  1. Kabuk betikleri sözdizimi (`bash -n`, alt dizinler dahil)
  2. Arayüz JS sözdizimi (`node --check`)
  3. index.html ayrıştırılabilirliği
  4. CSP eşitliği (index.html <-> tauri.conf.json)
  5. GRUB ve Plymouth tema dosyalarının varlığı
  6. Mağaza zorunlu girdileri (scratch, meb sertifikası, okul uygulamaları)
"""
import html.parser
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FAILURES = []
_git_bash = Path(os.environ.get("LOCALAPPDATA", "")) / "Programs/Git/usr/bin/bash.exe"
_git_sh = Path(os.environ.get("LOCALAPPDATA", "")) / "Programs/Git/usr/bin/sh.exe"
BASH = (
    shutil.which("bash")
    or shutil.which("sh")
    or (_git_bash.as_posix() if _git_bash.exists() else None)
    or (_git_sh.as_posix() if _git_sh.exists() else None)
    or "bash"
)
_local_node = Path(os.environ.get("LOCALAPPDATA", "")) / "Programs/node/node.exe"
NODE = shutil.which("node") or (_local_node.as_posix() if _local_node.exists() else "node")


def check(name, ok, detail=""):
    status = "OK  " if ok else "HATA"
    print(f"[{status}] {name}" + (f": {detail}" if detail else ""))
    if not ok:
        FAILURES.append(name)


def run(cmd):
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=120)
        return p.returncode == 0, (p.stderr or p.stdout or "").strip()[:300]
    except Exception as e:  # pragma: no cover
        return False, str(e)[:300]


def read_rust_sources():
    """src-tauri/src altındaki tüm Rust kaynak dosyalarını birleştirerek okur."""
    src_dir = ROOT / "src-tauri/src"
    return "\n".join(
        rf.read_text(encoding="utf-8", errors="replace")
        for rf in sorted(src_dir.rglob("*.rs"))
    )


def read_iso_sources():
    """scripts/build-iso.sh ve varsa scripts/iso-stages/*.sh dosyalarını birleştirir."""
    parts = [(ROOT / "scripts/build-iso.sh").read_text(encoding="utf-8", errors="replace")]
    stages_dir = ROOT / "scripts/iso-stages"
    if stages_dir.is_dir():
        for sf in sorted(stages_dir.glob("*.sh")):
            parts.append(sf.read_text(encoding="utf-8", errors="replace"))
    return "\n".join(parts)


def main():
    # 1. Kabuk betikleri (alt dizinler dahil tüm .sh ve uzantısız betikler)
    for script in sorted((ROOT / "scripts").rglob("*.sh")):
        rel = script.relative_to(ROOT).as_posix()
        ok, err = run([BASH, "-n", str(script)])
        check(f"bash -n {rel}", ok, err)
    for extra in (
        "scripts/ayaz-session",
        "scripts/ayaz-wayland-session",
        "scripts/xinitrc",
        "scripts/ayaz-ctl",
        "scripts/eta-touchdrv",
        "scripts/ankora-ai-toggle",
        "scripts/ankora-kde/ankora-kde-firstboot",
        "scripts/ankora-xfce/ankora-xfce-firstboot",
    ):
        p = ROOT / extra
        if p.exists():
            ok, err = run([BASH, "-n", str(p)])
            check(f"bash -n {extra}", ok, err)

    # 2. Arayüz JS (ana orkestratör + tüm src/js modülleri)
    def read_frontend_js():
        parts = [(ROOT / "src/app.js").read_text(encoding="utf-8")]
        js_dir = ROOT / "src/js"
        if js_dir.is_dir():
            for jf in sorted(js_dir.glob("*.js")):
                parts.append(jf.read_text(encoding="utf-8"))
        return "\n".join(parts)

    ok, err = run([NODE, "--check", str(ROOT / "src/app.js")])
    check("node --check src/app.js", ok, err)
    ok, err = run([NODE, "--check", str(ROOT / "src/faces.js")])
    check("node --check src/faces.js", ok, err)
    js_dir = ROOT / "src/js"
    if js_dir.is_dir():
        for jf in sorted(js_dir.glob("*.js")):
            ok, err = run([NODE, "--check", str(jf)])
            check(f"node --check src/js/{jf.name}", ok, err)

    # 3. HTML ayrıştırma
    try:
        html.parser.HTMLParser().feed((ROOT / "src/index.html").read_text(encoding="utf-8"))
        check("src/index.html ayrıştırma", True)
    except Exception as e:
        check("src/index.html ayrıştırma", False, str(e)[:200])

    # 4. CSP eşitliği (çift kaynak tek metin olmalı)
    try:
        html_text = (ROOT / "src/index.html").read_text(encoding="utf-8")
        conf = json.loads((ROOT / "src-tauri/tauri.conf.json").read_text(encoding="utf-8"))
        conf_sec = (conf.get("app") or conf.get("tauri") or {}).get("security") or {}
        conf_csp = conf_sec["csp"]
        check("CSP eşitliği (html == tauri.conf)", conf_csp in html_text,
              "" if conf_csp in html_text else "tauri.conf CSP'si index.html içinde bulunamadı")
    except Exception as e:
        check("CSP eşitliği (html == tauri.conf)", False, str(e)[:200])

    # 5. Önyükleyici ve açılış temaları
    for rel in (
        "scripts/grub-theme-ankora/theme.txt",
        "scripts/ankora-grub-default",
        "scripts/plymouth-theme-ankora/ankora.plymouth",
        "scripts/plymouth-theme-ankora/ankora.script",
    ):
        check(f"tema dosyası {rel}", (ROOT / rel).is_file())

    rust_src = read_rust_sources()

    # 6. Mağaza zorunlu girdileri
    try:
        app_js = read_frontend_js()
        for needle, label in (
            ("edu.mit.Scratch", "mağaza: Scratch"),
            ("meb-cert", "mağaza: MEB sertifikası"),
            ("gcompris", "mağaza: GCompris (okul)"),
            ("tuxmath", "mağaza: TuxMath (okul)"),
            ("stellarium", "mağaza: Stellarium (okul)"),
            ("install_meb_certificate", "meb sertifika komutu (js+rs)"),
        ):
            found = needle in app_js
            if needle == "install_meb_certificate":
                found = ("install_meb_certificate" in app_js
                         and "install_meb_certificate" in rust_src)
            check(label, found)
    except Exception as e:
        check("mağaza girdileri", False, str(e)[:200])

    # 7. Yardımcı betik eylemleri
    try:
        helper = (ROOT / "scripts/ayaz-pkg-helper.sh").read_text(encoding="utf-8")
        check("ayaz-pkg-helper: mebcert eylemi", "mebcert)" in helper)
    except Exception as e:
        check("ayaz-pkg-helper: mebcert eylemi", False, str(e)[:200])

    # 8. İndirme ve dosya görünürlüğü
    try:
        html_text = (ROOT / "src/index.html").read_text(encoding="utf-8")
        check("iframe: allow-downloads", "allow-downloads" in html_text)
        app_js = read_frontend_js()
        check("xdg dizin komutu (js+rs)",
              "get_xdg_user_dirs" in app_js and "get_xdg_user_dirs" in rust_src)
        check("gerçek ikon komutu (js+rs)",
              "get_app_icon" in app_js and "get_app_icon" in rust_src)
        check("komut kayıtları (generate_handler)",
              "get_xdg_user_dirs," in rust_src and "get_app_icon," in rust_src
              and "install_meb_certificate," in rust_src)
        check("masaüstü dosyaları (DesktopFiles)", "DesktopFiles" in app_js)
        check("indirme bildirimi (__AYAZ_DOWNLOAD_DONE__)",
              "__AYAZ_DOWNLOAD_DONE__" in app_js)
        check("mağaza: öne çıkanlar", 'data-cat="featured"' in html_text
              and "featured: true" in app_js)
    except Exception as e:
        check("indirme ve dosya görünürlüğü", False, str(e)[:200])

    # 9. Açık tema uyarlamaları (koyu sabit renkli yüzeyler)
    try:
        css = (ROOT / "src/style.css").read_text(encoding="utf-8")
        for needle, label in (
            ("body.theme-light .office-text-frame", "açık tema: office metni"),
            ("body.theme-light .files-sidebar", "açık tema: dosya kenar çubuğu"),
            ("body.theme-light .files-content-area", "açık tema: dosya içeriği"),
            ("body.theme-light .store-card", "açık tema: mağaza kartı"),
            ("body.theme-light .desktop-context-menu", "açık tema: bağlam menüsü"),
            ("body.theme-light .term-toolbar", "açık tema: terminal çubuğu"),
            ("body.theme-light .item-name", "açık tema: masaüstü etiketi"),
        ):
            check(label, needle in css)
    except Exception as e:
        check("açık tema uyarlamaları", False, str(e)[:200])

    # 10. İkon kapsamı: öne çıkan her uygulamanın özel dalı olmalı.
    try:
        app_js = read_frontend_js()
        icon_fn = re.split(r"\r?\n    \},", app_js.split("getAppSvgIcon(app) {", 1)[1], 1)[0]
        missing = [k for k in (
            "firefox", "chromium", "telegram", "spotify", "vscode",
            "vlc", "scratch", "meb", "gcompris", "xournal", "evince",
            "brave", "libreoffice",
        ) if k not in icon_fn]
        check("ikon kapsamı (öne çıkanlar)", not missing, ",".join(missing))
    except Exception as e:
        check("ikon kapsamı (öne çıkanlar)", False, str(e)[:200])

    # 11. Çalışan mantık testleri (köprü blokları + mağaza verisi)
    ok, err = run([sys.executable, str(ROOT / "tests/test_bridge_logic.py")])
    check("köprü mantık testleri", ok, err if not ok else "")
    ok, err = run([NODE, str(ROOT / "tests/test_store_data.js")])
    check("mağaza veri testleri", ok, err if not ok else "")
    if shutil.which("chromium") and not os.environ.get("ANKORA_SKIP_UI_IN_VERIFY"):
        ok, err = run([sys.executable, str(ROOT / "tests/test_ui_comprehensive.py")])
        check("headless arayüz ve dock duman testi", ok, err if not ok else "")

    # 12. Faz tahta dokunmatik desteği
    try:
        app_js = read_frontend_js()
        html_text = (ROOT / "src/index.html").read_text(encoding="utf-8")
        css = (ROOT / "src/style.css").read_text(encoding="utf-8")
        iso = read_iso_sources()
        xin = (ROOT / "scripts/xinitrc").read_text(encoding="utf-8")
        check("dokunmatik algı (has-touch)", "has-touch" in app_js and "has-touch" in css)
        check("uzun-basım sağ tık", "initLongPress" in app_js and "LONG_PRESS_MS" in app_js)
        check("tahta ayar grubu", "btn-touch-calibrate" in html_text
              and "btn-touch-keyboard" in html_text
              and "btn-touch-eta" in html_text
              and "initTouchControls" in app_js)
        check("iso: kalibrasyon + ekran klavyesi",
              "xinput-calibrator" in iso and re.search(r"^\s*onboard\s*\\?\r?$", iso, re.M) is not None)
        check("xinitrc: ped/tahta ayrımı", "ouchpad" in xin and "ouchscreen" in xin)
    except Exception as e:
        check("faz tahta dokunmatik desteği", False, str(e)[:200])

    # 13. ETA dokunmatik sürücüsü (son eklenen sistem)
    try:
        eta = (ROOT / "scripts/eta-touchdrv").read_text(encoding="utf-8")
        check("eta: --enable/--status/--calibrate-gui/--test",
              all(f in eta for f in ("--enable", "--status", "--calibrate", "--test")))
        check("eta: Faz ad eşleşmesi", all(k in eta for k in ("Vestel", "eGalax", "IRTOUCH", "Faz")))
        check("eta: chroot kurulumu", all(k in iso for k in (
            "usr/bin/eta-touchdrv", "99-faz-touch.rules", "99-faz-touch.conf",
            "eta-touchdrv.desktop")))
        check("eta: kurulu hedefe taşınır", "target/usr/bin/eta-touchdrv" in rust_src)
        check("eta: oturumda otomatik", "eta-touchdrv --enable" in xin
              and "eta-touchdrv --enable" in (ROOT / "scripts/ayaz-session").read_text(encoding="utf-8"))
        import subprocess as _sp
        r = _sp.run([BASH, "-n", "scripts/eta-touchdrv"], cwd=ROOT)
        check("eta: bash -n", r.returncode == 0)
        r = _sp.run([BASH, "scripts/eta-touchdrv", "--help"], cwd=ROOT,
                    capture_output=True, text=True, encoding="utf-8", errors="replace")
        check("eta: --help çalışır", r.returncode == 0 and "Kullanım" in r.stdout)
        r = _sp.run([BASH, "scripts/eta-touchdrv", "--kötü-arg"], cwd=ROOT,
                    capture_output=True, text=True, encoding="utf-8", errors="replace")
        check("eta: kötü argüman reddi", r.returncode == 1)
        udev = (ROOT / "scripts/99-faz-touch.rules").read_text(encoding="utf-8")
        check("udev: eşleşme=çift-esittir atama=tek",
              'ACTION=="add|change"' in udev and 'MODE="0666"' in udev
              and re.search(r'ACTION[^=]=[^=]', udev) is None)
        xorg = (ROOT / "scripts/99-faz-touch.conf").read_text(encoding="utf-8")
        check("xorg: Section dengesi",
              xorg.count("Section ") == xorg.count("EndSection")
              and 'MatchIsTouchscreen "on"' in xorg)
    except Exception as e:
        check("eta dokunmatik sürücüsü", False, str(e)[:200])

    # 14. GRUB + Plymouth önyükleme zinciri
    try:
        theme = (ROOT / "scripts/grub-theme-ankora/theme.txt").read_text(encoding="utf-8")
        check("grub tema: küme dengesi", theme.count("{") == theme.count("}")
              and theme.count("{") > 0)
        check("grub tema: boş resim yolu yok", 'desktop-image: ""' not in theme)
        check("grub tema: gerekli anahtarlar",
              all(k in theme for k in ("desktop-color", "terminal-font", "boot_menu",
                                       "item_font", "selected_item_color", "__timeout__")))
        check("grub cfg: gfxmenu + font kapılı tema + set have_font",
              "insmod gfxmenu" in iso and 'set have_font="0"' in iso
              and 'set have_font="1"' in iso and '"$have_font" = "1"' in iso
              and "\nhave_font=" not in iso)
        early_src = re.search(
            r"cat << 'EOF' > \"\$IMAGE_DIR/boot/grub/early-bios\.cfg\"\n(.*?)\nEOF\n",
            iso, re.S)
        check("grub early-bios: kurtarma ayrıştırıcısında if/then yok + canlı işaret dosyası",
              bool(early_src)
              and "if " not in early_src.group(1)
              and "/.disk/ankora-live" in early_src.group(1)
              and "test true font" in iso)
        faces_js_txt = (ROOT / "src/faces.js").read_text(encoding="utf-8")
        check("faces: Arduvaz varsayılan yüzü açık X11 pencerelerini gizlemez",
              "this.currentFace === 'default' || this.currentFace === 'legacy'" not in faces_js_txt)
        check("grub cfg: unicode.pf2 ISO'da", "boot/grub/fonts/unicode.pf2" in iso)
        import subprocess as _sp2
        cfg_src = re.search(
            r"cat << 'EOF' > \"\$IMAGE_DIR/boot/grub/grub\.cfg\"\n(.*?)\nEOF\n",
            iso, re.S)
        if cfg_src and shutil.which("grub-script-check"):
            import tempfile as _tf
            with _tf.NamedTemporaryFile("w", suffix=".cfg", delete=False) as fh:
                fh.write(cfg_src.group(1))
                tmp_cfg = fh.name
            r = _sp2.run(["grub-script-check", tmp_cfg], capture_output=True, text=True)
            check("grub cfg: grub-script-check", r.returncode == 0, r.stderr[:200])
            os.unlink(tmp_cfg)
        else:
            check("grub cfg: grub-script-check", True, "atlandı (araç yok)")
        ply = (ROOT / "scripts/plymouth-theme-ankora/ankora.script").read_text(encoding="utf-8")
        check("plymouth: Math.Min yok", re.search(r"Math\.Min\s*\(", ply) is None)
        refresh_body = ply.split("fun refresh_callback")[1].split("fun boot_progress_callback")[0]
        check("plymouth: kare-başı sprite yok", refresh_body.count("Sprite (") == 0,
              "Sprite.SetImage ile güncellenir, yeni sprite oluşturulmaz")
        check("plymouth: SetImage ilerleme", "SetImage" in ply
              and "SetClip" not in ply)
        check("plymouth: yalnız stok-tema API'si",
              all(f in ply for f in ("Sprite.SetImage", "Math.Int", "Window.GetWidth"))
              and "SetClip" not in ply)
        grubdef = (ROOT / "scripts/ankora-grub-default").read_text(encoding="utf-8")
        check("kurulu sistem: splash + gfxpayload auto",
              "quiet splash loglevel=3" in grubdef
              and "GRUB_GFXPAYLOAD_LINUX=auto" in grubdef)
    except Exception as e:
        check("önyükleme zinciri", False, str(e)[:200])

    # 15. Sürüm rozeti, CUPS/SANE yazıcı-tarayıcı desteği ve ZRAM eşitlemesi
    try:
        ver_str = (ROOT / "VERSION").read_text(encoding="utf-8").strip()
        readme = (ROOT / "README.md").read_text(encoding="utf-8")
        hw_doc = (ROOT / "HARDWARE.md").read_text(encoding="utf-8") if (ROOT / "HARDWARE.md").is_file() else ""
        ayaz_sess = (ROOT / "scripts/ayaz-session").read_text(encoding="utf-8")
        check("README sürüm rozeti VERSION ile eşleşir", f"S%C3%9CR%C3%9CM-{ver_str}-" in readme)
        check("README ve HARDWARE.md em-dash içermez", "—" not in readme and bool(hw_doc) and "—" not in hw_doc)
        check("iso: CUPS + SANE yazıcı ve tarayıcı paketleri",
              all(pkg in iso for pkg in (
                  "cups", "printer-driver-gutenprint", "system-config-printer",
                  "sane-utils", "simple-scan", "lp,scanner"
              )))
        check("zram: algoritma (zstd lz4 lzo) ve %50 boyut eşitlemesi",
              all("zstd lz4 lzo" in s and "/ 2 ))" in s for s in (iso, ayaz_sess, xin)))
        cap_text = (ROOT / "src-tauri/capabilities/default.json").read_text(encoding="utf-8")
        check("ayaz kabuk sürükleme kilidi (drag-region ve start-dragging kapalı)",
              "data-tauri-drag-region" not in html_text
              and "data-tauri-drag-region" not in app_js
              and "core:window:allow-start-dragging" not in cap_text)
        ollama_sh = (ROOT / "scripts/ankora-ollama-install.sh").read_text(encoding="utf-8")
        check("ollama: .tar.zst + zstd + HOME=/usr/share/ollama desteği",
              ".tar.zst" in ollama_sh and "HOME=/usr/share/ollama" in ollama_sh and "zstd" in iso)
        check("apt/polkit: safe_apt_update + systemd + dbus-launch oturumu",
              "safe_apt_update" in helper
              and "systemd-sysv" in iso and "libpam-systemd" in iso
              and "dbus-user-session" in iso and "live-config-systemd" in iso
              and "dbus-launch" in xin and "dbus-launch" in ayaz_sess)
    except Exception as e:
        check("sürüm rozeti, CUPS/SANE ve ZRAM eşitlemesi", False, str(e)[:200])

    # 16. APT 3.0 güvenlik hijyeni ve 3 kademeli GPU/Yazılım yüksek FPS motoru
    try:
        faces_css = (ROOT / "src/faces.css").read_text(encoding="utf-8")
        check("apt3: debian.sources Signed-By + son doğrulama kapısı + security deposu",
              "debian.sources" in iso
              and 'DEBIAN_ARCHIVE_KEY="/usr/share/keyrings/debian-archive-keyring.gpg"' in iso
              and "Signed-By: ${DEBIAN_ARCHIVE_KEY}" in iso
              and "security.debian.org/debian-security" in iso
              and "trixie-security" in iso
              and "ZORUNLU APT 3.0" in iso)
        check("apt3 helper: LC_ALL=C + saat/anahtar kurtarma",
              "LC_ALL=C" in helper
              and "sync_clock_if_needed" in helper
              and "ensure_apt_keyrings_readable" in helper)
        check("render: 3 kademeli GPU/NVIDIA/Skia-CPU ortamı (xinitrc + session + rust)",
              all("ANKORA_RENDER_MODE" in s and "WEBKIT_SKIA_ENABLE_CPU_RENDERING" in s
                  for s in (xin, ayaz_sess, rust_src)))
        check("render: get_render_mode kaydı + yazılım CSS profili + gece filtresi kapalı",
              "get_render_mode," in rust_src
              and "get_render_mode" in app_js
              and "body.render-software" in css
              and "body.render-software" in faces_css
              and re.search(r"\.screen-night\s*\{[^}]*display:\s*none", css, re.S) is not None)
        check("sistem: dpkg install ok installed + kullanıcı lp,scanner + PDF rehber",
              "install ok installed" in rust_src
              and "sudo,audio,video,plugdev,netdev,lp,scanner" in rust_src
              and "ankora-sistem-rehberi.pdf" in iso
              and "get_xdg_user_dirs" in app_js.split("async loadSamplePdf()", 1)[1][:600])
        pkg_deb_sh = (ROOT / "scripts/package-deb.sh").read_text(encoding="utf-8")
        check("polkit/oturum: rules+policy hem ISO hem .deb + startx VT sabitleme",
              "49-ankora-admin.rules" in iso
              and "org.ankora.ayaz.pkg-helper.policy" in iso
              and "49-ankora-admin.rules" in pkg_deb_sh
              and "org.ankora.ayaz.pkg-helper.policy" in pkg_deb_sh
              and (ROOT / "scripts/49-ankora-admin.rules").exists()
              and (ROOT / "scripts/org.ankora.ayaz.pkg-helper.policy").exists()
              and 'vt${XDG_VTNR:-1}' in iso
              and 'vt${XDG_VTNR:-1}' in pkg_deb_sh)
        check("mağaza/güvenlik: util sekmesi + deb822 helium/antigravity + pkexec GUI izni",
              'data-cat="util"' in html_text
              and "helium.sources" in helper
              and "antigravity.sources" in helper
              and "is_allowed_pkexec_gui_app" in rust_src)
        check("iso/kurulum: squashfs-tools, gdisk, grub-common, os-prober ve unsquashfs kapısı",
              all(p in iso for p in ("squashfs-tools", "gdisk", "grub-common", "os-prober"))
              and "unsquashfs" in iso)
        check("rust/kurulum+yüzler: set_openbox_margins, güvenli unsquashfs kontrolü ve std modülleri",
              "fn set_openbox_margins(" in rust_src
              and "set_openbox_margins," in rust_src
              and 'let _ = root_command("unsquashfs"' not in rust_src
              and "std::thread::sleep(" in rust_src
              and 'std::env::var("HOME")' in rust_src)
        check("menü/yüzler: 2 sütunlu dağıtım menüsü ve çalışma alanı CSS/JS korumaları",
              'id="start-cat-sidebar"' in html_text
              and "StartMenuManager" in app_js
              and "getWorkArea(" in app_js
              and "--workarea-top" in css
              and "--workarea-top" in faces_css)
        mount_conf = (ROOT / "scripts/calamares/modules/mount.conf").read_text(encoding="utf-8")
        boot_conf = (ROOT / "scripts/calamares/modules/bootloader.conf").read_text(encoding="utf-8")
        grub_inst = (ROOT / "scripts/calamares/ankora-grub-install.sh").read_text(encoding="utf-8")
        grub_mkc = (ROOT / "scripts/calamares/ankora-grub-mkconfig.sh").read_text(encoding="utf-8")
        xfce_panel = (ROOT / "scripts/ankora-xfce/xfce4-panel.xml").read_text(encoding="utf-8")
        check("calamares: mount.conf (efivarfs + extraMounts) ve GRUB sarmalayıcılar",
              "extraMounts:" in mount_conf and "efivarfs" in mount_conf
              and "/usr/local/sbin/ankora-grub-install" in boot_conf
              and "/usr/local/sbin/ankora-grub-mkconfig" in boot_conf
              and "--removable" in grub_inst and "GRUB_THEME=" in grub_mkc
              and "/boot/grub/themes/ankora/theme.txt" in iso)
        check("xfce: alt panel çapa p=8;x=0;y=0, enable-struts, Primary ve taşmasız CSS",
              "p=8;x=0;y=0" in xfce_panel
              and "disable-struts" in xfce_panel
              and "enable-struts" in xfce_panel
              and 'value="Primary"' in xfce_panel
              and "margin-bottom: 5px;" not in iso)
        dm_conf = (ROOT / "scripts/calamares/modules/displaymanager.conf").read_text(encoding="utf-8")
        postinst = (ROOT / "scripts/calamares/ankora-calamares-postinstall.sh").read_text(encoding="utf-8")
        check("calamares: displaymanager varsayılan Ayaz oturumu ve autologin koruması",
              "defaultDesktopEnvironment:" in dm_conf
              and 'desktopFile: "ayaz"' in dm_conf
              and "autologin-session=" in postinst
              and "[ ! -f /usr/share/xsessions/ayaz.desktop ]" in postinst
              and "99-ankora-session.conf" in postinst
              and "sudo -n plymouth" in (ROOT / "scripts/ayaz-session").read_text(encoding="utf-8"))
        ob_rc = (ROOT / "scripts/openbox-rc.xml").read_text(encoding="utf-8")
        ldm_css = (ROOT / "scripts/ankora-lightdm/gtk.css").read_text(encoding="utf-8")
        check("openbox: Ankora-Dark/Light temaları ve Clearlooks temizliği",
              "<name>Ankora-Dark</name>" in ob_rc
              and "Clearlooks" not in ob_rc
              and (ROOT / "scripts/ankora-openbox/Ankora-Dark/openbox-3/themerc").is_file()
              and (ROOT / "scripts/ankora-openbox/Ankora-Light/openbox-3/themerc").is_file()
              and "Ankora-Dark" in iso
              and "Ankora-Dark" in pkg_deb_sh)
        check("lightdm: Devuan greeter temizliği ve antislop CSS",
              "lightdm-gtk-greeter.conf" in iso
              and "*devuan*.conf" in iso
              and "*devuan*.conf" in postinst
              and "linear-gradient" not in ldm_css)
        wm_rs = (ROOT / "src-tauri/src/wm.rs").read_text(encoding="utf-8")
        main_rs = (ROOT / "src-tauri/src/main.rs").read_text(encoding="utf-8")
        ayaz_ctl = (ROOT / "scripts/ayaz-ctl").read_text(encoding="utf-8")
        check("rust: focus_ayaz_window komutu wm.rs ve main.rs içinde kayıtlı",
              "focus_ayaz_window" in wm_rs and "wm::focus_ayaz_window" in main_rs)
        check("openbox: Windows ve geliştirici klavye kısayolları tanımlı",
              all(k in ob_rc for k in ('key="W-e"', 'key="W-i"', 'key="W-S-s"', 'key="C-S-Escape"', 'key="W-1"', 'key="W-A-Left"')))
        check("ayaz-ctl: odak ve pencere denetim alt komutları mevcut",
              all(cmd in ayaz_ctl for cmd in ("focus-ayaz", "open-files", "screenshot-area", "toggle-ai")))
        picom_conf = (ROOT / "scripts/ankora-picom.conf").read_text(encoding="utf-8")
        upd_helper = (ROOT / "scripts/ayaz-update-helper.sh").read_text(encoding="utf-8")
        cal_launch = (ROOT / "scripts/calamares/ankora-calamares-launch.sh").read_text(encoding="utf-8")
        check("oturum/titreme: picom unredir kapalı ve ana pencere görünmeden konumlanır",
              "unredir-if-possible = false" in picom_conf
              and '"visible": false' in (ROOT / "src-tauri/tauri.conf.json").read_text(encoding="utf-8")
              and "win.set_decorations(false)" in main_rs)
        check("kurulu sistem: /etc/ankora/installed işareti, Calamares temizliği ve is_live_session",
              "/etc/ankora/installed" in postinst
              and "/etc/ankora/installed" in cal_launch
              and "installer::is_live_session," in main_rs)
        check("canlı ISO Calamares koruması: chroot postinst engeli ve tek kaynak is_live",
              "ANKORA_ISO_BUILD" in pkg_deb_sh
              and "ANKORA_ISO_BUILD=1" in iso
              and "ischroot" in pkg_deb_sh
              and "let is_live = is_live_session_inner();" in wm_rs
              and "/home/ankora/Desktop/ankora-install.desktop" in iso)
        ayaz_sess = (ROOT / "scripts/ayaz-session").read_text(encoding="utf-8")
        xinit_sh = (ROOT / "scripts/xinitrc").read_text(encoding="utf-8")
        check("tam İngilizce sistem desteği: GRUB, oturum locale.env, Rust dil ve görev çubuğu sabitleme",
              "Live Desktop (English)" in iso
              and "LC_ALL=tr_TR.UTF-8" not in iso
              and "locale.env" in ayaz_sess
              and "locale.env" in xinit_sh
              and "system::get_system_language," in main_rs
              and "store::get_taskbar_pins," in main_rs
              and "store::save_taskbar_pins," in main_rs
              and "store::toggle_taskbar_pin," in main_rs
              and "startup_wm_class" in rust_src)
        check("güncelleyici/mağaza/menü: base-files sürüm eşitlemesi, tam yükseltme ve XDG OnlyShowIn",
              "ankora-sync-base-files --version" in upd_helper
              and "SHA256SUMS" in upd_helper
              and "apt-full-upgrade)" in helper
              and "updater::apply_full_system_upgrade," in main_rs
              and "store::get_application_details," in main_rs
              and "store::add_app_to_desktop," in main_rs
              and "should_hide_for_only_show_in" in rust_src)
        check("akıllı tahta eta-touchdrv + MEB sertifika kaynakları",
              "vendor_eta_touchdrv" in helper
              and "ETA_TOUCHDRV_SHA256=" in helper
              and "/etc/init.d/eta-touchdrv" in helper
              and "99-ankora-eta-touchdrv.rules" in helper
              and "https://sertifika.meb.gov.tr/MEB_SERTIFIKASI.cer" in helper
              and "https://sertifika.meb.gov.tr/MEB_SERTIFIKASI.zip" in helper
              and '"6615:"' in rust_src
              and '"eta-touchdrv"' in rust_src)
        tauri_conf_txt = (ROOT / "src-tauri/tauri.conf.json").read_text(encoding="utf-8")
        part_conf_txt = (ROOT / "scripts/calamares/modules/partition.conf").read_text(encoding="utf-8")
        win_runner_txt = (ROOT / "scripts/ankora-win-runner.sh").read_text(encoding="utf-8")
        check("5.2 Spark çekirdek: GRUB bg.png, Plymouth Spark, Secure Boot, Btrfs ve dragDropEnabled",
              (ROOT / "scripts/grub-theme-ankora/bg.png.b64").is_file()
              and 'desktop-image: "bg.png"' in (ROOT / "scripts/grub-theme-ankora/theme.txt").read_text(encoding="utf-8")
              and "Ankora Linux" in (ROOT / "scripts/plymouth-theme-ankora/ankora.script").read_text(encoding="utf-8")
              and '"dragDropEnabled": false' in tauri_conf_txt
              and 'defaultFileSystemType: "btrfs"' in part_conf_txt
              and "shim-signed" in iso
              and "debounce_trigger" in ayaz_ctl)
        check("5.2 Spark Rust arka ucu: inotify, Komut Merkezi, Quick Look, Kapsül, AI/Antigravity, Ada, Snap",
              all(sym in main_rs for sym in (
                  "files::quick_look_file,",
                  "files::command_center_search,",
                  "webapps::list_win_capsules,",
                  "webapps::run_windows_capsule,",
                  "webapps::remove_win_capsule,",
                  "webapps::phone_connect_qr_info,",
                  "system::get_dynamic_island_state,",
                  "system::set_dnd_mode,",
                  "ai::get_ai_providers_status,",
                  "ai::ai_explain_doctor,",
                  "ai::ai_summarize_content,",
                  "ai::ai_find_setting,",
                  "wm::snap_native_window,",
                  "spawn_desktop_and_apps_watcher",
              ))
              and "inotify_init1" in rust_src
              and "--remove-capsule" in win_runner_txt)
        check("5.2 Spark performans kayıpsız düşük RAM: WebKit C API, THP madvise, MGLRU ve ortam izolasyonu",
              all(sym in rust_src for sym in (
                  "configure_webkit_memory_pressure",
                  "apply_webkit_document_viewer_cache_model",
                  "webkit_website_data_manager_set_memory_pressure_settings",
                  "webkit_web_context_set_cache_model",
                  "apply_child_memory_env_policy",
                  "spawn_post_boot_heap_trimmer",
              ))
              and "transparent_hugepage=madvise" in grubdef
              and "transparent_hugepage=madvise" in iso
              and "ankora-mem-tune" in iso
              and "lru_gen/enabled" in iso
              and "GTK_USE_PORTAL=0" in ayaz_sess
              and "GDK_GL=disable" in ayaz_sess
              and "GTK_USE_PORTAL=0" in xinit_sh
              and "GDK_GL=disable" in xinit_sh)
        machineid_conf = (ROOT / "scripts/calamares/modules/machineid.conf").read_text(encoding="utf-8")
        check("debian13/systemd + 650MB RAM optimizasyon ve Openbox baslik korumasi",
              "systemd: true" in machineid_conf
              and "dbus-symlink: true" in machineid_conf
              and "ankora-zram.service" in iso
              and "ankora-mem-tune.service" in iso
              and "99-ankora-lowmem.conf" in iso
              and "RuntimeMaxUse=16M" in iso
              and "NAutoVTs=2" in iso
              and "cups.socket" in iso
              and "apt-daily.timer" in iso
              and "99-ankora-live-guard.conf" in iso
              and "JSC_gcMaxHeapSize" in ayaz_sess
              and "WEBKIT_NICOSIA_PAINTING_THREADS" in ayaz_sess
              and "JSC_gcMaxHeapSize" in xinit_sh
              and "WEBKIT_NICOSIA_PAINTING_THREADS" in xinit_sh
              and 'title="Ayaz · Ankora*"' in ob_rc)
    except Exception as e:
        check("apt3 ve 60fps render denetimleri", False, str(e)[:200])

    print()
    if FAILURES:
        print(f"SONUÇ: {len(FAILURES)} denetim başarısız: {', '.join(FAILURES)}")
        return 1
    print("SONUÇ: tüm denetimler geçti.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
