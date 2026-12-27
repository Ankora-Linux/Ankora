use crate::common::*;
#[cfg(target_os = "linux")]
use crate::security::{is_session_locked_internal, SESSION_UNLOCK_PERMITTED_UNTIL};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn is_systemd_active() -> bool {
    Path::new("/run/systemd/system").is_dir()
}

fn ayaz_runtime_file(filename: &str) -> PathBuf {
    let base_dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_dir())
        .map(|p| p.join("ayaz"))
        .unwrap_or_else(|| get_ankora_config_dir().join("runtime"));
    if fs::symlink_metadata(&base_dir)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        return get_ankora_config_dir().join("runtime").join(filename);
    }
    let _ = fs::create_dir_all(&base_dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&base_dir, fs::Permissions::from_mode(0o700));
    }
    base_dir.join(filename)
}

pub(crate) fn parse_systemctl_service_state(output: &str) -> (bool, bool) {
    let mut lines = output.lines().map(|l| l.trim());
    let load_state = lines.next().unwrap_or("");
    let active_state = lines.next().unwrap_or("");
    (load_state == "loaded", active_state == "active")
}

// /proc/stat ilk satırındaki kümülatif sayaçlar: (toplam, boşta).
fn read_cpu_counters() -> Option<(u64, u64)> {
    let s = fs::read_to_string("/proc/stat").ok()?;
    let line = s.lines().next()?;
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.first() != Some(&"cpu") {
        return None;
    }
    let vals: Vec<u64> = parts[1..].iter().filter_map(|v| v.parse().ok()).collect();
    if vals.len() < 4 {
        return None;
    }
    let total: u64 = vals.iter().sum();
    let idle = vals[3] + *vals.get(4).unwrap_or(&0);
    Some((total, idle))
}

// İki çağrı arasındaki farktan doluluk yüzdesi; ilk çağrıda 0.0 döner.
fn sample_cpu_percent() -> f64 {
    static PREV: Mutex<Option<(u64, u64)>> = Mutex::new(None);
    let cur = match read_cpu_counters() {
        Some(c) => c,
        None => return 0.0,
    };
    let mut prev = match PREV.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let pct = match *prev {
        Some((pt, pi)) if cur.0 > pt => {
            let dt = cur.0 - pt;
            let di = cur.1.saturating_sub(pi);
            100.0 * (1.0 - (di as f64 / dt as f64))
        }
        _ => 0.0,
    };
    *prev = Some(cur);
    pct.clamp(0.0, 100.0)
}

// Kök bölünümün kullanımı: (kullanılan GB, toplam GB, %) — 60 sn önbellekli.
fn read_disk_usage() -> Option<(f64, f64, u8)> {
    static DISK_CACHE: Mutex<Option<(Instant, (f64, f64, u8))>> = Mutex::new(None);
    if let Ok(guard) = DISK_CACHE.lock() {
        if let Some((ts, val)) = *guard {
            if ts.elapsed() < Duration::from_secs(60) {
                return Some(val);
            }
        }
    }
    let out = run_capture("df", &["-Pk", "/"])?;
    for line in out.lines().skip(1) {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 5 {
            continue;
        }
        let total_kb = f[1].parse::<u64>().ok()?;
        let used_kb = f[2].parse::<u64>().ok()?;
        let pct = f[4].trim_end_matches('%').parse::<u8>().unwrap_or(0);
        let g = 1024.0 * 1024.0;
        let val = (used_kb as f64 / g, total_kb as f64 / g, pct.min(100));
        if let Ok(mut guard) = DISK_CACHE.lock() {
            *guard = Some((Instant::now(), val));
        }
        return Some(val);
    }
    None
}

#[tauri::command]
pub async fn get_system_telemetry() -> Result<SystemTelemetry, String> {
    // /proc ve /sys okumaları senkron; telemetri arka plan havuzuna alınır.
    tauri::async_runtime::spawn_blocking(collect_system_telemetry)
        .await
        .map_err(|e| format!("Telemetri okunamadı: {}", e))?
}

pub(crate) fn collect_system_telemetry() -> Result<SystemTelemetry, String> {
    #[cfg(target_os = "linux")]
    {
        static STATIC_SYS_INFO: std::sync::OnceLock<(String, String, String, usize)> =
            std::sync::OnceLock::new();
        let (os_name, kernel, init_system, cpu_cores) = STATIC_SYS_INFO.get_or_init(|| {
            let os_name = read_ankora_base_files().pretty_name;
            let kernel = if let Ok(proc_ver) = fs::read_to_string("/proc/version") {
                proc_ver
                    .split_whitespace()
                    .take(3)
                    .collect::<Vec<_>>()
                    .join(" ")
            } else {
                "Linux 6.12-amd64".to_string()
            };
            let init_comm = fs::read_to_string("/proc/1/comm")
                .unwrap_or_default()
                .trim()
                .to_string();
            let init_system = if is_systemd_active() || init_comm == "systemd" {
                "systemd (Debian 13 Trixie)".to_string()
            } else {
                "SysVinit".to_string()
            };
            let cpu_cores = std::thread::available_parallelism()
                .map(|p| p.get())
                .unwrap_or(4);
            (os_name, kernel, init_system, cpu_cores)
        });

        // 1. Gerçek Bellek Tespiti (/proc/meminfo)
        let mut mem_total_mb: u64 = 8192;
        let mut mem_available_mb: u64 = 4096;

        if let Ok(meminfo) = fs::read_to_string("/proc/meminfo") {
            for line in meminfo.lines() {
                if line.starts_with("MemTotal:") {
                    if let Some(val) = line.split_whitespace().nth(1) {
                        mem_total_mb = val.parse::<u64>().unwrap_or(8388608) / 1024;
                    }
                } else if line.starts_with("MemAvailable:") {
                    if let Some(val) = line.split_whitespace().nth(1) {
                        mem_available_mb = val.parse::<u64>().unwrap_or(4194304) / 1024;
                    }
                }
            }
        }
        let memory_used_mb = mem_total_mb.saturating_sub(mem_available_mb);

        // 2. Gerçek Çalışma Süresi (/proc/uptime)
        let mut uptime_seconds: u64 = 0;
        if let Ok(uptime_str) = fs::read_to_string("/proc/uptime") {
            if let Some(first) = uptime_str.split_whitespace().next() {
                uptime_seconds = first.parse::<f64>().unwrap_or(0.0) as u64;
            }
        }

        // 3. Pil (/sys/class/power_supply) — pil yoksa (masaüstü) None kalır.
        let mut battery_percent: Option<u8> = None;
        let mut battery_status: Option<String> = None;
        if let Ok(entries) = fs::read_dir("/sys/class/power_supply") {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if !name.starts_with("BAT") {
                    continue;
                }
                if let Ok(cap) = fs::read_to_string(entry.path().join("capacity")) {
                    battery_percent = cap.trim().parse::<u8>().ok();
                }
                if let Ok(st) = fs::read_to_string(entry.path().join("status")) {
                    battery_status = Some(st.trim().to_string());
                }
                break;
            }
        }

        // 4. Disk kullanımı (df -Pk /) — 60 sn önbellekli
        let (disk_used_gb, disk_total_gb, disk_percent) = match read_disk_usage() {
            Some(d) => (d.0, d.1, Some(d.2)),
            None => (0.0, 0.0, None),
        };

        Ok(SystemTelemetry {
            os_name: os_name.clone(),
            kernel: kernel.clone(),
            init_system: init_system.clone(),
            memory_used_mb,
            memory_total_mb: mem_total_mb,
            cpu_cores: *cpu_cores,
            uptime_seconds,
            battery_percent,
            battery_status,
            cpu_percent: sample_cpu_percent(),
            disk_percent,
            disk_used_gb,
            disk_total_gb,
        })
    }

    #[cfg(not(target_os = "linux"))]
    {
        Ok(SystemTelemetry {
            os_name: "Ankora Linux (Simulated Host)".to_string(),
            kernel: "Linux 6.12-amd64 (Dev Core)".to_string(),
            init_system: "systemd (Debian 13 Trixie)".to_string(),
            memory_used_mb: 1140,
            memory_total_mb: 8192,
            cpu_cores: std::thread::available_parallelism()
                .map(|p| p.get())
                .unwrap_or(4),
            uptime_seconds: 7200,
            battery_percent: None,
            battery_status: None,
            cpu_percent: 0.0,
            disk_percent: None,
            disk_used_gb: 0.0,
            disk_total_gb: 0.0,
        })
    }
}

#[tauri::command]
pub async fn set_brightness(level: Option<u32>, value: Option<u32>) -> Result<String, String> {
    let target = level.or(value).unwrap_or(85);
    crate::power::set_hardware_brightness(target).await
}

#[tauri::command]
pub async fn get_volume() -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            // 1. pactl ile PulseAudio / PipeWire kontrolü (önce mute durumu)
            if let Ok(mute_out) = Command::new("pactl")
                .args(["get-sink-mute", "@DEFAULT_SINK@"])
                .output()
            {
                if mute_out.status.success()
                    && String::from_utf8_lossy(&mute_out.stdout)
                        .to_lowercase()
                        .contains("yes")
                {
                    return Ok(0);
                }
            }
            if let Ok(out) = Command::new("pactl")
                .args(["get-sink-volume", "@DEFAULT_SINK@"])
                .output()
            {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout);
                    if let Some(pos) = s.find('%') {
                        let before = &s[..pos];
                        if let Some(num_str) = before.split_whitespace().last() {
                            if let Ok(v) = num_str.parse::<u32>() {
                                return Ok(v.min(100));
                            }
                        }
                    }
                }
            }
            // 2. amixer ile ALSA Master kontrolü
            if let Ok(out) = Command::new("amixer").args(["sget", "Master"]).output() {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout);
                    if s.contains("[off]") {
                        return Ok(0);
                    }
                    for part in s.split('[') {
                        if let Some(pct_pos) = part.find("%]") {
                            if let Ok(v) = part[..pct_pos].trim().parse::<u32>() {
                                return Ok(v.min(100));
                            }
                        }
                    }
                }
            }
            Ok(75)
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(75)
        }
    })
    .await
    .map_err(|e| format!("Ses seviyesi okunamadı: {}", e))?
}

#[tauri::command]
pub async fn set_volume(level: u32) -> Result<u32, String> {
    let clamped = level.min(100);
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let arg = format!("{}%", clamped);
            if clamped == 0 {
                let _ = Command::new("pactl")
                    .args(["set-sink-volume", "@DEFAULT_SINK@", "0%"])
                    .output();
                let _ = Command::new("pactl")
                    .args(["set-sink-mute", "@DEFAULT_SINK@", "1"])
                    .output();
                let _ = Command::new("amixer")
                    .args(["sset", "Master", "0%", "mute"])
                    .output();
            } else {
                let _ = Command::new("pactl")
                    .args(["set-sink-mute", "@DEFAULT_SINK@", "0"])
                    .output();
                let _ = Command::new("pactl")
                    .args(["set-sink-volume", "@DEFAULT_SINK@", &arg])
                    .output();
                let _ = Command::new("amixer")
                    .args(["sset", "Master", "unmute"])
                    .output();
                let _ = Command::new("amixer")
                    .args(["sset", "Master", &arg, "unmute"])
                    .output();
            }
        }
        Ok(clamped)
    })
    .await
    .map_err(|e| format!("Ses seviyesi ayarlanamadı: {}", e))?
}

#[tauri::command]
pub async fn optimize_system_memory(drop_caches: Option<bool>) -> Result<MemoryTrimResult, String> {
    let flush_kernel_caches = drop_caches.unwrap_or(true);
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let before_used = if let Ok(tele) = collect_system_telemetry() {
                tele.memory_used_mb
            } else {
                0
            };

            // 1. glibc malloc_trim çağrısı (işlem heap'ini anında çekirdeğe iade eder; takılma yapmaz)
            #[cfg(target_env = "gnu")]
            unsafe {
                extern "C" {
                    fn malloc_trim(pad: usize) -> i32;
                }
                malloc_trim(0);
            }

            // 2. Çekirdek disk önbellekleri YALNIZCA kullanıcı elle istediğinde boşaltılır;
            // arka plan temizliğinde page-cache silmek takılmaya yol açar.
            if flush_kernel_caches {
                let _ = Command::new("sync").output();
                if Path::new(SNAP_HELPER).exists() {
                    let _ = root_command(SNAP_HELPER, &["drop-caches"]);
                } else {
                    let _ = fs::write("/proc/sys/vm/drop_caches", "3");
                    let _ = fs::write("/proc/sys/vm/compact_memory", "1");
                }
            }

            let after = collect_system_telemetry().ok();
            let after_used = after
                .as_ref()
                .map(|t| t.memory_used_mb)
                .unwrap_or(before_used);
            let after_total = after.as_ref().map(|t| t.memory_total_mb).unwrap_or(8192);
            let freed = if before_used > after_used {
                before_used - after_used
            } else {
                0
            };

            Ok(MemoryTrimResult {
                success: true,
                freed_mb: freed,
                current_used_mb: after_used,
                current_total_mb: after_total,
                message: if freed > 0 {
                    format!(
                        "Çekirdek ve işlemci bellek havuzlarından {} MB bellek serbest bırakıldı.",
                        freed
                    )
                } else {
                    "Bellek önbellekleri senkronize edildi. Sistem zaten optimum düzeyde çalışıyor."
                        .to_string()
                },
            })
        }

        #[cfg(not(target_os = "linux"))]
        {
            let _ = flush_kernel_caches;
            Ok(MemoryTrimResult {
                success: true,
                freed_mb: 52,
                current_used_mb: 110,
                current_total_mb: 8192,
                message: "Sistem ve uygulama bellek önbellekleri boşaltıldı (Simüle).".to_string(),
            })
        }
    })
    .await
    .map_err(|e| format!("Bellek optimizasyonu yürütülemedi: {}", e))?
}

fn welcome_done_flag_path() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".config").join("ankora-welcome.done"))
}

#[tauri::command]
pub fn check_first_run() -> Result<bool, String> {
    let lock_path = get_ankora_config_dir().join("welcomed.lock");
    let done_exists = welcome_done_flag_path()
        .map(|p| p.exists())
        .unwrap_or(false);
    Ok(!lock_path.exists() && !done_exists)
}

#[tauri::command]
pub fn set_first_run_completed(dont_show_again: bool) -> Result<(), String> {
    let lock_path = get_ankora_config_dir().join("welcomed.lock");
    let done_path = welcome_done_flag_path();
    if dont_show_again {
        let _ = fs::write(&lock_path, "ankora-v5-welcomed");
        if let Some(ref p) = done_path {
            if let Some(parent) = p.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(p, "ankora-5.0\n");
        }
    } else {
        let _ = fs::remove_file(&lock_path);
        if let Some(ref p) = done_path {
            let _ = fs::remove_file(p);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn set_system_keyboard(layout: String) -> Result<String, String> {
    apply_keyboard_layout(layout.trim())
}

#[tauri::command]
pub async fn set_keyboard_layout(layout: String) -> Result<String, String> {
    apply_keyboard_layout(layout.trim())
}

fn apply_keyboard_layout(clean: &str) -> Result<String, String> {
    if !ALLOWED_KEYBOARDS.contains(&clean) {
        return Err("Geçersiz veya desteklenmeyen klavye haritası.".to_string());
    }
    // Kalıcılık: X11 ve konsol aynı haritayı kullanır. Önce NOPASSWD yetkili
    // ayaz-pkg-helper denenir; yoksa doğrudan /etc/default/keyboard yazılır.
    let helper_ok = Path::new(SNAP_HELPER).exists()
        && root_command(SNAP_HELPER, &["set-keyboard", clean])
            .map(|o| o.status.success())
            .unwrap_or(false);
    let persist_ok = if helper_ok {
        true
    } else {
        let (xkb_layout, xkb_variant) = match clean {
            "tr_f" => ("tr", "f"),
            other => (other, ""),
        };
        let kb_conf = format!(
            "XKBMODEL=\"pc105\"\nXKBLAYOUT=\"{}\"\nXKBVARIANT=\"{}\"\nXKBOPTIONS=\"\"\nBACKSPACE=\"guess\"\n",
            xkb_layout, xkb_variant
        );
        let ok = root_write("/etc/default/keyboard", &kb_conf).is_ok();
        if ok {
            let _ = root_command(
                "sh",
                &[
                    "-c",
                    &format!(
                        "if [ -d /run/systemd/system ] && command -v localectl >/dev/null 2>&1; then localectl set-x11-keymap '{}' pc105 '{}' 2>/dev/null || true; fi; command -v setupcon >/dev/null && setupcon -k --force 2>/dev/null; if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then systemctl restart console-setup.service 2>/dev/null || true; else service console-setup restart 2>/dev/null || true; fi; true",
                        xkb_layout, xkb_variant
                    ),
                ],
            );
        }
        ok
    };
    #[cfg(target_os = "linux")]
    {
        if clean == "tr_f" {
            let _ = Command::new("setxkbmap")
                .args(["tr", "-variant", "f"])
                .output();
        } else {
            let _ = Command::new("setxkbmap").arg(clean).output();
        }
    }
    if persist_ok {
        Ok(format!("Klavye: {} (kalıcı)", clean))
    } else {
        Err(
            "Klavye o anki oturumda değişti, ancak kalıcı kayıt için yönetici yetkisi gerekiyor."
                .to_string(),
        )
    }
}

#[derive(Debug, Serialize, Clone)]
pub struct RegionSettings {
    pub timezone: String,
    pub local_time: String,
    pub keyboard_layout: String,
    pub language: String,
    pub available_timezones: Vec<String>,
    pub available_keyboards: Vec<String>,
    pub available_languages: Vec<String>,
}

#[tauri::command]
pub async fn get_region_settings() -> Result<RegionSettings, String> {
    let local_time = Command::new("date")
        .args(["+%Y-%m-%d %H:%M:%S %Z"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let mut zones: Vec<String> = COMMON_TIMEZONES.iter().map(|s| s.to_string()).collect();
    let cur = current_timezone();
    if !zones.contains(&cur) {
        zones.insert(0, cur.clone());
    }
    Ok(RegionSettings {
        timezone: cur,
        local_time,
        keyboard_layout: current_keyboard_layout(),
        language: current_language(),
        available_timezones: zones,
        available_keyboards: ALLOWED_KEYBOARDS.iter().map(|s| s.to_string()).collect(),
        available_languages: ALLOWED_LANGUAGES.iter().map(|s| s.to_string()).collect(),
    })
}

#[tauri::command]
pub async fn set_timezone(timezone: String) -> Result<String, String> {
    let tz = timezone.trim().to_string();
    if !is_valid_timezone(&tz) {
        return Err("Geçersiz veya desteklenmeyen saat dilimi.".to_string());
    }
    if Path::new(SNAP_HELPER).exists() {
        if let Ok(out) = root_command(SNAP_HELPER, &["set-timezone", &tz]) {
            if out.status.success() {
                return Ok(format!("Saat dilimi: {}", tz));
            }
        }
    }
    // systemd aktifse öncelikle timedatectl kullan; yedek olarak /etc/localtime + /etc/timezone güncelle.
    if is_systemd_active() {
        if let Ok(out) = root_command("timedatectl", &["set-timezone", &tz]) {
            if out.status.success() {
                return Ok(format!("Saat dilimi: {}", tz));
            }
        }
    }
    root_write("/etc/timezone", &format!("{}\n", tz))
        .map_err(|e| format!("Saat dilimi yazılamadı (yönetici yetkisi gerekiyor): {}", e))?;
    let link_out = root_command(
        "ln",
        &[
            "-sf",
            &format!("/usr/share/zoneinfo/{}", tz),
            "/etc/localtime",
        ],
    )
    .map_err(|e| format!("Saat dilimi bağlanamadı: {}", e))?;
    if !link_out.status.success() {
        return Err("Saat dilimi bağlanamadı (yönetici yetkisi gerekiyor).".to_string());
    }
    let _ = root_command("sh", &["-c", "DEBIAN_FRONTEND=noninteractive dpkg-reconfigure -f noninteractive tzdata 2>/dev/null; true"]);
    Ok(format!("Saat dilimi: {}", tz))
}

#[tauri::command]
pub async fn sync_time_ntp() -> Result<String, String> {
    // Öncelikle systemd-timesyncd, yoksa chrony veya ntpdate ile saati eşitle.
    if Path::new(SNAP_HELPER).exists() {
        let _ = root_command(SNAP_HELPER, &["sync-ntp"]);
    } else if is_systemd_active() {
        let _ = root_command("systemctl", &["restart", "systemd-timesyncd.service"]);
    } else {
        let _ = root_command("sh", &["-c", "command -v chronyc >/dev/null && chronyc -a makestep 2>/dev/null; command -v ntpdate >/dev/null && ntpdate -u pool.ntp.org 2>/dev/null; true"]);
    }
    let date_out = Command::new("date")
        .args(["+%Y-%m-%d %H:%M:%S %Z"])
        .output()
        .map_err(|e| format!("Saat okunamadı: {}", e))?;
    Ok(String::from_utf8_lossy(&date_out.stdout).trim().to_string())
}

#[tauri::command]
pub async fn sync_clock_ntp() -> Result<String, String> {
    sync_time_ntp().await
}

#[tauri::command]
pub fn get_system_language() -> String {
    current_language()
}

#[tauri::command]
pub async fn set_system_language(language: String) -> Result<String, String> {
    let lang = language.trim();
    if !ALLOWED_LANGUAGES.contains(&lang) {
        return Err("Geçersiz veya desteklenmeyen sistem dili.".to_string());
    }
    let short = lang.split('.').next().unwrap_or(lang);
    let prefix = short.split('_').next().unwrap_or(short);
    let locale_conf = format!("LANG={}\nLANGUAGE={}:{}\n", lang, short, prefix);

    // Kullanıcı oturumu yerel ayar dosyası (yeniden girişte ve yeni süreçlerde anında geçerli)
    if let Some(home) = dirs::home_dir() {
        let cfg_dir = home.join(".config/ankora");
        if fs::create_dir_all(&cfg_dir).is_ok() {
            let tmp = cfg_dir.join("locale.env.tmp");
            let dst = cfg_dir.join("locale.env");
            if fs::write(&tmp, &locale_conf).is_ok() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o644));
                }
                let _ = fs::rename(&tmp, &dst);
            }
        }
    }

    // Çalışan AyazDE süreci ve bundan sonra başlatılacak uygulamalar için ortamı güncelle
    std::env::set_var("LANG", lang);
    std::env::set_var("LANGUAGE", format!("{}:{}", short, prefix));
    std::env::remove_var("LC_ALL");

    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("xdg-user-dirs-update")
            .env("LANG", lang)
            .env("LANGUAGE", format!("{}:{}", short, prefix))
            .env_remove("LC_ALL")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    let success_msg = if lang.starts_with("en") {
        format!(
            "System language: {} (relogin to apply across all desktop apps)",
            lang
        )
    } else {
        format!(
            "Sistem dili: {} (tüm uygulamalarda geçerli olması için oturumu yeniden başlatın)",
            lang
        )
    };

    if Path::new(SNAP_HELPER).exists() {
        if let Ok(out) = root_command(SNAP_HELPER, &["set-language", lang]) {
            if out.status.success() {
                return Ok(success_msg);
            }
        }
    }
    root_write("/etc/default/locale", &locale_conf)
        .map_err(|e| format!("Sistem dili yazılamadı (yönetici yetkisi gerekiyor): {}", e))?;
    let _ = root_write("/etc/locale.conf", &locale_conf);
    if is_systemd_active() {
        let _ = root_command(
            "localectl",
            &[
                "set-locale",
                &format!("LANG={}", lang),
                &format!("LANGUAGE={}:{}", short, prefix),
            ],
        );
    }
    let _ = root_command(
        "sh",
        &[
            "-c",
            &format!(
                "command -v update-locale >/dev/null && update-locale --no-checks LANG={} LANGUAGE={}:{} 2>/dev/null; command -v locale-gen >/dev/null && locale-gen {} tr_TR.UTF-8 en_US.UTF-8 2>/dev/null; true",
                lang, short, prefix, lang
            ),
        ],
    );
    Ok(success_msg)
}

// Aynı komutu ikinci kez yalın yanıtla tekrar çalıştırmak yerine önemelik
// denemeyi tek tek sırayla yapar: her zincir gözlemlenir, başarısızsa sıradaki.
fn try_sudo_poweroff() -> bool {
    const VARIANTS: [&[&str]; 4] = [
        &["-n", "/sbin/poweroff"],
        &["-n", "/usr/sbin/poweroff"],
        &["-n", "/sbin/shutdown", "-h", "now"],
        &["-n", "/usr/sbin/shutdown", "-h", "now"],
    ];
    for variant in VARIANTS {
        if let Ok(status) = Command::new("sudo").args(variant).status() {
            if status.success() {
                return true;
            }
        }
    }
    false
}

fn try_loginctl_power(action: &str) -> bool {
    Command::new("loginctl")
        .arg(action)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[tauri::command]
pub fn system_poweroff() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let mut done = false;
        if is_systemd_active() {
            done = Command::new("systemctl")
                .arg("poweroff")
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
                || try_loginctl_power("poweroff");
        }
        if !done && !try_sudo_poweroff() {
            try_loginctl_power("poweroff");
        }
    }
    Ok("Sistem kapatılıyor.".to_string())
}

#[tauri::command]
pub fn system_reboot() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        if is_systemd_active() {
            let sd_ok = Command::new("systemctl")
                .arg("reboot")
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if sd_ok || try_loginctl_power("reboot") {
                return Ok("Sistem yeniden başlatılıyor.".to_string());
            }
        }
        if sudo_available() {
            let variants: Vec<Vec<&str>> = vec![
                vec!["-n", "/sbin/reboot"],
                vec!["-n", "/usr/sbin/reboot"],
                vec!["-n", "/sbin/shutdown", "-r", "now"],
                vec!["-n", "/usr/sbin/shutdown", "-r", "now"],
            ];
            for cmd in variants {
                if let Ok(st) = Command::new("sudo").args(&cmd).status() {
                    if st.success() {
                        return Ok("Sistem yeniden başlatılıyor.".to_string());
                    }
                }
            }
        }
        if !try_loginctl_power("reboot") {
            let mut cmd = Command::new("shutdown");
            cmd.args(["-r", "now"]);
            let _ = spawn_reaped(&mut cmd);
        }
    }
    Ok("Sistem yeniden başlatılıyor.".to_string())
}

#[tauri::command]
pub fn system_suspend() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let helper_ok = Path::new(SNAP_HELPER).exists()
            && root_command(SNAP_HELPER, &["suspend"])
                .map(|o| o.status.success())
                .unwrap_or(false);
        if helper_ok {
            return Ok("Sistem askıya alınıyor.".to_string());
        }
        if is_systemd_active() {
            let sd_ok = Command::new("systemctl")
                .arg("suspend")
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if sd_ok || try_loginctl_power("suspend") {
                return Ok("Sistem askıya alınıyor.".to_string());
            }
        }
        let pm_ok = Command::new("pm-suspend")
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !pm_ok {
            if !try_loginctl_power("suspend") {
                let _ = std::fs::write("/sys/power/state", "mem");
            }
        }
    }
    Ok("Sistem askıya alınıyor.".to_string())
}

#[tauri::command]
pub fn system_logout() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let _ = fs::remove_file("/tmp/ayaz-restart-requested");
        if let Ok(home) = std::env::var("HOME") {
            let _ = fs::remove_file(PathBuf::from(home).join(".cache/ayaz-restart-requested"));
        }
        let user = std::env::var("USER").unwrap_or_else(|_| "ankora".to_string());
        let _ = Command::new("openbox").arg("--exit").status();
        let _ = Command::new("pkill")
            .args(["-u", &user, "-x", "light-locker"])
            .status();
        let _ = Command::new("pkill")
            .args(["-u", &user, "-x", "openbox"])
            .status();
        let _ = Command::new("pkill").args(["-u", &user, "xinit"]).status();
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(120));
            std::process::exit(0);
        });
    }
    Ok("Oturum kapatılıyor.".to_string())
}

#[derive(Serialize, Deserialize)]
pub struct ScreenshotResult {
    pub success: bool,
    pub file_path: String,
    pub file_name: String,
    pub image_b64: Option<String>,
}

// Gerçek "Resimler" dizinini çöz; mevcut klasörün yerine yeni bir alt
// klasör zorla oluşturulmaz.
fn screenshot_pictures_dir(home: &str) -> PathBuf {
    // xdg-user-dir, Türkçe oturumda ~/Resimler döndürür.
    if let Ok(out) = Command::new("xdg-user-dir").arg("PICTURES").output() {
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if out.status.success() && !p.is_empty() && p != home {
            return PathBuf::from(p);
        }
    }
    let resim = PathBuf::from(home).join("Resimler");
    if resim.is_dir() {
        return resim;
    }
    let pics = PathBuf::from(home).join("Pictures");
    if pics.is_dir() {
        return pics;
    }
    // Hiçbiri yoksa Türkçe oturumlarda beklenen klasör oluşturulur.
    let _ = fs::create_dir_all(&resim);
    resim
}

#[tauri::command]
pub fn take_screenshot(
    mode: Option<String>,
    delay: Option<u32>,
    saveToDisk: Option<bool>,
    save_to_disk: Option<bool>,
    copyClipboard: Option<bool>,
    copy_clipboard: Option<bool>,
) -> Result<ScreenshotResult, String> {
    let save = saveToDisk.or(save_to_disk);
    let copy = copyClipboard.or(copy_clipboard);
    take_screenshot_core(mode, delay, save, copy)
}

/// "Klasörde Göster" için güvenli yol: beyaz listeye tabi olmayan xdg-open
/// çağrısı terminalden değil, yalnızca bu köprünün içinden yapılır.
#[tauri::command]
pub fn open_pictures_folder() -> Result<bool, String> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/home/ankora".to_string());
    let dir = screenshot_pictures_dir(&home);
    let dir_str = dir.to_string_lossy().to_string();
    #[cfg(target_os = "linux")]
    {
        let mut cmd = Command::new("xdg-open");
        cmd.arg(&dir_str)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        spawn_reaped(&mut cmd).map_err(|e| format!("Klasör açılamadı: {}", e))?;
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = dir_str;
    }
    Ok(true)
}

pub(crate) fn take_screenshot_core(
    mode: Option<String>,
    delay: Option<u32>,
    save_to_disk: Option<bool>,
    copy_clipboard: Option<bool>,
) -> Result<ScreenshotResult, String> {
    let mode = mode.unwrap_or_else(|| "fullscreen".to_string());
    let delay = delay.unwrap_or(0);
    let save_to_disk = save_to_disk.unwrap_or(true);
    let copy_clipboard = copy_clipboard.unwrap_or(true);

    let home = std::env::var("HOME").unwrap_or_else(|_| "/home/ankora".to_string());
    // Kayıt yeri "yeni klasör" olamaz. Gerçek XDG Resimler dizini
    // çözülür (Türkçe oturumda ~/Resimler).
    let pic_dir = screenshot_pictures_dir(&home);
    // Kullanıcı diske kaydı kapatırsa geçici dizine yazılır (pano için).
    let target_dir = if save_to_disk {
        pic_dir
    } else {
        PathBuf::from("/tmp")
    };

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let filename = format!("Ekran-Goruntusu_{}.png", now);
    let filepath = target_dir.join(&filename);
    let filepath_str = filepath.to_string_lossy().to_string();

    #[cfg(target_os = "linux")]
    {
        let mut scrot = Command::new("scrot");
        if delay > 0 {
            scrot.args(["-d", &delay.to_string()]);
        }
        if mode == "window" {
            scrot.args(["-u", "-b"]);
        } else if mode == "region" {
            scrot.args(["-s", "-f"]);
        }
        scrot.arg(&filepath_str);

        let out = scrot
            .output()
            .map_err(|e| format!("scrot çalıştırılamadı: {}", e))?;
        if !out.status.success() {
            return Err(format!(
                "Ekran görüntüsü alınamadı: {}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }

        if copy_clipboard {
            let mut cmd = Command::new("xclip");
            cmd.args([
                "-selection",
                "clipboard",
                "-t",
                "image/png",
                "-i",
                &filepath_str,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
            let _ = spawn_reaped(&mut cmd);
        }
        let b64 = if let Ok(bytes) = fs::read(&filepath) {
            Some(base64::engine::general_purpose::STANDARD.encode(&bytes))
        } else {
            None
        };
        if !save_to_disk && !copy_clipboard {
            let _ = fs::remove_file(&filepath);
        }

        Ok(ScreenshotResult {
            success: true,
            file_path: filepath_str,
            file_name: filename,
            image_b64: b64,
        })
    }

    #[cfg(not(target_os = "linux"))]
    {
        Ok(ScreenshotResult {
            success: true,
            file_path: filepath_str,
            file_name: filename,
            image_b64: None,
        })
    }
}

// `rfkill list <tür>` çıktısında "Soft blocked: no" → etkin (engelli değil).
fn rfkill_enabled(list_output: &str) -> Option<bool> {
    for line in list_output.lines() {
        let t = line.trim();
        if t.starts_with("Soft blocked:") {
            return Some(t.ends_with("no"));
        }
    }
    None
}

fn get_radio_state_blocking() -> RadioState {
    let mut state = RadioState {
        available: false,
        backend: String::new(),
        wifi_enabled: false,
        bluetooth_enabled: false,
        wifi_ssid: String::new(),
    };

    if let Some(wifi) = run_capture("nmcli", &["radio", "wifi"]) {
        let bt = run_capture("nmcli", &["radio", "bluetooth"]).unwrap_or_default();
        state.available = true;
        state.backend = "nmcli".to_string();
        state.wifi_enabled = wifi.trim() == "enabled";
        state.bluetooth_enabled = bt.trim() == "enabled";
        if state.wifi_enabled {
            if let Some(list) =
                run_capture("nmcli", &["-t", "-f", "ACTIVE,SSID", "dev", "wifi", "list"])
            {
                for line in list.lines() {
                    let mut parts = line.splitn(2, ':');
                    let active = parts.next().unwrap_or("");
                    let ssid = parts.next().unwrap_or("");
                    if active == "yes" && !ssid.is_empty() {
                        state.wifi_ssid = ssid.to_string();
                        break;
                    }
                }
            }
        }
        return state;
    }

    if let Some(wifi_list) = run_capture("rfkill", &["list", "wifi"]) {
        state.available = true;
        state.backend = "rfkill".to_string();
        state.wifi_enabled = rfkill_enabled(&wifi_list).unwrap_or(false);
        if let Some(bt_list) = run_capture("rfkill", &["list", "bluetooth"]) {
            state.bluetooth_enabled = rfkill_enabled(&bt_list).unwrap_or(false);
        }
    }

    state
}

#[tauri::command]
pub async fn get_radio_state() -> RadioState {
    tauri::async_runtime::spawn_blocking(get_radio_state_blocking)
        .await
        .unwrap_or(RadioState {
            available: false,
            backend: String::new(),
            wifi_enabled: false,
            bluetooth_enabled: false,
            wifi_ssid: String::new(),
        })
}

#[tauri::command]
pub async fn set_radio_state(kind: String, enabled: bool) -> Result<RadioState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let k = match kind.trim() {
            "wifi" => "wifi",
            "bluetooth" => "bluetooth",
            _ => return Err("Geçersiz radyo türü.".to_string()),
        };
        let onoff = if enabled { "on" } else { "off" };
        let verb = if enabled { "unblock" } else { "block" };

        let nm_ok = Command::new("nmcli")
            .args(["radio", k, onoff])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);

        let mut rf_ok = false;
        if !nm_ok || (k == "wifi" && !enabled) || enabled {
            rf_ok = Command::new("rfkill")
                .args([verb, k])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
        }

        if !nm_ok && !rf_ok {
            return Err(
                "Ağ yöneticisi bulunamadı veya radyo değiştirilemedi (nmcli/rfkill).".to_string(),
            );
        }

        std::thread::sleep(Duration::from_millis(180));
        let mut st = get_radio_state_blocking();
        let cur = if k == "wifi" {
            st.wifi_enabled
        } else {
            st.bluetooth_enabled
        };
        if cur != enabled {
            if !rf_ok {
                let _ = Command::new("rfkill").args([verb, k]).status();
            }
            if !nm_ok {
                let _ = Command::new("nmcli").args(["radio", k, onoff]).status();
            }
            std::thread::sleep(Duration::from_millis(150));
            st = get_radio_state_blocking();
        }
        Ok(st)
    })
    .await
    .map_err(|e| format!("Radyo durumu güncellenemedi: {}", e))?
}

pub(crate) fn split_nmcli_terse_fields(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(&next) = chars.peek() {
                if next == ':' || next == '\\' {
                    cur.push(next);
                    chars.next();
                    continue;
                }
            }
            cur.push(c);
        } else if c == ':' {
            fields.push(cur);
            cur = String::new();
        } else {
            cur.push(c);
        }
    }
    fields.push(cur);
    fields
}

fn nmcli_c_output(args: &[&str]) -> Option<String> {
    let out = Command::new("nmcli")
        .env("LC_ALL", "C")
        .args(args)
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).trim_end().to_string())
    } else {
        None
    }
}

#[tauri::command]
pub async fn scan_wifi_networks() -> Result<Vec<WifiNetwork>, String> {
    tauri::async_runtime::spawn_blocking(scan_wifi_networks_blocking)
        .await
        .map_err(|e| format!("Kablosuz ağ taraması başarısız: {}", e))?
}

fn scan_wifi_networks_blocking() -> Result<Vec<WifiNetwork>, String> {
    // Yeniden tarama isteği başarısız olsa bile mevcut liste okunur.
    let _ = nmcli_c_output(&["dev", "wifi", "rescan"]);
    let out = nmcli_c_output(&[
        "-t",
        "-e",
        "yes",
        "-f",
        "ACTIVE,SSID,SIGNAL,SECURITY",
        "dev",
        "wifi",
        "list",
    ])
    .ok_or_else(|| "Kablosuz tarama için NetworkManager (nmcli) kurulu olmalı.".to_string())?;

    let mut saved_ssids = std::collections::HashSet::new();
    if let Some(con_out) =
        nmcli_c_output(&["-t", "-e", "yes", "-f", "NAME,TYPE", "connection", "show"])
    {
        for line in con_out.lines() {
            let f = split_nmcli_terse_fields(line);
            if f.len() >= 2 && f[1] == "802-11-wireless" && !f[0].is_empty() {
                saved_ssids.insert(f[0].clone());
            }
        }
    }

    let mut networks: Vec<WifiNetwork> = Vec::new();
    let mut index_by_ssid: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    for line in out.lines() {
        let f = split_nmcli_terse_fields(line);
        if f.len() < 4 {
            continue;
        }
        let active = f[0] == "yes";
        let ssid = f[1].clone();
        if ssid.is_empty() {
            continue;
        }
        let signal = f[2].parse::<u8>().unwrap_or(0);
        let security = if f[3] == "--" {
            String::new()
        } else {
            f[3].clone()
        };
        let saved = saved_ssids.contains(&ssid);

        if let Some(&idx) = index_by_ssid.get(&ssid) {
            let prev = &mut networks[idx];
            if (active && !prev.active) || (signal > prev.signal && prev.active == active) {
                prev.signal = signal;
                prev.active = active;
                if prev.security.is_empty() && !security.is_empty() {
                    prev.security = security;
                }
            }
            continue;
        }
        index_by_ssid.insert(ssid.clone(), networks.len());
        networks.push(WifiNetwork {
            ssid,
            signal,
            active,
            security,
            saved,
        });
    }
    Ok(networks)
}

#[tauri::command]
pub async fn wifi_connect(ssid: String, password: Option<String>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || wifi_connect_blocking(ssid, password))
        .await
        .map_err(|e| format!("Wi-Fi bağlantı işlemi tamamlanamadı: {}", e))?
}

fn wifi_connect_blocking(ssid: String, password: Option<String>) -> Result<String, String> {
    let clean = ssid.trim();
    // SSID tek argüman olarak geçilir (kabuk yok); IEEE sınırı 32 bayttır.
    if clean.is_empty() || clean.len() > 32 {
        return Err("Geçersiz ağ adı (SSID).".to_string());
    }
    let has_password = password.as_ref().map_or(false, |p| !p.is_empty());
    let mut args = vec!["--wait", "25", "dev", "wifi", "connect", clean];
    if let Some(ref p) = password {
        if !p.is_empty() {
            args.push("password");
            args.push(p.as_str());
        }
    }
    let out = Command::new("nmcli")
        .env("LC_ALL", "C")
        .args(&args)
        .output()
        .map_err(|_| {
            "nmcli bulunamadı: kablosuz bağlantı için NetworkManager gerekli.".to_string()
        })?;
    if out.status.success() {
        return Ok(format!("Bağlanıldı: {}", clean));
    }
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let low = err.to_lowercase();
    if low.contains("secrets were required")
        || low.contains("no-secrets")
        || low.contains("password")
        || low.contains("key-mgmt")
        || low.contains("802-11-wireless-security")
        || low.contains("authentication")
    {
        // Yarım kalmış veya hatalı parolalı profili temizle ki sonraki denemede key-mgmt takılmasın.
        let _ = nmcli_c_output(&["connection", "delete", "id", clean]);
        return Err(if has_password {
            "Girilen Wi-Fi parolası hatalı veya ağ kimlik doğrulamayı reddetti.".to_string()
        } else {
            "Bu ağ için Wi-Fi parolası gerekli.".to_string()
        });
    }
    Err(if err.is_empty() {
        format!("Bağlanılamadı: {}", clean)
    } else {
        err
    })
}

#[tauri::command]
pub async fn get_processes() -> Result<Vec<ProcessInfo>, String> {
    tauri::async_runtime::spawn_blocking(read_processes)
        .await
        .map_err(|e| format!("Süreç listesi okunamadı: {}", e))?
}

fn read_processes() -> Result<Vec<ProcessInfo>, String> {
    let out = run_capture("ps", &["-eo", "pid=,user=,pcpu=,rss=,stat=,comm="])
        .ok_or_else(|| "Süreç listesi okunamadı (ps bulunamadı).".to_string())?;
    let mut list: Vec<ProcessInfo> = out
        .lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.len() < 6 {
                return None;
            }
            let status = match f[4].chars().next().unwrap_or('S') {
                'R' => "Çalışıyor",
                'S' => "Uyuyor",
                'D' => "Beklemede",
                'Z' => "Zombi",
                'T' | 't' => "Durduruldu",
                'I' => "Boşta",
                _ => "Bilinmiyor",
            };
            Some(ProcessInfo {
                pid: f[0].parse::<i32>().ok()?,
                user: f[1].to_string(),
                cpu: f[2].parse::<f64>().unwrap_or(0.0),
                // rss KB cinsinden; arayüz MB gösterir.
                mem_mb: f[3].parse::<f64>().unwrap_or(0.0) / 1024.0,
                status: status.to_string(),
                name: f[5..].join(" "),
            })
        })
        .collect();
    list.sort_by(|a, b| {
        b.cpu
            .partial_cmp(&a.cpu)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    list.truncate(300);
    Ok(list)
}

#[tauri::command]
pub fn kill_process(pid: i32) -> Result<String, String> {
    if pid <= 1 {
        return Err("PID 1 (init) ve altındaki süreçler sonlandırılamaz.".to_string());
    }
    if pid == std::process::id() as i32 {
        return Err("Görev Yöneticisi kendi sürecini sonlandıramaz.".to_string());
    }
    let out = Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .output()
        .map_err(|_| "kill komutu çalıştırılamadı.".to_string())?;
    if out.status.success() {
        Ok(format!("SIGTERM gönderildi (PID {}).", pid))
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            format!("PID {} sonlandırılamadı.", pid)
        } else {
            err
        })
    }
}

pub(crate) fn get_network_info_blocking() -> NetworkInfo {
    let mut info = NetworkInfo {
        interface: String::new(),
        ip: String::new(),
        prefix: 0,
        gateway: String::new(),
        dns: Vec::new(),
        connected: false,
    };

    #[cfg(target_os = "linux")]
    {
        // Örnek satır: "2: eth0    inet 192.168.1.105/24 brd ... scope global ..."
        if let Some(out) = run_capture("ip", &["-o", "-4", "addr", "show", "scope", "global"]) {
            for line in out.lines() {
                let mut parts = line.split_whitespace();
                let _idx = parts.next();
                let name = parts.next().unwrap_or("");
                let kind = parts.next().unwrap_or("");
                let cidr = parts.next().unwrap_or("");
                if name.is_empty() || kind != "inet" {
                    continue;
                }
                let mut it = cidr.split('/');
                let ip = it.next().unwrap_or("");
                if ip.is_empty() {
                    continue;
                }
                info.interface = name.to_string();
                info.ip = ip.to_string();
                info.prefix = it.next().unwrap_or("").parse::<u8>().unwrap_or(0);
                info.connected = true;
                break;
            }
        }
        if let Some(rt) = run_capture("ip", &["route", "show", "default"]) {
            if let Some(pos) = rt.find("via ") {
                let gw = rt[pos + 4..].split_whitespace().next().unwrap_or("");
                if !gw.is_empty() {
                    info.gateway = gw.to_string();
                }
            }
        }
        if let Ok(resolv) = fs::read_to_string("/etc/resolv.conf") {
            for line in resolv.lines() {
                if let Some(ns) = line.strip_prefix("nameserver") {
                    let ns = ns.trim();
                    if !ns.is_empty() {
                        info.dns.push(ns.to_string());
                    }
                }
            }
        }
    }

    info
}

#[tauri::command]
pub async fn get_network_info() -> NetworkInfo {
    tauri::async_runtime::spawn_blocking(get_network_info_blocking)
        .await
        .unwrap_or(NetworkInfo {
            interface: String::new(),
            ip: String::new(),
            prefix: 0,
            gateway: String::new(),
            dns: Vec::new(),
            connected: false,
        })
}

#[tauri::command]
pub async fn get_clipboard_text() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            // H4: Oturum kilitliyken veya kilit ekranı devredeyken pano içeriği sızdırılamaz
            if is_session_locked_internal() {
                let is_auth = SESSION_UNLOCK_PERMITTED_UNTIL
                    .lock()
                    .ok()
                    .and_then(|guard| *guard)
                    .map(|t| Instant::now() <= t)
                    .unwrap_or(false);
                if !is_auth {
                    return Ok("".to_string());
                }
            }
            if let Ok(out) = Command::new("xclip")
                .args(["-selection", "clipboard", "-o"])
                .output()
            {
                if out.status.success() {
                    return Ok(String::from_utf8_lossy(&out.stdout).to_string());
                }
            }
        }
        Ok("".to_string())
    })
    .await
    .map_err(|e| format!("Pano okunamadı: {}", e))?
}

#[tauri::command]
pub fn set_clipboard_text(text: String) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        // H4: Oturum kilitliyken pano değiştirilemez
        if is_session_locked_internal() {
            let is_auth = SESSION_UNLOCK_PERMITTED_UNTIL
                .lock()
                .ok()
                .and_then(|guard| *guard)
                .map(|t| Instant::now() <= t)
                .unwrap_or(false);
            if !is_auth {
                return Ok(());
            }
        }
        use std::io::Write;
        if let Ok(mut child) = Command::new("xclip")
            .args(["-selection", "clipboard", "-i"])
            .stdin(std::process::Stdio::piped())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            let _ = child.wait();
        }
    }
    Ok(())
}

#[tauri::command]
pub fn get_cpu_governor() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(gov) = fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")
        {
            let clean = gov.trim().to_lowercase();
            if clean == "schedutil" || clean == "ondemand" || clean == "conservative" {
                return Ok("balanced".to_string());
            }
            if !clean.is_empty() {
                return Ok(clean);
            }
        }
    }
    Ok("balanced".to_string())
}

#[tauri::command]
pub fn set_cpu_governor(
    governor: Option<String>,
    profile: Option<String>,
) -> Result<String, String> {
    crate::power::set_power_profile(governor, profile)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDeviceItem {
    pub id: String,
    pub name: String,
    pub description: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDevicesResult {
    pub sinks: Vec<AudioDeviceItem>,
    pub sources: Vec<AudioDeviceItem>,
    pub default_sink: String,
    pub default_source: String,
}

#[tauri::command]
pub async fn get_audio_devices() -> Result<AudioDevicesResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let mut sinks = Vec::new();
            let mut sources = Vec::new();
            let default_sink = Command::new("pactl")
                .args(["get-default-sink"])
                .output()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .unwrap_or_default();
            let default_source = Command::new("pactl")
                .args(["get-default-source"])
                .output()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .unwrap_or_default();

            if let Ok(out) = Command::new("pactl").args(["list", "sinks"]).output() {
                let text = String::from_utf8_lossy(&out.stdout);
                let mut cur_name = String::new();
                let mut cur_desc = String::new();
                for line in text.lines() {
                    let trimmed = line.trim();
                    if trimmed.starts_with("Name: ") {
                        cur_name = trimmed
                            .strip_prefix("Name: ")
                            .unwrap_or("")
                            .trim()
                            .to_string();
                    } else if trimmed.starts_with("Description: ") {
                        cur_desc = trimmed
                            .strip_prefix("Description: ")
                            .unwrap_or("")
                            .trim()
                            .to_string();
                    } else if trimmed.starts_with("Sink #") || trimmed.is_empty() {
                        if !cur_name.is_empty() {
                            let is_def = cur_name == default_sink;
                            sinks.push(AudioDeviceItem {
                                id: cur_name.clone(),
                                name: cur_name.clone(),
                                description: if cur_desc.is_empty() {
                                    cur_name.clone()
                                } else {
                                    cur_desc.clone()
                                },
                                is_default: is_def,
                            });
                            cur_name.clear();
                            cur_desc.clear();
                        }
                    }
                }
                if !cur_name.is_empty() {
                    let is_def = cur_name == default_sink;
                    sinks.push(AudioDeviceItem {
                        id: cur_name.clone(),
                        name: cur_name.clone(),
                        description: if cur_desc.is_empty() {
                            cur_name.clone()
                        } else {
                            cur_desc
                        },
                        is_default: is_def,
                    });
                }
            }

            if let Ok(out) = Command::new("pactl").args(["list", "sources"]).output() {
                let text = String::from_utf8_lossy(&out.stdout);
                let mut cur_name = String::new();
                let mut cur_desc = String::new();
                for line in text.lines() {
                    let trimmed = line.trim();
                    if trimmed.starts_with("Name: ") {
                        cur_name = trimmed
                            .strip_prefix("Name: ")
                            .unwrap_or("")
                            .trim()
                            .to_string();
                    } else if trimmed.starts_with("Description: ") {
                        cur_desc = trimmed
                            .strip_prefix("Description: ")
                            .unwrap_or("")
                            .trim()
                            .to_string();
                    } else if trimmed.starts_with("Source #") || trimmed.is_empty() {
                        if !cur_name.is_empty() {
                            let is_def = cur_name == default_source;
                            sources.push(AudioDeviceItem {
                                id: cur_name.clone(),
                                name: cur_name.clone(),
                                description: if cur_desc.is_empty() {
                                    cur_name.clone()
                                } else {
                                    cur_desc.clone()
                                },
                                is_default: is_def,
                            });
                            cur_name.clear();
                            cur_desc.clear();
                        }
                    }
                }
                if !cur_name.is_empty() {
                    let is_def = cur_name == default_source;
                    sources.push(AudioDeviceItem {
                        id: cur_name.clone(),
                        name: cur_name.clone(),
                        description: if cur_desc.is_empty() {
                            cur_name.clone()
                        } else {
                            cur_desc
                        },
                        is_default: is_def,
                    });
                }
            }

            if sinks.is_empty() {
                sinks.push(AudioDeviceItem {
                    id: "default_speaker".to_string(),
                    name: "Dahili Hoparlör".to_string(),
                    description: "Sistem Varsayılan Ses Çıkışı".to_string(),
                    is_default: true,
                });
            }
            if sources.is_empty() {
                sources.push(AudioDeviceItem {
                    id: "default_mic".to_string(),
                    name: "Dahili Mikrofon".to_string(),
                    description: "Sistem Varsayılan Girişi".to_string(),
                    is_default: true,
                });
            }

            Ok(AudioDevicesResult {
                sinks,
                sources,
                default_sink,
                default_source,
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(AudioDevicesResult {
                sinks: vec![AudioDeviceItem {
                    id: "default_speaker".to_string(),
                    name: "Dahili Hoparlör".to_string(),
                    description: "Sistem Varsayılan Ses Çıkışı".to_string(),
                    is_default: true,
                }],
                sources: vec![AudioDeviceItem {
                    id: "default_mic".to_string(),
                    name: "Dahili Mikrofon".to_string(),
                    description: "Sistem Varsayılan Girişi".to_string(),
                    is_default: true,
                }],
                default_sink: "default_speaker".to_string(),
                default_source: "default_mic".to_string(),
            })
        }
    })
    .await
    .map_err(|e| format!("Ses aygıtları okunamadı: {}", e))?
}

#[tauri::command]
pub async fn set_default_audio_device(
    kind: Option<String>,
    deviceName: Option<String>,
    name: Option<String>,
    isSink: Option<bool>,
) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dev = deviceName.or(name).unwrap_or_default();
        if dev.is_empty() {
            return Err("Aygıt adı belirtilmedi.".into());
        }
        let is_source = kind.as_deref() == Some("source") || isSink == Some(false);
        #[cfg(target_os = "linux")]
        {
            let arg = if is_source {
                "set-default-source"
            } else {
                "set-default-sink"
            };
            let out = Command::new("pactl").args([arg, &dev]).output();
            match out {
                Ok(o) if o.status.success() => Ok(true),
                Ok(o) => Err(format!(
                    "Aygıt değiştirilemedi: {}",
                    String::from_utf8_lossy(&o.stderr)
                )),
                Err(e) => Err(format!("pactl komutu çalıştırılamadı: {}", e)),
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = dev;
            let _ = is_source;
            Ok(true)
        }
    })
    .await
    .map_err(|e| format!("Ses aygıtı değiştirilemedi: {}", e))?
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BluetoothDeviceItem {
    pub address: String,
    pub name: String,
    pub is_connected: bool,
    pub is_paired: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BluetoothStatusResult {
    pub is_available: bool,
    pub is_powered: bool,
    pub devices: Vec<BluetoothDeviceItem>,
}

#[tauri::command]
pub async fn get_bluetooth_status() -> Result<BluetoothStatusResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let mut is_available = false;
            let mut is_powered = false;
            let mut devices = Vec::new();

            if let Ok(out) = Command::new("timeout")
                .args(["1.5", "bluetoothctl", "show"])
                .output()
            {
                let text = String::from_utf8_lossy(&out.stdout);
                if !text.is_empty() && !text.contains("No default controller available") {
                    is_available = true;
                    if text.contains("Powered: yes") {
                        is_powered = true;
                    }
                }
            }

            if is_available {
                if let Ok(out) = Command::new("timeout")
                    .args(["1.5", "bluetoothctl", "devices"])
                    .output()
                {
                    let text = String::from_utf8_lossy(&out.stdout);
                    for line in text.lines() {
                        let parts: Vec<&str> = line.split_whitespace().collect();
                        if parts.len() >= 3 && parts[0] == "Device" {
                            let address = parts[1].to_string();
                            let name = parts[2..].join(" ");
                            let is_conn = line.contains("(connected)");
                            devices.push(BluetoothDeviceItem {
                                address,
                                name,
                                is_connected: is_conn,
                                is_paired: true,
                            });
                        }
                    }
                }
            }

            Ok(BluetoothStatusResult {
                is_available,
                is_powered,
                devices,
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(BluetoothStatusResult {
                is_available: false,
                is_powered: false,
                devices: Vec::new(),
            })
        }
    })
    .await
    .map_err(|e| format!("Bluetooth durumu okunamadı: {}", e))?
}

#[tauri::command]
pub async fn toggle_bluetooth(powered: Option<bool>, enable: Option<bool>) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = powered.or(enable).unwrap_or(true);
        #[cfg(target_os = "linux")]
        {
            let val = if state { "on" } else { "off" };
            let bt_out = Command::new("timeout")
                .args(["2", "bluetoothctl", "power", val])
                .output();
            let rf_out = Command::new("rfkill")
                .args([if state { "unblock" } else { "block" }, "bluetooth"])
                .output();
            let bt_ok = bt_out
                .as_ref()
                .map(|o| {
                    let txt = format!(
                        "{}{}",
                        String::from_utf8_lossy(&o.stdout),
                        String::from_utf8_lossy(&o.stderr)
                    )
                    .to_lowercase();
                    o.status.success() && !txt.contains("no default controller")
                })
                .unwrap_or(false);
            let rf_ok = rf_out.as_ref().map(|o| o.status.success()).unwrap_or(false);
            if bt_ok || rf_ok {
                Ok(state)
            } else {
                Err("Bluetooth adaptörü bulunamadı veya güç durumu değiştirilemedi.".to_string())
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(state)
        }
    })
    .await
    .map_err(|e| format!("Bluetooth durumu değiştirilemedi: {}", e))?
}

#[tauri::command]
pub async fn scan_bluetooth(enable: Option<bool>) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = enable.unwrap_or(true);
        #[cfg(target_os = "linux")]
        {
            let val = if state { "on" } else { "off" };
            let out = Command::new("timeout")
                .args(["2", "bluetoothctl", "scan", val])
                .output()
                .map_err(|e| format!("bluetoothctl çalıştırılamadı: {}", e))?;
            let combined = format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            if !out.status.success() || combined.to_lowercase().contains("no default controller") {
                let detail = combined.trim();
                return Err(if detail.is_empty() {
                    "Bluetooth taraması başlatılamadı (adaptör yok veya kapalı).".to_string()
                } else {
                    format!("Bluetooth taraması başarısız: {}", detail)
                });
            }
            Ok(state)
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(state)
        }
    })
    .await
    .map_err(|e| format!("Bluetooth taraması başarısız: {}", e))?
}

#[tauri::command]
pub async fn connect_bluetooth_device(address: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let out = Command::new("timeout")
                .args(["5", "bluetoothctl", "connect", &address])
                .output();
            match out {
                Ok(o) if o.status.success() => Ok(format!("{} aygıtına bağlanıldı.", address)),
                Ok(o) => Err(format!(
                    "Bağlantı hatası: {}",
                    String::from_utf8_lossy(&o.stderr)
                )),
                Err(e) => Err(format!("Komut hatası: {}", e)),
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(format!("{} aygıtına bağlanıldı (Simüle).", address))
        }
    })
    .await
    .map_err(|e| format!("Bluetooth bağlantısı başarısız: {}", e))?
}

#[tauri::command]
pub async fn disconnect_bluetooth_device(address: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let out = Command::new("timeout")
                .args(["3", "bluetoothctl", "disconnect", &address])
                .output();
            match out {
                Ok(o) if o.status.success() => Ok(format!("{} bağlantısı kesildi.", address)),
                Ok(o) => Err(format!("Hata: {}", String::from_utf8_lossy(&o.stderr))),
                Err(e) => Err(format!("Komut hatası: {}", e)),
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(format!("{} bağlantısı kesildi (Simüle).", address))
        }
    })
    .await
    .map_err(|e| format!("Bluetooth bağlantısı kesilemedi: {}", e))?
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopNotificationItem {
    pub id: String,
    #[serde(default)]
    pub app_name: String,
    // JS tarafı "summary" bekliyordu; eski "title" alanı da geriye dönük
    // uyumluluk için okunmaya devam eder.
    #[serde(default, alias = "title")]
    pub summary: String,
    #[serde(default)]
    pub body: String,
    // Unix saniyesi (u64); eski "HH:MM" biçimi artık yazılmaz.
    #[serde(default)]
    pub timestamp: u64,
    #[serde(default)]
    pub read: bool,
}

#[tauri::command]
pub fn get_system_notifications() -> Result<Vec<DesktopNotificationItem>, String> {
    let mut list = Vec::new();
    let path = ayaz_runtime_file("notifications.jsonl");
    if path.exists() && !fs::symlink_metadata(&path).map(|m| m.file_type().is_symlink()).unwrap_or(true) {
        if let Ok(content) = fs::read_to_string(&path) {
            for line in content.lines().rev().take(30) {
                if let Ok(item) = serde_json::from_str::<DesktopNotificationItem>(line) {
                    list.push(item);
                }
            }
        }
    }
    Ok(list)
}

/// Tüm bildirimleri okundu olarak işaretler ve kalıcı duruma getirir.
#[tauri::command]
pub fn mark_notifications_read() -> Result<bool, String> {
    let path = ayaz_runtime_file("notifications.jsonl");
    if !path.exists() {
        return Ok(true);
    }
    if fs::symlink_metadata(&path).map(|m| m.file_type().is_symlink()).unwrap_or(true) {
        return Err("Bildirim dosyası sembolik bağ olamaz.".into());
    }
    let content = match fs::read_to_string(&path) {
        Ok(c) => c,
        Err(_) => return Err("Bildirim dosyası okunamadı.".into()),
    };
    let mut lines_out: Vec<String> = Vec::new();
    for line in content.lines() {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<DesktopNotificationItem>(line) {
            Ok(mut item) => {
                item.read = true;
                if let Ok(json) = serde_json::to_string(&item) {
                    lines_out.push(json);
                }
            }
            Err(_) => continue,
        }
    }
    let _ = fs::write(&path, lines_out.join("\n"));
    Ok(true)
}

#[tauri::command]
pub fn send_desktop_notification(
    summary: String,
    body: String,
    appName: Option<String>,
    icon: Option<String>,
    title: Option<String>,
) -> Result<bool, String> {
    let app = appName.unwrap_or_else(|| "Sistem".to_string());
    // Eski istemciler hâlâ "title" gönderebilir; summary boşsa onu kullan.
    let headline = if summary.is_empty() {
        title.unwrap_or_else(|| "Bildirim".to_string())
    } else {
        summary
    };
    let _ = icon;
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("notify-send")
            .args(["-a", &app, &headline, &body])
            .output();
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let item = DesktopNotificationItem {
        id: format!(
            "{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis()
        ),
        app_name: app,
        summary: headline,
        body,
        timestamp: now,
        read: false,
    };
    if let Ok(json) = serde_json::to_string(&item) {
        let path = ayaz_runtime_file("notifications.jsonl");
        if !fs::symlink_metadata(&path).map(|m| m.file_type().is_symlink()).unwrap_or(false) {
            if let Ok(mut f) = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
            {
                let _ = writeln!(f, "{}", json);
            }
        }
    }
    Ok(true)
}

#[tauri::command]
pub fn clear_system_notifications() -> Result<bool, String> {
    let path = ayaz_runtime_file("notifications.jsonl");
    if path.exists() && !fs::symlink_metadata(&path).map(|m| m.file_type().is_symlink()).unwrap_or(true) {
        let _ = fs::write(&path, "");
    }
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("dunstctl").args(["history-clear"]).output();
        let _ = Command::new("dunstctl").args(["close-all"]).output();
    }
    Ok(true)
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemUserEntry {
    pub username: String,
    pub uid: u32,
    pub full_name: String,
    pub home: String,
    pub shell: String,
    pub is_current: bool,
    pub in_sudo_group: bool,
}

fn parse_system_users() -> Vec<SystemUserEntry> {
    let mut users = Vec::new();
    let Ok(passwd) = fs::read_to_string("/etc/passwd") else {
        return users;
    };
    let sudo_members: Vec<String> = fs::read_to_string("/etc/group")
        .ok()
        .map(|g| {
            g.lines()
                .filter(|l| l.starts_with("sudo:"))
                .flat_map(|l| {
                    l.split(':')
                        .nth(3)
                        .unwrap_or("")
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .collect::<Vec<_>>()
                })
                .collect()
        })
        .unwrap_or_default();

    // Aktif oturum kullanıcı tespiti (hata #7): tek bir whoami yanıldığında
    // "Oturumda aktif kullanıcı bulunamadı" hatası dönüyordu. Artık birden
    // çok kaynak (env USER/LOGNAME/SUDO_USER, whoami, id -un) denenir;
    // hiçbiri insan hesabıyla eşleşmezse ilk eşyükü (uid >= 1000) hesap
    // son çare olarak işaretlenir.
    let mut me_candidates: Vec<String> = Vec::new();
    for key in ["SUDO_USER", "LOGNAME", "USER"] {
        if let Ok(v) = std::env::var(key) {
            let v = v.trim().to_string();
            if !v.is_empty() {
                me_candidates.push(v);
            }
        }
    }
    let whoami = Command::new("whoami")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    if let Some(w) = whoami.filter(|w| !w.is_empty()) {
        me_candidates.push(w);
    }
    if let Ok(id_out) = Command::new("id").arg("-un").output() {
        let id_me = String::from_utf8_lossy(&id_out.stdout).trim().to_string();
        if !id_me.is_empty() {
            me_candidates.push(id_me);
        }
    }

    for line in passwd.lines() {
        let f: Vec<&str> = line.split(':').collect();
        if f.len() < 7 {
            continue;
        }
        let uid: u32 = match f[2].parse() {
            Ok(v) => v,
            Err(_) => continue,
        };
        // Yalnızca gerçek kullanıcı hesapları (sistem hesapları hariç).
        if uid < 1000 || uid >= 65000 {
            continue;
        }
        let username = f[0].to_string();
        let is_current = me_candidates.iter().any(|c| c == &username);
        users.push(SystemUserEntry {
            is_current,
            in_sudo_group: sudo_members.iter().any(|m| *m == username),
            full_name: f[4].split(',').next().unwrap_or("").to_string(),
            username,
            uid,
            home: f[5].to_string(),
            shell: f[6].to_string(),
        });
    }
    // Hiçbir kaynak eşleşmediyse: ilk insan hesabı "aktif" kabul edilir ki
    // UI tarafı boş hata yerine makul bir oyuncu göstersin.
    if !users.is_empty() && !users.iter().any(|u| u.is_current) {
        if let Some(first) = users.first_mut() {
            first.is_current = true;
        }
    }
    users
}

#[tauri::command]
pub fn list_system_users() -> Result<Vec<SystemUserEntry>, String> {
    Ok(parse_system_users())
}

#[tauri::command]
pub fn system_user_info(username: Option<String>) -> Result<SystemUserEntry, String> {
    let users = parse_system_users();
    let target = username.filter(|u| !u.is_empty()).map(|u| u).or_else(|| {
        users
            .iter()
            .find(|u| u.is_current)
            .map(|u| u.username.clone())
    });
    let target = match target {
        Some(t) => t,
        None => return Err("Oturumda aktif kullanıcı bulunamadı.".into()),
    };
    users
        .into_iter()
        .find(|u| u.username == target)
        .ok_or_else(|| format!("'{}' kullanıcı hesabı bulunamadı.", target))
}

fn valid_system_username(name: &str) -> bool {
    // Debian kuralı: küçük harf/alt çizgi başlar; harf, rakam, -, _ devam eder.
    let b = name.as_bytes();
    b.len().ge(&1)
        && b.len().le(&31)
        && (b[0].is_ascii_lowercase() || b[0] == b'_')
        && b.iter()
            .all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_')
}

#[tauri::command]
pub fn system_user_add(
    username: String,
    password: String,
    full_name: Option<String>,
) -> Result<String, String> {
    let username = username.trim().to_string();
    let password = password.to_string();
    let full_name = full_name
        .unwrap_or_default()
        .replace(['\n', '\r', ':'], " ");

    if !valid_system_username(&username) {
        return Err("Geçersiz kullanıcı adı. Küçük harf, rakam, '-' ve '_' kullanılabilir (en fazla 31 karakter).".into());
    }
    if password.is_empty() {
        return Err("Parola boş olamaz.".into());
    }
    if parse_system_users().iter().any(|u| u.username == username) {
        return Err(format!("'{}' kullanıcısı zaten mevcut.", username));
    }

    let out = root_command(
        "useradd",
        &[
            "-m",
            "-s",
            "/bin/bash",
            "-G",
            "sudo,audio,video,plugdev,netdev,lp,scanner",
            "-c",
            &full_name,
            &username,
        ],
    )
    .map_err(|e| format!("useradd çalıştırılamadı: {}", e))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            format!(
                "Kullanıcı oluşturulamadı (çıkış kodu {}).",
                out.status.code().unwrap_or(-1)
            )
        } else {
            err
        });
    }

    // Parola chpasswd ile stdin üzerinden beslenir (komut satırına hash yazılmaz).
    let (ch_prog, ch_args): (&str, Vec<&str>) = if sudo_available() {
        ("sudo", vec!["-n", "chpasswd"])
    } else if pkexec_available() && (polkit_agent_running() || std::env::var("DISPLAY").is_ok()) {
        ("pkexec", vec!["chpasswd"])
    } else {
        ("chpasswd", vec![])
    };
    let mut child = Command::new(ch_prog)
        .args(&ch_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("chpasswd başlatılamadı: {}", e))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(format!("{}:{}\n", username, password).as_bytes());
    }
    let res = child.wait_with_output().map_err(|e| e.to_string())?;
    if !res.status.success() {
        return Err("Kullanıcı oluşturuldu ancak parola ayarlanamadı.".into());
    }

    Ok(format!("'{}' kullanıcısı oluşturuldu.", username))
}

#[tauri::command]
pub fn system_user_remove(username: String) -> Result<String, String> {
    let username = username.trim().to_string();
    if username.eq_ignore_ascii_case("root") {
        return Err("Root hesabı kaldırılamaz.".into());
    }
    let users = parse_system_users();
    if let Some(cur) = users.iter().find(|u| u.is_current) {
        if cur.username == username {
            return Err("Aktif oturum kullanıcı hesabı kaldırılamaz.".into());
        }
    }
    if !users.iter().any(|u| u.username == username) {
        return Err(format!("'{}' kullanıcı hesabı bulunamadı.", username));
    }

    let out = root_command("userdel", &["-r", &username])
        .map_err(|e| format!("userdel çalıştırılamadı: {}", e))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            format!(
                "Kullanıcı kaldırılamadı (çıkış kodu {}).",
                out.status.code().unwrap_or(-1)
            )
        } else {
            err
        });
    }
    Ok(format!("'{}' kullanıcısı kaldırıldı.", username))
}

#[derive(Serialize, Deserialize, Clone)]
pub struct MprisPlayerInfo {
    pub player_name: String,
    pub title: String,
    pub artist: String,
    pub playback_status: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct MprisStatus {
    pub is_active: bool,
    pub player_name: String,
    pub playback_status: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art_url: String,
    pub position_sec: f64,
    pub length_sec: f64,
    pub players: Vec<MprisPlayerInfo>,
}

const MPRIS_SEP: char = '\u{1f}';

fn mpris_micros_to_sec(raw: &str) -> f64 {
    raw.trim()
        .parse::<f64>()
        .map(|v| (v / 1_000_000.0).max(0.0))
        .unwrap_or(0.0)
}

pub(crate) fn decode_file_uri_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("file://localhost")
        .or_else(|| trimmed.strip_prefix("file://"))?;
    if !stripped.starts_with('/') {
        return None;
    }
    let bytes = stripped.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push(((hi << 4) | lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).ok()
}

pub(crate) fn resolve_mpris_art_url(raw_art_url: &str) -> String {
    let trimmed = raw_art_url.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        return trimmed.to_string();
    }
    if trimmed.starts_with("file://") {
        let Some(decoded) = decode_file_uri_path(trimmed) else {
            return String::new();
        };
        if decoded.contains("..") || decoded.contains('\0') {
            return String::new();
        }
        let Ok(canon) = fs::canonicalize(&decoded) else {
            return String::new();
        };
        if !canon.is_file() {
            return String::new();
        }
        let canon_str = canon.to_string_lossy().to_string();
        let lower = canon_str.to_lowercase();
        if SENSITIVE_FILE_PATTERNS
            .iter()
            .any(|pat| lower.contains(&pat.to_lowercase()))
        {
            return String::new();
        }
        let home_str = dirs::home_dir()
            .and_then(|h| fs::canonicalize(&h).ok().or(Some(h)))
            .map(|h| h.to_string_lossy().to_string())
            .unwrap_or_default();
        let in_safe_root = (!home_str.is_empty() && canon_str.starts_with(&format!("{}/", home_str)))
            || canon_str.starts_with("/tmp/")
            || canon_str.starts_with("/var/tmp/")
            || canon_str.starts_with("/usr/share/");
        if !in_safe_root {
            return String::new();
        }
        let mime = match canon
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "webp" => "image/webp",
            "gif" => "image/gif",
            _ => return String::new(),
        };
        if let Ok(bytes) = fs::read(&canon) {
            if !bytes.is_empty() && bytes.len() <= 512 * 1024 {
                return format!(
                    "data:{};base64,{}",
                    mime,
                    base64::engine::general_purpose::STANDARD.encode(&bytes)
                );
            }
        }
    }
    String::new()
}

#[tauri::command]
pub async fn get_mpris_status(player: Option<String>) -> Result<MprisStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let full_format = format!(
                "{{{{playerName}}}}{0}{{{{status}}}}{0}{{{{title}}}}{0}{{{{artist}}}}{0}{{{{album}}}}{0}{{{{mpris:artUrl}}}}{0}{{{{position}}}}{0}{{{{mpris:length}}}}",
                MPRIS_SEP
            );
            let basic_format = format!(
                "{{{{playerName}}}}{0}{{{{status}}}}{0}{{{{title}}}}{0}{{{{artist}}}}{0}{{{{album}}}}{0}{{{{mpris:artUrl}}}}",
                MPRIS_SEP
            );
            let query_playerctl = |fmt: &str| -> Option<String> {
                let out = Command::new("timeout")
                    .args(["1.5", "playerctl", "-a", "metadata", "--format", fmt])
                    .output()
                    .ok()?;
                if !out.status.success() {
                    return None;
                }
                let s = String::from_utf8_lossy(&out.stdout).to_string();
                if s.trim().is_empty() {
                    None
                } else {
                    Some(s)
                }
            };
            let stdout = query_playerctl(&full_format).or_else(|| query_playerctl(&basic_format));
            if let Some(stdout) = stdout {
                let mut parsed: Vec<MprisStatus> = Vec::new();
                for line in stdout.lines() {
                    let parts: Vec<&str> = line.split(MPRIS_SEP).collect();
                    if parts.len() < 6 {
                        continue;
                    }
                    let player_name = parts[0].trim().to_string();
                    if player_name.is_empty() {
                        continue;
                    }
                    let playback_status = parts[1].trim().to_string();
                    let title = parts[2].trim().to_string();
                    let artist = parts[3].trim().to_string();
                    let pos_raw = parts.get(6).copied().unwrap_or("");
                    let len_raw = parts.get(7).copied().unwrap_or("");
                    parsed.push(MprisStatus {
                        is_active: true,
                        player_name,
                        playback_status,
                        title: if title.is_empty() {
                            "Bilinmeyen Parça".to_string()
                        } else {
                            title
                        },
                        artist,
                        album: parts[4].trim().to_string(),
                        art_url: resolve_mpris_art_url(parts[5]),
                        position_sec: mpris_micros_to_sec(pos_raw),
                        length_sec: mpris_micros_to_sec(len_raw),
                        players: Vec::new(),
                    });
                }

                // Duran oynatıcılar (Stopped) eskimiş metadata taşır; yalnızca
                // gerçekten çalan ya da duraklatılmış oynatıcıyı göster.
                let is_state = |s: &MprisStatus, state: &str| {
                    s.playback_status.eq_ignore_ascii_case(state)
                };
                let requested = player
                    .as_deref()
                    .map(|p| p.trim().to_string())
                    .filter(|p| !p.is_empty());
                let chosen_index = requested
                    .as_ref()
                    .and_then(|want| {
                        parsed
                            .iter()
                            .position(|s| s.player_name.eq_ignore_ascii_case(want))
                    })
                    .or_else(|| parsed.iter().position(|s| is_state(s, "Playing")))
                    .or_else(|| parsed.iter().position(|s| is_state(s, "Paused")));

                let players: Vec<MprisPlayerInfo> = parsed
                    .iter()
                    .map(|s| MprisPlayerInfo {
                        player_name: s.player_name.clone(),
                        title: s.title.clone(),
                        artist: s.artist.clone(),
                        playback_status: s.playback_status.clone(),
                    })
                    .collect();

                if let Some(idx) = chosen_index {
                    let mut best = parsed[idx].clone();
                    if is_state(&best, "Stopped") {
                        return Ok(MprisStatus {
                            is_active: false,
                            player_name: best.player_name,
                            playback_status: "Stopped".to_string(),
                            title: String::new(),
                            artist: String::new(),
                            album: String::new(),
                            art_url: String::new(),
                            position_sec: 0.0,
                            length_sec: 0.0,
                            players,
                        });
                    }
                    best.players = players;
                    return Ok(best);
                }
                return Ok(MprisStatus {
                    is_active: false,
                    player_name: String::new(),
                    playback_status: "Stopped".to_string(),
                    title: String::new(),
                    artist: String::new(),
                    album: String::new(),
                    art_url: String::new(),
                    position_sec: 0.0,
                    length_sec: 0.0,
                    players,
                });
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = player;
        Ok(MprisStatus {
            is_active: false,
            player_name: String::new(),
            playback_status: "Stopped".into(),
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            art_url: String::new(),
            position_sec: 0.0,
            length_sec: 0.0,
            players: Vec::new(),
        })
    })
    .await
    .map_err(|e| format!("Medya durumu okunamadı: {}", e))?
}

#[tauri::command]
pub async fn send_mpris_command(
    command: String,
    player: Option<String>,
    position_sec: Option<f64>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let target = player.unwrap_or_default().trim().to_string();
            if !target.is_empty()
                && (target.len() > 128
                    || !target
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':')))
            {
                return Err("Geçersiz oynatıcı adı".to_string());
            }

            let mut args: Vec<String> = vec!["2.0".to_string(), "playerctl".to_string()];
            if !target.is_empty() {
                args.push("-p".to_string());
                args.push(target);
            }

            match command.as_str() {
                "play-pause" | "play" | "pause" | "next" | "previous" | "stop" => {
                    args.push(command);
                }
                "seek" => {
                    let sec = position_sec.ok_or_else(|| "Konum (saniye) gerekli.".to_string())?;
                    if !sec.is_finite() || !(0.0..=86400.0).contains(&sec) {
                        return Err("Geçersiz medya konumu.".to_string());
                    }
                    args.push("position".to_string());
                    args.push(format!("{:.2}", sec));
                }
                _ => return Err("Geçersiz MPRIS komutu".into()),
            }

            let res = Command::new("timeout").args(&args).output();

            match res {
                Ok(o) => {
                    if o.status.success() {
                        Ok("Başarılı".into())
                    } else {
                        Err("Oynatıcı yanıt vermedi".into())
                    }
                }
                Err(e) => Err(format!("playerctl çalıştırılamadı: {}", e)),
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (command, player, position_sec);
            Ok("Simüle edildi".into())
        }
    })
    .await
    .map_err(|e| format!("MPRIS komutu yürütülemedi: {}", e))?
}

#[derive(Serialize, Deserialize, Clone)]
pub struct TrayItemInfo {
    pub id: String,
    pub title: String,
    pub icon_name: String,
    pub icon_path: String,
    pub tooltip: String,
    pub service: String,
}

#[tauri::command]
pub fn get_tray_items() -> Result<Vec<TrayItemInfo>, String> {
    let mut items = Vec::new();
    let tray_file = ayaz_runtime_file("tray-items.json");
    if tray_file.exists() && !fs::symlink_metadata(&tray_file).map(|m| m.file_type().is_symlink()).unwrap_or(true) {
        if let Ok(content) = fs::read_to_string(&tray_file) {
            if let Ok(parsed) = serde_json::from_str::<Vec<TrayItemInfo>>(&content) {
                items = parsed;
            }
        }
    }
    Ok(items)
}

fn is_valid_dbus_service(service: &str) -> bool {
    !service.is_empty()
        && service.len() <= 255
        && !service.starts_with('-')
        && (service.starts_with(':') || service.contains('.'))
        && service
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
}

#[tauri::command]
pub fn activate_tray_item(service: String) -> Result<String, String> {
    if !is_valid_dbus_service(&service) {
        return Err("Geçersiz sistem tepsisi servis adı.".into());
    }
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("dbus-send")
            .args([
                "--session",
                "--type=method_call",
                &format!("--dest={}", service),
                "/StatusNotifierItem",
                "org.kde.StatusNotifierItem.Activate",
                "int32:0",
                "int32:0",
            ])
            .output();
    }
    Ok("Aktifleştirildi".into())
}

#[tauri::command]
pub fn context_menu_tray_item(service: String) -> Result<String, String> {
    if !is_valid_dbus_service(&service) {
        return Err("Geçersiz sistem tepsisi servis adı.".into());
    }
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("dbus-send")
            .args([
                "--session",
                "--type=method_call",
                &format!("--dest={}", service),
                "/StatusNotifierItem",
                "org.kde.StatusNotifierItem.ContextMenu",
                "int32:0",
                "int32:0",
            ])
            .output();
    }
    Ok("Menü açıldı".into())
}

#[tauri::command]
pub fn report_console(level: Option<String>, message: Option<String>) -> Result<bool, String> {
    let lvl = level.unwrap_or_else(|| "info".to_string());
    let msg = message.unwrap_or_default();
    if lvl == "error" && !msg.is_empty() {
        eprintln!("[JS:{}] {}", lvl, msg);
    }
    Ok(true)
}

#[tauri::command]
pub fn get_render_mode() -> String {
    std::env::var("ANKORA_RENDER_MODE").unwrap_or_else(|_| "gpu".to_string())
}

pub(crate) fn configure_render_environment() {
    // DİKKAT: WebKitGTK 2.42+ sürümlerinde WEBKIT_DISABLE_COMPOSITING_MODE siyah ekrana yol açar.
    std::env::set_var("GDK_BACKEND", "x11");
    std::env::set_var("GTK_CSD", "0");
    // JavaScriptCore ağır JIT iş parçacığı havuzlarını ve yığın tavanını kapatarak RAM azaltır.
    if std::env::var("JSC_useFTLJIT").is_err() {
        std::env::set_var("JSC_useFTLJIT", "0");
    }
    if std::env::var("JSC_useBBQJIT").is_err() {
        std::env::set_var("JSC_useBBQJIT", "0");
    }
    if std::env::var("JSC_useOMGJIT").is_err() {
        std::env::set_var("JSC_useOMGJIT", "0");
    }
    if std::env::var("JSC_maxPerThreadStackUsage").is_err() {
        std::env::set_var("JSC_maxPerThreadStackUsage", "524288");
    }
    if std::env::var("WEBKIT_NICOSIA_PAINTING_THREADS").is_err() {
        std::env::set_var("WEBKIT_NICOSIA_PAINTING_THREADS", "2");
    }

    let mode = match std::env::var("ANKORA_RENDER_MODE") {
        Ok(val) if matches!(val.as_str(), "gpu" | "gpu-vm" | "gpu-nvidia" | "software") => val,
        _ => {
            if Path::new("/proc/driver/nvidia/version").exists() {
                "gpu-nvidia".to_string()
            } else {
                let has_dri_render = fs::read_dir("/dev/dri")
                    .ok()
                    .map(|entries| {
                        entries
                            .flatten()
                            .any(|e| e.file_name().to_string_lossy().starts_with("renderD"))
                    })
                    .unwrap_or(false);

                let mut detected = "software".to_string();
                if has_dri_render {
                    match Command::new("glxinfo").arg("-B").output() {
                        Ok(out) if out.status.success() => {
                            let info = String::from_utf8_lossy(&out.stdout).to_lowercase();
                            let accel = info.contains("accelerated: yes");
                            let sw_renderer = info.contains("llvmpipe")
                                || info.contains("softpipe")
                                || info.contains("swrast");
                            if accel && !sw_renderer {
                                if info.contains("svga3d")
                                    || info.contains("vmwgfx")
                                    || info.contains("vbox")
                                    || info.contains("virgl")
                                {
                                    detected = "gpu-vm".to_string();
                                    std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
                                } else {
                                    detected = "gpu".to_string();
                                    std::env::remove_var("WEBKIT_DISABLE_DMABUF_RENDERER");
                                }
                            }
                        }
                        Ok(_) => {}
                        Err(_) => {
                            // glxinfo kurulu değilse yalnızca sanal makine olmayan
                            // donanım DRI sistemlerinde GPU modunu koru.
                            let is_vm = [
                                "/sys/class/dmi/id/product_name",
                                "/sys/class/dmi/id/sys_vendor",
                                "/sys/class/dmi/id/board_vendor",
                            ]
                            .iter()
                            .any(|p| {
                                fs::read_to_string(p)
                                    .map(|s| {
                                        let l = s.to_lowercase();
                                        l.contains("virtualbox")
                                            || l.contains("vmware")
                                            || l.contains("kvm")
                                            || l.contains("qemu")
                                            || l.contains("bochs")
                                            || l.contains("innotek")
                                    })
                                    .unwrap_or(false)
                            });
                            if !is_vm {
                                detected = "gpu".to_string();
                                std::env::remove_var("WEBKIT_DISABLE_DMABUF_RENDERER");
                            }
                        }
                    }
                }
                detected
            }
        }
    };

    match mode.as_str() {
        "software" => {
            // 3D hızlandırmasız VM / yazılım ekran kartı: Skia-GL -> llvmpipe çift
            // katmanını atlayıp çok iş parçacıklı Skia CPU boyamayı etkinleştir.
            std::env::set_var("LIBGL_ALWAYS_SOFTWARE", "1");
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
            std::env::set_var("WEBKIT_SKIA_ENABLE_CPU_RENDERING", "1");
            if std::env::var("WEBKIT_SKIA_CPU_PAINTING_THREADS").is_err() {
                let threads = std::thread::available_parallelism()
                    .map(|n| n.get().clamp(2, 4))
                    .unwrap_or(2);
                std::env::set_var("WEBKIT_SKIA_CPU_PAINTING_THREADS", threads.to_string());
            }
            std::env::set_var("ANKORA_RENDER_MODE", "software");
        }
        "gpu-vm" => {
            std::env::remove_var("LIBGL_ALWAYS_SOFTWARE");
            std::env::remove_var("WEBKIT_SKIA_ENABLE_CPU_RENDERING");
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
            std::env::set_var("ANKORA_RENDER_MODE", "gpu-vm");
        }
        "gpu-nvidia" => {
            std::env::remove_var("LIBGL_ALWAYS_SOFTWARE");
            std::env::remove_var("WEBKIT_SKIA_ENABLE_CPU_RENDERING");
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
            std::env::set_var("__NV_DISABLE_EXPLICIT_SYNC", "1");
            std::env::set_var("ANKORA_RENDER_MODE", "gpu-nvidia");
        }
        _ => {
            std::env::remove_var("LIBGL_ALWAYS_SOFTWARE");
            std::env::remove_var("WEBKIT_SKIA_ENABLE_CPU_RENDERING");
            std::env::set_var("ANKORA_RENDER_MODE", "gpu");
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DevToolVersion {
    pub name: String,
    pub installed: bool,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DevEnvInfo {
    pub tools: Vec<DevToolVersion>,
    pub git_name: String,
    pub git_email: String,
    pub has_ssh_key: bool,
    pub ssh_public_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SysvServiceStatus {
    pub name: String,
    pub installed: bool,
    pub running: bool,
}

pub(crate) fn validate_git_identity_field(raw: &str, is_email: bool) -> Result<String, String> {
    let clean = raw.trim();
    if clean.is_empty() || clean.len() > 128 {
        return Err("Alan boş olamaz ve 128 karakteri aşmamalıdır.".to_string());
    }
    if clean.starts_with('-') || clean.chars().any(|c| c.is_control()) {
        return Err("Geçersiz karakter veya önek.".to_string());
    }
    if is_email {
        let mut parts = clean.split('@');
        let local = parts.next().unwrap_or("");
        let domain = parts.next().unwrap_or("");
        if local.is_empty()
            || domain.is_empty()
            || parts.next().is_some()
            || !domain.contains('.')
            || domain.starts_with('.')
            || domain.ends_with('.')
            || clean.chars().any(|c| c.is_whitespace())
        {
            return Err("Geçerli bir e-posta adresi girin.".to_string());
        }
    }
    Ok(clean.to_string())
}

pub(crate) fn validate_ssh_comment(raw: &str) -> Result<String, String> {
    let clean = raw.trim();
    if clean.is_empty() {
        return Ok("ankora-dev".to_string());
    }
    if clean.len() > 128 || clean.starts_with('-') {
        return Err("Geçersiz SSH açıklaması.".to_string());
    }
    if !clean
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '@' | '+' | '-'))
    {
        return Err("SSH açıklaması yalnızca güvenli ASCII karakterler içerebilir.".to_string());
    }
    Ok(clean.to_string())
}

#[tauri::command]
pub async fn get_dev_environment_info() -> Result<DevEnvInfo, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let candidates: &[(&str, &str)] = &[
            ("git", "--version"),
            ("node", "--version"),
            ("python3", "--version"),
            ("rustc", "--version"),
            ("go", "version"),
            ("podman", "--version"),
            ("docker", "--version"),
            ("distrobox", "--version"),
        ];
        let mut tools = Vec::with_capacity(candidates.len());
        for (bin, arg) in candidates {
            match Command::new(bin).arg(arg).output() {
                Ok(out) if out.status.success() => {
                    let ver = String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    tools.push(DevToolVersion {
                        name: (*bin).to_string(),
                        installed: true,
                        version: ver,
                    });
                }
                _ => tools.push(DevToolVersion {
                    name: (*bin).to_string(),
                    installed: false,
                    version: String::new(),
                }),
            }
        }
        let git_name = Command::new("git")
            .args(["config", "--global", "--get", "user.name"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        let git_email = Command::new("git")
            .args(["config", "--global", "--get", "user.email"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();

        let pub_path = dirs::home_dir()
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .map(|h| h.join(".ssh").join("id_ed25519.pub"));
        let (has_ssh_key, ssh_public_key) = match pub_path {
            Some(p) if p.is_file() => {
                let pub_txt = fs::read_to_string(&p)
                    .ok()
                    .map(|s| s.lines().next().unwrap_or("").trim().to_string())
                    .unwrap_or_default();
                (!pub_txt.is_empty(), pub_txt)
            }
            _ => (false, String::new()),
        };

        Ok(DevEnvInfo {
            tools,
            git_name,
            git_email,
            has_ssh_key,
            ssh_public_key,
        })
    })
    .await
    .map_err(|e| format!("Geliştirici ortamı okunamadı: {}", e))?
}

#[tauri::command]
pub async fn configure_git_identity(name: String, email: String) -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    if is_session_locked_internal() {
        return Err("Oturum kilitliyken Git kimliği değiştirilemez.".to_string());
    }
    let clean_name = validate_git_identity_field(&name, false)?;
    let clean_email = validate_git_identity_field(&email, true)?;
    tauri::async_runtime::spawn_blocking(move || {
        let out_n = Command::new("git")
            .args(["config", "--global", "--", "user.name", &clean_name])
            .output()
            .map_err(|e| format!("git çalıştırılamadı: {}", e))?;
        if !out_n.status.success() {
            return Err("git user.name ayarlanamadı.".to_string());
        }
        let out_e = Command::new("git")
            .args(["config", "--global", "--", "user.email", &clean_email])
            .output()
            .map_err(|e| format!("git çalıştırılamadı: {}", e))?;
        if !out_e.status.success() {
            return Err("git user.email ayarlanamadı.".to_string());
        }
        Ok(true)
    })
    .await
    .map_err(|e| format!("Git yapılandırılamadı: {}", e))?
}

#[tauri::command]
pub async fn generate_ssh_ed25519_key(comment: String) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    if is_session_locked_internal() {
        return Err("Oturum kilitliyken SSH anahtarı üretilemez.".to_string());
    }
    let clean_comment = validate_ssh_comment(&comment)?;
    tauri::async_runtime::spawn_blocking(move || {
        let home = dirs::home_dir()
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .ok_or_else(|| "Ev dizini bulunamadı.".to_string())?;
        let ssh_dir = home.join(".ssh");
        fs::create_dir_all(&ssh_dir).map_err(|e| format!(".ssh dizini oluşturulamadı: {}", e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&ssh_dir, fs::Permissions::from_mode(0o700));
        }
        let priv_key = ssh_dir.join("id_ed25519");
        let pub_key = ssh_dir.join("id_ed25519.pub");
        if !priv_key.exists() {
            let priv_str = priv_key
                .to_str()
                .ok_or_else(|| "Geçersiz anahtar dosya yolu.".to_string())?;
            let out = Command::new("ssh-keygen")
                .args([
                    "-t",
                    "ed25519",
                    "-N",
                    "",
                    "-C",
                    &clean_comment,
                    "-f",
                    priv_str,
                ])
                .output()
                .map_err(|e| format!("ssh-keygen çalıştırılamadı: {}", e))?;
            if !out.status.success() {
                return Err("SSH Ed25519 anahtarı üretilemedi.".to_string());
            }
        }
        let pub_txt =
            fs::read_to_string(&pub_key).map_err(|e| format!("Açık anahtar okunamadı: {}", e))?;
        Ok(pub_txt.lines().next().unwrap_or("").trim().to_string())
    })
    .await
    .map_err(|e| format!("SSH anahtar işlemi başarısız: {}", e))?
}

#[tauri::command]
pub async fn list_sysv_services() -> Result<Vec<SysvServiceStatus>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        const SERVICE_ALLOWLIST: &[&str] = &[
            "NetworkManager",
            "systemd-timesyncd",
            "ankora-zram",
            "earlyoom",
            "tlp",
            "cups",
            "bluetooth",
            "ssh",
            "docker",
            "podman",
            "ollama",
            "postgresql",
            "redis-server",
            "mariadb",
            "mysql",
            "nginx",
            "apache2",
            "cron",
        ];
        let mut results = Vec::new();
        if is_systemd_active() {
            for svc in SERVICE_ALLOWLIST {
                let unit = format!("{}.service", svc);
                if let Ok(out) = Command::new("systemctl")
                    .args(["show", "-p", "LoadState", "-p", "ActiveState", "--value", &unit])
                    .output()
                {
                    if out.status.success() {
                        let text = String::from_utf8_lossy(&out.stdout);
                        let (installed, running) = parse_systemctl_service_state(&text);
                        if installed {
                            results.push(SysvServiceStatus {
                                name: (*svc).to_string(),
                                installed: true,
                                running,
                            });
                        }
                    }
                }
            }
            return Ok(results);
        }

        const SYSV_ALLOWLIST: &[&str] = &[
            "ssh",
            "postgresql",
            "redis-server",
            "mariadb",
            "mysql",
            "nginx",
            "apache2",
            "docker",
            "cups",
            "bluetooth",
            "earlyoom",
            "tlp",
            "cron",
            "network-manager",
        ];
        for svc in SYSV_ALLOWLIST {
            let init_script = Path::new("/etc/init.d").join(svc);
            if init_script.is_file() {
                let running = Command::new("service")
                    .args([*svc, "status"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                results.push(SysvServiceStatus {
                    name: (*svc).to_string(),
                    installed: true,
                    running,
                });
            }
        }
        Ok(results)
    })
    .await
    .map_err(|e| format!("Sistem servisleri okunamadı: {}", e))?
}

#[tauri::command]
pub fn get_system_version() -> AnkoraBaseFiles {
    read_ankora_base_files()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WindowsAppAlternative {
    pub detected_app: String,
    pub native_name: String,
    pub package_id: String,
    pub source: String,
    pub reason: String,
}

pub(crate) fn lookup_windows_app_alternative(filename: &str) -> Option<WindowsAppAlternative> {
    let base = Path::new(filename.trim())
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(filename.trim())
        .to_lowercase();
    if base.is_empty() {
        return None;
    }

    const MAP: &[(&[&str], &str, &str, &str, &str, &str)] = &[
        (
            &["photoshop", "adobe_photoshop"],
            "Adobe Photoshop",
            "GIMP / Krita",
            "gimp",
            "apt",
            "Katmanlı fotoğraf ve dijital çizim düzenleme için yerel Linux eşdeğeri.",
        ),
        (
            &["illustrator"],
            "Adobe Illustrator",
            "Inkscape",
            "inkscape",
            "apt",
            "Vektörel çizim ve SVG tasarımı için doğrudan açık kaynak eşdeğeri.",
        ),
        (
            &["premiere", "sonyvegas", "capcut"],
            "Video Düzenleyici",
            "Kdenlive",
            "kdenlive",
            "apt",
            "Çok kanallı kurgu ve donanım hızlandırmalı yerel video düzenleyici.",
        ),
        (
            &["office", "winword", "excel", "powerpnt", "microsoft365"],
            "Microsoft Office",
            "LibreOffice",
            "libreoffice",
            "apt",
            "DOCX, XLSX ve PPTX belgeleriyle uyumlu yerel ofis paketi.",
        ),
        (
            &["winrar", "7z", "7zip"],
            "WinRAR / 7-Zip",
            "7zip & Ark / Dosya Sıkıştırıcı",
            "7zip",
            "apt",
            "ZIP, 7Z ve RAR arşivleri Ankora Linux'ta yerel olarak açılır.",
        ),
        (
            &["notepad++", "notepadpp"],
            "Notepad++",
            "Geany / Kate",
            "geany",
            "apt",
            "Hızlı sözdizimi vurgulu, hafif kod ve metin düzenleyici.",
        ),
        (
            &["vscode", "code-setup", "vscodesetup"],
            "Visual Studio Code",
            "Visual Studio Code (Yerel Linux)",
            "code",
            "vendor",
            "Ankora Yazılım Merkezi üzerinden yerel Linux sürümü tek tıkla kurulur.",
        ),
        (
            &["chrome", "chromesetup"],
            "Google Chrome",
            "Google Chrome / Brave",
            "google-chrome-stable",
            "vendor",
            "Yerel Linux sürümü çok daha hızlı ve güvenli çalışır.",
        ),
        (
            &["firefox"],
            "Mozilla Firefox",
            "Firefox ESR (Yerel Linux)",
            "firefox-esr",
            "apt",
            "Ankora deposundan Türkçe dil paketiyle yerel kurulabilir.",
        ),
        (
            &["discord"],
            "Discord",
            "Discord (Flathub)",
            "com.discordapp.Discord",
            "flatpak",
            "Korumalı alanda çalışan güncel yerel Linux istemcisi.",
        ),
        (
            &["spotify"],
            "Spotify",
            "Spotify (Flathub)",
            "com.spotify.Client",
            "flatpak",
            "Yerel Linux istemcisi ve masaüstü medya tuşları desteği.",
        ),
        (
            &["vlc"],
            "VLC Media Player",
            "VLC (Yerel Linux)",
            "vlc",
            "apt",
            "Donanım video çözme destekli yerel Linux sürümü.",
        ),
        (
            &["obs-studio", "obsstudio", "obs_"],
            "OBS Studio",
            "OBS Studio (Yerel Linux)",
            "obs-studio",
            "apt",
            "Düşük gecikmeli yerel ekran kaydı ve yayın sürümü.",
        ),
        (
            &["steam", "steamsetup"],
            "Steam",
            "Steam + Proton",
            "com.valvesoftware.Steam",
            "flatpak",
            "Proton uyumluluk katmanıyla Windows oyunlarını doğrudan çalıştırır.",
        ),
        (
            &["rufus", "balenaetcher"],
            "Rufus / USB Yazıcı",
            "Ankora USB Yazdırıcı",
            "flasher",
            "builtin",
            "Ankora Linux içinde yerleşik olarak hazır gelir.",
        ),
        (
            &["autocad"],
            "AutoCAD",
            "LibreCAD / FreeCAD",
            "freecad",
            "apt",
            "2B ve 3B teknik çizim için yerel açık kaynak CAD çözümü.",
        ),
        (
            &["telegram"],
            "Telegram Desktop",
            "Telegram (Flathub)",
            "org.telegram.desktop",
            "flatpak",
            "Hızlı yerel Linux masaüstü istemcisi.",
        ),
        (
            &["zoom"],
            "Zoom",
            "Zoom (Flathub)",
            "us.zoom.Zoom",
            "flatpak",
            "Yerel kamera ve mikrofon destekli toplantı istemcisi.",
        ),
    ];

    for (patterns, detected, native, pkg, src, reason) in MAP {
        if patterns.iter().any(|p| base.contains(p)) {
            return Some(WindowsAppAlternative {
                detected_app: (*detected).to_string(),
                native_name: (*native).to_string(),
                package_id: (*pkg).to_string(),
                source: (*src).to_string(),
                reason: (*reason).to_string(),
            });
        }
    }
    None
}

#[tauri::command]
pub fn suggest_windows_app_alternative(filename: String) -> Option<WindowsAppAlternative> {
    lookup_windows_app_alternative(&filename)
}

#[derive(Debug, Serialize, Clone)]
pub struct AudioBackendInfo {
    pub backend: String,
    pub server_name: String,
    pub wireplumber_running: bool,
    pub bluetooth_spa_available: bool,
}

pub(crate) fn parse_audio_backend_from_pactl(output: &str) -> &'static str {
    let low = output.to_lowercase();
    if low.contains("pipewire") {
        "pipewire"
    } else if low.contains("pulseaudio") {
        "pulseaudio"
    } else {
        "alsa"
    }
}

#[tauri::command]
pub async fn get_audio_backend_info() -> Result<AudioBackendInfo, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let pactl_out = Command::new("pactl")
                .arg("info")
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
                .unwrap_or_default();
            let backend = parse_audio_backend_from_pactl(&pactl_out).to_string();
            let server_name = pactl_out
                .lines()
                .find_map(|l| l.strip_prefix("Server Name:").map(|v| v.trim().to_string()))
                .unwrap_or_else(|| backend.clone());
            let wireplumber_running = Command::new("pgrep")
                .args(["-x", "wireplumber"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            let bluetooth_spa_available =
                Path::new("/usr/lib/x86_64-linux-gnu/spa-0.2/bluez5").is_dir()
                    || Path::new("/usr/lib/spa-0.2/bluez5").is_dir();

            Ok(AudioBackendInfo {
                backend,
                server_name,
                wireplumber_running,
                bluetooth_spa_available,
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(AudioBackendInfo {
                backend: "pipewire".to_string(),
                server_name: "PulseAudio (on PipeWire, simulated)".to_string(),
                wireplumber_running: true,
                bluetooth_spa_available: true,
            })
        }
    })
    .await
    .map_err(|e| format!("Ses altyapısı bilgisi okunamadı: {}", e))?
}

// ============================================================================
// Ankora 5.2 Spark — Gelişmiş Dinamik Ada (Gizlilik Işığı, BT Pil, DND, Drop Zone)
// ============================================================================

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct BtBatteryInfo {
    pub name: String,
    pub percent: u8,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct DropZoneItem {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size_str: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct DynamicIslandState {
    pub mic_active: bool,
    pub screen_recording: bool,
    pub dnd_enabled: bool,
    pub bt_batteries: Vec<BtBatteryInfo>,
    pub dropzone_items: Vec<DropZoneItem>,
}

fn dnd_state_path() -> PathBuf {
    get_ankora_config_dir().join("dnd.state")
}

fn dropzone_file_path() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| get_ankora_config_dir())
        .join("ankora/dropzone.json")
}

fn read_dropzone_items() -> Vec<DropZoneItem> {
    let path = dropzone_file_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return vec![];
    };
    let parsed: Vec<DropZoneItem> = serde_json::from_str(&raw).unwrap_or_default();
    parsed
        .into_iter()
        .filter(|it| Path::new(&it.path).exists())
        .take(16)
        .collect()
}

fn write_dropzone_items(items: &[DropZoneItem]) -> Result<(), String> {
    let path = dropzone_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("DropZone dizini oluşturulamadı: {}", e))?;
    }
    let data = serde_json::to_string_pretty(items).map_err(|e| e.to_string())?;
    fs::write(&path, data).map_err(|e| format!("DropZone kaydedilemedi: {}", e))
}

#[tauri::command]
pub fn set_dnd_mode(enabled: bool) -> Result<bool, String> {
    let path = dnd_state_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(&path, if enabled { "1\n" } else { "0\n" })
        .map_err(|e| format!("Rahatsız Etme durumu kaydedilemedi: {}", e))?;
    Ok(enabled)
}

#[tauri::command]
pub fn dropzone_add_item(path: String) -> Result<Vec<DropZoneItem>, String> {
    let clean = path.trim();
    if clean.is_empty() || clean.contains('\0') {
        return Err("Geçersiz dosya yolu.".to_string());
    }
    let p = fs::canonicalize(Path::new(clean)).map_err(|_| "Dosya bulunamadı.".to_string())?;
    let pstr = p.to_string_lossy().to_string();
    let low = pstr.to_lowercase();
    if SENSITIVE_FILE_PATTERNS.iter().any(|pat| low.contains(pat)) {
        return Err("Hassas sistem dosyaları raf alanına eklenemez.".to_string());
    }
    let meta = fs::metadata(&p).map_err(|e| e.to_string())?;
    let is_dir = meta.is_dir();
    let item = DropZoneItem {
        name: p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| clean.to_string()),
        path: pstr.clone(),
        is_dir,
        size_str: if is_dir {
            "Klasör".to_string()
        } else {
            format_file_size(meta.len())
        },
    };
    let mut items = read_dropzone_items();
    items.retain(|it| it.path != pstr);
    items.insert(0, item);
    items.truncate(16);
    write_dropzone_items(&items)?;
    Ok(items)
}

#[tauri::command]
pub fn dropzone_remove_item(path: String) -> Result<Vec<DropZoneItem>, String> {
    let mut items = read_dropzone_items();
    items.retain(|it| it.path != path.trim());
    write_dropzone_items(&items)?;
    Ok(items)
}

#[tauri::command]
pub fn dropzone_clear() -> Result<Vec<DropZoneItem>, String> {
    write_dropzone_items(&[])?;
    Ok(vec![])
}

#[tauri::command]
pub async fn get_dynamic_island_state() -> Result<DynamicIslandState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dnd_enabled = fs::read_to_string(dnd_state_path())
            .map(|s| s.trim() == "1")
            .unwrap_or(false);
        let dropzone_items = read_dropzone_items();
        let mut mic_active = false;
        let mut screen_recording = false;
        let mut bt_batteries: Vec<BtBatteryInfo> = Vec::new();

        #[cfg(target_os = "linux")]
        {
            if let Ok(out) = Command::new("pactl")
                .args(["list", "short", "source-outputs"])
                .output()
            {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout);
                    mic_active = s.lines().any(|l| !l.trim().is_empty());
                }
            }
            for rec_proc in ["obs", "wf-recorder", "simplescreenrecorder", "kazam", "kooha", "peek"] {
                if Command::new("pgrep")
                    .args(["-x", rec_proc])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
                {
                    screen_recording = true;
                    break;
                }
            }
            if let Ok(out) = Command::new("upower").arg("-d").output() {
                if out.status.success() {
                    let txt = String::from_utf8_lossy(&out.stdout);
                    let mut cur_model = String::new();
                    let mut is_headset = false;
                    for line in txt.lines() {
                        let l = line.trim();
                        if l.starts_with("Device:") {
                            cur_model.clear();
                            is_headset = l.contains("headset")
                                || l.contains("headphones")
                                || l.contains("bluez")
                                || l.contains("mouse")
                                || l.contains("keyboard");
                        } else if let Some(m) = l.strip_prefix("model:") {
                            cur_model = m.trim().to_string();
                        } else if let Some(p) = l.strip_prefix("percentage:") {
                            if is_headset {
                                if let Ok(pct) = p.trim().trim_end_matches('%').trim().parse::<u8>() {
                                    bt_batteries.push(BtBatteryInfo {
                                        name: if cur_model.is_empty() {
                                            "Bluetooth Aygıt".to_string()
                                        } else {
                                            cur_model.clone()
                                        },
                                        percent: pct.min(100),
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }

        Ok(DynamicIslandState {
            mic_active,
            screen_recording,
            dnd_enabled,
            bt_batteries,
            dropzone_items,
        })
    })
    .await
    .map_err(|e| format!("Dinamik Ada durumu okunamadı: {}", e))?
}
