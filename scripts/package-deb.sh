#!/bin/bash
# ==============================================================================
# Ankora Linux — Ayaz DE Tam Paket Derleme Betiği (.deb)
# Oturum başlatıcıyı (ayaz-de), /usr/bin/ayaz sembolik bağını, sistem yardımcılarını,
# sudoers politikasını ve /usr/share/ayaz varlıklarını tek pakette toplar.
# Target: Debian 13 (Trixie) / Ubuntu 24.04+ x86_64
# ==============================================================================

set -euo pipefail

echo "========================================================"
echo "  Ankora Linux — Ayaz DE Debian Paketi Derleniyor...   "
echo "========================================================"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

VERSION=""
if [ -f "VERSION" ]; then
    VERSION=$(tr -d '[:space:]\r' < VERSION)
fi
if [ -z "$VERSION" ] && [ -f "src-tauri/tauri.conf.json" ]; then
    VERSION=$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' src-tauri/tauri.conf.json | head -n 1)
fi
if [ -z "$VERSION" ]; then
    echo "[HATA] Merkezi sürüm okunamadı (VERSION)." >&2
    exit 1
fi

# 1. Bağımlılık kontrolü
MISSING_PKGS=()
for cmd in cargo npm dpkg dpkg-deb pkg-config; do
    if ! command -v "$cmd" &>/dev/null; then
        MISSING_PKGS+=("$cmd")
    fi
done

if [ ${#MISSING_PKGS[@]} -gt 0 ]; then
    echo "[HATA] Aşağıdaki gerekli araçlar eksik: ${MISSING_PKGS[*]}"
    echo "Debian 13 (Trixie) / Ubuntu 24.04+: sudo apt-get update && sudo apt-get install -y pkg-config build-essential cargo rustc nodejs npm libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev patchelf"
    exit 1
fi

# 1b. WebKitGTK 4.1 geliştirme başlıkları (pkg-config ile doğrulanır — Tauri 2 + libsoup3)
if ! pkg-config --exists 'webkit2gtk-4.1' 2>/dev/null; then
    echo "[HATA] WebKitGTK 4.1 geliştirme dosyaları bulunamadı (webkit2gtk-4.1)."
    echo "Debian 13 (Trixie) / Ubuntu 24.04+: sudo apt-get install -y libwebkit2gtk-4.1-dev"
    exit 1
fi

# 2. Node bağımlılıkları
if [ ! -d "node_modules" ]; then
    echo "[1/5] NPM bağımlılıkları kuruluyor..."
    if [ -f "package-lock.json" ]; then
        npm ci
    else
        npm install
    fi
fi

# 3. Tauri CLI ile ikili ve temel .deb derlemesi
echo "[2/5] Tauri 2 ile Ayaz DE derleniyor (v${VERSION})..."
npm run tauri build -- --bundles deb

RAW_DEB=$(ls -1t src-tauri/target/release/bundle/deb/*.deb 2>/dev/null | head -n 1 || true)
BIN_PATH="src-tauri/target/release/ayaz-de"

if [ ! -x "$BIN_PATH" ]; then
    echo "[HATA] Derlenmiş ikili bulunamadı: $BIN_PATH" >&2
    exit 2
fi

if [ -z "$RAW_DEB" ] || [ ! -f "$RAW_DEB" ]; then
    echo "[HATA] Tauri .deb çıktısı bulunamadı! Lütfen derleme loglarını inceleyin." >&2
    exit 2
fi

echo "[3/5] Tam Ayaz DE paket içeriği birleştiriliyor (/usr/bin/ayaz-de + sistem yardımcıları)..."
STAGE_ROOT=$(mktemp -d /tmp/ayaz-deb-stage.XXXXXX)
trap 'rm -rf "$STAGE_ROOT"' EXIT

dpkg-deb -R "$RAW_DEB" "$STAGE_ROOT"

mkdir -p \
    "$STAGE_ROOT/usr/bin" \
    "$STAGE_ROOT/usr/local/bin" \
    "$STAGE_ROOT/usr/local/sbin" \
    "$STAGE_ROOT/etc/apt/apt.conf.d" \
    "$STAGE_ROOT/etc/fonts/conf.d" \
    "$STAGE_ROOT/etc/sudoers.d" \
    "$STAGE_ROOT/etc/polkit-1/rules.d" \
    "$STAGE_ROOT/usr/share/polkit-1/rules.d" \
    "$STAGE_ROOT/usr/share/polkit-1/actions" \
    "$STAGE_ROOT/lib/udev/rules.d" \
    "$STAGE_ROOT/usr/share/X11/xorg.conf.d" \
    "$STAGE_ROOT/etc/skel/.config/openbox" \
    "$STAGE_ROOT/etc/ankora" \
    "$STAGE_ROOT/etc/xdg/autostart" \
    "$STAGE_ROOT/usr/share/ayaz/grub-theme-ankora" \
    "$STAGE_ROOT/usr/share/ayaz/plymouth-theme-ankora" \
    "$STAGE_ROOT/usr/share/applications" \
    "$STAGE_ROOT/usr/share/xsessions" \
    "$STAGE_ROOT/usr/share/wayland-sessions" \
    "$STAGE_ROOT/usr/share/pixmaps" \
    "$STAGE_ROOT/usr/share/icons/hicolor/scalable/apps" \
    "$STAGE_ROOT/usr/share/icons/hicolor/512x512/apps"

install -m 0755 "$BIN_PATH" "$STAGE_ROOT/usr/bin/ayaz-de"
ln -sf /usr/bin/ayaz-de "$STAGE_ROOT/usr/bin/ayaz"

install -m 0755 "$ROOT_DIR/scripts/ayaz-session" "$STAGE_ROOT/usr/bin/ayaz-session"
if [ -f "$ROOT_DIR/scripts/ayaz-wayland-session" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ayaz-wayland-session" "$STAGE_ROOT/usr/bin/ayaz-wayland-session"
fi
install -m 0755 "$ROOT_DIR/scripts/ayaz-ctl" "$STAGE_ROOT/usr/bin/ayaz-ctl"
install -m 0755 "$ROOT_DIR/scripts/eta-touchdrv" "$STAGE_ROOT/usr/bin/eta-touchdrv"
if [ -f "$ROOT_DIR/scripts/ankora-boot-health.sh" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ankora-boot-health.sh" "$STAGE_ROOT/usr/local/sbin/ankora-boot-health"
fi

install -m 0755 "$ROOT_DIR/scripts/ayaz-update-helper.sh" "$STAGE_ROOT/usr/local/bin/ayaz-update-helper"
install -m 0755 "$ROOT_DIR/scripts/ayaz-pkg-helper.sh" "$STAGE_ROOT/usr/local/bin/ayaz-pkg-helper"
install -m 0755 "$ROOT_DIR/scripts/ankora-doctor.sh" "$STAGE_ROOT/usr/local/bin/ankora-doctor"
install -m 0755 "$ROOT_DIR/scripts/ankora-ollama-install.sh" "$STAGE_ROOT/usr/local/bin/ankora-ollama-install"
install -m 0755 "$ROOT_DIR/scripts/ankora-export-xfce.sh" "$STAGE_ROOT/usr/local/bin/ankora-export-xfce"
install -m 0755 "$ROOT_DIR/scripts/ankora-export-kde.sh" "$STAGE_ROOT/usr/local/bin/ankora-export-kde"
install -m 0755 "$ROOT_DIR/scripts/ankora-ai-toggle" "$STAGE_ROOT/usr/local/bin/ankora-ai-toggle"
if [ -f "$ROOT_DIR/scripts/calamares/ankora-calamares-launch.sh" ]; then
    install -m 0755 "$ROOT_DIR/scripts/calamares/ankora-calamares-launch.sh" "$STAGE_ROOT/usr/local/bin/ankora-calamares-launch"
fi
if [ -f "$ROOT_DIR/scripts/ankora-base-files.sh" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ankora-base-files.sh" "$STAGE_ROOT/usr/local/sbin/ankora-sync-base-files"
fi
if [ -f "$ROOT_DIR/scripts/ankora-audio-start.sh" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ankora-audio-start.sh" "$STAGE_ROOT/usr/local/bin/ankora-audio-start"
fi
if [ -f "$ROOT_DIR/scripts/ankora-picom.conf" ]; then
    install -m 0644 "$ROOT_DIR/scripts/ankora-picom.conf" "$STAGE_ROOT/usr/share/ayaz/picom.conf"
fi
if [ -f "$ROOT_DIR/scripts/ankora-pre-upgrade-snap.sh" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ankora-pre-upgrade-snap.sh" "$STAGE_ROOT/usr/local/sbin/ankora-pre-upgrade-snap"
    cat << 'APT_BTRFS_SNAP' > "$STAGE_ROOT/etc/apt/apt.conf.d/80-ankora-btrfs-snapshot"
DPkg::Pre-Invoke { "if [ -x /usr/local/sbin/ankora-pre-upgrade-snap ]; then /usr/local/sbin/ankora-pre-upgrade-snap || true; fi"; };
APT_BTRFS_SNAP
    chmod 0644 "$STAGE_ROOT/etc/apt/apt.conf.d/80-ankora-btrfs-snapshot"
fi
if [ -f "$ROOT_DIR/scripts/ankora-power-profile.sh" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ankora-power-profile.sh" "$STAGE_ROOT/usr/local/bin/ankora-power-profile"
fi
if [ -f "$ROOT_DIR/scripts/ankora-offline-update.sh" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ankora-offline-update.sh" "$STAGE_ROOT/usr/local/sbin/ankora-offline-update"
fi
if [ -f "$ROOT_DIR/scripts/ankora-offline-update.service" ]; then
    mkdir -p "$STAGE_ROOT/etc/systemd/system"
    install -m 0644 "$ROOT_DIR/scripts/ankora-offline-update.service" "$STAGE_ROOT/etc/systemd/system/ankora-offline-update.service"
fi
if [ -f "$ROOT_DIR/scripts/99-ankora-vm-tuning.conf" ]; then
    mkdir -p "$STAGE_ROOT/etc/sysctl.d"
    install -m 0644 "$ROOT_DIR/scripts/99-ankora-vm-tuning.conf" "$STAGE_ROOT/etc/sysctl.d/99-ankora-vm-tuning.conf"
fi
if [ -f "$ROOT_DIR/scripts/ankora-deb-installer.sh" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ankora-deb-installer.sh" "$STAGE_ROOT/usr/local/bin/ankora-deb-installer"
fi
if [ -f "$ROOT_DIR/scripts/ankora-exe-advisor.sh" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ankora-exe-advisor.sh" "$STAGE_ROOT/usr/local/bin/ankora-exe-advisor"
fi
if [ -f "$ROOT_DIR/scripts/ankora-win-runner.sh" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ankora-win-runner.sh" "$STAGE_ROOT/usr/local/bin/ankora-win-runner"
fi
if [ -f "$ROOT_DIR/scripts/ankora-ensure-default-session.sh" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ankora-ensure-default-session.sh" "$STAGE_ROOT/usr/local/sbin/ankora-ensure-default-session"
    cat << 'APT_DEF_SESS' > "$STAGE_ROOT/etc/apt/apt.conf.d/98-ankora-default-session"
DPkg::Post-Invoke { "if [ -x /usr/local/sbin/ankora-ensure-default-session ]; then /usr/local/sbin/ankora-ensure-default-session || true; fi"; };
APT_DEF_SESS
    chmod 0644 "$STAGE_ROOT/etc/apt/apt.conf.d/98-ankora-default-session"
fi
if [ -d "$ROOT_DIR/scripts/ankora-lightdm" ]; then
    mkdir -p "$STAGE_ROOT/usr/share/ankora/lightdm"
    install -m 0644 "$ROOT_DIR/scripts/ankora-lightdm/50-ankora.conf" "$STAGE_ROOT/usr/share/ankora/lightdm/50-ankora.conf"
    install -m 0644 "$ROOT_DIR/scripts/ankora-lightdm/settings.ini" "$STAGE_ROOT/usr/share/ankora/lightdm/settings.ini"
    install -m 0644 "$ROOT_DIR/scripts/ankora-lightdm/gtk.css" "$STAGE_ROOT/usr/share/ankora/lightdm/gtk.css"
fi
if [ -f "$ROOT_DIR/scripts/ankora-kde/ankora-plasma-wayland" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ankora-kde/ankora-plasma-wayland" "$STAGE_ROOT/usr/local/bin/ankora-plasma-wayland"
fi
if [ -f "$ROOT_DIR/scripts/ankora-kde/ankora-plasma-x11" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ankora-kde/ankora-plasma-x11" "$STAGE_ROOT/usr/local/bin/ankora-plasma-x11"
fi
if [ -f "$ROOT_DIR/scripts/99-ankora-fonts.conf" ]; then
    install -m 0644 "$ROOT_DIR/scripts/99-ankora-fonts.conf" "$STAGE_ROOT/etc/fonts/conf.d/99-ankora-fonts.conf"
fi
cat << 'APT_BASEFILES' > "$STAGE_ROOT/etc/apt/apt.conf.d/99-ankora-base-files"
DPkg::Post-Invoke { "if [ -x /usr/local/sbin/ankora-sync-base-files ]; then /usr/local/sbin/ankora-sync-base-files --quiet || true; fi"; };
APT_BASEFILES
chmod 0644 "$STAGE_ROOT/etc/apt/apt.conf.d/99-ankora-base-files"

install -m 0440 "$ROOT_DIR/scripts/ankora-updater-sudoers" "$STAGE_ROOT/etc/sudoers.d/ankora-updater"
install -m 0644 "$ROOT_DIR/scripts/49-ankora-admin.rules" "$STAGE_ROOT/etc/polkit-1/rules.d/49-ankora-admin.rules"
install -m 0644 "$ROOT_DIR/scripts/49-ankora-admin.rules" "$STAGE_ROOT/usr/share/polkit-1/rules.d/49-ankora-admin.rules"
install -m 0644 "$ROOT_DIR/scripts/org.ankora.ayaz.pkg-helper.policy" "$STAGE_ROOT/usr/share/polkit-1/actions/org.ankora.ayaz.pkg-helper.policy"
install -m 0644 "$ROOT_DIR/scripts/99-faz-touch.rules" "$STAGE_ROOT/lib/udev/rules.d/99-faz-touch.rules"
install -m 0644 "$ROOT_DIR/scripts/90-ankora-backlight.rules" "$STAGE_ROOT/lib/udev/rules.d/90-ankora-backlight.rules"
install -m 0644 "$ROOT_DIR/scripts/99-faz-touch.conf" "$STAGE_ROOT/usr/share/X11/xorg.conf.d/99-faz-touch.conf"
install -m 0644 "$ROOT_DIR/scripts/eta-touchdrv.desktop" "$STAGE_ROOT/usr/share/applications/eta-touchdrv.desktop"
install -m 0755 "$ROOT_DIR/scripts/xinitrc" "$STAGE_ROOT/etc/skel/.xinitrc"

cp -r "$ROOT_DIR/src/"* "$STAGE_ROOT/usr/share/ayaz/"
install -m 0644 "$ROOT_DIR/scripts/openbox-rc.xml" "$STAGE_ROOT/usr/share/ayaz/openbox-rc.xml"
install -m 0644 "$ROOT_DIR/scripts/openbox-rc.xml" "$STAGE_ROOT/etc/skel/.config/openbox/rc.xml"
if [ -d "$ROOT_DIR/scripts/ankora-openbox" ]; then
    for _ob_theme in Ankora-Dark Ankora-Light; do
        if [ -d "$ROOT_DIR/scripts/ankora-openbox/${_ob_theme}/openbox-3" ]; then
            mkdir -p "$STAGE_ROOT/usr/share/themes/${_ob_theme}/openbox-3"
            cp -rf "$ROOT_DIR/scripts/ankora-openbox/${_ob_theme}/openbox-3/"* \
                "$STAGE_ROOT/usr/share/themes/${_ob_theme}/openbox-3/"
            chmod -R a+rX "$STAGE_ROOT/usr/share/themes/${_ob_theme}"
        fi
    done
    unset _ob_theme
fi
install -m 0644 "$ROOT_DIR/scripts/grub-theme-ankora/theme.txt" "$STAGE_ROOT/usr/share/ayaz/grub-theme-ankora/theme.txt"
if [ -f "$ROOT_DIR/scripts/grub-theme-ankora/bg.png.b64" ]; then
    base64 -d "$ROOT_DIR/scripts/grub-theme-ankora/bg.png.b64" > "$STAGE_ROOT/usr/share/ayaz/grub-theme-ankora/bg.png"
    chmod 0644 "$STAGE_ROOT/usr/share/ayaz/grub-theme-ankora/bg.png"
elif [ -f "$ROOT_DIR/scripts/grub-theme-ankora/bg.png" ]; then
    install -m 0644 "$ROOT_DIR/scripts/grub-theme-ankora/bg.png" "$STAGE_ROOT/usr/share/ayaz/grub-theme-ankora/bg.png"
fi
install -m 0644 "$ROOT_DIR/scripts/ankora-grub-default" "$STAGE_ROOT/usr/share/ayaz/ankora-grub-default"
install -m 0644 "$ROOT_DIR/scripts/plymouth-theme-ankora/ankora.plymouth" "$STAGE_ROOT/usr/share/ayaz/plymouth-theme-ankora/ankora.plymouth"
install -m 0644 "$ROOT_DIR/scripts/plymouth-theme-ankora/ankora.script" "$STAGE_ROOT/usr/share/ayaz/plymouth-theme-ankora/ankora.script"
for _ply_asset in logo-white.png wordmark.png; do
    if [ -f "$ROOT_DIR/scripts/plymouth-theme-ankora/${_ply_asset}.b64" ]; then
        if base64 -d "$ROOT_DIR/scripts/plymouth-theme-ankora/${_ply_asset}.b64" > "$STAGE_ROOT/usr/share/ayaz/plymouth-theme-ankora/${_ply_asset}" \
           && [ -s "$STAGE_ROOT/usr/share/ayaz/plymouth-theme-ankora/${_ply_asset}" ]; then
            chmod 0644 "$STAGE_ROOT/usr/share/ayaz/plymouth-theme-ankora/${_ply_asset}"
        else
            rm -f "$STAGE_ROOT/usr/share/ayaz/plymouth-theme-ankora/${_ply_asset}"
            echo "[HATA] Plymouth varlığı çözümlenemedi: ${_ply_asset}.b64" >&2
            exit 1
        fi
    elif [ -f "$ROOT_DIR/scripts/plymouth-theme-ankora/${_ply_asset}" ]; then
        install -m 0644 "$ROOT_DIR/scripts/plymouth-theme-ankora/${_ply_asset}" "$STAGE_ROOT/usr/share/ayaz/plymouth-theme-ankora/${_ply_asset}"
    fi
done
unset _ply_asset

install -m 0644 "$ROOT_DIR/scripts/ayaz.desktop" "$STAGE_ROOT/usr/share/applications/ayaz.desktop"
install -m 0644 "$ROOT_DIR/scripts/ayaz-session.desktop" "$STAGE_ROOT/usr/share/xsessions/ayaz.desktop"
if [ -f "$ROOT_DIR/scripts/ayaz-wayland.desktop" ]; then
    install -m 0644 "$ROOT_DIR/scripts/ayaz-wayland.desktop" "$STAGE_ROOT/usr/share/wayland-sessions/ayaz-wayland.desktop"
fi
if [ -f "$ROOT_DIR/assets/logo.png" ]; then
    install -m 0644 "$ROOT_DIR/assets/logo.png" "$STAGE_ROOT/usr/share/icons/hicolor/512x512/apps/ayaz-de.png"
    install -m 0644 "$ROOT_DIR/assets/logo.png" "$STAGE_ROOT/usr/share/pixmaps/ankora.png"
fi
if [ -f "$ROOT_DIR/assets/ankora-ai.svg" ]; then
    install -m 0644 "$ROOT_DIR/assets/ankora-ai.svg" "$STAGE_ROOT/usr/share/icons/hicolor/scalable/apps/ankora-ai.svg"
    install -m 0644 "$ROOT_DIR/assets/ankora-ai.svg" "$STAGE_ROOT/usr/share/pixmaps/ankora-ai.svg"
fi
if [ -f "$ROOT_DIR/src/icons/linux/taskmgr.svg" ]; then
    install -m 0644 "$ROOT_DIR/src/icons/linux/taskmgr.svg" "$STAGE_ROOT/usr/share/icons/hicolor/scalable/apps/ankora-taskmgr.svg"
    install -m 0644 "$ROOT_DIR/src/icons/linux/taskmgr.svg" "$STAGE_ROOT/usr/share/pixmaps/ankora-taskmgr.svg"
fi

# Bağımsız Ankora uygulama kısayolları (Xfce & KDE menüleri için; Ayaz içinde gizli)
write_app_desktop() {
    local id="$1" name="$2" comment="$3" cats="$4" icon="$5" name_en="${6:-$2}" comment_en="${7:-$3}"
    cat > "$STAGE_ROOT/usr/share/applications/ankora-${id}.desktop" <<EOF
[Desktop Entry]
Name=${name}
Name[tr]=${name}
Name[en]=${name_en}
Comment=${comment}
Comment[tr]=${comment}
Comment[en]=${comment_en}
Exec=/usr/bin/ayaz-de --app=${id}
TryExec=/usr/bin/ayaz-de
Icon=${icon}
Terminal=false
Type=Application
Categories=${cats}
NotShowIn=Ayaz;
StartupWMClass=ayaz-de
EOF
    chmod 0644 "$STAGE_ROOT/usr/share/applications/ankora-${id}.desktop"
}
write_app_desktop "store" "Ankora Yazılım Merkezi" "APT ve Flathub uygulama mağazası" "System;PackageManager;" "ayaz-de" "Ankora Software Center" "APT and Flathub application store"
write_app_desktop "webapp-store" "Ankora Web Mağazası" "Web sitelerini ayrı uygulama penceresine dönüştür" "Network;Utility;" "ayaz-de" "Ankora Web App Store" "Turn websites into standalone desktop apps"
write_app_desktop "gaming-hub" "Oyun & Windows Merkezi" "Steam Proton, Heroic, Lutris, Bottles ve Wine profilleri" "Game;Utility;" "ayaz-de" "Gaming & Windows Hub" "Steam Proton, Heroic, Lutris, Bottles and Wine profiles"
write_app_desktop "phone-connect" "Telefon Bağlantısı (KDE Connect)" "Android ve iOS ile kablosuz eşleştirme" "Network;Utility;" "ayaz-de" "Phone Connect (KDE Connect)" "Wireless pairing with Android and iOS"
write_app_desktop "updater" "Ankora Güncelleyici" "Sistem ve masaüstü güncellemeleri" "System;" "ayaz-de" "Ankora Updater" "System and desktop updates"
write_app_desktop "welcome" "Ankora Karşılayıcı" "İlk kurulum ve masaüstü rehberi" "System;Utility;" "ayaz-de" "Ankora Welcome" "First-run setup and desktop guide"
write_app_desktop "flasher" "Ankora USB Yazdırıcı" "ISO kalıplarını USB belleğe yaz" "System;Utility;" "ayaz-de" "Ankora USB Flasher" "Write ISO images to USB drives"
write_app_desktop "taskmgr" "Ankora Görev Yöneticisi" "RAM, CPU, disk ve çalışan işlemleri izle" "System;Monitor;" "ankora-taskmgr" "Ankora Task Manager" "Monitor RAM, CPU, disk and running processes"
write_app_desktop "settings" "Ankora Ayarlar" "Ankora sistem, görünüm, donanım ve güç ayarları" "Settings;System;" "ayaz-de" "Ankora Settings" "Ankora system, appearance, hardware and power settings"
write_app_desktop "ai" "Ankora AI Asistan" "Yapay zeka asistanı ve sistem yardımcısı" "Utility;Network;" "ankora-ai" "Ankora AI Assistant" "Local AI assistant and system helper"

# Xfce ve KDE'de kurulum aracı Calamares'e yönlenir; Calamares yoksa Ayaz kurulumu yedek çalışır
cat > "$STAGE_ROOT/usr/share/applications/ankora-installer.desktop" <<'EOF'
[Desktop Entry]
Name=Ankora Linux Kurulumu
Name[tr]=Ankora Linux Kurulumu
Name[en]=Install Ankora Linux
Comment=Ankora Linux sistemini diske kur
Comment[tr]=Ankora Linux sistemini diske kur
Comment[en]=Install Ankora Linux to your disk
Exec=/usr/local/bin/ankora-calamares-launch
TryExec=/usr/bin/ayaz-de
Icon=ayaz-de
Terminal=false
Type=Application
Categories=System;
NotShowIn=Ayaz;
StartupWMClass=calamares
EOF
chmod 0644 "$STAGE_ROOT/usr/share/applications/ankora-installer.desktop"

# İlk oturumda otomatik Ankora Karşılayıcı (Xfce ve KDE; AyazDE içinde yerleşik açılır)
# KDE ilk açılış düzeni oturmadan çakışmaması için 3 sn bekler ve Wayland'da kararlı X11 köprüsü kullanır
cat > "$STAGE_ROOT/etc/xdg/autostart/ankora-welcome.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Ankora Karşılayıcı
Name[tr]=Ankora Karşılayıcı
Name[en]=Ankora Welcome
Comment=Ankora Linux ilk kurulum ve masaüstü rehberi
Comment[tr]=Ankora Linux ilk kurulum ve masaüstü rehberi
Comment[en]=Ankora Linux first-run setup and desktop guide
Exec=/bin/sh -c '[ -f "$HOME/.config/ankora-welcome.done" ] && exit 0; case "${XDG_CURRENT_DESKTOP:-}" in *KDE*) sleep 3 ;; esac; exec env GDK_BACKEND=x11 /usr/bin/ayaz-de --app=welcome'
TryExec=/usr/bin/ayaz-de
Icon=ayaz-de
Terminal=false
NotShowIn=Ayaz;
X-GNOME-Autostart-enabled=true
X-KDE-autostart-after=panel
EOF
chmod 0644 "$STAGE_ROOT/etc/xdg/autostart/ankora-welcome.desktop"

cat > "$STAGE_ROOT/usr/share/applications/ankora-ai-bubble.desktop" <<'EOF'
[Desktop Entry]
Name=Ankora AI Konuşma Balonu
Comment=Görev çubuğundan hızlı Ankora AI sohbet balonunu aç veya kapat
Exec=/usr/local/bin/ankora-ai-toggle
TryExec=/usr/bin/ayaz-de
Icon=ankora-ai
Terminal=false
Type=Application
Categories=Utility;Network;
NotShowIn=Ayaz;
NoDisplay=true
StartupNotify=false
StartupWMClass=ayaz-de
EOF
chmod 0644 "$STAGE_ROOT/usr/share/applications/ankora-ai-bubble.desktop"

cat > "$STAGE_ROOT/usr/share/applications/ankora-deb-installer.desktop" <<'EOF'
[Desktop Entry]
Name=Ankora Paket Kurucu (.deb)
Comment=Yerel Debian (.deb) paketlerini güvenli şekilde kur
Exec=/usr/local/bin/ankora-deb-installer %f
TryExec=/usr/local/bin/ankora-deb-installer
Icon=ayaz-de
Terminal=false
Type=Application
Categories=System;PackageManager;
MimeType=application/vnd.debian.binary-package;application/x-deb;
NoDisplay=true
EOF
cat > "$STAGE_ROOT/usr/share/applications/ankora-exe-advisor.desktop" <<'EOF'
[Desktop Entry]
Name=Ankora Windows Geçiş Rehberi
Comment=Windows kurulum dosyaları için güvenli yerel Linux alternatifi önerir
Exec=/usr/local/bin/ankora-exe-advisor %f
TryExec=/usr/local/bin/ankora-exe-advisor
Icon=ayaz-de
Terminal=false
Type=Application
Categories=Utility;
MimeType=application/x-ms-dos-executable;application/x-msdownload;application/x-msi;
NoDisplay=true
EOF
chmod 0644 "$STAGE_ROOT/usr/share/applications/ankora-deb-installer.desktop" \
    "$STAGE_ROOT/usr/share/applications/ankora-exe-advisor.desktop"

if [ -f "$ROOT_DIR/scripts/ankora-base-files.sh" ]; then
    sh "$ROOT_DIR/scripts/ankora-base-files.sh" --root "$STAGE_ROOT" --version "$VERSION" --quiet
    rm -f "$STAGE_ROOT/etc/os-release" "$STAGE_ROOT/usr/lib/os-release" \
          "$STAGE_ROOT/etc/lsb-release" "$STAGE_ROOT/etc/issue" "$STAGE_ROOT/etc/issue.net"
else
    printf '%s\n' "$VERSION" > "$STAGE_ROOT/etc/ankora/version"
    chmod 0644 "$STAGE_ROOT/etc/ankora/version"
fi

# CRLF temizliği (yalnızca metin/betik dosyaları, ikili/symlink hariç)
for txtf in \
    "$STAGE_ROOT/usr/bin/ayaz-session" \
    "$STAGE_ROOT/usr/bin/ayaz-wayland-session" \
    "$STAGE_ROOT/usr/bin/ayaz-ctl" \
    "$STAGE_ROOT/usr/bin/eta-touchdrv" \
    "$STAGE_ROOT/usr/local/sbin/ankora-boot-health" \
    "$STAGE_ROOT/usr/local/bin/ayaz-update-helper" \
    "$STAGE_ROOT/usr/local/bin/ayaz-pkg-helper" \
    "$STAGE_ROOT/usr/local/bin/ankora-doctor" \
    "$STAGE_ROOT/usr/local/bin/ankora-ollama-install" \
    "$STAGE_ROOT/usr/local/bin/ankora-export-xfce" \
    "$STAGE_ROOT/usr/local/bin/ankora-export-kde" \
    "$STAGE_ROOT/usr/local/bin/ankora-ai-toggle" \
    "$STAGE_ROOT/usr/local/bin/ankora-calamares-launch" \
    "$STAGE_ROOT/usr/local/bin/ankora-audio-start" \
    "$STAGE_ROOT/usr/local/bin/ankora-deb-installer" \
    "$STAGE_ROOT/usr/local/bin/ankora-exe-advisor" \
    "$STAGE_ROOT/usr/local/bin/ankora-win-runner" \
    "$STAGE_ROOT/usr/local/sbin/ankora-ensure-default-session" \
    "$STAGE_ROOT/usr/local/sbin/ankora-pre-upgrade-snap" \
    "$STAGE_ROOT/usr/share/ayaz/picom.conf" \
    "$STAGE_ROOT/usr/local/bin/ankora-plasma-wayland" \
    "$STAGE_ROOT/usr/local/bin/ankora-plasma-x11" \
    "$STAGE_ROOT/usr/local/sbin/ankora-sync-base-files" \
    "$STAGE_ROOT/etc/sudoers.d/ankora-updater" \
    "$STAGE_ROOT/etc/polkit-1/rules.d/49-ankora-admin.rules" \
    "$STAGE_ROOT/usr/share/polkit-1/rules.d/49-ankora-admin.rules" \
    "$STAGE_ROOT/usr/share/polkit-1/actions/org.ankora.ayaz.pkg-helper.policy" \
    "$STAGE_ROOT/lib/udev/rules.d/99-faz-touch.rules" \
    "$STAGE_ROOT/lib/udev/rules.d/90-ankora-backlight.rules" \
    "$STAGE_ROOT/usr/share/X11/xorg.conf.d/99-faz-touch.conf" \
    "$STAGE_ROOT/etc/skel/.xinitrc" \
    "$STAGE_ROOT/usr/share/applications/ayaz.desktop" \
    "$STAGE_ROOT/usr/share/xsessions/ayaz.desktop" \
    "$STAGE_ROOT/usr/share/wayland-sessions/ayaz-wayland.desktop"; do
    if [ -f "$txtf" ] && [ ! -L "$txtf" ]; then
        sed -i 's/\r$//' "$txtf"
    fi
done

INSTALLED_SIZE=$(du -sk "$STAGE_ROOT/usr" "$STAGE_ROOT/etc" | awk '{s+=$1} END{print s+0}')

cat > "$STAGE_ROOT/DEBIAN/control" <<EOF
Package: ayaz-de
Version: ${VERSION}
Architecture: amd64
Maintainer: Ankora Linux Project <security@ankora.org>
Installed-Size: ${INSTALLED_SIZE}
Section: x11
Priority: optional
Depends: libwebkit2gtk-4.1-0 | libwebkit2gtk-4.0-37, libgtk-3-0, libayatana-appindicator3-1 | libappindicator3-1, bubblewrap, xdg-dbus-proxy, openbox, wmctrl, xdotool, x11-xserver-utils, libnss3-tools, plymouth
Recommends: pkexec, lxpolkit | policykit-1-gnome, scrot, xclip, libnotify-bin, flatpak, playerctl
Provides: ayaz
Description: Ayaz Minimalist Kiosk Desktop Environment for Ankora Linux
 Ankora Linux (Debian 13 Trixie, systemd) için Tauri 2 ve WebKitGTK 4.1
 tabanlı masaüstü kabuğu, oturum yöneticisi ve sistem yardımcıları.
EOF

cat > "$STAGE_ROOT/DEBIAN/postinst" <<'POSTINST'
#!/bin/sh
set -e
chmod 0440 /etc/sudoers.d/ankora-updater 2>/dev/null || true
chmod 0755 /etc/polkit-1 /etc/polkit-1/rules.d /usr/share/polkit-1 /usr/share/polkit-1/rules.d 2>/dev/null || true
chmod 0644 /etc/polkit-1/rules.d/49-ankora-admin.rules /usr/share/polkit-1/rules.d/49-ankora-admin.rules /usr/share/polkit-1/actions/org.ankora.ayaz.pkg-helper.policy 2>/dev/null || true
chmod 0755 /usr/bin/ayaz-de /usr/bin/ayaz-session /usr/bin/ayaz-wayland-session /usr/bin/ayaz-ctl /usr/bin/eta-touchdrv \
    /usr/local/bin/ayaz-update-helper /usr/local/bin/ayaz-pkg-helper \
    /usr/local/bin/ankora-doctor /usr/local/bin/ankora-ollama-install \
    /usr/local/bin/ankora-export-xfce /usr/local/bin/ankora-export-kde \
    /usr/local/bin/ankora-ai-toggle /usr/local/bin/ankora-calamares-launch /usr/local/bin/ankora-audio-start \
    /usr/local/bin/ankora-deb-installer /usr/local/bin/ankora-exe-advisor \
    /usr/local/bin/ankora-win-runner /usr/local/sbin/ankora-ensure-default-session \
    /usr/local/bin/ankora-plasma-wayland \
    /usr/local/bin/ankora-plasma-x11 /usr/local/sbin/ankora-sync-base-files \
    /usr/local/sbin/ankora-boot-health /usr/local/sbin/ankora-pre-upgrade-snap \
    /usr/local/bin/ankora-power-profile /usr/local/sbin/ankora-offline-update 2>/dev/null || true

# Merkezi base-files sürüm/kimlik dosyalarını kurulan ayaz-de sürümüyle tek kaynaktan eşitle
# (dpkg /etc/ankora/base-files conffile'ını eski sürümde tutmuş olsa bile yeni sürüm yazılır)
_NEW_AYAZ_VER="$(dpkg-query -W -f='${Version}\n' ayaz-de 2>/dev/null | head -n 1 | sed 's/^[^:]*://;s/[-+].*$//' || true)"
if [ -x /usr/local/sbin/ankora-sync-base-files ]; then
    if [ -n "$_NEW_AYAZ_VER" ]; then
        /usr/local/sbin/ankora-sync-base-files --version "$_NEW_AYAZ_VER" --quiet || true
    else
        /usr/local/sbin/ankora-sync-base-files --quiet || true
    fi
fi
unset _NEW_AYAZ_VER

# Kurulu sistemde paket güncellemesi sonrası 'Sistemi Kur' kısayolu yeniden görünmesin.
# ISO derleme chroot ortamında (ANKORA_ISO_BUILD=1 veya ischroot) canlı Calamares kısayolları korunur.
if [ "${ANKORA_ISO_BUILD:-0}" != "1" ] && ! ischroot 2>/dev/null; then
    if [ -f /etc/ankora/installed ] || ( [ ! -d /run/live/medium ] && [ ! -d /lib/live/mount/medium ] && [ ! -f /run/live/rootfs/filesystem.squashfs ] && ! grep -qw 'boot=live' /proc/cmdline 2>/dev/null ); then
        rm -f /usr/share/applications/ankora-installer.desktop \
              /usr/share/applications/ankora-install.desktop \
              /usr/share/applications/calamares.desktop \
              /home/*/Masaüstü/ankora-install.desktop \
              /home/*/Desktop/ankora-install.desktop 2>/dev/null || true
    fi
fi

# KDE Plasma Wayland/X11 oturum girdilerini Ankora sarmalayıcılarına bağla
if [ -x /usr/bin/kwin_wayland ] && [ -x /usr/bin/startplasma-wayland ] && [ -x /usr/local/bin/ankora-plasma-wayland ]; then
    for _kw in /usr/share/wayland-sessions/plasma*.desktop; do
        [ -f "$_kw" ] || continue
        sed -i -E 's|^Exec=.*|Exec=/usr/local/bin/ankora-plasma-wayland|' "$_kw" 2>/dev/null || true
    done
fi
if [ -x /usr/bin/startplasma-x11 ] && [ -x /usr/local/bin/ankora-plasma-x11 ]; then
    for _kx in /usr/share/xsessions/plasmax11.desktop /usr/share/xsessions/plasma.desktop; do
        [ -f "$_kx" ] || continue
        sed -i -E 's|^Exec=.*|Exec=/usr/local/bin/ankora-plasma-x11|' "$_kx" 2>/dev/null || true
    done
fi

# Kurulu masaüstü kullanıcılarının .xinitrc dosyasını güncel /usr/bin/ayaz-de oturumuna geçir
if [ -f /etc/skel/.xinitrc ]; then
    for uhome in /home/*; do
        [ -d "$uhome" ] || continue
        ux="$uhome/.xinitrc"
        if [ -f "$ux" ] && grep -qE "AYAZ_BIN|ayaz" "$ux" 2>/dev/null; then
            owner=$(stat -c '%u:%g' "$uhome" 2>/dev/null || true)
            cp -f /etc/skel/.xinitrc "$ux"
            chmod 0755 "$ux"
            [ -n "$owner" ] && chown "$owner" "$ux" 2>/dev/null || true
        fi
    done
fi
for pf in /etc/skel/.profile /home/*/.profile; do
    [ -f "$pf" ] || continue
    if grep -qE 'exec startx[[:space:]]*>[[:space:]]*~/\.xsession-errors' "$pf" 2>/dev/null; then
        sed -i -E 's|exec startx[[:space:]]*>[[:space:]]*~/\.xsession-errors|exec startx -- "vt${XDG_VTNR:-1}" > ~/.xsession-errors|g' "$pf"
    fi
done

if [ -d /etc/lightdm/lightdm.conf.d ] && [ -f /usr/share/xsessions/ayaz.desktop ]; then
    cat << 'LDM_AYAZ' > /etc/lightdm/lightdm.conf.d/99-ankora-session.conf
[Seat:*]
greeter-session=lightdm-gtk-greeter
user-session=ayaz
LDM_AYAZ
    chmod 0644 /etc/lightdm/lightdm.conf.d/99-ankora-session.conf 2>/dev/null || true
fi

if [ -x /usr/local/sbin/ankora-ensure-default-session ]; then
    /usr/local/sbin/ankora-ensure-default-session || true
fi

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f /usr/share/icons/hicolor 2>/dev/null || true
fi
exit 0
POSTINST
chmod 0755 "$STAGE_ROOT/DEBIAN/postinst"

mkdir -p dist
OUT_VERSIONED="dist/ayaz-de_${VERSION}_amd64.deb"
OUT_LATEST="dist/ayaz-de-latest-amd64.deb"

echo "[4/5] Debian paketi inşa ediliyor: $OUT_LATEST"
dpkg-deb --build --root-owner-group "$STAGE_ROOT" "$OUT_VERSIONED"
cp -f "$OUT_VERSIONED" "$OUT_LATEST"

echo "[5/5] SHA-256 sağlama toplamları ve varsa GPG imzaları üretiliyor..."
(
    cd dist
    sha256sum "ayaz-de-latest-amd64.deb" > "ayaz-de-latest-amd64.deb.sha256"
    sha256sum "ayaz-de_${VERSION}_amd64.deb" "ayaz-de-latest-amd64.deb" > "SHA256SUMS"
)

if command -v gpg >/dev/null 2>&1; then
    if [ -n "${ANKORA_GPG_PRIVATE_KEY:-}" ]; then
        GNUPG_TMP=$(mktemp -d /tmp/ankora-gpg.XXXXXX)
        trap 'rm -rf "$STAGE_ROOT" "$GNUPG_TMP"' EXIT
        chmod 0700 "$GNUPG_TMP"
        printf '%s\n' "$ANKORA_GPG_PRIVATE_KEY" | gpg --homedir "$GNUPG_TMP" --batch --import 2>/dev/null || true
        KEY_ARG=()
        if [ -n "${ANKORA_GPG_KEY_ID:-}" ]; then
            KEY_ARG=(-u "$ANKORA_GPG_KEY_ID")
        fi
        PASSPHRASE_ARGS=(--pinentry-mode loopback --passphrase "${ANKORA_GPG_PASSPHRASE:-}")
        gpg --homedir "$GNUPG_TMP" --batch --yes "${PASSPHRASE_ARGS[@]}" "${KEY_ARG[@]}" \
            --armor --detach-sign -o dist/SHA256SUMS.asc dist/SHA256SUMS
        gpg --homedir "$GNUPG_TMP" --batch --yes "${PASSPHRASE_ARGS[@]}" "${KEY_ARG[@]}" \
            --armor --detach-sign -o dist/ayaz-de-latest-amd64.deb.asc dist/ayaz-de-latest-amd64.deb
        gpg --homedir "$GNUPG_TMP" --armor --export > dist/ankora-release-key.asc || true
        echo "[GPG] dist/SHA256SUMS.asc ve dist/ayaz-de-latest-amd64.deb.asc imzalandı."
    elif [ -n "${ANKORA_GPG_KEY_ID:-}" ]; then
        gpg --batch --yes -u "$ANKORA_GPG_KEY_ID" --armor --detach-sign -o dist/SHA256SUMS.asc dist/SHA256SUMS
        gpg --batch --yes -u "$ANKORA_GPG_KEY_ID" --armor --detach-sign -o dist/ayaz-de-latest-amd64.deb.asc dist/ayaz-de-latest-amd64.deb
        echo "[GPG] Yerel anahtar ($ANKORA_GPG_KEY_ID) ile imzalandı."
    else
        echo "[BİLGİ] ANKORA_GPG_PRIVATE_KEY tanımlı değil; .asc GPG imzası yerel derlemede atlandı."
    fi
fi

ls -lh "$OUT_LATEST" "$OUT_VERSIONED"
dpkg-deb -f "$OUT_LATEST" Package Version Depends || true
echo "Tebrikler! Tam Ayaz DE paketi (v${VERSION}) hazır: $OUT_LATEST (+ .sha256, SHA256SUMS)"
