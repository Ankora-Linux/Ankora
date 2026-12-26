use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use url::Url;
use crate::common::*;
use crate::files::resolve_user_desktop_dir;
use crate::store::install_deb_package_inner;
#[cfg(target_os = "linux")]
use crate::store::is_deb_package_installed;

pub(crate) fn is_valid_webapp_slug(slug: &str) -> bool {
    let t = slug.trim();
    (1..=48).contains(&t.len())
        && t.bytes()
            .next()
            .map(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            .unwrap_or(false)
        && t.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub(crate) fn sanitize_webapp_slug(name: &str, url: &str) -> String {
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

pub(crate) fn validate_webapp_url(raw: &str) -> Result<String, String> {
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

pub(crate) fn is_valid_kdeconnect_id(id: &str) -> bool {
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
        "brave-origin",
        "google-chrome-stable",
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
pub async fn webapp_list() -> Result<serde_json::Value, String> {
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
pub async fn webapp_install(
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
                "brave-browser"
                    | "brave-origin"
                    | "google-chrome-stable"
                    | "chromium"
                    | "google-chrome"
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
pub async fn webapp_remove(slug: String) -> Result<String, String> {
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
pub async fn webapp_launch(slug: String) -> Result<String, String> {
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
            if matches!(
                engine,
                "brave-browser"
                    | "brave-origin"
                    | "google-chrome-stable"
                    | "chromium"
                    | "google-chrome"
            ) {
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
pub async fn phone_connect_status() -> Result<serde_json::Value, String> {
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
pub async fn phone_connect_setup() -> Result<String, String> {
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
pub async fn phone_connect_action(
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
pub async fn gaming_hub_status() -> Result<serde_json::Value, String> {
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
            let win_fonts = (is_deb_package_installed("fonts-liberation")
                || is_deb_package_installed("fonts-liberation2"))
                && is_deb_package_installed("fonts-crosextra-carlito");
            let multiarch_i386 = Command::new("dpkg")
                .arg("--print-foreign-architectures")
                .output()
                .ok()
                .map(|o| {
                    String::from_utf8_lossy(&o.stdout)
                        .lines()
                        .any(|l| l.trim() == "i386")
                })
                .unwrap_or(false);
            let wine_installed = is_deb_package_installed("wine") || which_exists("wine");
            let wine32_installed = is_deb_package_installed("wine32:i386")
                || is_deb_package_installed("wine32");
            let dxvk_installed = is_deb_package_installed("dxvk") || vulkan_ready;
            let win_runner_ready =
                wine_installed && Path::new("/usr/local/bin/ankora-win-runner").exists();

            Ok(serde_json::json!({
                "vulkan_ready": vulkan_ready,
                "multiarch_i386": multiarch_i386,
                "wine32_ready": wine32_installed,
                "dxvk_ready": dxvk_installed,
                "win_runner_ready": win_runner_ready,
                "demo": false,
                "items": {
                    "steam": has_fp("com.valvesoftware.Steam"),
                    "heroic": has_fp("com.heroicgameslauncher.hgl"),
                    "lutris": has_fp("net.lutris.Lutris"),
                    "bottles": has_fp("com.usebottles.bottles"),
                    "wine": wine_installed,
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
                "multiarch_i386": false,
                "wine32_ready": false,
                "dxvk_ready": false,
                "win_runner_ready": false,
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

#[tauri::command]
pub async fn install_windows_compat_stack() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let helper = Path::new("/usr/local/bin/ayaz-pkg-helper");
            if !helper.exists() {
                return Err(
                    "Paket yardımcısı bulunamadı (/usr/local/bin/ayaz-pkg-helper).".to_string(),
                );
            }
            let out = root_command("/usr/local/bin/ayaz-pkg-helper", &["driver-install", "windows-compat"])
                .map_err(|e| format!("Windows uyumluluk kurulumu başlatılamadı: {}", e))?;
            if out.status.success() {
                Ok("Windows uyumluluk yığını (Wine 32/64-bit, Winetricks, Vulkan 32/64-bit, DXVK ve ofis yazı tipleri) başarıyla kuruldu.".to_string())
            } else {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                Err(format!(
                    "Windows uyumluluk yığını kurulamadı: {}",
                    if err.is_empty() { stdout } else { err }
                ))
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok("Windows uyumluluk yığını önizleme modunda hazır.".to_string())
        }
    })
    .await
    .map_err(|e| format!("Windows uyumluluk kurulum hatası: {}", e))?
}

pub(crate) fn is_supported_windows_binary_path(raw: &str) -> bool {
    let clean = raw.trim();
    if clean.is_empty() || clean.contains('\0') || clean.contains('\n') || clean.contains('\r') {
        return false;
    }
    let low = clean.to_ascii_lowercase();
    low.ends_with(".exe") || low.ends_with(".msi")
}

#[tauri::command]
pub async fn run_windows_executable(file_path: String) -> Result<String, String> {
    let clean = file_path.trim().to_string();
    if !is_supported_windows_binary_path(&clean) {
        return Err("Yalnızca .exe veya .msi uzantılı Windows dosyaları çalıştırılabilir.".to_string());
    }
    let path = PathBuf::from(&clean);
    validate_non_system_path(&path, false)?;
    if !path.is_file() {
        return Err("Belirtilen Windows kurulum veya uygulama dosyası bulunamadı.".to_string());
    }
    #[cfg(target_os = "linux")]
    {
        let runner = Path::new("/usr/local/bin/ankora-win-runner");
        if !runner.exists() || !which_exists("wine") {
            return Err("Wine henüz kurulu değil. Önce Oyun & Windows Merkezi'nden Windows uyumluluk paketini kurun.".to_string());
        }
        let mut cmd = Command::new(runner);
        cmd.arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        spawn_reaped(&mut cmd)
            .map_err(|e| format!("Windows uygulaması başlatılamadı: {}", e))?;
        Ok(format!(
            "{} izole Ankora Wine ortamında başlatıldı.",
            path.file_name().unwrap_or_default().to_string_lossy()
        ))
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok("Windows uygulaması önizleme modunda başlatıldı.".to_string())
    }
}

pub(crate) fn is_valid_capsule_slug(slug: &str) -> bool {
    let t = slug.trim();
    (1..=48).contains(&t.len())
        && !t.contains("..")
        && t.bytes()
            .next()
            .map(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            .unwrap_or(false)
        && t.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.'))
}

#[derive(Debug, serde::Serialize, serde::Deserialize, Clone)]
pub struct WinCapsuleInfo {
    pub slug: String,
    pub name: String,
    pub exe_path: String,
    pub game_mode: bool,
    pub dxvk: bool,
    pub updated_at: String,
}

#[tauri::command]
pub async fn list_win_capsules() -> Result<Vec<WinCapsuleInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut list = Vec::new();
        let Some(home) = dirs::home_dir() else {
            return Ok(list);
        };
        let base = home.join(".local/share/ankora/capsules");
        if let Ok(entries) = fs::read_dir(&base) {
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_dir() {
                    continue;
                }
                let meta_path = p.join("capsule.json");
                if let Ok(raw) = fs::read_to_string(&meta_path) {
                    if let Ok(info) = serde_json::from_str::<WinCapsuleInfo>(&raw) {
                        list.push(info);
                        continue;
                    }
                }
                let slug = entry.file_name().to_string_lossy().to_string();
                if is_valid_capsule_slug(&slug) {
                    list.push(WinCapsuleInfo {
                        slug: slug.clone(),
                        name: slug,
                        exe_path: String::new(),
                        game_mode: false,
                        dxvk: false,
                        updated_at: String::new(),
                    });
                }
            }
        }
        list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        Ok(list)
    })
    .await
    .map_err(|e| format!("Windows kapsülleri listelenemedi: {}", e))?
}

#[tauri::command]
pub async fn run_windows_capsule(
    file_path: String,
    capsule_name: Option<String>,
    game_mode: Option<bool>,
    mangohud: Option<bool>,
) -> Result<String, String> {
    let clean = file_path.trim().to_string();
    if !is_supported_windows_binary_path(&clean) {
        return Err("Yalnızca .exe veya .msi uzantılı Windows dosyaları çalıştırılabilir.".to_string());
    }
    let path = PathBuf::from(&clean);
    validate_non_system_path(&path, false)?;
    if !path.is_file() {
        return Err("Belirtilen Windows kurulum veya uygulama dosyası bulunamadı.".to_string());
    }
    let cap_clean = capsule_name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !s.contains('\n') && !s.contains('\r') && !s.contains('\0'));
    #[cfg(target_os = "linux")]
    {
        let runner = Path::new("/usr/local/bin/ankora-win-runner");
        if !runner.exists() || !which_exists("wine") {
            return Err("Wine henüz kurulu değil. Önce Oyun & Windows Merkezi'nden Windows uyumluluk paketini kurun.".to_string());
        }
        let mut cmd = Command::new(runner);
        if let Some(ref cn) = cap_clean {
            cmd.args(["--capsule", cn.as_str()]);
        }
        if game_mode.unwrap_or(false) {
            cmd.arg("--game");
        }
        if mangohud.unwrap_or(false) {
            cmd.arg("--mangohud");
        }
        cmd.arg("--")
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        spawn_reaped(&mut cmd)
            .map_err(|e| format!("Windows uygulama kapsülü başlatılamadı: {}", e))?;
        Ok(format!(
            "{} izole Ankora Windows Kapsülü içinde başlatıldı.",
            path.file_name().unwrap_or_default().to_string_lossy()
        ))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (cap_clean, game_mode, mangohud);
        Ok("Windows uygulama kapsülü önizleme modunda başlatıldı.".to_string())
    }
}

#[tauri::command]
pub async fn remove_win_capsule(slug: String) -> Result<String, String> {
    let clean = slug.trim().to_ascii_lowercase();
    if !is_valid_capsule_slug(&clean) {
        return Err("Güvenlik Hatası: Geçersiz kapsül kimliği.".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let home = dirs::home_dir().ok_or_else(|| "Ev dizini bulunamadı.".to_string())?;
        let base = home.join(".local/share/ankora/capsules");
        let target = base.join(&clean);
        if !target.is_dir() {
            return Err(format!("Kapsül bulunamadı: {}", clean));
        }
        let canon_base = fs::canonicalize(&base).unwrap_or(base);
        let canon_target = fs::canonicalize(&target).map_err(|_| "Kapsül çözümlenemedi.".to_string())?;
        if !canon_target.starts_with(&canon_base) || canon_target == canon_base {
            return Err("Güvenlik Hatası: Kapsül dizin sınırı dışına çıkılamaz.".to_string());
        }
        fs::remove_dir_all(&canon_target)
            .map_err(|e| format!("Kapsül silinemedi: {}", e))?;
        Ok(format!("{} Windows kapsülü tüm dosyalarıyla temizlendi.", clean))
    })
    .await
    .map_err(|e| format!("Kapsül kaldırma hatası: {}", e))?
}

#[tauri::command]
pub async fn phone_connect_qr_info() -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let hostname = fs::read_to_string("/etc/hostname")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "ankora-spark".to_string());

        let mut lan_ip = String::new();
        #[cfg(target_os = "linux")]
        {
            if let Ok(out) = Command::new("hostname").arg("-I").output() {
                if out.status.success() {
                    for tok in String::from_utf8_lossy(&out.stdout).split_whitespace() {
                        if !tok.starts_with("127.") && !tok.contains(':') {
                            lan_ip = tok.to_string();
                            break;
                        }
                    }
                }
            }
        }
        if lan_ip.is_empty() {
            lan_ip = "127.0.0.1".to_string();
        }
        let kdeconnect_ready = {
            #[cfg(target_os = "linux")]
            {
                which_exists("kdeconnect-cli") || is_deb_package_installed("kdeconnect")
            }
            #[cfg(not(target_os = "linux"))]
            {
                false
            }
        };
        let qr_payload = format!(
            "ankora-connect://pair?host={}&name={}&proto=kdeconnect&port=1716",
            lan_ip, hostname
        );
        Ok(serde_json::json!({
            "hostname": hostname,
            "lan_ip": lan_ip,
            "port": 1716,
            "protocol": "kdeconnect",
            "installed": kdeconnect_ready,
            "qr_payload": qr_payload,
            "android_app_url": "https://f-droid.org/packages/org.kde.kdeconnect_tp/",
            "ios_app_url": "https://apps.apple.com/app/kde-connect/id1580245991"
        }))
    })
    .await
    .map_err(|e| format!("Telefon Köprüsü QR bilgisi oluşturulamadı: {}", e))?
}
