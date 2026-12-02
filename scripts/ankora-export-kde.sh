#!/bin/bash
# ==============================================================================
# Ankora Linux — KDE Plasma 6 Özelleştirmelerini Temiz Dışa Aktarma Aracı
# Kullanıcı fareyle KDE Plasma'yı ayarladıktan sonra bu betiği çalıştırır;
# makineye özel önbellek/kscreen çöpleri ayıklanıp ~/Masaüstü/ankora-kde-ayarlar.tar.gz üretilir.
# ==============================================================================
set -euo pipefail

OUT_NAME="ankora-kde-ayarlar.tar.gz"
DESK_DIR="$HOME/Masaüstü"
[ -d "$DESK_DIR" ] || DESK_DIR="$HOME/Desktop"
mkdir -p "$DESK_DIR"
OUT_PATH="$DESK_DIR/$OUT_NAME"

# Plasma config'in diske yazılması için kısa bekleme
sync
sleep 0.5

STAGE=$(mktemp -d /tmp/ankora-kde-export.XXXXXX)
trap 'rm -rf "$STAGE"' EXIT

SKEL="$STAGE/skel"
SYS_BG="$STAGE/system-backgrounds"
mkdir -p "$SKEL/.config" "$SKEL/.local/share" "$SYS_BG"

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
    gtkrc
    gtkrc-2.0
)

for cf in "${KDE_CFG_FILES[@]}"; do
    if [ -f "$HOME/.config/$cf" ]; then
        cp -a "$HOME/.config/$cf" "$SKEL/.config/$cf"
    fi
done

for cdir in gtk-3.0 gtk-4.0 Kvantum; do
    if [ -d "$HOME/.config/$cdir" ]; then
        cp -a "$HOME/.config/$cdir" "$SKEL/.config/$cdir"
    fi
done

for ldir in plasma color-schemes aurorae icons wallpapers kwin konsole; do
    if [ -d "$HOME/.local/share/$ldir" ]; then
        cp -a "$HOME/.local/share/$ldir" "$SKEL/.local/share/$ldir"
    fi
done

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

# Makineye özel çözünürlük/ekran/geçmiş satırlarını ayıkla
if [ -f "$SKEL/.config/plasmashellrc" ]; then
    sed -i -E '/^\[ScreenConnectors\]/,/^\[/{/^\[/!d}' "$SKEL/.config/plasmashellrc" 2>/dev/null || true
fi
rm -rf "$SKEL/.config/kscreen" "$SKEL/.local/share/kscreen" "$SKEL/.config/session" 2>/dev/null || true

# /home/<user> referanslarını $HOME ile değiştir
find "$SKEL" -type f -exec sed -i "s|$HOME|\$HOME|g" {} + 2>/dev/null || true

tar -czf "$OUT_PATH" -C "$STAGE" .

if command -v notify-send >/dev/null 2>&1; then
    notify-send -a "Ankora Atölye" "KDE Ayarları Kaydedildi" "$OUT_PATH" || true
fi
echo "[OK] KDE özelleştirme paketi hazır: $OUT_PATH"
