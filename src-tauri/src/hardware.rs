use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::common::root_command;

#[derive(Debug, Serialize, Clone)]
pub struct GpuDeviceInfo {
    pub vendor: String,
    pub model: String,
    pub active_driver: String,
    pub proprietary_available: bool,
    pub proprietary_installed: bool,
}

#[derive(Debug, Serialize, Clone)]
pub struct DriverRecommendation {
    pub id: String,
    pub title: String,
    pub category: String,
    pub description: String,
    pub installed: bool,
    pub recommended: bool,
}

#[derive(Debug, Serialize, Clone)]
pub struct HardwareReport {
    pub gpus: Vec<GpuDeviceInfo>,
    pub is_hybrid_gpu: bool,
    pub prime_mode: String,
    pub cpu_vendor: String,
    pub microcode_package: String,
    pub microcode_installed: bool,
    pub missing_firmware: Vec<String>,
    pub wifi_devices: Vec<String>,
    pub bluetooth_detected: bool,
    pub touch_devices: Vec<String>,
    pub recommendations: Vec<DriverRecommendation>,
    pub summary: String,
}

const ALLOWED_DRIVER_IDS: &[&str] = &[
    "nvidia-driver",
    "nvidia-open",
    "intel-microcode",
    "amd64-microcode",
    "wifi-firmware",
    "bluetooth-firmware",
    "pipewire-audio",
    "gaming-stack",
    "windows-compat",
    "printer-drivers",
    "touch-modules",
    "eta-touchdrv",
];

pub(crate) fn is_allowed_driver_id(driver_id: &str) -> bool {
    let clean = driver_id.trim().to_lowercase();
    ALLOWED_DRIVER_IDS.contains(&clean.as_str())
}

fn is_deb_installed(pkg: &str) -> bool {
    #[cfg(target_os = "linux")]
    {
        Command::new("dpkg-query")
            .args(["-W", "-f=${Status}", pkg])
            .output()
            .map(|o| {
                o.status.success()
                    && String::from_utf8_lossy(&o.stdout).contains("install ok installed")
            })
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pkg;
        false
    }
}

fn gpu_prime_config_path() -> PathBuf {
    let home = std::env::var("HOME")
        .ok()
        .filter(|h| !h.is_empty() && h.starts_with('/') && !h.contains(".."))
        .unwrap_or_else(|| "/home/ankora".to_string());
    PathBuf::from(home)
        .join(".config")
        .join("ankora")
        .join("gpu-prime.conf")
}

pub(crate) fn read_gpu_prime_mode_sync() -> String {
    if let Ok(content) = fs::read_to_string(gpu_prime_config_path()) {
        for line in content.lines() {
            if let Some(val) = line.strip_prefix("MODE=") {
                let clean = val.trim().to_lowercase();
                if matches!(clean.as_str(), "integrated" | "hybrid" | "nvidia") {
                    return clean;
                }
            }
        }
    }
    "hybrid".to_string()
}

#[tauri::command]
pub fn get_gpu_prime_mode() -> Result<String, String> {
    Ok(read_gpu_prime_mode_sync())
}

#[tauri::command]
pub fn set_gpu_prime_mode(mode: String) -> Result<String, String> {
    let clean = mode.trim().to_lowercase();
    if !matches!(clean.as_str(), "integrated" | "hybrid" | "nvidia") {
        return Err(
            "Geçersiz GPU modu. İzin verilen değerler: integrated, hybrid, nvidia.".to_string(),
        );
    }
    let path = gpu_prime_config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("GPU yapılandırma dizini oluşturulamadı: {}", e))?;
    }
    fs::write(&path, format!("MODE={}\n", clean))
        .map_err(|e| format!("GPU modu kaydedilemedi: {}", e))?;
    Ok(format!(
        "GPU PRIME modu '{}' olarak kaydedildi. Değişikliğin etkili olması için oturumu yeniden başlatın.",
        clean
    ))
}

fn scan_hardware_drivers_blocking() -> Result<HardwareReport, String> {
    let mut gpus: Vec<GpuDeviceInfo> = Vec::new();
    let mut wifi_devices: Vec<String> = Vec::new();
    let mut missing_firmware: Vec<String> = Vec::new();
    let mut touch_devices: Vec<String> = Vec::new();
    let mut cpu_vendor = "Bilinmiyor".to_string();
    let mut microcode_package = String::new();
    let mut bluetooth_detected = false;

    #[cfg(target_os = "linux")]
    {
        let nvidia_loaded = Path::new("/proc/driver/nvidia/version").exists();
        let nvidia_pkg_installed = is_deb_installed("nvidia-driver")
            || is_deb_installed("nvidia-open-kernel-dkms")
            || nvidia_loaded;

        if let Ok(cpuinfo) = fs::read_to_string("/proc/cpuinfo") {
            if cpuinfo.contains("GenuineIntel") {
                cpu_vendor = "Intel".to_string();
                microcode_package = "intel-microcode".to_string();
            } else if cpuinfo.contains("AuthenticAMD") {
                cpu_vendor = "AMD".to_string();
                microcode_package = "amd64-microcode".to_string();
            }
        }

        if let Ok(out) = Command::new("lspci").args(["-k"]).output() {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                let mut cur_gpu: Option<GpuDeviceInfo> = None;
                for raw_line in text.lines() {
                    let is_header = !raw_line.starts_with('\t') && !raw_line.starts_with(' ');
                    if is_header {
                        if let Some(g) = cur_gpu.take() {
                            gpus.push(g);
                        }
                        let low = raw_line.to_lowercase();
                        if low.contains("vga compatible controller")
                            || low.contains("3d controller")
                            || low.contains("display controller")
                        {
                            let model = raw_line
                                .split_once(": ")
                                .map(|(_, d)| d.trim().to_string())
                                .unwrap_or_else(|| raw_line.trim().to_string());
                            let vendor = if low.contains("nvidia") {
                                "NVIDIA"
                            } else if low.contains("amd")
                                || low.contains("ati")
                                || low.contains("radeon")
                            {
                                "AMD"
                            } else if low.contains("intel") {
                                "Intel"
                            } else {
                                "Diğer"
                            };
                            cur_gpu = Some(GpuDeviceInfo {
                                vendor: vendor.to_string(),
                                model,
                                active_driver: if vendor == "NVIDIA" && nvidia_loaded {
                                    "nvidia".to_string()
                                } else {
                                    "bilinmiyor".to_string()
                                },
                                proprietary_available: vendor == "NVIDIA",
                                proprietary_installed: vendor == "NVIDIA" && nvidia_pkg_installed,
                            });
                        } else if low.contains("network controller")
                            || low.contains("wireless")
                            || low.contains("wi-fi")
                        {
                            let desc = raw_line
                                .split_once(": ")
                                .map(|(_, d)| d.trim().to_string())
                                .unwrap_or_else(|| raw_line.trim().to_string());
                            wifi_devices.push(desc);
                        }
                    } else if let Some(ref mut g) = cur_gpu {
                        let trimmed = raw_line.trim();
                        if let Some(drv) = trimmed.strip_prefix("Kernel driver in use:") {
                            g.active_driver = drv.trim().to_string();
                        }
                    }
                }
                if let Some(g) = cur_gpu.take() {
                    gpus.push(g);
                }
            }
        }

        if Path::new("/sys/class/bluetooth").is_dir() {
            if let Ok(mut entries) = fs::read_dir("/sys/class/bluetooth") {
                bluetooth_detected = entries.next().is_some();
            }
        }
        const FAZ_VIDS: &[&str] = &[
            "1926:", "0408:", "0eef:", "14e1:", "2621:", "6615:", "1ff7:", "1870:", "0596:",
            "1bfd:", "222a:", "03eb:", "27c0:", "2a94:", "04f3:",
        ];
        if let Ok(out) = Command::new("lsusb").output() {
            if out.status.success() {
                for line in String::from_utf8_lossy(&out.stdout).lines() {
                    let low = line.to_lowercase();
                    if low.contains("bluetooth") {
                        bluetooth_detected = true;
                    }
                    if FAZ_VIDS.iter().any(|v| low.contains(v))
                        || low.contains("touch")
                        || low.contains("optical")
                        || low.contains("nextwindow")
                        || low.contains("egalax")
                    {
                        touch_devices.push(line.trim().to_string());
                    }
                }
            }
        }

        let mut dmesg_text = String::new();
        if let Ok(out) = Command::new("dmesg").output() {
            if out.status.success() {
                dmesg_text = String::from_utf8_lossy(&out.stdout).to_string();
            }
        }
        if dmesg_text.is_empty() {
            if let Ok(klog) = fs::read_to_string("/var/log/kern.log") {
                let mut tail_start = klog.len().saturating_sub(65536);
                while tail_start < klog.len() && !klog.is_char_boundary(tail_start) {
                    tail_start += 1;
                }
                dmesg_text = klog[tail_start..].to_string();
            }
        }
        for line in dmesg_text.lines() {
            let low = line.to_lowercase();
            if low.contains("firmware: failed to load")
                || low.contains("direct firmware load for")
            {
                let clean = line.trim().chars().take(160).collect::<String>();
                if !missing_firmware.contains(&clean) && missing_firmware.len() < 12 {
                    missing_firmware.push(clean);
                }
            }
        }
    }

    let microcode_installed = if microcode_package.is_empty() {
        true
    } else {
        is_deb_installed(&microcode_package)
    };

    let has_nvidia = gpus.iter().any(|g| g.vendor == "NVIDIA");
    let has_igpu = gpus
        .iter()
        .any(|g| g.vendor == "Intel" || g.vendor == "AMD");
    let is_hybrid_gpu = has_nvidia && has_igpu;

    let mut recommendations: Vec<DriverRecommendation> = Vec::new();
    if let Some(nv) = gpus.iter().find(|g| g.vendor == "NVIDIA") {
        recommendations.push(DriverRecommendation {
            id: "nvidia-driver".to_string(),
            title: "NVIDIA Kapalı Kaynak Ekran Kartı Sürücüsü".to_string(),
            category: "gpu".to_string(),
            description: format!(
                "{} için yüksek 3B/oyun ve yerel yapay zekâ (CUDA) performansı sağlar (etkin sürücü: {}).",
                nv.model, nv.active_driver
            ),
            installed: nv.proprietary_installed,
            recommended: !nv.proprietary_installed,
        });
    }
    if !microcode_package.is_empty() {
        recommendations.push(DriverRecommendation {
            id: microcode_package.clone(),
            title: format!("{} İşlemci Microcode Güncellemesi", cpu_vendor),
            category: "cpu".to_string(),
            description:
                "İşlemci kararlılık ve donanım güvenlik yamalarını çekirdek açılışında uygular."
                    .to_string(),
            installed: microcode_installed,
            recommended: !microcode_installed,
        });
    }
    let wifi_fw_installed = is_deb_installed("firmware-iwlwifi")
        && is_deb_installed("firmware-realtek")
        && is_deb_installed("firmware-misc-nonfree");
    recommendations.push(DriverRecommendation {
        id: "wifi-firmware".to_string(),
        title: "Kablosuz Ağ (Wi-Fi) Firmware Paketi".to_string(),
        category: "network".to_string(),
        description: if missing_firmware.is_empty() {
            "Intel, Realtek, Atheros, Broadcom ve MediaTek kablosuz kartları için resmî firmware dosyalarını doğrular."
                .to_string()
        } else {
            format!(
                "Çekirdek günlüğünde {} adet eksik firmware uyarısı görüldü; resmî non-free-firmware paketlerini kurar.",
                missing_firmware.len()
            )
        },
        installed: wifi_fw_installed && missing_firmware.is_empty(),
        recommended: !wifi_fw_installed || !missing_firmware.is_empty(),
    });
    if bluetooth_detected {
        let bt_ok = is_deb_installed("bluez") && is_deb_installed("firmware-realtek");
        recommendations.push(DriverRecommendation {
            id: "bluetooth-firmware".to_string(),
            title: "Bluetooth Sürücü ve Firmware Desteği".to_string(),
            category: "bluetooth".to_string(),
            description:
                "Bluetooth adaptörleri için eksik ikili firmware dosyalarını ve bluez bileşenlerini tamamlar."
                    .to_string(),
            installed: bt_ok,
            recommended: !bt_ok,
        });
    }
    if !touch_devices.is_empty() {
        let has_vestel_optical = touch_devices.iter().any(|d| {
            let low = d.to_lowercase();
            low.contains("6615:") || low.contains("2621:")
        });
        let eta_installed = is_deb_installed("eta-touchdrv");
        if has_vestel_optical || eta_installed {
            recommendations.push(DriverRecommendation {
                id: "eta-touchdrv".to_string(),
                title: "FATİH / ETAP Optik Dokunmatik Sürücüsü (eta-touchdrv)".to_string(),
                category: "touch".to_string(),
                description:
                    "Faz-1 ve Faz-2 Vestel 2/4 kameralı optik dokunmatik paneller için resmî Pardus ETAP DKMS sürücüsü (OpticalDrv/OtdDrv) ve systemd/udev servisini kurar."
                        .to_string(),
                installed: eta_installed,
                recommended: has_vestel_optical && !eta_installed,
            });
        }
        recommendations.push(DriverRecommendation {
            id: "touch-modules".to_string(),
            title: "FATİH / Etkileşimli Tahta Dokunmatik Modülleri".to_string(),
            category: "touch".to_string(),
            description:
                "hid_multitouch/usbtouchscreen çekirdek modüllerini ve udev dokunmatik kurallarını yeniden yükler."
                    .to_string(),
            installed: true,
            recommended: false,
        });
    }
    let pipewire_ok = is_deb_installed("pipewire")
        && is_deb_installed("pipewire-pulse")
        && is_deb_installed("wireplumber");
    recommendations.push(DriverRecommendation {
        id: "pipewire-audio".to_string(),
        title: "PipeWire + WirePlumber Modern Ses ve Bluetooth Yığını".to_string(),
        category: "audio".to_string(),
        description:
            "Bluetooth kulaklık, mikrofon ve düşük gecikmeli ekran paylaşımı için modern PipeWire ses yığınını kurar."
                .to_string(),
        installed: pipewire_ok,
        recommended: !pipewire_ok,
    });
    let gaming_ok = is_deb_installed("gamemode")
        && is_deb_installed("mesa-vulkan-drivers")
        && is_deb_installed("vulkan-tools");
    recommendations.push(DriverRecommendation {
        id: "gaming-stack".to_string(),
        title: "Tek Tık Oyun ve Vulkan Performans Yığını".to_string(),
        category: "gaming".to_string(),
        description:
            "GameMode, Mesa Vulkan sürücüleri, vulkan-tools ve MangoHud bileşenlerini terminal açmadan kurar."
                .to_string(),
        installed: gaming_ok,
        recommended: false,
    });
    let printer_ok =
        is_deb_installed("cups") && is_deb_installed("printer-driver-gutenprint");
    recommendations.push(DriverRecommendation {
        id: "printer-drivers".to_string(),
        title: "Yazıcı Sürücüleri (CUPS + Gutenprint + HPLIP)".to_string(),
        category: "printer".to_string(),
        description:
            "USB ve ağ yazıcılarının otomatik tanınması için CUPS, Gutenprint ve HP sürücü paketlerini tamamlar."
                .to_string(),
        installed: printer_ok,
        recommended: !printer_ok,
    });

    let gpu_summary = if gpus.is_empty() {
        "GPU algılanmadı".to_string()
    } else {
        gpus.iter()
            .map(|g| format!("{} ({})", g.vendor, g.active_driver))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let pending_recs = recommendations.iter().filter(|r| r.recommended).count();
    let summary = if pending_recs == 0 && missing_firmware.is_empty() {
        format!(
            "Tüm temel donanım ve sürücüler hazır (GPU: {}, CPU: {}).",
            gpu_summary, cpu_vendor
        )
    } else {
        format!(
            "GPU: {} | CPU: {} | Önerilen sürücü: {} | Eksik firmware: {}",
            gpu_summary,
            cpu_vendor,
            pending_recs,
            missing_firmware.len()
        )
    };

    Ok(HardwareReport {
        gpus,
        is_hybrid_gpu,
        prime_mode: read_gpu_prime_mode_sync(),
        cpu_vendor,
        microcode_package,
        microcode_installed,
        missing_firmware,
        wifi_devices,
        bluetooth_detected,
        touch_devices,
        recommendations,
        summary,
    })
}

#[tauri::command]
pub async fn scan_hardware_drivers() -> Result<HardwareReport, String> {
    tauri::async_runtime::spawn_blocking(scan_hardware_drivers_blocking)
        .await
        .map_err(|e| format!("Donanım taraması başarısız: {}", e))?
}

#[tauri::command]
pub async fn check_hardware_drivers() -> Result<HardwareReport, String> {
    scan_hardware_drivers().await
}

#[tauri::command]
pub async fn install_recommended_driver(driver_id: String) -> Result<String, String> {
    let clean = driver_id.trim().to_lowercase();
    if !is_allowed_driver_id(&clean) {
        return Err(format!(
            "Güvenlik İlkesi: '{}' izin verilen sürücü listesinde yer almıyor.",
            clean
        ));
    }
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let helper = Path::new("/usr/local/bin/ayaz-pkg-helper");
            if !helper.exists() {
                return Err(
                    "Sistem yardımcısı (/usr/local/bin/ayaz-pkg-helper) bulunamadı.".to_string(),
                );
            }
            let out = root_command("/usr/local/bin/ayaz-pkg-helper", &["driver-install", &clean])
                .map_err(|e| format!("Sürücü kurulumu başlatılamadı: {}", e))?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                return Err(if err.is_empty() { stdout } else { err });
            }
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            Ok(if stdout.is_empty() {
                format!("Sürücü paketi ({}) kuruldu.", clean)
            } else {
                stdout
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(format!("Simüle edildi: {} kuruldu.", clean))
        }
    })
    .await
    .map_err(|e| format!("Sürücü kurulum görevi hatası: {}", e))?
}

#[derive(Debug, Serialize, Clone)]
pub struct FirmwareStatusInfo {
    pub tool_installed: bool,
    pub updates_available: usize,
    pub summary: String,
    pub details: Vec<String>,
}

#[tauri::command]
pub async fn check_firmware_updates() -> Result<FirmwareStatusInfo, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let has_fwupd = Command::new("which")
                .arg("fwupdmgr")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            if !has_fwupd {
                return Ok(FirmwareStatusInfo {
                    tool_installed: false,
                    updates_available: 0,
                    summary: "Donanım yazılımı aracı (fwupd) kurulu değil; isteğe bağlı olarak Yazılım Merkezi'nden eklenebilir.".to_string(),
                    details: vec![],
                });
            }
            let out = Command::new("fwupdmgr")
                .args(["get-updates", "--no-unreported-check"])
                .output();
            match out {
                Ok(o) => {
                    let text = format!(
                        "{}\n{}",
                        String::from_utf8_lossy(&o.stdout),
                        String::from_utf8_lossy(&o.stderr)
                    );
                    let details: Vec<String> = text
                        .lines()
                        .map(|l| l.trim().to_string())
                        .filter(|l| !l.is_empty())
                        .take(24)
                        .collect();
                    let lower = text.to_lowercase();
                    let no_updates = lower.contains("no updates available")
                        || lower.contains("no upgradable devices")
                        || o.status.code() == Some(2);
                    let updates_available = if no_updates || !o.status.success() {
                        0
                    } else {
                        details
                            .iter()
                            .filter(|l| l.contains("New version:") || l.contains("Update Version:"))
                            .count()
                            .max(1)
                    };
                    let summary = if updates_available > 0 {
                        format!(
                            "{} adet donanım yazılımı (UEFI/BIOS veya çevre birimi) güncellemesi bulundu.",
                            updates_available
                        )
                    } else {
                        "Desteklenen donanım yazılımları güncel.".to_string()
                    };
                    Ok(FirmwareStatusInfo {
                        tool_installed: true,
                        updates_available,
                        summary,
                        details,
                    })
                }
                Err(e) => Ok(FirmwareStatusInfo {
                    tool_installed: true,
                    updates_available: 0,
                    summary: format!("Donanım yazılımı durumu okunamadı: {}", e),
                    details: vec![],
                }),
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(FirmwareStatusInfo {
                tool_installed: false,
                updates_available: 0,
                summary: "Simülasyon modu".to_string(),
                details: vec![],
            })
        }
    })
    .await
    .map_err(|e| format!("Donanım yazılımı denetimi başarısız: {}", e))?
}
