#!/bin/bash
# ==============================================================================
# Ankora Linux — KDE Plasma 6 Özelleştirmelerini Eksiksiz Dışa Aktarma Aracı
# Panel, dock, widget/Plasmoid ayarları, KWin efekt/betikleri, renk şeması,
# ikon & imleçler, Aurorae/Plasma/GTK/Kvantum temaları, fontlar, autostart,
# duvar kağıtları, masaüstü kısayolları ve paket farklarını .tar.gz yapar.
# ==============================================================================
set -euo pipefail
shopt -s dotglob nullglob

OUT_NAME="ankora-kde-ayarlar.tar.gz"
DESK_DIR="$HOME/Masaüstü"
[ -d "$DESK_DIR" ] || DESK_DIR="$HOME/Desktop"
mkdir -p "$DESK_DIR"
OUT_PATH="$DESK_DIR/$OUT_NAME"

sync
sleep 0.5

STAGE=$(mktemp -d /tmp/ankora-kde-export.XXXXXX)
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

# 1. Tüm KDE / Plasma / KWin / Widget / Görünüm yapılandırma dosyalarını geniş desenle kopyala
for cf in "$HOME/.config/"*rc \
          "$HOME/.config/"kde* \
          "$HOME/.config/"kwin* \
          "$HOME/.config/"plasma* \
          "$HOME/.config/"kc* \
          "$HOME/.config/"kglobal* \
          "$HOME/.config/"khot* \
          "$HOME/.config/"latte* \
          "$HOME/.config/"breeze* \
          "$HOME/.config/"dolphin* \
          "$HOME/.config/"konsole* \
          "$HOME/.config/"gtk* \
          "$HOME/.config/Trolltech.conf" \
          "$HOME/.config/mimeapps.list"; do
    [ -f "$cf" ] || continue
    cp -a "$cf" "$SKEL/.config/" 2>/dev/null || true
done
[ -f "$HOME/.gtkrc-2.0" ] && cp -a "$HOME/.gtkrc-2.0" "$SKEL/.gtkrc-2.0"

# Yapılandırma klasörleri
for cdir in gtk-3.0 gtk-4.0 Kvantum qt5ct qt6ct kdedefaults fontconfig autostart menus latte; do
    copy_dir_exact "$HOME/.config/$cdir" "$SKEL/.config/$cdir"
done
for cpat in "$HOME/.config/plasma"* "$HOME/.config/kwin"*; do
    if [ -d "$cpat" ]; then
        copy_dir_exact "$cpat" "$SKEL/.config/$(basename "$cpat")"
    fi
done

# 2. Plasmoid'ler, Global Temalar, Aurorae, KWin betikleri, KDE Store verileri ve ek uygulamalar
for ldir in plasma color-schemes aurorae kwin konsole ksplash knewstuff3 applications sddm plasma-systemmonitor kate yakuake latte; do
    copy_dir_exact "$HOME/.local/share/$ldir" "$SKEL/.local/share/$ldir"
done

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

# dconf yedeği (varsa GTK uygulamaları / dock ayarları için)
if command -v dconf >/dev/null 2>&1; then
    dconf dump / > "$STAGE/dconf-dump.ini" 2>/dev/null || true
fi

# 3. Tüm ikonlar, imleçler, temalar, fontlar ve duvar kağıtları
copy_dir_exact "$HOME/.icons" "$SYS_ICONS"
copy_dir_exact "$HOME/.local/share/icons" "$SYS_ICONS"
copy_dir_exact "$HOME/.themes" "$SYS_THEMES"
copy_dir_exact "$HOME/.local/share/themes" "$SYS_THEMES"
copy_dir_exact "$HOME/.fonts" "$SYS_FONTS"
copy_dir_exact "$HOME/.local/share/fonts" "$SYS_FONTS"
copy_dir_exact "$HOME/.local/share/wallpapers" "$SYS_BG"

# Kullanıcıya özel duvar kağıdı yollarını evrensel /usr/share/backgrounds/ankora altına taşı
for cfg_check in "$SKEL/.config/plasma-org.kde.plasma.desktop-appletsrc" "$SKEL/.config/kscreenlockerrc"; do
    [ -f "$cfg_check" ] || continue
    while IFS= read -r wp; do
        [ -n "$wp" ] && [ -f "$wp" ] || continue
        case "$wp" in
            /usr/share/*) ;;
            *)
                bn="$(basename "$wp")"
                cp -f "$wp" "$SYS_BG/$bn"
                sed -i "s|$wp|/usr/share/backgrounds/ankora/$bn|g" "$cfg_check"
                ;;
        esac
    done < <(grep -oE '/[^[:space:]]+\.(png|jpg|jpeg|webp|svg)' "$cfg_check" 2>/dev/null | sort -u || true)
done

# 4. Makineye özel çözünürlük/ekran/oturum/şifre çöplerini temizle
if [ -f "$SKEL/.config/plasmashellrc" ]; then
    sed -i -E '/^\[ScreenConnectors\]/,/^\[/{/^\[/!d}' "$SKEL/.config/plasmashellrc" 2>/dev/null || true
fi
rm -rf "$SKEL/.config/kscreen" \
       "$SKEL/.local/share/kscreen" \
       "$SKEL/.config/session" \
       "$SKEL/.config/kwinoutputconfig.json" \
       "$SKEL/.config/kwallet"* \
       "$SKEL/.config/baloo"* \
       "$SKEL/.config/akonadi"* \
       "$SKEL/.config/klipper"* \
       "$SKEL/.config/cache" \
       "$SKEL/.config/"*.lock 2>/dev/null || true
rm -f "$SKEL/.config/autostart/Xfce-Ayarlarini-Kaydet.desktop" "$SKEL/.config/autostart/KDE-Ayarlarini-Kaydet.desktop" 2>/dev/null || true

# /home/<user> referanslarını $HOME ile değiştir
find "$SKEL" -type f -exec sed -i "s|$HOME|\$HOME|g" {} + 2>/dev/null || true
if [ -f "$STAGE/dconf-dump.ini" ]; then
    sed -i "s|$HOME|\$HOME|g" "$STAGE/dconf-dump.ini" 2>/dev/null || true
fi

# 5. Sonradan kurulan ekstra APT ve Flatpak paket farklarını kaydet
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
    notify-send -a "Ankora Atölye" "KDE Ayarları Eksiksiz Kaydedildi" "$OUT_PATH" || true
fi
echo "[OK] KDE tam özelleştirme paketi hazır: $OUT_PATH"
