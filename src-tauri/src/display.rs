use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};

#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::process::Command;
#[cfg(target_os = "linux")]
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct DisplayModeEntry {
    pub mode: String,
    pub rates: Vec<String>,
    pub current: bool,
    pub preferred: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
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

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct MonitorOutputInfo {
    pub name: String,
    pub connected: bool,
    pub is_primary: bool,
    pub current_mode: Option<String>,
    pub current_rate: Option<String>,
    pub position: Option<String>,
    pub modes: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct MultiDisplayStatus {
    pub primary_output: Option<String>,
    pub monitors: Vec<MonitorOutputInfo>,
    pub connected_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PreviousDisplaySnapshot {
    output: String,
    mode: Option<String>,
    rate: Option<String>,
}

static PREVIOUS_DISPLAY_MODE: OnceLock<Mutex<Option<PreviousDisplaySnapshot>>> = OnceLock::new();

fn previous_display_slot() -> &'static Mutex<Option<PreviousDisplaySnapshot>> {
    PREVIOUS_DISPLAY_MODE.get_or_init(|| Mutex::new(None))
}

pub(crate) fn is_valid_xrandr_output_name(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 64
        && !trimmed.starts_with('-')
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

pub(crate) fn is_valid_mode_token(token: &str) -> bool {
    let trimmed = token.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 32
        && !trimmed.starts_with('-')
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// `xrandr --query` çıktısından istenen monitörün (veya verilmezse birincil/ilk bağlı monitörün)
/// desteklenen çözünürlük ve yenileme hızlarını ayrıştırır.
pub(crate) fn parse_xrandr_modes_for_output(
    raw: &str,
    target_output: Option<&str>,
) -> DisplayModesInfo {
    let mut sections: Vec<(bool, DisplayModesInfo)> = Vec::new();
    let mut current_section: Option<(bool, DisplayModesInfo)> = None;

    for line in raw.lines() {
        let is_header = !line.starts_with(' ')
            && !line.starts_with('\t')
            && (line.contains(" connected") || line.contains(" disconnected"));
        if is_header {
            if let Some(sec) = current_section.take() {
                sections.push(sec);
            }
            let is_connected = line.contains(" connected") && !line.contains(" disconnected");
            if !is_connected {
                continue;
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            let Some(name) = parts.first() else {
                continue;
            };
            let is_primary = line.contains(" primary");
            let mut current_mode = None;
            for part in &parts {
                if part.contains('x') && part.contains('+') {
                    if let Some(res) = part.split('+').next() {
                        current_mode = Some(res.to_string());
                    }
                }
            }
            current_section = Some((
                is_primary,
                DisplayModesInfo {
                    output: Some((*name).to_string()),
                    current_mode,
                    current_rate: None,
                    preferred_mode: None,
                    modes: Vec::new(),
                },
            ));
            continue;
        }

        if (line.starts_with("   ") || line.starts_with('\t')) && current_section.is_some() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if let Some(m_name) = parts.first() {
                if m_name.contains('x') {
                    if let Some((_, ref mut info)) = current_section {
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
                                    info.current_rate = Some(clean_rate);
                                    if info.current_mode.is_none() {
                                        info.current_mode = Some((*m_name).to_string());
                                    }
                                }
                            }
                        }
                        let is_current = info.current_mode.as_deref() == Some(*m_name);
                        if is_preferred && info.preferred_mode.is_none() {
                            info.preferred_mode = Some((*m_name).to_string());
                        }
                        info.modes.push(DisplayModeEntry {
                            mode: (*m_name).to_string(),
                            rates,
                            current: is_current,
                            preferred: is_preferred,
                        });
                    }
                }
            }
        }
    }

    if let Some(sec) = current_section {
        sections.push(sec);
    }

    let wanted = target_output
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(req) = wanted {
        if let Some((_, found)) = sections
            .iter()
            .find(|(_, info)| info.output.as_deref() == Some(req))
        {
            return found.clone();
        }
    }

    if let Some((_, primary)) = sections.iter().find(|(is_pri, _)| *is_pri) {
        return primary.clone();
    }

    sections
        .into_iter()
        .next()
        .map(|(_, info)| info)
        .unwrap_or(DisplayModesInfo {
            output: None,
            current_mode: None,
            current_rate: None,
            preferred_mode: None,
            modes: Vec::new(),
        })
}

pub(crate) fn parse_all_monitors_from_xrandr(raw: &str) -> MultiDisplayStatus {
    let mut monitors = Vec::new();
    let mut current_mon: Option<MonitorOutputInfo> = None;
    let mut primary_name: Option<String> = None;

    for line in raw.lines() {
        if !line.starts_with(' ')
            && !line.starts_with('\t')
            && (line.contains(" connected") || line.contains(" disconnected"))
        {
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
            if is_primary && is_connected {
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
                        if !mon.modes.contains(&(*m_name).to_string()) {
                            mon.modes.push((*m_name).to_string());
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

    MultiDisplayStatus {
        primary_output: primary_name,
        monitors,
        connected_count,
    }
}

pub(crate) fn build_xrandr_layout_args(
    layout: &str,
    primary: &str,
    others: &[String],
) -> Vec<String> {
    if others.is_empty() {
        return vec![
            "--output".into(),
            primary.into(),
            "--auto".into(),
            "--primary".into(),
        ];
    }
    let mut args = vec![
        "--output".into(),
        primary.into(),
        "--auto".into(),
        "--primary".into(),
    ];
    let mut prev = primary.to_string();
    for out in others {
        match layout {
            "extend-left" => {
                args.extend([
                    "--output".into(),
                    out.clone(),
                    "--auto".into(),
                    "--left-of".into(),
                    prev.clone(),
                ]);
                prev = out.clone();
            }
            "extend-above" => {
                args.extend([
                    "--output".into(),
                    out.clone(),
                    "--auto".into(),
                    "--above".into(),
                    prev.clone(),
                ]);
                prev = out.clone();
            }
            "extend-below" => {
                args.extend([
                    "--output".into(),
                    out.clone(),
                    "--auto".into(),
                    "--below".into(),
                    prev.clone(),
                ]);
                prev = out.clone();
            }
            "mirror" => {
                args.extend([
                    "--output".into(),
                    out.clone(),
                    "--auto".into(),
                    "--same-as".into(),
                    primary.into(),
                ]);
            }
            "single-primary" => {
                args.extend(["--output".into(), out.clone(), "--off".into()]);
            }
            _ => {
                args.extend([
                    "--output".into(),
                    out.clone(),
                    "--auto".into(),
                    "--right-of".into(),
                    prev.clone(),
                ]);
                prev = out.clone();
            }
        }
    }
    args
}

pub(crate) fn compute_xft_dpi_scaled(percent: f32) -> (u32, u32) {
    let pct = percent.clamp(50.0, 300.0);
    let dpi = (96.0 * pct / 100.0).round() as u32;
    (dpi, dpi.saturating_mul(1024))
}

#[cfg(target_os = "linux")]
fn upsert_key_value_line(content: &str, prefix: &str, new_line: &str) -> String {
    let mut found = false;
    let mut lines: Vec<String> = Vec::new();
    for line in content.lines() {
        if line.trim_start().starts_with(prefix) {
            if !found {
                lines.push(new_line.to_string());
                found = true;
            }
        } else {
            lines.push(line.to_string());
        }
    }
    if !found {
        lines.push(new_line.to_string());
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

#[cfg(target_os = "linux")]
fn refresh_saved_wallpaper() {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
    let wp_file = home.join(".config/ankora/wallpaper");
    if let Ok(wp_raw) = fs::read_to_string(wp_file) {
        let wp = wp_raw.trim();
        if !wp.is_empty() && Path::new(wp).is_file() {
            let _ = Command::new("feh").args(["--bg-fill", wp]).output();
            let _ = Command::new("xwallpaper").args(["--zoom", wp]).output();
        }
    }
}

#[tauri::command]
pub fn get_display_modes(output: Option<String>) -> Result<DisplayModesInfo, String> {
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
        Ok(parse_xrandr_modes_for_output(&out, output.as_deref()))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = output;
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
pub fn set_display_mode(
    app: tauri::AppHandle,
    mode: String,
    rate: String,
    output: String,
) -> Result<DisplayApplyResponse, String> {
    #[cfg(target_os = "linux")]
    {
        let raw_query = Command::new("xrandr")
            .arg("--query")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default();

        let requested = output.trim();
        let info_before = parse_xrandr_modes_for_output(
            &raw_query,
            if requested.is_empty() {
                None
            } else {
                Some(requested)
            },
        );
        let out_name = if !requested.is_empty() {
            requested.to_string()
        } else {
            info_before.output.clone().unwrap_or_default()
        };
        if !is_valid_xrandr_output_name(&out_name) {
            return Err("Geçerli bir ekran çıkışı algılanamadı.".to_string());
        }

        let clean_mode = mode.trim();
        let clean_rate = rate.trim();
        if clean_mode != "preferred" && clean_mode != "auto" && !is_valid_mode_token(clean_mode) {
            return Err("Geçersiz çözünürlük değeri.".to_string());
        }
        if !clean_rate.is_empty() && !is_valid_mode_token(clean_rate) {
            return Err("Geçersiz yenileme hızı değeri.".to_string());
        }

        // Geri alma zamanlayıcısı için mevcut ekran modunu uygula öncesi kaydet
        if let Ok(mut guard) = previous_display_slot().lock() {
            *guard = Some(PreviousDisplaySnapshot {
                output: out_name.clone(),
                mode: info_before.current_mode.clone(),
                rate: info_before.current_rate.clone(),
            });
        }

        let res = if clean_mode == "preferred" || clean_mode == "auto" {
            Command::new("xrandr")
                .args(["--output", &out_name, "--auto"])
                .output()
        } else if !clean_rate.is_empty() {
            Command::new("xrandr")
                .args([
                    "--output", &out_name, "--mode", clean_mode, "--rate", clean_rate,
                ])
                .output()
        } else {
            Command::new("xrandr")
                .args(["--output", &out_name, "--mode", clean_mode])
                .output()
        };

        let out = res.map_err(|e| format!("xrandr çalıştırılamadı: {}", e))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "Ekran çözünürlüğü uygulanamadı.".to_string()
            } else {
                format!("xrandr hatası: {}", err)
            });
        }

        refresh_saved_wallpaper();
        {
            let h = app.clone();
            std::thread::spawn(move || crate::wm::pin_ayaz_window_with_app(&h));
        }

        Ok(DisplayApplyResponse {
            success: true,
            revert_after: 15,
            message: format!("Ekran çözünürlüğü ayarlandı ({}): {}", out_name, clean_mode),
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (&app, &rate, &output);
        Ok(DisplayApplyResponse {
            success: true,
            revert_after: 0,
            message: format!("Simülasyon modu: {}", mode),
        })
    }
}

#[tauri::command]
pub fn get_all_monitors() -> Result<MultiDisplayStatus, String> {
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
        Ok(parse_all_monitors_from_xrandr(&out))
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
pub fn set_multi_monitor_layout(
    app: tauri::AppHandle,
    layout: String,
    primary: Option<String>,
    secondary: Option<String>,
) -> Result<String, String> {
    let clean_layout = match layout.trim() {
        "extend-right" | "extend-left" | "extend-above" | "extend-below" | "mirror"
        | "single-primary" | "auto" => layout.trim().to_string(),
        _ => "auto".to_string(),
    };
    #[cfg(target_os = "linux")]
    {
        let status = get_all_monitors().unwrap_or(MultiDisplayStatus {
            primary_output: None,
            monitors: vec![],
            connected_count: 0,
        });
        let connected: Vec<String> = status
            .monitors
            .iter()
            .filter(|m| m.connected && is_valid_xrandr_output_name(&m.name))
            .map(|m| m.name.clone())
            .collect();

        let pri = primary
            .as_deref()
            .map(str::trim)
            .filter(|s| is_valid_xrandr_output_name(s))
            .map(str::to_string)
            .or_else(|| {
                status
                    .primary_output
                    .filter(|s| is_valid_xrandr_output_name(s))
            })
            .or_else(|| connected.first().cloned())
            .ok_or_else(|| "Bağlı monitör algılanamadı.".to_string())?;

        let mut others: Vec<String> = Vec::new();
        if let Some(sec_req) = secondary
            .as_deref()
            .map(str::trim)
            .filter(|s| is_valid_xrandr_output_name(s) && *s != pri)
        {
            others.push(sec_req.to_string());
        }
        for name in &connected {
            if name != &pri && !others.contains(name) {
                others.push(name.clone());
            }
        }

        let xr_args = build_xrandr_layout_args(&clean_layout, &pri, &others);
        let out = Command::new("xrandr")
            .args(&xr_args)
            .output()
            .map_err(|e| format!("xrandr çalıştırılamadı: {}", e))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "xrandr çoklu ekran düzenini uygulayamadı.".to_string()
            } else {
                format!("xrandr hatası: {}", err)
            });
        }

        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
        let ankora_dir = home.join(".config/ankora");
        let _ = fs::create_dir_all(&ankora_dir);
        let first_sec = others.first().cloned().unwrap_or_default();
        let _ = fs::write(
            ankora_dir.join("monitors.conf"),
            format!(
                "LAYOUT={}\nPRIMARY={}\nSECONDARY={}\n",
                clean_layout, pri, first_sec
            ),
        );

        refresh_saved_wallpaper();

        let msg = if others.is_empty() {
            format!("Tek ekran etkinleştirildi: {}", pri)
        } else {
            let others_joined = others.join(", ");
            match clean_layout.as_str() {
                "extend-right" => format!("Ekran sağa genişletildi: {} -> {}", pri, others_joined),
                "extend-left" => format!("Ekran sola genişletildi: {} <- {}", others_joined, pri),
                "extend-above" => format!("Ekran yukarı genişletildi: {} ^ {}", pri, others_joined),
                "extend-below" => format!("Ekran aşağı genişletildi: {} v {}", pri, others_joined),
                "mirror" => format!(
                    "Ekranlar klonlandı (Ayna modu): {} == {}",
                    pri, others_joined
                ),
                "single-primary" => format!("Yalnızca birincil ekran etkinleştirildi: {}", pri),
                _ => format!(
                    "Çoklu ekran otomatik yapılandırıldı: {} + {}",
                    pri, others_joined
                ),
            }
        };
        {
            let h = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(120));
                crate::wm::pin_ayaz_window_with_app(&h);
            });
        }
        Ok(msg)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (&app, &primary, &secondary);
        Ok(format!(
            "Simüle çoklu ekran düzeni uygulandı: {}",
            clean_layout
        ))
    }
}

#[tauri::command]
pub fn set_dpms_timeout(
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
        let _ = (seconds, timeout, value);
        Ok("Simüle edildi".to_string())
    }
}

#[tauri::command]
pub fn confirm_display_mode() -> Result<bool, String> {
    if let Ok(mut guard) = previous_display_slot().lock() {
        *guard = None;
    }
    Ok(true)
}

#[tauri::command]
pub fn revert_display_mode(
    app: tauri::AppHandle,
    output: Option<String>,
    mode: Option<String>,
    rate: Option<String>,
) -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    {
        let saved = previous_display_slot()
            .lock()
            .ok()
            .and_then(|mut g| g.take());

        let out_name = output
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| saved.as_ref().map(|s| s.output.clone()))
            .unwrap_or_default();

        let target_mode = mode
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| saved.as_ref().and_then(|s| s.mode.clone()));

        let target_rate = rate
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| saved.as_ref().and_then(|s| s.rate.clone()));

        if is_valid_xrandr_output_name(&out_name) {
            if let Some(m) = target_mode.filter(|m| is_valid_mode_token(m)) {
                if let Some(r) = target_rate.filter(|r| is_valid_mode_token(r)) {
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
            refresh_saved_wallpaper();
        }

        {
            let h = app.clone();
            std::thread::spawn(move || crate::wm::pin_ayaz_window_with_app(&h));
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (&app, &output, &mode, &rate);
    }
    Ok(true)
}

#[tauri::command]
pub fn set_display_scale(percent: Option<f32>) -> Result<String, String> {
    let pct = percent.unwrap_or(100.0).clamp(50.0, 300.0);
    let (dpi, xsettings_dpi) = compute_xft_dpi_scaled(pct);
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("xrandr")
            .args(["--dpi", &dpi.to_string()])
            .output();

        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
        let ankora_dir = home.join(".config/ankora");
        let _ = fs::create_dir_all(&ankora_dir);
        let _ = fs::write(
            ankora_dir.join("display-scale.conf"),
            format!("PERCENT={}\nDPI={}\n", pct.round() as u32, dpi),
        );

        let xres_path = home.join(".Xresources");
        let cur_xres = fs::read_to_string(&xres_path).unwrap_or_default();
        let next_xres = upsert_key_value_line(&cur_xres, "Xft.dpi:", &format!("Xft.dpi: {}", dpi));
        if fs::write(&xres_path, next_xres).is_ok() {
            let _ = Command::new("xrdb")
                .args(["-merge"])
                .arg(&xres_path)
                .output();
        }

        let xset_dir = home.join(".config/xsettingsd");
        let _ = fs::create_dir_all(&xset_dir);
        let xset_path = xset_dir.join("xsettingsd.conf");
        let cur_xset = fs::read_to_string(&xset_path).unwrap_or_default();
        let next_xset = upsert_key_value_line(
            &cur_xset,
            "Xft/DPI",
            &format!("Xft/DPI {}", xsettings_dpi),
        );
        if fs::write(&xset_path, next_xset).is_ok() {
            let _ = Command::new("pkill").args(["-HUP", "xsettingsd"]).output();
        }

        Ok(format!(
            "Ekran ölçeği %{} ({} DPI) olarak kaydedildi ve GTK/Qt/X11 ile eşitlendi.",
            pct.round() as u32,
            dpi
        ))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = xsettings_dpi;
        Ok(format!(
            "Simüle edildi (%{} / {} DPI)",
            pct.round() as u32,
            dpi
        ))
    }
}

/// Bağlı monitör topolojisi değiştiğinde (sıcak takma / çıkarılma / çözünürlük değişimi)
/// duvar kâğıdını ikincil ekranlara uygular, AyazDE penceresini sabitler ve arayüze olay yayar.
#[cfg(target_os = "linux")]
pub(crate) fn spawn_display_hotplug_watcher(app: tauri::AppHandle) {
    use tauri::Emitter;
    std::thread::spawn(move || {
        let read_signature = || -> Option<String> {
            let out = Command::new("xrandr").arg("--current").output().ok()?;
            if !out.status.success() {
                return None;
            }
            let txt = String::from_utf8_lossy(&out.stdout);
            let sig: Vec<&str> = txt
                .lines()
                .filter(|l| l.contains(" connected") || l.contains(" disconnected"))
                .collect();
            Some(sig.join("|"))
        };

        let mut last_sig = read_signature();
        loop {
            std::thread::sleep(Duration::from_secs(4));
            let cur_sig = read_signature();
            if cur_sig.is_some() && cur_sig != last_sig {
                last_sig = cur_sig;
                refresh_saved_wallpaper();
                crate::wm::pin_ayaz_window_with_app(&app);
                crate::shell_surfaces::sync_secondary_surfaces_on_hotplug(&app);
                if let Ok(status) = get_all_monitors() {
                    let _ = app.emit("display-topology-changed", status);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_DUAL_XRANDR: &str = "\
Screen 0: minimum 320 x 200, current 3840 x 1080, maximum 16384 x 16384
eDP-1 connected primary 1920x1080+0+0 (normal left inverted right x axis y axis) 309mm x 174mm
   1920x1080     60.01*+  48.00
   1280x720      60.00
HDMI-1 connected 1920x1080+1920+0 (normal left inverted right x axis y axis) 527mm x 296mm
   1920x1080     74.97*+  60.00
   1600x900      60.00
DP-1 disconnected (normal left inverted right x axis y axis)
";

    #[test]
    fn test_parse_xrandr_modes_selects_secondary_monitor() {
        let pri = parse_xrandr_modes_for_output(SAMPLE_DUAL_XRANDR, None);
        assert_eq!(pri.output.as_deref(), Some("eDP-1"));
        assert_eq!(pri.current_mode.as_deref(), Some("1920x1080"));
        assert_eq!(pri.current_rate.as_deref(), Some("60.01"));
        assert_eq!(pri.modes.len(), 2);

        let sec = parse_xrandr_modes_for_output(SAMPLE_DUAL_XRANDR, Some("HDMI-1"));
        assert_eq!(sec.output.as_deref(), Some("HDMI-1"));
        assert_eq!(sec.current_mode.as_deref(), Some("1920x1080"));
        assert_eq!(sec.current_rate.as_deref(), Some("74.97"));
        assert_eq!(sec.modes.len(), 2);
        assert_eq!(sec.modes[1].mode, "1600x900");
    }

    #[test]
    fn test_parse_all_monitors_counts_dual_outputs() {
        let status = parse_all_monitors_from_xrandr(SAMPLE_DUAL_XRANDR);
        assert_eq!(status.connected_count, 2);
        assert_eq!(status.primary_output.as_deref(), Some("eDP-1"));
        assert_eq!(status.monitors.len(), 3);
        assert!(status.monitors[1].connected);
        assert_eq!(status.monitors[1].name, "HDMI-1");
        assert_eq!(status.monitors[1].current_rate.as_deref(), Some("74.97"));
        assert!(!status.monitors[2].connected);
    }

    #[test]
    fn test_mode_token_validation_rejects_flags() {
        assert!(is_valid_mode_token("1920x1080"));
        assert!(is_valid_mode_token("74.97"));
        assert!(!is_valid_mode_token("--off"));
        assert!(!is_valid_mode_token("1920x1080;id"));
    }
}
