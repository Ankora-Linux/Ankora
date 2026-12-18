#!/bin/bash
# ==============================================================================
# Ankora Linux — Windows (.exe / .msi) Uygulama Geçiş Rehberi
# Bilinmeyen .exe dosyalarını doğrudan çalıştırmak yerine güvenli yerel Linux
# eşdeğerini önerir ve ilgili Ankora aracını (Yazılım veya Oyun Merkezi) açar.
# ==============================================================================
set -u

FILE_PATH="${1:-}"
BASENAME="$(basename -- "${FILE_PATH:-uygulama.exe}")"
LOWER="${BASENAME,,}"

ALT_NAME=""
TARGET_APP="store"

case "$LOWER" in
    *photoshop*) ALT_NAME="GIMP / Krita (yerel görüntü düzenleyici)" ;;
    *illustrator*) ALT_NAME="Inkscape (vektör çizim)" ;;
    *premiere*|*vegas*|*capcut*) ALT_NAME="Kdenlive (video düzenleyici)" ;;
    *office*|*word*|*excel*|*powerpoint*) ALT_NAME="LibreOffice (tam ofis paketi)" ;;
    *acrobat*|*foxit*) ALT_NAME="Evince / Okular (PDF okuyucu)" ;;
    *winrar*|*7z*|*7-zip*) ALT_NAME="Ark / 7zip (arşiv yöneticisi)" ;;
    *vscode*|*code*setup*) ALT_NAME="Visual Studio Code (yerel Linux sürümü)" ;;
    *notepad++*) ALT_NAME="Geany / Kate (kod düzenleyici)" ;;
    *rufus*|*balena*|*etcher*) ALT_NAME="Ankora USB Yazdırıcı (sistemde hazır)"; TARGET_APP="flasher" ;;
    *steam*|*epic*|*gog*|*battle.net*|*ea*app*) ALT_NAME="Ankora Oyun & Windows Merkezi (Proton / Heroic)"; TARGET_APP="gaming-hub" ;;
    *discord*) ALT_NAME="Discord (Flathub sürümü)" ;;
    *spotify*) ALT_NAME="Spotify (Flathub sürümü)" ;;
    *vlc*) ALT_NAME="VLC (yerel Linux paketi)" ;;
    *chrome*) ALT_NAME="Google Chrome / Brave (yerel tarayıcı)" ;;
    *) ALT_NAME="Yazılım Merkezi veya Oyun & Windows Merkezi (Wine/Bottles)"; TARGET_APP="gaming-hub" ;;
esac

MSG="'${BASENAME}' bir Windows kurulum dosyasıdır.\n\nÖnerilen güvenli Ankora alternatifi:\n• ${ALT_NAME}\n\nİlgili Ankora merkezini şimdi açmak ister misiniz?"

OPEN_NOW=0
if command -v kdialog >/dev/null 2>&1 && [ -n "${DISPLAY:-}" ]; then
    if kdialog --title "Ankora Windows Geçiş Rehberi" --yesno "$(printf '%b' "$MSG")"; then
        OPEN_NOW=1
    fi
elif command -v zenity >/dev/null 2>&1 && [ -n "${DISPLAY:-}" ]; then
    if zenity --question --title="Ankora Windows Geçiş Rehberi" --width=440 --text="$(printf '%b' "$MSG")"; then
        OPEN_NOW=1
    fi
else
    if command -v notify-send >/dev/null 2>&1; then
        notify-send -a "Ankora Geçiş Rehberi" "Windows Dosyası Algılandı: ${BASENAME}" "Önerilen alternatif: ${ALT_NAME}" 2>/dev/null || true
    fi
    OPEN_NOW=1
fi

if [ "$OPEN_NOW" = "1" ] && [ -x /usr/bin/ayaz-de ]; then
    nohup /usr/bin/ayaz-de --app="$TARGET_APP" >/dev/null 2>&1 &
fi
exit 0
