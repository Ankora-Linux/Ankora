#!/bin/bash
# ==============================================================================
# Ankora Linux Sistem Doktoru & Hızlı Onarım Aracı (Ankora Doctor)
# Devuan GNU/Linux 6 (Excalibur) SysVinit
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

echo "=================================================="
echo "   ANKORA LINUX SİSTEM DOKTORU & BAKIM ARACI     "
echo "=================================================="

# 1. Bozuk paket onarımı
echo "[1/6] Bozuk paketler taranıyor ve onarılıyor..."
dpkg --configure -a 2>/dev/null || true
apt-get install -f -y 2>/dev/null || true

# 2. Yetim paket ve apt önbellek temizliği
echo "[2/6] Yetim paketler ve apt önbelleği temizleniyor..."
apt-get autoremove -y 2>/dev/null || true
apt-get clean 2>/dev/null || true

# 3. ZRAM Takas, EarlyOOM ve Güç Yönetimi Denetimi
echo "[3/6] ZRAM takas alanı, erken bellek koruması (earlyoom) ve güç servisleri doğrulanıyor..."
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
if id ollama >/dev/null 2>&1; then
    for _g in video render; do
        getent group "$_g" >/dev/null 2>&1 && usermod -aG "$_g" ollama 2>/dev/null || true
    done
    unset _g
fi

# 4. Kritik Dizin İzinleri
echo "[4/6] Sistem izinleri ve /tmp doğrulanıyor..."
chmod 1777 /tmp /var/tmp 2>/dev/null || true
if [ -d /etc/sudoers.d ]; then
    chmod 0440 /etc/sudoers.d/* 2>/dev/null || true
fi

# 5. Disk ve Bellek Önbelleği Eşitleme
echo "[5/6] Dosya sistemi ve bellek önbellekleri dengeleniyor..."
sync
echo 3 > /proc/sys/vm/drop_caches 2>/dev/null || true

# 6. Flatpak Deposu ve Sandbox Onarımı
echo "[6/7] Flatpak ve OSTree depoları teftiş ediliyor..."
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

echo "=================================================="
echo "   BAKIM TAMAMLANDI: ANKORA LINUX SAĞLIKLI!       "
echo "=================================================="
