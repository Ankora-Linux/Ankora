#!/bin/bash
# Ankora Linux - Calamares GRUB Install Wrapper (UEFI NVRAM + BIOS resilience)
set -e

REAL_GRUB_INSTALL="/usr/sbin/grub-install"
if [ ! -x "$REAL_GRUB_INSTALL" ]; then
    REAL_GRUB_INSTALL="$(command -v grub-install 2>/dev/null || true)"
fi
if [ -z "$REAL_GRUB_INSTALL" ] || [ ! -x "$REAL_GRUB_INSTALL" ]; then
    echo "[ankora-grub-install] HATA: grub-install ikilisi bulunamadi." >&2
    exit 1
fi

# Chroot icinde /proc, /sys ve efivarfs bagli degilse bagla
[ -r /proc/mounts ] || mount -t proc proc /proc 2>/dev/null || true
[ -d /sys/block ] || mount -t sysfs sysfs /sys 2>/dev/null || true
if [ -d /sys/firmware/efi/efivars ] && [ -z "$(ls -A /sys/firmware/efi/efivars 2>/dev/null || true)" ]; then
    mount -t efivarfs efivarfs /sys/firmware/efi/efivars 2>/dev/null || true
fi

# GRUB temasi ve unicode yazi tipini hedef /boot/grub altina onceden sagla
if [ ! -s /boot/grub/themes/ankora/theme.txt ] && [ -s /usr/share/ayaz/grub-theme-ankora/theme.txt ]; then
    mkdir -p /boot/grub/themes/ankora
    cp -f /usr/share/ayaz/grub-theme-ankora/theme.txt /boot/grub/themes/ankora/theme.txt || true
fi
if [ ! -s /boot/grub/themes/ankora/bg.png ] && [ -s /usr/share/ayaz/grub-theme-ankora/bg.png ]; then
    mkdir -p /boot/grub/themes/ankora
    cp -f /usr/share/ayaz/grub-theme-ankora/bg.png /boot/grub/themes/ankora/bg.png || true
fi
if [ ! -s /boot/grub/fonts/unicode.pf2 ] && [ -s /usr/share/grub/unicode.pf2 ]; then
    mkdir -p /boot/grub/fonts
    cp -f /usr/share/grub/unicode.pf2 /boot/grub/fonts/unicode.pf2 || true
fi

HAS_EFI_TARGET=0
HAS_BIOS_TARGET=0
EFI_TARGET=""
EFI_DIR=""
BOOT_ID=""
BLOCK_DEV=""
ORIG_ARGS=("$@")
OTHER_ARGS=()

_i=0
while [ "$_i" -lt "${#ORIG_ARGS[@]}" ]; do
    _arg="${ORIG_ARGS[$_i]}"
    case "$_arg" in
        --target=i386-pc)
            HAS_BIOS_TARGET=1
            ;;
        --target=*-efi)
            HAS_EFI_TARGET=1
            EFI_TARGET="${_arg#--target=}"
            ;;
        --target)
            _i=$((_i + 1))
            _val="${ORIG_ARGS[$_i]:-}"
            if [ "$_val" = "i386-pc" ]; then
                HAS_BIOS_TARGET=1
            elif [[ "$_val" == *-efi ]]; then
                HAS_EFI_TARGET=1
                EFI_TARGET="$_val"
            elif [ -n "$_val" ]; then
                OTHER_ARGS+=("--target=$_val")
            fi
            ;;
        --efi-directory=*)
            EFI_DIR="${_arg#--efi-directory=}"
            ;;
        --efi-directory)
            _i=$((_i + 1))
            EFI_DIR="${ORIG_ARGS[$_i]:-}"
            ;;
        --bootloader-id=*)
            BOOT_ID="${_arg#--bootloader-id=}"
            ;;
        --bootloader-id)
            _i=$((_i + 1))
            BOOT_ID="${ORIG_ARGS[$_i]:-}"
            ;;
        --recheck|--force)
            ;;
        /dev/*)
            BLOCK_DEV="$_arg"
            OTHER_ARGS+=("$_arg")
            ;;
        *)
            OTHER_ARGS+=("$_arg")
            ;;
    esac
    _i=$((_i + 1))
done

IS_BIOS=0
if [ "$HAS_BIOS_TARGET" -eq 1 ]; then
    IS_BIOS=1
elif [ "$HAS_EFI_TARGET" -eq 0 ] && [ -z "$EFI_DIR" ]; then
    if [ ! -d /sys/firmware/efi ] || [ -n "$BLOCK_DEV" ]; then
        IS_BIOS=1
    fi
fi

if [ "$IS_BIOS" -eq 1 ]; then
    BIOS_CLEAN_ARGS=()
    for _oa in "${OTHER_ARGS[@]}"; do
        case "$_oa" in
            --no-nvram|--removable) ;;
            *) BIOS_CLEAN_ARGS+=("$_oa") ;;
        esac
    done
    if "$REAL_GRUB_INSTALL" --target=i386-pc --recheck --force "${BIOS_CLEAN_ARGS[@]}"; then
        exit 0
    fi
    if [ -n "$BLOCK_DEV" ] && command -v lsblk >/dev/null 2>&1; then
        PKNAME="$(lsblk -ndo pkname "$BLOCK_DEV" 2>/dev/null || true)"
        if [ -n "$PKNAME" ] && [ -b "/dev/$PKNAME" ] && [ "/dev/$PKNAME" != "$BLOCK_DEV" ]; then
            echo "[ankora-grub-install] UYARI: $BLOCK_DEV uzerinde basarisiz, ust disk /dev/$PKNAME ile deneniyor..." >&2
            RETRY_ARGS=()
            for _oa in "${BIOS_CLEAN_ARGS[@]}"; do
                if [ "$_oa" = "$BLOCK_DEV" ]; then
                    RETRY_ARGS+=("/dev/$PKNAME")
                else
                    RETRY_ARGS+=("$_oa")
                fi
            done
            "$REAL_GRUB_INSTALL" --target=i386-pc --recheck --force "${RETRY_ARGS[@]}"
            exit $?
        fi
    fi
    exit 1
fi

# UEFI modu
if [ -z "$EFI_TARGET" ]; then
    if [ -f /sys/firmware/efi/fw_platform_size ] && [ "$(tr -d '[:space:]' < /sys/firmware/efi/fw_platform_size 2>/dev/null || true)" = "32" ]; then
        EFI_TARGET="i386-efi"
    else
        EFI_TARGET="x86_64-efi"
    fi
fi
[ -n "$EFI_DIR" ] || EFI_DIR="/boot/efi"
[ -n "$BOOT_ID" ] || BOOT_ID="Ankora"
BOOT_ID="${BOOT_ID// /-}"
mkdir -p "$EFI_DIR"

if "$REAL_GRUB_INSTALL" --target="$EFI_TARGET" --efi-directory="$EFI_DIR" --bootloader-id="$BOOT_ID" --recheck --force; then
    "$REAL_GRUB_INSTALL" --target="$EFI_TARGET" --efi-directory="$EFI_DIR" --removable --no-nvram --force >/dev/null 2>&1 || true
    exit 0
fi

echo "[ankora-grub-install] UYARI: NVRAM kaydi basarisiz oldu, --no-nvram ve --removable ile tekrar deneniyor..." >&2
"$REAL_GRUB_INSTALL" --target="$EFI_TARGET" --efi-directory="$EFI_DIR" --bootloader-id="$BOOT_ID" --no-nvram --recheck --force || true
"$REAL_GRUB_INSTALL" --target="$EFI_TARGET" --efi-directory="$EFI_DIR" --removable --no-nvram --recheck --force || true

for _cand in \
    "$EFI_DIR/EFI/BOOT/BOOTX64.EFI" \
    "$EFI_DIR/EFI/boot/bootx64.efi" \
    "$EFI_DIR/EFI/BOOT/BOOTIA32.EFI" \
    "$EFI_DIR/EFI/boot/bootia32.efi" \
    "$EFI_DIR/EFI/$BOOT_ID/grubx64.efi" \
    "$EFI_DIR/EFI/$BOOT_ID/grubia32.efi"; do
    if [ -s "$_cand" ]; then
        echo "[ankora-grub-install] OK: EFI onyukleyici kuruldu ($_cand)"
        exit 0
    fi
done

echo "[ankora-grub-install] HATA: UEFI grub-install hicbir EFI dosyasi uretemedi." >&2
exit 1
