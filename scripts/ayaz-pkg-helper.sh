#!/bin/bash
# ==============================================================================
# Ayaz Paket Yöneticisi Yardımcısı (Ayaz Package Helper)
# Ankora Linux (Debian 13 Trixie + systemd) Güvenli Paket İşlem Betiği
# ==============================================================================
set -euo pipefail

ACTION="${1:-}"
PKG="${2:-}"

if [[ -z "$ACTION" ]]; then
    echo "[HATA] Kullanım: ayaz-pkg-helper <install|remove|vendor|mebcert|mebcert-remove|snapshot-create|snapshot-restore|snapshot-delete|set-timezone|set-keyboard|set-language|set-brightness|set-power-profile|set-charge-limit|driver-install|sync-ntp|drop-caches|usb-flash|usb-format> [argümanlar]" >&2
    exit 1
fi

export DEBIAN_FRONTEND=noninteractive

# ---------------------------------------------------------------------
# ORTAK APT YARDIMCILARI (LC_ALL=C, kilit bekleme, saat/TLS düzeltme, IPv4)
# ---------------------------------------------------------------------
sync_clock_if_needed() {
    local min_epoch=1767225600   # 2026-01-01T00:00:00Z taban güvenlik eşiği
    local max_backstep=86400     # Geçerli saatte en fazla 24 saat geri düzeltme sınırı

    if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then
        timeout 3 systemctl restart systemd-timesyncd.service >/dev/null 2>&1 || true
        if command -v timedatectl >/dev/null 2>&1 && timeout 2 timedatectl status 2>/dev/null | grep -qiE 'System clock synchronized:[[:space:]]*yes'; then
            local sd_epoch
            sd_epoch=$(date -u +%s 2>/dev/null || echo 0)
            if [[ "$sd_epoch" =~ ^[0-9]+$ ]] && (( sd_epoch >= min_epoch )); then
                return 0
            fi
        fi
    fi

    if command -v chronyc >/dev/null 2>&1; then
        timeout 3 chronyc -a makestep >/dev/null 2>&1 || true
        if timeout 2 chronyc tracking 2>/dev/null | grep -qiE 'Leap status[[:space:]]*:[[:space:]]*Normal'; then
            local ntp_epoch
            ntp_epoch=$(date -u +%s 2>/dev/null || echo 0)
            if [[ "$ntp_epoch" =~ ^[0-9]+$ ]] && (( ntp_epoch >= min_epoch )); then
                return 0
            fi
        fi
    fi

    if command -v curl >/dev/null 2>&1; then
        local url hdr="" srv_date srv_epoch loc_epoch delta
        for url in \
            "https://deb.debian.org/debian/dists/trixie/InRelease" \
            "https://security.debian.org/debian-security/dists/trixie-security/InRelease"; do
            hdr=$(curl -4 -fsSI --proto '=https' --tlsv1.2 --connect-timeout 4 --max-time 6 "$url" 2>/dev/null \
                || curl -fsSI --proto '=https' --tlsv1.2 --connect-timeout 4 --max-time 6 "$url" 2>/dev/null \
                || true)
            if [[ -n "$hdr" ]]; then
                break
            fi
        done
        srv_date=$(printf '%s\n' "$hdr" | awk 'BEGIN{IGNORECASE=1} /^Date:/ {sub(/^Date:[ \t]*/,""); sub(/\r$/,""); print; exit}')
        if [[ -n "$srv_date" ]]; then
            srv_epoch=$(LC_ALL=C date -u -d "$srv_date" +%s 2>/dev/null || echo "")
            loc_epoch=$(date -u +%s 2>/dev/null || echo "")
            if [[ "$srv_epoch" =~ ^[0-9]+$ && "$loc_epoch" =~ ^[0-9]+$ ]]; then
                if (( srv_epoch < min_epoch )); then
                    return 0
                fi
                delta=$(( srv_epoch - loc_epoch ))
                if (( loc_epoch < min_epoch || delta > 90 )); then
                    date -u -s "@${srv_epoch}" >/dev/null 2>&1 || true
                elif (( delta < -90 && (-delta) <= max_backstep )); then
                    date -u -s "@${srv_epoch}" >/dev/null 2>&1 || true
                fi
            fi
        fi
    fi
}

ensure_apt_keyrings_readable() {
    chmod 0644 /usr/share/keyrings/*.gpg /usr/share/keyrings/*.pgp /etc/apt/keyrings/*.gpg /etc/apt/keyrings/*.asc 2>/dev/null || true
    rm -f /etc/apt/trusted.gpg.d/devuan-removed-keys.* \
          /etc/apt/trusted.gpg.d/devuan-keyring.gpg \
          /etc/apt/trusted.gpg.d/devuan-keyring.pgp \
          /etc/apt/trusted.gpg.d/devuan-archive-keyring.* 2>/dev/null || true
}

ensure_apt_dirs() {
    mkdir -p /var/lib/apt/lists/partial /var/cache/apt/archives/partial /var/lib/dpkg/updates /tmp /var/tmp 2>/dev/null || true
    chmod 1777 /tmp /var/tmp 2>/dev/null || true
    if id _apt >/dev/null 2>&1; then
        chown _apt:root /var/lib/apt/lists/partial /var/cache/apt/archives/partial 2>/dev/null || true
        chmod 0700 /var/lib/apt/lists/partial /var/cache/apt/archives/partial 2>/dev/null || true
    fi
}

ensure_debian_components() {
    local src
    for src in /etc/apt/sources.list.d/debian.sources /etc/apt/sources.list.d/devuan.sources; do
        if [[ -f "$src" ]] && grep -q '^Components:' "$src" 2>/dev/null; then
            if ! grep -q 'non-free-firmware' "$src" 2>/dev/null || ! grep -q 'contrib' "$src" 2>/dev/null; then
                sed -i -E 's|^Components:.*|Components: main contrib non-free non-free-firmware|' "$src" 2>/dev/null || true
            fi
        fi
    done
}

enable_i386_multiarch() {
    if ! /usr/bin/dpkg --print-foreign-architectures 2>/dev/null | grep -qx 'i386'; then
        /usr/bin/dpkg --add-architecture i386 >/dev/null 2>&1 || true
        return 0
    fi
    return 1
}

ensure_dns_working() {
    if command -v ip >/dev/null 2>&1 && ! ip -4 route show default 2>/dev/null | grep -q .; then
        if command -v nmcli >/dev/null 2>&1; then
            local _dev
            while IFS= read -r _dev; do
                [[ -n "$_dev" ]] || continue
                nmcli device set "$_dev" managed yes >/dev/null 2>&1 || true
                nmcli -w 6 device connect "$_dev" >/dev/null 2>&1 || true
            done < <(nmcli -t -f DEVICE,TYPE,STATE dev 2>/dev/null | awk -F: '$2=="ethernet" && $3!="connected" {print $1}')
        fi
        if ! ip -4 route show default 2>/dev/null | grep -q . && command -v dhclient >/dev/null 2>&1; then
            local _p _iface
            for _p in /sys/class/net/*; do
                [[ -d "$_p/device" ]] || continue
                _iface="${_p##*/}"
                case "$_iface" in
                    lo|wlan*|wlx*|docker*|veth*|tun*|tap*|wg*) continue ;;
                esac
                ip link set "$_iface" up 2>/dev/null || true
                timeout 6 dhclient -1 -nw "$_iface" >/dev/null 2>&1 || true
            done
        fi
    fi

    if getent ahostsv4 deb.debian.org >/dev/null 2>&1 || getent ahosts security.debian.org >/dev/null 2>&1; then
        return 0
    fi

    local existing=""
    if [[ -r /etc/resolv.conf ]]; then
        existing=$(grep -E '^[[:space:]]*nameserver[[:space:]]+' /etc/resolv.conf 2>/dev/null \
            | grep -vE '127\.0\.0\.53|127\.0\.0\.1|::1' \
            | head -n 1 || true)
    fi
    rm -f /etc/resolv.conf 2>/dev/null || true
    {
        [[ -n "$existing" ]] && printf '%s\n' "$existing"
        printf 'nameserver 1.1.1.1\nnameserver 8.8.8.8\n'
    } > /etc/resolv.conf 2>/dev/null || true
    chmod 0644 /etc/resolv.conf 2>/dev/null || true
}

safe_apt_get() {
    ensure_dns_working
    ensure_apt_dirs
    ensure_debian_components
    local -a opts=(
        -o "DPkg::Lock::Timeout=120"
        -o "Acquire::Retries=3"
        -o "Acquire::http::Timeout=25"
        -o "Acquire::https::Timeout=25"
        -o "APT::Keep-Downloaded-Packages=false"
    )
    if command -v ip >/dev/null 2>&1 && ! ip -6 route show default 2>/dev/null | grep -q .; then
        opts+=(-o "Acquire::ForceIPv4=true")
    fi
    local out rc=0
    out=$(LC_ALL=C LANG=C /usr/bin/apt-get "${opts[@]}" "$@" 2>&1) || rc=$?
    if [[ $rc -ne 0 ]] && printf '%s' "$out" | grep -qiE 'certificate|ssl|gnutls|handshake|not yet valid|expired'; then
        sync_clock_if_needed
        /usr/sbin/update-ca-certificates >/dev/null 2>&1 || true
        out=$(LC_ALL=C LANG=C /usr/bin/apt-get "${opts[@]}" "$@" 2>&1) && rc=0 || rc=$?
    fi
    if [[ $rc -ne 0 ]] && printf '%s' "$out" | grep -qiE 'could not connect|network is unreachable|cannot initiate the connection|temporary failure resolving|connection timed out|failed to fetch|ssl|gnutls|certificate'; then
        out=$(LC_ALL=C LANG=C /usr/bin/apt-get "${opts[@]}" -o "Acquire::ForceIPv4=true" "$@" 2>&1) && rc=0 || rc=$?
    fi
    if [[ -n "$out" ]]; then
        if [[ $rc -ne 0 ]]; then
            printf '%s\n' "$out" >&2
        else
            printf '%s\n' "$out"
        fi
    fi
    return "$rc"
}

safe_apt_update() {
    ensure_dns_working
    ensure_apt_dirs
    ensure_debian_components
    rm -rf /var/lib/apt/lists/partial/* 2>/dev/null || true
    mkdir -p /var/lib/apt/lists/partial 2>/dev/null || true
    ensure_apt_keyrings_readable
    /usr/bin/dpkg --configure -a >/dev/null 2>&1 || true
    if command -v chronyc >/dev/null 2>&1; then
        timeout 3 chronyc -a makestep >/dev/null 2>&1 || true
    fi
    local -a opts=(
        -o "DPkg::Lock::Timeout=120"
        -o "Acquire::Retries=3"
        -o "Acquire::http::Timeout=25"
        -o "Acquire::https::Timeout=25"
    )
    if command -v ip >/dev/null 2>&1 && ! ip -6 route show default 2>/dev/null | grep -q .; then
        opts+=(-o "Acquire::ForceIPv4=true")
    fi
    local out rc=0
    out=$(LC_ALL=C LANG=C /usr/bin/apt-get "${opts[@]}" update 2>&1) || rc=$?
    if [[ $rc -ne 0 ]] && printf '%s' "$out" | grep -qiE 'not valid yet|invalid for another|expired|invalid since|certificate|ssl|gnutls|handshake|sqv|sub-process|bad signature|no_pubkey|inrelease|not signed|insecure|policy|cannot be verified'; then
        sync_clock_if_needed
        ensure_apt_keyrings_readable
        /usr/sbin/update-ca-certificates >/dev/null 2>&1 || true
        out=$(LC_ALL=C LANG=C /usr/bin/apt-get "${opts[@]}" update 2>&1) && rc=0 || rc=$?
        if [[ $rc -ne 0 ]] && printf '%s' "$out" | grep -qiE 'not valid yet|invalid for another|expired|invalid since'; then
            out=$(LC_ALL=C LANG=C /usr/bin/apt-get "${opts[@]}" -o "Acquire::Check-Valid-Until=false" -o "Acquire::Check-Date=false" update 2>&1) && rc=0 || rc=$?
        fi
    fi
    if [[ $rc -ne 0 ]] && printf '%s' "$out" | grep -qiE 'could not connect|network is unreachable|cannot initiate the connection|temporary failure resolving|connection timed out|failed to fetch'; then
        out=$(LC_ALL=C LANG=C /usr/bin/apt-get "${opts[@]}" -o "Acquire::ForceIPv4=true" -o "Acquire::Check-Valid-Until=false" -o "Acquire::Check-Date=false" update 2>&1) && rc=0 || rc=$?
    fi
    local primary_src=""
    if [[ -f /etc/apt/sources.list.d/debian.sources ]]; then
        primary_src="/etc/apt/sources.list.d/debian.sources"
    elif [[ -f /etc/apt/sources.list.d/devuan.sources ]]; then
        primary_src="/etc/apt/sources.list.d/devuan.sources"
    fi
    if [[ $rc -ne 0 && -n "$primary_src" ]]; then
        local tmp_src_dir dev_out dev_rc=0
        tmp_src_dir=$(mktemp -d /tmp/ankora-apt-src.XXXXXX)
        cp -f "$primary_src" "$tmp_src_dir/$(basename "$primary_src")"
        dev_out=$(LC_ALL=C LANG=C /usr/bin/apt-get "${opts[@]}" -o "Dir::Etc::sourcelist=/dev/null" -o "Dir::Etc::sourceparts=$tmp_src_dir" update 2>&1) || dev_rc=$?
        if [[ $dev_rc -ne 0 ]]; then
            dev_out=$(LC_ALL=C LANG=C /usr/bin/apt-get "${opts[@]}" -o "Dir::Etc::sourcelist=/dev/null" -o "Dir::Etc::sourceparts=$tmp_src_dir" -o "Acquire::ForceIPv4=true" -o "Acquire::Check-Valid-Until=false" -o "Acquire::Check-Date=false" update 2>&1) && dev_rc=0 || dev_rc=$?
        fi
        rm -rf "$tmp_src_dir"
        if [[ $dev_rc -eq 0 ]]; then
            out="$dev_out"
            rc=0
        fi
    fi
    if [[ -n "$out" ]]; then
        if [[ $rc -ne 0 ]]; then
            printf '%s\n' "$out" >&2
        else
            printf '%s\n' "$out"
        fi
    fi
    return "$rc"
}

# ---------------------------------------------------------------------
# VENDOR (üçüncü parti resmi depo) kurulumları
# ---------------------------------------------------------------------
need_net_tools() {
    if ! command -v curl >/dev/null 2>&1 || ! command -v gpg >/dev/null 2>&1; then
        safe_apt_update >/dev/null 2>&1 || true
        safe_apt_get install -y --no-install-recommends curl gnupg >/dev/null 2>&1 || true
    fi
    if ! command -v curl >/dev/null 2>&1 || ! command -v gpg >/dev/null 2>&1; then
        echo "[HATA] curl/gpg bulunamadı; resmi depo kurulumu yapılamıyor." >&2
        exit 6
    fi
}

need_curl() {
    ensure_dns_working
    if ! command -v curl >/dev/null 2>&1; then
        safe_apt_update >/dev/null 2>&1 || true
        safe_apt_get install -y --no-install-recommends curl >/dev/null 2>&1 || true
    fi
    if ! command -v curl >/dev/null 2>&1; then
        echo "[HATA] curl bulunamadı; MEB sertifikası indirilemiyor." >&2
        return 6
    fi
    return 0
}

safe_apt_update_source() {
    local src_file="$1"
    [[ -f "$src_file" ]] || return 1
    ensure_apt_keyrings_readable
    local -a opts=(
        -o "DPkg::Lock::Timeout=30"
        -o "Acquire::Retries=3"
        -o "Acquire::http::Timeout=20"
        -o "Acquire::https::Timeout=20"
        -o "Dir::Etc::sourcelist=/dev/null"
    )
    local tmp_src_dir rc=0
    tmp_src_dir=$(mktemp -d /tmp/ankora-vendor-src.XXXXXX)
    cp -f "$src_file" "$tmp_src_dir/$(basename "$src_file")"
    LC_ALL=C LANG=C /usr/bin/apt-get "${opts[@]}" -o "Dir::Etc::sourceparts=$tmp_src_dir" update >/dev/null 2>&1 || rc=$?
    if [[ $rc -ne 0 ]]; then
        sync_clock_if_needed
        /usr/sbin/update-ca-certificates >/dev/null 2>&1 || true
        LC_ALL=C LANG=C /usr/bin/apt-get "${opts[@]}" -o "Dir::Etc::sourceparts=$tmp_src_dir" -o "Acquire::ForceIPv4=true" -o "Acquire::Check-Valid-Until=false" -o "Acquire::Check-Date=false" update >/dev/null 2>&1 && rc=0 || rc=$?
    fi
    rm -rf "$tmp_src_dir"
    return "$rc"
}

vendor_brave() {
    need_net_tools
    rm -f /etc/apt/sources.list.d/brave-browser-release.list /etc/apt/sources.list.d/brave-browser.sources
    local tmp_key
    tmp_key=$(mktemp /tmp/brave-key.XXXXXX.gpg)
    if ! curl -fsSL --path-as-is --proto '=https' --tlsv1.2 --retry 2 --max-time 30 -o "$tmp_key" \
        https://brave-browser-apt-release.s3.brave.com/brave-browser-archive-keyring.gpg \
        || ! gpg --batch --with-colons --show-keys "$tmp_key" 2>/dev/null | grep -q '^fpr:'; then
        rm -f "$tmp_key"
        echo "[HATA] Güvenlik: Brave GPG imza anahtarı doğrulanamadı." >&2
        exit 6
    fi
    mv -f "$tmp_key" /usr/share/keyrings/brave-browser-archive-keyring.gpg
    chmod 0644 /usr/share/keyrings/brave-browser-archive-keyring.gpg
    if ! curl -fsSL --path-as-is --proto '=https' --tlsv1.2 --retry 2 --max-time 30 -o /etc/apt/sources.list.d/brave-browser-release.sources \
        https://brave-browser-apt-release.s3.brave.com/brave-browser.sources \
        || ! grep -qi '^Types:' /etc/apt/sources.list.d/brave-browser-release.sources 2>/dev/null; then
        cat << 'BRAVESRC' > /etc/apt/sources.list.d/brave-browser-release.sources
Types: deb
URIs: https://brave-browser-apt-release.s3.brave.com
Suites: stable
Components: main
Architectures: amd64
Signed-By: /usr/share/keyrings/brave-browser-archive-keyring.gpg
BRAVESRC
    fi
    chmod 0644 /etc/apt/sources.list.d/brave-browser-release.sources
    safe_apt_update >/dev/null 2>&1 || true
    safe_apt_update_source /etc/apt/sources.list.d/brave-browser-release.sources || true
    safe_apt_get install -y --no-install-recommends -- brave-browser
    rm -f /etc/apt/sources.list.d/brave-browser-release.list /etc/apt/sources.list.d/brave-browser.sources 2>/dev/null || true
}

vendor_helium() {
    need_net_tools
    local expected_fpr="BE677C1989D35EAB2C5F26C9351601AD01D6378E"
    local tmp_key actual_fpr
    tmp_key=$(mktemp /tmp/helium-pubkey.XXXXXX.asc)
    if ! curl -fsSL --proto '=https' --tlsv1.2 --max-time 30 \
        https://raw.githubusercontent.com/imputnet/helium-linux/main/pubkey.asc -o "$tmp_key"; then
        rm -f "$tmp_key"
        echo "[HATA] Helium GPG imza anahtarı indirilemedi." >&2
        exit 6
    fi
    actual_fpr=$(gpg --batch --with-colons --import-options show-only --import "$tmp_key" 2>/dev/null \
        | awk -F: '/^fpr:/ {print toupper($10); exit}')
    if [[ -z "$actual_fpr" || "$actual_fpr" != "$expected_fpr" ]]; then
        rm -f "$tmp_key"
        echo "[HATA] Güvenlik İhlali: Helium GPG anahtar parmak izi uyuşmuyor (Beklenen: $expected_fpr, Alınan: ${actual_fpr:-yok})." >&2
        exit 6
    fi
    gpg --dearmor --yes -o /usr/share/keyrings/helium.gpg "$tmp_key"
    chmod 0644 /usr/share/keyrings/helium.gpg
    rm -f "$tmp_key"
    rm -f /etc/apt/sources.list.d/helium.list
    cat << 'HELIUMSRC' > /etc/apt/sources.list.d/helium.sources
Types: deb
URIs: https://pkg.helium.computer/deb
Suites: stable
Components: main
Architectures: amd64 arm64
Signed-By: /usr/share/keyrings/helium.gpg
HELIUMSRC
    chmod 0644 /etc/apt/sources.list.d/helium.sources
    safe_apt_update >/dev/null 2>&1 || true
    safe_apt_update_source /etc/apt/sources.list.d/helium.sources || true
    safe_apt_get install -y --no-install-recommends -- helium-bin
}

vendor_antigravity() {
    need_net_tools
    mkdir -p /etc/apt/keyrings
    local tmp_key
    tmp_key=$(mktemp /tmp/antigravity-key.XXXXXX.asc)
    if ! curl -fsSL --path-as-is --proto '=https' --tlsv1.2 --retry 2 --max-time 30 \
        https://us-central1-apt.pkg.dev/doc/repo-signing-key.gpg -o "$tmp_key" \
        || ! gpg --batch --with-colons --show-keys "$tmp_key" 2>/dev/null | grep -q '^fpr:'; then
        rm -f "$tmp_key"
        echo "[HATA] Güvenlik: Antigravity GPG imza anahtarı doğrulanamadı." >&2
        exit 6
    fi
    gpg --dearmor --yes -o /etc/apt/keyrings/antigravity-repo-key.gpg "$tmp_key"
    rm -f "$tmp_key"
    chmod 0644 /etc/apt/keyrings/antigravity-repo-key.gpg
    rm -f /etc/apt/sources.list.d/antigravity.list
    cat << 'AGYSRC' > /etc/apt/sources.list.d/antigravity.sources
Types: deb
URIs: https://us-central1-apt.pkg.dev/projects/antigravity-auto-updater-dev/
Suites: antigravity-debian
Components: main
Architectures: amd64
Signed-By: /etc/apt/keyrings/antigravity-repo-key.gpg
AGYSRC
    chmod 0644 /etc/apt/sources.list.d/antigravity.sources
    safe_apt_update >/dev/null 2>&1 || true
    safe_apt_update_source /etc/apt/sources.list.d/antigravity.sources || true
    safe_apt_get install -y --no-install-recommends -- antigravity
}

# ---------------------------------------------------------------------
# FATİH / ETAP AKILLI TAHTA DOKUNMATİK SÜRÜCÜSÜ (eta-touchdrv)
# ---------------------------------------------------------------------
# Resmî Pardus ETAP 25 (yirmibes) non-HID 2/4 kameralı Vestel optik dokunmatik
# sürücü paketi (OpticalDrv + OtdDrv DKMS + sunucu servisleri), sabitlenmiş SHA-256
# doğrulaması ve Ankora systemd/udev (yedek SysVinit) köprüsü ile kurulur.
ETA_TOUCHDRV_URL="http://depo.etap.org.tr/etap/pool/main/e/eta-touchdrv/eta-touchdrv_0.5.1_amd64.deb"
ETA_TOUCHDRV_SHA256="5dd9ba76ff1236481bb5ac16c5419ac7727aaa41bfe5ee0b4de259022dae07c2"

install_eta_touchdrv_sysvinit() {
    cat << 'ETAINIT' > /etc/init.d/eta-touchdrv
#!/bin/sh
### BEGIN INIT INFO
# Provides:          eta-touchdrv
# Required-Start:    $local_fs $remote_fs
# Required-Stop:     $local_fs $remote_fs
# Default-Start:     2 3 4 5
# Default-Stop:      0 1 6
# Short-Description: FATIH/ETAP non-HID optical touchscreen driver daemon
### END INIT INFO

PATH=/usr/local/sbin:/usr/local/bin:/sbin:/bin:/usr/sbin:/usr/bin
LAUNCHER=/usr/bin/touchdrv_launcher
PIDDIR=/run/eta-touchdrv

[ -x "$LAUNCHER" ] || exit 0
mkdir -p "$PIDDIR"

start_mode() {
    mode="$1"
    pidfile="$PIDDIR/${mode}.pid"
    if [ -f "$pidfile" ] && kill -0 "$(cat "$pidfile" 2>/dev/null)" 2>/dev/null; then
        return 0
    fi
    start-stop-daemon --start --quiet --background --make-pidfile \
        --pidfile "$pidfile" --exec "$LAUNCHER" -- "$mode" </dev/null >/dev/null 2>&1 || true
}

stop_mode() {
    mode="$1"
    pidfile="$PIDDIR/${mode}.pid"
    start-stop-daemon --stop --quiet --retry=TERM/5/KILL/2 --pidfile "$pidfile" 2>/dev/null || true
    rm -f "$pidfile"
}

detect_and_start() {
    found=0
    for dev in /sys/bus/usb/devices/*; do
        [ -r "$dev/idVendor" ] || continue
        vid="$(tr -d '[:space:]' < "$dev/idVendor" 2>/dev/null | tr '[:upper:]' '[:lower:]')"
        pid="$(tr -d '[:space:]' < "$dev/idProduct" 2>/dev/null | tr '[:upper:]' '[:lower:]')"
        case "$vid:$pid" in
            6615:0084|6615:0085|6615:0086|6615:0087|6615:0088|6615:0c20)
                start_mode optical
                found=1
                ;;
            2621:2201|2621:4501)
                start_mode otd
                found=1
                ;;
        esac
    done
    return "$found"
}

case "${1:-start}" in
    start)
        detect_and_start || true
        ;;
    start-optical)
        start_mode optical
        ;;
    start-otd)
        start_mode otd
        ;;
    stop)
        stop_mode optical
        stop_mode otd
        ;;
    stop-optical)
        stop_mode optical
        ;;
    stop-otd)
        stop_mode otd
        ;;
    restart|force-reload)
        stop_mode optical
        stop_mode otd
        detect_and_start || true
        ;;
    status)
        active=0
        for m in optical otd; do
            if [ -f "$PIDDIR/${m}.pid" ] && kill -0 "$(cat "$PIDDIR/${m}.pid" 2>/dev/null)" 2>/dev/null; then
                echo "eta-touchdrv ($m) running"
                active=1
            fi
        done
        [ "$active" -eq 1 ] || echo "eta-touchdrv idle (no optical/otd board active)"
        ;;
    *)
        echo "Usage: /etc/init.d/eta-touchdrv {start|stop|restart|status|start-optical|stop-optical|start-otd|stop-otd}" >&2
        exit 2
        ;;
esac
exit 0
ETAINIT
    chmod 0755 /etc/init.d/eta-touchdrv
    if command -v update-rc.d >/dev/null 2>&1; then
        update-rc.d eta-touchdrv defaults >/dev/null 2>&1 || true
    fi

    cat << 'ETAUDEV' > /etc/udev/rules.d/99-ankora-eta-touchdrv.rules
# Ankora SysVinit koprusu: FATIH/Vestel 2 ve 4 kamerali optik dokunmatik paneller
ACTION=="add", SUBSYSTEM=="usb", ATTR{idVendor}=="6615", ATTR{idProduct}=="0084|0085|0086|0087|0088|0c20", RUN+="/etc/init.d/eta-touchdrv start-optical"
ACTION=="remove", SUBSYSTEM=="usb", ATTR{idVendor}=="6615", RUN+="/etc/init.d/eta-touchdrv stop-optical"
ACTION=="add", SUBSYSTEM=="usb", ATTR{idVendor}=="2621", ATTR{idProduct}=="2201|4501", RUN+="/etc/init.d/eta-touchdrv start-otd"
ACTION=="remove", SUBSYSTEM=="usb", ATTR{idVendor}=="2621", RUN+="/etc/init.d/eta-touchdrv stop-otd"
ETAUDEV
    chmod 0644 /etc/udev/rules.d/99-ankora-eta-touchdrv.rules
    if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then
        cat << 'ETASVC' > /etc/systemd/system/eta-touchdrv.service
[Unit]
Description=FATIH/ETAP non-HID optical touchscreen driver daemon
After=local-fs.target

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/etc/init.d/eta-touchdrv start
ExecStop=/etc/init.d/eta-touchdrv stop

[Install]
WantedBy=multi-user.target
ETASVC
        chmod 0644 /etc/systemd/system/eta-touchdrv.service
        systemctl daemon-reload >/dev/null 2>&1 || true
        systemctl enable eta-touchdrv.service >/dev/null 2>&1 || true
    fi
}

remove_eta_touchdrv_sysvinit() {
    if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then
        systemctl disable --now eta-touchdrv.service >/dev/null 2>&1 || true
        rm -f /etc/systemd/system/eta-touchdrv.service 2>/dev/null || true
        systemctl daemon-reload >/dev/null 2>&1 || true
    fi
    if [[ -x /etc/init.d/eta-touchdrv ]]; then
        /etc/init.d/eta-touchdrv stop >/dev/null 2>&1 || true
    fi
    if command -v update-rc.d >/dev/null 2>&1; then
        update-rc.d -f eta-touchdrv remove >/dev/null 2>&1 || true
    fi
    rm -f /etc/init.d/eta-touchdrv /etc/udev/rules.d/99-ankora-eta-touchdrv.rules 2>/dev/null || true
    udevadm control --reload-rules >/dev/null 2>&1 || true
}

vendor_eta_touchdrv() {
    need_curl || return $?
    ensure_dns_working
    ensure_apt_dirs
    ensure_debian_components

    local kver headers_pkg
    kver="$(uname -r 2>/dev/null || true)"
    headers_pkg="linux-headers-amd64"
    if [[ -n "$kver" ]] && /usr/bin/apt-cache show "linux-headers-${kver}" >/dev/null 2>&1; then
        headers_pkg="linux-headers-${kver}"
    fi

    safe_apt_update >/dev/null 2>&1 || true
    local prereqs=(dkms build-essential xinput xinput-calibrator "$headers_pkg")
    local avail_prereqs=()
    local p
    for p in "${prereqs[@]}"; do
        if /usr/bin/apt-cache show "$p" >/dev/null 2>&1; then
            avail_prereqs+=("$p")
        fi
    done
    if [[ "${#avail_prereqs[@]}" -gt 0 ]]; then
        safe_apt_get -o Dpkg::Options::="--force-confdef" -o Dpkg::Options::="--force-confold" \
            install -y --no-install-recommends -- "${avail_prereqs[@]}" || true
    fi

    local tmpdir tmpdeb actual_sha
    tmpdir="$(mktemp -d /tmp/ankora-eta-touchdrv.XXXXXX)"
    # shellcheck disable=SC2064
    trap "rm -rf '$tmpdir'" RETURN
    tmpdeb="$tmpdir/eta-touchdrv.deb"

    if ! curl -4 -fsSL --retry 2 --connect-timeout 15 --max-time 90 -o "$tmpdeb" "$ETA_TOUCHDRV_URL" 2>/dev/null \
        && ! curl -fsSL --retry 2 --connect-timeout 15 --max-time 90 -o "$tmpdeb" "$ETA_TOUCHDRV_URL" 2>/dev/null; then
        echo "[HATA] Resmî Pardus ETAP deposundan eta-touchdrv indirilemedi: $ETA_TOUCHDRV_URL" >&2
        return 6
    fi

    actual_sha="$(sha256sum "$tmpdeb" 2>/dev/null | awk '{print $1}')"
    if [[ -z "$actual_sha" || "$actual_sha" != "$ETA_TOUCHDRV_SHA256" ]]; then
        echo "[HATA] Güvenlik İhlali: eta-touchdrv SHA-256 doğrulaması eşleşmedi (Beklenen: $ETA_TOUCHDRV_SHA256, Alınan: ${actual_sha:-yok})." >&2
        return 6
    fi

    if ! /usr/bin/dpkg-deb --info "$tmpdeb" >/dev/null 2>&1; then
        echo "[HATA] İndirilen eta-touchdrv paketi geçersiz veya bozuk." >&2
        return 3
    fi

    if ! safe_apt_get -o Dpkg::Options::="--force-confdef" -o Dpkg::Options::="--force-confold" \
        install -y --no-install-recommends -- "$tmpdeb"; then
        safe_apt_get -f install -y --no-install-recommends >/dev/null 2>&1 || true
        safe_apt_get -o Dpkg::Options::="--force-confdef" -o Dpkg::Options::="--force-confold" \
            install -y --no-install-recommends -- "$tmpdeb" || return 100
    fi

    install_eta_touchdrv_sysvinit

    modprobe hid_multitouch 2>/dev/null || true
    modprobe usbtouchscreen 2>/dev/null || true
    udevadm control --reload-rules >/dev/null 2>&1 || true
    udevadm trigger --subsystem-match=usb --subsystem-match=input >/dev/null 2>&1 || true
    /etc/init.d/eta-touchdrv restart >/dev/null 2>&1 || true
    /usr/bin/apt-get clean >/dev/null 2>&1 || true
    echo "[AYAZ] FATİH/ETAP dokunmatik sürücüsü (eta-touchdrv 0.5.1 + SysVinit/udev köprüsü) kuruldu."
}

# ---------------------------------------------------------------------
# MEB OKUL AĞI SERTİFİKASI (mebcert)
# ---------------------------------------------------------------------
# Resmî MEB kök sertifikası (CN=fatihca, DC=mebca, DC=gov, DC=tr; geçerlilik 2036)
# ve resmî Pardus eba-certs paketi (depo.pardus.org.tr) SHA-256 doğrulamalı kaynakları.
PARDUS_EBA_CERTS_URL_HTTPS="https://depo.pardus.org.tr/pardus/pool/main/e/eba-certs/eba-certs_1.0.0_amd64.deb"
PARDUS_EBA_CERTS_URL_HTTP="http://depo.pardus.org.tr/pardus/pool/main/e/eba-certs/eba-certs_1.0.0_amd64.deb"
PARDUS_EBA_CERTS_SHA256="920c934e5c1a98267e9ac1edba5fd44c324546d3d3bf0f0371977bfc634f195e"

meb_is_safe_user_dir() {
    local home="$1" target="$2"
    [[ -n "$home" && -n "$target" && ! -L "$home" && -d "$home" ]] || return 1
    local home_real
    home_real="$(/usr/bin/readlink -f -- "$home" 2>/dev/null || true)"
    [[ -n "$home_real" && -d "$home_real" ]] || return 1
    local rel="${target#"$home"/}"
    [[ "$rel" != "$target" && -n "$rel" && "$rel" != *".."* ]] || return 1
    local cur="$home" part
    local -a parts=()
    IFS='/' read -r -a parts <<< "$rel"
    for part in "${parts[@]}"; do
        [[ -n "$part" ]] || continue
        cur="${cur}/${part}"
        if [[ -L "$cur" ]]; then
            return 1
        fi
        if [[ -e "$cur" && ! -d "$cur" ]]; then
            return 1
        fi
    done
    if [[ -e "$target" ]]; then
        local target_real
        target_real="$(/usr/bin/readlink -f -- "$target" 2>/dev/null || true)"
        [[ "$target_real" == "${home_real}/"* ]] || return 1
    fi
    return 0
}

meb_inject_nss() {
    local home="$1" db="$2" user="$3" cert="$4" nick="${5:-MEB}"
    command -v certutil >/dev/null 2>&1 || return 1
    meb_is_safe_user_dir "$home" "$db" || return 1

    # Kullanıcı dizinine root olarak chown/yazma yapmadan önce yetki düşür (CWE-59 koruması)
    if [[ "$user" != "root" ]] && id "$user" >/dev/null 2>&1 && command -v runuser >/dev/null 2>&1; then
        runuser -u "$user" -- mkdir -p "$db" 2>/dev/null || return 1
        meb_is_safe_user_dir "$home" "$db" || return 1
        if [[ ! -f "$db/cert9.db" && ! -f "$db/cert8.db" ]]; then
            runuser -u "$user" -- certutil -d "sql:$db" -N --empty-password >/dev/null 2>&1 || true
        fi
        runuser -u "$user" -- certutil -d "sql:$db" -D -n "$nick" >/dev/null 2>&1 || true
        runuser -u "$user" -- certutil -d "sql:$db" -A -t "CT,C,C" -n "$nick" -i "$cert" >/dev/null 2>&1
        return $?
    fi

    mkdir -p "$db" 2>/dev/null || return 1
    meb_is_safe_user_dir "$home" "$db" || return 1

    if [[ ! -f "$db/cert9.db" && ! -f "$db/cert8.db" ]]; then
        certutil -d "sql:$db" -N --empty-password >/dev/null 2>&1 || true
    fi

    # Eski kaydı temizleyip güncel CA güven bayraklarıyla (CT,C,C) yeniden ekle
    certutil -d "sql:$db" -D -n "$nick" >/dev/null 2>&1 || true
    local add_ok=0
    certutil -d "sql:$db" -A -t "CT,C,C" -n "$nick" -i "$cert" >/dev/null 2>&1 || add_ok=1

    # Yedek yol: yalnızca sembolik bağ olmadığı doğrulanan dizinlere -h ile sahiplik ver
    if [[ "$user" != "root" ]] && id "$user" >/dev/null 2>&1; then
        local grp parent_dir
        grp="$(id -gn "$user" 2>/dev/null || printf '%s' "$user")"
        parent_dir="$(dirname -- "$db")"
        if meb_is_safe_user_dir "$home" "$parent_dir"; then
            chown -h "$user:$grp" "$parent_dir" 2>/dev/null || true
        fi
        if meb_is_safe_user_dir "$home" "$db"; then
            chown -hR "$user:$grp" "$db" 2>/dev/null || true
        fi
    fi
    return $add_ok
}

meb_validate_cert_file() {
    local raw_in="$1" pem_out="$2"
    if head -n 2 "$raw_in" 2>/dev/null | grep -q "BEGIN CERTIFICATE"; then
        cp -f "$raw_in" "$pem_out"
    else
        openssl x509 -inform DER -in "$raw_in" -out "$pem_out" 2>/dev/null || return 1
    fi
    local subject issuer
    subject="$(openssl x509 -in "$pem_out" -noout -subject 2>/dev/null || true)"
    issuer="$(openssl x509 -in "$pem_out" -noout -issuer 2>/dev/null || true)"
    [[ -n "$subject" ]] || return 1
    # SEC-05: Konu/yayıncı ve Basic Constraints CA:TRUE denetimi
    if ! printf '%s\n%s\n' "$subject" "$issuer" | grep -qiE "meb|fatih|eba|mill.*e[ğg]itim|egitim"; then
        return 1
    fi
    if ! openssl x509 -in "$pem_out" -noout -text 2>/dev/null | grep -A1 -i "Basic Constraints" | grep -qi "CA:TRUE"; then
        return 1
    fi
    return 0
}

meb_curl_https() {
    local out="$1" url="$2"
    curl -fsSL --proto '=https' --tlsv1.2 --retry 2 --connect-timeout 15 --max-time 45 -o "$out" "$url" 2>/dev/null \
        || curl -4 -fsSL --proto '=https' --tlsv1.2 --retry 2 --connect-timeout 15 --max-time 45 -o "$out" "$url" 2>/dev/null
}

meb_extract_pardus_deb() {
    local deb_file="$1" out_dir="$2"
    local actual_sha
    actual_sha="$(sha256sum "$deb_file" 2>/dev/null | awk '{print $1}')"
    if [[ -z "$actual_sha" || "$actual_sha" != "$PARDUS_EBA_CERTS_SHA256" ]]; then
        echo "[UYARI] Pardus eba-certs SHA-256 doğrulaması eşleşmedi; paket reddedildi." >&2
        return 1
    fi
    mkdir -p "$out_dir"
    dpkg-deb -x "$deb_file" "$out_dir" >/dev/null 2>&1 || return 1
    return 0
}

meb_write_firefox_policies() {
    local cert_paths_json="$1"
    local pdir
    for pdir in /etc/firefox/policies /etc/firefox-esr/policies; do
        mkdir -p "$pdir" 2>/dev/null || continue
        cat > "$pdir/policies.json" <<EOF
{
  "policies": {
    "Certificates": {
      "ImportEnterpriseRoots": true,
      "Install": [${cert_paths_json}]
    }
  }
}
EOF
        chmod 0644 "$pdir/policies.json" 2>/dev/null || true
    done
}

meb_install_cert() {
    need_curl || return $?
    if ! command -v openssl >/dev/null 2>&1; then
        echo "[HATA] openssl bulunamadı; sertifika doğrulanamıyor." >&2
        return 6
    fi
    ensure_dns_working

    local workdir
    workdir="$(mktemp -d /tmp/mebcert-XXXXXX)"
    # shellcheck disable=SC2064
    trap "rm -rf '$workdir'" RETURN

    local collected_dir="$workdir/valid-certs"
    mkdir -p "$collected_dir"
    local source_used=""
    local idx=0

    # Kaynak 1: Resmî MEB HTTPS (sertifika.meb.gov.tr, -k kullanılmaz)
    local raw_meb="$workdir/raw-meb.cer"
    if meb_curl_https "$raw_meb" "https://sertifika.meb.gov.tr/MEB_SERTIFIKASI.cer" && [ -s "$raw_meb" ]; then
        if meb_validate_cert_file "$raw_meb" "$collected_dir/meb-kok.crt"; then
            source_used="sertifika.meb.gov.tr (HTTPS)"
            idx=1
        fi
    fi

    # Kaynak 2: Resmî Pardus eba-certs deposu (HTTPS, sabitlenmiş SHA-256 doğrulamalı)
    # Kaynak 3: MEB okul ağı içinde ilk kurulumda HTTPS proxy engeline takılınırsa,
    #           HTTP üzerinden yalnızca birebir SHA-256 doğrulamalı Pardus eba-certs paketi indirilir.
    if [[ "$idx" -eq 0 ]]; then
        local deb_tmp="$workdir/eba-certs.deb"
        local deb_ok=0
        if meb_curl_https "$deb_tmp" "$PARDUS_EBA_CERTS_URL_HTTPS" && [ -s "$deb_tmp" ]; then
            if meb_extract_pardus_deb "$deb_tmp" "$workdir/eba-root"; then
                deb_ok=1
                source_used="Pardus deposu eba-certs (HTTPS + SHA-256)"
            fi
        fi
        if [[ "$deb_ok" -eq 0 ]]; then
            rm -rf "$deb_tmp" "$workdir/eba-root" 2>/dev/null || true
            if curl -4 -fsSL --retry 2 --connect-timeout 15 --max-time 45 -o "$deb_tmp" "$PARDUS_EBA_CERTS_URL_HTTP" 2>/dev/null \
                || curl -fsSL --retry 2 --connect-timeout 15 --max-time 45 -o "$deb_tmp" "$PARDUS_EBA_CERTS_URL_HTTP" 2>/dev/null; then
                if [ -s "$deb_tmp" ] && meb_extract_pardus_deb "$deb_tmp" "$workdir/eba-root"; then
                    deb_ok=1
                    source_used="Pardus deposu eba-certs (SHA-256 sabitlenmiş)"
                fi
            fi
        fi
        if [[ "$deb_ok" -eq 1 ]]; then
            local f
            while IFS= read -r -d '' f; do
                local out_name="meb-kok.crt"
                [[ "$idx" -gt 0 ]] && out_name="meb-eba-${idx}.crt"
                if meb_validate_cert_file "$f" "$collected_dir/$out_name"; then
                    idx=$((idx + 1))
                fi
            done < <(find "$workdir/eba-root" -type f \( -iname '*.crt' -o -iname '*.cer' -o -iname '*.pem' \) -print0 2>/dev/null)
        fi
    fi

    # Kaynak 4: Resmî MEB yedek .zip arşivi (sertifika.meb.gov.tr HTTPS)
    if [[ "$idx" -eq 0 ]]; then
        local zip_meb="$workdir/meb.zip"
        if meb_curl_https "$zip_meb" "https://sertifika.meb.gov.tr/MEB_SERTIFIKASI.zip" && [ -s "$zip_meb" ]; then
            if command -v unzip >/dev/null 2>&1; then
                unzip -p "$zip_meb" MEB_SERTIFIKASI.cer 2>/dev/null | head -c 65536 > "$raw_meb" || true
            elif command -v python3 >/dev/null 2>&1; then
                python3 -c 'import sys, zipfile
with zipfile.ZipFile(sys.argv[1]) as zf:
    for n in zf.namelist():
        if n.lower().endswith(".cer") or n.lower().endswith(".crt"):
            with zf.open(n) as src, open(sys.argv[2], "wb") as dst:
                dst.write(src.read(65536))
            break' "$zip_meb" "$raw_meb" 2>/dev/null || true
            fi
            if [ -s "$raw_meb" ] && meb_validate_cert_file "$raw_meb" "$collected_dir/meb-kok.crt"; then
                source_used="sertifika.meb.gov.tr (MEB_SERTIFIKASI.zip HTTPS)"
                idx=1
            fi
        fi
    fi

    if [[ "$idx" -eq 0 ]]; then
        echo "[HATA] MEB kök sertifikası ne sertifika.meb.gov.tr ne de Pardus eba-certs deposundan doğrulanarak alınamadı. Ağ bağlantısını kontrol edin." >&2
        return 6
    fi

    # 1. Sistem CA deposu (/usr/local/share/ca-certificates) ve p11-kit
    mkdir -p /usr/local/share/ca-certificates
    local installed_paths=()
    local cert_f base_f dst_f
    for cert_f in "$collected_dir"/*.crt; do
        [ -f "$cert_f" ] || continue
        base_f="$(basename "$cert_f")"
        dst_f="/usr/local/share/ca-certificates/$base_f"
        cp -f "$cert_f" "$dst_f"
        chmod 0644 "$dst_f"
        installed_paths+=("$dst_f")
        if command -v trust >/dev/null 2>&1; then
            trust anchor --store "$dst_f" >/dev/null 2>&1 || true
        fi
    done
    /usr/sbin/update-ca-certificates >/dev/null 2>&1 || update-ca-certificates >/dev/null 2>&1 || true

    # 2. Firefox / Firefox ESR kurumsal sertifika politikası
    local json_list=""
    for dst_f in "${installed_paths[@]}"; do
        [ -n "$json_list" ] && json_list="${json_list}, "
        json_list="${json_list}\"${dst_f}\""
    done
    meb_write_firefox_policies "$json_list"

    # 3. Tarayıcı NSS veritabanları (Brave/Chromium ~/.pki/nssdb + mevcut Firefox profilleri)
    local injected=0
    if command -v certutil >/dev/null 2>&1; then
        local home user n_idx nick prof
        for home in /home/* /root; do
            [[ ! -L "$home" && -d "$home" ]] || continue
            user="$(basename -- "$home")"
            n_idx=0
            for dst_f in "${installed_paths[@]}"; do
                nick="MEB"
                [[ "$n_idx" -gt 0 ]] && nick="MEB-${n_idx}"
                if meb_inject_nss "$home" "$home/.pki/nssdb" "$user" "$dst_f" "$nick"; then
                    injected=1
                fi
                for prof in "$home"/.mozilla/firefox/*.default*; do
                    [[ ! -L "$prof" && -d "$prof" ]] || continue
                    meb_inject_nss "$home" "$prof" "$user" "$dst_f" "$nick" || true
                done
                n_idx=$((n_idx + 1))
            done
        done
    else
        echo "[UYARI] certutil (libnss3-tools) yok; tarayıcı NSS kurulumu atlandı, sistem deposu ve Firefox politikası kuruldu." >&2
    fi

    local primary_subject
    primary_subject="$(openssl x509 -in "${installed_paths[0]}" -noout -subject 2>/dev/null || echo 'MEB')"
    echo "[AYAZ] MEB kök sertifikası kuruldu (${#installed_paths[@]} sertifika, kaynak: ${source_used}, özne: ${primary_subject})."
    if [[ "$injected" == "1" ]]; then
        echo "[AYAZ] Sistem CA, Brave/Chromium NSS ve Firefox politikalarına işlendi."
    else
        echo "[AYAZ] Sistem CA ve Firefox politikalarına işlendi."
    fi
    return 0
}

meb_remove_cert() {
    local removed=0
    local f
    for f in /usr/local/share/ca-certificates/meb-kok.crt /usr/local/share/ca-certificates/meb-eba-*.crt; do
        if [[ -f "$f" ]]; then
            if command -v trust >/dev/null 2>&1; then
                trust anchor --remove "$f" >/dev/null 2>&1 || true
            fi
            rm -f "$f"
            removed=1
        fi
    done
    /usr/sbin/update-ca-certificates --fresh >/dev/null 2>&1 \
        || update-ca-certificates --fresh >/dev/null 2>&1 \
        || update-ca-certificates >/dev/null 2>&1 || true

    for f in /etc/firefox/policies/policies.json /etc/firefox-esr/policies/policies.json; do
        if [[ -f "$f" ]] && grep -q "meb-kok.crt" "$f" 2>/dev/null; then
            rm -f "$f"
            removed=1
        fi
    done

    if command -v certutil >/dev/null 2>&1; then
        local home user db nick
        for home in /home/* /root; do
            [[ ! -L "$home" && -d "$home" ]] || continue
            user="$(basename -- "$home")"
            for db in "$home/.pki/nssdb" "$home"/.mozilla/firefox/*.default*; do
                meb_is_safe_user_dir "$home" "$db" || continue
                [[ -d "$db" ]] || continue
                for nick in MEB MEB-1 MEB-2 MEB-3; do
                    if [[ "$user" != "root" ]] && id "$user" >/dev/null 2>&1 && command -v runuser >/dev/null 2>&1; then
                        if runuser -u "$user" -- certutil -d "sql:$db" -D -n "$nick" >/dev/null 2>&1; then
                            removed=1
                        fi
                    elif certutil -d "sql:$db" -D -n "$nick" >/dev/null 2>&1; then
                        removed=1
                    fi
                done
            done
        done
    fi

    if [[ "$removed" == "1" ]]; then
        echo "[AYAZ] MEB kök sertifikası sistemden ve tarayıcı depolarından kaldırıldı."
    else
        echo "[AYAZ] Kaldırılacak MEB sertifikası kaydı bulunamadı."
    fi
    return 0
}

# ---------------------------------------------------------------------
# KURTARMA NOKTALARΙ (snapshot)
# ---------------------------------------------------------------------
SNAP_BASE="/var/backups/ankora-snapshots"

snap_meta_python() { # $1=op(add|remove) $2=id $3=ad $4=date_str $5=timestamp $6=size $7=size_human $8=is_btrfs(0|1)
    python3 - "$@" <<'PYEOF'
import json, os, sys
path = '/var/backups/ankora-snapshots/snapshots.json'
op, sid = sys.argv[1], sys.argv[2]
snaps = []
if os.path.exists(path):
    try:
        with open(path) as f:
            snaps = json.load(f)
        if not isinstance(snaps, list):
            snaps = []
    except Exception:
        snaps = []
snaps = [s for s in snaps if isinstance(s, dict) and s.get('id') != sid]
entry = None
if op == 'add':
    is_btrfs = len(sys.argv) > 8 and sys.argv[8] == '1'
    entry = {
        'id': sid,
        'name': sys.argv[3],
        'date_str': sys.argv[4],
        'timestamp': int(sys.argv[5]),
        'size_bytes': int(sys.argv[6]),
        'size_human': sys.argv[7],
        'is_btrfs': is_btrfs,
    }
    snaps.append(entry)
with open(path, 'w') as f:
    json.dump(snaps, f, ensure_ascii=False, indent=1)
os.chmod(path, 0o644)
if entry:
    print(json.dumps(entry, ensure_ascii=False))
PYEOF
}

snapshot_create() { # $1 = ad
    local raw="$1"
    if [[ -z "$raw" ]]; then
        echo "[HATA] Kullanım: snapshot-create <ad>" >&2
        return 2
    fi
    local clean
    clean="$(printf '%s' "$raw" | tr -cd 'a-zA-Z0-9_-')"
    [[ -n "$clean" ]] || clean="Snapshot"
    local now id dir
    now="$(date +%s)"
    id="${now}_${clean}"
    dir="$SNAP_BASE/$id"
    mkdir -p "$dir"
    chmod 0755 "$SNAP_BASE"
    chmod 0700 "$dir"
    /usr/bin/dpkg --get-selections > "$dir/packages.list" 2>/dev/null || true
    /bin/tar -czf "$dir/etc-backup.tar.gz" --exclude=/etc/mtab --exclude=etc/shadow* --exclude=etc/gshadow* --exclude=etc/sudoers.d/* -C / etc 2>/dev/null || true
    if [ ! -s "$dir/etc-backup.tar.gz" ]; then
        echo "[HATA] /etc arşivi oluşturulamadı." >&2
        return 7
    fi
    chmod 0600 "$dir/etc-backup.tar.gz"
    local is_btrfs=0
    if command -v findmnt >/dev/null 2>&1 && command -v btrfs >/dev/null 2>&1; then
        local root_fs
        root_fs="$(findmnt -n -o FSTYPE / 2>/dev/null || true)"
        if [[ "$root_fs" == "btrfs" ]]; then
            if btrfs subvolume snapshot -r / "$dir/rootfs" >/dev/null 2>&1; then
                is_btrfs=1
                if [[ -x /etc/grub.d/41_snapshots-btrfs ]] && command -v update-grub >/dev/null 2>&1; then
                    update-grub >/dev/null 2>&1 || true
                fi
            fi
        fi
    fi
    local size_bytes size_human date_str
    size_bytes="$(stat -c '%s' "$dir/etc-backup.tar.gz" 2>/dev/null || echo 0)"
    date_str="$(date '+%Y-%m-%d %H:%M')"
    size_human="$(awk -v b="$size_bytes" 'BEGIN{printf (b<1048576) ? int(b/1024)" KB" : sprintf("%.1f MB", b/1048576)}')"
    snap_meta_python add "$id" "$clean" "$date_str" "$now" "$size_bytes" "$size_human" "$is_btrfs"
}

snapshot_restore() { # $1 = kimlik
    local sid="$1"
    if [[ -z "$sid" || ! "$sid" =~ ^[a-zA-Z0-9_-]+$ ]]; then
        echo "[HATA] Geçersiz snapshot kimliği" >&2
        return 2
    fi
    local dir
    dir="$SNAP_BASE/$sid"
    if [[ ! -d "$dir" || ! -s "$dir/etc-backup.tar.gz" ]]; then
        echo "[HATA] Snapshot bulunamadı: $sid" >&2
        return 7
    fi
    if ! /bin/tar -xzf "$dir/etc-backup.tar.gz" -C /; then
        echo "[HATA] /etc geri yükleme başarısız oldu." >&2
        return 8
    fi
    echo "[AYAZ] Kurtarma noktası geri yüklendi: $sid (/etc önceki haline döndü)"
}

snapshot_delete() { # $1 = kimlik
    local sid="$1"
    if [[ -z "$sid" || ! "$sid" =~ ^[a-zA-Z0-9_-]+$ ]]; then
        echo "[HATA] Geçersiz snapshot kimliği" >&2
        return 2
    fi
    local dir
    dir="$SNAP_BASE/$sid"
    if [[ -d "$dir/rootfs" ]] && command -v btrfs >/dev/null 2>&1; then
        btrfs subvolume delete "$dir/rootfs" >/dev/null 2>&1 || true
    fi
    if [[ -d "$dir" ]]; then
        rm -rf "$dir"
    fi
    snap_meta_python remove "$sid"
    echo "[AYAZ] Kurtarma noktası silindi: $sid"
}

run_snapshot_action() { # $1 = eylem, $2 = argüman
    case "$1" in
        snapshot-create)  snapshot_create "$2" ;;
        snapshot-restore) snapshot_restore "$2" ;;
        snapshot-delete)  snapshot_delete "$2" ;;
    esac
}

# ---------------------------------------------------------------------
# SİSTEM AYARLARI VE DONANIM YARDIMCILARI (Kurulu Sistem NOPASSWD Desteği)
# ---------------------------------------------------------------------
helper_set_timezone() {
    local tz="${1:-}"
    if [[ -z "$tz" || "$tz" == *".."* || "$tz" == /* || ${#tz} -gt 64 || ! "$tz" =~ ^[A-Za-z0-9/_+-]+$ ]]; then
        echo "[HATA] Geçersiz saat dilimi biçimi: '$tz'" >&2
        return 2
    fi
    if [[ ! -f "/usr/share/zoneinfo/$tz" ]]; then
        echo "[HATA] Saat dilimi sistemde bulunamadı: '/usr/share/zoneinfo/$tz'" >&2
        return 2
    fi
    if [ -d /run/systemd/system ] && command -v timedatectl >/dev/null 2>&1; then
        timedatectl set-timezone "$tz" >/dev/null 2>&1 || true
    fi
    printf '%s\n' "$tz" > /etc/timezone
    ln -sf "/usr/share/zoneinfo/$tz" /etc/localtime
    DEBIAN_FRONTEND=noninteractive dpkg-reconfigure -f noninteractive tzdata >/dev/null 2>&1 || true
    echo "Saat dilimi: $tz"
}

helper_set_keyboard() {
    local lay="${1:-}"
    case "$lay" in
        tr|tr_f|us|de|fr|gb) ;;
        *)
            echo "[HATA] Desteklenmeyen klavye düzeni: '$lay'" >&2
            return 2
            ;;
    esac
    local xkb_lay="$lay"
    local xkb_var=""
    if [[ "$lay" == "tr_f" ]]; then
        xkb_lay="tr"
        xkb_var="f"
    fi
    cat > /etc/default/keyboard <<EOF
XKBMODEL="pc105"
XKBLAYOUT="$xkb_lay"
XKBVARIANT="$xkb_var"
XKBOPTIONS=""
BACKSPACE="guess"
EOF
    if [ -d /run/systemd/system ] && command -v localectl >/dev/null 2>&1; then
        localectl set-x11-keymap "$xkb_lay" pc105 "$xkb_var" >/dev/null 2>&1 || true
    fi
    command -v setupcon >/dev/null 2>&1 && setupcon -k --force >/dev/null 2>&1 || true
    if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then
        systemctl restart console-setup.service >/dev/null 2>&1 || true
    else
        service console-setup restart >/dev/null 2>&1 || true
    fi
    echo "Klavye: $lay (kalıcı)"
}

helper_set_language() {
    local lang="${1:-}"
    case "$lang" in
        tr_TR.UTF-8|en_US.UTF-8) ;;
        *)
            echo "[HATA] Desteklenmeyen sistem dili: '$lang'" >&2
            return 2
            ;;
    esac
    local short="${lang%%.*}"
    local prefix="${short%%_*}"
    # LC_ALL zorlanmaz: kullanıcı oturumunda ve tekil araçlarda LANG/LANGUAGE esnekliği korunur
    cat > /etc/default/locale <<EOF
LANG=$lang
LANGUAGE=$short:$prefix
EOF
    chmod 0644 /etc/default/locale 2>/dev/null || true
    cp -f /etc/default/locale /etc/locale.conf 2>/dev/null || true
    chmod 0644 /etc/locale.conf 2>/dev/null || true
    if [ -f /etc/environment ]; then
        sed -i -E '/^(LANG|LANGUAGE|LC_ALL)=/d' /etc/environment 2>/dev/null || true
        printf 'LANG=%s\nLANGUAGE=%s:%s\n' "$lang" "$short" "$prefix" >> /etc/environment
    fi
    if [ -d /run/systemd/system ] && command -v localectl >/dev/null 2>&1; then
        localectl set-locale "LANG=$lang" "LANGUAGE=$short:$prefix" >/dev/null 2>&1 || true
    fi
    command -v update-locale >/dev/null 2>&1 && update-locale --no-checks "LANG=$lang" "LANGUAGE=$short:$prefix" >/dev/null 2>&1 || true
    command -v locale-gen >/dev/null 2>&1 && locale-gen "$lang" tr_TR.UTF-8 en_US.UTF-8 >/dev/null 2>&1 || true
    echo "Sistem dili: $lang"
}

helper_sync_ntp() {
    ensure_dns_working
    sync_clock_if_needed
    command -v chronyc >/dev/null 2>&1 && timeout 3 chronyc -a makestep >/dev/null 2>&1 || true
    command -v ntpdate >/dev/null 2>&1 && timeout 4 ntpdate -u pool.ntp.org >/dev/null 2>&1 || true
    date '+%Y-%m-%d %H:%M:%S %Z'
}

helper_drop_caches() {
    sync
    echo 3 > /proc/sys/vm/drop_caches 2>/dev/null || true
    echo 1 > /proc/sys/vm/compact_memory 2>/dev/null || true
    if [[ -w /sys/block/zram0/compact ]]; then
        echo 1 > /sys/block/zram0/compact 2>/dev/null || true
    fi
    echo "OK"
}

helper_set_brightness() {
    local pct="${1:-}"
    if [[ ! "$pct" =~ ^[0-9]+$ ]] || [[ "$pct" -lt 5 || "$pct" -gt 100 ]]; then
        echo "[HATA] Geçersiz parlaklık yüzdesi (5-100): '$pct'" >&2
        return 2
    fi
    local bl max val applied=0
    for bl in /sys/class/backlight/intel_backlight /sys/class/backlight/amdgpu_bl* /sys/class/backlight/nvidia_* /sys/class/backlight/*; do
        [[ -d "$bl" && -r "$bl/max_brightness" && -w "$bl/brightness" ]] || continue
        max="$(cat "$bl/max_brightness" 2>/dev/null || echo 0)"
        [[ "$max" =~ ^[0-9]+$ && "$max" -gt 0 ]] || continue
        val=$(( (max * pct) / 100 ))
        [[ "$val" -lt 1 ]] && val=1
        if printf '%s' "$val" > "$bl/brightness" 2>/dev/null; then
            applied=1
            break
        fi
    done
    if [[ "$applied" -eq 0 ]]; then
        echo "[HATA] Donanım arka ışık aygıtı (/sys/class/backlight) bulunamadı." >&2
        return 1
    fi
    echo "OK:${pct}"
}

helper_set_power_profile() {
    local prof="${1:-}"
    local gov="" epp=""
    case "$prof" in
        performance) gov="performance"; epp="performance" ;;
        balanced|schedutil|ondemand|conservative)
            gov="schedutil"
            if [[ -r /sys/devices/system/cpu/cpu0/cpufreq/scaling_available_governors ]]; then
                local avail
                avail="$(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_available_governors 2>/dev/null || true)"
                for cand in schedutil ondemand conservative; do
                    if [[ "$avail" == *"$cand"* ]]; then
                        gov="$cand"
                        break
                    fi
                done
            fi
            epp="balance_performance"
            ;;
        powersave) gov="powersave"; epp="power" ;;
        *)
            echo "[HATA] Geçersiz güç profili: '$prof' (performance|balanced|powersave)" >&2
            return 2
            ;;
    esac
    local p applied=0
    for p in /sys/devices/system/cpu/cpu[0-9]*/cpufreq/scaling_governor; do
        [[ -w "$p" ]] || continue
        if printf '%s' "$gov" > "$p" 2>/dev/null; then
            applied=1
        fi
    done
    for p in /sys/devices/system/cpu/cpu[0-9]*/cpufreq/energy_performance_preference; do
        [[ -w "$p" ]] || continue
        printf '%s' "$epp" > "$p" 2>/dev/null || true
    done
    if command -v tlp >/dev/null 2>&1; then
        if [[ "$prof" == "powersave" ]]; then
            tlp bat >/dev/null 2>&1 || true
        else
            tlp ac >/dev/null 2>&1 || true
        fi
    fi
    if [[ "$applied" -eq 0 ]]; then
        echo "[UYARI] Bu işlemcide cpufreq governor yazılamadı ($gov)." >&2
    fi
    echo "OK:${gov}"
}

helper_set_charge_limit() {
    local limit="${1:-}"
    if [[ ! "$limit" =~ ^[0-9]+$ ]] || [[ "$limit" -lt 60 || "$limit" -gt 100 ]]; then
        echo "[HATA] Geçersiz pil şarj eşiği (60-100): '$limit'" >&2
        return 2
    fi
    local applied=0 bat cm
    for bat in /sys/class/power_supply/BAT*; do
        [[ -d "$bat" ]] || continue
        if [[ -w "$bat/charge_control_end_threshold" ]]; then
            printf '%s' "$limit" > "$bat/charge_control_end_threshold" 2>/dev/null && applied=1
        elif [[ -w "$bat/charge_stop_threshold" ]]; then
            printf '%s' "$limit" > "$bat/charge_stop_threshold" 2>/dev/null && applied=1
        fi
    done
    for cm in /sys/bus/platform/drivers/ideapad_acpi/VPC*/conservation_mode; do
        [[ -w "$cm" ]] || continue
        if [[ "$limit" -lt 95 ]]; then
            printf '1' > "$cm" 2>/dev/null && applied=1
        else
            printf '0' > "$cm" 2>/dev/null && applied=1
        fi
    done
    mkdir -p /etc/ankora
    printf 'CHARGE_LIMIT=%s\n' "$limit" > /etc/ankora/battery-limit.conf
    chmod 0644 /etc/ankora/battery-limit.conf
    if [[ "$applied" -eq 0 ]]; then
        echo "[HATA] Bu dizüstü donanımı Linux pil şarj eşiği arayüzünü desteklemiyor." >&2
        return 1
    fi
    echo "Pil şarj sınırı %${limit} olarak ayarlandı ve kalıcı kaydedildi."
}

helper_driver_install() {
    local drv="${1:-}"
    export DEBIAN_FRONTEND=noninteractive
    ensure_dns_working
    ensure_apt_dirs
    local pkgs=()
    case "$drv" in
        nvidia-driver)
            pkgs=(linux-headers-amd64 nvidia-driver firmware-misc-nonfree)
            ;;
        nvidia-open)
            pkgs=(linux-headers-amd64 nvidia-open-kernel-dkms nvidia-driver firmware-misc-nonfree)
            ;;
        intel-microcode)
            pkgs=(intel-microcode)
            ;;
        amd64-microcode)
            pkgs=(amd64-microcode)
            ;;
        wifi-firmware)
            pkgs=(firmware-iwlwifi firmware-realtek firmware-atheros firmware-brcm80211 firmware-misc-nonfree)
            ;;
        bluetooth-firmware)
            pkgs=(bluez firmware-realtek firmware-atheros firmware-misc-nonfree)
            ;;
        pipewire-audio)
            pkgs=(pipewire pipewire-pulse pipewire-alsa wireplumber libspa-0.2-bluetooth)
            ;;
        gaming-stack)
            enable_i386_multiarch || true
            pkgs=(gamemode mesa-vulkan-drivers libvulkan1 vulkan-tools mangohud libvulkan1:i386 mesa-vulkan-drivers:i386)
            ;;
        windows-compat)
            enable_i386_multiarch || true
            pkgs=(
                wine wine64 wine32:i386 libwine:i386 winetricks cabextract 7zip
                libvulkan1 libvulkan1:i386 mesa-vulkan-drivers mesa-vulkan-drivers:i386
                dxvk fonts-wine fonts-liberation2 fonts-liberation
                fonts-crosextra-carlito fonts-crosextra-caladea zenity
            )
            ;;
        printer-drivers)
            pkgs=(cups cups-client printer-driver-gutenprint system-config-printer hplip)
            ;;
        touch-modules)
            modprobe hid_multitouch 2>/dev/null || true
            modprobe usbtouchscreen 2>/dev/null || true
            udevadm control --reload-rules 2>/dev/null || true
            udevadm trigger --subsystem-match=input 2>/dev/null || true
            echo "Dokunmatik çekirdek modülleri ve udev kuralları yenilendi."
            return 0
            ;;
        eta-touchdrv)
            vendor_eta_touchdrv
            return $?
            ;;
        *)
            echo "[HATA] İzin verilmeyen sürücü kimliği: '$drv'" >&2
            return 2
            ;;
    esac
    safe_apt_update >/dev/null 2>&1 || true
    local avail_pkgs=()
    local p
    for p in "${pkgs[@]}"; do
        if /usr/bin/apt-cache show "$p" >/dev/null 2>&1; then
            avail_pkgs+=("$p")
        fi
    done
    if [[ "${#avail_pkgs[@]}" -eq 0 ]]; then
        echo "[HATA] '${drv}' için uygun depo paketi bulunamadı (non-free / non-free-firmware depolarını kontrol edin)." >&2
        return 5
    fi
    safe_apt_get -o Dpkg::Options::="--force-confdef" -o Dpkg::Options::="--force-confold" install -y --no-install-recommends -- "${avail_pkgs[@]}"
    /usr/bin/apt-get clean >/dev/null 2>&1 || true
    echo "Sürücü kurulumu tamamlandı (${avail_pkgs[*]}). Değişikliklerin etkinleşmesi için yeniden başlatın."
}

helper_suspend() {
    if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1 && systemctl suspend >/dev/null 2>&1; then
        return 0
    fi
    if command -v loginctl >/dev/null 2>&1 && loginctl suspend >/dev/null 2>&1; then
        return 0
    fi
    if command -v pm-suspend >/dev/null 2>&1 && pm-suspend >/dev/null 2>&1; then
        return 0
    fi
    if [[ -w /sys/power/state ]]; then
        printf 'mem' > /sys/power/state
        return $?
    fi
    echo "[HATA] Askıya alma aracı (systemctl/loginctl/pm-suspend) kullanılamıyor." >&2
    return 1
}

validate_usb_block_device() {
    local dev="${1:-}"
    if [[ -z "$dev" || ! "$dev" =~ ^/dev/(sd[a-z]+|vd[a-z]+|nvme[0-9]+n[0-9]+|mmcblk[0-9]+)$ ]]; then
        echo "[HATA] Geçersiz blok aygıtı yolu: '$dev'" >&2
        return 2
    fi
    if [[ ! -b "$dev" ]]; then
        echo "[HATA] Hedef blok aygıtı bulunamadı: '$dev'" >&2
        return 2
    fi
    local dev_base="${dev#/dev/}"
    local removable tran sys_path
    removable="$(cat "/sys/block/${dev_base}/removable" 2>/dev/null || echo 0)"
    tran="$(lsblk -ndo TRAN "$dev" 2>/dev/null | head -n 1 || echo "")"
    sys_path="$(/usr/bin/readlink -f "/sys/block/${dev_base}" 2>/dev/null || echo "")"
    if [[ "$removable" != "1" && "${tran,,}" != "usb" && "$sys_path" != *"/usb"* ]]; then
        echo "[HATA] Güvenlik İlkesi İhlali: '$dev' çıkarılabilir bir USB aygıtı değil (Dahili sabit disklere yazma/biçimlendirme engellendi)." >&2
        return 3
    fi
    local mnt src
    for mnt in / /boot /boot/efi /home /var /usr /etc /run/live/medium /lib/live/mount/medium; do
        src="$(findmnt -n -o SOURCE "$mnt" 2>/dev/null || true)"
        if [[ -n "$src" && "$src" == "$dev"* ]]; then
            echo "[HATA] Kritik Güvenlik Uyarısı: Sistem veya canlı önyükleme diski ($dev) üzerine yazma engellendi!" >&2
            return 3
        fi
    done
    if grep -q "^${dev}" /proc/swaps 2>/dev/null; then
        echo "[HATA] Kritik Güvenlik Uyarısı: Aktif takas alanı (swap) içeren disk ($dev) üzerine yazma engellendi!" >&2
        return 3
    fi
    return 0
}

helper_usb_flash() {
    local iso_path="${1:-}"
    local target_dev="${2:-}"
    if [[ -z "$iso_path" || ! -f "$iso_path" || -L "$iso_path" ]]; then
        echo "[HATA] Geçerli bir ISO dosyası bulunamadı: '$iso_path'" >&2
        return 2
    fi
    local real_iso
    real_iso="$(/usr/bin/readlink -f -- "$iso_path" 2>/dev/null || true)"
    if [[ -z "$real_iso" || ! -f "$real_iso" ]]; then
        echo "[HATA] ISO dosya yolu doğrulanamadı: '$iso_path'" >&2
        return 2
    fi
    case "${real_iso,,}" in
        *.iso|*.img) ;;
        *)
            echo "[HATA] Güvenlik: Yalnızca .iso veya .img kalıp dosyaları yazdırılabilir." >&2
            return 2
            ;;
    esac
    case "$real_iso" in
        /etc/*|/boot/*|/root/*|/var/*|/usr/*|/bin/*|/sbin/*|/lib/*|/proc/*|/sys/*|/dev/*)
            echo "[HATA] Güvenlik İlkesi İhlali: Sistem dizinindeki dosya ISO olarak yazdırılamaz." >&2
            return 3
            ;;
    esac
    validate_usb_block_device "$target_dev" || return $?
    umount -f "$target_dev" 2>/dev/null || true
    while read -r dev _; do
        if [[ "$dev" == "$target_dev"* ]]; then
            umount -f "$dev" 2>/dev/null || true
        fi
    done < /proc/mounts
    dd "if=$real_iso" "of=$target_dev" bs=4M status=none conv=fsync
    sync
    echo "ISO başarıyla yazdırıldı: $target_dev"
}

helper_usb_format() {
    local target_dev="${1:-}"
    local fs_type="${2:-vfat}"
    local raw_label="${3:-ANKORA}"
    validate_usb_block_device "$target_dev" || return $?
    local clean_label
    clean_label="$(printf '%s' "$raw_label" | tr -cd 'a-zA-Z0-9_-')"
    [[ -n "$clean_label" ]] || clean_label="ANKORA"

    umount -f "$target_dev" 2>/dev/null || true
    while read -r dev _; do
        if [[ "$dev" == "$target_dev"* ]]; then
            umount -f "$dev" 2>/dev/null || true
        fi
    done < /proc/mounts

    case "${fs_type,,}" in
        vfat|fat32)
            mkfs.vfat -F 32 -n "${clean_label:0:11}" "$target_dev"
            ;;
        ext4)
            mkfs.ext4 -F -L "${clean_label:0:16}" "$target_dev"
            ;;
        ntfs)
            mkfs.ntfs -Q -L "${clean_label:0:32}" "$target_dev"
            ;;
        *)
            echo "[HATA] Desteklenmeyen dosya sistemi: '$fs_type'" >&2
            return 2
            ;;
    esac
    sync
    echo "$target_dev başarıyla ${fs_type^^} olarak biçimlendirildi."
}

helper_apt_update() {
    safe_apt_update
}

helper_apt_list_upgradable() {
    safe_apt_update >/dev/null 2>&1 || true
    LC_ALL=C LANG=C /usr/bin/apt list --upgradable 2>/dev/null | grep -v '^Listing' || true
}

helper_apt_upgrade() {
    /usr/bin/dpkg --configure -a >/dev/null 2>&1 || true
    safe_apt_get -f install -y --no-install-recommends >/dev/null 2>&1 || true
    safe_apt_get -o Dpkg::Options::="--force-confdef" -o Dpkg::Options::="--force-confold" upgrade -y --with-new-pkgs --no-install-recommends
    /usr/bin/apt-get clean >/dev/null 2>&1 || true
    if [[ -x /usr/local/sbin/ankora-sync-base-files ]]; then
        /usr/local/sbin/ankora-sync-base-files --quiet >/dev/null 2>&1 || true
    fi
    if [[ -x /usr/local/sbin/ankora-ensure-default-session ]]; then
        /usr/local/sbin/ankora-ensure-default-session >/dev/null 2>&1 || true
    fi
}

helper_apt_full_upgrade() {
    /usr/bin/dpkg --configure -a >/dev/null 2>&1 || true
    safe_apt_get -f install -y --no-install-recommends >/dev/null 2>&1 || true
    local sim_out
    sim_out=$(LC_ALL=C LANG=C /usr/bin/apt-get -s dist-upgrade 2>/dev/null || true)
    if printf '%s\n' "$sim_out" | grep -qE '^Remv (ayaz-de|openbox|lightdm|systemd|systemd-sysv|sysvinit-core|xserver-xorg-core)\b'; then
        echo "[UYARI] Tam yükseltme temel masaüstü bileşenini kaldıracağı için güvenli yükseltme (upgrade --with-new-pkgs) uygulanıyor." >&2
        safe_apt_get -o Dpkg::Options::="--force-confdef" -o Dpkg::Options::="--force-confold" upgrade -y --with-new-pkgs --no-install-recommends
    else
        safe_apt_get -o Dpkg::Options::="--force-confdef" -o Dpkg::Options::="--force-confold" dist-upgrade -y --no-install-recommends
    fi
    /usr/bin/apt-get clean >/dev/null 2>&1 || true
    if [[ -x /usr/local/sbin/ankora-sync-base-files ]]; then
        /usr/local/sbin/ankora-sync-base-files --quiet >/dev/null 2>&1 || true
    fi
    if [[ -x /usr/local/sbin/ankora-ensure-default-session ]]; then
        /usr/local/sbin/ankora-ensure-default-session >/dev/null 2>&1 || true
    fi
}

# ---------------------------------------------------------------------
# EYLEM YÖNLENDİRİCİSİ (ACTION DISPATCHER)
# ---------------------------------------------------------------------
require_argc() {
    local min_n="$1" max_n="$2" actual="$3"
    if [[ "$actual" -lt "$min_n" || "$actual" -gt "$max_n" ]]; then
        echo "[HATA] Güvenlik İlkesi: '$ACTION' işlemi için geçersiz argüman sayısı ($actual)." >&2
        exit 2
    fi
}

if [[ "$ACTION" == "mebcert" ]]; then
    require_argc 1 1 "$#"
    meb_install_cert
    exit $?
fi

if [[ "$ACTION" == "mebcert-remove" ]]; then
    require_argc 1 1 "$#"
    meb_remove_cert
    exit $?
fi

if [[ "$ACTION" == "snapshot-create" || "$ACTION" == "snapshot-restore" || "$ACTION" == "snapshot-delete" ]]; then
    require_argc 2 2 "$#"
    run_snapshot_action "$ACTION" "$PKG"
    exit $?
fi

case "$ACTION" in
    set-timezone)
        require_argc 2 2 "$#"
        helper_set_timezone "$PKG"
        exit $?
        ;;
    set-keyboard)
        require_argc 2 2 "$#"
        helper_set_keyboard "$PKG"
        exit $?
        ;;
    set-language)
        require_argc 2 2 "$#"
        helper_set_language "$PKG"
        exit $?
        ;;
    sync-ntp)
        require_argc 1 1 "$#"
        helper_sync_ntp
        exit $?
        ;;
    drop-caches)
        require_argc 1 1 "$#"
        helper_drop_caches
        exit $?
        ;;
    set-brightness)
        require_argc 2 2 "$#"
        helper_set_brightness "$PKG"
        exit $?
        ;;
    set-power-profile)
        require_argc 2 2 "$#"
        helper_set_power_profile "$PKG"
        exit $?
        ;;
    set-charge-limit)
        require_argc 2 2 "$#"
        helper_set_charge_limit "$PKG"
        exit $?
        ;;
    driver-install)
        require_argc 2 2 "$#"
        helper_driver_install "$PKG"
        exit $?
        ;;
    suspend)
        require_argc 1 1 "$#"
        helper_suspend
        exit $?
        ;;
    usb-flash)
        require_argc 3 3 "$#"
        helper_usb_flash "$PKG" "${3:-}"
        exit $?
        ;;
    usb-format)
        require_argc 2 4 "$#"
        helper_usb_format "$PKG" "${3:-vfat}" "${4:-ANKORA}"
        exit $?
        ;;
    apt-update)
        require_argc 1 1 "$#"
        helper_apt_update
        exit $?
        ;;
    apt-list-upgradable)
        require_argc 1 1 "$#"
        helper_apt_list_upgradable
        exit $?
        ;;
    apt-upgrade)
        require_argc 1 1 "$#"
        helper_apt_upgrade
        exit $?
        ;;
    apt-full-upgrade)
        require_argc 1 1 "$#"
        helper_apt_full_upgrade
        exit $?
        ;;
esac

require_argc 2 2 "$#"

if [[ -z "$PKG" ]]; then
    echo "[HATA] Kullanım: ayaz-pkg-helper <install|remove|vendor> <paket_adi>" >&2
    exit 1
fi

if [[ "$ACTION" != "install-deb-file" ]]; then
    if [[ ! "$PKG" =~ ^[a-zA-Z0-9][a-zA-Z0-9.+_-]*$ ]]; then
        echo "[HATA] Güvenlik İlkesi İhlali: Geçersiz paket adı biçimi: '$PKG'" >&2
        exit 2
    fi
fi

if [[ "$ACTION" == "remove" ]]; then
    CRITICAL_PKGS="libc6|linux-image.*|dpkg|apt|systemd|systemd-sysv|sysvinit-core|bash|coreutils|libgtk-3-0|libwebkit2gtk.*"
    if [[ "$PKG" =~ ^($CRITICAL_PKGS)$ ]]; then
        echo "[HATA] Güvenlik: Kritik sistem bileşeni kaldırılamaz: '$PKG'" >&2
        exit 3
    fi
fi

install_verified_pardus_deb() {
    local pkg="$1"
    local url="" expected_sha=""
    case "$pkg" in
        pardus-image-writer)
            url="https://depo.pardus.org.tr/pardus/pool/main/p/pardus-image-writer/pardus-image-writer_0.9.0_all.deb"
            expected_sha="9f7e797ef27abbed624026a2317cfd64953297c3d93e7ebc97c7479e70306738"
            ;;
        pardus-usb-formatter)
            url="https://depo.pardus.org.tr/pardus/pool/main/p/pardus-usb-formatter/pardus-usb-formatter_0.7.2_all.deb"
            expected_sha="fe0505934e5a9cec2c254cfc853c6f3ee7c7fe5827a4c4df9881ccc8b4468cee"
            ;;
        *)
            return 1
            ;;
    esac
    need_net_tools
    local tmpdir tmpdeb actual_sha
    tmpdir=$(mktemp -d /tmp/ankora-pardus.XXXXXX)
    tmpdeb="$tmpdir/${pkg}.deb"
    if ! curl -fsSL --retry 2 --max-time 60 -o "$tmpdeb" "$url"; then
        rm -rf "$tmpdir"
        echo "[HATA] Resmî Pardus deposundan indirilemedi: $url" >&2
        return 1
    fi
    actual_sha=$(sha256sum "$tmpdeb" | awk '{print $1}')
    if [[ "$actual_sha" != "$expected_sha" ]]; then
        rm -rf "$tmpdir"
        echo "[HATA] Güvenlik: $pkg SHA-256 doğrulaması başarısız!" >&2
        return 1
    fi
    if ! /usr/bin/dpkg-deb --info "$tmpdeb" >/dev/null 2>&1; then
        rm -rf "$tmpdir"
        echo "[HATA] İndirilen .deb paketi bozuk: $pkg" >&2
        return 1
    fi
    if ! safe_apt_get -o Dpkg::Options::="--force-confdef" -o Dpkg::Options::="--force-confold" install -y --no-install-recommends -- "$tmpdeb"; then
        safe_apt_get -f install -y --no-install-recommends >/dev/null 2>&1 || true
        if ! safe_apt_get -o Dpkg::Options::="--force-confdef" -o Dpkg::Options::="--force-confold" install -y --no-install-recommends -- "$tmpdeb"; then
            rm -rf "$tmpdir"
            return 1
        fi
    fi
    rm -rf "$tmpdir"
    return 0
}

case "$ACTION" in
    install)
        export DEBIAN_FRONTEND=noninteractive
        ensure_dns_working
        ensure_apt_dirs
        ensure_debian_components
        /usr/bin/dpkg --configure -a >/dev/null 2>&1 || true
        rm -rf /var/lib/apt/lists/partial/* 2>/dev/null || true
        if [[ "$PKG" == "fatih-kalem" && -x /usr/bin/fatih-kalem ]]; then
            echo "[AYAZ] fatih-kalem sistemde zaten kurulu."
            exit 0
        fi
        if [[ "$PKG" == "brave-browser" ]] && ! /usr/bin/apt-cache show brave-browser >/dev/null 2>&1; then
            vendor_brave
            exit $?
        fi
        if [[ "$PKG" == "helium-bin" ]] && ! /usr/bin/apt-cache show helium-bin >/dev/null 2>&1; then
            vendor_helium
            exit $?
        fi
        if [[ "$PKG" == "antigravity" ]] && ! /usr/bin/apt-cache show antigravity >/dev/null 2>&1; then
            vendor_antigravity
            exit $?
        fi
        if [[ "$PKG" == "eta-touchdrv" ]] && ! /usr/bin/apt-cache show eta-touchdrv >/dev/null 2>&1; then
            vendor_eta_touchdrv
            exit $?
        fi
        ADDED_I386=0
        if [[ "$PKG" == "wine" || "$PKG" == "playonlinux" ]]; then
            if enable_i386_multiarch; then
                ADDED_I386=1
            fi
        fi
        UPDATED_NOW=0
        UPD_ERR=""
        if [[ "$ADDED_I386" == "1" ]] || ! compgen -G "/var/lib/apt/lists/*Packages*" >/dev/null || ! /usr/bin/apt-cache show "$PKG" >/dev/null 2>&1; then
            UPD_ERR=$(safe_apt_update 2>&1) || true
            UPDATED_NOW=1
        fi
        if [[ "$PKG" == "pardus-image-writer" || "$PKG" == "pardus-usb-formatter" ]] && ! /usr/bin/apt-cache show "$PKG" >/dev/null 2>&1; then
            install_verified_pardus_deb "$PKG" || exit 100
            /usr/bin/apt-get clean >/dev/null 2>&1 || true
            exit 0
        fi
        INSTALL_TARGETS=("$PKG")
        if [[ "$PKG" == "wine" ]] && /usr/bin/apt-cache show wine32:i386 >/dev/null 2>&1; then
            INSTALL_TARGETS+=(wine32:i386)
        fi
        if ! safe_apt_get -o Dpkg::Options::="--force-confdef" -o Dpkg::Options::="--force-confold" install -y --no-install-recommends -- "${INSTALL_TARGETS[@]}"; then
            /usr/bin/dpkg --configure -a >/dev/null 2>&1 || true
            safe_apt_get -f install -y --no-install-recommends >/dev/null 2>&1 || true
            if [[ "$UPDATED_NOW" == "0" ]]; then
                UPD_ERR=$(safe_apt_update 2>&1) || true
            fi
            if ! safe_apt_get -o Dpkg::Options::="--force-confdef" -o Dpkg::Options::="--force-confold" install -y --no-install-recommends -- "${INSTALL_TARGETS[@]}"; then
                if ! safe_apt_get -o Dpkg::Options::="--force-confdef" -o Dpkg::Options::="--force-confold" install -y -- "$PKG"; then
                    if [[ -n "$UPD_ERR" ]]; then
                        echo "[HATA] Paket listeleri yenilenemedi / ağ veya DNS hatası: $(printf '%s' "$UPD_ERR" | tail -n 4 | tr '\n' ' ')" >&2
                    fi
                    exit 100
                fi
            fi
        fi
        if [[ -x /usr/local/sbin/ankora-ensure-default-session ]]; then
            /usr/local/sbin/ankora-ensure-default-session >/dev/null 2>&1 || true
        fi
        /usr/bin/apt-get clean >/dev/null 2>&1 || true
        ;;
    install-deb-file)
        if [[ -n "${SUDO_USER:-}" && -z "${PKEXEC_UID:-}" && ! -f /etc/sudoers.d/ankora ]]; then
            echo "[HATA] Güvenlik: Kurulu sistemde yerel .deb kurulumu etkileşimli yetki (pkexec) gerektirir." >&2
            exit 6
        fi
        if [[ -L "$PKG" ]]; then
            echo "[HATA] Güvenlik: Sembolik bağ üzerinden .deb kurulumu kabul edilmez." >&2
            exit 6
        fi
        DEB_FILE="$(/usr/bin/readlink -f -- "$PKG" 2>/dev/null || true)"
        if [[ -z "$DEB_FILE" || ! -f "$DEB_FILE" || "${DEB_FILE,,}" != *.deb ]]; then
            echo "[HATA] Belirtilen .deb dosyası bulunamadı veya geçersiz: $PKG" >&2
            exit 2
        fi
        if ! /usr/bin/dpkg-deb -I "$DEB_FILE" >/dev/null 2>&1; then
            echo "[HATA] Geçersiz veya bozuk Debian paketi: $DEB_FILE" >&2
            exit 3
        fi
        safe_apt_get -o Dpkg::Options::="--force-confdef" -o Dpkg::Options::="--force-confold" install -y --no-install-recommends -- "$DEB_FILE"
        ;;
    remove)
        if [[ "$PKG" == "eta-touchdrv" ]]; then
            remove_eta_touchdrv_sysvinit
        fi
        safe_apt_get remove -y -- "$PKG"
        ;;
    vendor)
        case "$PKG" in
            brave)       vendor_brave ;;
            helium)      vendor_helium ;;
            antigravity) vendor_antigravity ;;
            eta-touchdrv) vendor_eta_touchdrv ;;
            *)
                echo "[HATA] Bilinmeyen vendor adı: '$PKG'. İzin verilenler: brave, helium, antigravity, eta-touchdrv" >&2
                exit 5
                ;;
        esac
        ;;
    *)
        echo "[HATA] Bilinmeyen işlem: '$ACTION'. Kabul edilenler: install, install-deb-file, remove, vendor, mebcert, mebcert-remove, snapshot-create, snapshot-restore, snapshot-delete, set-timezone, set-keyboard, set-language, set-brightness, set-power-profile, set-charge-limit, driver-install, sync-ntp, drop-caches, usb-flash, usb-format" >&2
        exit 4
        ;;
esac
