#!/bin/bash
# ==============================================================================
# Ankora Linux — Çift Tık Yerel .deb Paket Kurucu (ankora-deb-installer)
# İndirilen .deb paketlerinin bilgisini gösterir ve kullanıcı onayıyla
# pkexec üzerinden güvenli ayaz-pkg-helper install-deb-file akışını çalıştırır.
# ==============================================================================
set -u

DEB_INPUT="${1:-}"
if [ -z "$DEB_INPUT" ]; then
    echo "Kullanım: ankora-deb-installer <dosya.deb>" >&2
    exit 1
fi

notify_msg() {
    local title="$1" body="$2"
    if command -v notify-send >/dev/null 2>&1; then
        notify-send -a "Ankora Paket Kurucu" "$title" "$body" 2>/dev/null || true
    fi
}

if [ -L "$DEB_INPUT" ]; then
    notify_msg "Güvenlik Uyarısı" "Sembolik bağ üzerinden .deb paketi kurulamaz."
    exit 2
fi

REAL_DEB="$(readlink -f -- "$DEB_INPUT" 2>/dev/null || true)"
if [ -z "$REAL_DEB" ] || [ ! -f "$REAL_DEB" ] || [[ "${REAL_DEB,,}" != *.deb ]]; then
    notify_msg "Geçersiz Paket" "Seçilen dosya geçerli bir .deb paketi değil."
    exit 2
fi

if ! dpkg-deb -I "$REAL_DEB" >/dev/null 2>&1; then
    notify_msg "Bozuk Paket" "Bu .deb dosyası okunamadı veya hasarlı."
    exit 3
fi

PKG_NAME="$(dpkg-deb -f "$REAL_DEB" Package 2>/dev/null || basename "$REAL_DEB")"
PKG_VER="$(dpkg-deb -f "$REAL_DEB" Version 2>/dev/null || echo '?')"
PKG_DESC="$(dpkg-deb -f "$REAL_DEB" Description 2>/dev/null | head -n 1 || echo 'Debian yazılım paketi')"

CONFIRM_TEXT="$(printf 'Paket: %s (%s)\nAçıklama: %s\n\nBu yerel paketi Ankora Linux sisteminize kurmak istiyor musunuz?' "$PKG_NAME" "$PKG_VER" "$PKG_DESC")"

CONFIRMED=0
if command -v kdialog >/dev/null 2>&1 && [ -n "${DISPLAY:-}" ]; then
    if kdialog --title "Ankora Paket Kurucu" --yesno "$CONFIRM_TEXT"; then
        CONFIRMED=1
    fi
elif command -v zenity >/dev/null 2>&1 && [ -n "${DISPLAY:-}" ]; then
    if zenity --question --no-markup --title="Ankora Paket Kurucu" --width=420 --text="$CONFIRM_TEXT"; then
        CONFIRMED=1
    fi
elif command -v xterm >/dev/null 2>&1 && [ -n "${DISPLAY:-}" ]; then
    exec xterm -T "Ankora Paket Kurucu - ${PKG_NAME}" -e /bin/bash -c '
        printf "Paket   : %s (%s)\n" "$1" "$2"
        printf "Açıklama: %s\n\n" "$3"
        read -r -p "Kurulumu başlatmak için [E/h]: " ans
        case "${ans:-E}" in
            E|e|Y|y|"")
                pkexec /usr/local/bin/ayaz-pkg-helper install-deb-file "$4"
                rc=$?
                printf "\nİşlem kodu: %s — kapatmak için Enter tuşuna basın..." "$rc"
                read -r _
                exit "$rc"
                ;;
        esac
    ' _ "$PKG_NAME" "$PKG_VER" "$PKG_DESC" "$REAL_DEB"
else
    notify_msg "Onay Aracı Bulunamadı" "Güvenlik nedeniyle onay penceresi olmadan yerel .deb paketi kurulamaz."
    exit 1
fi

if [ "$CONFIRMED" != "1" ]; then
    exit 0
fi

notify_msg "Kurulum Başladı" "${PKG_NAME} (${PKG_VER}) kuruluyor..."
if pkexec /usr/local/bin/ayaz-pkg-helper install-deb-file "$REAL_DEB"; then
    notify_msg "Kurulum Tamamlandı" "${PKG_NAME} (${PKG_VER}) başarıyla kuruldu."
    exit 0
else
    notify_msg "Kurulum Başarısız" "${PKG_NAME} kurulamadı; yetki veya bağımlılık hatası olabilir."
    exit 4
fi
