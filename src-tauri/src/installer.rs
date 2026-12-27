use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;
use tauri::Emitter;
use crate::common::*;

#[cfg(target_os = "linux")]
fn resolve_parent_disk(dev_path: &str) -> String {
    let mut cur = dev_path.trim().to_string();
    for _ in 0..4 {
        if let Ok(out) = Command::new("lsblk")
            .args(["-ndo", "PKNAME", &cur])
            .output()
        {
            let pk = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if pk.is_empty() {
                break;
            }
            cur = if pk.starts_with("/dev/") {
                pk
            } else {
                format!("/dev/{}", pk)
            };
        } else {
            break;
        }
    }
    let raw = cur.trim_start_matches("/dev/");
    if (raw.starts_with("nvme") || raw.starts_with("mmcblk")) && raw.contains('p') {
        if let Some((head, tail)) = raw.rsplit_once('p') {
            if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
                return head.to_string();
            }
        }
        return raw.to_string();
    }
    if raw.starts_with("loop") || raw.starts_with("zram") || raw.starts_with("sr") {
        return raw.to_string();
    }
    raw.trim_end_matches(|c: char| c.is_ascii_digit())
        .to_string()
}

fn live_boot_disks() -> Vec<String> {
    let mut boot_disks = Vec::new();
    let live_mounts = [
        "/run/live/medium",
        "/lib/live/mount/medium",
        "/cdrom",
        "/",
    ];
    if let Ok(mounts) = fs::read_to_string("/proc/mounts") {
        for line in mounts.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 && live_mounts.contains(&parts[1]) && parts[0].starts_with("/dev/")
            {
                #[cfg(target_os = "linux")]
                let base = resolve_parent_disk(parts[0]);
                #[cfg(not(target_os = "linux"))]
                let base = {
                    let raw = parts[0].trim_start_matches("/dev/");
                    raw.trim_end_matches(|c: char| c.is_ascii_digit())
                        .to_string()
                };
                if !base.is_empty() && !boot_disks.contains(&base) {
                    boot_disks.push(base);
                }
            }
        }
    }
    boot_disks
}

#[tauri::command]
pub async fn get_storage_devices() -> Result<Vec<StorageDisk>, String> {
    // lsblk cihaz ağacını diske sorar; bloklayıcı çağrı havuza alınır.
    tauri::async_runtime::spawn_blocking(get_storage_devices_blocking)
        .await
        .map_err(|e| format!("Depolama listesi alınamadı: {}", e))?
}

fn get_storage_devices_blocking() -> Result<Vec<StorageDisk>, String> {
    #[cfg(target_os = "linux")]
    {
        let boot_disks = live_boot_disks();
        let output = Command::new("lsblk")
            .args(["-d", "-b", "-J", "-o", "NAME,SIZE,MODEL,RM,TYPE"])
            .output()
            .map_err(|e| format!("Depolama aygıtları taranamadı (lsblk): {}", e))?;
        if !output.status.success() {
            return Err(format!(
                "lsblk başarısız oldu: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        let json_data: serde_json::Value = serde_json::from_str(&stdout)
            .map_err(|e| format!("Depolama listesi çözümlenemedi: {}", e))?;
        let mut disks = Vec::new();
        if let Some(devices) = json_data["blockdevices"].as_array() {
            for dev in devices {
                let dtype = dev["type"].as_str().unwrap_or("");
                if dtype != "disk" {
                    continue;
                }
                let name = dev["name"].as_str().unwrap_or("").to_string();
                if name.is_empty()
                    || name.starts_with("loop")
                    || name.starts_with("zram")
                    || name.starts_with("sr")
                    || name.starts_with("fd")
                    || name.starts_with("ram")
                    || boot_disks.contains(&name)
                {
                    continue;
                }
                let size_bytes = dev["size"]
                    .as_u64()
                    .or_else(|| dev["size"].as_str().and_then(|s| s.parse().ok()))
                    .unwrap_or(0);
                if size_bytes == 0 {
                    continue;
                }
                let model = dev["model"]
                    .as_str()
                    .unwrap_or("Sabit Disk")
                    .trim()
                    .to_string();
                let model = if model.is_empty() {
                    "Sabit Disk".to_string()
                } else {
                    model
                };
                let is_removable = dev["rm"]
                    .as_bool()
                    .or_else(|| dev["rm"].as_str().map(|s| s == "1"))
                    .or_else(|| dev["rm"].as_u64().map(|v| v == 1))
                    .unwrap_or(false);
                let size_gb = (size_bytes as f64) / (1024.0 * 1024.0 * 1024.0);
                disks.push(StorageDisk {
                    path: format!("/dev/{}", name),
                    name,
                    size_gb: (size_gb * 10.0).round() / 10.0,
                    model,
                    is_removable,
                });
            }
        }
        return Ok(disks);
    }

    #[cfg(not(target_os = "linux"))]
    Ok(vec![
        StorageDisk {
            name: "sda".to_string(),
            path: "/dev/sda".to_string(),
            size_gb: 256.0,
            model: "Dahili SATA SSD".to_string(),
            is_removable: false,
        },
        StorageDisk {
            name: "nvme0n1".to_string(),
            path: "/dev/nvme0n1".to_string(),
            size_gb: 512.0,
            model: "NVMe M.2 SSD".to_string(),
            is_removable: false,
        },
    ])
}

#[cfg(target_os = "linux")]
fn emit_install_progress(app: &tauri::AppHandle, percent: u8, message: &str, level: &str) {
    let _ = app.emit(
        "install-progress",
        serde_json::json!({
            "percent": percent,
            "message": message,
            "level": level
        }),
    );
}

#[tauri::command]
pub async fn execute_system_installation(
    app: tauri::AppHandle,
    payload: InstallPayload,
) -> Result<String, String> {
    // Bölümleme/kurulum dakikalarca sürer; tamamı bloklayıcı iş parçacığında.
    tauri::async_runtime::spawn_blocking(move || execute_system_installation_blocking(app, payload))
        .await
        .map_err(|e| format!("Kurulum görevi yürütülemedi: {}", e))?
}

fn execute_system_installation_blocking(
    app: tauri::AppHandle,
    payload: InstallPayload,
) -> Result<String, String> {
    let target = payload.target_disk.trim();
    if !is_valid_disk_target(target) {
        return Err("Geçersiz hedef disk seçimi (Örn: /dev/sda, /dev/nvme0n1 veya /dev/mmcblk0; bölümler seçilemez).".to_string());
    }

    #[cfg(target_os = "linux")]
    {
        let target_base = target.trim_start_matches("/dev/").to_string();
        if live_boot_disks().contains(&target_base) {
            return Err(
                "Canlı oturumun çalıştığı önyükleme medyası hedef disk olarak seçilemez."
                    .to_string(),
            );
        }
        if !Path::new(target).exists() {
            return Err(format!("Hedef disk aygıtı bulunamadı: {}", target));
        }
    }

    let username = payload.username.trim();
    if !is_valid_username(username) {
        return Err("Geçersiz kullanıcı adı. Yalnızca küçük harfler, rakamlar ve alt çizgi/tire kullanılabilir (en fazla 32 karakter).".to_string());
    }

    let hostname = payload.hostname.trim();
    if !is_valid_hostname(hostname) {
        return Err(
            "Geçersiz makine adı (hostname). RFC 1123 standartlarına uygun olmalıdır.".to_string(),
        );
    }

    let password = payload.password.trim();
    if password.is_empty()
        || password.contains('\0')
        || password.contains('\n')
        || password.contains('\r')
    {
        return Err("Geçersiz parola karakterleri tespit edildi.".to_string());
    }

    #[cfg(target_os = "linux")]
    {
        let cleanup_mounts = || {
            let _ = root_command("umount", &["-lf", "/target/sys/firmware/efi/efivars"]);
            let _ = root_command("umount", &["-lf", "/target/dev/pts"]);
            let _ = root_command("umount", &["-lf", "/target/dev"]);
            let _ = root_command("umount", &["-lf", "/target/proc"]);
            let _ = root_command("umount", &["-lf", "/target/sys"]);
            let _ = root_command("umount", &["-lf", "/target/run"]);
            let _ = root_command("umount", &["-lf", "/target/boot/efi"]);
            let _ = root_command("umount", &["-lf", "/target"]);
        };

        let run_step = |prog: &str, args: &[&str]| -> Result<(), String> {
            let res = root_command(prog, args)
                .map_err(|e| format!("'{}' süreci başlatılamadı: {}", prog, e))?;
            if !res.status.success() {
                let err = String::from_utf8_lossy(&res.stderr);
                let out = String::from_utf8_lossy(&res.stdout);
                cleanup_mounts();
                return Err(format!(
                    "'{}' işlemi başarısız oldu (Çıkış Kodu {}): {} {}",
                    prog,
                    res.status.code().unwrap_or(-1),
                    err.trim(),
                    out.trim()
                ));
            }
            Ok(())
        };

        let chroot_cmd = |args: &[&str]| -> std::io::Result<std::process::Output> {
            let mut full = Vec::with_capacity(args.len() + 4);
            full.push("/target");
            full.push("/usr/bin/env");
            full.push("PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin");
            full.push("DEBIAN_FRONTEND=noninteractive");
            full.extend_from_slice(args);
            root_command("chroot", &full)
        };

        // 0. Ön Denetim: root yetkisi doğrulaması
        emit_install_progress(
            &app,
            5,
            &format!("[1/6] Root yetkileri ve hedef disk ({}) doğrulanıyor...", target),
            "muted",
        );
        let id_check = root_command("id", &["-u"])
            .map_err(|e| format!("Root yetkisi kontrol edilemedi: {}", e))?;
        let uid_str = String::from_utf8_lossy(&id_check.stdout).trim().to_string();
        if !id_check.status.success() || uid_str != "0" {
            return Err("Kurulum başlatılamadı: Yönetici (root/sudo) yetkisi alınamadı.".to_string());
        }

        // Eski bağlamaları ve hedef disk üzerindeki açık takas/bölüm kilitlerini temizle
        cleanup_mounts();
        if let Ok(ls_out) = Command::new("lsblk")
            .args(["-ln", "-o", "PATH,TYPE", target])
            .output()
        {
            let text = String::from_utf8_lossy(&ls_out.stdout);
            let mut has_lvm_crypt = false;
            let mut paths = Vec::new();
            for line in text.lines() {
                let mut cols = line.split_whitespace();
                if let (Some(p), Some(tp)) = (cols.next(), cols.next()) {
                    if tp == "lvm" || tp == "crypt" {
                        has_lvm_crypt = true;
                    }
                    paths.push(p.to_string());
                }
            }
            for p in paths.iter().rev() {
                let _ = root_command("swapoff", &[p]);
                let _ = root_command("umount", &["-lf", p]);
            }
            if has_lvm_crypt {
                let _ = root_command("vgchange", &["-an"]);
                let _ = root_command("dmsetup", &["remove_all"]);
            }
        }

        // 1. Bölümleme: Hibrit BIOS + UEFI Uyumlu GPT Bölümleme
        emit_install_progress(
            &app,
            12,
            &format!("[2/6] {} diski temizleniyor ve GPT bölümleri oluşturuluyor...", target),
            "muted",
        );
        let _ = root_command("wipefs", &["-a", "-f", target]);
        let _ = root_command("sgdisk", &["--zap-all", target]);
        let dd_arg = format!("of={}", target);
        let _ = root_command(
            "dd",
            &["if=/dev/zero", &dd_arg, "bs=1M", "count=2", "conv=notrunc"],
        );
        run_step("parted", &["-s", target, "mklabel", "gpt"])?;
        run_step(
            "parted",
            &["-s", target, "mkpart", "bios_boot", "1MiB", "3MiB"],
        )?;
        let _ = root_command("parted", &["-s", target, "set", "1", "bios_grub", "on"]);
        run_step(
            "parted",
            &["-s", target, "mkpart", "ESP", "fat32", "3MiB", "515MiB"],
        )?;
        run_step("parted", &["-s", target, "set", "2", "esp", "on"])?;
        run_step(
            "parted",
            &["-s", target, "mkpart", "primary", "ext4", "515MiB", "100%"],
        )?;

        let _ = root_command("partprobe", &[target]);
        let _ = root_command("udevadm", &["settle", "--timeout=15"]);

        let (_bios_part, efi_part, root_part) =
            if target.chars().last().map_or(false, |c| c.is_ascii_digit()) {
                (
                    format!("{}p1", target),
                    format!("{}p2", target),
                    format!("{}p3", target),
                )
            } else {
                (
                    format!("{}1", target),
                    format!("{}2", target),
                    format!("{}3", target),
                )
            };

        let mut parts_ready = false;
        for attempt in 0..40 {
            if Path::new(&efi_part).exists() && Path::new(&root_part).exists() {
                parts_ready = true;
                break;
            }
            if attempt > 0 && attempt % 10 == 0 {
                let _ = root_command("partprobe", &[target]);
                let _ = root_command("udevadm", &["settle", "--timeout=5"]);
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        if !parts_ready {
            cleanup_mounts();
            return Err(format!(
                "Disk bölümleri ({} ve {}) çekirdek tarafından tanınamadı. Lütfen diskin başka bir işlem tarafından kullanılmadığından emin olun.",
                efi_part, root_part
            ));
        }

        // 2. Dosya Sistemleri
        emit_install_progress(
            &app,
            22,
            &format!("[2/6] Dosya sistemleri biçimlendiriliyor ({}, {})...", efi_part, root_part),
            "muted",
        );
        run_step("mkfs.vfat", &["-F", "32", "-n", "ANKORA_EFI", &efi_part])?;
        run_step("mkfs.ext4", &["-F", "-L", "ANKORA_ROOT", &root_part])?;

        // 3. Bağlama Noktaları (Mounts)
        run_step("mkdir", &["-p", "/target"])?;
        run_step("mount", &[&root_part, "/target"])?;
        run_step("mkdir", &["-p", "/target/boot/efi"])?;
        run_step("mount", &[&efi_part, "/target/boot/efi"])?;

        // 4. Kök Dosya Sistemini Kopyalama (Önce doğrulanmış unsquashfs, yoksa rsync)
        emit_install_progress(
            &app,
            32,
            "[3/6] Canlı sistem dosyaları hedef diske açılıyor (bu işlem birkaç dakika sürebilir)...",
            "muted",
        );
        let sq_paths = [
            "/run/live/medium/live/filesystem.squashfs",
            "/lib/live/mount/medium/live/filesystem.squashfs",
            "/run/live/rootfs/filesystem.squashfs",
        ];
        let found_sq = sq_paths.iter().find(|p| Path::new(p).is_file());
        let has_unsquashfs = Path::new("/usr/bin/unsquashfs").is_file()
            || Path::new("/bin/unsquashfs").is_file()
            || Command::new("which")
                .arg("unsquashfs")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);

        let mut squash_ok = false;
        if let Some(sq) = found_sq {
            if has_unsquashfs {
                if let Ok(res) = root_command("unsquashfs", &["-f", "-no-progress", "-d", "/target", sq]) {
                    if res.status.success() {
                        squash_ok = true;
                    } else {
                        let err = String::from_utf8_lossy(&res.stderr);
                        emit_install_progress(
                            &app,
                            35,
                            &format!("[UYARI] unsquashfs hata verdi ({}), rsync yedeğine geçiliyor...", err.trim()),
                            "muted",
                        );
                    }
                }
            } else {
                emit_install_progress(
                    &app,
                    35,
                    "[BİLGİ] unsquashfs bulunamadı, rsync tam sistem kopyalaması kullanılıyor...",
                    "muted",
                );
            }
        }

        if !squash_ok {
            run_step(
                "rsync",
                &[
                    "-aAX",
                    "/",
                    "/target/",
                    "--exclude=/proc/*",
                    "--exclude=/sys/*",
                    "--exclude=/dev/*",
                    "--exclude=/tmp/*",
                    "--exclude=/run/*",
                    "--exclude=/mnt/*",
                    "--exclude=/media/*",
                    "--exclude=/target/*",
                    "--exclude=/home/*",
                    "--exclude=/lib/live/mount/*",
                    "--exclude=/var/log/*",
                    "--exclude=/lost+found",
                ],
            )?;
        }

        // Bütünlük Kapısı: hedef kökte /etc ve /usr/bin yoksa devam etme
        if !Path::new("/target/etc").is_dir() || !Path::new("/target/usr/bin").is_dir() {
            cleanup_mounts();
            return Err("Kök dosya sistemi kopyalama başarısız oldu (/target/etc veya /target/usr/bin eksik).".to_string());
        }

        let _ = root_command(
            "mkdir",
            &[
                "-p",
                "/target/proc",
                "/target/sys",
                "/target/dev",
                "/target/dev/pts",
                "/target/run",
                "/target/tmp",
                "/target/mnt",
                "/target/media",
                "/target/var/log",
                "/target/var/tmp",
            ],
        );
        let _ = root_command("chmod", &["1777", "/target/tmp", "/target/var/tmp"]);

        if Path::new("/usr/share/ayaz/vendor-debs/eta-touchdrv.deb").is_file() {
            let _ = root_command("mkdir", &["-p", "/target/usr/share/ayaz/vendor-debs"]);
            let _ = root_command(
                "cp",
                &[
                    "/usr/share/ayaz/vendor-debs/eta-touchdrv.deb",
                    "/target/usr/share/ayaz/vendor-debs/eta-touchdrv.deb",
                ],
            );
        }

        // 5. /etc/fstab Yapılandırması (Root blkid -p UUID eşlemesi)
        emit_install_progress(&app, 62, "[4/6] /etc/fstab ve ağ kimliği yapılandırılıyor...", "muted");
        let root_uuid = root_command("blkid", &["-p", "-s", "UUID", "-o", "value", &root_part])
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        let efi_uuid = root_command("blkid", &["-p", "-s", "UUID", "-o", "value", &efi_part])
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();

        let root_dev = if !root_uuid.is_empty() {
            format!("UUID={}", root_uuid)
        } else {
            root_part.clone()
        };
        let efi_dev = if !efi_uuid.is_empty() {
            format!("UUID={}", efi_uuid)
        } else {
            efi_part.clone()
        };

        let fstab_content = format!(
            "# /etc/fstab generated by Ankora Linux Installer\n{} / ext4 errors=remount-ro 0 1\n{} /boot/efi vfat umask=0077 0 1\ntmpfs /tmp tmpfs defaults,noatime,mode=1777 0 0\n",
            root_dev, efi_dev
        );
        if let Err(e) = root_write("/target/etc/fstab", &fstab_content) {
            cleanup_mounts();
            return Err(format!("/etc/fstab dosyası yazılamadı: {}", e));
        }

        // 6. Hostname ve Hosts
        if let Err(e) = root_write("/target/etc/hostname", &format!("{}\n", hostname)) {
            cleanup_mounts();
            return Err(format!("Hostname dosyası yazılamadı: {}", e));
        }
        let hosts_content = format!(
            "127.0.0.1\tlocalhost\n127.0.1.1\t{}\n\n::1\tlocalhost ip6-localhost ip6-loopback\nff02::1\tip6-allnodes\nff02::2\tip6-allrouters\n",
            hostname
        );
        if let Err(e) = root_write("/target/etc/hosts", &hosts_content) {
            cleanup_mounts();
            return Err(format!("/etc/hosts dosyası yazılamadı: {}", e));
        }

        // 7. Chroot için Gerekli Bind Mount'lar
        let bind_mounts = ["/dev", "/dev/pts", "/proc", "/sys", "/run"];
        for bm in &bind_mounts {
            let target_bm = format!("/target{}", bm);
            let _ = root_command("mkdir", &["-p", &target_bm]);
            run_step("mount", &["--bind", bm, &target_bm])?;
        }
        if Path::new("/sys/firmware/efi/efivars").is_dir() {
            let _ = root_command("mkdir", &["-p", "/target/sys/firmware/efi/efivars"]);
            let _ = root_command(
                "mount",
                &[
                    "--bind",
                    "/sys/firmware/efi/efivars",
                    "/target/sys/firmware/efi/efivars",
                ],
            );
        }

        // 8. Kullanıcı Oluşturma: ankora zaten varsa ezmeden ev dizinini yapılandır
        emit_install_progress(
            &app,
            72,
            &format!("[5/6] Kullanıcı hesabı ({}) ve bölge ayarları yapılandırılıyor...", username),
            "muted",
        );
        if username == "ankora" {
            let _ = root_command("mkdir", &["-p", "/target/home/ankora"]);
            let _ = root_command(
                "sh",
                &[
                    "-c",
                    "cp -rT /target/etc/skel /target/home/ankora 2>/dev/null || true",
                ],
            );
            let _ = chroot_cmd(&["chown", "-R", "ankora:ankora", "/home/ankora"]);
            let _ = chroot_cmd(&[
                "usermod",
                "-aG",
                "sudo,audio,video,plugdev,netdev,lp,scanner",
                "ankora",
            ]);
            let _ = chroot_cmd(&["usermod", "-U", "ankora"]);
        } else {
            let exists_res = chroot_cmd(&["id", username]);
            let already_exists = exists_res.map(|o| o.status.success()).unwrap_or(false);
            if !already_exists {
                let useradd_res = chroot_cmd(&[
                    "useradd",
                    "-m",
                    "-s",
                    "/bin/bash",
                    "-G",
                    "sudo,audio,video,plugdev,netdev,lp,scanner",
                    username,
                ])
                .map_err(|e| format!("useradd başlatılamadı: {}", e))?;
                if !useradd_res.status.success() {
                    let err = String::from_utf8_lossy(&useradd_res.stderr);
                    cleanup_mounts();
                    return Err(format!("Kullanıcı oluşturulamadı ({}): {}", username, err.trim()));
                }
            }
        }
        let clean_fullname: String = payload
            .fullname
            .trim()
            .chars()
            .filter(|c| !matches!(c, ':' | '\n' | '\r' | '\0'))
            .take(64)
            .collect();
        if !clean_fullname.is_empty() {
            let _ = chroot_cmd(&["usermod", "-c", &clean_fullname, username]);
        }

        // 9. Parola Belirleme: Parola doğrudan STDIN borusundan beslenir
        let mut chpasswd_cmd = if sudo_available() {
            let mut c = Command::new("sudo");
            c.args([
                "-n",
                "chroot",
                "/target",
                "/usr/bin/env",
                "PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
                "chpasswd",
            ]);
            c
        } else {
            let mut c = Command::new("chroot");
            c.args([
                "/target",
                "/usr/bin/env",
                "PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
                "chpasswd",
            ]);
            c
        };
        let mut chpasswd_child = chpasswd_cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                cleanup_mounts();
                format!("chpasswd süreci başlatılamadı: {}", e)
            })?;

        if let Some(mut stdin) = chpasswd_child.stdin.take() {
            let pair = format!("{}:{}\n", username, password);
            if let Err(e) = stdin.write_all(pair.as_bytes()) {
                cleanup_mounts();
                return Err(format!("Parola stdin'e aktarılamadı: {}", e));
            }
            drop(stdin);
        }
        let chpasswd_res = chpasswd_child.wait_with_output().map_err(|e| {
            cleanup_mounts();
            e.to_string()
        })?;
        if !chpasswd_res.status.success() {
            cleanup_mounts();
            return Err(format!(
                "Kullanıcı parolası güncellenemedi: {}",
                String::from_utf8_lossy(&chpasswd_res.stderr).trim()
            ));
        }

        // 10. Canlı oturumun izleri kurulu sisteme taşınmaz
        let inittab_path = "/target/etc/inittab";
        let mut inittab_yazildi = false;
        if let Ok(icerik) = fs::read_to_string(inittab_path) {
            let yeni_satir = if payload.autologin {
                format!(
                    "1:2345:respawn:/sbin/getty --autologin {} 38400 tty1 linux",
                    username
                )
            } else {
                "1:2345:respawn:/sbin/getty 38400 tty1 linux".to_string()
            };
            let mut yeni = String::new();
            for satir in icerik.lines() {
                if satir.contains("getty") && satir.contains("tty1") {
                    yeni.push_str(&yeni_satir);
                    inittab_yazildi = true;
                } else {
                    yeni.push_str(satir);
                }
                yeni.push('\n');
            }
            if inittab_yazildi {
                let _ = root_write(inittab_path, &yeni);
            } else {
                let mut ek = icerik;
                ek.push('\n');
                ek.push_str(&yeni_satir);
                ek.push('\n');
                let _ = root_write(inittab_path, &ek);
            }
        }

        if username == "ankora" {
            let _ = root_write("/target/etc/sudoers.d/ankora", "ankora ALL=(ALL:ALL) ALL\n");
            let _ = root_command("chmod", &["0440", "/target/etc/sudoers.d/ankora"]);
        } else {
            let _ = root_command("rm", &["-f", "/target/etc/sudoers.d/ankora"]);
            let _ = chroot_cmd(&["usermod", "-aG", "sudo", username]);
            let _ = chroot_cmd(&["gpasswd", "-d", "ankora", "sudo"]);
            let _ = chroot_cmd(&["sed", "-i", "/^ankora /d", "/etc/sudoers.d/ankora-updater"]);
            let upd_entry = format!(
                "{0} ALL=(root) NOPASSWD: /usr/local/bin/ayaz-update-helper --fetch-and-install https\\://github.com/Ankora-Linux/Ankora/releases/download/*, \
                 /usr/local/bin/ayaz-update-helper --fetch-and-install https\\://github.com/Ankora-linux/Ankora/releases/download/*, \
                 /usr/local/bin/ayaz-update-helper --fetch-and-install https\\://ankora-linux.github.io/updates/*, \
                 /usr/local/bin/ayaz-update-helper --check-and-apply, \
                 /usr/local/bin/ayaz-pkg-helper apt-update, \
                 /usr/local/bin/ayaz-pkg-helper apt-list-upgradable, \
                 /usr/local/bin/ayaz-pkg-helper apt-upgrade, \
                 /usr/local/bin/ayaz-pkg-helper apt-full-upgrade, \
                 /usr/local/bin/ayaz-pkg-helper mebcert, \
                 /usr/local/bin/ayaz-pkg-helper mebcert-remove, \
                 /usr/local/bin/ayaz-pkg-helper set-timezone *, \
                 /usr/local/bin/ayaz-pkg-helper set-keyboard tr, \
                 /usr/local/bin/ayaz-pkg-helper set-keyboard tr_f, \
                 /usr/local/bin/ayaz-pkg-helper set-keyboard us, \
                 /usr/local/bin/ayaz-pkg-helper set-keyboard de, \
                 /usr/local/bin/ayaz-pkg-helper set-keyboard fr, \
                 /usr/local/bin/ayaz-pkg-helper set-keyboard gb, \
                 /usr/local/bin/ayaz-pkg-helper set-language tr_TR.UTF-8, \
                 /usr/local/bin/ayaz-pkg-helper set-language en_US.UTF-8, \
                 /usr/local/bin/ayaz-pkg-helper set-brightness *, \
                 /usr/local/bin/ayaz-pkg-helper set-power-profile performance, \
                 /usr/local/bin/ayaz-pkg-helper set-power-profile balanced, \
                 /usr/local/bin/ayaz-pkg-helper set-power-profile powersave, \
                 /usr/local/bin/ayaz-pkg-helper set-charge-limit *, \
                 /usr/local/bin/ayaz-pkg-helper sync-ntp, \
                 /usr/local/bin/ayaz-pkg-helper drop-caches, \
                 /usr/local/bin/ayaz-pkg-helper suspend, \
                 /usr/local/bin/ankora-doctor, /usr/local/bin/ankora-ollama-install, \
                 /sbin/poweroff, /usr/sbin/poweroff, /sbin/reboot, /usr/sbin/reboot, /sbin/shutdown, /usr/sbin/shutdown\n\
                 %sudo ALL=(root) NOPASSWD: /usr/local/bin/ayaz-update-helper --fetch-and-install https\\://github.com/Ankora-Linux/Ankora/releases/download/*, \
                 /usr/local/bin/ayaz-update-helper --fetch-and-install https\\://github.com/Ankora-linux/Ankora/releases/download/*, \
                 /usr/local/bin/ayaz-update-helper --fetch-and-install https\\://ankora-linux.github.io/updates/*, \
                 /usr/local/bin/ayaz-update-helper --check-and-apply, \
                 /usr/local/bin/ayaz-pkg-helper apt-update, \
                 /usr/local/bin/ayaz-pkg-helper apt-list-upgradable, \
                 /usr/local/bin/ayaz-pkg-helper apt-upgrade, \
                 /usr/local/bin/ayaz-pkg-helper apt-full-upgrade, \
                 /usr/local/bin/ayaz-pkg-helper mebcert, \
                 /usr/local/bin/ayaz-pkg-helper mebcert-remove, \
                 /usr/local/bin/ayaz-pkg-helper set-timezone *, \
                 /usr/local/bin/ayaz-pkg-helper set-keyboard tr, \
                 /usr/local/bin/ayaz-pkg-helper set-keyboard tr_f, \
                 /usr/local/bin/ayaz-pkg-helper set-keyboard us, \
                 /usr/local/bin/ayaz-pkg-helper set-keyboard de, \
                 /usr/local/bin/ayaz-pkg-helper set-keyboard fr, \
                 /usr/local/bin/ayaz-pkg-helper set-keyboard gb, \
                 /usr/local/bin/ayaz-pkg-helper set-language tr_TR.UTF-8, \
                 /usr/local/bin/ayaz-pkg-helper set-language en_US.UTF-8, \
                 /usr/local/bin/ayaz-pkg-helper set-brightness *, \
                 /usr/local/bin/ayaz-pkg-helper set-power-profile performance, \
                 /usr/local/bin/ayaz-pkg-helper set-power-profile balanced, \
                 /usr/local/bin/ayaz-pkg-helper set-power-profile powersave, \
                 /usr/local/bin/ayaz-pkg-helper set-charge-limit *, \
                 /usr/local/bin/ayaz-pkg-helper sync-ntp, \
                 /usr/local/bin/ayaz-pkg-helper drop-caches, \
                 /usr/local/bin/ayaz-pkg-helper suspend, \
                 /usr/local/bin/ankora-doctor, /usr/local/bin/ankora-ollama-install, \
                 /sbin/poweroff, /usr/sbin/poweroff, /sbin/reboot, /usr/sbin/reboot, /sbin/shutdown, /usr/sbin/shutdown\n",
                username
            );
            let _ = root_write("/target/etc/sudoers.d/ankora-updater", &upd_entry);
            let _ = root_command("chmod", &["0440", "/target/etc/sudoers.d/ankora-updater"]);
            let _ = root_command(
                "chmod",
                &[
                    "0755",
                    "/target/etc/polkit-1",
                    "/target/etc/polkit-1/rules.d",
                    "/target/usr/share/polkit-1",
                    "/target/usr/share/polkit-1/rules.d",
                ],
            );
            let _ = root_command(
                "chmod",
                &[
                    "0644",
                    "/target/etc/polkit-1/rules.d/49-ankora-admin.rules",
                    "/target/usr/share/polkit-1/rules.d/49-ankora-admin.rules",
                ],
            );
            let _ = root_command(
                "rm",
                &[
                    "-f",
                    "/target/etc/systemd/system/getty@tty1.service.d/autologin.conf",
                ],
            );
            let _ = chroot_cmd(&["usermod", "-L", "ankora"]);
        }

        // 10b. Bölge / dil / saat kurulu sisteme taşınır
        let want_tz = payload
            .timezone
            .clone()
            .filter(|t| is_valid_timezone(t))
            .unwrap_or_else(current_timezone);
        let want_kb = payload
            .keyboard_layout
            .clone()
            .filter(|k| ALLOWED_KEYBOARDS.contains(&k.as_str()))
            .unwrap_or_else(current_keyboard_layout);
        let want_lang = payload
            .language
            .clone()
            .filter(|l| ALLOWED_LANGUAGES.contains(&l.as_str()))
            .unwrap_or_else(current_language);
        let _ = root_write("/target/etc/timezone", &format!("{}\n", want_tz));
        let _ = root_command(
            "ln",
            &[
                "-sf",
                &format!("/usr/share/zoneinfo/{}", want_tz),
                "/target/etc/localtime",
            ],
        );
        let _ = chroot_cmd(&["dpkg-reconfigure", "-f", "noninteractive", "tzdata"]);
        let (kb_layout, kb_variant) = match want_kb.as_str() {
            "tr_f" => ("tr", "f"),
            other => (other, ""),
        };
        let _ = root_write(
            "/target/etc/default/keyboard",
            &format!(
                "XKBMODEL=\"pc105\"\nXKBLAYOUT=\"{}\"\nXKBVARIANT=\"{}\"\nXKBOPTIONS=\"\"\nBACKSPACE=\"guess\"\n",
                kb_layout, kb_variant
            ),
        );
        let lang_short = want_lang.split('.').next().unwrap_or(&want_lang);
        let _ = root_write(
            "/target/etc/default/locale",
            &format!(
                "LANG={}\nLANGUAGE={}:{}\nLC_ALL={}\n",
                want_lang,
                lang_short,
                lang_short.split('_').next().unwrap_or(lang_short),
                want_lang
            ),
        );
        let _ = chroot_cmd(&[
            "sh",
            "-c",
            &format!(
                "command -v update-locale >/dev/null && update-locale LANG={} 2>/dev/null; command -v locale-gen >/dev/null && locale-gen {} en_US.UTF-8 2>/dev/null; true",
                want_lang, want_lang
            ),
        ]);

        // ZRAM Takas Servisi (systemd)
        let _ = root_write(
            "/target/etc/sysctl.d/99-zram.conf",
            "vm.swappiness = 130\nvm.page-cluster = 0\nvm.vfs_cache_pressure = 100\nvm.watermark_boost_factor = 0\nvm.watermark_scale_factor = 125\nvm.dirty_background_bytes = 16777216\nvm.dirty_bytes = 67108864\nkernel.sched_autogroup_enabled = 1\n",
        );
        let zram_setup = r#"#!/bin/sh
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
"#;
        let zram_unit = r#"[Unit]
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
"#;
        let _ = root_command("mkdir", &["-p", "/target/usr/local/sbin", "/target/etc/systemd/system"]);
        let _ = root_write("/target/usr/local/sbin/ankora-zram-setup", zram_setup);
        let _ = root_command("chmod", &["0755", "/target/usr/local/sbin/ankora-zram-setup"]);
        let _ = root_write("/target/etc/systemd/system/ankora-zram.service", zram_unit);
        let _ = root_command("chmod", &["0644", "/target/etc/systemd/system/ankora-zram.service"]);
        let _ = chroot_cmd(&[
            "systemctl",
            "enable",
            "NetworkManager.service",
            "lightdm.service",
            "systemd-timesyncd.service",
            "ankora-zram.service",
            "ankora-mem-tune.service",
            "earlyoom.service",
        ]);

        // 11. Canlı oturum paketlerini ve kurulum kısayollarını ÖNCE temizle, sonra GRUB & initramfs kur
        emit_install_progress(
            &app,
            84,
            "[6/6] Canlı kalıntılar temizleniyor ve GRUB önyükleyici (UEFI + BIOS) kuruluyor...",
            "muted",
        );
        let _ = root_command("mkdir", &["-p", "/target/etc/ankora"]);
        let _ = root_write("/target/etc/ankora/installed", "installed=1\n");
        let _ = root_command("chmod", &["0644", "/target/etc/ankora/installed"]);
        let _ = chroot_cmd(&[
            "sh",
            "-c",
            "dpkg --purge live-config live-config-systemd live-config-sysvinit live-boot live-boot-initramfs-tools live-tools calamares calamares-settings-debian 2>/dev/null || true; \
             rm -f /etc/rcS.d/S*live-config* /etc/init.d/live-config* /etc/systemd/system/getty@tty1.service.d/autologin.conf \
                   /etc/skel/Masaüstü/ankora-install.desktop /etc/skel/Desktop/ankora-install.desktop \
                   /home/*/Masaüstü/ankora-install.desktop /home/*/Desktop/ankora-install.desktop \
                   /home/*/.local/share/applications/ankora-install.desktop /home/*/.local/share/applications/ankora-installer.desktop \
                   /usr/share/applications/ankora-install.desktop /usr/share/applications/ankora-installer.desktop \
                   /usr/share/applications/calamares.desktop 2>/dev/null || true",
        ]);

        let is_efi = Path::new("/sys/firmware/efi").is_dir();
        if is_efi {
            let r_nvram = chroot_cmd(&[
                "grub-install",
                "--target=x86_64-efi",
                "--efi-directory=/boot/efi",
                "--bootloader-id=ankora",
                "--recheck",
            ]);
            let r_rem = chroot_cmd(&[
                "grub-install",
                "--target=x86_64-efi",
                "--efi-directory=/boot/efi",
                "--bootloader-id=ankora",
                "--removable",
                "--no-nvram",
                "--recheck",
            ]);
            let nvram_ok = r_nvram.as_ref().map(|o| o.status.success()).unwrap_or(false);
            let rem_ok = r_rem.as_ref().map(|o| o.status.success()).unwrap_or(false);
            if !nvram_ok && !rem_ok {
                let err1 = r_nvram
                    .as_ref()
                    .map(|o| String::from_utf8_lossy(&o.stderr).trim().to_string())
                    .unwrap_or_default();
                let err2 = r_rem
                    .as_ref()
                    .map(|o| String::from_utf8_lossy(&o.stderr).trim().to_string())
                    .unwrap_or_default();
                cleanup_mounts();
                return Err(format!(
                    "UEFI GRUB önyükleyici kurulamadı: {} | {}",
                    err1, err2
                ));
            }
            let _ = chroot_cmd(&["grub-install", "--target=i386-pc", "--recheck", target]);
        } else {
            let r_bios = chroot_cmd(&["grub-install", "--target=i386-pc", "--recheck", target])
                .map_err(|e| {
                    cleanup_mounts();
                    format!("BIOS grub-install başlatılamadı: {}", e)
                })?;
            if !r_bios.status.success() {
                let err = String::from_utf8_lossy(&r_bios.stderr).trim().to_string();
                cleanup_mounts();
                return Err(format!("BIOS GRUB önyükleyici kurulamadı: {}", err));
            }
            let _ = chroot_cmd(&[
                "grub-install",
                "--target=x86_64-efi",
                "--efi-directory=/boot/efi",
                "--bootloader-id=ankora",
                "--removable",
                "--no-nvram",
                "--recheck",
            ]);
        }

        // 11b. Ankora önyükleyici görünümü: modern GRUB menüsü + açılış ekranı
        let grub_theme_src = "/usr/share/ayaz/grub-theme-ankora/theme.txt";
        let grub_default_src = "/usr/share/ayaz/ankora-grub-default";
        let plymouth_src_dir = "/usr/share/ayaz/plymouth-theme-ankora";
        let theme_ok = Path::new(grub_theme_src).is_file();
        if theme_ok {
            let _ = root_command("mkdir", &["-p", "/target/boot/grub/themes/ankora"]);
            let _ = root_command(
                "cp",
                &[grub_theme_src, "/target/boot/grub/themes/ankora/theme.txt"],
            );
        }
        if Path::new(grub_default_src).is_file() {
            let _ = root_command("cp", &[grub_default_src, "/target/etc/default/grub"]);
        } else {
            let grub_defaults = "GRUB_DEFAULT=0\nGRUB_TIMEOUT_STYLE=menu\nGRUB_TIMEOUT=5\nGRUB_DISTRIBUTOR=\"Ankora Linux\"\nGRUB_CMDLINE_LINUX_DEFAULT=\"quiet splash loglevel=3\"\nGRUB_CMDLINE_LINUX=\"\"\nGRUB_GFXMODE=1920x1080,1366x768,auto\nGRUB_GFXPAYLOAD_LINUX=auto\nGRUB_DISABLE_OS_PROBER=false\nGRUB_DISABLE_RECOVERY=true\n";
            let with_theme = if theme_ok {
                format!(
                    "{}GRUB_THEME=/boot/grub/themes/ankora/theme.txt\n",
                    grub_defaults
                )
            } else {
                grub_defaults.to_string()
            };
            let _ = root_write("/target/etc/default/grub", &with_theme);
        }

        if Path::new(&format!("{}/ankora.plymouth", plymouth_src_dir)).is_file() {
            let _ = root_command("mkdir", &["-p", "/target/usr/share/plymouth/themes/ankora"]);
            let _ = root_command("sh", &["-c", "cp -r /usr/share/ayaz/plymouth-theme-ankora/* /target/usr/share/plymouth/themes/ankora/ 2>/dev/null || true"]);
            let _ = chroot_cmd(&["plymouth-set-default-theme", "-R", "ankora"]);
        }

        let faz_files = [
            ("/usr/bin/eta-touchdrv", "/target/usr/bin/eta-touchdrv"),
            (
                "/usr/share/applications/eta-touchdrv.desktop",
                "/target/usr/share/applications/eta-touchdrv.desktop",
            ),
            (
                "/lib/udev/rules.d/99-faz-touch.rules",
                "/target/lib/udev/rules.d/99-faz-touch.rules",
            ),
            (
                "/usr/share/X11/xorg.conf.d/99-faz-touch.conf",
                "/target/usr/share/X11/xorg.conf.d/99-faz-touch.conf",
            ),
        ];
        for (src, dst) in &faz_files {
            if Path::new(src).is_file() {
                if let Some(parent_str) = Path::new(dst).parent().and_then(|p| p.to_str()) {
                    let _ = root_command("mkdir", &["-p", parent_str]);
                }
                let _ = root_command("cp", &["-af", src, dst]);
            }
        }

        // 12. initramfs ve update-grub doğrulaması
        let _ = chroot_cmd(&["update-initramfs", "-u", "-k", "all"]);
        let upd_grub = chroot_cmd(&["update-grub"]).map_err(|e| {
            cleanup_mounts();
            format!("update-grub çalıştırılamadı: {}", e)
        })?;
        if !upd_grub.status.success() || !Path::new("/target/boot/grub/grub.cfg").is_file() {
            let err = String::from_utf8_lossy(&upd_grub.stderr).trim().to_string();
            cleanup_mounts();
            return Err(format!("grub.cfg oluşturulamadı (update-grub): {}", err));
        }

        // Machine ID (systemd-machine-id-setup + dbus symlink), SSH ve log temizliği
        let _ = root_command(
            "rm",
            &[
                "-f",
                "/target/etc/machine-id",
                "/target/var/lib/dbus/machine-id",
            ],
        );
        let _ = chroot_cmd(&[
            "sh",
            "-c",
            "if command -v systemd-machine-id-setup >/dev/null 2>&1; then systemd-machine-id-setup; else dbus-uuidgen --ensure=/etc/machine-id; fi; mkdir -p /var/lib/dbus; ln -sf /etc/machine-id /var/lib/dbus/machine-id",
        ]);
        let _ = root_command("sh", &["-c", "rm -f /target/etc/ssh/ssh_host_* /target/var/lib/dhcp/* /target/root/.bash_history"]);
        let _ = root_command("sh", &["-c", "find /target/var/log -type f -delete 2>/dev/null; rm -rf /target/var/tmp/* 2>/dev/null; true"]);
        let _ = chroot_cmd(&[
            "sh",
            "-c",
            "[ -x /usr/bin/ssh-keygen ] && ssh-keygen -A; true",
        ]);
        let _ = root_command("sync", &[]);

        cleanup_mounts();
        emit_install_progress(&app, 100, "Ankora Linux kurulumu başarıyla tamamlandı.", "cmd");

        Ok("Ankora Linux başarıyla kuruldu.".to_string())
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = app;
        Ok(format!(
            "Kurulum simülasyonu başarıyla tamamlandı: {} -> {}",
            target, username
        ))
    }
}

#[tauri::command]
pub fn is_live_session() -> bool {
    is_live_session_inner()
}

#[tauri::command]
pub fn launch_calamares_installer() -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    {
        if !is_live_session_inner() {
            return Err(
                "Ankora Linux bu sisteme zaten kurulu; kurulum sihirbazı yalnızca canlı oturumda açılır."
                    .to_string(),
            );
        }
        let calamares_bin = if Path::new("/usr/bin/calamares").is_file() {
            "/usr/bin/calamares"
        } else if Path::new("/usr/sbin/calamares").is_file() {
            "/usr/sbin/calamares"
        } else {
            return Ok(false);
        };
        crate::wm::lower_ayaz_window();
        if Path::new("/usr/local/bin/ankora-calamares-launch").is_file() {
            let mut cmd = Command::new("/usr/local/bin/ankora-calamares-launch");
            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            spawn_reaped(&mut cmd).map_err(|e| format!("Calamares başlatılamadı: {}", e))?;
            return Ok(true);
        }
        let _ = Command::new("xhost")
            .arg("+SI:localuser:root")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let lang = std::env::var("LANG")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| "tr_TR.UTF-8".to_string());
        let xauth_path = std::env::var("XAUTHORITY")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| {
                std::env::var("HOME")
                    .ok()
                    .filter(|h| !h.trim().is_empty())
                    .map(|h| format!("{}/.Xauthority", h.trim_end_matches('/')))
            });
        let can_sudo_nopass = Command::new("sudo")
            .args(["-n", "true"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        let mut cmd = if can_sudo_nopass {
            let mut c = Command::new("sudo");
            c.args([
                "-n",
                "env",
                "-u",
                "XDG_RUNTIME_DIR",
                "-u",
                "QT_QPA_PLATFORMTHEME",
                "HOME=/root",
            ]);
            if let Ok(dsp) = std::env::var("DISPLAY") {
                c.arg(format!("DISPLAY={}", dsp));
            }
            if let Some(ref xauth) = xauth_path {
                c.arg(format!("XAUTHORITY={}", xauth));
            }
            c.arg("QT_QPA_PLATFORM=xcb");
            c.arg(format!("LANG={}", lang));
            c.arg(calamares_bin);
            c
        } else if Path::new("/usr/bin/pkexec").is_file() {
            ensure_polkit_agent_running();
            let mut c = Command::new("/usr/bin/pkexec");
            c.args([
                "env",
                "-u",
                "XDG_RUNTIME_DIR",
                "-u",
                "QT_QPA_PLATFORMTHEME",
                "HOME=/root",
            ]);
            if let Ok(dsp) = std::env::var("DISPLAY") {
                c.arg(format!("DISPLAY={}", dsp));
            }
            if let Some(ref xauth) = xauth_path {
                c.arg(format!("XAUTHORITY={}", xauth));
            }
            c.arg("QT_QPA_PLATFORM=xcb");
            c.arg(format!("LANG={}", lang));
            c.arg(calamares_bin);
            c
        } else {
            Command::new(calamares_bin)
        };
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        spawn_reaped(&mut cmd).map_err(|e| format!("Calamares başlatılamadı: {}", e))?;
        Ok(true)
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(false)
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct UsbDiskInfo {
    pub name: String,
    pub path: String,
    pub model: String,
    pub vendor: String,
    pub size_human: String,
    pub size_bytes: u64,
    pub is_removable: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct FlashProgress {
    pub percent: f32,
    pub status: String,
    pub message: String,
}

#[tauri::command]
pub fn get_usb_flash_targets() -> Result<Vec<UsbDiskInfo>, String> {
    let mut targets = Vec::new();

    #[cfg(target_os = "linux")]
    {
        let out = Command::new("lsblk")
            .args([
                "-J",
                "-b",
                "-o",
                "NAME,PATH,SIZE,TYPE,TRAN,MODEL,VENDOR,RM,MOUNTPOINT,ROTA",
            ])
            .output()
            .map_err(|e| format!("lsblk çalıştırılamadı: {}", e))?;

        if !out.status.success() {
            return Err("lsblk komutu hata verdi".into());
        }

        let val: serde_json::Value = serde_json::from_slice(&out.stdout)
            .map_err(|e| format!("lsblk JSON ayrıştırılamadı: {}", e))?;

        if let Some(devices) = val.get("blockdevices").and_then(|v| v.as_array()) {
            for dev in devices {
                let dev_type = dev.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if dev_type != "disk" {
                    continue;
                }

                let tran = dev.get("tran").and_then(|v| v.as_str()).unwrap_or("");
                let rm = dev
                    .get("rm")
                    .map(|v| v.as_bool().unwrap_or(false) || v.as_i64() == Some(1))
                    .unwrap_or(false);

                if tran != "usb" && !rm {
                    continue;
                }

                // Kök dizin kontrolü: Asla sistem diskini listeleme!
                let mut contains_system_mount = false;
                fn check_mounts(item: &serde_json::Value, has_sys: &mut bool) {
                    if let Some(mp) = item.get("mountpoint").and_then(|v| v.as_str()) {
                        if mp == "/" || mp == "/boot" || mp == "/home" || mp.starts_with("/live") {
                            *has_sys = true;
                        }
                    }
                    if let Some(children) = item.get("children").and_then(|v| v.as_array()) {
                        for c in children {
                            check_mounts(c, has_sys);
                        }
                    }
                }
                check_mounts(dev, &mut contains_system_mount);

                if contains_system_mount {
                    continue;
                }

                let name = dev
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let path = dev
                    .get("path")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let model = dev
                    .get("model")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let vendor = dev
                    .get("vendor")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let size_bytes = dev.get("size").and_then(|v| v.as_u64()).unwrap_or(0);

                let size_human = format_file_size(size_bytes);

                let dev_path = if path.is_empty() {
                    format!("/dev/{}", name)
                } else {
                    path
                };
                targets.push(UsbDiskInfo {
                    name,
                    path: dev_path,
                    model: if model.is_empty() {
                        "USB Sürücü".into()
                    } else {
                        model
                    },
                    vendor,
                    size_human,
                    size_bytes,
                    is_removable: true,
                });
            }
        }
    }

    Ok(targets)
}

#[tauri::command]
pub fn flash_iso_to_usb(iso_path: String, target_device: String) -> Result<String, String> {
    let iso = Path::new(&iso_path);
    if !iso.exists() {
        return Err("ISO dosyası bulunamadı".into());
    }

    if !target_device.starts_with("/dev/") {
        return Err("Geçersiz hedef cihaz yolu".into());
    }

    let dev_name = target_device.strip_prefix("/dev/").unwrap_or("");
    if dev_name.is_empty()
        || !dev_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err("Geçersiz hedef cihaz biçimi".into());
    }

    if !Path::new(&target_device).exists() {
        return Err("Hedef aygıt sistemde bulunamadı".into());
    }

    for mnt in &["/", "/boot", "/home", "/etc"] {
        if let Ok(o) = Command::new("findmnt")
            .args(["-n", "-o", "SOURCE", mnt])
            .output()
        {
            let root_src = String::from_utf8_lossy(&o.stdout);
            if root_src.contains(&target_device) {
                return Err("Kritik Güvenlik Uyarısı: Sistem kök diskine yazma engellendi!".into());
            }
        }
    }

    let progress_file = "/tmp/ankora-flasher.progress";
    let _ = fs::write(progress_file, "0.0:running:Yazma işlemi başlatılıyor...");

    let iso_p = iso_path.clone();
    let tgt = target_device.clone();

    std::thread::spawn(move || {
        if Path::new(SNAP_HELPER).exists() {
            match root_command(SNAP_HELPER, &["usb-flash", &iso_p, &tgt]) {
                Ok(out) if out.status.success() => {
                    let _ = fs::write(
                        progress_file,
                        "100.0:done:ISO başarıyla USB belleğe yazdırıldı!",
                    );
                    return;
                }
                Ok(out) => {
                    let err = String::from_utf8_lossy(&out.stderr);
                    let _ = fs::write(
                        progress_file,
                        format!("0.0:error:Yazma reddedildi: {}", err.trim()),
                    );
                    return;
                }
                Err(e) => {
                    let _ = fs::write(
                        progress_file,
                        format!("0.0:error:Yardımcı çalıştırılamadı: {}", e),
                    );
                    return;
                }
            }
        }

        // Güvenli ayırma (unmount): sh -c yerine doğrudan süreç çağrısı
        let _ = root_command("umount", &["-f", &tgt]);
        if let Ok(mounts) = fs::read_to_string("/proc/mounts") {
            for line in mounts.lines() {
                if let Some(dev) = line.split_whitespace().next() {
                    if dev.starts_with(&tgt) {
                        let _ = root_command("umount", &["-f", dev]);
                    }
                }
            }
        }

        let if_arg = format!("if={}", iso_p);
        let of_arg = format!("of={}", tgt);
        let res = root_command(
            "dd",
            &[&if_arg, &of_arg, "bs=4M", "status=none", "conv=fsync"],
        );

        match res {
            Ok(s) if s.status.success() => {
                let _ = Command::new("sync").output();
                let _ = fs::write(
                    progress_file,
                    "100.0:done:ISO başarıyla USB belleğe yazdırıldı!",
                );
            }
            Ok(_) => {
                let _ = fs::write(
                    progress_file,
                    "0.0:error:Yazma işlemi hata koduyla sonuçlandı.",
                );
            }
            Err(e) => {
                let _ = fs::write(progress_file, format!("0.0:error:Hata: {}", e));
            }
        }
    });

    Ok("Yazma işlemi arka planda başlatıldı".into())
}

#[tauri::command]
pub fn get_flash_progress() -> Result<FlashProgress, String> {
    let progress_file = Path::new("/tmp/ankora-flasher.progress");
    if !progress_file.exists() {
        return Ok(FlashProgress {
            percent: 0.0,
            status: "idle".into(),
            message: "Bekleniyor".into(),
        });
    }

    let content = fs::read_to_string(progress_file).unwrap_or_default();
    let parts: Vec<&str> = content.splitn(3, ':').collect();
    if parts.len() == 3 {
        let percent: f32 = parts[0].parse().unwrap_or(0.0);
        let status = parts[1].to_string();
        let message = parts[2].to_string();
        Ok(FlashProgress {
            percent,
            status,
            message,
        })
    } else {
        Ok(FlashProgress {
            percent: 0.0,
            status: "idle".into(),
            message: "Bekleniyor".into(),
        })
    }
}

#[tauri::command]
pub fn format_usb_drive(
    target_device: String,
    filesystem: String,
    label: String,
) -> Result<String, String> {
    if !target_device.starts_with("/dev/") {
        return Err("Geçersiz hedef cihaz yolu".into());
    }

    let dev_name = target_device.strip_prefix("/dev/").unwrap_or("");
    if dev_name.is_empty()
        || !dev_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err("Geçersiz hedef cihaz biçimi".into());
    }

    if !Path::new(&target_device).exists() {
        return Err("Hedef aygıt sistemde bulunamadı".into());
    }

    for mnt in &["/", "/boot", "/home", "/etc"] {
        if let Ok(o) = Command::new("findmnt")
            .args(["-n", "-o", "SOURCE", mnt])
            .output()
        {
            let root_src = String::from_utf8_lossy(&o.stdout);
            if root_src.contains(&target_device) {
                return Err("Sistem kök sürücüsü biçimlendirilemez!".into());
            }
        }
    }

    let clean_label = label.replace(|c: char| !c.is_alphanumeric() && c != '_' && c != '-', "");
    let safe_label = if clean_label.is_empty() {
        "ANKORA"
    } else {
        &clean_label
    };
    let fs_lower = filesystem.to_lowercase();

    if Path::new(SNAP_HELPER).exists() {
        match root_command(
            SNAP_HELPER,
            &["usb-format", &target_device, &fs_lower, safe_label],
        ) {
            Ok(out) if out.status.success() => {
                return Ok(format!(
                    "{} başarıyla {} olarak biçimlendirildi.",
                    target_device,
                    filesystem.to_uppercase()
                ));
            }
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stderr);
                return Err(format!("Biçimlendirme reddedildi: {}", err.trim()));
            }
            Err(e) => {
                return Err(format!("Yardımcı çalıştırılamadı: {}", e));
            }
        }
    }

    // Güvenli ayırma
    let _ = root_command("umount", &["-f", &target_device]);
    if let Ok(mounts) = fs::read_to_string("/proc/mounts") {
        for line in mounts.lines() {
            if let Some(dev) = line.split_whitespace().next() {
                if dev.starts_with(&target_device) {
                    let _ = root_command("umount", &["-f", dev]);
                }
            }
        }
    }

    let status = match fs_lower.as_str() {
        "vfat" | "fat32" => {
            root_command("mkfs.vfat", &["-F", "32", "-n", safe_label, &target_device])
        }
        "ext4" => root_command("mkfs.ext4", &["-F", "-L", safe_label, &target_device]),
        "ntfs" => root_command("mkfs.ntfs", &["-Q", "-L", safe_label, &target_device]),
        _ => return Err("Desteklenmeyen dosya sistemi".into()),
    };

    match status {
        Ok(s) if s.status.success() => Ok(format!(
            "{} başarıyla {} olarak biçimlendirildi.",
            target_device,
            filesystem.to_uppercase()
        )),
        Ok(_) => {
            Err("Biçimlendirme başarısız oldu. Sürücünün kullanımda olmadığından emin olun.".into())
        }
        Err(e) => Err(format!("Komut yürütülemedi: {}", e)),
    }
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct SystemSnapshotInfo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub timestamp: u64,
    #[serde(default)]
    pub date_str: String,
    #[serde(default)]
    pub size_human: String,
    #[serde(default)]
    pub is_btrfs: bool,
}

fn snap_helper(action: &str, arg: &str) -> Result<String, String> {
    if !Path::new(SNAP_HELPER).exists() {
        return Err(
            "Kurtarma noktası yardımcısı (ayaz-pkg-helper) bulunamadı; sistem kurulumu eksik."
                .into(),
        );
    }
    let out = root_command(SNAP_HELPER, &[action, arg])
        .map_err(|e| format!("Yardımcı çalıştırılamadı: {}", e))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let fallback = String::from_utf8_lossy(&out.stdout);
        let msg = if err.trim().is_empty() {
            fallback.trim()
        } else {
            err.trim()
        };
        return Err(if msg.is_empty() {
            "Kurtarma noktası işlemi başarısız oldu".to_string()
        } else {
            msg.to_string()
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[tauri::command]
pub fn create_system_snapshot(name: String, description: String) -> Result<SystemSnapshotInfo, String> {
    let clean_name = name
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
        .collect::<String>();
    let safe_name = if clean_name.is_empty() {
        "snapshot".to_string()
    } else {
        clean_name
    };

    let output = snap_helper("snapshot-create", &safe_name)?;
    let mut snap: SystemSnapshotInfo = serde_json::from_str(&output)
        .map_err(|e| format!("Kurtarma noktası yanıtı çözümlenemedi: {}", e))?;
    if snap.description.is_empty() {
        snap.description = description;
    }
    Ok(snap)
}

#[tauri::command]
pub fn list_system_snapshots() -> Result<Vec<SystemSnapshotInfo>, String> {
    let meta_file = Path::new("/var/backups/ankora-snapshots/snapshots.json");
    if meta_file.exists() {
        if let Ok(content) = fs::read_to_string(&meta_file) {
            if let Ok(snaps) = serde_json::from_str::<Vec<SystemSnapshotInfo>>(&content) {
                return Ok(snaps);
            }
        }
    }
    Ok(Vec::new())
}

#[tauri::command]
pub fn restore_system_snapshot(snapshot_id: String) -> Result<String, String> {
    if snapshot_id.is_empty()
        || snapshot_id.contains("..")
        || snapshot_id.contains('/')
        || snapshot_id.contains('\\')
    {
        return Err("Geçersiz snapshot kimliği".into());
    }
    if !snapshot_id
        .chars()
        .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
    {
        return Err("Geçersiz snapshot kimliği".into());
    }
    let _ = snap_helper("snapshot-restore", &snapshot_id)?;
    Ok("Sistem yapılandırması başarıyla geri yüklendi.".into())
}

#[tauri::command]
pub fn delete_system_snapshot(snapshot_id: String) -> Result<String, String> {
    if snapshot_id.is_empty()
        || snapshot_id.contains("..")
        || snapshot_id.contains('/')
        || snapshot_id.contains('\\')
    {
        return Err("Geçersiz snapshot kimliği".into());
    }
    if !snapshot_id
        .chars()
        .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
    {
        return Err("Geçersiz snapshot kimliği".into());
    }
    let _ = snap_helper("snapshot-delete", &snapshot_id)?;
    Ok("Kurtarma noktası silindi".into())
}
