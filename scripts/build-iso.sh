#!/bin/bash
# ==============================================================================
# Ankora Linux 5.0 (Excalibur) — Canlı (Live) ISO Derleme Betiği
# Masaüstü Ortamı: Ayaz DE (Tauri + WebKitGTK + SysVinit Core)
# Mimari: x86_64 (UEFI + BIOS Hibrit Boot)
# ==============================================================================

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

WORK_DIR="/var/tmp/ankora-iso-build"
CHROOT_DIR="$WORK_DIR/chroot"
IMAGE_DIR="$WORK_DIR/image"
DEVUAN_MIRROR="${DEVUAN_SNAPSHOT_URL:-${DEVUAN_MIRROR:-https://pkgmaster.devuan.org/merged}}"
DEVUAN_SUITE="excalibur"
ANKORA_DE="${ANKORA_DE:-ayaz}"
ANKORA_WORKSHOP="${ANKORA_WORKSHOP:-0}"

# Tek sürüm kaynağı: src-tauri/tauri.conf.json (devrik: VERSION).
# ISO adı ve GRUB menü başlıkları bu sürümden türetilir; sabit "3.5"
# yazmıyoruz ki yeni sürümde workflow kırılmasın.
AYAZ_VERSION=$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' "$ROOT_DIR/src-tauri/tauri.conf.json" | head -n 1)
if [ -z "$AYAZ_VERSION" ] && [ -f "$ROOT_DIR/VERSION" ]; then
    AYAZ_VERSION=$(tr -d '[:space:]' < "$ROOT_DIR/VERSION")
fi
[ -z "$AYAZ_VERSION" ] && AYAZ_VERSION="5.0.0"
if [ "$ANKORA_WORKSHOP" = "1" ]; then
    ISO_NAME="ankora-linux-${AYAZ_VERSION}-${ANKORA_DE}-workshop-amd64.iso"
elif [ "$ANKORA_DE" = "ayaz" ]; then
    ISO_NAME="ankora-linux-${AYAZ_VERSION}-ayaz-amd64.iso"
else
    ISO_NAME="ankora-linux-${AYAZ_VERSION}-${ANKORA_DE}-amd64.iso"
fi
# ISO9660 etiketi sürümü yansıtır; grub.cfg'deki search --label ile birebir
# aynı etikettir — ikisi tek değişkenden üretilir, elle düzeltmeyin.
VOLID="ANKORA_$(printf '%s' "$AYAZ_VERSION" | sed 's/\./_/g')"
echo
echo "======================================================================"
echo "   ANKORA LINUX $AYAZ_VERSION (AYAZ DE) CANLI ISO DERLEME SİSTEMİ      "
echo "======================================================================"
echo "Sürüm: $AYAZ_VERSION (Excalibur / SysVinit Core)"
echo "Masaüstü Profili: $ANKORA_DE (Workshop=$ANKORA_WORKSHOP)"
echo "Çıktı Hedefi: $ROOT_DIR/dist/$ISO_NAME"
echo "======================================================================"

# 1. Kök Kullanıcı Denetimi
if [ "$(id -u)" -ne 0 ]; then
    echo "[HATA] ISO derleme işlemi kök (root) yetkisi gerektirir." >&2
    echo "Lütfen 'sudo bash scripts/build-iso.sh' ile çalıştırın." >&2
    exit 1
fi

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
    --include=sysvinit-core,sysvinit-utils,insserv,initramfs-tools,live-boot,live-config,live-config-sysvinit,ca-certificates \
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

# 6. Chroot İçinde Sistem ve Kiosk Paketlerinin Yapılandırılması
echo "[3/8] Çekirdek, X11 ve WebKit bağımlılıkları kuruluyor..."
cat << 'EOF' > "$CHROOT_DIR/chroot-setup.sh"
#!/bin/bash
set -e
export DEBIAN_FRONTEND=noninteractive
export HOME=/root
export LC_ALL=C

# -----------------------------------------------------------------------
# ALAN YÖNETİMİ: Gereksiz dil/doc/man dosyalarını engelle (~300 MB tasarruf)
# -----------------------------------------------------------------------
cat << 'NODOC' > /etc/dpkg/dpkg.cfg.d/01-nodoc
path-exclude /usr/share/doc/*
path-exclude /usr/share/man/*
path-exclude /usr/share/info/*
path-exclude /usr/share/lintian/*
path-exclude /usr/share/linda/*
path-include /usr/share/doc/*/copyright
NODOC

cat << 'NOLOCALE' > /etc/dpkg/dpkg.cfg.d/02-nolocale
path-exclude /usr/share/locale/*
path-include /usr/share/locale/tr/*
path-include /usr/share/locale/en/*
path-include /usr/share/locale/locale.alias
NOLOCALE

# Non-interactive derlemede dpkg'nin conffile sorusu stdin'de eof verir ve
# paketi yarı bırakır; `DEBIAN_FRONTEND=noninteractive` bu soruyu susturmaz,
# çünkü soru debconf değil dpkg'nin kendisine ait. Sorunun varsayılanı olan
# "mevcut dosyayı koru" seçeneğini sessizce uygula.
cat << 'CONFOPT' > /etc/apt/apt.conf.d/01-build-confold
Dpkg::Options { "--force-confdef"; "--force-confold"; };
CONFOPT

# Bazı ağlarda IPv6 erişilemezken DNS IPv6 adresi döndürdüğünde apt
# indirmeleri zaman aşımına düşüp kurulumu yarıda kesiyor. Build sırasında
# IPv4 zorlanır; squashfs öncesi bu dosya kaldırılır, ISO'ya sızmaz.
cat << 'FORCEIPV4' > /etc/apt/apt.conf.d/02-build-forceipv4
Acquire::ForceIPv4 "true";
FORCEIPV4

# Ayna senkronu sırasında apt-get update sert hata verip derlemeyi
# düşürüyordu (Packages.xz boyut uyuşmazlığı: "Mirror sync in progress?").
# deb.devuan.org bir yönlendiricidir; her deneme başka bir aynaya düşebilir.
apt_update_retry() {
    local _i
    for _i in 1 2 3 4 5; do
        if apt-get update -qq; then
            return 0
        fi
        echo "[UYARI] apt-get update başarısız (deneme ${_i}/5), 10 sn sonra yeniden..." >&2
        sleep 10
    done
    echo "[HATA] apt-get update beş denemede tamamlanamadı." >&2
    return 1
}

# Güncel devuan-keyring (2026 Excalibur anahtarları) önce chroot içine kurulur;
# aksi halde eski 2025 paketi güncel anahtarları ezebilir.
if [ -f /tmp/devuan-keyring-latest.deb ]; then
    dpkg -i /tmp/devuan-keyring-latest.deb 2>/dev/null || true
    rm -f /tmp/devuan-keyring-latest.deb
fi

DEVUAN_ARCHIVE_KEY="/usr/share/keyrings/devuan-archive-keyring.pgp"
[ -f "$DEVUAN_ARCHIVE_KEY" ] || DEVUAN_ARCHIVE_KEY="/usr/share/keyrings/devuan-archive-keyring.gpg"
chmod 0644 /usr/share/keyrings/devuan-archive-keyring.* 2>/dev/null || true

# APT 3.0 modern deb822 depo tanımı (açık Signed-By ile global trusted.gpg.d riski yok)
cat << SOURCES > /etc/apt/sources.list.d/devuan.sources
Types: deb
URIs: https://pkgmaster.devuan.org/merged
Suites: excalibur excalibur-security excalibur-updates
Components: main contrib non-free non-free-firmware
Signed-By: ${DEVUAN_ARCHIVE_KEY}
SOURCES
cat << 'LEGACY_COMMENT' > /etc/apt/sources.list
# Ankora Linux (Devuan 6 Excalibur) resmî APT 3.0 kaynakları
# /etc/apt/sources.list.d/devuan.sources dosyasında Signed-By ile tanımlıdır.
LEGACY_COMMENT

# trusted=yes imza denetimini tamamen kapatıyordu. Anahtarlık Signed-By ile
# doğrudan bağlandığından Release dosyaları GPG/sqv ile doğrulanır;
# doğrulanamazsa `set -e` kurulumu burada durdurur.
apt_update_retry
if ! dpkg -s devuan-keyring >/dev/null 2>&1; then
    apt-get install -y --no-install-recommends devuan-keyring || true
fi
# APT 3.0 / sqv: süresi dolmuş veya kaldırılmış anahtarların global trusted.gpg.d
# altında bırakılması güvenlik uyarısı/hatası doğurur; temizlenir.
rm -f /etc/apt/trusted.gpg.d/devuan-removed-keys.* \
      /etc/apt/trusted.gpg.d/devuan-keyring.gpg \
      /etc/apt/trusted.gpg.d/devuan-keyring.pgp \
      /etc/apt/trusted.gpg.d/devuan-archive-keyring.* 2>/dev/null || true

# -----------------------------------------------------------------------
# FARZ 1: Linux Çekirdeği ve temel araçlar (alan kontrolü ile)
# NOT: live-boot kök dosya sistemini initramfs içinden bulur. squashfs,
# loop ve iso9660 modülleri initrd'de yoksa açılış "Unable to find a
# medium containing a live file system" / kernel panic ile durur. Bu
# yüzden çekirdek + live-boot-initramfs araçları + konsol/klavye.UTF-8
# paketleri birlikte kurulur, modüller altta initramfs'e enjekte edilir.
# -----------------------------------------------------------------------
apt-get install -y --no-install-recommends \
    linux-image-amd64 \
    live-boot \
    live-boot-initramfs-tools \
    live-config \
    live-config-sysvinit \
    initramfs-tools \
    zstd \
    busybox \
    console-setup \
    console-data \
    kbd \
    fonts-dejavu-core \
    tzdata \
    chrony \
    ca-certificates \
    curl \
    wget \
    sudo \
    locales

# Ara temizlik (çekirdek ve firmware dosyaları çok yer kaplar)
apt-get clean
rm -rf /var/lib/apt/lists/*
apt_update_retry

echo "[ALAN RAPORU] Çekirdek kurulumundan sonra:"
df -h / || true

# -----------------------------------------------------------------------
# FARZ 2: Xorg (Tam Ekran Kartı Sürücü Paketi & Hızlandırma)
# -----------------------------------------------------------------------
apt-get install -y --no-install-recommends \
    xserver-xorg-core \
    xserver-xorg-video-all \
    xserver-xorg-video-intel \
    intel-media-va-driver \
    xserver-xorg-video-amdgpu \
    xserver-xorg-video-ati \
    xserver-xorg-video-nouveau \
    xserver-xorg-video-vesa \
    xserver-xorg-video-fbdev \
    xserver-xorg-video-vmware \
    xserver-xorg-video-qxl \
    xserver-xorg-input-all \
    xserver-xorg-legacy \
    libgl1-mesa-dri \
    libglx-mesa0 \
    mesa-vulkan-drivers \
    mesa-va-drivers \
    va-driver-all \
    mesa-utils \
    firmware-linux-free \
    xinit \
    openbox \
    x11-xserver-utils \
    dbus-x11

# -----------------------------------------------------------------------
# GPU FİRMWARE — gerçek donanımda test bulgusu: Radeon (r600/ati) kartları
# non-free firmware olmadan siyah ekran veriyor ve konsolu kilitliyor.
#
# ÖNEMLİ: paketleri TEK TEK kur. Tek bir bulunmayan paket adı (daedalus/excalibur'da
# firmware-radeon yok, firmware-amd-graphics içine katıldı) tüm apt komutunu
# düşürüyordu; eski hali `2>/dev/null || true` ile hatayı yutuyor ve ISO
# firmware'siz çıkıyordu. Bu yüzden artık hem tek tek kuruluyor hem de
# sonuç doğrulanıyor.
# -----------------------------------------------------------------------
for fw_pkg in firmware-linux-nonfree firmware-amd-graphics firmware-radeon; do
    if ! apt-cache show "$fw_pkg" >/dev/null 2>&1; then
        echo "[BİLGİ] $fw_pkg bu depoda ayrıca bulunmuyor (firmware-amd-graphics kapsar)"
        continue
    fi
    if apt-get install -y --no-install-recommends "$fw_pkg"; then
        echo "[OK] $fw_pkg kuruldu"
    else
        echo "[UYARI] $fw_pkg kurulamadi (bu depoda bulunmuyor olabilir)"
    fi
done

# Doğrulama: radeon/amdgpu firmware gerçekten indi mi? İnmediyse ISO'yu
# yayınlamak anlamsız; eski AMD kartlarda siyah ekranın tek sebebi bu.
FW_RADEON=$(ls /lib/firmware/radeon 2>/dev/null | wc -l)
FW_AMDGPU=$(ls /lib/firmware/amdgpu 2>/dev/null | wc -l)
if [ "$FW_RADEON" -eq 0 ] && [ "$FW_AMDGPU" -eq 0 ]; then
    echo "[HATA] GPU firmware yok: /lib/firmware/radeon ve /lib/firmware/amdgpu bos."
    echo "[HATA] firmware-amd-graphics kurulamadi; ISO AMD/Radeon kartlarda siyah ekran verir."
    exit 1
fi
echo "[OK] GPU firmware: $FW_RADEON radeon, $FW_AMDGPU amdgpu dosyasi"

# -----------------------------------------------------------------------
# KABLOSUZ (Wi-Fi) DONANIM KAPSAMA — gerçek donanımda ağ kartı sürücüsü
# -----------------------------------------------------------------------
# Kernel sürücü modülleri (iwlwifi, rtw88/89, ath9k/ath10k, brcmfmac,
# mt76, b43...) çekirdekte kurulu; FATAL olan FİRMWARE eksikliğidir.
# VM'de sanal ağ kartı (e1000/virtio) firmware'siz çalıştığı için sorun
# görünmez; gerçek donanımda Intel/Realtek/Broadcom kartları firmware
# olmadan hiç tanınmaz ve "Wi-Fi ağları bulunamıyor" yaşanır.
# Bu yüzden tüm yaygın aileler için non-free-firmware paketleri kurulur.
# -----------------------------------------------------------------------
apt-get install -y --no-install-recommends \
    firmware-iwlwifi \
    firmware-realtek \
    firmware-atheros \
    firmware-brcm80211 \
    firmware-libertas \
    firmware-ath9k-htc \
    firmware-ti-connectivity \
    firmware-misc-nonfree \
    wireless-regdb \
    rfkill \
    b43-fwcutter

# Taban sürümünde bulunmayan firmware paketleri (ralink misc-nonfree'ye
# girdi/bölündü; intel-misc + mediatek trixie'de ayrıldı) varsa kurulur;
# yoksa derleme kırılmaz, kapsama misc-nonfree ile sağlanır.
for _fw_extra in firmware-ralink firmware-intel-misc firmware-mediatek; do
    if apt-cache show "$_fw_extra" >/dev/null 2>&1; then
        apt-get install -y --no-install-recommends "$_fw_extra" 2>/dev/null || true
    fi
done
unset _fw_extra

# Eski Broadcom b43 kartları için firmware paketi sürücü yükleyicisiyle
# gelir ve postinst ağdan firmware indirir; ağ yokluğunda paket postinst'i
# patlayabilir — derlemeyi durdurmasın (kalan kartlar yukarıda kapsanır).
apt-get install -y --no-install-recommends firmware-b43-installer 2>/dev/null || true

# Ara temizlik
apt-get clean
rm -rf /var/lib/apt/lists/*
apt_update_retry

echo "[ALAN RAPORU] Xorg ve GPU sürücüleri kurulumundan sonra:"
df -h / || true

# -----------------------------------------------------------------------
# FARZ 3: WebKitGTK, ses ve kiosk bileşenleri + Kurulum Araçları + Brave
# -----------------------------------------------------------------------
apt-get install -y --no-install-recommends \
    libwebkit2gtk-4.1-0 \
    libjavascriptcoregtk-4.1-0 \
    libgtk-3-0 \
    libayatana-appindicator3-1 \
    python3 \
    python3-gi \
    python3-gi-cairo \
    python3-cairo \
    gir1.2-webkit2-4.1 \
    gir1.2-gtk-3.0 \
    bubblewrap \
    xdg-dbus-proxy \
    alsa-utils \
    pulseaudio \
    pulseaudio-utils \
    pavucontrol \
    network-manager \
    bluez \
    udisks2 \
    polkitd \
    pkexec \
    elogind \
    libpam-elogind \
    zstd \
    fonts-inter \
    fonts-noto-core \
    fonts-noto-color-emoji \
    xtrlock \
    isc-dhcp-client \
    iproute2 \
    net-tools \
    wpasupplicant \
    parted \
    gdisk \
    squashfs-tools \
    dosfstools \
    e2fsprogs \
    exfat-fuse \
    exfatprogs \
    rsync \
    grub-common \
    grub-efi-amd64-bin \
    grub-pc-bin \
    grub2-common \
    os-prober \
    efibootmgr \
    xdg-utils \
    file \
    scrot \
    xclip \
    xterm \
    xinput \
    xinput-calibrator \
    xserver-xorg-input-libinput \
    xserver-xorg-input-evdev \
    xserver-xorg-input-wacom \
    evtest \
    usbutils \
    input-utils \
    onboard \
    wmctrl \
    xdotool \
    libnotify-bin \
    plymouth \
    plymouth-themes \
    papirus-icon-theme \
    libnss3-tools \
    openssl \
    flatpak \
    ostree \
    p11-kit \
    xdg-desktop-portal \
    xdg-desktop-portal-gtk \
    xdg-user-dirs \
    libvulkan1 \
    mesa-vulkan-drivers \
    mesa-utils \
    zram-tools \
    lxpolkit \
    xsettingsd \
    playerctl \
    ntfs-3g \
    7zip \
    zip \
    unzip \
    gvfs \
    cups \
    cups-client \
    cups-bsd \
    printer-driver-gutenprint \
    system-config-printer \
    sane-utils \
    libsane1 \
    simple-scan

# Kurulum aracı zorunlu ikili doğrulama kapısı (eksik ikili varsa ISO üretilmez)
for _inst_bin in unsquashfs parted mkfs.vfat mkfs.ext4 rsync grub-install update-grub efibootmgr blkid; do
    if ! command -v "$_inst_bin" >/dev/null 2>&1; then
        echo "[HATA] Kurulum aracı için zorunlu ikili eksik: $_inst_bin" >&2
        exit 1
    fi
done
unset _inst_bin
echo "[OK] Kurulum aracı zorunlu ikilileri doğrulandı (unsquashfs, parted, mkfs, rsync, grub-install, update-grub, efibootmgr, blkid)."

# Flathub Resmi Deposu Entegrasyonu (Spotify, Discord, Steam, VS Code 1-Tık)
mkdir -p /usr/share/ayaz
for _fp_try in 1 2 3; do
    curl -fsSL --retry 2 --max-time 20 -o /usr/share/ayaz/flathub.flatpakrepo \
        https://dl.flathub.org/repo/flathub.flatpakrepo && [ -s /usr/share/ayaz/flathub.flatpakrepo ] && break
    sleep 3
done
unset _fp_try
chmod 0644 /usr/share/ayaz/flathub.flatpakrepo 2>/dev/null || true
if [ -s /usr/share/ayaz/flathub.flatpakrepo ]; then
    flatpak remote-add --if-not-exists flathub /usr/share/ayaz/flathub.flatpakrepo 2>/dev/null || true
else
    flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo 2>/dev/null || true
fi

# Brave Browser Resmi Deposu Kurulumu (Varsayılan Web Tarayıcı — APT 3.0 deb822)
# Brave zorunludur: kurulamazsa derleme durur. Eskiden hata sessizce
# yutuluyor, ISO Brave'siz çıkıyor ama mimeapps yine Brave'i gösteriyordu.
mkdir -p /usr/share/keyrings /etc/apt/sources.list.d
BRAVE_KEY=/usr/share/keyrings/brave-browser-archive-keyring.gpg
BRAVE_URL=https://brave-browser-apt-release.s3.brave.com
for i in 1 2 3; do
    curl -fsSL --retry 3 -o "$BRAVE_KEY" "$BRAVE_URL/brave-browser-archive-keyring.gpg" && [ -s "$BRAVE_KEY" ] && break
    sleep 5
done
[ -s "$BRAVE_KEY" ] || { echo "[HATA] Brave imza anahtarı indirilemedi." >&2; exit 1; }
chmod 0644 "$BRAVE_KEY"
rm -f /etc/apt/sources.list.d/brave-browser-release.list
if ! curl -fsSL --retry 3 -o /etc/apt/sources.list.d/brave-browser-release.sources "$BRAVE_URL/brave-browser.sources" || [ ! -s /etc/apt/sources.list.d/brave-browser-release.sources ]; then
    cat << BRAVE_SRC > /etc/apt/sources.list.d/brave-browser-release.sources
Types: deb
URIs: https://brave-browser-apt-release.s3.brave.com
Suites: stable
Components: main
Architectures: amd64
Signed-By: /usr/share/keyrings/brave-browser-archive-keyring.gpg
BRAVE_SRC
fi
chmod 0644 /etc/apt/sources.list.d/brave-browser-release.sources
BRAVE_OK=0
for i in 1 2 3; do
    if apt_update_retry && apt-get install -y --no-install-recommends brave-browser; then
        BRAVE_OK=1; break
    fi
    sleep 10
done
rm -f /etc/apt/sources.list.d/brave-browser-release.list 2>/dev/null || true
chmod 0644 "$BRAVE_KEY" 2>/dev/null || true
if [ "$BRAVE_OK" != 1 ] || [ ! -x /usr/bin/brave-browser ]; then
    echo "[HATA] brave-browser kurulamadı; ISO varsayılan tarayıcısız çıkmasın diye derleme durduruldu." >&2
    exit 1
fi
update-alternatives --install /usr/bin/x-www-browser x-www-browser /usr/bin/brave-browser 200
update-alternatives --set x-www-browser /usr/bin/brave-browser
update-alternatives --install /usr/bin/gnome-www-browser gnome-www-browser /usr/bin/brave-browser 200
update-alternatives --set gnome-www-browser /usr/bin/brave-browser
mkdir -p /etc/xdg
cat << 'MIME_GLOBAL' > /etc/xdg/mimeapps.list
[Default Applications]
x-scheme-handler/http=brave-browser.desktop
x-scheme-handler/https=brave-browser.desktop
text/html=brave-browser.desktop
application/xhtml+xml=brave-browser.desktop
MIME_GLOBAL
mkdir -p /usr/share/applications
cp /etc/xdg/mimeapps.list /usr/share/applications/mimeapps.list
echo "[BİLGİ] Brave kuruldu ve varsayılan tarayıcı yapıldı: $(dpkg-query -W -f='${Version}' brave-browser)"

# -----------------------------------------------------------------------
# FARZ 3B: İsteğe Bağlı Xfce / KDE Plasma 6 ve LightDM Oturum Seçici
# -----------------------------------------------------------------------
if [ "${ANKORA_DE:-ayaz}" = "xfce" ] || [ "${ANKORA_DE:-ayaz}" = "all" ]; then
    echo "[DE] Xfce masaüstü ortamı (hafif ve tam panel/menü bağımlılıklarıyla) kuruluyor..."
    apt_update_retry
    # KRİTİK: xfce4-panel ve menü eklentileri (--no-install-recommends ile kurulunca)
    # librsvg2-common, libgarcon-common, desktop-file-utils ve ikon/menü yardımcılarını
    # atlayıp açılışta "Başlat menüsü eklentisi yüklenemedi" hatasıyla çöküyordu.
    # Temel Xfce + panel + whisker menü mutlaka --install-recommends ile kurulur.
    # Şişkin xfce4-goodies metapaketi yerine yalnızca hafif temel Xfce araçları seçilir.
    apt-get install -y --install-recommends \
        xfce4 \
        xfce4-panel \
        xfce4-whiskermenu-plugin \
        xfce4-pulseaudio-plugin \
        xfce4-terminal \
        libgarcon-common \
        libgarcon-1-0 \
        libgarcon-gtk3-1-0 \
        librsvg2-common \
        desktop-file-utils \
        shared-mime-info \
        adwaita-icon-theme \
        hicolor-icon-theme
    apt-get install -y --no-install-recommends \
        xfce4-notifyd \
        xfce4-power-manager \
        xfce4-screenshooter \
        mousepad \
        ristretto \
        xfce4-clipman-plugin \
        network-manager-gnome \
        thunar-archive-plugin
    for _xf_opt in arc-theme greybird-gtk-theme gtk2-engines-murrine picom; do
        if apt-cache show "$_xf_opt" >/dev/null 2>&1; then
            apt-get install -y --no-install-recommends "$_xf_opt" || true
        fi
    done
    unset _xf_opt

    # Menü, MIME, SVG yükleyici ve ikon önbelleklerini tazele
    update-desktop-database -q /usr/share/applications 2>/dev/null || true
    update-mime-database /usr/share/mime 2>/dev/null || true
    if [ -x /usr/lib/x86_64-linux-gnu/gdk-pixbuf-2.0/gdk-pixbuf-query-loaders ]; then
        /usr/lib/x86_64-linux-gnu/gdk-pixbuf-2.0/gdk-pixbuf-query-loaders --update-cache 2>/dev/null || true
    fi
    gtk-update-icon-cache -f /usr/share/icons/hicolor 2>/dev/null || true

    # Derleme zamanı Xfce panel/menü doğrulama kapısı
    if [ ! -f /etc/xdg/menus/xfce-applications.menu ]; then
        echo "[HATA] /etc/xdg/menus/xfce-applications.menu eksik; Xfce başlat menüsü yüklenemez!" >&2
        exit 1
    fi
    if ! find /usr/lib -name 'libwhiskermenu.so' 2>/dev/null | grep -q . \
       || ! find /usr/lib -name 'libapplicationsmenu.so' 2>/dev/null | grep -q .; then
        echo "[HATA] Xfce menü eklenti kütüphaneleri (libwhiskermenu.so / libapplicationsmenu.so) eksik!" >&2
        exit 1
    fi
    echo "[OK] Xfce panel menü ve SVG/Garcon bağımlılıkları doğrulandı."

    apt-get clean
    rm -rf /var/lib/apt/lists/*
fi

if [ "${ANKORA_DE:-ayaz}" = "kde" ] || [ "${ANKORA_DE:-ayaz}" = "all" ]; then
    echo "[DE] KDE Plasma 6 (X11 / SysVinit) kuruluyor..."
    apt_update_retry
    KDE_EXTRA_APPS=""
    if [ "${ANKORA_DE:-ayaz}" = "kde" ]; then
        # Yalnızca saf KDE profilinde ayrıca kurulur; hibrit (all) modda
        # çift terminal/resim görüntüleyici oluşmaması için ortak Xfce araçları kullanılır.
        KDE_EXTRA_APPS="konsole gwenview"
    fi
    apt-get install -y --no-install-recommends \
        kde-plasma-desktop \
        plasma-workspace \
        kwin-x11 \
        plasma-nm \
        plasma-pa \
        xdg-desktop-portal-kde \
        dolphin \
        ark \
        systemsettings \
        breeze-gtk-theme \
        $KDE_EXTRA_APPS
    unset KDE_EXTRA_APPS
    for _kde_opt in breeze-icon-theme qt6-style-kvantum qt5-style-kvantum qdbus-qt6 libkf6config-bin libglib2.0-bin; do
        if apt-cache show "$_kde_opt" >/dev/null 2>&1; then
            apt-get install -y --no-install-recommends "$_kde_opt" || true
        fi
    done
    unset _kde_opt
    apt-get clean
    rm -rf /var/lib/apt/lists/*
fi

if [ "${ANKORA_DE:-ayaz}" != "ayaz" ]; then
    echo "[DE] LightDM oturum seçici ve Xorg/AccountsService bağımlılıkları kuruluyor..."
    apt_update_retry
    apt-get install -y --no-install-recommends \
        xserver-xorg \
        x11-utils \
        accountsservice \
        dconf-cli \
        lightdm \
        lightdm-gtk-greeter \
        desktop-base
    for _dm_opt in xdg-desktop-portal-gtk; do
        if apt-cache show "$_dm_opt" >/dev/null 2>&1; then
            apt-get install -y --no-install-recommends "$_dm_opt" || true
        fi
    done
    unset _dm_opt

    # Varsayılan görüntü yöneticisi kesinlikle LightDM olmalı (SDDM/diğerleri çakışmasın)
    mkdir -p /etc/X11
    echo "/usr/sbin/lightdm" > /etc/X11/default-display-manager
    chmod 0644 /etc/X11/default-display-manager
    if [ -f /etc/init.d/sddm ]; then
        update-rc.d -f sddm remove 2>/dev/null || true
    fi

    # SysVinit + Plymouth DRM/KMS kilidini LightDM Xorg'u başlatmadan önce temiz bırak
    cat << 'LDM_PRE' > /usr/local/bin/ankora-lightdm-pre
#!/bin/sh
if command -v plymouth >/dev/null 2>&1 && plymouth --ping >/dev/null 2>&1; then
    plymouth quit --wait 2>/dev/null || plymouth quit 2>/dev/null || true
fi
exit 0
LDM_PRE
    chmod 0755 /usr/local/bin/ankora-lightdm-pre

    if [ -f /etc/init.d/lightdm ]; then
        if ! grep -q "ankora-lightdm-pre" /etc/init.d/lightdm 2>/dev/null; then
            sed -i '/^[[:space:]]*start)/a \    /usr/local/bin/ankora-lightdm-pre 2>/dev/null || true' /etc/init.d/lightdm
        fi
        update-rc.d lightdm defaults 2>/dev/null || true
    fi

    # Gerçek .desktop oturum adını /usr/share/xsessions içinden doğrula
    DEFAULT_XSESS="xfce"
    if [ "${ANKORA_DE:-ayaz}" = "kde" ]; then
        if [ -f /usr/share/xsessions/plasmax11.desktop ]; then
            DEFAULT_XSESS="plasmax11"
        else
            DEFAULT_XSESS="plasma"
        fi
    fi

    mkdir -p /etc/lightdm/lightdm.conf.d
    cat << LIGHTDM_ANK > /etc/lightdm/lightdm.conf.d/50-ankora.conf
[Seat:*]
xserver-command=/usr/bin/Xorg
greeter-session=lightdm-gtk-greeter
display-setup-script=/usr/local/bin/ankora-lightdm-pre
user-session=${DEFAULT_XSESS}
autologin-user=ankora
autologin-user-timeout=0
autologin-session=${DEFAULT_XSESS}
greeter-hide-users=false
LIGHTDM_ANK
    chmod 0644 /etc/lightdm/lightdm.conf.d/50-ankora.conf

    # live-config'in LightDM ayarlarımızı ezmesini engelle
    mkdir -p /var/lib/live/config
    touch /var/lib/live/config/lightdm

    # Derleme zamanı sert doğrulama kapısı (eksik X/LightDM/xsession/servis varsa ISO üretilmez)
    if [ ! -x /usr/bin/X ] && [ ! -x /usr/bin/Xorg ]; then
        echo "[HATA] /usr/bin/X ve /usr/bin/Xorg bulunamadı; LightDM siyah ekrana düşer!" >&2
        exit 1
    fi
    if [ ! -x /usr/sbin/lightdm ] || [ ! -f /usr/share/xgreeters/lightdm-gtk-greeter.desktop ]; then
        echo "[HATA] LightDM (/usr/sbin/lightdm) veya lightdm-gtk-greeter eksik!" >&2
        exit 1
    fi
    if [ ! -f "/usr/share/xsessions/${DEFAULT_XSESS}.desktop" ]; then
        echo "[HATA] /usr/share/xsessions/${DEFAULT_XSESS}.desktop bulunamadı!" >&2
        ls -la /usr/share/xsessions/ 2>/dev/null || true
        exit 1
    fi
    if [ "$(cat /etc/X11/default-display-manager 2>/dev/null || true)" != "/usr/sbin/lightdm" ]; then
        echo "[HATA] /etc/X11/default-display-manager /usr/sbin/lightdm değil!" >&2
        exit 1
    fi
    if ! ls /etc/rc2.d/S*lightdm >/dev/null 2>&1; then
        echo "[HATA] SysVinit rc2.d altında LightDM başlatma bağı yok!" >&2
        exit 1
    fi
    echo "[OK] LightDM doğrulandı: default-dm=$(cat /etc/X11/default-display-manager), session=${DEFAULT_XSESS}"
    ls -la /usr/bin/X /usr/bin/Xorg /usr/share/xsessions/ /etc/rc2.d/*lightdm* 2>/dev/null || true

    apt-get clean
    rm -rf /var/lib/apt/lists/*
    apt_update_retry
fi

# -----------------------------------------------------------------------
# GÜVENLİK: DSA sınıfı çekirdek/paket yamaları — debootstrap tabanı
# excalibur-security'deki son sürümlere çekilir; ISO bayat çekirdekle
# çıkmaz (ör. güncel Linux 6.12 LTS güvenlik yamaları).
# -----------------------------------------------------------------------
echo "[GÜVENLİK] Güvenlik güncellemeleri uygulanıyor (excalibur-security)..."
apt-get update -qq
apt-get -y dist-upgrade
echo "[GÜVENLİK] linux-image-amd64 = $(dpkg-query -W -f='${Version}' linux-image-amd64 2>/dev/null || echo ?)"
UPG=$(apt-get -s dist-upgrade 2>/dev/null | awk '/^Inst/{c++} END{print c+0}')
echo "[GÜVENLİK] Bekleyen paket güncellemesi: $UPG (beklenen 0)"

# Çift/eski çekirdek kalıntılarını güvenli temizle (en güncel çekirdek her zaman korunur)
LATEST_VMLINUZ=$(ls -1v /boot/vmlinuz-* 2>/dev/null | tail -n1 || true)
LATEST_KPKG=""
if [ -n "$LATEST_VMLINUZ" ]; then
    LATEST_KPKG=$(dpkg-query -S "$LATEST_VMLINUZ" 2>/dev/null | cut -d: -f1 | head -n1 || true)
fi
INSTALLED_KPKGS=$(dpkg-query -W -f='${Package}\n' 'linux-image-[0-9]*-amd64' 2>/dev/null | sort -V || true)
KPKG_COUNT=$(printf '%s\n' "$INSTALLED_KPKGS" | sed '/^$/d' | wc -l)
if [ "$KPKG_COUNT" -gt 1 ] && [ -n "$LATEST_KPKG" ]; then
    OLD_KPKGS=$(printf '%s\n' "$INSTALLED_KPKGS" | grep -vxF "$LATEST_KPKG" || true)
    if [ -n "$OLD_KPKGS" ]; then
        echo "[TEMİZLİK] Eski çekirdek paketleri kaldırılıyor: $OLD_KPKGS (korunan: $LATEST_KPKG)"
        apt-get purge -y $OLD_KPKGS || true
    fi
fi
apt-get autoremove --purge -y || true

# Son temizlik
apt-get clean
rm -rf /var/lib/apt/lists/*

echo "[ALAN RAPORU] Tüm paketler kurulduktan sonra:"
df -h / || true

# -----------------------------------------------------------------------
# Yerel ayarlar (Türkçe & UTF-8 desteği)
# Canlı çekirdek komut satırı da locales=tr_TR.UTF-8 + keyboard-layouts=tr
# taşır (aşağıda isolinux/grub APPEND satırları); burası kurulu sisteme
# ve konsola UTF-8 klavye/font mirası bırakır.
# -----------------------------------------------------------------------
echo "tr_TR.UTF-8 UTF-8" > /etc/locale.gen
echo "en_US.UTF-8 UTF-8" >> /etc/locale.gen
locale-gen
update-locale LANG=tr_TR.UTF-8 LANGUAGE=tr_TR:tr LC_ALL=tr_TR.UTF-8

# Saat dilimi: canlı sistem Europe/Istanbul ile açılır. SysVinit'te
# systemd-timesyncd yoktur; chrony açılışta saati internetten düzeltir.
# (Donanım saati UTC varsayılır; /etc/default/rcS içinde UTC=yes.)
echo "Europe/Istanbul" > /etc/timezone
ln -sf /usr/share/zoneinfo/Europe/Istanbul /etc/localtime
DEBIAN_FRONTEND=noninteractive dpkg-reconfigure -f noninteractive tzdata 2>/dev/null || true
update-rc.d chrony defaults 2>/dev/null || update-rc.d chronyd defaults 2>/dev/null || true

# Konsol ve X11 Türkçe Q klavye + UTF-8 font (boot'taki bozuk karakterlerin
# sistem tarafındaki karşılığı). live-config çekirdek parametresindeki
# keyboard-layouts=tr değerini okuyup aynısını uygular.
mkdir -p /etc/default
cat << 'KBD' > /etc/default/keyboard
XKBMODEL="pc105"
XKBLAYOUT="tr"
XKBVARIANT=""
XKBOPTIONS=""
BACKSPACE="guess"
KBD
cat << 'CONSOLE' > /etc/default/console-setup
CODESET="Lat15"
FONTFACE="VGA"
FONTSIZE="16"
VIDEOMODE=""
CHARMAP="UTF-8"
CONSOLE

# -----------------------------------------------------------------------
# Canlı Oturum Kullanıcısı: ankora
# -----------------------------------------------------------------------
for grp in sudo audio video input render plugdev netdev lp scanner autologin; do
    getent group "$grp" >/dev/null || groupadd -r "$grp" 2>/dev/null || true
done

if ! id -u ankora &>/dev/null; then
    useradd -m -s /bin/bash -u 1000 -G sudo,audio,video,input,render,plugdev,netdev,lp,scanner,autologin ankora
else
    usermod -aG sudo,audio,video,input,render,plugdev,netdev,lp,scanner,autologin ankora 2>/dev/null || true
fi

# Root hesabı doğrudan girişlere kilitlenir
passwd -l root 2>/dev/null || true

# Canlı kullanıcı 'ankora' için varsayılan parola: ankora
echo "ankora:ankora" | chpasswd
passwd -u ankora 2>/dev/null || true

# Canlı oturum: parolasız tam sudo. Eski izin listesi tee/chroot/mount
# içerdiği için zaten root'a eşdeğerdi, ama kurucunun ihtiyaç duyduğu
# mkdir/sh/chmod/cp/blkid/rm komutlarını engelleyip kurulumu kırıyordu.
# Bu dosya yalnızca canlı ortamda geçerlidir; kurucu hedef sistemden siler.
cat << 'SUDO' > /etc/sudoers.d/ankora
ankora ALL=(ALL:ALL) NOPASSWD: ALL
SUDO
chmod 0440 /etc/sudoers.d/ankora

# WebKitGTK sandbox ve tarayıcı süreçleri için yetkisiz kullanıcı ad alanları (userns)
mkdir -p /etc/sysctl.d
echo "kernel.unprivileged_userns_clone = 1" > /etc/sysctl.d/99-userns.conf

# Ankora korumalı sistem durum ve kilit dizini (/var/lib/ankora)
mkdir -p /var/lib/ankora
chown ankora:ankora /var/lib/ankora 2>/dev/null || true
chmod 0750 /var/lib/ankora

# Hostname
echo "ankora-live" > /etc/hostname

# Xorg Kullanıcı Hakları (xserver-xorg-legacy ile ankora kullanıcısının startx çalıştırma izni)
mkdir -p /etc/X11
cat << 'XWRAP' > /etc/X11/Xwrapper.config
allowed_users=anybody
needs_root_rights=yes
XWRAP
chmod 0644 /etc/X11/Xwrapper.config

# Ağ Yapılandırması: Loopback arabirimi (fiziksel arayüzleri NetworkManager yönetir)
mkdir -p /etc/network /etc/NetworkManager/conf.d
cat << 'NETIF' > /etc/network/interfaces
auto lo
iface lo inet loopback
NETIF
cat << 'NMCONF' > /etc/NetworkManager/conf.d/10-ankora-autoconnect.conf
[main]
dns=default
no-auto-default=

[ifupdown]
managed=true

[device]
wifi.scan-rand-mac-address=no
NMCONF
chmod 0644 /etc/NetworkManager/conf.d/10-ankora-autoconnect.conf

# ----------------------------------------------------------------------
# Ağ: Fiziksel arayüzler için DHCP istemcisi (SysVinit)
# /etc/network/interfaces eth0 adını sabit yazar; gerçek arayüz adı
# enp1s0 / ens33 gibi bir değerse ifupdown hiç devreye girmez ve canlı
# sistemde bağlantı hiç kurulmaz. ayaz-net adı değil /sys/class/net/*
# altındaki aygıt kökünü (device) esas alır, her fiziksel arayüz için
# ayrı dhclient başlatır. Chroot-setup.sh içinde çalışıldığı için hem
# betik yazımı hem de update-rc.d doğrudan chroot dosya sisteminde yapılır.
# ----------------------------------------------------------------------
mkdir -p /etc/init.d /run /var/lib/dhcp
cat << 'AYAZNET' > /etc/init.d/ayaz-net
#!/bin/sh
### BEGIN INIT INFO
# Provides:          ayaz-net
# Required-Start:    $network $remote_fs
# Required-Stop:     $network $remote_fs
# Default-Start:     2 3 4 5
# Default-Stop:      0 1 6
# Short-Description: Fiziksel ethernet arayüzleri için DHCP
# Description:       Fiziksel kablolu arayüzleri ayağa kaldırır ve her biri
#                    için ayrı bir dhclient süreci başlatır.
### END INIT INFO
# chkconfig: 2345 90 10
#
# Canlı ISO'da arayüz adı eth0 olmak zorunda değildir (enp1s0, ens33...).

PATH=/usr/local/sbin:/usr/local/bin:/sbin:/bin:/usr/sbin:/usr/bin
RUNDIR=/run
LEASEDIR=/var/lib/dhcp

# Kablosuz, konteyner ve türetilmiş arayüzler dışarıda bırakılır:
# onların bağlantısını wpa_supplicant / docker / vpn kendi üstlenir.
skip_iface() {
    case "$1" in
        lo|wlan*|wlx*|docker*|veth*|tun*|tap*|wg*|tailscale*) return 0 ;;
    esac
    return 1
}

start_iface() {
    name="$1"
    # Aynı arayüz için çalışan bir dhclient varsa ikincisi IP'yi paylaşamaz
    if [ -f "$RUNDIR/dhclient.$name.pid" ] && \
       kill -0 "$(cat "$RUNDIR/dhclient.$name.pid" 2>/dev/null)" 2>/dev/null; then
        return 0
    fi
    ip link set "$name" up 2>/dev/null || ifconfig "$name" up 2>/dev/null || true
    dhclient -nw -pf "$RUNDIR/dhclient.$name.pid" \
             -lf "$LEASEDIR/dhclient.$name.lease" "$name" >/dev/null 2>&1 || true
}

ensure_dns_fallback() {
    has_real=0
    if [ -r /etc/resolv.conf ]; then
        if grep -vE '^[[:space:]]*(#|$)' /etc/resolv.conf 2>/dev/null \
           | grep -E '^[[:space:]]*nameserver[[:space:]]+' \
           | grep -qvE '127\.0\.0\.53|127\.0\.0\.1|::1'; then
            has_real=1
        fi
    fi
    if [ "$has_real" -eq 0 ]; then
        rm -f /etc/resolv.conf 2>/dev/null || true
        printf 'nameserver 1.1.1.1\nnameserver 8.8.8.8\n' > /etc/resolv.conf 2>/dev/null || true
        chmod 0644 /etc/resolv.conf 2>/dev/null || true
    fi
}

nm_and_dhcp_watchdog() {
    sleep 4
    if ip -4 route show default 2>/dev/null | grep -q .; then
        ensure_dns_fallback
        return 0
    fi
    for path in /sys/class/net/*; do
        [ -e "$path" ] || continue
        name="${path##*/}"
        skip_iface "$name" && continue
        [ -d "$path/device" ] || continue
        ip link set "$name" up 2>/dev/null || true
        if command -v nmcli >/dev/null 2>&1; then
            nmcli device set "$name" managed yes >/dev/null 2>&1 || true
            nmcli -w 6 device connect "$name" >/dev/null 2>&1 || true
        fi
        if ! ip -4 route show default 2>/dev/null | grep -q .; then
            start_iface "$name"
        fi
    done
    sleep 2
    ensure_dns_fallback
}

do_start() {
    mkdir -p "$RUNDIR" "$LEASEDIR"
    nm_managed=0
    if [ -x /usr/sbin/NetworkManager ] && ls /etc/rc2.d/S*network-manager >/dev/null 2>&1; then
        nm_managed=1
    fi
    for path in /sys/class/net/*; do
        [ -e "$path" ] || continue
        name="${path##*/}"
        skip_iface "$name" && continue
        # Yalnız fiziksel arayüzlerin altında device kökü vardır
        [ -d "$path/device" ] || continue
        if [ "$nm_managed" -eq 1 ]; then
            ip link set "$name" up 2>/dev/null || ifconfig "$name" up 2>/dev/null || true
        else
            start_iface "$name"
        fi
    done
    ensure_dns_fallback
    if [ "$nm_managed" -eq 1 ]; then
        ( nm_and_dhcp_watchdog ) >/dev/null 2>&1 &
    fi
    return 0
}

do_stop() {
    for pf in "$RUNDIR"/dhclient.*.pid; do
        [ -f "$pf" ] || continue
        pid="$(cat "$pf" 2>/dev/null)"
        [ -n "$pid" ] && kill "$pid" 2>/dev/null
        rm -f "$pf"
    done
    return 0
}

case "$1" in
    start)
        do_start
        ;;
    stop)
        do_stop
        ;;
    restart|force-reload)
        do_stop
        do_start
        ;;
    status)
        # LSB: 0 çalışır, 3 çalışmıyor
        alive=3
        for pf in "$RUNDIR"/dhclient.*.pid; do
            [ -f "$pf" ] || continue
            if kill -0 "$(cat "$pf" 2>/dev/null)" 2>/dev/null; then
                alive=0
            fi
        done
        exit "$alive"
        ;;
    *)
        echo "Kullanım: $0 {start|stop|restart|status}" >&2
        exit 1
        ;;
esac
exit 0
AYAZNET
chmod +x /etc/init.d/ayaz-net

# LSB başlığındaki Default-Start: 2 3 4 5 dizilimi rc2..rc5'te başlatma
# bağlantılarını kurar. insserv $network tesisatını bulamazsa betiği
# reddedebiliyor; böyle durumda bağlantılar elle kurulur (DHCP'siz kalmak
# canlı sistemde bağlantı yok demektir).
if ! update-rc.d ayaz-net defaults; then
    for rl in 2 3 4 5; do
        ln -sf ../init.d/ayaz-net "/etc/rc$rl.d/S01ayaz-net"
    done
    for rl in 0 1 6; do
        ln -sf ../init.d/ayaz-net "/etc/rc$rl.d/K01ayaz-net"
    done
fi
# ifupdown kuruluysa kendi betiği de devreye girsin (varsa)
if [ -f /etc/init.d/networking ]; then
    update-rc.d networking defaults 2>/dev/null || true
fi

# -----------------------------------------------------------------------
# Ağ Yönetimi Servisleri (SysVinit Etkinleştirme)
# -----------------------------------------------------------------------
# NetworkManager kurulur ama SysVinit kurallarına bağlanmazsa canlı
# oturumda hiç başlamaz: Ayaz'daki nmcli tabanlı Wi-Fi taraması
# "NetworkManager (nmcli) kurulu olmalı" hatası verir ve ağ kartları
# görünmez. dbus iş istasyonu servisi de NM'nin ön koşuludur.
if [ -f /etc/init.d/dbus ]; then
    update-rc.d dbus defaults 2>/dev/null || true
fi
if [ -f /etc/init.d/elogind ]; then
    update-rc.d elogind defaults 2>/dev/null || true
fi
if [ -f /etc/init.d/network-manager ]; then
    update-rc.d network-manager defaults 2>/dev/null || true
fi
if [ -f /etc/init.d/cups ]; then
    update-rc.d cups defaults 2>/dev/null || true
fi
if [ -f /etc/init.d/bluetooth ]; then
    update-rc.d bluetooth defaults 2>/dev/null || true
fi
# D-Bus başlamazsa NM de başlamaz; dbus init betiği $network tesisatına
# bağlantı bile olmadan kendi saatini bekler, bu yüzden düz kademe yeterli.

# -----------------------------------------------------------------------
# ZRAM: Sıkıştırılmış RAM Takas Alanı (SysVinit Servisi & Optimizasyon)
# -----------------------------------------------------------------------
cat << 'ZRAMINIT' > /etc/init.d/zram-swap
#!/bin/sh
### BEGIN INIT INFO
# Provides:          zram-swap
# Required-Start:    $local_fs
# Required-Stop:     $local_fs
# Default-Start:     2 3 4 5
# Default-Stop:      0 1 6
# Short-Description: ZRAM Sıkıştırılmış RAM Takas Alanı
### END INIT INFO

case "$1" in
  start)
    modprobe zram num_devices=1 2>/dev/null || true
    if [ -e /dev/zram0 ]; then
      for alg in zstd lz4 lzo; do
        if grep -q "$alg" /sys/block/zram0/comp_algorithm 2>/dev/null; then
          echo "$alg" > /sys/block/zram0/comp_algorithm 2>/dev/null && break
        fi
      done
      MEM_TOTAL_KB=$(grep MemTotal /proc/meminfo 2>/dev/null | awk '{print $2}')
      if [ -n "$MEM_TOTAL_KB" ] && [ "$MEM_TOTAL_KB" -gt 0 ] 2>/dev/null; then
        DISKSIZE=$(( MEM_TOTAL_KB * 1024 / 2 ))
      else
        DISKSIZE=1073741824
      fi
      echo "$DISKSIZE" > /sys/block/zram0/disksize 2>/dev/null || true
      mkswap /dev/zram0 >/dev/null 2>&1 || true
      swapon -p 100 /dev/zram0 2>/dev/null || true
      echo "[ZRAM] Sıkıştırılmış bellek takas alanı aktif: $(( DISKSIZE / 1024 / 1024 )) MB"
    fi
    ;;
  stop)
    swapoff /dev/zram0 2>/dev/null || true
    echo 1 > /sys/block/zram0/reset 2>/dev/null || true
    ;;
  restart|force-reload)
    "$0" stop
    "$0" start
    ;;
  status)
    swapon -s 2>/dev/null | grep zram || echo "zram aktif değil"
    ;;
  *)
    echo "Kullanım: $0 {start|stop|restart|status}" >&2
    exit 1
    ;;
esac
exit 0
ZRAMINIT
chmod +x /etc/init.d/zram-swap
update-rc.d zram-swap defaults 05 95 2>/dev/null || true

# SysVinit Hızlı Paralel Açılış (Fast Parallel Boot)
mkdir -p /etc/default
cat << 'RCS_CONF' > /etc/default/rcS
# Ankora Linux 3.5 Hızlı Paralel Açılış
CONCURRENCY=makefile
UTC=yes
VERBOSE=no
FSCKFIX=no
RCS_CONF

# Kernel ZRAM bellek optimizasyonları (Ultra-Low RAM hedefi)
mkdir -p /etc/sysctl.d
cat << 'SYSCTL_ZRAM' > /etc/sysctl.d/99-zram.conf
vm.swappiness = 100
vm.page-cluster = 0
vm.vfs_cache_pressure = 150
vm.watermark_boost_factor = 0
vm.dirty_background_ratio = 5
vm.dirty_ratio = 10
SYSCTL_ZRAM

# -----------------------------------------------------------------------
# X11 Otomatik Kiosk Başlatıcı (yalnız Ayaz-only modunda tty1->startx; LightDM varsa LightDM açar)
# -----------------------------------------------------------------------
install -m 0755 /.ankora-xinitrc /home/ankora/.xinitrc
chmod +x /home/ankora/.xinitrc
cp /home/ankora/.xinitrc /etc/skel/.xinitrc

if [ "${ANKORA_DE:-ayaz}" = "ayaz" ]; then
    # SysVinit Otomatik Giriş (Getty inittab)
    mkdir -p /etc/inittab.d
    if [ ! -f /etc/inittab ] && [ -f /usr/share/sysvinit/inittab ]; then
        cp /usr/share/sysvinit/inittab /etc/inittab
    fi
    if [ -f /etc/inittab ]; then
        if grep -q "tty1" /etc/inittab; then
            sed -i -E 's|^[0-9a-zA-Z]+:([0-9]+):respawn:/sbin/getty.*tty1.*|1:\1:respawn:/sbin/getty --autologin ankora 38400 tty1 linux|' /etc/inittab
        else
            echo "1:2345:respawn:/sbin/getty --autologin ankora 38400 tty1 linux" >> /etc/inittab
        fi
    fi

    cat << 'PROFILE' >> /home/ankora/.profile
if [ -z "$DISPLAY" ] && [ "$(tty 2>/dev/null)" = "/dev/tty1" ]; then
    if [ -e /tmp/ankora-desktop-failed ]; then
        echo "Masaüstü önceki denemede başlatılamadı. Günlük: /tmp/ayaz.log"
        echo "Yeniden denemek için: rm /tmp/ankora-desktop-failed && startx"
    else
        if command -v plymouth >/dev/null 2>&1 && plymouth --ping >/dev/null 2>&1; then
            plymouth quit 2>/dev/null || sudo plymouth quit 2>/dev/null || true
        fi
        exec startx -- "vt${XDG_VTNR:-1}" > ~/.xsession-errors 2>&1
    fi
fi
PROFILE
fi
chown -R ankora:ankora /home/ankora
cp /home/ankora/.profile /etc/skel/.profile

# -----------------------------------------------------------------------
# INITRAMFS GÜNCELLEMESİ — live-boot modüllerinin initrd'ye eklenmesi
# Bu adım olmazsa ISO boot sırasında root dosya sistemi bulunamaz!
# squashfs/loop/iso9660 çekirdekte gömülü değildir; initrd'ye zorlanır.
# Aksi halde açılış "Unable to find a medium containing a live file
# system" hatasıyla kernel panic'e düşer.
# -----------------------------------------------------------------------
echo "[KRİTİK] initramfs güncelleniyor (live-boot modülleri enjekte ediliyor)..."
mkdir -p /etc/initramfs-tools
for _mod in overlay squashfs loop iso9660 sr_mod sd_mod usb_storage uhci_hcd ohci_hcd ehci_hcd xhci_hcd; do
    grep -qx "$_mod" /etc/initramfs-tools/modules 2>/dev/null || echo "$_mod" >> /etc/initramfs-tools/modules
done
unset _mod
# İnce (modüler) initramfs yerine tam donanım kapsama: farklı makinelerde
# disk/usb denetçisi bulunamazsa panic kaçınılmaz olur.
if grep -q '^MODULES=' /etc/initramfs-tools/initramfs.conf 2>/dev/null; then
    sed -i 's/^MODULES=.*/MODULES=most/' /etc/initramfs-tools/initramfs.conf
else
    echo "MODULES=most" >> /etc/initramfs-tools/initramfs.conf
fi
update-initramfs -u -k all

# Canlı imaj için resmi APT 3.0 deb822 kaynak listesi ve ağ zaman aşımı/yeniden deneme ayarları
DEVUAN_ARCHIVE_KEY="/usr/share/keyrings/devuan-archive-keyring.pgp"
[ -f "$DEVUAN_ARCHIVE_KEY" ] || DEVUAN_ARCHIVE_KEY="/usr/share/keyrings/devuan-archive-keyring.gpg"
chmod 0644 /usr/share/keyrings/*.gpg /usr/share/keyrings/*.pgp 2>/dev/null || true
rm -f /etc/apt/trusted.gpg.d/devuan-removed-keys.* \
      /etc/apt/trusted.gpg.d/devuan-keyring.gpg \
      /etc/apt/trusted.gpg.d/devuan-keyring.pgp \
      /etc/apt/trusted.gpg.d/devuan-archive-keyring.* \
      /etc/apt/sources.list.d/brave-browser-release.list \
      /etc/apt/sources.list.d/brave-browser.sources 2>/dev/null || true

cat << SOURCES > /etc/apt/sources.list.d/devuan.sources
Types: deb
URIs: https://pkgmaster.devuan.org/merged
Suites: excalibur excalibur-security excalibur-updates
Components: main contrib non-free non-free-firmware
Signed-By: ${DEVUAN_ARCHIVE_KEY}
SOURCES
cat << 'LEGACY_COMMENT' > /etc/apt/sources.list
# Ankora Linux (Devuan 6 Excalibur) resmî APT 3.0 kaynakları
# /etc/apt/sources.list.d/devuan.sources dosyasında Signed-By ile tanımlıdır.
LEGACY_COMMENT

cat << 'APTNET' > /etc/apt/apt.conf.d/03-ankora-network
DPkg::Lock::Timeout "30";
Acquire::Retries "3";
Acquire::http::Timeout "20";
Acquire::https::Timeout "20";
APTNET

# Çift yığınlı (dual-stack) ağlarda bozuk IPv6 yüzünden APT/Flatpak bağlantıları kilitlenmesin:
# IPv4 varsa getaddrinfo öncelikle IPv4 adreslerini dener (saf IPv6 hâlâ çalışır).
if [ -f /etc/gai.conf ]; then
    sed -i -E 's/^#[[:space:]]*(precedence[[:space:]]+::ffff:0:0\/96[[:space:]]+100)/\1/' /etc/gai.conf 2>/dev/null || true
    grep -qE '^[[:space:]]*precedence[[:space:]]+::ffff:0:0/96[[:space:]]+100' /etc/gai.conf 2>/dev/null \
        || printf '\nprecedence ::ffff:0:0/96  100\n' >> /etc/gai.conf
else
    printf 'precedence ::ffff:0:0/96  100\n' > /etc/gai.conf
fi

# live-config 0140-xinit kancasının sessiz 'while true; do startx; done' döngüsü
# yerine .profile içindeki kontrollü Xorg/plymouth başlatıcısı çalışsın.
mkdir -p /var/lib/live/config
touch /var/lib/live/config/xinit
rm -f /etc/profile.d/zz-live-config_xinit.sh 2>/dev/null || true

# ZORUNLU APT 3.0 GÜVENLİK KAPISI: dist-upgrade sonrası (apt 3.0.4devuan1 + sqv)
# tüm depoların GPG/OpenPGP imza doğrulaması hatasız ve uyarısız geçmelidir.
echo "[DOĞRULAMA] Final APT 3.0 depo imza ve güvenlik denetimi..."
APT_VERIFY_RC=1
for _vtry in 1 2; do
    if LC_ALL=C apt-get update >/tmp/apt-final-verify.log 2>&1; then
        APT_VERIFY_RC=0
        break
    fi
    sleep 5
done
cat /tmp/apt-final-verify.log
if [ "$APT_VERIFY_RC" -ne 0 ] || grep -qiE '^(E:|W:.*(GPG|NO_PUBKEY|EXPKEYSIG|BADSIG|SHA1|sqv|insecure|not signed|untrusted|Signed-By|policy|conflict|Configured multiple times))' /tmp/apt-final-verify.log; then
    echo "[HATA] Final APT 3.0 güvenlik/imza denetimi başarısız (rc=$APT_VERIFY_RC)!" >&2
    exit 1
fi
rm -f /tmp/apt-final-verify.log
echo "[OK] Final APT 3.0 depo güvenlik ve OpenPGP imza denetimi hatasız geçti."

# Son temizlik
apt-get clean
rm -rf /var/lib/apt/lists/* /tmp/* /var/tmp/*

# Gereksiz doc, man, locale dosyalarını temizle
rm -rf /usr/share/doc/* /usr/share/man/* /usr/share/info/* 2>/dev/null || true
rm -rf /usr/share/lintian/* /usr/share/linda/* 2>/dev/null || true

echo "[ALAN RAPORU] Son durum:"
df -h / || true
du -sh / 2>/dev/null || true
EOF

chmod +x "$CHROOT_DIR/chroot-setup.sh"
# .xinitrc tek kaynaktan gelir: depodaki scripts/xinitrc chroot icine kopyalanir.
cp -f "$ROOT_DIR/scripts/xinitrc" "$CHROOT_DIR/.ankora-xinitrc"
chroot "$CHROOT_DIR" env ANKORA_DE="$ANKORA_DE" ANKORA_WORKSHOP="$ANKORA_WORKSHOP" /chroot-setup.sh
rm -f "$CHROOT_DIR/chroot-setup.sh" "$CHROOT_DIR/.ankora-xinitrc"

# 6.b Örnek belgeler: canlı oturum ankora ile çalışır, /root/Belgeler'e
# erişemez. Ofis ve Dosyalar GERÇEK açılan belgeler (PDF, MD, TXT) sunar;
# aynı örnek belgeler /etc/skel/Belgeler altına da kopyalanır ki kurulu
# sistemdeki yeni kullanıcılar da doğrudan açabilsin.
BDIR="$CHROOT_DIR/home/ankora/Belgeler"
mkdir -p "$BDIR"
if command -v python3 >/dev/null 2>&1; then
    python3 - "$BDIR/ankora-sistem-rehberi.pdf" "$AYAZ_VERSION" <<'PYPDF'
import sys
out_path, ver = sys.argv[1], sys.argv[2]
lines = [
    f"Ankora Linux {ver} 'Bora' - Sistem Rehberi",
    "================================================",
    "",
    "Taban Sistem   : Devuan GNU/Linux 6 (Excalibur)",
    "Init Sistemi   : SysVinit (systemd-free)",
    "Cekirdek       : Linux 6.12 LTS",
    "Masaustu       : Ayaz DE (Tauri 2 + WebKitGTK 4.1)",
    "Paket Sistemi  : APT 3.0 (Signed-By) + Flathub",
    "Varsayilan Web : Brave Browser",
    "Akilli Tahta   : Fatih Kalem + ETA Dokunmatik Surucu",
    "Yazici/Tarayici: CUPS + Gutenprint + SANE",
    "",
    "Hizli Kisayollar:",
    "  Super / Ctrl+Space : Baslat Menusu",
    "  Alt+Space          : Evrensel Hizli Arama (Spotlight)",
    "  Ctrl+Alt+T         : Terminal",
    "  Super+L            : Ekrani Kilitle",
    "  Super+Sol/Sag/Ust  : Pencere Hizalama (Snap)",
    "",
    "Resmi Depo: https://github.com/Ankora-Linux/Ankora",
]
def esc(s):
    return s.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")
ops = ["BT", "/F1 15 Tf", "50 760 Td", f"({esc(lines[0])}) Tj", "/F1 10.5 Tf", "0 -22 Td"]
for ln in lines[1:]:
    ops.append(f"({esc(ln)}) Tj")
    ops.append("0 -16 Td")
ops.append("ET")
stream = "\n".join(ops).encode("latin-1", "replace")
objs = [
    b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n",
    b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n",
    b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>\nendobj\n",
    b"4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>\nendobj\n",
    f"5 0 obj\n<< /Length {len(stream)} >>\nstream\n".encode("ascii") + stream + b"\nendstream\nendobj\n",
]
buf = bytearray(b"%PDF-1.4\n")
offsets = [0]
for obj in objs:
    offsets.append(len(buf))
    buf.extend(obj)
xref_pos = len(buf)
buf.extend(f"xref\n0 {len(offsets)}\n0000000000 65535 f \n".encode("ascii"))
for off in offsets[1:]:
    buf.extend(f"{off:010d} 00000 n \n".encode("ascii"))
buf.extend(f"trailer\n<< /Size {len(offsets)} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n".encode("ascii"))
with open(out_path, "wb") as f:
    f.write(buf)
PYPDF
fi
if grep -q '%PDF' "$BDIR/ankora-sistem-rehberi.pdf" 2>/dev/null; then
    echo "[BELGE] ankora-sistem-rehberi.pdf yazildi ($(stat -c%s "$BDIR/ankora-sistem-rehberi.pdf") bayt)"
else
    echo "[BELGE] UYARI: PDF olusturulamadi"
    rm -f "$BDIR/ankora-sistem-rehberi.pdf"
fi
cat << 'KIOSKTXT' > "$BDIR/kiosk-ayarlari.txt"
Ankora Linux 5.0.0 — Kiosk Yapılandırma Raporu
=============================================

Taban            : Devuan GNU/Linux 6 (excalibur)
Init sistemi     : SysVinit (systemd yok)
Çekirdek         : Linux 6.12 LTS
Masaüstü         : Ayaz DE (Ayaz · Ankora Linux)
Pencere motoru   : Tauri 2 + WebKitGTK 4.1
Otomatik giriş   : tty1 getty --autologin ankora → startx
Ekran düzeltmesi : Yalnızca çözünürlük çok düşükse xrandr -s 1280x800
Paket yöneticisi : Yazılım Mağazası (apt tabanlı)

Bu dosya Ayaz Dosyalar ve Ofis uygulamalarından açılabilir.
Kiosk kilit ekranı ve widget ayarları Ayarlar penceresinden yönetilir.
KIOSKTXT
cat << 'KIOSKMD' > "$BDIR/kiosk-ayarlari.md"
# Ankora Linux 5.0.0 — Kiosk Yapılandırma Raporu

- Taban: Devuan 6 Excalibur (SysVinit, systemd-free)
- Çekirdek: Linux 6.12 LTS
- Pencere motoru: Tauri 2 + WebKitGTK 4.1
- Otomatik giriş: tty1 getty --autologin ankora → startx
- Ekran: xrandr donanım kontrolü, yalnız düşük çözünürlükte düzeltme
- Bellek: ZRAM + disk swap hiyerarşisi

Bu belge Ayaz Ofis yerel belge işleyicisi tarafından render edilir.
KIOSKMD
# Sayısal chown: betik host'ta koşuyor, host'ta "ankora" kullanıcı adı
# yok (set -euo pipefail ad-üstü chown'u öldürürdü). Canlı sistemde
# ankora = uid/gid 1000 (e2e --userspec=1000:1000 ile doğrulandı).
chown -R 1000:1000 "$BDIR"
echo "[BELGE] Belgeler/ icerigi: $(ls "$BDIR" | tr '\n' ' ')"

# 6.c Türkçe XDG klasörleri: dosya yöneticisi, Başlat menüsü ve Ofis bu
# adları bekler; oluşturulmazsa kullanıcı kendi evinde boş kalır. Aynı
# içerik skel'e de konur ki kurulumdan sonraki kullanıcılar da alsın.
# Sayısal chown: betik host'ta koşuyor, host'ta "ankora" kullanıcı adı yok
# (set -euo pipefail ad-üstü chown'u öldürürdü); canlı sistemde uid/gid 1000.
XDG_HOME="$CHROOT_DIR/home/ankora"
for xdg_d in Masaüstü İndirilenler Belgeler Müzik Resimler Videolar; do
    mkdir -p "$XDG_HOME/$xdg_d"
done
mkdir -p "$XDG_HOME/.config"
cat << 'USERDIRS' > "$XDG_HOME/.config/user-dirs.dirs"
XDG_DESKTOP_DIR="$HOME/Masaüstü"
XDG_DOWNLOAD_DIR="$HOME/İndirilenler"
XDG_DOCUMENTS_DIR="$HOME/Belgeler"
XDG_MUSIC_DIR="$HOME/Müzik"
XDG_PICTURES_DIR="$HOME/Resimler"
XDG_VIDEOS_DIR="$HOME/Videolar"
USERDIRS
cat << 'MIME_USER' > "$XDG_HOME/.config/mimeapps.list"
[Default Applications]
x-scheme-handler/http=brave-browser.desktop
x-scheme-handler/https=brave-browser.desktop
text/html=brave-browser.desktop
application/xhtml+xml=brave-browser.desktop
MIME_USER
mkdir -p "$CHROOT_DIR/etc/skel/.config"
cp "$XDG_HOME/.config/mimeapps.list" "$CHROOT_DIR/etc/skel/.config/mimeapps.list"
for xdg_d in Masaüstü İndirilenler Belgeler Müzik Resimler Videolar; do
    mkdir -p "$CHROOT_DIR/etc/skel/$xdg_d"
done
cp -f "$BDIR/"* "$CHROOT_DIR/etc/skel/Belgeler/" 2>/dev/null || true
cp "$XDG_HOME/.config/user-dirs.dirs" "$CHROOT_DIR/etc/skel/.config/user-dirs.dirs"
chown -R 1000:1000 "$XDG_HOME/.config" \
    "$XDG_HOME/Masaüstü" "$XDG_HOME/İndirilenler" "$XDG_HOME/Belgeler" \
    "$XDG_HOME/Müzik" "$XDG_HOME/Resimler" "$XDG_HOME/Videolar"
echo "[XDG] Türkçe klasörler: $(ls "$XDG_HOME" | tr '\n' ' ')"

# 7. Ayaz DE Paketinin Sisteme Enjekte Edilmesi
echo "[4/8] Ayaz DE ikili dosyası ve sistem bileşenleri sisteme kopyalanıyor..."
# Eğer dist altında deb yoksa ve host ortamında cargo/npm mevcutsa otomatik derle
if [ ! -f "$ROOT_DIR/dist/ayaz-de-latest-amd64.deb" ] && [ ! -f "$ROOT_DIR/src-tauri/target/release/ayaz-de" ]; then
    echo "[BİLGİ] Ayaz DE paketi bulunamadı, host ortamında derleme başlatılıyor..."
    if command -v cargo &>/dev/null && command -v npm &>/dev/null; then
        bash "$ROOT_DIR/scripts/package-deb.sh" || echo "[UYARI] Paketleme tamamlanamadı, mevcut dosyalarla devam ediliyor..."
    fi
fi

# Arayüz web bileşenlerini her zaman /usr/share/ayaz altına aktar
mkdir -p "$CHROOT_DIR/usr/share/ayaz"
cp -r "$ROOT_DIR/src/"* "$CHROOT_DIR/usr/share/ayaz/"

# .deb varsa kur (güncelleyici paket kimliği + ayaz-de ikilisi için)
if [ -f "$ROOT_DIR/dist/ayaz-de-latest-amd64.deb" ]; then
    DEB_PATH="$ROOT_DIR/dist/ayaz-de-latest-amd64.deb"
    if find "$ROOT_DIR/src" "$ROOT_DIR/src-tauri/src" "$ROOT_DIR/src-tauri/tauri.conf.json" "$ROOT_DIR/scripts" -newer "$DEB_PATH" -print -quit 2>/dev/null | grep -q .; then
        echo "[UYARI] dist/ayaz-de-latest-amd64.deb kaynaktan eski; yeniden derleniyor..."
        bash "$ROOT_DIR/scripts/package-deb.sh" || echo "[UYARI] Yeniden derleme basarisiz, mevcut .deb ile devam ediliyor..."
    fi
    echo "[BİLGİ] Önceden derlenmiş Ayaz DE .deb paketi kuruluyor..."
    cp "$ROOT_DIR/dist/ayaz-de-latest-amd64.deb" "$CHROOT_DIR/tmp/ayaz.deb"
    chroot "$CHROOT_DIR" bash -c "dpkg -i /tmp/ayaz.deb || apt-get install -f -y; rm -f /tmp/ayaz.deb"
fi
# Tek Masaüstü İkilisi (P0 #1 / P2): Tüm oturum /usr/bin/ayaz-de (Tauri 2) üzerinden çalışır.
if [ ! -x "$CHROOT_DIR/usr/bin/ayaz-de" ] && [ -x "$ROOT_DIR/src-tauri/target/release/ayaz-de" ]; then
    install -m 0755 "$ROOT_DIR/src-tauri/target/release/ayaz-de" "$CHROOT_DIR/usr/bin/ayaz-de"
fi
if [ ! -x "$CHROOT_DIR/usr/bin/ayaz-de" ]; then
    echo "[HATA] /usr/bin/ayaz-de ikilisi chroot içinde bulunamadı! Önce package-deb.sh ile derleyin." >&2
    exit 2
fi
ln -sf /usr/bin/ayaz-de "$CHROOT_DIR/usr/bin/ayaz"
mkdir -p "$CHROOT_DIR/etc/ankora"
printf '%s\n' "$AYAZ_VERSION" > "$CHROOT_DIR/etc/ankora/version"
chmod 0644 "$CHROOT_DIR/etc/ankora/version"

# XDG ve Desktop Entegrasyonu
mkdir -p "$CHROOT_DIR/etc/xdg/openbox" "$CHROOT_DIR/usr/share/ayaz" "$CHROOT_DIR/etc/skel/.config/openbox" "$CHROOT_DIR/home/ankora/.config/openbox"
cp "$ROOT_DIR/scripts/openbox-rc.xml" "$CHROOT_DIR/etc/xdg/openbox/rc.xml" || true
# Ankora önyükleyici ve açılış temaları (canlı sistem + kurulum hedefi için
# /usr/share/ayaz altında; kurulum aracı buradan /target altına taşır).
mkdir -p "$CHROOT_DIR/usr/share/ayaz/grub-theme-ankora" "$CHROOT_DIR/usr/share/ayaz/plymouth-theme-ankora"
cp "$ROOT_DIR/scripts/grub-theme-ankora/theme.txt" "$CHROOT_DIR/usr/share/ayaz/grub-theme-ankora/theme.txt" || true
cp "$ROOT_DIR/scripts/ankora-grub-default" "$CHROOT_DIR/usr/share/ayaz/ankora-grub-default" || true
cp "$ROOT_DIR/scripts/plymouth-theme-ankora/ankora.plymouth" "$CHROOT_DIR/usr/share/ayaz/plymouth-theme-ankora/ankora.plymouth" || true
cp "$ROOT_DIR/scripts/plymouth-theme-ankora/ankora.script" "$CHROOT_DIR/usr/share/ayaz/plymouth-theme-ankora/ankora.script" || true
# Canlı sistemin kendi açılış teması da Ankora olur (plymouth varsa).
mkdir -p "$CHROOT_DIR/usr/share/plymouth/themes/ankora"
cp "$ROOT_DIR/scripts/plymouth-theme-ankora/ankora.plymouth" "$CHROOT_DIR/usr/share/plymouth/themes/ankora/ankora.plymouth" || true
cp "$ROOT_DIR/scripts/plymouth-theme-ankora/ankora.script" "$CHROOT_DIR/usr/share/plymouth/themes/ankora/ankora.script" || true
if chroot "$CHROOT_DIR" plymouth-set-default-theme -R ankora 2>"$WORK_DIR/plymouth-theme.log"; then
    echo "[OK] Plymouth teması: ankora"
else
    echo "[UYARI] plymouth-set-default-theme başarısız, ayrıntı: $WORK_DIR/plymouth-theme.log" >&2
    chroot "$CHROOT_DIR" plymouth-set-default-theme ankora 2>/dev/null || true
    chroot "$CHROOT_DIR" update-initramfs -u -k all 2>/dev/null || true
fi
# Faz tahta dokunmatik sürücüsü (varsayılan): ETA yardımcısı + udev + Xorg.
cp "$ROOT_DIR/scripts/eta-touchdrv" "$CHROOT_DIR/usr/bin/eta-touchdrv" || true
chmod +x "$CHROOT_DIR/usr/bin/eta-touchdrv" || true
mkdir -p "$CHROOT_DIR/usr/share/applications" "$CHROOT_DIR/usr/share/ayaz"
cp "$ROOT_DIR/scripts/eta-touchdrv.desktop" "$CHROOT_DIR/usr/share/applications/eta-touchdrv.desktop" || true
cp "$ROOT_DIR/scripts/eta-touchdrv" "$CHROOT_DIR/usr/share/ayaz/eta-touchdrv" || true
# FairyWren-2617 tam ikon seti (FairyWren_Dark & FairyWren_Light) + Ayaz seçkisi
if [ -f "$ROOT_DIR/third_party/fairywren/FairyWren-2617.tar.xz" ]; then
    mkdir -p "$CHROOT_DIR/usr/share/icons"
    tar -xJf "$ROOT_DIR/third_party/fairywren/FairyWren-2617.tar.xz" -C "$CHROOT_DIR/usr/share/icons"
    rm -f "$CHROOT_DIR/usr/share/icons/FairyWren_Colour_change.sh"
    for _fw_dir in "$CHROOT_DIR/usr/share/icons/FairyWren_Dark" "$CHROOT_DIR/usr/share/icons/FairyWren_Light"; do
        if [ -d "$_fw_dir" ]; then
            chmod -R a+rX "$_fw_dir" 2>/dev/null || true
            chroot "$CHROOT_DIR" gtk-update-icon-cache -f "/usr/share/icons/$(basename "$_fw_dir")" 2>/dev/null || true
        fi
    done
    unset _fw_dir
    echo "[OK] İkon temaları kuruldu: FairyWren_Dark & FairyWren_Light"
elif [ -d "$ROOT_DIR/third_party/fairywren/FairyWren_Ayaz" ]; then
    mkdir -p "$CHROOT_DIR/usr/share/icons"
    cp -r "$ROOT_DIR/third_party/fairywren/FairyWren_Ayaz" "$CHROOT_DIR/usr/share/icons/" || true
    chroot "$CHROOT_DIR" gtk-update-icon-cache -f /usr/share/icons/FairyWren_Ayaz 2>/dev/null || true
    echo "[OK] İkon teması: FairyWren_Ayaz"
else
    echo "[UYARI] third_party/fairywren yok; yedek ikon teması Papirus kalır" >&2
fi
if [ -d "$ROOT_DIR/third_party/fatih-kalem" ]; then
    echo "[BİLGİ] Fatih Kalem akıllı tahta uygulaması chroot içine kuruluyor..."
    make -C "$ROOT_DIR/third_party/fatih-kalem" install DESTDIR="$CHROOT_DIR" PREFIX=/usr || true
    echo "[OK] Fatih Kalem /usr/share/fatih-kalem ve /usr/bin/fatih-kalem altına kuruldu"
fi
mkdir -p "$CHROOT_DIR/lib/udev/rules.d"
cp "$ROOT_DIR/scripts/99-faz-touch.rules" "$CHROOT_DIR/lib/udev/rules.d/99-faz-touch.rules" || true
mkdir -p "$CHROOT_DIR/usr/share/X11/xorg.conf.d" "$CHROOT_DIR/etc/X11/xorg.conf.d"
cp "$ROOT_DIR/scripts/99-faz-touch.conf" "$CHROOT_DIR/usr/share/X11/xorg.conf.d/99-faz-touch.conf" || true
cp "$ROOT_DIR/scripts/openbox-rc.xml" "$CHROOT_DIR/usr/share/ayaz/openbox-rc.xml" || true
cp "$ROOT_DIR/scripts/openbox-rc.xml" "$CHROOT_DIR/etc/skel/.config/openbox/rc.xml" || true
cp "$ROOT_DIR/scripts/openbox-rc.xml" "$CHROOT_DIR/home/ankora/.config/openbox/rc.xml" || true
chown -R 1000:1000 "$CHROOT_DIR/home/ankora/.config" 2>/dev/null || true

cp "$ROOT_DIR/scripts/ayaz-ctl" "$CHROOT_DIR/usr/bin/ayaz-ctl" || true
chmod +x "$CHROOT_DIR/usr/bin/ayaz-ctl" || true
cp "$ROOT_DIR/scripts/ayaz-session" "$CHROOT_DIR/usr/bin/ayaz-session" || true
chmod +x "$CHROOT_DIR/usr/bin/ayaz-session" || true

cp "$ROOT_DIR/scripts/ayaz.desktop" "$CHROOT_DIR/usr/share/applications/ayaz.desktop" || true
cp "$ROOT_DIR/scripts/ayaz-session.desktop" "$CHROOT_DIR/usr/share/xsessions/ayaz.desktop" || true
cp "$ROOT_DIR/scripts/ayaz-update-helper.sh" "$CHROOT_DIR/usr/local/bin/ayaz-update-helper" || true
chmod 0755 "$CHROOT_DIR/usr/local/bin/ayaz-update-helper" || true
chown root:root "$CHROOT_DIR/usr/local/bin/ayaz-update-helper" 2>/dev/null || true

cp "$ROOT_DIR/scripts/ayaz-pkg-helper.sh" "$CHROOT_DIR/usr/local/bin/ayaz-pkg-helper" || true
chmod 0755 "$CHROOT_DIR/usr/local/bin/ayaz-pkg-helper" || true
chown root:root "$CHROOT_DIR/usr/local/bin/ayaz-pkg-helper" 2>/dev/null || true

cp "$ROOT_DIR/scripts/ankora-doctor.sh" "$CHROOT_DIR/usr/local/bin/ankora-doctor" || true
chmod 0755 "$CHROOT_DIR/usr/local/bin/ankora-doctor" || true
chown root:root "$CHROOT_DIR/usr/local/bin/ankora-doctor" 2>/dev/null || true

cp "$ROOT_DIR/scripts/ankora-ollama-install.sh" "$CHROOT_DIR/usr/local/bin/ankora-ollama-install" || true
chmod 0755 "$CHROOT_DIR/usr/local/bin/ankora-ollama-install" || true
chown root:root "$CHROOT_DIR/usr/local/bin/ankora-ollama-install" 2>/dev/null || true

cp "$ROOT_DIR/scripts/ankora-export-xfce.sh" "$CHROOT_DIR/usr/local/bin/ankora-export-xfce" || true
chmod 0755 "$CHROOT_DIR/usr/local/bin/ankora-export-xfce" || true
chown root:root "$CHROOT_DIR/usr/local/bin/ankora-export-xfce" 2>/dev/null || true

cp "$ROOT_DIR/scripts/ankora-export-kde.sh" "$CHROOT_DIR/usr/local/bin/ankora-export-kde" || true
chmod 0755 "$CHROOT_DIR/usr/local/bin/ankora-export-kde" || true
chown root:root "$CHROOT_DIR/usr/local/bin/ankora-export-kde" 2>/dev/null || true

cp "$ROOT_DIR/scripts/ankora-ai-toggle" "$CHROOT_DIR/usr/local/bin/ankora-ai-toggle" || true
chmod 0755 "$CHROOT_DIR/usr/local/bin/ankora-ai-toggle" || true
chown root:root "$CHROOT_DIR/usr/local/bin/ankora-ai-toggle" 2>/dev/null || true

mkdir -p "$CHROOT_DIR/usr/share/backgrounds/ankora"
cp "$ROOT_DIR/assets/wallpaper-mountain.jpg" "$CHROOT_DIR/usr/share/backgrounds/ankora/wallpaper-mountain.jpg" 2>/dev/null || true

if [ "$ANKORA_WORKSHOP" = "1" ]; then
    mkdir -p "$CHROOT_DIR/home/ankora/Masaüstü" "$CHROOT_DIR/etc/skel/Masaüstü"
    mkdir -p "$CHROOT_DIR/var/lib/ankora"
    chroot "$CHROOT_DIR" dpkg-query -W -f='${Package}\n' | sort -u > "$CHROOT_DIR/var/lib/ankora/base-packages.txt" || true
    cat << 'WSXFCE' > "$CHROOT_DIR/home/ankora/Masaüstü/Xfce-Ayarlarini-Kaydet.desktop"
[Desktop Entry]
Name=Xfce Ayarlarını Kaydet
Comment=Yaptığınız Xfce özelleştirmelerini ankora-xfce-ayarlar.tar.gz olarak kaydeder
Exec=/usr/local/bin/ankora-export-xfce
Icon=document-save
Terminal=true
Type=Application
Categories=Utility;
WSXFCE
    cat << 'WSKDE' > "$CHROOT_DIR/home/ankora/Masaüstü/KDE-Ayarlarini-Kaydet.desktop"
[Desktop Entry]
Name=KDE Ayarlarını Kaydet
Comment=Yaptığınız KDE Plasma özelleştirmelerini ankora-kde-ayarlar.tar.gz olarak kaydeder
Exec=/usr/local/bin/ankora-export-kde
Icon=document-save
Terminal=true
Type=Application
Categories=Utility;
WSKDE
    chmod 0755 "$CHROOT_DIR/home/ankora/Masaüstü/"*.desktop
    cp "$CHROOT_DIR/home/ankora/Masaüstü/"*.desktop "$CHROOT_DIR/etc/skel/Masaüstü/" 2>/dev/null || true
    chown -R 1000:1000 "$CHROOT_DIR/home/ankora/Masaüstü" 2>/dev/null || true
fi

cp "$ROOT_DIR/scripts/ankora-updater-sudoers" "$CHROOT_DIR/etc/sudoers.d/ankora-updater" || true
sed -i 's/\r$//' "$CHROOT_DIR/etc/sudoers.d/ankora-updater" 2>/dev/null || true
chmod 0440 "$CHROOT_DIR/etc/sudoers.d/ankora-updater" || true
chown root:root "$CHROOT_DIR/etc/sudoers.d/ankora-updater" 2>/dev/null || true

mkdir -p "$CHROOT_DIR/etc/polkit-1/rules.d" "$CHROOT_DIR/usr/share/polkit-1/rules.d" "$CHROOT_DIR/usr/share/polkit-1/actions"
chmod 0755 "$CHROOT_DIR/etc/polkit-1" "$CHROOT_DIR/etc/polkit-1/rules.d" "$CHROOT_DIR/usr/share/polkit-1" "$CHROOT_DIR/usr/share/polkit-1/rules.d" 2>/dev/null || true
cp "$ROOT_DIR/scripts/49-ankora-admin.rules" "$CHROOT_DIR/etc/polkit-1/rules.d/49-ankora-admin.rules" || true
cp "$ROOT_DIR/scripts/49-ankora-admin.rules" "$CHROOT_DIR/usr/share/polkit-1/rules.d/49-ankora-admin.rules" || true
cp "$ROOT_DIR/scripts/org.ankora.ayaz.pkg-helper.policy" "$CHROOT_DIR/usr/share/polkit-1/actions/org.ankora.ayaz.pkg-helper.policy" || true
chmod 0644 "$CHROOT_DIR/etc/polkit-1/rules.d/49-ankora-admin.rules" "$CHROOT_DIR/usr/share/polkit-1/rules.d/49-ankora-admin.rules" "$CHROOT_DIR/usr/share/polkit-1/actions/org.ankora.ayaz.pkg-helper.policy" || true
chown root:root "$CHROOT_DIR/etc/polkit-1/rules.d/49-ankora-admin.rules" "$CHROOT_DIR/usr/share/polkit-1/rules.d/49-ankora-admin.rules" "$CHROOT_DIR/usr/share/polkit-1/actions/org.ankora.ayaz.pkg-helper.policy" 2>/dev/null || true

if command -v visudo >/dev/null 2>&1; then
    visudo -cf "$CHROOT_DIR/etc/sudoers.d/ankora-updater" || {
        echo "[HATA] Sudoers kural doğrulama hatası!" >&2
        exit 1
    }
fi

# Masaüstü ve Sistem Marka İkonlarını + Ayaz Duvar Kağıtlarını Yerleştir
mkdir -p "$CHROOT_DIR/usr/share/pixmaps" "$CHROOT_DIR/usr/share/icons/hicolor/512x512/apps" "$CHROOT_DIR/usr/share/icons/hicolor/scalable/apps"
cp "$ROOT_DIR/assets/logo.png" "$CHROOT_DIR/usr/share/pixmaps/ayaz.png" 2>/dev/null || true
cp "$ROOT_DIR/assets/logo.png" "$CHROOT_DIR/usr/share/pixmaps/ankora.png" 2>/dev/null || true
cp "$ROOT_DIR/assets/logo.png" "$CHROOT_DIR/usr/share/icons/hicolor/512x512/apps/ayaz.png" 2>/dev/null || true
cp "$ROOT_DIR/assets/logo.svg" "$CHROOT_DIR/usr/share/icons/hicolor/scalable/apps/ayaz.svg" 2>/dev/null || true
if [ -f "$ROOT_DIR/assets/ankora-ai.svg" ]; then
    cp "$ROOT_DIR/assets/ankora-ai.svg" "$CHROOT_DIR/usr/share/pixmaps/ankora-ai.svg" 2>/dev/null || true
    cp "$ROOT_DIR/assets/ankora-ai.svg" "$CHROOT_DIR/usr/share/icons/hicolor/scalable/apps/ankora-ai.svg" 2>/dev/null || true
fi
if [ ! -f "$CHROOT_DIR/usr/share/applications/ankora-ai-bubble.desktop" ]; then
    cat << 'AIBUBD' > "$CHROOT_DIR/usr/share/applications/ankora-ai-bubble.desktop"
[Desktop Entry]
Name=Ankora AI Konuşma Balonu
Comment=Görev çubuğundan hızlı Ankora AI sohbet balonunu aç veya kapat
Exec=/usr/local/bin/ankora-ai-toggle
TryExec=/usr/bin/ayaz-de
Icon=ankora-ai
Terminal=false
Type=Application
Categories=Utility;Network;
NotShowIn=Ayaz;
NoDisplay=true
StartupNotify=false
StartupWMClass=ayaz-de
AIBUBD
    chmod 0644 "$CHROOT_DIR/usr/share/applications/ankora-ai-bubble.desktop"
fi
if [ ! -f "$CHROOT_DIR/usr/share/applications/ankora-ai.desktop" ]; then
    cat << 'AIFULLD' > "$CHROOT_DIR/usr/share/applications/ankora-ai.desktop"
[Desktop Entry]
Name=Ankora AI Asistan
Comment=Yapay zeka asistanı ve sistem yardımcısı
Exec=/usr/bin/ayaz-de --app=ai
TryExec=/usr/bin/ayaz-de
Icon=ankora-ai
Terminal=false
Type=Application
Categories=Utility;Network;
NotShowIn=Ayaz;
StartupWMClass=ayaz-de
AIFULLD
    chmod 0644 "$CHROOT_DIR/usr/share/applications/ankora-ai.desktop"
fi
for _wp in "$ROOT_DIR/assets/"wallpaper* "$ROOT_DIR/src/"wallpaper*.jpg "$ROOT_DIR/src/"wallpaper*.svg; do
    [ -f "$_wp" ] && cp "$_wp" "$CHROOT_DIR/usr/share/backgrounds/ankora/" 2>/dev/null || true
done
unset _wp

# Tüm Ayaz duvar kağıtlarını Xfce (/usr/share/backgrounds/xfce) ve KDE Plasma 6 (/usr/share/wallpapers) içine paylaş
if [ "$ANKORA_DE" != "ayaz" ]; then
    mkdir -p "$CHROOT_DIR/usr/share/backgrounds/xfce" "$CHROOT_DIR/usr/share/wallpapers"
    for _wp_file in "$CHROOT_DIR/usr/share/backgrounds/ankora/"*.jpg "$CHROOT_DIR/usr/share/backgrounds/ankora/"*.svg; do
        [ -f "$_wp_file" ] || continue
        _wp_base="$(basename "$_wp_file")"
        ln -sf "/usr/share/backgrounds/ankora/${_wp_base}" "$CHROOT_DIR/usr/share/backgrounds/xfce/${_wp_base}" 2>/dev/null || true
    done
    for _wp_file in "$CHROOT_DIR/usr/share/backgrounds/ankora/"*.jpg; do
        [ -f "$_wp_file" ] || continue
        _wp_base="$(basename "$_wp_file")"
        _wp_slug="${_wp_base%.jpg}"
        _wp_slug="${_wp_slug#wallpaper-}"
        case "$_wp_slug" in
            mountain) _wp_name="Ankora Dag" ;;
            arduvaz) _wp_name="Ankora Arduvaz" ;;
            arduvaz-acik) _wp_name="Ankora Arduvaz Acik" ;;
            bakir) _wp_name="Ankora Bakir" ;;
            bostan) _wp_name="Ankora Bostan" ;;
            civata) _wp_name="Ankora Civata" ;;
            gece-yolu) _wp_name="Ankora Gece Yolu" ;;
            karli-safak) _wp_name="Ankora Karli Safak" ;;
            kobalt) _wp_name="Ankora Kobalt" ;;
            kozmik) _wp_name="Ankora Kozmik" ;;
            sonbahar-sisi) _wp_name="Ankora Sonbahar Sisi" ;;
            *) _wp_name="Ankora ${_wp_slug}" ;;
        esac
        _pkg_dir="$CHROOT_DIR/usr/share/wallpapers/Ankora-${_wp_slug}"
        mkdir -p "$_pkg_dir/contents/images"
        ln -sf "/usr/share/backgrounds/ankora/${_wp_base}" "$_pkg_dir/contents/images/1920x1080.jpg"
        cat << KDEMETA > "$_pkg_dir/metadata.json"
{
  "KPlugin": {
    "Authors": [{"Name": "Ankora Linux"}],
    "Id": "Ankora-${_wp_slug}",
    "License": "CC-BY-SA-4.0",
    "Name": "${_wp_name}"
  }
}
KDEMETA
    done
    unset _wp_file _wp_base _wp_slug _wp_name _pkg_dir

    # Gereksiz / çift başlıkları ve aynı işi yapan fazlalık menü kısayollarını temizle
    _ank_set_desktop_kv() {
        local _df="$1" _key="$2" _val="$3"
        [ -f "$_df" ] && [ ! -L "$_df" ] || return 0
        if grep -qE "^${_key}=" "$_df" 2>/dev/null; then
            sed -i -E "s|^${_key}=.*|${_key}=${_val}|" "$_df"
        else
            printf '%s=%s\n' "$_key" "$_val" >> "$_df"
        fi
    }
    for _dup_df in \
        debian-xterm.desktop \
        debian-uxterm.desktop \
        xfce4-web-browser.desktop \
        xfce4-mail-reader.desktop \
        xfce4-file-manager.desktop \
        xfce4-terminal-emulator.desktop \
        org.kde.plasma-welcome.desktop \
        plasma-welcome.desktop \
        org.kde.discover.desktop \
        org.kde.discover.notifier.desktop; do
        _ank_set_desktop_kv "$CHROOT_DIR/usr/share/applications/${_dup_df}" "NoDisplay" "true"
    done
    # KDE Plasma welcome sihirbazı Ankora Karşılayıcı ile çakışmasın
    if [ -f "$CHROOT_DIR/etc/xdg/autostart/org.kde.plasma-welcome.desktop" ]; then
        _ank_set_desktop_kv "$CHROOT_DIR/etc/xdg/autostart/org.kde.plasma-welcome.desktop" "Hidden" "true"
    fi
    # Hibrit (all) modda Xfce ve KDE kendi dosya yöneticisini tekil görsün
    if [ "$ANKORA_DE" = "all" ]; then
        for _xf_df in thunar.desktop thunar-bulk-rename.desktop thunar-settings.desktop xfce4-screenshooter.desktop; do
            _ank_set_desktop_kv "$CHROOT_DIR/usr/share/applications/${_xf_df}" "OnlyShowIn" "XFCE;"
        done
        _ank_set_desktop_kv "$CHROOT_DIR/usr/share/applications/org.kde.dolphin.desktop" "OnlyShowIn" "KDE;"
    fi
    unset _dup_df _xf_df
    unset -f _ank_set_desktop_kv
fi

# -----------------------------------------------------------------------
# HAZIR MODERN ANKORA XFCE / KDE / LIGHTDM VARSAYILAN PROFİLLERİ
# Kullanıcı Atölye ISO'sunu açtığında ham/gri masaüstü yerine modern koyu
# Ankora teması, FairyWren_Dark ikonlar, Whisker Menülü alt panel, Ankora
# AI görev çubuğu konuşma balonu ve Ankora duvar kağıdıyla başlar.
# -----------------------------------------------------------------------
if [ "$ANKORA_DE" != "ayaz" ]; then
    ANKORA_WP="/usr/share/backgrounds/ankora/wallpaper-mountain.jpg"
    GTK_DARK_THEME="Adwaita-dark"
    if [ -d "$CHROOT_DIR/usr/share/themes/Arc-Dark" ]; then
        GTK_DARK_THEME="Arc-Dark"
    elif [ -d "$CHROOT_DIR/usr/share/themes/Greybird-dark" ]; then
        GTK_DARK_THEME="Greybird-dark"
    fi
    XFWM_THEME="Default-hdpi"
    if [ -d "$CHROOT_DIR/usr/share/themes/Arc-Dark/xfwm4" ]; then
        XFWM_THEME="Arc-Dark"
    elif [ -d "$CHROOT_DIR/usr/share/themes/Greybird-dark/xfwm4" ]; then
        XFWM_THEME="Greybird-dark"
    fi
    if [ -d "$CHROOT_DIR/usr/share/icons/FairyWren_Dark" ]; then
        ICON_THEME="FairyWren_Dark"
    elif [ -d "$CHROOT_DIR/usr/share/icons/FairyWren_Ayaz" ]; then
        ICON_THEME="FairyWren_Ayaz"
    elif [ -d "$CHROOT_DIR/usr/share/icons/Papirus-Dark" ]; then
        ICON_THEME="Papirus-Dark"
    else
        ICON_THEME="hicolor"
    fi

    # Ortak GTK3/GTK4 koyu modern tema ayarları
    for _cfg_root in "$CHROOT_DIR/etc/skel/.config" "$CHROOT_DIR/home/ankora/.config"; do
        mkdir -p "$_cfg_root/gtk-3.0" "$_cfg_root/gtk-4.0"
        cat << GTKINI > "$_cfg_root/gtk-3.0/settings.ini"
[Settings]
gtk-theme-name=${GTK_DARK_THEME}
gtk-icon-theme-name=${ICON_THEME}
gtk-font-name=Inter 10
gtk-cursor-theme-name=Adwaita
gtk-cursor-theme-size=24
gtk-application-prefer-dark-theme=1
gtk-xft-antialias=1
gtk-xft-hinting=1
gtk-xft-hintstyle=hintfull
gtk-xft-rgba=rgb
GTKINI
        cp "$_cfg_root/gtk-3.0/settings.ini" "$_cfg_root/gtk-4.0/settings.ini"
    done

    # Modern cam efektli koyu LightDM oturum seçici görünümü
    mkdir -p "$CHROOT_DIR/etc/lightdm/lightdm-gtk-greeter.conf.d"
    cat << LDMGREET > "$CHROOT_DIR/etc/lightdm/lightdm-gtk-greeter.conf.d/50-ankora.conf"
[greeter]
background=${ANKORA_WP}
user-background=false
theme-name=${GTK_DARK_THEME}
icon-theme-name=${ICON_THEME}
font-name=Inter 10
xft-antialias=true
xft-dpi=96
xft-hintstyle=hintfull
xft-rgba=rgb
default-user-image=/usr/share/pixmaps/ankora.png
round-user-image=true
hide-user-image=false
position=50%,center 50%,center
panel-position=top
indicators=~host;~spacer;~clock;~spacer;~session;~a11y;~power
clock-format=%H:%M  •  %d %B %Y
LDMGREET
    chmod 0644 "$CHROOT_DIR/etc/lightdm/lightdm-gtk-greeter.conf.d/50-ankora.conf"

    LDM_HOME="$(chroot "$CHROOT_DIR" getent passwd lightdm 2>/dev/null | cut -d: -f6 || true)"
    [ -n "$LDM_HOME" ] || LDM_HOME="/var/lib/lightdm"
    mkdir -p "${CHROOT_DIR}${LDM_HOME}/.config/gtk-3.0"
    cat << LDMSET > "${CHROOT_DIR}${LDM_HOME}/.config/gtk-3.0/settings.ini"
[Settings]
gtk-theme-name=${GTK_DARK_THEME}
gtk-icon-theme-name=${ICON_THEME}
gtk-font-name=Inter 10
gtk-application-prefer-dark-theme=1
LDMSET
    cat << 'LDMCSS' > "${CHROOT_DIR}${LDM_HOME}/.config/gtk-3.0/gtk.css"
#panel_window {
  background-color: rgba(11, 15, 25, 0.72);
  color: #f1f5f9;
  border-bottom: 1px solid rgba(255, 255, 255, 0.08);
  padding: 2px 10px;
}

#panel_window menubar > menuitem {
  border-radius: 8px;
  padding: 4px 10px;
  color: #e2e8f0;
}

#panel_window menubar > menuitem:hover {
  background-color: rgba(59, 130, 246, 0.22);
  color: #ffffff;
}

#login_window {
  background-color: rgba(15, 23, 42, 0.80);
  color: #f8fafc;
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: 18px;
  box-shadow: 0 24px 60px rgba(0, 0, 0, 0.62);
  padding: 24px 28px;
}

#user_image_border {
  border-radius: 999px;
  border: 2px solid rgba(96, 165, 250, 0.55);
  background-color: rgba(15, 23, 42, 0.65);
  padding: 4px;
}

#login_window entry,
#login_window combobox button {
  background-color: rgba(30, 41, 59, 0.85);
  color: #f8fafc;
  border: 1px solid rgba(148, 163, 184, 0.26);
  border-radius: 10px;
  padding: 8px 12px;
  min-height: 36px;
}

#login_window entry:focus {
  border-color: #38bdf8;
  box-shadow: 0 0 0 2px rgba(56, 189, 248, 0.25);
}

#login_button {
  background-image: linear-gradient(135deg, #0ea5e9, #2563eb);
  color: #ffffff;
  border: none;
  border-radius: 10px;
  padding: 8px 18px;
  font-weight: 600;
}

#login_button:hover {
  background-image: linear-gradient(135deg, #38bdf8, #3b82f6);
}

#cancel_button {
  background-color: rgba(51, 65, 85, 0.65);
  color: #e2e8f0;
  border: 1px solid rgba(148, 163, 184, 0.22);
  border-radius: 10px;
  padding: 8px 14px;
}
LDMCSS
    chmod 0644 "${CHROOT_DIR}${LDM_HOME}/.config/gtk-3.0/settings.ini" "${CHROOT_DIR}${LDM_HOME}/.config/gtk-3.0/gtk.css"
    if chroot "$CHROOT_DIR" id lightdm >/dev/null 2>&1; then
        chroot "$CHROOT_DIR" chown -R lightdm:lightdm "${LDM_HOME}/.config" 2>/dev/null || true
    fi

    if [ "$ANKORA_DE" = "xfce" ] || [ "$ANKORA_DE" = "all" ]; then
        echo "[DE] Modern Ankora Xfce varsayılan yapılandırması yerleştiriliyor (Tema: ${GTK_DARK_THEME}, İkon: ${ICON_THEME})..."
        mkdir -p "$CHROOT_DIR/etc/xdg/xfce4/panel" "$CHROOT_DIR/etc/xdg/xfce4/xfconf/xfce-perchannel-xml"
        for _cfg_root in "$CHROOT_DIR/etc/skel/.config" "$CHROOT_DIR/home/ankora/.config"; do
            mkdir -p "$_cfg_root/xfce4/xfconf/xfce-perchannel-xml" "$_cfg_root/xfce4/panel" "$_cfg_root/xfce4/panel/launcher-8"

            cat << 'XFPANEL' > "$_cfg_root/xfce4/xfconf/xfce-perchannel-xml/xfce4-panel.xml"
<?xml version="1.0" encoding="UTF-8"?>
<channel name="xfce4-panel" version="1.0">
  <property name="configver" type="int" value="2"/>
  <property name="panels" type="array">
    <value type="int" value="1"/>
    <property name="dark-mode" type="bool" value="true"/>
    <property name="panel-1" type="empty">
      <property name="position" type="string" value="p=8;x=0;y=0"/>
      <property name="position-locked" type="bool" value="true"/>
      <property name="length" type="uint" value="100"/>
      <property name="size" type="uint" value="42"/>
      <property name="icon-size" type="uint" value="22"/>
      <property name="background-style" type="uint" value="1"/>
      <property name="background-rgba" type="array">
        <value type="double" value="0.08"/>
        <value type="double" value="0.09"/>
        <value type="double" value="0.12"/>
        <value type="double" value="0.92"/>
      </property>
      <property name="plugin-ids" type="array">
        <value type="int" value="1"/>
        <value type="int" value="2"/>
        <value type="int" value="3"/>
        <value type="int" value="4"/>
        <value type="int" value="5"/>
        <value type="int" value="8"/>
        <value type="int" value="6"/>
        <value type="int" value="7"/>
      </property>
    </property>
  </property>
  <property name="plugins" type="empty">
    <property name="plugin-1" type="string" value="whiskermenu"/>
    <property name="plugin-2" type="string" value="tasklist">
      <property name="flat-buttons" type="bool" value="true"/>
      <property name="show-labels" type="bool" value="false"/>
      <property name="grouping" type="bool" value="true"/>
      <property name="show-handle" type="bool" value="false"/>
    </property>
    <property name="plugin-3" type="string" value="separator">
      <property name="expand" type="bool" value="true"/>
      <property name="style" type="uint" value="0"/>
    </property>
    <property name="plugin-4" type="string" value="systray">
      <property name="icon-size" type="int" value="20"/>
      <property name="square-icons" type="bool" value="true"/>
      <property name="symbolic-icons" type="bool" value="true"/>
    </property>
    <property name="plugin-5" type="string" value="pulseaudio">
      <property name="enable-keyboard-shortcuts" type="bool" value="true"/>
    </property>
    <property name="plugin-8" type="string" value="launcher">
      <property name="items" type="array">
        <value type="string" value="ankora-ai-bubble.desktop"/>
      </property>
    </property>
    <property name="plugin-6" type="string" value="clock">
      <property name="digital-layout" type="uint" value="3"/>
      <property name="digital-time-format" type="string" value="%H:%M"/>
      <property name="digital-time-font" type="string" value="Inter Bold 10"/>
      <property name="tooltip-format" type="string" value="%A, %d %B %Y"/>
    </property>
    <property name="plugin-7" type="string" value="actions">
      <property name="appearance" type="uint" value="0"/>
      <property name="items" type="array">
        <value type="string" value="+logout-dialog"/>
      </property>
    </property>
  </property>
</channel>
XFPANEL
            rm -f "$CHROOT_DIR/etc/xdg/xfce4/panel/default.xml" \
                  "$CHROOT_DIR/etc/xdg/xfce4/xfconf/xfce-perchannel-xml/xfce4-panel.xml"
            cp -f "$_cfg_root/xfce4/xfconf/xfce-perchannel-xml/xfce4-panel.xml" "$CHROOT_DIR/etc/xdg/xfce4/panel/default.xml"
            cp -f "$_cfg_root/xfce4/xfconf/xfce-perchannel-xml/xfce4-panel.xml" "$CHROOT_DIR/etc/xdg/xfce4/xfconf/xfce-perchannel-xml/xfce4-panel.xml"
            if [ -d "$CHROOT_DIR/usr/share/xfce4/panel" ] || [ -L "$CHROOT_DIR/usr/share/xfce4/panel/default.xml" ]; then
                rm -f "$CHROOT_DIR/usr/share/xfce4/panel/default.xml"
                cp -f "$_cfg_root/xfce4/xfconf/xfce-perchannel-xml/xfce4-panel.xml" "$CHROOT_DIR/usr/share/xfce4/panel/default.xml" 2>/dev/null || true
            fi
            cp -f "$CHROOT_DIR/usr/share/applications/ankora-ai-bubble.desktop" "$_cfg_root/xfce4/panel/launcher-8/ankora-ai-bubble.desktop" 2>/dev/null || true

            cat << 'WHISKER' > "$_cfg_root/xfce4/panel/whiskermenu-1.rc"
favorites=brave-browser.desktop,thunar.desktop,xfce4-terminal.desktop,ankora-ai.desktop,ankora-store.desktop,ankora-settings.desktop,xfce-settings-manager.desktop
recent=
button-title=Ankora
button-icon=/usr/share/pixmaps/ankora.png
button-single-row=true
show-button-title=false
show-button-icon=true
launcher-show-name=true
launcher-show-description=false
launcher-show-tooltip=true
item-icon-size=2
hover-switch-category=false
category-show-name=true
category-icon-size=1
load-hierarchy=false
view-mode=1
default-category=0
recent-items-max=8
favorites-in-recent=true
position-search-alternate=true
position-commands-alternate=true
position-categories-alternate=true
menu-width=640
menu-height=520
menu-opacity=96
WHISKER

            cat << XSET > "$_cfg_root/xfce4/xfconf/xfce-perchannel-xml/xsettings.xml"
<?xml version="1.0" encoding="UTF-8"?>
<channel name="xsettings" version="1.0">
  <property name="Net" type="empty">
    <property name="ThemeName" type="string" value="${GTK_DARK_THEME}"/>
    <property name="IconThemeName" type="string" value="${ICON_THEME}"/>
  </property>
  <property name="Gtk" type="empty">
    <property name="FontName" type="string" value="Inter 10"/>
    <property name="MonospaceFontName" type="string" value="DejaVu Sans Mono 10"/>
    <property name="CursorThemeName" type="string" value="Adwaita"/>
    <property name="CursorThemeSize" type="int" value="24"/>
  </property>
  <property name="Xft" type="empty">
    <property name="Antialias" type="int" value="1"/>
    <property name="Hinting" type="int" value="1"/>
    <property name="HintStyle" type="string" value="hintfull"/>
    <property name="RGBA" type="string" value="rgb"/>
  </property>
</channel>
XSET

            cat << XFWM > "$_cfg_root/xfce4/xfconf/xfce-perchannel-xml/xfwm4.xml"
<?xml version="1.0" encoding="UTF-8"?>
<channel name="xfwm4" version="1.0">
  <property name="general" type="empty">
    <property name="theme" type="string" value="${XFWM_THEME}"/>
    <property name="title_font" type="string" value="Inter Bold 10"/>
    <property name="button_layout" type="string" value="O|HMC"/>
    <property name="use_compositing" type="bool" value="true"/>
    <property name="show_frame_shadow" type="bool" value="true"/>
    <property name="show_popup_shadow" type="bool" value="true"/>
    <property name="frame_opacity" type="int" value="100"/>
    <property name="placement_mode" type="string" value="center"/>
  </property>
</channel>
XFWM
        done

        # İlk Xfce açılışında tek seferlik Ankora duvar kağıdı uygula ve hayalet üst paneli temizle
        cat << 'XFFB' > "$CHROOT_DIR/usr/local/bin/ankora-xfce-firstboot"
#!/bin/sh
STAMP="$HOME/.config/ankora-xfce-init.done"
WP="/usr/share/backgrounds/ankora/wallpaper-mountain.jpg"
[ -f "$STAMP" ] && exit 0
sleep 2
if xfconf-query -c xfce4-panel -p /panels/panel-2 >/dev/null 2>&1; then
    xfconf-query -c xfce4-panel -p /panels/panel-2 -r -R 2>/dev/null || true
    xfconf-query -c xfce4-panel -p /panels -t int -s 1 -a 2>/dev/null || true
    xfce4-panel -r >/dev/null 2>&1 || true
fi
if [ -f "$WP" ]; then
    for prop in $(xfconf-query -c xfce4-desktop -l 2>/dev/null | grep -E '/last-image$'); do
        xfconf-query -c xfce4-desktop -p "$prop" -s "$WP" 2>/dev/null || true
    done
fi
mkdir -p "$HOME/.config"
touch "$STAMP"
exit 0
XFFB
        chmod 0755 "$CHROOT_DIR/usr/local/bin/ankora-xfce-firstboot"
        mkdir -p "$CHROOT_DIR/etc/xdg/autostart"
        cat << 'XFFBD' > "$CHROOT_DIR/etc/xdg/autostart/ankora-xfce-firstboot.desktop"
[Desktop Entry]
Type=Application
Name=Ankora Xfce İlk Kurulum
Exec=/usr/local/bin/ankora-xfce-firstboot
OnlyShowIn=XFCE;
X-GNOME-Autostart-enabled=true
XFFBD
        chmod 0644 "$CHROOT_DIR/etc/xdg/autostart/ankora-xfce-firstboot.desktop"
    fi

    if [ "$ANKORA_DE" = "kde" ] || [ "$ANKORA_DE" = "all" ]; then
        echo "[DE] Modern Ankora KDE Plasma 6 varsayılan yapılandırması yerleştiriliyor (Breeze Dark + Mac Dock + ${ICON_THEME})..."
        KDE_TERM_APP="konsole"
        KDE_TERM_SVC="org.kde.konsole.desktop"
        if [ "$ANKORA_DE" = "all" ] && [ ! -f "$CHROOT_DIR/usr/share/applications/org.kde.konsole.desktop" ]; then
            KDE_TERM_APP="xfce4-terminal"
            KDE_TERM_SVC="xfce4-terminal.desktop"
        fi
        for _cfg_root in "$CHROOT_DIR/etc/skel/.config" "$CHROOT_DIR/home/ankora/.config"; do
            mkdir -p "$_cfg_root"
            cat << KDEGLOB > "$_cfg_root/kdeglobals"
[General]
ColorScheme=BreezeDark
TerminalApplication=${KDE_TERM_APP}
TerminalService=${KDE_TERM_SVC}
font=Inter,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1
fixed=DejaVu Sans Mono,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1
menuFont=Inter,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1
toolBarFont=Inter,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1

[Icons]
Theme=${ICON_THEME}

[KDE]
LookAndFeelPackage=org.kde.breezedark.desktop
SingleClick=false
AnimationDurationFactor=0.75
KDEGLOB

            cat << 'PLASMARC' > "$_cfg_root/plasmarc"
[Theme]
name=breeze-dark
PLASMARC

            cat << 'KWINRC' > "$_cfg_root/kwinrc"
[Plugins]
blurEnabled=true
contrastEnabled=true

[org.kde.kdecoration2]
library=org.kde.breeze
theme=Breeze
KWINRC
        done

        # Plasma 6 JS yerlesim betigi: dinamik (fit) Mac tarzi yüzen dock, Ankora Başlat logosu ve Ankora AI balonu
        cat << KDELJS > "$CHROOT_DIR/usr/share/ayaz/ankora-kde-layout.js"
var allPanels = panels();
for (var i = 0; i < allPanels.length; i++) {
    var p = allPanels[i];
    if (p.location !== "bottom" && i > 0) continue;
    p.location = "bottom";
    p.alignment = "center";
    p.lengthMode = "fit";
    p.floating = true;
    p.height = 48;
    var widgets = p.widgets();
    var hasBubble = false;
    for (var j = 0; j < widgets.length; j++) {
        var w = widgets[j];
        if (w.type === "org.kde.plasma.kickoff" || w.type === "org.kde.plasma.kicker") {
            w.currentConfigGroup = ["General"];
            w.writeConfig("icon", "/usr/share/pixmaps/ankora.png");
            w.writeConfig("useCustomButtonImage", true);
            w.writeConfig("customButtonImage", "/usr/share/pixmaps/ankora.png");
        } else if (w.type === "org.kde.plasma.icontasks") {
            w.currentConfigGroup = ["General"];
            var cur = String(w.readConfig("launchers", "") || "");
            var items = cur ? cur.split(",").filter(Boolean) : [];
            var pins = [
                "applications:brave-browser.desktop",
                "applications:org.kde.dolphin.desktop",
                "applications:${KDE_TERM_SVC}",
                "applications:ankora-store.desktop",
                "applications:ankora-ai.desktop",
                "applications:ankora-settings.desktop"
            ];
            for (var k = 0; k < pins.length; k++) {
                if (items.indexOf(pins[k]) === -1) items.push(pins[k]);
            }
            w.writeConfig("launchers", items.join(","));
        } else if (w.type === "org.kde.plasma.icon") {
            w.currentConfigGroup = ["General"];
            if (String(w.readConfig("url", "")).indexOf("ankora-ai-bubble") !== -1) {
                hasBubble = true;
            }
        }
    }
    if (!hasBubble) {
        var aiw = p.addWidget("org.kde.plasma.icon");
        if (aiw) {
            aiw.currentConfigGroup = ["General"];
            aiw.writeConfig("url", "file:///usr/share/applications/ankora-ai-bubble.desktop");
        }
    }
}
KDELJS
        unset KDE_TERM_APP KDE_TERM_SVC
        chmod 0644 "$CHROOT_DIR/usr/share/ayaz/ankora-kde-layout.js"

        # İlk KDE açılışında tek seferlik Breeze Dark + FairyWren_Dark + Mac tarzı dock + Ankora duvar kağıdı
        cat << KDEFB > "$CHROOT_DIR/usr/local/bin/ankora-kde-firstboot"
#!/bin/sh
STAMP="\$HOME/.config/ankora-kde-init.done"
WP="/usr/share/backgrounds/ankora/wallpaper-mountain.jpg"
JS_FILE="/usr/share/ayaz/ankora-kde-layout.js"
[ -f "\$STAMP" ] && exit 0

_try=0
while [ "\$_try" -lt 15 ]; do
    if qdbus6 org.kde.plasmashell /PlasmaShell >/dev/null 2>&1 \
       || qdbus-qt6 org.kde.plasmashell /PlasmaShell >/dev/null 2>&1 \
       || qdbus org.kde.plasmashell /PlasmaShell >/dev/null 2>&1 \
       || gdbus call --session --dest org.freedesktop.DBus --object-path /org/freedesktop/DBus --method org.freedesktop.DBus.NameHasOwner org.kde.plasmashell 2>/dev/null | grep -q true; then
        break
    fi
    _try=\$((_try + 1))
    sleep 1
done
sleep 1

command -v plasma-apply-lookandfeel >/dev/null 2>&1 && plasma-apply-lookandfeel -a org.kde.breezedark.desktop 2>/dev/null || true
if command -v kwriteconfig6 >/dev/null 2>&1; then
    kwriteconfig6 --file kdeglobals --group Icons --key Theme "${ICON_THEME}" 2>/dev/null || true
elif command -v kwriteconfig5 >/dev/null 2>&1; then
    kwriteconfig5 --file kdeglobals --group Icons --key Theme "${ICON_THEME}" 2>/dev/null || true
fi
if [ -f "\$WP" ] && command -v plasma-apply-wallpaperimage >/dev/null 2>&1; then
    plasma-apply-wallpaperimage "\$WP" 2>/dev/null || true
fi

if [ -f "\$JS_FILE" ]; then
    JS_CODE="\$(cat "\$JS_FILE")"
    if command -v qdbus6 >/dev/null 2>&1; then
        qdbus6 org.kde.plasmashell /PlasmaShell org.kde.PlasmaShell.evaluateScript "\$JS_CODE" 2>/dev/null || true
    elif command -v qdbus-qt6 >/dev/null 2>&1; then
        qdbus-qt6 org.kde.plasmashell /PlasmaShell org.kde.PlasmaShell.evaluateScript "\$JS_CODE" 2>/dev/null || true
    elif command -v qdbus >/dev/null 2>&1; then
        qdbus org.kde.plasmashell /PlasmaShell org.kde.PlasmaShell.evaluateScript "\$JS_CODE" 2>/dev/null || true
    elif command -v python3 >/dev/null 2>&1; then
        python3 - "\$JS_FILE" << 'PYDBUS' 2>/dev/null || true
import sys
from gi.repository import Gio, GLib
js = open(sys.argv[1], encoding="utf-8").read()
bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
bus.call_sync(
    "org.kde.plasmashell",
    "/PlasmaShell",
    "org.kde.PlasmaShell",
    "evaluateScript",
    GLib.Variant("(s)", (js,)),
    None,
    Gio.DBusCallFlags.NONE,
    8000,
    None,
)
PYDBUS
    fi
fi

mkdir -p "\$HOME/.config"
touch "\$STAMP"
exit 0
KDEFB
        chmod 0755 "$CHROOT_DIR/usr/local/bin/ankora-kde-firstboot"
        mkdir -p "$CHROOT_DIR/etc/xdg/autostart"
        cat << 'KDEFBD' > "$CHROOT_DIR/etc/xdg/autostart/ankora-kde-firstboot.desktop"
[Desktop Entry]
Type=Application
Name=Ankora KDE İlk Kurulum
Exec=/usr/local/bin/ankora-kde-firstboot
OnlyShowIn=KDE;
X-GNOME-Autostart-enabled=true
KDEFBD
        chmod 0644 "$CHROOT_DIR/etc/xdg/autostart/ankora-kde-firstboot.desktop"
    fi

    chown -R 1000:1000 "$CHROOT_DIR/home/ankora/.config" 2>/dev/null || true
    unset ANKORA_WP GTK_DARK_THEME XFWM_THEME ICON_THEME LDM_HOME _cfg_root
fi

# Windows CRLF → Unix LF dönüşümü (sudoers \r görürse syntax error verir)
echo "[BİLGİ] Windows satır sonları (CRLF) temizleniyor..."
for f in \
    "$CHROOT_DIR/etc/sudoers.d/ankora-updater" \
    "$CHROOT_DIR/etc/sudoers.d/ankora" \
    "$CHROOT_DIR/etc/polkit-1/rules.d/49-ankora-admin.rules" \
    "$CHROOT_DIR/usr/share/polkit-1/rules.d/49-ankora-admin.rules" \
    "$CHROOT_DIR/usr/share/polkit-1/actions/org.ankora.ayaz.pkg-helper.policy" \
    "$CHROOT_DIR/etc/NetworkManager/conf.d/10-ankora-autoconnect.conf" \
    "$CHROOT_DIR/etc/inittab" \
    "$CHROOT_DIR/etc/X11/Xwrapper.config" \
    "$CHROOT_DIR/usr/local/bin/ayaz-update-helper" \
    "$CHROOT_DIR/usr/local/bin/ayaz-pkg-helper" \
    "$CHROOT_DIR/usr/local/bin/ankora-doctor" \
    "$CHROOT_DIR/usr/local/bin/ankora-ollama-install" \
    "$CHROOT_DIR/usr/local/bin/ankora-export-xfce" \
    "$CHROOT_DIR/usr/local/bin/ankora-export-kde" \
    "$CHROOT_DIR/usr/local/bin/ankora-ai-toggle" \
    "$CHROOT_DIR/usr/local/bin/ankora-lightdm-pre" \
    "$CHROOT_DIR/usr/local/bin/ankora-xfce-firstboot" \
    "$CHROOT_DIR/usr/local/bin/ankora-kde-firstboot" \
    "$CHROOT_DIR/usr/share/ayaz/ankora-kde-layout.js" \
    "$CHROOT_DIR/etc/lightdm/lightdm.conf.d/50-ankora.conf" \
    "$CHROOT_DIR/etc/lightdm/lightdm-gtk-greeter.conf.d/50-ankora.conf" \
    "$CHROOT_DIR/var/lib/lightdm/.config/gtk-3.0/gtk.css" \
    "$CHROOT_DIR/usr/bin/ayaz-ctl" \
    "$CHROOT_DIR/usr/bin/ayaz-session" \
    "$CHROOT_DIR/usr/share/applications/ayaz.desktop" \
    "$CHROOT_DIR/usr/share/xsessions/ayaz.desktop" \
    "$CHROOT_DIR/home/ankora/.xinitrc" \
    "$CHROOT_DIR/home/ankora/.profile" \
    "$CHROOT_DIR/etc/skel/.xinitrc" \
    "$CHROOT_DIR/etc/skel/.profile"; do
    if [ -f "$f" ] && [ ! -L "$f" ]; then
        sed -i 's/\r$//' "$f"
    fi
done

# Build'a özel IPv4 zorlaması artık gerekli; dağıtılan sistemde kalmamalı
rm -f "$CHROOT_DIR/etc/apt/apt.conf.d/02-build-forceipv4"

# 8. SquashFS Sıkıştırılmış Kök Dosya Sisteminin Üretilmesi
echo "[5/8] SquashFS kök dosya sistemi sıkıştırılıyor (filesystem.squashfs)..."
# Çekirdek ve initrd dosyalarını çıkar (sürüm eşleşmeli: vmlinuz-X ↔ initrd.img-X).
# Bağımsız `sort -V | tail` seçimi dist-upgrade sonrası eski/yeni çekirdeği
# eşleştirmeden seçip "kernel panic / VFS mount" ile GRUB sonrası düşürüyordu.
KERNEL_FILE=$(ls -1v "$CHROOT_DIR/boot/vmlinuz-"* 2>/dev/null | tail -n 1 || true)
KVER="${KERNEL_FILE##*/vmlinuz-}"
INITRD_FILE=""
if [ -n "$KVER" ] && [ -f "$CHROOT_DIR/boot/initrd.img-${KVER}" ]; then
    INITRD_FILE="$CHROOT_DIR/boot/initrd.img-${KVER}"
else
    INITRD_FILE=$(find "$CHROOT_DIR/boot" -name "initrd.img*" | sort -V | tail -n 1 || true)
fi

if [ -z "$KERNEL_FILE" ] || [ -z "$INITRD_FILE" ]; then
    echo "[HATA] Çekirdek (vmlinuz) veya initrd dosyası bulunamadı!" >&2
    echo "       Chroot /boot içeriği:" >&2
    ls -la "$CHROOT_DIR/boot/" >&2
    exit 2
fi

# Eşleşme doğrulaması: vmlinuz-6.1.0-53 ↔ initrd.img-6.1.0-53 olmalı
K_BASE="${KERNEL_FILE##*/vmlinuz-}"
I_BASE="${INITRD_FILE##*/initrd.img-}"
if [ "$K_BASE" != "$I_BASE" ]; then
    echo "[HATA] Çekirdek/initrd sürümleri eşleşmiyor: $K_BASE vs $I_BASE" >&2
    ls -la "$CHROOT_DIR/boot/" >&2
    exit 2
fi
echo "[OK] Çekirdek/initrd çifti: $K_BASE"

cp -v "$KERNEL_FILE" "$IMAGE_DIR/live/vmlinuz"
cp -v "$INITRD_FILE" "$IMAGE_DIR/live/initrd"

# initrd içinde live-boot modüllerinin varlığını doğrula.
# lsinitramfs host'ta kurulu olmayabilir (initramfs-tools-core chroot'a ait);
# yoksa cpio ile initrd'yi doğrudan listele, o da yoksa doğrulamayı atla.
echo "[DOĞRULAMA] initrd içindeki live-boot modülleri kontrol ediliyor..."
# pipefail açık: erken kapanan okuyucu (grep -q, head) yazan tarafı SIGPIPE ile
# öldürür ve 141 kodu tüm betiği sonlandırır. Bu yüzden boru yok — dosya girdili
# grep ve tüm girdiyi okuyup tüketen sed kullanılır.
if command -v lsinitramfs >/dev/null 2>&1; then
    INITRD_LIST=$(lsinitramfs "$IMAGE_DIR/live/initrd" 2>/dev/null || true)
elif command -v cpio >/dev/null 2>&1; then
    INITRD_LIST=$(zcat "$IMAGE_DIR/live/initrd" 2>/dev/null | cpio -t 2>/dev/null || true)
else
    INITRD_LIST=""
fi

if [ -z "$INITRD_LIST" ]; then
    echo "[BİLGİ] initrd içeriği listelenemedi (lsinitramfs/cpio host'ta yok), doğrulama atlandı."
elif grep -q "live" <<< "$INITRD_LIST"; then
    echo "[OK] live-boot modülleri initrd içinde mevcut."
else
    echo "[UYARI] live-boot modülleri initrd içinde bulunamadı. Boot sorunları yaşanabilir."
    echo "        initrd listesi (ilk 20 satır):"
    printf '%s\n' "$INITRD_LIST" | sed -n '1,20p'
fi

# ISO manifest'i: kök dosya sisteminin imaj künyesi. Ayarlar > Hakkında da
# bu dosyadan okur; sürüm, derleme tarihi ve git özeti burada saklanır.
echo "[MANIFEST] Sistem künyesi yazılıyor..."
AYAZ_VERSION=$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' "$ROOT_DIR/src-tauri/tauri.conf.json")
AYAZ_VERSION="${AYAZ_VERSION%%$'\n'*}"
if [ -z "$AYAZ_VERSION" ]; then
    AYAZ_VERSION="5.0.0"
fi
# git yoksa (ör. WSL) .git/HEAD + ref dosyaları doğrudan okunur; revizyon
# manifestte hiçbir koşulda boş kalmaz.
GIT_REV="bilinmiyor"
if command -v git >/dev/null 2>&1; then
    GIT_REV=$(git -C "$ROOT_DIR" rev-parse --short HEAD 2>/dev/null || echo "bilinmiyor")
elif [ -f "$ROOT_DIR/.git/HEAD" ]; then
    _HEAD_RAW=$(tr -d '[:space:]' < "$ROOT_DIR/.git/HEAD")
    _GIT_HASH=""
    case "$_HEAD_RAW" in
        ref:*)
            _GIT_REF=${_HEAD_RAW#ref:}
            if [ -f "$ROOT_DIR/.git/$_GIT_REF" ]; then
                _GIT_HASH=$(head -c 40 "$ROOT_DIR/.git/$_GIT_REF")
            elif [ -f "$ROOT_DIR/.git/packed-refs" ]; then
                _GIT_HASH=$(awk -v r="$_GIT_REF" '$2 == r { print $1; exit }' "$ROOT_DIR/.git/packed-refs")
            fi
            ;;
        *)
            _GIT_HASH=$_HEAD_RAW
            ;;
    esac
    if [ -n "$_GIT_HASH" ]; then
        GIT_REV=${_GIT_HASH:0:7}
    fi
fi
BUILD_DATE=$(date -u +"%Y-%m-%dT%H:%M:%SZ")
mkdir -p "$CHROOT_DIR/usr/share/ayaz"
mkdir -p "$CHROOT_DIR/etc/ankora"
printf '%s\n' "${AYAZ_VERSION}" > "$CHROOT_DIR/etc/ankora/version"
# Canlı sistem kendi kimliğini taşısın: telemetry os-release PRETTY_NAME
# urlparse okur; Devuan kimliğiyle "Ankora Linux <sürüm>" görünmeli (hata #2).
if [ -f "$CHROOT_DIR/etc/os-release" ]; then
    sed -i -E '/^(PRETTY_NAME|VERSION)=/d' "$CHROOT_DIR/etc/os-release"
    sed -i "1aPRETTY_NAME=\"Ankora Linux ${AYAZ_VERSION} Bora (Excalibur)\"\nVERSION=\"${AYAZ_VERSION} (Bora)\"\nVERSION_ID=\"${AYAZ_VERSION}\"" "$CHROOT_DIR/etc/os-release"
fi
cat > "$CHROOT_DIR/usr/share/ayaz/manifest.json" <<MANIFEST_JSON
{
  "product": "Ayaz DE (Ankora Linux)",
  "version": "${AYAZ_VERSION}",
  "codename": "Bora",
  "build_date": "${BUILD_DATE}",
  "git_revision": "${GIT_REV}",
  "architecture": "amd64",
  "base": "Devuan GNU/Linux 6 (Excalibur)",
  "init_system": "SysVinit",
  "image_type": "hybrid live ISO"
}
MANIFEST_JSON

# Sanal bağlantıları kaldır
umount -lf "$CHROOT_DIR/dev/pts" 2>/dev/null || true
umount -lf "$CHROOT_DIR/dev" 2>/dev/null || true
umount -lf "$CHROOT_DIR/proc" 2>/dev/null || true
umount -lf "$CHROOT_DIR/sys" 2>/dev/null || true

# Squashfs öncesi güvenli boyut temizliği, izinler ve DNS sağlığı
mkdir -p "$CHROOT_DIR/tmp" "$CHROOT_DIR/var/tmp"
chmod 1777 "$CHROOT_DIR/tmp" "$CHROOT_DIR/var/tmp" 2>/dev/null || true
rm -f "$CHROOT_DIR/etc/resolv.conf"
printf 'nameserver 1.1.1.1\nnameserver 8.8.8.8\n' > "$CHROOT_DIR/etc/resolv.conf"
chmod 0644 "$CHROOT_DIR/etc/resolv.conf"
rm -rf "$CHROOT_DIR/var/lib/apt/lists/"* \
       "$CHROOT_DIR/var/cache/apt/archives/"*.deb \
       "$CHROOT_DIR/var/cache/apt/archives/partial/"* \
       "$CHROOT_DIR/var/cache/apt/"*.bin 2>/dev/null || true
rm -f "$CHROOT_DIR/var/lib/dpkg/"*-old "$CHROOT_DIR/var/cache/debconf/"*-old 2>/dev/null || true
find "$CHROOT_DIR/var/log" -type f -exec truncate -s 0 {} + 2>/dev/null || true
rm -f "$CHROOT_DIR/var/cache/ldconfig/aux-cache" 2>/dev/null || true
find "$CHROOT_DIR/usr" "$CHROOT_DIR/opt" -type d -name '__pycache__' -exec rm -rf {} + 2>/dev/null || true
find "$CHROOT_DIR/usr" "$CHROOT_DIR/opt" -type f \( -name '*.pyc' -o -name '*.pyo' \) -delete 2>/dev/null || true
rm -rf "$CHROOT_DIR/usr/share/man/"* "$CHROOT_DIR/usr/share/info/"* "$CHROOT_DIR/var/cache/man/"* 2>/dev/null || true
if [ -d "$CHROOT_DIR/usr/share/doc" ]; then
    find "$CHROOT_DIR/usr/share/doc" -type f ! -name 'copyright' -delete 2>/dev/null || true
    find "$CHROOT_DIR/usr/share/doc" -type d -empty -delete 2>/dev/null || true
fi
rm -rf "$CHROOT_DIR/root/.cache/"* "$CHROOT_DIR/home/ankora/.cache/"* 2>/dev/null || true
if [ -d "$CHROOT_DIR/opt/brave.com/brave/locales" ]; then
    find "$CHROOT_DIR/opt/brave.com/brave/locales" -maxdepth 1 -type f -name '*.pak' \
        ! -name 'tr.pak' ! -name 'en-US.pak' ! -name 'en-GB.pak' -delete 2>/dev/null || true
fi
if [ -d "$CHROOT_DIR/usr/share/locale" ]; then
    find "$CHROOT_DIR/usr/share/locale" -mindepth 1 -maxdepth 1 -type d \
        ! -name 'tr' ! -name 'tr_*' ! -name 'en' ! -name 'en_*' ! -name 'C' ! -name 'C.*' ! -name 'POSIX' \
        -exec rm -rf {} + 2>/dev/null || true
fi
for _qt_tr in "$CHROOT_DIR/usr/share/qt5/translations" "$CHROOT_DIR/usr/share/qt6/translations"; do
    if [ -d "$_qt_tr" ]; then
        find "$_qt_tr" -maxdepth 1 -type f -name '*.qm' \
            ! -name '*_tr.qm' ! -name '*_en*.qm' -delete 2>/dev/null || true
    fi
done
unset _qt_tr
if [ -d "$CHROOT_DIR/usr/share/help" ]; then
    find "$CHROOT_DIR/usr/share/help" -mindepth 1 -maxdepth 1 -type d \
        ! -name 'C' ! -name 'tr' ! -name 'tr_*' ! -name 'en' ! -name 'en_*' \
        -exec rm -rf {} + 2>/dev/null || true
fi

# Not: boot DAHİL tutulur — kurucu squashfs'i /target'a açıp GRUB'u
# oradaki çekirdekle kurar; boot dışlanırsa kurulu sistem çekirdeksiz kalır.
# KRİTİK: -e 'dizin' dizinin KENDİSİNİ siler; /dev /proc /sys /run yoksa
# switch_root hedefe geçemez ve açılış "Attempted to kill init" ile ölür.
# Bu yüzden 'dizin/*' kalıbı kullanılır: içerik atılır, boş dizin kalır.
# /proc /sys /dev olduğu gibi tutulur (boş/statik, zararsız).
mksquashfs "$CHROOT_DIR" "$IMAGE_DIR/live/filesystem.squashfs" -comp xz -Xbcj x86 -Xdict-size 100% -b 1048576 -noappend \
    -e 'tmp/*' 'run/*' 'mnt/*' 'media/*' 'var/tmp/*' 'var/cache/apt/archives/*' 'var/lib/apt/lists/*' 2>/dev/null || \
mksquashfs "$CHROOT_DIR" "$IMAGE_DIR/live/filesystem.squashfs" -comp xz -b 1048576 -noappend

# 9. Önyükleyici (Bootloader: GRUB BIOS El Torito + GRUB EFI) Yapılandırması
echo "[6/8] EFI ve BIOS hibrit önyükleyicileri hazırlanıyor..."
# GRUB (BIOS) — ISOLINUX yerine i386-pc El Torito imajı.
# Gerekçe: ISOLINUX 6.04 + COM32 zinciri bu çekirdekte kurulumu PARAMETRESİZ
# (cmdline/initrd'siz) ham başlatıyordu → "VFS: Unable to mount root fs".
# UEFI tarafında kanıtlanmış GRUB artık iki firmware'de de tek yükleyicidir
# (Fedora canlı ISO'larıyla aynı mimari). Ortak menü: boot/grub/grub.cfg.
# Erken yapılandırma: ISO'yu dosya ile bulur, ortak menüye dallanır.
cat << 'EOF' > "$IMAGE_DIR/boot/grub/early-bios.cfg"
if search --no-floppy --file --set=root /boot/grub/grub.cfg; then true; fi
if [ ! -e /boot/grub/grub.cfg ]; then set root=(cd); fi
set prefix=($root)/boot/grub
configfile /boot/grub/grub.cfg
EOF

if command -v grub-mkimage &>/dev/null; then
    echo "[BIOS] grub-mkimage ile i386-pc El Torito imajı üretiliyor..."
    grub-mkimage \
        -O i386-pc-eltorito \
        -o "$IMAGE_DIR/boot/grub/i386-pc-eltorito.img" \
        -p /boot/grub \
        -c "$IMAGE_DIR/boot/grub/early-bios.cfg" \
        biosdisk part_msdos part_gpt fat ext2 iso9660 normal configfile linux linux16 search search_label search_fs_uuid search_fs_file loopback echo reboot halt test gettext all_video gfxterm gfxmenu png jpeg || {
        echo "[HATA] grub-mkimage i386-pc-eltorito.img oluşturamadı!" >&2
        exit 1
    }
else
    echo "[HATA] grub-mkimage bulunamadı (grub-pc-bin gerekli)!" >&2
    exit 1
fi
# early-bios.cfg hem ISO'da durur hem imaja gömülür; önyükleme gömülü kopyayla başlar.

# GRUB (UEFI) — Ankora temalı modern menü (tam Türkçe, UTF-8).
# Tema dosyası ISO üzerinde yoksa renkli yedeğe düşülür, menü bozulmaz.
# KRİTİK: search satırı kökü ISO etiketine sabitler; yoksa /live/vmlinuz
# bulunamaz ve açılış "you need to load the kernel first" ile durur.
cat << 'EOF' > "$IMAGE_DIR/boot/grub/grub.cfg"
set default="0"
set timeout="10"
set timeout_style="menu"

insmod all_video
insmod gfxterm
insmod gfxmenu
insmod png
insmod jpeg
insmod part_gpt
insmod part_msdos
insmod fat
insmod ext2
insmod loopback
insmod test
insmod search
insmod search_label
insmod iso9660
insmod gettext
# Kip devri: menü bilinen-iyi sabit zincirle açılır (1024x768 neredeyse
# her VGA/UEFI aygıtta desteklenir; menü düzenli çizilir). Çekirdeğe
# devirde gfxpayload=auto: çekirdek KMS ile ekran kartının gerçekten
# desteklediği ana modu kendisi seçer. Sabit payload zinciri devralma
# yapamayan adapterlerde "video error" üretiyordu. Metin konsolu
# Failsafe'tedir.
set gfxmode="1024x768,800x600,auto"
set gfxpayload="auto"
terminal_output gfxterm
# Yazı tipi: önce ISO'daki gerçek yol, sonra gömülü ad. Tema YALNIZCA yazı
# tipi yüklenirse seçilir; yoksa renkli yedek menüde kalınır. Yüklenmemiş
# yazı tipiyle tema seçmek gfxmenu'yü hata ile konsola düşürüyordu.
have_font="0"
if loadfont ($root)/boot/grub/fonts/unicode.pf2; then have_font="1"; elif loadfont unicode; then have_font="1"; else echo "yazi tipi yuklenemedi"; fi

# ISO kökü etiketle bulunur; etiket okunamazsa (bazı USB yazıcılar /
# büyük-küçük harf farkı) dosya varlığıyla yedeğe düşülür. Yedek yoksa
# /live/vmlinuz bulunamaz ve "you need to load the kernel first" verir.
if search --no-floppy --set=root --label __ANKORA_VOLID__; then true; fi
if [ ! -e "/live/vmlinuz" ]; then
    if search --no-floppy --set=root --file /live/vmlinuz; then true; fi
fi

set color_normal="light-gray/black"
set color_highlight="white/blue"
set menu_color_normal="light-gray/black"
set menu_color_highlight="white/blue"

if [ "$have_font" = "1" ]; then
    if [ -e "$prefix/themes/ankora/theme.txt" ]; then
        set theme="$prefix/themes/ankora/theme.txt"
    elif [ -e "/boot/grub/themes/ankora/theme.txt" ]; then
        set theme="/boot/grub/themes/ankora/theme.txt"
    fi
fi
export theme

menuentry "Ankora Linux 3.5  —  Canlı Masaüstü" {
    linux /live/vmlinuz boot=live live-media-path=/live union=overlay overlay-size=75% components live-config.nox11autologin username=ankora hostname=ankora-live locales=tr_TR.UTF-8 keyboard-layouts=tr timezone=Europe/Istanbul utc=yes noeject splash quiet loglevel=3
    initrd /live/initrd
}

menuentry "Ankora Linux 3.5  —  Canlı Masaüstü (RAM'den Açılış / Ventoy)" {
    # Ventoy/USB giriş akışı: live-boot toram ile RO medyanın tamamını
    # RAM'e kopyalayıp oradan açar; flakey USB okuma/slow enumeration
    # sınıfı sorunlar bypass edilir. RAM ihtiyacı ≈ squashfs + ~1 GB
    # (8 GB önerilir). toram + noeject birlikte: açılıştan sonra stick
    # sökülebilir, canlı oturum etkilenmez.
    linux /live/vmlinuz boot=live live-media-path=/live union=overlay overlay-size=75% components live-config.nox11autologin username=ankora hostname=ankora-live locales=tr_TR.UTF-8 keyboard-layouts=tr timezone=Europe/Istanbul utc=yes noeject toram splash quiet loglevel=3
    initrd /live/initrd
}

menuentry "Ankora Linux 3.5  —  Güvenli Mod (Failsafe)" {
    # Metin kipi: grafik devri olmadan düz konsol logları (donanım sorunlarında)
    set gfxpayload="text"
    linux /live/vmlinuz boot=live live-media-path=/live union=overlay components username=ankora hostname=ankora-live locales=tr_TR.UTF-8 keyboard-layouts=tr timezone=Europe/Istanbul noeject nomodeset noapic noacpi
    initrd /live/initrd
}

menuentry "Ankora Linux 3.5  —  Donanım Teşhisi (Ayrıntılı Günlük)" {
    # Ventoy/USB'de "Devuan..." yazısından sonra donan açılış (VM'de düzgün)
    # durumunda sorunun hangi aşamada takıldığını açık konsoldan görmek için:
    # plymouth yok, loglevel=7. Takılan son satırı fotoğraflayıp hata
    # raporuna ekleyin; kök neden o satırdan belirlenir.
    set gfxpayload="text"
    linux /live/vmlinuz boot=live live-media-path=/live union=overlay components username=ankora hostname=ankora-live locales=tr_TR.UTF-8 keyboard-layouts=tr timezone=Europe/Istanbul utc=yes noeject verbose loglevel=7
    initrd /live/initrd
}


menuentry "Yeniden Başlat" {
    reboot
}

menuentry "Kapat" {
    halt
}
EOF
# Menü başlıkları sürümden türetilir: heredoc tırnaklı ('EOF') olduğundan
# menü metni derleme anında gerçek sürümle değiştirilir.
sed -i -E "s/Ankora Linux [0-9]+\.[0-9]+/Ankora Linux ${AYAZ_VERSION}/g" "$IMAGE_DIR/boot/grub/grub.cfg"
# Etiket yer tutucusu da gerçek VOLID ile değiştirilir (grub.cfg'deki
# search --label ile xorriso -volid aynı $VOLID'den üretilir; ISO kökü
# etikete göre bulunur, iki tarafın uyuşmazlığı boot'u kırar).
if grep -q '__ANKORA_VOLID__' "$IMAGE_DIR/boot/grub/grub.cfg" && ! sed -i "s/__ANKORA_VOLID__/${VOLID}/g" "$IMAGE_DIR/boot/grub/grub.cfg"; then
    echo "[HATA] grub.cfg etiket yer tutucusu değiştirilemedi." >&2
    exit 1
fi
if grep -q '__ANKORA_VOLID__' "$IMAGE_DIR/boot/grub/grub.cfg"; then
    echo "[HATA] grub.cfg'de etiket yer tutucusu kalmış; VOLID genişletme atlanmış görünüyor." >&2
    exit 1
fi
# Derleme kapısı: bozuk GRUB sözdizimi ISO'ya giremez.
if command -v grub-script-check &>/dev/null; then
    if ! grub-script-check "$IMAGE_DIR/boot/grub/grub.cfg"; then
        echo "[HATA] grub.cfg sözdizimi bozuk, ISO durduruldu!" >&2
        exit 1
    fi
    echo "[OK] grub.cfg sözdizimi doğrulandı."
fi
# Tema kapısı: boş resim yolu ve dengesiz küme menüyü hata ile düşürür.
THEME_TXT="$ROOT_DIR/scripts/grub-theme-ankora/theme.txt"
if grep -q 'desktop-image: *""' "$THEME_TXT"; then
    echo "[HATA] GRUB temasında boş desktop-image yolu var!" >&2
    exit 1
fi
if [ "$(tr -cd '{' < "$THEME_TXT" | wc -c)" != "$(tr -cd '}' < "$THEME_TXT" | wc -c)" ]; then
    echo "[HATA] GRUB temasında dengesiz küme parantezi!" >&2
    exit 1
fi
echo "[OK] GRUB teması doğrulandı."
# GRUB teması + yazı tipi ISO içine de konur (normal EFI yolundan okunur).
mkdir -p "$IMAGE_DIR/boot/grub/themes/ankora" "$IMAGE_DIR/boot/grub/fonts"
cp "$ROOT_DIR/scripts/grub-theme-ankora/theme.txt" "$IMAGE_DIR/boot/grub/themes/ankora/theme.txt" || true
for _pf2 in /usr/share/grub/unicode.pf2 /usr/share/grub/fonts/unicode.pf2; do
    if [ -f "$_pf2" ]; then
        cp -f "$_pf2" "$IMAGE_DIR/boot/grub/fonts/unicode.pf2" || true
        break
    fi
done
unset _pf2

# EFI Bağımsız Önyükleyici ve efi.img Üretimi (Modern UEFI Boot Desteği)
mkdir -p "$IMAGE_DIR/EFI/BOOT" "$IMAGE_DIR/EFI/boot" "$IMAGE_DIR/boot/grub/x86_64-efi"

if command -v grub-mkstandalone &>/dev/null; then
    echo "[EFI] grub-mkstandalone ile bootx64.efi üretiliyor..."
    grub-mkstandalone \
        --format=x86_64-efi \
        --output="$IMAGE_DIR/EFI/boot/bootx64.efi" \
        --locales="" \
        --fonts="unicode" \
        --modules="part_gpt part_msdos fat ext2 iso9660 normal configfile linux test echo reboot halt search search_label search_fs_uuid search_fs_file loopback gettext all_video gfxterm gfxmenu png jpeg" \
        "boot/grub/grub.cfg=$IMAGE_DIR/boot/grub/grub.cfg" \
        "boot/grub/themes/ankora/theme.txt=$ROOT_DIR/scripts/grub-theme-ankora/theme.txt" || {
        echo "[HATA] grub-mkstandalone bootx64.efi oluşturamadı!" >&2
        exit 1
    }
    cp -f "$IMAGE_DIR/EFI/boot/bootx64.efi" "$IMAGE_DIR/EFI/BOOT/BOOTX64.EFI" 2>/dev/null || true
fi

if [ -f "$IMAGE_DIR/EFI/boot/bootx64.efi" ]; then
    echo "[EFI] efi.img FAT disk imajı hazırlanıyor..."
    dd if=/dev/zero of="$IMAGE_DIR/boot/grub/efi.img" bs=1M count=8 || { echo "[HATA] efi.img oluşturulamadı!" >&2; exit 1; }
    mkfs.vfat "$IMAGE_DIR/boot/grub/efi.img" || { echo "[HATA] efi.img dosya sistemi biçimlendirilemedi!" >&2; exit 1; }
    if command -v mmd &>/dev/null && command -v mcopy &>/dev/null; then
        mmd -i "$IMAGE_DIR/boot/grub/efi.img" ::/EFI ::/EFI/BOOT || true
        mcopy -i "$IMAGE_DIR/boot/grub/efi.img" "$IMAGE_DIR/EFI/boot/bootx64.efi" ::/EFI/BOOT/BOOTX64.EFI || {
            echo "[HATA] bootx64.efi efi.img içine kopyalanamadı!" >&2
            exit 1
        }
    else
        echo "[HATA] mtools (mmd/mcopy) kullanılamıyor: efi.img boş kalır, UEFI USB boot ölü doğar." >&2
        echo "       Kurulum: sudo apt-get install mtools ; derleme durduruldu." >&2
        exit 1
    fi
fi

# 10. ISO Önyükleme Manifest'i: boot zinciri künyesi + paket envanteri.
#     ISO kökünde durur (Windows'tan bağlanınca da okunur); kurulu paketler
#     ve önyükleme dosyalarının SHA-256 toplamları sırayla listelenir.
echo "[MANIFEST] ISO önyükleme manifest'i yazılıyor..."
{
    echo "# Ayaz DE - ISO Manifest"
    echo "# surum: ${AYAZ_VERSION}"
    echo "# derleme: ${BUILD_DATE}"
    echo "# git: ${GIT_REV}"
    echo "# mimari: amd64"
    echo ""
    echo "[boot-files]"
} > "$IMAGE_DIR/ayaz-manifest.txt"

add_manifest_hash() {
    local abs="$1" label="$2"
    if [ -f "$abs" ]; then
        printf '%s  %s\n' "$(sha256sum "$abs" | cut -d' ' -f1)" "$label" >> "$IMAGE_DIR/ayaz-manifest.txt"
    else
        printf 'YOK  %s\n' "$label" >> "$IMAGE_DIR/ayaz-manifest.txt"
    fi
}

add_manifest_hash "$IMAGE_DIR/live/vmlinuz" "/live/vmlinuz"
add_manifest_hash "$IMAGE_DIR/live/initrd" "/live/initrd"
add_manifest_hash "$IMAGE_DIR/boot/grub/i386-pc-eltorito.img" "/boot/grub/i386-pc-eltorito.img"
add_manifest_hash "$IMAGE_DIR/boot/grub/grub.cfg" "/boot/grub/grub.cfg"
add_manifest_hash "$IMAGE_DIR/EFI/boot/bootx64.efi" "/EFI/boot/bootx64.efi"
add_manifest_hash "$IMAGE_DIR/boot/grub/efi.img" "/boot/grub/efi.img"
add_manifest_hash "$IMAGE_DIR/live/filesystem.squashfs" "/live/filesystem.squashfs"

{
    echo ""
    echo "[packages]"
} >> "$IMAGE_DIR/ayaz-manifest.txt"
# dpkg -l yalnız /var/lib/dpkg okur; chroot içinde /proc mount'u gerekmez.
chroot "$CHROOT_DIR" dpkg -l 2>/dev/null | awk '/^ii/{print $2" "$3}' >> "$IMAGE_DIR/ayaz-manifest.txt" || true

echo "[OK] Manifest yazıldı: ayaz-manifest.txt ($(wc -l < "$IMAGE_DIR/ayaz-manifest.txt") satır)"

# 11. Xorriso ile Hibrit ISO İmajının Derlenmesi
echo "[7/8] Xorriso ile bootable hibrit ISO oluşturuluyor..."
ISOHDPFX=$(find /usr/lib/syslinux/mbr /usr/lib/syslinux /usr/lib/ISOLINUX -name "isohdpfx.bin" 2>/dev/null | head -n 1 || true)
if [ -z "$ISOHDPFX" ]; then
    echo "[HATA] isohdpfx.bin bulunamadı (syslinux-common paketi kurulu değil)."
    echo "       MBR'siz ISO USB diskinden BIOS olarak başlatılamaz; ISO üretimi durduruldu."
    exit 1
fi

XORRISO_CMD=(
    xorriso -as mkisofs
    -iso-level 3
    -full-iso9660-filenames
    -r -J -l
    -volid "${VOLID}"
    -isohybrid-mbr "$ISOHDPFX"
    -eltorito-boot boot/grub/i386-pc-eltorito.img
    -eltorito-catalog boot/grub/boot.cat
    -no-emul-boot -boot-load-size 4 -boot-info-table
)

if [ -f "$IMAGE_DIR/boot/grub/efi.img" ]; then
    XORRISO_CMD+=(
        -eltorito-alt-boot
        -e boot/grub/efi.img
        -no-emul-boot
        -isohybrid-gpt-basdat
    )
fi

XORRISO_CMD+=(-output "$ROOT_DIR/dist/$ISO_NAME" "$IMAGE_DIR")

# XORRISO_YARDIMCI_LOG: ssh oturumlarında stderr kaybolmasın; ayrı dosyada saklansın
if ! "${XORRISO_CMD[@]}" 2>&1 | tee "$WORK_DIR/xorriso-build.log" >/dev/null; then
    echo "[HATA] Hibrit xorriso derlemesi başarısız oldu. Log: $WORK_DIR/xorriso-build.log"
    echo "       Sessiz 'standart mod' fallback kaldırıldı: hibritleşmemiş ISO USB diskinden"
    echo "       BIOS olarak başlatılamaz; dağıtıma uygun olmadığından derleme durduruldu."
    exit 1
fi

# Hibrit doğrulama: BIOS (isohdpfx MBR) ve UEFI (GPT bas-dat) bayrağı ISO içinde var mı?
if [ -f "$ROOT_DIR/dist/$ISO_NAME" ]; then
    # MBR: isohdpfx.bin'in ilk 432 baytı (bootloader kodu) ISO'nun ilk 432
    # baytına birebir gelmelidir. xorriso raporu MBR'yi '-G --interval...'
    # satırıyla temsil eder; jeton aramaya kaldırmak yerine bayt karşılaştırması.
    if ! cmp -s <(head -c 432 "$ISOHDPFX") <(head -c 432 "$ROOT_DIR/dist/$ISO_NAME"); then
        echo "[HATA] Üretilen ISO'nun MBR'si isohdpfx bootloader kodunu içermiyor; USB'den BIOS boot çalışmaz."
        exit 1
    fi
    # UEFI: jeton aramasına güvenme — as_mkisofs raporu sürüme göre farklı
    # basıyor (xorriso 1.5.4 '-isohybrid-gpt-basdat' satırını üretmiyor).
    # Bunun yerine ISO'nun sistem alanını bayt düzeyinde doğrula:
    #   1) MBR 1. bölüm girişi önyüklenebilir (offset 446, durum baytı 0x80)
    #   2) MBR 2. bölüm girişinin tür baytı 0xef (offset 466)
    #   3) LBA 1'de (byte 512) GPT imzası "EFI PART"
    # İkisi birlikte: USB disk girdisinde EFI bölümü ve GPT gerçekten var.
    if [ -f "$IMAGE_DIR/boot/grub/efi.img" ]; then
        MBR1_BOOT=$(dd if="$ROOT_DIR/dist/$ISO_NAME" bs=1 skip=446 count=1 2>/dev/null | od -An -tx1 | tr -d ' \n')
        MBR_EFI_TYPE=$(dd if="$ROOT_DIR/dist/$ISO_NAME" bs=1 skip=466 count=1 2>/dev/null | od -An -tx1 | tr -d ' \n')
        GPT_SIG=$(dd if="$ROOT_DIR/dist/$ISO_NAME" bs=1 skip=512 count=8 2>/dev/null)
        if [ "$MBR1_BOOT" != "80" ] || [ "$MBR_EFI_TYPE" != "ef" ] || [ "$GPT_SIG" != "EFI PART" ]; then
            echo "[HATA] Üretilen ISO'da UEFI hibrit yapısı saptanmadı (MBR1=0x${MBR1_BOOT:-??}, MBR2=0x${MBR_EFI_TYPE:-??}, GPT=${GPT_SIG:-yok}); USB'den UEFI boot riskli."
            echo "--- report_system_area çıktısı (teşhis için) ---"
            xorriso -indev "$ROOT_DIR/dist/$ISO_NAME" -report_system_area plain 2>&1 | head -30 || true
            exit 1
        fi
        echo "[OK] Hibrit doğrulama: isohybrid MBR ve UEFI bölüm yapısı (MBR2=0xef + GPT imzası) mevcut."
    fi
fi

# 11. Bitiş ve Doğrulama
echo "[8/8] ISO Doğrulaması ve SHA256..."
if [ -f "$ROOT_DIR/dist/$ISO_NAME" ]; then
    cd "$ROOT_DIR/dist"
    sha256sum "$ISO_NAME" > "$ISO_NAME.sha256"
    if [ -n "${SUDO_UID:-}" ] && [ -n "${SUDO_GID:-}" ]; then
        chown "${SUDO_UID}:${SUDO_GID}" "$ISO_NAME" "$ISO_NAME.sha256" 2>/dev/null || true
    fi
    echo "======================================================================"
    echo "  BAŞARILI: Ankora Linux ISO Kalıbı Hazır!"
    echo "  Konum: $ROOT_DIR/dist/$ISO_NAME"
    echo "  Boyut: $(du -h "$ISO_NAME" | cut -f1)"
    echo "  SHA256: $(cat "$ISO_NAME.sha256" | cut -d' ' -f1)"
    echo "======================================================================"
else
    echo "[HATA] ISO derleme işlemi tamamlanamadı!" >&2
    exit 3
fi
