use serde::{Deserialize, Serialize};

#[cfg(target_os = "linux")]
use std::io::{BufRead, BufReader};
#[cfg(target_os = "linux")]
use std::path::Path;
#[cfg(target_os = "linux")]
use std::process::{Command, Stdio};
#[cfg(target_os = "linux")]
use std::time::{Duration, Instant};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct RemovableDriveEntry {
    pub name: String,
    pub label: String,
    pub mountpoint: Option<String>,
    pub size: String,
    pub fstype: String,
    /// Yalnızca harici (USB vb.) aygıtlarda true; dahili disklerde
    /// arayüz "güvenle çıkar" eylemini sunmaz.
    #[serde(default = "default_removable_flag")]
    pub removable: bool,
    #[serde(default)]
    pub transport: String,
    #[serde(default)]
    pub is_rotational: bool,
    /// Modern sürücü simge sınıfı: usb | sdcard | nvme | ssd | hdd | optical | internal
    #[serde(default = "default_drive_kind")]
    pub drive_kind: String,
}

fn default_removable_flag() -> bool {
    true
}

fn default_drive_kind() -> String {
    "internal".to_string()
}

pub(crate) fn classify_drive_kind(
    dev_name: &str,
    tran: &str,
    removable: bool,
    hotplug: bool,
    rotational: bool,
) -> &'static str {
    let name_l = dev_name.trim().to_ascii_lowercase();
    let tran_l = tran.trim().to_ascii_lowercase();
    if name_l.starts_with("sr") {
        return "optical";
    }
    if tran_l == "usb" {
        return "usb";
    }
    if name_l.starts_with("mmcblk") || tran_l == "mmc" {
        return "sdcard";
    }
    if removable || hotplug {
        return "usb";
    }
    if name_l.starts_with("nvme") || tran_l == "nvme" {
        return "nvme";
    }
    if rotational {
        "hdd"
    } else {
        "ssd"
    }
}

pub(crate) fn validate_block_device_leaf(raw: &str) -> Result<String, String> {
    let clean = raw.trim();
    let leaf = clean.strip_prefix("/dev/").unwrap_or(clean);
    if leaf.is_empty()
        || leaf.len() > 64
        || leaf.starts_with('-')
        || leaf.contains('/')
        || leaf.contains("..")
        || !leaf
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err("Geçersiz disk aygıt adı.".to_string());
    }
    Ok(leaf.to_string())
}

fn parse_lsblk_flag(obj: &serde_json::Value, key: &str) -> bool {
    obj.get(key)
        .map(|v| {
            v.as_bool().unwrap_or(false)
                || v.as_u64() == Some(1)
                || v.as_str()
                    .map(|s| s == "1" || s.eq_ignore_ascii_case("true"))
                    .unwrap_or(false)
        })
        .unwrap_or(false)
}

fn extract_mountpoint(item: &serde_json::Value) -> Option<String> {
    if let Some(mp) = item
        .get("mountpoint")
        .and_then(|m| m.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(mp.to_string());
    }
    if let Some(arr) = item.get("mountpoints").and_then(|m| m.as_array()) {
        for v in arr {
            if let Some(mp) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                return Some(mp.to_string());
            }
        }
    }
    None
}

/// `lsblk -J` JSON çıktısından USB, SD kart ve veri bölümlerini güvenli biçimde ayrıştırır.
/// Hem tekil `mountpoint` hem util-linux 2.38+ `mountpoints` dizisini, ayrıca `RM=0` dönen
/// USB-SATA / kart okuyucu köprülerini (`TRAN=usb` veya `mmc`) kapsar.
pub(crate) fn parse_lsblk_drives_json(raw: &str) -> Vec<RemovableDriveEntry> {
    let parsed: serde_json::Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(_) => return vec![],
    };

    let mut drives = Vec::new();
    let Some(blockdevices) = parsed.get("blockdevices").and_then(|v| v.as_array()) else {
        return drives;
    };

    for dev in blockdevices {
        let dev_name = dev.get("name").and_then(|n| n.as_str()).unwrap_or("");
        if dev_name.is_empty()
            || dev_name.starts_with("loop")
            || dev_name.starts_with("zram")
            || dev_name.starts_with("sr")
        {
            continue;
        }
        let parent_rm = parse_lsblk_flag(dev, "rm");
        let parent_hotplug = parse_lsblk_flag(dev, "hotplug");
        let parent_rota = parse_lsblk_flag(dev, "rota");
        let parent_tran = dev
            .get("tran")
            .and_then(|t| t.as_str())
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let is_rm = parent_rm
            || parent_hotplug
            || parent_tran == "usb"
            || parent_tran == "mmc"
            || dev_name.starts_with("mmcblk");

        let mut targets = Vec::new();
        if let Some(children) = dev.get("children").and_then(|c| c.as_array()) {
            if children.is_empty() && is_rm {
                targets.push(dev);
            } else {
                for child in children {
                    targets.push(child);
                }
            }
        } else if is_rm {
            targets.push(dev);
        }

        for item in targets {
            let name = item.get("name").and_then(|n| n.as_str()).unwrap_or("");
            if name.is_empty() {
                continue;
            }
            let size = item
                .get("size")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            let label = item
                .get("label")
                .and_then(|l| l.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let fstype = item
                .get("fstype")
                .and_then(|f| f.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let mountpoint = extract_mountpoint(item);
            let item_tran = item
                .get("tran")
                .and_then(|t| t.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.trim().to_ascii_lowercase())
                .unwrap_or_else(|| parent_tran.clone());
            let item_rota = if item.get("rota").is_some() {
                parse_lsblk_flag(item, "rota")
            } else {
                parent_rota
            };
            let item_rm = is_rm
                || parse_lsblk_flag(item, "rm")
                || parse_lsblk_flag(item, "hotplug")
                || item_tran == "usb"
                || item_tran == "mmc";
            let drive_kind = classify_drive_kind(
                dev_name,
                &item_tran,
                item_rm,
                parent_hotplug,
                item_rota,
            )
            .to_string();

            let is_system_boot_mount = mountpoint
                .as_deref()
                .map(|p| p == "/" || p.starts_with("/boot") || p == "[SWAP]")
                .unwrap_or(false);
            let is_meta_fs = matches!(
                fstype.as_str(),
                "swap" | "linux-swap" | "LVM2_member" | "crypto_LUKS" | "squashfs"
            );
            let is_real_data_fs = !fstype.is_empty() && !is_meta_fs;
            let is_win_or_data_fs = matches!(
                fstype.as_str(),
                "ntfs" | "ntfs3" | "exfat" | "vfat" | "ext4" | "ext3" | "ext2" | "btrfs" | "xfs"
            );

            if !is_system_boot_mount
                && !is_meta_fs
                && (item_rm
                    || (is_real_data_fs && mountpoint.is_some())
                    || (is_win_or_data_fs && !label.is_empty())
                    || matches!(fstype.as_str(), "ntfs" | "ntfs3" | "exfat"))
            {
                drives.push(RemovableDriveEntry {
                    name: name.to_string(),
                    label: if label.is_empty() {
                        name.to_string()
                    } else {
                        label
                    },
                    mountpoint,
                    size,
                    fstype,
                    removable: item_rm,
                    transport: item_tran,
                    is_rotational: item_rota,
                    drive_kind,
                });
            }
        }
    }
    drives
}

#[cfg(target_os = "linux")]
pub(crate) fn query_removable_drives_sync() -> Vec<RemovableDriveEntry> {
    let out = Command::new("lsblk")
        .args([
            "-J",
            "-o",
            "NAME,SIZE,LABEL,MOUNTPOINT,MOUNTPOINTS,RM,TYPE,FSTYPE,TRAN,ROTA,HOTPLUG",
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .or_else(|| {
            Command::new("lsblk")
                .args([
                    "-J",
                    "-o",
                    "NAME,SIZE,LABEL,MOUNTPOINT,RM,TYPE,FSTYPE,TRAN,ROTA,HOTPLUG",
                ])
                .output()
                .ok()
                .filter(|o| o.status.success())
        });

    let Some(out) = out else {
        return vec![];
    };
    let raw = String::from_utf8_lossy(&out.stdout);
    parse_lsblk_drives_json(&raw)
}

#[tauri::command]
pub async fn get_removable_drives() -> Result<Vec<RemovableDriveEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            Ok(query_removable_drives_sync())
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(vec![])
        }
    })
    .await
    .map_err(|e| format!("Çıkarılabilir sürücüler okunamadı: {}", e))?
}

#[tauri::command]
pub fn mount_drive(device: String) -> Result<String, String> {
    let leaf = validate_block_device_leaf(&device)?;
    #[cfg(target_os = "linux")]
    {
        let dev_arg = format!("/dev/{}", leaf);
        if !Path::new(&dev_arg).exists() {
            return Err(format!("Disk aygıtı bulunamadı: {}", dev_arg));
        }
        if let Ok(cur_mp) = Command::new("lsblk")
            .args(["-no", "MOUNTPOINT", &dev_arg])
            .output()
        {
            let mp = String::from_utf8_lossy(&cur_mp.stdout).trim().to_string();
            if !mp.is_empty() {
                return Ok(mp);
            }
        }
        let out = Command::new("udisksctl")
            .args(["mount", "-b", &dev_arg, "--no-user-interaction"])
            .output()
            .map_err(|e| format!("Disk bağlama aracı (udisksctl) çalıştırılamadı: {}", e))?;
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            if let Some(idx) = stdout.find(" at ") {
                let mp = stdout[idx + 4..].trim().trim_end_matches('.').to_string();
                if !mp.is_empty() {
                    return Ok(mp);
                }
            }
            if let Ok(cur_mp) = Command::new("lsblk")
                .args(["-no", "MOUNTPOINT", &dev_arg])
                .output()
            {
                let mp = String::from_utf8_lossy(&cur_mp.stdout).trim().to_string();
                if !mp.is_empty() {
                    return Ok(mp);
                }
            }
            return Err("Disk bağlandı ancak bağlama noktası okunamadı.".to_string());
        }
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            "Disk bağlanamadı.".to_string()
        } else {
            err
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = leaf;
        Ok("/media/ankora/VeriDiski".to_string())
    }
}

#[tauri::command]
pub fn unmount_drive(device: String) -> Result<String, String> {
    let leaf = validate_block_device_leaf(&device)?;
    #[cfg(target_os = "linux")]
    {
        let dev_arg = format!("/dev/{}", leaf);
        if !Path::new(&dev_arg).exists() {
            return Err(format!("Disk aygıtı bulunamadı: {}", dev_arg));
        }
        let out = Command::new("udisksctl")
            .args(["unmount", "-b", &dev_arg, "--no-user-interaction"])
            .output();
        match out {
            Ok(o) if o.status.success() => Ok("Sürücü güvenle çıkarıldı".to_string()),
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                Err(if err.is_empty() {
                    "Sürücü çıkarılamadı (açık dosya veya yetki engeli).".to_string()
                } else {
                    err
                })
            }
            Err(e) => Err(format!("Disk çıkarma aracı çalıştırılamadı: {}", e)),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = leaf;
        Ok("Simüle edildi".to_string())
    }
}

/// Olay güdümlü USB / blok aygıt izleyicisi (`udevadm monitor --udev --subsystem-match=block`).
/// USB takıldığı veya çıkarıldığı anda Dosya Yöneticisine `drives-changed` olayını iletir.
#[cfg(target_os = "linux")]
pub(crate) fn spawn_usb_drive_watcher(app: tauri::AppHandle) {
    use tauri::Emitter;
    std::thread::spawn(move || {
        let mut child = match Command::new("udevadm")
            .args(["monitor", "--udev", "--subsystem-match=block"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(_) => return,
        };
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return;
        };
        let reader = BufReader::new(stdout);
        let mut last_emit = Instant::now() - Duration::from_secs(5);
        for line in reader.lines().map_while(Result::ok) {
            if !(line.starts_with("UDEV")
                && (line.contains(" add ")
                    || line.contains(" remove ")
                    || line.contains(" change ")))
            {
                continue;
            }
            if last_emit.elapsed() < Duration::from_millis(450) {
                continue;
            }
            last_emit = Instant::now();
            std::thread::sleep(Duration::from_millis(250));
            let drives = query_removable_drives_sync();
            let _ = app.emit("drives-changed", drives);
        }
        let _ = child.wait();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_lsblk_usb_sata_and_mountpoints_array() {
        let json = r#"{
          "blockdevices": [
            {
              "name": "nvme0n1", "rm": false, "hotplug": false, "rota": false, "tran": "nvme",
              "children": [
                {"name": "nvme0n1p1", "size": "300M", "label": "EFI", "mountpoint": "/boot/efi", "fstype": "vfat"},
                {"name": "nvme0n1p2", "size": "238G", "label": "Ankora", "mountpoint": "/", "fstype": "btrfs"}
              ]
            },
            {
              "name": "sdb", "rm": false, "hotplug": false, "rota": false, "tran": "usb",
              "children": [
                {"name": "sdb1", "size": "64G", "label": "", "mountpoint": null, "mountpoints": ["/media/ankora/USB64"], "fstype": "exfat"}
              ]
            },
            {
              "name": "sdc", "rm": true, "hotplug": true, "rota": false, "tran": "usb",
              "size": "16G", "label": "ANKORA_LIVE", "mountpoint": null, "fstype": "vfat"
            }
          ]
        }"#;

        let drives = parse_lsblk_drives_json(json);
        assert_eq!(drives.len(), 2);
        assert_eq!(drives[0].name, "sdb1");
        assert_eq!(drives[0].mountpoint.as_deref(), Some("/media/ankora/USB64"));
        assert!(drives[0].removable);
        assert_eq!(drives[0].drive_kind, "usb");
        assert_eq!(drives[1].name, "sdc");
        assert_eq!(drives[1].label, "ANKORA_LIVE");
        assert_eq!(drives[1].mountpoint, None);
    }

    #[test]
    fn test_validate_block_device_leaf_security() {
        assert_eq!(validate_block_device_leaf("/dev/sdb1").unwrap(), "sdb1");
        assert_eq!(validate_block_device_leaf("nvme0n1p3").unwrap(), "nvme0n1p3");
        assert!(validate_block_device_leaf("../etc/passwd").is_err());
        assert!(validate_block_device_leaf("--force").is_err());
        assert!(validate_block_device_leaf("/dev/sdb1;rm -rf /").is_err());
        assert!(validate_block_device_leaf("").is_err());
    }
}
