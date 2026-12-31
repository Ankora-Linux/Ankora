#!/bin/bash
# ==============================================================================
# ISO Stage 03: Ayaz DE, Temalar, İkonlar, Calamares, Xfce/KDE/LightDM Profilleri
# (scripts/build-iso.sh tarafından source edilir)
# ==============================================================================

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
    chroot "$CHROOT_DIR" env ANKORA_ISO_BUILD=1 bash -c "dpkg -i /tmp/ayaz.deb || apt-get install -f -y; rm -f /tmp/ayaz.deb"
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
if [ -d "$ROOT_DIR/scripts/ankora-openbox" ]; then
    mkdir -p "$CHROOT_DIR/usr/share/themes"
    for _ob_theme in Ankora-Dark Ankora-Light; do
        if [ -d "$ROOT_DIR/scripts/ankora-openbox/${_ob_theme}/openbox-3" ]; then
            mkdir -p "$CHROOT_DIR/usr/share/themes/${_ob_theme}/openbox-3"
            cp -rf "$ROOT_DIR/scripts/ankora-openbox/${_ob_theme}/openbox-3/"* \
                "$CHROOT_DIR/usr/share/themes/${_ob_theme}/openbox-3/" 2>/dev/null || true
            chmod -R a+rX "$CHROOT_DIR/usr/share/themes/${_ob_theme}" 2>/dev/null || true
        fi
    done
    unset _ob_theme
fi
# Ankora önyükleyici ve açılış temaları (canlı sistem + kurulum hedefi için
# /usr/share/ayaz altında; ayrıca Calamares bootloader aşaması grubcfg'den
# hemen sonra çalıştığı için /boot/grub/themes/ankora ve /etc/default/grub
# chroot içine önceden yerleştirilir).
mkdir -p "$CHROOT_DIR/usr/share/ayaz/grub-theme-ankora" "$CHROOT_DIR/usr/share/ayaz/plymouth-theme-ankora" \
    "$CHROOT_DIR/boot/grub/themes/ankora" "$CHROOT_DIR/boot/grub/fonts"
cp "$ROOT_DIR/scripts/grub-theme-ankora/theme.txt" "$CHROOT_DIR/usr/share/ayaz/grub-theme-ankora/theme.txt" || true
cp "$ROOT_DIR/scripts/grub-theme-ankora/theme.txt" "$CHROOT_DIR/boot/grub/themes/ankora/theme.txt" || true
if [ -f "$ROOT_DIR/scripts/grub-theme-ankora/bg.png.b64" ]; then
    base64 -d "$ROOT_DIR/scripts/grub-theme-ankora/bg.png.b64" > "$CHROOT_DIR/usr/share/ayaz/grub-theme-ankora/bg.png" 2>/dev/null || true
    cp -f "$CHROOT_DIR/usr/share/ayaz/grub-theme-ankora/bg.png" "$CHROOT_DIR/boot/grub/themes/ankora/bg.png" 2>/dev/null || true
elif [ -f "$ROOT_DIR/scripts/grub-theme-ankora/bg.png" ]; then
    cp -f "$ROOT_DIR/scripts/grub-theme-ankora/bg.png" "$CHROOT_DIR/usr/share/ayaz/grub-theme-ankora/bg.png" || true
    cp -f "$ROOT_DIR/scripts/grub-theme-ankora/bg.png" "$CHROOT_DIR/boot/grub/themes/ankora/bg.png" || true
fi
sed -i -E "s/Ankora Linux [0-9]+(\.[0-9]+)+/Ankora Linux ${AYAZ_VERSION}/g" \
    "$CHROOT_DIR/usr/share/ayaz/grub-theme-ankora/theme.txt" \
    "$CHROOT_DIR/boot/grub/themes/ankora/theme.txt" 2>/dev/null || true
for _gfont in "$CHROOT_DIR/usr/share/grub/unicode.pf2" "$CHROOT_DIR/usr/share/grub/fonts/unicode.pf2" /usr/share/grub/unicode.pf2 /usr/share/grub/fonts/unicode.pf2; do
    if [ -f "$_gfont" ]; then
        cp -f "$_gfont" "$CHROOT_DIR/boot/grub/fonts/unicode.pf2" || true
        break
    fi
done
unset _gfont
cp "$ROOT_DIR/scripts/ankora-grub-default" "$CHROOT_DIR/usr/share/ayaz/ankora-grub-default" || true
cp "$ROOT_DIR/scripts/ankora-grub-default" "$CHROOT_DIR/etc/default/grub" || true
chmod 0644 "$CHROOT_DIR/boot/grub/themes/ankora/theme.txt" "$CHROOT_DIR/etc/default/grub" 2>/dev/null || true
cp "$ROOT_DIR/scripts/plymouth-theme-ankora/ankora.plymouth" "$CHROOT_DIR/usr/share/ayaz/plymouth-theme-ankora/ankora.plymouth" || true
cp "$ROOT_DIR/scripts/plymouth-theme-ankora/ankora.script" "$CHROOT_DIR/usr/share/ayaz/plymouth-theme-ankora/ankora.script" || true
cp "$ROOT_DIR/assets/logo.png" "$CHROOT_DIR/usr/share/ayaz/plymouth-theme-ankora/logo.png" 2>/dev/null || true
# Canlı sistemin kendi açılış teması da Ankora olur (plymouth varsa).
mkdir -p "$CHROOT_DIR/usr/share/plymouth/themes/ankora"
cp "$ROOT_DIR/scripts/plymouth-theme-ankora/ankora.plymouth" "$CHROOT_DIR/usr/share/plymouth/themes/ankora/ankora.plymouth" || true
cp "$ROOT_DIR/scripts/plymouth-theme-ankora/ankora.script" "$CHROOT_DIR/usr/share/plymouth/themes/ankora/ankora.script" || true
sed -i -E "s|Ankora Linux [0-9]+(\.[0-9]+)+[[:space:]]*\|[[:space:]]*[A-Za-z0-9_-]+|Ankora Linux ${AYAZ_VERSION}  |  Spark|g" \
    "$CHROOT_DIR/usr/share/ayaz/plymouth-theme-ankora/ankora.script" \
    "$CHROOT_DIR/usr/share/plymouth/themes/ankora/ankora.script" 2>/dev/null || true
cp "$ROOT_DIR/assets/logo.png" "$CHROOT_DIR/usr/share/plymouth/themes/ankora/logo.png" 2>/dev/null || true
# Monokrom beyaz logo ve wordmark PNG varlıklarını .b64 kaynaklarından çöz (siyah-beyaz Plymouth)
for _ply_asset in logo-white.png wordmark.png; do
    _ply_b64="$ROOT_DIR/scripts/plymouth-theme-ankora/${_ply_asset}.b64"
    _ply_raw="$ROOT_DIR/scripts/plymouth-theme-ankora/${_ply_asset}"
    _ply_dst1="$CHROOT_DIR/usr/share/ayaz/plymouth-theme-ankora/${_ply_asset}"
    _ply_dst2="$CHROOT_DIR/usr/share/plymouth/themes/ankora/${_ply_asset}"
    if [ -f "$_ply_b64" ]; then
        if base64 -d "$_ply_b64" > "$_ply_dst1" && [ -s "$_ply_dst1" ]; then
            chmod 0644 "$_ply_dst1"
            cp -f "$_ply_dst1" "$_ply_dst2"
            chmod 0644 "$_ply_dst2"
        else
            rm -f "$_ply_dst1" "$_ply_dst2"
            echo "[HATA] Plymouth varlığı çözümlenemedi: $_ply_b64" >&2
            exit 1
        fi
    elif [ -f "$_ply_raw" ]; then
        install -m 0644 "$_ply_raw" "$_ply_dst1"
        install -m 0644 "$_ply_raw" "$_ply_dst2"
    fi
done
unset _ply_asset _ply_b64 _ply_raw _ply_dst1 _ply_dst2
if chroot "$CHROOT_DIR" plymouth-set-default-theme -R ankora 2>"$WORK_DIR/plymouth-theme.log"; then
    echo "[OK] Plymouth teması: ankora"
else
    echo "[UYARI] plymouth-set-default-theme başarısız, ayrıntı: $WORK_DIR/plymouth-theme.log" >&2
    chroot "$CHROOT_DIR" plymouth-set-default-theme ankora 2>/dev/null || true
    chroot "$CHROOT_DIR" update-initramfs -u -k all 2>/dev/null || true
fi

# Calamares grafik kurucu yapılandırması ve canlı masaüstü/menü kısayolu
if [ -d "$ROOT_DIR/scripts/calamares" ]; then
    echo "[BİLGİ] Calamares kurucu yapılandırması (/etc/calamares) yerleştiriliyor..."
    mkdir -p "$CHROOT_DIR/etc/calamares/modules" "$CHROOT_DIR/etc/calamares/branding/ankora"
    cp -f "$ROOT_DIR/scripts/calamares/settings.conf" "$CHROOT_DIR/etc/calamares/settings.conf"
    cp -f "$ROOT_DIR/scripts/calamares/modules/"* "$CHROOT_DIR/etc/calamares/modules/" 2>/dev/null || true
    cp -f "$ROOT_DIR/scripts/calamares/branding/ankora/branding.desc" "$CHROOT_DIR/etc/calamares/branding/ankora/branding.desc"
    cp -f "$ROOT_DIR/scripts/calamares/branding/ankora/show.qml" "$CHROOT_DIR/etc/calamares/branding/ankora/show.qml"
    if [ -f "$ROOT_DIR/scripts/calamares/branding/ankora/stylesheet.qss" ]; then
        install -m 0644 "$ROOT_DIR/scripts/calamares/branding/ankora/stylesheet.qss" \
            "$CHROOT_DIR/etc/calamares/branding/ankora/stylesheet.qss"
    fi
    sed -i -E \
        -e "s|(version:[[:space:]]*\")[0-9]+(\.[0-9]+)+([[:space:]]*\(Debian\)\")|\1${AYAZ_VERSION}\3|g" \
        -e "s|(shortVersion:[[:space:]]*\")[0-9]+(\.[0-9]+)+(\")|\1${AYAZ_VERSION}\3|g" \
        -e "s|(versionedName:[[:space:]]*\"Ankora Linux )[0-9]+(\.[0-9]+)+([[:space:]]*\(Debian\)\")|\1${AYAZ_VERSION}\3|g" \
        -e "s|(shortVersionedName:[[:space:]]*\"Ankora )[0-9]+(\.[0-9]+)+(\")|\1${AYAZ_VERSION}\3|g" \
        "$CHROOT_DIR/etc/calamares/branding/ankora/branding.desc" 2>/dev/null || true
    if [ -s "$CHROOT_DIR/usr/share/plymouth/themes/ankora/logo-white.png" ]; then
        install -m 0644 "$CHROOT_DIR/usr/share/plymouth/themes/ankora/logo-white.png" \
            "$CHROOT_DIR/etc/calamares/branding/ankora/logo.png"
    else
        cp -f "$ROOT_DIR/assets/logo.png" "$CHROOT_DIR/etc/calamares/branding/ankora/logo.png" 2>/dev/null || true
    fi
    cp -f "$ROOT_DIR/assets/wallpaper-mountain.jpg" "$CHROOT_DIR/etc/calamares/branding/ankora/welcome.jpg" 2>/dev/null || true
    cp -f "$ROOT_DIR/assets/wallpaper-mountain.jpg" "$CHROOT_DIR/etc/calamares/branding/ankora/slide-1.jpg" 2>/dev/null || true
    cp -f "$ROOT_DIR/src/wallpaper-kobalt.jpg" "$CHROOT_DIR/etc/calamares/branding/ankora/slide-2.jpg" 2>/dev/null || true
    cp -f "$ROOT_DIR/src/wallpaper-kozmik.jpg" "$CHROOT_DIR/etc/calamares/branding/ankora/slide-3.jpg" 2>/dev/null || true
    cp -f "$ROOT_DIR/src/wallpaper-karli-safak.jpg" "$CHROOT_DIR/etc/calamares/branding/ankora/slide-4.jpg" 2>/dev/null || true
    cp -f "$ROOT_DIR/src/wallpaper-gece-yolu.jpg" "$CHROOT_DIR/etc/calamares/branding/ankora/slide-5.jpg" 2>/dev/null || true

    mkdir -p "$CHROOT_DIR/usr/local/sbin"
    if [ -f "$ROOT_DIR/scripts/calamares/ankora-calamares-postinstall.sh" ]; then
        install -m 0755 "$ROOT_DIR/scripts/calamares/ankora-calamares-postinstall.sh" \
            "$CHROOT_DIR/usr/local/bin/ankora-calamares-postinstall"
    fi
    if [ -f "$ROOT_DIR/scripts/calamares/ankora-calamares-browser.sh" ]; then
        install -m 0755 "$ROOT_DIR/scripts/calamares/ankora-calamares-browser.sh" \
            "$CHROOT_DIR/usr/local/bin/ankora-calamares-browser"
    fi
    if [ -f "$ROOT_DIR/scripts/calamares/ankora-calamares-apt-prep.sh" ]; then
        install -m 0755 "$ROOT_DIR/scripts/calamares/ankora-calamares-apt-prep.sh" \
            "$CHROOT_DIR/usr/local/bin/ankora-calamares-apt-prep"
    fi
    if [ -f "$ROOT_DIR/scripts/calamares/ankora-calamares-launch.sh" ]; then
        install -m 0755 "$ROOT_DIR/scripts/calamares/ankora-calamares-launch.sh" \
            "$CHROOT_DIR/usr/local/bin/ankora-calamares-launch"
    fi
    if [ -f "$ROOT_DIR/scripts/calamares/ankora-grub-install.sh" ]; then
        install -m 0755 "$ROOT_DIR/scripts/calamares/ankora-grub-install.sh" \
            "$CHROOT_DIR/usr/local/sbin/ankora-grub-install"
    fi
    if [ -f "$ROOT_DIR/scripts/calamares/ankora-grub-mkconfig.sh" ]; then
        install -m 0755 "$ROOT_DIR/scripts/calamares/ankora-grub-mkconfig.sh" \
            "$CHROOT_DIR/usr/local/sbin/ankora-grub-mkconfig"
    fi

    for _cal_req in \
        "$CHROOT_DIR/etc/calamares/branding/ankora/stylesheet.qss" \
        "$CHROOT_DIR/usr/share/plymouth/themes/ankora/logo-white.png" \
        "$CHROOT_DIR/usr/share/plymouth/themes/ankora/wordmark.png" \
        "$CHROOT_DIR/etc/calamares/modules/mount.conf" \
        "$CHROOT_DIR/etc/calamares/modules/packagechooser-browser.conf" \
        "$CHROOT_DIR/etc/calamares/modules/contextualprocess-browser.conf" \
        "$CHROOT_DIR/etc/calamares/modules/shellprocess-aptprep.conf" \
        "$CHROOT_DIR/usr/local/bin/ankora-calamares-apt-prep" \
        "$CHROOT_DIR/usr/local/bin/ankora-calamares-browser" \
        "$CHROOT_DIR/usr/local/bin/ankora-calamares-launch" \
        "$CHROOT_DIR/usr/local/sbin/ankora-grub-install" \
        "$CHROOT_DIR/usr/local/sbin/ankora-grub-mkconfig" \
        "$CHROOT_DIR/boot/grub/themes/ankora/theme.txt" \
        "$CHROOT_DIR/etc/default/grub"; do
        if [ ! -f "$_cal_req" ]; then
            echo "[HATA] Calamares önyükleyici doğrulaması başarısız; eksik dosya: $_cal_req" >&2
            exit 1
        fi
    done
    unset _cal_req

    if [ -f "$ROOT_DIR/scripts/calamares/ankora-install.desktop" ]; then
        mkdir -p "$CHROOT_DIR/usr/share/applications" "$CHROOT_DIR/home/ankora/Masaüstü" "$CHROOT_DIR/home/ankora/Desktop"
        install -m 0644 "$ROOT_DIR/scripts/calamares/ankora-install.desktop" \
            "$CHROOT_DIR/usr/share/applications/ankora-install.desktop"
        install -m 0755 "$ROOT_DIR/scripts/calamares/ankora-install.desktop" \
            "$CHROOT_DIR/home/ankora/Masaüstü/ankora-install.desktop"
        install -m 0755 "$ROOT_DIR/scripts/calamares/ankora-install.desktop" \
            "$CHROOT_DIR/home/ankora/Desktop/ankora-install.desktop"
        sed -i -E "s/Ankora Linux [0-9]+(\.[0-9]+)+/Ankora Linux ${AYAZ_VERSION}/g" \
            "$CHROOT_DIR/usr/share/applications/ankora-install.desktop" \
            "$CHROOT_DIR/home/ankora/Masaüstü/ankora-install.desktop" \
            "$CHROOT_DIR/home/ankora/Desktop/ankora-install.desktop" 2>/dev/null || true
        chown 1000:1000 "$CHROOT_DIR/home/ankora/Masaüstü/ankora-install.desktop" \
            "$CHROOT_DIR/home/ankora/Desktop/ankora-install.desktop" 2>/dev/null || true
    fi
    # Varsayılan calamares.desktop varsa çift menü girdisi oluşmasın
    if [ -f "$CHROOT_DIR/usr/share/applications/calamares.desktop" ]; then
        if grep -q '^NoDisplay=' "$CHROOT_DIR/usr/share/applications/calamares.desktop" 2>/dev/null; then
            sed -i 's|^NoDisplay=.*|NoDisplay=true|' "$CHROOT_DIR/usr/share/applications/calamares.desktop"
        else
            echo "NoDisplay=true" >> "$CHROOT_DIR/usr/share/applications/calamares.desktop"
        fi
    fi
    echo "[OK] Calamares yapılandırması ve 'Ankora Linux'u Kur' kısayolu eklendi."
fi

# Faz tahta dokunmatik sürücüsü (varsayılan): ETA yardımcısı + udev + Xorg.
cp "$ROOT_DIR/scripts/eta-touchdrv" "$CHROOT_DIR/usr/bin/eta-touchdrv" || true
chmod +x "$CHROOT_DIR/usr/bin/eta-touchdrv" || true
mkdir -p "$CHROOT_DIR/usr/share/applications" "$CHROOT_DIR/usr/share/ayaz"
cp "$ROOT_DIR/scripts/eta-touchdrv.desktop" "$CHROOT_DIR/usr/share/applications/eta-touchdrv.desktop" || true
cp "$ROOT_DIR/scripts/eta-touchdrv" "$CHROOT_DIR/usr/share/ayaz/eta-touchdrv" || true

# FairyWren-2617 tam ikon seti (FairyWren_Dark & FairyWren_Light)
if [ -f "$ROOT_DIR/third_party/fairywren/FairyWren-2617.tar.xz" ]; then
    mkdir -p "$CHROOT_DIR/usr/share/icons"
    tar -xJf "$ROOT_DIR/third_party/fairywren/FairyWren-2617.tar.xz" -C "$CHROOT_DIR/usr/share/icons"
    rm -f "$CHROOT_DIR/usr/share/icons/FairyWren_Colour_change.sh"
    for _fw_dir in "$CHROOT_DIR/usr/share/icons/FairyWren_Dark" "$CHROOT_DIR/usr/share/icons/FairyWren_Light"; do
        if [ -d "$_fw_dir" ]; then
            if [ -f "$_fw_dir/index.theme" ]; then
                # 16/22/24/32px panel ve menu ikonlarinin FairyWren tam renkli SVG'lerini kullanmasi icin MinSize=16
                sed -i 's/^MinSize=33$/MinSize=16/' "$_fw_dir/index.theme" 2>/dev/null || true
                if [ "$(basename "$_fw_dir")" = "FairyWren_Dark" ]; then
                    sed -i 's/^Inherits=.*/Inherits=Papirus-Dark,breeze-dark,Adwaita,hicolor/' "$_fw_dir/index.theme" 2>/dev/null || true
                fi
            fi
            chmod -R a+rX "$_fw_dir" 2>/dev/null || true
            chroot "$CHROOT_DIR" gtk-update-icon-cache -f "/usr/share/icons/$(basename "$_fw_dir")" 2>/dev/null || true
        fi
    done
    unset _fw_dir
    echo "[OK] İkon temaları kuruldu: FairyWren_Dark & FairyWren_Light"
else
    echo "[UYARI] third_party/fairywren/FairyWren-2617.tar.xz yok; yedek ikon teması Papirus kalır" >&2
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
if [ -f "$ROOT_DIR/scripts/ayaz-wayland-session" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ayaz-wayland-session" "$CHROOT_DIR/usr/bin/ayaz-wayland-session" || true
fi
if [ -f "$ROOT_DIR/scripts/ayaz-wayland.desktop" ] && [ -x "$CHROOT_DIR/usr/bin/labwc" ]; then
    mkdir -p "$CHROOT_DIR/usr/share/wayland-sessions"
    install -m 0644 "$ROOT_DIR/scripts/ayaz-wayland.desktop" "$CHROOT_DIR/usr/share/wayland-sessions/ayaz-wayland.desktop" || true
fi
if [ -f "$ROOT_DIR/scripts/ankora-boot-health.sh" ]; then
    mkdir -p "$CHROOT_DIR/usr/local/sbin"
    install -m 0755 "$ROOT_DIR/scripts/ankora-boot-health.sh" "$CHROOT_DIR/usr/local/sbin/ankora-boot-health" || true
fi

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

if [ -f "$ROOT_DIR/scripts/ankora-audio-start.sh" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ankora-audio-start.sh" "$CHROOT_DIR/usr/local/bin/ankora-audio-start"
fi
if [ -f "$ROOT_DIR/scripts/ankora-picom.conf" ]; then
    install -m 0644 "$ROOT_DIR/scripts/ankora-picom.conf" "$CHROOT_DIR/usr/share/ayaz/picom.conf"
fi
if [ -f "$ROOT_DIR/scripts/ankora-pre-upgrade-snap.sh" ]; then
    mkdir -p "$CHROOT_DIR/usr/local/sbin" "$CHROOT_DIR/etc/apt/apt.conf.d"
    install -m 0755 "$ROOT_DIR/scripts/ankora-pre-upgrade-snap.sh" "$CHROOT_DIR/usr/local/sbin/ankora-pre-upgrade-snap"
    cat << 'APT_BTRFS_SNAP' > "$CHROOT_DIR/etc/apt/apt.conf.d/80-ankora-btrfs-snapshot"
DPkg::Pre-Invoke { "if [ -x /usr/local/sbin/ankora-pre-upgrade-snap ]; then /usr/local/sbin/ankora-pre-upgrade-snap || true; fi"; };
APT_BTRFS_SNAP
    chmod 0644 "$CHROOT_DIR/etc/apt/apt.conf.d/80-ankora-btrfs-snapshot"
fi
if [ -f "$ROOT_DIR/scripts/ankora-power-profile.sh" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ankora-power-profile.sh" "$CHROOT_DIR/usr/local/bin/ankora-power-profile"
fi
if [ -f "$ROOT_DIR/scripts/ankora-offline-update.sh" ]; then
    mkdir -p "$CHROOT_DIR/usr/local/sbin"
    install -m 0755 "$ROOT_DIR/scripts/ankora-offline-update.sh" "$CHROOT_DIR/usr/local/sbin/ankora-offline-update"
fi
if [ -f "$ROOT_DIR/scripts/ankora-offline-update.service" ]; then
    mkdir -p "$CHROOT_DIR/etc/systemd/system"
    install -m 0644 "$ROOT_DIR/scripts/ankora-offline-update.service" "$CHROOT_DIR/etc/systemd/system/ankora-offline-update.service"
    chroot "$CHROOT_DIR" systemctl enable ankora-offline-update.service >/dev/null 2>&1 || true
fi
if [ -f "$ROOT_DIR/scripts/99-ankora-vm-tuning.conf" ]; then
    mkdir -p "$CHROOT_DIR/etc/sysctl.d"
    install -m 0644 "$ROOT_DIR/scripts/99-ankora-vm-tuning.conf" "$CHROOT_DIR/etc/sysctl.d/99-ankora-vm-tuning.conf"
fi
if [ -f "$ROOT_DIR/scripts/ankora-deb-installer.sh" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ankora-deb-installer.sh" "$CHROOT_DIR/usr/local/bin/ankora-deb-installer"
fi
if [ -f "$ROOT_DIR/scripts/ankora-exe-advisor.sh" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ankora-exe-advisor.sh" "$CHROOT_DIR/usr/local/bin/ankora-exe-advisor"
fi
if [ -f "$ROOT_DIR/scripts/ankora-win-runner.sh" ]; then
    install -m 0755 "$ROOT_DIR/scripts/ankora-win-runner.sh" "$CHROOT_DIR/usr/local/bin/ankora-win-runner"
fi
if [ -f "$ROOT_DIR/scripts/ankora-ensure-default-session.sh" ]; then
    mkdir -p "$CHROOT_DIR/usr/local/sbin" "$CHROOT_DIR/etc/apt/apt.conf.d"
    install -m 0755 "$ROOT_DIR/scripts/ankora-ensure-default-session.sh" "$CHROOT_DIR/usr/local/sbin/ankora-ensure-default-session"
    cat << 'APT_DEF_SESS' > "$CHROOT_DIR/etc/apt/apt.conf.d/98-ankora-default-session"
DPkg::Post-Invoke { "if [ -x /usr/local/sbin/ankora-ensure-default-session ]; then /usr/local/sbin/ankora-ensure-default-session || true; fi"; };
APT_DEF_SESS
    chmod 0644 "$CHROOT_DIR/etc/apt/apt.conf.d/98-ankora-default-session"
fi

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
if [ -f "$ROOT_DIR/src/icons/linux/taskmgr.svg" ]; then
    cp "$ROOT_DIR/src/icons/linux/taskmgr.svg" "$CHROOT_DIR/usr/share/pixmaps/ankora-taskmgr.svg" 2>/dev/null || true
    cp "$ROOT_DIR/src/icons/linux/taskmgr.svg" "$CHROOT_DIR/usr/share/icons/hicolor/scalable/apps/ankora-taskmgr.svg" 2>/dev/null || true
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
if [ ! -f "$CHROOT_DIR/usr/share/applications/ankora-taskmgr.desktop" ]; then
    cat << 'TASKMGRD' > "$CHROOT_DIR/usr/share/applications/ankora-taskmgr.desktop"
[Desktop Entry]
Name=Ankora Görev Yöneticisi
Comment=RAM, CPU, disk ve çalışan işlemleri izle
Exec=/usr/bin/ayaz-de --app=taskmgr
TryExec=/usr/bin/ayaz-de
Icon=ankora-taskmgr
Terminal=false
Type=Application
Categories=System;Monitor;
NotShowIn=Ayaz;
StartupWMClass=ayaz-de
TASKMGRD
    chmod 0644 "$CHROOT_DIR/usr/share/applications/ankora-taskmgr.desktop"
fi
if [ ! -f "$CHROOT_DIR/usr/share/applications/ankora-settings.desktop" ]; then
    cat << 'SETTINGSD' > "$CHROOT_DIR/usr/share/applications/ankora-settings.desktop"
[Desktop Entry]
Name=Ankora Ayarlar
Comment=Ankora sistem, görünüm, donanım ve güç ayarları
Exec=/usr/bin/ayaz-de --app=settings
TryExec=/usr/bin/ayaz-de
Icon=ayaz-de
Terminal=false
Type=Application
Categories=Settings;System;
NotShowIn=Ayaz;
StartupWMClass=ayaz-de
SETTINGSD
    chmod 0644 "$CHROOT_DIR/usr/share/applications/ankora-settings.desktop"
fi
if [ -f "$ROOT_DIR/scripts/99-ankora-fonts.conf" ]; then
    mkdir -p "$CHROOT_DIR/etc/fonts/conf.d"
    install -m 0644 "$ROOT_DIR/scripts/99-ankora-fonts.conf" "$CHROOT_DIR/etc/fonts/conf.d/99-ankora-fonts.conf"
fi
cat << 'DEBINSD' > "$CHROOT_DIR/usr/share/applications/ankora-deb-installer.desktop"
[Desktop Entry]
Name=Ankora Paket Kurucu (.deb)
Comment=Yerel Debian (.deb) paketlerini güvenli şekilde kur
Exec=/usr/local/bin/ankora-deb-installer %f
TryExec=/usr/local/bin/ankora-deb-installer
Icon=ayaz-de
Terminal=false
Type=Application
Categories=System;PackageManager;
MimeType=application/vnd.debian.binary-package;application/x-deb;
NoDisplay=true
DEBINSD
cat << 'EXEADVD' > "$CHROOT_DIR/usr/share/applications/ankora-exe-advisor.desktop"
[Desktop Entry]
Name=Ankora Windows Geçiş Rehberi
Comment=Windows kurulum dosyaları için güvenli yerel Linux alternatifi önerir
Exec=/usr/local/bin/ankora-exe-advisor %f
TryExec=/usr/local/bin/ankora-exe-advisor
Icon=ayaz-de
Terminal=false
Type=Application
Categories=Utility;
MimeType=application/x-ms-dos-executable;application/x-msdownload;application/x-msi;
NoDisplay=true
EXEADVD
chmod 0644 "$CHROOT_DIR/usr/share/applications/ankora-deb-installer.desktop" \
    "$CHROOT_DIR/usr/share/applications/ankora-exe-advisor.desktop"
for _mimef in "$CHROOT_DIR/etc/xdg/mimeapps.list" "$CHROOT_DIR/usr/share/applications/mimeapps.list" \
              "$CHROOT_DIR/etc/skel/.config/mimeapps.list" "$CHROOT_DIR/home/ankora/.config/mimeapps.list"; do
    if [ -f "$_mimef" ]; then
        grep -q '^application/vnd.debian.binary-package=' "$_mimef" 2>/dev/null || \
            printf 'application/vnd.debian.binary-package=ankora-deb-installer.desktop\napplication/x-deb=ankora-deb-installer.desktop\napplication/x-ms-dos-executable=ankora-exe-advisor.desktop\napplication/x-msi=ankora-exe-advisor.desktop\n' >> "$_mimef"
    fi
done
unset _mimef
for _wp in "$ROOT_DIR/assets/"wallpaper* "$ROOT_DIR/src/"wallpaper*.jpg "$ROOT_DIR/src/"wallpaper*.svg; do
    [ -f "$_wp" ] && cp "$_wp" "$CHROOT_DIR/usr/share/backgrounds/ankora/" 2>/dev/null || true
done
unset _wp

# Tüm Ayaz duvar kağıtlarını Xfce (/usr/share/backgrounds/xfce) ve KDE Plasma 6 (/usr/share/wallpapers) içine paylaş
# (Calamares ile sonradan KDE/Xfce kurulduğunda da duvar kağıtları hazır olsun)
if [ -d "$CHROOT_DIR/usr/share/backgrounds/ankora" ]; then
    mkdir -p "$CHROOT_DIR/usr/share/backgrounds/xfce" "$CHROOT_DIR/usr/share/wallpapers"
    for _wp_file in "$CHROOT_DIR/usr/share/backgrounds/ankora/"*.jpg "$CHROOT_DIR/usr/share/backgrounds/ankora/"*.png "$CHROOT_DIR/usr/share/backgrounds/ankora/"*.svg; do
        [ -f "$_wp_file" ] || continue
        _wp_base="$(basename "$_wp_file")"
        ln -sf "/usr/share/backgrounds/ankora/${_wp_base}" "$CHROOT_DIR/usr/share/backgrounds/xfce/${_wp_base}" 2>/dev/null || true
    done
    for _wp_file in "$CHROOT_DIR/usr/share/backgrounds/ankora/"*.jpg "$CHROOT_DIR/usr/share/backgrounds/ankora/"*.png; do
        [ -f "$_wp_file" ] || continue
        _wp_base="$(basename "$_wp_file")"
        _wp_ext="${_wp_base##*.}"
        _wp_slug="${_wp_base%.${_wp_ext}}"
        _wp_slug="${_wp_slug#wallpaper-}"
        case "$_wp_slug" in
            mountain) _wp_name="Ankora Dag" ;;
            kde-dark) _wp_name="Ankora Zirve Gece" ; _wp_id="Ankora-Zirve-Gece" ;;
            kde-light) _wp_name="Ankora Zirve Gunduz" ; _wp_id="Ankora-Zirve-Gunduz" ;;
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
        case "$_wp_slug" in
            kde-dark|kde-light) ;;
            *) _wp_id="Ankora-${_wp_slug}" ;;
        esac
        _pkg_dir="$CHROOT_DIR/usr/share/wallpapers/${_wp_id}"
        mkdir -p "$_pkg_dir/contents/images"
        ln -sf "/usr/share/backgrounds/ankora/${_wp_base}" "$_pkg_dir/contents/images/1920x1080.${_wp_ext}"
        cat << KDEMETA > "$_pkg_dir/metadata.json"
{
  "KPlugin": {
    "Authors": [{"Name": "Ankora Linux"}],
    "Id": "${_wp_id}",
    "License": "CC-BY-SA-4.0",
    "Name": "${_wp_name}"
  }
}
KDEMETA
    done
    if [ -f "$CHROOT_DIR/usr/share/backgrounds/ankora/wallpaper-kde-dark.png" ] && [ -f "$CHROOT_DIR/usr/share/backgrounds/ankora/wallpaper-kde-light.png" ]; then
        _pkg_dir="$CHROOT_DIR/usr/share/wallpapers/Ankora-Zirve"
        mkdir -p "$_pkg_dir/contents/images" "$_pkg_dir/contents/images_dark"
        ln -sf "/usr/share/backgrounds/ankora/wallpaper-kde-light.png" "$_pkg_dir/contents/images/1920x1080.png"
        ln -sf "/usr/share/backgrounds/ankora/wallpaper-kde-dark.png" "$_pkg_dir/contents/images_dark/1920x1080.png"
        cat << 'KDEMETA_DUAL' > "$_pkg_dir/metadata.json"
{
  "KPlugin": {
    "Authors": [{"Name": "Ankora Linux"}],
    "Id": "Ankora-Zirve",
    "License": "CC-BY-SA-4.0",
    "Name": "Ankora Zirve (Gece/Gündüz)"
  }
}
KDEMETA_DUAL
    fi
    unset _wp_file _wp_base _wp_ext _wp_slug _wp_name _wp_id _pkg_dir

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
# (Varsayılan AyazDE ISO'sunda da yerleştirilir; Calamares'ten Xfce/KDE
#  seçildiğinde ilk girişte özelleştirilmiş Ankora görünümü otomatik açılır.)
# -----------------------------------------------------------------------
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
elif [ -d "$CHROOT_DIR/usr/share/icons/Papirus-Dark" ]; then
    ICON_THEME="Papirus-Dark"
else
    ICON_THEME="hicolor"
fi

# Ortak GTK3/GTK4/GTK2/xsettingsd koyu modern tema ayarları
for _cfg_root in "$CHROOT_DIR/etc/skel/.config" "$CHROOT_DIR/home/ankora/.config"; do
    mkdir -p "$_cfg_root/gtk-3.0" "$_cfg_root/gtk-4.0" "$_cfg_root/xsettingsd"
    cat << GTKINI > "$_cfg_root/gtk-3.0/settings.ini"
[Settings]
gtk-theme-name=${GTK_DARK_THEME}
gtk-icon-theme-name=${ICON_THEME}
gtk-font-name=Inter 10
gtk-cursor-theme-name=Adwaita
gtk-cursor-theme-size=24
gtk-application-prefer-dark-theme=1
gtk-decoration-layout=:minimize,maximize,close
gtk-xft-antialias=1
gtk-xft-hinting=1
gtk-xft-hintstyle=hintfull
gtk-xft-rgba=rgb
GTKINI
    cp "$_cfg_root/gtk-3.0/settings.ini" "$_cfg_root/gtk-4.0/settings.ini"
    cat << XSETD > "$_cfg_root/xsettingsd/xsettingsd.conf"
Net/ThemeName "${GTK_DARK_THEME}"
Net/IconThemeName "${ICON_THEME}"
Gtk/FontName "Inter 10"
Gtk/ApplicationPreferDarkTheme 1
Gtk/CursorThemeName "Adwaita"
Gtk/CursorThemeSize 24
Gtk/DecorationLayout ":minimize,maximize,close"
Xft/Antialias 1
Xft/Hinting 1
Xft/HintStyle "hintfull"
Xft/RGBA "rgb"
XSETD
    cat << GTK2RC > "$(dirname "$_cfg_root")/.gtkrc-2.0"
gtk-theme-name="${GTK_DARK_THEME}"
gtk-icon-theme-name="${ICON_THEME}"
gtk-font-name="Inter 10"
gtk-cursor-theme-name="Adwaita"
gtk-cursor-theme-size=24
GTK2RC
    cat << 'XFCE_GTKCSS' > "$_cfg_root/gtk-3.0/gtk.css"
/* Ankora Linux - Xfce alt panel hiza ve sıfır taşma kuralı */
.xfce4-panel,
window.xfce4-panel {
  background-color: rgba(17, 22, 31, 0.94);
  border-top: 1px solid rgba(255, 255, 255, 0.08);
  margin: 0;
  padding: 0;
}
.xfce4-panel button,
.xfce4-panel #clock-button,
.xfce4-panel #whiskermenu-button {
  margin: 0 2px;
  padding: 0 6px;
  min-height: 0;
  border-radius: 6px;
}
XFCE_GTKCSS
done

# LightDM oturum seçicisini temizle ve KDE Wayland/X11 oturumlarını Ankora sarmalayıcılarına bağla
rm -f "$CHROOT_DIR/usr/share/xsessions/openbox.desktop" \
      "$CHROOT_DIR/usr/share/xsessions/openbox-kde.desktop" 2>/dev/null || true
if [ ! -x "$CHROOT_DIR/usr/bin/kwin_wayland" ] || [ ! -x "$CHROOT_DIR/usr/bin/startplasma-wayland" ]; then
    rm -f "$CHROOT_DIR/usr/share/wayland-sessions/plasma"*.desktop 2>/dev/null || true
elif [ -f "$ROOT_DIR/scripts/ankora-kde/ankora-plasma-wayland" ]; then
    for _kde_wl in "$CHROOT_DIR/usr/share/wayland-sessions/plasma"*.desktop; do
        [ -f "$_kde_wl" ] || continue
        sed -i -E 's|^Exec=.*|Exec=/usr/local/bin/ankora-plasma-wayland|' "$_kde_wl" 2>/dev/null || true
    done
    unset _kde_wl
fi
if [ -x "$CHROOT_DIR/usr/bin/startplasma-x11" ] && [ -f "$ROOT_DIR/scripts/ankora-kde/ankora-plasma-x11" ]; then
    for _kde_x11 in "$CHROOT_DIR/usr/share/xsessions/plasmax11.desktop" "$CHROOT_DIR/usr/share/xsessions/plasma.desktop"; do
        [ -f "$_kde_x11" ] || continue
        sed -i -E 's|^Exec=.*|Exec=/usr/local/bin/ankora-plasma-x11|' "$_kde_x11" 2>/dev/null || true
    done
    unset _kde_x11
fi
if [ ! -x "$CHROOT_DIR/usr/bin/labwc" ]; then
    rm -f "$CHROOT_DIR/usr/share/wayland-sessions/xfce"*.desktop 2>/dev/null || true
fi

# Sade tam ekran Ankora LightDM oturum seçici (Devuan/Debian greeter izlerini temizle)
mkdir -p "$CHROOT_DIR/etc/lightdm/lightdm-gtk-greeter.conf.d"
rm -f "$CHROOT_DIR/usr/share/lightdm/lightdm-gtk-greeter.conf.d/"*debian*.conf \
      "$CHROOT_DIR/usr/share/lightdm/lightdm-gtk-greeter.conf.d/"*devuan*.conf \
      "$CHROOT_DIR/etc/lightdm/lightdm-gtk-greeter.conf.d/"*debian*.conf \
      "$CHROOT_DIR/etc/lightdm/lightdm-gtk-greeter.conf.d/"*devuan*.conf 2>/dev/null || true
LDM_HOME="$(chroot "$CHROOT_DIR" getent passwd lightdm 2>/dev/null | cut -d: -f6 || true)"
[ -n "$LDM_HOME" ] || LDM_HOME="/var/lib/lightdm"
mkdir -p "${CHROOT_DIR}${LDM_HOME}/.config/gtk-3.0"
if [ -d "$ROOT_DIR/scripts/ankora-lightdm" ]; then
    mkdir -p "$CHROOT_DIR/usr/share/ankora/lightdm"
    cp --remove-destination "$ROOT_DIR/scripts/ankora-lightdm/50-ankora.conf" "$CHROOT_DIR/usr/share/ankora/lightdm/50-ankora.conf"
    cp --remove-destination "$ROOT_DIR/scripts/ankora-lightdm/settings.ini" "$CHROOT_DIR/usr/share/ankora/lightdm/settings.ini"
    cp --remove-destination "$ROOT_DIR/scripts/ankora-lightdm/gtk.css" "$CHROOT_DIR/usr/share/ankora/lightdm/gtk.css"
    chmod 0644 "$CHROOT_DIR/usr/share/ankora/lightdm/"* 2>/dev/null || true
    cp --remove-destination "$ROOT_DIR/scripts/ankora-lightdm/50-ankora.conf" "$CHROOT_DIR/etc/lightdm/lightdm-gtk-greeter.conf.d/50-ankora.conf"
    cp --remove-destination "$ROOT_DIR/scripts/ankora-lightdm/50-ankora.conf" "$CHROOT_DIR/etc/lightdm/lightdm-gtk-greeter.conf.d/99-ankora.conf"
    cp --remove-destination "$ROOT_DIR/scripts/ankora-lightdm/50-ankora.conf" "$CHROOT_DIR/etc/lightdm/lightdm-gtk-greeter.conf"
    cp --remove-destination "$ROOT_DIR/scripts/ankora-lightdm/settings.ini" "${CHROOT_DIR}${LDM_HOME}/.config/gtk-3.0/settings.ini"
    cp --remove-destination "$ROOT_DIR/scripts/ankora-lightdm/gtk.css" "${CHROOT_DIR}${LDM_HOME}/.config/gtk-3.0/gtk.css"
fi
# Önbellekte eski sanal klavye / greeter durumu kalmasın
rm -f "${CHROOT_DIR}${LDM_HOME}/.cache/lightdm-gtk-greeter/state" 2>/dev/null || true
chmod 0644 "$CHROOT_DIR/etc/lightdm/lightdm-gtk-greeter.conf.d/50-ankora.conf" \
    "$CHROOT_DIR/etc/lightdm/lightdm-gtk-greeter.conf.d/99-ankora.conf" \
    "$CHROOT_DIR/etc/lightdm/lightdm-gtk-greeter.conf" \
    "${CHROOT_DIR}${LDM_HOME}/.config/gtk-3.0/settings.ini" \
    "${CHROOT_DIR}${LDM_HOME}/.config/gtk-3.0/gtk.css" 2>/dev/null || true
if chroot "$CHROOT_DIR" id lightdm >/dev/null 2>&1; then
    chroot "$CHROOT_DIR" chown -R lightdm:lightdm "${LDM_HOME}/.config" 2>/dev/null || true
fi

if [ -d "$ROOT_DIR/scripts/ankora-xfce" ]; then
    echo "[DE] Modern Ankora Xfce varsayılan yapılandırması yerleştiriliyor (scripts/ankora-xfce/, Tema: ${GTK_DARK_THEME}, İkon: ${ICON_THEME})..."
    mkdir -p "$CHROOT_DIR/usr/share/ankora/xfce"
    for _xf_xml in xfce4-panel.xml xsettings.xml xfwm4.xml xfce4-desktop.xml whiskermenu-1.rc; do
        if [ -f "$ROOT_DIR/scripts/ankora-xfce/${_xf_xml}" ]; then
            cp --remove-destination "$ROOT_DIR/scripts/ankora-xfce/${_xf_xml}" \
                "$CHROOT_DIR/usr/share/ankora/xfce/${_xf_xml}"
            chmod 0644 "$CHROOT_DIR/usr/share/ankora/xfce/${_xf_xml}"
        fi
    done
    # Yalnız Xfce ISO içinde zaten kuruluysa /etc/xdg/xfce4 altına doğrudan yaz
    # (Calamares ile sonradan kurulacaksa dpkg conffile takılmasını önlemek için postinstall kopyalar)
    if [ "$ANKORA_DE" = "xfce" ] || [ "$ANKORA_DE" = "all" ] || [ -d "$CHROOT_DIR/usr/share/xfce4" ]; then
        mkdir -p "$CHROOT_DIR/etc/xdg/xfce4/panel" "$CHROOT_DIR/etc/xdg/xfce4/xfconf/xfce-perchannel-xml"
        for _xf_xml in xfce4-panel.xml xsettings.xml xfwm4.xml xfce4-desktop.xml; do
            if [ -f "$ROOT_DIR/scripts/ankora-xfce/${_xf_xml}" ]; then
                rm -f "$CHROOT_DIR/etc/xdg/xfce4/xfconf/xfce-perchannel-xml/${_xf_xml}"
                cp --remove-destination "$ROOT_DIR/scripts/ankora-xfce/${_xf_xml}" \
                    "$CHROOT_DIR/etc/xdg/xfce4/xfconf/xfce-perchannel-xml/${_xf_xml}"
            fi
        done
        rm -f "$CHROOT_DIR/etc/xdg/xfce4/panel/default.xml"
        cp --remove-destination "$ROOT_DIR/scripts/ankora-xfce/xfce4-panel.xml" "$CHROOT_DIR/etc/xdg/xfce4/panel/default.xml"
        if [ -d "$CHROOT_DIR/usr/share/xfce4/panel" ] || [ -L "$CHROOT_DIR/usr/share/xfce4/panel/default.xml" ]; then
            rm -f "$CHROOT_DIR/usr/share/xfce4/panel/default.xml"
            cp --remove-destination "$ROOT_DIR/scripts/ankora-xfce/xfce4-panel.xml" "$CHROOT_DIR/usr/share/xfce4/panel/default.xml" 2>/dev/null || true
        fi
    fi
    for _cfg_root in "$CHROOT_DIR/etc/skel/.config" "$CHROOT_DIR/home/ankora/.config"; do
        mkdir -p "$_cfg_root/xfce4/xfconf/xfce-perchannel-xml" "$_cfg_root/xfce4/panel" "$_cfg_root/xfce4/panel/launcher-8"
        for _xf_xml in xfce4-panel.xml xsettings.xml xfwm4.xml xfce4-desktop.xml; do
            if [ -f "$ROOT_DIR/scripts/ankora-xfce/${_xf_xml}" ]; then
                rm -f "$_cfg_root/xfce4/xfconf/xfce-perchannel-xml/${_xf_xml}"
                cp --remove-destination "$ROOT_DIR/scripts/ankora-xfce/${_xf_xml}" \
                    "$_cfg_root/xfce4/xfconf/xfce-perchannel-xml/${_xf_xml}"
            fi
        done
        cp --remove-destination "$ROOT_DIR/scripts/ankora-xfce/whiskermenu-1.rc" "$_cfg_root/xfce4/panel/whiskermenu-1.rc"
        cp --remove-destination "$CHROOT_DIR/usr/share/applications/ankora-ai-bubble.desktop" "$_cfg_root/xfce4/panel/launcher-8/ankora-ai-bubble.desktop" 2>/dev/null || true
    done
    unset _xf_xml
    install -m 0755 "$ROOT_DIR/scripts/ankora-xfce/ankora-xfce-firstboot" "$CHROOT_DIR/usr/local/bin/ankora-xfce-firstboot"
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

if [ -d "$ROOT_DIR/scripts/ankora-kde" ]; then
    echo "[DE] Modern Ankora KDE Plasma 6 varsayılan yapılandırması yerleştiriliyor (scripts/ankora-kde/, Breeze Dark + Compact Dock + ${ICON_THEME})..."
    for _cfg_root in "$CHROOT_DIR/etc/skel/.config" "$CHROOT_DIR/home/ankora/.config"; do
        mkdir -p "$_cfg_root"
        for _kde_rc in kdeglobals plasmarc kwinrc breezerc; do
            if [ -f "$ROOT_DIR/scripts/ankora-kde/${_kde_rc}" ]; then
                cp -f "$ROOT_DIR/scripts/ankora-kde/${_kde_rc}" "$_cfg_root/${_kde_rc}"
            fi
        done
        if [ "$ANKORA_DE" = "all" ] && [ ! -f "$CHROOT_DIR/usr/share/applications/org.kde.konsole.desktop" ] && [ -f "$_cfg_root/kdeglobals" ]; then
            sed -i 's|^TerminalApplication=.*|TerminalApplication=xfce4-terminal|' "$_cfg_root/kdeglobals" 2>/dev/null || true
            sed -i 's|^TerminalService=.*|TerminalService=xfce4-terminal.desktop|' "$_cfg_root/kdeglobals" 2>/dev/null || true
        fi
    done
    unset _kde_rc
    mkdir -p "$CHROOT_DIR/etc/ankora" "$CHROOT_DIR/usr/share/ayaz" "$CHROOT_DIR/usr/share/plasma/plasmoids"
    cp -f "$ROOT_DIR/scripts/ankora-kde/kde-widgets.conf" "$CHROOT_DIR/etc/ankora/kde-widgets.conf"
    chmod 0644 "$CHROOT_DIR/etc/ankora/kde-widgets.conf"
    cp -f "$ROOT_DIR/scripts/ankora-kde/ankora-kde-layout.js" "$CHROOT_DIR/usr/share/ayaz/ankora-kde-layout.js"
    chmod 0644 "$CHROOT_DIR/usr/share/ayaz/ankora-kde-layout.js"
    install -m 0755 "$ROOT_DIR/scripts/ankora-kde/ankora-kde-firstboot" "$CHROOT_DIR/usr/local/bin/ankora-kde-firstboot"
    if [ -f "$ROOT_DIR/scripts/ankora-kde/ankora-plasma-wayland" ]; then
        install -m 0755 "$ROOT_DIR/scripts/ankora-kde/ankora-plasma-wayland" "$CHROOT_DIR/usr/local/bin/ankora-plasma-wayland"
    fi
    if [ -f "$ROOT_DIR/scripts/ankora-kde/ankora-plasma-x11" ]; then
        install -m 0755 "$ROOT_DIR/scripts/ankora-kde/ankora-plasma-x11" "$CHROOT_DIR/usr/local/bin/ankora-plasma-x11"
    fi
    if [ -d "$ROOT_DIR/scripts/ankora-kde/plasmoids" ]; then
        cp -rf "$ROOT_DIR/scripts/ankora-kde/plasmoids/"* "$CHROOT_DIR/usr/share/plasma/plasmoids/" 2>/dev/null || true
        chmod -R a+rX "$CHROOT_DIR/usr/share/plasma/plasmoids" 2>/dev/null || true
    fi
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

# Windows CRLF → Unix LF dönüşümü (sudoers \r görürse syntax error verir)
echo "[BİLGİ] Windows satır sonları (CRLF) temizleniyor..."
for f in \
    "$CHROOT_DIR/etc/sudoers.d/ankora-updater" \
    "$CHROOT_DIR/etc/sudoers.d/ankora" \
    "$CHROOT_DIR/etc/polkit-1/rules.d/49-ankora-admin.rules" \
    "$CHROOT_DIR/usr/share/polkit-1/rules.d/49-ankora-admin.rules" \
    "$CHROOT_DIR/usr/share/polkit-1/actions/org.ankora.ayaz.pkg-helper.policy" \
    "$CHROOT_DIR/etc/NetworkManager/conf.d/10-ankora-autoconnect.conf" \
    "$CHROOT_DIR/etc/systemd/journald.conf.d/99-ankora-lowmem.conf" \
    "$CHROOT_DIR/etc/systemd/logind.conf.d/99-ankora-power.conf" \
    "$CHROOT_DIR/etc/systemd/system.conf.d/99-ankora-fastboot.conf" \
    "$CHROOT_DIR/etc/systemd/coredump.conf.d/99-ankora.conf" \
    "$CHROOT_DIR/usr/local/sbin/ankora-zram-setup" \
    "$CHROOT_DIR/usr/local/sbin/ankora-mem-tune" \
    "$CHROOT_DIR/usr/local/sbin/ankora-power-apply" \
    "$CHROOT_DIR/etc/X11/Xwrapper.config" \
    "$CHROOT_DIR/usr/local/bin/ayaz-update-helper" \
    "$CHROOT_DIR/usr/local/bin/ayaz-pkg-helper" \
    "$CHROOT_DIR/usr/local/bin/ankora-doctor" \
    "$CHROOT_DIR/usr/local/bin/ankora-ollama-install" \
    "$CHROOT_DIR/usr/local/bin/ankora-export-xfce" \
    "$CHROOT_DIR/usr/local/bin/ankora-export-kde" \
    "$CHROOT_DIR/usr/local/bin/ankora-ai-toggle" \
    "$CHROOT_DIR/usr/local/bin/ankora-audio-start" \
    "$CHROOT_DIR/usr/local/bin/ankora-deb-installer" \
    "$CHROOT_DIR/usr/local/bin/ankora-exe-advisor" \
    "$CHROOT_DIR/usr/local/bin/ankora-win-runner" \
    "$CHROOT_DIR/usr/local/sbin/ankora-ensure-default-session" \
    "$CHROOT_DIR/usr/local/sbin/ankora-pre-upgrade-snap" \
    "$CHROOT_DIR/usr/share/ayaz/picom.conf" \
    "$CHROOT_DIR/usr/local/bin/ankora-lightdm-pre" \
    "$CHROOT_DIR/usr/local/bin/ankora-xfce-firstboot" \
    "$CHROOT_DIR/usr/local/bin/ankora-kde-firstboot" \
    "$CHROOT_DIR/usr/local/bin/ankora-plasma-wayland" \
    "$CHROOT_DIR/usr/local/bin/ankora-plasma-x11" \
    "$CHROOT_DIR/usr/local/sbin/ankora-sync-base-files" \
    "$CHROOT_DIR/usr/local/bin/ankora-calamares-postinstall" \
    "$CHROOT_DIR/usr/local/bin/ankora-calamares-browser" \
    "$CHROOT_DIR/usr/local/bin/ankora-calamares-launch" \
    "$CHROOT_DIR/usr/local/sbin/ankora-grub-install" \
    "$CHROOT_DIR/usr/local/sbin/ankora-grub-mkconfig" \
    "$CHROOT_DIR/etc/ankora/kde-widgets.conf" \
    "$CHROOT_DIR/usr/share/ayaz/ankora-kde-layout.js" \
    "$CHROOT_DIR/etc/lightdm/lightdm.conf.d/50-ankora.conf" \
    "$CHROOT_DIR/etc/lightdm/lightdm.conf.d/99-ankora-session.conf" \
    "$CHROOT_DIR/etc/lightdm/lightdm-gtk-greeter.conf.d/50-ankora.conf" \
    "$CHROOT_DIR/etc/lightdm/lightdm-gtk-greeter.conf.d/99-ankora.conf" \
    "$CHROOT_DIR/etc/lightdm/lightdm-gtk-greeter.conf" \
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

# Build'a özel IPv4 zorlaması artık gerekli değil; dağıtılan sistemde kalmamalı
rm -f "$CHROOT_DIR/etc/apt/apt.conf.d/02-build-forceipv4"
