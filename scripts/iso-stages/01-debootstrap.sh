#!/bin/bash
# ==============================================================================
# ISO Stage 01: Host Araçları, Debian GPG Anahtarlığı, Debootstrap ve Mount
# (scripts/build-iso.sh tarafından source edilir)
# ==============================================================================

if [ "${GITHUB_ACTIONS:-}" = "true" ] && { [ "$ANKORA_DE" = "all" ] || [ "$ANKORA_DE" = "kde" ]; }; then
    echo "[CI] Çoklu masaüstü / KDE derlemesi için runner disk alanı açılıyor..."
    rm -rf /usr/share/dotnet /opt/ghc /usr/local/lib/android /opt/hostedtoolcache/CodeQL 2>/dev/null || true
    df -h / || true
fi

# 2. Gerekli Host Paketlerinin Denetimi
REQUIRED_HOST_PKGS=(debootstrap debian-archive-keyring squashfs-tools xorriso isolinux syslinux-common syslinux-efi grub-pc-bin grub-efi-amd64-bin mtools dosfstools wget gpgv)
MISSING_HOST_PKGS=()
for pkg in "${REQUIRED_HOST_PKGS[@]}"; do
    if ! dpkg -s "$pkg" &>/dev/null; then
        MISSING_HOST_PKGS+=("$pkg")
    fi
done

if [ ${#MISSING_HOST_PKGS[@]} -gt 0 ]; then
    echo "[BİLGİ] Eksik host araçları kuruluyor: ${MISSING_HOST_PKGS[*]}"
    apt-get update -qq
    apt-get install -y --no-install-recommends "${MISSING_HOST_PKGS[@]}"
fi

# Debian 13 (trixie) debootstrap profilini kontrol et (eski Ubuntu/Debian host'larda yedek bağ kur)
if [ ! -f "/usr/share/debootstrap/scripts/$DEBIAN_SUITE" ]; then
    echo "[BİLGİ] Debootstrap için $DEBIAN_SUITE profili oluşturuluyor..."
    if [ -f "/usr/share/debootstrap/scripts/bookworm" ]; then
        ln -sf bookworm "/usr/share/debootstrap/scripts/$DEBIAN_SUITE"
    else
        ln -sf sid "/usr/share/debootstrap/scripts/$DEBIAN_SUITE"
    fi
fi

# Resmi Debian arşiv GPG anahtarlığı (imzasız taban kurulumuna izin verilmez)
DEBIAN_KEYRING="/usr/share/keyrings/debian-archive-keyring.gpg"
if [ ! -f "$DEBIAN_KEYRING" ]; then
    echo "[HATA] Resmi Debian GPG anahtarlığı bulunamadı: $DEBIAN_KEYRING" >&2
    echo "[HATA] Kurulum imzasız olacağı için durduruldu (debian-archive-keyring kurulu olmalı)." >&2
    exit 1
fi
KEYRING_ARGS=("--keyring=$DEBIAN_KEYRING")

# 3. Temiz Çalışma Alanı Hazırlığı
echo "[1/8] Çalışma dizinleri hazırlanıyor..."
umount -lf "$CHROOT_DIR/dev/pts" 2>/dev/null || true
umount -lf "$CHROOT_DIR/dev" 2>/dev/null || true
umount -lf "$CHROOT_DIR/proc" 2>/dev/null || true
umount -lf "$CHROOT_DIR/sys" 2>/dev/null || true
# Test ya da önceki derlemeden kalan bağ noktaları (X11 soket tmpfs'i dahil)
# da çözülür. Bunlar hâlâ bağlıyken rm -rf salt-okunur dosya sistemi
# hatasıyla durur ve derleme başlamadan biter.
awk -v p="$CHROOT_DIR" 'index($2, p "/") == 1 { print $2 }' /proc/mounts 2>/dev/null \
    | sort -r | while IFS= read -r m; do
        umount -lf "$m" 2>/dev/null || true
    done || true
# WORK_DIR bir bind-mount hedefi olabilir (ör. alanı bol diske bağlanır);
# dizinin kendisi silinmez, yalnızca içeriği temizlenir. `rm -rf $WORK_DIR`
# bağlı dizinde "Device or resource busy" ile `set -e` altında ölüyordu.
if [ -e "$WORK_DIR" ] && [ ! -d "$WORK_DIR" ]; then
    rm -f "$WORK_DIR"
fi
mkdir -p "$WORK_DIR"
find "$WORK_DIR" -mindepth 1 -maxdepth 1 -exec rm -rf {} + 2>/dev/null || true
mkdir -p "$CHROOT_DIR" "$IMAGE_DIR/live" "$IMAGE_DIR/boot/grub" "$ROOT_DIR/dist"

# 4. Debootstrap ile Temel Debian 13 (Trixie) + systemd Sisteminin İndirilmesi
echo "[2/8] Debian 13 (Trixie) systemd temel tabanı kuruluyor (debootstrap)..."
debootstrap --arch=amd64 \
    --variant=minbase \
    "${KEYRING_ARGS[@]}" \
    --include=systemd,systemd-sysv,libpam-systemd,dbus,dbus-user-session,initramfs-tools,live-boot,live-config,live-config-systemd,ca-certificates \
    "$DEBIAN_SUITE" "$CHROOT_DIR" "$DEBIAN_MIRROR"

# 5. Sanal Dosya Sistemlerinin Bağlanması (Mount) ve Resmi Arşiv Anahtarlığı Transferi
mkdir -p "$CHROOT_DIR/usr/share/keyrings" "$CHROOT_DIR/etc/apt/sources.list.d"
cp -Lf "$DEBIAN_KEYRING" "$CHROOT_DIR/usr/share/keyrings/debian-archive-keyring.gpg"
chmod 0644 "$CHROOT_DIR/usr/share/keyrings/debian-archive-keyring.gpg"

mount --bind /dev "$CHROOT_DIR/dev"
mount --bind /dev/pts "$CHROOT_DIR/dev/pts"
mount -t proc none "$CHROOT_DIR/proc"
mount -t sysfs none "$CHROOT_DIR/sys"

cleanup() {
    echo "[TEMİZLİK] Sanal dosya sistemleri ayrılıyor..."
    umount -lf "$CHROOT_DIR/dev/pts" 2>/dev/null || true
    umount -lf "$CHROOT_DIR/dev" 2>/dev/null || true
    umount -lf "$CHROOT_DIR/proc" 2>/dev/null || true
    umount -lf "$CHROOT_DIR/sys" 2>/dev/null || true
}
trap cleanup EXIT
