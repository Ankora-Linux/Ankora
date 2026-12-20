#!/bin/bash
# ==============================================================================
# Ankora Linux: Windows (.exe / .msi) Uyumluluk ve Geçiş Rehberi
# Yerel Linux eşdeğerini önerir; kullanıcı isterse kurulu Wine/Bottles katmanı
# üzerinden doğrudan çalıştırma veya Oyun & Windows Merkezi'ni açma seçeneği sunar.
# ==============================================================================
set -u

FILE_PATH="${1:-}"
BASENAME="$(basename -- "${FILE_PATH:-uygulama.exe}")"
LOWER="${BASENAME,,}"

ALT_NAME=""
TARGET_APP="store"
HAS_KNOWN_ALT=1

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
    *) ALT_NAME="Oyun & Windows Uyumluluk Merkezi (Wine 32/64-bit / Bottles)"; TARGET_APP="gaming-hub"; HAS_KNOWN_ALT=0 ;;
esac

HAS_WINE=0
if command -v wine >/dev/null 2>&1 && [ -x /usr/local/bin/ankora-win-runner ]; then
    HAS_WINE=1
fi
HAS_BOTTLES=0
if command -v flatpak >/dev/null 2>&1 && flatpak info com.usebottles.bottles >/dev/null 2>&1; then
    HAS_BOTTLES=1
fi

run_with_wine() {
    if [ -n "$FILE_PATH" ] && [ -f "$FILE_PATH" ] && [ "$HAS_WINE" = "1" ]; then
        nohup /usr/local/bin/ankora-win-runner "$FILE_PATH" >/dev/null 2>&1 &
        exit 0
    fi
}

run_with_bottles() {
    if [ "$HAS_BOTTLES" = "1" ]; then
        nohup flatpak run com.usebottles.bottles >/dev/null 2>&1 &
        exit 0
    fi
}

open_ankora_center() {
    if [ -x /usr/bin/ayaz-de ]; then
        nohup /usr/bin/ayaz-de --app="$TARGET_APP" >/dev/null 2>&1 &
    fi
    exit 0
}

if [ "$HAS_WINE" = "1" ] && [ -n "${DISPLAY:-}" ]; then
    if [ "$HAS_KNOWN_ALT" = "1" ]; then
        MSG="$(printf "'%s' bir Windows dosyasıdır.\n\nÖnerilen yerel Ankora alternatifi:\n• %s\n\nYine de Wine ile çalıştırmak veya alternatif için Ankora merkezini açmak ister misiniz?" "$BASENAME" "$ALT_NAME")"
    else
        MSG="$(printf "'%s' bir Windows uygulamasıdır.\n\nSistemde Wine hazır. İzole Ankora Wine ortamında doğrudan çalıştırabilir veya Oyun & Windows Merkezi'ni açabilirsiniz." "$BASENAME")"
    fi
    if command -v kdialog >/dev/null 2>&1; then
        kdialog --title "Ankora Windows Uyumluluk Rehberi" \
            --yes-label "Wine ile Çalıştır" \
            --no-label "Ankora Merkezini Aç" \
            --cancel-label "İptal" \
            --yesnocancel "$MSG"
        RC=$?
        [ "$RC" -eq 0 ] && run_with_wine
        [ "$RC" -eq 1 ] && open_ankora_center
        exit 0
    elif command -v zenity >/dev/null 2>&1; then
        ZEN_OUT=""
        ZEN_RC=0
        ZEN_OUT="$(zenity --question --no-markup --title="Ankora Windows Uyumluluk Rehberi" --width=460 \
            --ok-label="Wine ile Çalıştır" --cancel-label="İptal" \
            --extra-button="Ankora Merkezini Aç" \
            --text="$MSG")" || ZEN_RC=$?
        if [ "$ZEN_RC" -eq 0 ]; then
            run_with_wine
        elif [ "$ZEN_OUT" = "Ankora Merkezini Aç" ]; then
            open_ankora_center
        fi
        exit 0
    else
        if command -v notify-send >/dev/null 2>&1; then
            notify-send -a "Ankora Windows Rehberi" "Windows Dosyası Algılandı: ${BASENAME}" "Onay penceresi bulunamadı; güvenlik nedeniyle otomatik çalıştırılmadı." 2>/dev/null || true
        fi
        exit 0
    fi
fi

MSG="$(printf "'%s' bir Windows kurulum dosyasıdır.\n\nÖnerilen güvenli Ankora yolu:\n• %s\n\nWindows uygulamalarını çalıştırmak için Oyun & Windows Merkezi'nden Wine/Bottles kurabilirsiniz. Şimdi açmak ister misiniz?" "$BASENAME" "$ALT_NAME")"

OPEN_NOW=0
if command -v kdialog >/dev/null 2>&1 && [ -n "${DISPLAY:-}" ]; then
    if kdialog --title "Ankora Windows Uyumluluk Rehberi" --yesno "$MSG"; then
        OPEN_NOW=1
    fi
elif command -v zenity >/dev/null 2>&1 && [ -n "${DISPLAY:-}" ]; then
    if zenity --question --no-markup --title="Ankora Windows Uyumluluk Rehberi" --width=460 --text="$MSG"; then
        OPEN_NOW=1
    fi
else
    if command -v notify-send >/dev/null 2>&1; then
        notify-send -a "Ankora Windows Rehberi" "Windows Dosyası Algılandı: ${BASENAME}" "Önerilen: ${ALT_NAME}" 2>/dev/null || true
    fi
    OPEN_NOW=0
fi

if [ "$OPEN_NOW" = "1" ]; then
    if [ "$HAS_BOTTLES" = "1" ] && [ "$HAS_KNOWN_ALT" = "0" ]; then
        run_with_bottles
    fi
    open_ankora_center
fi
exit 0
