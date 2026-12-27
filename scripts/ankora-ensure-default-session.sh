#!/bin/sh
# ==============================================================================
# Ankora Linux — Varsayılan Oturum (AyazDE) ve LightDM Koruyucu
# Sistemde sonradan KDE Plasma veya Xfce kurulsa dahi LightDM görüntü yöneticisi
# ile AyazDE varsayılan oturumu korunur; kullanıcı oturum seçiciden dilediği
# zaman KDE veya Xfce'ye geçebilir.
# ==============================================================================
set -eu

[ -f /usr/share/xsessions/ayaz.desktop ] || exit 0

# 1. x-session-manager önceliğini AyazDE (100) olarak sabitle
if [ -x /usr/bin/ayaz-session ] && command -v update-alternatives >/dev/null 2>&1; then
    update-alternatives --install /usr/bin/x-session-manager x-session-manager /usr/bin/ayaz-session 100 >/dev/null 2>&1 || true
    update-alternatives --set x-session-manager /usr/bin/ayaz-session >/dev/null 2>&1 || true
fi

# 2. LightDM'i varsayılan görüntü yöneticisi olarak koru (SDDM servisini etkisizleştir)
if [ -x /usr/sbin/lightdm ]; then
    mkdir -p /etc/X11
    if [ "$(cat /etc/X11/default-display-manager 2>/dev/null || true)" != "/usr/sbin/lightdm" ]; then
        printf '/usr/sbin/lightdm\n' > /etc/X11/default-display-manager
        chmod 0644 /etc/X11/default-display-manager
    fi
    if command -v systemctl >/dev/null 2>&1; then
        systemctl disable sddm.service >/dev/null 2>&1 || true
        systemctl enable lightdm.service >/dev/null 2>&1 || true
    fi
    for _lu in /usr/lib/systemd/system/lightdm.service /lib/systemd/system/lightdm.service; do
        if [ -f "$_lu" ]; then
            ln -sf "$_lu" /etc/systemd/system/display-manager.service
            break
        fi
    done
    unset _lu
fi
if [ -f /etc/init.d/sddm ] && command -v update-rc.d >/dev/null 2>&1; then
    update-rc.d -f sddm remove >/dev/null 2>&1 || true
fi

# 3. LightDM varsayılan oturumunu AyazDE olarak kilitle
if [ -d /etc/lightdm ]; then
    mkdir -p /etc/lightdm/lightdm.conf.d
    cat << 'LDM_AYAZ_DEF' > /etc/lightdm/lightdm.conf.d/99-ankora-session.conf
[Seat:*]
greeter-session=lightdm-gtk-greeter
user-session=ayaz
LDM_AYAZ_DEF
    chmod 0644 /etc/lightdm/lightdm.conf.d/99-ankora-session.conf

    if [ -f /etc/lightdm/lightdm.conf ] && grep -qE '^[[:space:]]*user-session[[:space:]]*=' /etc/lightdm/lightdm.conf 2>/dev/null; then
        sed -i -E 's|^[[:space:]]*user-session[[:space:]]*=.*|user-session=ayaz|' /etc/lightdm/lightdm.conf 2>/dev/null || true
    fi

    # LightDM Ankora makyajını dış greeter çakışmalarından koru
    rm -f /usr/share/lightdm/lightdm-gtk-greeter.conf.d/*debian*.conf \
          /usr/share/lightdm/lightdm-gtk-greeter.conf.d/*devuan*.conf \
          /etc/lightdm/lightdm-gtk-greeter.conf.d/*debian*.conf \
          /etc/lightdm/lightdm-gtk-greeter.conf.d/*devuan*.conf 2>/dev/null || true
    if [ -f /usr/share/ankora/lightdm/50-ankora.conf ]; then
        mkdir -p /etc/lightdm/lightdm-gtk-greeter.conf.d
        cp -f /usr/share/ankora/lightdm/50-ankora.conf /etc/lightdm/lightdm-gtk-greeter.conf.d/50-ankora.conf 2>/dev/null || true
        cp -f /usr/share/ankora/lightdm/50-ankora.conf /etc/lightdm/lightdm-gtk-greeter.conf.d/99-ankora.conf 2>/dev/null || true
        cp -f /usr/share/ankora/lightdm/50-ankora.conf /etc/lightdm/lightdm-gtk-greeter.conf 2>/dev/null || true
        chmod 0644 /etc/lightdm/lightdm-gtk-greeter.conf.d/50-ankora.conf \
                   /etc/lightdm/lightdm-gtk-greeter.conf.d/99-ankora.conf \
                   /etc/lightdm/lightdm-gtk-greeter.conf 2>/dev/null || true
    fi
    if [ -f /usr/share/ankora/lightdm/gtk.css ] && id lightdm >/dev/null 2>&1; then
        _ldm_home="$(getent passwd lightdm 2>/dev/null | cut -d: -f6 || true)"
        [ -n "$_ldm_home" ] || _ldm_home="/var/lib/lightdm"
        mkdir -p "${_ldm_home}/.config/gtk-3.0" 2>/dev/null || true
        cp -f /usr/share/ankora/lightdm/gtk.css "${_ldm_home}/.config/gtk-3.0/gtk.css" 2>/dev/null || true
        if [ -f /usr/share/ankora/lightdm/settings.ini ]; then
            cp -f /usr/share/ankora/lightdm/settings.ini "${_ldm_home}/.config/gtk-3.0/settings.ini" 2>/dev/null || true
        fi
        chown -R lightdm:lightdm "${_ldm_home}/.config" 2>/dev/null || true
        unset _ldm_home
    fi
fi

# 4. Yeni kullanıcı şablonunda varsayılan oturumu AyazDE tut
if [ -d /etc/skel ]; then
    cat << 'SKEL_AYAZ_DMRC' > /etc/skel/.dmrc
[Desktop]
Session=ayaz
SKEL_AYAZ_DMRC
    chmod 0644 /etc/skel/.dmrc 2>/dev/null || true
fi

# 5. Ham Openbox kalıntılarını temizle ve KDE/Xfce oturum sarmalayıcılarını güncel tut
rm -f /usr/share/xsessions/openbox.desktop \
      /usr/share/xsessions/openbox-kde.desktop 2>/dev/null || true

if [ -x /usr/bin/kwin_wayland ] && [ -x /usr/bin/startplasma-wayland ] && [ -x /usr/local/bin/ankora-plasma-wayland ]; then
    for _kw in /usr/share/wayland-sessions/plasma*.desktop; do
        [ -f "$_kw" ] || continue
        sed -i -E 's|^Exec=.*|Exec=/usr/local/bin/ankora-plasma-wayland|' "$_kw" 2>/dev/null || true
    done
    unset _kw
else
    rm -f /usr/share/wayland-sessions/plasma*.desktop 2>/dev/null || true
fi

if [ -x /usr/bin/startplasma-x11 ] && [ -x /usr/local/bin/ankora-plasma-x11 ]; then
    for _kx in /usr/share/xsessions/plasmax11.desktop /usr/share/xsessions/plasma.desktop; do
        [ -f "$_kx" ] || continue
        sed -i -E 's|^Exec=.*|Exec=/usr/local/bin/ankora-plasma-x11|' "$_kx" 2>/dev/null || true
    done
    unset _kx
fi

if [ ! -x /usr/bin/labwc ]; then
    rm -f /usr/share/wayland-sessions/xfce*.desktop 2>/dev/null || true
fi

# Sonradan Xfce kurulursa Ankora alt panel ve pencere yöneticisi şablonlarını /etc/xdg/xfce4 içine yerleştir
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
    unset _xf_xml
fi

exit 0
