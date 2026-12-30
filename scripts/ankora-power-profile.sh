#!/bin/bash
# ==============================================================================
# Ankora Linux — Guc Profili Yardimcisi (/usr/local/bin/ankora-power-profile)
# power-profiles-daemon (powerprofilesctl) oncelikli, yoksa ACPI platform_profile
# veya cpufreq scaling_governor uzerinden guvenli geri donus saglar.
# Kullanim:
#   ankora-power-profile status [--json]
#   ankora-power-profile set <power-saver|balanced|performance>
# ==============================================================================

set -euo pipefail
export PATH="/usr/sbin:/usr/bin:/sbin:/bin"

ACPI_PROFILE="/sys/firmware/acpi/platform_profile"
ACPI_CHOICES="/sys/firmware/acpi/platform_profile_choices"

get_status() {
    local backend="none"
    local current="balanced"

    if command -v powerprofilesctl >/dev/null 2>&1; then
        local out
        if out="$(powerprofilesctl get 2>/dev/null)" && [ -n "$out" ]; then
            backend="power-profiles-daemon"
            current="$out"
        fi
    fi

    if [ "$backend" = "none" ] && [ -r "$ACPI_PROFILE" ]; then
        local acpi_val
        acpi_val="$(tr -d '[:space:]' < "$ACPI_PROFILE" 2>/dev/null || true)"
        case "$acpi_val" in
            low-power|quiet) current="power-saver"; backend="acpi" ;;
            balanced|balanced-performance) current="balanced"; backend="acpi" ;;
            performance) current="performance"; backend="acpi" ;;
        esac
    fi

    if [ "$backend" = "none" ] && [ -r /sys/devices/system/cpu/cpufreq/policy0/scaling_governor ]; then
        local gov
        gov="$(tr -d '[:space:]' < /sys/devices/system/cpu/cpufreq/policy0/scaling_governor 2>/dev/null || true)"
        case "$gov" in
            powersave) current="power-saver"; backend="cpufreq" ;;
            performance) current="performance"; backend="cpufreq" ;;
            *) current="balanced"; backend="cpufreq" ;;
        esac
    fi

    if [ "${1:-}" = "--json" ]; then
        printf '{"profile":"%s","backend":"%s"}\n' "$current" "$backend"
    else
        printf '%s\n' "$current"
    fi
}

set_profile() {
    local target="${1:-}"
    case "$target" in
        power-saver|balanced|performance) ;;
        *)
            echo "[HATA] Gecersiz profil: yalnizca power-saver, balanced veya performance kabul edilir." >&2
            exit 2
            ;;
    esac

    if command -v powerprofilesctl >/dev/null 2>&1; then
        if powerprofilesctl set "$target" 2>/dev/null; then
            printf '%s\n' "$target"
            return 0
        fi
    fi

    # Sysfs yazimi yalnizca root yetkisiyle ve sembolik bag olmayan hedeflere yapilir
    if [ "${EUID:-$(id -u)}" -ne 0 ]; then
        echo "[HATA] Guc profili degisikligi icin yetki veya power-profiles-daemon gerekli." >&2
        exit 1
    fi

    if [ -w "$ACPI_PROFILE" ] && [ ! -L "$ACPI_PROFILE" ]; then
        local mapped=""
        local choices=""
        [ -r "$ACPI_CHOICES" ] && choices="$(cat "$ACPI_CHOICES" 2>/dev/null || true)"
        case "$target" in
            power-saver)
                if printf ' %s ' "$choices" | grep -q ' low-power '; then
                    mapped="low-power"
                elif printf ' %s ' "$choices" | grep -q ' quiet '; then
                    mapped="quiet"
                fi
                ;;
            balanced)
                if printf ' %s ' "$choices" | grep -q ' balanced '; then
                    mapped="balanced"
                fi
                ;;
            performance)
                if printf ' %s ' "$choices" | grep -q ' performance '; then
                    mapped="performance"
                fi
                ;;
        esac
        if [ -n "$mapped" ]; then
            printf '%s\n' "$mapped" > "$ACPI_PROFILE"
            printf '%s\n' "$target"
            return 0
        fi
    fi

    local gov_target="schedutil"
    case "$target" in
        power-saver) gov_target="powersave" ;;
        balanced) gov_target="schedutil" ;;
        performance) gov_target="performance" ;;
    esac

    local applied=0
    local gov_file
    for gov_file in /sys/devices/system/cpu/cpufreq/policy*/scaling_governor; do
        [ -w "$gov_file" ] && [ ! -L "$gov_file" ] || continue
        if printf '%s\n' "$gov_target" > "$gov_file" 2>/dev/null; then
            applied=1
        fi
    done

    if [ "$applied" -eq 1 ]; then
        printf '%s\n' "$target"
        return 0
    fi

    echo "[HATA] Desteklenen bir guc profili arayuzu bulunamadi." >&2
    exit 1
}

CMD="${1:-status}"
case "$CMD" in
    status)
        get_status "${2:-}"
        ;;
    set)
        set_profile "${2:-}"
        ;;
    *)
        echo "Kullanim: ankora-power-profile <status [--json] | set <power-saver|balanced|performance>>" >&2
        exit 2
        ;;
esac
