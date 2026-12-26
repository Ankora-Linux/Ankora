#[cfg(target_os = "linux")]
use std::process::Command;

use crate::files::quick_look_file;
use crate::system::collect_system_telemetry;
use crate::terminal::launch_application;

/// Sistem doktoru (`ankora-doctor`) çıktısını veya telemetri yedeğini düz metin olarak toplar.
/// Komut Merkezi (`spark-shell.js`) bu komutu çağırarak çıktıyı AI açıklamasına aktarır.
#[tauri::command]
pub async fn run_system_doctor() -> Result<String, String> {
    let report = tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            if std::path::Path::new("/usr/local/bin/ankora-doctor").exists() {
                if let Ok(out) = Command::new("sudo")
                    .args(["-n", "/usr/local/bin/ankora-doctor"])
                    .output()
                {
                    let combined = format!(
                        "{}\n{}",
                        String::from_utf8_lossy(&out.stdout),
                        String::from_utf8_lossy(&out.stderr)
                    );
                    if !combined.trim().is_empty() {
                        return combined.chars().take(4000).collect::<String>();
                    }
                }
            }
        }
        if let Ok(t) = collect_system_telemetry() {
            format!(
                "Sistem: {} ({})\nÇekirdek: {}\nRAM: {} / {} MB\nDisk: {:.1} / {:.1} GB\nCPU: %{:.1} ({} çekirdek)",
                t.os_name,
                t.init_system,
                t.kernel,
                t.memory_used_mb,
                t.memory_total_mb,
                t.disk_used_gb,
                t.disk_total_gb,
                t.cpu_percent,
                t.cpu_cores
            )
        } else {
            "Sistem doktoru çıktısı alınamadı.".to_string()
        }
    })
    .await
    .unwrap_or_else(|_| "Sistem doktoru çıktısı alınamadı.".to_string());

    Ok(report)
}

/// Komut Merkezi uyumluluk takma adı: tüm kabuk/yol güvenlik denetimlerini koruyarak
/// `launch_application` komutuna yönlendirir.
#[tauri::command]
pub async fn launch_app(cmd: String) -> Result<String, String> {
    launch_application(cmd).await
}

/// Hızlı Bakış (`Quick Look`) metin/kod önizlemesi için güvenli salt-okunur dosya okuyucu.
/// `quick_look_file` üzerinden `canonicalize`, hassas dosya kara listesi ve 64 KiB sınırı uygulanır.
#[tauri::command]
pub async fn read_text_file(path: String) -> Result<String, String> {
    let payload = quick_look_file(path).await?;
    payload
        .preview_text
        .ok_or_else(|| "Bu dosya türü düz metin olarak önizlenemiyor.".to_string())
}

#[cfg(test)]
mod tests {
    use crate::webapps::is_valid_capsule_slug;

    #[test]
    fn test_capsule_slug_blocks_dot_and_traversal() {
        assert!(is_valid_capsule_slug("notepad-plus-plus"));
        assert!(!is_valid_capsule_slug("."));
        assert!(!is_valid_capsule_slug(".."));
        assert!(!is_valid_capsule_slug(".hidden"));
        assert!(!is_valid_capsule_slug("../etc"));
        assert!(!is_valid_capsule_slug("app/evil"));
    }
}
