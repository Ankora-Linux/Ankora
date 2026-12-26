use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
#[cfg(target_os = "linux")]
use crate::wm::lower_ayaz_window;

/// Terminalde doğrudan veya kompozit çalıştırılmasına izin verilen kesin komutlar
pub(crate) const EXACT_ALLOWED_COMMANDS: &[&str] = &[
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
pub(crate) const ALLOWED_UTILITIES: &[&str] = &[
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
pub(crate) const ALLOWED_CAT_FILES: &[&str] = &[
    "/etc/os-release",
    "/etc/ankora/base-files",
    "/etc/ankora/version",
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
pub(crate) const ALLOWED_AGENT_ACTIONS: &[&str] = &[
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
pub(crate) const ALLOWED_DOC_EXTENSIONS: &[&str] = &[
    "pdf", "md", "txt", "conf", "log", "json", "yaml", "yml", "ini", "js", "py", "sh", "css",
    "html", "xml", "png", "jpg", "jpeg", "webp", "gif",
];

/// Kesinlikle doğrudan veya dolaylı çalıştırılması yasaklanan tehlikeli sistem araçları (Kara Liste)
pub(crate) const FORBIDDEN_LAUNCH_BINARIES: &[&str] = &[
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
pub(crate) const SENSITIVE_FILE_PATTERNS: &[&str] = &[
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
pub(crate) const ALLOWED_KEYBOARDS: &[&str] = &["tr", "tr_f", "us", "de", "fr", "gb"];

pub(crate) fn is_valid_username(name: &str) -> bool {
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

pub(crate) fn is_valid_hostname(host: &str) -> bool {
    if host.is_empty() || host.len() > 63 {
        return false;
    }
    if host.starts_with('-') || host.ends_with('-') {
        return false;
    }
    host.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

pub(crate) fn is_valid_disk_target(path: &str) -> bool {
    if !path.starts_with("/dev/") {
        return false;
    }
    let dev = &path[5..];
    if dev.is_empty() || dev.len() > 16 {
        return false;
    }
    let is_sd =
        dev.starts_with("sd") && dev.len() >= 3 && dev[2..].chars().all(|c| c.is_ascii_lowercase());
    let is_vd =
        dev.starts_with("vd") && dev.len() >= 3 && dev[2..].chars().all(|c| c.is_ascii_lowercase());
    let is_mmcblk =
        dev.starts_with("mmcblk") && dev.len() >= 7 && dev[6..].chars().all(|c| c.is_ascii_digit());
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

pub(crate) fn is_valid_deb_package_name(pkg: &str) -> bool {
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
    #[serde(default)]
    pub terminal: bool,
    #[serde(default)]
    pub startup_wm_class: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct TaskbarPin {
    pub id: String,
    pub name: String,
    pub exec: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub cat: String,
    #[serde(default)]
    pub deb: String,
    #[serde(default)]
    pub flatpak: String,
    #[serde(default)]
    pub desktop_file: String,
    #[serde(default)]
    pub wm_class: String,
    #[serde(default)]
    pub terminal: bool,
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

pub(crate) const ALLOWED_LANGUAGES: &[&str] = &["tr_TR.UTF-8", "en_US.UTF-8"];

pub(crate) const COMMON_TIMEZONES: &[&str] = &[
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

pub(crate) fn is_valid_timezone(tz: &str) -> bool {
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

pub(crate) fn current_timezone() -> String {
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

pub(crate) fn extract_allowed_lang_from_kv(content: &str) -> Option<String> {
    for line in content.lines() {
        let t = line.trim();
        if let Some(val) = t.strip_prefix("LANG=") {
            let v = val.trim().trim_matches('"').trim_matches('\'');
            if ALLOWED_LANGUAGES.contains(&v) {
                return Some(v.to_string());
            }
        }
    }
    None
}

pub(crate) fn resolve_language_from_sources(
    user_locale_env: Option<&str>,
    env_lang: Option<&str>,
    proc_cmdline: Option<&str>,
    sys_locale_files: &[&str],
) -> String {
    if let Some(v) = user_locale_env.and_then(extract_allowed_lang_from_kv) {
        return v;
    }
    if let Some(v) = env_lang.map(str::trim).filter(|v| ALLOWED_LANGUAGES.contains(v)) {
        return v.to_string();
    }
    if let Some(cmd) = proc_cmdline {
        for tok in cmd.split_whitespace() {
            if let Some(v) = tok
                .strip_prefix("locales=")
                .filter(|v| ALLOWED_LANGUAGES.contains(v))
            {
                return v.to_string();
            }
        }
    }
    for raw in sys_locale_files {
        if let Some(v) = extract_allowed_lang_from_kv(raw) {
            return v;
        }
    }
    "tr_TR.UTF-8".to_string()
}

pub(crate) fn current_language() -> String {
    let user_locale_env = dirs::home_dir()
        .map(|h| h.join(".config/ankora/locale.env"))
        .and_then(|p| std::fs::read_to_string(p).ok());
    let env_lang = std::env::var("LANG").ok();
    let proc_cmdline = if is_live_session_inner() {
        std::fs::read_to_string("/proc/cmdline").ok()
    } else {
        None
    };
    let sys_default = std::fs::read_to_string("/etc/default/locale").ok();
    let sys_conf = std::fs::read_to_string("/etc/locale.conf").ok();
    let mut sys_refs: Vec<&str> = Vec::new();
    if let Some(ref s) = sys_default {
        sys_refs.push(s.as_str());
    }
    if let Some(ref s) = sys_conf {
        sys_refs.push(s.as_str());
    }
    resolve_language_from_sources(
        user_locale_env.as_deref(),
        env_lang.as_deref(),
        proc_cmdline.as_deref(),
        &sys_refs,
    )
}

pub(crate) fn current_keyboard_layout() -> String {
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

pub(crate) fn get_ankora_config_dir() -> PathBuf {
    let mut path = dirs::config_dir().unwrap_or_else(|| PathBuf::from("/root/.config"));
    path.push("ankora");
    let _ = fs::create_dir_all(&path);
    path
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn spawn_reaped(cmd: &mut Command) -> std::io::Result<()> {
    crate::memory::apply_child_memory_env_policy(cmd);
    let mut child = cmd.spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn is_valid_x11_window_id(id: &str) -> bool {
    let hex = id
        .strip_prefix("0x")
        .or_else(|| id.strip_prefix("0X"))
        .unwrap_or("");
    !hex.is_empty() && hex.len() <= 16 && hex.chars().all(|c| c.is_ascii_hexdigit())
}

pub(crate) fn pkexec_available() -> bool {
    static PKEXEC_OK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PKEXEC_OK.get_or_init(|| {
        Command::new("pkexec")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    })
}

pub(crate) fn polkit_agent_running() -> bool {
    let out = Command::new("pgrep")
        .arg("-f")
        .arg("polkit.*agent|lxpolkit|mate-polkit|xfce-polkit|polkit-kde")
        .output();
    if let Ok(o) = out {
        if o.status.success() {
            return true;
        }
    }
    false
}

pub(crate) fn sudo_available() -> bool {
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

pub(crate) fn sudo_binary_exists() -> bool {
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

pub(crate) fn ensure_polkit_agent_running() {
    #[cfg(target_os = "linux")]
    if !polkit_agent_running() && std::env::var("DISPLAY").is_ok() {
        for agent in [
            "/usr/lib/x86_64-linux-gnu/libexec/polkit-kde-authentication-agent-1",
            "/usr/libexec/polkit-kde-authentication-agent-1",
            "/usr/bin/lxpolkit",
            "/usr/lib/x86_64-linux-gnu/xfce-polkit/xfce-polkit",
            "/usr/lib/policykit-1-gnome/polkit-gnome-authentication-agent-1",
            "/usr/libexec/polkit-gnome-authentication-agent-1",
            "/usr/lib/x86_64-linux-gnu/polkit-mate/polkit-mate-authentication-agent-1",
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

pub(crate) fn is_passwordless_polkit_helper(prog: &str, args: &[&str]) -> bool {
    if prog == "/usr/local/bin/ayaz-update-helper" {
        return matches!(args.first().copied(), Some("--fetch-and-install"));
    }
    prog == "/usr/local/bin/ayaz-pkg-helper"
        && matches!(
            args.first().copied(),
            Some(
                "apt-update"
                    | "apt-list-upgradable"
                    | "apt-upgrade"
                    | "apt-full-upgrade"
                    | "mebcert"
                    | "mebcert-remove"
                    | "set-timezone"
                    | "set-keyboard"
                    | "set-language"
                    | "set-brightness"
                    | "set-power-profile"
                    | "set-charge-limit"
                    | "sync-ntp"
                    | "drop-caches"
                    | "suspend"
                    | "snapshot-create"
            )
        )
}

pub(crate) fn run_pkexec(prog: &str, args: &[&str]) -> Option<std::process::Output> {
    if !pkexec_available() {
        return None;
    }
    if !is_passwordless_polkit_helper(prog, args) {
        if !polkit_agent_running() && std::env::var("DISPLAY").is_err() {
            return None;
        }
        ensure_polkit_agent_running();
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

pub(crate) fn root_command(prog: &str, args: &[&str]) -> std::io::Result<std::process::Output> {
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

pub(crate) fn root_write(path: &str, data: &str) -> Result<(), String> {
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

#[derive(Debug, Serialize, Deserialize)]
pub struct DirectoryItem {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size_str: String,
    pub ext: String,
    pub is_hidden: bool,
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

pub(crate) fn resolve_nearest_canonical(p: &Path) -> Result<PathBuf, String> {
    let mut cur = Some(p);
    while let Some(anc) = cur {
        if anc.exists() {
            return fs::canonicalize(anc).map_err(|_| "Geçersiz dosya yolu.".to_string());
        }
        cur = anc.parent();
    }
    Ok(p.to_path_buf())
}

pub(crate) fn validate_non_system_path(p: &Path, allow_var_tmp: bool) -> Result<(), String> {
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

pub(crate) fn run_capture(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

pub(crate) fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

pub const SNAP_HELPER: &str = "/usr/local/bin/ayaz-pkg-helper";

pub(crate) fn is_live_session_paths(
    installed_marker_exists: bool,
    live_medium_exists: bool,
    proc_cmdline: &str,
) -> bool {
    if installed_marker_exists {
        return false;
    }
    if live_medium_exists {
        return true;
    }
    proc_cmdline
        .split_whitespace()
        .any(|tok| tok == "boot=live" || tok == "live-media-path=/live")
}

pub(crate) fn is_live_session_inner() -> bool {
    #[cfg(target_os = "linux")]
    {
        let installed_marker = Path::new("/etc/ankora/installed").is_file();
        let live_medium = Path::new("/run/live/medium").is_dir()
            || Path::new("/lib/live/mount/medium").is_dir()
            || Path::new("/cdrom/live/filesystem.squashfs").is_file()
            || Path::new("/run/live/rootfs/filesystem.squashfs").is_file();
        let cmdline = fs::read_to_string("/proc/cmdline").unwrap_or_default();
        is_live_session_paths(installed_marker, live_medium, &cmdline)
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// Merkezi base-files sistem sürümü ve kimlik bilgisi.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AnkoraBaseFiles {
    pub version: String,
    pub codename: String,
    pub pretty_name: String,
    pub id: String,
    pub source: String,
    #[serde(default)]
    pub is_live_session: bool,
}

pub(crate) fn parse_ankora_base_files_str(raw: &str, source: &str) -> Option<AnkoraBaseFiles> {
    let mut version = String::new();
    let mut codename = String::new();
    let mut pretty_name = String::new();
    let mut id = String::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let clean_val = v.trim().trim_matches('"').trim_matches('\'').trim();
            match k.trim() {
                "ANKORA_VERSION" | "VERSION_ID" if version.is_empty() => {
                    version = clean_val.to_string();
                }
                "ANKORA_CODENAME" if codename.is_empty() => {
                    codename = clean_val.to_string();
                }
                "VERSION_CODENAME" if codename.is_empty() => {
                    let mut chars = clean_val.chars();
                    codename = match chars.next() {
                        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                        None => String::new(),
                    };
                }
                "ANKORA_PRETTY_NAME" | "PRETTY_NAME" if pretty_name.is_empty() => {
                    pretty_name = clean_val.to_string();
                }
                "ANKORA_ID" | "ID" if id.is_empty() => {
                    id = clean_val.to_string();
                }
                _ => {}
            }
        }
    }

    if version.is_empty() {
        return None;
    }
    if codename.is_empty() {
        codename = "Spark".to_string();
    }
    if id.is_empty() {
        id = "ankora".to_string();
    }
    if pretty_name.is_empty() {
        pretty_name = format!("Ankora Linux {} ({})", version, codename);
    }

    Some(AnkoraBaseFiles {
        version,
        codename,
        pretty_name,
        id,
        source: source.to_string(),
        is_live_session: false,
    })
}

/// Sistem sürümünü tek kaynak olan base-files katmanından okur:
/// 1) /etc/ankora/base-files  2) /etc/os-release  3) /usr/lib/os-release
/// 4) /etc/ankora/version     5) derleme paketi sürümü (geliştirme yedeği)
pub fn read_ankora_base_files() -> AnkoraBaseFiles {
    let live = is_live_session_inner();
    for path in ["/etc/ankora/base-files", "/etc/os-release", "/usr/lib/os-release"] {
        if let Ok(raw) = fs::read_to_string(path) {
            if let Some(mut parsed) = parse_ankora_base_files_str(&raw, path) {
                parsed.is_live_session = live;
                return parsed;
            }
        }
    }
    if let Ok(raw) = fs::read_to_string("/etc/ankora/version") {
        let ver = raw.trim().to_string();
        if !ver.is_empty() {
            return AnkoraBaseFiles {
                pretty_name: format!("Ankora Linux {} (Spark)", ver),
                version: ver,
                codename: "Spark".to_string(),
                id: "ankora".to_string(),
                source: "/etc/ankora/version".to_string(),
                is_live_session: live,
            };
        }
    }
    let fallback_ver = env!("CARGO_PKG_VERSION").to_string();
    AnkoraBaseFiles {
        pretty_name: format!("Ankora Linux {} (Spark)", fallback_ver),
        version: fallback_ver,
        codename: "Spark".to_string(),
        id: "ankora".to_string(),
        source: "build-fallback".to_string(),
        is_live_session: live,
    }
}
