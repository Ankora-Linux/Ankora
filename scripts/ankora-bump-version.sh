#!/bin/bash
# ==============================================================================
# Ankora Linux — Tek Komutla Merkezi Sürüm Eşitleme Aracı
# VERSION dosyasını tek kaynak kabul eder; derleme manifestlerini ve
# Calamares marka tanımını otomatik günceller.
# Kullanım: bash scripts/ankora-bump-version.sh 5.2.0 [Spark]
# ==============================================================================

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
NEW_VER="${1:-}"
CODENAME="${2:-Spark}"

if [ -z "$NEW_VER" ]; then
    if [ -f "$ROOT_DIR/VERSION" ]; then
        NEW_VER=$(tr -d '[:space:]\r' < "$ROOT_DIR/VERSION")
    fi
fi

if ! printf '%s' "$NEW_VER" | grep -qE '^[0-9]+\.[0-9]+\.[0-9]+([+-][0-9A-Za-z.-]+)?$'; then
    echo "[HATA] Geçerli semver sürüm girin (ör. 5.0.9): '$NEW_VER'" >&2
    exit 1
fi

printf '%s\n' "$NEW_VER" > "$ROOT_DIR/VERSION"

if [ -f "$ROOT_DIR/src-tauri/tauri.conf.json" ]; then
    sed -i -E "0,/\"version\"[[:space:]]*:[[:space:]]*\"[^\"]+\"/s//\"version\": \"${NEW_VER}\"/" \
        "$ROOT_DIR/src-tauri/tauri.conf.json"
fi

if [ -f "$ROOT_DIR/src-tauri/Cargo.toml" ]; then
    sed -i -E "0,/^version[[:space:]]*=[[:space:]]*\"[^\"]+\"/s//version = \"${NEW_VER}\"/" \
        "$ROOT_DIR/src-tauri/Cargo.toml"
fi

if [ -f "$ROOT_DIR/src-tauri/Cargo.lock" ]; then
    awk -v ver="$NEW_VER" '
        /^name = "ayaz-de"$/ { in_pkg = 1; print; next }
        in_pkg && /^version = "/ { print "version = \"" ver "\""; in_pkg = 0; next }
        { print }
    ' "$ROOT_DIR/src-tauri/Cargo.lock" > "$ROOT_DIR/src-tauri/Cargo.lock.tmp"
    mv "$ROOT_DIR/src-tauri/Cargo.lock.tmp" "$ROOT_DIR/src-tauri/Cargo.lock"
fi

if [ -f "$ROOT_DIR/package.json" ]; then
    sed -i -E "0,/\"version\"[[:space:]]*:[[:space:]]*\"[^\"]+\"/s//\"version\": \"${NEW_VER}\"/" \
        "$ROOT_DIR/package.json"
fi

if [ -f "$ROOT_DIR/scripts/calamares/branding/ankora/branding.desc" ]; then
    sed -i -E \
        -e "s|^([[:space:]]*version:[[:space:]]*)\".*\"|\1\"${NEW_VER} ${CODENAME}\"|" \
        -e "s|^([[:space:]]*shortVersion:[[:space:]]*)\".*\"|\1\"${NEW_VER}\"|" \
        -e "s|^([[:space:]]*versionedName:[[:space:]]*)\".*\"|\1\"Ankora Linux ${NEW_VER} (${CODENAME})\"|" \
        -e "s|^([[:space:]]*shortVersionedName:[[:space:]]*)\".*\"|\1\"Ankora ${NEW_VER}\"|" \
        "$ROOT_DIR/scripts/calamares/branding/ankora/branding.desc"
fi

if [ -f "$ROOT_DIR/scripts/plymouth-theme-ankora/ankora.script" ]; then
    sed -i -E \
        "s|Ankora Linux [0-9]+(\.[0-9]+)+[[:space:]]*\|[[:space:]]*[A-Za-z0-9_-]+|Ankora Linux ${NEW_VER}  |  ${CODENAME}|g" \
        "$ROOT_DIR/scripts/plymouth-theme-ankora/ankora.script"
fi

if [ -f "$ROOT_DIR/scripts/grub-theme-ankora/theme.txt" ]; then
    sed -i -E \
        "s|Ankora Linux [0-9]+(\.[0-9]+)+[[:space:]]*-[[:space:]]*[A-Za-z0-9_-]+|Ankora Linux ${NEW_VER}  -  ${CODENAME}|g" \
        "$ROOT_DIR/scripts/grub-theme-ankora/theme.txt"
fi

if [ -f "$ROOT_DIR/README.md" ]; then
    sed -i -E "s|S%C3%9CR%C3%9CM-[0-9]+(\.[0-9]+)+-|S%C3%9CR%C3%9CM-${NEW_VER}-|g" "$ROOT_DIR/README.md"
fi

echo "[OK] Merkezi sürüm eşitlendi: ${NEW_VER} (${CODENAME})"
