use base64::Engine;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;
use tauri::Emitter;
use crate::common::*;
use crate::terminal::{has_disallowed_shell_metachars, launch_application, split_exec_args, strip_env_prefix};
#[cfg(target_os = "linux")]
use crate::wm::lower_ayaz_window;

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
pub fn get_xdg_user_dirs() -> Result<XdgUserDirs, String> {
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
pub(crate) fn resolve_user_desktop_dir(home_dir: &Path) -> PathBuf {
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

#[tauri::command]
pub async fn read_document_file(file_path: String) -> Result<DocumentResult, String> {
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
pub async fn read_theme_file(file_path: String) -> Result<ReadThemeResult, String> {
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
pub async fn list_available_documents() -> Result<Vec<String>, String> {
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

#[tauri::command]
pub async fn list_directory(path: Option<String>) -> Result<DirectoryListing, String> {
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

#[tauri::command]
pub async fn create_folder(path: String) -> Result<String, String> {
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
pub async fn write_text_file(path: String, content: String) -> Result<String, String> {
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
pub async fn execute_desktop_program(path: String) -> Result<String, String> {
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
pub async fn open_path(path: String) -> Result<String, String> {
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
        return execute_desktop_program(clean.to_string()).await;
    }
    #[cfg(target_os = "linux")]
    {
        let canonical = fs::canonicalize(clean).map_err(|_| "Geçersiz dosya yolu.".to_string())?;
        let dsp = std::env::var("DISPLAY").unwrap_or_else(|_| ":0".to_string());
        let mut cmd = Command::new("xdg-open");
        cmd.arg(&canonical).env("DISPLAY", dsp);
        spawn_reaped(&mut cmd).map_err(|e| e.to_string())?;
    }
    Ok(format!("Açıldı: {}", clean))
}

#[tauri::command]
pub async fn open_url(url: String) -> Result<bool, String> {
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
pub async fn delete_file(path: String) -> Result<String, String> {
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

#[tauri::command]
pub async fn get_removable_drives() -> Result<Vec<RemovableDriveEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let parse_flag = |obj: &serde_json::Value, key: &str| -> bool {
                obj.get(key)
                    .map(|v| {
                        v.as_bool().unwrap_or(false)
                            || v.as_u64() == Some(1)
                            || v.as_str()
                                .map(|s| s == "1" || s.eq_ignore_ascii_case("true"))
                                .unwrap_or(false)
                    })
                    .unwrap_or(false)
            };

            let out = match Command::new("lsblk")
                .args([
                    "-J",
                    "-o",
                    "NAME,SIZE,LABEL,MOUNTPOINT,RM,TYPE,FSTYPE,TRAN,ROTA,HOTPLUG",
                ])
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
                    let parent_rm = parse_flag(dev, "rm");
                    let parent_hotplug = parse_flag(dev, "hotplug");
                    let parent_rota = parse_flag(dev, "rota");
                    let parent_tran = dev
                        .get("tran")
                        .and_then(|t| t.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_ascii_lowercase();
                    let is_rm = parent_rm || parent_hotplug || parent_tran == "usb";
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
                        let item_tran = item
                            .get("tran")
                            .and_then(|t| t.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(|s| s.trim().to_ascii_lowercase())
                            .unwrap_or_else(|| parent_tran.clone());
                        let item_rota = if item.get("rota").is_some() {
                            parse_flag(item, "rota")
                        } else {
                            parent_rota
                        };
                        let item_rm = is_rm || parse_flag(item, "rm") || parse_flag(item, "hotplug");
                        let drive_kind = classify_drive_kind(
                            dev_name,
                            &item_tran,
                            item_rm,
                            parent_hotplug,
                            item_rota,
                        )
                        .to_string();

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
pub fn mount_drive(device: String) -> Result<String, String> {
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
pub fn unmount_drive(device: String) -> Result<String, String> {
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

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct StorageStatsPayload {
    pub disk_total: u64,
    pub disk_used: u64,
    pub zram_total: u64,
    pub zram_used: u64,
}

#[tauri::command]
pub async fn get_storage_stats() -> Result<StorageStatsPayload, String> {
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

pub(crate) fn unique_trash_name(files_dir: &Path, info_dir: &Path, base_name: &str) -> String {
    let mut candidate = base_name.to_string();
    let mut idx: u32 = 2;
    while files_dir.join(&candidate).exists()
        || fs::symlink_metadata(files_dir.join(&candidate)).is_ok()
        || info_dir.join(format!("{}.trashinfo", candidate)).exists()
    {
        candidate = format!("{}.{}", base_name, idx);
        idx = idx.saturating_add(1);
        if idx > 10_000 {
            break;
        }
    }
    candidate
}

pub(crate) fn percent_encode_trash_path(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.as_bytes() {
        let safe = b.is_ascii_alphanumeric()
            || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~' | b'!' | b'$' | b'&' | b'\'' | b'(' | b')' | b'*' | b'+' | b',' | b';' | b'=' | b':' | b'@');
        if safe {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub(crate) fn percent_decode_trash_path(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

pub(crate) fn unique_restore_dest(target: &Path) -> PathBuf {
    if fs::symlink_metadata(target).is_err() {
        return target.to_path_buf();
    }
    let parent = target.parent().unwrap_or_else(|| Path::new("/"));
    let stem = target
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "dosya".to_string());
    let ext = target
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    for idx in 1..=9999 {
        let candidate = parent.join(format!("{} (geri-yuklenen-{}){}", stem, idx, ext));
        if fs::symlink_metadata(&candidate).is_err() {
            return candidate;
        }
    }
    target.to_path_buf()
}

fn current_trash_deletion_date() -> String {
    Command::new("date")
        .arg("+%Y-%m-%dT%H:%M:%S")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "2026-01-01T00:00:00".to_string())
}

#[tauri::command]
pub async fn move_to_trash(path: String) -> Result<String, String> {
    let clean = path.trim();
    if clean.is_empty() || clean.contains('\0') {
        return Err("Dosya bulunamadı.".to_string());
    }
    let p = Path::new(clean);
    let sym_meta = fs::symlink_metadata(p).map_err(|_| "Dosya bulunamadı.".to_string())?;
    let is_symlink = sym_meta.file_type().is_symlink();

    // Sembolik bağlarda hedefi değil, bağın kendi konumunu doğrula (symlink-follow engeli)
    let resolved_entry = if is_symlink {
        let parent = p.parent().unwrap_or_else(|| Path::new("/"));
        let leaf = p
            .file_name()
            .ok_or_else(|| "Geçersiz dosya yolu.".to_string())?;
        fs::canonicalize(parent)
            .map_err(|_| "Dosya bulunamadı.".to_string())?
            .join(leaf)
    } else {
        fs::canonicalize(p).map_err(|_| "Dosya bulunamadı.".to_string())?
    };

    let resolved_str = resolved_entry.to_string_lossy().to_string();
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
    let home_canon = fs::canonicalize(&home).unwrap_or_else(|_| home.clone());
    let home_str = home_canon.to_string_lossy().to_string();
    let allowed_prefixes = [
        format!("{}/", home_str),
        "/tmp/".to_string(),
        "/media/".to_string(),
        "/mnt/".to_string(),
    ];
    let is_allowed = allowed_prefixes
        .iter()
        .any(|prefix| resolved_str.starts_with(prefix));
    if !is_allowed || resolved_str == "/" || resolved_str == "/home" || resolved_str == home_str {
        return Err(
            "Güvenlik İlkesi İhlali: Yalnızca kullanıcı çalışma alanındaki dosya ve klasörler çöpe taşınabilir."
                .to_string(),
        );
    }

    let trash_dir = home_canon.join(".local/share/Trash");
    if resolved_entry == trash_dir || resolved_entry.starts_with(&trash_dir) {
        return Err("Bu öğe zaten çöp kutusunun içinde yer alıyor.".to_string());
    }

    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = Command::new("gio").args(["trash", "--", &resolved_str]).output() {
            if out.status.success() {
                return Ok(format!("Çöp kutusuna taşındı: {}", clean));
            }
        }
    }

    let files_dir = trash_dir.join("files");
    let info_dir = trash_dir.join("info");
    let _ = fs::create_dir_all(&files_dir);
    let _ = fs::create_dir_all(&info_dir);

    let file_name = resolved_entry
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let dest_name = unique_trash_name(&files_dir, &info_dir, &file_name);
    let dest_file = files_dir.join(&dest_name);
    let dest_info = info_dir.join(format!("{}.trashinfo", dest_name));

    let info_content = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        percent_encode_trash_path(&resolved_str),
        current_trash_deletion_date()
    );
    let _ = fs::write(&dest_info, info_content);

    if fs::rename(&resolved_entry, &dest_file).is_err() {
        if is_symlink {
            #[cfg(unix)]
            {
                let target = fs::read_link(&resolved_entry)
                    .map_err(|e| format!("Sembolik bağ okunamadı: {}", e))?;
                std::os::unix::fs::symlink(&target, &dest_file)
                    .map_err(|e| format!("Sembolik bağ çöpe taşınamadı: {}", e))?;
                if let Err(e) = fs::remove_file(&resolved_entry) {
                    let _ = fs::remove_file(&dest_file);
                    let _ = fs::remove_file(&dest_info);
                    return Err(format!("Sembolik bağ kaynaktan kaldırılamadı: {}", e));
                }
            }
            #[cfg(not(unix))]
            {
                if let Err(e) = fs::remove_file(&resolved_entry) {
                    let _ = fs::remove_file(&dest_info);
                    return Err(format!("Sembolik bağ kaldırılamadı: {}", e));
                }
            }
        } else if resolved_entry.is_dir() {
            let status = Command::new("mv")
                .args(["--", &resolved_str, &dest_file.to_string_lossy().to_string()])
                .status()
                .map_err(|e| format!("Dizin taşınamadı: {}", e))?;
            if !status.success() {
                let _ = fs::remove_file(&dest_info);
                return Err("Dizin çöp kutusuna taşınamadı.".to_string());
            }
        } else {
            if let Err(e) = fs::copy(&resolved_entry, &dest_file) {
                let _ = fs::remove_file(&dest_info);
                return Err(format!("Dosya çöp kutusuna kopyalanamadı: {}", e));
            }
            if let Err(e) = fs::remove_file(&resolved_entry) {
                let _ = fs::remove_file(&dest_file);
                let _ = fs::remove_file(&dest_info);
                return Err(format!("Dosya kaynaktan kaldırılamadı: {}", e));
            }
        }
    }
    Ok(format!("Çöp kutusuna taşındı: {}", file_name))
}

fn collect_trash_dir_items(trash_files: &Path, items: &mut Vec<DirectoryItem>) {
    if !trash_files.is_dir() {
        return;
    }
    if let Ok(entries) = fs::read_dir(trash_files) {
        for entry in entries.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let sym_meta = fs::symlink_metadata(&p).ok();
            let is_symlink = sym_meta
                .as_ref()
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false);
            let is_dir = !is_symlink && p.is_dir();
            let size = if is_dir {
                0
            } else {
                sym_meta.as_ref().map(|m| m.len()).unwrap_or(0)
            };
            let ext = p
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();
            let mtime = sym_meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            items.push(DirectoryItem {
                name,
                path: p.to_string_lossy().to_string(),
                is_dir,
                size_str: format_file_size(size),
                ext,
                is_hidden: false,
                size_bytes: size,
                mtime,
            });
        }
    }
}

#[tauri::command]
pub async fn list_trash() -> Result<Vec<DirectoryItem>, String> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
    let trash_files = home.join(".local/share/Trash/files");
    let mut items = Vec::new();
    collect_trash_dir_items(&trash_files, &mut items);

    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        if let Ok(home_meta) = fs::metadata(&home) {
            let ext_trash_name = format!(".Trash-{}", home_meta.uid());
            for base in ["/media", "/mnt", "/run/media"] {
                let bp = Path::new(base);
                if let Ok(l1) = fs::read_dir(bp) {
                    for e1 in l1.flatten() {
                        let p1 = e1.path();
                        if !p1.is_dir() {
                            continue;
                        }
                        let direct = p1.join(&ext_trash_name).join("files");
                        collect_trash_dir_items(&direct, &mut items);
                        if let Ok(l2) = fs::read_dir(&p1) {
                            for e2 in l2.flatten() {
                                let p2 = e2.path();
                                if p2.is_dir() {
                                    let nested = p2.join(&ext_trash_name).join("files");
                                    collect_trash_dir_items(&nested, &mut items);
                                }
                            }
                        }
                    }
                }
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
pub async fn restore_trash_item(fileName: String) -> Result<String, String> {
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

    let src_meta = fs::symlink_metadata(&file_path)
        .map_err(|_| "Geri yüklenecek dosya bulunamadı.".to_string())?;
    let is_symlink = src_meta.file_type().is_symlink();

    let mut target_dest = resolve_user_desktop_dir(&real_home).join(&fileName);
    if info_path.exists() {
        if let Ok(content) = fs::read_to_string(&info_path) {
            for line in content.lines() {
                if let Some(orig_path) = line.strip_prefix("Path=") {
                    let decoded = percent_decode_trash_path(orig_path.trim());
                    let p = PathBuf::from(decoded);
                    if !p.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
                        if let Some(parent) = p.parent() {
                            if let Ok(canon_parent) = fs::canonicalize(parent) {
                                if canon_parent.starts_with(&real_home)
                                    || canon_parent.starts_with("/tmp")
                                    || canon_parent.starts_with("/media")
                                    || canon_parent.starts_with("/mnt")
                                {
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

    let safe_dest = unique_restore_dest(&target_dest);
    if fs::rename(&file_path, &safe_dest).is_err() {
        if is_symlink {
            #[cfg(unix)]
            {
                let link_target = fs::read_link(&file_path)
                    .map_err(|e| format!("Sembolik bağ okunamadı: {}", e))?;
                std::os::unix::fs::symlink(&link_target, &safe_dest)
                    .map_err(|e| format!("Sembolik bağ geri yüklenemedi: {}", e))?;
                let _ = fs::remove_file(&file_path);
            }
            #[cfg(not(unix))]
            {
                return Err("Sembolik bağ bu platformda geri yüklenemedi.".to_string());
            }
        } else if src_meta.is_dir() {
            let status = Command::new("mv")
                .args([
                    "--",
                    &file_path.to_string_lossy().to_string(),
                    &safe_dest.to_string_lossy().to_string(),
                ])
                .status()
                .map_err(|e| format!("Klasör geri yüklenemedi: {}", e))?;
            if !status.success() {
                return Err("Klasör çöp kutusundan geri yüklenemedi.".to_string());
            }
        } else {
            fs::copy(&file_path, &safe_dest)
                .map_err(|e| format!("Dosya geri yüklenemedi: {}", e))?;
            fs::remove_file(&file_path)
                .map_err(|e| format!("Çöp kopyası temizlenemedi: {}", e))?;
        }
    }
    let _ = fs::remove_file(info_path);
    Ok(format!("Geri yüklendi: {}", safe_dest.to_string_lossy()))
}

#[tauri::command]
pub async fn empty_trash() -> Result<String, String> {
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

pub(crate) fn is_safe_archive_entry(entry: &str) -> bool {
    let trimmed = entry.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.contains('\0')
        || trimmed.starts_with('/')
        || trimmed.starts_with('\\')
        || (trimmed.len() >= 2 && trimmed.as_bytes()[1] == b':')
    {
        return false;
    }
    let normalized = trimmed.replace('\\', "/");
    let low = normalized.to_lowercase();
    for seg in normalized.split('/') {
        if seg == ".." {
            return false;
        }
    }
    const BLOCKED_ARCHIVE_SEGMENTS: &[&str] = &[
        ".bashrc",
        ".profile",
        ".bash_profile",
        ".zshrc",
        ".zprofile",
        ".xinitrc",
        ".xsession",
        ".vault_secret",
        "vault.enc",
        "lock.hash",
        "credentials.dat",
    ];
    for seg in low.split('/') {
        if BLOCKED_ARCHIVE_SEGMENTS.contains(&seg) {
            return false;
        }
    }
    if low.starts_with(".ssh/")
        || low.contains("/.ssh/")
        || low.starts_with(".config/autostart/")
        || low.contains("/.config/autostart/")
        || low.starts_with(".local/share/applications/")
        || low.contains("/.local/share/applications/")
    {
        return false;
    }
    true
}

pub(crate) fn is_valid_mime_type(mime: &str) -> bool {
    let t = mime.trim();
    if t.is_empty() || t.len() > 128 || t.starts_with('-') {
        return false;
    }
    let Some((top, sub)) = t.split_once('/') else {
        return false;
    };
    !top.is_empty()
        && !sub.is_empty()
        && !sub.contains('/')
        && top
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'+' | b'.'))
        && sub
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'+' | b'.'))
}

fn check_archive_entries_safe(archive_canon: &str, lower: &str) -> Result<(), String> {
    let list_out = if lower.ends_with(".zip") {
        Command::new("unzip")
            .args(["-Z1", "--", archive_canon])
            .output()
    } else if lower.ends_with(".7z") {
        Command::new("7z")
            .args(["l", "-slt", "--", archive_canon])
            .output()
    } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        Command::new("tar").args(["-tzf", archive_canon]).output()
    } else if lower.ends_with(".tar.xz") || lower.ends_with(".txz") {
        Command::new("tar").args(["-tJf", archive_canon]).output()
    } else if lower.ends_with(".tar.bz2") {
        Command::new("tar").args(["-tjf", archive_canon]).output()
    } else {
        Command::new("tar").args(["-tf", archive_canon]).output()
    }
    .map_err(|e| format!("Arşiv içeriği doğrulanamadı: {}", e))?;

    if !list_out.status.success() {
        return Err(format!(
            "Arşiv içeriği okunamadı: {}",
            String::from_utf8_lossy(&list_out.stderr).trim()
        ));
    }

    let listing = String::from_utf8_lossy(&list_out.stdout);
    if lower.ends_with(".7z") {
        for line in listing.lines() {
            if let Some(entry) = line.strip_prefix("Path = ") {
                if !is_safe_archive_entry(entry) {
                    return Err(format!(
                        "Güvenlik İlkesi İhlali: Arşiv güvensiz dosya yolu içeriyor ('{}').",
                        entry
                    ));
                }
            }
        }
    } else {
        for line in listing.lines() {
            if !is_safe_archive_entry(line) {
                return Err(format!(
                    "Güvenlik İlkesi İhlali: Arşiv güvensiz dosya yolu içeriyor ('{}').",
                    line.trim()
                ));
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn extract_archive(archivePath: String, destDir: Option<String>) -> Result<String, String> {
    let p = path_sanitize_input(&archivePath)?;
    if let Ok(meta) = fs::symlink_metadata(&p) {
        if meta.file_type().is_symlink() {
            return Err("Güvenlik Hatası: Sembolik bağ üzerinden arşiv açılamaz.".to_string());
        }
    }
    if !p.is_file() {
        return Err("Arşiv dosyası bulunamadı.".to_string());
    }
    validate_non_system_path(&p, true)?;
    let canon_archive =
        fs::canonicalize(&p).map_err(|_| "Arşiv dosya yolu doğrulanamadı.".to_string())?;
    let archive_str = canon_archive.to_string_lossy().to_string();
    let archive_low = archive_str.to_lowercase();
    if SENSITIVE_FILE_PATTERNS
        .iter()
        .any(|pat| archive_low.contains(&pat.to_lowercase()))
    {
        return Err("Güvenlik Hatası: Hassas dizinlerden arşiv açılamaz.".to_string());
    }

    let dest_raw = destDir.unwrap_or_else(|| {
        canon_archive
            .parent()
            .unwrap_or_else(|| Path::new("/home/ankora"))
            .to_string_lossy()
            .to_string()
    });
    let dest_path = path_sanitize_input(&dest_raw)?;
    if let Ok(meta) = fs::symlink_metadata(&dest_path) {
        if meta.file_type().is_symlink() {
            return Err("Güvenlik Hatası: Sembolik bağ hedefine arşiv çıkarılamaz.".to_string());
        }
    }
    validate_non_system_path(&dest_path, true)?;
    let canon_dest = if dest_path.exists() {
        fs::canonicalize(&dest_path).map_err(|_| "Hedef klasör doğrulanamadı.".to_string())?
    } else {
        fs::create_dir_all(&dest_path).map_err(|e| format!("Hedef klasör oluşturulamadı: {}", e))?;
        fs::canonicalize(&dest_path).map_err(|_| "Hedef klasör doğrulanamadı.".to_string())?
    };
    validate_non_system_path(&canon_dest, true)?;
    let target_dest = canon_dest.to_string_lossy().to_string();

    check_archive_entries_safe(&archive_str, &archive_low)?;

    let res = if archive_low.ends_with(".zip") {
        Command::new("unzip")
            .args(["-q", "-o", "--", &archive_str, "-d", &target_dest])
            .output()
    } else if archive_low.ends_with(".tar.gz") || archive_low.ends_with(".tgz") {
        Command::new("tar")
            .args([
                "--no-same-owner",
                "--no-same-permissions",
                "-xzf",
                &archive_str,
                "-C",
                &target_dest,
            ])
            .output()
    } else if archive_low.ends_with(".tar.xz") || archive_low.ends_with(".txz") {
        Command::new("tar")
            .args([
                "--no-same-owner",
                "--no-same-permissions",
                "-xJf",
                &archive_str,
                "-C",
                &target_dest,
            ])
            .output()
    } else if archive_low.ends_with(".tar.bz2") {
        Command::new("tar")
            .args([
                "--no-same-owner",
                "--no-same-permissions",
                "-xjf",
                &archive_str,
                "-C",
                &target_dest,
            ])
            .output()
    } else if archive_low.ends_with(".7z") {
        Command::new("7z")
            .args(["x", "-y", &format!("-o{}", target_dest), "--", &archive_str])
            .output()
    } else {
        Command::new("tar")
            .args([
                "--no-same-owner",
                "--no-same-permissions",
                "-xf",
                &archive_str,
                "-C",
                &target_dest,
            ])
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
pub async fn create_archive(sourcePath: String, archiveType: String) -> Result<String, String> {
    let p = path_sanitize_input(&sourcePath)?;
    if let Ok(meta) = fs::symlink_metadata(&p) {
        if meta.file_type().is_symlink() {
            return Err("Güvenlik Hatası: Sembolik bağ doğrudan arşivlenemez.".to_string());
        }
    }
    if !p.exists() {
        return Err("Arşivlenecek dosya/klasör bulunamadı.".to_string());
    }
    validate_non_system_path(&p, true)?;
    let canon_src =
        fs::canonicalize(&p).map_err(|_| "Kaynak dosya yolu doğrulanamadı.".to_string())?;
    validate_non_system_path(&canon_src, true)?;
    let src_low = canon_src.to_string_lossy().to_lowercase();
    if SENSITIVE_FILE_PATTERNS
        .iter()
        .any(|pat| src_low.contains(&pat.to_lowercase()))
    {
        return Err("Güvenlik Hatası: Hassas dosyalar arşivlenemez.".to_string());
    }

    let parent = canon_src.parent().unwrap_or_else(|| Path::new("."));
    let file_name = canon_src
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    if file_name.is_empty() {
        return Err("Geçersiz kaynak dosya adı.".to_string());
    }

    let out_archive = if archiveType == "zip" {
        format!("{}.zip", canon_src.to_string_lossy())
    } else {
        format!("{}.tar.gz", canon_src.to_string_lossy())
    };

    let res = if archiveType == "zip" {
        Command::new("zip")
            .current_dir(parent)
            .args(["-r", "-q", &out_archive, "--", &file_name])
            .output()
    } else {
        Command::new("tar")
            .current_dir(parent)
            .args(["-czf", &out_archive, "--", &file_name])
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
pub struct FsProgressPayload {
    pub op: String,
    pub files_done: u32,
    pub total_files: u32,
    pub bytes_done: u64,
    pub total_bytes: u64,
    pub current: String,
}

pub struct CopyState {
    pub files: u32,
    pub total_files: u32,
    pub bytes: u64,
    pub total_bytes: u64,
    pub current: String,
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
pub async fn copy_path_c(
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
pub fn file_stat(path: String) -> Result<serde_json::Value, String> {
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
pub async fn path_fs_usage(path: String) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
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
    })
    .await
    .map_err(|e| format!("Disk kullanımı okunamadı: {}", e))?
}

#[tauri::command]
pub fn set_file_permissions(path: String, mode: String) -> Result<String, String> {
    let p = path_sanitize_input(&path)?;
    if let Ok(meta) = fs::symlink_metadata(&p) {
        if meta.file_type().is_symlink() {
            return Err("Güvenlik Hatası: Sembolik bağ izinleri değiştirilemez.".into());
        }
    }
    path_accessible_for_ops(&p)?;
    // Yalnızca 3 haneli ve çalıştırma biti (1) içermeyen okuma/yazma izinleri (örn: 644, 600, 444).
    // Çalıştırma izni yalnızca doğrulanmış set_file_executable üzerinden verilir.
    let mode_clean = mode.trim();
    if mode_clean.len() != 3 || !mode_clean.chars().all(|c| matches!(c, '0' | '2' | '4' | '6')) {
        return Err("Güvenlik İlkesi: İzin kümesi yalnızca çalıştırma biti içermeyen 3 haneli kodlar olabilir (ör: 644, 600).".into());
    }
    let out = Command::new("chmod")
        .args([mode_clean, "--", p.to_string_lossy().as_ref()])
        .status()
        .map_err(|e| e.to_string())?;
    if out.success() {
        Ok("İzinler güncellendi.".into())
    } else {
        Err("chmod başarısız oldu.".into())
    }
}

#[tauri::command]
pub fn set_file_executable(path: String, executable: bool) -> Result<String, String> {
    let p = path_sanitize_input(&path)?;
    if let Ok(meta) = fs::symlink_metadata(&p) {
        if meta.file_type().is_symlink() {
            return Err("Güvenlik Hatası: Sembolik bağa çalıştırma izni verilemez.".into());
        }
    }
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
        .args([bits, "--", p.to_string_lossy().as_ref()])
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
pub async fn print_file(path: String) -> Result<String, String> {
    let p = path_sanitize_input(&path)?;
    path_accessible_for_ops(&p)?;
    let out = Command::new("lp")
        .args(["--", p.to_string_lossy().as_ref()])
        .output();
    if out.map(|o| o.status.success()).unwrap_or(false) {
        return Ok("Dosya yazıcı kuyruğuna gönderildi.".into());
    }
    Err("Yazıcı bulunamadı: 'lp' komutu mevcut değil ya da kuyruk yok.".into())
}

#[tauri::command]
pub async fn email_file(path: String) -> Result<String, String> {
    let p = path_sanitize_input(&path)?;
    path_accessible_for_ops(&p)?;
    let mut cmd = Command::new("xdg-email");
    cmd.args(["--attach", p.to_string_lossy().as_ref()]);
    spawn_reaped(&mut cmd).map_err(|e| format!("E-posta uygulaması açılamadı: {}", e))?;
    Ok("E-posta uygulaması açıldı.".into())
}

// .desktop dosyasını kendi MimeType listesindeki türlerin varsayılan açıcısı yapar.
#[tauri::command]
pub async fn set_as_default_app(appPath: String) -> Result<String, String> {
    let p = path_sanitize_input(&appPath)?;
    if let Ok(meta) = fs::symlink_metadata(&p) {
        if meta.file_type().is_symlink() {
            return Err("Güvenlik Hatası: Sembolik bağ varsayılan uygulama olarak atanamaz.".into());
        }
    }
    let canon = fs::canonicalize(&p).map_err(|_| "Masaüstü dosyası bulunamadı.".to_string())?;
    let canon_str = canon.to_string_lossy();
    let in_sys_apps = canon_str.starts_with("/usr/share/applications/")
        || canon_str.starts_with("/usr/local/share/applications/");
    if !in_sys_apps {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
        let home_real = fs::canonicalize(&home).unwrap_or(home);
        if !canon.starts_with(&home_real) {
            return Err(
                "Güvenlik Hatası: Yalnızca uygulama veya kullanıcı klasörlerindeki .desktop dosyaları atanabilir."
                    .into(),
            );
        }
    }
    let desktop_id = canon
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    if !desktop_id.ends_with(".desktop") || desktop_id.starts_with('-') {
        return Err("Geçersiz masaüstü dosya adı (.desktop gereklidir).".into());
    }
    let content =
        fs::read_to_string(&canon).map_err(|e| format!("Masaüstü dosyası okunamadı: {}", e))?;
    let mut mimes: Vec<String> = Vec::new();
    for line in content.lines() {
        if let Some(v) = line.strip_prefix("MimeType=") {
            mimes.extend(
                v.split(';')
                    .map(|m| m.trim().to_string())
                    .filter(|m| is_valid_mime_type(m)),
            );
        }
    }
    if mimes.is_empty() {
        return Err("Bu masaüstü dosyası geçerli MimeType satırı içermiyor.".into());
    }
    let mut args: Vec<String> = vec!["default".to_string(), desktop_id.clone()];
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
pub fn create_symlink(sourcePath: String, linkPath: String) -> Result<String, String> {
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
pub async fn move_path(sourcePath: String, destPath: String) -> Result<String, String> {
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
                "--",
                src.to_string_lossy().as_ref(),
                dest.to_string_lossy().as_ref(),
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpotlightSearchResult {
    pub name: String,
    pub path: String,
    pub ext: String,
    pub is_dir: bool,
    pub size_str: String,
}

#[tauri::command]
pub async fn spotlight_search_files(query: String) -> Result<Vec<SpotlightSearchResult>, String> {
    let clean_q = query.trim();
    if clean_q.is_empty() {
        return Ok(Vec::new());
    }

    let mut results = Vec::new();
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
    let mut search_roots: Vec<PathBuf> = Vec::new();
    if let Ok(xdg) = get_xdg_user_dirs() {
        for p in [
            xdg.desktop,
            xdg.documents,
            xdg.download,
            xdg.pictures,
            xdg.music,
            xdg.videos,
        ] {
            let pb = PathBuf::from(p);
            if !search_roots.contains(&pb) {
                search_roots.push(pb);
            }
        }
    }
    for sub in [
        "Masaüstü",
        "Belgeler",
        "İndirilenler",
        "Resimler",
        "Müzik",
        "Videolar",
        "Desktop",
        "Documents",
        "Downloads",
        "Pictures",
        "Music",
        "Videos",
    ] {
        let pb = home.join(sub);
        if !search_roots.contains(&pb) {
            search_roots.push(pb);
        }
    }
    if !search_roots.contains(&home) {
        search_roots.push(home.clone());
    }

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

#[derive(Serialize, Deserialize, Clone)]
pub struct OpenWithAppInfo {
    pub id: String,
    pub name: String,
    pub exec: String,
    pub icon: String,
    pub is_default: bool,
}

#[tauri::command]
pub async fn get_open_with_apps(file_path: String) -> Result<Vec<OpenWithAppInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || {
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
    })
    .await
    .map_err(|e| format!("Birlikte aç uygulamaları okunamadı: {}", e))?
}

// ============================================================================
// Ankora 5.2 Spark — Linux inotify Canlı İzleyici, Hızlı Bakış ve Komut Merkezi
// ============================================================================

#[cfg(target_os = "linux")]
pub(crate) fn spawn_desktop_and_apps_watcher(app_handle: tauri::AppHandle) {
    use std::collections::HashMap;
    use std::ffi::{c_char, c_int, c_void, CString};
    use std::time::{Duration, Instant};

    const IN_NONBLOCK: c_int = 0x0000_0800;
    const IN_CLOEXEC: c_int = 0x0008_0000;
    const IN_MODIFY: u32 = 0x0000_0002;
    const IN_CLOSE_WRITE: u32 = 0x0000_0008;
    const IN_MOVED_FROM: u32 = 0x0000_0040;
    const IN_MOVED_TO: u32 = 0x0000_0080;
    const IN_CREATE: u32 = 0x0000_0100;
    const IN_DELETE: u32 = 0x0000_0200;
    const WATCH_MASK: u32 =
        IN_MODIFY | IN_CLOSE_WRITE | IN_MOVED_FROM | IN_MOVED_TO | IN_CREATE | IN_DELETE;

    #[repr(C)]
    struct InotifyEventHeader {
        wd: c_int,
        mask: u32,
        cookie: u32,
        len: u32,
    }

    extern "C" {
        fn inotify_init1(flags: c_int) -> c_int;
        fn inotify_add_watch(fd: c_int, pathname: *const c_char, mask: u32) -> c_int;
        fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
        fn close(fd: c_int) -> c_int;
    }

    std::thread::spawn(move || {
        let fd = unsafe { inotify_init1(IN_NONBLOCK | IN_CLOEXEC) };
        if fd < 0 {
            return;
        }
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
        let mut watch_targets: Vec<(PathBuf, &'static str)> = vec![
            (home.join("Masaüstü"), "desktop"),
            (home.join("Desktop"), "desktop"),
            (home.join(".local/share/Trash/files"), "trash"),
            (home.join(".local/share/applications"), "apps"),
            (home.join(".local/share/flatpak/exports/share/applications"), "apps"),
            (home.join(".local/bin"), "apps"),
            (PathBuf::from("/usr/share/applications"), "apps"),
            (PathBuf::from("/usr/local/share/applications"), "apps"),
            (PathBuf::from("/var/lib/flatpak/exports/share/applications"), "apps"),
        ];
        if let Ok(xdg) = get_xdg_user_dirs() {
            let xdg_desk = PathBuf::from(xdg.desktop);
            if !watch_targets.iter().any(|(p, _)| p == &xdg_desk) {
                watch_targets.push((xdg_desk, "desktop"));
            }
        }

        let mut wd_kind: HashMap<c_int, &'static str> = HashMap::new();
        for (dir, kind) in watch_targets {
            if dir.is_dir() {
                if let Ok(cpath) = CString::new(dir.to_string_lossy().as_bytes()) {
                    let wd = unsafe { inotify_add_watch(fd, cpath.as_ptr(), WATCH_MASK) };
                    if wd >= 0 {
                        wd_kind.insert(wd, kind);
                    }
                }
            }
        }
        if wd_kind.is_empty() {
            unsafe {
                close(fd);
            }
            return;
        }

        let mut buf = [0u8; 4096];
        let mut last_desktop = Instant::now() - Duration::from_secs(5);
        let mut last_apps = Instant::now() - Duration::from_secs(5);
        let mut last_trash = Instant::now() - Duration::from_secs(5);
        let debounce = Duration::from_millis(250);
        let hdr_size = std::mem::size_of::<InotifyEventHeader>();

        loop {
            let n = unsafe { read(fd, buf.as_mut_ptr() as *mut c_void, buf.len()) };
            if n > 0 {
                let mut offset = 0usize;
                let total = n as usize;
                let mut hit_desktop = false;
                let mut hit_apps = false;
                let mut hit_trash = false;
                while offset + hdr_size <= total {
                    let hdr = unsafe {
                        std::ptr::read_unaligned(buf.as_ptr().add(offset) as *const InotifyEventHeader)
                    };
                    if let Some(&kind) = wd_kind.get(&hdr.wd) {
                        match kind {
                            "desktop" => hit_desktop = true,
                            "apps" => hit_apps = true,
                            "trash" => hit_trash = true,
                            _ => {}
                        }
                    }
                    let step = hdr_size.saturating_add(hdr.len as usize);
                    if step == 0 {
                        break;
                    }
                    offset = offset.saturating_add(step);
                }
                let now = Instant::now();
                if hit_desktop && now.duration_since(last_desktop) >= debounce {
                    last_desktop = now;
                    let _ = app_handle.emit("ankora://desktop-changed", serde_json::json!({"source": "inotify"}));
                }
                if hit_apps && now.duration_since(last_apps) >= debounce {
                    last_apps = now;
                    let _ = app_handle.emit("ankora://apps-changed", serde_json::json!({"source": "inotify"}));
                }
                if hit_trash && now.duration_since(last_trash) >= debounce {
                    last_trash = now;
                    let _ = app_handle.emit("ankora://trash-changed", serde_json::json!({"source": "inotify"}));
                }
            }
            std::thread::sleep(Duration::from_millis(160));
        }
    });
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct QuickLookPayload {
    pub name: String,
    pub path: String,
    pub kind: String,
    pub mime: String,
    pub size_bytes: u64,
    pub size_str: String,
    pub mtime: u64,
    pub preview_text: Option<String>,
    pub line_count: usize,
    pub can_preview: bool,
}

#[tauri::command]
pub async fn quick_look_file(path: String) -> Result<QuickLookPayload, String> {
    let clean = path.trim().to_string();
    if clean.is_empty() || clean.contains('\0') {
        return Err("Geçersiz dosya yolu.".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let p = PathBuf::from(&clean);
        let canon = fs::canonicalize(&p).map_err(|_| "Dosya bulunamadı.".to_string())?;
        let canon_str = canon.to_string_lossy().to_string();
        let low_path = canon_str.to_lowercase();
        if SENSITIVE_FILE_PATTERNS.iter().any(|pat| low_path.contains(pat)) {
            return Err("Güvenlik İlkesi: Hassas sistem dosyaları önizlenemez.".to_string());
        }
        let meta = fs::metadata(&canon).map_err(|e| format!("Dosya bilgisi okunamadı: {}", e))?;
        let name = canon
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| clean.clone());
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if meta.is_dir() {
            let count = fs::read_dir(&canon).map(|it| it.count()).unwrap_or(0);
            return Ok(QuickLookPayload {
                name,
                path: canon_str,
                kind: "folder".to_string(),
                mime: "inode/directory".to_string(),
                size_bytes: 0,
                size_str: format!("{} öğe", count),
                mtime,
                preview_text: None,
                line_count: count,
                can_preview: true,
            });
        }
        let size_bytes = meta.len();
        let size_str = format_file_size(size_bytes);
        let ext = canon
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let (kind, mime) = match ext.as_str() {
            "png" => ("image", "image/png"),
            "jpg" | "jpeg" => ("image", "image/jpeg"),
            "webp" => ("image", "image/webp"),
            "gif" => ("image", "image/gif"),
            "svg" => ("image", "image/svg+xml"),
            "mp4" | "webm" | "mkv" | "mov" => ("video", "video/mp4"),
            "mp3" | "ogg" | "wav" | "flac" | "m4a" => ("audio", "audio/mpeg"),
            "pdf" => ("pdf", "application/pdf"),
            "rs" | "js" | "ts" | "py" | "sh" | "c" | "cpp" | "h" | "css" | "html" | "json"
            | "toml" | "yaml" | "yml" | "xml" | "sql" => ("code", "text/plain"),
            "txt" | "md" | "log" | "conf" | "ini" | "csv" => ("text", "text/plain"),
            _ => ("binary", "application/octet-stream"),
        };

        let mut preview_text: Option<String> = None;
        let mut line_count: usize = 0;

        if kind == "text" || kind == "code" {
            if let Ok(mut f) = fs::File::open(&canon) {
                let mut buf = vec![0u8; 65_536];
                if let Ok(n) = f.read(&mut buf) {
                    buf.truncate(n);
                    let txt = String::from_utf8_lossy(&buf).to_string();
                    line_count = txt.lines().count();
                    preview_text = Some(txt);
                }
            }
        } else if kind == "pdf" {
            #[cfg(target_os = "linux")]
            {
                if let Ok(out) = Command::new("pdftotext")
                    .args(["-l", "3", "-q", &canon_str, "-"])
                    .output()
                {
                    if out.status.success() {
                        let txt: String = String::from_utf8_lossy(&out.stdout)
                            .chars()
                            .take(16_000)
                            .collect();
                        if !txt.trim().is_empty() {
                            line_count = txt.lines().count();
                            preview_text = Some(txt);
                        }
                    }
                }
            }
        }

        let can_preview = kind != "binary";
        Ok(QuickLookPayload {
            name,
            path: canon_str,
            kind: kind.to_string(),
            mime: mime.to_string(),
            size_bytes,
            size_str,
            mtime,
            preview_text,
            line_count,
            can_preview,
        })
    })
    .await
    .map_err(|e| format!("Hızlı Bakış hatası: {}", e))?
}

// Güvenli saf Rust aritmetik değerlendirici (+, -, *, /, %, parantez)
pub(crate) fn eval_safe_math(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.len() > 96 {
        return None;
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '*' | '/' | '%' | '(' | ')' | '.' | ' '))
    {
        return None;
    }
    if !trimmed.chars().any(|c| matches!(c, '+' | '-' | '*' | '/' | '%')) {
        return None;
    }
    #[derive(Clone, Copy, PartialEq)]
    enum Tok {
        Num(f64),
        Plus,
        Minus,
        Star,
        Slash,
        Percent,
        LParen,
        RParen,
    }
    let mut toks = Vec::new();
    let bytes = trimmed.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b' ' => i += 1,
            b'+' => { toks.push(Tok::Plus); i += 1; }
            b'-' => { toks.push(Tok::Minus); i += 1; }
            b'*' => { toks.push(Tok::Star); i += 1; }
            b'/' => { toks.push(Tok::Slash); i += 1; }
            b'%' => { toks.push(Tok::Percent); i += 1; }
            b'(' => { toks.push(Tok::LParen); i += 1; }
            b')' => { toks.push(Tok::RParen); i += 1; }
            b'0'..=b'9' | b'.' => {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    i += 1;
                }
                let s = std::str::from_utf8(&bytes[start..i]).ok()?;
                let v = s.parse::<f64>().ok()?;
                if !v.is_finite() {
                    return None;
                }
                toks.push(Tok::Num(v));
            }
            _ => return None,
        }
    }
    struct Parser {
        toks: Vec<Tok>,
        pos: usize,
    }
    impl Parser {
        fn peek(&self) -> Option<Tok> {
            self.toks.get(self.pos).copied()
        }
        fn parse_expr(&mut self) -> Option<f64> {
            let mut v = self.parse_term()?;
            while let Some(t) = self.peek() {
                match t {
                    Tok::Plus => { self.pos += 1; v += self.parse_term()?; }
                    Tok::Minus => { self.pos += 1; v -= self.parse_term()?; }
                    _ => break,
                }
            }
            Some(v)
        }
        fn parse_term(&mut self) -> Option<f64> {
            let mut v = self.parse_unary()?;
            while let Some(t) = self.peek() {
                match t {
                    Tok::Star => { self.pos += 1; v *= self.parse_unary()?; }
                    Tok::Slash => {
                        self.pos += 1;
                        let r = self.parse_unary()?;
                        if r == 0.0 { return None; }
                        v /= r;
                    }
                    Tok::Percent => {
                        self.pos += 1;
                        let r = self.parse_unary()?;
                        if r == 0.0 { return None; }
                        v %= r;
                    }
                    _ => break,
                }
            }
            Some(v)
        }
        fn parse_unary(&mut self) -> Option<f64> {
            match self.peek() {
                Some(Tok::Minus) => { self.pos += 1; Some(-self.parse_unary()?) }
                Some(Tok::Plus) => { self.pos += 1; self.parse_unary() }
                _ => self.parse_primary(),
            }
        }
        fn parse_primary(&mut self) -> Option<f64> {
            match self.peek()? {
                Tok::Num(v) => { self.pos += 1; Some(v) }
                Tok::LParen => {
                    self.pos += 1;
                    let v = self.parse_expr()?;
                    if self.peek() != Some(Tok::RParen) {
                        return None;
                    }
                    self.pos += 1;
                    Some(v)
                }
                _ => None,
            }
        }
    }
    let mut parser = Parser { toks, pos: 0 };
    let val = parser.parse_expr()?;
    if parser.pos != parser.toks.len() || !val.is_finite() {
        return None;
    }
    if (val - val.round()).abs() < 1e-9 && val.abs() < 1e15 {
        Some(format!("{}", val.round() as i64))
    } else {
        let s = format!("{:.6}", val);
        Some(s.trim_end_matches('0').trim_end_matches('.').to_string())
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CommandCenterAction {
    pub id: String,
    pub label: String,
    pub label_en: String,
    pub category: String,
    pub action: String,
}

pub(crate) fn match_system_actions(query: &str) -> Vec<CommandCenterAction> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    const CATALOG: &[(&str, &str, &str, &str, &str, &[&str])] = &[
        ("night-light", "Gece Modunu Aç / Kapat", "Toggle Night Light", "display", "toggle_night_light", &["gece", "night", "mavi", "ekran", "göz"]),
        ("extend-display", "İkinci Ekranı Genişlet", "Extend Secondary Display", "display", "extend_display", &["ikinci", "ekran", "monitör", "monitor", "genişlet", "extend", "projeksiyon"]),
        ("power-saver", "Pil Tasarrufu Modu", "Enable Power Saver", "power", "power_saver", &["pil", "batarya", "tasarruf", "power", "battery", "güç"]),
        ("dnd", "Rahatsız Etme Modu", "Toggle Do Not Disturb", "focus", "toggle_dnd", &["rahatsız", "odak", "focus", "dnd", "sessiz", "bildirim"]),
        ("doctor", "Sistem Doktorunu Çalıştır", "Run System Doctor", "system", "run_doctor", &["doktor", "doctor", "onar", "sağlık", "bakım", "repair"]),
        ("time-machine", "Zaman Makinesi (Anlık Görüntü)", "Time Machine Snapshot", "system", "open_snapshots", &["zaman", "makine", "yedek", "snapshot", "btrfs", "geri al"]),
        ("phone-bridge", "Telefon Köprüsünü Aç", "Open Phone Bridge", "connect", "open_phone_bridge", &["telefon", "phone", "qr", "kdeconnect", "pano", "eşleştir"]),
        ("language", "Dil Değiştir (TR / EN)", "Switch Language (TR / EN)", "system", "open_language", &["dil", "ingilizce", "türkçe", "language", "english", "locale"]),
        ("gaming-hub", "Oyun ve Windows Kapsül Merkezi", "Gaming & Windows Capsule Hub", "gaming", "open_gaming_hub", &["oyun", "game", "windows", "exe", "wine", "kapsül", "proton"]),
        ("lock", "Ekranı Kilitle", "Lock Screen", "security", "lock_screen", &["kilitle", "kilit", "lock"]),
        ("screenshot", "Ekran Görüntüsü Al", "Take Screenshot", "utility", "take_screenshot", &["ekran görüntüsü", "screenshot", "yakala"]),
        ("ai-assistant", "Yapay Zekâ Asistanına Sor", "Ask AI Assistant", "ai", "open_ai", &["ai", "yapay", "sor", "özetle", "antigravity", "ollama"]),
    ];
    let mut out = Vec::new();
    for (id, label, label_en, cat, action, keys) in CATALOG {
        if keys.iter().any(|k| q.contains(k) || k.contains(q.as_str()))
            || label.to_lowercase().contains(&q)
            || label_en.to_lowercase().contains(&q)
        {
            out.push(CommandCenterAction {
                id: (*id).to_string(),
                label: (*label).to_string(),
                label_en: (*label_en).to_string(),
                category: (*cat).to_string(),
                action: (*action).to_string(),
            });
        }
    }
    out
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CommandCenterResult {
    pub math_result: Option<String>,
    pub actions: Vec<CommandCenterAction>,
    pub apps: Vec<XdgApplication>,
    pub files: Vec<SpotlightSearchResult>,
}

#[tauri::command]
pub async fn command_center_search(query: String) -> Result<CommandCenterResult, String> {
    let clean_q = query.trim().to_string();
    if clean_q.is_empty() {
        return Ok(CommandCenterResult {
            math_result: None,
            actions: vec![],
            apps: vec![],
            files: vec![],
        });
    }
    tauri::async_runtime::spawn_blocking(move || {
        let math_result = eval_safe_math(&clean_q);
        let actions = match_system_actions(&clean_q);
        let q_low = clean_q.to_lowercase();

        let apps: Vec<XdgApplication> = crate::store::scan_xdg_applications_blocking()
            .unwrap_or_default()
            .into_iter()
            .filter(|a| {
                a.name.to_lowercase().contains(&q_low)
                    || a.id.to_lowercase().contains(&q_low)
                    || a.comment.to_lowercase().contains(&q_low)
            })
            .take(10)
            .collect();

        let mut files: Vec<SpotlightSearchResult> = Vec::new();
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
        let mut roots = Vec::new();
        if let Ok(xdg) = get_xdg_user_dirs() {
            for p in [xdg.desktop, xdg.documents, xdg.download, xdg.pictures, xdg.videos, xdg.music] {
                let pb = PathBuf::from(p);
                if pb.is_dir() && !roots.contains(&pb) {
                    roots.push(pb);
                }
            }
        }
        if roots.is_empty() {
            roots.push(home);
        }
        fn walk_bounded(dir: &Path, q: &str, depth: u8, out: &mut Vec<SpotlightSearchResult>) {
            if depth == 0 || out.len() >= 15 {
                return;
            }
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    if out.len() >= 15 {
                        break;
                    }
                    let fname = entry.file_name().to_string_lossy().to_string();
                    if fname.starts_with('.') {
                        continue;
                    }
                    let path = entry.path();
                    let is_dir = path.is_dir();
                    if fname.to_lowercase().contains(q) {
                        let ext = path
                            .extension()
                            .and_then(|s| s.to_str())
                            .unwrap_or("")
                            .to_lowercase();
                        let size = if is_dir {
                            0
                        } else {
                            entry.metadata().map(|m| m.len()).unwrap_or(0)
                        };
                        let pstr = path.to_string_lossy().to_string();
                        if !out.iter().any(|r| r.path == pstr) {
                            out.push(SpotlightSearchResult {
                                name: fname,
                                path: pstr,
                                ext,
                                is_dir,
                                size_str: if is_dir {
                                    "Klasör".to_string()
                                } else {
                                    format_file_size(size)
                                },
                            });
                        }
                    }
                    if is_dir && depth > 1 {
                        walk_bounded(&path, q, depth - 1, out);
                    }
                }
            }
        }
        for r in &roots {
            walk_bounded(r, &q_low, 2, &mut files);
            if files.len() >= 15 {
                break;
            }
        }

        Ok(CommandCenterResult {
            math_result,
            actions,
            apps,
            files,
        })
    })
    .await
    .map_err(|e| format!("Komut Merkezi arama hatası: {}", e))?
}
