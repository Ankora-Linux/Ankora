#!/bin/bash
# ==============================================================================
# Ankora Linux — Calamares Güvenli Başlatıcı (/usr/local/bin/ankora-calamares-launch)
# AyazDE (launch_application güvenlik filtresi), Xfce ve KDE oturumlarından
# kabuk meta karakteri gerektirmeden Calamares grafik kurucusunu başlatır.
# ==============================================================================

set -u

# Kurulu sistemde kurulum sihirbazı yeniden açılmaz
if [ -f /etc/ankora/installed ]; then
    echo "[BİLGİ] Ankora Linux bu sisteme zaten kurulu; sistem kurucusu devre dışı." >&2
    exit 0
fi
if [ ! -d /run/live/medium ] && [ ! -d /lib/live/mount/medium ] \
   && [ ! -f /cdrom/live/filesystem.squashfs ] \
   && [ ! -f /run/live/rootfs/filesystem.squashfs ] \
   && ! grep -qw 'boot=live' /proc/cmdline 2>/dev/null; then
    echo "[BİLGİ] Canlı oturum algılanmadı; sistem kurucusu yalnızca canlı ortamda çalışır." >&2
    exit 0
fi

CALAMARES_BIN=""
if [ -x /usr/bin/calamares ]; then
    CALAMARES_BIN="/usr/bin/calamares"
elif [ -x /usr/sbin/calamares ]; then
    CALAMARES_BIN="/usr/sbin/calamares"
fi

if [ -z "$CALAMARES_BIN" ]; then
    if [ -x /usr/bin/ayaz-de ]; then
        exec /usr/bin/ayaz-de --app=installer
    fi
    exit 1
fi

# Zaten çalışan bir Calamares penceresi varsa ikinci örnek yerine öne getir
if pgrep -x calamares >/dev/null 2>&1; then
    if command -v wmctrl >/dev/null 2>&1; then
        wmctrl -a "Calamares" >/dev/null 2>&1 || wmctrl -a "Ankora Linux" >/dev/null 2>&1 || true
    fi
    exit 0
fi

DSP="${DISPLAY:-:0}"
XAUTH="${XAUTHORITY:-${HOME:-/home/ankora}/.Xauthority}"
APP_LANG="${LANG:-}"
if [ -r "${HOME:-/home/ankora}/.config/ankora/locale.env" ]; then
    _USER_LANG="$(sed -n 's/^LANG=//p' "${HOME:-/home/ankora}/.config/ankora/locale.env" | head -n 1 | tr -d '"' | tr -d "'" | tr -d '\r')"
    case "$_USER_LANG" in
        tr_TR.UTF-8|en_US.UTF-8) APP_LANG="$_USER_LANG" ;;
    esac
    unset _USER_LANG
fi
if [ -z "$APP_LANG" ] && [ -r /etc/default/locale ]; then
    _SYS_LANG="$(sed -n 's/^LANG=//p' /etc/default/locale | head -n 1 | tr -d '"' | tr -d "'" | tr -d '\r')"
    case "$_SYS_LANG" in
        tr_TR.UTF-8|en_US.UTF-8) APP_LANG="$_SYS_LANG" ;;
    esac
    unset _SYS_LANG
fi
case "${APP_LANG:-}" in
    en_US.UTF-8) APP_LANGUAGE="en_US:en" ;;
    *) APP_LANG="tr_TR.UTF-8"; APP_LANGUAGE="tr_TR:tr" ;;
esac

if command -v xhost >/dev/null 2>&1; then
    DISPLAY="$DSP" xhost +SI:localuser:root >/dev/null 2>&1 || true
fi

if sudo -n true 2>/dev/null; then
    exec sudo -n env \
        -u XDG_RUNTIME_DIR \
        -u QT_QPA_PLATFORMTHEME \
        -u LC_ALL \
        HOME=/root \
        DISPLAY="$DSP" \
        XAUTHORITY="$XAUTH" \
        QT_QPA_PLATFORM=xcb \
        QT_ENABLE_HIGHDPI_SCALING=1 \
        QT_SCALE_FACTOR_ROUNDING_POLICY=PassThrough \
        LANG="$APP_LANG" \
        LANGUAGE="$APP_LANGUAGE" \
        "$CALAMARES_BIN"
fi

if ! pgrep -u "$(id -u)" -f 'lxpolkit|polkit-gnome-authentication-agent|polkit-kde-authentication-agent' >/dev/null 2>&1; then
    if command -v lxpolkit >/dev/null 2>&1; then
        lxpolkit >/dev/null 2>&1 &
        sleep 0.3
    elif [ -x /usr/lib/policykit-1-gnome/polkit-gnome-authentication-agent-1 ]; then
        /usr/lib/policykit-1-gnome/polkit-gnome-authentication-agent-1 >/dev/null 2>&1 &
        sleep 0.3
    fi
fi

if [ -x /usr/bin/pkexec ]; then
    exec /usr/bin/pkexec env \
        -u XDG_RUNTIME_DIR \
        -u QT_QPA_PLATFORMTHEME \
        -u LC_ALL \
        HOME=/root \
        DISPLAY="$DSP" \
        XAUTHORITY="$XAUTH" \
        QT_QPA_PLATFORM=xcb \
        QT_ENABLE_HIGHDPI_SCALING=1 \
        QT_SCALE_FACTOR_ROUNDING_POLICY=PassThrough \
        LANG="$APP_LANG" \
        LANGUAGE="$APP_LANGUAGE" \
        "$CALAMARES_BIN"
fi

exec env \
    -u XDG_RUNTIME_DIR \
    -u QT_QPA_PLATFORMTHEME \
    -u LC_ALL \
    DISPLAY="$DSP" \
    XAUTHORITY="$XAUTH" \
    QT_QPA_PLATFORM=xcb \
    QT_ENABLE_HIGHDPI_SCALING=1 \
    QT_SCALE_FACTOR_ROUNDING_POLICY=PassThrough \
    LANG="$APP_LANG" \
    LANGUAGE="$APP_LANGUAGE" \
    "$CALAMARES_BIN"
