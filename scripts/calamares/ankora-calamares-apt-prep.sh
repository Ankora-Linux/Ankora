#!/bin/bash
# ==============================================================================
# Ankora Linux - Calamares Chroot DNS ve Dayanikli APT Indeks Hazirlayici
# Calamares `packages` modulu oncesinde hedef chroot icindeki /etc/resolv.conf
# sagligini (kirik sembolik bag / bos DNS) onarir ve ag varsa apt-get update
# islemini yeniden deneme ve depo yalitimiyla calistirir.
# Ag kesintisi, ayna senkronu veya filtre durumunda kurulumu asla bozmaz.
# ==============================================================================
set -u

export DEBIAN_FRONTEND=noninteractive
export LC_ALL=C
export LANG=C

TARGET_ROOT="${1:-}"
if [ -z "$TARGET_ROOT" ] || [ "${TARGET_ROOT#/}" = "$TARGET_ROOT" ] || [ ! -d "$TARGET_ROOT" ]; then
    echo "[UYARI] Gecersiz hedef kok dizini; APT hazirligi atlandi." >&2
    exit 0
fi
case "$TARGET_ROOT" in
    /*../*|*/..|../*|..)
        echo "[UYARI] Guvensiz hedef kok yolu; APT hazirligi atlandi." >&2
        exit 0
        ;;
esac

# 1. Hedef chroot icinde calisan bir /etc/resolv.conf garantile
# (networkcfg follow_symlinks=False ile /run altina isaret eden kirik bag kopyalayabilir)
sync_target_resolv() {
    local tgt_resolv="${TARGET_ROOT%/}/etc/resolv.conf"
    local has_real=0

    mkdir -p "${TARGET_ROOT%/}/etc" 2>/dev/null || true
    if [ -r /etc/resolv.conf ]; then
        if grep -vE '^[[:space:]]*(#|$)' /etc/resolv.conf 2>/dev/null \
            | grep -E '^[[:space:]]*nameserver[[:space:]]+' \
            | grep -qvE '127\.0\.0\.53|127\.0\.0\.1|::1'; then
            has_real=1
        fi
    fi

    if [ "${TARGET_ROOT%/}" != "" ]; then
        rm -f "$tgt_resolv" 2>/dev/null || true
        if [ "$has_real" -eq 1 ]; then
            cat /etc/resolv.conf > "$tgt_resolv" 2>/dev/null || true
        else
            printf 'nameserver 1.1.1.1\nnameserver 8.8.8.8\n' > "$tgt_resolv" 2>/dev/null || true
        fi
        chmod 0644 "$tgt_resolv" 2>/dev/null || true
    fi
}

check_connectivity() {
    if command -v curl >/dev/null 2>&1; then
        if curl -fsSI --proto '=http' --connect-timeout 5 --max-time 8 \
            "http://deb.devuan.org/merged/dists/excalibur/InRelease" >/dev/null 2>&1; then
            return 0
        fi
        if curl -fsSI --proto '=http' --connect-timeout 5 --max-time 8 \
            "http://nmcheck.gnome.org/check_network_status.txt" >/dev/null 2>&1; then
            return 0
        fi
        if curl -fsSI --proto '=https' --tlsv1.2 --connect-timeout 5 --max-time 8 \
            "https://ankora-linux.github.io/" >/dev/null 2>&1; then
            return 0
        fi
    elif command -v wget >/dev/null 2>&1; then
        if wget --spider -q --timeout=6 "http://deb.devuan.org/merged/dists/excalibur/InRelease" 2>/dev/null; then
            return 0
        fi
    fi
    return 1
}

sync_target_resolv

if ! check_connectivity; then
    echo "[BILGI] Cevrimdisi veya kisitli ag tespit edildi; paket indeksi guncellemesi atlandi." >&2
    exit 0
fi

# 2. Hedef chroot APT temel dizin ve anahtarlik izinlerini hazirla
mkdir -p \
    "${TARGET_ROOT%/}/var/lib/apt/lists/partial" \
    "${TARGET_ROOT%/}/var/cache/apt/archives/partial" \
    "${TARGET_ROOT%/}/var/lib/dpkg/updates" \
    "${TARGET_ROOT%/}/tmp" \
    "${TARGET_ROOT%/}/var/tmp" 2>/dev/null || true
chmod 1777 "${TARGET_ROOT%/}/tmp" "${TARGET_ROOT%/}/var/tmp" 2>/dev/null || true
chmod 0644 \
    "${TARGET_ROOT%/}/usr/share/keyrings/"*.gpg \
    "${TARGET_ROOT%/}/usr/share/keyrings/"*.pgp \
    "${TARGET_ROOT%/}/usr/share/keyrings/"*.asc 2>/dev/null || true

# 3. Tum depolarla dayanikli apt-get update (Devuan ayna senkronu icin 3 deneme)
UPDATE_OK=0
for _try in 1 2 3; do
    if chroot "$TARGET_ROOT" env DEBIAN_FRONTEND=noninteractive LC_ALL=C apt-get \
        -o DPkg::Lock::Timeout=30 \
        -o Acquire::Retries=3 \
        -o Acquire::http::Timeout=20 \
        -o Acquire::https::Timeout=20 \
        update -qq >/dev/null 2>&1; then
        UPDATE_OK=1
        break
    fi
    sleep 3
done

# 4. Ucuncu parti HTTPS deposu (or. MEB filtresi veya saat sapmasi) takilirsa
# yalnizca ana Devuan deposuyla indeks guncelle (istege bagli paketler calissin)
if [ "$UPDATE_OK" -ne 1 ] && [ -f "${TARGET_ROOT%/}/etc/apt/sources.list.d/devuan.sources" ]; then
    TMP_PARTS="$(mktemp -d "${TARGET_ROOT%/}/tmp/ankora-devuan-src.XXXXXX" 2>/dev/null || true)"
    if [ -n "$TMP_PARTS" ] && [ -d "$TMP_PARTS" ]; then
        trap 'rm -rf "$TMP_PARTS"' EXIT
        cp -f "${TARGET_ROOT%/}/etc/apt/sources.list.d/devuan.sources" "$TMP_PARTS/devuan.sources" 2>/dev/null || true
        TMP_PARTS_IN_CHROOT="/tmp/$(basename "$TMP_PARTS")"
        for _try in 1 2; do
            if chroot "$TARGET_ROOT" env DEBIAN_FRONTEND=noninteractive LC_ALL=C apt-get \
                -o Dir::Etc::sourcelist=/dev/null \
                -o Dir::Etc::sourceparts="$TMP_PARTS_IN_CHROOT" \
                -o DPkg::Lock::Timeout=30 \
                -o Acquire::Retries=3 \
                -o Acquire::http::Timeout=20 \
                update -qq >/dev/null 2>&1; then
                UPDATE_OK=1
                break
            fi
            sleep 2
        done
        rm -rf "$TMP_PARTS"
        trap - EXIT
    fi
fi

if [ "$UPDATE_OK" -ne 1 ]; then
    echo "[UYARI] Paket deposu indeksi guncellenemedi; kurulum cevrimdisi yedekle devam ediyor." >&2
fi

exit 0
