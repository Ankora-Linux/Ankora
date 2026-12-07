#!/bin/bash
# ==============================================================================
# ISO Stage 01: Host Araçları, Devuan GPG Anahtarlığı, Debootstrap ve Mount
# (scripts/build-iso.sh tarafından source edilir)
# ==============================================================================

if [ "${GITHUB_ACTIONS:-}" = "true" ] && { [ "$ANKORA_DE" = "all" ] || [ "$ANKORA_DE" = "kde" ]; }; then
    echo "[CI] Çoklu masaüstü / KDE derlemesi için runner disk alanı açılıyor..."
    rm -rf /usr/share/dotnet /opt/ghc /usr/local/lib/android /opt/hostedtoolcache/CodeQL 2>/dev/null || true
    df -h / || true
fi

# 2. Gerekli Host Paketlerinin Denetimi
REQUIRED_HOST_PKGS=(debootstrap squashfs-tools xorriso isolinux syslinux-common syslinux-efi grub-pc-bin grub-efi-amd64-bin mtools dosfstools wget gpgv)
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

# Devuan suite betiğini debootstrap için tanımla (Debian host üzerinde eksikse ekle)
if [ ! -f "/usr/share/debootstrap/scripts/$DEVUAN_SUITE" ]; then
    echo "[BİLGİ] Debootstrap için $DEVUAN_SUITE profili oluşturuluyor..."
    if [ -f "/usr/share/debootstrap/scripts/trixie" ]; then
        ln -sf trixie "/usr/share/debootstrap/scripts/$DEVUAN_SUITE"
    elif [ -f "/usr/share/debootstrap/scripts/bookworm" ]; then
        ln -sf bookworm "/usr/share/debootstrap/scripts/$DEVUAN_SUITE"
    else
        ln -sf sid "/usr/share/debootstrap/scripts/$DEVUAN_SUITE"
    fi
fi

# Devuan GPG resmi anahtarlık denetimi (Excalibur anahtarları için güncel paket öncelikli)
LOCAL_KEYRING="$ROOT_DIR/third_party/devuan-keyring/gpg/devuan-archive-keyring.gpg"
LOCAL_DEB="$ROOT_DIR/third_party/devuan-keyring/devuan-keyring_2022.09.04_all.deb"
STAGED_DEVUAN_KEYRING_DEB=""

TMP_KEYRING_DEB=$(mktemp /tmp/devuan-keyring.XXXXXX.deb)
rm -f "$TMP_KEYRING_DEB"
echo "[BİLGİ] Devuan resmi GPG anahtarlığı (devuan-keyring Excalibur) denetleniyor..."
wget -qO "$TMP_KEYRING_DEB" https://pkgmaster.devuan.org/devuan/pool/main/d/devuan-keyring/devuan-keyring_2026.01.13_all.deb 2>/dev/null \
    || wget -qO "$TMP_KEYRING_DEB" https://pkgmaster.devuan.org/devuan/pool/main/d/devuan-keyring/devuan-keyring_2025.08.09_all.deb 2>/dev/null \
    || true
if [ -s "$TMP_KEYRING_DEB" ] && dpkg-deb -I "$TMP_KEYRING_DEB" >/dev/null 2>&1; then
    TMP_KEY_DIR=$(mktemp -d /tmp/devuan-key-verify.XXXXXX)
    dpkg-deb -x "$TMP_KEYRING_DEB" "$TMP_KEY_DIR" 2>/dev/null || true
    KEY_CAND="$TMP_KEY_DIR/usr/share/keyrings/devuan-archive-keyring.pgp"
    [ -f "$KEY_CAND" ] || KEY_CAND="$TMP_KEY_DIR/usr/share/keyrings/devuan-archive-keyring.gpg"
    # Devuan archive signing fingerprints (2022/2025/2026 release keys)
    if [ -f "$KEY_CAND" ] && command -v gpg >/dev/null 2>&1 \
       && gpg --batch --with-colons --show-keys "$KEY_CAND" 2>/dev/null | grep -qiE "9F8D6C74DE661075FD171BE3B3982868D104092C|94532124541922FB|BB23C00C61FC752C|72E3CB773315DFA2|Devuan"; then
        STAGED_DEVUAN_KEYRING_DEB="$TMP_KEYRING_DEB"
        if [ ! -f /usr/share/keyrings/devuan-archive-keyring.pgp ] && [ ! -f /usr/share/keyrings/devuan-archive-keyring.gpg ]; then
            dpkg -i "$TMP_KEYRING_DEB" 2>/dev/null || apt-get install -f -y 2>/dev/null || true
        fi
    else
        rm -f "$TMP_KEYRING_DEB"
        if [ ! -f /usr/share/keyrings/devuan-archive-keyring.gpg ] && [ ! -f /etc/apt/trusted.gpg.d/devuan-archive-keyring.gpg ] && [ -f "$LOCAL_DEB" ]; then
            echo "[UYARI] İndirilen Devuan anahtarlık parmak izi doğrulanamadı; depo içi anahtarlık kuruluyor." >&2
            dpkg -i "$LOCAL_DEB" 2>/dev/null || true
        fi
    fi
    rm -rf "$TMP_KEY_DIR"
else
    rm -f "$TMP_KEYRING_DEB"
    if [ ! -f /usr/share/keyrings/devuan-archive-keyring.gpg ] && [ ! -f /etc/apt/trusted.gpg.d/devuan-archive-keyring.gpg ] && [ -f "$LOCAL_DEB" ]; then
        echo "[BİLGİ] Yerel Devuan anahtarlık paketi kuruluyor ($LOCAL_DEB)..."
        dpkg -i "$LOCAL_DEB" 2>/dev/null || true
    fi
fi

KEYRING_ARGS=()
if [ -f /usr/share/keyrings/devuan-archive-keyring.pgp ]; then
    KEYRING_ARGS=("--keyring=/usr/share/keyrings/devuan-archive-keyring.pgp")
elif [ -f /usr/share/keyrings/devuan-archive-keyring.gpg ]; then
    KEYRING_ARGS=("--keyring=/usr/share/keyrings/devuan-archive-keyring.gpg")
elif [ -f /etc/apt/trusted.gpg.d/devuan-archive-keyring.gpg ]; then
    KEYRING_ARGS=("--keyring=/etc/apt/trusted.gpg.d/devuan-archive-keyring.gpg")
elif [ -f "$LOCAL_KEYRING" ]; then
    KEYRING_ARGS=("--keyring=$LOCAL_KEYRING")
else
    # Anahtarlıksız kurulum imzasız taban sistem demektir; sessizce geçilmez.
    echo "[HATA] Devuan GPG anahtarlığı bulunamadı:" >&2
    echo "       $LOCAL_KEYRING" >&2
    echo "       /usr/share/keyrings/devuan-archive-keyring.pgp" >&2
    echo "       /usr/share/keyrings/devuan-archive-keyring.gpg" >&2
    echo "[HATA] Kurulum imzasız olacağı için durduruldu." >&2
    exit 1
fi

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

# 4. Debootstrap ile Temel Devuan Excalibur Sisteminin İndirilmesi
echo "[2/8] Devuan Excalibur SysVinit temel tabanı kuruluyor (debootstrap)..."
debootstrap --arch=amd64 \
    --variant=minbase \
    "${KEYRING_ARGS[@]}" \
    --include=sysvinit-core,sysvinit-utils,insserv,startpar,initramfs-tools,live-boot,live-config,live-config-sysvinit,ca-certificates \
    "$DEVUAN_SUITE" "$CHROOT_DIR" "$DEVUAN_MIRROR"

# 5. Sanal Dosya Sistemlerinin Bağlanması (Mount) ve Yalnızca Resmî Arşiv Anahtarlığı Transferi
# KRİTİK (APT 3.0 / sqv): /usr/share/keyrings/devuan* toplu kopyalanmaz; aksi halde
# devuan-removed-keys.gpg (süresi dolmuş/SHA-1 anahtarlar) /etc/apt/trusted.gpg.d içine
# sızar ve APT 3.0 güvenlik uyarısı/hatası üretir. Yalnızca arşiv anahtarlığı aktarılır.
mkdir -p "$CHROOT_DIR/usr/share/keyrings" "$CHROOT_DIR/etc/apt/sources.list.d"
if [ -n "$STAGED_DEVUAN_KEYRING_DEB" ] && [ -f "$STAGED_DEVUAN_KEYRING_DEB" ]; then
    cp -f "$STAGED_DEVUAN_KEYRING_DEB" "$CHROOT_DIR/tmp/devuan-keyring-latest.deb"
    rm -f "$STAGED_DEVUAN_KEYRING_DEB"
fi
if [ -f /usr/share/keyrings/devuan-archive-keyring.pgp ]; then
    cp -Lf /usr/share/keyrings/devuan-archive-keyring.pgp "$CHROOT_DIR/usr/share/keyrings/devuan-archive-keyring.pgp"
    ln -sf devuan-archive-keyring.pgp "$CHROOT_DIR/usr/share/keyrings/devuan-archive-keyring.gpg"
elif [ -f /usr/share/keyrings/devuan-archive-keyring.gpg ]; then
    cp -Lf /usr/share/keyrings/devuan-archive-keyring.gpg "$CHROOT_DIR/usr/share/keyrings/devuan-archive-keyring.gpg"
elif [ -f "$LOCAL_KEYRING" ]; then
    cp -Lf "$LOCAL_KEYRING" "$CHROOT_DIR/usr/share/keyrings/devuan-archive-keyring.gpg"
fi
chmod 0644 "$CHROOT_DIR/usr/share/keyrings/"devuan-archive-keyring.* 2>/dev/null || true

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
