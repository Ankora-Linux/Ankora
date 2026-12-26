#!/bin/bash
# ==============================================================================
# Ankora Linux 5.2 (Spark) — Sağlıklı Açılış Kaydı ve Zaman Makinesi Kontrolü
# AyazDE sağlıklı açıldığında son iyi önyükleme zaman damgasını kaydeder;
# Btrfs kök sisteminde grub-btrfs anlık görüntü menüsünün güncel kalmasını sağlar.
# ==============================================================================
set -u

CMD="${1:-status}"
STATE_DIR="${XDG_RUNTIME_DIR:-$HOME/.cache/ankora}"
HEALTH_FILE="/var/lib/ankora/last-good-boot"
USER_HEALTH="${HOME}/.config/ankora/last-good-boot"

case "$CMD" in
    mark-good)
        NOW="$(date -u +%Y-%m-%dT%H:%M:%SZ 2>/dev/null || echo unknown)"
        KVER="$(uname -r 2>/dev/null || echo unknown)"
        mkdir -p "${HOME}/.config/ankora" 2>/dev/null || true
        printf 'time=%s\nkernel=%s\nstatus=ok\n' "$NOW" "$KVER" > "$USER_HEALTH" 2>/dev/null || true
        if [ -w /var/lib/ankora ] 2>/dev/null; then
            printf 'time=%s\nkernel=%s\nstatus=ok\n' "$NOW" "$KVER" > "$HEALTH_FILE" 2>/dev/null || true
        fi
        exit 0
        ;;
    refresh-grub-snapshots)
        if [ "$(id -u)" -eq 0 ] && command -v findmnt >/dev/null 2>&1; then
            ROOT_FS="$(findmnt -n -o FSTYPE / 2>/dev/null || true)"
            if [ "$ROOT_FS" = "btrfs" ] && [ -x /etc/grub.d/41_snapshots-btrfs ]; then
                if [ -x /usr/local/sbin/ankora-grub-mkconfig ]; then
                    /usr/local/sbin/ankora-grub-mkconfig -o /boot/grub/grub.cfg >/dev/null 2>&1 || true
                elif command -v update-grub >/dev/null 2>&1; then
                    update-grub >/dev/null 2>&1 || true
                fi
            fi
        fi
        exit 0
        ;;
    status|*)
        ROOT_FS="$(findmnt -n -o FSTYPE / 2>/dev/null || echo unknown)"
        echo "root_fs=${ROOT_FS}"
        if [ -r "$HEALTH_FILE" ]; then
            cat "$HEALTH_FILE"
        elif [ -r "$USER_HEALTH" ]; then
            cat "$USER_HEALTH"
        else
            echo "status=pending"
        fi
        exit 0
        ;;
esac
