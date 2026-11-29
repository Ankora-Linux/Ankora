#!/usr/bin/env bash
# ==============================================================================
# Ankora Linux · Android Uygulama Desteği Yardımcısı (Waydroid + Weston + SysVinit)
# Kullanım:
#   ankora-android-setup status
#   ankora-android-setup install          (root)
#   ankora-android-setup install-stores
#   ankora-android-setup start-session
#   ankora-android-setup stop-session
#   ankora-android-setup remove           (root)
# ==============================================================================
set -euo pipefail

CMD="${1:-}"
WAYDROID_KEYRING="/usr/share/keyrings/waydroid.gpg"
WAYDROID_LIST="/etc/apt/sources.list.d/waydroid.list"
SYSV_SCRIPT="/etc/init.d/waydroid-container"
SESSION_BIN="/usr/local/bin/ankora-waydroid-session"

need_root() {
    if [[ "$(id -u)" -ne 0 ]]; then
        echo "[HATA] Bu işlem yönetici (root) yetkisi gerektirir." >&2
        exit 1
    fi
}

bool_json() {
    if "$@"; then
        echo "true"
    else
        echo "false"
    fi
}

has_binder() {
    [[ -d /dev/binderfs || -e /dev/binder ]]
}

container_running() {
    if [[ -x "$SYSV_SCRIPT" ]] && "$SYSV_SCRIPT" status >/dev/null 2>&1; then
        return 0
    fi
    pgrep -f "waydroid.*container" >/dev/null 2>&1
}

waydroid_pkg_installed() {
    local pkg="$1"
    command -v waydroid >/dev/null 2>&1 || return 1
    timeout 6 waydroid app list 2>/dev/null | grep -qiF "$pkg"
}

cmd_status() {
    local wd we bi cr init fd aur
    wd=$(bool_json command -v waydroid >/dev/null 2>&1)
    we=$(bool_json command -v weston >/dev/null 2>&1)
    bi=$(bool_json has_binder)
    cr=$(bool_json container_running)
    init=$(bool_json test -f /var/lib/waydroid/waydroid.cfg)
    fd=$(bool_json waydroid_pkg_installed "org.fdroid.fdroid")
    aur=$(bool_json waydroid_pkg_installed "com.aurora.store")

    printf '{"waydroid_installed":%s,"weston_installed":%s,"binderfs_ready":%s,"container_running":%s,"initialized":%s,"fdroid_installed":%s,"aurora_installed":%s,"demo":false}\n' \
        "$wd" "$we" "$bi" "$cr" "$init" "$fd" "$aur"
}

ensure_binderfs() {
    modprobe binder_linux devices="binder,hwbinder,vndbinder" 2>/dev/null || modprobe binder_linux 2>/dev/null || true
    if [[ ! -e /dev/binder ]] && [[ ! -d /dev/binderfs ]]; then
        mkdir -p /dev/binderfs
        mount -t binder binder /dev/binderfs 2>/dev/null || true
    elif [[ -d /dev/binderfs ]] && ! mountpoint -q /dev/binderfs 2>/dev/null; then
        mount -t binder binder /dev/binderfs 2>/dev/null || true
    fi
    if ! grep -q "binder_linux" /etc/modules 2>/dev/null; then
        echo "binder_linux" >> /etc/modules 2>/dev/null || true
    fi
}

write_sysvinit_service() {
    cat << 'SYSV' > "$SYSV_SCRIPT"
#!/bin/sh
### BEGIN INIT INFO
# Provides:          waydroid-container
# Required-Start:    $network $local_fs
# Required-Stop:     $local_fs
# Default-Start:     2 3 4 5
# Default-Stop:      0 1 6
# Short-Description: Ankora Waydroid Container Service
# Description:       Manages Waydroid Android container under SysVinit
### END INIT INFO

DAEMON=/usr/bin/waydroid
PIDFILE=/run/waydroid-container.pid
LOGFILE=/var/log/waydroid-container.log

case "$1" in
  start)
    modprobe binder_linux devices="binder,hwbinder,vndbinder" 2>/dev/null || modprobe binder_linux 2>/dev/null || true
    mkdir -p /dev/binderfs
    mountpoint -q /dev/binderfs 2>/dev/null || mount -t binder binder /dev/binderfs 2>/dev/null || true
    if [ ! -x "$DAEMON" ]; then
      echo "waydroid bulunamadı"
      exit 0
    fi
    start-stop-daemon --start --background --make-pidfile --pidfile "$PIDFILE" \
      --startas /bin/sh -- -c "exec $DAEMON -w container start >>$LOGFILE 2>&1"
    ;;
  stop)
    start-stop-daemon --stop --quiet --pidfile "$PIDFILE" --retry=TERM/10/KILL/5 || true
    pkill -f "waydroid.*container" 2>/dev/null || true
    rm -f "$PIDFILE"
    ;;
  restart)
    "$0" stop
    sleep 1
    "$0" start
    ;;
  status)
    if pgrep -f "waydroid.*container" >/dev/null 2>&1; then
      echo "waydroid-container çalışıyor"
      exit 0
    fi
    echo "waydroid-container durdurulmuş"
    exit 3
    ;;
  *)
    echo "Kullanım: $0 {start|stop|restart|status}"
    exit 1
    ;;
esac
exit 0
SYSV
    chmod 0755 "$SYSV_SCRIPT"
    update-rc.d waydroid-container defaults >/dev/null 2>&1 || true
}

write_session_launcher() {
    cat << 'SESS' > "$SESSION_BIN"
#!/usr/bin/env bash
set -euo pipefail

SOCK="wayland-waydroid"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
mkdir -p "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR" 2>/dev/null || true

if [[ ! -S "$XDG_RUNTIME_DIR/$SOCK" ]]; then
    weston --socket="$SOCK" --width=1024 --height=720 >/tmp/ankora-weston-waydroid.log 2>&1 &
    for _ in $(seq 1 25); do
        [[ -S "$XDG_RUNTIME_DIR/$SOCK" ]] && break
        sleep 0.2
    done
fi

WAYLAND_DISPLAY="$SOCK" exec waydroid show-full-ui
SESS
    chmod 0755 "$SESSION_BIN"
}

cmd_install() {
    need_root
    export DEBIAN_FRONTEND=noninteractive

    echo "[ANDROID] Gerekli X11/Wayland köprü paketleri kuruluyor (weston, lxc, curl)..."
    apt-get -o DPkg::Lock::Timeout=30 update -qq
    apt-get -o DPkg::Lock::Timeout=30 install -y --no-install-recommends \
        curl ca-certificates gnupg weston lxc python3 kmod

    echo "[ANDROID] Waydroid resmî deposu ekleniyor..."
    mkdir -p /usr/share/keyrings /etc/apt/sources.list.d
    curl -fsSL --proto '=https' --tlsv1.2 --retry 3 --max-time 30 \
        https://repo.waydro.id/waydroid.gpg -o "$WAYDROID_KEYRING"
    chmod 0644 "$WAYDROID_KEYRING"

    local suite="bookworm"
    if curl -fsI --max-time 10 "https://repo.waydro.id/dists/trixie/Release" >/dev/null 2>&1; then
        suite="trixie"
    fi
    cat << REPO > "$WAYDROID_LIST"
deb [signed-by=$WAYDROID_KEYRING] https://repo.waydro.id/ $suite main
REPO

    apt-get -o DPkg::Lock::Timeout=30 update -qq
    apt-get -o DPkg::Lock::Timeout=30 install -y --no-install-recommends waydroid

    echo "[ANDROID] Binder çekirdek modülü ve SysVinit konteyner servisi hazırlanıyor..."
    ensure_binderfs
    write_sysvinit_service
    write_session_launcher

    if [[ ! -f /var/lib/waydroid/waydroid.cfg ]]; then
        echo "[ANDROID] Android sistem imajı indiriliyor ve hazırlanıyor (ilk seferde zaman alabilir)..."
        waydroid init -s VANILLA -f
    fi

    "$SYSV_SCRIPT" restart >/dev/null 2>&1 || "$SYSV_SCRIPT" start || true
    echo "[ANDROID] Waydroid + Weston (SysVinit) desteği başarıyla kuruldu."
}

ensure_session_ready() {
    if ! command -v waydroid >/dev/null 2>&1; then
        echo "[HATA] Waydroid kurulu değil. Önce Android Desteği kurulumunu tamamlayın." >&2
        exit 1
    fi
    if ! container_running; then
        if [[ "$(id -u)" -eq 0 ]] && [[ -x "$SYSV_SCRIPT" ]]; then
            "$SYSV_SCRIPT" start || true
            sleep 2
        elif command -v pkexec >/dev/null 2>&1 && [[ -x "$SYSV_SCRIPT" ]]; then
            pkexec "$SYSV_SCRIPT" start >/dev/null 2>&1 || true
            sleep 2
        fi
    fi
}

cmd_install_stores() {
    ensure_session_ready
    local tmpdir
    tmpdir=$(mktemp -d /tmp/ankora-android-stores.XXXXXX)
    trap 'rm -rf "$tmpdir"' EXIT

    echo "[ANDROID] F-Droid resmî istemcisi indiriliyor..."
    curl -fL --proto '=https' --tlsv1.2 --retry 3 --max-time 120 \
        "https://f-droid.org/F-Droid.apk" -o "$tmpdir/F-Droid.apk"
    waydroid app install "$tmpdir/F-Droid.apk"

    local aurora_ver aurora_url
    aurora_ver=$(curl -fsSL --max-time 20 "https://f-droid.org/api/v1/packages/com.aurora.store" 2>/dev/null \
        | python3 -c "import sys,json; d=json.load(sys.stdin); print(d.get('suggestedVersionCode') or d.get('packages',[{}])[0].get('versionCode',''))" 2>/dev/null || true)

    if [[ -n "$aurora_ver" ]]; then
        aurora_url="https://f-droid.org/repo/com.aurora.store_${aurora_ver}.apk"
        echo "[ANDROID] Aurora Store (sürüm $aurora_ver) indiriliyor..."
        if curl -fL --proto '=https' --tlsv1.2 --retry 3 --max-time 120 "$aurora_url" -o "$tmpdir/AuroraStore.apk"; then
            waydroid app install "$tmpdir/AuroraStore.apk"
            echo "[ANDROID] F-Droid ve Aurora Store kurulumu tamamlandı."
            return 0
        fi
    fi

    echo "[ANDROID] F-Droid kuruldu; Aurora Store'u F-Droid içinden veya APK ile kurabilirsiniz."
}

cmd_start_session() {
    ensure_session_ready
    if [[ ! -x "$SESSION_BIN" ]]; then
        echo "[HATA] $SESSION_BIN bulunamadı. Kurulumu yenileyin." >&2
        exit 1
    fi
    nohup "$SESSION_BIN" >/tmp/ankora-waydroid-ui.log 2>&1 &
    echo "[ANDROID] Waydroid Android penceresi (Weston köprüsü) başlatıldı."
}

cmd_stop_session() {
    if command -v waydroid >/dev/null 2>&1; then
        waydroid session stop >/dev/null 2>&1 || true
    fi
    pkill -f "weston --socket=wayland-waydroid" >/dev/null 2>&1 || true
    echo "[ANDROID] Waydroid oturumu durduruldu."
}

cmd_remove() {
    need_root
    export DEBIAN_FRONTEND=noninteractive
    cmd_stop_session || true
    if [[ -x "$SYSV_SCRIPT" ]]; then
        "$SYSV_SCRIPT" stop >/dev/null 2>&1 || true
        update-rc.d -f waydroid-container remove >/dev/null 2>&1 || true
        rm -f "$SYSV_SCRIPT"
    fi
    rm -f "$SESSION_BIN" "$WAYDROID_LIST" "$WAYDROID_KEYRING"
    apt-get -o DPkg::Lock::Timeout=30 remove -y waydroid || true
    echo "[ANDROID] Waydroid desteği sistemden kaldırıldı."
}

case "$CMD" in
    status) cmd_status ;;
    install) cmd_install ;;
    install-stores) cmd_install_stores ;;
    start-session) cmd_start_session ;;
    stop-session) cmd_stop_session ;;
    remove) cmd_remove ;;
    *)
        echo "Kullanım: $0 {status|install|install-stores|start-session|stop-session|remove}" >&2
        exit 1
        ;;
esac
