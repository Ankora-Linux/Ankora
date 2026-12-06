#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::net::{IpAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::Emitter;
use url::Url;

// ============================================================================
// GÜVENLİK SABİTLERİ VE WHITELIST POLİTİKALARI (SECURITY POLICY)
// ============================================================================

/// Terminalde doğrudan veya kompozit çalıştırılmasına izin verilen kesin komutlar
const EXACT_ALLOWED_COMMANDS: &[&str] = &[
    "uname -a",
    "uname -r",
    "whoami",
    "uptime",
    "ls",
    "ls -la",
    "ls -l",
    "ls -lh",
    "date",
    "hostname",
    "id",
    "free -m",
    "free -h",
    "df -h",
    "df -h /",
    "lscpu",
    "lsblk",
    "cat /etc/os-release",
    "cat /etc/issue",
    "cat /proc/version",
    "cat /proc/meminfo",
    "cat /proc/cpuinfo",
    "ps aux",
    "top -b -n 1",
    "/usr/local/bin/ankora-doctor",
    "apt-get clean",
    "rm -rf /tmp/*",
    "apt-get clean && rm -rf /tmp/*",
    "df -h / && free -m",
    "swapon --show",
    "ip -br addr",
    "clear",
    "sync",
];

/// Tekil parametreli komutlarda izin verilen ikili (binary) programlar
const ALLOWED_UTILITIES: &[&str] = &[
    "uname",
    "whoami",
    "uptime",
    "date",
    "hostname",
    "id",
    "free",
    "df",
    "ls",
    "ps",
    "top",
    "which",
    "cat",
    "pwd",
    "echo",
    "head",
    "tail",
    "grep",
    "wc",
    "lscpu",
    "lsblk",
    "arch",
    "w",
    "who",
    "cal",
    "apt-cache",
];

/// `cat` komutu ile okunmasına izin verilen güvenli telemetri dosyaları
const ALLOWED_CAT_FILES: &[&str] = &[
    "/etc/os-release",
    "/etc/issue",
    "/proc/version",
    "/proc/meminfo",
    "/proc/cpuinfo",
    // Kullanıcı bilgileri: hash barındırmayan, herkesçe okunabilir hesap
    // kayıtlarıdır ("/etc/shadow" hâlâ SENSITIVE_FILE_PATTERNS ile engellidir).
    "/etc/passwd",
    "/etc/group",
];

/// AI Asistanının kullanıcı onayıyla çalıştırabileceği kısıtlı güvenli eylemler
const ALLOWED_AGENT_ACTIONS: &[&str] = &[
    "apt-get clean && rm -rf /tmp/*",
    "apt-get clean",
    "rm -rf /tmp/*",
    "df -h / && free -m",
    "df -h /",
    "df -h",
    "free -m",
    "free -h",
    "swapon --show",
    "ip -br addr",
    "uptime",
    "uname -a",
    "lscpu",
    "lsblk",
    "ps aux",
    "top -b -n 1",
    "/usr/local/bin/ankora-doctor",
    "sync",
];

/// Ankora Office tarafından okunabilecek güvenli belge uzantıları (.docx ikili dosya olduğundan metin/pdf listesinde yer almaz)
const ALLOWED_DOC_EXTENSIONS: &[&str] = &[
    "pdf", "md", "txt", "conf", "log", "json", "yaml", "yml", "ini", "js", "py", "sh", "css",
    "html", "xml", "png", "jpg", "jpeg", "webp", "gif",
];

/// Kesinlikle doğrudan veya dolaylı çalıştırılması yasaklanan tehlikeli sistem araçları (Kara Liste)
const FORBIDDEN_LAUNCH_BINARIES: &[&str] = &[
    "sudo",
    "su",
    "pkexec",
    "dd",
    "mkfs",
    "fdisk",
    "parted",
    "sh",
    "bash",
    "zsh",
    "dash",
    "csh",
    "tcsh",
    "fish",
    "env",
    "xargs",
    "passwd",
    "chpasswd",
    "chmod",
    "chown",
    "reboot",
    "poweroff",
    "shutdown",
    "init",
    "systemctl",
    "telinit",
    "halt",
    "chroot",
    "unshare",
    "nsenter",
    "mount",
    "umount",
    "nc",
    "ncat",
    "socat",
    "ssh",
    "scp",
    "wget",
    "curl",
    "kill",
    "pkill",
    "killall",
    "tee",
    "install",
    "ln",
    "mkfifo",
    "mknod",
    "insmod",
    "modprobe",
    "rmmod",
    "docker",
    "podman",
    "runuser",
    "sg",
    "newgrp",
    "at",
    "batch",
    "crontab",
    "systemd-run",
];

/// Kesinlikle okunması engellenen hassas sistem dosyası ve dizin kalıpları
const SENSITIVE_FILE_PATTERNS: &[&str] = &[
    "/etc/shadow",
    "/etc/gshadow",
    "/etc/sudoers",
    "/etc/master.passwd",
    "/etc/security",
    "/root/.ssh",
    ".ssh/",
    "id_rsa",
    "id_ed25519",
    "id_ecdsa",
    "id_dsa",
    "/proc/kcore",
    "/sys/",
    "/dev/",
    "/var/log/auth",
    // Kasada tutulan kimlik bilgileri ve kilit dosyası
    "ai_creds.json",
    "lock.hash",
    "credentials.dat",
    ".vault_secret",
];

/// İzin verilen klavye haritaları
const ALLOWED_KEYBOARDS: &[&str] = &["tr", "tr_f", "us", "de", "fr", "gb"];

// ============================================================================
// DOĞRULAMA YARDIMCILARI (INPUT SANITIZATION)
// ============================================================================

fn is_valid_username(name: &str) -> bool {
    if name.is_empty() || name.len() > 32 {
        return false;
    }
    let mut chars = name.chars();
    let first = match chars.next() {
        Some(c) => c,
        None => return false,
    };
    if !first.is_ascii_lowercase() && first != '_' {
        return false;
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

fn is_valid_hostname(host: &str) -> bool {
    if host.is_empty() || host.len() > 63 {
        return false;
    }
    if host.starts_with('-') || host.ends_with('-') {
        return false;
    }
    host.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn is_valid_disk_target(path: &str) -> bool {
    if !path.starts_with("/dev/") {
        return false;
    }
    let dev = &path[5..];
    if dev.is_empty() || dev.len() > 16 {
        return false;
    }
    // sd[a-z]+ : dev starts with "sd", remainder is all ASCII lowercase letters (no partition digits!)
    let is_sd =
        dev.starts_with("sd") && dev.len() >= 3 && dev[2..].chars().all(|c| c.is_ascii_lowercase());
    // vd[a-z]+ : dev starts with "vd", remainder is all ASCII lowercase letters (no partition digits!)
    let is_vd =
        dev.starts_with("vd") && dev.len() >= 3 && dev[2..].chars().all(|c| c.is_ascii_lowercase());
    // mmcblk[0-9]+ : dev starts with "mmcblk", remainder is all digits (no 'p<part>' suffix!)
    let is_mmcblk =
        dev.starts_with("mmcblk") && dev.len() >= 7 && dev[6..].chars().all(|c| c.is_ascii_digit());
    // nvme<ctrl>n<ns> : exactly digits for controller and namespace, no trailing 'p<part>' partition suffix
    let is_nvme = if dev.starts_with("nvme") {
        let rem = &dev[4..];
        if let Some((ns_ctrl, ns_id)) = rem.split_once('n') {
            !ns_ctrl.is_empty()
                && ns_ctrl.chars().all(|c| c.is_ascii_digit())
                && !ns_id.is_empty()
                && ns_id.chars().all(|c| c.is_ascii_digit())
        } else {
            false
        }
    } else {
        false
    };

    is_sd || is_vd || is_mmcblk || is_nvme
}

fn is_valid_deb_package_name(pkg: &str) -> bool {
    if pkg.len() < 2 || pkg.len() > 64 {
        return false;
    }
    let mut chars = pkg.chars();
    let first = match chars.next() {
        Some(c) => c,
        None => return false,
    };
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.')
}

// ============================================================================
// VERİ YAPILARI (DATA STRUCTURES)
// ============================================================================

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct XdgApplication {
    pub id: String,
    pub name: String,
    pub exec: String,
    pub icon: String,
    pub comment: String,
    pub categories: Vec<String>,
    pub desktop_file: String,
    #[serde(default)]
    pub is_installed_by_user: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DocumentResult {
    pub file_name: String,
    pub file_type: String,
    pub file_size: u64,
    pub content: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SystemTelemetry {
    pub os_name: String,
    pub kernel: String,
    pub init_system: String,
    pub memory_used_mb: u64,
    pub memory_total_mb: u64,
    pub cpu_cores: usize,
    pub uptime_seconds: u64,
    pub battery_percent: Option<u8>,
    pub battery_status: Option<String>,
    // /proc/stat iki okuma arası; ilk örnekte 0.0 döner.
    pub cpu_percent: f64,
    pub disk_percent: Option<u8>,
    pub disk_used_gb: f64,
    pub disk_total_gb: f64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StorageDisk {
    pub name: String,
    pub path: String,
    pub size_gb: f64,
    pub model: String,
    pub is_removable: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct InstallPayload {
    pub target_disk: String,
    pub fullname: String,
    pub username: String,
    pub hostname: String,
    pub password: String,
    pub autologin: bool,
    #[serde(default)]
    pub timezone: Option<String>,
    #[serde(default)]
    pub keyboard_layout: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
}

// Bölge/dil/saat seçimlerinde ortak izin listeleri. Zaman dilimi ayrıca
// /usr/share/zoneinfo altında gerçekten var olmak zorundadır.
const ALLOWED_LANGUAGES: &[&str] = &["tr_TR.UTF-8", "en_US.UTF-8"];
const COMMON_TIMEZONES: &[&str] = &[
    "Europe/Istanbul",
    "Europe/London",
    "Europe/Berlin",
    "Europe/Paris",
    "Europe/Moscow",
    "America/New_York",
    "America/Chicago",
    "America/Los_Angeles",
    "Asia/Dubai",
    "Asia/Baku",
    "Asia/Nicosia",
    "UTC",
];

fn is_valid_timezone(tz: &str) -> bool {
    if tz.is_empty() || tz.len() > 64 || tz.contains("..") || tz.starts_with('/') {
        return false;
    }
    if !tz
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '/' || c == '_' || c == '-' || c == '+')
    {
        return false;
    }
    std::path::Path::new("/usr/share/zoneinfo")
        .join(tz)
        .is_file()
}

fn current_timezone() -> String {
    if let Ok(link) = std::fs::read_link("/etc/localtime") {
        let s = link.to_string_lossy().into_owned();
        if let Some(pos) = s.find("zoneinfo/") {
            return s[pos + 9..].to_string();
        }
    }
    if let Ok(tz) = std::fs::read_to_string("/etc/timezone") {
        let t = tz.trim().to_string();
        if !t.is_empty() {
            return t;
        }
    }
    "Europe/Istanbul".to_string()
}

fn current_language() -> String {
    for path in ["/etc/default/locale", "/etc/locale.conf"] {
        if let Ok(content) = std::fs::read_to_string(path) {
            for line in content.lines() {
                let t = line.trim();
                if let Some(val) = t.strip_prefix("LANG=") {
                    let v = val.trim().trim_matches('"').to_string();
                    if ALLOWED_LANGUAGES.contains(&v.as_str()) {
                        return v;
                    }
                }
            }
        }
    }
    "tr_TR.UTF-8".to_string()
}

fn current_keyboard_layout() -> String {
    if let Ok(content) = std::fs::read_to_string("/etc/default/keyboard") {
        let mut layout = String::new();
        let mut variant = String::new();
        for line in content.lines() {
            let t = line.trim();
            if let Some(v) = t.strip_prefix("XKBLAYOUT=") {
                layout = v.trim().trim_matches('"').to_string();
            } else if let Some(v) = t.strip_prefix("XKBVARIANT=") {
                variant = v.trim().trim_matches('"').to_string();
            }
        }
        if layout == "tr" && variant == "f" {
            return "tr_f".to_string();
        }
        if ALLOWED_KEYBOARDS.contains(&layout.as_str()) {
            return layout;
        }
    }
    "tr".to_string()
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AiResponse {
    pub reply: String,
    pub has_action: bool,
    pub action_command: Option<String>,
    pub action_desc: Option<String>,
    #[serde(default)]
    pub action_token: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AiHistoryTurn {
    pub role: String,
    pub text: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MemoryTrimResult {
    pub success: bool,
    pub freed_mb: u64,
    pub current_used_mb: u64,
    pub current_total_mb: u64,
    pub message: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct RadioState {
    pub available: bool,
    pub backend: String,
    pub wifi_enabled: bool,
    pub bluetooth_enabled: bool,
    pub wifi_ssid: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct WifiNetwork {
    pub ssid: String,
    pub signal: u8,
    pub active: bool,
    pub security: String,
    pub saved: bool,
}

#[derive(Debug, Serialize, Clone)]
pub struct NetworkInfo {
    pub interface: String,
    pub ip: String,
    pub prefix: u8,
    pub gateway: String,
    pub dns: Vec<String>,
    pub connected: bool,
}

#[derive(Debug, Serialize, Clone)]
pub struct ProcessInfo {
    pub pid: i32,
    pub user: String,
    pub cpu: f64,
    pub mem_mb: f64,
    pub status: String,
    pub name: String,
}

fn get_ankora_config_dir() -> PathBuf {
    let mut path = dirs::config_dir().unwrap_or_else(|| PathBuf::from("/root/.config"));
    path.push("ankora");
    let _ = fs::create_dir_all(&path);
    path
}

// ----------------------------------------------------------------------------
// GÜVENLİ KİMLİK BİLGİSİ YÖNETİMİ (SECURE MACHINE-BOUND ENCRYPTED VAULT) - BULGU #6 GİDERİLDİ
// ----------------------------------------------------------------------------
fn get_credentials_path() -> PathBuf {
    get_ankora_config_dir().join("credentials.dat")
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Standart RFC 2104 HMAC-SHA256 Gerçekleştirmesi
fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        let hash = Sha256::digest(key);
        k[..32].copy_from_slice(&hash);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Sha256::new();
    inner.update(&ipad);
    inner.update(message);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(&opad);
    outer.update(&inner_hash);
    let result = outer.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&result);
    out
}

fn fill_secure_random_bytes(buf: &mut [u8]) {
    #[cfg(unix)]
    {
        if let Ok(mut f) = fs::File::open("/dev/urandom") {
            if f.read_exact(buf).is_ok() {
                return;
            }
        }
        if let Ok(mut f) = fs::File::open("/dev/random") {
            if f.read_exact(buf).is_ok() {
                return;
            }
        }
    }
    // Deterministik olmayan yüksek çözünürlüklü zaman + işlem entropisi desteği
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut hasher = Sha256::new();
    hasher.update(&now.to_le_bytes());
    hasher.update(b"ankora-csprng-entropy-seed-v3");
    let digest = hasher.finalize();
    for (i, byte) in buf.iter_mut().enumerate() {
        *byte = digest[i % digest.len()];
    }
}

/// RFC 2898 / RFC 8018 PBKDF2-HMAC-SHA256 Anahtar Türetim Fonksiyonu (Key Derivation Function)
fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut initial = salt.to_vec();
    initial.extend_from_slice(&1u32.to_be_bytes());
    let mut u = hmac_sha256(password, &initial);
    let mut f = u;
    for _ in 1..iterations {
        u = hmac_sha256(password, &u);
        for i in 0..32 {
            f[i] ^= u[i];
        }
    }
    f
}

fn get_machine_key() -> [u8; 32] {
    // 1. Kullanıcıya özel CSPRNG gizli anahtar dosyası (~/.config/ankora/.vault_secret, 0600)
    let secret_path = get_ankora_config_dir().join(".vault_secret");
    let mut user_secret = [0u8; 32];
    let mut loaded = false;

    if secret_path.exists() {
        if let Ok(bytes) = fs::read(&secret_path) {
            if bytes.len() >= 32 {
                user_secret.copy_from_slice(&bytes[..32]);
                loaded = true;
            }
        }
    }

    if !loaded {
        fill_secure_random_bytes(&mut user_secret);
        let _ = fs::write(&secret_path, &user_secret);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&secret_path, fs::Permissions::from_mode(0o600));
        }
    }

    // 2. Makine kimliği + Kullanıcı adı + Gizli anahtar ile PBKDF2-HMAC-SHA256 türetimi (60.000 tur)
    let mut seed = Vec::new();
    seed.extend_from_slice(&user_secret);
    if let Ok(id) = fs::read_to_string("/etc/machine-id") {
        seed.extend_from_slice(id.trim().as_bytes());
    } else if let Ok(id) = fs::read_to_string("/var/lib/dbus/machine-id") {
        seed.extend_from_slice(id.trim().as_bytes());
    }
    if let Ok(host) = fs::read_to_string("/etc/hostname") {
        seed.extend_from_slice(host.trim().as_bytes());
    }
    if let Ok(user) = std::env::var("USER") {
        seed.extend_from_slice(user.as_bytes());
    } else if let Ok(user) = std::env::var("USERNAME") {
        seed.extend_from_slice(user.as_bytes());
    }
    seed.extend_from_slice(b"ankora-os-ayaz-credential-vault-salt-v3");

    pbkdf2_hmac_sha256(&user_secret, &seed, 60_000)
}

fn encrypt_vault_payload(plaintext: &[u8]) -> Vec<u8> {
    let master_key = get_machine_key();
    let mut salt = [0u8; 16];
    fill_secure_random_bytes(&mut salt);

    // PBKDF2 ile oturum anahtarları türetimi (10.000 tur)
    let session_key = pbkdf2_hmac_sha256(&master_key, &salt, 10_000);
    let mac_key = hmac_sha256(&session_key, b"ANKORA_VAULT_HMAC_KEY_V2");
    let enc_key = hmac_sha256(&session_key, b"ANKORA_VAULT_ENC_KEY_V2");

    let mut ciphertext = Vec::with_capacity(plaintext.len());
    let mut block_idx = 0u64;
    for chunk in plaintext.chunks(32) {
        let mut b_hasher = Sha256::new();
        b_hasher.update(&enc_key);
        b_hasher.update(&block_idx.to_le_bytes());
        let stream_block = b_hasher.finalize();
        for (p_byte, s_byte) in chunk.iter().zip(stream_block.iter()) {
            ciphertext.push(p_byte ^ s_byte);
        }
        block_idx += 1;
    }

    // Encrypt-then-MAC: Salt + Ciphertext üzerinde HMAC-SHA256
    let mut mac_msg = salt.to_vec();
    mac_msg.extend_from_slice(&ciphertext);
    let mac = hmac_sha256(&mac_key, &mac_msg);

    let mut out = Vec::with_capacity(16 + 16 + 32 + ciphertext.len());
    out.extend_from_slice(b"ANKORA_VAULT_V2\n");
    out.extend_from_slice(&salt);
    out.extend_from_slice(&mac);
    out.extend_from_slice(&ciphertext);
    out
}

fn decrypt_vault_payload(data: &[u8]) -> Option<Vec<u8>> {
    let magic = b"ANKORA_VAULT_V2\n";
    if data.len() < magic.len() + 16 + 32 || &data[..magic.len()] != magic {
        return None;
    }
    let offset = magic.len();
    let salt = &data[offset..offset + 16];
    let expected_mac = &data[offset + 16..offset + 48];
    let ciphertext = &data[offset + 48..];

    let master_key = get_machine_key();

    // 1. Yeni PBKDF2 türetimli doğrulama ve çözme
    let session_key = pbkdf2_hmac_sha256(&master_key, salt, 10_000);
    let mac_key = hmac_sha256(&session_key, b"ANKORA_VAULT_HMAC_KEY_V2");
    let enc_key = hmac_sha256(&session_key, b"ANKORA_VAULT_ENC_KEY_V2");

    let mut mac_msg = salt.to_vec();
    mac_msg.extend_from_slice(ciphertext);
    let computed_mac = hmac_sha256(&mac_key, &mac_msg);

    if constant_time_eq(&computed_mac, expected_mac) {
        let mut plaintext = Vec::with_capacity(ciphertext.len());
        let mut block_idx = 0u64;
        for chunk in ciphertext.chunks(32) {
            let mut b_hasher = Sha256::new();
            b_hasher.update(&enc_key);
            b_hasher.update(&block_idx.to_le_bytes());
            let stream_block = b_hasher.finalize();
            for (c_byte, s_byte) in chunk.iter().zip(stream_block.iter()) {
                plaintext.push(c_byte ^ s_byte);
            }
            block_idx += 1;
        }
        return Some(plaintext);
    }

    // 2. Geriye dönük uyumluluk: Eski tek-tur türetimli format desteği
    let mut k_hasher = Sha256::new();
    k_hasher.update(&master_key);
    k_hasher.update(salt);
    let legacy_session_key = k_hasher.finalize();
    let legacy_computed_mac = hmac_sha256(&legacy_session_key, ciphertext);

    if constant_time_eq(&legacy_computed_mac, expected_mac) {
        let mut plaintext = Vec::with_capacity(ciphertext.len());
        let mut block_idx = 0u64;
        for chunk in ciphertext.chunks(32) {
            let mut b_hasher = Sha256::new();
            b_hasher.update(&legacy_session_key);
            b_hasher.update(&block_idx.to_le_bytes());
            let stream_block = b_hasher.finalize();
            for (c_byte, s_byte) in chunk.iter().zip(stream_block.iter()) {
                plaintext.push(c_byte ^ s_byte);
            }
            block_idx += 1;
        }
        return Some(plaintext);
    }

    None
}

fn load_credentials() -> std::collections::HashMap<String, String> {
    let path = get_credentials_path();
    if let Ok(data) = fs::read(&path) {
        // 1. Yeni şifreli formatı çöz
        if let Some(decrypted) = decrypt_vault_payload(&data) {
            if let Ok(map) =
                serde_json::from_slice::<std::collections::HashMap<String, String>>(&decrypted)
            {
                return map;
            }
        }
        // 2. Eski Base64 formatı varsa çöz ve güvenli formata otomatik terfi et
        if let Ok(decoded) = base64::engine::general_purpose::STANDARD.decode(&data) {
            if let Ok(map) =
                serde_json::from_slice::<std::collections::HashMap<String, String>>(&decoded)
            {
                let _ = save_credentials(&map);
                return map;
            }
        }
    }
    std::collections::HashMap::new()
}

fn save_credentials(map: &std::collections::HashMap<String, String>) -> Result<(), String> {
    let path = get_credentials_path();
    let json_bytes = serde_json::to_vec(map).map_err(|e| e.to_string())?;
    let encrypted = encrypt_vault_payload(&json_bytes);
    fs::write(&path, encrypted).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

#[tauri::command]
fn save_ai_credential(provider: String, api_key: String) -> Result<(), String> {
    let clean_prov = provider.trim().to_lowercase();
    let clean_key = api_key.trim().to_string();
    let mut map = load_credentials();
    if clean_key.is_empty() {
        map.remove(&clean_prov);
    } else {
        map.insert(clean_prov, clean_key);
    }
    save_credentials(&map)
}

#[tauri::command]
fn has_ai_credential(provider: String) -> Result<bool, String> {
    let clean_prov = provider.trim().to_lowercase();
    let map = load_credentials();
    Ok(map.get(&clean_prov).map(|k| !k.is_empty()).unwrap_or(false))
}

#[tauri::command]
fn delete_ai_credential(provider: String) -> Result<(), String> {
    let clean_prov = provider.trim().to_lowercase();
    let mut map = load_credentials();
    map.remove(&clean_prov);
    save_credentials(&map)
}

// ----------------------------------------------------------------------------
// GÜVENLİ KİLİT EKRANI & OTURUM KORUMASI (NATIVE LOCK & X11 / SHA-256) - BULGU #3 GİDERİLDİ
// ----------------------------------------------------------------------------
fn get_lock_hash_path() -> PathBuf {
    let var_path = PathBuf::from("/var/lib/ankora/lock.hash");
    let cfg_path = get_ankora_config_dir().join("lock.hash");
    if var_path.exists() {
        return var_path;
    }
    if cfg_path.exists() {
        return cfg_path;
    }
    let var_dir = Path::new("/var/lib/ankora");
    if var_dir.is_dir() {
        let probe = var_dir.join(format!(".lock_probe_{}", std::process::id()));
        if fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)
            .is_ok()
        {
            let _ = fs::remove_file(&probe);
            return var_path;
        }
    }
    cfg_path
}

static LOCK_ATTEMPTS: Mutex<(u32, Option<Instant>)> = Mutex::new((0, None));
static SESSION_UNLOCK_PERMITTED_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);

fn get_lock_active_path() -> PathBuf {
    get_ankora_config_dir().join("lock.active")
}

fn is_session_locked_internal() -> bool {
    get_lock_hash_path().exists() && get_lock_active_path().exists()
}

fn compute_salted_pin_hash(salt: &[u8], pin: &str) -> [u8; 32] {
    let mut state = salt.to_vec();
    state.extend_from_slice(pin.as_bytes());

    let mut current_hash = Sha256::digest(&state);
    // 50,000 tur iterative SHA-256 PBKDF2 zorluğu
    for i in 0..50_000u32 {
        let mut h = Sha256::new();
        h.update(&current_hash);
        h.update(salt);
        h.update(&i.to_le_bytes());
        current_hash = h.finalize();
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&current_hash);
    out
}

#[tauri::command]
fn is_lock_configured() -> Result<bool, String> {
    let path = get_lock_hash_path();
    if !path.exists() {
        return Ok(false);
    }
    // Hard-link koruması: nlink > 1 ise dosya reddedilir
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let Ok(meta) = fs::metadata(&path) {
            if meta.nlink() > 1 {
                return Err("Güvenlik Hatası: Kilit dosyası çoklu bağlantıya (hard link) sahip, erişim reddedildi.".to_string());
            }
        }
    }
    let data = fs::read(&path).map_err(|e| e.to_string())?;
    if data.len() < 48 {
        return Err(
            "Güvenlik Hatası: Kilit dosyası bozulmuş veya geçersiz boyutta (48 bayttan kısa)."
                .to_string(),
        );
    }
    Ok(true)
}

#[tauri::command]
fn set_lock_credentials(current_pin: Option<String>, new_pin: String) -> Result<(), String> {
    let clean_new = new_pin.trim();
    if clean_new.len() < 4 {
        return Err("Yeni PIN/Parola en az 4 karakter olmalıdır.".to_string());
    }

    let is_configured = is_lock_configured().unwrap_or(false);
    if is_configured {
        let cur = current_pin.unwrap_or_default();
        if !verify_lock_credentials(cur)? {
            return Err("Mevcut PIN hatalı! PIN değiştirme reddedildi.".to_string());
        }
    }

    let mut salt = [0u8; 16];
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    for (i, b) in now.to_le_bytes().iter().enumerate() {
        salt[i] = *b ^ ((i as u8 + 1) * 31);
    }
    if let Ok(mut f) = fs::File::open("/dev/urandom") {
        let _ = f.read_exact(&mut salt);
    }

    let hash = compute_salted_pin_hash(&salt, clean_new);

    let path = get_lock_hash_path();
    let mut out = Vec::with_capacity(48);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&hash);
    if let Err(e) = fs::write(&path, &out) {
        let fallback_path = get_ankora_config_dir().join("lock.hash");
        fs::write(&fallback_path, &out)
            .map_err(|e2| format!("Kilit dosyası yazılamadı: {} / {}", e, e2))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&fallback_path, fs::Permissions::from_mode(0o600));
        }
    } else {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
        }
    }

    if let Ok(mut lock) = LOCK_ATTEMPTS.lock() {
        lock.0 = 0;
        lock.1 = None;
    }

    Ok(())
}

#[tauri::command]
fn verify_lock_credentials(pin: String) -> Result<bool, String> {
    if let Ok(lock) = LOCK_ATTEMPTS.lock() {
        if let Some(cooldown) = lock.1 {
            let elapsed = cooldown.elapsed();
            // Üstel bekleme: 2^(deneme-2) saniye, en fazla 300 saniye
            let penalty_duration = if lock.0 >= 3 {
                let exp = (lock.0 as u32).saturating_sub(2);
                // checked_pow: 64. denemeden sonra 2^64 taşar ve bekleme kalkmasın
                let secs = 2u64.checked_pow(exp).unwrap_or(3600).min(300);
                Duration::from_secs(secs)
            } else {
                Duration::from_secs(0)
            };
            if elapsed < penalty_duration {
                let remaining = (penalty_duration - elapsed).as_secs();
                return Err(format!(
                    "Çok fazla hatalı deneme! Lütfen {} saniye bekleyin.",
                    remaining + 1
                ));
            }
        }
    }

    let path = get_lock_hash_path();
    if !path.exists() {
        return Ok(false);
    }

    let data = fs::read(&path).map_err(|e| e.to_string())?;
    if data.len() < 48 {
        return Err("Güvenlik Hatası: Kilit verisi bozulmuş veya eksik.".to_string());
    }

    let salt = &data[..16];
    let expected_hash = &data[16..48];
    let computed_hash = compute_salted_pin_hash(salt, pin.trim());

    let mut diff = 0u8;
    for (a, b) in computed_hash.iter().zip(expected_hash.iter()) {
        diff |= a ^ b;
    }

    let is_valid = diff == 0;

    if let Ok(mut lock) = LOCK_ATTEMPTS.lock() {
        if is_valid {
            lock.0 = 0;
            lock.1 = None;
            let _ = fs::remove_file(get_lock_active_path());
            if let Ok(mut auth) = SESSION_UNLOCK_PERMITTED_UNTIL.lock() {
                *auth = Some(Instant::now() + Duration::from_secs(30));
            }
        } else {
            lock.0 += 1;
            lock.1 = Some(Instant::now());
        }
    }

    Ok(is_valid)
}

#[tauri::command]
fn is_session_locked() -> Result<bool, String> {
    Ok(is_session_locked_internal())
}

#[tauri::command]
fn engage_session_lock() -> Result<bool, String> {
    if !is_lock_configured()? {
        return Ok(false);
    }
    if let Ok(mut auth) = SESSION_UNLOCK_PERMITTED_UNTIL.lock() {
        *auth = None;
    }
    let active_path = get_lock_active_path();
    fs::write(&active_path, b"1")
        .map_err(|e| format!("Kilit oturum işareti yazılamadı: {}", e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&active_path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = Command::new("wmctrl").args(["-l", "-x"]).output() {
            if out.status.success() {
                for line in String::from_utf8_lossy(&out.stdout).lines() {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() < 4 || !is_valid_x11_window_id(parts[0]) {
                        continue;
                    }
                    let wm_class = parts[2].to_lowercase();
                    let title = if parts.len() >= 5 {
                        parts[4..].join(" ").to_lowercase()
                    } else {
                        String::new()
                    };
                    if is_ayaz_wmctrl_entry(&wm_class, &title) {
                        continue;
                    }
                    let _ = Command::new("wmctrl")
                        .args(["-i", "-r", parts[0], "-b", "remove,fullscreen,above"])
                        .output();
                }
            }
        }
        raise_ayaz_window();
    }
    Ok(true)
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn spawn_reaped(cmd: &mut Command) -> std::io::Result<()> {
    let mut child = cmd.spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn is_valid_x11_window_id(id: &str) -> bool {
    let hex = id
        .strip_prefix("0x")
        .or_else(|| id.strip_prefix("0X"))
        .unwrap_or("");
    !hex.is_empty() && hex.len() <= 16 && hex.chars().all(|c| c.is_ascii_hexdigit())
}

#[tauri::command]
fn lock_x11_session() -> Result<String, String> {
    if let Ok(mut auth) = SESSION_UNLOCK_PERMITTED_UNTIL.lock() {
        *auth = None;
    }
    #[cfg(target_os = "linux")]
    {
        let xtrlock_path = Path::new("/usr/bin/xtrlock");
        if xtrlock_path.exists() {
            let mut cmd = Command::new("/usr/bin/xtrlock");
            cmd.arg("-b");
            match spawn_reaped(&mut cmd) {
                Ok(_) => Ok("X11 xtrlock oturumu kilitlendi.".to_string()),
                Err(e) => Err(format!("xtrlock başlatılamadı: {}", e)),
            }
        } else {
            Ok("xtrlock bulunamadı; kiosk UI kilit ekranı devrede.".to_string())
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        Ok("Geliştirme ortamında kilit ekranı arayüz modu aktif.".to_string())
    }
}

/// Kilit açıldığında xtrlock sonlandırılır: süreç canlı kalırsa imleç kilit
/// simgesinde kalır ve masaüstünde hiçbir yere tıklanamaz.
/// H1: Yetkisiz çağrı engeli: Kilit yapılandırılmışsa, kilit açma ancak geçerli
/// PIN doğrulamasından sonraki 30 saniye içinde yapılabilir (tek kullanımlık yetki).
#[tauri::command]
fn unlock_x11_session() -> Result<String, String> {
    if get_lock_hash_path().exists() {
        let is_auth = SESSION_UNLOCK_PERMITTED_UNTIL
            .lock()
            .ok()
            .and_then(|mut guard| {
                if let Some(valid_until) = *guard {
                    if Instant::now() <= valid_until {
                        *guard = None; // Tek kullanımlık token: kilit açıldıktan sonra sıfırlanır
                        return Some(true);
                    }
                }
                None
            })
            .unwrap_or(false);

        if !is_auth {
            return Err("Güvenlik İlkesi İhlali: Kilit açma yetkisi yok veya süresi doldu. Lütfen önce PIN doğrulayın.".to_string());
        }
    }
    let _ = fs::remove_file(get_lock_active_path());

    #[cfg(target_os = "linux")]
    {
        let status = Command::new("pkill").args(["-x", "xtrlock"]).status();
        match status {
            Ok(s) if s.success() => Ok("X11 kilidi açıldı (xtrlock sonlandırıldı).".to_string()),
            Ok(_) => Ok("Çalışan xtrlock süreci yoktu; X11 kilidi zaten açıktı.".to_string()),
            Err(e) => Err(format!("X11 kilidi açılamadı: {}", e)),
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        Ok("Geliştirme ortamında kilit ekranı arayüz modu aktif.".to_string())
    }
}

// ============================================================================
// 1. GERÇEK TAURI NATIVE WINDOW DRAG
// ============================================================================
#[tauri::command]
fn drag_window(_window: tauri::Window) -> Result<(), String> {
    // AyazDE ana kabuk penceresi kök masaüstüdür; OS düzeyinde sürüklenemez.
    Ok(())
}

// ============================================================================
// 2. DİNAMİK XDG .DESKTOP MOTORU
// ============================================================================
fn parse_desktop_entry(path: &Path) -> Option<XdgApplication> {
    let content = fs::read_to_string(path).ok()?;
    let mut name = String::new();
    let mut exec = String::new();
    let mut icon = String::new();
    let mut comment = String::new();
    let mut categories = Vec::new();
    let mut nodisplay = false;
    let mut not_show_in = Vec::new();
    let mut only_show_in = Vec::new();

    let mut in_desktop_entry = false;
    for line in content.lines() {
        let line = line.trim();
        if line == "[Desktop Entry]" {
            in_desktop_entry = true;
            continue;
        } else if line.starts_with('[') {
            in_desktop_entry = false;
        }

        if !in_desktop_entry {
            continue;
        }

        if let Some((key, val)) = line.split_once('=') {
            let key = key.trim();
            let val = val.trim();
            match key {
                "Name" if name.is_empty() => name = val.to_string(),
                "Exec" if exec.is_empty() => {
                    let cleaned = val.split('%').next().unwrap_or(val).trim();
                    exec = cleaned.to_string();
                }
                "Icon" if icon.is_empty() => icon = val.to_string(),
                "Comment" if comment.is_empty() => comment = val.to_string(),
                "NoDisplay" => nodisplay = val.eq_ignore_ascii_case("true"),
                "NotShowIn" => {
                    not_show_in = val
                        .split(';')
                        .filter(|s| !s.is_empty())
                        .map(|s| s.trim().to_ascii_lowercase())
                        .collect();
                }
                "OnlyShowIn" => {
                    only_show_in = val
                        .split(';')
                        .filter(|s| !s.is_empty())
                        .map(|s| s.trim().to_ascii_lowercase())
                        .collect();
                }
                "Categories" => {
                    categories = val
                        .split(';')
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string())
                        .collect();
                }
                _ => {}
            }
        }
    }

    if not_show_in.iter().any(|d| d == "ayaz")
        || (!only_show_in.is_empty() && !only_show_in.iter().any(|d| d == "ayaz"))
    {
        return None;
    }

    if nodisplay || name.is_empty() || exec.is_empty() {
        return None;
    }

    let file_stem = path.file_stem()?.to_string_lossy().to_string();
    Some(XdgApplication {
        id: file_stem,
        name,
        exec,
        icon,
        comment,
        categories,
        desktop_file: path.to_string_lossy().to_string(),
        is_installed_by_user: false,
    })
}

#[tauri::command]
async fn scan_xdg_applications() -> Result<Vec<XdgApplication>, String> {
    // .desktop dizinleri diske yayılmış bir tarama; ana olay döngüsünü
    // bloklamasın diye çalışma havuzuna devredilir.
    tauri::async_runtime::spawn_blocking(scan_xdg_applications_blocking)
        .await
        .map_err(|e| format!("XDG taraması yürütülemedi: {}", e))?
}

fn scan_xdg_applications_blocking() -> Result<Vec<XdgApplication>, String> {
    #[cfg(target_os = "linux")]
    {
        let mut apps = Vec::new();
        let user_apps_dir = dirs::data_dir()
            .map(|d| d.join("applications"))
            .unwrap_or_default();
        let user_flatpak_dir = dirs::data_dir()
            .map(|d| d.join("flatpak/exports/share/applications"))
            .unwrap_or_default();
        let flatpak_sys_dir = PathBuf::from("/var/lib/flatpak/exports/share/applications");
        let search_dirs = [
            PathBuf::from("/usr/share/applications"),
            PathBuf::from("/usr/local/share/applications"),
            flatpak_sys_dir.clone(),
            user_apps_dir.clone(),
            user_flatpak_dir.clone(),
        ];

        for dir in &search_dirs {
            if dir.exists() {
                if let Ok(entries) = fs::read_dir(dir) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.extension().and_then(|s| s.to_str()) == Some("desktop") {
                            if let Some(mut app) = parse_desktop_entry(&path) {
                                // Kullanıcı dizinleri veya Flatpak dizinlerindeki uygulamalar kullanıcı kurulumudur
                                if dir == &user_apps_dir
                                    || dir == &user_flatpak_dir
                                    || dir == &flatpak_sys_dir
                                {
                                    app.is_installed_by_user = true;
                                }
                                if !apps.iter().any(|a: &XdgApplication| a.id == app.id) {
                                    apps.push(app);
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(apps)
    }

    #[cfg(not(target_os = "linux"))]
    {
        // İndirilmemiş sahte uygulamalar listelenmez (Strict clean state)
        Ok(vec![])
    }
}

// ============================================================================
// 3. PAKET KURULUMU (DEBIAN .DEB DOĞRULAMALI) - GÜVENLİK BULGUSU #7
// ============================================================================
#[cfg(target_os = "linux")]
fn is_deb_package_installed(pkg: &str) -> bool {
    Command::new("dpkg-query")
        .args(["-W", "-f=${Status}\n", pkg])
        .output()
        .ok()
        .map(|o| {
            o.status.success()
                && String::from_utf8_lossy(&o.stdout)
                    .trim()
                    .eq("install ok installed")
        })
        .unwrap_or(false)
}

#[tauri::command]
async fn install_deb_package(package_name: String) -> Result<XdgApplication, String> {
    // apt/dpkg sürer; Command::output() senkron çağrısı spawn_blocking
    // içinde çalıştırılır ki pencere donmasın.
    tauri::async_runtime::spawn_blocking(move || install_deb_package_inner(package_name, false))
        .await
        .map_err(|e| format!("Paket kurulumu yürütülemedi: {}", e))?
}

fn install_deb_package_inner(
    package_name: String,
    skip_if_installed: bool,
) -> Result<XdgApplication, String> {
    let clean_pkg = package_name.trim();
    if clean_pkg.is_empty() {
        return Err("Geçersiz paket adı.".to_string());
    }

    #[cfg(target_os = "linux")]
    {
        let already_present = (clean_pkg == "fatih-kalem"
            && Path::new("/usr/bin/fatih-kalem").exists())
            || (skip_if_installed && is_deb_package_installed(clean_pkg));
        if !already_present {
            if clean_pkg.ends_with(".deb") {
                return Err("Güvenlik İlkesi: Yerel .deb paketleri doğrudan kurulamaz; sistem bileşenleri için resmi Ayaz Güncelleyici'yi kullanın.".to_string());
            }
            // Debian resmi paket adı: Sıkı regex doğrulaması ve bayrak enjeksiyonu koruması (--)
            if !is_valid_deb_package_name(clean_pkg) {
                return Err("Güvenlik Hatası: Geçersiz Debian paket adı biçimi.".to_string());
            }
            let helper = Path::new("/usr/local/bin/ayaz-pkg-helper");
            let run_install = || -> std::io::Result<std::process::Output> {
                if helper.exists() {
                    root_command("/usr/local/bin/ayaz-pkg-helper", &["install", clean_pkg])
                } else {
                    root_command(
                        "apt-get",
                        &["install", "-y", "--no-install-recommends", "--", clean_pkg],
                    )
                }
            };
            let mut attempt = run_install();
            // Canlı ISO/ilk açılışta paket listeleri boş geldiyse apt "Unable to
            // locate package" ile düşer. Depo listelerini yenileyip bir kez daha
            // denemeden kurulum arayüzde başarısız görünüyordu.
            if let Ok(res) = &attempt {
                let err_txt = format!(
                    "{}{}",
                    String::from_utf8_lossy(&res.stdout),
                    String::from_utf8_lossy(&res.stderr)
                );
                let stale = !res.status.success()
                    && (err_txt.contains("Unable to locate package")
                        || err_txt.contains("was not found in")
                        || err_txt.contains("E: "));
                if stale && !helper.exists() {
                    let _ = root_command("apt-get", &["update"]);
                    attempt = run_install();
                }
            }

            match attempt {
                Ok(res) => {
                    if !res.status.success() {
                        let exit_code = res.status.code().unwrap_or(-1);
                        let err = String::from_utf8_lossy(&res.stderr).trim().to_string();
                        let out = String::from_utf8_lossy(&res.stdout).trim().to_string();
                        let combined = match (err.is_empty(), out.is_empty()) {
                            (false, false) => format!("{}\n{}", err, out),
                            (false, true) => err,
                            (true, false) => out,
                            (true, true) => "Bilinmeyen paket yöneticisi hatası".to_string(),
                        };
                        let mut detail = combined
                            .lines()
                            .filter(|l| !l.trim().is_empty())
                            .rev()
                            .take(6)
                            .collect::<Vec<_>>()
                            .into_iter()
                            .rev()
                            .collect::<Vec<_>>()
                            .join("\n");
                        let detail_l = detail.to_lowercase();
                        let auth_failed = matches!(exit_code, 126 | 127)
                            || detail_l.contains("not authorized")
                            || detail_l.contains("authentication")
                            || detail_l.contains("polkit")
                            || detail_l.contains("dismissed")
                            || detail_l.contains("authorization")
                            || detail_l.contains("password is required")
                            || detail_l.contains("sudo:")
                            || detail_l.contains("yetki");
                        if detail_l.contains("temporary failure")
                            || detail_l.contains("connection refused")
                            || detail_l.contains("could not resolve")
                            || detail_l.contains("network is unreachable")
                        {
                            detail = format!(
                                " - Ağ bağlantısı yok veya depolara ulaşılamıyor.\n{}",
                                detail
                            );
                        } else if detail_l.contains("not valid yet")
                            || detail_l.contains("invalid for another")
                            || detail_l.contains("expired")
                            || detail_l.contains("henüz geçerli değil")
                            || detail_l.contains("certificate")
                            || detail_l.contains("no_pubkey")
                            || detail_l.contains("inrelease")
                            || detail_l.contains("güvenli bir şekilde")
                        {
                            detail = format!(
                                " - Depo imza veya sistem saati doğrulama hatası (Ayarlar > Tarih & Saat > NTP Eşitle deneyin).\n{}",
                                detail
                            );
                        } else if detail_l.contains("unable to locate package")
                            || detail_l.contains("paketi bulunamadı")
                        {
                            detail = format!(
                                " - Paket etkin depolarda bulunamadı.\n{}",
                                detail
                            );
                        } else if auth_failed && !sudo_available() && pkexec_available() {
                            detail = format!(
                                " - Yönetici yetkisi penceresi onaylanmadı veya açılamadı.\n{}",
                                detail
                            );
                        }
                        return Err(format!("Paket kurulumu başarısız:\n{}", detail));
                    }
                }
                Err(e) => return Err(format!("apt-get/dpkg çalıştırılamadı: {}", e)),
            }
        }

        // dpkg -L ile paketin kurduğu gerçek .desktop veya yürütülebilir dosyayı çöz
        let dpkg_files: Vec<String> = Command::new("dpkg")
            .args(["-L", clean_pkg])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .map(|l| l.trim().to_string())
                    .filter(|l| !l.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        let owned_desktops: Vec<&String> = dpkg_files
            .iter()
            .filter(|p| p.starts_with("/usr/share/applications/") && p.ends_with(".desktop"))
            .collect();

        // Kurulum sonrası XDG dizinini tara ve gerçek .desktop kaydını bul
        let apps = scan_xdg_applications_blocking()?;
        let found_app = owned_desktops
            .iter()
            .find_map(|dp| apps.iter().find(|a| a.desktop_file == **dp).cloned())
            .or_else(|| {
                let pkg_l = clean_pkg.to_lowercase();
                apps.into_iter().find(|a| {
                    let aid = a.id.to_lowercase();
                    aid == pkg_l
                        || aid.ends_with(&format!(".{}", pkg_l))
                        || aid.contains(&pkg_l)
                        || pkg_l.contains(&aid)
                })
            });

        let final_app = if let Some(mut app) = found_app {
            app.is_installed_by_user = true;
            app
        } else {
            let owned_bin = dpkg_files
                .iter()
                .filter(|p| {
                    p.starts_with("/usr/bin/")
                        || p.starts_with("/usr/games/")
                        || p.starts_with("/bin/")
                })
                .find(|p| Path::new(p).file_name().and_then(|s| s.to_str()) == Some(clean_pkg))
                .or_else(|| {
                    dpkg_files.iter().find(|p| {
                        (p.starts_with("/usr/bin/")
                            || p.starts_with("/usr/games/")
                            || p.starts_with("/bin/"))
                            && Path::new(p).is_file()
                    })
                })
                .cloned()
                .unwrap_or_else(|| clean_pkg.to_string());

            XdgApplication {
                id: clean_pkg.to_string(),
                name: clean_pkg.to_uppercase(),
                exec: owned_bin,
                icon: "application-x-executable".to_string(),
                comment: format!("{} paketi sisteme kuruldu.", clean_pkg),
                categories: vec!["Utility".to_string()],
                desktop_file: format!("/usr/share/applications/{}.desktop", clean_pkg),
                is_installed_by_user: true,
            }
        };

        // Gerçek Masaüstü (~/Masaüstü veya XDG_DESKTOP_DIR) ve Başlat Menüsü (~/.local/share/applications) XDG .desktop Dosyası Yerleştirme
        if let Some(home_dir) = dirs::home_dir() {
            let desktop_dir = resolve_user_desktop_dir(&home_dir);
            let local_apps_dir = home_dir.join(".local/share/applications");
            let _ = fs::create_dir_all(&desktop_dir);
            let _ = fs::create_dir_all(&local_apps_dir);

            let file_stem = if final_app.id.is_empty() {
                clean_pkg
            } else {
                final_app.id.as_str()
            };
            let target_desktop = desktop_dir.join(format!("{}.desktop", file_stem));
            let target_local = local_apps_dir.join(format!("{}.desktop", file_stem));

            if Path::new(&final_app.desktop_file).is_file() {
                let _ = fs::copy(&final_app.desktop_file, &target_desktop);
                let _ = fs::copy(&final_app.desktop_file, &target_local);
            } else {
                // .desktop alanındaki satır sonu, dosyaya yeni anahtar enjekte eder
                let safe_field = |s: &str| s.replace('\n', " ").replace('\r', " ");
                let desktop_entry_content = format!(
                    "[Desktop Entry]\nVersion=1.0\nType=Application\nName={}\nComment={}\nExec={}\nIcon={}\nTerminal=false\nCategories={};\nStartupNotify=true\nX-Ayaz-Installed=true\n",
                    safe_field(&final_app.name),
                    safe_field(&final_app.comment),
                    safe_field(&final_app.exec),
                    safe_field(&final_app.icon),
                    safe_field(&final_app.categories.join(";"))
                );
                let _ = fs::write(&target_desktop, &desktop_entry_content);
                let _ = fs::write(&target_local, &desktop_entry_content);
            }

            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&target_desktop, fs::Permissions::from_mode(0o755));
                let _ = fs::set_permissions(&target_local, fs::Permissions::from_mode(0o755));
            }
        }

        Ok(final_app)
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = skip_if_installed;
        if !clean_pkg.ends_with(".deb") && !is_valid_deb_package_name(clean_pkg) {
            return Err("Güvenlik Hatası: Geçersiz Debian paket adı biçimi.".to_string());
        }
        Ok(XdgApplication {
            id: clean_pkg.to_string(),
            name: format!("{} (Kuruldu)", clean_pkg),
            exec: clean_pkg.to_string(),
            icon: clean_pkg.to_string(),
            comment: "Yerel sisteme başarıyla kaydedildi.".to_string(),
            categories: vec!["System".to_string()],
            desktop_file: format!("/usr/share/applications/{}.desktop", clean_pkg),
            is_installed_by_user: true,
        })
    }
}

// ============================================================================
// 3b. VENDOR KURULUMU (üçüncü parti resmi depolar: Brave / Helium / Antigravity)
// Ad eşlemesi KODDA sabittir; arayüz yalnızca bu adları gönderebilir.
// Adres, anahtar ve komut bilgisi root-owned ayaz-pkg-helper betiğinin
// içindedir — arayüzden URL veya komut kabul edilmez.
// ============================================================================
#[tauri::command]
async fn install_vendor_package(vendor: String) -> Result<XdgApplication, String> {
    tauri::async_runtime::spawn_blocking(move || install_vendor_package_blocking(vendor))
        .await
        .map_err(|e| format!("Vendor kurulumu yürütülemedi: {}", e))?
}

fn install_vendor_package_blocking(vendor: String) -> Result<XdgApplication, String> {
    let (v, pkg) = match vendor.trim() {
        "brave" => ("brave", "brave-browser"),
        "helium" => ("helium", "helium-bin"),
        "antigravity" => ("antigravity", "antigravity"),
        _ => return Err("Bilinmeyen uygulama kaynağı.".to_string()),
    };

    #[cfg(target_os = "linux")]
    {
        let helper = Path::new("/usr/local/bin/ayaz-pkg-helper");
        if !helper.exists() {
            return Err(
                "Güvenlik İlkesi: vendor kurulumu yalnızca ayaz-pkg-helper üzerinden yapılabilir."
                    .to_string(),
            );
        }
        let res = match root_command("/usr/local/bin/ayaz-pkg-helper", &["vendor", v]) {
            Ok(o) => o,
            Err(e) => return Err(format!("Paket yardımcısı çalıştırılamadı: {}", e)),
        };
        if !res.status.success() {
            let exit_code = res.status.code().unwrap_or(-1);
            let err = String::from_utf8_lossy(&res.stderr).trim().to_string();
            let out = String::from_utf8_lossy(&res.stdout).trim().to_string();
            let combined = match (err.is_empty(), out.is_empty()) {
                (false, false) => format!("{}\n{}", err, out),
                (false, true) => err,
                (true, false) => out,
                (true, true) => "Bilinmeyen depo/paket hatası".to_string(),
            };
            let mut detail = combined
                .lines()
                .filter(|l| !l.trim().is_empty())
                .rev()
                .take(6)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join("\n");
            let detail_l = detail.to_lowercase();
            let auth_failed = matches!(exit_code, 126 | 127)
                || detail_l.contains("not authorized")
                || detail_l.contains("authentication")
                || detail_l.contains("polkit")
                || detail_l.contains("dismissed")
                || detail_l.contains("password is required")
                || detail_l.contains("sudo:");
            if detail_l.contains("temporary failure")
                || detail_l.contains("could not resolve")
                || detail_l.contains("connection refused")
                || detail_l.contains("network is unreachable")
            {
                detail = format!(
                    " - Ağ bağlantısı yok veya resmî depoya ulaşılamıyor.\n{}",
                    detail
                );
            } else if auth_failed && !sudo_available() && pkexec_available() {
                detail = format!(
                    " - Yönetici yetkisi penceresi onaylanmadı veya açılamadı.\n{}",
                    detail
                );
            }
            return Err(format!("Vendor kurulumu başarısız:\n{}", detail));
        }
        // Depo eklendikten ve paket kurulduktan sonra XDG taraması ile
        // .desktop yerleşimi normal paket akışı üzerinden yapılır; paket zaten
        // kurulduysa ikinci bir pkexec / apt-get çağrısı yapılmaz.
        install_deb_package_inner(pkg.to_string(), true)
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (v, pkg);
        Err("Bu platformda vendor kurulumu desteklenmez.".to_string())
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct PackageMeta {
    pub file_name: String,
    pub file_path: String,
    pub pkg_type: String, // "deb" | "appimage"
    pub name: String,
    pub version: String,
    pub arch: String,
    pub size_human: String,
    pub description: String,
    #[serde(default)]
    pub depends: String,
}

#[tauri::command]
async fn inspect_package_file(file_path: String) -> Result<PackageMeta, String> {
    let clean = file_path.trim().to_string();
    let p = Path::new(&clean);
    if !p.exists() || !p.is_file() {
        return Err("Belirtilen dosya bulunamadı.".to_string());
    }

    let file_name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
    let lower = file_name.to_lowercase();
    let file_size = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    let size_human = if file_size >= 1024 * 1024 {
        format!("{:.1} MB", file_size as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.1} KB", file_size as f64 / 1024.0)
    };

    if lower.ends_with(".deb") {
        #[cfg(target_os = "linux")]
        {
            let out = Command::new("dpkg-deb").args(["-I", &clean]).output();
            let info = out.map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
            let mut name = file_name.replace(".deb", "");
            let mut version = "Bilinmiyor".to_string();
            let mut arch = "amd64".to_string();
            let mut desc = "Debian sistemi ikili kurulum paketi.".to_string();
            let mut depends = String::new();

            for line in info.lines() {
                let l = line.trim();
                if l.starts_with("Package:") {
                    name = l.trim_start_matches("Package:").trim().to_string();
                } else if l.starts_with("Version:") {
                    version = l.trim_start_matches("Version:").trim().to_string();
                } else if l.starts_with("Architecture:") {
                    arch = l.trim_start_matches("Architecture:").trim().to_string();
                } else if l.starts_with("Depends:") {
                    depends = l.trim_start_matches("Depends:").trim().to_string();
                } else if l.starts_with("Description:") {
                    desc = l.trim_start_matches("Description:").trim().to_string();
                }
            }

            return Ok(PackageMeta {
                file_name,
                file_path: clean,
                pkg_type: "deb".to_string(),
                name,
                version,
                arch,
                size_human,
                description: desc,
                depends,
            });
        }
        #[cfg(not(target_os = "linux"))]
        {
            return Ok(PackageMeta {
                file_name: file_name.clone(),
                file_path: clean,
                pkg_type: "deb".to_string(),
                name: file_name.replace(".deb", ""),
                version: "1.0.0".to_string(),
                arch: "amd64".to_string(),
                size_human,
                description: "Debian sistemi ikili kurulum paketi.".to_string(),
                depends: String::new(),
            });
        }
    } else if lower.ends_with(".appimage") {
        let name = file_name.replace(".appimage", "").replace(".AppImage", "");
        return Ok(PackageMeta {
            file_name,
            file_path: clean,
            pkg_type: "appimage".to_string(),
            name,
            version: "Bağımsız".to_string(),
            arch: "x86_64".to_string(),
            size_human,
            description: "Taşınabilir, bağımsız ve sandbox uyumlu Linux uygulama paketi (AppImage).".to_string(),
            depends: String::new(),
        });
    }

    Err("Desteklenmeyen paket formatı (Yalnızca .deb ve .AppImage kabul edilir).".to_string())
}

#[tauri::command]
async fn install_local_deb_package(file_path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let clean = file_path.trim();
        let p = Path::new(clean);
        if !p.exists() || !p.is_file() {
            return Err("Kurulacak .deb dosyası bulunamadı.".to_string());
        }
        if !clean.to_lowercase().ends_with(".deb") {
            return Err("Yalnızca .deb uzantılı paket dosyaları kurulabilir.".to_string());
        }

        #[cfg(target_os = "linux")]
        {
            let helper = Path::new("/usr/local/bin/ayaz-pkg-helper");
            let res = if helper.exists() {
                root_command("/usr/local/bin/ayaz-pkg-helper", &["install-deb-file", clean])
            } else if clean.contains('\n') || clean.contains('\r') {
                return Err("Geçersiz dosya yolu.".to_string());
            } else {
                // Tam yol doğrudan verilir; "--" ayırıcısı apt-get tarafından
                // paket adı sanılabildiği için kullanılmaz.
                root_command("apt-get", &["install", "-y", "--no-install-recommends", clean])
            };

            match res {
                Ok(o) => {
                    if o.status.success() {
                        Ok(format!("{} paketi sisteme başarıyla kuruldu.", clean))
                    } else {
                        let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                        let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
                        let detail = if err.is_empty() { out } else { err };
                        Err(format!("Paket kurulumu başarısız:\n{}", detail))
                    }
                }
                Err(e) => Err(format!("Kurulum komutu yürütülemedi: {}", e)),
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(format!("{} paketi simüle edilerek kuruldu.", clean))
        }
    })
    .await
    .map_err(|e| format!("Kurulum işlemi hatası: {}", e))?
}

#[tauri::command]
async fn install_appimage(file_path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || install_appimage_blocking(&file_path))
        .await
        .map_err(|e| format!("AppImage kurulum işlemi hatası: {}", e))?
}

fn install_appimage_blocking(file_path: &str) -> Result<String, String> {
    let clean = file_path.trim();
    if clean.is_empty()
        || clean
            .chars()
            .any(|c| matches!(c, '\n' | '\r' | '"' | '\''))
    {
        return Err("Geçersiz dosya yolu.".to_string());
    }
    let src = Path::new(clean);
    if !src.exists() || !src.is_file() {
        return Err("Kurulacak AppImage dosyası bulunamadı.".to_string());
    }
    if !clean.to_lowercase().ends_with(".appimage") {
        return Err("Yalnızca .AppImage uzantılı dosyalar kurulabilir.".to_string());
    }

    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;

        let home = dirs::home_dir()
            .ok_or_else(|| "Kullanıcı ev dizini bulunamadı.".to_string())?;
        let canonical = fs::canonicalize(src)
            .map_err(|_| "Dosya yolu çözümlenemedi.".to_string())?;
        let canon_str = canonical.to_string_lossy().to_string();
        let home_str = home.to_string_lossy().to_string();
        if !canon_str.starts_with(&format!("{}/", home_str)) && !canon_str.starts_with("/tmp/") {
            return Err(
                "Güvenlik İlkesi: AppImage yalnızca kullanıcı çalışma alanından kurulabilir."
                    .to_string(),
            );
        }

        let raw_stem = canonical
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or("appimage-app");
        let slug: String = raw_stem
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        let slug = slug.trim_matches('-').to_string();
        let slug = if slug.is_empty() {
            "appimage-app".to_string()
        } else {
            slug
        };

        let bin_dir = home.join(".local/bin");
        fs::create_dir_all(&bin_dir)
            .map_err(|e| format!("Uygulama dizini oluşturulamadı: {}", e))?;
        let target = bin_dir.join(&slug);

        if canonical != target {
            fs::copy(&canonical, &target)
                .map_err(|e| format!("AppImage kopyalanamadı: {}", e))?;
        }
        let perms = fs::Permissions::from_mode(0o755);
        let _ = fs::set_permissions(&target, perms);

        let apps_dir = dirs::data_dir()
            .unwrap_or_else(|| home.join(".local/share"))
            .join("applications");
        fs::create_dir_all(&apps_dir)
            .map_err(|e| format!("Uygulama menüsü dizini oluşturulamadı: {}", e))?;

        let desktop_name: String = raw_stem
            .chars()
            .map(|c| if matches!(c, '\n' | '\r' | '\t') { ' ' } else { c })
            .collect();
        let desktop_name = desktop_name.trim().to_string();
        let desktop_name = if desktop_name.is_empty() {
            slug.clone()
        } else {
            desktop_name
        };
        let desktop_path = apps_dir.join(format!("{}.desktop", slug));
        let desktop = format!(
            "[Desktop Entry]\nType=Application\nName={}\nComment=AppImage olarak kuruldu (Ankora Ayaz DE)\nExec=\"{}\"\nIcon=application-x-executable\nTerminal=false\nCategories=Utility;\n",
            desktop_name,
            target.display()
        );
        fs::write(&desktop_path, desktop)
            .map_err(|e| format!("Masaüstü kısayolu yazılamadı: {}", e))?;

        let _ = Command::new("update-desktop-database")
            .arg(&apps_dir)
            .output();

        Ok(format!(
            "{} uygulaması ~/.local/bin içine kuruldu ve uygulama menüsüne eklendi.",
            desktop_name
        ))
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("Bu platformda AppImage kurulumu desteklenmez.".to_string())
    }
}

#[tauri::command]
async fn install_ollama() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        #[cfg(target_os = "linux")]
        {
            let helper = Path::new("/usr/local/bin/ankora-ollama-install");
            if !helper.exists() {
                return Err(
                    "Ollama kurulum yardımcısı bu sistemde bulunamadı; kurulum yalnızca Ankora ISO üzerinde yapılabilir."
                        .to_string(),
                );
            }
            match root_command("/usr/local/bin/ankora-ollama-install", &[]) {
                Ok(o) => {
                    let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
                    let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                    if o.status.success() {
                        Ok(if out.is_empty() {
                            "Ollama kuruldu ve servis başlatıldı.".to_string()
                        } else {
                            out
                        })
                    } else {
                        Err(format!(
                            "Ollama kurulumu başarısız:\n{}",
                            if err.is_empty() { out } else { err }
                        ))
                    }
                }
                Err(e) => Err(format!("Kurulum komutu yürütülemedi: {}", e)),
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err("Bu platformda Ollama kurulumu desteklenmez.".to_string())
        }
    })
    .await
    .map_err(|e| format!("Ollama kurulum işlemi hatası: {}", e))?
}

#[tauri::command]
async fn install_meb_certificate() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(install_meb_certificate_blocking)
        .await
        .map_err(|e| format!("MEB sertifika kurulumu yürütülemedi: {}", e))?
}

fn install_meb_certificate_blocking() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let helper = Path::new("/usr/local/bin/ayaz-pkg-helper");
        if !helper.exists() {
            return Err(
                "Güvenlik İlkesi: MEB sertifikası yalnızca ayaz-pkg-helper üzerinden kurulabilir."
                    .to_string(),
            );
        }
        let res = match root_command("/usr/local/bin/ayaz-pkg-helper", &["mebcert"]) {
            Ok(o) => o,
            Err(e) => return Err(format!("Paket yardımcısı çalıştırılamadı: {}", e)),
        };
        if !res.status.success() {
            let err = String::from_utf8_lossy(&res.stderr);
            let out = String::from_utf8_lossy(&res.stdout);
            let msg = if err.trim().is_empty() { out } else { err };
            return Err(format!("MEB sertifikası kurulamadı: {}", msg.trim()));
        }
        Ok("MEB kök sertifikası sisteme ve tarayıcı NSS deposuna kuruldu.".to_string())
    }

    #[cfg(not(target_os = "linux"))]
    {
        Err("Bu platformda MEB sertifika kurulumu desteklenmez.".to_string())
    }
}

#[tauri::command]
async fn remove_meb_certificate() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(remove_meb_certificate_blocking)
        .await
        .map_err(|e| format!("MEB sertifika kaldırma yürütülemedi: {}", e))?
}

fn remove_meb_certificate_blocking() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let helper = Path::new("/usr/local/bin/ayaz-pkg-helper");
        if !helper.exists() {
            return Err(
                "Güvenlik İlkesi: MEB sertifikası yalnızca ayaz-pkg-helper üzerinden kaldırılabilir."
                    .to_string(),
            );
        }
        let res = match root_command("/usr/local/bin/ayaz-pkg-helper", &["mebcert-remove"]) {
            Ok(o) => o,
            Err(e) => return Err(format!("Paket yardımcısı çalıştırılamadı: {}", e)),
        };
        if !res.status.success() {
            let err = String::from_utf8_lossy(&res.stderr);
            let out = String::from_utf8_lossy(&res.stdout);
            let msg = if err.trim().is_empty() { out } else { err };
            return Err(format!("MEB sertifikası kaldırılamadı: {}", msg.trim()));
        }
        Ok("MEB kök sertifikası sistemden ve tarayıcı depolarından kaldırıldı.".to_string())
    }

    #[cfg(not(target_os = "linux"))]
    {
        Err("Bu platformda MEB sertifika kaldırma desteklenmez.".to_string())
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct XdgUserDirs {
    pub home: String,
    pub desktop: String,
    pub download: String,
    pub documents: String,
    pub pictures: String,
    pub music: String,
    pub videos: String,
}

fn read_user_dirs_file(home: &Path) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let cfg = home.join(".config/user-dirs.dirs");
    if let Ok(content) = fs::read_to_string(&cfg) {
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim().to_string();
                let mut val = v.trim().trim_matches('"').to_string();
                if val.starts_with("$HOME") {
                    val = val.replacen("$HOME", &home.to_string_lossy(), 1);
                }
                map.insert(key, val);
            }
        }
    }
    map
}

#[tauri::command]
fn get_xdg_user_dirs() -> Result<XdgUserDirs, String> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
    let map = read_user_dirs_file(&home);
    let pick = |xdg_key: &str, fallbacks: &[&str]| -> String {
        if let Some(v) = map.get(xdg_key) {
            if !v.is_empty() {
                return v.clone();
            }
        }
        for fb in fallbacks {
            let p = home.join(fb);
            if p.is_dir() {
                return p.to_string_lossy().to_string();
            }
        }
        home.join(fallbacks.first().unwrap_or(&"Downloads"))
            .to_string_lossy()
            .to_string()
    };
    Ok(XdgUserDirs {
        home: home.to_string_lossy().to_string(),
        desktop: pick("XDG_DESKTOP_DIR", &["Desktop", "Masaüstü"]),
        download: pick("XDG_DOWNLOAD_DIR", &["Downloads", "İndirilenler"]),
        documents: pick("XDG_DOCUMENTS_DIR", &["Documents", "Belgeler"]),
        pictures: pick("XDG_PICTURES_DIR", &["Pictures", "Resimler"]),
        music: pick("XDG_MUSIC_DIR", &["Music", "Müzik"]),
        videos: pick("XDG_VIDEOS_DIR", &["Videos", "Videolar"]),
    })
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn resolve_user_desktop_dir(home_dir: &Path) -> PathBuf {
    get_xdg_user_dirs()
        .ok()
        .map(|x| PathBuf::from(x.desktop))
        .or_else(dirs::desktop_dir)
        .unwrap_or_else(|| {
            let tr_desk = home_dir.join("Masaüstü");
            if tr_desk.is_dir() {
                tr_desk
            } else {
                home_dir.join("Desktop")
            }
        })
}

fn find_icon_file(candidates: &[String]) -> Option<(PathBuf, &'static str)> {
    let mut search_dirs: Vec<PathBuf> = Vec::new();
    if let Some(home) = dirs::home_dir() {
        search_dirs.push(home.join(".local/share/icons"));
        search_dirs.push(home.join(".icons"));
    }
    search_dirs.push(PathBuf::from("/usr/share/icons"));
    search_dirs.push(PathBuf::from("/usr/share/pixmaps"));
    search_dirs.push(PathBuf::from("/usr/local/share/icons"));
    search_dirs.push(PathBuf::from("/usr/local/share/pixmaps"));

    for cand in candidates {
        let c = cand.trim();
        if c.is_empty() {
            continue;
        }
        // Mutlak yol doğrudan denenir (güvenli uzantılarla sınırlı).
        let as_path = Path::new(c);
        if as_path.is_absolute() {
            if as_path.is_file() {
                if let Some(ext) = as_path.extension().and_then(|s| s.to_str()) {
                    let mime: Option<&'static str> = match ext.to_lowercase().as_str() {
                        "png" => Some("image/png"),
                        "svg" => Some("image/svg+xml"),
                        "xpm" => Some("image/x-xpixmap"),
                        _ => None,
                    };
                    if let Some(m) = mime {
                        return Some((as_path.to_path_buf(), m));
                    }
                }
            }
            continue;
        }
        let base = c.rsplit('/').next().unwrap_or(c);
        for dir in &search_dirs {
            // Önce tema/simgesiz düz ad, sonra yaygın tema alt yolları.
            let rels = [
                format!("{}.png", base),
                format!("{}.svg", base),
                format!("{}.xpm", base),
                // FairyWren Ayaz seçkisi (ISO ile kurulur, düz dizin).
                format!("FairyWren_Ayaz/apps/{}.svg", base),
                format!("FairyWren_Ayaz/apps/{}.png", base),
                // Papirus (FairyWren seçkisinin taban seti, ISO paketi).
                format!("Papirus-Dark/scalable/apps/{}.svg", base),
                format!("Papirus/scalable/apps/{}.svg", base),
                format!("Papirus-Dark/48x48/apps/{}.svg", base),
                format!("Papirus/48x48/apps/{}.svg", base),
                format!("hicolor/48x48/apps/{}.png", base),
                format!("hicolor/scalable/apps/{}.svg", base),
                format!("hicolor/32x32/apps/{}.png", base),
                format!("Adwaita/48x48/apps/{}.png", base),
                format!("Adwaita/scalable/apps/{}.svg", base),
            ];
            for rel in &rels {
                let p = dir.join(rel);
                if p.is_file() {
                    let mime = if rel.ends_with(".svg") {
                        "image/svg+xml"
                    } else if rel.ends_with(".xpm") {
                        "image/x-xpixmap"
                    } else {
                        "image/png"
                    };
                    return Some((p, mime));
                }
            }
        }
    }
    None
}

/// Kurulmuş uygulamanın gerçek simgesini veri URL'si olarak döndürür.
/// Aday adlar sırayla denenir; dosya 512 KB'ı aşarsa reddedilir.
#[tauri::command]
async fn get_app_icon(names: Vec<String>) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let found = find_icon_file(&names);
        if let Some((path, mime)) = found {
            let bytes = fs::read(&path).map_err(|e| e.to_string())?;
            if bytes.len() > 512 * 1024 {
                return Ok(None);
            }
            return Ok(Some(format!(
                "data:{};base64,{}",
                mime,
                base64::engine::general_purpose::STANDARD.encode(&bytes)
            )));
        }
        Ok(None)
    })
    .await
    .map_err(|e| format!("İkon okunamadı: {}", e))?
}

#[tauri::command]
async fn remove_deb_package(package_name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || remove_deb_package_blocking(package_name))
        .await
        .map_err(|e| format!("Paket kaldırma yürütülemedi: {}", e))?
}

fn remove_deb_package_blocking(package_name: String) -> Result<String, String> {
    let clean_pkg = package_name.trim();
    if clean_pkg.is_empty() || !is_valid_deb_package_name(clean_pkg) {
        return Err("Geçersiz Debian paket adı.".to_string());
    }

    #[cfg(target_os = "linux")]
    {
        let mut desktop_names: Vec<String> = vec![format!("{}.desktop", clean_pkg)];
        if let Ok(dp) = Command::new("dpkg").args(["-L", clean_pkg]).output() {
            if dp.status.success() {
                for line in String::from_utf8_lossy(&dp.stdout).lines() {
                    let s = line.trim();
                    if s.ends_with(".desktop") && s.contains("/applications/") {
                        if let Some(fname) = Path::new(s).file_name().and_then(|n| n.to_str()) {
                            let fname_str = fname.to_string();
                            if !desktop_names.contains(&fname_str) {
                                desktop_names.push(fname_str);
                            }
                        }
                    }
                }
            }
        }

        let helper = Path::new("/usr/local/bin/ayaz-pkg-helper");
        let res = if helper.exists() {
            root_command("/usr/local/bin/ayaz-pkg-helper", &["remove", clean_pkg])
        } else {
            root_command("apt-get", &["remove", "-y", "--", clean_pkg])
        };

        match res {
            Ok(out) => {
                if out.status.success() {
                    let mut cleanup_dirs: Vec<PathBuf> = Vec::new();
                    if let Ok(xdg) = get_xdg_user_dirs() {
                        cleanup_dirs.push(PathBuf::from(xdg.desktop));
                    }
                    if let Some(desk_dir) = dirs::desktop_dir() {
                        if !cleanup_dirs.contains(&desk_dir) {
                            cleanup_dirs.push(desk_dir);
                        }
                    }
                    if let Some(home_dir) = dirs::home_dir() {
                        for cand in ["Masaüstü", "Desktop"] {
                            let p = home_dir.join(cand);
                            if !cleanup_dirs.contains(&p) {
                                cleanup_dirs.push(p);
                            }
                        }
                        cleanup_dirs.push(home_dir.join(".local/share/applications"));
                    }
                    for dir in &cleanup_dirs {
                        for fname in &desktop_names {
                            let _ = fs::remove_file(dir.join(fname));
                        }
                    }
                    Ok(format!("{} paketi başarıyla kaldırıldı.", clean_pkg))
                } else {
                    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    let stdout_s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    let detail = if err.is_empty() { stdout_s } else { err };
                    Err(format!("Paket kaldırma başarısız: {}", detail))
                }
            }
            Err(e) => Err(format!("apt-get çalıştırılamadı: {}", e)),
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        Ok(format!("{} paketi simülasyonda kaldırıldı.", clean_pkg))
    }
}

fn pkexec_available() -> bool {
    static PKEXEC_OK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PKEXEC_OK.get_or_init(|| {
        Command::new("pkexec")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    })
}

fn polkit_agent_running() -> bool {
    // Polkit grafik kimlik doğrulama ajanı denetimi (H3):
    // Ajan yoksa pkexec terminal bekleyerek kiosk sürecini askıda bırakmasın.
    let out = Command::new("pgrep")
        .arg("-f")
        .arg("polkit.*agent|lxpolkit|mate-polkit")
        .output();
    if let Ok(o) = out {
        if o.status.success() {
            return true;
        }
    }
    false
}

// sudo tek seferlik denetlenir: sudo kurulu değilse ya da parolasız erişim
// kapalıysa her komutta ikinci (boş) denemeye düşülmez.
fn sudo_available() -> bool {
    static SUDO_OK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SUDO_OK.get_or_init(|| {
        let check_bin_true = Command::new("sudo")
            .args(["-n", "/bin/true"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if check_bin_true {
            return true;
        }
        let check_usr_true = Command::new("sudo")
            .args(["-n", "/usr/bin/true"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if check_usr_true {
            return true;
        }
        Command::new("sudo")
            .args(["-n", "true"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    })
}

fn sudo_binary_exists() -> bool {
    static SUDO_BIN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SUDO_BIN.get_or_init(|| {
        Path::new("/usr/bin/sudo").exists()
            || Path::new("/bin/sudo").exists()
            || Command::new("sudo")
                .arg("--version")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
    })
}

fn ensure_polkit_agent_running() {
    #[cfg(target_os = "linux")]
    if !polkit_agent_running() && std::env::var("DISPLAY").is_ok() {
        for agent in [
            "/usr/bin/lxpolkit",
            "/usr/lib/policykit-1-gnome/polkit-gnome-authentication-agent-1",
            "/usr/libexec/polkit-gnome-authentication-agent-1",
        ] {
            if Path::new(agent).exists() {
                let mut cmd = Command::new(agent);
                if spawn_reaped(&mut cmd).is_ok() {
                    for _ in 0..6 {
                        std::thread::sleep(Duration::from_millis(200));
                        if polkit_agent_running() {
                            break;
                        }
                    }
                    break;
                }
            }
        }
    }
}

fn is_passwordless_polkit_helper(prog: &str, args: &[&str]) -> bool {
    prog == "/usr/local/bin/ayaz-pkg-helper"
        && matches!(
            args.first().copied(),
            Some(
                "install"
                    | "remove"
                    | "vendor"
                    | "apt-update"
                    | "apt-upgrade"
                    | "mebcert"
                    | "mebcert-remove"
                    | "set-timezone"
                    | "set-keyboard"
                    | "set-language"
                    | "sync-ntp"
                    | "drop-caches"
                    | "suspend"
                    | "snapshot-create"
            )
        )
}

fn run_pkexec(prog: &str, args: &[&str]) -> Option<std::process::Output> {
    if !pkexec_available() {
        return None;
    }
    if !is_passwordless_polkit_helper(prog, args) {
        if !polkit_agent_running() && std::env::var("DISPLAY").is_err() {
            return None;
        }
        ensure_polkit_agent_running();
        // Parola penceresi (openbox-rc.xml'de layer=above) Ayaz'ın arkasında kalmasın;
        // yalnızca etkileşimli parola gerektiren işlemlerde Ayaz geçici alta alınır.
        #[cfg(target_os = "linux")]
        {
            lower_ayaz_window();
        }
    }
    Command::new("pkexec")
        .arg(prog)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .ok()
}

// Root gereken yollar: önce sudo -n denenir (kurulu sistemlerde /etc/sudoers.d/ankora-updater
// izinli alt komutlar için çalışır; canlı sistemde ise tümü izinlidir). Parola/yetki hatası
// verirse PolicyKit (pkexec) yükseltmesine düşer.
fn root_command(prog: &str, args: &[&str]) -> std::io::Result<std::process::Output> {
    if sudo_binary_exists() {
        let out = Command::new("sudo")
            .arg("-n")
            .arg(prog)
            .args(args)
            .output()?;
        if out.status.success() {
            return Ok(out);
        }
        let err_lower = String::from_utf8_lossy(&out.stderr).to_lowercase();
        let sudo_denied = err_lower.contains("a password is required")
            || err_lower.contains("a terminal is required")
            || err_lower.contains("not allowed to execute")
            || err_lower.contains("bir parola gerekli")
            || err_lower.contains("parola gerekiyor")
            || err_lower.contains("sudo:");
        if !sudo_denied {
            return Ok(out);
        }
        if let Some(pk) = run_pkexec(prog, args) {
            return Ok(pk);
        }
        return Ok(out);
    }
    // sudo yoksa doğrudan dene; izin hatasında PolicyKit (pkexec) dener.
    let direct = Command::new(prog).args(args).output()?;
    let err_str = String::from_utf8_lossy(&direct.stderr).to_lowercase();
    let code = direct.status.code();
    let permission_denied = !direct.status.success()
        && (err_str.contains("permission denied")
            || err_str.contains("erişim engellendi")
            || err_str.contains("izin reddedildi")
            || err_str.contains("yetki")
            || err_str.contains("superuser")
            || err_str.contains("are you root")
            || err_str.contains("failed to open")
            || err_str.contains("could not open lock file")
            || matches!(code, Some(1 | 2 | 6 | 23 | 100 | 126)));
    if permission_denied {
        if let Some(pk) = run_pkexec(prog, args) {
            return Ok(pk);
        }
    }
    Ok(direct)
}

// Root sahibi /target dosyalarına yazım: sudo yokken doğrudan fs::write,
// varken sudo tee (stdin üzerinden).
fn root_write(path: &str, data: &str) -> Result<(), String> {
    if sudo_available() {
        let mut child = Command::new("sudo")
            .args(["-n", "tee", path])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("sudo tee başlatılamadı: {}", e))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(data.as_bytes())
                .map_err(|e| e.to_string())?;
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        Ok(())
    } else {
        match fs::write(path, data) {
            Ok(()) => Ok(()),
            Err(orig_err) => {
                if orig_err.kind() == std::io::ErrorKind::PermissionDenied
                    && pkexec_available()
                    && (polkit_agent_running() || std::env::var("DISPLAY").is_ok())
                {
                    let mut child = Command::new("pkexec")
                        .args(["tee", path])
                        .stdin(Stdio::piped())
                        .stdout(Stdio::null())
                        .stderr(Stdio::piped())
                        .spawn()
                        .map_err(|_| orig_err.to_string())?;
                    if let Some(mut stdin) = child.stdin.take() {
                        stdin
                            .write_all(data.as_bytes())
                            .map_err(|e| e.to_string())?;
                    }
                    let out = child.wait_with_output().map_err(|e| e.to_string())?;
                    if out.status.success() {
                        return Ok(());
                    }
                    let pk_err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    return Err(if pk_err.is_empty() {
                        orig_err.to_string()
                    } else {
                        pk_err
                    });
                }
                Err(orig_err.to_string())
            }
        }
    }
}

/// Terminal komutunun güvenlik politikasına (Security Whitelist) uygunluğunu denetler.
fn is_terminal_command_permitted(command: &str) -> Result<(), String> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Ok(());
    }

    // 1. Kesin izin verilen komutlar doğrudan onaylanır
    if EXACT_ALLOWED_COMMANDS.iter().any(|&c| c == trimmed) {
        return Ok(());
    }

    // 2. Exact whitelist haricinde tehlikeli kabuk zincirleme/yönlendirme karakterleri kesinlikle reddedilir
    let forbidden_chars = [';', '&', '|', '`', '$', '\n', '\r', '>', '<', '(', ')'];
    for fc in forbidden_chars {
        if trimmed.contains(fc) {
            return Err(format!("Güvenlik İlkesi İhlali: Komutta yetkisiz kabuk operatörü veya karakter tespit edildi ('{}').", fc));
        }
    }

    // 3. Komut parametrelerine ayrıştırılır
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.is_empty() {
        return Ok(());
    }

    let bin = parts[0];

    // Yasaklı ikili kontrolü (Kara Liste)
    if FORBIDDEN_LAUNCH_BINARIES.contains(&bin) {
        return Err(format!("Güvenlik İlkesi İhlali: '{}' komutu güvenlik politikası gereği doğrudan çalıştırılamaz.", bin));
    }

    // İzin verilen tekil araçlar kontrolü (Beyaz Liste)
    if !ALLOWED_UTILITIES.contains(&bin) {
        return Err(format!("Güvenlik İlkesi İhlali: '{}' komutu izin verilenler listesinde (whitelist) yer almıyor.", bin));
    }

    // 4. Hassas sistem dosyası kalıpları denetimi (SENSITIVE_FILE_PATTERNS)
    for arg in &parts[1..] {
        let arg_lower = arg.to_lowercase();
        for pattern in SENSITIVE_FILE_PATTERNS {
            if arg_lower.contains(&pattern.to_lowercase()) {
                return Err(format!(
                    "Güvenlik İlkesi İhlali: Hassas dosya/sistem yoluna erişim engellendi: '{}'.",
                    pattern
                ));
            }
        }
    }

    // 5. 'cat', 'head', 'tail', 'grep', 'wc' gibi dosya okuma araçlarında yol sınırı denetimi
    if ["cat", "head", "tail", "grep", "wc"].contains(&bin) {
        let home_dir = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
        let home_real = fs::canonicalize(&home_dir).unwrap_or_else(|_| home_dir.clone());
        let home_str = home_real.to_string_lossy().to_string();
        for arg in &parts[1..] {
            if arg.starts_with('-') {
                continue;
            }
            if arg.contains("..") || arg.starts_with('~') {
                return Err(format!(
                    "Güvenlik İlkesi İhlali: '{}' yolu dizin geçişi nedeniyle reddedildi.",
                    arg
                ));
            }
            if (arg.contains('*') || arg.contains('?') || arg.contains('['))
                && !arg.starts_with(&format!("{}/", home_str))
            {
                return Err(format!(
                    "Güvenlik İlkesi İhlali: '{}' kalıbı ev dizini dışında kullanılamaz.",
                    arg
                ));
            }
            if arg.starts_with('/') {
                let canon_arg = fs::canonicalize(arg)
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|_| arg.to_string());
                let is_allowed_cat = ALLOWED_CAT_FILES.contains(arg)
                    || ALLOWED_CAT_FILES.contains(&canon_arg.as_str());
                let is_in_home = canon_arg == home_str
                    || canon_arg.starts_with(&format!("{}/", home_str));

                if !is_allowed_cat && !is_in_home {
                    return Err(format!("Güvenlik İlkesi İhlali: '{}' yolu izin verilen telemetri veya kullanıcı dosyaları listesinde yer almıyor.", arg));
                }
            }
        }
    }

    Ok(())
}

/// Terminalde yazılan `apt-get` işlemlerini kabuktan (bash -c) çıkarmadan,
/// doğrudan root_command üzerinden güvenli şekilde yürütür. Güncelleme ve
/// kurulum bu geçit üzerinden mümkündür; kara liste ikilileri hâlâ engellidir.
fn is_valid_apt_search_term(term: &str) -> bool {
    !term.is_empty()
        && term.len() <= 64
        && !term.starts_with('-')
        && term
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.' | '_' | ':'))
}

fn parse_apt_passthrough(command: &str) -> Option<Vec<(String, Vec<String>)>> {
    let segments: Vec<&str> = command
        .split("&&")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();

    if segments.is_empty() || segments.len() > 2 {
        return None;
    }

    let mut ops: Vec<(String, Vec<String>)> = Vec::new();

    for seg in &segments {
        let parts: Vec<&str> = seg.split_whitespace().collect();
        if parts.is_empty() {
            return None;
        }
        // İsteğe bağlı `sudo` öneki yalnızca güvenli apt/apt-get alt komutlarıyla kabul edilir
        let cmd_parts = if parts[0] == "sudo" {
            &parts[1..]
        } else {
            &parts[..]
        };
        if cmd_parts.is_empty() || (cmd_parts[0] != "apt-get" && cmd_parts[0] != "apt") {
            return None;
        }

        match cmd_parts.get(1).copied().unwrap_or("") {
            "update" => {
                if cmd_parts.len() != 2 {
                    return None;
                }
                ops.push(("update".into(), vec![]));
            }
            "upgrade" | "full-upgrade" | "dist-upgrade" => {
                // Yalnızca -y / --yes bayraklarına izin verilir; bağımsız ek
                // argüman reddedilirse geçit devralmaz (None → normal yol).
                let extra: Vec<&&str> = cmd_parts[2..]
                    .iter()
                    .filter(|f| **f != "-y" && **f != "--yes")
                    .collect();
                if !extra.is_empty() {
                    return None;
                }
                let mut args = vec!["-y".to_string()];
                args.extend(cmd_parts[2..].iter().map(|s| (*s).to_string()));
                ops.push(("upgrade".into(), args));
            }
            "install" => {
                let pkgs: Vec<&&str> = cmd_parts[2..]
                    .iter()
                    .filter(|f| **f != "-y" && **f != "--yes" && **f != "--no-install-recommends")
                    .collect();
                if pkgs.is_empty() {
                    return None;
                }
                for p in &pkgs {
                    if !is_valid_deb_package_name(p) {
                        return None;
                    }
                }
                let mut args = vec![
                    "-y".to_string(),
                    "--no-install-recommends".to_string(),
                    "--".to_string(),
                ];
                args.extend(pkgs.iter().map(|s| (*s).to_string()));
                ops.push(("install".into(), args));
            }
            "remove" => {
                let pkgs: Vec<&&str> = cmd_parts[2..]
                    .iter()
                    .filter(|f| **f != "-y" && **f != "--yes")
                    .collect();
                if pkgs.is_empty() {
                    return None;
                }
                for p in &pkgs {
                    if !is_valid_deb_package_name(p) {
                        return None;
                    }
                }
                let mut args = vec!["-y".to_string(), "--".to_string()];
                args.extend(pkgs.iter().map(|s| (*s).to_string()));
                ops.push(("remove".into(), args));
            }
            "search" => {
                let terms: Vec<&&str> = cmd_parts[2..].iter().collect();
                if terms.is_empty() || terms.iter().any(|t| !is_valid_apt_search_term(t)) {
                    return None;
                }
                ops.push(("search".into(), terms.iter().map(|s| (*s).to_string()).collect()));
            }
            "show" => {
                let pkgs: Vec<&&str> = cmd_parts[2..].iter().collect();
                if pkgs.is_empty() || pkgs.iter().any(|p| !is_valid_deb_package_name(p)) {
                    return None;
                }
                ops.push(("show".into(), pkgs.iter().map(|s| (*s).to_string()).collect()));
            }
            _ => return None,
        }
    }

    if ops.is_empty() {
        None
    } else {
        Some(ops)
    }
}

fn append_apt_output(
    op: &str,
    out: std::process::Output,
    combined: &mut String,
) -> Result<(), String> {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        if !stderr.trim().is_empty() {
            return Err(format!("apt-get {}: {}", op, stderr.trim()));
        }
        return Err(format!(
            "apt-get {} komutu hata verdi (çıkış kodu {}).",
            op,
            out.status.code().unwrap_or(-1)
        ));
    }
    if !stdout.is_empty() {
        combined.push_str(&stdout);
        if !combined.ends_with('\n') {
            combined.push('\n');
        }
    }
    Ok(())
}

/// Terminal'deki doğrudan apt/apt-get çağrılarını güvenli geçiş kapısı üzerinden yürütür.
fn try_apt_get_passthrough(command: &str) -> Option<Result<String, String>> {
    let ops = parse_apt_passthrough(command)?;

    Some((move || {
        let mut combined = String::new();
        let helper_exists = Path::new("/usr/local/bin/ayaz-pkg-helper").exists();
        for (op, args) in ops {
            if op == "search" || op == "show" {
                let out = Command::new("apt-cache")
                    .arg(&op)
                    .arg("--")
                    .args(&args)
                    .output()
                    .map_err(|e| format!("apt-cache çalıştırılamadı: {}", e))?;
                append_apt_output(&op, out, &mut combined)?;
                continue;
            }
            if helper_exists && (op == "install" || op == "remove") {
                let pkgs: Vec<&str> = args
                    .iter()
                    .skip_while(|a| a.as_str() != "--")
                    .skip(1)
                    .map(|s| s.as_str())
                    .collect();
                let action = op.as_str();
                for pkg in pkgs {
                    let out = root_command("/usr/local/bin/ayaz-pkg-helper", &[action, pkg])
                        .map_err(|e| format!("apt-get çalıştırılamadı: {}", e))?;
                    append_apt_output(&op, out, &mut combined)?;
                }
                continue;
            }
            let out = if helper_exists && op == "update" {
                root_command("/usr/local/bin/ayaz-pkg-helper", &["apt-update"])
            } else if helper_exists && op == "upgrade" {
                root_command("/usr/local/bin/ayaz-pkg-helper", &["apt-upgrade"])
            } else {
                let mut argv: Vec<String> = args.clone();
                argv.insert(0, op.clone());
                let argv_ref: Vec<&str> = argv.iter().map(|s| s.as_str()).collect();
                root_command("apt-get", &argv_ref)
            }
            .map_err(|e| format!("apt-get çalıştırılamadı: {}", e))?;
            append_apt_output(&op, out, &mut combined)?;
        }
        Ok(combined)
    })())
}

#[tauri::command]
async fn run_terminal_command(command: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || run_terminal_command_blocking(command))
        .await
        .map_err(|e| format!("Komut yürütülemedi: {}", e))?
}

fn run_terminal_command_blocking(command: String) -> Result<String, String> {
    let cmd_trimmed = command.trim();
    if cmd_trimmed.is_empty() {
        return Ok(String::new());
    }

    // apt-get update/upgrade/install güvenli geçidi: beyaz listeye girmeden
    // önce yakalanır ve kabuk devre dışı bırakılarak root_command ile yürütülür.
    if let Some(res) = try_apt_get_passthrough(cmd_trimmed) {
        return res;
    }

    if cmd_trimmed == "apt-get clean"
        || cmd_trimmed == "rm -rf /tmp/*"
        || cmd_trimmed == "apt-get clean && rm -rf /tmp/*"
    {
        #[cfg(target_os = "linux")]
        {
            let mut report = Vec::new();
            if cmd_trimmed.contains("apt-get clean") {
                let out = root_command("apt-get", &["clean"])
                    .map_err(|e| format!("APT önbelleği temizlenemedi: {}", e))?;
                if !out.status.success() {
                    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    return Err(if err.is_empty() {
                        format!(
                            "apt-get clean hata verdi (çıkış kodu {}).",
                            out.status.code().unwrap_or(-1)
                        )
                    } else {
                        format!("apt-get clean: {}", err)
                    });
                }
                report.push("APT paket önbelleği temizlendi.".to_string());
            }
            if cmd_trimmed.contains("rm -rf /tmp/*") {
                // Aktif masaüstü/X11 IPC soket ve durum dosyalarını koru
                let protected = [
                    "ayaz-", "ankora-", ".X11-unix", ".ICE-unix", ".XIM-unix",
                    ".font-unix", "ssh-", "gpg-", "dbus-", "pulse-", "pipewire-", "systemd-",
                ];
                if let Ok(entries) = fs::read_dir("/tmp") {
                    for entry in entries.flatten() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        if protected.iter().any(|p| name.starts_with(p)) {
                            continue;
                        }
                        let p = entry.path();
                        if p.is_dir() && !p.is_symlink() {
                            let _ = fs::remove_dir_all(&p);
                        } else {
                            let _ = fs::remove_file(&p);
                        }
                    }
                }
                report.push("/tmp geçici dosyaları (aktif oturum dosyaları korunarak) temizlendi.".to_string());
            }
            return Ok(report.join("\n"));
        }
        #[cfg(not(target_os = "linux"))]
        {
            return Ok(format!("[Simüle bash çıkışı]: {} başarıyla yürütüldü.", cmd_trimmed));
        }
    }

    // Güvenlik İlkesi (Whitelist & Parameter Sanity) denetimi
    is_terminal_command_permitted(cmd_trimmed)?;

    #[cfg(target_os = "linux")]
    {
        let child = Command::new("/bin/bash")
            .arg("-c")
            .arg(cmd_trimmed)
            .env("TERM", "xterm-256color")
            .env("PAGER", "cat")
            .output();

        match child {
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout).to_string();
                let stderr = String::from_utf8_lossy(&out.stderr).to_string();
                let mut combined = stdout;
                if !stderr.is_empty() {
                    if !combined.is_empty() && !combined.ends_with('\n') {
                        combined.push('\n');
                    }
                    combined.push_str(&stderr);
                }
                // SEC-12: DoS ve bellek tüketimini önlemek için çıktı boyutu sınırlandırılır
                if combined.len() > 1_000_000 {
                    combined.truncate(1_000_000);
                    combined.push_str("\n... [Güvenlik Sınırı: Çıktı boyutu 1 MB sınırını aştığı için kırpıldı.]");
                }
                Ok(combined)
            }
            Err(e) => Err(format!("Komut yürütülemedi: {}", e)),
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        Ok(format!(
            "[Simüle bash çıkışı]: {} başarıyla yürütüldü.",
            cmd_trimmed
        ))
    }
}

/// Etkileşimli TUI (nano, vim, htop vb.) veya doğrudan sistem terminali emülatörünü başlatır
#[tauri::command]
async fn launch_interactive_terminal(
    command: Option<String>,
    cwd: Option<String>,
) -> Result<String, String> {
    #[cfg(not(target_os = "linux"))]
    let _ = &cwd;
    #[cfg(target_os = "linux")]
    {
        let terminal_candidates = [
            "x-terminal-emulator",
            "xterm",
            "lxterminal",
            "xfce4-terminal",
            "sakura",
            "urxvt",
            "kitty",
            "alacritty",
        ];
        let mut chosen_term = None;
        for term in terminal_candidates {
            if let Ok(o) = Command::new("which").arg(term).output() {
                if o.status.success() {
                    chosen_term = Some(term.to_string());
                    break;
                }
            }
        }

        let term_bin = chosen_term.unwrap_or_else(|| "xterm".to_string());
        let cmd_str = command.unwrap_or_default().trim().to_string();
        if !cmd_str.is_empty() {
            // Güvenlik Denetimi: Shell metakarakter ve enjeksiyon engeli
            let forbidden_chars = [';', '&', '|', '`', '$', '\n', '\r', '>', '<', '(', ')'];
            for fc in forbidden_chars {
                if cmd_str.contains(fc) {
                    return Err(format!("Güvenlik İlkesi İhlali: Terminal komutunda yasaklı kabuk karakteri ('{}') tespit edildi.", fc));
                }
            }
            let first_word = cmd_str.split_whitespace().next().unwrap_or("");
            let base_first = Path::new(first_word)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(first_word);
            if first_word.contains("..") || FORBIDDEN_LAUNCH_BINARIES.contains(&base_first) {
                return Err(format!(
                    "Güvenlik İlkesi İhlali: '{}' komutu doğrudan başlatılamaz.",
                    base_first
                ));
            }
            for pat in SENSITIVE_FILE_PATTERNS {
                if cmd_str.to_lowercase().contains(&pat.to_lowercase()) {
                    return Err(format!(
                        "Güvenlik İlkesi İhlali: Hassas sisteme erişim engellendi: '{}'.",
                        pat
                    ));
                }
            }
        }

        let mut spawn_cmd = Command::new(&term_bin);
        spawn_cmd.env(
            "DISPLAY",
            std::env::var("DISPLAY").unwrap_or_else(|_| ":0".to_string()),
        );
        if let Some(dir_raw) = cwd.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let dir_path = Path::new(dir_raw);
            if dir_path.is_dir() {
                if let Ok(canon_dir) = fs::canonicalize(dir_path) {
                    let canon_s = canon_dir.to_string_lossy();
                    let blocked = ["/root", "/proc", "/sys", "/dev"]
                        .iter()
                        .any(|r| canon_s == *r || canon_s.starts_with(&format!("{}/", r)));
                    if !blocked {
                        spawn_cmd.current_dir(canon_dir);
                    }
                }
            }
        }

        if !cmd_str.is_empty() {
            let script = format!("{}; echo; echo '[İşlem tamamlandı, pencereyi kapatmak için Enter tuşuna basın]'; read -r _", cmd_str);
            spawn_cmd.args(["-e", "bash", "-c", &script]);
        }

        match spawn_reaped(&mut spawn_cmd) {
            Ok(_) => {
                lower_ayaz_window();
                Ok(format!("Sistem terminali ({}) başlatıldı.", term_bin))
            }
            Err(e) => Err(format!("Terminal başlatılamadı ({}): {}", term_bin, e)),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok("Geliştirme ortamında simüle terminal açıldı.".to_string())
    }
}

// ============================================================================
// 5. GÜVENLİ BELGE OKUYUCU (PATH TRAVERSAL KORUMALI) - GÜVENLİK BULGUSU #5
// ============================================================================
#[tauri::command]
async fn read_document_file(file_path: String) -> Result<DocumentResult, String> {
    let raw_path = Path::new(&file_path);

    // 1. Dizin geçişi engeli
    if file_path.contains("..") {
        return Err("Güvenlik Hatası: Dizin geçişine ('..') izin verilmez.".to_string());
    }

    // 2. İzin verilen belge uzantısı kontrolü
    let extension = raw_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !ALLOWED_DOC_EXTENSIONS.contains(&extension.as_str()) {
        return Err(format!(
            "Güvenlik Hatası: '.{}' uzantılı dosyalar güvenlik nedeniyle okunamaz.",
            extension
        ));
    }

    // 3. Kanonik dosya yolunu çözümleme
    let canonical = match fs::canonicalize(raw_path) {
        Ok(p) => p,
        Err(_) => return Err(format!("Belge bulunamadı veya erişilemiyor: {}", file_path)),
    };

    // 4. Kanonik dosya yolu üzerinde hassas sistem dosyası kalıp kontrolü
    let canonical_lower = canonical.to_string_lossy().to_lowercase();
    if SENSITIVE_FILE_PATTERNS
        .iter()
        .any(|pat| canonical_lower.contains(pat))
    {
        return Err("Güvenlik Hatası: Hassas sistem dosyalarının okunması engellendi.".to_string());
    }

    // 5. İzin verilen dizin sınırları denetimi
    let allowed_dirs: Vec<PathBuf> = vec![
        dirs::document_dir().unwrap_or_default(),
        dirs::download_dir().unwrap_or_default(),
        dirs::home_dir().unwrap_or_default(),
        PathBuf::from("/root/Belgeler"),
        PathBuf::from("/usr/share/doc"),
        std::env::current_dir().unwrap_or_default(),
    ];

    let is_in_allowed_dir = allowed_dirs
        .iter()
        .any(|d| !d.as_os_str().is_empty() && canonical.starts_with(d));

    if !is_in_allowed_dir {
        let file_name = canonical.file_name().unwrap_or_default().to_string_lossy();
        if file_name != "ankora-sistem-rehberi.pdf"
            && file_name != "kiosk-ayarlari.txt"
            && file_name != "kiosk-ayarlari.md"
        {
            return Err("Güvenlik Hatası: Yalnızca kullanıcı belgeleri ve sistem dokümantasyonu dizinindeki dosyalar okunabilir.".to_string());
        }
    }

    let metadata = fs::metadata(&canonical).map_err(|e| e.to_string())?;

    // 7. Dosya boyutu sınırı (En fazla 50 MB)
    let file_size = metadata.len();
    if file_size > 50 * 1024 * 1024 {
        return Err("Dosya boyutu çok büyük (50 MB üstü kabul edilmez).".to_string());
    }

    let file_name = canonical
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();

    match extension.as_str() {
        "pdf" => {
            let mut file = fs::File::open(&canonical).map_err(|e| e.to_string())?;
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
            let data_uri = format!("data:application/pdf;base64,{}", b64);

            Ok(DocumentResult {
                file_name,
                file_type: "pdf".to_string(),
                file_size,
                content: data_uri,
            })
        }
        "png" | "jpg" | "jpeg" | "webp" | "gif" => {
            // Görsel, data URI olarak aynı Office çerçevesinde gösterilir.
            let mut file = fs::File::open(&canonical).map_err(|e| e.to_string())?;
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
            let mime = match extension.as_str() {
                "png" => "image/png",
                "jpg" | "jpeg" => "image/jpeg",
                "webp" => "image/webp",
                _ => "image/gif",
            };

            Ok(DocumentResult {
                file_name,
                file_type: "image".to_string(),
                file_size,
                content: format!("data:{};base64,{}", mime, b64),
            })
        }
        _ => {
            let text =
                fs::read_to_string(&canonical).map_err(|e| format!("Dosya okunamadı: {}", e))?;
            Ok(DocumentResult {
                file_name,
                file_type: if extension == "docx" {
                    "docx".to_string()
                } else {
                    "text".to_string()
                },
                file_size,
                content: text,
            })
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ReadThemeResult {
    pub file_name: String,
    pub file_size: u64,
    pub content: String,
}

/// Tema Stüdyosu dosya okuma komutu: yalnızca .css / .json uzantılı tema
/// dosyalarını okur. Dizin geçişi, hassas sistem dosyaları ve 512 KB üstü
/// içerik reddedilir; sonuç Theme Studio import hattına döner.
#[tauri::command]
async fn read_theme_file(file_path: String) -> Result<ReadThemeResult, String> {
    let raw_path = Path::new(&file_path);

    // 1. Dizin geçişi engeli
    if file_path.contains("..") {
        return Err("Güvenlik Hatası: Dizin geçişine ('..') izin verilmez.".to_string());
    }

    // 2. İzin verilen uzantı kontrolü
    let extension = raw_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    if extension != "css" && extension != "json" {
        return Err(format!(
            "Güvenlik Hatası: '.{}' uzantılı dosyalar tema paketi olarak okunamaz; yalnızca .css ve .json.",
            extension
        ));
    }

    // 3. Kanonik yol çözümleme
    let canonical = match fs::canonicalize(raw_path) {
        Ok(p) => p,
        Err(_) => return Err(format!("Tema dosyası bulunamadı veya erişilemiyor: {}", file_path)),
    };

    // 4. Hassas sistem dosyası kalıp kontrolü
    let canonical_lower = canonical.to_string_lossy().to_lowercase();
    if SENSITIVE_FILE_PATTERNS
        .iter()
        .any(|pat| canonical_lower.contains(pat))
    {
        return Err("Güvenlik Hatası: Hassas sistem dosyalarının okunması engellendi.".to_string());
    }

    // 5. Kullanıcı dizin sınırları: tema dosyası kullanıcı alanında yaşar.
    let allowed_dirs: Vec<PathBuf> = vec![
        dirs::document_dir().unwrap_or_default(),
        dirs::download_dir().unwrap_or_default(),
        dirs::home_dir().unwrap_or_default(),
        dirs::desktop_dir().unwrap_or_default(),
    ];
    let is_in_allowed_dir = allowed_dirs
        .iter()
        .any(|d| !d.as_os_str().is_empty() && canonical.starts_with(d));
    if !is_in_allowed_dir {
        return Err(
            "Güvenlik Hatası: Tema dosyası yalnızca kullanıcı dizinlerinden (Belgeler, İndirilenler, Resimler) yüklenebilir."
                .to_string(),
        );
    }

    // 6. Boyut sınırı: 512 KB (tema paketleri görsel taşımaz)
    let file_size = fs::metadata(&canonical).map_err(|e| e.to_string())?.len();
    if file_size > 512 * 1024 {
        return Err("Dosya çok büyük (512 KB üstü tema paketi kabul edilmez).".to_string());
    }

    let content = fs::read_to_string(&canonical)
        .map_err(|e| format!("Dosya okunamadı (UTF-8 olmayan içerik devredildi): {}", e))?;

    let file_name = canonical
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();

    Ok(ReadThemeResult {
        file_name,
        file_size,
        content,
    })
}

#[tauri::command]
async fn list_available_documents() -> Result<Vec<String>, String> {
    let mut files = Vec::new();
    let search_roots = [
        dirs::document_dir().unwrap_or_default(),
        dirs::download_dir().unwrap_or_default(),
        PathBuf::from("/root/Belgeler"),
    ];

    for root in &search_roots {
        if root.exists() {
            if let Ok(entries) = fs::read_dir(root) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
                        let ext = ext.to_lowercase();
                        if ALLOWED_DOC_EXTENSIONS.contains(&ext.as_str()) {
                            files.push(path.to_string_lossy().to_string());
                        }
                    }
                }
            }
        }
    }

    if files.is_empty() {
        files.push("/root/Belgeler/ankora-sistem-rehberi.pdf".to_string());
        files.push("/root/Belgeler/kiosk-ayarlari.txt".to_string());
    }

    Ok(files)
}

// ============================================================================
// 6. ANKORA AI, SSRF KORUMASI VE GÜVENLİ EYLEM ZİNCİRİ - BULGULAR #7 VE #8 GİDERİLDİ
// ============================================================================

fn is_private_or_restricted_ip(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(ipv4) => {
            let octets = ipv4.octets();
            // Bulut meta verisi & Link-local: 169.254.0.0/16
            if octets[0] == 169 && octets[1] == 254 {
                return true;
            }
            // Özel IPv4 Blokları (RFC 1918)
            if octets[0] == 10 {
                return true;
            }
            // 172.16.0.0/12
            if octets[0] == 172 && (16..=31).contains(&octets[1]) {
                return true;
            }
            // 192.168.0.0/16
            if octets[0] == 192 && octets[1] == 168 {
                return true;
            }
            // 0.0.0.0/8
            if octets[0] == 0 {
                return true;
            }
            // 100.64.0.0/10 (CGNAT / Shared Address Space)
            if octets[0] == 100 && (64..=127).contains(&octets[1]) {
                return true;
            }
            // 198.18.0.0/15 (Benchmark Testing)
            if octets[0] == 198 && (octets[1] == 18 || octets[1] == 19) {
                return true;
            }
            // 240.0.0.0/4 (Reserved / Future Use)
            if octets[0] >= 240 {
                return true;
            }
            // 127.0.0.0/8 (Loopback)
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
            // ::/128 (Unspecified)
            if seg.iter().all(|&s| s == 0) {
                return true;
            }
            // ::1/128 (Loopback)
            if seg[..7].iter().all(|&s| s == 0) && seg[7] == 1 {
                return true;
            }
            // fe80::/10 (Link-local)
            if (seg[0] & 0xffc0) == 0xfe80 {
                return true;
            }
            // fc00::/7 (ULA)
            if (seg[0] & 0xfe00) == 0xfc00 {
                return true;
            }
            // 2001:db8::/32 (Documentation)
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

    // Bulut sağlayıcı meta veri etki alanları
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

    if let Ok(mut pending) = PENDING_AGENT_ACTION.lock() {
        *pending = Some((token.clone(), cmd.to_string(), Instant::now()));
    }

    token
}

fn build_local_ai_diagnostic_response(prompt: &str, mode: &str) -> AiResponse {
    let p_lower = prompt.to_lowercase();
    let tele = collect_system_telemetry().unwrap_or(SystemTelemetry {
        os_name: format!("Ankora Linux {}", env!("CARGO_PKG_VERSION")),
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
                env!("CARGO_PKG_VERSION"), tele.os_name, tele.init_system, tele.kernel, tele.cpu_cores, tele.cpu_percent, tele.memory_used_mb, tele.memory_total_mb, ram_pct, tele.disk_used_gb, tele.disk_total_gb, disk_pct, uptime_mins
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
async fn query_local_ai(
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
    let img_b64 = if trimmed_img.is_empty() {
        None
    } else {
        Some(trimmed_img.to_string())
    };
    let prov = provider
        .unwrap_or_else(|| "ollama".to_string())
        .to_lowercase();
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
        format!("[Sistem Özeti: Ankora Linux {} | Masaüstü: {} | Devuan Excalibur | SysVinit]", env!("CARGO_PKG_VERSION"), desktop_session)
    };

    let base_sys_prompt = match mode.as_str() {
        "doctor" => {
            "Sen Ankora Linux (Devuan Excalibur, SysVinit; Ayaz DE, Xfce ve KDE Plasma 6 oturumları) Sistem Doktoru ve arıza giderme uzmanısın. \
            Kırık paketler, ZRAM takas alanı, disk doluluğu, X11/LightDM/Openbox/Xfce/KDE/WebKitGTK oturumu ve ağ sorunlarını teşhis et. \
            Eğer bir komut yürütülmesi gerekiyorsa yanıtının sonuna tam olarak şu formatta bir eylem etiketi ekle: \
            <<<ACTION:{\"command\":\"izin_verilen_komut\",\"desc\":\"Eylemin açıklaması\"}>>> \
            İzin verilen komutlar: /usr/local/bin/ankora-doctor, apt-get clean && rm -rf /tmp/*, df -h / && free -m, df -h /, free -h, swapon --show, ip -br addr, lscpu, lsblk, ps aux, top -b -n 1, uptime, uname -a, sync."
        }
        "developer" => {
            "Sen Ankora Linux (Devuan Excalibur; Ayaz DE, Xfce ve KDE Plasma 6) sistem geliştirici ve terminal asistanısın. \
            Bash betikleri, Debian derleme, Rust/C geliştirme, ankora-export-xfce / ankora-export-kde araçları ve paket yönetimi konusunda teknik rehberlik sağla. \
            Eğer bir komut yürütülmesi gerekiyorsa yanıtının sonuna tam olarak şu formatta bir eylem etiketi ekle: \
            <<<ACTION:{\"command\":\"izin_verilen_komut\",\"desc\":\"Eylemin açıklaması\"}>>> \
            İzin verilen komutlar: /usr/local/bin/ankora-doctor, apt-get clean && rm -rf /tmp/*, df -h / && free -m, df -h /, free -h, swapon --show, ip -br addr, lscpu, lsblk, ps aux, top -b -n 1, uptime, uname -a, sync."
        }
        "general" => {
            "Sen Ankora Linux işletim sisteminin (Ayaz DE, Xfce ve KDE Plasma 6 uyumlu) dost canlısı, Türkçe ve profesyonel genel asistanısın. \
            Kullanıcının sorularını açık, kibar ve teknik doğrulukla yanıtla. \
            Gerekirse şu izinli sistem komutlarından birini ekleyebilirsin: \
            <<<ACTION:{\"command\":\"izin_verilen_komut\",\"desc\":\"Eylemin açıklaması\"}>>> \
            (İzin verilen: /usr/local/bin/ankora-doctor, df -h / && free -m, df -h /, free -h, swapon --show, ip -br addr, lscpu, lsblk, ps aux, top -b -n 1, uptime, uname -a, apt-get clean && rm -rf /tmp/*, sync)."
        }
        _ => {
            "Sen Ankora Linux (Devuan Excalibur; Ayaz DE, Xfce ve KDE Plasma 6) yerel sistem yöneticisi ve teftiş ajanısın. \
            Kullanıcıya teknik, kısa ve profesyonel yanıtlar ver. Aktif oturumu dikkate al (Xfce/KDE veya Ayaz DE). \
            Eğer kullanıcının talebi sistemde bir bakım, telemetre sorgusu veya temizlik gerektiriyorsa, \
            yanıtının sonuna tam olarak şu formatta bir eylem etiketi ekle: \
            <<<ACTION:{\"command\":\"izin_verilen_komut\",\"desc\":\"Eylemin açıklaması\"}>>> \
            İzin verilen komutlar: /usr/local/bin/ankora-doctor, apt-get clean && rm -rf /tmp/*, df -h / && free -m, df -h /, free -h, swapon --show, ip -br addr, lscpu, lsblk, ps aux, top -b -n 1, uptime, uname -a, sync. \
            Asla tehlikeli veya rastgele komut üretme."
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

    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(30))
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
                    // İzin listesi dışındaki ham <<<ACTION:...>>> etiketini kullanıcıya sızdırma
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

    // 1. OLLAMA (Yalnızca yerel IP / localhost)
    if prov == "ollama" {
        let url = endpoint.unwrap_or_else(|| "http://127.0.0.1:11434/api/generate".to_string());
        if !url.starts_with("http://127.0.0.1:") && !url.starts_with("http://localhost:") {
            return Err("Güvenlik Hatası: Ollama uç noktası yalnızca yerel adreslerde (127.0.0.1 veya localhost) çalışabilir.".to_string());
        }
        let ai_model = model.unwrap_or_else(|| "qwen2.5:0.5b".to_string());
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
            "stream": false
        });
        let vision_b64 = if is_vision_model {
            img_b64.as_deref()
        } else {
            None
        };
        if let Some(b64) = vision_b64 {
            payload["images"] = serde_json::json!([b64]);
        }

        if let Ok(resp) = client.post(&url).json(&payload).send().await {
            if resp.status().is_success() {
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
        }
    }
    // 2. GOOGLE GEMINI (Resmi Güvenli Endpoint)
    else if prov == "gemini" {
        if resolved_key.is_empty() {
            return Err("Google Gemini API anahtarı bulunamadı. Lütfen API Ayarları panelinden anahtarınızı kaydedin.".to_string());
        }
        let ai_model = model.unwrap_or_else(|| "gemini-2.5-flash".to_string());
        // Anahtar URL'ye yazılmaz: sorgu satırları proxy, günlük ve hata
        // ekranlarına aynen düşer. Model adı yol kısmını da dar tutulur.
        if !ai_model
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._/".contains(c))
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
            .header("x-goog-api-key", resolved_key.as_str())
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
                return Err(format!(
                    "Gemini API Hatası (HTTP {}): API anahtarını veya model adını kontrol edin.",
                    resp.status()
                ));
            }
            Err(e) => return Err(format!("Gemini bağlantı hatası: {}", e)),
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
        let ai_model = model.unwrap_or(default_model);

        let mut req = client.post(&url);
        if !resolved_key.is_empty() {
            req = req.header("Authorization", format!("Bearer {}", resolved_key));
        } else if prov != "custom" {
            return Err(format!("{} API anahtarı tanımlanmadı. Lütfen API Ayarları panelinden anahtarınızı kaydedin.", prov.to_uppercase()));
        }

        let vision_b64 = if prov == "openai" || prov == "openrouter" {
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
                return Err(format!(
                    "API Servis Hatası (HTTP {}): API anahtarı veya servis adresi doğrulanamadı.",
                    resp.status()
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

    // Yerel akıllı analiz modu (Fallback)
    Ok(build_local_ai_diagnostic_response(&prompt, &mode))
}

#[tauri::command]
async fn execute_agent_confirmed_action(command: String, token: String) -> Result<String, String> {
    let cmd_trimmed = command.trim();
    if !ALLOWED_AGENT_ACTIONS.contains(&cmd_trimmed) {
        return Err("Güvenlik İlkesi İhlali: Bu eylem önceden onaylanmış güvenlik politikası listesinde yer almıyor.".to_string());
    }

    let token_valid = {
        let mut pending = PENDING_AGENT_ACTION.lock().map_err(|e| e.to_string())?;
        if let Some((stored_token, stored_cmd, created_at)) = pending.take() {
            let is_match = stored_token == token.trim() && stored_cmd == cmd_trimmed;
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
// 7. GÜVENLİ KURULUM MOTORU (COMMAND ARGS & STDIN CHPASSWD) - BULGULAR #3 & #8
// ============================================================================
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
async fn get_storage_devices() -> Result<Vec<StorageDisk>, String> {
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
async fn execute_system_installation(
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
                "{0} ALL=(root) NOPASSWD: /usr/local/bin/ayaz-update-helper --fetch-and-install https\\://github.com/Ankora-Linux/*, \
                 /usr/local/bin/ayaz-update-helper --check-and-apply, \
                 /usr/local/bin/ayaz-pkg-helper apt-update, \
                 /usr/local/bin/ayaz-pkg-helper apt-upgrade, \
                 /usr/local/bin/ayaz-pkg-helper mebcert, \
                 /usr/local/bin/ayaz-pkg-helper mebcert-remove, \
                 /usr/local/bin/ayaz-pkg-helper set-timezone *, \
                 /usr/local/bin/ayaz-pkg-helper set-keyboard *, \
                 /usr/local/bin/ayaz-pkg-helper set-language *, \
                 /usr/local/bin/ayaz-pkg-helper sync-ntp, \
                 /usr/local/bin/ayaz-pkg-helper drop-caches, \
                 /usr/local/bin/ayaz-pkg-helper suspend, \
                 /usr/local/bin/ankora-doctor, /usr/local/bin/ankora-ollama-install, \
                 /sbin/poweroff, /usr/sbin/poweroff, /sbin/reboot, /usr/sbin/reboot, /sbin/shutdown, /usr/sbin/shutdown\n\
                 %sudo ALL=(root) NOPASSWD: /usr/local/bin/ayaz-update-helper --fetch-and-install https\\://github.com/Ankora-Linux/*, \
                 /usr/local/bin/ayaz-update-helper --check-and-apply, \
                 /usr/local/bin/ayaz-pkg-helper apt-update, \
                 /usr/local/bin/ayaz-pkg-helper apt-upgrade, \
                 /usr/local/bin/ayaz-pkg-helper mebcert, \
                 /usr/local/bin/ayaz-pkg-helper mebcert-remove, \
                 /usr/local/bin/ayaz-pkg-helper set-timezone *, \
                 /usr/local/bin/ayaz-pkg-helper set-keyboard *, \
                 /usr/local/bin/ayaz-pkg-helper set-language *, \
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
            if inittab_yazildi {
                let _ = chroot_cmd(&["usermod", "-L", "ankora"]);
            }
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

        // ZRAM Takas Servisi
        let _ = root_write(
            "/target/etc/default/rcS",
            "# Ankora Linux 5.0.0 Hızlı Paralel Açılış\nCONCURRENCY=makefile\nUTC=yes\nVERBOSE=no\nFSCKFIX=no\n",
        );
        let _ = root_write(
            "/target/etc/sysctl.d/99-zram.conf",
            "vm.swappiness = 100\nvm.vfs_cache_pressure = 50\nvm.watermark_boost_factor = 0\nvm.dirty_background_ratio = 5\nvm.dirty_ratio = 10\n",
        );
        let zram_script = r#"#!/bin/sh
### BEGIN INIT INFO
# Provides:          zram-swap
# Required-Start:    $local_fs
# Required-Stop:     $local_fs
# Default-Start:     2 3 4 5
# Default-Stop:      0 1 6
# Short-Description: ZRAM Sıkıştırılmış RAM Takas Alanı
### END INIT INFO

case "$1" in
  start)
    modprobe zram num_devices=1 2>/dev/null || true
    if [ -e /dev/zram0 ]; then
      for alg in zstd lz4 lzo; do
        if grep -q "$alg" /sys/block/zram0/comp_algorithm 2>/dev/null; then
          echo "$alg" > /sys/block/zram0/comp_algorithm 2>/dev/null && break
        fi
      done
      MEM_TOTAL_KB=$(grep MemTotal /proc/meminfo 2>/dev/null | awk '{print $2}')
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
  restart|force-reload)
    "$0" stop
    "$0" start
    ;;
  status)
    swapon -s 2>/dev/null | grep zram || echo "zram aktif değil"
    ;;
  *)
    echo "Kullanım: $0 {start|stop|restart|status}" >&2
    exit 1
    ;;
esac
exit 0
"#;
        let _ = root_write("/target/etc/init.d/zram-swap", zram_script);
        let _ = root_command("chmod", &["0755", "/target/etc/init.d/zram-swap"]);
        let _ = chroot_cmd(&["update-rc.d", "zram-swap", "defaults", "05", "95"]);

        // 11. Canlı oturum paketlerini ÖNCE temizle, sonra GRUB & initramfs kur
        emit_install_progress(
            &app,
            84,
            "[6/6] Canlı kalıntılar temizleniyor ve GRUB önyükleyici (UEFI + BIOS) kuruluyor...",
            "muted",
        );
        let _ = chroot_cmd(&[
            "sh",
            "-c",
            "dpkg --purge live-config live-config-sysvinit live-boot live-boot-initramfs-tools live-tools 2>/dev/null || true; rm -f /etc/rcS.d/S*live-config* /etc/init.d/live-config*",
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

        // Machine ID, SSH ve log temizliği
        let _ = root_command(
            "rm",
            &[
                "-f",
                "/target/etc/machine-id",
                "/target/var/lib/dbus/machine-id",
            ],
        );
        let _ = chroot_cmd(&["dbus-uuidgen", "--ensure=/var/lib/dbus/machine-id"]);
        let _ = root_command(
            "cp",
            &["/target/var/lib/dbus/machine-id", "/target/etc/machine-id"],
        );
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

// ============================================================================
// 8. GÜVENLİ UYGULAMA BAŞLATICI - GÜVENLİK BULGUSU #4
// ============================================================================
fn has_disallowed_shell_metachars(input: &str) -> bool {
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            // Masaüstü .desktop Exec satırlarındaki kaçışlı boşluğa (`\ `) izin verilir
            if chars.peek() == Some(&' ') {
                chars.next();
                continue;
            }
            return true;
        }
        if matches!(
            c,
            ';' | '&' | '|' | '`' | '$' | '>' | '<' | '(' | ')' | '\n' | '\r'
        ) {
            return true;
        }
    }
    false
}

fn strip_env_prefix(parts: &mut Vec<String>) {
    while parts.len() >= 2
        && Path::new(&parts[0])
            .file_name()
            .and_then(|s| s.to_str())
            == Some("env")
    {
        parts.remove(0);
        while !parts.is_empty()
            && parts[0].contains('=')
            && !parts[0].starts_with('/')
            && !parts[0].starts_with('-')
        {
            parts.remove(0);
        }
    }
}

fn is_allowed_pkexec_gui_app(bin: &str) -> bool {
    if bin.is_empty() || bin.contains("..") {
        return false;
    }
    let allowed_dirs = [
        "/usr/bin/",
        "/usr/sbin/",
        "/sbin/",
        "/bin/",
        "/usr/local/bin/",
        "/opt/",
    ];
    if bin.contains('/') && !allowed_dirs.iter().any(|d| bin.starts_with(d)) {
        return false;
    }
    let base = Path::new(bin)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(bin);
    matches!(
        base,
        "gparted"
            | "gpartedbin"
            | "synaptic"
            | "timeshift"
            | "timeshift-gtk"
            | "timeshift-launcher"
            | "gufw"
            | "gufw-pkexec"
            | "bleachbit"
            | "partitionmanager"
            | "baobab"
            | "gnome-disks"
            | "mintstick"
            | "usb-creator-gtk"
            | "lightdm-gtk-greeter-settings"
            | "lxappearance"
            | "system-config-printer"
    )
}

fn split_exec_args(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && !in_single && chars.peek() == Some(&' ') {
            chars.next();
            cur.push(' ');
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = !in_single;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
            continue;
        }
        if ch.is_whitespace() && !in_single && !in_double {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[tauri::command]
async fn launch_application(exec: String) -> Result<String, String> {
    let clean = exec.trim();
    if clean.is_empty() {
        return Err("Uygulama komutu belirtilmedi.".to_string());
    }

    // 1. Kabuk kontrol karakterleri koruması (\ kaçışlı boşluk hariç)
    if has_disallowed_shell_metachars(clean) {
        return Err(
            "Güvenlik Hatası: Uygulama komutunda kabuk kontrol karakterleri tespit edildi."
                .to_string(),
        );
    }

    // 2. Argümanları güvenle ayrıştırma ve .desktop yer tutucularını ayıklama
    let mut parts: Vec<String> = split_exec_args(clean)
        .into_iter()
        .filter(|t| !matches!(t.as_str(), "%f" | "%F" | "%u" | "%U" | "%i" | "%c" | "%k"))
        .collect();
    strip_env_prefix(&mut parts);
    if parts.is_empty() {
        return Err("Çalıştırılacak uygulama tespit edilemedi.".to_string());
    }

    let raw_base = Path::new(parts[0].as_str())
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if (raw_base == "brave-browser" || raw_base == "brave-browser-stable")
        && !parts.iter().any(|p| p == "--start-maximized")
    {
        parts.push("--start-maximized".to_string());
        parts.push("--no-first-run".to_string());
        parts.push("--no-default-browser-check".to_string());
    }

    let bin_name = parts[0].as_str();
    let args = &parts[1..];

    // 3. Dizin geçişi ve kara liste doğrulaması
    if bin_name.contains("..") {
        return Err("Güvenlik Hatası: Dizin geçişine ('..') izin verilmez.".to_string());
    }

    let base_bin = Path::new(bin_name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(bin_name);

    // Onaylı masaüstü yönetim GUI araçlarının pkexec ile başlatılmasına izin verilir
    // (FORBIDDEN_LAUNCH_BINARIES içinde "pkexec" korunur, keyfi pkexec kullanımı engellenir).
    let is_pkexec_gui = base_bin == "pkexec" && {
        let mut idx = 0;
        while idx < args.len() && args[idx] == "--disable-internal-agent" {
            idx += 1;
        }
        if idx < args.len() && is_allowed_pkexec_gui_app(&args[idx]) {
            let target_ok = match fs::canonicalize(&args[idx]) {
                Ok(canonical) => {
                    let cb = canonical.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    !FORBIDDEN_LAUNCH_BINARIES.contains(&cb)
                }
                Err(_) => true,
            };
            target_ok
                && !args[idx + 1..].iter().any(|a| {
                    if a.starts_with('-') || a.contains("://") {
                        return false;
                    }
                    let ab = Path::new(a.as_str())
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(a.as_str());
                    FORBIDDEN_LAUNCH_BINARIES.contains(&ab)
                })
        } else {
            false
        }
    };

    if !is_pkexec_gui && FORBIDDEN_LAUNCH_BINARIES.contains(&base_bin) {
        return Err(format!(
            "Güvenlik İlkesi İhlali: '{}' sistem aracı güvenlik nedeniyle doğrudan başlatılamaz.",
            base_bin
        ));
    }

    // 3b. Argümanlarda geçen ikili adlar da kara listeye tabidir.
    // `xterm -e /bin/sh` gibi zincirlerin önü burada kesilir. URL veya --flag
    // argümanları atlanır.
    for a in args {
        if a.contains("://") || a.starts_with('-') {
            continue;
        }
        let arg_bin = Path::new(a.as_str())
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(a.as_str());
        if FORBIDDEN_LAUNCH_BINARIES.contains(&arg_bin) {
            return Err(format!(
                "Güvenlik İlkesi İhlali: '{}' argüman olarak taşınamaz.",
                arg_bin
            ));
        }
    }

    if bin_name.contains('/') {
        let home_dir = std::env::var("HOME")
            .ok()
            .filter(|h| !h.is_empty() && h.starts_with('/') && !h.contains(".."))
            .unwrap_or_else(|| "/home/ankora".to_string());
        let trimmed_home = home_dir.trim_end_matches('/');
        let user_flatpak_bin = format!("{}/.local/share/flatpak/exports/bin/", trimmed_home);
        let user_local_bin = format!("{}/.local/bin/", trimmed_home);
        let allowed_prefixes = [
            "/usr/bin/",
            "/bin/",
            "/usr/sbin/",
            "/sbin/",
            "/usr/local/bin/",
            "/usr/games/",
            "/opt/",
            "/var/lib/flatpak/exports/bin/",
            user_flatpak_bin.as_str(),
            user_local_bin.as_str(),
        ];
        if !allowed_prefixes
            .iter()
            .any(|prefix| bin_name.starts_with(prefix))
        {
            return Err(
                "Güvenlik Hatası: Uygulama yolu izin verilen sistem dizinlerinde değil."
                    .to_string(),
            );
        }

        // Kanonik hedef kontrolü (symlink bypass önleme)
        if let Ok(canonical) = fs::canonicalize(bin_name) {
            let canon_base = canonical.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if !is_pkexec_gui && FORBIDDEN_LAUNCH_BINARIES.contains(&canon_base) {
                return Err("Güvenlik İlkesi İhlali: Program kısayolu izin verilmeyen bir sistem aracına işaret ediyor.".to_string());
            }
        }
    } else if !bin_name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
    {
        return Err("Güvenlik Hatası: Geçersiz uygulama adı karakterleri.".to_string());
    }

    #[cfg(target_os = "linux")]
    {
        if is_pkexec_gui {
            ensure_polkit_agent_running();
        }
        let dsp = std::env::var("DISPLAY").unwrap_or_else(|_| ":0".to_string());
        const CLI_APPS: &[&str] = &[
            "htop", "btop", "ncdu", "fastfetch", "neofetch", "screenfetch", "inxi",
            "iotop", "iftop", "wavemon", "cpupower", "speedtest-cli", "hexedit",
            "dhex", "mutt", "neomutt", "irssi", "lftp", "chkrootkit", "rkhunter", "powertop",
            "lsscsi", "dmidecode", "ethtool", "hdparm", "nvme", "aptitude", "nmap",
            "vim", "nvim", "nano", "micro", "cmus", "yt-dlp", "lazygit", "rclone",
            "atop", "nmon", "ranger", "mc", "nnn", "tmux", "glances", "lynx",
            "links", "newsboat", "tig", "gdb", "ipython3", "gh", "http",
        ];
        if CLI_APPS.contains(&base_bin) {
            let mut x_args: Vec<String> = vec![
                "-title".to_string(),
                base_bin.to_string(),
                "-e".to_string(),
                bin_name.to_string(),
            ];
            x_args.extend(args.iter().cloned());
            let mut cmd = Command::new("xterm");
            cmd.args(&x_args)
                .env("DISPLAY", dsp)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            spawn_reaped(&mut cmd).map_err(|e| format!("Uygulama başlatılamadı: {}", e))?;
        } else {
            let mut cmd = Command::new(bin_name);
            cmd.args(args)
                .env("DISPLAY", dsp)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            spawn_reaped(&mut cmd).map_err(|e| format!("Uygulama başlatılamadı: {}", e))?;
        }
        lower_ayaz_window();
    }

    Ok(format!("Uygulama çalıştırıldı: {}", clean))
}

// ============================================================================
// 9. DİĞER SİSTEM AYARLARI VE GERÇEK TELEMETRİ - BULGU #4
// ============================================================================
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
async fn get_system_telemetry() -> Result<SystemTelemetry, String> {
    // /proc ve /sys okumaları senkron; telemetri arka plan havuzuna alınır.
    tauri::async_runtime::spawn_blocking(collect_system_telemetry)
        .await
        .map_err(|e| format!("Telemetri okunamadı: {}", e))?
}

fn collect_system_telemetry() -> Result<SystemTelemetry, String> {
    #[cfg(target_os = "linux")]
    {
        static STATIC_SYS_INFO: std::sync::OnceLock<(String, String, String, usize)> =
            std::sync::OnceLock::new();
        let (os_name, kernel, init_system, cpu_cores) = STATIC_SYS_INFO.get_or_init(|| {
            let mut os_name = "Ankora Linux 5.0".to_string();
            if let Ok(os_rel) = fs::read_to_string("/etc/os-release") {
                for line in os_rel.lines() {
                    if line.starts_with("PRETTY_NAME=") {
                        os_name = line
                            .trim_start_matches("PRETTY_NAME=")
                            .trim_matches('"')
                            .to_string();
                        break;
                    }
                }
            }
            let kernel = if let Ok(proc_ver) = fs::read_to_string("/proc/version") {
                proc_ver
                    .split_whitespace()
                    .take(3)
                    .collect::<Vec<_>>()
                    .join(" ")
            } else {
                "Linux 6.1.0-22-amd64".to_string()
            };
            let init_comm = fs::read_to_string("/proc/1/comm")
                .unwrap_or_default()
                .trim()
                .to_string();
            let init_system = if init_comm == "systemd" {
                "systemd".to_string()
            } else {
                "SysVinit (systemd-free)".to_string()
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
            kernel: "Linux 6.1.0-22-amd64 (Dev Core)".to_string(),
            init_system: "SysVinit (systemd-free)".to_string(),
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
async fn set_brightness(level: u32) -> Result<String, String> {
    let clamped = level.clamp(20, 100);
    let ratio = clamped as f32 / 100.0;
    #[cfg(target_os = "linux")]
    {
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
async fn get_volume() -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            // 1. pactl ile PulseAudio / PipeWire kontrolü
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
async fn set_volume(level: u32) -> Result<u32, String> {
    let clamped = level.min(100);
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let arg = format!("{}%", clamped);
            let _ = Command::new("pactl")
                .args(["set-sink-volume", "@DEFAULT_SINK@", &arg])
                .output();
            let _ = Command::new("amixer")
                .args(["sset", "Master", &arg])
                .output();
        }
        Ok(clamped)
    })
    .await
    .map_err(|e| format!("Ses seviyesi ayarlanamadı: {}", e))?
}

#[tauri::command]
async fn optimize_system_memory(drop_caches: Option<bool>) -> Result<MemoryTrimResult, String> {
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
fn check_first_run() -> Result<bool, String> {
    let lock_path = get_ankora_config_dir().join("welcomed.lock");
    let done_exists = welcome_done_flag_path()
        .map(|p| p.exists())
        .unwrap_or(false);
    Ok(!lock_path.exists() && !done_exists)
}

#[tauri::command]
fn set_first_run_completed(dont_show_again: bool) -> Result<(), String> {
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
async fn set_system_keyboard(layout: String) -> Result<String, String> {
    apply_keyboard_layout(layout.trim())
}

#[tauri::command]
async fn set_keyboard_layout(layout: String) -> Result<String, String> {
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
            let _ = root_command("sh", &["-c", "command -v setupcon >/dev/null && setupcon -k --force 2>/dev/null; service console-setup restart 2>/dev/null; true"]);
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
async fn get_region_settings() -> Result<RegionSettings, String> {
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
async fn set_timezone(timezone: String) -> Result<String, String> {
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
    // systemd yok (SysVinit): timedatectl çalışmaz. Klasik yöntem:
    // /etc/localtime sembolik bağı + /etc/timezone + tzdata yeniden yapılandırma.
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
async fn sync_time_ntp() -> Result<String, String> {
    // SysVinit'te systemd-timesyncd yoktur; chrony birincil, ntpdate yedek,
    // donanım saati son çaredir. En az biri başarısız olsa da güncel saat döndürülür.
    if Path::new(SNAP_HELPER).exists() {
        let _ = root_command(SNAP_HELPER, &["sync-ntp"]);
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
async fn sync_clock_ntp() -> Result<String, String> {
    sync_time_ntp().await
}

#[tauri::command]
async fn set_system_language(language: String) -> Result<String, String> {
    let lang = language.trim();
    if !ALLOWED_LANGUAGES.contains(&lang) {
        return Err("Geçersiz veya desteklenmeyen sistem dili.".to_string());
    }
    if Path::new(SNAP_HELPER).exists() {
        if let Ok(out) = root_command(SNAP_HELPER, &["set-language", lang]) {
            if out.status.success() {
                return Ok(format!(
                    "Sistem dili: {} (oturumu yeniden başlatınca uygulanır)",
                    lang
                ));
            }
        }
    }
    let short = lang.split('.').next().unwrap_or(lang);
    let locale_conf = format!(
        "LANG={}\nLANGUAGE={}:{}\nLC_ALL={}\n",
        lang,
        short,
        short.split('_').next().unwrap_or(short),
        lang
    );
    root_write("/etc/default/locale", &locale_conf)
        .map_err(|e| format!("Sistem dili yazılamadı (yönetici yetkisi gerekiyor): {}", e))?;
    let _ = root_command("sh", &["-c", &format!("command -v update-locale >/dev/null && update-locale LANG={} LANGUAGE={} 2>/dev/null; command -v locale-gen >/dev/null && locale-gen {} en_US.UTF-8 2>/dev/null; true", lang, short, lang)]);
    Ok(format!(
        "Sistem dili: {} (oturumu yeniden başlatınca uygulanır)",
        lang
    ))
}

// ============================================================================
// ANKORA GÜNCELLEYİCİ (ANKORA DE UPDATE MANAGER)
// ============================================================================

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct UpdateReleaseInfo {
    pub has_update: bool,
    pub current_version: String,
    pub latest_version: String,
    pub release_name: String,
    pub release_notes: String,
    pub download_url: Option<String>,
    pub published_at: String,
    pub package_size_bytes: u64,
    #[serde(default)]
    pub expected_sha256: Option<String>,
    #[serde(default)]
    pub sha256_url: Option<String>,
    #[serde(default)]
    pub gpg_sig_url: Option<String>,
    #[serde(default)]
    pub source: String,
}

#[derive(Deserialize, Debug)]
struct UpdateManifest {
    version: String,
    #[serde(default)]
    release_name: Option<String>,
    #[serde(default)]
    release_notes: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    download_url: Option<String>,
    #[serde(default)]
    package_size_bytes: Option<u64>,
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    sha256_url: Option<String>,
    #[serde(default)]
    gpg_sig_url: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct UpdateProgressPayload {
    pub percent: u8,
    pub stage: String,
    pub message: String,
}

#[derive(Deserialize, Debug)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Deserialize, Debug)]
struct GitHubRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    published_at: Option<String>,
    assets: Option<Vec<GitHubAsset>>,
}

// (majör, minör, yama, revizyon) dördlüğü; "3.5.0-2" gibi deb tarzı son ekler
// yükseltme karşılaştırmasında yok sayılmıyor (hata: 3.5.0-2 == 3.5.0 algısı).
pub fn parse_semver(v: &str) -> (u32, u32, u32, u32) {
    let clean = v.trim().trim_start_matches('v').trim_start_matches('V');
    // Ön süreçler ("3.5.0-2", "3.4.1-ayaz") → sonraki rakam grubunu revizyon kabul et.
    let core_rev: Vec<&str> = clean.split(|c| c == '-' || c == '+').collect();
    let core = core_rev.first().copied().unwrap_or("");
    let revision = core_rev
        .get(1)
        .and_then(|r| {
            r.split('-')
                .find(|seg| !seg.is_empty() && seg.chars().all(|c| c.is_ascii_digit()))
                .and_then(|seg| seg.parse::<u32>().ok())
        })
        .unwrap_or(0u32);
    let mut parts = core.split('.').filter_map(|s| s.parse::<u32>().ok());
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        revision,
    )
}

pub fn is_newer_version(remote: &str, current: &str) -> bool {
    parse_semver(remote) > parse_semver(current)
}

fn extract_sha256_from_digest(digest: Option<&str>) -> Option<String> {
    let raw = digest?.trim();
    let hex = raw
        .strip_prefix("sha256:")
        .or_else(|| raw.strip_prefix("SHA256:"))
        .unwrap_or(raw)
        .trim();
    if hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(hex.to_lowercase())
    } else {
        None
    }
}

fn is_official_ankora_download_url(url: &str) -> bool {
    let u = url.trim();
    if u.chars().any(char::is_whitespace) || !u.ends_with(".deb") {
        return false;
    }
    u.starts_with("https://github.com/Ankora-Linux/Ankora/releases/download/")
        || u.starts_with("https://github.com/Ankora-Linux/Ayaz/releases/download/")
        || u.starts_with("https://ankora-linux.github.io/updates/")
}

fn is_official_ankora_meta_url(url: &str) -> bool {
    let u = url.trim();
    if u.chars().any(char::is_whitespace) {
        return false;
    }
    u.starts_with("https://github.com/Ankora-Linux/")
        || u.starts_with("https://ankora-linux.github.io/updates/")
}

fn process_manifest_feed(manifest: UpdateManifest, current_ver: &str) -> UpdateReleaseInfo {
    let latest_tag = manifest.version.trim().to_string();
    let has_update = is_newer_version(&latest_tag, current_ver);
    let download_url = manifest
        .download_url
        .filter(|u| is_official_ankora_download_url(u));
    let expected_sha256 = extract_sha256_from_digest(manifest.sha256.as_deref());
    let sha256_url = manifest
        .sha256_url
        .filter(|u| is_official_ankora_meta_url(u));
    let gpg_sig_url = manifest
        .gpg_sig_url
        .filter(|u| is_official_ankora_meta_url(u));

    UpdateReleaseInfo {
        has_update,
        current_version: current_ver.to_string(),
        latest_version: latest_tag.clone(),
        release_name: manifest
            .release_name
            .unwrap_or_else(|| format!("Ankora Linux {}", latest_tag)),
        release_notes: manifest
            .release_notes
            .unwrap_or_else(|| "Sürüm notu bulunamadı.".to_string()),
        download_url,
        published_at: manifest.published_at.unwrap_or_default(),
        package_size_bytes: manifest.package_size_bytes.unwrap_or(0),
        expected_sha256,
        sha256_url,
        gpg_sig_url,
        source: "Ankora Merkezi Panel".to_string(),
    }
}

fn process_github_release(release: GitHubRelease, current_ver: &str) -> UpdateReleaseInfo {
    let latest_tag = release.tag_name.trim();
    let has_update = is_newer_version(latest_tag, current_ver);

    let mut deb_url = None;
    let mut deb_size = 0u64;
    let mut deb_is_ayaz = false;
    let mut deb_digest = None;
    let mut deb_sha256_url = None;
    let mut generic_sha256_url = None;
    let mut gpg_sig_url = None;

    if let Some(assets) = release.assets {
        for asset in assets {
            let lower_name = asset.name.to_lowercase();
            if lower_name.ends_with(".deb") {
                let is_ayaz = lower_name.contains("ayaz-de");
                if deb_url.is_none() || (is_ayaz && !deb_is_ayaz) {
                    deb_digest = extract_sha256_from_digest(asset.digest.as_deref());
                    deb_url = Some(asset.browser_download_url);
                    deb_size = asset.size;
                    deb_is_ayaz = is_ayaz;
                }
            } else if lower_name.ends_with(".deb.sha256")
                || lower_name.ends_with(".deb.sha256sum")
                || (lower_name.contains("ayaz-de")
                    && (lower_name.ends_with(".sha256") || lower_name.ends_with(".sha256sum")))
            {
                deb_sha256_url = Some(asset.browser_download_url);
            } else if lower_name == "sha256sums" || lower_name == "sha256sums.txt" {
                generic_sha256_url = Some(asset.browser_download_url);
            } else if lower_name.ends_with(".deb.asc") || lower_name == "sha256sums.asc" {
                gpg_sig_url = Some(asset.browser_download_url);
            }
        }
    }

    let sha256_url = deb_sha256_url.or(generic_sha256_url);
    let mut expected_sha256 = deb_digest;

    if expected_sha256.is_none() {
        if let Some(ref body) = release.body {
            for line in body.lines() {
                let lower_line = line.to_lowercase();
                if lower_line.contains(".iso") && !lower_line.contains(".deb") {
                    continue;
                }
                for word in line.split_whitespace() {
                    let clean = word.trim_matches(|c: char| !c.is_ascii_alphanumeric());
                    if clean.len() == 64 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
                        expected_sha256 = Some(clean.to_lowercase());
                        break;
                    }
                }
                if expected_sha256.is_some() {
                    break;
                }
            }
        }
    }

    UpdateReleaseInfo {
        has_update,
        current_version: current_ver.to_string(),
        latest_version: latest_tag.to_string(),
        release_name: release.name.unwrap_or_else(|| latest_tag.to_string()),
        release_notes: release
            .body
            .unwrap_or_else(|| "Sürüm notu bulunamadı.".to_string()),
        download_url: deb_url,
        published_at: release.published_at.unwrap_or_default(),
        package_size_bytes: deb_size,
        expected_sha256,
        sha256_url,
        gpg_sig_url,
        source: "GitHub Releases".to_string(),
    }
}

const DEFAULT_UPDATE_MANIFEST_URL: &str = "https://ankora-linux.github.io/updates/manifest.json";

// protocol_4 güncelleme istemcisi: merkezi manifest ve GitHub Releases beslemesi.
// Yalnızca root sahipliğindeki /etc/ankora/update-endpoint okunur ve resmi
// Ankora-Linux adresleriyle sınırlıdır; kullanıcı dizininden geçersiz kılınamaz.
fn protocol_4_endpoint(target_repo: &str) -> String {
    let default_url = format!(
        "https://api.github.com/repos/{}/releases/latest",
        target_repo
    );
    let path = Path::new("/etc/ankora/update-endpoint");
    if let Ok(val) = fs::read_to_string(path) {
        let val = val.trim();
        if (val.starts_with("https://api.github.com/repos/Ankora-Linux/")
            || val.starts_with("https://ankora-linux.github.io/updates/"))
            && !val.chars().any(char::is_whitespace)
        {
            return val.to_string();
        }
    }
    default_url
}

fn manifest_feed_url() -> String {
    let path = Path::new("/etc/ankora/update-endpoint");
    if let Ok(val) = fs::read_to_string(path) {
        let val = val.trim();
        if val.starts_with("https://ankora-linux.github.io/updates/")
            && !val.chars().any(char::is_whitespace)
        {
            return val.to_string();
        }
    }
    DEFAULT_UPDATE_MANIFEST_URL.to_string()
}

// Bu sistem bir Ayaz DE kurulumu mu? Güncelleme paketi yalnız burada
// anlamlıdır: ayaz-de ikilisi + root staging yardımcısı yalnız Ankora
// Linux ISO/kurulumu tarafından yerleştirilir. Diğer dağıtımlarda (Ubuntu,
// Debian vb.) .deb kurulsa bile çalışmayacaktır; baştan reddederiz.
fn is_ayaz_system() -> bool {
    let helper = Path::new("/usr/local/bin/ayaz-update-helper");
    helper.exists() && (Path::new("/usr/bin/ayaz-de").exists() || Path::new("/usr/bin/ayaz").exists())
}

#[tauri::command]
async fn check_de_update(repo_override: Option<String>) -> Result<UpdateReleaseInfo, String> {
    let current_ver = env!("CARGO_PKG_VERSION");
    // Güvenlik: Yalnızca bilinen Ankora-Linux organizasyonu repoları kabul edilir
    let target_repo = match repo_override {
        Some(ref r) => {
            let parts: Vec<&str> = r.split('/').collect();
            if parts.len() == 2
                && parts[0] == "Ankora-Linux"
                && parts[1]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                r.clone()
            } else {
                return Err("Güvenlik İlkesi İhlali: Yalnızca resmi Ankora-Linux deposundan güncelleme alınabilir.".to_string());
            }
        }
        None => "Ankora-Linux/Ankora".to_string(),
    };

    // Ankora Linux sistemi değilse ağ sorgusu yapmadan net yanıt ver: güncelleme
    // motoru yalnız Ankora Linux'ta (AyazDE, KDE Plasma veya Xfce) etkindir.
    if !is_ayaz_system() {
        return Ok(UpdateReleaseInfo {
            has_update: false,
            current_version: current_ver.to_string(),
            latest_version: current_ver.to_string(),
            release_name: "Ankora Güncelleyici".to_string(),
            release_notes:
                "Bu güncelleme yalnızca Ankora Linux kurulu sistemlerde etkindir. \
                 Diğer dağıtımlarda Ankora sistem paketi yayınlanmaz ve kurulamaz."
                    .to_string(),
            download_url: None,
            published_at: String::new(),
            package_size_bytes: 0,
            expected_sha256: None,
            sha256_url: None,
            gpg_sig_url: None,
            source: "Yerel".to_string(),
        });
    }

    let client = reqwest::Client::builder()
        .user_agent(format!("ankora-updater/{}", current_ver))
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .map_err(|e| format!("HTTP istemcisi başlatılamadı: {}", e))?;

    // 1. Öncelikli kaynak: Merkezi imzalı JSON manifest beslemesi (tüm masaüstleri için)
    let manifest_url = manifest_feed_url();
    if let Ok(m_resp) = client.get(&manifest_url).send().await {
        if m_resp.status().is_success() {
            if let Ok(manifest) = m_resp.json::<UpdateManifest>().await {
                if !manifest.version.trim().is_empty() {
                    return Ok(process_manifest_feed(manifest, current_ver));
                }
            }
        }
    }

    // 2. Yedek kaynak: Resmî GitHub Releases API
    let url = protocol_4_endpoint(&target_repo);
    let github_url = if url.starts_with("https://api.github.com/") {
        url
    } else {
        format!("https://api.github.com/repos/{}/releases/latest", target_repo)
    };
    let resp = client.get(&github_url).send().await;

    match resp {
        Ok(response) => {
            if response.status() == reqwest::StatusCode::NOT_FOUND
                && github_url.starts_with("https://api.github.com/")
            {
                if target_repo != "Ankora-Linux/Ankora" {
                    let fallback_url =
                        "https://api.github.com/repos/Ankora-Linux/Ankora/releases/latest";
                    if let Ok(fallback_resp) = client.get(fallback_url).send().await {
                        if fallback_resp.status().is_success() {
                            if let Ok(release) = fallback_resp.json::<GitHubRelease>().await {
                                return Ok(process_github_release(release, current_ver));
                            }
                        }
                    }
                }

                return Ok(UpdateReleaseInfo {
                    has_update: false,
                    current_version: current_ver.to_string(),
                    latest_version: current_ver.to_string(),
                    release_name: "En Son Kararlı Sürüm".to_string(),
                    release_notes: format!(
                        "Ankora Linux v{} şu anda en güncel sürümdür. Henüz yeni bir sürüm yayını bulunamadı.",
                        current_ver
                    ),
                    download_url: None,
                    published_at: String::new(),
                    package_size_bytes: 0,
                    expected_sha256: None,
                    sha256_url: None,
                    gpg_sig_url: None,
                    source: "GitHub Releases".to_string(),
                });
            }

            if !response.status().is_success() {
                return Err(format!(
                    "Güncelleme sunucusu yanıt vermedi (HTTP {}). Lütfen internet bağlantınızı kontrol edin.",
                    response.status()
                ));
            }

            let release = response
                .json::<GitHubRelease>()
                .await
                .map_err(|e| format!("Sürüm verisi çözümlenemedi: {}", e))?;

            Ok(process_github_release(release, current_ver))
        }
        Err(e) => Err(format!(
            "Güncelleme sunucusuna bağlanılamadı: {}. Lütfen internet bağlantınızı kontrol edin.",
            e
        )),
    }
}

#[tauri::command]
async fn download_and_apply_de_update(
    window: tauri::Window,
    download_url: String,
    expected_sha256: Option<String>,
    sha256_url: Option<String>,
    expected_version: Option<String>,
) -> Result<String, String> {
    let url_clean = download_url.trim().to_string();
    if !is_official_ankora_download_url(&url_clean) {
        return Err(
            "Güvenlik İlkesi İhlali: Yalnızca resmî Ankora-Linux (.deb) güncelleme bağlantıları kabul edilir."
                .to_string(),
        );
    }

    if !is_ayaz_system() {
        return Err(
            "Bu güncelleme yalnızca Ankora Linux kurulu sistemlerde uygulanabilir. \
             ayaz-de ikilisi veya güvenlik yardımcısı bu sistemde bulunamadı."
                .to_string(),
        );
    }

    let _ = window.emit(
        "update-progress",
        UpdateProgressPayload {
            percent: 10,
            stage: "connecting".to_string(),
            message: "Resmî sürüm bütünlük özeti (SHA-256 / GPG) doğrulanıyor...".to_string(),
        },
    );

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| format!("HTTP istemcisi hatası: {}", e))?;

    let mut target_sha256 = expected_sha256
        .map(|s| s.trim().to_lowercase())
        .filter(|s| s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit()));

    if target_sha256.is_none() {
        let fallback_sha_url = format!("{}.sha256", url_clean);
        let candidate_url = sha256_url
            .filter(|u| is_official_ankora_meta_url(u))
            .unwrap_or(fallback_sha_url);
        if let Ok(resp) = client.get(&candidate_url).send().await {
            if resp.status().is_success() {
                if let Ok(txt) = resp.text().await {
                    let find_hex = |s: &str| -> Option<String> {
                        for word in s.split_whitespace() {
                            let c = word.trim_matches(|ch: char| !ch.is_ascii_alphanumeric());
                            if c.len() == 64 && c.chars().all(|ch| ch.is_ascii_hexdigit()) {
                                return Some(c.to_lowercase());
                            }
                        }
                        None
                    };
                    let matched_line = txt.lines().find(|l| {
                        let ll = l.to_lowercase();
                        ll.contains(".deb") && !ll.contains(".iso")
                    });
                    target_sha256 = matched_line.and_then(&find_hex).or_else(|| find_hex(&txt));
                }
            }
        }
    }

    let exp = target_sha256.ok_or_else(|| {
        "Güvenlik İlkesi İhlali: Güncelleme paketi için geçerli bir SHA-256 doğrulama özeti bulunamadı. \
         Bütünlüğü doğrulanmamış paketlerin kurulumu engellendi."
            .to_string()
    })?;

    let _ = window.emit(
        "update-progress",
        UpdateProgressPayload {
            percent: 35,
            stage: "downloading".to_string(),
            message: "Yetkili güncelleyici paketi root olarak indiriyor ve GPG/SHA-256 doğruluyor..."
                .to_string(),
        },
    );

    #[cfg(target_os = "linux")]
    {
        let helper_path = Path::new("/usr/local/bin/ayaz-update-helper");
        if !helper_path.exists() {
            return Err(
                "Güvenlik İlkesi İhlali: /usr/local/bin/ayaz-update-helper bulunamadı."
                    .to_string(),
            );
        }

        let mut helper_args_owned: Vec<String> = vec![
            "--fetch-and-install".to_string(),
            url_clean.clone(),
            exp,
        ];
        if let Some(ref ev) = expected_version {
            let ev = ev.trim();
            if !ev.is_empty() {
                helper_args_owned.push(ev.to_string());
            }
        }
        let helper_arg_refs: Vec<&str> = helper_args_owned.iter().map(|s| s.as_str()).collect();
        let install_out = root_command("/usr/local/bin/ayaz-update-helper", &helper_arg_refs);

        let ver_label = expected_version
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("güncel");

        match install_out {
            Ok(o) if o.status.success() => {
                let done_msg = format!(
                    "Paket kuruldu ({}). Yeni sürümün devreye girmesi için oturumu yeniden başlatın.",
                    ver_label
                );
                let _ = window.emit(
                    "update-progress",
                    UpdateProgressPayload {
                        percent: 100,
                        stage: "completed".to_string(),
                        message: done_msg.clone(),
                    },
                );
                Ok(done_msg)
            }
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
                let detail = if err.is_empty() { out } else { err };
                Err(format!(
                    "Kurulum başarısız oldu (Çıkış Kodu: {}){}",
                    o.status.code().unwrap_or(-1),
                    if detail.is_empty() {
                        String::new()
                    } else {
                        format!(": {}", detail)
                    }
                ))
            }
            Err(e) => Err(format!("Kurulum yardımcısı çalıştırılamadı: {}", e)),
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (&client, &url_clean, &exp, &expected_version);
        Err("Ayaz DE paket güncellemesi yalnızca Linux sistemlerde çalıştırılabilir.".to_string())
    }
}

#[tauri::command]
fn restart_desktop_process() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        if let Some(home_dir) = dirs::home_dir() {
            let cache_dir = home_dir.join(".cache");
            let _ = fs::create_dir_all(&cache_dir);
            let _ = fs::write(cache_dir.join("ayaz-restart-requested"), "1");
        }
        let _ = fs::write("/tmp/ayaz-restart-requested", "1");
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(250));
            std::process::exit(0);
        });
    }
    Ok(())
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DirectoryItem {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size_str: String,
    pub ext: String,
    pub is_hidden: bool,
    // Sıralama ölçütleri için: ham boyut ve değiştirme zamanı (Unix sn).
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub mtime: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DirectoryListing {
    pub current_path: String,
    pub items: Vec<DirectoryItem>,
    pub home_dir: String,
}

#[tauri::command]
async fn list_directory(path: Option<String>) -> Result<DirectoryListing, String> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
    let target_path = match path {
        // Boş yol ev dizinidir; dolu ama var olmayan yol sessizce ev dizinine
        // düşürülmezdi — kullanıcı her klasörde aynı dosyaları görüyordu.
        Some(p) if !p.trim().is_empty() => {
            let target = PathBuf::from(p.trim());
            if !target.exists() {
                return Err(format!("Klasör bulunamadı: {}", p.trim()));
            }
            target
        }
        _ => home.clone(),
    };

    let canonical = fs::canonicalize(&target_path).unwrap_or(target_path);
    // GÜVENLİK: Kök gezilebilir, ancak korumalı donanım ve kök hesap listelenemez
    let canon_str = canonical.to_string_lossy().to_string();
    for r in &["/root", "/proc", "/sys", "/dev"] {
        if canon_str == *r || canon_str.starts_with(&format!("{}/", r)) {
            return Err("Güvenlik İlkesi İhlali: Bu sistem dizini listelenemez.".to_string());
        }
    }
    let mut items = Vec::new();

    if let Ok(entries) = fs::read_dir(&canonical) {
        for entry in entries.flatten() {
            let p = entry.path();
            let name = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let is_hidden = name.starts_with('.');
            let is_dir = p.is_dir();
            let ext = p
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            let size_str = if is_dir {
                "-".to_string()
            } else if let Ok(meta) = entry.metadata() {
                let bytes = meta.len();
                if bytes < 1024 {
                    format!("{} B", bytes)
                } else if bytes < 1024 * 1024 {
                    format!("{:.1} KB", bytes as f64 / 1024.0)
                } else {
                    format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
                }
            } else {
                "-".to_string()
            };
            let mut size_bytes = 0u64;
            let mut mtime = 0u64;
            if let Ok(meta) = entry.metadata() {
                size_bytes = meta.len();
                mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
            }

            items.push(DirectoryItem {
                name,
                path: p.to_string_lossy().to_string(),
                is_dir,
                size_str,
                ext,
                is_hidden,
                size_bytes,
                mtime,
            });
        }
    }

    items.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    });

    Ok(DirectoryListing {
        current_path: canonical.to_string_lossy().to_string(),
        items,
        home_dir: home.to_string_lossy().to_string(),
    })
}

fn resolve_nearest_canonical(p: &Path) -> Result<PathBuf, String> {
    let mut cur = Some(p);
    while let Some(anc) = cur {
        if anc.exists() {
            return fs::canonicalize(anc).map_err(|_| "Geçersiz dosya yolu.".to_string());
        }
        cur = anc.parent();
    }
    Ok(p.to_path_buf())
}

fn validate_non_system_path(p: &Path, allow_var_tmp: bool) -> Result<(), String> {
    if p.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return Err("Güvenlik İlkesi İhlali: Yolda üst dizin geçişine ('..') izin verilmez.".to_string());
    }
    let clean = p.to_string_lossy().to_string();
    if clean.contains('\0') {
        return Err("Geçersiz dosya yolu.".to_string());
    }
    let canon = resolve_nearest_canonical(p)?;
    let canon_str = canon.to_string_lossy().to_string();
    let restricted = [
        "/bin", "/sbin", "/usr", "/etc", "/boot", "/dev", "/proc", "/sys", "/lib", "/lib64",
        "/opt", "/srv", "/root",
    ];
    for candidate in [&clean, &canon_str] {
        let low = candidate.to_lowercase();
        if low.ends_with("/.vault_secret")
            || low.ends_with("/vault.enc")
            || low.ends_with("/update-endpoint")
            || low.contains("/.config/autostart")
            || low.contains("/.local/share/applications")
        {
            return Err("Güvenlik İlkesi İhlali: Kritik güvenlik/otostart yapılandırmasına IPC üzerinden erişilemez.".to_string());
        }
        for r in &restricted {
            if candidate == *r || candidate.starts_with(&format!("{}/", r)) {
                return Err(format!("Güvenlik İlkesi İhlali: Sistem dizinine ({}) doğrudan işlem yapılamaz.", r));
            }
        }
        let var_blocked = if allow_var_tmp {
            candidate == "/var" || (candidate.starts_with("/var/") && !candidate.starts_with("/var/tmp/"))
        } else {
            candidate == "/var" || candidate.starts_with("/var/")
        };
        if var_blocked {
            return Err("Güvenlik İlkesi İhlali: /var dizinine doğrudan işlem yapılamaz.".to_string());
        }
    }
    Ok(())
}

#[tauri::command]
async fn create_folder(path: String) -> Result<String, String> {
    let clean = path.trim();
    if clean.is_empty() || clean.contains('\0') {
        return Err("Geçersiz klasör yolu.".to_string());
    }
    let p = Path::new(clean);
    validate_non_system_path(p, false)?;
    fs::create_dir_all(p).map_err(|e| e.to_string())?;
    Ok(format!("Klasör oluşturuldu: {}", clean))
}

#[tauri::command]
async fn write_text_file(path: String, content: String) -> Result<String, String> {
    let clean = path.trim();
    if clean.is_empty() || clean.contains('\0') {
        return Err("Geçersiz dosya yolu.".to_string());
    }
    let p = Path::new(clean);
    validate_non_system_path(p, false)?;
    let fname_low = p
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let ext_low = p
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    const FORBIDDEN_WRITE_EXTS: &[&str] = &[
        "sh", "bash", "zsh", "py", "pl", "rb", "desktop", "service", "appimage", "run", "bin",
    ];
    const FORBIDDEN_DOTFILES: &[&str] = &[
        "update-endpoint",
        ".bashrc",
        ".profile",
        ".bash_profile",
        ".zshrc",
        ".zprofile",
        ".xinitrc",
        ".xsession",
        ".vault_secret",
        "vault.enc",
    ];
    if FORBIDDEN_DOTFILES.contains(&fname_low.as_str())
        || FORBIDDEN_WRITE_EXTS.contains(&ext_low.as_str())
    {
        return Err(
            "Güvenlik İlkesi İhlali: Çalıştırılabilir betik, başlatıcı veya oturum yapılandırma dosyaları WebView üzerinden yazılamaz."
                .to_string(),
        );
    }
    if let Some(parent) = p.parent() {
        if !parent.exists() {
            let _ = fs::create_dir_all(parent);
        }
    }
    // M1: Sembolik bağ üzerine yazma (symlink follow) atağını engelle
    if let Ok(meta) = fs::symlink_metadata(p) {
        if meta.file_type().is_symlink() {
            return Err("Güvenlik Hatası: Sembolik bağlar üzerine doğrudan dosya yazılamaz.".to_string());
        }
    }
    fs::write(p, content.as_bytes()).map_err(|e| e.to_string())?;
    Ok(format!("Dosya kaydedildi: {}", clean))
}

#[tauri::command]
async fn execute_desktop_program(path: String) -> Result<String, String> {
    let clean = path.trim();
    if clean.is_empty() || clean.contains('\0') {
        return Err("Geçersiz dosya yolu.".to_string());
    }
    if let Ok(meta) = fs::symlink_metadata(clean) {
        if meta.file_type().is_symlink() {
            return Err("Güvenlik Hatası: Sembolik bağ üzerinden çalıştırma engellendi.".to_string());
        }
    }
    let real_path = fs::canonicalize(clean)
        .map_err(|_| "Çalıştırılacak dosya bulunamadı.".to_string())?;
    let home = std::env::var("HOME").unwrap_or_else(|_| "/home/ankora".to_string());
    let real_home = fs::canonicalize(&home).unwrap_or_else(|_| PathBuf::from(&home));
    if !real_path.starts_with(&real_home) || !real_path.is_file() {
        return Err("Güvenlik Hatası: Yalnızca kullanıcı klasöründeki dosyalar program olarak çalıştırılabilir.".to_string());
    }
    let lower = real_path.to_string_lossy().to_lowercase();
    if lower.ends_with(".deb") {
        return Ok(format!(
            "DEB paketi tespit edildi: {}. Lütfen Ankora Mağaza üzerinden kurun.",
            real_path.display()
        ));
    }
    if lower.ends_with(".desktop") {
        let content = fs::read_to_string(&real_path).map_err(|e| e.to_string())?;
        let mut exec_cmd = String::new();
        let mut term_flag = false;
        let mut in_entry = false;
        for line in content.lines() {
            let s = line.trim();
            if s.starts_with('[') {
                in_entry = s == "[Desktop Entry]";
            } else if in_entry {
                if s.starts_with("Exec=") && exec_cmd.is_empty() {
                    exec_cmd = s.split_once('=').map(|x| x.1.trim().to_string()).unwrap_or_default();
                } else if s.starts_with("Terminal=") {
                    term_flag = s.split_once('=').map(|x| x.1.trim().eq_ignore_ascii_case("true")).unwrap_or(false);
                }
            }
        }
        if exec_cmd.is_empty() {
            return Err(".desktop dosyasında Exec komutu bulunamadı.".to_string());
        }
        if !term_flag {
            return launch_application(exec_cmd).await;
        }
        #[cfg(target_os = "linux")]
        {
            if has_disallowed_shell_metachars(&exec_cmd) {
                return Err("Güvenlik Hatası: .desktop Exec komutunda kabuk kontrol karakterleri tespit edildi.".to_string());
            }
            let mut parts: Vec<String> = split_exec_args(&exec_cmd)
                .into_iter()
                .filter(|t| !matches!(t.as_str(), "%f" | "%F" | "%u" | "%U" | "%i" | "%c" | "%k"))
                .collect();
            strip_env_prefix(&mut parts);
            if let Some((bin, rest)) = parts.split_first() {
                let base_bin = Path::new(bin.as_str())
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(bin.as_str());
                if bin.contains("..") || FORBIDDEN_LAUNCH_BINARIES.contains(&base_bin) {
                    return Err(format!("Güvenlik İlkesi İhlali: '{}' aracı .desktop üzerinden başlatılamaz.", base_bin));
                }
                let low_exec = exec_cmd.to_lowercase();
                for pat in SENSITIVE_FILE_PATTERNS {
                    if low_exec.contains(&pat.to_lowercase()) {
                        return Err(format!("Güvenlik İlkesi İhlali: Hassas yola erişim engellendi ({}).", pat));
                    }
                }
                let dsp = std::env::var("DISPLAY").unwrap_or_else(|_| ":0".to_string());
                let title = real_path.file_name().and_then(|s| s.to_str()).unwrap_or("Program");
                let mut x_args = vec!["-title".to_string(), title.to_string(), "-e".to_string(), bin.clone()];
                x_args.extend(rest.iter().cloned());
                let mut cmd = Command::new("xterm");
                cmd.args(&x_args).env("DISPLAY", &dsp);
                let _ = spawn_reaped(&mut cmd);
                lower_ayaz_window();
                return Ok(format!("Program çalıştırıldı: {}", title));
            }
        }
    }
    if lower.ends_with(".appimage") {
        let canon_str = real_path.to_string_lossy().to_string();
        if canon_str.contains("/.") || canon_str.starts_with("/tmp") || canon_str.starts_with("/var/tmp") {
            return Err("Güvenlik İlkesi İhlali: Gizli veya geçici dizinlerdeki AppImage dosyaları doğrudan başlatılamaz.".to_string());
        }
        let mut magic = [0u8; 4];
        let is_elf = fs::File::open(&real_path)
            .and_then(|mut f| f.read_exact(&mut magic))
            .map(|_| magic == [0x7f, b'E', b'L', b'F'])
            .unwrap_or(false);
        if !is_elf {
            return Err("Güvenlik Hatası: Geçerli ELF AppImage başlığı doğrulanamadı.".to_string());
        }
        #[cfg(target_os = "linux")]
        {
            let dsp = std::env::var("DISPLAY").unwrap_or_else(|_| ":0".to_string());
            let parent = real_path.parent().unwrap_or(&real_home);
            let mut cmd = Command::new(&real_path);
            cmd.current_dir(parent).env("DISPLAY", &dsp);
            spawn_reaped(&mut cmd).map_err(|e| e.to_string())?;
            lower_ayaz_window();
        }
        return Ok(format!(
            "Program olarak çalıştırıldı: {}",
            real_path.file_name().and_then(|s| s.to_str()).unwrap_or(clean)
        ));
    }
    Err("Güvenlik İlkesi İhlali: Yalnızca .desktop kısayolları veya doğrulanmış ELF .AppImage dosyaları çalıştırılabilir."
        .to_string())
}

#[tauri::command]
async fn open_path(path: String) -> Result<String, String> {
    let clean = path.trim();
    if clean.is_empty() || !Path::new(clean).exists() {
        return Err("Açılacak dosya bulunamadı.".to_string());
    }
    // GÜVENLİK: Kurulabilir/çalıştırılabilir paket dosyaları xdg-open'a
    // verilmez; .deb doğrudan dpkg, .desktop ise çalıştırma anlamına gelir.
    let lower = clean.to_lowercase();
    if lower.ends_with(".deb") || lower.ends_with(".run") || lower.ends_with(".desktop") {
        return Err(
            "Güvenlik Hatası: Çalıştırılabilir/paket dosyaları buradan doğrudan açılamaz."
                .to_string(),
        );
    }
    if lower.ends_with(".appimage") {
        #[cfg(target_os = "linux")]
        {
            let canonical =
                fs::canonicalize(clean).map_err(|_| "Geçersiz dosya yolu.".to_string())?;
            let canon_str = canonical.to_string_lossy().to_string();
            let home_str = dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("/home/ankora"))
                .to_string_lossy()
                .to_string();
            // AppImage yalnız kullanıcı ev dizini veya /tmp altından çalıştırılabilir
            if !canon_str.starts_with(&format!("{}/", home_str)) && !canon_str.starts_with("/tmp/")
            {
                return Err("Güvenlik Hatası: AppImage yalnızca kullanıcı çalışma alanından çalıştırılabilir.".to_string());
            }
            let _ = Command::new("chmod").args(["+x", &canon_str]).output();
            let dsp = std::env::var("DISPLAY").unwrap_or_else(|_| ":0".to_string());
            let mut cmd = Command::new(&canon_str);
            cmd.env("DISPLAY", dsp);
            spawn_reaped(&mut cmd).map_err(|e| e.to_string())?;
            return Ok(format!("AppImage başlatıldı: {}", canon_str));
        }
    }
    #[cfg(target_os = "linux")]
    {
        let dsp = std::env::var("DISPLAY").unwrap_or_else(|_| ":0".to_string());
        let mut cmd = Command::new("xdg-open");
        cmd.arg(clean).env("DISPLAY", dsp);
        spawn_reaped(&mut cmd).map_err(|e| e.to_string())?;
    }
    Ok(format!("Açıldı: {}", clean))
}

#[tauri::command]
async fn open_url(url: String) -> Result<bool, String> {
    let clean = url.trim();
    // Yalnızca http/https: file:, javascript: gibi şemalar xdg-open'a verilmez.
    if !clean.starts_with("http://") && !clean.starts_with("https://") {
        return Err("Yalnızca http/https adresleri açılabilir.".to_string());
    }
    #[cfg(target_os = "linux")]
    {
        let dsp = std::env::var("DISPLAY").unwrap_or_else(|_| ":0".to_string());
        let mut cmd = Command::new("xdg-open");
        cmd.arg(clean).env("DISPLAY", dsp);
        spawn_reaped(&mut cmd).map_err(|e| e.to_string())?;
    }
    Ok(true)
}

#[tauri::command]
async fn delete_file(path: String) -> Result<String, String> {
    let clean = path.trim();
    let p = Path::new(clean);
    if clean.is_empty() || !p.exists() {
        return Err("Silinecek dosya bulunamadı.".to_string());
    }
    // GÜVENLİK (İZİN LİSTESİ - ALLOWLIST):
    // Dosya silme işlemleri yalnızca kullanıcının kendi ev dizini altındaki
    // alt yollar (/home/<user>/*) veya /tmp/, /media/, /mnt/ ile sınırlandırılır.
    // Ev dizini kökü ($HOME) ve sistem dizinleri asla silinemez.
    let canonical = fs::canonicalize(p).map_err(|_| "Silinecek dosya bulunamadı.".to_string())?;
    let canon_str = canonical.to_string_lossy().to_string();
    let home_str = dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("/home/ankora"))
        .to_string_lossy()
        .to_string();

    let allowed_prefixes = [
        format!("{}/", home_str),
        "/tmp/".to_string(),
        "/media/".to_string(),
        "/mnt/".to_string(),
    ];

    let is_allowed = allowed_prefixes
        .iter()
        .any(|prefix| canon_str.starts_with(prefix));
    if !is_allowed || canon_str == "/" || canon_str == "/home" || canon_str == home_str {
        return Err(
            "Güvenlik İlkesi İhlali: Yalnızca kullanıcı çalışma alanındaki dosyalar silinebilir."
                .to_string(),
        );
    }

    // Sembolik bağlantı (symlink) güvenliği: Sembolik bağlantı ise hedef dizini değil,
    // yalnızca sembolik bağlantının kendisini kaldır (hedef dışarıyı gösteriyor olabilir).
    let meta = fs::symlink_metadata(p).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() {
        fs::remove_file(p).map_err(|e| e.to_string())?;
        return Ok(format!("Sembolik bağlantı kaldırıldı: {}", clean));
    }

    if p.is_dir() {
        fs::remove_dir_all(p).map_err(|e| e.to_string())?;
    } else {
        fs::remove_file(p).map_err(|e| e.to_string())?;
    }
    Ok(format!("Silindi: {}", clean))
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
fn system_poweroff() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        // 1) NOPASSWD sudoers izniyle sudo (canlı + kurulu her ortamda ilk yol)
        if !try_sudo_poweroff() {
            // 2) Elogind polkit: oturulan canlı koltuk (active seat) kapatmaya
            //    müsaade eder (lxpolkit ajanı xinitrc'de başlatılır).
            try_loginctl_power("poweroff");
        }
    }
    Ok("Sistem kapatılıyor.".to_string())
}

#[tauri::command]
fn system_reboot() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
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
        // sudo başarısız: elogind polkit yolu, sonra düz çekiçleme.
        if !try_loginctl_power("reboot") {
            let mut cmd = Command::new("shutdown");
            cmd.args(["-r", "now"]);
            let _ = spawn_reaped(&mut cmd);
        }
    }
    Ok("Sistem yeniden başlatılıyor.".to_string())
}

#[tauri::command]
fn system_suspend() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let pm_ok = Command::new("pm-suspend")
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        let sys_ok = if !pm_ok {
            std::fs::write("/sys/power/state", "mem").is_ok()
        } else {
            true
        };
        if !sys_ok {
            let _ = Command::new("loginctl").arg("suspend").status();
        }
    }
    Ok("Sistem askıya alınıyor.".to_string())
}

#[tauri::command]
fn system_logout() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let user = std::env::var("USER").unwrap_or_else(|_| "ankora".to_string());
        let _ = Command::new("pkill").args(["-u", &user, "xinit"]).status();
        let _ = Command::new("pkill").args(["-u", &user, "Xorg"]).status();
        let _ = Command::new("pkill").args(["-f", "ayaz"]).status();
    }
    Ok("Oturum kapatılıyor.".to_string())
}

#[derive(Serialize, Deserialize)]
struct ScreenshotResult {
    success: bool,
    file_path: String,
    file_name: String,
    image_b64: Option<String>,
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
fn take_screenshot(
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
fn open_pictures_folder() -> Result<bool, String> {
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

fn take_screenshot_core(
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

// ============================================================================
// 10. GERÇEK RADYO DENETİMİ (Wi-Fi / Bluetooth) — nmcli varsa o, yoksa rfkill
// ============================================================================
// Komutlar argümansız/sabit argümanlı çalıştırılır; kabuk yorumlaması yoktur.
fn run_capture(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).to_string())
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
async fn get_radio_state() -> RadioState {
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
async fn set_radio_state(kind: String, enabled: bool) -> Result<RadioState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let k = match kind.trim() {
            "wifi" => "wifi",
            "bluetooth" => "bluetooth",
            _ => return Err("Geçersiz radyo türü.".to_string()),
        };
        let onoff = if enabled { "on" } else { "off" };

        if run_capture("nmcli", &["radio", k, onoff]).is_some() {
            return Ok(get_radio_state_blocking());
        }
        let verb = if enabled { "unblock" } else { "block" };
        if run_capture("rfkill", &[verb, k]).is_some() {
            return Ok(get_radio_state_blocking());
        }
        Err("Ağ yöneticisi bulunamadı: sistemde nmcli veya rfkill yok.".to_string())
    })
    .await
    .map_err(|e| format!("Radyo durumu güncellenemedi: {}", e))?
}

fn split_nmcli_terse_fields(line: &str) -> Vec<String> {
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
async fn scan_wifi_networks() -> Result<Vec<WifiNetwork>, String> {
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
    if let Some(con_out) = nmcli_c_output(&["-t", "-e", "yes", "-f", "NAME,TYPE", "connection", "show"]) {
        for line in con_out.lines() {
            let f = split_nmcli_terse_fields(line);
            if f.len() >= 2 && f[1] == "802-11-wireless" && !f[0].is_empty() {
                saved_ssids.insert(f[0].clone());
            }
        }
    }

    let mut networks: Vec<WifiNetwork> = Vec::new();
    let mut index_by_ssid: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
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
async fn wifi_connect(ssid: String, password: Option<String>) -> Result<String, String> {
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
        .map_err(|_| "nmcli bulunamadı: kablosuz bağlantı için NetworkManager gerekli.".to_string())?;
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
async fn get_processes() -> Result<Vec<ProcessInfo>, String> {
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
fn kill_process(pid: i32) -> Result<String, String> {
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

fn get_network_info_blocking() -> NetworkInfo {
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
async fn get_network_info() -> NetworkInfo {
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

// ============================================================================
// 12. X11 YEREL PENCERE YÖNETİMİ (EWMH / WMCTRL ENTEGRASYONU)
// ============================================================================
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeWindowInfo {
    pub id: String,
    pub title: String,
    pub app_name: String,
    pub wm_class: String,
    pub is_active: bool,
}

#[tauri::command]
async fn get_native_windows() -> Result<Vec<NativeWindowInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let out = match Command::new("wmctrl").args(["-l", "-x"]).output() {
                Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_string(),
                _ => return Ok(vec![]),
            };

            let active_num: Option<u64> = Command::new("xprop")
                .args(["-root", "_NET_ACTIVE_WINDOW"])
                .output()
                .ok()
                .and_then(|o| {
                    let s = String::from_utf8_lossy(&o.stdout).to_string();
                    let hex_str = s.split('#').nth(1)?.trim();
                    let clean = hex_str.split(',').next()?.trim().trim_start_matches("0x");
                    u64::from_str_radix(clean, 16).ok()
                })
                .filter(|&v| v > 0)
                .or_else(|| {
                    Command::new("xdotool")
                        .arg("getactivewindow")
                        .output()
                        .ok()
                        .and_then(|o| {
                            let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
                            s.parse::<u64>().ok()
                        })
                });

            let mut windows = Vec::new();
            for line in out.lines() {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() < 4 || parts[1] == "-1" {
                    continue;
                }
                let win_id = parts[0].to_lowercase();
                let wm_class = parts[2];
                // wmctrl -l -x biçimi: <win_id> <desktop> <wm_class> <client_machine> <title...>
                let title = if parts.len() >= 5 {
                    parts[4..].join(" ")
                } else {
                    parts[3..].join(" ")
                };

                let lower_class = wm_class.to_lowercase();
                let lower_title = title.to_lowercase();
                let has_exact_desktop = lower_class
                    .split(|c: char| c == '.' || c.is_whitespace())
                    .any(|part| part == "desktop" || part == "desktop_window");
                if lower_class.contains("ayaz")
                    || lower_class.contains("openbox")
                    || lower_class.contains("trayer")
                    || lower_class.contains("dunst")
                    || lower_class.contains("xfdesktop")
                    || lower_class.contains("nautilus-desktop")
                    || lower_class.contains("nemo-desktop")
                    || lower_class.contains("pcmanfm-desktop")
                    || has_exact_desktop
                    || lower_title.contains("ayaz · ankora")
                    || lower_title.contains("ayaz — ankora")
                    || title == "Desktop"
                {
                    continue;
                }

                let app_name = wm_class.split('.').last().unwrap_or(wm_class).to_string();
                let cur_num = u64::from_str_radix(win_id.trim_start_matches("0x"), 16).ok();
                let is_active = active_num.is_some() && cur_num == active_num;

                windows.push(NativeWindowInfo {
                    id: parts[0].to_string(),
                    title,
                    app_name,
                    wm_class: wm_class.to_string(),
                    is_active,
                });
            }
            Ok(windows)
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(vec![])
        }
    })
    .await
    .map_err(|e| format!("Yerel pencereler okunamadı: {}", e))?
}

#[cfg(target_os = "linux")]
fn is_ayaz_wmctrl_entry(wm_class_lower: &str, title_lower: &str) -> bool {
    wm_class_lower.contains("ankora-desktop")
        || wm_class_lower.contains("ayaz-de")
        || wm_class_lower.contains("org.ankora.ayaz")
        || title_lower.contains("ayaz · ankora")
        || title_lower.contains("ayaz — ankora")
}

#[cfg(target_os = "linux")]
fn find_ayaz_window_id() -> Option<String> {
    let out = Command::new("wmctrl").args(["-l", "-x"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    for line in stdout.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 4 {
            continue;
        }
        let wm_class = parts[2].to_lowercase();
        let title = if parts.len() >= 5 {
            parts[4..].join(" ").to_lowercase()
        } else {
            String::new()
        };
        if is_ayaz_wmctrl_entry(&wm_class, &title) {
            return Some(parts[0].to_string());
        }
    }
    None
}

#[tauri::command]
async fn activate_native_window(id: String) -> Result<(), String> {
    let clean = id.trim().to_string();
    if !is_valid_x11_window_id(&clean) {
        return Err("Geçersiz X11 pencere kimliği.".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            lower_ayaz_window();
            let _ = Command::new("wmctrl")
                .args(["-i", "-r", &clean, "-b", "remove,hidden"])
                .output();
            let _ = Command::new("wmctrl")
                .args(["-i", "-r", &clean, "-b", "remove,shaded"])
                .output();
            let _ = Command::new("wmctrl").args(["-i", "-a", &clean]).output();
            let _ = Command::new("xdotool")
                .args(["windowraise", &clean])
                .output();
            let _ = Command::new("xdotool")
                .args(["windowactivate", &clean])
                .output();
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("Pencere etkinleştirilemedi: {}", e))?
}

#[tauri::command]
async fn close_native_window(id: String) -> Result<(), String> {
    let clean = id.trim().to_string();
    if !is_valid_x11_window_id(&clean) {
        return Err("Geçersiz X11 pencere kimliği.".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let mut cmd = Command::new("wmctrl");
            cmd.args(["-i", "-c", &clean]);
            let _ = spawn_reaped(&mut cmd);
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("Pencere kapatılamadı: {}", e))?
}

#[tauri::command]
async fn minimize_native_window(id: String) -> Result<(), String> {
    let clean = id.trim().to_string();
    if !is_valid_x11_window_id(&clean) {
        return Err("Geçersiz X11 pencere kimliği.".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let mut cmd = Command::new("wmctrl");
            cmd.args(["-i", "-r", &clean, "-b", "add,hidden"]);
            let _ = spawn_reaped(&mut cmd);
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("Pencere küçültülemedi: {}", e))?
}

#[tauri::command]
fn minimize_all_windows() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let mut cmd = Command::new("wmctrl");
        cmd.args(["-k", "on"]);
        let _ = spawn_reaped(&mut cmd);
    }
    Ok(())
}

#[cfg(target_os = "linux")]
static LAST_AYAZ_SCREEN_DIMS: Mutex<Option<(u32, u32)>> = Mutex::new(None);
#[cfg(target_os = "linux")]
static AYAZ_GEOMETRY_PIN_LOCK: Mutex<()> = Mutex::new(());

#[cfg(target_os = "linux")]
fn parse_screen_wxh(token: &str) -> Option<(u32, u32)> {
    let (w_s, h_s) = token.split_once('x')?;
    let w = w_s.trim().parse::<u32>().ok()?;
    let h = h_s.trim().parse::<u32>().ok()?;
    (w >= 640 && h >= 480).then_some((w, h))
}

#[cfg(target_os = "linux")]
fn parse_xrandr_output_mode(line: &str) -> Option<(u32, u32)> {
    for tok in line.split_whitespace() {
        if let Some((res, _)) = tok.split_once('+') {
            if let Some(dims) = parse_screen_wxh(res) {
                return Some(dims);
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn detect_primary_screen_dimensions() -> Option<(u32, u32)> {
    let out = Command::new("xrandr").arg("--current").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    for line in stdout.lines() {
        if line.contains(" connected") && line.contains(" primary") {
            if let Some(dims) = parse_xrandr_output_mode(line) {
                return Some(dims);
            }
        }
    }
    for line in stdout.lines() {
        if line.contains(" connected") && !line.contains(" disconnected") {
            if let Some(dims) = parse_xrandr_output_mode(line) {
                return Some(dims);
            }
        }
    }
    for line in stdout.lines() {
        if (line.starts_with(' ') || line.starts_with('\t')) && line.contains('*') {
            if let Some(dims) = line.split_whitespace().next().and_then(parse_screen_wxh) {
                return Some(dims);
            }
        }
    }
    for line in stdout.lines() {
        if let Some(rest) = line.split("current ").nth(1) {
            if let Some(seg) = rest.split(',').next() {
                let compact: String = seg.chars().filter(|c| !c.is_whitespace()).collect();
                if let Some(dims) = parse_screen_wxh(&compact) {
                    return Some(dims);
                }
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
#[allow(non_camel_case_types)]
mod x11_lock {
    use std::ffi::{c_char, c_int, c_long, c_uchar, c_ulong, c_void};

    #[link(name = "X11")]
    extern "C" {
        fn XOpenDisplay(display_name: *const c_char) -> *mut c_void;
        fn XCloseDisplay(display: *mut c_void) -> c_int;
        fn XInternAtom(
            display: *mut c_void,
            atom_name: *const c_char,
            only_if_exists: c_int,
        ) -> c_ulong;
        fn XChangeProperty(
            display: *mut c_void,
            w: c_ulong,
            property: c_ulong,
            prop_type: c_ulong,
            format: c_int,
            mode: c_int,
            data: *const c_uchar,
            nelements: c_int,
        ) -> c_int;
        fn XGetWindowProperty(
            display: *mut c_void,
            w: c_ulong,
            property: c_ulong,
            long_offset: c_long,
            long_length: c_long,
            delete: c_int,
            req_type: c_ulong,
            actual_type_return: *mut c_ulong,
            actual_format_return: *mut c_int,
            nitems_return: *mut c_ulong,
            bytes_after_return: *mut c_ulong,
            prop_return: *mut *mut c_uchar,
        ) -> c_int;
        fn XFree(data: *mut c_void) -> c_int;
        fn XFlush(display: *mut c_void) -> c_int;
    }

    const PROP_MODE_REPLACE: c_int = 0;
    const XA_WM_NORMAL_HINTS: c_ulong = 40;
    const XA_WM_SIZE_HINTS: c_ulong = 41;
    const MWM_HINTS_FUNCTIONS: c_ulong = 1;
    const MWM_HINTS_DECORATIONS: c_ulong = 2;
    const MWM_FUNC_ALL: c_ulong = 1;
    const MWM_FUNC_CLOSE: c_ulong = 1 << 5;
    const MWM_DECOR_BORDER: c_ulong = 1 << 1;
    const P_MIN_SIZE: c_long = 1 << 4;
    const P_MAX_SIZE: c_long = 1 << 5;
    const P_WIN_GRAVITY: c_long = 1 << 9;
    const NORTH_WEST_GRAVITY: c_long = 1;

    fn parse_xid(win_id_hex: &str) -> Option<c_ulong> {
        let s = win_id_hex.trim();
        let hex = s
            .strip_prefix("0x")
            .or_else(|| s.strip_prefix("0X"))
            .unwrap_or(s);
        c_ulong::from_str_radix(hex, 16).ok().filter(|&v| v != 0)
    }

    unsafe fn read_prop_ulongs(
        dpy: *mut c_void,
        xid: c_ulong,
        prop: c_ulong,
        req_type: c_ulong,
        expected_len: usize,
    ) -> Option<Vec<c_ulong>> {
        let mut actual_type: c_ulong = 0;
        let mut actual_format: c_int = 0;
        let mut nitems: c_ulong = 0;
        let mut bytes_after: c_ulong = 0;
        let mut raw: *mut c_uchar = std::ptr::null_mut();

        let status = XGetWindowProperty(
            dpy,
            xid,
            prop,
            0,
            expected_len as c_long,
            0,
            req_type,
            &mut actual_type,
            &mut actual_format,
            &mut nitems,
            &mut bytes_after,
            &mut raw,
        );
        if status != 0 || raw.is_null() {
            if !raw.is_null() {
                XFree(raw.cast::<c_void>());
            }
            return None;
        }
        let result = if actual_format == 32 && (nitems as usize) >= expected_len {
            let ptr = raw.cast::<c_ulong>();
            let mut out = Vec::with_capacity(nitems as usize);
            for i in 0..(nitems as usize) {
                out.push(std::ptr::read_unaligned(ptr.add(i)));
            }
            Some(out)
        } else {
            None
        };
        XFree(raw.cast::<c_void>());
        result
    }

    /// Ayaz ana penceresine X11 özellik katmanında boyut/taşıma kilidi uygular:
    /// - `_MOTIF_WM_HINTS`: yalnız `CLOSE` işlevi (RESIZE/MOVE/MAXIMIZE kapalı) ve `BORDER`
    ///   (Openbox `client_is_oldfullscreen` devreye girip arka plandaki pencereleri gizlemesin).
    /// - `WM_NORMAL_HINTS`: `min == max == (W, H)` + `NorthWestGravity`, fakat GTK'nın kendi
    ///   `gtk_window_set_resizable(false)` / `800x600` fixed-size kancası ve Tao 5px resize
    ///   oku tetiklenmez.
    pub fn set_ayaz_x11_lock(
        win_id_hex: &str,
        dims: Option<(u32, u32)>,
        lock: bool,
        only_if_unlocked: bool,
    ) {
        let Some(xid) = parse_xid(win_id_hex) else {
            return;
        };
        unsafe {
            let dpy = XOpenDisplay(std::ptr::null());
            if dpy.is_null() {
                return;
            }
            let motif_atom =
                XInternAtom(dpy, b"_MOTIF_WM_HINTS\0".as_ptr().cast::<c_char>(), 0);
            let want_motif: [c_ulong; 5] = if lock {
                [
                    MWM_HINTS_FUNCTIONS | MWM_HINTS_DECORATIONS,
                    MWM_FUNC_CLOSE,
                    MWM_DECOR_BORDER,
                    0,
                    0,
                ]
            } else {
                [
                    MWM_HINTS_FUNCTIONS | MWM_HINTS_DECORATIONS,
                    MWM_FUNC_ALL,
                    MWM_DECOR_BORDER,
                    0,
                    0,
                ]
            };

            let mut want_normal: [c_long; 18] = [0; 18];
            if lock {
                if let Some((w, h)) = dims.filter(|(w, h)| *w > 0 && *h > 0 && *w <= 4096 && *h <= 4096) {
                    want_normal[0] = P_MIN_SIZE | P_MAX_SIZE | P_WIN_GRAVITY;
                    want_normal[5] = w as c_long;
                    want_normal[6] = h as c_long;
                    want_normal[7] = w as c_long;
                    want_normal[8] = h as c_long;
                } else {
                    want_normal[0] = P_WIN_GRAVITY;
                }
            } else {
                want_normal[0] = P_WIN_GRAVITY;
            }
            want_normal[17] = NORTH_WEST_GRAVITY;

            let need_motif = if only_if_unlocked && motif_atom != 0 {
                read_prop_ulongs(dpy, xid, motif_atom, motif_atom, 5)
                    .map(|cur| cur[..5] != want_motif)
                    .unwrap_or(true)
            } else {
                motif_atom != 0
            };

            let need_normal = if only_if_unlocked {
                read_prop_ulongs(dpy, xid, XA_WM_NORMAL_HINTS, XA_WM_SIZE_HINTS, 18)
                    .map(|cur| {
                        cur[0] != want_normal[0] as c_ulong
                            || cur[5] != want_normal[5] as c_ulong
                            || cur[6] != want_normal[6] as c_ulong
                            || cur[7] != want_normal[7] as c_ulong
                            || cur[8] != want_normal[8] as c_ulong
                            || cur[17] != want_normal[17] as c_ulong
                    })
                    .unwrap_or(true)
            } else {
                true
            };

            if need_motif && motif_atom != 0 {
                XChangeProperty(
                    dpy,
                    xid,
                    motif_atom,
                    motif_atom,
                    32,
                    PROP_MODE_REPLACE,
                    want_motif.as_ptr().cast::<c_uchar>(),
                    5,
                );
            }
            if need_normal {
                XChangeProperty(
                    dpy,
                    xid,
                    XA_WM_NORMAL_HINTS,
                    XA_WM_SIZE_HINTS,
                    32,
                    PROP_MODE_REPLACE,
                    want_normal.as_ptr().cast::<c_uchar>(),
                    18,
                );
            }
            if need_motif || need_normal {
                XFlush(dpy);
            }
            XCloseDisplay(dpy);
        }
    }
}

#[cfg(target_os = "linux")]
fn pin_ayaz_window_geometry(dims: Option<(u32, u32)>) {
    let target = dims.or_else(detect_primary_screen_dimensions);
    // NorthWestGravity (1) ile pencere üst-solu her zaman (0, 0) koordinatına oturur.
    let geom_arg = match target {
        Some((w, h)) => format!("1,0,0,{},{}", w, h),
        None => "1,0,0,-1,-1".to_string(),
    };
    if let Some(win_id) = find_ayaz_window_id() {
        x11_lock::set_ayaz_x11_lock(&win_id, target, false, false);
        let _ = Command::new("wmctrl")
            .args([
                "-i",
                "-r",
                &win_id,
                "-b",
                "remove,maximized_vert,maximized_horz,fullscreen",
            ])
            .output();
        let _ = Command::new("wmctrl")
            .args(["-i", "-r", &win_id, "-e", &geom_arg])
            .output();
        let _ = Command::new("wmctrl")
            .args(["-i", "-r", &win_id, "-b", "add,skip_taskbar,skip_pager"])
            .output();
        x11_lock::set_ayaz_x11_lock(&win_id, target, true, false);
    } else {
        let _ = Command::new("wmctrl")
            .args([
                "-r",
                "Ayaz · Ankora",
                "-b",
                "remove,maximized_vert,maximized_horz,fullscreen",
            ])
            .output();
        let _ = Command::new("wmctrl")
            .args(["-r", "Ayaz · Ankora", "-e", &geom_arg])
            .output();
        let _ = Command::new("wmctrl")
            .args(["-r", "Ayaz · Ankora", "-b", "add,skip_taskbar,skip_pager"])
            .output();
    }
}

#[cfg(target_os = "linux")]
fn ensure_ayaz_window_locked(dims: Option<(u32, u32)>) {
    let Ok(_guard) = AYAZ_GEOMETRY_PIN_LOCK.try_lock() else {
        return;
    };
    let target = dims.or_else(detect_primary_screen_dimensions);
    if let Some(win_id) = find_ayaz_window_id() {
        x11_lock::set_ayaz_x11_lock(&win_id, target, true, true);
    }
}

#[cfg(target_os = "linux")]
fn pin_ayaz_window_with_app(app: &tauri::AppHandle) {
    use tauri::Manager;
    let _guard = AYAZ_GEOMETRY_PIN_LOCK.lock().ok();
    let Some(win) = app.get_webview_window("main") else {
        pin_ayaz_window_geometry(None);
        return;
    };
    let dims = detect_primary_screen_dimensions().or_else(|| {
        win.current_monitor()
            .or_else(|_| win.primary_monitor())
            .ok()
            .flatten()
            .map(|m| {
                let s = m.size();
                (s.width, s.height)
            })
            .filter(|(w, h)| *w >= 640 && *h >= 480)
    });

    // DİKKAT: set_resizable(false) / set_min_size / set_max_size GTK3'te
    // 800x600 fixed-size geri düşüşü yapar; set_position(0,0) ise her
    // çağrıldığında Openbox ConfigureRequest (0,0)->(0,36) itmesi ve 60ms
    // sonra wmctrl ile geri çekilme sıçraması üretir. Boyutu yalnız
    // gerektiğinde güncelleyip kilidi doğrudan X11 özelliklerine yazarız.
    if let Some((w, h)) = dims {
        let cur_size = win.inner_size().ok().map(|s| (s.width, s.height));
        let size_differs = cur_size
            .map(|(cw, ch)| cw.abs_diff(w) > 2 || ch.abs_diff(h) > 2)
            .unwrap_or(true);
        if size_differs {
            if let Some(win_id) = find_ayaz_window_id() {
                x11_lock::set_ayaz_x11_lock(&win_id, Some((w, h)), false, false);
            }
            let phys_size = tauri::PhysicalSize::new(w, h);
            let _ = win.set_size(tauri::Size::Physical(phys_size));
            std::thread::sleep(Duration::from_millis(45));
        }
        pin_ayaz_window_geometry(Some((w, h)));

        if let Ok(mut last) = LAST_AYAZ_SCREEN_DIMS.lock() {
            *last = Some((w, h));
        }
    } else {
        pin_ayaz_window_geometry(None);
    }
}

#[cfg(target_os = "linux")]
fn ayaz_window_needs_repin(win: &tauri::WebviewWindow, check_xrandr: bool) -> bool {
    let mon_dims = win
        .current_monitor()
        .or_else(|_| win.primary_monitor())
        .ok()
        .flatten()
        .map(|m| {
            let s = m.size();
            (s.width, s.height)
        })
        .filter(|(w, h)| *w >= 640 && *h >= 480);

    let xrandr_dims = if check_xrandr {
        detect_primary_screen_dimensions()
    } else {
        None
    };

    let last_dims = LAST_AYAZ_SCREEN_DIMS.lock().ok().and_then(|g| *g);
    let cur_size = win.inner_size().ok().map(|s| (s.width, s.height));
    let cur_pos = win.outer_position().ok().map(|p| (p.x, p.y));

    let target = xrandr_dims.or(mon_dims).or(last_dims);
    let size_mismatch = match (target, cur_size) {
        (Some((tw, th)), Some((cw, ch))) => tw.abs_diff(cw) > 2 || th.abs_diff(ch) > 2,
        _ => false,
    };
    let screen_changed = match (xrandr_dims.or(mon_dims), last_dims) {
        (Some(cur), Some(last)) => cur != last,
        (Some(_), None) => true,
        _ => false,
    };
    let pos_drifted = match cur_pos {
        Some((x, y)) => x.unsigned_abs() > 2 || y.unsigned_abs() > 2,
        None => false,
    };

    screen_changed || size_mismatch || pos_drifted
}

#[cfg(target_os = "linux")]
fn spawn_ayaz_geometry_guardian(app: tauri::AppHandle) {
    use tauri::Manager;
    std::thread::spawn(move || {
        for (idx, delay_ms) in [80u64, 300, 800, 1800].into_iter().enumerate() {
            std::thread::sleep(Duration::from_millis(delay_ms));
            if idx == 0 {
                pin_ayaz_window_with_app(&app);
            } else if let Some(win) = app.get_webview_window("main") {
                if ayaz_window_needs_repin(&win, true) {
                    pin_ayaz_window_with_app(&app);
                } else {
                    let dims = win
                        .inner_size()
                        .ok()
                        .map(|s| (s.width, s.height))
                        .filter(|(w, h)| *w >= 640 && *h >= 480);
                    ensure_ayaz_window_locked(dims);
                }
            }
        }
        loop {
            std::thread::sleep(Duration::from_millis(4000));
            let Some(win) = app.get_webview_window("main") else {
                break;
            };
            if win.is_minimized().unwrap_or(false) {
                continue;
            }
            if ayaz_window_needs_repin(&win, true) {
                pin_ayaz_window_with_app(&app);
            } else {
                let dims = win
                    .inner_size()
                    .ok()
                    .map(|s| (s.width, s.height))
                    .filter(|(w, h)| *w >= 640 && *h >= 480);
                ensure_ayaz_window_locked(dims);
            }
        }
    });
}

#[cfg(target_os = "linux")]
fn raise_ayaz_window() {
    // Openbox _NET_WM_STATE_ABOVE uygularken BELOW bayrağını tek atomik geçişte
    // kendisi kaldırır; öncesinde remove,below çalıştırmak pencereyi geçici olarak
    // NORMAL katmanının en altına düşürüp sıçrama yaratıyordu.
    if let Some(win_id) = find_ayaz_window_id() {
        let _ = Command::new("wmctrl")
            .args(["-i", "-r", &win_id, "-b", "add,above"])
            .output();
        let _ = Command::new("wmctrl").args(["-i", "-a", &win_id]).output();
    } else {
        let _ = Command::new("wmctrl")
            .args(["-r", "Ayaz · Ankora", "-b", "add,above"])
            .output();
        let _ = Command::new("wmctrl").args(["-a", "Ayaz · Ankora"]).output();
    }
}

#[cfg(target_os = "linux")]
fn lower_ayaz_window() {
    if let Some(win_id) = find_ayaz_window_id() {
        let _ = Command::new("wmctrl")
            .args(["-i", "-r", &win_id, "-b", "add,below"])
            .output();
    } else {
        let _ = Command::new("wmctrl")
            .args(["-r", "Ayaz · Ankora", "-b", "add,below"])
            .output();
    }
}

static STANDALONE_APP_ID: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
static STANDALONE_IS_BUBBLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

struct StandaloneAppSpec {
    win_id: &'static str,
    slug: &'static str,
    title: &'static str,
    width: u32,
    height: u32,
    is_bubble: bool,
}

fn standalone_app_spec(raw: &str) -> Option<StandaloneAppSpec> {
    let clean = raw.trim().trim_start_matches("win-").to_ascii_lowercase();
    match clean.as_str() {
        "store" => Some(StandaloneAppSpec {
            win_id: "win-store",
            slug: "store",
            title: "Ankora Yazılım Merkezi",
            width: 960,
            height: 640,
            is_bubble: false,
        }),
        "webapp-store" | "webapp" => Some(StandaloneAppSpec {
            win_id: "win-webapp-store",
            slug: "webapp-store",
            title: "Ankora Web Mağazası",
            width: 860,
            height: 620,
            is_bubble: false,
        }),
        "gaming-hub" | "gaming" => Some(StandaloneAppSpec {
            win_id: "win-gaming-hub",
            slug: "gaming-hub",
            title: "Oyun & Windows Uyumluluk Merkezi",
            width: 860,
            height: 620,
            is_bubble: false,
        }),
        "phone-connect" | "phone" => Some(StandaloneAppSpec {
            win_id: "win-phone-connect",
            slug: "phone-connect",
            title: "Telefon Bağlantısı (KDE Connect)",
            width: 760,
            height: 560,
            is_bubble: false,
        }),
        "installer" => Some(StandaloneAppSpec {
            win_id: "win-installer",
            slug: "installer",
            title: "Ankora Linux Kurulum Aracı",
            width: 820,
            height: 580,
            is_bubble: false,
        }),
        "updater" => Some(StandaloneAppSpec {
            win_id: "win-updater",
            slug: "updater",
            title: "Ankora Güncelleyici",
            width: 720,
            height: 560,
            is_bubble: false,
        }),
        "welcome" | "oobe" => Some(StandaloneAppSpec {
            win_id: "win-welcome",
            slug: "welcome",
            title: "Ankora Karşılayıcı",
            width: 780,
            height: 560,
            is_bubble: false,
        }),
        "flasher" => Some(StandaloneAppSpec {
            win_id: "win-flasher",
            slug: "flasher",
            title: "Ankora USB Yazdırıcı",
            width: 680,
            height: 560,
            is_bubble: false,
        }),
        "settings" => Some(StandaloneAppSpec {
            win_id: "win-settings",
            slug: "settings",
            title: "Ankora Ayarlar",
            width: 920,
            height: 620,
            is_bubble: false,
        }),
        "files" => Some(StandaloneAppSpec {
            win_id: "win-files",
            slug: "files",
            title: "Ankora Dosyalar",
            width: 900,
            height: 600,
            is_bubble: false,
        }),
        "terminal" => Some(StandaloneAppSpec {
            win_id: "win-terminal",
            slug: "terminal",
            title: "Ankora Terminal",
            width: 820,
            height: 520,
            is_bubble: false,
        }),
        "ai" => Some(StandaloneAppSpec {
            win_id: "win-ai",
            slug: "ai",
            title: "Ankora AI Asistan",
            width: 940,
            height: 660,
            is_bubble: false,
        }),
        "ai-bubble" | "bubble" => Some(StandaloneAppSpec {
            win_id: "win-ai",
            slug: "ai-bubble",
            title: "Ankora AI",
            width: 440,
            height: 620,
            is_bubble: true,
        }),
        "browser" => Some(StandaloneAppSpec {
            win_id: "win-browser",
            slug: "browser",
            title: "Ankora Tarayıcı",
            width: 980,
            height: 680,
            is_bubble: false,
        }),
        "calc" => Some(StandaloneAppSpec {
            win_id: "win-calc",
            slug: "calc",
            title: "Hesap Makinesi",
            width: 420,
            height: 580,
            is_bubble: false,
        }),
        "notepad" => Some(StandaloneAppSpec {
            win_id: "win-notepad",
            slug: "notepad",
            title: "Not Defteri",
            width: 760,
            height: 560,
            is_bubble: false,
        }),
        "taskmgr" => Some(StandaloneAppSpec {
            win_id: "win-taskmgr",
            slug: "taskmgr",
            title: "Görev Yöneticisi",
            width: 820,
            height: 580,
            is_bubble: false,
        }),
        "office" => Some(StandaloneAppSpec {
            win_id: "win-office",
            slug: "office",
            title: "Ankora Ofis",
            width: 900,
            height: 640,
            is_bubble: false,
        }),
        "screenshot" => Some(StandaloneAppSpec {
            win_id: "win-screenshot",
            slug: "screenshot",
            title: "Ekran Görüntüsü Aracı",
            width: 640,
            height: 480,
            is_bubble: false,
        }),
        _ => None,
    }
}

fn init_standalone_app_from_args() -> Option<&'static str> {
    let val = STANDALONE_APP_ID.get_or_init(|| {
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            let candidate = if let Some(app_name) = arg.strip_prefix("--app=") {
                Some(app_name.to_string())
            } else if arg == "--app" {
                args.next()
            } else {
                None
            };
            if let Some(app_name) = candidate {
                if let Some(spec) = standalone_app_spec(&app_name) {
                    let _ = STANDALONE_IS_BUBBLE.set(spec.is_bubble);
                    return Some(spec.win_id.to_string());
                }
            }
        }
        let _ = STANDALONE_IS_BUBBLE.set(false);
        None
    });
    val.as_deref()
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DesktopEnvInfo {
    pub id: String,
    pub label: String,
    pub raw: String,
    pub is_standalone: bool,
    pub has_calamares: bool,
    pub is_live: bool,
}

#[tauri::command]
fn get_desktop_environment() -> DesktopEnvInfo {
    let raw_xdg = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let raw_sess = std::env::var("DESKTOP_SESSION").unwrap_or_default();
    let combined = format!("{} {}", raw_xdg, raw_sess).to_lowercase();
    let is_standalone = STANDALONE_APP_ID
        .get()
        .and_then(|v| v.as_ref())
        .is_some();

    let (id, label) = if combined.contains("kde") || combined.contains("plasma") {
        ("kde", "KDE Plasma")
    } else if combined.contains("xfce") {
        ("xfce", "Xfce")
    } else if combined.contains("ayaz") || !is_standalone {
        ("ayaz", "Ayaz DE")
    } else if !raw_xdg.trim().is_empty() {
        ("other", "Linux Masaüstü")
    } else {
        ("ayaz", "Ayaz DE")
    };

    let has_calamares = Path::new("/usr/bin/calamares").is_file()
        || Path::new("/usr/sbin/calamares").is_file();
    let is_live = Path::new("/run/live/medium").exists()
        || Path::new("/lib/live/mount/medium").exists()
        || Path::new("/cdrom/live/filesystem.squashfs").exists();

    DesktopEnvInfo {
        id: id.to_string(),
        label: label.to_string(),
        raw: if !raw_xdg.trim().is_empty() {
            raw_xdg
        } else {
            raw_sess
        },
        is_standalone,
        has_calamares,
        is_live,
    }
}

#[tauri::command]
fn launch_calamares_installer() -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    {
        let calamares_bin = if Path::new("/usr/bin/calamares").is_file() {
            "/usr/bin/calamares"
        } else if Path::new("/usr/sbin/calamares").is_file() {
            "/usr/sbin/calamares"
        } else {
            return Ok(false);
        };
        let mut cmd = if Path::new("/usr/bin/pkexec").is_file() {
            let mut c = Command::new("/usr/bin/pkexec");
            if let Ok(dsp) = std::env::var("DISPLAY") {
                c.arg("env").arg(format!("DISPLAY={}", dsp));
                if let Ok(xauth) = std::env::var("XAUTHORITY") {
                    c.arg(format!("XAUTHORITY={}", xauth));
                }
            }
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

#[tauri::command]
fn get_standalone_app() -> Option<String> {
    STANDALONE_APP_ID.get().and_then(|v| v.clone())
}

#[tauri::command]
fn is_standalone_bubble() -> bool {
    STANDALONE_IS_BUBBLE.get().copied().unwrap_or(false)
}

#[tauri::command]
fn launch_standalone_app(app: String) -> Result<bool, String> {
    let spec = standalone_app_spec(&app)
        .ok_or_else(|| format!("Desteklenmeyen Ayaz uygulama kimliği: {}", app))?;
    #[cfg(target_os = "linux")]
    {
        let bin = std::env::current_exe()
            .ok()
            .filter(|p| p.is_file())
            .unwrap_or_else(|| PathBuf::from("/usr/bin/ayaz-de"));
        let mut cmd = Command::new(&bin);
        cmd.arg(format!("--app={}", spec.slug))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Ok(dsp) = std::env::var("DISPLAY") {
            cmd.env("DISPLAY", dsp);
        }
        spawn_reaped(&mut cmd).map_err(|e| format!("Uygulama başlatılamadı: {}", e))?;
    }
    #[cfg(not(target_os = "linux"))]
    let _ = spec;
    Ok(true)
}

#[tauri::command]
fn exit_standalone_app(app: tauri::AppHandle) {
    if STANDALONE_APP_ID.get().and_then(|v| v.as_ref()).is_some() {
        app.exit(0);
    }
}

#[tauri::command]
async fn set_desktop_layer(above: bool) -> Result<bool, String> {
    if STANDALONE_APP_ID.get().and_then(|v| v.as_ref()).is_some() {
        return Ok(true);
    }
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            if above || is_session_locked_internal() {
                raise_ayaz_window();
            } else {
                lower_ayaz_window();
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = above;
        Ok(true)
    })
    .await
    .map_err(|e| format!("Masaüstü katmanı ayarlanamadı: {}", e))?
}

#[tauri::command]
async fn set_openbox_margins(top: u32, bottom: u32) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let clamped_top = top.min(120);
        let clamped_bottom = bottom.min(140);
        #[cfg(target_os = "linux")]
        {
            if let Ok(home) = std::env::var("HOME") {
                let ob_dir = PathBuf::from(&home).join(".config").join("openbox");
                let rc_path = ob_dir.join("rc.xml");
                if !rc_path.is_file() && Path::new("/etc/xdg/openbox/rc.xml").is_file() {
                    let _ = fs::create_dir_all(&ob_dir);
                    let _ = fs::copy("/etc/xdg/openbox/rc.xml", &rc_path);
                }
                if let Ok(mut content) = fs::read_to_string(&rc_path) {
                    if let Some(m_start) = content.find("<margins>") {
                        if let Some(m_end_rel) = content[m_start..].find("</margins>") {
                            let m_end = m_start + m_end_rel + "</margins>".len();
                            let block = format!(
                                "<margins>\n    <top>{}</top>\n    <bottom>{}</bottom>\n    <left>0</left>\n    <right>0</right>\n  </margins>",
                                clamped_top, clamped_bottom
                            );
                            content.replace_range(m_start..m_end, &block);
                            let _ = fs::write(&rc_path, content);
                            let _ = Command::new("openbox").arg("--reconfigure").output();
                        }
                    }
                }
            }
            if clamped_top > 0 {
                let ayaz_wid = find_ayaz_window_id().map(|s| s.to_lowercase());
                if let Ok(out) = Command::new("wmctrl").args(["-lGx"]).output() {
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    for line in stdout.lines() {
                        let cols: Vec<&str> = line.split_whitespace().collect();
                        if cols.len() >= 9 {
                            let wid = cols[0];
                            let wm_class = cols[6].to_lowercase();
                            let title = cols[8..].join(" ").to_lowercase();
                            if ayaz_wid
                                .as_ref()
                                .is_some_and(|aw| wid.eq_ignore_ascii_case(aw))
                                || is_ayaz_wmctrl_entry(&wm_class, &title)
                            {
                                continue;
                            }
                            if let Ok(y) = cols[3].parse::<i32>() {
                                if y < clamped_top as i32 && is_valid_x11_window_id(wid) {
                                    let geom = format!("0,-1,{},-1,-1", clamped_top);
                                    let _ = Command::new("wmctrl")
                                        .args(["-i", "-r", wid, "-e", &geom])
                                        .output();
                                }
                            }
                        }
                    }
                }
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = (clamped_top, clamped_bottom);
        Ok(true)
    })
    .await
    .map_err(|e| format!("Openbox kenar boşluğu ayarlanamadı: {}", e))?
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DisplayModeEntry {
    pub mode: String,
    pub rates: Vec<String>,
    pub current: bool,
    pub preferred: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DisplayModesInfo {
    pub output: Option<String>,
    pub current_mode: Option<String>,
    pub current_rate: Option<String>,
    pub preferred_mode: Option<String>,
    pub modes: Vec<DisplayModeEntry>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DisplayApplyResponse {
    pub success: bool,
    pub revert_after: u32,
    pub message: String,
}

#[tauri::command]
fn get_display_modes() -> Result<DisplayModesInfo, String> {
    #[cfg(target_os = "linux")]
    {
        let out = match Command::new("xrandr").arg("--query").output() {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_string(),
            _ => {
                return Ok(DisplayModesInfo {
                    output: None,
                    current_mode: None,
                    current_rate: None,
                    preferred_mode: None,
                    modes: vec![],
                });
            }
        };

        let mut output_name: Option<String> = None;
        let mut current_mode: Option<String> = None;
        let mut current_rate: Option<String> = None;
        let mut preferred_mode: Option<String> = None;
        let mut modes = Vec::new();

        for line in out.lines() {
            if output_name.is_none() {
                if line.contains(" connected") {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if let Some(name) = parts.first() {
                        output_name = Some(name.to_string());
                    }
                    for part in &parts {
                        if part.contains('x') && part.contains('+') {
                            if let Some(res) = part.split('+').next() {
                                current_mode = Some(res.to_string());
                            }
                        }
                    }
                }
                continue;
            }

            if line.starts_with("   ") || line.starts_with('\t') {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if let Some(m_name) = parts.first() {
                    if m_name.contains('x') {
                        let mut rates = Vec::new();
                        let mut is_preferred = false;
                        for tok in &parts[1..] {
                            if tok.contains('+') {
                                is_preferred = true;
                            }
                            let clean_rate = tok.replace('*', "").replace('+', "");
                            if !clean_rate.is_empty() {
                                rates.push(clean_rate.clone());
                                if tok.contains('*') {
                                    current_rate = Some(clean_rate);
                                }
                            }
                        }
                        let is_current = current_mode.as_deref() == Some(*m_name);
                        if is_preferred && preferred_mode.is_none() {
                            preferred_mode = Some(m_name.to_string());
                        }
                        modes.push(DisplayModeEntry {
                            mode: m_name.to_string(),
                            rates,
                            current: is_current,
                            preferred: is_preferred,
                        });
                    }
                }
            } else if !line.is_empty() && !line.starts_with(' ') {
                break;
            }
        }

        Ok(DisplayModesInfo {
            output: output_name,
            current_mode,
            current_rate,
            preferred_mode,
            modes,
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(DisplayModesInfo {
            output: None,
            current_mode: None,
            current_rate: None,
            preferred_mode: None,
            modes: vec![],
        })
    }
}

#[tauri::command]
fn set_display_mode(
    app: tauri::AppHandle,
    mode: String,
    rate: String,
    output: String,
) -> Result<DisplayApplyResponse, String> {
    #[cfg(target_os = "linux")]
    {
        let out_name = if !output.trim().is_empty() {
            output.trim().to_string()
        } else {
            let mut detected = String::new();
            if let Ok(o) = Command::new("xrandr").arg("--query").output() {
                let s = String::from_utf8_lossy(&o.stdout);
                for l in s.lines() {
                    if l.contains(" connected") {
                        if let Some(n) = l.split_whitespace().next() {
                            detected = n.to_string();
                            break;
                        }
                    }
                }
            }
            detected
        };

        if mode == "preferred" || mode == "auto" {
            let _ = Command::new("xrandr")
                .args(["--output", &out_name, "--auto"])
                .output();
        } else if !rate.trim().is_empty() {
            let _ = Command::new("xrandr")
                .args([
                    "--output",
                    &out_name,
                    "--mode",
                    mode.trim(),
                    "--rate",
                    rate.trim(),
                ])
                .output();
        } else {
            let _ = Command::new("xrandr")
                .args(["--output", &out_name, "--mode", mode.trim()])
                .output();
        }

        {
            let h = app.clone();
            std::thread::spawn(move || pin_ayaz_window_with_app(&h));
        }

        Ok(DisplayApplyResponse {
            success: true,
            revert_after: 15,
            message: format!("Ekran çözünürlüğü ayarlandı: {}", mode),
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (&app, &rate, &output);
        Ok(DisplayApplyResponse {
            success: true,
            revert_after: 0,
            message: "Simülasyon modu".into(),
        })
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MonitorOutputInfo {
    pub name: String,
    pub connected: bool,
    pub is_primary: bool,
    pub current_mode: Option<String>,
    pub current_rate: Option<String>,
    pub position: Option<String>,
    pub modes: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MultiDisplayStatus {
    pub primary_output: Option<String>,
    pub monitors: Vec<MonitorOutputInfo>,
    pub connected_count: usize,
}

#[tauri::command]
fn get_all_monitors() -> Result<MultiDisplayStatus, String> {
    #[cfg(target_os = "linux")]
    {
        let out = match Command::new("xrandr").arg("--query").output() {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_string(),
            _ => {
                return Ok(MultiDisplayStatus {
                    primary_output: None,
                    monitors: vec![],
                    connected_count: 0,
                });
            }
        };

        let mut monitors = Vec::new();
        let mut current_mon: Option<MonitorOutputInfo> = None;
        let mut primary_name: Option<String> = None;

        for line in out.lines() {
            if line.contains(" connected") || line.contains(" disconnected") {
                if let Some(mon) = current_mon.take() {
                    monitors.push(mon);
                }

                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.is_empty() {
                    continue;
                }
                let name = parts[0].to_string();
                let is_connected = line.contains(" connected") && !line.contains(" disconnected");
                let is_primary = line.contains(" primary");
                if is_primary {
                    primary_name = Some(name.clone());
                }

                let mut current_mode = None;
                let mut position = None;

                for tok in &parts {
                    if tok.contains('x') && tok.contains('+') {
                        let mut sub = tok.split('+');
                        if let Some(res) = sub.next() {
                            current_mode = Some(res.to_string());
                        }
                        let pos = sub.collect::<Vec<&str>>().join("+");
                        if !pos.is_empty() {
                            position = Some(pos);
                        }
                    }
                }

                current_mon = Some(MonitorOutputInfo {
                    name,
                    connected: is_connected,
                    is_primary,
                    current_mode,
                    current_rate: None,
                    position,
                    modes: Vec::new(),
                });
            } else if (line.starts_with("   ") || line.starts_with('\t')) && current_mon.is_some() {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if let Some(m_name) = parts.first() {
                    if m_name.contains('x') {
                        if let Some(ref mut mon) = current_mon {
                            if !mon.modes.contains(&m_name.to_string()) {
                                mon.modes.push(m_name.to_string());
                            }
                            for tok in &parts[1..] {
                                if tok.contains('*') {
                                    let clean = tok.replace('*', "").replace('+', "");
                                    mon.current_rate = Some(clean);
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some(mon) = current_mon {
            monitors.push(mon);
        }

        let connected_count = monitors.iter().filter(|m| m.connected).count();
        if primary_name.is_none() {
            primary_name = monitors
                .iter()
                .find(|m| m.connected)
                .map(|m| m.name.clone());
        }

        Ok(MultiDisplayStatus {
            primary_output: primary_name,
            monitors,
            connected_count,
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(MultiDisplayStatus {
            primary_output: Some("VGA-0".into()),
            monitors: vec![MonitorOutputInfo {
                name: "VGA-0".into(),
                connected: true,
                is_primary: true,
                current_mode: Some("1366x768".into()),
                current_rate: Some("60.0".into()),
                position: Some("0+0".into()),
                modes: vec!["1366x768".into(), "1024x768".into()],
            }],
            connected_count: 1,
        })
    }
}

#[tauri::command]
fn set_multi_monitor_layout(
    app: tauri::AppHandle,
    layout: String,
    primary: Option<String>,
    secondary: Option<String>,
) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let pri = primary.unwrap_or_else(|| {
            if let Ok(info) = get_all_monitors() {
                info.primary_output.unwrap_or_else(|| "eDP-1".to_string())
            } else {
                "eDP-1".to_string()
            }
        });

        let sec = secondary.unwrap_or_else(|| {
            if let Ok(info) = get_all_monitors() {
                info.monitors
                    .iter()
                    .find(|m| m.connected && m.name != pri)
                    .map(|m| m.name.clone())
                    .unwrap_or_else(|| "HDMI-1".to_string())
            } else {
                "HDMI-1".to_string()
            }
        });

        let msg = match layout.as_str() {
            "extend-right" => {
                let _ = Command::new("xrandr")
                    .args([
                        "--output",
                        &pri,
                        "--auto",
                        "--primary",
                        "--output",
                        &sec,
                        "--auto",
                        "--right-of",
                        &pri,
                    ])
                    .output();
                format!("Ekran sağa genişletildi: {} -> {}", pri, sec)
            }
            "extend-left" => {
                let _ = Command::new("xrandr")
                    .args([
                        "--output",
                        &pri,
                        "--auto",
                        "--primary",
                        "--output",
                        &sec,
                        "--auto",
                        "--left-of",
                        &pri,
                    ])
                    .output();
                format!("Ekran sola genişletildi: {} <- {}", sec, pri)
            }
            "mirror" => {
                let _ = Command::new("xrandr")
                    .args([
                        "--output",
                        &pri,
                        "--auto",
                        "--primary",
                        "--output",
                        &sec,
                        "--auto",
                        "--same-as",
                        &pri,
                    ])
                    .output();
                format!(
                    "Ekranlar klonlandı (Ayna modu): {} == {}",
                    pri, sec
                )
            }
            "single-primary" => {
                let _ = Command::new("xrandr")
                    .args([
                        "--output",
                        &pri,
                        "--auto",
                        "--primary",
                        "--output",
                        &sec,
                        "--off",
                    ])
                    .output();
                format!("Yalnızca birincil ekran etkinleştirildi: {}", pri)
            }
            "auto" | _ => {
                let _ = Command::new("xrandr").arg("--auto").output();
                "Monitörler otomatik yapılandırıldı.".to_string()
            }
        };
        {
            let h = app.clone();
            std::thread::spawn(move || pin_ayaz_window_with_app(&h));
        }
        Ok(msg)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (&app, &primary, &secondary);
        Ok(format!("Simüle çoklu ekran düzeni uygulandı: {}", layout))
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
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
}

fn default_removable_flag() -> bool {
    true
}

#[tauri::command]
async fn get_removable_drives() -> Result<Vec<RemovableDriveEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let out = match Command::new("lsblk")
                .args(["-J", "-o", "NAME,SIZE,LABEL,MOUNTPOINT,RM,TYPE,FSTYPE"])
                .output()
            {
                Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_string(),
                _ => return Ok(vec![]),
            };

            let parsed: serde_json::Value = match serde_json::from_str(&out) {
                Ok(v) => v,
                _ => return Ok(vec![]),
            };

            let mut drives = Vec::new();
            if let Some(blockdevices) = parsed.get("blockdevices").and_then(|v| v.as_array()) {
                for dev in blockdevices {
                    let is_rm = dev.get("rm").and_then(|r| r.as_bool()).unwrap_or(false)
                        || dev
                            .get("rm")
                            .and_then(|r| r.as_str())
                            .map(|s| s == "1" || s == "true")
                            .unwrap_or(false);
                    let dev_name = dev.get("name").and_then(|n| n.as_str()).unwrap_or("");
                    if dev_name.starts_with("loop")
                        || dev_name.starts_with("zram")
                        || dev_name.starts_with("sr")
                    {
                        continue;
                    }

                    let mut targets = Vec::new();
                    if let Some(children) = dev.get("children").and_then(|c| c.as_array()) {
                        for child in children {
                            targets.push(child);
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
                            .to_string();
                        let fstype = item
                            .get("fstype")
                            .and_then(|f| f.as_str())
                            .unwrap_or("")
                            .to_string();
                        let mountpoint = item
                            .get("mountpoint")
                            .and_then(|m| m.as_str())
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string());

                        // Canlı sistem/takılı olmayan gerçek veri bölümleri (NTFS/exFAT Windows diskleri, USB)
                        // EFI/boot/swap/LUKS/LVM bölümleri kenar çubuğunu kirletmesin.
                        let is_system_boot_mount = mountpoint
                            .as_deref()
                            .map(|p| p == "/" || p.starts_with("/boot"))
                            .unwrap_or(false);
                        let is_real_data_fs = !fstype.is_empty()
                            && !matches!(
                                fstype.as_str(),
                                "swap" | "linux-swap" | "LVM2_member" | "crypto_LUKS" | "squashfs"
                            );
                        let is_win_or_data_fs = matches!(
                            fstype.as_str(),
                            "ntfs" | "ntfs3" | "exfat" | "vfat" | "ext4" | "ext3" | "ext2" | "btrfs" | "xfs"
                        );
                        if !is_system_boot_mount
                            && (is_rm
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
                                removable: is_rm,
                            });
                        }
                    }
                }
            }
            Ok(drives)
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
fn mount_drive(device: String) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let raw = device.trim();
        let leaf = raw.strip_prefix("/dev/").unwrap_or(raw);
        if leaf.is_empty()
            || leaf.contains('/')
            || leaf.contains("..")
            || !leaf
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err("Geçersiz disk aygıt adı.".to_string());
        }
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
        let _ = device;
        Ok("/media/ankora/VeriDiski".to_string())
    }
}

#[tauri::command]
fn unmount_drive(device: String) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let target = device.trim();
        let dev_arg = if target.starts_with('/') {
            target.to_string()
        } else {
            format!("/dev/{}", target)
        };
        let out = Command::new("udisksctl")
            .args(["unmount", "-b", &dev_arg, "--no-user-interaction"])
            .output();
        match out {
            Ok(o) if o.status.success() => Ok("Sürücü güvenle çıkarıldı".to_string()),
            _ => {
                let _ = Command::new("umount").arg(&dev_arg).output();
                Ok("Sürücü bağlantısı kesildi".to_string())
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok("Simüle edildi".to_string())
    }
}

#[tauri::command]
async fn get_clipboard_text() -> Result<String, String> {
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
fn set_clipboard_text(text: String) -> Result<(), String> {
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
async fn list_installed_deb_packages() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            if let Ok(out) = Command::new("dpkg-query")
                .args(["-W", "-f=${Status}\t${Package}\n"])
                .output()
            {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout);
                    let pkgs: Vec<String> = s
                        .lines()
                        .filter_map(|l| {
                            let (status, pkg) = l.split_once('\t')?;
                            if status.trim() == "install ok installed" {
                                let name = pkg.trim();
                                if !name.is_empty() {
                                    return Some(name.to_string());
                                }
                            }
                            None
                        })
                        .collect();
                    return Ok(pkgs);
                }
            }
        }
        Ok(vec![])
    })
    .await
    .map_err(|e| format!("Kurulu paketler okunamadı: {}", e))?
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct StorageStatsPayload {
    pub disk_total: u64,
    pub disk_used: u64,
    pub zram_total: u64,
    pub zram_used: u64,
}

#[tauri::command]
async fn get_storage_stats() -> Result<StorageStatsPayload, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut stats = StorageStatsPayload {
            disk_total: 0,
            disk_used: 0,
            zram_total: 0,
            zram_used: 0,
        };

        #[cfg(target_os = "linux")]
        {
            if let Ok(out) = Command::new("df").args(["-B1", "/"]).output() {
                let s = String::from_utf8_lossy(&out.stdout);
                for line in s.lines().skip(1) {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() >= 6 {
                        if let (Ok(tot), Ok(used)) =
                            (parts[1].parse::<u64>(), parts[2].parse::<u64>())
                        {
                            stats.disk_total = tot;
                            stats.disk_used = used;
                            break;
                        }
                    } else if parts.len() >= 5 {
                        if let (Ok(tot), Ok(used)) =
                            (parts[0].parse::<u64>(), parts[1].parse::<u64>())
                        {
                            stats.disk_total = tot;
                            stats.disk_used = used;
                            break;
                        }
                    }
                }
            }

            if let Ok(size_str) = fs::read_to_string("/sys/block/zram0/disksize") {
                stats.zram_total = size_str.trim().parse::<u64>().unwrap_or(0);
            }
            if let Ok(mm_str) = fs::read_to_string("/sys/block/zram0/mm_stat") {
                if let Some(first) = mm_str.split_whitespace().next() {
                    stats.zram_used = first.parse::<u64>().unwrap_or(0);
                }
            }
        }

        Ok(stats)
    })
    .await
    .map_err(|e| format!("Depolama istatistikleri okunamadı: {}", e))?
}

#[tauri::command]
fn system_browser_available() -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    {
        for cand in &[
            "brave-browser",
            "google-chrome",
            "chromium",
            "firefox",
            "x-www-browser",
        ] {
            if let Ok(out) = Command::new("which").arg(cand).output() {
                if out.status.success() {
                    return Ok(true);
                }
            }
        }
        if let Ok(out) = Command::new("xdg-mime")
            .args(["query", "default", "x-scheme-handler/https"])
            .output()
        {
            let handler = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if handler.ends_with(".desktop") {
                return Ok(true);
            }
        }
        Ok(false)
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(true)
    }
}

#[tauri::command]
fn get_cpu_governor() -> Result<String, String> {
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
fn set_cpu_governor(governor: Option<String>, profile: Option<String>) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let mut gov = governor
            .or(profile)
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        if gov == "balanced" {
            gov = "schedutil".to_string();
            if let Ok(avail) = fs::read_to_string(
                "/sys/devices/system/cpu/cpu0/cpufreq/scaling_available_governors",
            ) {
                for cand in &["schedutil", "ondemand", "conservative"] {
                    if avail.contains(cand) {
                        gov = cand.to_string();
                        break;
                    }
                }
            }
        }
        let valid_govs = [
            "performance",
            "powersave",
            "ondemand",
            "conservative",
            "schedutil",
        ];
        if !valid_govs.contains(&gov.as_str()) {
            return Err("Geçersiz CPU profili".to_string());
        }

        let script = format!(
            "for p in /sys/devices/system/cpu/cpu[0-9]*/cpufreq/scaling_governor; do [ -e \"$p\" ] && printf '%s' '{}' > \"$p\"; done",
            gov
        );
        let out = root_command("sh", &["-c", &script])
            .map_err(|e| format!("CPU profili ayarlanamadı: {}", e))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "CPU profili değiştirilemedi (yetki veya destek yok).".to_string()
            } else {
                err
            });
        }
        Ok(format!("CPU profili ayarlandı: {}", gov))
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok("Simüle edildi".to_string())
    }
}

#[tauri::command]
fn set_dpms_timeout(
    seconds: Option<u32>,
    timeout: Option<u32>,
    value: Option<u32>,
) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let secs = seconds.or(timeout).or(value).unwrap_or(0);
        if secs == 0 {
            let _ = Command::new("xset").args(["-dpms"]).output();
            let _ = Command::new("xset").args(["s", "off"]).output();
        } else {
            let s_str = secs.to_string();
            let _ = Command::new("xset").args(["+dpms"]).output();
            let _ = Command::new("xset")
                .args(["dpms", &s_str, &s_str, &s_str])
                .output();
            let _ = Command::new("xset").args(["s", &s_str, &s_str]).output();
        }

        let home = std::env::var("HOME").unwrap_or_else(|_| "/home/ankora".to_string());
        let cfg_dir = Path::new(&home).join(".config/ankora");
        let _ = fs::create_dir_all(&cfg_dir);
        let _ = fs::write(cfg_dir.join("dpms_secs"), secs.to_string());

        Ok(format!("Ekran uyku zaman aşımı ayarlandı: {} sn", secs))
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok("Simüle edildi".to_string())
    }
}

#[tauri::command]
fn confirm_display_mode() -> Result<bool, String> {
    Ok(true)
}

#[tauri::command]
fn revert_display_mode(
    app: tauri::AppHandle,
    output: Option<String>,
    mode: Option<String>,
    rate: Option<String>,
) -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    {
        let out_name = output.unwrap_or_default();
        if !out_name.is_empty() {
            if let Some(m) = mode {
                if let Some(r) = rate {
                    let _ = Command::new("xrandr")
                        .args(["--output", &out_name, "--mode", &m, "--rate", &r])
                        .output();
                } else {
                    let _ = Command::new("xrandr")
                        .args(["--output", &out_name, "--mode", &m])
                        .output();
                }
            } else {
                let _ = Command::new("xrandr")
                    .args(["--output", &out_name, "--auto"])
                    .output();
            }
        }
        {
            let h = app.clone();
            std::thread::spawn(move || pin_ayaz_window_with_app(&h));
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (&app, &output, &mode, &rate);
    }
    Ok(true)
}

#[tauri::command]
fn set_display_scale(percent: Option<f32>) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let pct = percent.unwrap_or(100.0).clamp(50.0, 300.0);
        let dpi = (96.0 * pct / 100.0).round() as u32;
        let _ = Command::new("xrandr")
            .args(["--dpi", &dpi.to_string()])
            .output();
        Ok(format!("Ekran ölçeği ayarlandı: %{}", pct))
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok("Simüle edildi".to_string())
    }
}

fn is_valid_flatpak_app_id(id: &str) -> bool {
    let t = id.trim();
    !t.is_empty()
        && !t.starts_with('-')
        && t.contains('.')
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
}

#[tauri::command]
async fn install_flatpak_app(app_id: String) -> Result<String, String> {
    let id = app_id.trim().to_string();
    if !is_valid_flatpak_app_id(&id) {
        return Err("Geçersiz Flatpak uygulama kimliği.".to_string());
    }
    #[cfg(target_os = "linux")]
    {
        tauri::async_runtime::spawn_blocking(move || {
            if !Path::new("/usr/bin/flatpak").exists() {
                let helper = Path::new("/usr/local/bin/ayaz-pkg-helper");
                let boot_res = if helper.exists() {
                    root_command("/usr/local/bin/ayaz-pkg-helper", &["install", "flatpak"])
                } else {
                    root_command("apt-get", &["install", "-y", "--no-install-recommends", "flatpak"])
                };
                match boot_res {
                    Ok(o) if o.status.success() && Path::new("/usr/bin/flatpak").exists() => {}
                    Ok(o) => {
                        let detail = String::from_utf8_lossy(&o.stderr).trim().to_string();
                        return Err(format!("Flatpak altyapısı kurulamadı: {}", detail));
                    }
                    Err(e) => {
                        return Err(format!("Flatpak kurulum yardımcısı çalıştırılamadı: {}", e));
                    }
                }
            }
            let helper = Path::new("/usr/local/bin/ayaz-pkg-helper");
            let is_overlay_root = fs::read_to_string("/proc/mounts")
                .map(|m| {
                    m.lines().any(|l| {
                        let mut cols = l.split_whitespace();
                        let _src = cols.next();
                        matches!((cols.next(), cols.next()), (Some("/"), Some("overlay")))
                    })
                })
                .unwrap_or(false);

            let relax_overlay_ostree = || {
                if !is_overlay_root {
                    return;
                }
                if let Some(home_dir) = dirs::home_dir() {
                    let user_repo_dir = home_dir.join(".local/share/flatpak/repo");
                    let _ = Command::new("ostree")
                        .args([
                            &format!("--repo={}", user_repo_dir.display()),
                            "config",
                            "set",
                            "core.min-free-space-percent",
                            "0",
                        ])
                        .output();
                    let cfg_path = user_repo_dir.join("config");
                    if cfg_path.is_file() {
                        if let Ok(cfg) = fs::read_to_string(&cfg_path) {
                            if !cfg.contains("min-free-space-percent") {
                                let updated = if cfg.contains("[core]") {
                                    cfg.replacen("[core]", "[core]\nmin-free-space-percent=0", 1)
                                } else {
                                    format!("{}\n[core]\nmin-free-space-percent=0\n", cfg.trim_end())
                                };
                                let _ = fs::write(&cfg_path, updated);
                            }
                        }
                    }
                }
            };

            relax_overlay_ostree();

            let local_repo = "/usr/share/ayaz/flathub.flatpakrepo";
            let repo_arg = if Path::new(local_repo).is_file()
                && fs::metadata(local_repo).map(|m| m.len() > 64).unwrap_or(false)
            {
                local_repo
            } else {
                "https://dl.flathub.org/repo/flathub.flatpakrepo"
            };

            let add_flathub_remote = |source: &str| {
                Command::new("flatpak")
                    .args(["remote-add", "--user", "--if-not-exists", "flathub", source])
                    .env("GIO_USE_VFS", "local")
                    .output()
            };

            let mut remote_out = add_flathub_remote(repo_arg);
            if let Ok(ref ro) = remote_out {
                if !ro.status.success() {
                    if helper.exists() {
                        let _ = root_command("/usr/local/bin/ayaz-pkg-helper", &["sync-ntp"]);
                    }
                    remote_out = add_flathub_remote("https://dl.flathub.org/repo/flathub.flatpakrepo");
                }
            }
            let _ = Command::new("flatpak")
                .args(["remote-modify", "--user", "--enable", "flathub"])
                .env("GIO_USE_VFS", "local")
                .output();
            let remote_err = match &remote_out {
                Ok(o) if !o.status.success() => {
                    let e = String::from_utf8_lossy(&o.stderr).trim().to_string();
                    if e.is_empty() {
                        String::from_utf8_lossy(&o.stdout).trim().to_string()
                    } else {
                        e
                    }
                }
                Err(e) => {
                    return Err(format!(
                        "Flatpak bulunamadı veya çalıştırılamadı: {}",
                        e
                    ));
                }
                _ => String::new(),
            };

            // Canlı ISO overlay root dosya sisteminde OSTree boş alan denetimi
            // geçici tmpfs sınırında takılmasın diye kullanıcı deposunda gevşetilir.
            relax_overlay_ostree();

            let run_fp_install = || {
                Command::new("flatpak")
                    .args([
                        "install",
                        "--user",
                        "-y",
                        "--noninteractive",
                        "--or-update",
                        "flathub",
                        &id,
                    ])
                    .env("GIO_USE_VFS", "local")
                    .env("OSTREE_REPO_TMPDIR", "/var/tmp")
                    .output()
            };
            let mut out = run_fp_install();
            if let Ok(ref o) = out {
                if !o.status.success() && helper.exists() {
                    let combined_l = format!(
                        "{}{}",
                        String::from_utf8_lossy(&o.stdout),
                        String::from_utf8_lossy(&o.stderr)
                    )
                    .to_lowercase();
                    if combined_l.contains("certificate")
                        || combined_l.contains("not yet valid")
                        || combined_l.contains("expired")
                        || combined_l.contains("tls")
                        || combined_l.contains("signature")
                        || combined_l.contains("unacceptable tls")
                        || combined_l.contains("could not resolve")
                        || combined_l.contains("temporary failure")
                        || combined_l.contains("unable to connect")
                    {
                        let _ = root_command("/usr/local/bin/ayaz-pkg-helper", &["sync-ntp"]);
                        relax_overlay_ostree();
                        out = run_fp_install();
                    }
                }
            }
            match out {
                Ok(o) if o.status.success() => {
                    if let Some(home_dir) = dirs::home_dir() {
                        let desktop_file_name = format!("{}.desktop", id);
                        let candidates = [
                            home_dir
                                .join(".local/share/flatpak/exports/share/applications")
                                .join(&desktop_file_name),
                            PathBuf::from("/var/lib/flatpak/exports/share/applications")
                                .join(&desktop_file_name),
                        ];
                        if let Some(src_desktop) = candidates.into_iter().find(|p| p.is_file()) {
                            let desktop_dir = resolve_user_desktop_dir(&home_dir);
                            let local_apps_dir = home_dir.join(".local/share/applications");
                            let _ = fs::create_dir_all(&desktop_dir);
                            let _ = fs::create_dir_all(&local_apps_dir);
                            let target_desktop = desktop_dir.join(&desktop_file_name);
                            let target_local = local_apps_dir.join(&desktop_file_name);
                            let _ = fs::copy(&src_desktop, &target_desktop);
                            let _ = fs::copy(&src_desktop, &target_local);
                            #[cfg(unix)]
                            {
                                use std::os::unix::fs::PermissionsExt;
                                let _ = fs::set_permissions(&target_desktop, fs::Permissions::from_mode(0o755));
                                let _ = fs::set_permissions(&target_local, fs::Permissions::from_mode(0o755));
                            }
                        }
                    }
                    Ok(format!("{} Flatpak başarıyla kuruldu.", id))
                }
                Ok(o) => {
                    let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                    let out_s = String::from_utf8_lossy(&o.stdout).trim().to_string();
                    let primary = match (err.is_empty(), out_s.is_empty()) {
                        (false, false) => format!("{}\n{}", err, out_s),
                        (false, true) => err,
                        (true, false) => out_s,
                        (true, true) => String::new(),
                    };
                    let raw = if primary.is_empty() {
                        remote_err.clone()
                    } else if !remote_err.is_empty() && !primary.contains(&remote_err) {
                        format!("{} ({})", primary, remote_err)
                    } else {
                        primary
                    };
                    let low = raw.to_lowercase();
                    let hint = if low.contains("could not resolve")
                        || low.contains("temporary failure")
                        || low.contains("network is unreachable")
                        || low.contains("unable to connect")
                    {
                        " - İnternet bağlantısı yok veya Flathub sunucusuna ulaşılamıyor.\n"
                    } else if low.contains("remote") && low.contains("not found") && !remote_err.is_empty() {
                        " - Flathub deposu eklenemedi; ağ bağlantısını kontrol edin.\n"
                    } else {
                        ""
                    };
                    Err(format!("Flatpak kurulum hatası:{}{}", hint, raw))
                }
                Err(e) => Err(format!("Flatpak çalıştırılamadı: {}", e)),
            }
        })
        .await
        .map_err(|e| format!("Flatpak kurulumu yürütülemedi: {}", e))?
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(format!("{} simüle edildi", id))
    }
}

#[tauri::command]
async fn remove_flatpak_app(app_id: String) -> Result<String, String> {
    let id = app_id.trim().to_string();
    if !is_valid_flatpak_app_id(&id) {
        return Err("Geçersiz Flatpak uygulama kimliği.".to_string());
    }
    #[cfg(target_os = "linux")]
    {
        tauri::async_runtime::spawn_blocking(move || {
            let mut out = Command::new("flatpak")
                .args(["uninstall", "--user", "-y", "--noninteractive", &id])
                .output();
            if let Ok(ref o) = out {
                if !o.status.success() {
                    if Path::new("/var/lib/flatpak/app").join(&id).exists() {
                        out = root_command("flatpak", &["uninstall", "--system", "-y", "--noninteractive", &id]);
                    } else {
                        out = Command::new("flatpak")
                            .args(["uninstall", "-y", "--noninteractive", &id])
                            .output();
                    }
                }
            }
            match out {
                Ok(o) if o.status.success() => {
                    if let Some(home_dir) = dirs::home_dir() {
                        let desktop_file_name = format!("{}.desktop", id);
                        let _ = fs::remove_file(resolve_user_desktop_dir(&home_dir).join(&desktop_file_name));
                        let _ = fs::remove_file(home_dir.join(".local/share/applications").join(&desktop_file_name));
                    }
                    Ok(format!("{} Flatpak başarıyla kaldırıldı.", id))
                }
                Ok(o) => {
                    let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                    Err(format!("Flatpak kaldırma hatası: {}", err))
                }
                Err(e) => Err(format!("Flatpak çalıştırılamadı: {}", e)),
            }
        })
        .await
        .map_err(|e| format!("Flatpak kaldırma yürütülemedi: {}", e))?
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok("Simüle edildi".into())
    }
}

#[tauri::command]
async fn list_installed_flatpaks() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            if let Ok(out) = Command::new("flatpak")
                .args(["list", "--app", "--columns=application"])
                .output()
            {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout);
                    let mut seen = std::collections::HashSet::new();
                    let mut apps = Vec::new();
                    for l in s.lines() {
                        let t = l.trim();
                        if !t.is_empty() && seen.insert(t.to_string()) {
                            apps.push(t.to_string());
                        }
                    }
                    return Ok(apps);
                }
            }
        }
        Ok(vec![])
    })
    .await
    .map_err(|e| format!("Flatpak listesi okunamadı: {}", e))?
}

#[tauri::command]
async fn move_to_trash(path: String) -> Result<String, String> {
    let clean = path.trim();
    let p = Path::new(clean);
    if clean.is_empty() || !p.exists() {
        return Err("Dosya bulunamadı.".to_string());
    }
    let canonical = fs::canonicalize(p).map_err(|_| "Dosya bulunamadı.".to_string())?;
    let canon_str = canonical.to_string_lossy().to_string();
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
    let home_str = home.to_string_lossy().to_string();
    if canon_str == "/" || canon_str == "/home" || canon_str == home_str {
        return Err("Kritik sistem dizinleri çöpe taşınamaz.".to_string());
    }

    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = Command::new("gio").args(["trash", &canon_str]).output() {
            if out.status.success() {
                return Ok(format!("Çöp kutusuna taşındı: {}", clean));
            }
        }
    }

    let trash_dir = home.join(".local/share/Trash");
    let files_dir = trash_dir.join("files");
    let info_dir = trash_dir.join("info");
    let _ = fs::create_dir_all(&files_dir);
    let _ = fs::create_dir_all(&info_dir);

    let file_name = p
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let dest_file = files_dir.join(&file_name);
    let dest_info = info_dir.join(format!("{}.trashinfo", file_name));

    let info_content = format!(
        "[Trash Info]\nPath={}\nDeletionDate=2026-01-01T00:00:00\n",
        canon_str
    );
    let _ = fs::write(&dest_info, info_content);

    if fs::rename(&canonical, &dest_file).is_err() {
        if p.is_dir() {
            let status = Command::new("mv")
                .args([&canon_str, &dest_file.to_string_lossy().to_string()])
                .status()
                .map_err(|e| format!("Dizin taşınamadı: {}", e))?;
            if !status.success() {
                return Err("Dizin çöp kutusuna taşınamadı.".to_string());
            }
        } else {
            fs::copy(&canonical, &dest_file)
                .map_err(|e| format!("Dosya çöp kutusuna kopyalanamadı: {}", e))?;
            let _ = fs::remove_file(&canonical);
        }
    }
    Ok(format!("Çöp kutusuna taşındı: {}", file_name))
}

#[tauri::command]
async fn list_trash() -> Result<Vec<DirectoryItem>, String> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
    let trash_files = home.join(".local/share/Trash/files");
    let mut items = Vec::new();
    if trash_files.exists() {
        if let Ok(entries) = fs::read_dir(trash_files) {
            for entry in entries.flatten() {
                let p = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                let is_dir = p.is_dir();
                let size = if is_dir {
                    0
                } else {
                    p.metadata().map(|m| m.len()).unwrap_or(0)
                };
                let ext = p
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                items.push(DirectoryItem {
                    name,
                    path: p.to_string_lossy().to_string(),
                    is_dir,
                    size_str: format_file_size(size),
                    ext,
                    is_hidden: false,
                    size_bytes: size,
                    mtime: p
                        .metadata()
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0),
                });
            }
        }
    }
    items.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(items)
}

#[tauri::command]
async fn restore_trash_item(fileName: String) -> Result<String, String> {
    if fileName.is_empty()
        || fileName.contains('/')
        || fileName.contains('\\')
        || fileName.contains('\0')
        || fileName == "."
        || fileName == ".."
    {
        return Err("Güvenlik Hatası: Geçersiz çöp dosyası adı.".to_string());
    }
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
    let real_home = fs::canonicalize(&home).unwrap_or_else(|_| home.clone());
    let trash_dir = home.join(".local/share/Trash");
    let file_path = trash_dir.join("files").join(&fileName);
    let info_path = trash_dir
        .join("info")
        .join(format!("{}.trashinfo", fileName));

    if !file_path.exists() {
        return Err("Geri yüklenecek dosya bulunamadı.".to_string());
    }

    let mut target_dest = real_home.join("Masaüstü").join(&fileName);
    if info_path.exists() {
        if let Ok(content) = fs::read_to_string(&info_path) {
            for line in content.lines() {
                if let Some(orig_path) = line.strip_prefix("Path=") {
                    let p = PathBuf::from(orig_path.trim());
                    if !p.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
                        if let Some(parent) = p.parent() {
                            if let Ok(canon_parent) = fs::canonicalize(parent) {
                                if canon_parent.starts_with(&real_home) || canon_parent.starts_with("/tmp") {
                                    if let Some(fname) = p.file_name() {
                                        target_dest = canon_parent.join(fname);
                                    }
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fs::rename(&file_path, &target_dest).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(info_path);
    Ok(format!("Geri yüklendi: {}", target_dest.to_string_lossy()))
}

#[tauri::command]
async fn empty_trash() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = Command::new("gio").args(["trash", "--empty"]).output() {
            if out.status.success() {
                return Ok("Çöp kutusu tamamen boşaltıldı.".to_string());
            }
        }
    }
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
    let trash_files = home.join(".local/share/Trash/files");
    let trash_info = home.join(".local/share/Trash/info");
    if trash_files.exists() {
        let _ = fs::remove_dir_all(&trash_files);
        let _ = fs::create_dir_all(&trash_files);
    }
    if trash_info.exists() {
        let _ = fs::remove_dir_all(&trash_info);
        let _ = fs::create_dir_all(&trash_info);
    }
    Ok("Çöp kutusu temizlendi.".to_string())
}

#[tauri::command]
async fn extract_archive(archivePath: String, destDir: Option<String>) -> Result<String, String> {
    let p = Path::new(&archivePath);
    if !p.exists() {
        return Err("Arşiv dosyası bulunamadı.".to_string());
    }
    let target_dest = destDir.unwrap_or_else(|| {
        p.parent()
            .unwrap_or_else(|| Path::new("/home/ankora"))
            .to_string_lossy()
            .to_string()
    });

    let lower = archivePath.to_lowercase();
    let res = if lower.ends_with(".zip") {
        Command::new("unzip")
            .args(["-q", "-o", &archivePath, "-d", &target_dest])
            .output()
    } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        Command::new("tar")
            .args(["-xzf", &archivePath, "-C", &target_dest])
            .output()
    } else if lower.ends_with(".tar.xz") || lower.ends_with(".txz") {
        Command::new("tar")
            .args(["-xJf", &archivePath, "-C", &target_dest])
            .output()
    } else if lower.ends_with(".tar.bz2") {
        Command::new("tar")
            .args(["-xjf", &archivePath, "-C", &target_dest])
            .output()
    } else if lower.ends_with(".7z") {
        Command::new("7z")
            .args(["x", "-y", &archivePath, &format!("-o{}", target_dest)])
            .output()
    } else {
        Command::new("tar")
            .args(["-xf", &archivePath, "-C", &target_dest])
            .output()
    };

    match res {
        Ok(out) if out.status.success() => Ok(format!("Arşiv çıkarıldı: {}", target_dest)),
        Ok(out) => Err(format!(
            "Arşiv çıkarılamadı: {}",
            String::from_utf8_lossy(&out.stderr)
        )),
        Err(e) => Err(format!("Arşiv aracı çalıştırılamadı (tar/unzip/7z): {}", e)),
    }
}

#[tauri::command]
async fn create_archive(sourcePath: String, archiveType: String) -> Result<String, String> {
    let p = Path::new(&sourcePath);
    if !p.exists() {
        return Err("Arşivlenecek dosya/klasör bulunamadı.".to_string());
    }
    let parent = p.parent().unwrap_or_else(|| Path::new("."));
    let file_name = p
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();

    let out_archive = if archiveType == "zip" {
        format!("{}.zip", sourcePath)
    } else {
        format!("{}.tar.gz", sourcePath)
    };

    let res = if archiveType == "zip" {
        Command::new("zip")
            .current_dir(parent)
            .args(["-r", "-q", &out_archive, &file_name])
            .output()
    } else {
        Command::new("tar")
            .current_dir(parent)
            .args(["-czf", &out_archive, &file_name])
            .output()
    };

    match res {
        Ok(out) if out.status.success() => Ok(format!("Arşiv oluşturuldu: {}", out_archive)),
        Ok(out) => Err(format!(
            "Arşiv oluşturma başarısız: {}",
            String::from_utf8_lossy(&out.stderr)
        )),
        Err(e) => Err(format!("Arşivleme komutu çalıştırılamadı: {}", e)),
    }
}
// ----------------------------------------------------------------------------
// 12c. DOSYA YÖNETİCİSİ GELİŞMİŞ İŞLEMLER: kopyala/yapıştır (canlı ilerleme),
// özellikler (stat), izinler, yazdır, e-posta, varsayılan uygulama ata.
// İlerleme "fs-progress" olayıyla webview'e iletilir.
// ----------------------------------------------------------------------------

fn path_sanitize_input(p: &str) -> Result<PathBuf, String> {
    let clean = p.trim();
    if clean.is_empty() {
        return Err("Boş yol.".into());
    }
    if clean.contains('\0') {
        return Err("Geçersiz yol.".into());
    }
    Ok(PathBuf::from(clean))
}

fn path_accessible_for_ops(p: &Path) -> Result<(), String> {
    validate_non_system_path(p, true)
}

#[derive(Clone, Serialize)]
struct FsProgressPayload {
    op: String,
    files_done: u32,
    total_files: u32,
    bytes_done: u64,
    total_bytes: u64,
    current: String,
}

struct CopyState {
    files: u32,
    total_files: u32,
    bytes: u64,
    total_bytes: u64,
    current: String,
}

fn emit_fs_progress(window: Option<&tauri::Window>, op: &str, state: &CopyState) {
    if let Some(w) = window {
        let _ = w.emit(
            "fs-progress",
            FsProgressPayload {
                op: op.to_string(),
                files_done: state.files,
                total_files: state.total_files,
                bytes_done: state.bytes,
                total_bytes: state.total_bytes,
                current: state.current.clone(),
            },
        );
    }
}

// Özyinelemeli kopya; her dosyada ilerleme olayı yayınlanır.
fn copy_tree_progress(
    src: &Path,
    dest: &Path,
    state: &mut CopyState,
    window: Option<&tauri::Window>,
) -> Result<(), String> {
    let sym_meta = src.symlink_metadata().map_err(|e| e.to_string())?;
    if sym_meta.file_type().is_symlink() {
        #[cfg(unix)]
        if let Ok(target) = fs::read_link(src) {
            let _ = std::os::unix::fs::symlink(target, dest);
        }
        return Ok(());
    }
    if sym_meta.is_dir() {
        state.files += 1;
        state.current = src.to_string_lossy().to_string();
        emit_fs_progress(window, "copy", state);
        fs::create_dir_all(dest).map_err(|e| e.to_string())?;
        for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            copy_tree_progress(&entry.path(), &dest.join(entry.file_name()), state, window)?;
        }
        Ok(())
    } else {
        if let Some(parent) = dest.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::copy(src, dest).map_err(|e| e.to_string())?;
        state.files += 1;
        state.bytes += src.metadata().map(|m| m.len()).unwrap_or(0);
        state.current = src.to_string_lossy().to_string();
        emit_fs_progress(window, "copy", state);
        Ok(())
    }
}

// Öge sayısı + toplam boyut (klasörler için).
fn count_entries(p: &Path) -> (u32, u64) {
    let mut files = 0u32;
    let mut bytes = 0u64;
    let mut stack = vec![p.to_path_buf()];
    while let Some(cur) = stack.pop() {
        if let Ok(rd) = fs::read_dir(&cur) {
            for entry in rd.flatten() {
                files += 1;
                match entry.metadata() {
                    Ok(meta) if meta.is_dir() => stack.push(entry.path()),
                    Ok(meta) => bytes += meta.len(),
                    Err(_) => {}
                }
            }
        } else if let Ok(meta) = fs::metadata(&cur) {
            bytes += meta.len();
            files += 1;
        }
    }
    (files, bytes)
}

fn unique_dest(dest: PathBuf) -> Result<PathBuf, String> {
    if !dest.exists() {
        return Ok(dest);
    }
    let parent = dest.parent().unwrap_or(Path::new("/")).to_path_buf();
    let stem = dest
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "kopya".into());
    let ext = dest
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for n in 1..512 {
        let cand = if ext.is_empty() {
            parent.join(format!("{} ({})", stem, n))
        } else {
            parent.join(format!("{} ({}).{}", stem, n, ext.trim_start_matches('.')))
        };
        if !cand.exists() {
            return Ok(cand);
        }
    }
    Err("Hedefte uygun ad bulunamadı.".into())
}

#[tauri::command]
async fn copy_path_c(
    window: tauri::Window,
    sourcePath: String,
    destPath: String,
    moveOp: Option<bool>,
) -> Result<String, String> {
    let src = path_sanitize_input(&sourcePath)?;
    if !src.exists() {
        return Err("Kaynak bulunamadı.".into());
    }
    let mut dest = path_sanitize_input(&destPath)?;
    if dest.is_dir() {
        if let Some(fname) = src.file_name() {
            dest = dest.join(fname);
        }
    }
    if src == dest || dest.starts_with(&src) {
        return Err("Hedef kaynak ile aynı veya kaynağın alt dizini olamaz.".into());
    }
    path_accessible_for_ops(&src)?;
    path_accessible_for_ops(&dest)?;
    if dest.exists() {
        dest = unique_dest(dest)?;
    }
    let move_op = moveOp.unwrap_or(false);
    if move_op {
        // Aynı dosya sistemi: düz mv en verimlisidir.
        if let Ok(o) = Command::new("mv")
            .args([
                src.to_string_lossy().to_string(),
                dest.to_string_lossy().to_string(),
            ])
            .output()
        {
            if o.status.success() {
                return Ok(format!("Öge taşındı: {}", dest.to_string_lossy()));
            }
        }
        // Farklı dosya sistemi (USB vb.): kopyala + kaynak sil.
        let (total_files, total_bytes) = count_entries(&src);
        let mut state = CopyState {
            files: 0,
            total_files,
            bytes: 0,
            total_bytes,
            current: String::new(),
        };
        copy_tree_progress(&src, &dest, &mut state, Some(&window))?;
        let rm_res = if src.is_dir() {
            fs::remove_dir_all(&src)
        } else {
            fs::remove_file(&src)
        };
        rm_res.map_err(|e| {
            format!(
                "Kopyalandı ama silinemedi ({}): {}",
                src.to_string_lossy(),
                e
            )
        })?;
        Ok(format!("Öge taşındı: {}", dest.to_string_lossy()))
    } else {
        let (total_files, total_bytes) = count_entries(&src);
        let mut state = CopyState {
            files: 0,
            total_files,
            bytes: 0,
            total_bytes,
            current: String::new(),
        };
        copy_tree_progress(&src, &dest, &mut state, Some(&window))?;
        Ok(format!("Öge kopyalandı: {}", dest.to_string_lossy()))
    }
}

#[tauri::command]
fn file_stat(path: String) -> Result<serde_json::Value, String> {
    let p = path_sanitize_input(&path)?;
    let meta = fs::symlink_metadata(&p).map_err(|e| format!("Okunamadı: {}", e))?;
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| p.to_string_lossy().to_string());
    let is_dir = meta.is_dir();
    let is_symlink = meta.file_type().is_symlink();
    let size = if is_dir {
        count_entries(&p).1
    } else {
        meta.len()
    };
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let ctime = meta
        .created()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(mtime);

    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let mode = meta.mode();
        let perms = format!("{:o}", mode & 0o777);
        let owner = users_get_name(meta.uid()).unwrap_or_else(|| format!("uid{}", meta.uid()));
        let child_count = if is_dir {
            fs::read_dir(&p).map(|rd| rd.count()).unwrap_or(0)
        } else {
            0
        };
        return Ok(serde_json::json!({
            "name": name,
            "path": p.to_string_lossy(),
            "is_dir": is_dir,
            "is_symlink": is_symlink,
            "size": size,
            "mtime": mtime,
            "ctime": ctime,
            "owner": owner,
            "perms": perms,
            "executable": mode & 0o111 != 0,
            "child_count": child_count,
            "kind": if is_dir { "Klasör" } else if is_symlink { "Bağlantı" } else { "Dosya" },
        }));
    }
    #[cfg(not(unix))]
    {
        return Ok(serde_json::json!({
            "name": name,
            "path": p.to_string_lossy(),
            "is_dir": is_dir,
            "is_symlink": is_symlink,
            "size": size,
            "mtime": mtime,
            "ctime": ctime,
            "owner": "",
            "perms": "",
            "executable": false,
            "child_count": 0,
            "kind": if is_dir { "Klasör" } else { "Dosya" },
        }));
    }
}

fn users_get_name(uid: u32) -> Option<String> {
    fs::read_to_string("/etc/passwd").ok().and_then(|passwd| {
        passwd
            .lines()
            .find(|l| {
                l.split(':')
                    .nth(2)
                    .map(|v| v == uid.to_string())
                    .unwrap_or(false)
            })
            .and_then(|l| l.split(':').next().map(|n| n.to_string()))
    })
}

// Özellikler penceresi "kapasite / kullanım" satırı: dosyanın üstündeki dosya
// sisteminin istatistiği (df -PLB1).
#[tauri::command]
fn path_fs_usage(path: String) -> Result<serde_json::Value, String> {
    let p = path_sanitize_input(&path)?;
    let out = Command::new("df")
        .args(["-PLB1", &p.to_string_lossy().to_string()])
        .output()
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    let mut total = 0u64;
    let mut used = 0u64;
    if let Some(line) = text.lines().nth(1) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 4 {
            total = parts[1].parse().unwrap_or(0);
            used = parts[2].parse().unwrap_or(0);
        }
    }
    Ok(serde_json::json!({
        "total": total,
        "used": used,
        "free": total.saturating_sub(used),
    }))
}

#[tauri::command]
fn set_file_permissions(path: String, mode: String) -> Result<String, String> {
    let p = path_sanitize_input(&path)?;
    path_accessible_for_ops(&p)?;
    // Yalnızca 3 haneli ve çalıştırma biti (1) içermeyen okuma/yazma izinleri (örn: 644, 600, 444).
    // Çalıştırma izni yalnızca doğrulanmış set_file_executable üzerinden verilir.
    let mode_clean = mode.trim();
    if mode_clean.len() != 3 || !mode_clean.chars().all(|c| matches!(c, '0' | '2' | '4' | '6')) {
        return Err("Güvenlik İlkesi: İzin kümesi yalnızca çalıştırma biti içermeyen 3 haneli kodlar olabilir (ör: 644, 600).".into());
    }
    let out = Command::new("chmod")
        .args([mode_clean, &p.to_string_lossy().to_string()])
        .status()
        .map_err(|e| e.to_string())?;
    if out.success() {
        Ok("İzinler güncellendi.".into())
    } else {
        Err("chmod başarısız oldu.".into())
    }
}

#[tauri::command]
fn set_file_executable(path: String, executable: bool) -> Result<String, String> {
    let p = path_sanitize_input(&path)?;
    path_accessible_for_ops(&p)?;
    if executable {
        let low = p.to_string_lossy().to_lowercase();
        if !low.ends_with(".appimage") || low.contains("/.") || low.starts_with("/tmp") || low.starts_with("/var/tmp") {
            return Err("Güvenlik İlkesi İhlali: Yalnızca kullanıcı klasörlerindeki geçerli .AppImage dosyalarına çalıştırma izni verilebilir.".into());
        }
        let mut magic = [0u8; 4];
        let is_elf = fs::File::open(&p)
            .and_then(|mut f| f.read_exact(&mut magic))
            .map(|_| magic == [0x7f, b'E', b'L', b'F'])
            .unwrap_or(false);
        if !is_elf {
            return Err("Güvenlik Hatası: Dosya geçerli bir ELF AppImage ikilisi değil.".into());
        }
    }
    let bits = if executable { "+x" } else { "-x" };
    let out = Command::new("chmod")
        .args([bits, &p.to_string_lossy().to_string()])
        .status()
        .map_err(|e| e.to_string())?;
    if out.success() {
        Ok(if executable {
            "Dosya artık program olarak çalıştırılabilir.".to_string()
        } else {
            "Çalıştırma izni kaldırıldı.".to_string()
        })
    } else {
        Err("chmod başarısız oldu.".into())
    }
}

#[tauri::command]
async fn print_file(path: String) -> Result<String, String> {
    let p = path_sanitize_input(&path)?;
    path_accessible_for_ops(&p)?;
    let out = Command::new("lp")
        .arg(&p.to_string_lossy().to_string())
        .output();
    if out.map(|o| o.status.success()).unwrap_or(false) {
        return Ok("Dosya yazıcı kuyruğuna gönderildi.".into());
    }
    Err("Yazıcı bulunamadı: 'lp' komutu mevcut değil ya da kuyruk yok.".into())
}

#[tauri::command]
async fn email_file(path: String) -> Result<String, String> {
    let p = path_sanitize_input(&path)?;
    path_accessible_for_ops(&p)?;
    let mut cmd = Command::new("xdg-email");
    cmd.args(["--attach", p.to_string_lossy().as_ref()]);
    spawn_reaped(&mut cmd).map_err(|e| format!("E-posta uygulaması açılamadı: {}", e))?;
    Ok("E-posta uygulaması açıldı.".into())
}

// .desktop dosyasını kendi MimeType listesindeki türlerin varsayılan açıcısı yapar.
#[tauri::command]
async fn set_as_default_app(appPath: String) -> Result<String, String> {
    let p = path_sanitize_input(&appPath)?;
    let content =
        fs::read_to_string(&p).map_err(|e| format!("Masaüstü dosyası okunamadı: {}", e))?;
    let desktop_id = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut mimes: Vec<String> = Vec::new();
    for line in content.lines() {
        if let Some(v) = line.strip_prefix("MimeType=") {
            mimes.extend(
                v.split(';')
                    .map(|m| m.trim().to_string())
                    .filter(|m| !m.is_empty()),
            );
        }
    }
    if mimes.is_empty() {
        return Err("Bu masaüstü dosyası MimeType satırı içermiyor.".into());
    }
    let mime_args: Vec<String> = vec!["default".to_string(), desktop_id.clone()];
    let mut args = mime_args;
    args.extend(mimes.clone());
    let out = Command::new("xdg-mime")
        .args(&args)
        .status()
        .map_err(|e| e.to_string())?;
    if out.success() {
        Ok(format!(
            "'{}' seçilen dosya türlerini açmak için varsayılan uygulama atandı ({})",
            desktop_id,
            mimes.join(", ")
        ))
    } else {
        Err("xdg-mime başarısız oldu.".into())
    }
}

#[tauri::command]
fn create_symlink(sourcePath: String, linkPath: String) -> Result<String, String> {
    let src = path_sanitize_input(&sourcePath)?;
    let link = path_sanitize_input(&linkPath)?;
    if !src.exists() {
        return Err("Kısayol hedefi bulunamadı.".into());
    }
    if link.exists() {
        return Err("Aynı adlı bir kısayol zaten var.".into());
    }

    // C5: Güvenlik denetimleri - kaynak ve hedef sınırlandırması
    path_accessible_for_ops(&src)?;
    if let Ok(canon_src) = fs::canonicalize(&src) {
        path_accessible_for_ops(&canon_src)?;
    }

    path_accessible_for_ops(&link)?;
    let link_parent = link.parent().unwrap_or_else(|| Path::new("."));
    if !link_parent.exists() {
        return Err("Kısayolun oluşturulacağı klasör mevcut değil.".into());
    }
    if let Ok(canon_parent) = fs::canonicalize(link_parent) {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
        let allowed_prefixes = [
            home.as_path(),
            Path::new("/tmp"),
            Path::new("/media"),
            Path::new("/mnt"),
            Path::new("/run/user"),
        ];
        let is_allowed = allowed_prefixes
            .iter()
            .any(|prefix| canon_parent.starts_with(prefix));
        if !is_allowed {
            return Err("Güvenlik İlkesi İhlali: Kısayol yalnızca kullanıcı ev veya taşınabilir ortam dizinlerinde oluşturulabilir.".into());
        }
    }

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&src, &link)
            .map_err(|e| format!("Bağ oluşturulamadı: {}", e))?;
        return Ok("Kısayol oluşturuldu.".into());
    }
    #[cfg(not(unix))]
    {
        Err("Bu sistemde sembolik bağ desteklenmiyor.".into())
    }
}

#[tauri::command]
async fn move_path(sourcePath: String, destPath: String) -> Result<String, String> {
    let src = path_sanitize_input(&sourcePath)?;
    if !src.exists() {
        return Err("Kaynak dosya veya klasör bulunamadı.".to_string());
    }
    let mut dest = path_sanitize_input(&destPath)?;
    if dest.is_dir() {
        if let Some(file_name) = src.file_name() {
            dest = dest.join(file_name);
        }
    }
    // H5: Yetkisiz hedef/kaynak denetimi
    path_accessible_for_ops(&src)?;
    path_accessible_for_ops(&dest)?;
    if src == dest || dest.starts_with(&src) {
        return Err("Hedef kaynak ile aynı veya kaynağın alt dizini olamaz.".into());
    }
    #[cfg(target_os = "linux")]
    {
        let out = Command::new("mv")
            .args([
                src.to_string_lossy().to_string(),
                dest.to_string_lossy().to_string(),
            ])
            .output();
        match out {
            Ok(o) if o.status.success() => {
                return Ok(format!("Öge taşındı: {}", dest.to_string_lossy()))
            }
            Ok(o) => {
                return Err(format!(
                    "Taşıma hatası: {}",
                    String::from_utf8_lossy(&o.stderr)
                ))
            }
            Err(e) => return Err(format!("mv komutu çalıştırılamadı: {}", e)),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        fs::rename(src, &dest).map_err(|e| format!("Taşıma hatası: {}", e))?;
        Ok(format!("Öge taşındı: {}", dest.to_string_lossy()))
    }
}

#[tauri::command]
fn sync_desktop_theme(isDark: bool, _accent: String) -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
        let theme_name = if isDark { "Adwaita-dark" } else { "Adwaita" };
        // İkon teması: FairyWren Ayaz seçkisi ISO ile kurulur; yoksa Papirus
        // paketinden devralınır. Papirus da yoksa GTK kendi yedeğine düşer.
        let fairywren_installed = fs::metadata("/usr/share/icons/FairyWren_Ayaz").is_ok();
        let icon_name = if fairywren_installed {
            "FairyWren_Ayaz"
        } else if isDark {
            "Papirus-Dark"
        } else {
            "Papirus"
        };
        let prefer_dark = if isDark { "1" } else { "0" };
        let color_scheme = if isDark { "prefer-dark" } else { "default" };

        // 1. GTK-3.0
        let gtk3_dir = home.join(".config/gtk-3.0");
        let _ = fs::create_dir_all(&gtk3_dir);
        let gtk3_ini = format!(
            "[Settings]\ngtk-theme-name = {}\ngtk-icon-theme-name = {}\ngtk-application-prefer-dark-theme = {}\ngtk-font-name = Sans 10\n",
            theme_name, icon_name, prefer_dark
        );
        let _ = fs::write(gtk3_dir.join("settings.ini"), gtk3_ini);

        // 2. GTK-4.0
        let gtk4_dir = home.join(".config/gtk-4.0");
        let _ = fs::create_dir_all(&gtk4_dir);
        let gtk4_ini = format!(
            "[Settings]\ngtk-theme-name = {}\ngtk-icon-theme-name = {}\ngtk-application-prefer-dark-theme = {}\n",
            theme_name, icon_name, prefer_dark
        );
        let _ = fs::write(gtk4_dir.join("settings.ini"), gtk4_ini);

        // 3. GTK-2.0
        let gtk2_content = format!(
            "gtk-theme-name=\"{}\"\ngtk-icon-theme-name=\"{}\"\n",
            theme_name, icon_name
        );
        let _ = fs::write(home.join(".gtkrc-2.0"), gtk2_content);

        // 4. xsettingsd
        let xsettings_dir = home.join(".config/xsettingsd");
        let _ = fs::create_dir_all(&xsettings_dir);
        let xsettings_conf = format!(
            "Net/ThemeName \"{}\"\nNet/IconThemeName \"{}\"\nGtk/ApplicationPreferDarkTheme {}\nGtk/CursorThemeName \"Adwaita\"\n",
            theme_name, icon_name, prefer_dark
        );
        let _ = fs::write(xsettings_dir.join("xsettingsd.conf"), xsettings_conf);
        let _ = Command::new("pkill").args(["-HUP", "xsettingsd"]).output();

        // 5. gsettings
        let _ = Command::new("gsettings")
            .args([
                "set",
                "org.gnome.desktop.interface",
                "color-scheme",
                color_scheme,
            ])
            .output();
        let _ = Command::new("gsettings")
            .args([
                "set",
                "org.gnome.desktop.interface",
                "gtk-theme",
                theme_name,
            ])
            .output();
        let _ = Command::new("gsettings")
            .args([
                "set",
                "org.gnome.desktop.interface",
                "icon-theme",
                icon_name,
            ])
            .output();
    }
    Ok(true)
}

#[tauri::command]
fn set_native_workspace(index: u32) -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    {
        let idx_str = index.to_string();
        let _ = Command::new("wmctrl")
            .args(["-s", &idx_str])
            .output()
            .or_else(|_| {
                Command::new("xdotool")
                    .args(["set_desktop", &idx_str])
                    .output()
            });
    }
    Ok(true)
}

fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

// ----------------------------------------------------------------------------
// 1. SES AYGITLARI VE ÇIKIŞ SEÇİCİ (PULSEAUDIO / PIPEWIRE SINKS & SOURCES)
// ----------------------------------------------------------------------------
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
fn get_audio_devices() -> Result<AudioDevicesResult, String> {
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
}

#[tauri::command]
fn set_default_audio_device(
    kind: Option<String>,
    deviceName: Option<String>,
    name: Option<String>,
    isSink: Option<bool>,
) -> Result<bool, String> {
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
        Ok(true)
    }
}

// ----------------------------------------------------------------------------
// 2. BLUETOOTH YÖNETİCİSİ (BLUEZ D-BUS & CLI)
// ----------------------------------------------------------------------------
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
fn get_bluetooth_status() -> Result<BluetoothStatusResult, String> {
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
}

#[tauri::command]
fn toggle_bluetooth(powered: Option<bool>, enable: Option<bool>) -> Result<bool, String> {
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
        let bt_ok = bt_out.as_ref().map(|o| {
            let txt = format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            )
            .to_lowercase();
            o.status.success() && !txt.contains("no default controller")
        }).unwrap_or(false);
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
}

#[tauri::command]
fn scan_bluetooth(enable: Option<bool>) -> Result<bool, String> {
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
}

#[tauri::command]
fn connect_bluetooth_device(address: String) -> Result<String, String> {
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
}

#[tauri::command]
fn disconnect_bluetooth_device(address: String) -> Result<String, String> {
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
}

// ----------------------------------------------------------------------------
// 3. EVRENSEL SPOTLIGHT ARAMASI (FAST FILE SEARCH)
// ----------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpotlightSearchResult {
    pub name: String,
    pub path: String,
    pub ext: String,
    pub is_dir: bool,
    pub size_str: String,
}

#[tauri::command]
async fn spotlight_search_files(query: String) -> Result<Vec<SpotlightSearchResult>, String> {
    let clean_q = query.trim();
    if clean_q.is_empty() {
        return Ok(Vec::new());
    }

    let mut results = Vec::new();
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
    let search_roots = [
        home.join("Masaüstü"),
        home.join("Belgeler"),
        home.join("İndirilenler"),
        home.join("Resimler"),
        home.join("Müzik"),
        home.join("Videolar"),
        home.clone(),
    ];

    let q_lower = clean_q.to_lowercase();
    for root in &search_roots {
        if !root.exists() {
            continue;
        }
        if let Ok(entries) = fs::read_dir(root) {
            for entry in entries.flatten() {
                if results.len() >= 20 {
                    break;
                }
                let path = entry.path();
                let fname = entry.file_name().to_string_lossy().to_string();
                if fname.starts_with('.') {
                    continue;
                }
                if fname.to_lowercase().contains(&q_lower) {
                    let is_dir = path.is_dir();
                    let ext = path
                        .extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    let size_str = if is_dir {
                        "Klasör".to_string()
                    } else {
                        format_file_size(size)
                    };

                    if !results
                        .iter()
                        .any(|r: &SpotlightSearchResult| r.path == path.to_string_lossy().as_ref())
                    {
                        results.push(SpotlightSearchResult {
                            name: fname,
                            path: path.to_string_lossy().to_string(),
                            ext,
                            is_dir,
                            size_str,
                        });
                    }
                }
            }
        }
        if results.len() >= 20 {
            break;
        }
    }

    Ok(results)
}

// ----------------------------------------------------------------------------
// 4. MASAÜSTÜ BİLDİRİM SUNUCUSU VE GEÇMİŞİ (DESKTOP NOTIFICATIONS)
// ----------------------------------------------------------------------------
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
fn get_system_notifications() -> Result<Vec<DesktopNotificationItem>, String> {
    let mut list = Vec::new();
    let path = Path::new("/tmp/ayaz-notifications.jsonl");
    if path.exists() {
        if let Ok(content) = fs::read_to_string(path) {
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
fn mark_notifications_read() -> Result<bool, String> {
    let path = Path::new("/tmp/ayaz-notifications.jsonl");
    if !path.exists() {
        return Ok(true);
    }
    let content = match fs::read_to_string(path) {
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
    let _ = fs::write(path, lines_out.join("\n"));
    Ok(true)
}

#[tauri::command]
fn send_desktop_notification(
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
        if let Ok(mut f) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("/tmp/ayaz-notifications.jsonl")
        {
            let _ = writeln!(f, "{}", json);
        }
    }
    Ok(true)
}

#[tauri::command]
fn clear_system_notifications() -> Result<bool, String> {
    let path = Path::new("/tmp/ayaz-notifications.jsonl");
    if path.exists() {
        let _ = fs::write(path, "");
    }
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("dunstctl").args(["history-clear"]).output();
        let _ = Command::new("dunstctl").args(["close-all"]).output();
    }
    Ok(true)
}

// ----------------------------------------------------------------------------
// 4b. SİSTEM KULLANICI YÖNETİMİ (USER MANAGEMENT)
// Kullanıcı listesi/ekleme/kaldırma yalnızca doğrulanmış Tauri komutları
// üzerinden yapılır; terminal beyaz listesi bu işlemleri sunmaz.
// ----------------------------------------------------------------------------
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
fn list_system_users() -> Result<Vec<SystemUserEntry>, String> {
    Ok(parse_system_users())
}

#[tauri::command]
fn system_user_info(username: Option<String>) -> Result<SystemUserEntry, String> {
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
fn system_user_add(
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
fn system_user_remove(username: String) -> Result<String, String> {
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

// ----------------------------------------------------------------------------
// 4c. SİSTEM GÜNCELLEME (APT UPDATE / UPGRADE)
// Ayarlar > Güncelleyici düğmeleri terminal beyaz listesi yerine bu onaylı
// komutu çağırır; kök yetkisi root_command ile sağlanır.
// ----------------------------------------------------------------------------
#[tauri::command]
async fn system_update_apt(do_upgrade: Option<bool>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut combined = String::new();
        let helper = "/usr/local/bin/ayaz-pkg-helper";
        let use_helper = Path::new(helper).exists();
        let out = if use_helper {
            root_command(helper, &["apt-update"])
        } else {
            root_command("apt-get", &["update"])
        }
        .map_err(|e| format!("apt-get update çalıştırılamadı: {}", e))?;
        combined.push_str(&String::from_utf8_lossy(&out.stdout));
        combined.push_str(&String::from_utf8_lossy(&out.stderr));
        if !out.status.success() {
            return Err(combined.trim().to_string());
        }
        if do_upgrade.unwrap_or(false) {
            let up = if use_helper {
                root_command(helper, &["apt-upgrade"])
            } else {
                root_command("apt-get", &["upgrade", "-y", "--no-install-recommends"])
            }
            .map_err(|e| format!("apt-get upgrade çalıştırılamadı: {}", e))?;
            combined.push_str(&String::from_utf8_lossy(&up.stdout));
            combined.push_str(&String::from_utf8_lossy(&up.stderr));
            if !up.status.success() {
                return Err(combined.trim().to_string());
            }
        }
        Ok(combined.trim_end().to_string())
    })
    .await
    .map_err(|e| format!("Güncelleme yürütülemedi: {}", e))?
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

#[tauri::command]
async fn get_mpris_status(player: Option<String>) -> Result<MprisStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let format = format!(
                "{{{{playerName}}}}{0}{{{{status}}}}{0}{{{{title}}}}{0}{{{{artist}}}}{0}{{{{album}}}}{0}{{{{mpris:artUrl}}}}{0}{{{{position}}}}{0}{{{{mpris:length}}}}",
                MPRIS_SEP
            );
            let out = Command::new("timeout")
                .args([
                    "1.5",
                    "playerctl",
                    "-a",
                    "metadata",
                    "--format",
                    format.as_str(),
                ])
                .output();
            if let Ok(o) = out {
                if o.status.success() {
                    let stdout = String::from_utf8_lossy(&o.stdout);
                    let mut parsed: Vec<MprisStatus> = Vec::new();
                    for line in stdout.lines() {
                        let parts: Vec<&str> = line.split(MPRIS_SEP).collect();
                        if parts.len() < 8 {
                            continue;
                        }
                        let player_name = parts[0].trim().to_string();
                        if player_name.is_empty() {
                            continue;
                        }
                        let playback_status = parts[1].trim().to_string();
                        let title = parts[2].trim().to_string();
                        let artist = parts[3].trim().to_string();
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
                            art_url: parts[5].trim().to_string(),
                            position_sec: mpris_micros_to_sec(parts[6]),
                            length_sec: mpris_micros_to_sec(parts[7]),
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
async fn send_mpris_command(command: String, player: Option<String>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let sub = match command.as_str() {
                "play-pause" => "play-pause",
                "play" => "play",
                "pause" => "pause",
                "next" => "next",
                "previous" => "previous",
                "stop" => "stop",
                _ => return Err("Geçersiz MPRIS komutu".into()),
            };

            let target = player.unwrap_or_default().trim().to_string();
            if !target.is_empty()
                && (target.len() > 128
                    || !target
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':')))
            {
                return Err("Geçersiz oynatıcı adı".to_string());
            }

            let res = if target.is_empty() {
                Command::new("timeout")
                    .args(["2.0", "playerctl", sub])
                    .output()
            } else {
                Command::new("timeout")
                    .args(["2.0", "playerctl", "-p", &target, sub])
                    .output()
            };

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
            let _ = (command, player);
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
fn get_tray_items() -> Result<Vec<TrayItemInfo>, String> {
    let mut items = Vec::new();
    let tray_file = Path::new("/tmp/ayaz-tray-items.json");
    if tray_file.exists() {
        if let Ok(content) = fs::read_to_string(tray_file) {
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
fn activate_tray_item(service: String) -> Result<String, String> {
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
fn context_menu_tray_item(service: String) -> Result<String, String> {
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

#[derive(Serialize, Deserialize, Clone)]
pub struct OpenWithAppInfo {
    pub id: String,
    pub name: String,
    pub exec: String,
    pub icon: String,
    pub is_default: bool,
}

#[tauri::command]
fn get_open_with_apps(file_path: String) -> Result<Vec<OpenWithAppInfo>, String> {
    let mut apps = Vec::new();
    let p = Path::new(&file_path);
    if !p.exists() {
        return Err("Dosya bulunamadı".into());
    }

    #[cfg(target_os = "linux")]
    {
        let mime_out = Command::new("xdg-mime")
            .args(["query", "filetype", &file_path])
            .output();
        let mime_type = match mime_out {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
            _ => String::new(),
        };

        let def_app_out = Command::new("xdg-mime")
            .args(["query", "default", &mime_type])
            .output();
        let def_app = match def_app_out {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
            _ => String::new(),
        };

        let app_dirs = ["/usr/share/applications", "/usr/local/share/applications"];

        for d in app_dirs {
            let dir_path = Path::new(d);
            if let Ok(entries) = fs::read_dir(dir_path) {
                for entry in entries.flatten() {
                    let ep = entry.path();
                    if ep.extension().and_then(|s| s.to_str()) == Some("desktop") {
                        if let Ok(content) = fs::read_to_string(&ep) {
                            let matches_mime = if !mime_type.is_empty() {
                                content
                                    .lines()
                                    .any(|l| l.starts_with("MimeType=") && l.contains(&mime_type))
                            } else {
                                false
                            };

                            let file_name = ep
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_string();
                            let is_default = !def_app.is_empty() && file_name == def_app;

                            if matches_mime || is_default {
                                let mut name = String::new();
                                let mut exec = String::new();
                                let mut icon = String::new();
                                let mut nodisplay = false;

                                for l in content.lines() {
                                    if l.starts_with("Name=") && name.is_empty() {
                                        name = l.trim_start_matches("Name=").to_string();
                                    } else if l.starts_with("Exec=") && exec.is_empty() {
                                        exec = l.trim_start_matches("Exec=").to_string();
                                        exec = exec
                                            .replace("%f", "")
                                            .replace("%F", "")
                                            .replace("%u", "")
                                            .replace("%U", "")
                                            .trim()
                                            .to_string();
                                    } else if l.starts_with("Icon=") && icon.is_empty() {
                                        icon = l.trim_start_matches("Icon=").to_string();
                                    } else if l == "NoDisplay=true" {
                                        nodisplay = true;
                                    }
                                }

                                if !nodisplay && !name.is_empty() && !exec.is_empty() {
                                    apps.push(OpenWithAppInfo {
                                        id: file_name,
                                        name,
                                        exec,
                                        icon,
                                        is_default,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(apps)
}

#[tauri::command]
fn set_desktop_wallpaper(file_path: String) -> Result<String, String> {
    // Yalnızca dosya adı gelirse (ör. tema paketinden 'wallpaper-nordic.svg'),
    // bilinen kurulum dizinlerinde çöz; böylece Ayaz arayüzüne gömülü duvar
    // kağıtları sistem duvar kağıdına da uygulanabilir.
    let mut resolved = PathBuf::from(&file_path);
    if !resolved.exists() {
        let name = Path::new(&file_path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if !name.is_empty() {
            let mut candidates: Vec<PathBuf> = vec![
                PathBuf::from("/usr/share/ayaz").join(&name),
                PathBuf::from("/usr/local/share/ayaz").join(&name),
            ];
            if let Ok(cwd) = std::env::current_dir() {
                candidates.push(cwd.join(&name));
                if let Some(parent) = cwd.parent() {
                    candidates.push(parent.join("src").join(&name));
                }
            }
            if let Some(home) = dirs::home_dir() {
                candidates.push(home.join("src").join(&name));
            }
            if let Some(found) = candidates.into_iter().find(|c| c.exists()) {
                resolved = found;
            }
        }
    }
    if !resolved.exists() {
        return Err("Duvar kağıdı görseli bulunamadı".into());
    }
    let resolved_str = resolved.to_string_lossy().to_string();

    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("feh")
            .args(["--bg-fill", &resolved_str])
            .output();
        let _ = Command::new("xwallpaper")
            .args(["--zoom", &resolved_str])
            .output();

        if let Ok(home) = std::env::var("HOME") {
            let conf_dir = Path::new(&home).join(".config/ankora");
            let _ = fs::create_dir_all(&conf_dir);
            let _ = fs::write(conf_dir.join("wallpaper"), &resolved_str);
        }
    }
    Ok("Duvar kağıdı uygulandı".into())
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
fn get_usb_flash_targets() -> Result<Vec<UsbDiskInfo>, String> {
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
fn flash_iso_to_usb(iso_path: String, target_device: String) -> Result<String, String> {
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
fn get_flash_progress() -> Result<FlashProgress, String> {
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
fn format_usb_drive(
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

#[tauri::command]
fn report_console(level: Option<String>, message: Option<String>) -> Result<bool, String> {
    let lvl = level.unwrap_or_else(|| "info".to_string());
    let msg = message.unwrap_or_default();
    if lvl == "error" && !msg.is_empty() {
        eprintln!("[JS:{}] {}", lvl, msg);
    }
    Ok(true)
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

// Kurtarma noktası yardımcısı: root-owned ayaz-pkg-helper (ankora-updater
// sudoers NOPASSWD). /var/backups altındaki TÜM yazımlar bu betikle yapılır;
// masaüstü oturumunun doğrudan yazması "Permission denied" üretiyordu.
pub const SNAP_HELPER: &str = "/usr/local/bin/ayaz-pkg-helper";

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
fn create_system_snapshot(name: String, description: String) -> Result<SystemSnapshotInfo, String> {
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
fn list_system_snapshots() -> Result<Vec<SystemSnapshotInfo>, String> {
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
fn restore_system_snapshot(snapshot_id: String) -> Result<String, String> {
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
fn delete_system_snapshot(snapshot_id: String) -> Result<String, String> {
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

#[tauri::command]
fn get_render_mode() -> String {
    std::env::var("ANKORA_RENDER_MODE").unwrap_or_else(|_| "gpu".to_string())
}

fn configure_render_environment() {
    // DİKKAT: WebKitGTK 2.42+ sürümlerinde WEBKIT_DISABLE_COMPOSITING_MODE siyah ekrana yol açar.
    std::env::set_var("GDK_BACKEND", "x11");
    std::env::set_var("GTK_CSD", "0");
    // JavaScriptCore ağır 4. kademe FTL JIT iş parçacığı havuzunu kapatarak ~80-120 MB RAM azaltır.
    if std::env::var("JSC_useFTLJIT").is_err() {
        std::env::set_var("JSC_useFTLJIT", "0");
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

// ============================================================================
// EKOSİSTEM VE UYUMLULUK YARDIMCILARI (WEB MAĞAZASI, KDE CONNECT, OYUN MERKEZİ)
// ============================================================================

fn is_valid_webapp_slug(slug: &str) -> bool {
    let t = slug.trim();
    (1..=48).contains(&t.len())
        && t.bytes()
            .next()
            .map(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            .unwrap_or(false)
        && t.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn sanitize_webapp_slug(name: &str, url: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    let source = if name.trim().is_empty() { url } else { name };
    for ch in source.chars() {
        let mapped = match ch {
            'ç' | 'Ç' => 'c',
            'ğ' | 'Ğ' => 'g',
            'ı' | 'İ' => 'i',
            'ö' | 'Ö' => 'o',
            'ş' | 'Ş' => 's',
            'ü' | 'Ü' => 'u',
            c if c.is_ascii_alphanumeric() => c.to_ascii_lowercase(),
            _ => {
                if !out.is_empty() && !prev_dash {
                    out.push('-');
                    prev_dash = true;
                }
                continue;
            }
        };
        out.push(mapped);
        prev_dash = false;
        if out.len() >= 40 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if is_valid_webapp_slug(&trimmed) {
        trimmed
    } else {
        let hash = Sha256::digest(url.as_bytes());
        format!("webapp-{:02x}{:02x}{:02x}", hash[0], hash[1], hash[2])
    }
}

fn validate_webapp_url(raw: &str) -> Result<String, String> {
    let clean = raw.trim();
    if clean.is_empty() || clean.len() > 1024 {
        return Err("Web adresi geçersiz uzunlukta.".to_string());
    }
    if clean
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '\\'))
    {
        return Err("Web adresi geçersiz karakterler içeriyor.".to_string());
    }
    let parsed = Url::parse(clean).map_err(|_| "Geçerli bir http/https web adresi girin.".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") || !parsed.has_host() {
        return Err("Yalnızca http:// veya https:// adresleri kurulabilir.".to_string());
    }
    Ok(parsed.to_string())
}

fn is_valid_kdeconnect_id(id: &str) -> bool {
    let t = id.trim();
    (4..=128).contains(&t.len())
        && t.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b':'))
}

#[cfg(target_os = "linux")]
fn which_exists(bin: &str) -> bool {
    Command::new("which")
        .arg(bin)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn webapp_paths() -> Result<(PathBuf, PathBuf, PathBuf, PathBuf), String> {
    let home = dirs::home_dir().ok_or_else(|| "Kullanıcı ev dizini bulunamadı.".to_string())?;
    let data = dirs::data_dir().unwrap_or_else(|| home.join(".local/share"));
    let apps_dir = data.join("applications");
    let base_dir = data.join("ankora-webapps");
    let icons_dir = base_dir.join("icons");
    let desktop_dir = resolve_user_desktop_dir(&home);
    let _ = base_dir;
    Ok((apps_dir, icons_dir, data.join("ankora-webapps"), desktop_dir))
}

#[cfg(target_os = "linux")]
fn available_webapp_engines() -> Vec<&'static str> {
    let candidates = [
        "brave-browser",
        "chromium",
        "google-chrome",
        "firefox-esr",
        "firefox",
        "xdg-open",
    ];
    candidates
        .iter()
        .copied()
        .filter(|b| which_exists(b))
        .collect()
}

#[cfg(target_os = "linux")]
fn resolve_webapp_engine(preferred: Option<&str>) -> &'static str {
    let engines = available_webapp_engines();
    if let Some(req) = preferred.map(str::trim) {
        if let Some(&found) = engines.iter().find(|&&e| e == req) {
            return found;
        }
    }
    engines.first().copied().unwrap_or("xdg-open")
}

#[cfg(target_os = "linux")]
fn xml_escape_short(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            '\'' => "&#39;".to_string(),
            other => other.to_string(),
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn write_webapp_svg_icon(icons_dir: &Path, slug: &str, name: &str) -> PathBuf {
    let _ = fs::create_dir_all(icons_dir);
    let icon_path = icons_dir.join(format!("{}.svg", slug));
    let palette = [
        "#e1306c", "#2563eb", "#059669", "#d97706", "#7c3aed", "#0284c7", "#dc2626", "#0f766e",
    ];
    let hash = Sha256::digest(slug.as_bytes());
    let bg = palette[(hash[0] as usize) % palette.len()];
    let mut letters: String = name
        .split_whitespace()
        .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .collect::<String>()
        .to_uppercase();
    if letters.is_empty() {
        letters = "WA".to_string();
    }
    let font_size = if letters.chars().count() >= 2 { 24 } else { 28 };
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"64\" viewBox=\"0 0 64 64\">\n  <rect x=\"4\" y=\"4\" width=\"56\" height=\"56\" rx=\"14\" fill=\"{}\"/>\n  <text x=\"32\" y=\"39\" text-anchor=\"middle\" font-family=\"sans-serif\" font-size=\"{}\" font-weight=\"700\" fill=\"#ffffff\">{}</text>\n</svg>\n",
        bg,
        font_size,
        xml_escape_short(&letters)
    );
    let _ = fs::write(&icon_path, svg);
    icon_path
}

#[tauri::command]
async fn webapp_list() -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let engines = available_webapp_engines();
            let default_engine = resolve_webapp_engine(None);
            let (apps_dir, _, _, desktop_dir) = webapp_paths()?;
            let mut apps: Vec<serde_json::Value> = Vec::new();
            if let Ok(entries) = fs::read_dir(&apps_dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    if !fname.starts_with("ankora-webapp-") || !fname.ends_with(".desktop") {
                        continue;
                    }
                    let Ok(content) = fs::read_to_string(&path) else {
                        continue;
                    };
                    let mut name = String::new();
                    let mut slug = fname
                        .trim_start_matches("ankora-webapp-")
                        .trim_end_matches(".desktop")
                        .to_string();
                    let mut url = String::new();
                    let mut category = "Diğer".to_string();
                    let mut engine = default_engine.to_string();
                    let mut icon_path = String::new();
                    for line in content.lines() {
                        let l = line.trim();
                        if let Some(v) = l.strip_prefix("Name=") {
                            name = v.trim().to_string();
                        } else if let Some(v) = l.strip_prefix("Icon=") {
                            icon_path = v.trim().to_string();
                        } else if let Some(v) = l.strip_prefix("X-Ankora-WebApp-Slug=") {
                            if is_valid_webapp_slug(v.trim()) {
                                slug = v.trim().to_string();
                            }
                        } else if let Some(v) = l.strip_prefix("X-Ankora-WebApp-Url=") {
                            url = v.trim().to_string();
                        } else if let Some(v) = l.strip_prefix("X-Ankora-WebApp-Category=") {
                            category = v.trim().to_string();
                        } else if let Some(v) = l.strip_prefix("X-Ankora-WebApp-Engine=") {
                            engine = v.trim().to_string();
                        }
                    }
                    if is_valid_webapp_slug(&slug) && !url.is_empty() {
                        let desktop_shortcut =
                            desktop_dir.join(format!("ankora-webapp-{}.desktop", slug)).exists();
                        apps.push(serde_json::json!({
                            "slug": slug,
                            "name": if name.is_empty() { slug.clone() } else { name },
                            "url": url,
                            "category": category,
                            "engine": engine,
                            "icon_path": icon_path,
                            "desktop_shortcut": desktop_shortcut
                        }));
                    }
                }
            }
            apps.sort_by(|a, b| {
                a.get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .cmp(b.get("name").and_then(|v| v.as_str()).unwrap_or(""))
            });
            Ok(serde_json::json!({
                "available_engines": engines,
                "default_engine": default_engine,
                "apps": apps,
                "demo": false
            }))
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(serde_json::json!({
                "available_engines": ["brave-browser", "chromium", "firefox-esr"],
                "default_engine": "brave-browser",
                "apps": [],
                "demo": true
            }))
        }
    })
    .await
    .map_err(|e| format!("WebApp listesi okunamadı: {}", e))?
}

#[tauri::command]
async fn webapp_install(
    name: String,
    url: String,
    category: String,
    engine: Option<String>,
    isolated: Option<bool>,
    add_desktop: Option<bool>,
) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let clean_name = name.trim().to_string();
        if clean_name.is_empty()
            || clean_name.chars().count() > 64
            || clean_name.chars().any(|c| c.is_control())
        {
            return Err("Uygulama adı 1-64 karakter arasında olmalıdır.".to_string());
        }
        let valid_url = validate_webapp_url(&url)?;
        let slug = sanitize_webapp_slug(&clean_name, &valid_url);
        let clean_cat = category.trim();
        let safe_cat = if clean_cat.is_empty() || clean_cat.chars().any(|c| c.is_control()) {
            "Web".to_string()
        } else {
            clean_cat.chars().take(32).collect()
        };

        #[cfg(target_os = "linux")]
        {
            let (apps_dir, icons_dir, base_dir, desktop_dir) = webapp_paths()?;
            let _ = fs::create_dir_all(&apps_dir);
            let _ = fs::create_dir_all(&icons_dir);
            let selected_engine = resolve_webapp_engine(engine.as_deref());
            let use_isolated = isolated.unwrap_or(true);
            let profile_dir = base_dir.join(&slug);
            if use_isolated {
                let _ = fs::create_dir_all(&profile_dir);
            }
            let icon_path = write_webapp_svg_icon(&icons_dir, &slug, &clean_name);
            let desktop_escaped_url = valid_url.replace('%', "%%");
            let is_chromium_like = matches!(
                selected_engine,
                "brave-browser" | "chromium" | "google-chrome"
            );
            let exec_line = if is_chromium_like {
                if use_isolated {
                    format!(
                        "{} --app={} --class=AnkoraWebApp-{} --user-data-dir=\"{}\"",
                        selected_engine,
                        desktop_escaped_url,
                        slug,
                        profile_dir.to_string_lossy().replace('"', "")
                    )
                } else {
                    format!(
                        "{} --app={} --class=AnkoraWebApp-{}",
                        selected_engine, desktop_escaped_url, slug
                    )
                }
            } else if matches!(selected_engine, "firefox-esr" | "firefox") {
                format!("{} --new-window {}", selected_engine, desktop_escaped_url)
            } else {
                format!("{} {}", selected_engine, desktop_escaped_url)
            };

            let desktop_contents = format!(
                "[Desktop Entry]\nType=Application\nVersion=1.0\nName={}\nComment=Ankora Web Mağazası WebApp ({})\nExec={}\nIcon={}\nTerminal=false\nCategories=Network;WebBrowser;\nStartupNotify=true\nStartupWMClass=AnkoraWebApp-{}\nX-Ankora-WebApp-Slug={}\nX-Ankora-WebApp-Url={}\nX-Ankora-WebApp-Category={}\nX-Ankora-WebApp-Engine={}\nX-Ankora-WebApp-Isolated={}\n",
                clean_name,
                safe_cat,
                exec_line,
                icon_path.to_string_lossy(),
                slug,
                slug,
                valid_url,
                safe_cat,
                selected_engine,
                use_isolated
            );

            let desktop_file = apps_dir.join(format!("ankora-webapp-{}.desktop", slug));
            fs::write(&desktop_file, &desktop_contents)
                .map_err(|e| format!("WebApp kaydı yazılamadı: {}", e))?;

            let mut desktop_shortcut = false;
            if add_desktop.unwrap_or(false) {
                let _ = fs::create_dir_all(&desktop_dir);
                let desk_target = desktop_dir.join(format!("ankora-webapp-{}.desktop", slug));
                if fs::write(&desk_target, &desktop_contents).is_ok() {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = fs::set_permissions(&desk_target, fs::Permissions::from_mode(0o755));
                    }
                    desktop_shortcut = true;
                }
            }
            let _ = Command::new("update-desktop-database")
                .arg(&apps_dir)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();

            Ok(serde_json::json!({
                "slug": slug,
                "name": clean_name,
                "url": valid_url,
                "category": safe_cat,
                "engine": selected_engine,
                "icon_path": icon_path.to_string_lossy().to_string(),
                "desktop_shortcut": desktop_shortcut
            }))
        }
        #[cfg(not(target_os = "linux"))]
        {
            let eng = engine.unwrap_or_else(|| "brave-browser".to_string());
            let _ = isolated;
            Ok(serde_json::json!({
                "slug": slug,
                "name": clean_name,
                "url": valid_url,
                "category": safe_cat,
                "engine": eng,
                "icon_path": "",
                "desktop_shortcut": add_desktop.unwrap_or(false),
                "demo": true
            }))
        }
    })
    .await
    .map_err(|e| format!("WebApp kurulumu başarısız: {}", e))?
}

#[tauri::command]
async fn webapp_remove(slug: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let clean_slug = slug.trim().to_string();
        if !is_valid_webapp_slug(&clean_slug) {
            return Err("Geçersiz WebApp kimliği.".to_string());
        }
        #[cfg(target_os = "linux")]
        {
            let (apps_dir, icons_dir, base_dir, desktop_dir) = webapp_paths()?;
            let _ = fs::remove_file(apps_dir.join(format!("ankora-webapp-{}.desktop", clean_slug)));
            let _ = fs::remove_file(desktop_dir.join(format!("ankora-webapp-{}.desktop", clean_slug)));
            let _ = fs::remove_file(icons_dir.join(format!("{}.svg", clean_slug)));
            let profile_dir = base_dir.join(&clean_slug);
            if profile_dir.exists() {
                let _ = fs::remove_dir_all(&profile_dir);
            }
            let _ = Command::new("update-desktop-database")
                .arg(&apps_dir)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            Ok(format!("{} WebApp sistemden kaldırıldı.", clean_slug))
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(format!("{} WebApp kaldırıldı (önizleme).", clean_slug))
        }
    })
    .await
    .map_err(|e| format!("WebApp kaldırma hatası: {}", e))?
}

#[tauri::command]
async fn webapp_launch(slug: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let clean_slug = slug.trim().to_string();
        if !is_valid_webapp_slug(&clean_slug) {
            return Err("Geçersiz WebApp kimliği.".to_string());
        }
        #[cfg(target_os = "linux")]
        {
            let (apps_dir, _, base_dir, _) = webapp_paths()?;
            let desktop_file = apps_dir.join(format!("ankora-webapp-{}.desktop", clean_slug));
            let content = fs::read_to_string(&desktop_file)
                .map_err(|_| "Bu WebApp henüz kurulmamış veya .desktop dosyası eksik.".to_string())?;
            let mut target_url = String::new();
            let mut engine_pref: Option<String> = None;
            let mut use_isolated = true;
            for line in content.lines() {
                let l = line.trim();
                if let Some(v) = l.strip_prefix("X-Ankora-WebApp-Url=") {
                    target_url = v.trim().to_string();
                } else if let Some(v) = l.strip_prefix("X-Ankora-WebApp-Engine=") {
                    engine_pref = Some(v.trim().to_string());
                } else if let Some(v) = l.strip_prefix("X-Ankora-WebApp-Isolated=") {
                    use_isolated = v.trim() != "false";
                }
            }
            let valid_url = validate_webapp_url(&target_url)?;
            let engine = resolve_webapp_engine(engine_pref.as_deref());
            let mut cmd = Command::new(engine);
            if matches!(engine, "brave-browser" | "chromium" | "google-chrome") {
                cmd.arg(format!("--app={}", valid_url));
                cmd.arg(format!("--class=AnkoraWebApp-{}", clean_slug));
                if use_isolated {
                    let profile_dir = base_dir.join(&clean_slug);
                    let _ = fs::create_dir_all(&profile_dir);
                    cmd.arg(format!("--user-data-dir={}", profile_dir.to_string_lossy()));
                }
            } else if matches!(engine, "firefox-esr" | "firefox") {
                cmd.args(["--new-window", valid_url.as_str()]);
            } else {
                cmd.arg(valid_url.as_str());
            }
            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            spawn_reaped(&mut cmd).map_err(|e| format!("WebApp başlatılamadı: {}", e))?;
            Ok(format!("{} başlatıldı.", clean_slug))
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(format!("{} önizleme modunda açıldı.", clean_slug))
        }
    })
    .await
    .map_err(|e| format!("WebApp başlatma hatası: {}", e))?
}

#[tauri::command]
async fn phone_connect_status() -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let installed =
                which_exists("kdeconnect-cli") || is_deb_package_installed("kdeconnect");
            if !installed {
                return Ok(serde_json::json!({
                    "installed": false,
                    "daemon_running": false,
                    "devices": [],
                    "demo": false
                }));
            }
            let mut daemon_running = Command::new("pgrep")
                .args(["-x", "kdeconnectd"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !daemon_running {
                for cand in [
                    "kdeconnectd",
                    "/usr/lib/x86_64-linux-gnu/libexec/kdeconnectd",
                    "/usr/libexec/kdeconnectd",
                ] {
                    if Command::new(cand)
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .is_ok()
                    {
                        daemon_running = true;
                        break;
                    }
                }
            }
            let mut paired_ids = std::collections::HashSet::new();
            let mut devices: Vec<serde_json::Value> = Vec::new();
            let mut seen_ids = std::collections::HashSet::new();

            if let Ok(out) = Command::new("kdeconnect-cli")
                .args(["-l", "--id-name-only"])
                .output()
            {
                if out.status.success() {
                    for line in String::from_utf8_lossy(&out.stdout).lines() {
                        if let Some((id, _name)) = line.trim().split_once(char::is_whitespace) {
                            if is_valid_kdeconnect_id(id) {
                                paired_ids.insert(id.trim().to_string());
                            }
                        }
                    }
                }
            }
            if let Ok(out) = Command::new("kdeconnect-cli")
                .args(["-a", "--id-name-only"])
                .output()
            {
                if out.status.success() {
                    for line in String::from_utf8_lossy(&out.stdout).lines() {
                        if let Some((id, name)) = line.trim().split_once(char::is_whitespace) {
                            let clean_id = id.trim().to_string();
                            if is_valid_kdeconnect_id(&clean_id) && seen_ids.insert(clean_id.clone())
                            {
                                let paired = paired_ids.contains(&clean_id);
                                devices.push(serde_json::json!({
                                    "id": clean_id,
                                    "name": name.trim(),
                                    "reachable": true,
                                    "paired": paired
                                }));
                            }
                        }
                    }
                }
            }
            if let Ok(out) = Command::new("kdeconnect-cli")
                .args(["-l", "--id-name-only"])
                .output()
            {
                if out.status.success() {
                    for line in String::from_utf8_lossy(&out.stdout).lines() {
                        if let Some((id, name)) = line.trim().split_once(char::is_whitespace) {
                            let clean_id = id.trim().to_string();
                            if is_valid_kdeconnect_id(&clean_id) && seen_ids.insert(clean_id.clone())
                            {
                                devices.push(serde_json::json!({
                                    "id": clean_id,
                                    "name": name.trim(),
                                    "reachable": false,
                                    "paired": true
                                }));
                            }
                        }
                    }
                }
            }
            Ok(serde_json::json!({
                "installed": true,
                "daemon_running": daemon_running,
                "devices": devices,
                "demo": false
            }))
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(serde_json::json!({
                "installed": false,
                "daemon_running": false,
                "devices": [],
                "demo": true
            }))
        }
    })
    .await
    .map_err(|e| format!("Telefon Bağlantısı durum hatası: {}", e))?
}

#[tauri::command]
async fn phone_connect_setup() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            install_deb_package_inner("kdeconnect".to_string(), true)?;
            for cand in [
                "kdeconnectd",
                "/usr/lib/x86_64-linux-gnu/libexec/kdeconnectd",
                "/usr/libexec/kdeconnectd",
            ] {
                if Command::new(cand)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .is_ok()
                {
                    break;
                }
            }
            Ok("KDE Connect kuruldu ve telefon eşleştirme servisi başlatıldı.".to_string())
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok("KDE Connect önizleme modunda hazır.".to_string())
        }
    })
    .await
    .map_err(|e| format!("KDE Connect kurulum hatası: {}", e))?
}

#[tauri::command]
async fn phone_connect_action(
    action: String,
    device_id: Option<String>,
    payload: Option<String>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let act = action.trim().to_string();
        if !matches!(
            act.as_str(),
            "refresh" | "pair" | "unpair" | "ping" | "ring" | "send-clipboard" | "send-text" | "send-file"
        ) {
            return Err("Geçersiz Telefon Bağlantısı komutu.".to_string());
        }
        #[cfg(target_os = "linux")]
        {
            if !which_exists("kdeconnect-cli") {
                return Err("KDE Connect kurulu değil. Önce tek tıkla kurun.".to_string());
            }
            if act == "refresh" {
                let _ = Command::new("kdeconnect-cli").arg("--refresh").output();
                return Ok("Ağdaki cihazlar yenilendi.".to_string());
            }
            let dev = device_id.unwrap_or_default().trim().to_string();
            if !is_valid_kdeconnect_id(&dev) {
                return Err("Geçersiz cihaz kimliği.".to_string());
            }
            let mut cmd = Command::new("kdeconnect-cli");
            cmd.args(["-d", dev.as_str()]);
            match act.as_str() {
                "pair" => {
                    cmd.arg("--pair");
                }
                "unpair" => {
                    cmd.arg("--unpair");
                }
                "ping" => {
                    cmd.args(["--ping-msg", "Ankora Linux masaüstünden test bildirimi"]);
                }
                "ring" => {
                    cmd.arg("--ring");
                }
                "send-clipboard" => {
                    cmd.arg("--send-clipboard");
                }
                "send-text" => {
                    let msg = payload.unwrap_or_default().trim().to_string();
                    if msg.is_empty() || msg.len() > 512 {
                        return Err("Gönderilecek metin 1-512 karakter arasında olmalıdır.".to_string());
                    }
                    cmd.args(["--share-text", msg.as_str()]);
                }
                "send-file" => {
                    let fp = payload.unwrap_or_default().trim().to_string();
                    if fp.is_empty() || fp.contains('\n') || fp.contains('\r') {
                        return Err("Geçersiz dosya yolu.".to_string());
                    }
                    let p = Path::new(&fp);
                    if !p.exists() || !p.is_file() {
                        return Err("Gönderilecek dosya bulunamadı.".to_string());
                    }
                    cmd.args(["--share", fp.as_str()]);
                }
                _ => return Err("Desteklenmeyen eylem.".to_string()),
            }
            let out = cmd
                .output()
                .map_err(|e| format!("kdeconnect-cli çalıştırılamadı: {}", e))?;
            if out.status.success() {
                Ok(format!("Telefon işlemi ({}) tamamlandı.", act))
            } else {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                Err(if err.is_empty() { stdout } else { err })
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (device_id, payload);
            Ok(format!("Telefon işlemi ({}) önizleme modunda çalıştırıldı.", act))
        }
    })
    .await
    .map_err(|e| format!("Telefon Bağlantısı işlem hatası: {}", e))?
}

#[tauri::command]
async fn gaming_hub_status() -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let fp_out = Command::new("flatpak")
                .args(["list", "--app", "--columns=application"])
                .output()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
                .unwrap_or_default();
            let has_fp = |id: &str| fp_out.lines().any(|l| l.trim() == id);
            let vulkan_ready = Path::new("/usr/share/vulkan/icd.d")
                .read_dir()
                .map(|mut d| d.next().is_some())
                .unwrap_or(false);
            let win_fonts = is_deb_package_installed("fonts-liberation")
                && is_deb_package_installed("fonts-crosextra-carlito");

            Ok(serde_json::json!({
                "vulkan_ready": vulkan_ready,
                "demo": false,
                "items": {
                    "steam": has_fp("com.valvesoftware.Steam"),
                    "heroic": has_fp("com.heroicgameslauncher.hgl"),
                    "lutris": has_fp("net.lutris.Lutris"),
                    "bottles": has_fp("com.usebottles.bottles"),
                    "wine": is_deb_package_installed("wine"),
                    "winetricks": is_deb_package_installed("winetricks"),
                    "gamemode": is_deb_package_installed("gamemode"),
                    "win_fonts": win_fonts,
                    "vulkan_tools": is_deb_package_installed("vulkan-tools")
                }
            }))
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(serde_json::json!({
                "vulkan_ready": false,
                "demo": true,
                "items": {
                    "steam": false,
                    "heroic": false,
                    "lutris": false,
                    "bottles": false,
                    "wine": false,
                    "winetricks": false,
                    "gamemode": false,
                    "win_fonts": false,
                    "vulkan_tools": false
                }
            }))
        }
    })
    .await
    .map_err(|e| format!("Oyun Merkezi durum hatası: {}", e))?
}

fn main() {
    let standalone_win = init_standalone_app_from_args();
    configure_render_environment();
    // WebKit Bubblewrap (bwrap) sandbox varsayılan olarak etkindir; yalnızca
    // kullanıcı ad alanı desteklemeyen kısıtlı ortamlarda devre dışı kalır.
    let bwrap_supported = Command::new("bwrap")
        .args(["--ro-bind", "/", "/", "/bin/true"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if bwrap_supported {
        std::env::remove_var("WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS");
    } else {
        std::env::set_var("WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS", "1");
    }
    let sys_path = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";
    match std::env::var("PATH") {
        Ok(cur) if cur.contains("/usr/sbin") => {}
        Ok(cur) => std::env::set_var("PATH", format!("{}:{}", sys_path, cur)),
        Err(_) => std::env::set_var("PATH", sys_path),
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            get_render_mode,
            drag_window,
            scan_xdg_applications,
            install_deb_package,
            install_vendor_package,
            inspect_package_file,
            install_local_deb_package,
            install_appimage,
            install_ollama,
            install_meb_certificate,
            remove_meb_certificate,
            get_xdg_user_dirs,
            get_app_icon,
            remove_deb_package,
            run_terminal_command,
            read_document_file,
            read_theme_file,
            list_available_documents,
            query_local_ai,
            execute_agent_confirmed_action,
            save_ai_credential,
            has_ai_credential,
            delete_ai_credential,
            is_lock_configured,
            is_session_locked,
            engage_session_lock,
            set_lock_credentials,
            verify_lock_credentials,
            lock_x11_session,
            unlock_x11_session,
            get_storage_devices,
            execute_system_installation,
            get_system_telemetry,
            set_brightness,
            get_volume,
            set_volume,
            optimize_system_memory,
            launch_application,
            execute_desktop_program,
            check_first_run,
            set_first_run_completed,
            set_system_keyboard,
            set_keyboard_layout,
            get_region_settings,
            set_timezone,
            sync_time_ntp,
            sync_clock_ntp,
            set_system_language,
            check_de_update,
            download_and_apply_de_update,
            restart_desktop_process,
            list_directory,
            copy_path_c,
            create_symlink,
            file_stat,
            path_fs_usage,
            set_file_permissions,
            set_file_executable,
            print_file,
            email_file,
            set_as_default_app,
            create_folder,
            write_text_file,
            open_path,
            open_url,
            delete_file,
            system_poweroff,
            system_reboot,
            system_suspend,
            system_logout,
            take_screenshot,
            open_pictures_folder,
            get_radio_state,
            set_radio_state,
            scan_wifi_networks,
            wifi_connect,
            get_network_info,
            get_processes,
            kill_process,
            get_native_windows,
            activate_native_window,
            close_native_window,
            minimize_native_window,
            minimize_all_windows,
            set_desktop_layer,
            set_openbox_margins,
            get_display_modes,
            set_display_mode,
            get_removable_drives,
            mount_drive,
            unmount_drive,
            get_clipboard_text,
            set_clipboard_text,
            list_installed_deb_packages,
            get_storage_stats,
            system_browser_available,
            get_cpu_governor,
            set_cpu_governor,
            set_dpms_timeout,
            confirm_display_mode,
            revert_display_mode,
            set_display_scale,
            install_flatpak_app,
            remove_flatpak_app,
            list_installed_flatpaks,
            move_to_trash,
            list_trash,
            restore_trash_item,
            empty_trash,
            extract_archive,
            create_archive,
            move_path,
            sync_desktop_theme,
            set_native_workspace,
            get_audio_devices,
            set_default_audio_device,
            get_bluetooth_status,
            toggle_bluetooth,
            scan_bluetooth,
            connect_bluetooth_device,
            disconnect_bluetooth_device,
            spotlight_search_files,
            get_system_notifications,
            send_desktop_notification,
            clear_system_notifications,
            get_mpris_status,
            send_mpris_command,
            get_tray_items,
            activate_tray_item,
            context_menu_tray_item,
            get_open_with_apps,
            set_desktop_wallpaper,
            get_usb_flash_targets,
            flash_iso_to_usb,
            get_flash_progress,
            format_usb_drive,
            report_console,
            create_system_snapshot,
            list_system_snapshots,
            restore_system_snapshot,
            delete_system_snapshot,
            launch_interactive_terminal,
            get_all_monitors,
            set_multi_monitor_layout,
            mark_notifications_read,
            list_system_users,
            system_user_info,
            system_user_add,
            system_user_remove,
            system_update_apt,
            webapp_list,
            webapp_install,
            webapp_remove,
            webapp_launch,
            phone_connect_status,
            phone_connect_setup,
            phone_connect_action,
            gaming_hub_status,
            get_standalone_app,
            is_standalone_bubble,
            launch_standalone_app,
            exit_standalone_app,
            get_desktop_environment,
            launch_calamares_installer,
        ])
        .setup(move |app| {
            // OS seviyesi global PrintScreen: odak hangi pencerede olursa olsun
            // çalışır. Ayaz penceresi odaktaysa webview'ın kendi işleyicisi
            // devrede olduğu için çift yakalamayı önlemek amacıyla atlanır.
            #[cfg(target_os = "linux")]
            {
                use tauri::Manager;
                use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
                if let Some(win_id) = standalone_win {
                    let spec_key = if is_standalone_bubble() { "ai-bubble" } else { win_id };
                    if let (Some(win), Some(spec)) = (
                        app.get_webview_window("main"),
                        standalone_app_spec(spec_key),
                    ) {
                        let _ = win.set_title(spec.title);
                        let _ = win.set_decorations(true);
                        let _ = win.set_resizable(true);
                        let _ = win.set_skip_taskbar(false);
                        let min_w = if spec.is_bubble { 360.0 } else { 420.0 };
                        let min_h = if spec.is_bubble { 440.0 } else { 340.0 };
                        let _ = win.set_min_size(Some(tauri::Size::Logical(
                            tauri::LogicalSize::new(min_w, min_h),
                        )));
                        let _ = win.set_max_size(Option::<tauri::Size>::None);
                        let _ = win.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
                            spec.width as f64,
                            spec.height as f64,
                        )));
                        if spec.is_bubble {
                            let _ = win.set_always_on_top(true);
                            if let Some((screen_w, screen_h)) = detect_primary_screen_dimensions() {
                                let scale = win.scale_factor().unwrap_or(1.0).max(0.5);
                                let phys_w = (spec.width as f64 * scale).round() as i32;
                                let phys_h = (spec.height as f64 * scale).round() as i32;
                                let margin_x = (20.0 * scale).round() as i32;
                                let taskbar_gap = (76.0 * scale).round() as i32;
                                let pos_x = (screen_w as i32 - phys_w - margin_x).max(margin_x);
                                let pos_y = (screen_h as i32 - phys_h - taskbar_gap).max(margin_x);
                                let _ = win.set_position(tauri::Position::Physical(
                                    tauri::PhysicalPosition::new(pos_x, pos_y),
                                ));
                            } else {
                                let _ = win.center();
                            }
                        } else {
                            let _ = win.center();
                        }
                    }
                    return Ok(());
                }
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.set_decorations(true);
                    let _ = win.set_min_size(Option::<tauri::Size>::None);
                    let _ = win.set_max_size(Option::<tauri::Size>::None);
                    let _ = win.set_resizable(true);
                    let size = detect_primary_screen_dimensions()
                        .map(|(w, h)| tauri::PhysicalSize::new(w, h))
                        .or_else(|| {
                            win.current_monitor()
                                .or_else(|_| win.primary_monitor())
                                .ok()
                                .flatten()
                                .map(|m| *m.size())
                        });
                    if let Some(size) = size {
                        let _ = win.set_size(tauri::Size::Physical(size));
                    }
                    spawn_ayaz_geometry_guardian(app.handle().clone());
                }
                if let Ok(shortcut) = "PrintScreen".parse::<Shortcut>() {
                    let _ = app.global_shortcut().on_shortcut(
                        shortcut,
                        |app_handle, _shortcut, event| {
                            if event.state() != ShortcutState::Pressed {
                                return;
                            }
                            if let Some(win) = app_handle.get_webview_window("main") {
                                if let Ok(true) = win.is_focused() {
                                    return;
                                }
                            }
                            std::thread::spawn(|| {
                                if let Ok(res) = take_screenshot_core(
                                    Some("fullscreen".to_string()),
                                    Some(0),
                                    Some(true),
                                    Some(true),
                                ) {
                                    let mut ncmd = Command::new("notify-send");
                                    ncmd.args(["-a", "AyazDE", "-i", "camera"])
                                        .arg("Ekran görüntüsü kaydedildi")
                                        .arg(res.file_path)
                                        .stdin(Stdio::null())
                                        .stdout(Stdio::null())
                                        .stderr(Stdio::null());
                                    let _ = spawn_reaped(&mut ncmd);
                                }
                            });
                        },
                    );
                }
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| {
            eprintln!("Ankora DE başlatılırken hata oluştu: {}", e);
            std::process::exit(1);
        });
}

// ============================================================================
// BİRİM TESTLERİ (UNIT TESTS) - KOD KALİTESİ VE GÜVENLİK TESTLERİ
// ============================================================================
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_valid_disk_target() {
        // Geçerli tüm diskler
        assert!(is_valid_disk_target("/dev/sda"));
        assert!(is_valid_disk_target("/dev/sdb"));
        assert!(is_valid_disk_target("/dev/vda"));
        assert!(is_valid_disk_target("/dev/mmcblk0"));
        assert!(is_valid_disk_target("/dev/mmcblk1"));
        assert!(is_valid_disk_target("/dev/nvme0n1"));
        assert!(is_valid_disk_target("/dev/nvme1n1"));

        // Kesinlikle reddedilmesi gereken bölümler (partitions)
        assert!(!is_valid_disk_target("/dev/sda1"));
        assert!(!is_valid_disk_target("/dev/sda2"));
        assert!(!is_valid_disk_target("/dev/vda1"));
        assert!(!is_valid_disk_target("/dev/mmcblk0p1"));
        assert!(!is_valid_disk_target("/dev/mmcblk0p2"));
        assert!(!is_valid_disk_target("/dev/nvme0n1p1"));
        assert!(!is_valid_disk_target("/dev/nvme0n1p2"));

        // Geçersiz yollar ve karakterler
        assert!(!is_valid_disk_target("/dev/random"));
        assert!(!is_valid_disk_target("/dev/null"));
        assert!(!is_valid_disk_target("/etc/shadow"));
        assert!(!is_valid_disk_target("sda"));
    }

    #[test]
    fn test_is_valid_username() {
        assert!(is_valid_username("pars"));
        assert!(is_valid_username("ankora_user"));
        assert!(is_valid_username("user-1"));

        assert!(!is_valid_username(""));
        assert!(!is_valid_username("1user")); // Rakamla başlayamaz
        assert!(!is_valid_username("User")); // Büyük harf içeremez
        assert!(!is_valid_username("user;rm")); // Tehlikeli karakter
    }

    #[test]
    fn test_is_valid_deb_package_name() {
        assert!(is_valid_deb_package_name("firefox-esr"));
        assert!(is_valid_deb_package_name("vlc"));
        assert!(is_valid_deb_package_name("libgtk-3-0"));
        assert!(is_valid_deb_package_name("g++"));

        assert!(!is_valid_deb_package_name("a"));
        assert!(!is_valid_deb_package_name("-firefox"));
        assert!(!is_valid_deb_package_name("pkg;rm -rf"));
    }

    #[test]
    fn test_forbidden_launch_binaries() {
        assert!(FORBIDDEN_LAUNCH_BINARIES.contains(&"sudo"));
        assert!(FORBIDDEN_LAUNCH_BINARIES.contains(&"su"));
        assert!(FORBIDDEN_LAUNCH_BINARIES.contains(&"pkexec"));
        assert!(FORBIDDEN_LAUNCH_BINARIES.contains(&"bash"));
        assert!(FORBIDDEN_LAUNCH_BINARIES.contains(&"dd"));
    }

    #[test]
    fn test_semver_and_updater() {
        assert_eq!(parse_semver("v2.0.0"), (2, 0, 0, 0));
        assert_eq!(parse_semver("2.1.3"), (2, 1, 3, 0));
        assert_eq!(parse_semver("V1.9.0"), (1, 9, 0, 0));

        assert!(is_newer_version("v2.0.1", "2.0.0"));
        assert!(is_newer_version("2.1.0", "2.0.9"));
        assert!(is_newer_version("3.0.0", "2.9.9"));

        assert!(!is_newer_version("2.0.0", "2.0.0"));
        assert!(!is_newer_version("v2.0.0", "2.0.1"));
        assert!(!is_newer_version("1.9.9", "2.0.0"));
    }

    #[test]
    fn test_encrypted_vault_roundtrip() {
        let sample = b"{\"openai\":\"sk-secret-key-12345\"}";
        let enc = encrypt_vault_payload(sample);
        assert!(enc.starts_with(b"ANKORA_VAULT_V2\n"));
        let dec = decrypt_vault_payload(&enc).unwrap_or_default();
        assert_eq!(dec, sample);
    }

    #[test]
    fn test_salted_pin_hash() {
        let salt = [42u8; 16];
        let h1 = compute_salted_pin_hash(&salt, "1234");
        let h2 = compute_salted_pin_hash(&salt, "1234");
        let h3 = compute_salted_pin_hash(&salt, "5678");
        assert_eq!(h1, h2);
        assert_ne!(h1, h3);
    }

    #[test]
    fn test_ssrf_ip_filtering() {
        let link_local = IpAddr::V4(std::net::Ipv4Addr::new(169, 254, 169, 254));
        assert!(is_private_or_restricted_ip(&link_local));

        let priv_10 = IpAddr::V4(std::net::Ipv4Addr::new(10, 0, 0, 1));
        assert!(is_private_or_restricted_ip(&priv_10));

        let priv_192 = IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 1, 1));
        assert!(is_private_or_restricted_ip(&priv_192));

        let pub_ip = IpAddr::V4(std::net::Ipv4Addr::new(8, 8, 8, 8));
        assert!(!is_private_or_restricted_ip(&pub_ip));
    }

    #[test]
    fn test_directory_item_structure() {
        let item = DirectoryItem {
            name: "test.txt".to_string(),
            path: "/home/ankora/test.txt".to_string(),
            is_dir: false,
            size_str: "1.2 KB".to_string(),
            ext: "txt".to_string(),
            is_hidden: false,
            size_bytes: 1234,
            mtime: 1700000000,
        };
        assert_eq!(item.name, "test.txt");
        assert!(!item.is_dir);
        assert_eq!(item.ext, "txt");
    }

    #[test]
    fn test_terminal_command_whitelist() {
        assert!(is_terminal_command_permitted("uname -a").is_ok());
        assert!(is_terminal_command_permitted("free -h").is_ok());
        assert!(is_terminal_command_permitted("ls -la").is_ok());
        assert!(is_terminal_command_permitted("echo hello").is_ok());
        assert!(is_terminal_command_permitted("cat /etc/os-release").is_ok());

        assert!(is_terminal_command_permitted("sudo rm -rf /").is_err());
        assert!(is_terminal_command_permitted("cat /etc/shadow").is_err());
        assert!(is_terminal_command_permitted("ls; rm -rf /").is_err());
        assert!(is_terminal_command_permitted("whoami && id").is_err());
        assert!(is_terminal_command_permitted("bash").is_err());
        assert!(is_terminal_command_permitted("cat /etc/sudoers").is_err());
    }

    #[test]
    fn test_root_requiring_commands_not_in_terminal_whitelist() {
        // Root gerektiren komutlar terminalden doğrudan çalıştırılamaz;
        // kurulum ve bakım yalnızca onaylı yardımcılar üzerinden yapılır.
        assert!(is_terminal_command_permitted("apt-get update").is_err());
        assert!(is_terminal_command_permitted("apt-get upgrade -y").is_err());
        assert!(is_terminal_command_permitted("apt-get update && apt-get upgrade -y").is_err());
        assert!(is_terminal_command_permitted("echo 3 > /proc/sys/vm/drop_caches").is_err());
        // Temizlik ve durum komutları kullanıcı bağlamında zararsızdır.
        assert!(is_terminal_command_permitted("apt-get clean").is_ok());
        assert!(is_terminal_command_permitted("df -h / && free -m").is_ok());
    }

    #[test]
    fn test_pbkdf2_derivation() {
        let key = pbkdf2_hmac_sha256(b"password", b"salt", 100);
        let key2 = pbkdf2_hmac_sha256(b"password", b"salt", 100);
        let key3 = pbkdf2_hmac_sha256(b"password", b"salt2", 100);
        assert_eq!(key, key2);
        assert_ne!(key, key3);
    }

    #[test]
    fn test_icon_candidate_safety() {
        // Boş ve desteksiz adaylar dosya aramasını patlatmamalı.
        assert!(find_icon_file(&[]).is_none());
        assert!(find_icon_file(&["".to_string()]).is_none());
        assert!(find_icon_file(&["/etc/shadow".to_string()]).is_none());
        assert!(find_icon_file(&["kurulu-olmayan-ikon-xyz".to_string()]).is_none());
    }

    #[test]
    fn test_split_nmcli_terse_fields() {
        let row = split_nmcli_terse_fields(r"yes:Ev\:WiFi\\5G:84:WPA2");
        assert_eq!(row, vec!["yes", r"Ev:WiFi\5G", "84", "WPA2"]);
        let open_row = split_nmcli_terse_fields("no:Misafir:52:--");
        assert_eq!(open_row, vec!["no", "Misafir", "52", "--"]);
    }

    #[test]
    fn test_split_exec_args_handles_quotes_and_flags() {
        assert_eq!(
            split_exec_args("\"/usr/bin/my app\" --flag='hello world' %U"),
            vec!["/usr/bin/my app", "--flag=hello world", "%U"]
        );
        assert_eq!(
            split_exec_args("  /usr/bin/firefox-esr   --new-window  "),
            vec!["/usr/bin/firefox-esr", "--new-window"]
        );
    }

    #[test]
    fn test_is_valid_flatpak_app_id() {
        assert!(is_valid_flatpak_app_id("edu.mit.Scratch"));
        assert!(is_valid_flatpak_app_id("io.github.cudatext.CudaText-Qt"));
        assert!(is_valid_flatpak_app_id("com.valvesoftware.Steam"));

        assert!(!is_valid_flatpak_app_id(""));
        assert!(!is_valid_flatpak_app_id("-rf"));
        assert!(!is_valid_flatpak_app_id("vlc"));
        assert!(!is_valid_flatpak_app_id("../foo.Bar"));
        assert!(!is_valid_flatpak_app_id("com.foo;rm"));
    }

    #[test]
    fn test_is_allowed_pkexec_gui_app() {
        assert!(is_allowed_pkexec_gui_app("gparted"));
        assert!(is_allowed_pkexec_gui_app("/usr/sbin/gparted"));
        assert!(is_allowed_pkexec_gui_app("/usr/sbin/synaptic"));
        assert!(is_allowed_pkexec_gui_app("timeshift-gtk"));

        assert!(!is_allowed_pkexec_gui_app(""));
        assert!(!is_allowed_pkexec_gui_app("bash"));
        assert!(!is_allowed_pkexec_gui_app("/tmp/gparted"));
        assert!(!is_allowed_pkexec_gui_app("/usr/sbin/../bin/bash"));

        assert!(!has_disallowed_shell_metachars("/opt/My\\ App/run --flag"));
        assert!(has_disallowed_shell_metachars("gparted; rm -rf /"));
        assert!(has_disallowed_shell_metachars("app\\n"));
        assert_eq!(
            split_exec_args("/opt/My\\ App/run --ok"),
            vec!["/opt/My App/run", "--ok"]
        );
    }

    #[test]
    fn test_process_github_release_and_sha256() {
        const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        assert_eq!(
            extract_sha256_from_digest(Some(&format!("sha256:{}", HASH))),
            Some(HASH.to_string())
        );
        assert_eq!(
            extract_sha256_from_digest(Some(&format!("SHA256:{}", HASH.to_uppercase()))),
            Some(HASH.to_string())
        );
        assert_eq!(extract_sha256_from_digest(Some("sha256:bad")), None);

        let release = GitHubRelease {
            tag_name: "v4.8.0".to_string(),
            name: Some("Ankora 4.8.0".to_string()),
            body: Some("Yeni sürüm notları".to_string()),
            published_at: Some("2026-11-20T00:00:00Z".to_string()),
            assets: Some(vec![
                GitHubAsset {
                    name: "ayaz-de-latest-amd64.deb".to_string(),
                    browser_download_url: "https://github.com/Ankora-Linux/Ankora/releases/download/v4.8.0/ayaz-de-latest-amd64.deb".to_string(),
                    size: 7_340_032,
                    digest: Some(format!("sha256:{}", HASH)),
                },
                GitHubAsset {
                    name: "SHA256SUMS".to_string(),
                    browser_download_url: "https://github.com/Ankora-Linux/Ankora/releases/download/v4.8.0/SHA256SUMS".to_string(),
                    size: 256,
                    digest: None,
                },
            ]),
        };

        let info = process_github_release(release, "4.7.0");
        assert!(info.has_update);
        assert_eq!(info.latest_version, "v4.8.0");
        assert_eq!(
            info.download_url.as_deref(),
            Some("https://github.com/Ankora-Linux/Ankora/releases/download/v4.8.0/ayaz-de-latest-amd64.deb")
        );
        assert_eq!(info.expected_sha256.as_deref(), Some(HASH));
        assert_eq!(
            info.sha256_url.as_deref(),
            Some("https://github.com/Ankora-Linux/Ankora/releases/download/v4.8.0/SHA256SUMS")
        );

        let same_release = GitHubRelease {
            tag_name: "v4.8.0".to_string(),
            name: None,
            body: None,
            published_at: None,
            assets: None,
        };
        assert!(!process_github_release(same_release, "4.8.0").has_update);
    }

    #[test]
    fn test_process_manifest_feed() {
        const HASH: &str = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789";
        let manifest = UpdateManifest {
            version: "5.1.0".to_string(),
            release_name: Some("Ankora Linux 5.1".to_string()),
            release_notes: Some("Güvenlik ve masaüstü iyileştirmeleri".to_string()),
            published_at: Some("2026-12-06T00:00:00Z".to_string()),
            download_url: Some("https://ankora-linux.github.io/updates/ayaz-de_5.1.0_amd64.deb".to_string()),
            package_size_bytes: Some(8_000_000),
            sha256: Some(HASH.to_string()),
            sha256_url: Some("https://ankora-linux.github.io/updates/SHA256SUMS".to_string()),
            gpg_sig_url: Some("https://ankora-linux.github.io/updates/SHA256SUMS.asc".to_string()),
        };
        let info = process_manifest_feed(manifest, "5.0.0");
        assert!(info.has_update);
        assert_eq!(info.source, "Ankora Merkezi Panel");
        assert_eq!(info.expected_sha256.as_deref(), Some(HASH));
        assert!(info.download_url.is_some());

        let untrusted = UpdateManifest {
            version: "5.2.0".to_string(),
            release_name: None,
            release_notes: None,
            published_at: None,
            download_url: Some("https://evil.example.com/ayaz-de.deb".to_string()),
            package_size_bytes: None,
            sha256: None,
            sha256_url: Some("https://evil.example.com/SHA256SUMS".to_string()),
            gpg_sig_url: None,
        };
        let info2 = process_manifest_feed(untrusted, "5.0.0");
        assert!(info2.download_url.is_none());
        assert!(info2.sha256_url.is_none());
    }

    #[test]
    fn test_apt_passthrough_validation() {
        assert!(parse_apt_passthrough("apt update").is_some());
        assert!(parse_apt_passthrough("sudo apt update && sudo apt upgrade -y").is_some());
        assert!(parse_apt_passthrough("sudo apt-get install -y htop git").is_some());
        assert!(parse_apt_passthrough("apt remove htop").is_some());
        assert!(parse_apt_passthrough("apt search gimp").is_some());
        assert!(parse_apt_passthrough("apt show vlc").is_some());

        assert!(parse_apt_passthrough("sudo rm -rf /").is_none());
        assert!(parse_apt_passthrough("apt install -o DPkg::Pre-Invoke=sh").is_none());
        assert!(parse_apt_passthrough("apt update; id").is_none());
        assert!(parse_apt_passthrough("sudo bash").is_none());
        assert!(is_terminal_command_permitted("apt-get update").is_err());
    }

    #[test]
    fn test_ecosystem_validators() {
        assert!(is_valid_webapp_slug("instagram"));
        assert!(is_valid_webapp_slug("e-okul-vbs"));
        assert!(!is_valid_webapp_slug("-bad"));
        assert!(!is_valid_webapp_slug("bad/slug"));

        assert_eq!(sanitize_webapp_slug("Instagram Web", "https://instagram.com"), "instagram-web");
        assert_eq!(sanitize_webapp_slug("Şebeke Önizleme", "https://example.com"), "sebeke-onizleme");

        assert!(validate_webapp_url("https://www.instagram.com/").is_ok());
        assert!(validate_webapp_url("http://127.0.0.1:8080").is_ok());
        assert!(validate_webapp_url("javascript:alert(1)").is_err());
        assert!(validate_webapp_url("file:///etc/passwd").is_err());
        assert!(validate_webapp_url("https://bad url.com").is_err());

        assert!(is_valid_kdeconnect_id("a1b2c3d4_e5f6"));
        assert!(is_valid_kdeconnect_id("pixel-9-pro:01"));
        assert!(!is_valid_kdeconnect_id("ab"));
        assert!(!is_valid_kdeconnect_id("bad;id"));
        assert!(!is_valid_kdeconnect_id("../etc/passwd"));
    }

    #[test]
    fn test_passwordless_polkit_helper_classification() {
        assert!(is_passwordless_polkit_helper(
            "/usr/local/bin/ayaz-pkg-helper",
            &["install", "vlc"]
        ));
        assert!(is_passwordless_polkit_helper(
            "/usr/local/bin/ayaz-pkg-helper",
            &["vendor", "brave"]
        ));
        assert!(is_passwordless_polkit_helper(
            "/usr/local/bin/ayaz-pkg-helper",
            &["mebcert"]
        ));
        assert!(!is_passwordless_polkit_helper(
            "/usr/local/bin/ayaz-pkg-helper",
            &["usb-flash", "/tmp/a.iso", "/dev/sdb"]
        ));
        assert!(!is_passwordless_polkit_helper(
            "/usr/local/bin/ayaz-pkg-helper",
            &["install-deb-file", "/tmp/a.deb"]
        ));
        assert!(!is_passwordless_polkit_helper("apt-get", &["install", "vlc"]));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn test_xrandr_output_parsing() {
        assert_eq!(parse_screen_wxh("1920x1080"), Some((1920, 1080)));
        assert_eq!(parse_screen_wxh("320x240"), None);
        assert_eq!(
            parse_xrandr_output_mode("Virtual-1 connected primary 1920x1080+0+0 (normal)"),
            Some((1920, 1080))
        );
        assert_eq!(
            parse_xrandr_output_mode("eDP-1 connected 1366x768+1920+0 (normal)"),
            Some((1366, 768))
        );
    }
}
