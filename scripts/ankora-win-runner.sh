#!/bin/bash
# ==============================================================================
# Ankora Linux 5.2 (Spark) — Windows Uygulama Kapsülü Çalıştırıcısı
# Her .exe / .msi uygulaması için izole Wine/Proton kapsülü oluşturur
# (~/.local/share/ankora/capsules/<slug>/prefix), oyunlarda DXVK/VKD3D +
# GameMode + MangoHud desteğini otomatik açar ve kaldırılınca artık bırakmaz.
# ==============================================================================
set -euo pipefail

CAPSULES_BASE="${HOME}/.local/share/ankora/capsules"
DEFAULT_PREFIX="${ANKORA_WINEPREFIX:-${HOME}/.local/share/ankora/wine-prefix}"
export WINEARCH="win64"
export WINEDEBUG="${WINEDEBUG:--all}"
export LANG="${LANG:-tr_TR.UTF-8}"

sanitize_slug() {
    printf '%s' "$1" | tr '[:upper:]' '[:lower:]' | sed -E 's/[^a-z0-9._-]+/-/g; s/^[._-]+//; s/[._-]+$//' | cut -c1-48
}

is_valid_slug() {
    local s="$1"
    [ -n "$s" ] && [ "$s" != "." ] && [ "$s" != ".." ] \
        && [[ "$s" != *".."* ]] && [[ "$s" != *"/"* ]] \
        && [[ "$s" =~ ^[a-z0-9][a-z0-9._-]{0,47}$ ]]
}

sync_wine_dpi() {
    local dpi=96
    if [ -r "$HOME/.config/ankora/display-scale.conf" ]; then
        local saved
        saved="$(sed -n 's/^DPI=//p' "$HOME/.config/ankora/display-scale.conf" | head -n 1 | tr -cd '0-9')"
        if [ -n "$saved" ] && [ "$saved" -ge 72 ] 2>/dev/null && [ "$saved" -le 240 ] 2>/dev/null; then
            dpi="$saved"
        fi
    fi
    if [ "$dpi" -ne 96 ] && command -v wine >/dev/null 2>&1; then
        wine reg add 'HKEY_CURRENT_USER\Control Panel\Desktop' /v LogPixels /t REG_DWORD /d "$dpi" /f >/dev/null 2>&1 || true
    fi
}

init_prefix_if_needed() {
    local pdir="$1"
    local is_game="${2:-0}"
    export WINEPREFIX="$pdir"
    mkdir -p "$pdir"
    if [ ! -f "$pdir/system.reg" ]; then
        if command -v wineboot >/dev/null 2>&1; then
            wineboot --init >/dev/null 2>&1 || true
        fi
        sync_wine_dpi
        if [ "$is_game" = "1" ]; then
            if command -v setup_dxvk >/dev/null 2>&1; then
                setup_dxvk install >/dev/null 2>&1 || true
            elif command -v winetricks >/dev/null 2>&1; then
                winetricks -q dxvk >/dev/null 2>&1 || true
            fi
        fi
    fi
}

write_capsule_meta() {
    local cdir="$1" slug="$2" app_name="$3" exe_path="$4" is_game="$5"
    local now_ts
    now_ts="$(date -u +%Y-%m-%dT%H:%M:%SZ 2>/dev/null || echo unknown)"
    mkdir -p "$cdir"
    if command -v python3 >/dev/null 2>&1; then
        python3 - "$cdir/capsule.json" "$slug" "$app_name" "$exe_path" "$is_game" "$now_ts" <<'PYMETA'
import json, sys
out, slug, name, exe, is_game, ts = sys.argv[1:7]
data = {
    "slug": slug,
    "name": name,
    "exe_path": exe,
    "game_mode": is_game == "1",
    "dxvk": is_game == "1",
    "updated_at": ts,
}
with open(out, "w", encoding="utf-8") as fh:
    json.dump(data, fh, ensure_ascii=False, indent=2)
PYMETA
    else
        printf '{"slug":"%s","name":"%s","game_mode":%s,"updated_at":"%s"}\n' \
            "$slug" "$slug" "$([ "$is_game" = "1" ] && echo true || echo false)" "$now_ts" > "$cdir/capsule.json"
    fi
}

CAPSULE_NAME=""
GAME_MODE="${ANKORA_WIN_GAME:-0}"
MANGOHUD_ON="${ANKORA_MANGOHUD:-0}"
TARGET_FILE=""

if [ $# -eq 0 ]; then
    echo "Kullanım: ankora-win-runner [--init-prefix | --list-capsules | --remove-capsule <slug> | [--capsule <ad>] [--game] [--mangohud] <dosya.exe|dosya.msi>]"
    exit 0
fi

while [ $# -gt 0 ]; do
    case "$1" in
        --help|-h)
            echo "Kullanım: ankora-win-runner [--init-prefix | --list-capsules | --remove-capsule <slug> | [--capsule <ad>] [--game] [--mangohud] <dosya.exe|dosya.msi>]"
            exit 0
            ;;
        --list-capsules)
            mkdir -p "$CAPSULES_BASE"
            for _cd in "$CAPSULES_BASE"/*; do
                [ -d "$_cd" ] || continue
                [ -f "$_cd/capsule.json" ] && cat "$_cd/capsule.json" && echo ""
            done
            exit 0
            ;;
        --remove-capsule)
            [ $# -ge 2 ] || { echo "[HATA] Kaldırılacak kapsül kimliği gerekli." >&2; exit 2; }
            _rm_slug="$(sanitize_slug "$2")"
            if ! is_valid_slug "$_rm_slug"; then
                echo "[HATA] Geçersiz kapsül kimliği." >&2
                exit 2
            fi
            _rm_dir="${CAPSULES_BASE}/${_rm_slug}"
            if [ -L "$_rm_dir" ]; then
                echo "[HATA] Güvenlik İlkesi: Sembolik bağ kapsül olarak kaldırılamaz." >&2
                exit 3
            fi
            if [ ! -d "$_rm_dir" ]; then
                echo "[HATA] Kapsül bulunamadı: $_rm_slug" >&2
                exit 2
            fi
            _real_base="$(readlink -f -- "$CAPSULES_BASE" 2>/dev/null || true)"
            _real_rm="$(readlink -f -- "$_rm_dir" 2>/dev/null || true)"
            if [ -z "$_real_base" ] || [ -z "$_real_rm" ] || [ "$_real_rm" = "$_real_base" ] || [[ "$_real_rm" != "${_real_base}/"* ]]; then
                echo "[HATA] Güvenlik İlkesi: Kapsül dizin sınırı dışına çıkılamaz." >&2
                exit 3
            fi
            rm -rf -- "$_real_rm"
            echo "[OK] Windows uygulama kapsülü tamamen kaldırıldı: $_rm_slug"
            exit 0
            ;;
        --init-prefix)
            if ! command -v wine >/dev/null 2>&1; then
                echo "[HATA] Wine kurulu değil." >&2
                exit 127
            fi
            init_prefix_if_needed "$DEFAULT_PREFIX" 0
            sync_wine_dpi
            if command -v winetricks >/dev/null 2>&1; then
                winetricks -q corefonts >/dev/null 2>&1 || true
            fi
            echo "[OK] Ankora Wine ön eki hazır: $DEFAULT_PREFIX"
            exit 0
            ;;
        --capsule)
            [ $# -ge 2 ] || { echo "[HATA] --capsule için ad gerekli." >&2; exit 2; }
            CAPSULE_NAME="$2"
            shift 2
            ;;
        --game)
            GAME_MODE=1
            shift
            ;;
        --mangohud)
            MANGOHUD_ON=1
            shift
            ;;
        --)
            shift
            TARGET_FILE="${1:-}"
            break
            ;;
        *)
            TARGET_FILE="$1"
            shift
            ;;
    esac
done

if ! command -v wine >/dev/null 2>&1; then
    echo "[HATA] Wine kurulu değil. Oyun & Windows Uyumluluk Merkezi'nden tek tıkla kurabilirsiniz." >&2
    if [ -n "${DISPLAY:-}" ] && [ -x /usr/bin/ayaz-de ]; then
        nohup /usr/bin/ayaz-de --app=gaming-hub >/dev/null 2>&1 &
    fi
    exit 127
fi

if [ -z "$TARGET_FILE" ]; then
    echo "[HATA] Çalıştırılacak .exe veya .msi dosyası belirtilmedi." >&2
    exit 2
fi

REAL_FILE="$(readlink -f -- "$TARGET_FILE" 2>/dev/null || true)"
if [ -z "$REAL_FILE" ] || [ ! -f "$REAL_FILE" ]; then
    echo "[HATA] Çalıştırılacak Windows dosyası bulunamadı: $TARGET_FILE" >&2
    exit 2
fi

case "$REAL_FILE" in
    /etc/*|/usr/*|/bin/*|/sbin/*|/lib/*|/boot/*|/var/*|/root/*|/proc/*|/sys/*|/dev/*)
        echo "[HATA] Güvenlik İlkesi: Sistem dizinlerinden .exe/.msi çalıştırılamaz." >&2
        exit 3
        ;;
esac

LOWER="${REAL_FILE,,}"
case "$LOWER" in
    *.exe|*.msi) ;;
    *)
        echo "[HATA] Yalnızca .exe ve .msi dosyaları desteklenir." >&2
        exit 2
        ;;
esac

BASE_NAME="$(basename -- "$REAL_FILE")"
STEM_NAME="${BASE_NAME%.*}"
SLUG="$(sanitize_slug "${CAPSULE_NAME:-$STEM_NAME}")"
if ! is_valid_slug "$SLUG"; then
    SLUG="win-app"
fi

# Oyun sezgisel tespiti (Steam/Oyun klasörü veya yaygın oyun çalıştırıcısı)
if [ "$GAME_MODE" = "0" ]; then
    case "$LOWER" in
        */games/*|*/oyunlar/*|*unityplayer*|*unreal*|*dx11*|*dx12*|*steam*)
            GAME_MODE=1
            ;;
    esac
fi

CAPSULE_DIR="${CAPSULES_BASE}/${SLUG}"
PREFIX_DIR="${CAPSULE_DIR}/prefix"
init_prefix_if_needed "$PREFIX_DIR" "$GAME_MODE"
sync_wine_dpi
write_capsule_meta "$CAPSULE_DIR" "$SLUG" "${CAPSULE_NAME:-$STEM_NAME}" "$REAL_FILE" "$GAME_MODE"

export WINEPREFIX="$PREFIX_DIR"
if [ "$GAME_MODE" = "1" ]; then
    export DXVK_LOG_LEVEL="none"
    export VKD3D_DEBUG="none"
    export WINEESYNC=1
    export WINEFSYNC=1
    export __GL_SHADER_DISK_CACHE=1
fi

WORK_DIR="$(dirname -- "$REAL_FILE")"
cd "$WORK_DIR" || true

RUN_CMD=(wine)
if [[ "$LOWER" == *.msi ]]; then
    RUN_CMD=(wine msiexec /i "$REAL_FILE")
else
    RUN_CMD=(wine "$REAL_FILE")
fi

if [ "$GAME_MODE" = "1" ] && [ "$MANGOHUD_ON" = "1" ] && command -v mangohud >/dev/null 2>&1; then
    RUN_CMD=(mangohud "${RUN_CMD[@]}")
fi
if [ "$GAME_MODE" = "1" ] && command -v gamemoderun >/dev/null 2>&1; then
    RUN_CMD=(gamemoderun "${RUN_CMD[@]}")
fi

exec "${RUN_CMD[@]}"
