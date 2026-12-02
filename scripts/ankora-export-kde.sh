#!/bin/bash
# ==============================================================================
# Ankora Linux — KDE Plasma 6 Özelleştirmelerini Eksiksiz Dışa Aktarma Aracı
# Panel, dock, widget'lar, KWin efekt/kuralları, renk şeması, ikon & imleçler,
# Aurorae/Plasma/GTK/Kvantum temaları, fontlar, autostart, duvar kağıtları ve
# sonradan kurulan paket farklarını ~/Masaüstü/ankora-kde-ayarlar.tar.gz olarak toplar.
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
mkdir -p "$SKEL/.config" "$SKEL/.local/share" "$SYS_BG" "$SYS_ICONS" "$SYS_THEMES" "$SYS_FONTS"

copy_dir_exact() {
    local src="$1" dst="$2"
    if [ -d "$src" ]; then
        mkdir -p "$dst"
        cp -a "$src"/* "$dst"/ 2>/dev/null || true
    fi
}

KDE_CFG_FILES=(
    kdeglobals
    kwinrc
    kwinrulesrc
    plasmarc
    plasmashellrc
    plasma-org.kde.plasma.desktop-appletsrc
    kcminputrc
    kglobalshortcutsrc
    khotkeysrc
    dolphinrc
    breezerc
    konsolerc
    kxkbrc
    kscreenlockerrc
    klaunchrc
    krunnerrc
    powerdevilrc
    ksmserverrc
    ksplashrc
    plasmanotifyrc
    systemsettingsrc
    gtkrc
    gtkrc-2.0
)

for cf in "${KDE_CFG_FILES[@]}"; do
    if [ -f "$HOME/.config/$cf" ]; then
        cp -a "$HOME/.config/$cf" "$SKEL/.config/$cf"
    fi
done
[ -f "$HOME/.gtkrc-2.0" ] && cp -a "$HOME/.gtkrc-2.0" "$SKEL/.gtkrc-2.0"

for cdir in gtk-3.0 gtk-4.0 Kvantum qt5ct qt6ct kdedefaults fontconfig autostart menus; do
    copy_dir_exact "$HOME/.config/$cdir" "$SKEL/.config/$cdir"
done

for ldir in plasma color-schemes aurorae kwin konsole ksplash applications; do
    copy_dir_exact "$HOME/.local/share/$ldir" "$SKEL/.local/share/$ldir"
done

# Tüm ikonlar, imleçler, temalar, fontlar ve duvar kağıtları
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

# Makineye özel çözünürlük/ekran/oturum çöplerini ayıkla
if [ -f "$SKEL/.config/plasmashellrc" ]; then
    sed -i -E '/^\[ScreenConnectors\]/,/^\[/{/^\[/!d}' "$SKEL/.config/plasmashellrc" 2>/dev/null || true
fi
rm -rf "$SKEL/.config/kscreen" "$SKEL/.local/share/kscreen" "$SKEL/.config/session" "$SKEL/.config/kwinoutputconfig.json" 2>/dev/null || true
rm -f "$SKEL/.config/autostart/Xfce-Ayarlarini-Kaydet.desktop" "$SKEL/.config/autostart/KDE-Ayarlarini-Kaydet.desktop" 2>/dev/null || true

# /home/<user> referanslarını $HOME ile değiştir
find "$SKEL" -type f -exec sed -i "s|$HOME|\$HOME|g" {} + 2>/dev/null || true

# Sonradan kurulan ekstra APT ve Flatpak paket farklarını kaydet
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
