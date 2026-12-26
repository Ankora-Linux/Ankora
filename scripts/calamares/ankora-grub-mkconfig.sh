#!/bin/bash
# Ankora Linux - Calamares GRUB Config Generator Wrapper
set -e

REAL_MKCONFIG="/usr/sbin/grub-mkconfig"
if [ ! -x "$REAL_MKCONFIG" ]; then
    REAL_MKCONFIG="$(command -v grub-mkconfig 2>/dev/null || true)"
fi
if [ -z "$REAL_MKCONFIG" ] || [ ! -x "$REAL_MKCONFIG" ]; then
    echo "[ankora-grub-mkconfig] HATA: grub-mkconfig ikilisi bulunamadi." >&2
    exit 1
fi

[ -r /proc/mounts ] || mount -t proc proc /proc 2>/dev/null || true
[ -d /sys/block ] || mount -t sysfs sysfs /sys 2>/dev/null || true

OUT_CFG="/boot/grub/grub.cfg"
_args=("$@")
_i=0
while [ "$_i" -lt "${#_args[@]}" ]; do
    case "${_args[$_i]}" in
        -o|--output)
            _i=$((_i + 1))
            [ -n "${_args[$_i]:-}" ] && OUT_CFG="${_args[$_i]}"
            ;;
        --output=*)
            OUT_CFG="${_args[$_i]#--output=}"
            ;;
    esac
    _i=$((_i + 1))
done
mkdir -p "$(dirname "$OUT_CFG")"

if [ ! -s /etc/default/grub ] && [ -s /usr/share/ayaz/ankora-grub-default ]; then
    cp -f /usr/share/ayaz/ankora-grub-default /etc/default/grub || true
fi
if [ ! -s /boot/grub/themes/ankora/theme.txt ] && [ -s /usr/share/ayaz/grub-theme-ankora/theme.txt ]; then
    mkdir -p /boot/grub/themes/ankora
    cp -f /usr/share/ayaz/grub-theme-ankora/theme.txt /boot/grub/themes/ankora/theme.txt || true
fi
if [ ! -s /boot/grub/themes/ankora/bg.png ] && [ -s /usr/share/ayaz/grub-theme-ankora/bg.png ]; then
    mkdir -p /boot/grub/themes/ankora
    cp -f /usr/share/ayaz/grub-theme-ankora/bg.png /boot/grub/themes/ankora/bg.png || true
fi
if [ ! -s /boot/grub/fonts/unicode.pf2 ] && [ -s /usr/share/grub/unicode.pf2 ]; then
    mkdir -p /boot/grub/fonts
    cp -f /usr/share/grub/unicode.pf2 /boot/grub/fonts/unicode.pf2 || true
fi

if [ ! -s /boot/grub/themes/ankora/theme.txt ] && [ -f /etc/default/grub ]; then
    sed -i -E 's|^[[:space:]]*(GRUB_THEME=.*)|#\1|' /etc/default/grub || true
fi

MK_ARGS=("$@")
if [ "${#MK_ARGS[@]}" -eq 0 ]; then
    MK_ARGS=(-o "$OUT_CFG")
fi

if ! "$REAL_MKCONFIG" "${MK_ARGS[@]}"; then
    echo "[ankora-grub-mkconfig] UYARI: os-prober devre disi birakilarak tekrar deneniyor..." >&2
    if ! GRUB_DISABLE_OS_PROBER=true "$REAL_MKCONFIG" "${MK_ARGS[@]}"; then
        echo "[ankora-grub-mkconfig] UYARI: GRUB temasi kapatilarak son kez deneniyor..." >&2
        if [ -f /etc/default/grub ]; then
            sed -i -E 's|^[[:space:]]*(GRUB_THEME=.*)|#\1|' /etc/default/grub || true
        fi
        GRUB_DISABLE_OS_PROBER=true "$REAL_MKCONFIG" "${MK_ARGS[@]}"
    fi
fi

if [ ! -s "$OUT_CFG" ] || ! grep -q "menuentry" "$OUT_CFG"; then
    echo "[ankora-grub-mkconfig] HATA: Gecerli $OUT_CFG olusturulamadi." >&2
    exit 1
fi
