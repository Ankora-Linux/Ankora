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
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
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

pub(crate) fn pick_best_release_candidate(
    manifest_info: Option<UpdateReleaseInfo>,
    github_info: Option<UpdateReleaseInfo>,
) -> Option<UpdateReleaseInfo> {
    match (manifest_info, github_info) {
        (Some(m), Some(g)) => {
            let mv = parse_semver(&m.latest_version);
            let gv = parse_semver(&g.latest_version);
            if gv > mv {
                Some(g)
            } else if mv > gv {
                if m.download_url.is_some() || g.download_url.is_none() {
                    Some(m)
                } else {
                    Some(g)
                }
            } else if g.download_url.is_some() && m.download_url.is_none() {
                Some(g)
            } else {
                Some(m)
            }
        }
        (Some(m), None) => Some(m),
        (None, Some(g)) => Some(g),
        (None, None) => None,
    }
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

    // 1. Öncelikli kaynak: Merkezi imzalı JSON manifest beslemesi; eksik veya
    //    eski sürüm döndürdüyse GitHub Releases ile karşılaştırıp daha yeni paketi seç.
    let manifest_url = manifest_feed_url();
    let mut manifest_candidate: Option<UpdateReleaseInfo> = None;
    if let Ok(m_resp) = client.get(&manifest_url).send().await {
        if m_resp.status().is_success() {
            if let Ok(manifest) = m_resp.json::<UpdateManifest>().await {
                if !manifest.version.trim().is_empty() {
                    manifest_candidate = Some(process_manifest_feed(manifest, current_ver));
                }
            }
        }
    }

    // 2. Resmî GitHub Releases API (manifest 404/eski olsa bile güncel sürümü kaçırmaz)
    let url = protocol_4_endpoint(&target_repo);
    let github_url = if url.starts_with("https://api.github.com/") {
        url
    } else {
        format!("https://api.github.com/repos/{}/releases/latest", target_repo)
    };
    let resp = client.get(&github_url).send().await;

    let mut github_candidate: Option<UpdateReleaseInfo> = None;
    let mut github_err: Option<String> = None;

    match resp {
        Ok(response) => {
            if response.status().is_success() {
                match response.json::<GitHubRelease>().await {
                    Ok(release) => {
                        github_candidate = Some(process_github_release(release, current_ver));
                    }
                    Err(e) => {
                        github_err = Some(format!("Sürüm verisi çözümlenemedi: {}", e));
                    }
                }
            } else if response.status() == reqwest::StatusCode::NOT_FOUND
                && github_url.starts_with("https://api.github.com/")
            {
                let list_url = format!(
                    "https://api.github.com/repos/{}/releases?per_page=5",
                    target_repo
                );
                if let Ok(list_resp) = client.get(&list_url).send().await {
                    if list_resp.status().is_success() {
                        if let Ok(releases) = list_resp.json::<Vec<GitHubRelease>>().await {
                            if let Some(rel) = releases
                                .into_iter()
                                .find(|r| !r.draft && !r.prerelease)
                            {
                                github_candidate = Some(process_github_release(rel, current_ver));
                            }
                        }
                    }
                }
                if github_candidate.is_none() && target_repo != "Ankora-Linux/Ankora" {
                    let fallback_url =
                        "https://api.github.com/repos/Ankora-Linux/Ankora/releases/latest";
                    if let Ok(fallback_resp) = client.get(fallback_url).send().await {
                        if fallback_resp.status().is_success() {
                            if let Ok(release) = fallback_resp.json::<GitHubRelease>().await {
                                github_candidate =
                                    Some(process_github_release(release, current_ver));
                            }
                        }
                    }
                }
                if github_candidate.is_none() && manifest_candidate.is_none() {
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
            } else {
                github_err = Some(format!(
                    "Güncelleme sunucusu yanıt vermedi (HTTP {}). Lütfen internet bağlantınızı kontrol edin.",
                    response.status()
                ));
            }
        }
        Err(e) => {
            github_err = Some(format!(
                "Güncelleme sunucusuna bağlanılamadı: {}. Lütfen internet bağlantınızı kontrol edin.",
                e
            ));
        }
    }

    if let Some(best) = pick_best_release_candidate(manifest_candidate, github_candidate) {
        return Ok(best);
    }

    Err(github_err.unwrap_or_else(|| {
        "Güncelleme bilgisi alınamadı. İnternet bağlantınızı kontrol edip tekrar deneyin."
            .to_string()
    }))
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
        let deb_name = url_clean.rsplit('/').next().unwrap_or("").to_lowercase();
        let dir_base = url_clean
            .rsplit_once('/')
            .map(|(d, _)| d)
            .unwrap_or(&url_clean);
        let mut sha_candidates: Vec<String> = Vec::new();
        if let Some(u) = sha256_url.filter(|u| is_official_ankora_meta_url(u)) {
            sha_candidates.push(u);
        }
        sha_candidates.push(format!("{}.sha256", url_clean));
        sha_candidates.push(format!("{}/SHA256SUMS", dir_base));

        let find_hex = |s: &str| -> Option<String> {
            for word in s.split_whitespace() {
                let c = word.trim_matches(|ch: char| !ch.is_ascii_alphanumeric());
                if c.len() == 64 && c.chars().all(|ch| ch.is_ascii_hexdigit()) {
                    return Some(c.to_lowercase());
                }
            }
            None
        };

        for candidate_url in sha_candidates {
            if let Ok(resp) = client.get(&candidate_url).send().await {
                if resp.status().is_success() {
                    if let Ok(txt) = resp.text().await {
                        let matched_line = txt.lines().find(|l| {
                            let ll = l.to_lowercase();
                            (!deb_name.is_empty() && ll.contains(&deb_name))
                                || (ll.contains(".deb") && !ll.contains(".iso"))
                        });
                        target_sha256 = matched_line.and_then(&find_hex).or_else(|| find_hex(&txt));
                        if target_sha256.is_some() {
                            break;
                        }
                    }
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

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PackageUpdateItem {
    pub name: String,
    pub current_version: String,
    pub new_version: String,
    pub is_security: bool,
    pub source: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SystemPackageUpdatesInfo {
    pub total_count: usize,
    pub security_count: usize,
    pub apt_count: usize,
    pub flatpak_count: usize,
    pub packages: Vec<PackageUpdateItem>,
}

/// `apt list --upgradable` satırlarını ayrıştırır:
/// Örnek: `openssl/excalibur-security 3.5.0-2 amd64 [upgradable from: 3.5.0-1]`
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn parse_apt_upgradable_lines(raw: &str) -> Vec<PackageUpdateItem> {
    let mut items = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("Listing")
            || trimmed.starts_with("WARNING:")
            || !trimmed.contains('/')
        {
            continue;
        }
        let Some((name_suite, rest)) = trimmed.split_once(char::is_whitespace) else {
            continue;
        };
        let Some((pkg_name, suite)) = name_suite.split_once('/') else {
            continue;
        };
        let pkg_name = pkg_name.trim();
        if pkg_name.is_empty() {
            continue;
        }
        let rest_tokens: Vec<&str> = rest.split_whitespace().collect();
        let new_version = rest_tokens.first().copied().unwrap_or("").to_string();
        if new_version.is_empty() {
            continue;
        }
        let current_version = rest
            .split("from:")
            .nth(1)
            .map(|s| s.trim().trim_end_matches(']').trim().to_string())
            .unwrap_or_default();
        let is_security = suite.to_ascii_lowercase().contains("security");
        items.push(PackageUpdateItem {
            name: pkg_name.to_string(),
            current_version,
            new_version,
            is_security,
            source: "apt".to_string(),
        });
    }
    items
}

/// `flatpak remote-ls --updates --app --columns=application,version` çıktılarını ayrıştırır.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn parse_flatpak_updates_lines(raw: &str) -> Vec<PackageUpdateItem> {
    let mut items = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut cols = trimmed.split('\t');
        let app_id = cols.next().unwrap_or("").trim();
        if app_id.is_empty() || !app_id.contains('.') {
            continue;
        }
        let new_ver = cols.next().unwrap_or("güncel").trim();
        items.push(PackageUpdateItem {
            name: app_id.to_string(),
            current_version: "kurulu".to_string(),
            new_version: if new_ver.is_empty() {
                "güncel".to_string()
            } else {
                new_ver.to_string()
            },
            is_security: false,
            source: "flatpak".to_string(),
        });
    }
    items
}

#[tauri::command]
pub async fn check_package_updates() -> Result<SystemPackageUpdatesInfo, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            use std::process::Command;

            let helper = "/usr/local/bin/ayaz-pkg-helper";
            let apt_raw = if Path::new(helper).exists() {
                match root_command(helper, &["apt-list-upgradable"]) {
                    Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_string(),
                    Ok(o) => {
                        let _ = root_command(helper, &["apt-update"]);
                        let list_out = Command::new("apt")
                            .args(["list", "--upgradable"])
                            .env("LC_ALL", "C")
                            .output()
                            .ok()
                            .map(|lo| String::from_utf8_lossy(&lo.stdout).to_string())
                            .unwrap_or_default();
                        if list_out.is_empty() {
                            String::from_utf8_lossy(&o.stdout).to_string()
                        } else {
                            list_out
                        }
                    }
                    Err(_) => String::new(),
                }
            } else {
                let _ = root_command("apt-get", &["update"]);
                Command::new("apt")
                    .args(["list", "--upgradable"])
                    .env("LC_ALL", "C")
                    .output()
                    .ok()
                    .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
                    .unwrap_or_default()
            };

            let mut packages = parse_apt_upgradable_lines(&apt_raw);
            let apt_count = packages.len();

            let mut flatpak_items = Vec::new();
            if Path::new("/usr/bin/flatpak").exists() {
                if let Ok(fp_out) = Command::new("flatpak")
                    .args([
                        "remote-ls",
                        "--user",
                        "--updates",
                        "--app",
                        "--columns=application,version",
                    ])
                    .env("GIO_USE_VFS", "local")
                    .output()
                {
                    if fp_out.status.success() {
                        flatpak_items =
                            parse_flatpak_updates_lines(&String::from_utf8_lossy(&fp_out.stdout));
                    }
                }
            }
            let flatpak_count = flatpak_items.len();
            packages.extend(flatpak_items);
            let security_count = packages.iter().filter(|p| p.is_security).count();
            let total_count = packages.len();

            Ok(SystemPackageUpdatesInfo {
                total_count,
                security_count,
                apt_count,
                flatpak_count,
                packages,
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(SystemPackageUpdatesInfo {
                total_count: 0,
                security_count: 0,
                apt_count: 0,
                flatpak_count: 0,
                packages: vec![],
            })
        }
    })
    .await
    .map_err(|e| format!("Paket güncelleme denetimi başarısız: {}", e))?
}

#[tauri::command]
pub async fn install_package_updates(
    window: tauri::Window,
    include_flatpak: Option<bool>,
) -> Result<String, String> {
    let update_fp = include_flatpak.unwrap_or(true);
    let _ = window.emit(
        "update-progress",
        UpdateProgressPayload {
            percent: 15,
            stage: "apt-update".to_string(),
            message: "Sistem paket depoları yenileniyor...".to_string(),
        },
    );

    let win_clone = window.clone();
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            use std::process::Command;

            let helper = "/usr/local/bin/ayaz-pkg-helper";
            let use_helper = Path::new(helper).exists();

            let upd = if use_helper {
                root_command(helper, &["apt-update"])
            } else {
                root_command("apt-get", &["update"])
            }
            .map_err(|e| format!("Depo yenileme başarısız: {}", e))?;

            if !upd.status.success() {
                let err = String::from_utf8_lossy(&upd.stderr).trim().to_string();
                let out = String::from_utf8_lossy(&upd.stdout).trim().to_string();
                return Err(format!(
                    "Paket depoları güncellenemedi: {}",
                    if err.is_empty() { out } else { err }
                ));
            }

            let _ = win_clone.emit(
                "update-progress",
                UpdateProgressPayload {
                    percent: 45,
                    stage: "apt-upgrade".to_string(),
                    message: "Sistem paket güncellemeleri güvenli şekilde kuruluyor...".to_string(),
                },
            );

            let upg = if use_helper {
                root_command(helper, &["apt-upgrade"])
            } else {
                root_command(
                    "apt-get",
                    &["upgrade", "-y", "--with-new-pkgs", "--no-install-recommends"],
                )
            }
            .map_err(|e| format!("Paket yükseltme başarısız: {}", e))?;

            if !upg.status.success() {
                let err = String::from_utf8_lossy(&upg.stderr).trim().to_string();
                let out = String::from_utf8_lossy(&upg.stdout).trim().to_string();
                return Err(format!(
                    "Paket yükseltme tamamlanamadı: {}",
                    if err.is_empty() { out } else { err }
                ));
            }

            let mut fp_note = "";
            if update_fp && Path::new("/usr/bin/flatpak").exists() {
                let _ = win_clone.emit(
                    "update-progress",
                    UpdateProgressPayload {
                        percent: 82,
                        stage: "flatpak-update".to_string(),
                        message: "Flatpak uygulamaları güncelleniyor...".to_string(),
                    },
                );
                if let Ok(fp) = Command::new("flatpak")
                    .args(["update", "--user", "-y", "--noninteractive"])
                    .env("GIO_USE_VFS", "local")
                    .output()
                {
                    if fp.status.success() {
                        fp_note = " ve Flatpak uygulamaları";
                    }
                }
            }

            let summary = format!(
                "Tüm sistem paketleri{} başarıyla en güncel sürüme yükseltildi.",
                fp_note
            );
            let _ = win_clone.emit(
                "update-progress",
                UpdateProgressPayload {
                    percent: 100,
                    stage: "completed".to_string(),
                    message: summary.clone(),
                },
            );
            Ok(summary)
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (&win_clone, update_fp);
            Ok("Paket güncellemeleri önizleme modunda tamamlandı.".to_string())
        }
    })
    .await
    .map_err(|e| format!("Paket yükseltme iş parçacığı hatası: {}", e))?
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct UpdateStateInfo {
    pub state: String,
    pub note: String,
    pub package: String,
    pub previous_version: String,
    pub new_version: String,
    pub updated_at: String,
    pub rollback_available: bool,
}

pub(crate) fn parse_update_state_str(raw: &str, rollback_available: bool) -> UpdateStateInfo {
    let mut info = UpdateStateInfo {
        rollback_available,
        ..Default::default()
    };
    for line in raw.lines() {
        if let Some((k, v)) = line.split_once('=') {
            let val = v.trim().to_string();
            match k.trim() {
                "state" => info.state = val,
                "note" => info.note = val,
                "package" => info.package = val,
                "previous" => info.previous_version = val,
                "new" => info.new_version = val,
                "time" => info.updated_at = val,
                _ => {}
            }
        }
    }
    info
}

#[tauri::command]
pub fn get_update_history() -> Result<UpdateStateInfo, String> {
    #[cfg(target_os = "linux")]
    {
        let state_path = Path::new("/var/cache/ayaz-updates/update-state");
        let rollback_available = Path::new("/var/cache/ayaz-updates/rollback-ayaz-de.deb").is_file();
        if let Ok(raw) = fs::read_to_string(state_path) {
            return Ok(parse_update_state_str(&raw, rollback_available));
        }
        Ok(UpdateStateInfo {
            state: "idle".to_string(),
            rollback_available,
            ..Default::default()
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(UpdateStateInfo {
            state: "idle".to_string(),
            ..Default::default()
        })
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FullUpdateSummary {
    pub system_version: String,
    pub is_live_session: bool,
    pub reboot_required: bool,
    pub de_update: Option<UpdateReleaseInfo>,
    pub de_error: Option<String>,
    pub package_updates: SystemPackageUpdatesInfo,
    pub last_update: UpdateStateInfo,
    pub total_actionable: usize,
}

#[tauri::command]
pub async fn check_all_updates(repo_override: Option<String>) -> Result<FullUpdateSummary, String> {
    let base = read_ankora_base_files();
    let (de_res, pkg_res) = tokio::join!(check_de_update(repo_override), check_package_updates());

    let (de_update, de_error) = match de_res {
        Ok(info) => (Some(info), None),
        Err(err) => (None, Some(err)),
    };
    let package_updates = pkg_res.unwrap_or(SystemPackageUpdatesInfo {
        total_count: 0,
        security_count: 0,
        apt_count: 0,
        flatpak_count: 0,
        packages: vec![],
    });
    let de_count = de_update
        .as_ref()
        .map(|d| usize::from(d.has_update && d.download_url.is_some()))
        .unwrap_or(0);
    let total_actionable = de_count + package_updates.total_count;
    let reboot_required = Path::new("/var/run/reboot-required").is_file();
    let last_update = get_update_history().unwrap_or_default();

    Ok(FullUpdateSummary {
        system_version: base.version,
        is_live_session: base.is_live_session,
        reboot_required,
        de_update,
        de_error,
        package_updates,
        last_update,
        total_actionable,
    })
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct FullUpgradeOptions {
    #[serde(default)]
    pub include_de: Option<bool>,
    #[serde(default)]
    pub include_apt: Option<bool>,
    #[serde(default)]
    pub include_flatpak: Option<bool>,
    #[serde(default)]
    pub create_snapshot: Option<bool>,
    #[serde(default)]
    pub full_upgrade: Option<bool>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FullUpgradeResult {
    pub success: bool,
    pub de_upgraded: bool,
    pub new_version: String,
    pub apt_upgraded: bool,
    pub flatpak_upgraded: bool,
    pub snapshot_created: bool,
    pub restart_required: bool,
    pub reboot_required: bool,
    pub warnings: Vec<String>,
    pub summary: String,
}

#[tauri::command]
pub async fn apply_full_system_upgrade(
    window: tauri::Window,
    options: Option<FullUpgradeOptions>,
) -> Result<FullUpgradeResult, String> {
    let opts = options.unwrap_or_default();
    let include_de = opts.include_de.unwrap_or(true);
    let include_apt = opts.include_apt.unwrap_or(true);
    let include_flatpak = opts.include_flatpak.unwrap_or(true);
    let create_snapshot = opts.create_snapshot.unwrap_or(true);
    let full_upgrade = opts.full_upgrade.unwrap_or(true);

    #[cfg(not(target_os = "linux"))]
    let _ = (full_upgrade, include_flatpak, create_snapshot);

    let mut warnings: Vec<String> = Vec::new();
    let mut snapshot_created = false;
    let mut de_upgraded = false;
    let mut apt_upgraded = false;
    let mut flatpak_upgraded = false;
    let mut new_version = read_ankora_base_files().version;

    // 1. Ön güvenlik yedeği (kurulu sistemde)
    if create_snapshot && !is_live_session_inner() {
        let _ = window.emit(
            "update-progress",
            UpdateProgressPayload {
                percent: 6,
                stage: "snapshot".to_string(),
                message: "Yükseltme öncesi sistem kurtarma noktası oluşturuluyor...".to_string(),
            },
        );
        #[cfg(target_os = "linux")]
        {
            if Path::new(SNAP_HELPER).exists() {
                let snap_ok = tauri::async_runtime::spawn_blocking(move || {
                    root_command(SNAP_HELPER, &["snapshot-create", "pre-system-upgrade"])
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                })
                .await
                .unwrap_or(false);
                snapshot_created = snap_ok;
                if !snap_ok {
                    warnings.push(
                        "Otomatik kurtarma noktası oluşturulamadı; yükseltmeye devam edildi."
                            .to_string(),
                    );
                }
            }
        }
    }

    // 2. Ankora Linux / AyazDE sürüm yükseltmesi (varsa)
    if include_de {
        let _ = window.emit(
            "update-progress",
            UpdateProgressPayload {
                percent: 14,
                stage: "check-de".to_string(),
                message: "Ankora sistem sürümü denetleniyor...".to_string(),
            },
        );
        match check_de_update(None).await {
            Ok(info) if info.has_update => {
                if let Some(url) = info.download_url {
                    download_and_apply_de_update(
                        window.clone(),
                        url,
                        info.expected_sha256,
                        info.sha256_url,
                        Some(info.latest_version.clone()),
                    )
                    .await?;
                    de_upgraded = true;
                    new_version = info.latest_version.trim_start_matches('v').to_string();
                } else {
                    warnings.push(format!(
                        "Yeni sürüm ({}) bulundu ancak .deb güncelleme paketi henüz yayınlanmadı.",
                        info.latest_version
                    ));
                }
            }
            Ok(_) => {}
            Err(e) => {
                warnings.push(format!("Ankora sürüm kontrolü atlandı: {}", e));
            }
        }
    }

    // 3. Sistem APT paket yükseltmesi
    if include_apt {
        let _ = window.emit(
            "update-progress",
            UpdateProgressPayload {
                percent: 58,
                stage: "apt-update".to_string(),
                message: "Sistem paket depoları yenileniyor...".to_string(),
            },
        );
        #[cfg(target_os = "linux")]
        {
            let win_apt = window.clone();
            let apt_res = tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
                let helper = "/usr/local/bin/ayaz-pkg-helper";
                let use_helper = Path::new(helper).exists();
                let upd = if use_helper {
                    root_command(helper, &["apt-update"])
                } else {
                    root_command("apt-get", &["update"])
                }
                .map_err(|e| format!("Depo yenileme başarısız: {}", e))?;
                if !upd.status.success() {
                    let err = String::from_utf8_lossy(&upd.stderr).trim().to_string();
                    let out = String::from_utf8_lossy(&upd.stdout).trim().to_string();
                    return Err(format!(
                        "Paket depoları güncellenemedi: {}",
                        if err.is_empty() { out } else { err }
                    ));
                }
                let _ = win_apt.emit(
                    "update-progress",
                    UpdateProgressPayload {
                        percent: 72,
                        stage: "apt-upgrade".to_string(),
                        message: "Sistem çekirdeği ve paketleri yükseltiliyor...".to_string(),
                    },
                );
                let action = if full_upgrade {
                    "apt-full-upgrade"
                } else {
                    "apt-upgrade"
                };
                let upg = if use_helper {
                    root_command(helper, &[action])
                } else if full_upgrade {
                    root_command("apt-get", &["dist-upgrade", "-y", "--no-install-recommends"])
                } else {
                    root_command(
                        "apt-get",
                        &["upgrade", "-y", "--with-new-pkgs", "--no-install-recommends"],
                    )
                }
                .map_err(|e| format!("Sistem paket yükseltmesi başarısız: {}", e))?;
                if !upg.status.success() {
                    let err = String::from_utf8_lossy(&upg.stderr).trim().to_string();
                    let out = String::from_utf8_lossy(&upg.stdout).trim().to_string();
                    return Err(format!(
                        "Sistem paket yükseltmesi tamamlanamadı: {}",
                        if err.is_empty() { out } else { err }
                    ));
                }
                Ok(())
            })
            .await
            .map_err(|e| format!("Sistem yükseltme görevi hatası: {}", e))?;
            apt_res?;
            apt_upgraded = true;
        }
    }

    // 4. Flatpak uygulama yükseltmeleri
    if include_flatpak {
        #[cfg(target_os = "linux")]
        {
            if Path::new("/usr/bin/flatpak").exists() {
                let _ = window.emit(
                    "update-progress",
                    UpdateProgressPayload {
                        percent: 90,
                        stage: "flatpak-update".to_string(),
                        message: "Flatpak uygulamaları güncelleniyor...".to_string(),
                    },
                );
                let fp_ok = tauri::async_runtime::spawn_blocking(move || {
                    std::process::Command::new("flatpak")
                        .args(["update", "--user", "-y", "--noninteractive"])
                        .env("GIO_USE_VFS", "local")
                        .output()
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                })
                .await
                .unwrap_or(false);
                flatpak_upgraded = fp_ok;
                if !fp_ok {
                    warnings.push("Flatpak güncellemeleri sırasında uyarı oluştu.".to_string());
                }
            }
        }
    }

    let reboot_required = Path::new("/var/run/reboot-required").is_file();
    let restart_required = de_upgraded;
    let mut parts: Vec<String> = Vec::new();
    if de_upgraded {
        parts.push(format!("Ankora/AyazDE v{}", new_version));
    }
    if apt_upgraded {
        parts.push("sistem paketleri".to_string());
    }
    if flatpak_upgraded {
        parts.push("Flatpak uygulamaları".to_string());
    }
    let summary = if parts.is_empty() {
        "Sistem zaten güncel.".to_string()
    } else if reboot_required {
        format!(
            "{} güncellendi. Çekirdek değişiklikleri için bilgisayarı yeniden başlatın.",
            parts.join(", ")
        )
    } else if restart_required {
        format!(
            "{} güncellendi. Yeni sürüm için oturumu yeniden başlatın.",
            parts.join(", ")
        )
    } else {
        format!("{} başarıyla güncellendi.", parts.join(", "))
    };

    let _ = window.emit(
        "update-progress",
        UpdateProgressPayload {
            percent: 100,
            stage: "completed".to_string(),
            message: summary.clone(),
        },
    );

    Ok(FullUpgradeResult {
        success: true,
        de_upgraded,
        new_version,
        apt_upgraded,
        flatpak_upgraded,
        snapshot_created,
        restart_required,
        reboot_required,
        warnings,
        summary,
    })
}
