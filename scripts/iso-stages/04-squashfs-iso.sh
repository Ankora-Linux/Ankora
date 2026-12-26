#!/bin/bash
# ==============================================================================
# ISO Stage 04: SquashFS (zstd), GRUB BIOS/UEFI, Hibrit Xorriso ISO & SHA-256
# (scripts/build-iso.sh tarafından source edilir)
# ==============================================================================

# 8. SquashFS Sıkıştırılmış Kök Dosya Sisteminin Üretilmesi
echo "[5/8] SquashFS kök dosya sistemi sıkıştırılıyor (filesystem.squashfs)..."
# Çekirdek ve initrd dosyalarını çıkar (sürüm eşleşmeli: vmlinuz-X <-> initrd.img-X).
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

# Eşleşme doğrulaması: vmlinuz-X <-> initrd.img-X olmalı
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
echo "[DOĞRULAMA] initrd içindeki live-boot modülleri kontrol ediliyor..."
if command -v lsinitramfs >/dev/null 2>&1; then
    INITRD_LIST=$(lsinitramfs "$IMAGE_DIR/live/initrd" 2>/dev/null || true)
elif command -v cpio >/dev/null 2>&1; then
    INITRD_LIST=$(zstdcat "$IMAGE_DIR/live/initrd" 2>/dev/null | cpio -t 2>/dev/null \
        || zcat "$IMAGE_DIR/live/initrd" 2>/dev/null | cpio -t 2>/dev/null || true)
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

# ISO manifest'i: kök dosya sisteminin imaj künyesi (merkezi VERSION -> base-files).
echo "[MANIFEST] Sistem künyesi yazılıyor..."
if [ -z "${AYAZ_VERSION:-}" ]; then
    if [ -f "$ROOT_DIR/VERSION" ]; then
        AYAZ_VERSION=$(tr -d '[:space:]\r' < "$ROOT_DIR/VERSION")
    elif [ -f "$ROOT_DIR/src-tauri/tauri.conf.json" ]; then
        AYAZ_VERSION=$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' "$ROOT_DIR/src-tauri/tauri.conf.json" | head -n 1)
    fi
fi
if [ -z "${AYAZ_VERSION:-}" ]; then
    echo "[HATA] Merkezi sürüm okunamadı (VERSION)." >&2
    exit 1
fi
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
mkdir -p "$CHROOT_DIR/usr/share/ayaz" "$CHROOT_DIR/etc/ankora" "$CHROOT_DIR/usr/local/sbin" "$CHROOT_DIR/etc/apt/apt.conf.d"

# Tek merkezden base-files üretimi (/etc/ankora/base-files, /etc/os-release, /usr/lib/os-release, /etc/issue, /etc/lsb-release)
if [ -f "$ROOT_DIR/scripts/ankora-base-files.sh" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ankora-base-files.sh" "$CHROOT_DIR/usr/local/sbin/ankora-sync-base-files"
    sed -i 's/\r$//' "$CHROOT_DIR/usr/local/sbin/ankora-sync-base-files" 2>/dev/null || true
    sh "$ROOT_DIR/scripts/ankora-base-files.sh" --root "$CHROOT_DIR" --version "${AYAZ_VERSION}" --sync-calamares
else
    printf '%s\n' "${AYAZ_VERSION}" > "$CHROOT_DIR/etc/ankora/version"
fi
cat << 'APT_BASEFILES' > "$CHROOT_DIR/etc/apt/apt.conf.d/99-ankora-base-files"
DPkg::Post-Invoke { "if [ -x /usr/local/sbin/ankora-sync-base-files ]; then /usr/local/sbin/ankora-sync-base-files --quiet || true; fi"; };
APT_BASEFILES
chmod 0644 "$CHROOT_DIR/etc/apt/apt.conf.d/99-ankora-base-files"

# desktop-base varsayılan duvar kağıtları/simgeleri Ankora ile değiştirilir (Devuan arka planı/logosu sızmasın)
if [ -d "$CHROOT_DIR/usr/share/desktop-base" ] && [ -f "$CHROOT_DIR/usr/share/backgrounds/ankora/wallpaper-mountain.jpg" ]; then
    mkdir -p "$CHROOT_DIR/usr/share/images/desktop-base"
    ln -sf /usr/share/backgrounds/ankora/wallpaper-mountain.jpg "$CHROOT_DIR/usr/share/images/desktop-base/default" 2>/dev/null || true
    ln -sf /usr/share/backgrounds/ankora/wallpaper-mountain.jpg "$CHROOT_DIR/usr/share/images/desktop-base/desktop-background" 2>/dev/null || true
    ln -sf /usr/share/backgrounds/ankora/wallpaper-mountain.jpg "$CHROOT_DIR/usr/share/images/desktop-base/login-background.svg" 2>/dev/null || true
    for _db_login in "$CHROOT_DIR/usr/share/desktop-base/"*/login/background* \
                     "$CHROOT_DIR/usr/share/desktop-base/active-theme/login/background"*; do
        [ -e "$_db_login" ] || [ -L "$_db_login" ] || continue
        ln -sf /usr/share/backgrounds/ankora/wallpaper-mountain.jpg "$_db_login" 2>/dev/null || true
    done
    if [ -f "$CHROOT_DIR/usr/share/pixmaps/ankora.png" ]; then
        for _db_logo in "$CHROOT_DIR/usr/share/desktop-base/"*/login/*logo* \
                        "$CHROOT_DIR/usr/share/desktop-base/active-theme/login/"*logo*; do
            [ -e "$_db_logo" ] || [ -L "$_db_logo" ] || continue
            ln -sf /usr/share/pixmaps/ankora.png "$_db_logo" 2>/dev/null || true
        done
    fi
    for _alt_bg in desktop-login-background desktop-background; do
        if [ -L "$CHROOT_DIR/etc/alternatives/${_alt_bg}" ]; then
            ln -sf /usr/share/backgrounds/ankora/wallpaper-mountain.jpg "$CHROOT_DIR/etc/alternatives/${_alt_bg}" 2>/dev/null || true
        fi
    done
    unset _db_login _db_logo _alt_bg
fi

cat > "$CHROOT_DIR/usr/share/ayaz/manifest.json" <<MANIFEST_JSON
{
  "product": "Ankora Linux (Ayaz DE)",
  "version": "${AYAZ_VERSION}",
  "codename": "Spark",
  "build_date": "${BUILD_DATE}",
  "git_revision": "${GIT_REV}",
  "architecture": "amd64",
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
rm -f "$CHROOT_DIR/etc/apt/apt.conf.d/02-build-forceipv4"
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

# Hızlı canlı açılış ve 2 GiB altı çoklu-DE boyutu için zstd (seviye 19, 256 KiB blok):
# XZ 1 MiB bloklara göre 4-6x daha hızlı açma ve 4x daha düşük okuma büyütmesi.
# Not: boot DAHİL tutulur — kurucu squashfs'i /target'a açıp GRUB'u kurar.
# KRİTİK: 'dizin/*' kalıbı kullanılır: içerik atılır, boş dizin kalır.
mksquashfs "$CHROOT_DIR" "$IMAGE_DIR/live/filesystem.squashfs" -comp zstd -Xcompression-level 19 -b 262144 -noappend \
    -e 'tmp/*' 'run/*' 'mnt/*' 'media/*' 'var/tmp/*' 'var/cache/apt/archives/*' 'var/lib/apt/lists/*' 2>/dev/null || \
mksquashfs "$CHROOT_DIR" "$IMAGE_DIR/live/filesystem.squashfs" -comp zstd -b 262144 -noappend \
    -e 'tmp/*' 'run/*' 'mnt/*' 'media/*' 'var/tmp/*' 'var/cache/apt/archives/*' 'var/lib/apt/lists/*'

# 9. Önyükleyici (Bootloader: GRUB BIOS El Torito + GRUB EFI) Yapılandırması
echo "[6/8] EFI ve BIOS hibrit önyükleyicileri hazırlanıyor..."
mkdir -p "$IMAGE_DIR/.disk" "$IMAGE_DIR/boot/grub"
printf 'Ankora Linux %s (Spark)\n' "${AYAZ_VERSION}" > "$IMAGE_DIR/.disk/ankora-live"

# Not: grub-mkimage -c betiği GRUB kurtarma (rescue) ayrıştırıcısında çalışır;
# bu aşamada if/[ /then/fi desteklenmez. Yalnız yalın komutlar kullanılır.
cat << 'EOF' > "$IMAGE_DIR/boot/grub/early-bios.cfg"
search --no-floppy --file --set=root /.disk/ankora-live
set prefix=($root)/boot/grub
configfile ($root)/boot/grub/grub.cfg
EOF

if command -v grub-mkimage &>/dev/null; then
    echo "[BIOS] grub-mkimage ile i386-pc El Torito imajı üretiliyor..."
    grub-mkimage \
        -O i386-pc-eltorito \
        -o "$IMAGE_DIR/boot/grub/i386-pc-eltorito.img" \
        -p /boot/grub \
        -c "$IMAGE_DIR/boot/grub/early-bios.cfg" \
        biosdisk part_msdos part_gpt fat ext2 iso9660 normal configfile linux linux16 search search_label search_fs_uuid search_fs_file loopback echo reboot halt test true font gettext all_video gfxterm gfxmenu png jpeg || {
        echo "[HATA] grub-mkimage i386-pc-eltorito.img oluşturamadı!" >&2
        exit 1
    }
else
    echo "[HATA] grub-mkimage bulunamadı (grub-pc-bin gerekli)!" >&2
    exit 1
fi

# GRUB (UEFI + BIOS ortak menü) — Ankora temalı modern menü (tam Türkçe, UTF-8).
cat << 'EOF' > "$IMAGE_DIR/boot/grub/grub.cfg"
set default="0"
set timeout="3"
set timeout_style="menu"

insmod all_video
insmod font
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
insmod true
insmod search
insmod search_label
insmod search_fs_file
insmod iso9660
insmod gettext

if [ ! -e "/live/vmlinuz" ]; then
    search --no-floppy --set=root --file /.disk/ankora-live
fi
if [ ! -e "/live/vmlinuz" ]; then
    search --no-floppy --set=root --file /live/vmlinuz
fi

set have_font="0"
if loadfont "$prefix/fonts/unicode.pf2"; then
    set have_font="1"
elif loadfont "($root)/boot/grub/fonts/unicode.pf2"; then
    set have_font="1"
elif loadfont unicode; then
    set have_font="1"
fi

set gfxmode="auto,1024x768,800x600"
set gfxpayload="keep"

set color_normal="light-gray/black"
set color_highlight="white/blue"
set menu_color_normal="light-gray/black"
set menu_color_highlight="white/blue"

if [ "$have_font" = "1" ]; then
    terminal_output gfxterm
    if [ -e "$prefix/themes/ankora/theme.txt" ]; then
        set theme="$prefix/themes/ankora/theme.txt"
    elif [ -e "($root)/boot/grub/themes/ankora/theme.txt" ]; then
        set theme="($root)/boot/grub/themes/ankora/theme.txt"
    fi
    export theme
fi

set findiso_opt=""
if [ -n "$iso_path" ]; then
    set findiso_opt="findiso=$iso_path"
fi

menuentry "Ankora Linux 5.2 (Spark) - Canlı Masaüstü" {
    linux /live/vmlinuz boot=live live-media-path=/live union=overlay overlay-size=75% components live-config.nox11autologin username=ankora hostname=ankora-live locales=tr_TR.UTF-8 keyboard-layouts=tr timezone=Europe/Istanbul utc=yes noeject noswap $findiso_opt transparent_hugepage=madvise splash quiet loglevel=3
    initrd /live/initrd
}

menuentry "Ankora Linux 5.2 (Spark) - Live Desktop (English)" {
    linux /live/vmlinuz boot=live live-media-path=/live union=overlay overlay-size=75% components live-config.nox11autologin username=ankora hostname=ankora-live locales=en_US.UTF-8 keyboard-layouts=us timezone=UTC utc=yes noeject noswap $findiso_opt transparent_hugepage=madvise splash quiet loglevel=3
    initrd /live/initrd
}

menuentry "Ankora Linux 5.2 (Spark) - Canlı Masaüstü (RAM'den Açılış / Ventoy)" {
    linux /live/vmlinuz boot=live live-media-path=/live union=overlay overlay-size=75% components live-config.nox11autologin username=ankora hostname=ankora-live locales=tr_TR.UTF-8 keyboard-layouts=tr timezone=Europe/Istanbul utc=yes noeject noswap toram $findiso_opt transparent_hugepage=madvise splash quiet loglevel=3
    initrd /live/initrd
}

menuentry "Ankora Linux 5.2 (Spark) - Güvenli Mod (Failsafe)" {
    set gfxpayload="text"
    linux /live/vmlinuz boot=live live-media-path=/live union=overlay components username=ankora hostname=ankora-live locales=tr_TR.UTF-8 keyboard-layouts=tr timezone=Europe/Istanbul noeject noswap $findiso_opt nomodeset noapic noacpi
    initrd /live/initrd
}

menuentry "Ankora Linux 5.2 (Spark) - Donanım Teşhisi (Ayrıntılı Günlük)" {
    set gfxpayload="text"
    linux /live/vmlinuz boot=live live-media-path=/live union=overlay components username=ankora hostname=ankora-live locales=tr_TR.UTF-8 keyboard-layouts=tr timezone=Europe/Istanbul utc=yes noeject noswap $findiso_opt verbose loglevel=7
    initrd /live/initrd
}

menuentry "Yeniden Başlat" {
    reboot
}

menuentry "Kapat" {
    halt
}
EOF

# Menü başlıkları sürümden türetilir
sed -i -E "s/Ankora Linux [0-9]+\.[0-9]+/Ankora Linux ${AYAZ_VERSION}/g" "$IMAGE_DIR/boot/grub/grub.cfg"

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

# GRUB teması + arka plan PNG + yazı tipi ISO içine konur (sürüm damgalı tema + chroot/host font yedeği).
mkdir -p "$IMAGE_DIR/boot/grub/themes/ankora" "$IMAGE_DIR/boot/grub/fonts"
cp -f "$THEME_TXT" "$IMAGE_DIR/boot/grub/themes/ankora/theme.txt"
if [ -f "$ROOT_DIR/scripts/grub-theme-ankora/bg.png.b64" ]; then
    base64 -d "$ROOT_DIR/scripts/grub-theme-ankora/bg.png.b64" > "$IMAGE_DIR/boot/grub/themes/ankora/bg.png"
elif [ -f "$ROOT_DIR/scripts/grub-theme-ankora/bg.png" ]; then
    cp -f "$ROOT_DIR/scripts/grub-theme-ankora/bg.png" "$IMAGE_DIR/boot/grub/themes/ankora/bg.png"
fi
sed -i -E "s/Ankora Linux [0-9]+(\.[0-9]+)+/Ankora Linux ${AYAZ_VERSION}/g" "$IMAGE_DIR/boot/grub/themes/ankora/theme.txt"
for _pf2 in "$CHROOT_DIR/usr/share/grub/unicode.pf2" "$CHROOT_DIR/usr/share/grub/fonts/unicode.pf2" /usr/share/grub/unicode.pf2 /usr/share/grub/fonts/unicode.pf2; do
    if [ -f "$_pf2" ]; then
        cp -f "$_pf2" "$IMAGE_DIR/boot/grub/fonts/unicode.pf2" || true
        break
    fi
done
unset _pf2

# EFI Önyükleyici ve efi.img Üretimi (UEFI Secure Boot shim-signed + standalone yedek)
mkdir -p "$IMAGE_DIR/EFI/BOOT"

SHIM_EFI=""
GRUB_SIGNED_EFI=""
MM_EFI=""
for _cand in \
    "$CHROOT_DIR/usr/lib/shim/shimx64.efi.signed" \
    "$CHROOT_DIR/usr/lib/shim/shimx64.efi.signed.latest" \
    /usr/lib/shim/shimx64.efi.signed; do
    if [ -s "$_cand" ]; then SHIM_EFI="$_cand"; break; fi
done
for _cand in \
    "$CHROOT_DIR/usr/lib/grub/x86_64-efi-signed/grubx64.efi.signed" \
    /usr/lib/grub/x86_64-efi-signed/grubx64.efi.signed; do
    if [ -s "$_cand" ]; then GRUB_SIGNED_EFI="$_cand"; break; fi
done
for _cand in \
    "$CHROOT_DIR/usr/lib/shim/mmx64.efi" \
    /usr/lib/shim/mmx64.efi; do
    if [ -s "$_cand" ]; then MM_EFI="$_cand"; break; fi
done
unset _cand

SECURE_BOOT_ACTIVE=0
if [ -n "$SHIM_EFI" ] && [ -n "$GRUB_SIGNED_EFI" ]; then
    echo "[EFI] UEFI Secure Boot (shim-signed + grubx64.efi.signed) paketleniyor..."
    cp -f "$SHIM_EFI" "$IMAGE_DIR/EFI/BOOT/BOOTX64.EFI"
    cp -f "$GRUB_SIGNED_EFI" "$IMAGE_DIR/EFI/BOOT/grubx64.efi"
    if [ -n "$MM_EFI" ]; then
        cp -f "$MM_EFI" "$IMAGE_DIR/EFI/BOOT/mmx64.efi"
    fi
    mkdir -p "$IMAGE_DIR/EFI/debian" "$IMAGE_DIR/EFI/devuan"
    cat << 'SB_GRUB_CFG' > "$IMAGE_DIR/EFI/BOOT/grub.cfg"
search --no-floppy --file --set=root /.disk/ankora-live
set prefix=($root)/boot/grub
configfile ($root)/boot/grub/grub.cfg
SB_GRUB_CFG
    cp -f "$IMAGE_DIR/EFI/BOOT/grub.cfg" "$IMAGE_DIR/EFI/debian/grub.cfg"
    cp -f "$IMAGE_DIR/EFI/BOOT/grub.cfg" "$IMAGE_DIR/EFI/devuan/grub.cfg"
    SECURE_BOOT_ACTIVE=1
elif command -v grub-mkstandalone &>/dev/null; then
    echo "[EFI] grub-mkstandalone ile BOOTX64.EFI üretiliyor..."
    EFI_MEMDISK_ARGS=(
        "boot/grub/grub.cfg=$IMAGE_DIR/boot/grub/grub.cfg"
        "boot/grub/themes/ankora/theme.txt=$IMAGE_DIR/boot/grub/themes/ankora/theme.txt"
    )
    if [ -f "$IMAGE_DIR/boot/grub/themes/ankora/bg.png" ]; then
        EFI_MEMDISK_ARGS+=("boot/grub/themes/ankora/bg.png=$IMAGE_DIR/boot/grub/themes/ankora/bg.png")
    fi
    EFI_FONTS="unicode"
    if [ -f "$IMAGE_DIR/boot/grub/fonts/unicode.pf2" ]; then
        EFI_MEMDISK_ARGS+=("boot/grub/fonts/unicode.pf2=$IMAGE_DIR/boot/grub/fonts/unicode.pf2")
        EFI_FONTS=""
    fi
    grub-mkstandalone \
        --format=x86_64-efi \
        --output="$IMAGE_DIR/EFI/BOOT/BOOTX64.EFI" \
        --locales="" \
        --fonts="$EFI_FONTS" \
        --modules="part_gpt part_msdos fat ext2 iso9660 normal configfile linux test true font echo reboot halt search search_label search_fs_uuid search_fs_file loopback gettext efi_gop efi_uga all_video gfxterm gfxmenu png jpeg" \
        "${EFI_MEMDISK_ARGS[@]}" || {
        echo "[HATA] grub-mkstandalone BOOTX64.EFI oluşturamadı!" >&2
        exit 1
    }
    unset EFI_MEMDISK_ARGS EFI_FONTS
fi

if [ -f "$IMAGE_DIR/EFI/BOOT/BOOTX64.EFI" ]; then
    echo "[EFI] efi.img FAT disk imajı hazırlanıyor..."
    EFI_BYTES=$(du -sb "$IMAGE_DIR/EFI" 2>/dev/null | awk '{print $1}' || stat -c%s "$IMAGE_DIR/EFI/BOOT/BOOTX64.EFI" 2>/dev/null || echo 8388608)
    EFI_IMG_MB=$(( (EFI_BYTES / 1048576) + 8 ))
    [ "$EFI_IMG_MB" -lt 16 ] && EFI_IMG_MB=16
    dd if=/dev/zero of="$IMAGE_DIR/boot/grub/efi.img" bs=1M count="$EFI_IMG_MB" || { echo "[HATA] efi.img oluşturulamadı!" >&2; exit 1; }
    mkfs.vfat "$IMAGE_DIR/boot/grub/efi.img" || { echo "[HATA] efi.img dosya sistemi biçimlendirilemedi!" >&2; exit 1; }
    if command -v mmd &>/dev/null && command -v mcopy &>/dev/null; then
        mmd -i "$IMAGE_DIR/boot/grub/efi.img" ::/EFI ::/EFI/BOOT || true
        mcopy -i "$IMAGE_DIR/boot/grub/efi.img" "$IMAGE_DIR/EFI/BOOT/BOOTX64.EFI" ::/EFI/BOOT/BOOTX64.EFI || {
            echo "[HATA] BOOTX64.EFI efi.img içine kopyalanamadı!" >&2
            exit 1
        }
        if [ "$SECURE_BOOT_ACTIVE" = "1" ]; then
            mcopy -i "$IMAGE_DIR/boot/grub/efi.img" "$IMAGE_DIR/EFI/BOOT/grubx64.efi" ::/EFI/BOOT/grubx64.efi || true
            [ -f "$IMAGE_DIR/EFI/BOOT/mmx64.efi" ] && mcopy -i "$IMAGE_DIR/boot/grub/efi.img" "$IMAGE_DIR/EFI/BOOT/mmx64.efi" ::/EFI/BOOT/mmx64.efi || true
            [ -f "$IMAGE_DIR/EFI/BOOT/grub.cfg" ] && mcopy -i "$IMAGE_DIR/boot/grub/efi.img" "$IMAGE_DIR/EFI/BOOT/grub.cfg" ::/EFI/BOOT/grub.cfg || true
            mmd -i "$IMAGE_DIR/boot/grub/efi.img" ::/EFI/debian ::/EFI/devuan || true
            [ -f "$IMAGE_DIR/EFI/debian/grub.cfg" ] && mcopy -i "$IMAGE_DIR/boot/grub/efi.img" "$IMAGE_DIR/EFI/debian/grub.cfg" ::/EFI/debian/grub.cfg || true
            [ -f "$IMAGE_DIR/EFI/devuan/grub.cfg" ] && mcopy -i "$IMAGE_DIR/boot/grub/efi.img" "$IMAGE_DIR/EFI/devuan/grub.cfg" ::/EFI/devuan/grub.cfg || true
            echo "[OK] efi.img UEFI Secure Boot (shim + grubx64.efi) ile paketlendi."
        fi
    else
        echo "[HATA] mtools (mmd/mcopy) kullanılamıyor: efi.img boş kalır, UEFI USB boot ölü doğar." >&2
        echo "       Kurulum: sudo apt-get install mtools ; derleme durduruldu." >&2
        exit 1
    fi
fi

# 10. ISO Önyükleme Manifest'i: boot zinciri künyesi + paket envanteri.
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
add_manifest_hash "$IMAGE_DIR/EFI/BOOT/BOOTX64.EFI" "/EFI/BOOT/BOOTX64.EFI"
add_manifest_hash "$IMAGE_DIR/boot/grub/efi.img" "/boot/grub/efi.img"
add_manifest_hash "$IMAGE_DIR/live/filesystem.squashfs" "/live/filesystem.squashfs"

{
    echo ""
    echo "[packages]"
} >> "$IMAGE_DIR/ayaz-manifest.txt"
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

if ! "${XORRISO_CMD[@]}" 2>&1 | tee "$WORK_DIR/xorriso-build.log" >/dev/null; then
    echo "[HATA] Hibrit xorriso derlemesi başarısız oldu. Log: $WORK_DIR/xorriso-build.log"
    echo "       Sessiz 'standart mod' fallback kaldırıldı: hibritleşmemiş ISO USB diskinden"
    echo "       BIOS olarak başlatılamaz; dağıtıma uygun olmadığından derleme durduruldu."
    exit 1
fi

# Hibrit doğrulama: BIOS (isohdpfx MBR) ve UEFI (GPT bas-dat) bayrağı ISO içinde var mı?
if [ -f "$ROOT_DIR/dist/$ISO_NAME" ]; then
    if ! cmp -s <(head -c 432 "$ISOHDPFX") <(head -c 432 "$ROOT_DIR/dist/$ISO_NAME"); then
        echo "[HATA] Üretilen ISO'nun MBR'si isohdpfx bootloader kodunu içermiyor; USB'den BIOS boot çalışmaz."
        exit 1
    fi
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

# 12. Bitiş ve Doğrulama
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
