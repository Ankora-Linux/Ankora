use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use crate::common::*;
#[cfg(target_os = "linux")]
use crate::wm::lower_ayaz_window;

/// Terminal komutunun güvenlik politikasına (Security Whitelist) uygunluğunu denetler.
pub(crate) fn is_terminal_command_permitted(command: &str) -> Result<(), String> {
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

pub(crate) fn parse_apt_passthrough(command: &str) -> Option<Vec<(String, Vec<String>)>> {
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
pub async fn run_terminal_command(command: String) -> Result<String, String> {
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
pub async fn launch_interactive_terminal(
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

pub(crate) fn has_disallowed_shell_metachars(input: &str) -> bool {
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

pub(crate) fn strip_env_prefix(parts: &mut Vec<String>) {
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

pub(crate) fn is_allowed_pkexec_gui_app(bin: &str) -> bool {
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

pub(crate) fn split_exec_args(input: &str) -> Vec<String> {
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
pub async fn launch_application(exec: String) -> Result<String, String> {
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

#[tauri::command]
pub fn system_browser_available() -> Result<bool, String> {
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
