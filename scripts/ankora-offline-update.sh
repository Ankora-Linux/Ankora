#!/bin/bash
# ==============================================================================
# Ankora Linux — Cevrimdisi Guncelleme Hazirlayici (/usr/local/sbin/ankora-offline-update)
# Oturum acikken paketleri yalnizca indirir; Btrfs anlik goruntusunu tetikler ve
# yeniden baslatmada sessiz uygulama icin guvenli isaret dosyasi olusturur.
# Kullanim:
#   ankora-offline-update status
#   ankora-offline-update prepare
#   ankora-offline-update apply
#   ankora-offline-update clear
# ==============================================================================

set -euo pipefail
export PATH="/usr/sbin:/usr/bin:/sbin:/bin"
export DEBIAN_FRONTEND=noninteractive

STATE_DIR="/var/lib/ankora"
MARKER_FILE="${STATE_DIR}/pending-offline-update"

require_root() {
    if [ "${EUID:-$(id -u)}" -ne 0 ]; then
        echo "[HATA] Bu islem root yetkisi gerektirir." >&2
        exit 1
    fi
}

check_safe_marker() {
    if [ -L "$STATE_DIR" ] || [ -L "$MARKER_FILE" ]; then
        echo "[HATA] Guvensiz sembolik bag algilandi, islem durduruldu." >&2
        exit 1
    fi
}

cmd_status() {
    if [ -f "$MARKER_FILE" ] && [ ! -L "$MARKER_FILE" ]; then
        echo "pending"
    else
        echo "idle"
    fi
}

cmd_prepare() {
    require_root
    check_safe_marker
    mkdir -p -m 0755 "$STATE_DIR"

    apt-get update -qq
    local upgradable
    upgradable="$(apt-get -s dist-upgrade 2>/dev/null | grep -c '^Inst ' || true)"
    if [ "${upgradable:-0}" -eq 0 ]; then
        rm -f "$MARKER_FILE"
        echo "[OK] Sistem guncel; indirilecek paket yok."
        return 0
    fi

    apt-get -y --download-only dist-upgrade -qq

    if [ -x /usr/local/sbin/ankora-pre-upgrade-snap ]; then
        /usr/local/sbin/ankora-pre-upgrade-snap || true
    fi

    local tmp_marker
    tmp_marker="$(mktemp "${STATE_DIR}/.pending-offline-update.XXXXXX")"
    chmod 0644 "$tmp_marker"
    printf 'packages=%s\nprepared_at=%s\n' "$upgradable" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$tmp_marker"
    mv -f "$tmp_marker" "$MARKER_FILE"
    echo "[OK] ${upgradable} paket indirildi; bir sonraki yeniden baslatmada uygulanacak."
}

cmd_apply() {
    require_root
    check_safe_marker
    if [ ! -f "$MARKER_FILE" ]; then
        exit 0
    fi

    if command -v plymouth >/dev/null 2>&1 && plymouth --ping >/dev/null 2>&1; then
        plymouth display-message --text="Ankora Linux guncellemeleri uygulaniyor..." >/dev/null 2>&1 || true
    fi

    apt-get -y --no-download -o Dpkg::Options::="--force-confdef" -o Dpkg::Options::="--force-confold" dist-upgrade
    apt-get -y autoremove -qq || true
    rm -f "$MARKER_FILE"

    if [ -x /usr/local/sbin/ankora-boot-health ]; then
        /usr/local/sbin/ankora-boot-health refresh-grub-snapshots >/dev/null 2>&1 || true
    fi
}

cmd_clear() {
    require_root
    check_safe_marker
    rm -f "$MARKER_FILE"
    echo "[OK] Bekleyen cevrimdisi guncelleme isareti temizlendi."
}

case "${1:-status}" in
    status) cmd_status ;;
    prepare) cmd_prepare ;;
    apply) cmd_apply ;;
    clear) cmd_clear ;;
    *)
        echo "Kullanim: ankora-offline-update <status|prepare|apply|clear>" >&2
        exit 2
        ;;
esac
