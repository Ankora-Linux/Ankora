#!/bin/bash
# ==============================================================================
# ISO Stage 02b: Çekirdek Bellek Koruması (earlyoom), FAZ-1 Modülleri,
# CPU Microcode ve Gerçek Dizüstü Güç/Parlaklık Yapılandırması
# (scripts/build-iso.sh tarafından source edilir)
# ==============================================================================

echo "[2b/8] Bellek koruması (earlyoom), microcode, FAZ-1 modülleri ve dizüstü güç servisleri kuruluyor..."

chroot "$CHROOT_DIR" /bin/bash -e << 'CORETUNING'
export DEBIAN_FRONTEND=noninteractive
export LC_ALL=C

# 02-chroot-setup sonunda apt listeleri temizlendigi icin once paket dizinini tazele
apt-get update -qq || true

# İsteğe bağlı sistem iyileştirme paketleri (depo durumuna göre tek tek kurulur)
for _sys_opt in \
    earlyoom \
    pciutils \
    tlp \
    acpid \
    acpi-support-base \
    thermald \
    intel-microcode \
    amd64-microcode \
    picom \
    grub-btrfs \
    fonts-liberation2 \
    fonts-crosextra-carlito \
    fonts-crosextra-caladea; do
    if apt-cache show "$_sys_opt" >/dev/null 2>&1; then
        if apt-get install -y --no-install-recommends "$_sys_opt"; then
            echo "[OK] İsteğe bağlı çekirdek paketi kuruldu: $_sys_opt"
        else
            echo "[UYARI] İsteğe bağlı çekirdek paketi kurulamadı: $_sys_opt" >&2
        fi
    fi
done
unset _sys_opt
apt-get clean >/dev/null 2>&1 || true

# Kernel ZRAM bellek optimizasyonları (Linux 6.12 ZRAM zstd + performans kayıpsız düşük RAM)
mkdir -p /etc/sysctl.d
cat << 'SYSCTL_ZRAM' > /etc/sysctl.d/99-zram.conf
vm.swappiness = 130
vm.page-cluster = 0
vm.vfs_cache_pressure = 100
vm.watermark_boost_factor = 0
vm.watermark_scale_factor = 125
vm.dirty_background_bytes = 16777216
vm.dirty_bytes = 67108864
kernel.sched_autogroup_enabled = 1
SYSCTL_ZRAM

# Tek seferlik Linux 6.12 bellek ayarlayıcısı (THP madvise + MGLRU + RAM'e göre min_free_kbytes)
# Arka planda süreç bırakmaz; açılışta çekirdek düğümlerini ayarlayıp çıkar.
cat << 'MEMTUNE_INIT' > /etc/init.d/ankora-mem-tune
#!/bin/sh
### BEGIN INIT INFO
# Provides:          ankora-mem-tune
# Required-Start:    $local_fs
# Required-Stop:
# Default-Start:     2 3 4 5
# Default-Stop:
# Short-Description: Ankora Linux 6.12 THP madvise, MGLRU ve uyarlanabilir min_free_kbytes
### END INIT INFO
case "$1" in
  start|restart|force-reload)
    [ -w /sys/kernel/mm/transparent_hugepage/enabled ] && \
      printf 'madvise' > /sys/kernel/mm/transparent_hugepage/enabled 2>/dev/null || true
    [ -w /sys/kernel/mm/transparent_hugepage/defrag ] && \
      printf 'defer+madvise' > /sys/kernel/mm/transparent_hugepage/defrag 2>/dev/null || true
    if [ -w /sys/kernel/mm/lru_gen/enabled ]; then
      printf '7' > /sys/kernel/mm/lru_gen/enabled 2>/dev/null \
        || printf 'y' > /sys/kernel/mm/lru_gen/enabled 2>/dev/null || true
    fi
    if [ -w /sys/kernel/mm/lru_gen/min_ttl_ms ]; then
      printf '1000' > /sys/kernel/mm/lru_gen/min_ttl_ms 2>/dev/null || true
    fi
    MEM_KB=$(awk '/^MemTotal:/ {print $2; exit}' /proc/meminfo 2>/dev/null || echo 0)
    if [ -w /proc/sys/vm/min_free_kbytes ] && [ -n "$MEM_KB" ] && [ "$MEM_KB" -gt 0 ] 2>/dev/null; then
      if [ "$MEM_KB" -le 2200000 ]; then
        printf '16384' > /proc/sys/vm/min_free_kbytes 2>/dev/null || true
      elif [ "$MEM_KB" -le 4400000 ]; then
        printf '24576' > /proc/sys/vm/min_free_kbytes 2>/dev/null || true
      else
        printf '32768' > /proc/sys/vm/min_free_kbytes 2>/dev/null || true
      fi
    fi
    ;;
esac
exit 0
MEMTUNE_INIT
chmod 0755 /etc/init.d/ankora-mem-tune
update-rc.d ankora-mem-tune defaults 06 94 2>/dev/null || true

# FAZ-1/2/3 dokunmatik çekirdek modüllerini açılışta garantiye al
mkdir -p /etc/modules-load.d
cat << 'TOUCHMODS' > /etc/modules-load.d/ankora-touch.conf
hid_multitouch
usbtouchscreen
TOUCHMODS
for _tm in hid_multitouch usbtouchscreen; do
    grep -qx "$_tm" /etc/modules 2>/dev/null || echo "$_tm" >> /etc/modules
done
unset _tm

# EarlyOOM: Düşük bellekli PC'lerde masaüstü kilitlenmeden önce erken OOM koruması (SysVinit)
mkdir -p /etc/default
cat << 'EARLYOOM_DEF' > /etc/default/earlyoom
EARLYOOM_ARGS="-m 5 -s 10 -r 60 --avoid '(^|/)(ayaz-de|openbox|Xorg|lightdm|dbus-daemon|init)$' --prefer '(^|/)(WebKitWebProcess|brave|chrome|chromium|firefox|zen-bin|ollama)$'"
EARLYOOM_DEF
if command -v earlyoom >/dev/null 2>&1; then
    echo "[OK] earlyoom kurulu ve SysVinit servisi yapılandırılıyor."
    cat << 'EARLYOOM_INIT' > /etc/init.d/earlyoom
#!/bin/sh
### BEGIN INIT INFO
# Provides:          earlyoom
# Required-Start:    $local_fs
# Required-Stop:     $local_fs
# Default-Start:     2 3 4 5
# Default-Stop:      0 1 6
# Short-Description: Erken bellek koruyucu (earlyoom)
### END INIT INFO
DAEMON=/usr/bin/earlyoom
PIDFILE=/var/run/earlyoom.pid
[ -x "$DAEMON" ] || exit 0
[ -r /etc/default/earlyoom ] && . /etc/default/earlyoom
case "$1" in
  start)
    if [ -f "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null; then
      exit 0
    fi
    # shellcheck disable=SC2086
    start-stop-daemon --start --background --quiet --make-pidfile --pidfile "$PIDFILE" \
      --exec "$DAEMON" -- ${EARLYOOM_ARGS:--m 5 -s 10 -r 60}
    ;;
  stop)
    start-stop-daemon --stop --quiet --retry 5 --pidfile "$PIDFILE" 2>/dev/null || true
    rm -f "$PIDFILE"
    ;;
  restart|force-reload)
    "$0" stop
    "$0" start
    ;;
  status)
    if [ -f "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null; then
      echo "earlyoom çalışıyor"
    else
      echo "earlyoom durduruldu"
      exit 3
    fi
    ;;
  *)
    echo "Kullanım: $0 {start|stop|restart|status}" >&2
    exit 1
    ;;
esac
exit 0
EARLYOOM_INIT
    chmod 0755 /etc/init.d/earlyoom
    update-rc.d earlyoom defaults 10 90 2>/dev/null || true
fi

# PulseAudio düşük bellek yapılandırması (boştayken hızlı uyku + küçük SHM)
mkdir -p /etc/pulse/daemon.conf.d
cat << 'PA_LOWMEM' > /etc/pulse/daemon.conf.d/99-ankora-lowmem.conf
enable-shm = no
shm-size-mb = 4
resample-method = speex-float-1
exit-idle-time = 20
PA_LOWMEM

# Dizüstü güç yönetimi: TLP + acpid + thermald + elogind kapak uykusu + pil şarj eşiği servisi
mkdir -p /etc/tlp.d /etc/elogind/logind.conf.d /etc/ankora
cat << 'TLP_CONF' > /etc/tlp.d/99-ankora.conf
TLP_ENABLE=1
CPU_SCALING_GOVERNOR_ON_AC=schedutil
CPU_SCALING_GOVERNOR_ON_BAT=powersave
CPU_ENERGY_PERF_POLICY_ON_AC=balance_performance
CPU_ENERGY_PERF_POLICY_ON_BAT=power
WIFI_PWR_ON_AC=off
WIFI_PWR_ON_BAT=on
SOUND_POWER_SAVE_ON_AC=0
SOUND_POWER_SAVE_ON_BAT=1
PCIE_ASPM_ON_BAT=powersupersave
RUNTIME_PM_ON_AC=on
RUNTIME_PM_ON_BAT=auto
USB_AUTOSUSPEND=1
TLP_CONF

cat << 'ELOGIND_PWR' > /etc/elogind/logind.conf.d/99-ankora-power.conf
[Login]
HandlePowerKey=poweroff
HandleLidSwitch=suspend
HandleLidSwitchExternalPower=suspend
HandleLidSwitchDocked=ignore
ELOGIND_PWR

for _psvc in tlp acpid thermald; do
    if [ -f "/etc/init.d/$_psvc" ]; then
        update-rc.d "$_psvc" defaults 2>/dev/null || true
    fi
done
unset _psvc

cat << 'ANKORA_PWR_INIT' > /etc/init.d/ankora-power
#!/bin/sh
### BEGIN INIT INFO
# Provides:          ankora-power
# Required-Start:    $local_fs
# Required-Stop:
# Default-Start:     2 3 4 5
# Default-Stop:
# Short-Description: Ankora pil şarj sınırı ve güç politikası yükleyici
### END INIT INFO
CONF="/etc/ankora/battery-limit.conf"
case "$1" in
  start|restart|force-reload)
    if [ -r "$CONF" ]; then
      LIMIT="$(sed -n 's/^CHARGE_LIMIT=//p' "$CONF" | head -n 1 | tr -cd '0-9')"
      if [ -n "$LIMIT" ] && [ "$LIMIT" -ge 60 ] 2>/dev/null && [ "$LIMIT" -le 100 ] 2>/dev/null; then
        for bat in /sys/class/power_supply/BAT*; do
          [ -d "$bat" ] || continue
          if [ -w "$bat/charge_control_end_threshold" ]; then
            printf '%s' "$LIMIT" > "$bat/charge_control_end_threshold" 2>/dev/null || true
          elif [ -w "$bat/charge_stop_threshold" ]; then
            printf '%s' "$LIMIT" > "$bat/charge_stop_threshold" 2>/dev/null || true
          fi
        done
        for cm in /sys/bus/platform/drivers/ideapad_acpi/VPC*/conservation_mode; do
          [ -w "$cm" ] || continue
          if [ "$LIMIT" -lt 95 ]; then
            printf '1' > "$cm" 2>/dev/null || true
          else
            printf '0' > "$cm" 2>/dev/null || true
          fi
        done
      fi
    fi
    ;;
esac
exit 0
ANKORA_PWR_INIT
chmod 0755 /etc/init.d/ankora-power
update-rc.d ankora-power defaults 20 80 2>/dev/null || true

# Kullanılmayan ek sanal konsolları (tty3..tty6) devre dışı bırak: ~10-16 MB RAM tasarrufu
# (tty1 masaüstü ve tty2 acil kurtarma kabuğu korunur)
if [ -f /etc/inittab ]; then
    sed -i -E 's/^([3-6]:[0-9]+:respawn:.*getty.*tty[3-6])/#\1/' /etc/inittab 2>/dev/null || true
fi

# Boşta gereksiz bellek tüketen isteğe bağlı SysVinit arka plan servislerini açılıştan kaldır
# (Yerel tarama simple-scan ve ağ/yazıcı temel akışı etkilenmez; gerekirse elle başlatılabilir)
for _idle_svc in cups-browsed saned avahi-daemon exim4 rsync rpcbind ModemManager speech-dispatcher; do
    if [ -f "/etc/init.d/$_idle_svc" ]; then
        update-rc.d -f "$_idle_svc" remove 2>/dev/null || true
    fi
done
unset _idle_svc
CORETUNING

# Donanım ekran parlaklığı udev kuralını (video grubu) chroot'a yerleştir
mkdir -p "$CHROOT_DIR/lib/udev/rules.d"
if [ -f "$ROOT_DIR/scripts/90-ankora-backlight.rules" ]; then
    cp "$ROOT_DIR/scripts/90-ankora-backlight.rules" "$CHROOT_DIR/lib/udev/rules.d/90-ankora-backlight.rules" || true
    sed -i 's/\r$//' "$CHROOT_DIR/lib/udev/rules.d/90-ankora-backlight.rules" 2>/dev/null || true
fi
