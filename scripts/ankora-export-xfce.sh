#!/bin/bash
# ==============================================================================
# Ankora Linux — Xfce Masaüstü Özelleştirmelerini Temiz Dışa Aktarma Aracı
# Kullanıcı fareyle Xfce'yi ayarladıktan sonra bu betiği çalıştırır; çıktı
# ~/Masaüstü/ankora-xfce-ayarlar.tar.gz olarak üretilir.
# ==============================================================================
set -euo pipefail

OUT_NAME="ankora-xfce-ayarlar.tar.gz"
DESK_DIR="$HOME/Masaüstü"
[ -d "$DESK_DIR" ] || DESK_DIR="$HOME/Desktop"
mkdir -p "$DESK_DIR"
OUT_PATH="$DESK_DIR/$OUT_NAME"

# Canlı xfconfd ayarlarını diske zorla yaz
if command -v xfconf-query >/dev/null 2>&1; then
    xfconf-query -c xfce4-panel -p /panels -l >/dev/null 2>&1 || true
fi
sleep 0.5

STAGE=$(mktemp -d /tmp/ankora-xfce-export.XXXXXX)
trap 'rm -rf "$STAGE"' EXIT

SKEL="$STAGE/skel"
SYS_BG="$STAGE/system-backgrounds"
SYS_ICONS="$STAGE/system-icons"
SYS_THEMES="$STAGE/system-themes"
mkdir -p "$SKEL/.config" "$SYS_BG" "$SYS_ICONS" "$SYS_THEMES"

copy_if_dir() {
    local src="$1" dst="$2"
    if [ -d "$src" ]; then
        mkdir -p "$(dirname "$dst")"
        cp -a "$src" "$dst"
    fi
}

copy_if_dir "$HOME/.config/xfce4" "$SKEL/.config/xfce4"
copy_if_dir "$HOME/.config/gtk-3.0" "$SKEL/.config/gtk-3.0"
copy_if_dir "$HOME/.config/gtk-4.0" "$SKEL/.config/gtk-4.0"
copy_if_dir "$HOME/.config/Thunar" "$SKEL/.config/Thunar"
copy_if_dir "$HOME/.config/plank" "$SKEL/.config/plank"
copy_if_dir "$HOME/.config/Kvantum" "$SKEL/.config/Kvantum"

# Ekran çözünürlüğü kilitlerini ve oturum önbelleğini temizle
rm -f "$SKEL/.config/xfce4/desktop/icons.screen"*.rc 2>/dev/null || true
rm -rf "$SKEL/.config/xfce4/xfconf/xfce-perchannel-xml/displays.xml" 2>/dev/null || true
rm -rf "$SKEL/.config/xfce4/logs" "$SKEL/.config/xfce4/cache" 2>/dev/null || true

# Kullanıcıya özel /home/<user> duvar kağıdı yollarını evrensel /usr/share/backgrounds/ankora altına taşı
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

# Kullanıcının sonradan yüklediği tema ve ikonları ekle
copy_if_dir "$HOME/.themes" "$SYS_THEMES"
copy_if_dir "$HOME/.local/share/themes" "$SYS_THEMES"
copy_if_dir "$HOME/.icons" "$SYS_ICONS"
copy_if_dir "$HOME/.local/share/icons" "$SYS_ICONS"

# /home/<user> sabit referanslarını $HOME ile değiştir
find "$SKEL" -type f \( -name '*.xml' -o -name '*.desktop' -o -name '*.rc' -o -name '*.ini' \) \
    -exec sed -i "s|$HOME|\$HOME|g" {} + 2>/dev/null || true

tar -czf "$OUT_PATH" -C "$STAGE" .

if command -v notify-send >/dev/null 2>&1; then
    notify-send -a "Ankora Atölye" "Xfce Ayarları Kaydedildi" "$OUT_PATH" || true
fi
echo "[OK] Xfce özelleştirme paketi hazır: $OUT_PATH"
