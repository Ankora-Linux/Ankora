#!/bin/bash
# ==============================================================================
# Ankora Linux 5.2 (Spark) - Canlı (Live) ISO Derleme Betiği (Modüler Giriş)
# Masaüstü Ortamı: Ayaz DE / KDE Plasma 6 / Xfce (Debian 13 Trixie + systemd)
# Mimari: x86_64 (UEFI + BIOS Hibrit Boot)
#
# Aşamalar (scripts/iso-stages/):
#   01-debootstrap.sh    - Host araçları, Debian anahtarlığı, debootstrap & mount
#   02-chroot-setup.sh   - Chroot paket kurulumu, DE/LightDM, ZRAM, initramfs, XDG
#   02b-core-tuning.sh   - earlyoom, microcode, systemd düşük RAM ve dizüstü güç
#   03-desktop-assets.sh - Ayaz DE, temalar, ikonlar, Calamares, Xfce/KDE profilleri
#   04-squashfs-iso.sh   - SquashFS (zstd), GRUB BIOS/UEFI, hibrit ISO & SHA-256
# ==============================================================================

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
STAGES_DIR="$ROOT_DIR/scripts/iso-stages"

WORK_DIR="/var/tmp/ankora-iso-build"
CHROOT_DIR="$WORK_DIR/chroot"
IMAGE_DIR="$WORK_DIR/image"
DEBIAN_MIRROR="${DEBIAN_SNAPSHOT_URL:-${DEBIAN_MIRROR:-http://deb.debian.org/debian}}"
DEBIAN_SECURITY_MIRROR="${DEBIAN_SECURITY_MIRROR:-http://security.debian.org/debian-security}"
DEBIAN_SUITE="trixie"
export DEBIAN_MIRROR DEBIAN_SECURITY_MIRROR DEBIAN_SUITE
ANKORA_DE="${ANKORA_DE:-ayaz}"
ANKORA_WORKSHOP="${ANKORA_WORKSHOP:-0}"

# Tek sürüm kaynağı: depo kökündeki VERSION (yedek: src-tauri/tauri.conf.json).
# ISO adı, base-files (/etc/os-release) ve GRUB menü başlıkları tek kaynaktan türetilir.
AYAZ_VERSION=""
if [ -f "$ROOT_DIR/VERSION" ]; then
    AYAZ_VERSION=$(tr -d '[:space:]\r' < "$ROOT_DIR/VERSION")
fi
if [ -z "$AYAZ_VERSION" ] && [ -f "$ROOT_DIR/src-tauri/tauri.conf.json" ]; then
    AYAZ_VERSION=$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' "$ROOT_DIR/src-tauri/tauri.conf.json" | head -n 1)
fi
if [ -z "$AYAZ_VERSION" ]; then
    echo "[HATA] Merkezi sürüm okunamadı: $ROOT_DIR/VERSION" >&2
    exit 1
fi

ISO_FLAVOR_TAG=""
if [ -n "${ANKORA_ISO_FLAVOR:-}" ]; then
    _clean_flavor=$(printf '%s' "$ANKORA_ISO_FLAVOR" | tr -cd 'a-zA-Z0-9-' | tr '[:upper:]' '[:lower:]')
    if [ -n "$_clean_flavor" ]; then
        ISO_FLAVOR_TAG="-${_clean_flavor}"
    fi
    unset _clean_flavor
fi

if [ "$ANKORA_WORKSHOP" = "1" ]; then
    ISO_NAME="ankora-linux-${AYAZ_VERSION}${ISO_FLAVOR_TAG}-${ANKORA_DE}-workshop-amd64.iso"
elif [ "$ANKORA_DE" = "ayaz" ] || [ "$ANKORA_DE" = "all" ]; then
    ISO_NAME="ankora-linux-${AYAZ_VERSION}${ISO_FLAVOR_TAG}-ayaz-amd64.iso"
else
    ISO_NAME="ankora-linux-${AYAZ_VERSION}${ISO_FLAVOR_TAG}-${ANKORA_DE}-amd64.iso"
fi

# ISO9660 etiketi sürümü yansıtır; grub.cfg'deki search --label ile birebir
# aynı etikettir; ikisi tek değişkenden üretilir, elle düzeltmeyin.
VOLID="ANKORA_$(printf '%s' "$AYAZ_VERSION" | sed 's/\./_/g')"

echo
echo "======================================================================"
echo "   ANKORA LINUX $AYAZ_VERSION (AYAZ DE) CANLI ISO DERLEME SİSTEMİ      "
echo "======================================================================"
echo "Sürüm: $AYAZ_VERSION (Spark / Debian 13 Trixie + systemd)"
echo "Masaüstü Profili: $ANKORA_DE (Workshop=$ANKORA_WORKSHOP)"
echo "Çıktı Hedefi: $ROOT_DIR/dist/$ISO_NAME"
echo "======================================================================"

# 1. Kök Kullanıcı Denetimi
if [ "$(id -u)" -ne 0 ]; then
    echo "[HATA] ISO derleme işlemi kök (root) yetkisi gerektirir." >&2
    echo "Lütfen 'sudo bash scripts/build-iso.sh' ile çalıştırın." >&2
    exit 1
fi

ISO_STAGES=(
    "01-debootstrap.sh"
    "02-chroot-setup.sh"
    "02b-core-tuning.sh"
    "03-desktop-assets.sh"
    "04-squashfs-iso.sh"
)

for _stage in "${ISO_STAGES[@]}"; do
    _stage_path="$STAGES_DIR/$_stage"
    if [ ! -f "$_stage_path" ]; then
        echo "[HATA] Eksik ISO derleme aşaması: $_stage_path" >&2
        exit 1
    fi
    # shellcheck disable=SC1090
    source "$_stage_path"
done
unset _stage _stage_path
