#!/bin/sh
# ==============================================================================
# Ankora Linux — Merkezi base-files Kimlik ve Sürüm Senkronizasyonu
# Tek sürüm kaynağı (/etc/ankora/base-files veya depo kökündeki VERSION) üzerinden
# /etc/os-release, /usr/lib/os-release, /etc/issue, /etc/issue.net, /etc/lsb-release
# ve /etc/ankora/version dosyalarını tutarlı biçimde üretir.
# ==============================================================================

set -eu

TARGET_ROOT=""
OVERRIDE_VERSION=""
OVERRIDE_CODENAME=""
SYNC_CALAMARES=0
QUIET=0

while [ $# -gt 0 ]; do
    case "$1" in
        --root)
            [ $# -ge 2 ] || { echo "[HATA] --root için dizin gerekli." >&2; exit 1; }
            TARGET_ROOT="${2%/}"
            shift 2
            ;;
        --version)
            [ $# -ge 2 ] || { echo "[HATA] --version için değer gerekli." >&2; exit 1; }
            OVERRIDE_VERSION="$2"
            shift 2
            ;;
        --codename)
            [ $# -ge 2 ] || { echo "[HATA] --codename için değer gerekli." >&2; exit 1; }
            OVERRIDE_CODENAME="$2"
            shift 2
            ;;
        --sync-calamares)
            SYNC_CALAMARES=1
            shift
            ;;
        --quiet|-q)
            QUIET=1
            shift
            ;;
        --help|-h)
            echo "Kullanım: $0 [--root DIZIN] [--version SURUM] [--codename KOD_ADI] [--sync-calamares] [--quiet]"
            exit 0
            ;;
        *)
            echo "[HATA] Bilinmeyen parametre: $1" >&2
            exit 1
            ;;
    esac
done

BASE_CONF="${TARGET_ROOT}/etc/ankora/base-files"
VER_FILE="${TARGET_ROOT}/etc/ankora/version"

ANKORA_NAME="Ankora Linux"
ANKORA_ID="ankora"
ANKORA_ID_LIKE="debian"
ANKORA_VERSION=""
ANKORA_CODENAME="Spark"
ANKORA_CODENAME_ID="spark"
ANKORA_HOME_URL="https://ankora-linux.github.io/"
ANKORA_SUPPORT_URL="https://github.com/Ankora-Linux/Ankora/issues"
ANKORA_BUG_URL="https://github.com/Ankora-Linux/Ankora/issues"

read_kv_file() {
    _file="$1"
    [ -r "$_file" ] || return 0
    while IFS='=' read -r _k _v; do
        case "$_k" in
            ''|'#'*) continue ;;
        esac
        _v=$(printf '%s' "$_v" | tr -d '\r' | sed 's/^"//;s/"$//')
        case "$_k" in
            ANKORA_VERSION|VERSION_ID)
                [ -z "$ANKORA_VERSION" ] && ANKORA_VERSION="$_v"
                ;;
            ANKORA_CODENAME)
                [ -n "$_v" ] && ANKORA_CODENAME="$_v"
                ;;
            ANKORA_CODENAME_ID|VERSION_CODENAME)
                [ -n "$_v" ] && ANKORA_CODENAME_ID="$_v"
                ;;
            ANKORA_HOME_URL|HOME_URL)
                [ -n "$_v" ] && ANKORA_HOME_URL="$_v"
                ;;
            ANKORA_SUPPORT_URL|SUPPORT_URL)
                [ -n "$_v" ] && ANKORA_SUPPORT_URL="$_v"
                ;;
            ANKORA_BUG_URL|BUG_REPORT_URL)
                [ -n "$_v" ] && ANKORA_BUG_URL="$_v"
                ;;
        esac
    done < "$_file"
}

read_kv_file "$BASE_CONF"

if [ -z "$ANKORA_VERSION" ] && [ -r "$VER_FILE" ]; then
    ANKORA_VERSION=$(tr -d '[:space:]\r' < "$VER_FILE")
fi
if [ -z "$ANKORA_VERSION" ] && [ -r "${TARGET_ROOT}/etc/os-release" ]; then
    read_kv_file "${TARGET_ROOT}/etc/os-release"
fi
if [ -n "$OVERRIDE_VERSION" ]; then
    ANKORA_VERSION=$(printf '%s' "$OVERRIDE_VERSION" | tr -d '[:space:]\r')
fi
if [ -n "$OVERRIDE_CODENAME" ]; then
    ANKORA_CODENAME="$OVERRIDE_CODENAME"
    ANKORA_CODENAME_ID=$(printf '%s' "$OVERRIDE_CODENAME" | tr '[:upper:]' '[:lower:]' | tr -cd 'a-z0-9-')
fi

# Sürüm biçimi doğrulama (yalnız güvenli karakterler)
ANKORA_VERSION=$(printf '%s' "$ANKORA_VERSION" | tr -cd '0-9A-Za-z.+-')
if [ -z "$ANKORA_VERSION" ]; then
    echo "[HATA] Geçerli bir Ankora sürümü bulunamadı (/etc/ankora/base-files veya --version)." >&2
    exit 1
fi
[ -n "$ANKORA_CODENAME_ID" ] || ANKORA_CODENAME_ID="spark"

mkdir -p "${TARGET_ROOT}/etc/ankora" "${TARGET_ROOT}/usr/lib"

cat <<EOF > "$BASE_CONF"
# Ankora Linux Merkezi Sistem Kimliği (base-files tek kaynak)
# Sürüm yükseltmelerinde yalnızca bu dosya (ve derleme kökündeki VERSION) güncellenir.
ANKORA_NAME="${ANKORA_NAME}"
ANKORA_ID="${ANKORA_ID}"
ANKORA_ID_LIKE="${ANKORA_ID_LIKE}"
ANKORA_VERSION="${ANKORA_VERSION}"
ANKORA_CODENAME="${ANKORA_CODENAME}"
ANKORA_CODENAME_ID="${ANKORA_CODENAME_ID}"
ANKORA_PRETTY_NAME="${ANKORA_NAME} ${ANKORA_VERSION} (${ANKORA_CODENAME})"
ANKORA_HOME_URL="${ANKORA_HOME_URL}"
ANKORA_SUPPORT_URL="${ANKORA_SUPPORT_URL}"
ANKORA_BUG_URL="${ANKORA_BUG_URL}"
EOF
chmod 0644 "$BASE_CONF"

printf '%s\n' "$ANKORA_VERSION" > "$VER_FILE"
chmod 0644 "$VER_FILE"

cat <<EOF > "${TARGET_ROOT}/etc/os-release"
PRETTY_NAME="${ANKORA_NAME} ${ANKORA_VERSION} (${ANKORA_CODENAME})"
NAME="${ANKORA_NAME}"
VERSION_ID="${ANKORA_VERSION}"
VERSION="${ANKORA_VERSION} (${ANKORA_CODENAME})"
VERSION_CODENAME=${ANKORA_CODENAME_ID}
ID=${ANKORA_ID}
ID_LIKE=${ANKORA_ID_LIKE}
HOME_URL="${ANKORA_HOME_URL}"
SUPPORT_URL="${ANKORA_SUPPORT_URL}"
BUG_REPORT_URL="${ANKORA_BUG_URL}"
EOF
chmod 0644 "${TARGET_ROOT}/etc/os-release"

if [ -d "${TARGET_ROOT}/usr/lib" ]; then
    cp -f "${TARGET_ROOT}/etc/os-release" "${TARGET_ROOT}/usr/lib/os-release" 2>/dev/null || true
    chmod 0644 "${TARGET_ROOT}/usr/lib/os-release" 2>/dev/null || true
fi

cat <<EOF > "${TARGET_ROOT}/etc/lsb-release"
DISTRIB_ID=Ankora
DISTRIB_RELEASE=${ANKORA_VERSION}
DISTRIB_CODENAME=${ANKORA_CODENAME_ID}
DISTRIB_DESCRIPTION="${ANKORA_NAME} ${ANKORA_VERSION} (${ANKORA_CODENAME})"
EOF
chmod 0644 "${TARGET_ROOT}/etc/lsb-release"

printf '%s %s (%s) \\n \\l\n\n' "$ANKORA_NAME" "$ANKORA_VERSION" "$ANKORA_CODENAME" > "${TARGET_ROOT}/etc/issue"
printf '%s %s (%s)\n' "$ANKORA_NAME" "$ANKORA_VERSION" "$ANKORA_CODENAME" > "${TARGET_ROOT}/etc/issue.net"
chmod 0644 "${TARGET_ROOT}/etc/issue" "${TARGET_ROOT}/etc/issue.net"

if [ "$SYNC_CALAMARES" = "1" ]; then
    _cal_brand="${TARGET_ROOT}/etc/calamares/branding/ankora/branding.desc"
    if [ -f "$_cal_brand" ]; then
        sed -i -E \
            -e "s|^([[:space:]]*version:[[:space:]]*)\".*\"|\1\"${ANKORA_VERSION} ${ANKORA_CODENAME}\"|" \
            -e "s|^([[:space:]]*shortVersion:[[:space:]]*)\".*\"|\1\"${ANKORA_VERSION}\"|" \
            -e "s|^([[:space:]]*versionedName:[[:space:]]*)\".*\"|\1\"${ANKORA_NAME} ${ANKORA_VERSION} (${ANKORA_CODENAME})\"|" \
            -e "s|^([[:space:]]*shortVersionedName:[[:space:]]*)\".*\"|\1\"Ankora ${ANKORA_VERSION}\"|" \
            "$_cal_brand" 2>/dev/null || true
    fi
fi

if [ "$QUIET" = "0" ]; then
    echo "[OK] Ankora base-files eşitlendi: ${ANKORA_NAME} ${ANKORA_VERSION} (${ANKORA_CODENAME})"
fi
exit 0
