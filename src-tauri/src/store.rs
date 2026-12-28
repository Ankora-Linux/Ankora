use base64::Engine;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use crate::common::*;
use crate::files::{get_xdg_user_dirs, resolve_user_desktop_dir};

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn clean_desktop_exec(val: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut chars = val.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && !in_single {
            cur.push(ch);
            if let Some(next) = chars.next() {
                cur.push(next);
            }
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = !in_single;
            cur.push(ch);
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
            cur.push(ch);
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

    let cleaned: Vec<String> = out
        .into_iter()
        .filter_map(|tok| {
            let unquoted = tok.trim_matches(|c| c == '"' || c == '\'');
            if matches!(
                unquoted,
                "%f" | "%F" | "%u" | "%U" | "%d" | "%D" | "%n" | "%N" | "%i" | "%c" | "%k" | "%v" | "%m"
            ) {
                return None;
            }
            Some(tok.replace("%%", "%"))
        })
        .collect();
    cleaned.join(" ")
}

const CORE_HIDDEN_DESKTOP_IDS: &[&str] = &[
    "ayaz",
    "ayaz-de",
    "openbox",
    "lxpolkit",
    "xfce4-session-logout",
    "gnome-session",
    "ksmserver",
    "ankora-deb-installer",
    "ankora-exe-advisor",
    "ankora-ai-bubble",
];

const INSTALLER_DESKTOP_IDS: &[&str] = &[
    "ankora-install",
    "ankora-installer",
    "calamares",
];

pub(crate) fn should_hide_for_only_show_in(
    only_show_in: &[String],
    file_stem_lower: &str,
) -> bool {
    if only_show_in.is_empty() || only_show_in.iter().any(|d| d == "ayaz") {
        return false;
    }
    // Yalnızca başka bir masaüstü kabuğunun kendine özgü çekirdek ayar/panel
    // bileşenlerini gizle; pavucontrol, blueman, yazıcı ayarları gibi ortak
    // X11/GTK uygulamaları AyazDE menüsünde görünür kalır.
    if only_show_in
        .iter()
        .all(|d| matches!(d.as_str(), "kde" | "plasma"))
    {
        return true;
    }
    if only_show_in.iter().all(|d| d == "xfce")
        && (file_stem_lower.starts_with("xfce4-")
            || file_stem_lower.starts_with("xfce-")
            || file_stem_lower == "thunar"
            || file_stem_lower.starts_with("thunar-"))
    {
        return true;
    }
    if only_show_in.iter().all(|d| d == "gnome")
        && (file_stem_lower.starts_with("gnome-control-center")
            || file_stem_lower.starts_with("org.gnome.settings")
            || file_stem_lower.starts_with("gnome-session"))
    {
        return true;
    }
    false
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn try_exec_available(try_exec: &str) -> bool {
    let te = try_exec.trim();
    if te.is_empty() {
        return true;
    }
    let p = Path::new(te);
    if p.is_absolute() {
        return p.is_file();
    }
    for dir in [
        "/usr/local/bin",
        "/usr/bin",
        "/bin",
        "/usr/local/sbin",
        "/usr/sbin",
        "/sbin",
        "/usr/games",
    ] {
        if Path::new(dir).join(te).is_file() {
            return true;
        }
    }
    false
}

pub(crate) fn parse_desktop_entry_str(
    content: &str,
    path: &Path,
    is_live: bool,
    check_try_exec: bool,
) -> Option<XdgApplication> {
    parse_desktop_entry_str_for_lang(content, path, is_live, check_try_exec, "tr_TR.UTF-8")
}

pub(crate) fn parse_desktop_entry_str_for_lang(
    content: &str,
    path: &Path,
    is_live: bool,
    check_try_exec: bool,
    lang: &str,
) -> Option<XdgApplication> {
    let mut entry_type = String::new();
    let mut name = String::new();
    let mut name_tr = String::new();
    let mut name_en = String::new();
    let mut exec = String::new();
    let mut try_exec = String::new();
    let mut icon = String::new();
    let mut comment = String::new();
    let mut comment_tr = String::new();
    let mut comment_en = String::new();
    let mut startup_wm_class = String::new();
    let mut categories = Vec::new();
    let mut nodisplay = false;
    let mut hidden = false;
    let mut terminal = false;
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
                "Type" if entry_type.is_empty() => entry_type = val.to_string(),
                "Name" if name.is_empty() => name = val.to_string(),
                "Name[tr]" | "Name[tr_TR]" if name_tr.is_empty() => name_tr = val.to_string(),
                "Name[en]" | "Name[en_US]" if name_en.is_empty() => name_en = val.to_string(),
                "Exec" if exec.is_empty() => {
                    exec = clean_desktop_exec(val);
                }
                "TryExec" if try_exec.is_empty() => try_exec = val.to_string(),
                "Icon" if icon.is_empty() => icon = val.to_string(),
                "Comment" if comment.is_empty() => comment = val.to_string(),
                "Comment[tr]" | "Comment[tr_TR]" if comment_tr.is_empty() => {
                    comment_tr = val.to_string()
                }
                "Comment[en]" | "Comment[en_US]" if comment_en.is_empty() => {
                    comment_en = val.to_string()
                }
                "StartupWMClass" if startup_wm_class.is_empty() => {
                    startup_wm_class = val.to_string()
                }
                "NoDisplay" => nodisplay = val.eq_ignore_ascii_case("true"),
                "Hidden" => hidden = val.eq_ignore_ascii_case("true"),
                "Terminal" => terminal = val.eq_ignore_ascii_case("true"),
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

    if !entry_type.is_empty() && !entry_type.eq_ignore_ascii_case("application") {
        return None;
    }

    let file_stem = path.file_stem()?.to_string_lossy().to_string();
    let stem_lower = file_stem.to_ascii_lowercase();

    if CORE_HIDDEN_DESKTOP_IDS.contains(&stem_lower.as_str()) {
        return None;
    }
    if !is_live && INSTALLER_DESKTOP_IDS.contains(&stem_lower.as_str()) {
        return None;
    }

    if not_show_in.iter().any(|d| d == "ayaz")
        || should_hide_for_only_show_in(&only_show_in, &stem_lower)
    {
        return None;
    }

    if nodisplay || hidden || exec.is_empty() {
        return None;
    }
    if check_try_exec && !try_exec.is_empty() && !try_exec_available(&try_exec) {
        return None;
    }

    let prefer_english = lang.trim().to_ascii_lowercase().starts_with("en");
    let final_name = if prefer_english {
        if !name_en.is_empty() {
            name_en
        } else if !name.is_empty() {
            name
        } else {
            name_tr
        }
    } else if !name_tr.is_empty() {
        name_tr
    } else {
        name
    };
    if final_name.is_empty() {
        return None;
    }
    let final_comment = if prefer_english {
        if !comment_en.is_empty() {
            comment_en
        } else if !comment.is_empty() {
            comment
        } else {
            comment_tr
        }
    } else if !comment_tr.is_empty() {
        comment_tr
    } else {
        comment
    };

    Some(XdgApplication {
        id: file_stem,
        name: final_name,
        exec,
        icon,
        comment: final_comment,
        categories,
        desktop_file: path.to_string_lossy().to_string(),
        is_installed_by_user: false,
        terminal,
        startup_wm_class,
    })
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_desktop_entry(path: &Path) -> Option<XdgApplication> {
    let content = fs::read_to_string(path).ok()?;
    let lang = current_language();
    parse_desktop_entry_str_for_lang(&content, path, is_live_session_inner(), true, &lang)
}

#[tauri::command]
pub async fn scan_xdg_applications() -> Result<Vec<XdgApplication>, String> {
    // .desktop dizinleri diske yayılmış bir tarama; ana olay döngüsünü
    // bloklamasın diye çalışma havuzuna devredilir.
    tauri::async_runtime::spawn_blocking(scan_xdg_applications_blocking)
        .await
        .map_err(|e| format!("XDG taraması yürütülemedi: {}", e))?
}

fn collect_desktop_files_recursive(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    if depth == 0 || !dir.is_dir() {
        return;
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if depth > 1 {
                    collect_desktop_files_recursive(&path, depth - 1, out);
                }
            } else if path.extension().and_then(|s| s.to_str()) == Some("desktop") {
                out.push(path);
            }
        }
    }
}

pub(crate) fn scan_xdg_applications_blocking() -> Result<Vec<XdgApplication>, String> {
    #[cfg(target_os = "linux")]
    {
        let mut apps = Vec::new();
        let mut seen_ids = std::collections::HashSet::new();
        let user_apps_dir = dirs::data_dir()
            .map(|d| d.join("applications"))
            .unwrap_or_default();
        let user_flatpak_dir = dirs::data_dir()
            .map(|d| d.join("flatpak/exports/share/applications"))
            .unwrap_or_default();
        let flatpak_sys_dir = PathBuf::from("/var/lib/flatpak/exports/share/applications");
        // XDG öncelik sırası: kullanıcı dizinleri sistem dizinlerini geçersiz kılar
        // (kullanıcının gizlediği veya özelleştirdiği .desktop kayıtları korunur).
        let search_dirs = [
            user_apps_dir.clone(),
            user_flatpak_dir.clone(),
            PathBuf::from("/usr/local/share/applications"),
            flatpak_sys_dir.clone(),
            PathBuf::from("/usr/share/applications"),
        ];

        for dir in &search_dirs {
            if dir.exists() {
                let mut desktop_paths = Vec::new();
                collect_desktop_files_recursive(dir, 2, &mut desktop_paths);
                for path in desktop_paths {
                    let Some(stem) = path.file_stem().map(|s| s.to_string_lossy().to_string()) else {
                        continue;
                    };
                    if !seen_ids.insert(stem) {
                        continue;
                    }
                    if let Some(mut app) = parse_desktop_entry(&path) {
                        // Kullanıcı dizinleri veya Flatpak dizinlerindeki uygulamalar kullanıcı kurulumudur
                        if dir == &user_apps_dir
                            || dir == &user_flatpak_dir
                            || dir == &flatpak_sys_dir
                        {
                            app.is_installed_by_user = true;
                        }
                        apps.push(app);
                    }
                }
            }
        }

        // ~/.local/bin altındaki kullanıcı yürütülebilir / AppImage dosyalarını da kapsa
        if let Some(home) = dirs::home_dir() {
            let local_bin = home.join(".local/bin");
            if let Ok(entries) = fs::read_dir(&local_bin) {
                use std::os::unix::fs::PermissionsExt;
                for entry in entries.flatten() {
                    let path = entry.path();
                    if !path.is_file() {
                        continue;
                    }
                    let Ok(meta) = fs::metadata(&path) else { continue; };
                    if meta.permissions().mode() & 0o111 == 0 {
                        continue;
                    }
                    let Some(fname) = path.file_name().and_then(|n| n.to_str()) else { continue; };
                    if fname.starts_with('.') {
                        continue;
                    }
                    let stem = path
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| fname.to_string());
                    if !seen_ids.insert(stem.clone()) {
                        continue;
                    }
                    let low = fname.to_ascii_lowercase();
                    let is_appimage = low.ends_with(".appimage");
                    if is_appimage {
                        apps.push(XdgApplication {
                            id: stem.clone(),
                            name: stem,
                            exec: path.to_string_lossy().to_string(),
                            icon: "application-x-executable".to_string(),
                            comment: "Yerel AppImage uygulaması (~/.local/bin)".to_string(),
                            categories: vec!["Utility".to_string()],
                            desktop_file: String::new(),
                            is_installed_by_user: true,
                            terminal: false,
                            startup_wm_class: String::new(),
                        });
                    }
                }
            }
        }
        apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        Ok(apps)
    }

    #[cfg(not(target_os = "linux"))]
    {
        // İndirilmemiş sahte uygulamalar listelenmez (Strict clean state)
        Ok(vec![])
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn is_deb_package_installed(pkg: &str) -> bool {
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
pub async fn install_deb_package(package_name: String) -> Result<XdgApplication, String> {
    // apt/dpkg sürer; Command::output() senkron çağrısı spawn_blocking
    // içinde çalıştırılır ki pencere donmasın.
    tauri::async_runtime::spawn_blocking(move || install_deb_package_inner(package_name, false))
        .await
        .map_err(|e| format!("Paket kurulumu yürütülemedi: {}", e))?
}

pub(crate) fn install_deb_package_inner(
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
                terminal: true,
                startup_wm_class: String::new(),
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
                let term_val = if final_app.terminal { "true" } else { "false" };
                let desktop_entry_content = format!(
                    "[Desktop Entry]\nVersion=1.0\nType=Application\nName={}\nComment={}\nExec={}\nIcon={}\nTerminal={}\nCategories={};\nStartupNotify=true\nX-Ayaz-Installed=true\n",
                    safe_field(&final_app.name),
                    safe_field(&final_app.comment),
                    safe_field(&final_app.exec),
                    safe_field(&final_app.icon),
                    term_val,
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
            terminal: false,
            startup_wm_class: String::new(),
        })
    }
}

#[tauri::command]
pub async fn install_vendor_package(vendor: String) -> Result<XdgApplication, String> {
    tauri::async_runtime::spawn_blocking(move || install_vendor_package_blocking(vendor))
        .await
        .map_err(|e| format!("Vendor kurulumu yürütülemedi: {}", e))?
}

pub(crate) fn resolve_vendor_package(vendor: &str) -> Option<(&'static str, &'static str)> {
    match vendor.trim() {
        "brave" => Some(("brave", "brave-browser")),
        "helium" => Some(("helium", "helium-bin")),
        "antigravity" => Some(("antigravity", "antigravity")),
        "eta-touchdrv" => Some(("eta-touchdrv", "eta-touchdrv")),
        _ => None,
    }
}

fn install_vendor_package_blocking(vendor: String) -> Result<XdgApplication, String> {
    let (v, pkg) = resolve_vendor_package(&vendor)
        .ok_or_else(|| "Bilinmeyen uygulama kaynağı.".to_string())?;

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
pub async fn inspect_package_file(file_path: String) -> Result<PackageMeta, String> {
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
pub async fn install_local_deb_package(file_path: String) -> Result<String, String> {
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
pub async fn install_appimage(file_path: String) -> Result<String, String> {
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
pub async fn install_ollama() -> Result<String, String> {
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
pub async fn install_meb_certificate() -> Result<String, String> {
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
pub async fn remove_meb_certificate() -> Result<String, String> {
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

pub(crate) fn find_icon_file(candidates: &[String]) -> Option<(PathBuf, &'static str)> {
    let mut search_dirs: Vec<PathBuf> = Vec::new();
    if let Some(home) = dirs::home_dir() {
        search_dirs.push(home.join(".local/share/icons"));
        search_dirs.push(home.join(".local/share/flatpak/exports/share/icons"));
        search_dirs.push(home.join(".icons"));
    }
    search_dirs.push(PathBuf::from("/var/lib/flatpak/exports/share/icons"));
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
                // FairyWren Dark/Light ve Ayaz seçkisi (ISO ile kurulur).
                format!("FairyWren_Dark/scalable/apps/{}.svg", base),
                format!("FairyWren_Light/scalable/apps/{}.svg", base),
                format!("FairyWren_Dark/64x64/apps/{}.svg", base),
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
pub async fn get_app_icon(names: Vec<String>) -> Result<Option<String>, String> {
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
pub async fn remove_deb_package(package_name: String) -> Result<String, String> {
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

#[tauri::command]
pub async fn list_installed_deb_packages() -> Result<Vec<String>, String> {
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

pub(crate) fn is_valid_flatpak_app_id(id: &str) -> bool {
    let t = id.trim();
    !t.is_empty()
        && !t.starts_with('-')
        && t.contains('.')
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
}

#[tauri::command]
pub async fn install_flatpak_app(app_id: String) -> Result<String, String> {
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
                if !o.status.success() {
                    let combined_l = format!(
                        "{}{}",
                        String::from_utf8_lossy(&o.stdout),
                        String::from_utf8_lossy(&o.stderr)
                    )
                    .to_lowercase();
                    if helper.exists()
                        && (combined_l.contains("certificate")
                            || combined_l.contains("not yet valid")
                            || combined_l.contains("expired")
                            || combined_l.contains("tls")
                            || combined_l.contains("signature")
                            || combined_l.contains("unacceptable tls")
                            || combined_l.contains("could not resolve")
                            || combined_l.contains("temporary failure")
                            || combined_l.contains("unable to connect"))
                    {
                        let _ = root_command("/usr/local/bin/ayaz-pkg-helper", &["sync-ntp"]);
                    }
                    // Bozuk OSTree / bayat appstream metadata varsa tek seferlik otomatik onarım + tekrar dene
                    let _ = Command::new("flatpak")
                        .args(["repair", "--user"])
                        .env("GIO_USE_VFS", "local")
                        .output();
                    let _ = Command::new("flatpak")
                        .args(["remote-modify", "--user", "--enable", "flathub"])
                        .env("GIO_USE_VFS", "local")
                        .output();
                    let _ = Command::new("flatpak")
                        .args(["update", "--user", "--appstream", "-y", "--noninteractive"])
                        .env("GIO_USE_VFS", "local")
                        .output();
                    relax_overlay_ostree();
                    out = run_fp_install();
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
pub async fn remove_flatpak_app(app_id: String) -> Result<String, String> {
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
pub async fn list_installed_flatpaks() -> Result<Vec<String>, String> {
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
pub async fn system_update_apt(do_upgrade: Option<bool>) -> Result<String, String> {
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
                root_command(
                    "apt-get",
                    &["upgrade", "-y", "--with-new-pkgs", "--no-install-recommends"],
                )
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

const NON_REMOVABLE_CORE_PACKAGES: &[&str] = &[
    "ayaz-de",
    "ankora-de",
    "base-files",
    "libc6",
    "dpkg",
    "apt",
    "systemd",
    "systemd-sysv",
    "sysvinit-core",
    "bash",
    "coreutils",
    "openbox",
    "lightdm",
    "xserver-xorg-core",
];

pub(crate) fn is_non_removable_system_package(pkg: &str) -> bool {
    let p = pkg.trim().to_ascii_lowercase();
    NON_REMOVABLE_CORE_PACKAGES.contains(&p.as_str())
        || p.starts_with("linux-image-")
        || p.starts_with("libgtk-3")
        || p.starts_with("libwebkit2gtk")
}

pub(crate) fn is_valid_apt_search_query(query: &str) -> bool {
    let q = query.trim();
    if q.len() < 2 || q.len() > 64 || q.starts_with('-') {
        return false;
    }
    q.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '+'))
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ApplicationDetails {
    pub id: String,
    pub name: String,
    pub comment: String,
    pub exec: String,
    pub icon: String,
    pub categories: Vec<String>,
    pub desktop_file: String,
    pub terminal: bool,
    pub package_name: Option<String>,
    pub package_source: String,
    pub version: String,
    pub installed_size_human: String,
    pub maintainer: String,
    pub homepage: String,
    pub description: String,
    pub store_package_id: Option<String>,
    pub removable: bool,
    pub on_desktop: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct StorePackageDetails {
    pub name: String,
    pub source: String,
    pub installed: bool,
    pub installed_version: String,
    pub candidate_version: String,
    pub update_available: bool,
    pub download_size_human: String,
    pub installed_size_human: String,
    pub section: String,
    pub homepage: String,
    pub maintainer: String,
    pub summary: String,
    pub description: String,
    pub depends: String,
    pub desktop_ids: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct AptSearchResult {
    pub name: String,
    pub summary: String,
    pub installed: bool,
}

pub(crate) fn parse_apt_search_lines(
    raw: &str,
    installed: &std::collections::HashSet<String>,
    limit: usize,
) -> Vec<AptSearchResult> {
    let mut out = Vec::new();
    for line in raw.lines() {
        if out.len() >= limit {
            break;
        }
        let Some((pkg, summary)) = line.split_once(" - ") else {
            continue;
        };
        let name = pkg.trim();
        if !is_valid_deb_package_name(name) {
            continue;
        }
        out.push(AptSearchResult {
            name: name.to_string(),
            summary: summary.trim().to_string(),
            installed: installed.contains(name),
        });
    }
    out
}

#[cfg(target_os = "linux")]
fn trusted_xdg_app_dirs() -> Vec<PathBuf> {
    let mut dirs_list = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
    ];
    if let Some(data_dir) = dirs::data_dir() {
        dirs_list.push(data_dir.join("applications"));
        dirs_list.push(data_dir.join("flatpak/exports/share/applications"));
    }
    dirs_list
}

#[cfg(target_os = "linux")]
fn validate_trusted_desktop_file(desktop_file: &str) -> Result<PathBuf, String> {
    let clean = desktop_file.trim();
    if clean.is_empty() || clean.contains('\0') || clean.contains("..") {
        return Err("Geçersiz .desktop dosya yolu.".to_string());
    }
    let p = Path::new(clean);
    if p.extension().and_then(|s| s.to_str()) != Some("desktop") {
        return Err("Yalnızca .desktop başlatıcı dosyaları kabul edilir.".to_string());
    }
    let canonical = fs::canonicalize(p)
        .map_err(|_| "Başlatıcı (.desktop) dosyası bulunamadı.".to_string())?;
    if !canonical.is_file() {
        return Err("Başlatıcı geçerli bir dosya değil.".to_string());
    }
    let allowed = trusted_xdg_app_dirs().into_iter().any(|dir| {
        let dir_canon = fs::canonicalize(&dir).unwrap_or(dir);
        canonical.starts_with(&dir_canon)
    });
    if !allowed {
        return Err(
            "Güvenlik İlkesi: Yalnızca sistem veya kullanıcı uygulama dizinlerindeki .desktop dosyaları eklenebilir."
                .to_string(),
        );
    }
    Ok(canonical)
}

#[tauri::command]
pub async fn add_app_to_desktop(
    desktop_file: String,
    app_id: Option<String>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::PermissionsExt;

            let src_path = if !desktop_file.trim().is_empty() {
                validate_trusted_desktop_file(&desktop_file)?
            } else if let Some(ref aid) = app_id {
                let clean_id = aid.trim();
                if clean_id.is_empty()
                    || clean_id.contains('/')
                    || clean_id.contains('\\')
                    || clean_id.contains("..")
                {
                    return Err("Geçersiz uygulama kimliği.".to_string());
                }
                let fname = format!("{}.desktop", clean_id);
                let found = trusted_xdg_app_dirs()
                    .into_iter()
                    .map(|d| d.join(&fname))
                    .find(|p| p.is_file())
                    .ok_or_else(|| "Uygulamanın .desktop başlatıcısı bulunamadı.".to_string())?;
                validate_trusted_desktop_file(&found.to_string_lossy())?
            } else {
                return Err("Masaüstüne eklenecek uygulama belirtilmedi.".to_string());
            };

            let home = dirs::home_dir()
                .ok_or_else(|| "Kullanıcı ev dizini bulunamadı.".to_string())?;
            let desktop_dir = resolve_user_desktop_dir(&home);
            fs::create_dir_all(&desktop_dir)
                .map_err(|e| format!("Masaüstü dizini oluşturulamadı: {}", e))?;

            let leaf = src_path
                .file_name()
                .ok_or_else(|| "Geçersiz başlatıcı dosya adı.".to_string())?;
            let target = desktop_dir.join(leaf);
            if let Ok(meta) = fs::symlink_metadata(&target) {
                if meta.file_type().is_symlink() {
                    return Err(
                        "Güvenlik Hatası: Masaüstündeki sembolik bağ üzerine kısayol yazılamaz."
                            .to_string(),
                    );
                }
            }
            fs::copy(&src_path, &target)
                .map_err(|e| format!("Masaüstü kısayolu oluşturulamadı: {}", e))?;
            let _ = fs::set_permissions(&target, fs::Permissions::from_mode(0o755));
            Ok(target.to_string_lossy().to_string())
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (desktop_file, app_id);
            Ok("Masaüstü kısayolu önizleme modunda oluşturuldu.".to_string())
        }
    })
    .await
    .map_err(|e| format!("Masaüstü kısayolu eklenemedi: {}", e))?
}

#[tauri::command]
pub async fn get_application_details(
    app_id: String,
    desktop_file: Option<String>,
    exec: Option<String>,
) -> Result<ApplicationDetails, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let clean_id = app_id.trim().to_string();
        if clean_id.is_empty()
            || clean_id.contains('/')
            || clean_id.contains('\\')
            || clean_id.contains("..")
            || clean_id.contains('\0')
        {
            return Err("Geçersiz uygulama kimliği.".to_string());
        }

        #[cfg(target_os = "linux")]
        {
            let resolved_desktop = desktop_file
                .as_deref()
                .and_then(|df| validate_trusted_desktop_file(df).ok())
                .or_else(|| {
                    let fname = format!("{}.desktop", clean_id);
                    trusted_xdg_app_dirs()
                        .into_iter()
                        .map(|d| d.join(&fname))
                        .find(|p| p.is_file())
                        .and_then(|p| validate_trusted_desktop_file(&p.to_string_lossy()).ok())
                });

            let parsed_app = resolved_desktop
                .as_deref()
                .and_then(|p| {
                    fs::read_to_string(p)
                        .ok()
                        .and_then(|c| parse_desktop_entry_str(&c, p, true, false))
                });

            let app_name = parsed_app
                .as_ref()
                .map(|a| a.name.clone())
                .unwrap_or_else(|| clean_id.clone());
            let app_comment = parsed_app
                .as_ref()
                .map(|a| a.comment.clone())
                .unwrap_or_default();
            let app_exec = parsed_app
                .as_ref()
                .map(|a| a.exec.clone())
                .or(exec)
                .unwrap_or_default();
            let app_icon = parsed_app
                .as_ref()
                .map(|a| a.icon.clone())
                .unwrap_or_default();
            let app_categories = parsed_app
                .as_ref()
                .map(|a| a.categories.clone())
                .unwrap_or_default();
            let app_terminal = parsed_app.as_ref().map(|a| a.terminal).unwrap_or(false);
            let desktop_path_str = resolved_desktop
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();

            let on_desktop = dirs::home_dir()
                .map(|h| {
                    let desk = resolve_user_desktop_dir(&h);
                    desk.join(format!("{}.desktop", clean_id)).is_file()
                })
                .unwrap_or(false);

            let mut package_name: Option<String> = None;
            let mut package_source = "local".to_string();
            let mut version = String::new();
            let mut installed_size_human = String::new();
            let mut maintainer = String::new();
            let mut homepage = String::new();
            let mut description = app_comment.clone();

            if app_exec.starts_with("internal:") {
                package_source = "builtin".to_string();
                version = read_ankora_base_files().version;
                maintainer = "Ankora Linux".to_string();
                homepage = "https://ankora-linux.github.io/".to_string();
            } else if desktop_path_str.contains("/flatpak/") || is_valid_flatpak_app_id(&clean_id) {
                if Path::new("/usr/bin/flatpak").exists() {
                    if let Ok(out) = Command::new("flatpak")
                        .args(["info", &clean_id])
                        .env("LC_ALL", "C")
                        .output()
                    {
                        if out.status.success() {
                            package_source = "flatpak".to_string();
                            package_name = Some(clean_id.clone());
                            let txt = String::from_utf8_lossy(&out.stdout);
                            for line in txt.lines() {
                                let t = line.trim();
                                if let Some(v) = t.strip_prefix("Version:") {
                                    version = v.trim().to_string();
                                } else if let Some(v) = t.strip_prefix("Installed:") {
                                    installed_size_human = v.trim().to_string();
                                } else if let Some(v) = t.strip_prefix("Origin:") {
                                    maintainer = v.trim().to_string();
                                }
                            }
                        }
                    }
                }
            }

            if package_name.is_none() && package_source != "builtin" {
                let mut probe_paths: Vec<String> = Vec::new();
                if !desktop_path_str.is_empty() {
                    probe_paths.push(desktop_path_str.clone());
                }
                if let Some(first_bin) = app_exec.split_whitespace().next() {
                    let clean_bin = first_bin.trim_matches(|c| c == '"' || c == '\'');
                    if clean_bin.starts_with('/') && Path::new(clean_bin).exists() {
                        probe_paths.push(clean_bin.to_string());
                    } else if !clean_bin.is_empty() && !clean_bin.contains('/') {
                        let usr_bin = format!("/usr/bin/{}", clean_bin);
                        if Path::new(&usr_bin).exists() {
                            probe_paths.push(usr_bin);
                        }
                    }
                }
                for probe in &probe_paths {
                    if let Ok(out) = Command::new("dpkg")
                        .args(["-S", "--", probe])
                        .env("LC_ALL", "C")
                        .output()
                    {
                        if out.status.success() {
                            let s = String::from_utf8_lossy(&out.stdout);
                            if let Some(pkg_part) = s.lines().next().and_then(|l| l.split(':').next()) {
                                let candidate = pkg_part.trim().split(',').next().unwrap_or("").trim();
                                if is_valid_deb_package_name(candidate) {
                                    package_name = Some(candidate.to_string());
                                    package_source = "apt".to_string();
                                    break;
                                }
                            }
                        }
                    }
                }
            }

            if package_source == "apt" {
                if let Some(ref pkg) = package_name {
                    if let Ok(out) = Command::new("dpkg-query")
                        .args([
                            "-W",
                            "-f=${Version}\t${Installed-Size}\t${Maintainer}\t${Homepage}\n",
                            "--",
                            pkg,
                        ])
                        .env("LC_ALL", "C")
                        .output()
                    {
                        if out.status.success() {
                            let line = String::from_utf8_lossy(&out.stdout);
                            let cols: Vec<&str> = line.trim_end().split('\t').collect();
                            if let Some(v) = cols.first() {
                                version = v.trim().to_string();
                            }
                            if let Some(kb_s) = cols.get(1) {
                                if let Ok(kb) = kb_s.trim().parse::<u64>() {
                                    installed_size_human = format_file_size(kb * 1024);
                                }
                            }
                            if let Some(m) = cols.get(2) {
                                maintainer = m.trim().to_string();
                            }
                            if let Some(h) = cols.get(3) {
                                homepage = h.trim().to_string();
                            }
                        }
                    }
                    if let Ok(desc_out) = Command::new("dpkg-query")
                        .args(["-W", "-f=${Description}\n", "--", pkg])
                        .env("LC_ALL", "C")
                        .output()
                    {
                        if desc_out.status.success() {
                            let d = String::from_utf8_lossy(&desc_out.stdout).trim().to_string();
                            if !d.is_empty() {
                                description = d;
                            }
                        }
                    }
                }
            }

            let removable = match package_source.as_str() {
                "builtin" => false,
                "apt" => package_name
                    .as_deref()
                    .map(|p| !is_non_removable_system_package(p))
                    .unwrap_or(false),
                "flatpak" => true,
                _ => false,
            };

            Ok(ApplicationDetails {
                id: clean_id,
                name: app_name,
                comment: app_comment,
                exec: app_exec,
                icon: app_icon,
                categories: app_categories,
                desktop_file: desktop_path_str,
                terminal: app_terminal,
                store_package_id: package_name.clone(),
                package_name,
                package_source,
                version,
                installed_size_human,
                maintainer,
                homepage,
                description,
                removable,
                on_desktop,
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(ApplicationDetails {
                id: clean_id.clone(),
                name: clean_id,
                comment: String::new(),
                exec: exec.unwrap_or_default(),
                icon: String::new(),
                categories: vec![],
                desktop_file: desktop_file.unwrap_or_default(),
                terminal: false,
                package_name: None,
                package_source: "local".to_string(),
                version: String::new(),
                installed_size_human: String::new(),
                maintainer: String::new(),
                homepage: String::new(),
                description: String::new(),
                store_package_id: None,
                removable: false,
                on_desktop: false,
            })
        }
    })
    .await
    .map_err(|e| format!("Uygulama ayrıntıları okunamadı: {}", e))?
}

#[tauri::command]
pub async fn get_store_package_info(
    package_name: String,
    source: Option<String>,
) -> Result<StorePackageDetails, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let pkg = package_name.trim().to_string();
        let src_kind = source
            .as_deref()
            .unwrap_or("apt")
            .trim()
            .to_ascii_lowercase();

        if src_kind == "flatpak" {
            if !is_valid_flatpak_app_id(&pkg) {
                return Err("Geçersiz Flatpak uygulama kimliği.".to_string());
            }
            #[cfg(target_os = "linux")]
            {
                let mut info = StorePackageDetails {
                    name: pkg.clone(),
                    source: "flatpak".to_string(),
                    installed: false,
                    installed_version: String::new(),
                    candidate_version: String::new(),
                    update_available: false,
                    download_size_human: String::new(),
                    installed_size_human: String::new(),
                    section: "Flathub".to_string(),
                    homepage: format!("https://flathub.org/apps/{}", pkg),
                    maintainer: "Flathub".to_string(),
                    summary: String::new(),
                    description: String::new(),
                    depends: String::new(),
                    desktop_ids: vec![pkg.clone()],
                };
                if let Ok(out) = Command::new("flatpak")
                    .args(["info", &pkg])
                    .env("LC_ALL", "C")
                    .output()
                {
                    if out.status.success() {
                        info.installed = true;
                        for line in String::from_utf8_lossy(&out.stdout).lines() {
                            let t = line.trim();
                            if let Some(v) = t.strip_prefix("Version:") {
                                info.installed_version = v.trim().to_string();
                            } else if let Some(v) = t.strip_prefix("Installed:") {
                                info.installed_size_human = v.trim().to_string();
                            }
                        }
                    }
                }
                if !info.installed {
                    if let Ok(out) = Command::new("flatpak")
                        .args(["remote-info", "--user", "flathub", &pkg])
                        .env("LC_ALL", "C")
                        .env("GIO_USE_VFS", "local")
                        .output()
                    {
                        if out.status.success() {
                            for line in String::from_utf8_lossy(&out.stdout).lines() {
                                let t = line.trim();
                                if let Some(v) = t.strip_prefix("Version:") {
                                    info.candidate_version = v.trim().to_string();
                                } else if let Some(v) = t.strip_prefix("Download:") {
                                    info.download_size_human = v.trim().to_string();
                                } else if let Some(v) = t.strip_prefix("Installed:") {
                                    info.installed_size_human = v.trim().to_string();
                                }
                            }
                        }
                    }
                }
                return Ok(info);
            }
            #[cfg(not(target_os = "linux"))]
            {
                return Ok(StorePackageDetails {
                    name: pkg.clone(),
                    source: "flatpak".to_string(),
                    installed: false,
                    installed_version: String::new(),
                    candidate_version: String::new(),
                    update_available: false,
                    download_size_human: String::new(),
                    installed_size_human: String::new(),
                    section: "Flathub".to_string(),
                    homepage: format!("https://flathub.org/apps/{}", pkg),
                    maintainer: "Flathub".to_string(),
                    summary: String::new(),
                    description: String::new(),
                    depends: String::new(),
                    desktop_ids: vec![pkg],
                });
            }
        }

        if !is_valid_deb_package_name(&pkg) {
            return Err("Geçersiz Debian paket adı.".to_string());
        }

        #[cfg(target_os = "linux")]
        {
            let installed = is_deb_package_installed(&pkg);
            let mut installed_version = String::new();
            let mut candidate_version = String::new();
            let mut download_size_human = String::new();
            let mut installed_size_human = String::new();
            let mut section = String::new();
            let mut homepage = String::new();
            let mut maintainer = String::new();
            let mut summary = String::new();
            let mut desc_lines: Vec<String> = Vec::new();
            let mut depends = String::new();
            let mut desktop_ids: Vec<String> = Vec::new();

            if let Ok(pol) = Command::new("apt-cache")
                .args(["policy", "--", &pkg])
                .env("LC_ALL", "C")
                .output()
            {
                if pol.status.success() {
                    for line in String::from_utf8_lossy(&pol.stdout).lines() {
                        let t = line.trim();
                        if let Some(v) = t.strip_prefix("Installed:") {
                            let val = v.trim();
                            if val != "(none)" {
                                installed_version = val.to_string();
                            }
                        } else if let Some(v) = t.strip_prefix("Candidate:") {
                            let val = v.trim();
                            if val != "(none)" {
                                candidate_version = val.to_string();
                            }
                        }
                    }
                }
            }

            if let Ok(show) = Command::new("apt-cache")
                .args(["show", "--", &pkg])
                .env("LC_ALL", "C")
                .output()
            {
                if show.status.success() {
                    let mut in_desc = false;
                    for line in String::from_utf8_lossy(&show.stdout).lines() {
                        if line.trim().is_empty() {
                            break;
                        }
                        if in_desc {
                            if line.starts_with(' ') || line.starts_with('\t') {
                                let body = line.trim();
                                if body != "." {
                                    desc_lines.push(body.to_string());
                                }
                                continue;
                            } else {
                                in_desc = false;
                            }
                        }
                        if let Some((k, v)) = line.split_once(':') {
                            let val = v.trim();
                            match k.trim() {
                                "Size" => {
                                    if let Ok(b) = val.parse::<u64>() {
                                        download_size_human = format_file_size(b);
                                    }
                                }
                                "Installed-Size" => {
                                    if let Ok(kb) = val.parse::<u64>() {
                                        installed_size_human = format_file_size(kb * 1024);
                                    }
                                }
                                "Section" => section = val.to_string(),
                                "Homepage" => homepage = val.to_string(),
                                "Maintainer" => maintainer = val.to_string(),
                                "Depends" => depends = val.to_string(),
                                "Description-en" | "Description" => {
                                    if summary.is_empty() {
                                        summary = val.to_string();
                                        in_desc = true;
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }

            if installed {
                if let Ok(dp) = Command::new("dpkg").args(["-L", &pkg]).output() {
                    if dp.status.success() {
                        for line in String::from_utf8_lossy(&dp.stdout).lines() {
                            let s = line.trim();
                            if s.starts_with("/usr/share/applications/") && s.ends_with(".desktop") {
                                if let Some(stem) = Path::new(s).file_stem().and_then(|n| n.to_str()) {
                                    desktop_ids.push(stem.to_string());
                                }
                            }
                        }
                    }
                }
            }

            let update_available = installed
                && !installed_version.is_empty()
                && !candidate_version.is_empty()
                && installed_version != candidate_version;

            Ok(StorePackageDetails {
                name: pkg,
                source: "apt".to_string(),
                installed,
                installed_version,
                candidate_version,
                update_available,
                download_size_human,
                installed_size_human,
                section,
                homepage,
                maintainer,
                summary: summary.clone(),
                description: if desc_lines.is_empty() {
                    summary
                } else {
                    desc_lines.join("\n")
                },
                depends,
                desktop_ids,
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(StorePackageDetails {
                name: pkg,
                source: src_kind,
                installed: false,
                installed_version: String::new(),
                candidate_version: String::new(),
                update_available: false,
                download_size_human: String::new(),
                installed_size_human: String::new(),
                section: String::new(),
                homepage: String::new(),
                maintainer: String::new(),
                summary: String::new(),
                description: String::new(),
                depends: String::new(),
                desktop_ids: vec![],
            })
        }
    })
    .await
    .map_err(|e| format!("Paket bilgisi alınamadı: {}", e))?
}

#[tauri::command]
pub async fn search_apt_packages(
    query: String,
    limit: Option<usize>,
) -> Result<Vec<AptSearchResult>, String> {
    let clean_q = query.trim().to_string();
    if !is_valid_apt_search_query(&clean_q) {
        return Err(
            "Geçersiz arama sorgusu (2-64 karakter, yalnızca harf, rakam ve - _ . + boşluk)."
                .to_string(),
        );
    }
    let max_items = limit.unwrap_or(30).clamp(1, 60);

    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let installed_set: std::collections::HashSet<String> = Command::new("dpkg-query")
                .args(["-W", "-f=${Status}\t${Package}\n"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| {
                    String::from_utf8_lossy(&o.stdout)
                        .lines()
                        .filter_map(|l| {
                            let (st, pkg) = l.split_once('\t')?;
                            if st.trim() == "install ok installed" {
                                Some(pkg.trim().to_string())
                            } else {
                                None
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();

            let out = Command::new("apt-cache")
                .args(["search", "--", &clean_q])
                .env("LC_ALL", "C")
                .output()
                .map_err(|e| format!("apt-cache search çalıştırılamadı: {}", e))?;
            if !out.status.success() {
                return Ok(vec![]);
            }
            let raw = String::from_utf8_lossy(&out.stdout);
            Ok(parse_apt_search_lines(&raw, &installed_set, max_items))
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = max_items;
            Ok(vec![])
        }
    })
    .await
    .map_err(|e| format!("APT araması yürütülemedi: {}", e))?
}

const MAX_TASKBAR_PINS: usize = 32;

pub(crate) fn sanitize_taskbar_pin(pin: &TaskbarPin) -> Option<TaskbarPin> {
    let clean_text = |s: &str, max_len: usize| -> String {
        s.chars()
            .filter(|c| !c.is_control())
            .take(max_len)
            .collect::<String>()
            .trim()
            .to_string()
    };
    let id = clean_text(&pin.id, 128);
    if id.is_empty()
        || id.contains("..")
        || id.contains('/')
        || id.contains('\\')
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '+'))
    {
        return None;
    }
    let exec = clean_text(&pin.exec, 512);
    if exec.is_empty()
        || exec.contains(';')
        || exec.contains('|')
        || exec.contains('&')
        || exec.contains('`')
        || exec.contains("$(")
        || exec.contains('>')
        || exec.contains('<')
    {
        return None;
    }
    let name = {
        let n = clean_text(&pin.name, 128);
        if n.is_empty() {
            id.clone()
        } else {
            n
        }
    };
    let desktop_file = clean_text(&pin.desktop_file, 512);
    if desktop_file.contains("..") {
        return None;
    }
    Some(TaskbarPin {
        id,
        name,
        exec,
        icon: clean_text(&pin.icon, 256),
        cat: clean_text(&pin.cat, 64),
        deb: clean_text(&pin.deb, 128),
        flatpak: clean_text(&pin.flatpak, 160),
        desktop_file,
        wm_class: clean_text(&pin.wm_class, 128),
        terminal: pin.terminal,
    })
}

pub(crate) fn sanitize_taskbar_pins(pins: &[TaskbarPin]) -> Vec<TaskbarPin> {
    let mut out: Vec<TaskbarPin> = Vec::new();
    for pin in pins {
        if let Some(clean) = sanitize_taskbar_pin(pin) {
            if !out.iter().any(|existing| existing.id == clean.id) {
                out.push(clean);
                if out.len() >= MAX_TASKBAR_PINS {
                    break;
                }
            }
        }
    }
    out
}

pub(crate) fn toggle_taskbar_pin_list(
    current: &[TaskbarPin],
    candidate: &TaskbarPin,
) -> Result<Vec<TaskbarPin>, String> {
    let clean = sanitize_taskbar_pin(candidate)
        .ok_or_else(|| "Geçersiz görev çubuğu sabitleme girdisi.".to_string())?;
    let mut next = sanitize_taskbar_pins(current);
    if let Some(pos) = next.iter().position(|p| p.id == clean.id) {
        next.remove(pos);
    } else {
        if next.len() >= MAX_TASKBAR_PINS {
            next.remove(0);
        }
        next.push(clean);
    }
    Ok(next)
}

fn taskbar_pins_file_path() -> Result<PathBuf, String> {
    let home = dirs::home_dir()
        .ok_or_else(|| "Kullanıcı ev dizini bulunamadı.".to_string())?;
    Ok(home.join(".config/ankora/taskbar-pins.json"))
}

fn read_taskbar_pins_disk() -> Vec<TaskbarPin> {
    let Ok(path) = taskbar_pins_file_path() else {
        return Vec::new();
    };
    let Ok(raw) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    if raw.len() > 256 * 1024 {
        return Vec::new();
    }
    match serde_json::from_str::<Vec<TaskbarPin>>(&raw) {
        Ok(list) => sanitize_taskbar_pins(&list),
        Err(_) => Vec::new(),
    }
}

fn write_taskbar_pins_disk(pins: &[TaskbarPin]) -> Result<Vec<TaskbarPin>, String> {
    let clean = sanitize_taskbar_pins(pins);
    let path = taskbar_pins_file_path()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Yapılandırma dizini oluşturulamadı: {}", e))?;
    }
    let json = serde_json::to_string_pretty(&clean)
        .map_err(|e| format!("Sabitleme listesi serileştirilemedi: {}", e))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json.as_bytes())
        .map_err(|e| format!("Sabitleme dosyası yazılamadı: {}", e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, &path)
        .map_err(|e| format!("Sabitleme dosyası güncellenemedi: {}", e))?;
    Ok(clean)
}

#[tauri::command]
pub fn get_taskbar_pins() -> Result<Vec<TaskbarPin>, String> {
    Ok(read_taskbar_pins_disk())
}

#[tauri::command]
pub fn save_taskbar_pins(pins: Vec<TaskbarPin>) -> Result<Vec<TaskbarPin>, String> {
    write_taskbar_pins_disk(&pins)
}

#[tauri::command]
pub fn toggle_taskbar_pin(pin: TaskbarPin) -> Result<Vec<TaskbarPin>, String> {
    let current = read_taskbar_pins_disk();
    let updated = toggle_taskbar_pin_list(&current, &pin)?;
    write_taskbar_pins_disk(&updated)
}
