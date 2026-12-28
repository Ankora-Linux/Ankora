#!/bin/sh
# Ankora Linux 5.2 (Spark) - Calamares kurulum sonrasi temizlik ve profil yapilandirmasi
set -e
export DEBIAN_FRONTEND=noninteractive

# 1. Canli oturuma ozel parolasiz sudo kuralini kaldir
rm -f /etc/sudoers.d/ankora

# 2. Canli oturum otomatik girisini temizle ve LightDM oturumunu dogrula
# KRITIK: LightDM /etc/lightdm/lightdm.conf dosyasini lightdm.conf.d/*.conf'tan
# SONRA okur. Yanına KDE veya Xfce kurulsa bile AyazDE mevcut oldugu surece
# varsayilan oturum her zaman 'ayaz' olarak kalir (kullanici giriste istedigi
# zaman KDE/Xfce secebilir).
TARGET_SESSION="ayaz"
if [ ! -f /usr/share/xsessions/ayaz.desktop ]; then
    if [ -f /usr/share/xsessions/plasmax11.desktop ]; then
        TARGET_SESSION="plasmax11"
    elif [ -f /usr/share/xsessions/plasma.desktop ]; then
        TARGET_SESSION="plasma"
    elif [ -f /usr/share/xsessions/xfce.desktop ]; then
        TARGET_SESSION="xfce"
    fi
fi

# Karşılığı olmayan ham openbox ve Wayland oturumlarını LightDM listesinden gizle;
# KDE Plasma Wayland/X11 oturumlarını Ankora sarmalayıcılarına bağla
rm -f /usr/share/xsessions/openbox.desktop \
      /usr/share/xsessions/openbox-kde.desktop 2>/dev/null || true
if [ ! -x /usr/bin/kwin_wayland ] || [ ! -x /usr/bin/startplasma-wayland ]; then
    rm -f /usr/share/wayland-sessions/plasma*.desktop 2>/dev/null || true
elif [ -x /usr/local/bin/ankora-plasma-wayland ]; then
    for _kde_wl in /usr/share/wayland-sessions/plasma*.desktop; do
        [ -f "$_kde_wl" ] || continue
        sed -i -E 's|^Exec=.*|Exec=/usr/local/bin/ankora-plasma-wayland|' "$_kde_wl" 2>/dev/null || true
    done
    unset _kde_wl
fi
if [ -x /usr/bin/startplasma-x11 ] && [ -x /usr/local/bin/ankora-plasma-x11 ]; then
    for _kde_x11 in /usr/share/xsessions/plasmax11.desktop /usr/share/xsessions/plasma.desktop; do
        [ -f "$_kde_x11" ] || continue
        sed -i -E 's|^Exec=.*|Exec=/usr/local/bin/ankora-plasma-x11|' "$_kde_x11" 2>/dev/null || true
    done
    unset _kde_x11
fi
if [ ! -x /usr/bin/labwc ]; then
    rm -f /usr/share/wayland-sessions/xfce*.desktop /usr/share/wayland-sessions/ayaz-wayland.desktop 2>/dev/null || true
fi

if [ -f /etc/lightdm/lightdm.conf.d/50-ankora.conf ]; then
    sed -i -E '/^(autologin-user|autologin-user-timeout|autologin-session)=/d' \
        /etc/lightdm/lightdm.conf.d/50-ankora.conf 2>/dev/null || true
    if grep -q '^user-session=' /etc/lightdm/lightdm.conf.d/50-ankora.conf 2>/dev/null; then
        sed -i -E "s|^user-session=.*|user-session=${TARGET_SESSION}|" \
            /etc/lightdm/lightdm.conf.d/50-ankora.conf 2>/dev/null || true
    else
        echo "user-session=${TARGET_SESSION}" >> /etc/lightdm/lightdm.conf.d/50-ankora.conf
    fi
fi

mkdir -p /etc/lightdm/lightdm.conf.d
cat << LIGHTDM_SESS > /etc/lightdm/lightdm.conf.d/99-ankora-session.conf
[Seat:*]
user-session=${TARGET_SESSION}
LIGHTDM_SESS
chmod 0644 /etc/lightdm/lightdm.conf.d/99-ankora-session.conf

# LightDM greeter Devuan/Debian kalintilarini temizle ve Ankora ayarini koru
rm -f /usr/share/lightdm/lightdm-gtk-greeter.conf.d/*debian*.conf \
      /usr/share/lightdm/lightdm-gtk-greeter.conf.d/*devuan*.conf \
      /etc/lightdm/lightdm-gtk-greeter.conf.d/*debian*.conf \
      /etc/lightdm/lightdm-gtk-greeter.conf.d/*devuan*.conf 2>/dev/null || true
if [ -f /etc/lightdm/lightdm-gtk-greeter.conf.d/50-ankora.conf ]; then
    cp -f /etc/lightdm/lightdm-gtk-greeter.conf.d/50-ankora.conf /etc/lightdm/lightdm-gtk-greeter.conf.d/99-ankora.conf 2>/dev/null || true
    cp -f /etc/lightdm/lightdm-gtk-greeter.conf.d/50-ankora.conf /etc/lightdm/lightdm-gtk-greeter.conf 2>/dev/null || true
    chmod 0644 /etc/lightdm/lightdm-gtk-greeter.conf.d/99-ankora.conf /etc/lightdm/lightdm-gtk-greeter.conf 2>/dev/null || true
fi
rm -f /var/lib/lightdm/.cache/lightdm-gtk-greeter/state 2>/dev/null || true
if [ -d /usr/share/desktop-base ] && [ -f /usr/share/backgrounds/ankora/wallpaper-mountain.jpg ]; then
    for _db_login in /usr/share/desktop-base/*/login/background* \
                     /usr/share/desktop-base/active-theme/login/background* \
                     /usr/share/images/desktop-base/login-background.svg; do
        [ -e "$_db_login" ] || [ -L "$_db_login" ] || continue
        ln -sf /usr/share/backgrounds/ankora/wallpaper-mountain.jpg "$_db_login" 2>/dev/null || true
    done
    unset _db_login
fi

# Varsayilan oturumu /etc/skel/.dmrc ve kurulu kullanicilarin .dmrc / AccountsService kayitlarina isle
cat << SKEL_DMRC > /etc/skel/.dmrc
[Desktop]
Session=${TARGET_SESSION}
SKEL_DMRC
chmod 0644 /etc/skel/.dmrc
for _u_name in $(awk -F: '$3 >= 1000 && $3 < 65000 && $1 != "ankora" { print $1 }' /etc/passwd 2>/dev/null || true); do
    _u_home="$(getent passwd "$_u_name" 2>/dev/null | cut -d: -f6 || true)"
    if [ -n "$_u_home" ] && [ -d "$_u_home" ]; then
        cp -f /etc/skel/.dmrc "$_u_home/.dmrc" 2>/dev/null || true
        chown "${_u_name}:${_u_name}" "$_u_home/.dmrc" 2>/dev/null || true
        chmod 0644 "$_u_home/.dmrc" 2>/dev/null || true
    fi
    if [ -n "$_u_home" ] && [ -d "$_u_home" ] && [ -f /etc/xdg/mimeapps.list ]; then
        mkdir -p "$_u_home/.config" 2>/dev/null || true
        cp -f /etc/xdg/mimeapps.list "$_u_home/.config/mimeapps.list" 2>/dev/null || true
        chown "${_u_name}:${_u_name}" "$_u_home/.config/mimeapps.list" 2>/dev/null || true
        chmod 0644 "$_u_home/.config/mimeapps.list" 2>/dev/null || true
    fi
    if [ -d /var/lib/AccountsService/users ]; then
        _as_file="/var/lib/AccountsService/users/${_u_name}"
        if [ -f "$_as_file" ]; then
            if grep -q '^XSession=' "$_as_file" 2>/dev/null; then
                sed -i -E "s|^XSession=.*|XSession=${TARGET_SESSION}|" "$_as_file" 2>/dev/null || true
            else
                echo "XSession=${TARGET_SESSION}" >> "$_as_file"
            fi
        else
            cat << AS_USER > "$_as_file"
[User]
XSession=${TARGET_SESSION}
SystemAccount=false
AS_USER
            chmod 0644 "$_as_file" 2>/dev/null || true
        fi
    fi
done
unset _u_name _u_home _as_file

if [ -f /etc/lightdm/lightdm.conf ]; then
    # Canli kullanici 'ankora' kalintisi varsa kaldir
    sed -i -E '/^[[:space:]]*autologin-user[[:space:]]*=[[:space:]]*ankora[[:space:]]*$/d' \
        /etc/lightdm/lightdm.conf 2>/dev/null || true

    # lightdm.conf icindeki user-session degerini gecerli oturuma sabitle
    if grep -qE '^[[:space:]]*user-session[[:space:]]*=' /etc/lightdm/lightdm.conf 2>/dev/null; then
        sed -i -E "s|^[[:space:]]*user-session[[:space:]]*=.*|user-session=${TARGET_SESSION}|" \
            /etc/lightdm/lightdm.conf 2>/dev/null || true
    fi

    # Kullanici Calamares'te "Sifre sormasin" (autologin) sectiyse autologin-session ve grubu garantiye al
    AUTOLOGIN_U=$(sed -n -E 's|^[[:space:]]*autologin-user[[:space:]]*=[[:space:]]*([^[:space:]#]+).*|\1|p' \
        /etc/lightdm/lightdm.conf 2>/dev/null | head -n 1 || true)
    if [ -n "$AUTOLOGIN_U" ] && id "$AUTOLOGIN_U" >/dev/null 2>&1; then
        getent group autologin >/dev/null 2>&1 || groupadd -r autologin 2>/dev/null || true
        usermod -aG autologin "$AUTOLOGIN_U" 2>/dev/null || true
        if grep -qE '^[[:space:]]*autologin-session[[:space:]]*=' /etc/lightdm/lightdm.conf 2>/dev/null; then
            sed -i -E "s|^[[:space:]]*autologin-session[[:space:]]*=.*|autologin-session=${TARGET_SESSION}|" \
                /etc/lightdm/lightdm.conf 2>/dev/null || true
        else
            sed -i -E "/^[[:space:]]*autologin-user[[:space:]]*=/a autologin-session=${TARGET_SESSION}" \
                /etc/lightdm/lightdm.conf 2>/dev/null || true
        fi
        if ! grep -qE '^[[:space:]]*autologin-user-timeout[[:space:]]*=' /etc/lightdm/lightdm.conf 2>/dev/null; then
            sed -i -E '/^[[:space:]]*autologin-user[[:space:]]*=/a autologin-user-timeout=0' \
                /etc/lightdm/lightdm.conf 2>/dev/null || true
        fi
    fi
fi

# Xfce kurulduysa sablon yapilandirmalarini /etc/xdg/xfce4 altina yerlestir
if [ -f /usr/share/xsessions/xfce.desktop ] && [ -d /usr/share/ankora/xfce ]; then
    mkdir -p /etc/xdg/xfce4/panel /etc/xdg/xfce4/xfconf/xfce-perchannel-xml
    for _xf_xml in xfce4-panel.xml xsettings.xml xfwm4.xml xfce4-desktop.xml; do
        if [ -f "/usr/share/ankora/xfce/${_xf_xml}" ]; then
            cp -f "/usr/share/ankora/xfce/${_xf_xml}" "/etc/xdg/xfce4/xfconf/xfce-perchannel-xml/${_xf_xml}" 2>/dev/null || true
        fi
    done
    if [ -f /usr/share/ankora/xfce/xfce4-panel.xml ]; then
        cp -f /usr/share/ankora/xfce/xfce4-panel.xml /etc/xdg/xfce4/panel/default.xml 2>/dev/null || true
        if [ -d /usr/share/xfce4/panel ]; then
            cp -f /usr/share/ankora/xfce/xfce4-panel.xml /usr/share/xfce4/panel/default.xml 2>/dev/null || true
        fi
    fi
fi

# KDE Plasma kurulduysa istege bagli Wayland/X11, Polkit, ekran ve QML yardimci paketlerini tek tek guvenle kur
if [ -f /usr/share/xsessions/plasmax11.desktop ] || [ -f /usr/share/xsessions/plasma.desktop ]; then
    _KDE_OPT_PKGS=""
    for _kp in kwin-wayland xwayland qt6-wayland polkit-kde-agent-1 kscreen powerdevil bluedevil kio-extras qdbus-qt6 libkf6config-bin qml6-module-qtquick-layouts qml6-module-org-kde-kirigami; do
        if ! dpkg -s "$_kp" >/dev/null 2>&1 && apt-cache show "$_kp" >/dev/null 2>&1; then
            _KDE_OPT_PKGS="${_KDE_OPT_PKGS} ${_kp}"
        fi
    done
    if [ -n "$_KDE_OPT_PKGS" ]; then
        # shellcheck disable=SC2086
        DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends $_KDE_OPT_PKGS 2>/dev/null || true
        apt-get clean 2>/dev/null || true
    fi
    unset _kp _KDE_OPT_PKGS
    if [ -x /usr/bin/kwin_wayland ] && [ -x /usr/bin/startplasma-wayland ] && [ -x /usr/local/bin/ankora-plasma-wayland ]; then
        for _kde_wl in /usr/share/wayland-sessions/plasma*.desktop; do
            [ -f "$_kde_wl" ] || continue
            sed -i -E 's|^Exec=.*|Exec=/usr/local/bin/ankora-plasma-wayland|' "$_kde_wl" 2>/dev/null || true
        done
        unset _kde_wl
    else
        rm -f /usr/share/wayland-sessions/plasma*.desktop 2>/dev/null || true
    fi
    if [ -x /usr/bin/startplasma-x11 ] && [ -x /usr/local/bin/ankora-plasma-x11 ]; then
        for _kde_x11 in /usr/share/xsessions/plasmax11.desktop /usr/share/xsessions/plasma.desktop; do
            [ -f "$_kde_x11" ] || continue
            sed -i -E 's|^Exec=.*|Exec=/usr/local/bin/ankora-plasma-x11|' "$_kde_x11" 2>/dev/null || true
        done
        unset _kde_x11
    fi
fi

# 2b. SDDM kalıntılarını temizle ve LightDM'i varsayılan görüntü yöneticisi olarak garantile
if dpkg -s sddm >/dev/null 2>&1; then
    DEBIAN_FRONTEND=noninteractive apt-get purge -y --no-install-recommends --auto-remove sddm 'sddm-theme-*' 2>/dev/null || true
fi
if command -v systemctl >/dev/null 2>&1; then
    systemctl disable sddm.service 2>/dev/null || true
fi
if [ -f /etc/init.d/sddm ] && command -v update-rc.d >/dev/null 2>&1; then
    update-rc.d -f sddm remove 2>/dev/null || true
    rm -f /etc/init.d/sddm
fi
rm -rf /etc/sddm.conf /etc/sddm.conf.d 2>/dev/null || true
if [ -x /usr/sbin/lightdm ]; then
    mkdir -p /etc/X11
    echo "/usr/sbin/lightdm" > /etc/X11/default-display-manager
    chmod 0644 /etc/X11/default-display-manager
    if command -v systemctl >/dev/null 2>&1; then
        systemctl enable lightdm.service 2>/dev/null || true
    fi
    for _lu in /usr/lib/systemd/system/lightdm.service /lib/systemd/system/lightdm.service; do
        if [ -f "$_lu" ]; then
            ln -sf "$_lu" /etc/systemd/system/display-manager.service
            break
        fi
    done
    unset _lu
fi

# AyazDE'yi her koşulda varsayılan oturum (LightDM + x-session-manager) olarak kilitle
if [ -x /usr/local/sbin/ankora-ensure-default-session ]; then
    /usr/local/sbin/ankora-ensure-default-session || true
fi

# /var/lib/ankora dizinini kurulu kullanici (sudo grubu) icin erisilebilir yap
if [ -d /var/lib/ankora ]; then
    chown root:sudo /var/lib/ankora 2>/dev/null || true
    chmod 0770 /var/lib/ankora 2>/dev/null || true
fi

# Ayaz-only tty1 getty autologin varsa normal getty'ye dondur
if [ -f /etc/inittab ] && grep -q -- '--autologin ankora' /etc/inittab 2>/dev/null; then
    sed -i 's|--autologin ankora ||g' /etc/inittab 2>/dev/null || true
fi

# 3. Kurulu sistem isaretini yaz, canli kurulum kisayollarini ve Calamares'i kaldir
mkdir -p /etc/ankora
printf 'installed=1\n' > /etc/ankora/installed
chmod 0644 /etc/ankora/installed

rm -f /etc/skel/Masaüstü/ankora-install.desktop \
      /etc/skel/Desktop/ankora-install.desktop \
      /home/*/Masaüstü/ankora-install.desktop \
      /home/*/Desktop/ankora-install.desktop \
      /home/*/.local/share/applications/ankora-install.desktop \
      /home/*/.local/share/applications/ankora-installer.desktop \
      /usr/share/applications/ankora-install.desktop \
      /usr/share/applications/ankora-installer.desktop \
      /usr/share/applications/calamares.desktop 2>/dev/null || true
dpkg --purge calamares calamares-settings-debian 2>/dev/null || true

# 4. Canli kullanici 'ankora' disinda yeni kullanici olusturulduysa canli hesabi temizle
OTHER_USERS=$(awk -F: '$3 >= 1000 && $3 < 65000 && $1 != "ankora" { print $1 }' /etc/passwd 2>/dev/null || true)
if [ -n "$OTHER_USERS" ] && id ankora >/dev/null 2>&1; then
    deluser --remove-home ankora >/dev/null 2>&1 || userdel -r ankora >/dev/null 2>&1 || true
fi

# 5. Ankora KDE masaüstü bileşenlerini (/etc/ankora/kde-widgets.conf) varsayılan açık koru
mkdir -p /etc/ankora
cat << 'KDEW_ON' > /etc/ankora/kde-widgets.conf
# Ankora Linux - KDE Plasma 6 Masaustu Bilesenleri
ANKORA_KDE_CLOCK_WIDGET=1
ANKORA_KDE_NOWPLAYING_WIDGET=1
KDEW_ON
chmod 0644 /etc/ankora/kde-widgets.conf

# 6. Ankora marka kimligi (merkezi base-files kaynagindan otomatik esitleme)
if [ -x /usr/local/sbin/ankora-sync-base-files ]; then
    /usr/local/sbin/ankora-sync-base-files --quiet || true
elif [ -f /etc/ankora/version ]; then
    ANKORA_VER=$(tr -d '[:space:]\r' < /etc/ankora/version)
    if [ -n "$ANKORA_VER" ]; then
        cat << OSREL > /etc/os-release
PRETTY_NAME="Ankora Linux ${ANKORA_VER} (Spark)"
NAME="Ankora Linux"
VERSION_ID="${ANKORA_VER}"
VERSION="${ANKORA_VER} (Spark)"
VERSION_CODENAME=spark
ID=ankora
ID_LIKE=debian
HOME_URL="https://ankora-linux.github.io/"
SUPPORT_URL="https://github.com/Ankora-Linux/Ankora/issues"
BUG_REPORT_URL="https://github.com/Ankora-Linux/Ankora/issues"
OSREL
        chmod 0644 /etc/os-release
        [ -d /usr/lib ] && cp -f /etc/os-release /usr/lib/os-release 2>/dev/null || true
        printf 'Ankora Linux %s (Spark) \\n \\l\n\n' "$ANKORA_VER" > /etc/issue
        printf 'Ankora Linux %s (Spark)\n' "$ANKORA_VER" > /etc/issue.net
        chmod 0644 /etc/issue /etc/issue.net
    fi
fi

# 7. Canli sistem paketlerini temizle, Ankora GRUB/Plymouth temasi ve initramfs yenile
dpkg --purge live-boot live-boot-initramfs-tools live-config live-config-systemd live-config-sysvinit 2>/dev/null || true
rm -f /etc/rcS.d/S*live-config* /etc/init.d/live-config* /etc/systemd/system/getty@tty1.service.d/autologin.conf 2>/dev/null || true

if [ -f /usr/share/ayaz/grub-theme-ankora/theme.txt ]; then
    mkdir -p /boot/grub/themes/ankora
    cp -f /usr/share/ayaz/grub-theme-ankora/theme.txt /boot/grub/themes/ankora/theme.txt
    if [ -f /usr/share/ayaz/grub-theme-ankora/bg.png ]; then
        cp -f /usr/share/ayaz/grub-theme-ankora/bg.png /boot/grub/themes/ankora/bg.png
    fi
fi
if [ -f /etc/default/grub ]; then
    if grep -q '^GRUB_DISTRIBUTOR=' /etc/default/grub; then
        sed -i 's|^GRUB_DISTRIBUTOR=.*|GRUB_DISTRIBUTOR="Ankora Linux"|' /etc/default/grub
    else
        echo 'GRUB_DISTRIBUTOR="Ankora Linux"' >> /etc/default/grub
    fi
fi
if command -v plymouth-set-default-theme >/dev/null 2>&1; then
    plymouth-set-default-theme ankora >/dev/null 2>&1 || true
fi
if command -v update-initramfs >/dev/null 2>&1; then
    update-initramfs -u -k all >/dev/null 2>&1 || true
fi
if [ -x /usr/local/sbin/ankora-grub-mkconfig ]; then
    /usr/local/sbin/ankora-grub-mkconfig -o /boot/grub/grub.cfg >/dev/null 2>&1 || true
elif command -v update-grub >/dev/null 2>&1; then
    update-grub >/dev/null 2>&1 || true
fi

# 8. Canli-only live-config isaretlerini temizle ve kurulum dilini esitle
rm -rf /var/lib/live/config 2>/dev/null || true

# Calamares'te secilen kurulum dilini (tr_TR.UTF-8 veya en_US.UTF-8) tum katmanlara isle
_INST_LANG=""
if [ -r /etc/default/locale ]; then
    _INST_LANG="$(sed -n 's/^LANG=//p' /etc/default/locale | head -n 1 | tr -d '"' | tr -d "'" | tr -d '\r' || true)"
fi
case "${_INST_LANG:-}" in
    en_US.UTF-8)
        cat << 'LOC_EN' > /etc/default/locale
LANG=en_US.UTF-8
LANGUAGE=en_US:en
LOC_EN
        chmod 0644 /etc/default/locale
        cp -f /etc/default/locale /etc/locale.conf 2>/dev/null || true
        for _u_name in $(awk -F: '$3 >= 1000 && $3 < 65000 && $1 != "ankora" { print $1 }' /etc/passwd 2>/dev/null || true); do
            _u_home="$(getent passwd "$_u_name" 2>/dev/null | cut -d: -f6 || true)"
            if [ -n "$_u_home" ] && [ -d "$_u_home" ]; then
                mkdir -p "$_u_home/.config/ankora" 2>/dev/null || true
                printf 'LANG=en_US.UTF-8\nLANGUAGE=en_US:en\n' > "$_u_home/.config/ankora/locale.env"
                chown -R "${_u_name}:${_u_name}" "$_u_home/.config/ankora" 2>/dev/null || true
                chmod 0644 "$_u_home/.config/ankora/locale.env" 2>/dev/null || true
            fi
        done
        unset _u_name _u_home
        ;;
    tr_TR.UTF-8)
        sed -i '/^LC_ALL=/d' /etc/default/locale 2>/dev/null || true
        cp -f /etc/default/locale /etc/locale.conf 2>/dev/null || true
        ;;
esac
unset _INST_LANG

# 9. Kurulu sistemde systemd servislerini, UFW duvarini ve /etc/resolv.conf sagligini garantiye al
if [ -f /etc/ufw/ufw.conf ]; then
    if grep -q '^ENABLED=' /etc/ufw/ufw.conf 2>/dev/null; then
        sed -i 's/^ENABLED=.*/ENABLED=yes/' /etc/ufw/ufw.conf 2>/dev/null || true
    else
        printf 'ENABLED=yes\n' >> /etc/ufw/ufw.conf 2>/dev/null || true
    fi
fi
if command -v systemctl >/dev/null 2>&1; then
    systemctl enable NetworkManager.service systemd-timesyncd.service ankora-zram.service ankora-mem-tune.service ankora-power.service earlyoom.service cups.socket ufw.service 2>/dev/null || true
    systemctl disable cups.service NetworkManager-wait-online.service 2>/dev/null || true
fi
if [ -x /etc/init.d/network-manager ] && command -v update-rc.d >/dev/null 2>&1; then
    update-rc.d network-manager defaults >/dev/null 2>&1 || true
fi
if [ -L /etc/resolv.conf ] && [ ! -e /etc/resolv.conf ]; then
    rm -f /etc/resolv.conf 2>/dev/null || true
fi
if [ ! -s /etc/resolv.conf ]; then
    printf 'nameserver 1.1.1.1\nnameserver 8.8.8.8\n' > /etc/resolv.conf 2>/dev/null || true
    chmod 0644 /etc/resolv.conf 2>/dev/null || true
fi

exit 0
