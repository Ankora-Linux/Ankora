use serde::Serialize;
use sha2::{Digest, Sha256};
use std::net::{IpAddr, ToSocketAddrs};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use url::Url;
use crate::common::*;
use crate::security::{fill_secure_random_bytes, load_credentials};
use crate::system::{collect_system_telemetry, get_network_info_blocking};
use crate::terminal::run_terminal_command;

#[derive(Debug, Serialize, Clone)]
pub struct AiModelInfo {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct AiRecommendedModel {
    pub id: String,
    pub label: String,
    pub min_ram_mb: u64,
    pub notes: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct AiHardwareProfile {
    pub total_ram_mb: u64,
    pub available_ram_mb: u64,
    pub cpu_cores: usize,
    pub has_avx2: bool,
    pub gpu_vendor: String,
    pub gpu_name: String,
    pub vram_mb: u64,
    pub has_gpu_accel: bool,
    pub ollama_gpu_groups_ok: bool,
    pub tier: String,
    pub recommended_model: String,
    pub alternatives: Vec<AiRecommendedModel>,
    pub warning: Option<String>,
}

const MAX_AI_IMAGE_B64_BYTES: usize = 12 * 1024 * 1024;

fn constant_time_str_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub(crate) fn validate_ollama_endpoint(raw_url: &str) -> Result<Url, String> {
    let parsed = Url::parse(raw_url.trim())
        .map_err(|e| format!("Geçersiz Ollama URL formatı: {}", e))?;
    if parsed.scheme() != "http" {
        return Err(
            "Güvenlik Hatası: Yerel Ollama uç noktası yalnızca http://127.0.0.1 veya http://localhost kullanabilir."
                .to_string(),
        );
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(
            "Güvenlik Hatası: Ollama URL'sinde kullanıcı bilgisi (userinfo) kullanılamaz."
                .to_string(),
        );
    }
    let host = parsed.host_str().unwrap_or("").to_lowercase();
    if host != "127.0.0.1" && host != "localhost" && host != "[::1]" && host != "::1" {
        return Err(
            "Güvenlik Hatası: Ollama uç noktası yalnızca yerel adreslerde (127.0.0.1 veya localhost) çalışabilir."
                .to_string(),
        );
    }
    Ok(parsed)
}

pub(crate) fn detect_ai_hardware_profile() -> AiHardwareProfile {
    let tele = collect_system_telemetry().ok();
    let total_ram_mb = tele.as_ref().map(|t| t.memory_total_mb).unwrap_or(4096);
    let available_ram_mb = tele
        .as_ref()
        .map(|t| t.memory_total_mb.saturating_sub(t.memory_used_mb))
        .unwrap_or(2048);
    let cpu_cores = tele.as_ref().map(|t| t.cpu_cores).unwrap_or(2);

    let mut has_avx2 = false;
    let mut gpu_vendor = "none".to_string();
    let mut gpu_name = "Yalnızca CPU".to_string();
    let mut vram_mb: u64 = 0;
    let mut ollama_gpu_groups_ok = false;

    #[cfg(target_os = "linux")]
    {
        if let Ok(cpuinfo) = std::fs::read_to_string("/proc/cpuinfo") {
            has_avx2 = cpuinfo.contains("avx2");
        }
        if std::path::Path::new("/proc/driver/nvidia/version").exists() {
            gpu_vendor = "nvidia".to_string();
            gpu_name = "NVIDIA GPU".to_string();
            if let Ok(out) = Command::new("nvidia-smi")
                .args(["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"])
                .output()
            {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout);
                    if let Some(first) = s.lines().next() {
                        let parts: Vec<&str> = first.split(',').collect();
                        if let Some(n) = parts.first() {
                            let clean = n.trim();
                            if !clean.is_empty() {
                                gpu_name = clean.to_string();
                            }
                        }
                        if let Some(v) = parts.get(1) {
                            vram_mb = v.trim().parse::<u64>().unwrap_or(0);
                        }
                    }
                }
            }
        }
        if gpu_vendor == "none" {
            if let Ok(entries) = std::fs::read_dir("/sys/class/drm") {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if !name.starts_with("card") || name.contains('-') {
                        continue;
                    }
                    let dev = entry.path().join("device");
                    let vendor_hex = std::fs::read_to_string(dev.join("vendor"))
                        .unwrap_or_default()
                        .trim()
                        .to_lowercase();
                    if let Ok(vram_raw) = std::fs::read_to_string(dev.join("mem_info_vram_total")) {
                        if let Ok(bytes) = vram_raw.trim().parse::<u64>() {
                            vram_mb = vram_mb.max(bytes / (1024 * 1024));
                        }
                    }
                    if vendor_hex == "0x1002" {
                        gpu_vendor = "amd".to_string();
                        gpu_name = "AMD Radeon GPU".to_string();
                    } else if vendor_hex == "0x8086" && gpu_vendor == "none" {
                        gpu_vendor = "intel".to_string();
                        gpu_name = "Intel Entegre GPU".to_string();
                    }
                }
            }
        }
        if let Ok(out) = Command::new("lspci").output() {
            if out.status.success() {
                for line in String::from_utf8_lossy(&out.stdout).lines() {
                    let low = line.to_lowercase();
                    if low.contains("vga compatible controller") || low.contains("3d controller") {
                        if let Some((_, desc)) = line.split_once(": ") {
                            let d = desc.trim();
                            if low.contains("nvidia") {
                                gpu_vendor = "nvidia".to_string();
                                gpu_name = d.to_string();
                                break;
                            } else if low.contains("amd") || low.contains("ati") || low.contains("radeon") {
                                if gpu_vendor == "none" || gpu_vendor == "amd" {
                                    gpu_vendor = "amd".to_string();
                                    gpu_name = d.to_string();
                                }
                            } else if low.contains("intel") && gpu_vendor == "none" {
                                gpu_vendor = "intel".to_string();
                                gpu_name = d.to_string();
                            }
                        }
                    }
                }
            }
        }
        if let Ok(out) = Command::new("id").args(["-Gn", "ollama"]).output() {
            if out.status.success() {
                let groups = String::from_utf8_lossy(&out.stdout);
                ollama_gpu_groups_ok = groups.split_whitespace().any(|g| g == "video")
                    && groups.split_whitespace().any(|g| g == "render");
            }
        }
    }

    let has_gpu_accel = (gpu_vendor == "nvidia" && vram_mb >= 2048)
        || (gpu_vendor == "amd" && vram_mb >= 4096);

    let (tier, recommended_model, warning) = if (has_gpu_accel && vram_mb >= 6144)
        || total_ram_mb >= 14000
    {
        (
            "performance".to_string(),
            "qwen2.5:7b".to_string(),
            None,
        )
    } else if total_ram_mb >= 7000 || (has_gpu_accel && vram_mb >= 4096) {
        (
            "balanced".to_string(),
            "qwen2.5:3b".to_string(),
            None,
        )
    } else if total_ram_mb >= 3800 {
        (
            "light".to_string(),
            "qwen2.5:1.5b".to_string(),
            Some("4-6 GB bellekli sistemde 1.5B modeller en akıcı sonucu verir; büyük modeller sistemi yavaşlatabilir.".to_string()),
        )
    } else {
        (
            "ultra-light".to_string(),
            "qwen2.5:0.5b".to_string(),
            Some("4 GB altı bellekte yalnızca ultra hafif 0.5B yerel model veya bulut sağlayıcı (Gemini/Groq) önerilir.".to_string()),
        )
    };

    let alternatives = vec![
        AiRecommendedModel {
            id: "qwen2.5:0.5b".to_string(),
            label: "Qwen 2.5 0.5B (Ultra Hafif)".to_string(),
            min_ram_mb: 2048,
            notes: "Eski ve 2-4 GB RAM'li PC'ler için en hafif Türkçe uyumlu yerel model (~400 MB).".to_string(),
        },
        AiRecommendedModel {
            id: "qwen2.5:1.5b".to_string(),
            label: "Qwen 2.5 1.5B (Hafif)".to_string(),
            min_ram_mb: 4096,
            notes: "4-6 GB RAM için hızlı günlük sohbet ve sistem yardımı (~1.0 GB).".to_string(),
        },
        AiRecommendedModel {
            id: "qwen2.5:3b".to_string(),
            label: "Qwen 2.5 3B (Dengeli)".to_string(),
            min_ram_mb: 7168,
            notes: "8 GB RAM için dengeli Türkçe anlama ve kod yardımı (~2.0 GB).".to_string(),
        },
        AiRecommendedModel {
            id: "gemma3:4b".to_string(),
            label: "Gemma 3 4B (Görsel + Metin)".to_string(),
            min_ram_mb: 8192,
            notes: "Ekran görüntüsü analizi destekli modern yerel model (~3.3 GB).".to_string(),
        },
        AiRecommendedModel {
            id: "qwen2.5:7b".to_string(),
            label: "Qwen 2.5 7B (Yüksek Kalite)".to_string(),
            min_ram_mb: 12288,
            notes: "16 GB RAM veya 6+ GB VRAM GPU için kapsamlı yerel model (~4.7 GB).".to_string(),
        },
    ];

    AiHardwareProfile {
        total_ram_mb,
        available_ram_mb,
        cpu_cores,
        has_avx2,
        gpu_vendor,
        gpu_name,
        vram_mb,
        has_gpu_accel,
        ollama_gpu_groups_ok,
        tier,
        recommended_model,
        alternatives,
        warning,
    }
}

#[tauri::command]
pub async fn get_ai_hardware_profile() -> Result<AiHardwareProfile, String> {
    tauri::async_runtime::spawn_blocking(detect_ai_hardware_profile)
        .await
        .map_err(|e| format!("AI donanım profili okunamadı: {}", e))
}

#[tauri::command]
pub async fn pull_ollama_model(model: String) -> Result<String, String> {
    let clean = model.trim();
    if clean.is_empty()
        || clean.len() > 96
        || !clean
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':' | '/'))
        || clean.contains("..")
        || clean.starts_with('/')
    {
        return Err("Geçersiz Ollama model adı.".to_string());
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(600))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post("http://127.0.0.1:11434/api/pull")
        .json(&serde_json::json!({ "name": clean, "stream": false }))
        .send()
        .await
        .map_err(|e| format!("Ollama servisine bağlanılamadı: {}", e))?;
    if !resp.status().is_success() {
        let (status, detail) = extract_api_error_detail(resp).await;
        return Err(format!(
            "Ollama model indirme hatası (HTTP {}): {}",
            status, detail
        ));
    }
    Ok(format!("Yerel model indirildi ve kullanıma hazır: {}", clean))
}

async fn extract_api_error_detail(resp: reqwest::Response) -> (reqwest::StatusCode, String) {
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    let parsed_msg = serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| {
            v["error"]["message"]
                .as_str()
                .or_else(|| v["error"].as_str())
                .or_else(|| v["message"].as_str())
                .map(|s| s.to_string())
        })
        .unwrap_or(body);
    let snippet: String = parsed_msg.trim().chars().take(180).collect();
    (status, snippet)
}

pub(crate) fn is_private_or_restricted_ip(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(ipv4) => {
            let octets = ipv4.octets();
            if octets[0] == 169 && octets[1] == 254 {
                return true;
            }
            if octets[0] == 10 {
                return true;
            }
            if octets[0] == 172 && (16..=31).contains(&octets[1]) {
                return true;
            }
            if octets[0] == 192 && octets[1] == 168 {
                return true;
            }
            if octets[0] == 0 {
                return true;
            }
            if octets[0] == 100 && (64..=127).contains(&octets[1]) {
                return true;
            }
            if octets[0] == 198 && (octets[1] == 18 || octets[1] == 19) {
                return true;
            }
            if octets[0] >= 240 {
                return true;
            }
            if octets[0] == 127 {
                return true;
            }
            if ipv4.is_broadcast() || ipv4.is_multicast() {
                return true;
            }
            false
        }
        IpAddr::V6(ipv6) => {
            if let Some(v4) = ipv6.to_ipv4_mapped() {
                return is_private_or_restricted_ip(&IpAddr::V4(v4));
            }
            if ipv6.is_multicast() {
                return true;
            }
            let seg = ipv6.segments();
            if seg.iter().all(|&s| s == 0) {
                return true;
            }
            if seg[..7].iter().all(|&s| s == 0) && seg[7] == 1 {
                return true;
            }
            if (seg[0] & 0xffc0) == 0xfe80 {
                return true;
            }
            if (seg[0] & 0xfe00) == 0xfc00 {
                return true;
            }
            if seg[0] == 0x2001 && seg[1] == 0x0db8 {
                return true;
            }
            false
        }
    }
}

fn validate_ai_endpoint_url(raw_url: &str) -> Result<String, String> {
    let parsed = Url::parse(raw_url).map_err(|e| format!("Geçersiz URL formatı: {}", e))?;

    let scheme = parsed.scheme();
    if scheme != "http" && scheme != "https" {
        return Err("Yalnızca HTTP veya HTTPS protokolü desteklenir.".to_string());
    }

    let host_str = parsed
        .host_str()
        .ok_or_else(|| "URL ana makine adı (host) içermelidir.".to_string())?;
    let lower_host = host_str.to_lowercase();

    if lower_host == "metadata.google.internal"
        || lower_host.ends_with(".metadata.google.internal")
        || lower_host == "instance-data"
        || lower_host == "metadata.internal"
        || lower_host == "metadata.azure.com"
        || lower_host == "169.254.169.254"
    {
        return Err("Güvenlik İlkesi İhlali: Bulut sağlayıcı meta veri uç noktalarına (SSRF) erişim kesinlikle yasaktır.".to_string());
    }

    let is_localhost =
        lower_host == "localhost" || lower_host == "127.0.0.1" || lower_host == "::1";

    if !is_localhost && scheme != "https" {
        return Err("Güvenlik İlkesi: Yerel olmayan harici AI uç noktaları güvenli HTTPS protokolü kullanmalıdır.".to_string());
    }

    let port = parsed
        .port_or_known_default()
        .unwrap_or(if scheme == "https" { 443 } else { 80 });
    let socket_addr_str = format!("{}:{}", host_str, port);

    if !is_localhost {
        match socket_addr_str.to_socket_addrs() {
            Ok(addrs) => {
                let mut found = false;
                for sa in addrs {
                    found = true;
                    let ip = sa.ip();
                    if ip.is_loopback() {
                        return Err("Güvenlik İlkesi İhlali: Harici etki alanı yerel döngü (loopback) adresine çözümlenemez.".to_string());
                    } else if is_private_or_restricted_ip(&ip) {
                        return Err(format!(
                            "Güvenlik İlkesi İhlali: SSRF Koruması devrede. Yasaklı dahili/link-local IP adresi tespit edildi: {}",
                            ip
                        ));
                    }
                }
                if !found {
                    return Err(
                        "Güvenlik İlkesi İhlali: Alan adı geçerli bir IP adresine çözümlenemedi."
                            .to_string(),
                    );
                }
            }
            Err(e) => {
                return Err(format!(
                    "Güvenlik İlkesi İhlali: Alan adı DNS çözümlemesi başarısız: {}",
                    e
                ));
            }
        }
    }

    Ok(raw_url.to_string())
}

static PENDING_AGENT_ACTION: Mutex<Option<(String, String, Instant)>> = Mutex::new(None);

fn generate_agent_action_token(cmd: &str) -> String {
    let mut entropy = [0u8; 32];
    fill_secure_random_bytes(&mut entropy);
    let mut hasher = Sha256::new();
    hasher.update(entropy);
    hasher.update(cmd.as_bytes());
    let digest = hasher.finalize();
    let digest_bytes: &[u8] = &digest;
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut token = String::with_capacity(digest_bytes.len() * 2);
    for &b in digest_bytes {
        token.push(HEX[(b >> 4) as usize] as char);
        token.push(HEX[(b & 0x0f) as usize] as char);
    }

    let mut pending = PENDING_AGENT_ACTION
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    *pending = Some((token.clone(), cmd.to_string(), Instant::now()));

    token
}

fn build_local_ai_diagnostic_response(prompt: &str, mode: &str) -> AiResponse {
    let p_lower = prompt.to_lowercase();
    let base_info = read_ankora_base_files();
    let tele = collect_system_telemetry().unwrap_or(SystemTelemetry {
        os_name: base_info.pretty_name.clone(),
        kernel: "Linux 6.12 (Devuan Excalibur)".to_string(),
        init_system: "SysVinit (systemd-free)".to_string(),
        memory_used_mb: 512,
        memory_total_mb: 8192,
        cpu_cores: 4,
        uptime_seconds: 600,
        battery_percent: None,
        battery_status: None,
        cpu_percent: 5.0,
        disk_percent: Some(25),
        disk_used_gb: 8.0,
        disk_total_gb: 32.0,
    });
    let ram_pct = if tele.memory_total_mb > 0 {
        (tele.memory_used_mb * 100) / tele.memory_total_mb
    } else {
        0
    };
    let disk_pct = tele.disk_percent.unwrap_or(0) as u64;
    let uptime_mins = tele.uptime_seconds / 60;

    if p_lower.contains("doktor")
        || p_lower.contains("doctor")
        || p_lower.contains("onar")
        || p_lower.contains("sağlık")
        || mode == "doctor"
            && (p_lower.contains("tara")
                || p_lower.contains("kontrol")
                || p_lower.contains("durum"))
    {
        let cmd = "/usr/local/bin/ankora-doctor".to_string();
        let token = generate_agent_action_token(&cmd);
        return AiResponse {
            reply: format!(
                "Ankora Sistem Doktoru ön kontrolü tamamlandı:\n• İşletim Sistemi: {} ({})\n• Çekirdek: {}\n• Bellek Kullanımı: {} MB / {} MB (%{})\n• Kök Disk: {:.1} GB / {:.1} GB (%{})\n• Çalışma Süresi: {} dakika\n\nKırık paketleri, ağ servislerini, ZRAM takas alanını ve disk önbelleklerini kapsamlı denetlemek için aşağıdaki Sistem Doktoru eylemini onaylayabilirsiniz.",
                tele.os_name, tele.init_system, tele.kernel, tele.memory_used_mb, tele.memory_total_mb, ram_pct, tele.disk_used_gb, tele.disk_total_gb, disk_pct, uptime_mins
            ),
            has_action: true,
            action_command: Some(cmd),
            action_desc: Some("Ankora Sistem Doktoru kapsamlı sağlık taramasını çalıştır".to_string()),
            action_token: Some(token),
        };
    }

    if p_lower.contains("temizle")
        || p_lower.contains("önbellek")
        || p_lower.contains("cache")
        || p_lower.contains("çöp")
    {
        let cmd = "apt-get clean && rm -rf /tmp/*".to_string();
        let token = generate_agent_action_token(&cmd);
        return AiResponse {
            reply: format!(
                "Anlık Bellek Durumu: {} MB / {} MB (%{}).\nPaket önbelleklerini ve `/tmp` altındaki geçici dosyaları güvenli biçimde temizlemek için aşağıdaki eylemi onaylayabilirsiniz.",
                tele.memory_used_mb, tele.memory_total_mb, ram_pct
            ),
            has_action: true,
            action_command: Some(cmd),
            action_desc: Some("Sistem ve geçici dosya önbelleklerini temizle".to_string()),
            action_token: Some(token),
        };
    }

    if p_lower.contains("süreç")
        || p_lower.contains("işlem")
        || p_lower.contains("process")
        || p_lower.contains("cpu")
        || p_lower.contains("işlemci")
        || p_lower.contains("yavaş")
    {
        let cmd = "top -b -n 1".to_string();
        let token = generate_agent_action_token(&cmd);
        return AiResponse {
            reply: format!(
                "İşlemci Analizi:\n• Çekirdek Sayısı: {} Çekirdek\n• Anlık CPU Yükü: %{:.1}\n• Bellek Kullanımı: {} MB / {} MB (%{})\n\nEn çok kaynak tüketen süreçlerin anlık dökümünü almak için aşağıdaki komutu onaylayabilirsiniz.",
                tele.cpu_cores, tele.cpu_percent, tele.memory_used_mb, tele.memory_total_mb, ram_pct
            ),
            has_action: true,
            action_command: Some(cmd),
            action_desc: Some("Anlık süreç ve CPU kullanım tablosunu listele".to_string()),
            action_token: Some(token),
        };
    }

    if p_lower.contains("zram")
        || p_lower.contains("takas")
        || p_lower.contains("swap")
        || p_lower.contains("bellek")
        || p_lower.contains("ram")
    {
        let cmd = "free -h".to_string();
        let token = generate_agent_action_token(&cmd);
        return AiResponse {
            reply: format!(
                "Bellek ve ZRAM Telemetrisi:\n• Kullanılan RAM: {} MB / {} MB (%{})\n• Mimari: SysVinit ZRAM Sıkıştırmalı Takas Havuzu\n\nFiziksel RAM ve ZRAM takas alanı ayrıntılarını görmek için aşağıdaki komutu çalıştırabilirsiniz.",
                tele.memory_used_mb, tele.memory_total_mb, ram_pct
            ),
            has_action: true,
            action_command: Some(cmd),
            action_desc: Some("RAM ve ZRAM takas tablolarını görüntüle (free -h)".to_string()),
            action_token: Some(token),
        };
    }

    if p_lower.contains("disk")
        || p_lower.contains("depolama")
        || p_lower.contains("alan")
        || p_lower.contains("bölüm")
        || p_lower.contains("lsblk")
    {
        let cmd = "df -h / && free -m".to_string();
        let token = generate_agent_action_token(&cmd);
        return AiResponse {
            reply: format!(
                "Depolama ve Bellek Özeti:\n• Kök Dosya Sistemi: {:.1} GB kullanılan / {:.1} GB toplam (%{})\n• RAM Kullanımı: {} MB / {} MB (%{})\n\nDetaylı bağlama noktası ve blok cihaz tablosunu almak için aşağıdaki eylemi onaylayabilirsiniz.",
                tele.disk_used_gb, tele.disk_total_gb, disk_pct, tele.memory_used_mb, tele.memory_total_mb, ram_pct
            ),
            has_action: true,
            action_command: Some(cmd),
            action_desc: Some("Disk ve bellek doluluk raporunu sorgula".to_string()),
            action_token: Some(token),
        };
    }

    if p_lower.contains("donanım")
        || p_lower.contains("hardware")
        || p_lower.contains("çekirdek")
        || p_lower.contains("kernel")
        || p_lower.contains("mimari")
    {
        let cmd = "lscpu".to_string();
        let token = generate_agent_action_token(&cmd);
        return AiResponse {
            reply: format!(
                "Donanım ve Çekirdek Bilgisi:\n• Dağıtım: {}\n• Çekirdek: {}\n• Init Sistemi: {}\n• Mantıksal Çekirdek: {}\n\nDetaylı işlemci mimarisi ve bayraklarını incelemek için `lscpu` eylemini çalıştırabilirsiniz.",
                tele.os_name, tele.kernel, tele.init_system, tele.cpu_cores
            ),
            has_action: true,
            action_command: Some(cmd),
            action_desc: Some("İşlemci ve donanım mimarisi detaylarını görüntüle (lscpu)".to_string()),
            action_token: Some(token),
        };
    }

    if p_lower.contains("ağ")
        || p_lower.contains("wifi")
        || p_lower.contains("internet")
        || p_lower.contains("ip")
        || p_lower.contains("dns")
    {
        let net = get_network_info_blocking();
        return AiResponse {
            reply: format!(
                "Ağ Bağlantı Durumu:\n• Aktif Arayüz: {}\n• Yerel IP Adresi: {}/{}\n• Ağ Geçidi: {}\n• DNS Sunucusu: {}\n• Bağlantı: {}\n\nKablosuz ağ taraması veya MEB sertifikası kurulumu için Sistem Ayarları > Ağ & Kablosuz veya Uygulama Mağazası > MEB Sertifikası aracını kullanabilirsiniz.",
                net.interface, net.ip, net.prefix, net.gateway, net.dns.join(", "), if net.connected { "Aktif" } else { "Çevrimdışı" }
            ),
            has_action: false,
            action_command: None,
            action_desc: None,
            action_token: None,
        };
    }

    if p_lower.contains("ekranımda")
        || p_lower.contains("ekranimda")
        || p_lower.contains("ne görüyorsun")
        || p_lower.contains("bak ve anlat")
    {
        let mut wins_summary = String::new();
        #[cfg(target_os = "linux")]
        {
            if let Ok(out) = Command::new("wmctrl").arg("-l").output() {
                if out.status.success() {
                    let mut lines = Vec::new();
                    for l in String::from_utf8_lossy(&out.stdout).lines() {
                        let t = l.trim();
                        if !t.is_empty() && lines.len() < 8 {
                            lines.push(format!("• {}", t));
                        }
                    }
                    if !lines.is_empty() {
                        wins_summary = format!("\nAçık X11 Pencereleri:\n{}", lines.join("\n"));
                    }
                }
            }
        }
        return AiResponse {
            reply: format!(
                "Ekran ve Oturum Görünümü:\n• İşletim Sistemi: {} | Çekirdek: {}\n• RAM: {} MB / {} MB (%{}) | CPU Yükü: %{:.1}{}\n\nNot: Piksel düzeyinde görsel analiz için Ankora AI Ayarları'ndan görüntü destekli bir model (Gemini, OpenAI, OpenRouter veya Ollama vision/llava) bağlayabilirsiniz.",
                tele.os_name,
                tele.kernel,
                tele.memory_used_mb,
                tele.memory_total_mb,
                ram_pct,
                tele.cpu_percent,
                wins_summary
            ),
            has_action: false,
            action_command: None,
            action_desc: None,
            action_token: None,
        };
    }

    if p_lower.contains("durum")
        || p_lower.contains("özet")
        || p_lower.contains("rapor")
        || p_lower.contains("analiz")
    {
        let cmd = "df -h / && free -m".to_string();
        let token = generate_agent_action_token(&cmd);
        return AiResponse {
            reply: format!(
                "Ankora Linux {} Canlı Sistem Raporu:\n• Sistem: {} ({})\n• Çekirdek: {}\n• CPU: {} Çekirdek (Yük: %{:.1})\n• RAM: {} MB / {} MB (%{})\n• Disk: {:.1} GB / {:.1} GB (%{})\n• Çalışma Süresi: {} dk\n\nAyrıntılı disk ve bellek çıktısı için aşağıdaki komutu onaylayabilirsiniz.",
                base_info.version, tele.os_name, tele.init_system, tele.kernel, tele.cpu_cores, tele.cpu_percent, tele.memory_used_mb, tele.memory_total_mb, ram_pct, tele.disk_used_gb, tele.disk_total_gb, disk_pct, uptime_mins
            ),
            has_action: true,
            action_command: Some(cmd),
            action_desc: Some("Disk ve bellek durumunu sorgula".to_string()),
            action_token: Some(token),
        };
    }

    AiResponse {
        reply: format!(
            "Ankora Yerel Tanılama Motoru ({} modu) aktif.\n\nAnlık Sistem Telemetrisi:\n• Sistem: {} | {}\n• Bellek: {} MB / {} MB (%{}) | CPU: %{:.1} ({} çekirdek)\n• Disk: {:.1} GB / {:.1} GB (%{})\n\nSorgunuz: \"{}\"\n• Sistem sağlığı ve onarım için: \"Sistem doktoru taraması yap\"\n• Önbellek ve geçici dosya temizliği için: \"Önbelleği temizle\"\n• Süreç ve RAM analizi için: \"RAM ve ZRAM durumu\" veya \"CPU süreçlerini göster\"\n• Bulut veya yerel LLM kullanmak için üstteki 'API Ayarları' düğmesinden Ollama, Gemini, Groq, OpenAI veya OpenRouter yapılandırabilirsiniz.",
            mode.to_uppercase(),
            tele.os_name,
            tele.kernel,
            tele.memory_used_mb,
            tele.memory_total_mb,
            ram_pct,
            tele.cpu_percent,
            tele.cpu_cores,
            tele.disk_used_gb,
            tele.disk_total_gb,
            disk_pct,
            prompt
        ),
        has_action: false,
        action_command: None,
        action_desc: None,
        action_token: None,
    }
}

#[tauri::command]
#[allow(non_snake_case)]
pub async fn query_local_ai(
    prompt: String,
    provider: Option<String>,
    endpoint: Option<String>,
    api_key: Option<String>,
    model: Option<String>,
    agent_mode: Option<String>,
    imageB64: Option<String>,
    image_b64: Option<String>,
    history: Option<Vec<AiHistoryTurn>>,
) -> Result<AiResponse, String> {
    let raw_img = imageB64.or(image_b64).unwrap_or_default();
    let trimmed_img = raw_img.trim();
    if trimmed_img.len() > MAX_AI_IMAGE_B64_BYTES {
        return Err("Güvenlik/Bellek Sınırı: Görüntü verisi 12 MB üst sınırını aşıyor.".to_string());
    }
    let img_b64 = if trimmed_img.is_empty() {
        None
    } else {
        Some(trimmed_img.to_string())
    };
    let prov = provider
        .unwrap_or_else(|| "ollama".to_string())
        .to_lowercase();
    let clean_model = model
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty());
    let mode = agent_mode
        .unwrap_or_else(|| "sysadmin".to_string())
        .to_lowercase();

    let desktop_session = std::env::var("XDG_CURRENT_DESKTOP")
        .or_else(|_| std::env::var("DESKTOP_SESSION"))
        .unwrap_or_else(|_| "AyazDE".to_string());
    let tele_summary = if let Ok(t) = collect_system_telemetry() {
        format!(
            "[Sistem Özeti: {} | Masaüstü: {} | {} | {} | RAM: {}/{} MB | CPU: {} çekirdek (%{:.1}) | Disk: {:.1}/{:.1} GB]",
            t.os_name, desktop_session, t.kernel, t.init_system, t.memory_used_mb, t.memory_total_mb, t.cpu_cores, t.cpu_percent, t.disk_used_gb, t.disk_total_gb
        )
    } else {
        let base_info = read_ankora_base_files();
        format!(
            "[Sistem Özeti: {} | Masaüstü: {} | SysVinit]",
            base_info.pretty_name, desktop_session
        )
    };

    let base_sys_prompt = match mode.as_str() {
        "doctor" => {
            "Sen Ankora Linux (Devuan Excalibur, SysVinit; Ayaz DE, Xfce ve KDE Plasma 6 oturumları) Sistem Doktoru ve arıza giderme asistanısın. \
            Bozuk paketler, ZRAM takas alanı, disk doluluğu, X11/LightDM/Openbox/Xfce/KDE/WebKitGTK oturumu ve ağ sorunlarını sade, doğal Türkçeyle teşhis et; uzun çizgi ve süslü dolgu ifadeler kullanma. \
            Bir komut yürütülmesi gerekiyorsa yanıtının sonuna tam olarak şu biçimde bir eylem etiketi ekle: \
            <<<ACTION:{\"command\":\"izin_verilen_komut\",\"desc\":\"Eylemin açıklaması\"}>>> \
            İzin verilen komutlar: /usr/local/bin/ankora-doctor, apt-get clean && rm -rf /tmp/*, df -h / && free -m, df -h /, free -h, swapon --show, ip -br addr, lscpu, lsblk, ps aux, top -b -n 1, uptime, uname -a, sync."
        }
        "developer" => {
            "Sen Ankora Linux (Devuan Excalibur; Ayaz DE, Xfce ve KDE Plasma 6) geliştirici ve terminal asistanısın. \
            Bash betikleri, paket derleme, Rust/C geliştirme, ankora-export-xfce / ankora-export-kde araçları ve paket yönetimi konularında net, doğal Türkçeyle yardımcı ol. \
            Bir komut yürütülmesi gerekiyorsa yanıtının sonuna tam olarak şu biçimde bir eylem etiketi ekle: \
            <<<ACTION:{\"command\":\"izin_verilen_komut\",\"desc\":\"Eylemin açıklaması\"}>>> \
            İzin verilen komutlar: /usr/local/bin/ankora-doctor, apt-get clean && rm -rf /tmp/*, df -h / && free -m, df -h /, free -h, swapon --show, ip -br addr, lscpu, lsblk, ps aux, top -b -n 1, uptime, uname -a, sync."
        }
        "general" => {
            "Sen Ankora Linux (Ayaz DE, Xfce ve KDE Plasma 6) sistem asistanısın. \
            Kullanıcının sorularını sade, doğru ve doğal Türkçeyle yanıtla; uzun çizgi ve kalıp dolgu cümleler kullanma. \
            Gerekirse şu izinli sistem komutlarından birini ekleyebilirsin: \
            <<<ACTION:{\"command\":\"izin_verilen_komut\",\"desc\":\"Eylemin açıklaması\"}>>> \
            (İzin verilen: /usr/local/bin/ankora-doctor, df -h / && free -m, df -h /, free -h, swapon --show, ip -br addr, lscpu, lsblk, ps aux, top -b -n 1, uptime, uname -a, apt-get clean && rm -rf /tmp/*, sync)."
        }
        _ => {
            "Sen Ankora Linux (Devuan Excalibur; Ayaz DE, Xfce ve KDE Plasma 6) yerel sistem bakım asistanısın. \
            Kullanıcıya kısa, net ve doğal Türkçeyle yanıt ver; aktif oturumu (Ayaz DE, Xfce veya KDE Plasma 6) dikkate al. \
            Kullanıcının isteği sistem bakımı, telemetri sorgusu veya temizlik gerektiriyorsa \
            yanıtının sonuna tam olarak şu biçimde bir eylem etiketi ekle: \
            <<<ACTION:{\"command\":\"izin_verilen_komut\",\"desc\":\"Eylemin açıklaması\"}>>> \
            İzin verilen komutlar: /usr/local/bin/ankora-doctor, apt-get clean && rm -rf /tmp/*, df -h / && free -m, df -h /, free -h, swapon --show, ip -br addr, lscpu, lsblk, ps aux, top -b -n 1, uptime, uname -a, sync. \
            İzin listesi dışında komut üretme."
        }
    };
    let sys_prompt = if img_b64.is_some() {
        format!(
            "{}\n{}\n[Kullanıcı güncel bir ekran karesi paylaştı; soruyu görüntüyle birlikte değerlendir.]",
            base_sys_prompt, tele_summary
        )
    } else {
        format!("{}\n{}", base_sys_prompt, tele_summary)
    };

    let resolved_key = match api_key {
        Some(ref k) if !k.trim().is_empty() => k.trim().to_string(),
        _ => {
            let map = load_credentials();
            map.get(&prov).cloned().unwrap_or_default()
        }
    };

    let timeout_secs = if prov == "ollama" { 120 } else { 45 };
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| e.to_string())?;

    let parse_action_from_text =
        |text: &str| -> (String, bool, Option<String>, Option<String>, Option<String>) {
            if let Some(start_idx) = text.find("<<<ACTION:") {
                if let Some(end_idx) = text[start_idx..].find(">>>") {
                    let inner = text[start_idx + 10..start_idx + end_idx].trim();
                    let clean_reply = text[..start_idx].trim().to_string();
                    let mut proposed_cmd = String::new();
                    let mut desc_opt: Option<String> = None;

                    if inner.starts_with('{') {
                        if let Ok(action_val) = serde_json::from_str::<serde_json::Value>(inner) {
                            proposed_cmd = action_val["command"]
                                .as_str()
                                .unwrap_or("")
                                .trim()
                                .to_string();
                            desc_opt = action_val["desc"].as_str().map(|s| s.to_string());
                        }
                    } else if let Some(pipe_idx) = inner.find('|') {
                        proposed_cmd = inner[..pipe_idx].trim().to_string();
                        let desc = inner[pipe_idx + 1..].trim().to_string();
                        if !desc.is_empty() {
                            desc_opt = Some(desc);
                        }
                    }

                    if !proposed_cmd.is_empty()
                        && ALLOWED_AGENT_ACTIONS.contains(&proposed_cmd.as_str())
                    {
                        let token = generate_agent_action_token(&proposed_cmd);
                        return (clean_reply, true, Some(proposed_cmd), desc_opt, Some(token));
                    }
                    let after = text[start_idx + end_idx + 3..].trim();
                    let stripped = if after.is_empty() {
                        clean_reply
                    } else if clean_reply.is_empty() {
                        after.to_string()
                    } else {
                        format!("{}\n{}", clean_reply, after)
                    };
                    return (stripped, false, None, None, None);
                }
            }
            (text.to_string(), false, None, None, None)
        };

    let recent_history: Vec<(String, String)> = history
        .unwrap_or_default()
        .into_iter()
        .filter(|h| !h.text.trim().is_empty())
        .rev()
        .take(6)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|h| {
            let trimmed: String = h.text.trim().chars().take(800).collect();
            (h.role.to_lowercase(), trimmed)
        })
        .collect();

    // 1. OLLAMA (Yalnızca yerel IP / localhost; sıkı URL doğrulaması)
    if prov == "ollama" {
        let raw_url = endpoint.unwrap_or_else(|| "http://127.0.0.1:11434/api/generate".to_string());
        let validated_ollama = validate_ollama_endpoint(&raw_url)?;
        let url = validated_ollama.to_string();
        let ai_model = clean_model
            .clone()
            .unwrap_or_else(|| detect_ai_hardware_profile().recommended_model);
        let model_low = ai_model.to_lowercase();
        let is_vision_model = model_low.contains("vl")
            || model_low.contains("vision")
            || model_low.contains("llava")
            || model_low.contains("moondream")
            || model_low.contains("minicpm")
            || model_low.contains("bakllava")
            || model_low.contains("gemma3");
        let history_ctx = if recent_history.is_empty() {
            String::new()
        } else {
            let mut buf = String::from("\n\nSon konuşma geçmişi:\n");
            for (r, t) in &recent_history {
                let who = if r == "user" { "Kullanıcı" } else { "Ankora AI" };
                buf.push_str(&format!("{}: {}\n", who, t));
            }
            buf
        };
        let mut payload = serde_json::json!({
            "model": ai_model,
            "prompt": format!("{}{}\n\nKullanıcı: {}", sys_prompt, history_ctx, prompt),
            "stream": false,
            "keep_alive": "3m"
        });
        let vision_b64 = if is_vision_model {
            img_b64.as_deref()
        } else {
            None
        };
        if let Some(b64) = vision_b64 {
            payload["images"] = serde_json::json!([b64]);
        }

        match client.post(&url).json(&payload).send().await {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(json_data) = resp.json::<serde_json::Value>().await {
                    let raw_reply = json_data["response"].as_str().unwrap_or("").to_string();
                    let (reply, has_action, action_command, action_desc, action_token) =
                        parse_action_from_text(&raw_reply);
                    return Ok(AiResponse {
                        reply,
                        has_action,
                        action_command,
                        action_desc,
                        action_token,
                    });
                }
            }
            Ok(resp) => {
                let (status, detail) = extract_api_error_detail(resp).await;
                if status == reqwest::StatusCode::NOT_FOUND {
                    return Err(format!(
                        "Ollama üzerinde '{}' modeli yüklü değil. Modeli indirin veya kurulu bir model seçin ({}).",
                        ai_model, detail
                    ));
                }
                return Err(format!("Ollama hatası (HTTP {}): {}", status, detail));
            }
            Err(_) => {
                // Ollama servisi kapalıysa yerel tanılama motoruna güvenli geri düşüş yapılır
            }
        }
    }
    // 2. GOOGLE GEMINI / ANTIGRAVITY BYOK (Resmi Güvenli Endpoint veya Yerel Gateway)
    else if prov == "gemini" || (prov == "antigravity" && endpoint.as_deref().map(str::trim).unwrap_or("").is_empty()) {
        let effective_key = if !resolved_key.is_empty() {
            resolved_key.clone()
        } else if prov == "antigravity" {
            let map = load_credentials();
            map.get("gemini").cloned().unwrap_or_default()
        } else {
            String::new()
        };
        if effective_key.is_empty() {
            return Err(if prov == "antigravity" {
                "Antigravity / Gemini için kendi API anahtarınızı veya yerel ağ geçidi adresinizi API Ayarları'ndan ekleyin.".to_string()
            } else {
                "Google Gemini API anahtarı bulunamadı. Lütfen API Ayarları panelinden anahtarınızı kaydedin.".to_string()
            });
        }
        let ai_model = clean_model
            .clone()
            .map(|m| m.strip_prefix("models/").unwrap_or(&m).to_string())
            .unwrap_or_else(|| "gemini-2.5-flash".to_string());
        if ai_model.is_empty()
            || ai_model.contains("..")
            || !ai_model
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-._".contains(c))
        {
            return Err("Geçersiz model adı.".to_string());
        }
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
            ai_model
        );
        let mut parts = vec![serde_json::json!({
            "text": prompt
        })];
        if let Some(ref b64) = img_b64 {
            parts.push(serde_json::json!({
                "inline_data": {
                    "mime_type": "image/png",
                    "data": b64
                }
            }));
        }
        let mut contents: Vec<serde_json::Value> = Vec::new();
        for (r, t) in &recent_history {
            let role = if r == "user" { "user" } else { "model" };
            contents.push(serde_json::json!({
                "role": role,
                "parts": [{ "text": t }]
            }));
        }
        contents.push(serde_json::json!({
            "role": "user",
            "parts": parts
        }));
        let payload = serde_json::json!({
            "system_instruction": {
                "parts": [{ "text": sys_prompt }]
            },
            "contents": contents
        });

        match client
            .post(&url)
            .header("x-goog-api-key", effective_key.as_str())
            .json(&payload)
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(json_data) = resp.json::<serde_json::Value>().await {
                    let text = json_data["candidates"][0]["content"]["parts"][0]["text"]
                        .as_str()
                        .unwrap_or("")
                        .to_string();
                    let (reply, has_action, action_command, action_desc, action_token) =
                        parse_action_from_text(&text);
                    return Ok(AiResponse {
                        reply,
                        has_action,
                        action_command,
                        action_desc,
                        action_token,
                    });
                }
            }
            Ok(resp) => {
                let (status, detail) = extract_api_error_detail(resp).await;
                let suffix = if detail.is_empty() {
                    "API anahtarını veya model adını kontrol edin.".to_string()
                } else {
                    detail
                };
                return Err(format!("Gemini API Hatası (HTTP {}): {}", status, suffix));
            }
            Err(e) => return Err(format!("Gemini bağlantı hatası: {}", e)),
        }
    }
    // 2.5 ANTHROPIC CLAUDE (/v1/messages)
    else if prov == "anthropic" {
        if resolved_key.is_empty() {
            return Err("Anthropic API anahtarı bulunamadı. Lütfen API Ayarları panelinden anahtarınızı kaydedin.".to_string());
        }
        let ai_model = clean_model
            .clone()
            .unwrap_or_else(|| "claude-sonnet-4-20250514".to_string());
        let user_content = if let Some(ref b64) = img_b64 {
            serde_json::json!([
                {
                    "type": "image",
                    "source": {
                        "type": "base64",
                        "media_type": "image/png",
                        "data": b64
                    }
                },
                { "type": "text", "text": prompt }
            ])
        } else {
            serde_json::json!(prompt)
        };
        let mut messages: Vec<serde_json::Value> = Vec::new();
        for (r, t) in &recent_history {
            let role = if r == "user" { "user" } else { "assistant" };
            if messages.is_empty() && role != "user" {
                continue;
            }
            if let Some(last) = messages.last() {
                if last["role"].as_str() == Some(role) {
                    messages.pop();
                }
            }
            messages.push(serde_json::json!({ "role": role, "content": t }));
        }
        if let Some(last) = messages.last() {
            if last["role"].as_str() == Some("user") {
                messages.pop();
            }
        }
        messages.push(serde_json::json!({ "role": "user", "content": user_content }));

        let payload = serde_json::json!({
            "model": ai_model,
            "max_tokens": 2048,
            "system": sys_prompt,
            "messages": messages
        });

        match client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", resolved_key.as_str())
            .header("anthropic-version", "2023-06-01")
            .json(&payload)
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(json_data) = resp.json::<serde_json::Value>().await {
                    let text = json_data["content"]
                        .as_array()
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|item| item["text"].as_str())
                                .collect::<Vec<_>>()
                                .join("\n")
                        })
                        .unwrap_or_default();
                    let (reply, has_action, action_command, action_desc, action_token) =
                        parse_action_from_text(&text);
                    return Ok(AiResponse {
                        reply,
                        has_action,
                        action_command,
                        action_desc,
                        action_token,
                    });
                }
            }
            Ok(resp) => {
                let (status, detail) = extract_api_error_detail(resp).await;
                let suffix = if detail.is_empty() {
                    "API anahtarını veya model adını kontrol edin.".to_string()
                } else {
                    detail
                };
                return Err(format!("Anthropic API Hatası (HTTP {}): {}", status, suffix));
            }
            Err(e) => return Err(format!("Anthropic bağlantı hatası: {}", e)),
        }
    }
    // 3. OPENAI / GROQ / OPENROUTER / CUSTOM (SSRF ve Redirect Korumalı)
    else {
        let (url, default_model) = match prov.as_str() {
            "openai" => (
                "https://api.openai.com/v1/chat/completions".to_string(),
                "gpt-4o-mini".to_string(),
            ),
            "groq" => (
                "https://api.groq.com/openai/v1/chat/completions".to_string(),
                "llama-3.3-70b-versatile".to_string(),
            ),
            "openrouter" => (
                "https://openrouter.ai/api/v1/chat/completions".to_string(),
                "anthropic/claude-3.5-sonnet".to_string(),
            ),
            _ => {
                let custom_url = endpoint
                    .unwrap_or_else(|| "http://127.0.0.1:8000/v1/chat/completions".to_string());
                let validated_url = validate_ai_endpoint_url(&custom_url)?;
                (validated_url, "default".to_string())
            }
        };
        let ai_model = clean_model.unwrap_or(default_model);

        let mut req = client.post(&url);
        if !resolved_key.is_empty() {
            req = req.header("Authorization", format!("Bearer {}", resolved_key));
        } else if prov != "custom" && prov != "antigravity" {
            return Err(format!("{} API anahtarı tanımlanmadı. Lütfen API Ayarları panelinden anahtarınızı kaydedin.", prov.to_uppercase()));
        }

        let vision_b64 = if prov == "openai" || prov == "openrouter" || prov == "antigravity" {
            img_b64.as_deref()
        } else {
            None
        };
        let user_content = if let Some(b64) = vision_b64 {
            let data_url = format!("data:image/png;base64,{}", b64);
            serde_json::json!([
                {"type": "text", "text": prompt},
                {"type": "image_url", "image_url": {"url": data_url}}
            ])
        } else {
            serde_json::json!(prompt)
        };

        let mut messages = vec![serde_json::json!({"role": "system", "content": sys_prompt})];
        for (r, t) in &recent_history {
            let role = if r == "user" { "user" } else { "assistant" };
            messages.push(serde_json::json!({"role": role, "content": t}));
        }
        messages.push(serde_json::json!({"role": "user", "content": user_content}));

        let payload = serde_json::json!({
            "model": ai_model,
            "messages": messages,
            "temperature": 0.3
        });

        match req.json(&payload).send().await {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(json_data) = resp.json::<serde_json::Value>().await {
                    let text = json_data["choices"][0]["message"]["content"]
                        .as_str()
                        .unwrap_or("")
                        .to_string();
                    let (reply, has_action, action_command, action_desc, action_token) =
                        parse_action_from_text(&text);
                    return Ok(AiResponse {
                        reply,
                        has_action,
                        action_command,
                        action_desc,
                        action_token,
                    });
                }
            }
            Ok(resp) => {
                let (status, detail) = extract_api_error_detail(resp).await;
                let suffix = if detail.is_empty() {
                    "API anahtarı veya servis adresi doğrulanamadı.".to_string()
                } else {
                    detail
                };
                return Err(format!(
                    "API Servis Hatası (HTTP {}): {}",
                    status,
                    suffix
                ));
            }
            Err(e) => {
                if prov != "ollama" {
                    return Err(format!(
                        "{} servisine bağlanılamadı: {}",
                        prov.to_uppercase(),
                        e
                    ));
                }
            }
        }
    }

    Ok(build_local_ai_diagnostic_response(&prompt, &mode))
}

#[tauri::command]
pub async fn fetch_ai_models(
    provider: String,
    api_key: Option<String>,
    endpoint: Option<String>,
) -> Result<Vec<AiModelInfo>, String> {
    let prov = provider.trim().to_lowercase();
    let resolved_key = match api_key {
        Some(ref k) if !k.trim().is_empty() => k.trim().to_string(),
        _ => {
            let map = load_credentials();
            map.get(&prov).cloned().unwrap_or_default()
        }
    };

    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;

    if prov == "ollama" {
        let base = endpoint
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("http://127.0.0.1:11434/api/generate");
        let parsed = validate_ollama_endpoint(base)?;
        let port = parsed.port().unwrap_or(11434);
        let tags_url = format!("{}://{}:{}/api/tags", parsed.scheme(), parsed.host_str().unwrap_or("127.0.0.1"), port);
        let resp = client
            .get(&tags_url)
            .send()
            .await
            .map_err(|e| format!("Ollama servisine ulaşılamadı: {}", e))?;
        if !resp.status().is_success() {
            let (status, detail) = extract_api_error_detail(resp).await;
            return Err(format!("Ollama model listesi hatası (HTTP {}): {}", status, detail));
        }
        let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        let models = json["models"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|m| m["name"].as_str())
                    .map(|name| AiModelInfo {
                        id: name.to_string(),
                        label: name.to_string(),
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        return Ok(models);
    }

    if prov == "gemini" || (prov == "antigravity" && endpoint.as_deref().map(str::trim).unwrap_or("").is_empty()) {
        let effective_key = if !resolved_key.is_empty() {
            resolved_key.clone()
        } else if prov == "antigravity" {
            let map = load_credentials();
            map.get("gemini").cloned().unwrap_or_default()
        } else {
            String::new()
        };
        if effective_key.is_empty() {
            return Err("Modelleri listelemek için kendi Gemini / Antigravity API anahtarınızı girin.".to_string());
        }
        let resp = client
            .get("https://generativelanguage.googleapis.com/v1beta/models?pageSize=100")
            .header("x-goog-api-key", effective_key.as_str())
            .send()
            .await
            .map_err(|e| format!("Gemini bağlantı hatası: {}", e))?;
        if !resp.status().is_success() {
            let (status, detail) = extract_api_error_detail(resp).await;
            return Err(format!("Gemini model listesi hatası (HTTP {}): {}", status, detail));
        }
        let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        let mut models: Vec<AiModelInfo> = Vec::new();
        if let Some(arr) = json["models"].as_array() {
            for m in arr {
                let raw_name = m["name"].as_str().unwrap_or("").trim();
                let id = raw_name.strip_prefix("models/").unwrap_or(raw_name);
                if id.is_empty() {
                    continue;
                }
                let supports_generate = m["supportedGenerationMethods"]
                    .as_array()
                    .map(|methods| methods.iter().any(|v| v.as_str() == Some("generateContent")))
                    .unwrap_or(true);
                if !supports_generate {
                    continue;
                }
                let disp = m["displayName"].as_str().unwrap_or("").trim();
                let label = if disp.is_empty() || disp.eq_ignore_ascii_case(id) {
                    id.to_string()
                } else {
                    format!("{} ({})", disp, id)
                };
                models.push(AiModelInfo {
                    id: id.to_string(),
                    label,
                });
            }
        }
        return Ok(models);
    }

    if prov == "anthropic" {
        if resolved_key.is_empty() {
            return Err("Anthropic modellerini listelemek için API anahtarı gerekir.".to_string());
        }
        let resp = client
            .get("https://api.anthropic.com/v1/models?limit=100")
            .header("x-api-key", resolved_key.as_str())
            .header("anthropic-version", "2023-06-01")
            .send()
            .await
            .map_err(|e| format!("Anthropic bağlantı hatası: {}", e))?;
        if !resp.status().is_success() {
            let (status, detail) = extract_api_error_detail(resp).await;
            return Err(format!("Anthropic model listesi hatası (HTTP {}): {}", status, detail));
        }
        let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        let mut models: Vec<AiModelInfo> = Vec::new();
        if let Some(arr) = json["data"].as_array() {
            for m in arr {
                let id = m["id"].as_str().unwrap_or("").trim();
                if id.is_empty() {
                    continue;
                }
                let disp = m["display_name"].as_str().unwrap_or("").trim();
                let label = if disp.is_empty() || disp.eq_ignore_ascii_case(id) {
                    id.to_string()
                } else {
                    format!("{} ({})", disp, id)
                };
                models.push(AiModelInfo {
                    id: id.to_string(),
                    label,
                });
            }
        }
        return Ok(models);
    }

    let models_url = match prov.as_str() {
        "openai" => "https://api.openai.com/v1/models".to_string(),
        "groq" => "https://api.groq.com/openai/v1/models".to_string(),
        "openrouter" => "https://openrouter.ai/api/v1/models".to_string(),
        "custom" | "antigravity" => {
            let raw = endpoint
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("http://127.0.0.1:8000/v1/chat/completions");
            let trimmed = raw
                .trim_end_matches('/')
                .trim_end_matches("/chat/completions")
                .trim_end_matches("/completions")
                .trim_end_matches("/responses");
            let candidate = if trimmed.ends_with("/models") {
                trimmed.to_string()
            } else {
                format!("{}/models", trimmed)
            };
            validate_ai_endpoint_url(&candidate)?
        }
        _ => return Err(format!("Model listeleme için desteklenmeyen sağlayıcı: {}", prov)),
    };

    if resolved_key.is_empty() && prov != "custom" && prov != "antigravity" {
        return Err(format!("{} modellerini listelemek için API anahtarı gerekir.", prov.to_uppercase()));
    }

    let mut req = client.get(&models_url);
    if !resolved_key.is_empty() {
        req = req.header("Authorization", format!("Bearer {}", resolved_key));
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("{} model listesi alınamadı: {}", prov.to_uppercase(), e))?;
    if !resp.status().is_success() {
        let (status, detail) = extract_api_error_detail(resp).await;
        return Err(format!("{} model listesi hatası (HTTP {}): {}", prov.to_uppercase(), status, detail));
    }

    let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let raw_arr = json["data"]
        .as_array()
        .or_else(|| json["models"].as_array());
    let mut models: Vec<AiModelInfo> = Vec::new();
    let mut fallback_models: Vec<AiModelInfo> = Vec::new();
    if let Some(arr) = raw_arr {
        for m in arr.iter().take(250) {
            let id = m["id"]
                .as_str()
                .or_else(|| m["name"].as_str())
                .unwrap_or("")
                .trim();
            if id.is_empty() {
                continue;
            }
            let disp = m["name"].as_str().unwrap_or("").trim();
            let label = if disp.is_empty() || disp == id {
                id.to_string()
            } else {
                format!("{} ({})", disp, id)
            };
            let info = AiModelInfo {
                id: id.to_string(),
                label,
            };
            fallback_models.push(info.clone());
            let low = id.to_lowercase();
            let skip_openai_aux = prov == "openai"
                && (low.starts_with("whisper-")
                    || low.starts_with("tts-")
                    || low.starts_with("dall-e-")
                    || low.starts_with("text-embedding-")
                    || low.contains("moderation")
                    || low.contains("realtime-preview")
                    || low.contains("transcribe")
                    || low.contains("image-"));
            if !skip_openai_aux {
                models.push(info);
            }
        }
    }
    if models.is_empty() {
        models = fallback_models;
    }
    if prov != "openrouter" {
        models.sort_by(|a, b| a.id.cmp(&b.id));
    }
    Ok(models)
}

#[tauri::command]
pub async fn execute_agent_confirmed_action(command: String, token: String) -> Result<String, String> {
    let cmd_trimmed = command.trim();
    if !ALLOWED_AGENT_ACTIONS.contains(&cmd_trimmed) {
        return Err("Güvenlik İlkesi İhlali: Bu eylem önceden onaylanmış güvenlik politikası listesinde yer almıyor.".to_string());
    }

    let token_valid = {
        let mut pending = PENDING_AGENT_ACTION
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some((stored_token, stored_cmd, created_at)) = pending.take() {
            let is_match = constant_time_str_eq(&stored_token, token.trim())
                && stored_cmd == cmd_trimmed;
            let is_fresh = created_at.elapsed() <= Duration::from_secs(60);
            is_match && is_fresh
        } else {
            false
        }
    };

    if !token_valid {
        return Err("Yetkilendirme Hatası: Eylem onay token'ı geçersiz, eşleşmiyor veya 60 saniyelik geçerlilik süresi dolmuş.".to_string());
    }

    run_terminal_command(command).await
}

// ============================================================================
// Ankora 5.2 Spark — Sistem Asistanı (Doctor Açıklama, Çevrimdışı PDF/Metin
// Özetleme, Doğal Dil Ayar Bulucu) ve Çoklu Sağlayıcı / Antigravity BYOK Durumu
// ============================================================================

#[tauri::command]
pub async fn get_ai_providers_status() -> Result<serde_json::Value, String> {
    let creds = load_credentials();
    let hw = detect_ai_hardware_profile();
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(2))
        .build()
        .ok();
    let mut ollama_running = false;
    if let Some(c) = client {
        if let Ok(resp) = c.get("http://127.0.0.1:11434/api/tags").send().await {
            ollama_running = resp.status().is_success();
        }
    }
    let cli_in_path = |bin: &str| -> bool {
        Command::new("which")
            .arg(bin)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    };
    let agy_cli_installed = cli_in_path("agy") || cli_in_path("antigravity");
    let has_key = |k: &str| creds.get(k).map(|v| !v.trim().is_empty()).unwrap_or(false);

    Ok(serde_json::json!({
        "ollama_running": ollama_running,
        "agy_cli_installed": agy_cli_installed,
        "recommended_local_model": hw.recommended_model,
        "hardware_tier": hw.tier,
        "providers": {
            "ollama": { "configured": ollama_running, "local": true },
            "antigravity": { "configured": has_key("antigravity") || has_key("gemini") || agy_cli_installed, "local": false, "supports_byok": true },
            "gemini": { "configured": has_key("gemini"), "local": false, "supports_byok": true },
            "anthropic": { "configured": has_key("anthropic"), "local": false, "supports_byok": true },
            "openai": { "configured": has_key("openai"), "local": false, "supports_byok": true },
            "groq": { "configured": has_key("groq"), "local": false, "supports_byok": true },
            "openrouter": { "configured": has_key("openrouter"), "local": false, "supports_byok": true },
            "custom": { "configured": has_key("custom"), "local": false, "supports_byok": true }
        }
    }))
}

#[tauri::command]
pub async fn ai_explain_doctor(
    provider: Option<String>,
    endpoint: Option<String>,
    api_key: Option<String>,
    model: Option<String>,
) -> Result<AiResponse, String> {
    let raw_report = tauri::async_runtime::spawn_blocking(move || {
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
                t.os_name, t.init_system, t.kernel, t.memory_used_mb, t.memory_total_mb, t.disk_used_gb, t.disk_total_gb, t.cpu_percent, t.cpu_cores
            )
        } else {
            "Sistem doktoru çıktısı alınamadı.".to_string()
        }
    })
    .await
    .unwrap_or_else(|_| "Sistem doktoru çıktısı alınamadı.".to_string());

    let prompt = format!(
        "Aşağıdaki Ankora Sistem Doktoru çıktısını teknik terim kullanmadan sade Türkçeyle 3-5 maddede özetle; bir sorun varsa çözümünü tek cümleyle yaz:\n\n{}",
        raw_report
    );
    query_local_ai(
        prompt,
        provider,
        endpoint,
        api_key,
        model,
        Some("doctor".to_string()),
        None,
        None,
        None,
    )
    .await
}

#[tauri::command]
pub async fn ai_summarize_content(
    text: Option<String>,
    file_path: Option<String>,
    provider: Option<String>,
    endpoint: Option<String>,
    api_key: Option<String>,
    model: Option<String>,
) -> Result<AiResponse, String> {
    let content = if let Some(fp) = file_path.filter(|s| !s.trim().is_empty()) {
        let clean = fp.trim().to_string();
        tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
            let canon = std::fs::canonicalize(std::path::Path::new(&clean))
                .map_err(|_| "Özetlenecek dosya bulunamadı.".to_string())?;
            let canon_str = canon.to_string_lossy().to_string();
            let low = canon_str.to_lowercase();
            if SENSITIVE_FILE_PATTERNS.iter().any(|p| low.contains(p)) {
                return Err("Güvenlik İlkesi: Hassas sistem dosyaları özetlenemez.".to_string());
            }
            let ext = canon
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ext == "pdf" {
                #[cfg(target_os = "linux")]
                {
                    let out = Command::new("pdftotext")
                        .args(["-l", "8", "-q", &canon_str, "-"])
                        .output()
                        .map_err(|_| "PDF metin çıkarıcı (pdftotext) kurulu değil.".to_string())?;
                    if !out.status.success() {
                        return Err("PDF metni çıkarılamadı.".to_string());
                    }
                    let txt: String = String::from_utf8_lossy(&out.stdout)
                        .chars()
                        .take(12_000)
                        .collect();
                    if txt.trim().is_empty() {
                        return Err("PDF içinde seçilebilir metin bulunamadı.".to_string());
                    }
                    return Ok(txt);
                }
                #[cfg(not(target_os = "linux"))]
                {
                    return Err("PDF metin çıkarma yalnızca Linux oturumunda desteklenir.".to_string());
                }
            }
            let meta = std::fs::metadata(&canon).map_err(|e| e.to_string())?;
            if meta.len() > 256 * 1024 {
                return Err("Dosya 256 KB özetleme sınırını aşıyor.".to_string());
            }
            let raw = std::fs::read_to_string(&canon)
                .map_err(|_| "Dosya metin olarak okunamadı.".to_string())?;
            Ok(raw.chars().take(12_000).collect())
        })
        .await
        .map_err(|e| format!("Dosya özetleme hazırlık hatası: {}", e))??
    } else {
        let raw = text.unwrap_or_default().trim().to_string();
        if raw.is_empty() {
            return Err("Özetlenecek metin veya dosya yolu boş olamaz.".to_string());
        }
        raw.chars().take(12_000).collect()
    };

    let prompt = format!(
        "Aşağıdaki içeriği gizlilik odaklı çevrimdışı yardımcı olarak sade, kısa maddelerle özetle (en fazla 5 madde):\n\n{}",
        content
    );
    query_local_ai(
        prompt,
        provider.or_else(|| Some("ollama".to_string())),
        endpoint,
        api_key,
        model,
        Some("general".to_string()),
        None,
        None,
        None,
    )
    .await
}

#[tauri::command]
pub fn ai_find_setting(query: String) -> Vec<crate::files::CommandCenterAction> {
    crate::files::match_system_actions(&query)
}
