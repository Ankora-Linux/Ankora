#!/bin/bash
# ==============================================================================
# Ankora Linux Sistem Doktoru & Hızlı Onarım Aracı (Ankora Doctor)
# Debian 13 (Trixie) + systemd
# ==============================================================================
set -euo pipefail

if [ "$(id -u)" -ne 0 ]; then
    if command -v sudo >/dev/null 2>&1; then
        exec sudo -n "$0" "$@"
    else
        echo "[HATA] Bu işlem yönetici (root) yetkisi gerektirir." >&2
        exit 1
    fi
fi

echo "Ankora Linux Sistem Doktoru"
echo "--------------------------------------------------"

# 1. Bozuk paket onarımı
echo "[1/7] Bozuk paketler taranıyor ve onarılıyor..."
dpkg --configure -a 2>/dev/null || true
apt-get install -f -y 2>/dev/null || true

# 2. Yetim paket ve apt önbellek temizliği
echo "[2/7] Yetim paketler ve apt önbelleği temizleniyor..."
apt-get autoremove -y 2>/dev/null || true
apt-get clean 2>/dev/null || true

# 3. Init, ZRAM Takas, EarlyOOM, Depo ve Güç Yönetimi Denetimi
echo "[3/7] ZRAM takas alanı, erken bellek koruması (earlyoom) ve güç servisleri doğrulanıyor..."
if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then
    echo "  - Init sistemi: systemd (Debian 13 Trixie)"
    for _svc in NetworkManager systemd-timesyncd ankora-zram earlyoom tlp acpid; do
        if systemctl is-active --quiet "${_svc}.service" 2>/dev/null; then
            echo "  - ${_svc}: aktif"
        elif systemctl list-unit-files "${_svc}.service" >/dev/null 2>&1; then
            systemctl start "${_svc}.service" 2>/dev/null || true
            echo "  - ${_svc}: başlatma denendi"
        fi
    done
    unset _svc
else
    echo "  - Init sistemi: SysVinit"
    if [ -x /etc/init.d/zram-swap ]; then
        /etc/init.d/zram-swap status 2>/dev/null || /etc/init.d/zram-swap start 2>/dev/null || true
    fi
    if [ -x /etc/init.d/earlyoom ]; then
        /etc/init.d/earlyoom status 2>/dev/null || /etc/init.d/earlyoom start 2>/dev/null || true
    fi
    for _svc in tlp acpid; do
        if [ -x "/etc/init.d/$_svc" ]; then
            "/etc/init.d/$_svc" status >/dev/null 2>&1 || "/etc/init.d/$_svc" start >/dev/null 2>&1 || true
        fi
    done
    unset _svc
fi
if [ -f /etc/apt/sources.list.d/debian.sources ]; then
    echo "  - APT kaynağı: debian.sources (Debian 13 Trixie)"
elif [ -f /etc/apt/sources.list.d/devuan.sources ]; then
    echo "  - APT kaynağı: devuan.sources (eski kurulum)"
fi
if [ -f /usr/share/keyrings/debian-archive-keyring.gpg ]; then
    echo "  - Arşiv anahtarlığı: debian-archive-keyring.gpg"
fi
if id ollama >/dev/null 2>&1; then
    for _g in video render; do
        getent group "$_g" >/dev/null 2>&1 && usermod -aG "$_g" ollama 2>/dev/null || true
    done
    unset _g
fi

# 4. Kritik Dizin İzinleri
echo "[4/7] Sistem izinleri ve /tmp doğrulanıyor..."
chmod 1777 /tmp /var/tmp 2>/dev/null || true
if [ -d /etc/sudoers.d ]; then
    chmod 0440 /etc/sudoers.d/* 2>/dev/null || true
fi

# 5. Disk ve Bellek Önbelleği Eşitleme
echo "[5/7] Dosya sistemi ve bellek önbellekleri dengeleniyor..."
sync
echo 3 > /proc/sys/vm/drop_caches 2>/dev/null || true

# 6. Flatpak Deposu ve Sandbox Onarımı
echo "[6/7] Flatpak ve OSTree depoları denetleniyor..."
if command -v flatpak >/dev/null 2>&1; then
    flatpak repair 2>/dev/null || true
fi

# 7. Merkezi Kimlik (base-files), Ses Yığını ve Btrfs Anlık Görüntü Kontrolü
echo "[7/7] Merkezi base-files kimliği, PipeWire ses yığını ve kurtarma noktaları doğrulanıyor..."
if [ -x /usr/local/sbin/ankora-sync-base-files ]; then
    /usr/local/sbin/ankora-sync-base-files --quiet || true
fi
if command -v pipewire >/dev/null 2>&1 && command -v wireplumber >/dev/null 2>&1; then
    echo "  - Ses yığını: PipeWire + WirePlumber kurulu"
elif command -v pulseaudio >/dev/null 2>&1; then
    echo "  - Ses yığını: PulseAudio (yedek)"
fi
if command -v findmnt >/dev/null 2>&1 && [ "$(findmnt -n -o FSTYPE / 2>/dev/null || true)" = "btrfs" ]; then
    _snap_cnt="$(find /var/backups/ankora-snapshots -maxdepth 1 -mindepth 1 -type d 2>/dev/null | wc -l || echo 0)"
    echo "  - Kök dosya sistemi: Btrfs (kayıtlı kurtarma noktası: ${_snap_cnt})"
    unset _snap_cnt
fi

echo "--------------------------------------------------"
echo "Bakım tamamlandı. Ankora Linux hazır."
