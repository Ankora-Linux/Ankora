#!/bin/sh
# Ankora Linux 5.0 (Bora) - Calamares kurulum sonrasi temizlik ve profil yapilandirmasi
set -e

# 1. Canli oturuma ozel parolasiz sudo kuralini kaldir
rm -f /etc/sudoers.d/ankora

# 2. Canli oturum otomatik girisini kaldir (kurulu sistemde LightDM giris ekrani acilir)
if [ -f /etc/lightdm/lightdm.conf.d/50-ankora.conf ]; then
    sed -i -E '/^(autologin-user|autologin-user-timeout|autologin-session)=/d' \
        /etc/lightdm/lightdm.conf.d/50-ankora.conf 2>/dev/null || true
fi

# Ayaz-only tty1 getty autologin varsa normal getty'ye dondur
if [ -f /etc/inittab ] && grep -q -- '--autologin ankora' /etc/inittab 2>/dev/null; then
    sed -i 's|--autologin ankora ||g' /etc/inittab 2>/dev/null || true
fi

# 3. Canli kurulum kisayollarini kurulu sistemden temizle
rm -f /etc/skel/Masaüstü/ankora-install.desktop \
      /home/*/Masaüstü/ankora-install.desktop \
      /usr/share/applications/ankora-install.desktop 2>/dev/null || true

# 4. Canli kullanici 'ankora' disinda yeni kullanici olusturulduysa canli hesabi temizle
OTHER_USERS=$(awk -F: '$3 >= 1000 && $3 < 65000 && $1 != "ankora" { print $1 }' /etc/passwd 2>/dev/null || true)
if [ -n "$OTHER_USERS" ] && id ankora >/dev/null 2>&1; then
    deluser --remove-home ankora >/dev/null 2>&1 || userdel -r ankora >/dev/null 2>&1 || true
fi

# 5. KDE Modern Widget Paketi secildiyse widget yapilandirmasini etkinlestir, secilmediyse kapat
mkdir -p /etc/ankora
if dpkg-query -W -f='${Status}\n' plasma-widgets-addons 2>/dev/null | grep -q "install ok installed"; then
    cat << 'KDEW_ON' > /etc/ankora/kde-widgets.conf
# Ankora Linux - Istege Bagli KDE Plasma 6 Masaustu Bilesenleri
ANKORA_KDE_CLOCK_WIDGET=1
ANKORA_KDE_NOWPLAYING_WIDGET=1
KDEW_ON
else
    cat << 'KDEW_OFF' > /etc/ankora/kde-widgets.conf
# Ankora Linux - Istege Bagli KDE Plasma 6 Masaustu Bilesenleri
ANKORA_KDE_CLOCK_WIDGET=0
ANKORA_KDE_NOWPLAYING_WIDGET=0
KDEW_OFF
fi
chmod 0644 /etc/ankora/kde-widgets.conf

# 6. Ankora marka kimligi (/etc/os-release, /etc/issue, /etc/issue.net)
ANKORA_VER="5.0.0"
if [ -f /etc/ankora/version ]; then
    ANKORA_VER=$(tr -d '[:space:]' < /etc/ankora/version)
    [ -n "$ANKORA_VER" ] || ANKORA_VER="5.0.0"
fi
cat << OSREL > /etc/os-release
PRETTY_NAME="Ankora Linux ${ANKORA_VER} (Bora)"
NAME="Ankora Linux"
VERSION_ID="${ANKORA_VER}"
VERSION="${ANKORA_VER} (Bora)"
VERSION_CODENAME=bora
ID=ankora
ID_LIKE=debian
HOME_URL="https://github.com/Ankora-Linux/Ankora"
SUPPORT_URL="https://github.com/Ankora-Linux/Ankora/issues"
BUG_REPORT_URL="https://github.com/Ankora-Linux/Ankora/issues"
OSREL
chmod 0644 /etc/os-release
printf 'Ankora Linux %s (Bora) \\n \\l\n\n' "$ANKORA_VER" > /etc/issue
printf 'Ankora Linux %s (Bora)\n' "$ANKORA_VER" > /etc/issue.net
chmod 0644 /etc/issue /etc/issue.net

# 7. Ankora GRUB temasi ve Plymouth temasi
if [ -f /usr/share/ayaz/grub-theme-ankora/theme.txt ]; then
    mkdir -p /boot/grub/themes/ankora
    cp -f /usr/share/ayaz/grub-theme-ankora/theme.txt /boot/grub/themes/ankora/theme.txt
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
if command -v update-grub >/dev/null 2>&1; then
    update-grub >/dev/null 2>&1 || true
fi

# 8. Canli-only live-config isaretlerini temizle
rm -rf /var/lib/live/config 2>/dev/null || true

exit 0
