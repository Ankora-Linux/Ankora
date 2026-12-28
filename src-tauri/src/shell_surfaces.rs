use crate::display::{get_all_monitors, is_valid_xrandr_output_name};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

#[cfg(target_os = "linux")]
use crate::wm::detect_primary_monitor_rect;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
#[allow(dead_code)]
pub enum SurfaceRole {
    Wallpaper,
    Shelf,
    Overlay,
    Secondary,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ShelfEdge {
    Bottom,
    Left,
    Right,
    Top,
}

impl ShelfEdge {
    pub fn from_str_checked(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "bottom" => Ok(Self::Bottom),
            "left" => Ok(Self::Left),
            "right" => Ok(Self::Right),
            "top" => Ok(Self::Top),
            other => Err(format!("Geçersiz raf kenarı: {}", other)),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::Right => "right",
            Self::Top => "top",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum OverlayKind {
    Launcher,
    QuickSettings,
    Calendar,
    Spotlight,
    Notifications,
}

impl OverlayKind {
    pub fn from_str_checked(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "launcher" | "start" => Ok(Self::Launcher),
            "quick-settings" | "quicksettings" | "qs" => Ok(Self::QuickSettings),
            "calendar" => Ok(Self::Calendar),
            "spotlight" | "search" => Ok(Self::Spotlight),
            "notifications" | "notif" => Ok(Self::Notifications),
            other => Err(format!("Desteklenmeyen kabuk katmanı türü: {}", other)),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Launcher => "launcher",
            Self::QuickSettings => "quick-settings",
            Self::Calendar => "calendar",
            Self::Spotlight => "spotlight",
            Self::Notifications => "notifications",
        }
    }

    pub fn window_label(self) -> &'static str {
        match self {
            Self::Launcher => "overlay-launcher",
            Self::QuickSettings => "overlay-quick-settings",
            Self::Calendar => "overlay-calendar",
            Self::Spotlight => "overlay-spotlight",
            Self::Notifications => "overlay-notifications",
        }
    }

    pub fn window_title(self) -> &'static str {
        match self {
            Self::Launcher => "Ayaz · Overlay · Launcher",
            Self::QuickSettings => "Ayaz · Overlay · QuickSettings",
            Self::Calendar => "Ayaz · Overlay · Calendar",
            Self::Spotlight => "Ayaz · Overlay · Spotlight",
            Self::Notifications => "Ayaz · Overlay · Notifications",
        }
    }

    pub fn default_size(self) -> (u32, u32) {
        match self {
            Self::Launcher => (560, 580),
            Self::QuickSettings => (360, 440),
            Self::Calendar => (340, 400),
            Self::Spotlight => (620, 440),
            Self::Notifications => (360, 480),
        }
    }

    pub const ALL: [Self; 5] = [
        Self::Launcher,
        Self::QuickSettings,
        Self::Calendar,
        Self::Spotlight,
        Self::Notifications,
    ];
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ShellWindowMode {
    Legacy,
    Separated,
}

impl ShellWindowMode {
    pub fn from_str_checked(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "legacy" => Ok(Self::Legacy),
            "separated" => Ok(Self::Separated),
            other => Err(format!("Geçersiz pencere mimarisi modu: {}", other)),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Legacy => "legacy",
            Self::Separated => "separated",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ShellSurfaceState {
    pub label: String,
    pub role: SurfaceRole,
    pub output: Option<String>,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub visible: bool,
    pub always_on_top: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strut_partial: Option<[u32; 12]>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ShellArchitectureStatus {
    pub window_mode: ShellWindowMode,
    pub display_server: String,
    pub secondary_surfaces_enabled: bool,
    pub active_surfaces: Vec<ShellSurfaceState>,
}

struct ShellSurfaceRegistry {
    window_mode: ShellWindowMode,
    secondary_enabled: bool,
    surfaces: Vec<ShellSurfaceState>,
}

static SURFACE_REGISTRY: OnceLock<Mutex<ShellSurfaceRegistry>> = OnceLock::new();

fn registry() -> &'static Mutex<ShellSurfaceRegistry> {
    SURFACE_REGISTRY.get_or_init(|| {
        Mutex::new(ShellSurfaceRegistry {
            window_mode: ShellWindowMode::Legacy,
            secondary_enabled: false,
            surfaces: Vec::new(),
        })
    })
}

fn upsert_surface_state(state: ShellSurfaceState) {
    if let Ok(mut guard) = registry().lock() {
        if let Some(existing) = guard.surfaces.iter_mut().find(|s| s.label == state.label) {
            *existing = state;
        } else {
            guard.surfaces.push(state);
        }
    }
}

fn remove_surface_state(label: &str) {
    if let Ok(mut guard) = registry().lock() {
        guard.surfaces.retain(|s| s.label != label);
    }
}

/// XRandR çıkış adını Tauri pencere etiketi için güvenli, küçük harfli bir slug'a dönüştürür.
pub(crate) fn sanitize_output_slug(output: &str) -> Option<String> {
    let trimmed = output.trim();
    if !is_valid_xrandr_output_name(trimmed) {
        return None;
    }
    let slug: String = trimmed
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let compact = slug.trim_matches('-').to_string();
    if compact.is_empty() {
        None
    } else {
        Some(compact)
    }
}

pub(crate) fn secondary_window_label(output: &str) -> Option<String> {
    sanitize_output_slug(output).map(|slug| format!("secondary-{}", slug))
}

/// `MonitorOutputInfo` alanlarından (`"1920x1080"`, `"1920+0"`) fiziksel geometri çıkarır.
pub(crate) fn parse_monitor_rect(
    current_mode: Option<&str>,
    position: Option<&str>,
) -> Option<MonitorRect> {
    let mode_str = current_mode?.trim();
    let (w_str, h_str) = mode_str.split_once('x')?;
    let width = w_str.parse::<u32>().ok().filter(|&v| v > 0)?;
    let height = h_str.parse::<u32>().ok().filter(|&v| v > 0)?;

    let (x, y) = if let Some(pos) = position {
        let mut parts = pos.trim().split('+');
        let px = parts
            .next()
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(0);
        let py = parts
            .next()
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(0);
        (px, py)
    } else {
        (0, 0)
    };

    Some(MonitorRect {
        x,
        y,
        width,
        height,
    })
}

/// Verilen monitör dikdörtgeni ve kenar tercihi için ayrık raf (Shelf) geometrisini hesaplar.
pub(crate) fn compute_shelf_rect(
    monitor: MonitorRect,
    edge: ShelfEdge,
    thickness: u32,
) -> MonitorRect {
    let clamped = thickness.clamp(36, 96);
    match edge {
        ShelfEdge::Bottom => {
            let h = clamped.min(monitor.height);
            MonitorRect {
                x: monitor.x,
                y: monitor.y.saturating_add(monitor.height.saturating_sub(h) as i32),
                width: monitor.width,
                height: h,
            }
        }
        ShelfEdge::Top => {
            let h = clamped.min(monitor.height);
            MonitorRect {
                x: monitor.x,
                y: monitor.y,
                width: monitor.width,
                height: h,
            }
        }
        ShelfEdge::Left => {
            let w = clamped.min(monitor.width);
            MonitorRect {
                x: monitor.x,
                y: monitor.y,
                width: w,
                height: monitor.height,
            }
        }
        ShelfEdge::Right => {
            let w = clamped.min(monitor.width);
            MonitorRect {
                x: monitor.x.saturating_add(monitor.width.saturating_sub(w) as i32),
                y: monitor.y,
                width: w,
                height: monitor.height,
            }
        }
    }
}

/// Başlatıcı / Hızlı Ayarlar / Takvim / Spotlight geçici katman penceresinin
/// monitör sınırları içinde ve raf kenarına bitişik konumunu hesaplar.
pub(crate) fn compute_overlay_rect(
    monitor: MonitorRect,
    edge: ShelfEdge,
    shelf_thickness: u32,
    kind: OverlayKind,
    req_w: Option<u32>,
    req_h: Option<u32>,
) -> MonitorRect {
    let gap: i32 = 12;
    let shelf = shelf_thickness.clamp(36, 96) as i32;
    let (def_w, def_h) = kind.default_size();

    let max_w = monitor.width.saturating_sub(24).max(240);
    let max_h = monitor.height.saturating_sub(24).max(200);
    let w = req_w.unwrap_or(def_w).clamp(240, max_w);
    let h = req_h.unwrap_or(def_h).clamp(200, max_h);

    let (raw_x, raw_y) = match kind {
        OverlayKind::Spotlight => {
            let cx = monitor.x + ((monitor.width.saturating_sub(w)) / 2) as i32;
            let cy = monitor.y + (monitor.height / 6) as i32;
            (cx, cy)
        }
        OverlayKind::Launcher => match edge {
            ShelfEdge::Bottom => (
                monitor.x + gap,
                monitor.y + monitor.height as i32 - shelf - h as i32 - gap,
            ),
            ShelfEdge::Top => (monitor.x + gap, monitor.y + shelf + gap),
            ShelfEdge::Left => (monitor.x + shelf + gap, monitor.y + gap),
            ShelfEdge::Right => (
                monitor.x + monitor.width as i32 - shelf - w as i32 - gap,
                monitor.y + gap,
            ),
        },
        OverlayKind::QuickSettings | OverlayKind::Calendar | OverlayKind::Notifications => {
            match edge {
                ShelfEdge::Bottom => (
                    monitor.x + monitor.width as i32 - w as i32 - gap,
                    monitor.y + monitor.height as i32 - shelf - h as i32 - gap,
                ),
                ShelfEdge::Top => (
                    monitor.x + monitor.width as i32 - w as i32 - gap,
                    monitor.y + shelf + gap,
                ),
                ShelfEdge::Left => (
                    monitor.x + shelf + gap,
                    monitor.y + monitor.height as i32 - h as i32 - gap,
                ),
                ShelfEdge::Right => (
                    monitor.x + monitor.width as i32 - shelf - w as i32 - gap,
                    monitor.y + monitor.height as i32 - h as i32 - gap,
                ),
            }
        }
    };

    let min_x = monitor.x + gap;
    let max_x = monitor.x + monitor.width.saturating_sub(w) as i32 - gap;
    let min_y = monitor.y + gap;
    let max_y = monitor.y + monitor.height.saturating_sub(h) as i32 - gap;

    let x = if max_x >= min_x {
        raw_x.clamp(min_x, max_x)
    } else {
        monitor.x
    };
    let y = if max_y >= min_y {
        raw_y.clamp(min_y, max_y)
    } else {
        monitor.y
    };

    MonitorRect {
        x,
        y,
        width: w,
        height: h,
    }
}

/// Standart EWMH `_NET_WM_STRUT_PARTIAL` 12 kardinal dizisini üretir:
/// `[left, right, top, bottom, left_start_y, left_end_y, right_start_y, right_end_y,
///   top_start_x, top_end_x, bottom_start_x, bottom_end_x]`.
pub(crate) fn compute_strut_partial(
    screen_w: u32,
    screen_h: u32,
    monitor: MonitorRect,
    edge: ShelfEdge,
    thickness: u32,
) -> [u32; 12] {
    let mut strut = [0u32; 12];
    let clamped = thickness.clamp(36, 96);
    let mon_x = monitor.x.max(0) as u32;
    let mon_y = monitor.y.max(0) as u32;
    let mon_x_end = mon_x
        .saturating_add(monitor.width)
        .saturating_sub(1)
        .min(screen_w.saturating_sub(1));
    let mon_y_end = mon_y
        .saturating_add(monitor.height)
        .saturating_sub(1)
        .min(screen_h.saturating_sub(1));

    match edge {
        ShelfEdge::Left => {
            strut[0] = mon_x.saturating_add(clamped);
            strut[4] = mon_y;
            strut[5] = mon_y_end;
        }
        ShelfEdge::Right => {
            let right_offset = screen_w.saturating_sub(mon_x.saturating_add(monitor.width));
            strut[1] = right_offset.saturating_add(clamped);
            strut[6] = mon_y;
            strut[7] = mon_y_end;
        }
        ShelfEdge::Top => {
            strut[2] = mon_y.saturating_add(clamped);
            strut[8] = mon_x;
            strut[9] = mon_x_end;
        }
        ShelfEdge::Bottom => {
            let bottom_offset = screen_h.saturating_sub(mon_y.saturating_add(monitor.height));
            strut[3] = bottom_offset.saturating_add(clamped);
            strut[10] = mon_x;
            strut[11] = mon_x_end;
        }
    }
    strut
}

fn active_display_server() -> String {
    if std::env::var("WAYLAND_DISPLAY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
    {
        "wayland".to_string()
    } else if std::env::var("DISPLAY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
    {
        "x11".to_string()
    } else {
        "headless".to_string()
    }
}

fn primary_monitor_geometry(app: &tauri::AppHandle) -> MonitorRect {
    use tauri::Manager;
    #[cfg(target_os = "linux")]
    if let Some((x, y, width, height)) = detect_primary_monitor_rect() {
        return MonitorRect {
            x,
            y,
            width,
            height,
        };
    }

    if let Some(win) = app.get_webview_window("main") {
        if let Ok(Some(mon)) = win.primary_monitor().or_else(|_| win.current_monitor()) {
            let pos = mon.position();
            let size = mon.size();
            return MonitorRect {
                x: pos.x,
                y: pos.y,
                width: size.width,
                height: size.height,
            };
        }
    }

    MonitorRect {
        x: 0,
        y: 0,
        width: 1280,
        height: 720,
    }
}

fn ensure_surface_window(
    app: &tauri::AppHandle,
    label: &str,
    title: &str,
    url_path: &str,
    rect: MonitorRect,
    always_on_top: bool,
    focused: bool,
) -> Result<(), String> {
    use tauri::Manager;
    if let Some(existing) = app.get_webview_window(label) {
        let _ = existing.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(
            rect.width,
            rect.height,
        )));
        let _ = existing.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(
            rect.x, rect.y,
        )));
        let _ = existing.set_always_on_top(always_on_top);
        let _ = existing.show();
        if focused {
            let _ = existing.set_focus();
        }
        return Ok(());
    }

    let win = tauri::WebviewWindowBuilder::new(
        app,
        label,
        tauri::WebviewUrl::App(PathBuf::from(url_path)),
    )
    .title(title)
    .decorations(false)
    .resizable(false)
    .skip_taskbar(true)
    .always_on_top(always_on_top)
    .focused(focused)
    .visible(false)
    .inner_size(rect.width as f64, rect.height as f64)
    .position(rect.x as f64, rect.y as f64)
    .build()
    .map_err(|e| format!("Kabuk penceresi oluşturulamadı ({}): {}", label, e))?;

    let _ = win.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(
        rect.width,
        rect.height,
    )));
    let _ = win.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(
        rect.x, rect.y,
    )));
    let _ = win.show();
    #[cfg(target_os = "linux")]
    crate::memory::apply_webkit_document_viewer_cache_model();
    if focused {
        let _ = win.set_focus();
    }
    Ok(())
}

#[tauri::command]
pub fn get_shell_architecture_status() -> Result<ShellArchitectureStatus, String> {
    let guard = registry()
        .lock()
        .map_err(|_| "Kabuk yüzey kaydı okunamadı.".to_string())?;
    Ok(ShellArchitectureStatus {
        window_mode: guard.window_mode,
        display_server: active_display_server(),
        secondary_surfaces_enabled: guard.secondary_enabled,
        active_surfaces: guard.surfaces.clone(),
    })
}

#[tauri::command]
pub fn set_shell_window_mode(app: tauri::AppHandle, mode: String) -> Result<String, String> {
    use tauri::Emitter;
    let parsed = ShellWindowMode::from_str_checked(&mode)?;
    if let Ok(mut guard) = registry().lock() {
        guard.window_mode = parsed;
    }
    let _ = app.emit("shell-window-mode-changed", parsed.as_str());
    Ok(parsed.as_str().to_string())
}

/// Bağlı her ikincil monitör için hafif, kalıcı alt-katman (`below`) duvar kâğıdı/raf
/// kabuk yüzeyi oluşturur veya bağlantısı kopan ekranların pencerelerini kapatır.
#[tauri::command]
pub fn sync_secondary_surfaces(
    app: tauri::AppHandle,
    enabled: Option<bool>,
) -> Result<Vec<ShellSurfaceState>, String> {
    use tauri::Manager;
    if crate::wm::is_standalone_app() {
        return Ok(Vec::new());
    }

    let should_enable = if let Some(flag) = enabled {
        if let Ok(mut guard) = registry().lock() {
            guard.secondary_enabled = flag;
        }
        flag
    } else {
        registry()
            .lock()
            .map(|g| g.secondary_enabled)
            .unwrap_or(false)
    };

    if !should_enable {
        let existing_labels: Vec<String> = registry()
            .lock()
            .map(|g| {
                g.surfaces
                    .iter()
                    .filter(|s| s.role == SurfaceRole::Secondary)
                    .map(|s| s.label.clone())
                    .collect()
            })
            .unwrap_or_default();
        for label in existing_labels {
            if let Some(win) = app.get_webview_window(&label) {
                let _ = win.close();
            }
            remove_surface_state(&label);
        }
        return Ok(Vec::new());
    }

    let status = get_all_monitors()?;
    let mut keep_labels = HashSet::new();
    let mut active = Vec::new();

    for mon in status
        .monitors
        .iter()
        .filter(|m| m.connected && !m.is_primary)
    {
        let Some(label) = secondary_window_label(&mon.name) else {
            continue;
        };
        let Some(rect) = parse_monitor_rect(mon.current_mode.as_deref(), mon.position.as_deref())
        else {
            continue;
        };
        let title = format!("Ayaz · Secondary · {}", mon.name);
        let url_path = format!("index.html?role=secondary&output={}", mon.name);
        ensure_surface_window(&app, &label, &title, &url_path, rect, false, false)?;

        let state = ShellSurfaceState {
            label: label.clone(),
            role: SurfaceRole::Secondary,
            output: Some(mon.name.clone()),
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
            visible: true,
            always_on_top: false,
            strut_partial: None,
        };
        upsert_surface_state(state.clone());
        keep_labels.insert(label);
        active.push(state);
    }

    let stale_labels: Vec<String> = registry()
        .lock()
        .map(|g| {
            g.surfaces
                .iter()
                .filter(|s| s.role == SurfaceRole::Secondary && !keep_labels.contains(&s.label))
                .map(|s| s.label.clone())
                .collect()
        })
        .unwrap_or_default();
    for stale in stale_labels {
        if let Some(win) = app.get_webview_window(&stale) {
            let _ = win.close();
        }
        remove_surface_state(&stale);
    }

    Ok(active)
}

/// Ana masaüstü penceresini `_NET_WM_STATE_ABOVE` katmanına çıkarmadan,
/// yalnızca seçilen geçici kabuk katmanını (Başlat, Hızlı Ayarlar, Takvim, Spotlight) açar.
#[tauri::command]
pub fn open_shell_overlay(
    app: tauri::AppHandle,
    kind: String,
    width: Option<u32>,
    height: Option<u32>,
    shelf_edge: Option<String>,
    shelf_thickness: Option<u32>,
) -> Result<ShellSurfaceState, String> {
    use tauri::Manager;
    if crate::wm::is_standalone_app() {
        return Err("Bağımsız uygulama penceresinden kabuk katmanı açılamaz.".to_string());
    }

    let overlay_kind = OverlayKind::from_str_checked(&kind)?;
    let edge = match shelf_edge {
        Some(raw) => ShelfEdge::from_str_checked(&raw)?,
        None => ShelfEdge::Bottom,
    };
    let thickness = shelf_thickness.unwrap_or(48);

    // Aynı anda yalnızca tek geçici katman açık tutulur; kapalı WebKit süreçleri RAM tutmasın diye kapatılır.
    for other in OverlayKind::ALL {
        if other != overlay_kind {
            let other_label = other.window_label();
            if let Some(win) = app.get_webview_window(other_label) {
                let _ = win.close();
            }
            remove_surface_state(other_label);
        }
    }

    let monitor = primary_monitor_geometry(&app);
    let rect = compute_overlay_rect(monitor, edge, thickness, overlay_kind, width, height);
    let label = overlay_kind.window_label();
    let url_path = format!(
        "index.html?role=overlay&overlay={}&edge={}",
        overlay_kind.as_str(),
        edge.as_str()
    );

    ensure_surface_window(
        &app,
        label,
        overlay_kind.window_title(),
        &url_path,
        rect,
        true,
        true,
    )?;

    let state = ShellSurfaceState {
        label: label.to_string(),
        role: SurfaceRole::Overlay,
        output: None,
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
        visible: true,
        always_on_top: true,
        strut_partial: None,
    };
    upsert_surface_state(state.clone());
    Ok(state)
}

#[tauri::command]
pub fn close_shell_overlay(app: tauri::AppHandle, kind: Option<String>) -> Result<bool, String> {
    use tauri::Manager;
    if let Some(raw_kind) = kind {
        let overlay_kind = OverlayKind::from_str_checked(&raw_kind)?;
        let label = overlay_kind.window_label();
        if let Some(win) = app.get_webview_window(label) {
            let _ = win.close();
        }
        remove_surface_state(label);
        crate::memory::trim_process_heap();
        return Ok(true);
    }

    for item in OverlayKind::ALL {
        let label = item.window_label();
        if let Some(win) = app.get_webview_window(label) {
            let _ = win.close();
        }
        remove_surface_state(label);
    }
    crate::memory::trim_process_heap();
    Ok(true)
}

/// Ayrık raf (Shelf) penceresini yapılandırır ve Openbox çalışma alanı kenar boşluklarını eşitler.
#[tauri::command]
pub async fn configure_shelf_surface(
    app: tauri::AppHandle,
    edge: String,
    thickness: u32,
    enabled: bool,
) -> Result<Option<ShellSurfaceState>, String> {
    use tauri::Manager;
    if crate::wm::is_standalone_app() {
        return Ok(None);
    }

    let shelf_edge = ShelfEdge::from_str_checked(&edge)?;
    let clamped = thickness.clamp(36, 96);
    let label = "shelf-primary";

    if !enabled {
        if let Some(win) = app.get_webview_window(label) {
            let _ = win.close();
        }
        remove_surface_state(label);
        crate::memory::trim_process_heap();
        return Ok(None);
    }

    let monitor = primary_monitor_geometry(&app);
    let rect = compute_shelf_rect(monitor, shelf_edge, clamped);
    let url_path = format!(
        "index.html?role=shelf&edge={}&thickness={}",
        shelf_edge.as_str(),
        clamped
    );

    ensure_surface_window(
        &app,
        label,
        "Ayaz · Shelf · Primary",
        &url_path,
        rect,
        true,
        false,
    )?;

    let (top, bottom, left, right) = match shelf_edge {
        ShelfEdge::Top => (clamped, 0, 0, 0),
        ShelfEdge::Bottom => (0, clamped, 0, 0),
        ShelfEdge::Left => (0, 0, clamped, 0),
        ShelfEdge::Right => (0, 0, 0, clamped),
    };
    let _ = crate::wm::set_openbox_margins(top, bottom, Some(left), Some(right)).await;

    let strut = compute_strut_partial(
        monitor.width,
        monitor.height,
        monitor,
        shelf_edge,
        clamped,
    );
    let state = ShellSurfaceState {
        label: label.to_string(),
        role: SurfaceRole::Shelf,
        output: None,
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
        visible: true,
        always_on_top: true,
        strut_partial: Some(strut),
    };
    upsert_surface_state(state.clone());
    Ok(Some(state))
}

#[cfg(target_os = "linux")]
pub(crate) fn sync_secondary_surfaces_on_hotplug(app: &tauri::AppHandle) {
    let enabled = registry()
        .lock()
        .map(|g| g.secondary_enabled)
        .unwrap_or(false);
    if enabled {
        let _ = sync_secondary_surfaces(app.clone(), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_output_slug_rejects_injection() {
        assert_eq!(sanitize_output_slug("eDP-1").as_deref(), Some("edp-1"));
        assert_eq!(
            sanitize_output_slug("HDMI-A-1").as_deref(),
            Some("hdmi-a-1")
        );
        assert_eq!(sanitize_output_slug("DP-1.2").as_deref(), Some("dp-1-2"));
        assert_eq!(
            secondary_window_label("HDMI-1").as_deref(),
            Some("secondary-hdmi-1")
        );

        assert_eq!(sanitize_output_slug("--off"), None);
        assert_eq!(sanitize_output_slug("../etc/passwd"), None);
        assert_eq!(sanitize_output_slug("HDMI-1;id"), None);
        assert_eq!(sanitize_output_slug(""), None);
    }

    #[test]
    fn test_parse_monitor_rect_dual_head() {
        let rect = parse_monitor_rect(Some("1920x1080"), Some("1920+0"));
        assert_eq!(
            rect,
            Some(MonitorRect {
                x: 1920,
                y: 0,
                width: 1920,
                height: 1080,
            })
        );
        assert_eq!(parse_monitor_rect(Some("0x1080"), Some("0+0")), None);
        assert_eq!(parse_monitor_rect(None, Some("0+0")), None);
    }

    #[test]
    fn test_compute_shelf_rect_edges_and_clamping() {
        let mon = MonitorRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let bottom = compute_shelf_rect(mon, ShelfEdge::Bottom, 48);
        assert_eq!(
            bottom,
            MonitorRect {
                x: 0,
                y: 1032,
                width: 1920,
                height: 48,
            }
        );

        let left = compute_shelf_rect(mon, ShelfEdge::Left, 56);
        assert_eq!(
            left,
            MonitorRect {
                x: 0,
                y: 0,
                width: 56,
                height: 1080,
            }
        );

        let clamped = compute_shelf_rect(mon, ShelfEdge::Top, 400);
        assert_eq!(clamped.height, 96);
    }

    #[test]
    fn test_compute_overlay_rect_stays_within_monitor() {
        let mon = MonitorRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let launcher_bottom =
            compute_overlay_rect(mon, ShelfEdge::Bottom, 48, OverlayKind::Launcher, None, None);
        assert_eq!(launcher_bottom.x, 12);
        assert_eq!(launcher_bottom.y + launcher_bottom.height as i32, 1080 - 48 - 12);

        let launcher_left =
            compute_overlay_rect(mon, ShelfEdge::Left, 56, OverlayKind::Launcher, None, None);
        assert_eq!(launcher_left.x, 56 + 12);
        assert_eq!(launcher_left.y, 12);

        let small = MonitorRect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        };
        let clamped = compute_overlay_rect(
            small,
            ShelfEdge::Bottom,
            48,
            OverlayKind::Launcher,
            Some(9999),
            Some(9999),
        );
        assert!(clamped.width <= small.width);
        assert!(clamped.height <= small.height);
        assert!(clamped.x >= small.x);
        assert!(clamped.y >= small.y);
    }

    #[test]
    fn test_compute_strut_partial_ewmh_layout() {
        let mon = MonitorRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let bottom = compute_strut_partial(3840, 1080, mon, ShelfEdge::Bottom, 48);
        assert_eq!(bottom[3], 48);
        assert_eq!(bottom[10], 0);
        assert_eq!(bottom[11], 1919);

        let left = compute_strut_partial(3840, 1080, mon, ShelfEdge::Left, 56);
        assert_eq!(left[0], 56);
        assert_eq!(left[4], 0);
        assert_eq!(left[5], 1079);
    }

    #[test]
    fn test_allowlist_parsers() {
        assert_eq!(
            OverlayKind::from_str_checked("start").ok(),
            Some(OverlayKind::Launcher)
        );
        assert!(OverlayKind::from_str_checked("file:///etc/passwd").is_err());
        assert_eq!(
            ShellWindowMode::from_str_checked("separated").ok(),
            Some(ShellWindowMode::Separated)
        );
        assert!(ShellWindowMode::from_str_checked("arbitrary").is_err());
    }
}
