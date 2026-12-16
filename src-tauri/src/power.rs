use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::common::root_command;
use crate::system::get_cpu_governor;

#[derive(Debug, Clone, Serialize)]
pub struct PowerStatusInfo {
    pub has_battery: bool,
    pub battery_percent: Option<u8>,
    pub battery_status: Option<String>,
    pub battery_health_percent: Option<u8>,
    pub ac_online: bool,
    pub hardware_backlight: bool,
    pub brightness_percent: u32,
    pub cpu_governor: String,
    pub tlp_installed: bool,
    pub charge_limit_supported: bool,
    pub charge_limit_percent: Option<u8>,
    pub night_light_enabled: bool,
    pub night_light_temp: u32,
}

#[cfg(target_os = "linux")]
fn find_hardware_backlight() -> Option<PathBuf> {
    let entries = fs::read_dir("/sys/class/backlight").ok()?;
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("brightness").exists() && p.join("max_brightness").exists())
        .collect();
    dirs.sort_by_key(|p| {
        let name = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        if name == "intel_backlight" {
            0
        } else if name.starts_with("amdgpu_bl") {
            1
        } else if name.starts_with("nvidia") {
            2
        } else if name.starts_with("acpi_video") {
            3
        } else {
            4
        }
    });
    dirs.into_iter().next()
}

#[cfg(target_os = "linux")]
fn read_hardware_brightness_percent() -> Option<u32> {
    let bl = find_hardware_backlight()?;
    let cur: u64 = fs::read_to_string(bl.join("brightness"))
        .ok()?
        .trim()
        .parse()
        .ok()?;
    let max: u64 = fs::read_to_string(bl.join("max_brightness"))
        .ok()?
        .trim()
        .parse()
        .ok()?;
    if max == 0 {
        return None;
    }
    Some(((cur * 100) / max).clamp(5, 100) as u32)
}

#[tauri::command]
pub async fn get_brightness() -> Result<u32, String> {
    #[cfg(target_os = "linux")]
    {
        if let Some(pct) = read_hardware_brightness_percent() {
            return Ok(pct);
        }
    }
    Ok(100)
}

#[tauri::command]
pub async fn set_hardware_brightness(level: u32) -> Result<String, String> {
    let clamped = level.clamp(5, 100);
    #[cfg(target_os = "linux")]
    {
        let mut hw_applied = false;
        if let Some(bl) = find_hardware_backlight() {
            if let Ok(max_str) = fs::read_to_string(bl.join("max_brightness")) {
                if let Ok(max) = max_str.trim().parse::<u64>() {
                    if max > 0 {
                        let target = ((max * clamped as u64) / 100).max(1);
                        if fs::write(bl.join("brightness"), target.to_string()).is_ok() {
                            hw_applied = true;
                        }
                    }
                }
            }
            if !hw_applied && Path::new("/usr/local/bin/ayaz-pkg-helper").exists() {
                let pct_str = clamped.to_string();
                if let Ok(out) = root_command(
                    "/usr/local/bin/ayaz-pkg-helper",
                    &["set-brightness", pct_str.as_str()],
                ) {
                    if out.status.success() {
                        hw_applied = true;
                    }
                }
            }
        }
        if hw_applied {
            if let Ok(out) = Command::new("xrandr").output() {
                let stdout = String::from_utf8_lossy(&out.stdout);
                for line in stdout.lines() {
                    if line.contains(" connected") {
                        if let Some(display_name) = line.split_whitespace().next() {
                            let _ = Command::new("xrandr")
                                .args(["--output", display_name, "--brightness", "1.00"])
                                .output();
                        }
                    }
                }
            }
            return Ok(format!("Donanım parlaklığı ayarlandı: %{}", clamped));
        }

        let sw_clamped = clamped.clamp(20, 100);
        let ratio = sw_clamped as f32 / 100.0;
        let brightness_str = format!("{:.2}", ratio);
        if let Ok(out) = Command::new("xrandr").output() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            for line in stdout.lines() {
                if line.contains(" connected") {
                    if let Some(display_name) = line.split_whitespace().next() {
                        let _ = Command::new("xrandr")
                            .args(["--output", display_name, "--brightness", &brightness_str])
                            .output();
                        break;
                    }
                }
            }
        }
    }
    Ok(format!("Parlaklık ayarlandı: %{}", clamped))
}

#[tauri::command]
pub fn set_power_profile(
    governor: Option<String>,
    profile: Option<String>,
) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let raw_gov = governor
            .or(profile)
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        let profile_key = match raw_gov.as_str() {
            "performance" => "performance",
            "powersave" => "powersave",
            "balanced" | "schedutil" | "ondemand" | "conservative" => "balanced",
            _ => return Err("Geçersiz CPU güç profili".to_string()),
        };

        if Path::new("/usr/local/bin/ayaz-pkg-helper").exists() {
            let out = root_command(
                "/usr/local/bin/ayaz-pkg-helper",
                &["set-power-profile", profile_key],
            )
            .map_err(|e| format!("Güç profili ayarlanamadı: {}", e))?;
            if out.status.success() {
                return Ok(format!("Güç profili ayarlandı: {}", profile_key));
            }
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "Güç profili değiştirilemedi (yetki veya destek yok).".to_string()
            } else {
                err
            });
        }
        Err("Güç profili yardımcısı (/usr/local/bin/ayaz-pkg-helper) bulunamadı.".to_string())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (governor, profile);
        Ok("Simüle edildi".to_string())
    }
}

fn night_light_config_path() -> PathBuf {
    let home = std::env::var("HOME")
        .ok()
        .filter(|h| !h.is_empty() && h.starts_with('/') && !h.contains(".."))
        .unwrap_or_else(|| "/home/ankora".to_string());
    PathBuf::from(home)
        .join(".config")
        .join("ankora")
        .join("night-light.conf")
}

fn read_night_light_state() -> (bool, u32) {
    let mut enabled = false;
    let mut temp: u32 = 3800;
    if let Ok(content) = fs::read_to_string(night_light_config_path()) {
        for line in content.lines() {
            if let Some(v) = line.strip_prefix("ENABLED=") {
                enabled = v.trim() == "1" || v.trim().eq_ignore_ascii_case("true");
            } else if let Some(v) = line.strip_prefix("TEMP=") {
                if let Ok(t) = v.trim().parse::<u32>() {
                    temp = t.clamp(2500, 6500);
                }
            }
        }
    }
    (enabled, temp)
}

fn kelvin_to_rgb_gamma(temp_k: u32) -> (f64, f64, f64) {
    let t = (temp_k.clamp(2500, 6500) as f64) / 100.0;
    let r = if t <= 66.0 {
        255.0
    } else {
        (329.698727446 * (t - 60.0).powf(-0.1332047592)).clamp(0.0, 255.0)
    };
    let g = if t <= 66.0 {
        (99.4708025861 * t.ln() - 161.1195681661).clamp(0.0, 255.0)
    } else {
        (288.1221695283 * (t - 60.0).powf(-0.0755148492)).clamp(0.0, 255.0)
    };
    let b = if t >= 66.0 {
        255.0
    } else if t <= 19.0 {
        0.0
    } else {
        (138.5177312231 * (t - 10.0).ln() - 305.0447927307).clamp(0.0, 255.0)
    };
    (
        (r / 255.0).clamp(0.45, 1.0),
        (g / 255.0).clamp(0.45, 1.0),
        (b / 255.0).clamp(0.35, 1.0),
    )
}

#[tauri::command]
pub async fn get_power_status() -> Result<PowerStatusInfo, String> {
    let (night_light_enabled, night_light_temp) = read_night_light_state();
    let cpu_governor = get_cpu_governor().unwrap_or_else(|_| "balanced".to_string());

    #[cfg(target_os = "linux")]
    {
        let mut has_battery = false;
        let mut battery_percent: Option<u8> = None;
        let mut battery_status: Option<String> = None;
        let mut battery_health_percent: Option<u8> = None;
        let mut ac_online = false;
        let mut charge_limit_supported = false;
        let mut charge_limit_percent: Option<u8> = None;

        if let Ok(entries) = fs::read_dir("/sys/class/power_supply") {
            for entry in entries.flatten() {
                let p = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                let ptype = fs::read_to_string(p.join("type"))
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if ptype == "Mains" || name.starts_with("AC") || name.starts_with("ADP") {
                    if let Ok(on) = fs::read_to_string(p.join("online")) {
                        if on.trim() == "1" {
                            ac_online = true;
                        }
                    }
                } else if ptype == "Battery" || name.starts_with("BAT") {
                    has_battery = true;
                    if let Ok(cap) = fs::read_to_string(p.join("capacity")) {
                        battery_percent = cap.trim().parse::<u8>().ok();
                    }
                    if let Ok(st) = fs::read_to_string(p.join("status")) {
                        battery_status = Some(st.trim().to_string());
                    }
                    let full = fs::read_to_string(p.join("energy_full"))
                        .or_else(|_| fs::read_to_string(p.join("charge_full")))
                        .ok()
                        .and_then(|s| s.trim().parse::<u64>().ok());
                    let design = fs::read_to_string(p.join("energy_full_design"))
                        .or_else(|_| fs::read_to_string(p.join("charge_full_design")))
                        .ok()
                        .and_then(|s| s.trim().parse::<u64>().ok());
                    if let (Some(f), Some(d)) = (full, design) {
                        if d > 0 {
                            battery_health_percent = Some(((f * 100) / d).min(100) as u8);
                        }
                    }
                    for thr_file in ["charge_control_end_threshold", "charge_stop_threshold"] {
                        let tp = p.join(thr_file);
                        if tp.exists() {
                            charge_limit_supported = true;
                            if let Ok(v) = fs::read_to_string(&tp) {
                                charge_limit_percent = v.trim().parse::<u8>().ok();
                            }
                            break;
                        }
                    }
                }
            }
        }
        if !charge_limit_supported {
            if let Ok(entries) = fs::read_dir("/sys/bus/platform/drivers/ideapad_acpi") {
                for entry in entries.flatten() {
                    let cm = entry.path().join("conservation_mode");
                    if cm.exists() {
                        charge_limit_supported = true;
                        if let Ok(v) = fs::read_to_string(&cm) {
                            charge_limit_percent = Some(if v.trim() == "1" { 80 } else { 100 });
                        }
                        break;
                    }
                }
            }
        }

        let hardware_backlight = find_hardware_backlight().is_some();
        let brightness_percent = read_hardware_brightness_percent().unwrap_or(100);
        let tlp_installed =
            Path::new("/usr/sbin/tlp").exists() || Path::new("/usr/bin/tlp").exists();

        return Ok(PowerStatusInfo {
            has_battery,
            battery_percent,
            battery_status,
            battery_health_percent,
            ac_online,
            hardware_backlight,
            brightness_percent,
            cpu_governor,
            tlp_installed,
            charge_limit_supported,
            charge_limit_percent,
            night_light_enabled,
            night_light_temp,
        });
    }

    #[cfg(not(target_os = "linux"))]
    {
        Ok(PowerStatusInfo {
            has_battery: false,
            battery_percent: None,
            battery_status: None,
            battery_health_percent: None,
            ac_online: true,
            hardware_backlight: false,
            brightness_percent: 100,
            cpu_governor,
            tlp_installed: false,
            charge_limit_supported: false,
            charge_limit_percent: None,
            night_light_enabled,
            night_light_temp,
        })
    }
}

#[tauri::command]
pub async fn set_battery_charge_limit(
    enabled: bool,
    limit: Option<u8>,
) -> Result<String, String> {
    let target: u8 = if enabled {
        limit.unwrap_or(80).clamp(60, 100)
    } else {
        100
    };
    #[cfg(target_os = "linux")]
    {
        let helper = Path::new("/usr/local/bin/ayaz-pkg-helper");
        if !helper.exists() {
            return Err("Sistem yardımcısı (ayaz-pkg-helper) bulunamadı.".to_string());
        }
        let target_str = target.to_string();
        let out = root_command(
            "/usr/local/bin/ayaz-pkg-helper",
            &["set-charge-limit", target_str.as_str()],
        )
        .map_err(|e| format!("Pil şarj sınırı ayarlanamadı: {}", e))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "Pil şarj eşiği bu donanımda desteklenmiyor.".to_string()
            } else {
                err
            });
        }
        Ok(format!(
            "Pil koruma şarj sınırı %{} olarak ayarlandı.",
            target
        ))
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(format!("Simüle edildi: pil şarj sınırı %{}", target))
    }
}

#[tauri::command]
pub async fn set_charge_limit(enabled: bool, limit: Option<u8>) -> Result<String, String> {
    set_battery_charge_limit(enabled, limit).await
}

#[tauri::command]
pub async fn set_night_light(enabled: bool, temperature: Option<u32>) -> Result<String, String> {
    let temp = temperature.unwrap_or(3800).clamp(2500, 6500);
    let gamma_str = if enabled {
        let (r, g, b) = kelvin_to_rgb_gamma(temp);
        format!("{:.3}:{:.3}:{:.3}", r, g, b)
    } else {
        "1.000:1.000:1.000".to_string()
    };

    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = Command::new("xrandr").output() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            for line in stdout.lines() {
                if line.contains(" connected") {
                    if let Some(display_name) = line.split_whitespace().next() {
                        let _ = Command::new("xrandr")
                            .args(["--output", display_name, "--gamma", &gamma_str])
                            .output();
                    }
                }
            }
        }
    }

    let cfg = night_light_config_path();
    if let Some(parent) = cfg.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(
        &cfg,
        format!(
            "ENABLED={}\nTEMP={}\nGAMMA={}\n",
            if enabled { 1 } else { 0 },
            temp,
            gamma_str
        ),
    );

    if enabled {
        Ok(format!("Gece Işığı etkinleştirildi ({}K).", temp))
    } else {
        Ok("Gece Işığı kapatıldı (normal renk sıcaklığı).".to_string())
    }
}

#[tauri::command]
pub async fn get_touch_status() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let eta = Path::new("/usr/bin/eta-touchdrv");
        if !eta.exists() {
            return Err("eta-touchdrv aracı kurulu değil.".to_string());
        }
        let out = Command::new(eta)
            .arg("--status")
            .output()
            .map_err(|e| format!("Dokunmatik durumu okunamadı: {}", e))?;
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok("Simüle edildi: dokunmatik durumu".to_string())
    }
}

#[tauri::command]
pub async fn reset_touch_calibration() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let eta = Path::new("/usr/bin/eta-touchdrv");
        if !eta.exists() {
            return Err("eta-touchdrv aracı kurulu değil.".to_string());
        }
        let out = Command::new(eta)
            .arg("--reset")
            .output()
            .map_err(|e| format!("Kalibrasyon sıfırlanamadı: {}", e))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Err(if err.is_empty() { stdout } else { err });
        }
        Ok("Dokunmatik kalibrasyonu varsayılan birim matrise sıfırlandı.".to_string())
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok("Simüle edildi: kalibrasyon sıfırlandı".to_string())
    }
}
