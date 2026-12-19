#!/bin/bash
# ==============================================================================
# Ankora Linux — Yönetilen Windows (.exe / .msi) Uygulama Çalıştırıcısı
# İzole Ankora Wine ön eki (~/.local/share/ankora/wine-prefix), otomatik
# HiDPI ölçek eşitleme, Türkçe UTF-8 yerel ayarı ve güvenli yol denetimi sunar.
# ==============================================================================
set -euo pipefail

PREFIX_DIR="${ANKORA_WINEPREFIX:-${HOME}/.local/share/ankora/wine-prefix}"
export WINEPREFIX="$PREFIX_DIR"
export WINEARCH="win64"
export WINEDEBUG="${WINEDEBUG:--all}"
export LANG="${LANG:-tr_TR.UTF-8}"

sync_wine_dpi() {
    local dpi=96
    if [ -r "$HOME/.config/ankora/display-scale.conf" ]; then
        local saved
        saved="$(sed -n 's/^DPI=//p' "$HOME/.config/ankora/display-scale.conf" | head -n 1 | tr -cd '0-9')"
        if [ -n "$saved" ] && [ "$saved" -ge 72 ] 2>/dev/null && [ "$saved" -le 240 ] 2>/dev/null; then
            dpi="$saved"
        fi
    fi
    if [ "$dpi" -ne 96 ] && command -v wine >/dev/null 2>&1; then
        wine reg add 'HKEY_CURRENT_USER\Control Panel\Desktop' /v LogPixels /t REG_DWORD /d "$dpi" /f >/dev/null 2>&1 || true
    fi
}

init_prefix_if_needed() {
    mkdir -p "$PREFIX_DIR"
    if [ ! -f "$PREFIX_DIR/system.reg" ]; then
        if command -v wineboot >/dev/null 2>&1; then
            wineboot --init >/dev/null 2>&1 || true
        fi
        sync_wine_dpi
    fi
}

if ! command -v wine >/dev/null 2>&1; then
    echo "[HATA] Wine kurulu değil. Oyun & Windows Uyumluluk Merkezi'nden tek tıkla kurabilirsiniz." >&2
    if [ -n "${DISPLAY:-}" ] && [ -x /usr/bin/ayaz-de ]; then
        nohup /usr/bin/ayaz-de --app=gaming-hub >/dev/null 2>&1 &
    fi
    exit 127
fi

ARG="${1:-}"
if [ -z "$ARG" ] || [ "$ARG" = "--help" ] || [ "$ARG" = "-h" ]; then
    echo "Kullanım: ankora-win-runner [--init-prefix | <dosya.exe|dosya.msi>]"
    exit 0
fi

if [ "$ARG" = "--init-prefix" ]; then
    init_prefix_if_needed
    sync_wine_dpi
    if command -v winetricks >/dev/null 2>&1; then
        winetricks -q corefonts >/dev/null 2>&1 || true
    fi
    echo "[OK] Ankora Wine ön eki hazır: $PREFIX_DIR"
    exit 0
fi

REAL_FILE="$(readlink -f -- "$ARG" 2>/dev/null || true)"
if [ -z "$REAL_FILE" ] || [ ! -f "$REAL_FILE" ]; then
    echo "[HATA] Çalıştırılacak Windows dosyası bulunamadı: $ARG" >&2
    exit 2
fi

case "$REAL_FILE" in
    /etc/*|/usr/*|/bin/*|/sbin/*|/lib/*|/boot/*|/var/*|/root/*|/proc/*|/sys/*|/dev/*)
        echo "[HATA] Güvenlik İlkesi: Sistem dizinlerinden .exe/.msi çalıştırılamaz." >&2
        exit 3
        ;;
esac

LOWER="${REAL_FILE,,}"
case "$LOWER" in
    *.exe|*.msi) ;;
    *)
        echo "[HATA] Yalnızca .exe ve .msi dosyaları desteklenir." >&2
        exit 2
        ;;
esac

init_prefix_if_needed
sync_wine_dpi

WORK_DIR="$(dirname -- "$REAL_FILE")"
cd "$WORK_DIR" || true

if [[ "$LOWER" == *.msi ]]; then
    exec wine msiexec /i "$REAL_FILE"
else
    exec wine "$REAL_FILE"
fi
