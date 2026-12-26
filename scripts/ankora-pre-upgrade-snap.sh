#!/bin/bash
# ==============================================================================
# Ankora Linux — APT Güncelleme Öncesi Otomatik Btrfs Anlık Görüntü Kancası
# Yalnızca kök dosya sistemi (/) Btrfs olduğunda çalışır; ext4 sistemlerde
# anında 0 ile çıkar ve sıfır ek yük oluşturur. En fazla 5 otomatik anlık
# görüntü tutulur, eskileri güvenle temizlenir.
# ==============================================================================
set -u

[ "$(id -u)" -eq 0 ] || exit 0
command -v findmnt >/dev/null 2>&1 || exit 0
command -v btrfs >/dev/null 2>&1 || exit 0
[ -x /usr/local/bin/ayaz-pkg-helper ] || exit 0

ROOT_FS="$(findmnt -n -o FSTYPE / 2>/dev/null || true)"
[ "$ROOT_FS" = "btrfs" ] || exit 0

# Canlı ISO ortamında otomatik anlık görüntü alınmaz
[ -f /etc/sudoers.d/ankora ] && exit 0

SNAP_BASE="/var/backups/ankora-snapshots"
STAMP_FILE="${SNAP_BASE}/.last-auto-apt"
mkdir -p "$SNAP_BASE" 2>/dev/null || exit 0

NOW="$(date +%s)"
if [ -r "$STAMP_FILE" ]; then
    LAST="$(tr -cd '0-9' < "$STAMP_FILE" 2>/dev/null || echo 0)"
    if [ -n "$LAST" ] && [ $((NOW - LAST)) -lt 1800 ] 2>/dev/null; then
        exit 0
    fi
fi

# Yeni Btrfs anlık görüntüsünü oluştur ve GRUB Zaman Makinesi menüsünü yenile
if /usr/local/bin/ayaz-pkg-helper snapshot-create "auto_apt" >/dev/null 2>&1; then
    printf '%s\n' "$NOW" > "$STAMP_FILE" 2>/dev/null || true
    chmod 0644 "$STAMP_FILE" 2>/dev/null || true
    if [ -x /usr/local/sbin/ankora-boot-health ]; then
        /usr/local/sbin/ankora-boot-health refresh-grub-snapshots >/dev/null 2>&1 || true
    fi
fi

# En yeni 5 otomatik anlık görüntüyü koru, eskileri sil
MAX_KEEP=5
mapfile -t AUTO_SNAPS < <(
    find "$SNAP_BASE" -maxdepth 1 -mindepth 1 -type d -name '*_auto_apt' -printf '%f\n' 2>/dev/null \
        | sort -r
)
if [ "${#AUTO_SNAPS[@]}" -gt "$MAX_KEEP" ]; then
    for ((i = MAX_KEEP; i < ${#AUTO_SNAPS[@]}; i++)); do
        /usr/local/bin/ayaz-pkg-helper snapshot-delete "${AUTO_SNAPS[$i]}" >/dev/null 2>&1 || true
    done
fi

exit 0
