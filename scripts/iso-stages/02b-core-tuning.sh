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

# ZRAM: Tek kaynak sıkıştırılmış RAM takas alanı (systemd servisi)
mkdir -p /usr/local/sbin /etc/systemd/system
cat << 'ZRAMSETUP' > /usr/local/sbin/ankora-zram-setup
#!/bin/sh
case "${1:-start}" in
  start)
    modprobe zram num_devices=1 2>/dev/null || true
    if [ -e /dev/zram0 ]; then
      for alg in zstd lz4 lzo; do
        if grep -q "$alg" /sys/block/zram0/comp_algorithm 2>/dev/null; then
          echo "$alg" > /sys/block/zram0/comp_algorithm 2>/dev/null && break
        fi
      done
      MEM_TOTAL_KB=$(awk '/^MemTotal:/ {print $2; exit}' /proc/meminfo 2>/dev/null || echo 0)
      if [ -n "$MEM_TOTAL_KB" ] && [ "$MEM_TOTAL_KB" -gt 0 ] 2>/dev/null; then
        DISKSIZE=$(( MEM_TOTAL_KB * 1024 / 2 ))
      else
        DISKSIZE=1073741824
      fi
      echo "$DISKSIZE" > /sys/block/zram0/disksize 2>/dev/null || true
      mkswap /dev/zram0 >/dev/null 2>&1 || true
      swapon -p 100 /dev/zram0 2>/dev/null || true
    fi
    ;;
  stop)
    swapoff /dev/zram0 2>/dev/null || true
    echo 1 > /sys/block/zram0/reset 2>/dev/null || true
    ;;
esac
exit 0
ZRAMSETUP
chmod 0755 /usr/local/sbin/ankora-zram-setup

cat << 'ZRAMUNIT' > /etc/systemd/system/ankora-zram.service
[Unit]
Description=Ankora ZRAM Compressed Swap
DefaultDependencies=no
After=local-fs.target
Before=swap.target multi-user.target

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/usr/local/sbin/ankora-zram-setup start
ExecStop=/usr/local/sbin/ankora-zram-setup stop

[Install]
WantedBy=multi-user.target
ZRAMUNIT
chmod 0644 /etc/systemd/system/ankora-zram.service
systemctl disable zramswap.service 2>/dev/null || true
systemctl mask zramswap.service 2>/dev/null || true
systemctl enable ankora-zram.service 2>/dev/null || true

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
mkdir -p /usr/local/sbin /etc/systemd/system
cat << 'MEMTUNE_BIN' > /usr/local/sbin/ankora-mem-tune
#!/bin/sh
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
exit 0
MEMTUNE_BIN
chmod 0755 /usr/local/sbin/ankora-mem-tune

cat << 'MEMTUNE_UNIT' > /etc/systemd/system/ankora-mem-tune.service
[Unit]
Description=Ankora Linux 6.12 Memory Tuning (THP madvise and MGLRU)
After=local-fs.target

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/usr/local/sbin/ankora-mem-tune

[Install]
WantedBy=multi-user.target
MEMTUNE_UNIT
chmod 0644 /etc/systemd/system/ankora-mem-tune.service
systemctl enable ankora-mem-tune.service 2>/dev/null || true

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

# EarlyOOM: Düşük bellekli PC'lerde masaüstü kilitlenmeden önce erken OOM koruması (systemd)
mkdir -p /etc/default
cat << 'EARLYOOM_DEF' > /etc/default/earlyoom
EARLYOOM_ARGS="-m 5 -s 10 -r 60 --avoid '(^|/)(systemd|systemd-journald|systemd-logind|ayaz-de|openbox|Xorg|lightdm|dbus-daemon)$' --prefer '(^|/)(WebKitWebProcess|brave|chrome|chromium|firefox|zen-bin|ollama)$'"
EARLYOOM_DEF
if command -v earlyoom >/dev/null 2>&1; then
    echo "[OK] earlyoom kurulu ve systemd servisi etkinleştiriliyor."
    systemctl enable earlyoom.service 2>/dev/null || true
fi

# PulseAudio düşük bellek yapılandırması (yedek modda boştayken hızlı uyku + küçük SHM)
mkdir -p /etc/pulse/daemon.conf.d
cat << 'PA_LOWMEM' > /etc/pulse/daemon.conf.d/99-ankora-lowmem.conf
enable-shm = no
shm-size-mb = 4
resample-method = speex-float-1
exit-idle-time = 20
PA_LOWMEM

# PipeWire ve WirePlumber düşük bellek yapılandırması (Debian 13 varsayılan ses yığını)
mkdir -p /etc/pipewire/pipewire.conf.d /etc/wireplumber/wireplumber.conf.d
cat << 'PW_LOWMEM' > /etc/pipewire/pipewire.conf.d/99-ankora-lowmem.conf
context.properties = {
    default.clock.min-quantum = 512
    default.clock.quantum = 1024
    link.max-buffers = 16
}
PW_LOWMEM
chmod 0644 /etc/pipewire/pipewire.conf.d/99-ankora-lowmem.conf

cat << 'WP_LOWMEM' > /etc/wireplumber/wireplumber.conf.d/99-ankora-lowmem.conf
wireplumber.profiles = {
    main = {
        monitor.v4l2 = disabled
        monitor.libcamera = disabled
    }
}
monitor.alsa.rules = [
    {
        matches = [
            { node.name = "~alsa_input.*" }
            { node.name = "~alsa_output.*" }
        ]
        actions = {
            update-props = {
                session.suspend-timeout-seconds = 5
            }
        }
    }
]
WP_LOWMEM
chmod 0644 /etc/wireplumber/wireplumber.conf.d/99-ankora-lowmem.conf

# Dizüstü güç yönetimi: TLP + acpid + thermald + systemd-logind kapak uykusu + pil şarj eşiği servisi
mkdir -p /etc/tlp.d /etc/systemd/logind.conf.d /etc/systemd/journald.conf.d /etc/systemd/system.conf.d /etc/systemd/coredump.conf.d /etc/ankora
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

cat << 'LOGIND_PWR' > /etc/systemd/logind.conf.d/99-ankora-power.conf
[Login]
HandlePowerKey=poweroff
HandleLidSwitch=suspend
HandleLidSwitchExternalPower=suspend
HandleLidSwitchDocked=ignore
NAutoVTs=2
ReserveVT=2
LOGIND_PWR
chmod 0644 /etc/systemd/logind.conf.d/99-ankora-power.conf

cat << 'JOURNAL_LOWMEM' > /etc/systemd/journald.conf.d/99-ankora-lowmem.conf
[Journal]
Storage=auto
Compress=yes
RuntimeMaxUse=16M
RuntimeMaxFileSize=4M
SystemMaxUse=48M
MaxRetentionSec=7day
JOURNAL_LOWMEM
chmod 0644 /etc/systemd/journald.conf.d/99-ankora-lowmem.conf

cat << 'SYSD_FASTBOOT' > /etc/systemd/system.conf.d/99-ankora-fastboot.conf
[Manager]
DefaultTimeoutStartSec=15s
DefaultTimeoutStopSec=10s
DefaultLimitNOFILE=1024:524288
SYSD_FASTBOOT
chmod 0644 /etc/systemd/system.conf.d/99-ankora-fastboot.conf

cat << 'COREDUMP_OFF' > /etc/systemd/coredump.conf.d/99-ankora.conf
[Coredump]
Storage=none
ProcessSizeMax=0
COREDUMP_OFF
chmod 0644 /etc/systemd/coredump.conf.d/99-ankora.conf

# Canlı oturumda ve açılışın ilk 15 dakikasında APT zamanlayıcı RAM sıçramasını önle
for _apt_timer in apt-daily.timer apt-daily-upgrade.timer; do
    mkdir -p "/etc/systemd/system/${_apt_timer}.d"
    cat << 'APT_GUARD' > "/etc/systemd/system/${_apt_timer}.d/99-ankora-live-guard.conf"
[Unit]
ConditionPathExists=/etc/ankora/installed
[Timer]
OnBootSec=15min
APT_GUARD
    chmod 0644 "/etc/systemd/system/${_apt_timer}.d/99-ankora-live-guard.conf"
done
unset _apt_timer

# thermald yalnızca Intel işlemcilerde, bluetoothd yalnızca Bluetooth donanımı varken açılır
mkdir -p /etc/systemd/system/thermald.service.d /etc/systemd/system/bluetooth.service.d
cat << 'THERMALD_INTEL' > /etc/systemd/system/thermald.service.d/99-ankora-intel-only.conf
[Unit]
ConditionPathExists=/sys/devices/system/cpu/cpu0/cpufreq

[Service]
ExecCondition=/bin/sh -c 'grep -q GenuineIntel /proc/cpuinfo'
THERMALD_INTEL
chmod 0644 /etc/systemd/system/thermald.service.d/99-ankora-intel-only.conf

cat << 'BT_HWONLY' > /etc/systemd/system/bluetooth.service.d/99-ankora-hw-only.conf
[Unit]
ConditionPathIsDirectory=/sys/class/bluetooth
BT_HWONLY
chmod 0644 /etc/systemd/system/bluetooth.service.d/99-ankora-hw-only.conf

for _psvc in tlp.service thermald.service; do
    systemctl enable "$_psvc" 2>/dev/null || true
done
unset _psvc

cat << 'ANKORA_PWR_BIN' > /usr/local/sbin/ankora-power-apply
#!/bin/sh
CONF="/etc/ankora/battery-limit.conf"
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
exit 0
ANKORA_PWR_BIN
chmod 0755 /usr/local/sbin/ankora-power-apply

cat << 'ANKORA_PWR_UNIT' > /etc/systemd/system/ankora-power.service
[Unit]
Description=Ankora Battery Charge Limit and Power Policy
After=local-fs.target

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/usr/local/sbin/ankora-power-apply

[Install]
WantedBy=multi-user.target
ANKORA_PWR_UNIT
chmod 0644 /etc/systemd/system/ankora-power.service
systemctl enable ankora-power.service 2>/dev/null || true

# Yazıcıyı soket aktivasyonuyla aç (~25-35 MB boşta RAM tasarrufu) ve gereksiz servisleri kapat
systemctl disable cups.service 2>/dev/null || true
systemctl enable cups.socket 2>/dev/null || true
for _idle_svc in \
    acpid.service \
    acpid.socket \
    cups-browsed.service \
    saned.socket \
    avahi-daemon.service \
    avahi-daemon.socket \
    exim4.service \
    rsync.service \
    rpcbind.service \
    ModemManager.service \
    speech-dispatcher.service \
    NetworkManager-wait-online.service \
    systemd-networkd-wait-online.service; do
    systemctl disable "$_idle_svc" 2>/dev/null || true
    systemctl mask "$_idle_svc" 2>/dev/null || true
done
unset _idle_svc
CORETUNING

# Donanım ekran parlaklığı udev kuralını (video grubu) chroot'a yerleştir
mkdir -p "$CHROOT_DIR/lib/udev/rules.d"
if [ -f "$ROOT_DIR/scripts/90-ankora-backlight.rules" ]; then
    cp "$ROOT_DIR/scripts/90-ankora-backlight.rules" "$CHROOT_DIR/lib/udev/rules.d/90-ankora-backlight.rules" || true
    sed -i 's/\r$//' "$CHROOT_DIR/lib/udev/rules.d/90-ankora-backlight.rules" 2>/dev/null || true
fi
