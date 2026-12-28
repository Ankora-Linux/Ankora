#!/bin/bash
# ==============================================================================
# Ankora Linux — systemd Kullanıcı Ses Oturumu Başlatıcı
# PipeWire + WirePlumber + pipewire-pulse yığınını temiz sırayla başlatır;
# systemd --user yoksa doğrudan başlatmaya, PipeWire yoksa PulseAudio'ya düşer.
# ==============================================================================
set -u

_uid="$(id -u)"

if [ -z "${XDG_RUNTIME_DIR:-}" ] || [ ! -d "${XDG_RUNTIME_DIR}" ]; then
    if [ -d "/run/user/${_uid}" ] && [ -w "/run/user/${_uid}" ]; then
        export XDG_RUNTIME_DIR="/run/user/${_uid}"
    else
        _xr="/tmp/ankora-runtime-${_uid}"
        mkdir -p "$_xr" 2>/dev/null || true
        chmod 0700 "$_xr" 2>/dev/null || true
        export XDG_RUNTIME_DIR="$_xr"
    fi
fi

export PIPEWIRE_RUNTIME_DIR="$XDG_RUNTIME_DIR"

if command -v pipewire >/dev/null 2>&1 \
   && command -v pipewire-pulse >/dev/null 2>&1 \
   && command -v wireplumber >/dev/null 2>&1; then
    # Çakışan eski PulseAudio oturum süreci varsa sessizce durdur
    if pgrep -u "$_uid" -x pulseaudio >/dev/null 2>&1; then
        pulseaudio --kill >/dev/null 2>&1 || pkill -u "$_uid" -x pulseaudio 2>/dev/null || true
        sleep 0.2
    fi

    if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1 \
       && systemctl --user status >/dev/null 2>&1; then
        systemctl --user start pipewire.socket pipewire-pulse.socket wireplumber.service >/dev/null 2>&1 && exit 0
    fi

    if ! pgrep -u "$_uid" -x pipewire >/dev/null 2>&1; then
        pipewire >/dev/null 2>&1 &
        _pw_wait=0
        while [ "$_pw_wait" -lt 20 ]; do
            [ -S "${XDG_RUNTIME_DIR}/pipewire-0" ] && break
            sleep 0.1
            _pw_wait=$((_pw_wait + 1))
        done
    fi

    if ! pgrep -u "$_uid" -x wireplumber >/dev/null 2>&1; then
        wireplumber >/dev/null 2>&1 &
    fi

    if ! pgrep -u "$_uid" -x pipewire-pulse >/dev/null 2>&1; then
        pipewire-pulse >/dev/null 2>&1 &
    fi
    exit 0
fi

# Yedek yol: PipeWire kurulu olmayan kurulumlarda PulseAudio
if command -v pulseaudio >/dev/null 2>&1; then
    pulseaudio --start --exit-idle-time=20 >/dev/null 2>&1 || true
fi
exit 0
