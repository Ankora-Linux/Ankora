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

fn parse_desktop_entry(path: &Path) -> Option<XdgApplication> {
    let content = fs::read_to_string(path).ok()?;
    let mut name = String::new();
    let mut exec = String::new();
    let mut icon = String::new();
    let mut comment = String::new();
    let mut categories = Vec::new();
    let mut nodisplay = false;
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
                "Name" if name.is_empty() => name = val.to_string(),
                "Exec" if exec.is_empty() => {
                    exec = clean_desktop_exec(val);
                }
                "Icon" if icon.is_empty() => icon = val.to_string(),
                "Comment" if comment.is_empty() => comment = val.to_string(),
                "NoDisplay" => nodisplay = val.eq_ignore_ascii_case("true"),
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
        terminal,
    })
}

#[tauri::command]
pub async fn scan_xdg_applications() -> Result<Vec<XdgApplication>, String> {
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
        })
    }
}

#[tauri::command]
pub async fn install_vendor_package(vendor: String) -> Result<XdgApplication, String> {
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
