#!/bin/bash
# ==============================================================================
# Ankora Linux — Xfce Masaüstü Özelleştirmelerini Eksiksiz Dışa Aktarma Aracı
# Panel eklentileri, widget'lar, Plank dock (dconf dahil), GTK/Kvantum/Qt
# temaları, ikon & imleç setleri, fontlar, autostart, duvar kağıtları,
# masaüstü kısayolları ve ekstra kurulan paketleri tek .tar.gz olarak toplar.
# ==============================================================================
set -euo pipefail
shopt -s dotglob nullglob

OUT_NAME="ankora-xfce-ayarlar.tar.gz"
DESK_DIR="$HOME/Masaüstü"
[ -d "$DESK_DIR" ] || DESK_DIR="$HOME/Desktop"
mkdir -p "$DESK_DIR"
OUT_PATH="$DESK_DIR/$OUT_NAME"

# Canlı xfconfd ayarlarını diske zorla yaz
if command -v xfconf-query >/dev/null 2>&1; then
    xfconf-query -c xfce4-panel -p /panels -l >/dev/null 2>&1 || true
    xfconf-query -c xfce4-desktop -l >/dev/null 2>&1 || true
fi
sync
sleep 0.5

STAGE=$(mktemp -d /tmp/ankora-xfce-export.XXXXXX)
trap 'rm -rf "$STAGE"' EXIT

SKEL="$STAGE/skel"
SYS_BG="$STAGE/system-backgrounds"
SYS_ICONS="$STAGE/system-icons"
SYS_THEMES="$STAGE/system-themes"
SYS_FONTS="$STAGE/system-fonts"
mkdir -p "$SKEL/.config" "$SKEL/.local/share" "$SKEL/Masaüstü" "$SYS_BG" "$SYS_ICONS" "$SYS_THEMES" "$SYS_FONTS"

copy_dir_exact() {
    local src="$1" dst="$2"
    if [ -d "$src" ]; then
        mkdir -p "$dst"
        cp -a "$src"/* "$dst"/ 2>/dev/null || true
    fi
}

copy_file_exact() {
    local src="$1" dst="$2"
    if [ -f "$src" ]; then
        mkdir -p "$(dirname "$dst")"
        cp -a "$src" "$dst"
    fi
}

# 1. Xfce çekirdek, panel eklentileri, widget, dock ve masaüstü yapılandırmaları
for d in xfce4 gtk-3.0 gtk-4.0 Thunar plank Kvantum qt5ct qt6ct picom conky fontconfig autostart menus dconf; do
    copy_dir_exact "$HOME/.config/$d" "$SKEL/.config/$d"
done
for f in .gtkrc-2.0 .conkyrc .config/picom.conf .config/compton.conf .config/Trolltech.conf .config/mimeapps.list; do
    copy_file_exact "$HOME/$f" "$SKEL/$f"
done

# Kullanıcı kısayolları ve dock/widget verileri
copy_dir_exact "$HOME/.local/share/applications" "$SKEL/.local/share/applications"
copy_dir_exact "$HOME/.local/share/xfce4" "$SKEL/.local/share/xfce4"
copy_dir_exact "$HOME/.local/share/plank" "$SKEL/.local/share/plank"
copy_dir_exact "$HOME/.local/share/conky" "$SKEL/.local/share/conky"

# Masaüstüne eklenen kullanıcı kısayollarını al (kaydet araçları ve tar.gz hariç)
if [ -d "$DESK_DIR" ]; then
    for df in "$DESK_DIR"/*; do
        [ -e "$df" ] || continue
        bn="$(basename "$df")"
        case "$bn" in
            Xfce-Ayarlarini-Kaydet.desktop|KDE-Ayarlarini-Kaydet.desktop|*.tar.gz) continue ;;
        esac
        cp -a "$df" "$SKEL/Masaüstü/" 2>/dev/null || true
    done
fi

# dconf tam dökümü (Plank dock, tema ve XFCE dışı GTK/dock ayarları için)
if command -v dconf >/dev/null 2>&1; then
    dconf dump / > "$STAGE/dconf-dump.ini" 2>/dev/null || true
    dconf dump /net/launchpad/plank/ > "$STAGE/plank-dconf.ini" 2>/dev/null || true
fi

# Ekran çözünürlüğü kilitlerini ve oturum önbelleğini temizle
rm -f "$SKEL/.config/xfce4/desktop/icons.screen"*.rc 2>/dev/null || true
rm -rf "$SKEL/.config/xfce4/xfconf/xfce-perchannel-xml/displays.xml" 2>/dev/null || true
rm -rf "$SKEL/.config/xfce4/logs" "$SKEL/.config/xfce4/cache" 2>/dev/null || true
rm -f "$SKEL/.config/autostart/Xfce-Ayarlarini-Kaydet.desktop" "$SKEL/.config/autostart/KDE-Ayarlarini-Kaydet.desktop" 2>/dev/null || true

# 2. İkonlar, imleçler, temalar, fontlar ve duvar kağıtları (tam içerik)
copy_dir_exact "$HOME/.icons" "$SYS_ICONS"
copy_dir_exact "$HOME/.local/share/icons" "$SYS_ICONS"
copy_dir_exact "$HOME/.themes" "$SYS_THEMES"
copy_dir_exact "$HOME/.local/share/themes" "$SYS_THEMES"
copy_dir_exact "$HOME/.fonts" "$SYS_FONTS"
copy_dir_exact "$HOME/.local/share/fonts" "$SYS_FONTS"
copy_dir_exact "$HOME/.local/share/wallpapers" "$SYS_BG"
copy_dir_exact "$HOME/.local/share/backgrounds" "$SYS_BG"

# Seçili duvar kağıdı yollarını evrensel /usr/share/backgrounds/ankora altına taşı
if [ -f "$SKEL/.config/xfce4/xfconf/xfce-perchannel-xml/xfce4-desktop.xml" ]; then
    while IFS= read -r wp; do
        [ -n "$wp" ] && [ -f "$wp" ] || continue
        case "$wp" in
            /usr/share/*) ;;
            *)
                bn="$(basename "$wp")"
                cp -f "$wp" "$SYS_BG/$bn"
                sed -i "s|$wp|/usr/share/backgrounds/ankora/$bn|g" \
                    "$SKEL/.config/xfce4/xfconf/xfce-perchannel-xml/xfce4-desktop.xml"
                ;;
        esac
    done < <(grep -oE '/[^"<]+\.(png|jpg|jpeg|webp|svg)' "$SKEL/.config/xfce4/xfconf/xfce-perchannel-xml/xfce4-desktop.xml" 2>/dev/null | sort -u || true)
fi

# 3. /home/<user> sabit referanslarını $HOME ile değiştir
find "$SKEL" -type f \( -name '*.xml' -o -name '*.desktop' -o -name '*.rc' -o -name '*.ini' -o -name '*.conf' -o -name '*.css' -o -name '*.dockitem' \) \
    -exec sed -i "s|$HOME|\$HOME|g" {} + 2>/dev/null || true
if [ -f "$STAGE/dconf-dump.ini" ]; then
    sed -i "s|$HOME|\$HOME|g" "$STAGE/dconf-dump.ini" 2>/dev/null || true
fi
if [ -f "$STAGE/plank-dconf.ini" ]; then
    sed -i "s|$HOME|\$HOME|g" "$STAGE/plank-dconf.ini" 2>/dev/null || true
fi

# 4. Sonradan kurulan ekstra APT ve Flatpak paket farklarını kaydet
if [ -f /var/lib/ankora/base-packages.txt ] && command -v dpkg-query >/dev/null 2>&1; then
    dpkg-query -W -f='${Package}\n' | sort -u > "$STAGE/current-packages.txt"
    comm -13 /var/lib/ankora/base-packages.txt "$STAGE/current-packages.txt" > "$STAGE/installed-extra-packages.txt" || true
    rm -f "$STAGE/current-packages.txt"
fi
if command -v flatpak >/dev/null 2>&1; then
    flatpak list --app --columns=application > "$STAGE/installed-extra-flatpaks.txt" 2>/dev/null || true
fi

tar -czf "$OUT_PATH" -C "$STAGE" .

if command -v notify-send >/dev/null 2>&1; then
    notify-send -a "Ankora Atölye" "Xfce Ayarları Eksiksiz Kaydedildi" "$OUT_PATH" || true
fi
echo "[OK] Xfce tam özelleştirme paketi hazır: $OUT_PATH"
