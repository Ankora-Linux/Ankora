#!/bin/bash
# ==============================================================================
# ISO Stage 02: Chroot Paket Kurulumu, Xorg, DE/LightDM, ZRAM, Initramfs ve XDG
# (scripts/build-iso.sh tarafından source edilir)
# ==============================================================================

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
path-include /usr/share/locale/tr_*/*
path-include /usr/share/locale/en/*
path-include /usr/share/locale/en_*/*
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
URIs: http://deb.devuan.org/merged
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
    startpar \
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
    pulseaudio-utils \
    pavucontrol \
    network-manager \
    orphan-sysvinit-scripts \
    bluez \
    upower \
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
    simple-scan \
    calamares

# Modern ses ve Bluetooth yığını: PipeWire + WirePlumber (SysVinit oturum uyumlu);
# depoda eksik kalırsa otomatik PulseAudio yedeği kurulur.
_PW_OK=0
if apt-cache show pipewire >/dev/null 2>&1 \
   && apt-cache show pipewire-pulse >/dev/null 2>&1 \
   && apt-cache show wireplumber >/dev/null 2>&1; then
    if apt-get install -y --no-install-recommends \
        pipewire \
        pipewire-pulse \
        pipewire-alsa \
        wireplumber; then
        _PW_OK=1
        if apt-cache show libspa-0.2-bluetooth >/dev/null 2>&1; then
            apt-get install -y --no-install-recommends libspa-0.2-bluetooth || true
        fi
        # PulseAudio otomatik başlama çakışmasını önle
        mkdir -p /etc/pulse/client.conf.d
        printf 'autospawn = no\n' > /etc/pulse/client.conf.d/99-ankora-pipewire.conf
        echo "[OK] PipeWire + WirePlumber + pipewire-pulse ses yığını kuruldu."
    fi
fi
if [ "$_PW_OK" != "1" ]; then
    echo "[UYARI] PipeWire paketleri kurulamadı; PulseAudio yedeği kuruluyor..." >&2
    apt-get install -y --no-install-recommends pulseaudio
fi
unset _PW_OK

# Calamares QML slayt gösterisi ve isteğe bağlı dosya sistemi / tema araçları
for _cal_opt in \
    qml-module-qtquick2 \
    qml-module-qtquick-window2 \
    qml-module-qtquick-controls \
    qml-module-qtquick-layouts \
    qml6-module-qtquick \
    qml6-module-qtquick-window \
    qml6-module-qtquick-layouts \
    arc-theme \
    qt5-gtk-platformtheme \
    qt6-gtk-platformtheme \
    btrfs-progs \
    xfsprogs \
    cryptsetup \
    poppler-utils \
    ufw \
    shim-signed \
    grub-efi-amd64-signed \
    labwc \
    xwayland; do
    if apt-cache show "$_cal_opt" >/dev/null 2>&1; then
        apt-get install -y --no-install-recommends "$_cal_opt" || true
    fi
done
unset _cal_opt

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

# Google Chrome Resmi GPG Anahtarı ve APT 3.0 deb822 Kaynak Şablonu (Ön Hazırlık)
# Not: Depo yalnızca kullanıcı Calamares'te Google Chrome seçtiğinde etkinleştirilir;
# böylece varsayılan APT 3.0 kapısı ve gizlilik profili temiz kalır.
mkdir -p /usr/share/keyrings /usr/share/ankora/apt-sources
CHROME_KEY=/usr/share/keyrings/google-chrome.asc
if curl -fsSL --proto '=https' --tlsv1.2 --retry 2 --max-time 20 -o "$CHROME_KEY" "https://dl.google.com/linux/linux_signing_key.pub" \
    && grep -q "BEGIN PGP PUBLIC KEY BLOCK" "$CHROME_KEY" 2>/dev/null; then
    chmod 0644 "$CHROME_KEY"
    cat << 'CHROME_TPL' > /usr/share/ankora/apt-sources/google-chrome.sources
Types: deb
URIs: https://dl.google.com/linux/chrome/deb
Suites: stable
Components: main
Architectures: amd64
Signed-By: /usr/share/keyrings/google-chrome.asc
CHROME_TPL
    chmod 0644 /usr/share/ankora/apt-sources/google-chrome.sources
else
    rm -f "$CHROME_KEY" 2>/dev/null || true
fi
unset CHROME_KEY

# -----------------------------------------------------------------------
# FARZ 3B: LightDM Oturum Seçici ve İsteğe Bağlı Xfce / KDE Plasma 6
# Not: Varsayılan ISO (ANKORA_DE=ayaz) yalnız AyazDE + LightDM ile gelir;
# Calamares üzerinden Xfce veya KDE seçilirse SDDM kurulmasın diye pinned kalır.
# -----------------------------------------------------------------------
mkdir -p /etc/apt/preferences.d
cat << 'NOSDDM' > /etc/apt/preferences.d/99-no-sddm
Package: sddm sddm-theme-*
Pin: release *
Pin-Priority: -1
NOSDDM
chmod 0644 /etc/apt/preferences.d/99-no-sddm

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
    for _xf_opt in arc-theme greybird-gtk-theme gtk2-engines-murrine; do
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
    echo "[DE] KDE Plasma 6 (X11 / SysVinit) kuruluyor (SDDM hariç, yalnızca LightDM)..."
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
    for _kde_opt in \
        kwin-wayland \
        xwayland \
        qt6-wayland \
        polkit-kde-agent-1 \
        kscreen \
        powerdevil \
        bluedevil \
        kio-extras \
        breeze-icon-theme \
        qt6-style-kvantum \
        qt5-style-kvantum \
        qdbus-qt6 \
        libkf6config-bin \
        libglib2.0-bin \
        qml6-module-qtquick-layouts \
        qml6-module-org-kde-kirigami; do
        if apt-cache show "$_kde_opt" >/dev/null 2>&1; then
            apt-get install -y --no-install-recommends "$_kde_opt" || true
        fi
    done
    unset _kde_opt
    apt-get clean
    rm -rf /var/lib/apt/lists/*
fi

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
for _dm_opt in xdg-desktop-portal-gtk light-locker; do
    if apt-cache show "$_dm_opt" >/dev/null 2>&1; then
        apt-get install -y --no-install-recommends "$_dm_opt" || true
    fi
done
unset _dm_opt

# Varsayılan görüntü yöneticisi kesinlikle LightDM olmalı (SDDM tamamen kaldırılır)
if dpkg -s sddm >/dev/null 2>&1 || dpkg-query -W -f='${Status}' 'sddm-theme-*' 2>/dev/null | grep -q 'install ok installed'; then
    apt-get purge -y --auto-remove sddm 'sddm-theme-*' 2>/dev/null || true
fi
if [ -f /etc/init.d/sddm ]; then
    update-rc.d -f sddm remove 2>/dev/null || true
    rm -f /etc/init.d/sddm
fi
rm -rf /etc/sddm.conf /etc/sddm.conf.d 2>/dev/null || true
mkdir -p /etc/X11
echo "/usr/sbin/lightdm" > /etc/X11/default-display-manager
chmod 0644 /etc/X11/default-display-manager

# SysVinit + Plymouth DRM/KMS kilidini LightDM Xorg'u başlatmadan önce temiz bırak
cat << 'LDM_PRE' > /usr/local/bin/ankora-lightdm-pre
#!/bin/sh
if command -v plymouth >/dev/null 2>&1 && plymouth --ping >/dev/null 2>&1; then
    timeout 3 plymouth quit --wait 2>/dev/null || plymouth quit 2>/dev/null || true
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
DEFAULT_XSESS="ayaz"
if [ "${ANKORA_DE:-ayaz}" = "xfce" ]; then
    DEFAULT_XSESS="xfce"
elif [ "${ANKORA_DE:-ayaz}" = "kde" ]; then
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
cat << LIGHTDM_SESS > /etc/lightdm/lightdm.conf.d/99-ankora-session.conf
[Seat:*]
user-session=${DEFAULT_XSESS}
LIGHTDM_SESS
chmod 0644 /etc/lightdm/lightdm.conf.d/99-ankora-session.conf
cat << SKEL_DMRC > /etc/skel/.dmrc
[Desktop]
Session=${DEFAULT_XSESS}
SKEL_DMRC
chmod 0644 /etc/skel/.dmrc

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
if [ "${ANKORA_DE:-ayaz}" = "all" ]; then
    if [ ! -f "/usr/share/xsessions/xfce.desktop" ]; then
        echo "[HATA] Çoklu DE ISO için /usr/share/xsessions/xfce.desktop bulunamadı!" >&2
        ls -la /usr/share/xsessions/ 2>/dev/null || true
        exit 1
    fi
    if [ ! -f "/usr/share/xsessions/plasmax11.desktop" ] && [ ! -f "/usr/share/xsessions/plasma.desktop" ]; then
        echo "[HATA] Çoklu DE ISO için Plasma X11 .desktop oturumu bulunamadı!" >&2
        ls -la /usr/share/xsessions/ 2>/dev/null || true
        exit 1
    fi
fi
if dpkg -s sddm >/dev/null 2>&1; then
    echo "[HATA] sddm kurulu olmamalı, yalnızca LightDM kullanılmalı!" >&2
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
# taşır (aşağıda grub APPEND satırları); burası kurulu sisteme
# ve konsola UTF-8 klavye/font mirası bırakır.
# -----------------------------------------------------------------------
echo "tr_TR.UTF-8 UTF-8" > /etc/locale.gen
echo "en_US.UTF-8 UTF-8" >> /etc/locale.gen
locale-gen
cat << 'DEF_LOCALE' > /etc/default/locale
LANG=tr_TR.UTF-8
LANGUAGE=tr_TR:tr
DEF_LOCALE
chmod 0644 /etc/default/locale
cp -f /etc/default/locale /etc/locale.conf 2>/dev/null || true
update-locale --no-checks LANG=tr_TR.UTF-8 LANGUAGE=tr_TR:tr 2>/dev/null || true

# Saat dilimi: canlı sistem Europe/Istanbul ile açılır. SysVinit'te
# systemd-timesyncd yoktur; chrony açılışta saati internetten düzeltir.
# (Donanım saati UTC varsayılır; /etc/default/rcS içinde UTC=yes.)
echo "Europe/Istanbul" > /etc/timezone
ln -sf /usr/share/zoneinfo/Europe/Istanbul /etc/localtime
DEBIAN_FRONTEND=noninteractive dpkg-reconfigure -f noninteractive tzdata 2>/dev/null || true
update-rc.d chrony defaults 2>/dev/null || update-rc.d chronyd defaults 2>/dev/null || true

# Konsol ve X11 Türkçe Q klavye + UTF-8 font (boot'taki bozuk karakterlerin
# sistem tarafındaki karşılığı).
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

# Canlı oturum: parolasız tam sudo. Bu dosya yalnızca canlı ortamda geçerlidir;
# kurucu hedef sistemden siler.
cat << 'SUDO' > /etc/sudoers.d/ankora
ankora ALL=(ALL:ALL) NOPASSWD: ALL
SUDO
chmod 0440 /etc/sudoers.d/ankora

# Yerel aktif oturum kullanıcıları için udisks2 USB bağlama / güvenle çıkarma izni
mkdir -p /etc/polkit-1/rules.d
cat << 'POLKIT' > /etc/polkit-1/rules.d/50-ankora-udisks.rules
polkit.addRule(function(action, subject) {
    if (
        (action.id === "org.freedesktop.udisks2.filesystem-mount" ||
         action.id === "org.freedesktop.udisks2.eject-media" ||
         action.id === "org.freedesktop.udisks2.power-off-drive") &&
        subject.local &&
        subject.active
    ) {
        return polkit.Result.YES;
    }
});
POLKIT
chmod 0644 /etc/polkit-1/rules.d/50-ankora-udisks.rules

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
    if [ -L /etc/resolv.conf ] && [ ! -e /etc/resolv.conf ]; then
        rm -f /etc/resolv.conf 2>/dev/null || true
    fi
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
    if [ -x /etc/init.d/network-manager ] && ! pgrep -x NetworkManager >/dev/null 2>&1; then
        /etc/init.d/network-manager start >/dev/null 2>&1 || true
        sleep 2
    fi
    if ip -4 route show default 2>/dev/null | grep -q . || ip -6 route show default 2>/dev/null | grep -q .; then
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
# reddedebiliyor; böyle durumda bağlantılar elle kurulur.
if ! update-rc.d ayaz-net defaults; then
    for rl in 2 3 4 5; do
        ln -sf ../init.d/ayaz-net "/etc/rc$rl.d/S01ayaz-net"
    done
    for rl in 0 1 6; do
        ln -sf ../init.d/ayaz-net "/etc/rc$rl.d/K01ayaz-net"
    done
fi
if [ -f /etc/init.d/networking ]; then
    update-rc.d networking defaults 2>/dev/null || true
fi

# -----------------------------------------------------------------------
# Ağ Yönetimi Servisleri (SysVinit Etkinleştirme)
# -----------------------------------------------------------------------
if [ -f /etc/init.d/dbus ]; then
    update-rc.d dbus defaults 2>/dev/null || true
fi
if [ -f /etc/init.d/elogind ]; then
    update-rc.d elogind defaults 2>/dev/null || true
fi
if [ ! -x /etc/init.d/network-manager ] && [ -x /usr/sbin/NetworkManager ]; then
    cat << 'NMINIT' > /etc/init.d/network-manager
#!/bin/sh
### BEGIN INIT INFO
# Provides:          network-manager
# Required-Start:    $remote_fs dbus udev
# Required-Stop:     $remote_fs dbus udev
# Should-Start:      $syslog
# Should-Stop:       $syslog
# Default-Start:     2 3 4 5
# Default-Stop:      0 1 6
# Short-Description: NetworkManager ag yonetimi servisi
### END INIT INFO

PATH=/sbin:/bin:/usr/sbin:/usr/bin
DAEMON=/usr/sbin/NetworkManager
PIDFILE=/run/NetworkManager/NetworkManager.pid

[ -x "$DAEMON" ] || exit 0

case "$1" in
    start)
        mkdir -p /run/NetworkManager
        start-stop-daemon --start --quiet --oknodo --pidfile "$PIDFILE" --exec "$DAEMON" -- --pid-file="$PIDFILE"
        ;;
    stop)
        start-stop-daemon --stop --quiet --oknodo --retry=TERM/10/KILL/5 --pidfile "$PIDFILE" --exec "$DAEMON"
        ;;
    restart|force-reload)
        "$0" stop
        sleep 1
        "$0" start
        ;;
    status)
        if [ -f "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE" 2>/dev/null)" 2>/dev/null; then
            echo "NetworkManager calisiyor"
            exit 0
        fi
        if pgrep -x NetworkManager >/dev/null 2>&1; then
            echo "NetworkManager calisiyor"
            exit 0
        fi
        echo "NetworkManager durduruldu"
        exit 3
        ;;
    *)
        echo "Kullanim: $0 {start|stop|restart|force-reload|status}" >&2
        exit 1
        ;;
esac
exit 0
NMINIT
    chmod 0755 /etc/init.d/network-manager
fi
if [ -x /etc/init.d/network-manager ]; then
    update-rc.d network-manager defaults 2>/dev/null || true
fi
if [ ! -x /etc/init.d/network-manager ] || ! ls /etc/rc2.d/S*network-manager >/dev/null 2>&1; then
    echo "[HATA] /etc/init.d/network-manager veya rc2.d baslatma bagi eksik; canli ve kurulu sistemde ag yoneticisi baslamaz!" >&2
    exit 1
fi
echo "[OK] NetworkManager SysVinit servisi dogrulandi."
if [ -f /etc/init.d/cups ]; then
    update-rc.d cups defaults 2>/dev/null || true
fi
if [ -f /etc/init.d/cups-browsed ]; then
    update-rc.d -f cups-browsed remove 2>/dev/null || true
fi
if [ -f /etc/init.d/bluetooth ]; then
    update-rc.d bluetooth defaults 2>/dev/null || true
fi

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
# Ankora Linux 5.0 (Bora) Hızlı Paralel Açılış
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
vm.min_free_kbytes = 32768
SYSCTL_ZRAM

# -----------------------------------------------------------------------
# X11 Otomatik Kiosk Başlatıcı (yalnız Ayaz-only modunda tty1->startx; LightDM varsa LightDM açar)
# -----------------------------------------------------------------------
install -m 0755 /.ankora-xinitrc /home/ankora/.xinitrc
chmod +x /home/ankora/.xinitrc
cp /home/ankora/.xinitrc /etc/skel/.xinitrc

if [ ! -x /usr/sbin/lightdm ]; then
    # SysVinit Otomatik Giriş (Getty inittab — yalnızca LightDM yoksa tty1->startx)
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
# INITRAMFS GÜNCELLEMESİ — live-boot modülleri + hızlı zstd sıkıştırma
# Bu adım olmazsa ISO boot sırasında root dosya sistemi bulunamaz!
# squashfs/loop/iso9660 çekirdekte gömülü değildir; initrd'ye zorlanır.
# -----------------------------------------------------------------------
echo "[KRİTİK] initramfs güncelleniyor (live-boot modülleri + zstd sıkıştırma)..."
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
# Hızlı açılış için initramfs sıkıştırması zstd (seviye 3) olarak sabitlenir
if grep -q '^COMPRESS=' /etc/initramfs-tools/initramfs.conf 2>/dev/null; then
    sed -i 's/^COMPRESS=.*/COMPRESS=zstd/' /etc/initramfs-tools/initramfs.conf
else
    echo "COMPRESS=zstd" >> /etc/initramfs-tools/initramfs.conf
fi
if grep -q '^COMPRESSLEVEL=' /etc/initramfs-tools/initramfs.conf 2>/dev/null; then
    sed -i 's/^COMPRESSLEVEL=.*/COMPRESSLEVEL=3/' /etc/initramfs-tools/initramfs.conf
else
    echo "COMPRESSLEVEL=3" >> /etc/initramfs-tools/initramfs.conf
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
URIs: http://deb.devuan.org/merged
Suites: excalibur excalibur-security excalibur-updates
Components: main contrib non-free non-free-firmware
Signed-By: ${DEVUAN_ARCHIVE_KEY}
SOURCES
cat << 'LEGACY_COMMENT' > /etc/apt/sources.list
# Ankora Linux (Devuan 6 Excalibur) resmî APT 3.0 kaynakları
# /etc/apt/sources.list.d/devuan.sources dosyasında Signed-By ile tanımlıdır.
LEGACY_COMMENT

cat << 'APTNET' > /etc/apt/apt.conf.d/03-ankora-network
DPkg::Lock::Timeout "120";
DPkg::Options {
   "--force-confdef";
   "--force-confold";
};
APT::Install-Recommends "false";
APT::Install-Suggests "false";
Acquire::Retries "5";
Acquire::http::Timeout "30";
Acquire::https::Timeout "30";
Acquire::http::Pipeline-Depth "5";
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

# live-config kanca damgaları: önceden chroot içinde pişirilen ağır kancaların
# (locale-gen, tzdata, klavye, kullanıcı, sudo, xinit) her canlı açılışta
# baştan çalışıp açılışı yavaşlatmasını engelle (Calamares postinstall kurulu
# sistemde /var/lib/live/config dizinini temizler).
mkdir -p /var/lib/live/config
touch /var/lib/live/config/xinit \
      /var/lib/live/config/locales \
      /var/lib/live/config/tzdata \
      /var/lib/live/config/keyboard-configuration \
      /var/lib/live/config/user-setup \
      /var/lib/live/config/sudo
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

# Derleme sirasindaki gecici IPv4 kilidini kaldir (ISO'ya sizmasin; /etc/gai.conf cift-yigin onceligini yonetir)
rm -f /etc/apt/apt.conf.d/02-build-forceipv4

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
# .xinitrc ve ayaz.desktop chroot içine ön-konumlandırılır ki LightDM oturum doğrulaması geçsin.
cp -f "$ROOT_DIR/scripts/xinitrc" "$CHROOT_DIR/.ankora-xinitrc"
mkdir -p "$CHROOT_DIR/usr/share/xsessions"
cp -f "$ROOT_DIR/scripts/ayaz-session.desktop" "$CHROOT_DIR/usr/share/xsessions/ayaz.desktop"
chmod 0644 "$CHROOT_DIR/usr/share/xsessions/ayaz.desktop"
chroot "$CHROOT_DIR" env ANKORA_DE="$ANKORA_DE" ANKORA_WORKSHOP="$ANKORA_WORKSHOP" /chroot-setup.sh
rm -f "$CHROOT_DIR/chroot-setup.sh" "$CHROOT_DIR/.ankora-xinitrc"

# 6.b Örnek belgeler: canlı oturum ankora ile çalışır, /root/Belgeler'e
# erişemez. Ofis ve Dosyalar GERÇEK açılan belgeler (PDF, MD, TXT) sunar;
# aynı örnek belgeler /etc/skel/Belgeler altına da kopyalanır.
BDIR="$CHROOT_DIR/home/ankora/Belgeler"
mkdir -p "$BDIR"
if command -v python3 >/dev/null 2>&1; then
    python3 - "$BDIR/ankora-sistem-rehberi.pdf" "$AYAZ_VERSION" <<'PYPDF'
import sys
out_path, ver = sys.argv[1], sys.argv[2]
lines = [
    f"Ankora Linux {ver} 'Spark' - Sistem Rehberi",
    "================================================",
    "",
    f"Taban Sistem   : Ankora Linux {ver} (Spark)",
    "Init Sistemi   : SysVinit (systemd-free)",
    "Cekirdek       : Linux 6.12 LTS",
    "Masaustu       : Ayaz DE / KDE Plasma 6 / Xfce",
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
cat << KIOSKTXT > "$BDIR/kiosk-ayarlari.txt"
Ankora Linux ${AYAZ_VERSION} (Spark) - Kiosk Yapılandırma Raporu
=============================================

Sistem           : Ankora Linux ${AYAZ_VERSION} (Spark)
Init sistemi     : SysVinit (systemd yok)
Çekirdek         : Linux 6.12 LTS
Masaüstü         : Ayaz DE (Ayaz · Ankora Linux)
Pencere motoru   : Tauri 2 + WebKitGTK 4.1
Otomatik giriş   : tty1 getty --autologin ankora -> startx
Ekran düzeltmesi : Yalnızca çözünürlük çok düşükse xrandr -s 1280x800
Paket yöneticisi : Yazılım Mağazası (apt tabanlı)

Bu dosya Ayaz Dosyalar ve Ofis uygulamalarından açılabilir.
Kiosk kilit ekranı ve widget ayarları Ayarlar penceresinden yönetilir.
KIOSKTXT
cat << KIOSKMD > "$BDIR/kiosk-ayarlari.md"
# Ankora Linux ${AYAZ_VERSION} (Spark) - Kiosk Yapılandırma Raporu

- Sistem: Ankora Linux ${AYAZ_VERSION} Spark (SysVinit, systemd-free)
- Çekirdek: Linux 6.12 LTS
- Pencere motoru: Tauri 2 + WebKitGTK 4.1
- Otomatik giriş: tty1 getty --autologin ankora -> startx
- Ekran: xrandr donanım kontrolü, yalnız düşük çözünürlükte düzeltme
- Bellek: ZRAM + disk swap hiyerarşisi

Bu belge Ayaz Ofis yerel belge işleyicisi tarafından render edilir.
KIOSKMD
# Sayısal chown: betik host'ta koşuyor, canlı sistemde ankora = uid/gid 1000.
chown -R 1000:1000 "$BDIR"
echo "[BELGE] Belgeler/ icerigi: $(ls "$BDIR" | tr '\n' ' ')"

# 6.c Türkçe XDG klasörleri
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
