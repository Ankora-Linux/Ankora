#!/bin/bash
# ==============================================================================
# Ankora Linux - Calamares Tarayici Secimi Kurulum ve Varsayilan Ayar Betigi
# Desteklenen secimler: brave | brave-origin | chrome | firefox | zen
# Cevrimdisi veya ag kesintisi durumunda Calamares kurulumunu asla bozmaz;
# yerlesik brave-browser guvenli yedek olarak korunur.
# ==============================================================================
set -uo pipefail

export DEBIAN_FRONTEND=noninteractive
export LC_ALL=C
export LANG=C

RAW_CHOICE="${1:-brave}"
case "$RAW_CHOICE" in
    brave|brave-origin|chrome|firefox|zen)
        CHOICE="$RAW_CHOICE"
        ;;
    *)
        CHOICE="brave"
        ;;
esac

mkdir -p /etc/ankora
printf '%s\n' "$CHOICE" > /etc/ankora/selected-browser
chmod 0644 /etc/ankora/selected-browser

record_status() {
    printf '%s\n' "$1" > /etc/ankora/browser-install-status
    chmod 0644 /etc/ankora/browser-install-status
}

ensure_apt_basics() {
    mkdir -p /var/lib/apt/lists/partial /var/cache/apt/archives/partial /var/lib/dpkg/updates /tmp /var/tmp 2>/dev/null || true
    chmod 1777 /tmp /var/tmp 2>/dev/null || true
    chmod 0644 /usr/share/keyrings/*.gpg /usr/share/keyrings/*.pgp /usr/share/keyrings/*.asc 2>/dev/null || true
}

check_connectivity() {
    local url
    for url in \
        "https://deb.devuan.org/merged/dists/excalibur/InRelease" \
        "https://brave-browser-apt-release.s3.brave.com/brave-browser.sources" \
        "https://dl.flathub.org/repo/flathub.flatpakrepo"; do
        if command -v curl >/dev/null 2>&1; then
            if curl -4 -fsSI --proto '=https' --tlsv1.2 --connect-timeout 5 --max-time 8 "$url" >/dev/null 2>&1 \
                || curl -fsSI --proto '=https' --tlsv1.2 --connect-timeout 5 --max-time 8 "$url" >/dev/null 2>&1; then
                return 0
            fi
        fi
    done
    return 1
}

safe_apt_update_all() {
    ensure_apt_basics
    apt-get \
        -o DPkg::Lock::Timeout=30 \
        -o Acquire::Retries=3 \
        -o Acquire::ForceIPv4=true \
        -o Acquire::http::Timeout=25 \
        -o Acquire::https::Timeout=25 \
        update -qq >/dev/null 2>&1
}

safe_apt_install() {
    ensure_apt_basics
    apt-get \
        -o DPkg::Lock::Timeout=30 \
        -o Acquire::Retries=3 \
        -o Acquire::ForceIPv4=true \
        -o Acquire::http::Timeout=25 \
        -o Acquire::https::Timeout=25 \
        -o APT::Keep-Downloaded-Packages=false \
        install -y --no-install-recommends "$@" >/dev/null 2>&1
}

ensure_brave_repo() {
    local key="/usr/share/keyrings/brave-browser-archive-keyring.gpg"
    local src="/etc/apt/sources.list.d/brave-browser-release.sources"
    local base="https://brave-browser-apt-release.s3.brave.com"

    mkdir -p /usr/share/keyrings /etc/apt/sources.list.d
    if [ ! -s "$key" ]; then
        curl -fsSL --proto '=https' --tlsv1.2 --retry 2 --max-time 25 \
            -o "$key" "${base}/brave-browser-archive-keyring.gpg" || return 1
    fi
    chmod 0644 "$key"
    rm -f /etc/apt/sources.list.d/brave-browser-release.list /etc/apt/sources.list.d/brave-browser.sources 2>/dev/null || true

    if [ ! -s "$src" ]; then
        cat << 'BRAVESRC' > "$src"
Types: deb
URIs: https://brave-browser-apt-release.s3.brave.com
Suites: stable
Components: main
Architectures: amd64
Signed-By: /usr/share/keyrings/brave-browser-archive-keyring.gpg
BRAVESRC
    fi
    chmod 0644 "$src"
    return 0
}

ensure_chrome_repo() {
    local key="/usr/share/keyrings/google-chrome.asc"
    local src="/etc/apt/sources.list.d/google-chrome.sources"
    local tpl="/usr/share/ankora/apt-sources/google-chrome.sources"
    local tmp_pub

    mkdir -p /usr/share/keyrings /etc/apt/sources.list.d /etc/default
    # Google Chrome postinst betiginin cift .list kaynagi eklemesini engelle
    cat << 'CHROME_DEF' > /etc/default/google-chrome
repo_add_once="false"
repo_reenable_on_distupgrade="false"
CHROME_DEF
    chmod 0644 /etc/default/google-chrome

    if [ ! -s "$key" ] || ! grep -q "BEGIN PGP PUBLIC KEY BLOCK" "$key" 2>/dev/null; then
        tmp_pub=$(mktemp /tmp/google-chrome-key.XXXXXX.asc) || return 1
        if ! curl -fsSL --proto '=https' --tlsv1.2 --retry 2 --max-time 25 \
            -o "$tmp_pub" "https://dl.google.com/linux/linux_signing_key.pub"; then
            rm -f "$tmp_pub"
            return 1
        fi
        if ! grep -q "BEGIN PGP PUBLIC KEY BLOCK" "$tmp_pub" 2>/dev/null; then
            rm -f "$tmp_pub"
            return 1
        fi
        mv -f "$tmp_pub" "$key"
    fi
    [ -s "$key" ] || return 1
    chmod 0644 "$key"

    rm -f /etc/apt/sources.list.d/google-chrome.list 2>/dev/null || true
    if [ -s "$tpl" ]; then
        cp -f "$tpl" "$src"
    else
        cat << 'CHROMESRC' > "$src"
Types: deb
URIs: https://dl.google.com/linux/chrome/deb
Suites: stable
Components: main
Architectures: amd64
Signed-By: /usr/share/keyrings/google-chrome.asc
CHROMESRC
    fi
    chmod 0644 "$src"
    return 0
}

apply_default_browser() {
    local bin_path="$1"
    local desktop_id="$2"
    local mime_tmp u_name u_home u_grp f

    if [ -x "$bin_path" ] && command -v update-alternatives >/dev/null 2>&1; then
        update-alternatives --install /usr/bin/x-www-browser x-www-browser "$bin_path" 220 >/dev/null 2>&1 || true
        update-alternatives --set x-www-browser "$bin_path" >/dev/null 2>&1 || true
        update-alternatives --install /usr/bin/gnome-www-browser gnome-www-browser "$bin_path" 220 >/dev/null 2>&1 || true
        update-alternatives --set gnome-www-browser "$bin_path" >/dev/null 2>&1 || true
    fi

    mime_tmp=$(mktemp /tmp/ankora-mimeapps.XXXXXX) || return 0
    cat << MIME_EOF > "$mime_tmp"
[Default Applications]
x-scheme-handler/http=${desktop_id}
x-scheme-handler/https=${desktop_id}
text/html=${desktop_id}
application/xhtml+xml=${desktop_id}
MIME_EOF

    mkdir -p /etc/xdg /usr/share/applications /etc/skel/.config
    cp -f "$mime_tmp" /etc/xdg/mimeapps.list
    cp -f "$mime_tmp" /usr/share/applications/mimeapps.list
    cp -f "$mime_tmp" /etc/skel/.config/mimeapps.list
    chmod 0644 /etc/xdg/mimeapps.list /usr/share/applications/mimeapps.list /etc/skel/.config/mimeapps.list

    while IFS= read -r u_name; do
        [ -n "$u_name" ] || continue
        u_home=$(getent passwd "$u_name" 2>/dev/null | cut -d: -f6 || true)
        [ -n "$u_home" ] && [ -d "$u_home" ] || continue
        u_grp=$(id -gn "$u_name" 2>/dev/null || printf '%s' "$u_name")
        mkdir -p "${u_home}/.config" 2>/dev/null || continue
        cp -f "$mime_tmp" "${u_home}/.config/mimeapps.list" 2>/dev/null || true
        chown "${u_name}:${u_grp}" "${u_home}/.config/mimeapps.list" 2>/dev/null || true
        chmod 0644 "${u_home}/.config/mimeapps.list" 2>/dev/null || true
    done < <(awk -F: '$3 >= 1000 && $3 < 65000 { print $1 }' /etc/passwd 2>/dev/null || true)

    rm -f "$mime_tmp"

    # Xfce ve KDE sablonlarindaki tarayici kisayolini secilen tarayiciyla esitle
    if [ "$desktop_id" != "brave-browser.desktop" ]; then
        for f in \
            /usr/share/ankora/xfce/whiskermenu-1.rc \
            /etc/skel/.config/xfce4/panel/whiskermenu-1.rc \
            /usr/share/ayaz/ankora-kde-layout.js; do
            if [ -f "$f" ]; then
                sed -i "s|brave-browser\.desktop|${desktop_id}|g" "$f" 2>/dev/null || true
            fi
        done
    fi
}

cleanup_unused_brave_default() {
    # Yalnizca kullanicinin sectigi alternatif tarayici basariyla kurulduktan sonra
    # canli ISO'daki yerlesik brave-browser paketini kaldirir.
    if dpkg -s brave-browser >/dev/null 2>&1; then
        apt-get -o DPkg::Lock::Timeout=30 purge -y brave-browser >/dev/null 2>&1 || true
        apt-get -o DPkg::Lock::Timeout=30 autoremove -y >/dev/null 2>&1 || true
    fi
    apt-get clean >/dev/null 2>&1 || true
}

fallback_keep_brave() {
    echo "[UYARI] Secilen tarayici (${CHOICE}) cevrimdisi veya ag hatasi nedeniyle simdi kurulamadi; yerlesik Brave korunuyor." >&2
    if [ -x /usr/bin/brave-browser ]; then
        apply_default_browser "/usr/bin/brave-browser" "brave-browser.desktop"
    fi
    record_status "pending-offline:${CHOICE}"
    exit 0
}

case "$CHOICE" in
    brave)
        if [ ! -x /usr/bin/brave-browser ]; then
            if check_connectivity && ensure_brave_repo && safe_apt_update_all; then
                safe_apt_install brave-browser || true
            fi
        fi
        if [ -x /usr/bin/brave-browser ]; then
            apply_default_browser "/usr/bin/brave-browser" "brave-browser.desktop"
            record_status "installed:brave"
        else
            record_status "pending-offline:brave"
        fi
        ;;

    brave-origin)
        if [ ! -x /usr/bin/brave-origin ]; then
            if ! check_connectivity; then
                fallback_keep_brave
            fi
            if ! ensure_brave_repo || ! safe_apt_update_all || ! safe_apt_install brave-origin; then
                fallback_keep_brave
            fi
        fi
        if [ -x /usr/bin/brave-origin ]; then
            apply_default_browser "/usr/bin/brave-origin" "brave-origin.desktop"
            cleanup_unused_brave_default
            record_status "installed:brave-origin"
        else
            fallback_keep_brave
        fi
        ;;

    chrome)
        if [ ! -x /usr/bin/google-chrome-stable ] && [ ! -x /usr/bin/google-chrome ]; then
            if ! check_connectivity; then
                fallback_keep_brave
            fi
            if ! ensure_chrome_repo || ! safe_apt_update_all || ! safe_apt_install google-chrome-stable; then
                # Kurulum basarisizsa etkin olmayan ek kaynagi temiz birak
                rm -f /etc/apt/sources.list.d/google-chrome.sources /etc/apt/sources.list.d/google-chrome.list 2>/dev/null || true
                fallback_keep_brave
            fi
        fi
        rm -f /etc/apt/sources.list.d/google-chrome.list 2>/dev/null || true
        CHROME_BIN=""
        if [ -x /usr/bin/google-chrome-stable ]; then
            CHROME_BIN="/usr/bin/google-chrome-stable"
        elif [ -x /usr/bin/google-chrome ]; then
            CHROME_BIN="/usr/bin/google-chrome"
        fi
        if [ -n "$CHROME_BIN" ]; then
            apply_default_browser "$CHROME_BIN" "google-chrome.desktop"
            cleanup_unused_brave_default
            record_status "installed:chrome"
        else
            fallback_keep_brave
        fi
        ;;

    firefox)
        if [ ! -x /usr/bin/firefox-esr ]; then
            if ! check_connectivity; then
                fallback_keep_brave
            fi
            if ! safe_apt_update_all; then
                fallback_keep_brave
            fi
            if ! safe_apt_install firefox-esr firefox-esr-l10n-tr; then
                safe_apt_install firefox-esr || fallback_keep_brave
            fi
        fi
        if [ -x /usr/bin/firefox-esr ]; then
            apply_default_browser "/usr/bin/firefox-esr" "firefox-esr.desktop"
            cleanup_unused_brave_default
            record_status "installed:firefox"
        else
            fallback_keep_brave
        fi
        ;;

    zen)
        if ! command -v flatpak >/dev/null 2>&1; then
            fallback_keep_brave
        fi
        if ! flatpak info --system app.zen_browser.zen >/dev/null 2>&1; then
            if ! check_connectivity; then
                fallback_keep_brave
            fi
            if [ -s /usr/share/ayaz/flathub.flatpakrepo ]; then
                flatpak remote-add --system --if-not-exists flathub /usr/share/ayaz/flathub.flatpakrepo >/dev/null 2>&1 || true
            else
                flatpak remote-add --system --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo >/dev/null 2>&1 || true
            fi
            if ! env -u DBUS_SESSION_BUS_ADDRESS flatpak install --system --noninteractive -y flathub app.zen_browser.zen >/dev/null 2>&1; then
                fallback_keep_brave
            fi
        fi
        if flatpak info --system app.zen_browser.zen >/dev/null 2>&1; then
            cat << 'ZEN_WRAP' > /usr/local/bin/ankora-zen-browser
#!/bin/sh
exec flatpak run app.zen_browser.zen "$@"
ZEN_WRAP
            chmod 0755 /usr/local/bin/ankora-zen-browser
            apply_default_browser "/usr/local/bin/ankora-zen-browser" "app.zen_browser.zen.desktop"
            cleanup_unused_brave_default
            record_status "installed:zen"
        else
            fallback_keep_brave
        fi
        ;;
esac

apt-get clean >/dev/null 2>&1 || true
exit 0
