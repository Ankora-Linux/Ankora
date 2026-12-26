#!/bin/bash
# ==============================================================================
# Ayaz DE Güncelleme Yardımcısı (Ayaz Desktop Update Helper)
# Ankora Linux (Devuan 6 Excalibur SysVinit) Güvenli Kurulum Betiği
# Depo: https://github.com/Ankora-Linux/Ankora
# ==============================================================================
# GÜVENLİK MİMARİSİ:
#   - Yerel kullanıcıların arbitrary .deb sunabileceği --stage modu KALDIRILDI.
#   - Root sahipliğinde 0700 staging dizini (/var/cache/ayaz-updates/)
#   - --fetch-and-install <url> <sha256> [sürüm]: İndirme doğrudan root tarafından
#     resmî https://github.com/Ankora-Linux/ (veya Ankora-linux/) release indirme
#     adresinden (--path-as-is ile) yapılır; SHA-256 özeti GitHub API / .sha256
#     ile fail-closed çapraz doğrulanır ve varsa (veya zorunluysa) GPG imzası (.asc)
#     doğrulanır.
#   - Yalnızca ayaz-de / ankora-de paketleri atomik geri alma ile kurulur.
# ==============================================================================

set -euo pipefail

STAGING_DIR="/var/cache/ayaz-updates"
KEYRING_GPG="/usr/share/keyrings/ankora-archive-keyring.gpg"
KEYRING_ASC="/etc/ankora/release-key.asc"
MODE="${1:-}"

if [[ "$EUID" -ne 0 ]]; then
    echo "[HATA] Bu yardımcı yalnızca yönetici (root) olarak çalıştırılabilir." >&2
    exit 1
fi

# 1. Staging dizini güvenlik kontrolü
if [[ ! -d "$STAGING_DIR" ]]; then
    mkdir -p "$STAGING_DIR"
fi
chown root:root "$STAGING_DIR"
chmod 0700 "$STAGING_DIR"

STAGING_OWNER=$(stat -c '%u:%g' "$STAGING_DIR" 2>/dev/null || echo "unknown")
if [[ "$STAGING_OWNER" != "0:0" ]]; then
    echo "[HATA] Staging dizini root sahipliğinde değil: $STAGING_DIR ($STAGING_OWNER)" >&2
    exit 10
fi

# Kaldırılan yerel --stage Bypass'ını Açıkça Reddet (P1 #6)
if [[ "$MODE" == "--stage" ]]; then
    echo "[HATA] Güvenlik İlkesi İhlali: Yerel kullanıcı .deb sahneleme (--stage) kalıcı olarak kapatılmıştır." >&2
    echo "       Güncellemeler yalnızca --fetch-and-install üzerinden resmî Ankora deposundan kurulur." >&2
    exit 9
fi

norm_ver() {
    local v="$1"
    v="${v#*:}"
    v="${v#v}"
    v="${v#V}"
    v="${v%%-*}"
    v="${v%%+*}"
    printf '%s' "$v"
}

GPG_VERIFIED=0
GPG_ARCHIVE_VERIFIED=0

verify_gpg_if_available() {
    local target_deb="$1"
    local base_url="$2"
    local asc_url="${base_url}.asc"
    local sig_file="$STAGING_DIR/.incoming.deb.asc"
    local sums_url="${base_url%/*}/SHA256SUMS"
    local sums_asc_url="${sums_url}.asc"
    local tmp_keyring="$STAGING_DIR/.release-keyring.gpg"
    local require_sig=0

    GPG_VERIFIED=0
    GPG_ARCHIVE_VERIFIED=0

    if [[ -f "/etc/ankora/require-gpg-signature" ]]; then
        require_sig=1
    fi

    # Güvenilir Ankora anahtarlığı sistemde mevcutsa veya zorunlu bayrak dosyası varsa
    # imza doğrulaması varsayılan olarak fail-closed zorunludur (imza sıyırma saldırısına karşı).
    local keyring_ready=""
    rm -f "$tmp_keyring"
    if [[ -f "$KEYRING_GPG" ]]; then
        keyring_ready="$KEYRING_GPG"
    elif [[ -f "$KEYRING_ASC" ]] && command -v gpg >/dev/null 2>&1; then
        gpg --dearmor --yes -o "$tmp_keyring" "$KEYRING_ASC" 2>/dev/null || true
        if [[ -s "$tmp_keyring" ]]; then
            keyring_ready="$tmp_keyring"
        fi
    fi

    if [[ -n "$keyring_ready" ]]; then
        require_sig=1
    fi

    rm -f "$sig_file"
    if [[ -n "$base_url" ]] && curl -fsSL --path-as-is --proto '=https' --tlsv1.2 --max-time 20 -o "$sig_file" "$asc_url" 2>/dev/null && [[ -s "$sig_file" ]]; then
        if [[ -z "$keyring_ready" ]]; then
            echo "[UYARI] İmza (.asc) indirildi ancak sistemde Ankora anahtarlığı ($KEYRING_GPG) yok." >&2
            if [[ $require_sig -eq 1 ]]; then
                rm -f "$sig_file" "$tmp_keyring" "$target_deb"
                exit 11
            fi
        else
            if command -v gpgv >/dev/null 2>&1; then
                if ! gpgv --keyring "$keyring_ready" "$sig_file" "$target_deb" >/dev/null 2>&1; then
                    echo "[HATA] Güvenlik İhlali: .deb GPG imza doğrulaması (.asc) BAŞARISIZ!" >&2
                    rm -f "$sig_file" "$tmp_keyring" "$target_deb"
                    exit 11
                fi
                GPG_VERIFIED=1
                if [[ "$keyring_ready" == "$KEYRING_GPG" ]]; then
                    GPG_ARCHIVE_VERIFIED=1
                fi
                echo "[AYAZ GÜNCELLEYİCİ] GPG imzası doğrulandı (.deb.asc)."
            elif command -v gpg >/dev/null 2>&1; then
                local gpghome
                gpghome=$(mktemp -d "$STAGING_DIR/.gpgv.XXXXXX")
                chmod 0700 "$gpghome"
                if ! gpg --homedir "$gpghome" --no-default-keyring --keyring "$keyring_ready" --verify "$sig_file" "$target_deb" >/dev/null 2>&1; then
                    rm -rf "$gpghome" "$sig_file" "$tmp_keyring" "$target_deb"
                    echo "[HATA] Güvenlik İhlali: .deb GPG imza doğrulaması BAŞARISIZ!" >&2
                    exit 11
                fi
                rm -rf "$gpghome"
                GPG_VERIFIED=1
                if [[ "$keyring_ready" == "$KEYRING_GPG" ]]; then
                    GPG_ARCHIVE_VERIFIED=1
                fi
                echo "[AYAZ GÜNCELLEYİCİ] GPG imzası doğrulandı (.deb.asc)."
            else
                echo "[UYARI] İmza (.asc) indirildi ancak sistemde gpgv/gpg aracı bulunamadı." >&2
                if [[ $require_sig -eq 1 ]]; then
                    rm -f "$sig_file" "$tmp_keyring" "$target_deb"
                    exit 11
                fi
            fi
        fi
        rm -f "$sig_file" "$tmp_keyring"
        if [[ $GPG_VERIFIED -eq 1 ]]; then
            return 0
        fi
    fi

    # Ayrı .deb.asc yoksa SHA256SUMS + SHA256SUMS.asc çiftini dene
    local sums_file="$STAGING_DIR/.SHA256SUMS"
    local sums_sig="$STAGING_DIR/.SHA256SUMS.asc"
    rm -f "$sums_file" "$sums_sig"
    if [[ -n "$base_url" && -n "$keyring_ready" ]] \
       && curl -fsSL --path-as-is --proto '=https' --tlsv1.2 --max-time 20 -o "$sums_file" "$sums_url" 2>/dev/null \
       && curl -fsSL --path-as-is --proto '=https' --tlsv1.2 --max-time 20 -o "$sums_sig" "$sums_asc_url" 2>/dev/null; then
        local sig_ok=0
        if command -v gpgv >/dev/null 2>&1; then
            if ! gpgv --keyring "$keyring_ready" "$sums_sig" "$sums_file" >/dev/null 2>&1; then
                rm -f "$sums_file" "$sums_sig" "$tmp_keyring" "$target_deb"
                echo "[HATA] Güvenlik İhlali: SHA256SUMS GPG imzası geçersiz!" >&2
                exit 11
            fi
            sig_ok=1
        elif command -v gpg >/dev/null 2>&1; then
            local gpghome
            gpghome=$(mktemp -d "$STAGING_DIR/.gpgv.XXXXXX")
            chmod 0700 "$gpghome"
            if ! gpg --homedir "$gpghome" --no-default-keyring --keyring "$keyring_ready" --verify "$sums_sig" "$sums_file" >/dev/null 2>&1; then
                rm -rf "$gpghome" "$sums_file" "$sums_sig" "$tmp_keyring" "$target_deb"
                echo "[HATA] Güvenlik İhlali: SHA256SUMS GPG imzası geçersiz!" >&2
                exit 11
            fi
            rm -rf "$gpghome"
            sig_ok=1
        fi
        if [[ $sig_ok -eq 1 ]]; then
            local deb_sha deb_base
            deb_sha=$(sha256sum "$target_deb" | awk '{print tolower($1)}')
            deb_base=$(basename "$base_url")
            if ! awk -v s="$deb_sha" -v f="$deb_base" 'tolower($1)==s && ($2==f || $2=="*"f)' "$sums_file" | grep -q .; then
                rm -f "$sums_file" "$sums_sig" "$tmp_keyring" "$target_deb"
                echo "[HATA] Güvenlik İhlali: Paket özeti imzalı SHA256SUMS içinde doğrulanamadı!" >&2
                exit 11
            fi
            GPG_VERIFIED=1
            if [[ "$keyring_ready" == "$KEYRING_GPG" ]]; then
                GPG_ARCHIVE_VERIFIED=1
            fi
            rm -f "$sums_file" "$sums_sig" "$tmp_keyring"
            echo "[AYAZ GÜNCELLEYİCİ] İmzalı SHA256SUMS.asc doğrulandı."
            return 0
        fi
    fi

    rm -f "$sig_file" "$sums_file" "$sums_sig" "$tmp_keyring"
    if [[ $require_sig -eq 1 && $GPG_VERIFIED -eq 0 ]]; then
        rm -f "$target_deb"
        echo "[HATA] Güvenlik İlkesi: Sistemde güvenilir Ankora anahtarlığı veya imza zorunluluğu aktif, ancak geçerli GPG imzası (.asc) doğrulanamadı." >&2
        exit 11
    fi
    return 0
}

DEB_PATH=""
EXPECTED_VERSION=""
DOWNLOAD_URL=""

if [[ "$MODE" == "--fetch-and-install" ]]; then
    if [[ $# -lt 3 || $# -gt 4 ]]; then
        echo "[HATA] Güvenlik İlkesi: --fetch-and-install için geçersiz argüman sayısı ($#)." >&2
        exit 9
    fi
    DOWNLOAD_URL="${2:-}"
    EXPECTED_SHA="${3:-}"
    EXPECTED_VERSION="${4:-}"

    GH_URL_REGEX='^https://github\.com/(Ankora-[Ll]inux)/(Ankora|Ayaz)/releases/download/([A-Za-z0-9._-]+)/([A-Za-z0-9._-]+\.deb)$'
    SITE_URL_REGEX='^https://ankora-linux\.github\.io/updates/([A-Za-z0-9._-]+\.deb)$'
    ORG_NAME=""
    REPO_NAME=""
    TAG_NAME=""
    DEB_FILENAME=""
    IS_GITHUB_URL=0
    if [[ -z "$DOWNLOAD_URL" || "$DOWNLOAD_URL" == *".."* || "$DOWNLOAD_URL" == *"%"* ]]; then
        echo "[HATA] Güvenlik İhlali: Yalnızca resmî Ankora-Linux release .deb adresleri kabul edilir." >&2
        exit 9
    elif [[ "$DOWNLOAD_URL" =~ $GH_URL_REGEX ]]; then
        ORG_NAME="${BASH_REMATCH[1]}"
        REPO_NAME="${BASH_REMATCH[2]}"
        TAG_NAME="${BASH_REMATCH[3]}"
        DEB_FILENAME="${BASH_REMATCH[4]}"
        IS_GITHUB_URL=1
    elif [[ "$DOWNLOAD_URL" =~ $SITE_URL_REGEX ]]; then
        DEB_FILENAME="${BASH_REMATCH[1]}"
        IS_GITHUB_URL=0
    else
        echo "[HATA] Güvenlik İhlali: Yalnızca resmî Ankora-Linux (.deb) güncelleme adresleri kabul edilir." >&2
        exit 9
    fi
    if [[ "$TAG_NAME" == "." || "$DEB_FILENAME" == ".deb" ]]; then
        echo "[HATA] Güvenlik İhlali: Geçersiz sürüm etiketi veya paket dosya adı." >&2
        exit 9
    fi
    if [[ -z "$EXPECTED_SHA" || ! "$EXPECTED_SHA" =~ ^[0-9a-fA-F]{64}$ ]]; then
        echo "[HATA] Geçersiz SHA-256 özet biçimi." >&2
        exit 9
    fi
    if [[ -n "$EXPECTED_VERSION" && ! "$EXPECTED_VERSION" =~ ^[vV]?[0-9]+(\.[0-9]+)*([+-][A-Za-z0-9._-]+)?$ ]]; then
        echo "[HATA] Geçersiz sürüm biçimi: $EXPECTED_VERSION" >&2
        exit 9
    fi

    INCOMING="$STAGING_DIR/.incoming.deb"
    rm -f "$INCOMING"
    echo "[AYAZ GÜNCELLEYİCİ] Resmî paket root oturumunda indiriliyor..."
    if ! curl -fsSL --path-as-is --proto '=https' --tlsv1.2 --retry 3 --max-time 300 -o "$INCOMING" "$DOWNLOAD_URL"; then
        rm -f "$INCOMING"
        echo "[HATA] Paket indirilemedi: $DOWNLOAD_URL" >&2
        exit 9
    fi
    chown root:root "$INCOMING"
    chmod 0600 "$INCOMING"

    ACTUAL_SHA=$(sha256sum "$INCOMING" | awk '{print tolower($1)}')
    if [[ "$ACTUAL_SHA" != "${EXPECTED_SHA,,}" ]]; then
        rm -f "$INCOMING"
        echo "[HATA] SHA-256 bütünlük doğrulaması başarısız! (Beklenen: ${EXPECTED_SHA,,}, Hesaplanan: $ACTUAL_SHA)" >&2
        exit 9
    fi

    # Resmî GitHub API asset digest, .sha256 veya SHA256SUMS üzerinden FAIL-CLOSED çapraz doğrulama
    CROSS_VERIFIED=0
    if [[ $IS_GITHUB_URL -eq 1 ]]; then
        API_URL="https://api.github.com/repos/${ORG_NAME}/${REPO_NAME}/releases/tags/${TAG_NAME}"
        if API_JSON=$(curl -fsSL --path-as-is --proto '=https' --tlsv1.2 --max-time 15 -A "ayaz-update-helper/5.1" "$API_URL" 2>/dev/null); then
            if printf '%s' "$API_JSON" | grep -qi "sha256:${ACTUAL_SHA}"; then
                echo "[AYAZ GÜNCELLEYİCİ] Paket özeti resmî GitHub API asset digest ile eşleşti."
                CROSS_VERIFIED=1
            fi
        fi
    fi

    if [[ $CROSS_VERIFIED -eq 0 ]]; then
        SHA_FILE_URL="${DOWNLOAD_URL}.sha256"
        if REMOTE_SHA_TXT=$(curl -fsSL --path-as-is --proto '=https' --tlsv1.2 --max-time 15 "$SHA_FILE_URL" 2>/dev/null); then
            REMOTE_SHA=$(printf '%s' "$REMOTE_SHA_TXT" | grep -oE '[0-9a-fA-F]{64}' | head -n 1 | tr '[:upper:]' '[:lower:]' || true)
            if [[ -n "$REMOTE_SHA" && "$REMOTE_SHA" == "$ACTUAL_SHA" ]]; then
                echo "[AYAZ GÜNCELLEYİCİ] Paket özeti resmî .sha256 dosyasıyla doğrulandı."
                CROSS_VERIFIED=1
            elif [[ -n "$REMOTE_SHA" ]]; then
                rm -f "$INCOMING"
                echo "[HATA] İndirilen paketin özeti resmî .sha256 dosyasıyla uyuşmuyor!" >&2
                exit 9
            fi
        fi
    fi

    if [[ $CROSS_VERIFIED -eq 0 ]]; then
        SUMS_FILE_URL="${DOWNLOAD_URL%/*}/SHA256SUMS"
        if SUMS_TXT=$(curl -fsSL --path-as-is --proto '=https' --tlsv1.2 --max-time 15 "$SUMS_FILE_URL" 2>/dev/null); then
            SUMS_SHA=$(printf '%s\n' "$SUMS_TXT" | awk -v f="$DEB_FILENAME" '($2==f || $2=="*"f || $2=="./"f) {print tolower($1); exit}')
            if [[ -n "$SUMS_SHA" && "$SUMS_SHA" == "$ACTUAL_SHA" ]]; then
                echo "[AYAZ GÜNCELLEYİCİ] Paket özeti resmî SHA256SUMS dosyasıyla doğrulandı."
                CROSS_VERIFIED=1
            elif [[ -n "$SUMS_SHA" ]]; then
                rm -f "$INCOMING"
                echo "[HATA] İndirilen paketin özeti resmî SHA256SUMS kaydıyla uyuşmuyor!" >&2
                exit 9
            fi
        fi
    fi

    verify_gpg_if_available "$INCOMING" "$DOWNLOAD_URL"

    if [[ $CROSS_VERIFIED -eq 0 && $GPG_ARCHIVE_VERIFIED -eq 0 ]]; then
        rm -f "$INCOMING"
        echo "[HATA] Güvenlik İhlali (fail-closed): Paket özeti GitHub API asset digest veya resmî .sha256 ile doğrulanamadı ve $KEYRING_GPG üzerinden geçerli bir GPG imzası doğrulanmadı." >&2
        exit 9
    fi
    if [[ $CROSS_VERIFIED -eq 0 && $GPG_ARCHIVE_VERIFIED -eq 1 ]]; then
        echo "[AYAZ GÜNCELLEYİCİ] Çevrimiçi özet çapraz kontrolü alınamadı ancak $KEYRING_GPG GPG imzası doğrulandı; devam ediliyor."
    fi

    mv -f "$INCOMING" "$STAGING_DIR/ayaz-update.deb"
    DEB_PATH="$STAGING_DIR/ayaz-update.deb"
elif [[ "$MODE" == "--check-and-apply" || -z "$MODE" ]]; then
    if [[ $# -gt 2 ]]; then
        echo "[HATA] Güvenlik İlkesi: --check-and-apply için geçersiz argüman sayısı ($#)." >&2
        exit 9
    fi
    if [[ -f "$STAGING_DIR/ayaz-update.deb" ]]; then
        DEB_PATH="$STAGING_DIR/ayaz-update.deb"
        EXPECTED_VERSION="${2:-}"
    else
        echo "[HATA] Kullanım: ayaz-update-helper --fetch-and-install <github_release_deb_url> <sha256> [sürüm]" >&2
        exit 1
    fi
else
    if [[ $# -gt 2 ]]; then
        echo "[HATA] Güvenlik İlkesi: Geçersiz argüman sayısı ($#)." >&2
        exit 9
    fi
    # Yalnızca /var/cache/ayaz-updates/ayaz-update.deb (uid=0) doğrudan yol olarak kabul edilir
    DEB_PATH="$MODE"
    EXPECTED_VERSION="${2:-}"
fi

# 2. Dosya yolu güvenlik kontrolü: yalnızca root staging dizini kabul edilir
CANONICAL_PATH=$(readlink -f "$DEB_PATH" 2>/dev/null || echo "")
if [[ -z "$CANONICAL_PATH" || ! -f "$CANONICAL_PATH" ]]; then
    echo "[HATA] Güncelleme paketi bulunamadı veya geçersiz yol: $DEB_PATH" >&2
    exit 1
fi

# Staging dizini sınırı kontrolü (path traversal engeli)
if [[ "$CANONICAL_PATH" != "${STAGING_DIR}/"* ]]; then
    echo "[HATA] Paket güvenli staging dizininde değil: $CANONICAL_PATH (beklenen: $STAGING_DIR/)" >&2
    exit 2
fi

# 3. Symlink kontrolü: dosyanın kendisi symlink olmamalı
if [[ -L "$DEB_PATH" ]]; then
    echo "[HATA] Güvenlik: Sembolik bağlantılar kabul edilmez: $DEB_PATH" >&2
    exit 3
fi

# 4. Dosya uzantısı kontrolü
if [[ "$CANONICAL_PATH" != *.deb ]]; then
    echo "[HATA] Geçersiz dosya uzantısı. Yalnızca .deb dosyaları kabul edilir." >&2
    exit 4
fi

# 5. Paket adı doğrulaması: yalnızca bilinen Ayaz/Ankora paketleri
PKG_NAME=$(dpkg-deb --showformat='${Package}' -W "$CANONICAL_PATH" 2>/dev/null || echo "unknown")
case "$PKG_NAME" in
    ayaz-de|ankora-de|ankora-ayaz-de)
        ;;
    *)
        echo "[HATA] Güvenlik: Bilinmeyen paket adı '$PKG_NAME'. Yalnızca ayaz-de veya ankora-de paketleri kurulabilir." >&2
        exit 5
        ;;
esac

# 6. Dosya sahipliği kontrolü: root tarafından oluşturulmuş olmalı
FILE_OWNER=$(stat -c '%u' "$CANONICAL_PATH" 2>/dev/null || echo "-1")
if [[ "$FILE_OWNER" != "0" ]]; then
    echo "[HATA] Güvenlik: Paket dosyası root sahipliğinde değil (uid=$FILE_OWNER)." >&2
    exit 6
fi

echo "[AYAZ GÜNCELLEYİCİ] Güvenlik doğrulamaları geçildi. Kurulum: $CANONICAL_PATH (paket: $PKG_NAME)"

# ==============================================================================
# ATOMİK KURULUM DURUM MAKİNESİ
#   installing -> committed  (kurulum doğrulandı)
#   installing -> failed     (hata, önceki sürüme geri alındı)
#   installing -> broken     (hata, geri alma mümkün değil, elle müdahale gerekir)
# ==============================================================================
STATE_FILE="$STAGING_DIR/update-state"
PREV_VERSION=$(dpkg-query -W -f='${Version}' "$PKG_NAME" 2>/dev/null || echo "")
PKG_VERSION=$(dpkg-deb --showformat='${Version}' -W "$CANONICAL_PATH" 2>/dev/null || echo "unknown")

write_state() {
    {
        echo "state=$1"
        echo "note=$2"
        echo "package=$PKG_NAME"
        echo "previous=${PREV_VERSION:-none}"
        echo "new=${PKG_VERSION:-unknown}"
        echo "expected=${EXPECTED_VERSION:-any}"
        echo "time=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
    } > "$STATE_FILE"
    chmod 600 "$STATE_FILE"
}

# Geri alma deb'i: kurulu sürümün deb'i depodan indirilir (varsa saklanır).
ROLLBACK_DEB="$STAGING_DIR/rollback-${PKG_NAME}.deb"
if [[ -n "$PREV_VERSION" && "$(norm_ver "$PREV_VERSION")" != "$(norm_ver "$PKG_VERSION")" ]]; then
    echo "[AYAZ GÜNCELLEYİCİ] Geri alma kopyası hazırlanıyor ($PKG_NAME=$PREV_VERSION)..."
    TMP_DL=$(mktemp -d "$STAGING_DIR/.dl-XXXXXX")
    if (cd "$TMP_DL" && apt-get download -qq "$PKG_NAME=$PREV_VERSION" >/dev/null 2>&1); then
        DL_FILE=$(find "$TMP_DL" -maxdepth 1 -name '*.deb' -print -quit)
        if [[ -n "$DL_FILE" && -f "$DL_FILE" ]]; then
            mv -f "$DL_FILE" "$ROLLBACK_DEB"
            chown root:root "$ROLLBACK_DEB"
            chmod 0600 "$ROLLBACK_DEB"
        fi
    fi
    rm -rf "$TMP_DL"
fi

# Güncelleme öncesi hafif sistem kurtarma noktası al ve GRUB Zaman Makinesi menüsünü yenile
if [[ -x /usr/local/bin/ayaz-pkg-helper && ! -d /run/live/medium ]]; then
    _SNAP_TAG="$(printf '%s' "pre-upgrade-${PKG_VERSION}" | tr -cd 'a-zA-Z0-9_-')"
    if /usr/local/bin/ayaz-pkg-helper snapshot-create "${_SNAP_TAG:-pre-upgrade}" >/dev/null 2>&1; then
        if [[ -x /usr/local/sbin/ankora-boot-health ]]; then
            /usr/local/sbin/ankora-boot-health refresh-grub-snapshots >/dev/null 2>&1 || true
        fi
    fi
    unset _SNAP_TAG
fi

write_state "installing" "kurulum başlıyor"

rollback_now() {
    if [[ -f "$ROLLBACK_DEB" ]]; then
        RB_VER=$(dpkg-deb -f "$ROLLBACK_DEB" Version 2>/dev/null || echo "")
        if [[ "$(norm_ver "$RB_VER")" == "$(norm_ver "$PREV_VERSION")" ]]; then
            echo "[AYAZ GÜNCELLEYİCİ] Geri alınıyor: $ROLLBACK_DEB ($RB_VER)"
            dpkg -i "$ROLLBACK_DEB" >/dev/null 2>&1 || true
            apt-get install -f -y -qq >/dev/null 2>&1 || true
            return 0
        fi
        echo "[UYARI] Geri alma deb'i beklenen sürüme uymuyor ($RB_VER != $PREV_VERSION); kullanılmıyor." >&2
    fi
    return 1
}

# 7. Dpkg ile Ayaz DE paketini kur
DPKG_RC=0
LC_ALL=C LANG=C dpkg -i "$CANONICAL_PATH" || DPKG_RC=$?
if [[ $DPKG_RC -ne 0 ]]; then
    echo "[UYARI] dpkg hata verdi (kod $DPKG_RC); eksik bağımlılıklar deneniyor (apt-get install -f)..."
    export DEBIAN_FRONTEND=noninteractive
    if [[ -x /usr/local/bin/ayaz-pkg-helper ]]; then
        /usr/local/bin/ayaz-pkg-helper apt-update >/dev/null 2>&1 || true
    else
        LC_ALL=C LANG=C apt-get update -qq || true
    fi
    LC_ALL=C LANG=C apt-get install -f -y -qq || true
fi

# 8. Kurulum sonucunu doğrula
INSTALLED_STATE=$(dpkg-query -W -f='${Status}' "$PKG_NAME" 2>/dev/null || echo "yok")
INSTALLED_VERSION=$(dpkg-query -W -f='${Version}' "$PKG_NAME" 2>/dev/null || echo "")
VERSION_OK=1
if [[ -n "$EXPECTED_VERSION" ]] && \
   [[ "$(norm_ver "$INSTALLED_VERSION")" != "$(norm_ver "$EXPECTED_VERSION")" ]]; then
    VERSION_OK=0
fi

if [[ "$INSTALLED_STATE" != "install ok installed" || $VERSION_OK -eq 0 ]]; then
    write_state "broken" "doğrulama başarısız: durum='$INSTALLED_STATE' sürüm='${INSTALLED_VERSION:-yok}'"
    if rollback_now; then
        write_state "failed" "geri alındı: önceki=${PREV_VERSION:-none} bozuk=${INSTALLED_VERSION:-yok}"
        echo "[HATA] Güncelleme doğrulanamadı; önceki sürüme geri alındı (durum: $STATE_FILE)." >&2
        rm -f "$CANONICAL_PATH"
        exit 7
    fi
    write_state "broken" "geri alma mümkün değil; elle müdahale gerekli"
    echo "[HATA] Güncelleme doğrulanamadı ve geri alınamadı (durum: $STATE_FILE)." >&2
    exit 8
fi

# 9. Senkronize et, base-files sürüm kimliğini güncelle, durumu onayla
sync
write_state "committed" "kurulu sürüm: $INSTALLED_VERSION"
_CLEAN_VER=$(norm_ver "$INSTALLED_VERSION")
if [[ -n "$_CLEAN_VER" ]]; then
    mkdir -p /etc/ankora
    printf '%s\n' "$_CLEAN_VER" > /etc/ankora/installed-version
    printf '%s\n' "$_CLEAN_VER" > /etc/ankora/version
    chmod 0644 /etc/ankora/installed-version /etc/ankora/version
    if [[ -x /usr/local/sbin/ankora-sync-base-files ]]; then
        /usr/local/sbin/ankora-sync-base-files --version "$_CLEAN_VER" --quiet || true
    fi
fi

rm -f "$CANONICAL_PATH"

echo "UPDATE_SUCCESS:Paket kuruldu (v${INSTALLED_VERSION}). Yeni sürümün devreye girmesi için oturumu yeniden başlatın."
exit 0
