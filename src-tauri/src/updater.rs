use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::time::Duration;
use tauri::Emitter;
use crate::common::*;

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
pub struct UpdateManifest {
    pub version: String,
    #[serde(default)]
    pub release_name: Option<String>,
    #[serde(default)]
    pub release_notes: Option<String>,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub download_url: Option<String>,
    #[serde(default)]
    pub package_size_bytes: Option<u64>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub sha256_url: Option<String>,
    #[serde(default)]
    pub gpg_sig_url: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct UpdateProgressPayload {
    pub percent: u8,
    pub stage: String,
    pub message: String,
}

#[derive(Deserialize, Debug)]
pub struct GitHubAsset {
    pub name: String,
    pub browser_download_url: String,
    pub size: u64,
    #[serde(default)]
    pub digest: Option<String>,
}

#[derive(Deserialize, Debug)]
pub struct GitHubRelease {
    pub tag_name: String,
    pub name: Option<String>,
    pub body: Option<String>,
    pub published_at: Option<String>,
    pub assets: Option<Vec<GitHubAsset>>,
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

pub(crate) fn extract_sha256_from_digest(digest: Option<&str>) -> Option<String> {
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

pub(crate) fn process_manifest_feed(manifest: UpdateManifest, current_ver: &str) -> UpdateReleaseInfo {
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

pub(crate) fn process_github_release(release: GitHubRelease, current_ver: &str) -> UpdateReleaseInfo {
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
pub async fn check_de_update(repo_override: Option<String>) -> Result<UpdateReleaseInfo, String> {
    let base_info = crate::common::read_ankora_base_files();
    let current_ver = base_info.version.as_str();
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
pub async fn download_and_apply_de_update(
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
        let install_out = tauri::async_runtime::spawn_blocking(move || {
            let helper_arg_refs: Vec<&str> = helper_args_owned.iter().map(|s| s.as_str()).collect();
            root_command("/usr/local/bin/ayaz-update-helper", &helper_arg_refs)
        })
        .await
        .map_err(|e| format!("Kurulum yardımcısı iş parçacığı hatası: {}", e))?;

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
pub fn restart_desktop_process() -> Result<(), String> {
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
