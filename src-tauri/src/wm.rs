use crate::common::*;
#[cfg(target_os = "linux")]
use crate::security::is_session_locked_internal;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

#[tauri::command]
pub fn drag_window(_window: tauri::Window) -> Result<(), String> {
    // AyazDE ana kabuk penceresi kök masaüstüdür; OS düzeyinde sürüklenemez.
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeWindowInfo {
    pub id: String,
    pub title: String,
    pub app_name: String,
    pub wm_class: String,
    pub is_active: bool,
    pub is_minimized: bool,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn should_skip_native_window(wm_class: &str, title: &str) -> bool {
    let lower_class = wm_class.trim().to_ascii_lowercase();
    let lower_title = title.trim().to_ascii_lowercase();
    let is_desktop_shell = lower_class
        .split(|c: char| c == '.' || c.is_whitespace())
        .any(|part| part == "desktop" || part == "desktop_window");
    let is_ayaz_shell = lower_class.contains("ankora-desktop")
        || lower_class.contains("ayaz-de")
        || lower_class.contains("org.ankora.ayaz")
        || lower_class == "ayaz"
        || lower_class == "ayaz.ayaz";
    is_ayaz_shell
        || lower_class.contains("openbox")
        || lower_class.contains("trayer")
        || lower_class.contains("dunst")
        || lower_class.contains("xfdesktop")
        || lower_class.contains("nautilus-desktop")
        || lower_class.contains("nemo-desktop")
        || lower_class.contains("pcmanfm-desktop")
        || lower_class.contains("caja-desktop")
        || lower_class.contains("lxpolkit")
        || lower_class.contains("light-locker")
        || lower_class.contains("xsettingsd")
        || lower_class.contains("onboard")
        || lower_class.contains("xfce4-notifyd")
        || is_desktop_shell
        || lower_title.contains("ayaz · ankora")
        || lower_title.contains("ayaz — ankora")
        || title.trim() == "Desktop"
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn derive_native_app_name(wm_class: &str, title: &str) -> String {
    let clean_class = wm_class.trim();
    if !clean_class.is_empty() && !clean_class.eq_ignore_ascii_case("n/a") {
        if let Some(last) = clean_class.split('.').next_back().filter(|s| !s.is_empty()) {
            return last.to_string();
        }
        return clean_class.to_string();
    }
    let clean_title = title.trim();
    if !clean_title.is_empty() {
        return clean_title.to_string();
    }
    "Uygulama".to_string()
}

#[tauri::command]
pub async fn get_native_windows() -> Result<Vec<NativeWindowInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let out = match Command::new("wmctrl").args(["-l", "-x"]).output() {
                Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_string(),
                _ => return Ok(vec![]),
            };

            let active_num: Option<u64> = Command::new("xprop")
                .args(["-root", "_NET_ACTIVE_WINDOW"])
                .output()
                .ok()
                .and_then(|o| {
                    let s = String::from_utf8_lossy(&o.stdout).to_string();
                    let hex_str = s.split('#').nth(1)?.trim();
                    let clean = hex_str.split(',').next()?.trim().trim_start_matches("0x");
                    u64::from_str_radix(clean, 16).ok()
                })
                .filter(|&v| v > 0)
                .or_else(|| {
                    Command::new("xdotool")
                        .arg("getactivewindow")
                        .output()
                        .ok()
                        .and_then(|o| {
                            let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
                            s.parse::<u64>().ok()
                        })
                });

            let mut windows = Vec::new();
            for line in out.lines() {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() < 4 {
                    continue;
                }
                let win_id = parts[0].to_lowercase();
                let desktop = parts[1];
                let wm_class = parts[2];
                // wmctrl -l -x biçimi: <win_id> <desktop> <wm_class> <client_machine> <title...>
                let title = if parts.len() >= 5 {
                    parts[4..].join(" ")
                } else {
                    parts[3..].join(" ")
                };

                if should_skip_native_window(wm_class, &title) {
                    continue;
                }
                if x11_lock::ayaz_has_wm_state(&parts[0], b"_NET_WM_STATE_SKIP_TASKBAR\0")
                    == Some(true)
                {
                    continue;
                }
                if desktop == "-1"
                    && (wm_class.eq_ignore_ascii_case("n/a") || title.trim().is_empty())
                {
                    continue;
                }

                let app_name = derive_native_app_name(wm_class, &title);
                let cur_num = u64::from_str_radix(win_id.trim_start_matches("0x"), 16).ok();
                let is_active = active_num.is_some() && cur_num == active_num;
                let is_minimized =
                    x11_lock::ayaz_has_wm_state(&parts[0], b"_NET_WM_STATE_HIDDEN\0") == Some(true);

                windows.push(NativeWindowInfo {
                    id: parts[0].to_string(),
                    title,
                    app_name,
                    wm_class: wm_class.to_string(),
                    is_active,
                    is_minimized,
                });
            }
            Ok(windows)
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(vec![])
        }
    })
    .await
    .map_err(|e| format!("Yerel pencereler okunamadı: {}", e))?
}

#[cfg(target_os = "linux")]
pub(crate) fn is_ayaz_wmctrl_entry(wm_class_lower: &str, title_lower: &str) -> bool {
    wm_class_lower.contains("ankora-desktop")
        || wm_class_lower.contains("ayaz-de")
        || wm_class_lower.contains("org.ankora.ayaz")
        || title_lower.contains("ayaz · ankora")
        || title_lower.contains("ayaz — ankora")
}

#[cfg(target_os = "linux")]
fn find_ayaz_window_id() -> Option<String> {
    let out = Command::new("wmctrl").args(["-l", "-x"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    for line in stdout.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 4 {
            continue;
        }
        let wm_class = parts[2].to_lowercase();
        let title = if parts.len() >= 5 {
            parts[4..].join(" ").to_lowercase()
        } else {
            String::new()
        };
        if is_ayaz_wmctrl_entry(&wm_class, &title) {
            return Some(parts[0].to_string());
        }
    }
    None
}

#[tauri::command]
pub async fn activate_native_window(id: String) -> Result<(), String> {
    let clean = id.trim().to_string();
    if !is_valid_x11_window_id(&clean) {
        return Err("Geçersiz X11 pencere kimliği.".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            lower_ayaz_window();
            let _ = Command::new("wmctrl")
                .args(["-i", "-r", &clean, "-b", "remove,hidden"])
                .output();
            let _ = Command::new("wmctrl")
                .args(["-i", "-r", &clean, "-b", "remove,shaded"])
                .output();
            let _ = Command::new("wmctrl").args(["-i", "-a", &clean]).output();
            let _ = Command::new("xdotool")
                .args(["windowraise", &clean])
                .output();
            let _ = Command::new("xdotool")
                .args(["windowactivate", &clean])
                .output();
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("Pencere etkinleştirilemedi: {}", e))?
}

#[tauri::command]
pub async fn close_native_window(id: String) -> Result<(), String> {
    let clean = id.trim().to_string();
    if !is_valid_x11_window_id(&clean) {
        return Err("Geçersiz X11 pencere kimliği.".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let mut cmd = Command::new("wmctrl");
            cmd.args(["-i", "-c", &clean]);
            let _ = spawn_reaped(&mut cmd);
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("Pencere kapatılamadı: {}", e))?
}

#[tauri::command]
pub async fn minimize_native_window(id: String) -> Result<(), String> {
    let clean = id.trim().to_string();
    if !is_valid_x11_window_id(&clean) {
        return Err("Geçersiz X11 pencere kimliği.".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let mut cmd = Command::new("wmctrl");
            cmd.args(["-i", "-r", &clean, "-b", "add,hidden"]);
            let _ = spawn_reaped(&mut cmd);
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("Pencere küçültülemedi: {}", e))?
}

#[tauri::command]
pub fn minimize_all_windows() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let mut cmd = Command::new("wmctrl");
        cmd.args(["-k", "on"]);
        let _ = spawn_reaped(&mut cmd);
    }
    Ok(())
}

#[cfg(target_os = "linux")]
static LAST_AYAZ_SCREEN_RECT: Mutex<Option<(i32, i32, u32, u32)>> = Mutex::new(None);

#[cfg(target_os = "linux")]
static AYAZ_GEOMETRY_PIN_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn parse_screen_wxh(token: &str) -> Option<(u32, u32)> {
    let (w_s, h_s) = token.split_once('x')?;
    let w = w_s.trim().parse::<u32>().ok()?;
    let h = h_s.trim().parse::<u32>().ok()?;
    (w >= 640 && h >= 480).then_some((w, h))
}

/// xrandr çıktı satırından `WxH+X+Y` tam monitör geometrisini ayrıştırır
/// (çoklu monitörde birincil ekranın (0,0) dışında olduğu düzenler dahil).
pub(crate) fn parse_xrandr_output_rect(line: &str) -> Option<(i32, i32, u32, u32)> {
    for tok in line.split_whitespace() {
        let mut parts = tok.split('+');
        let res = parts.next()?;
        let x_str = parts.next();
        let y_str = parts.next();
        if let (Some(xs), Some(ys)) = (x_str, y_str) {
            if let (Some((w, h)), Ok(x), Ok(y)) = (
                parse_screen_wxh(res),
                xs.trim().parse::<i32>(),
                ys.trim().parse::<i32>(),
            ) {
                return Some((x, y, w, h));
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
pub(crate) fn parse_xrandr_output_mode(line: &str) -> Option<(u32, u32)> {
    parse_xrandr_output_rect(line).map(|(_, _, w, h)| (w, h))
}

#[cfg(target_os = "linux")]
pub(crate) fn detect_primary_monitor_rect() -> Option<(i32, i32, u32, u32)> {
    let out = Command::new("xrandr").arg("--current").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    for line in stdout.lines() {
        if line.contains(" connected") && line.contains(" primary") {
            if let Some(rect) = parse_xrandr_output_rect(line) {
                return Some(rect);
            }
        }
    }
    for line in stdout.lines() {
        if line.contains(" connected") && !line.contains(" disconnected") {
            if let Some(rect) = parse_xrandr_output_rect(line) {
                return Some(rect);
            }
        }
    }
    for line in stdout.lines() {
        if (line.starts_with(' ') || line.starts_with('\t')) && line.contains('*') {
            if let Some((w, h)) = line.split_whitespace().next().and_then(parse_screen_wxh) {
                return Some((0, 0, w, h));
            }
        }
    }
    for line in stdout.lines() {
        if let Some(rest) = line.split("current ").nth(1) {
            if let Some(seg) = rest.split(',').next() {
                let compact: String = seg.chars().filter(|c| !c.is_whitespace()).collect();
                if let Some((w, h)) = parse_screen_wxh(&compact) {
                    return Some((0, 0, w, h));
                }
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
pub(crate) fn detect_primary_screen_dimensions() -> Option<(u32, u32)> {
    detect_primary_monitor_rect().map(|(_, _, w, h)| (w, h))
}

#[cfg(target_os = "linux")]
#[allow(non_camel_case_types)]
pub(crate) mod x11_lock {
    use std::ffi::{c_char, c_int, c_long, c_uchar, c_uint, c_ulong, c_void};

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct XClientMessageEvent {
        event_type: c_int,
        serial: c_ulong,
        send_event: c_int,
        display: *mut c_void,
        window: c_ulong,
        message_type: c_ulong,
        format: c_int,
        data: [c_long; 5],
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    #[allow(dead_code)]
    struct XConfigureEvent {
        event_type: c_int,
        serial: c_ulong,
        send_event: c_int,
        display: *mut c_void,
        event: c_ulong,
        window: c_ulong,
        x: c_int,
        y: c_int,
        width: c_int,
        height: c_int,
        border_width: c_int,
        above: c_ulong,
        override_redirect: c_int,
    }

    #[repr(C)]
    union XEvent {
        event_type: c_int,
        xclient: XClientMessageEvent,
        xconfigure: XConfigureEvent,
        pad: [c_long; 24],
    }

    #[link(name = "X11")]
    extern "C" {
        fn XInitThreads() -> c_int;
        fn XSetErrorHandler(
            handler: Option<extern "C" fn(*mut c_void, *mut c_void) -> c_int>,
        ) -> *mut c_void;
        fn XOpenDisplay(display_name: *const c_char) -> *mut c_void;
        fn XCloseDisplay(display: *mut c_void) -> c_int;
        fn XDefaultRootWindow(display: *mut c_void) -> c_ulong;
        fn XInternAtom(
            display: *mut c_void,
            atom_name: *const c_char,
            only_if_exists: c_int,
        ) -> c_ulong;
        fn XChangeProperty(
            display: *mut c_void,
            w: c_ulong,
            property: c_ulong,
            prop_type: c_ulong,
            format: c_int,
            mode: c_int,
            data: *const c_uchar,
            nelements: c_int,
        ) -> c_int;
        fn XGetWindowProperty(
            display: *mut c_void,
            w: c_ulong,
            property: c_ulong,
            long_offset: c_long,
            long_length: c_long,
            delete: c_int,
            req_type: c_ulong,
            actual_type_return: *mut c_ulong,
            actual_format_return: *mut c_int,
            nitems_return: *mut c_ulong,
            bytes_after_return: *mut c_ulong,
            prop_return: *mut *mut c_uchar,
        ) -> c_int;
        fn XSendEvent(
            display: *mut c_void,
            w: c_ulong,
            propagate: c_int,
            event_mask: c_long,
            event_send: *mut XEvent,
        ) -> c_int;
        fn XSetInputFocus(
            display: *mut c_void,
            focus: c_ulong,
            revert_to: c_int,
            time: c_ulong,
        ) -> c_int;
        fn XFree(data: *mut c_void) -> c_int;
        fn XFlush(display: *mut c_void) -> c_int;
        fn XSelectInput(display: *mut c_void, w: c_ulong, event_mask: c_long) -> c_int;
        fn XPending(display: *mut c_void) -> c_int;
        fn XNextEvent(display: *mut c_void, event_return: *mut XEvent) -> c_int;
        fn XMoveWindow(display: *mut c_void, w: c_ulong, x: c_int, y: c_int) -> c_int;
        fn XMoveResizeWindow(
            display: *mut c_void,
            w: c_ulong,
            x: c_int,
            y: c_int,
            width: c_uint,
            height: c_uint,
        ) -> c_int;
        fn XTranslateCoordinates(
            display: *mut c_void,
            src_w: c_ulong,
            dest_w: c_ulong,
            src_x: c_int,
            src_y: c_int,
            dest_x_return: *mut c_int,
            dest_y_return: *mut c_int,
            child_return: *mut c_ulong,
        ) -> c_int;
    }

    const PROP_MODE_REPLACE: c_int = 0;
    const XA_ATOM: c_ulong = 4;
    const XA_CARDINAL: c_ulong = 6;
    const XA_WM_NORMAL_HINTS: c_ulong = 40;
    const XA_WM_SIZE_HINTS: c_ulong = 41;
    const CONFIGURE_NOTIFY: c_int = 22;
    const CLIENT_MESSAGE: c_int = 33;
    const STRUCTURE_NOTIFY_MASK: c_long = 1 << 17;
    const SUBSTRUCTURE_NOTIFY_MASK: c_long = 1 << 19;
    const SUBSTRUCTURE_REDIRECT_MASK: c_long = 1 << 20;
    const NET_WM_STATE_REMOVE: c_long = 0;
    const NET_WM_STATE_ADD: c_long = 1;
    const REVERT_TO_PARENT: c_int = 2;
    const CURRENT_TIME: c_ulong = 0;
    const MWM_HINTS_FUNCTIONS: c_ulong = 1;
    const MWM_HINTS_DECORATIONS: c_ulong = 2;
    const MWM_FUNC_ALL: c_ulong = 1;
    const MWM_FUNC_CLOSE: c_ulong = 1 << 5;
    const MWM_DECOR_BORDER: c_ulong = 1 << 1;
    const US_POSITION: c_long = 1 << 0;
    const P_POSITION: c_long = 1 << 2;
    const P_MIN_SIZE: c_long = 1 << 4;
    const P_MAX_SIZE: c_long = 1 << 5;
    const P_WIN_GRAVITY: c_long = 1 << 9;
    // StaticGravity (10): ICCCM standardında WM dekor/kenarlık/reconfigure
    // anında istemci pencere kökünün aşağı kaymasını engeller.
    const STATIC_GRAVITY: c_long = 10;

    static X11_THREADS_INIT: std::sync::Once = std::sync::Once::new();

    extern "C" fn ayaz_x11_nonfatal_error_handler(
        _dpy: *mut c_void,
        _err: *mut c_void,
    ) -> c_int {
        0
    }

    /// GDK3 `gtk_init()` süreç-geneli `XSetErrorHandler` değerini kendi ölümcül
    /// `gdk_x_error` işleyicisiyle ezdiği için `setup()` sonrasında ve arka plan
    /// X11 çağrılarında güvenle yeniden çağrılabilir.
    pub fn install_x11_error_handler() {
        unsafe {
            let _ = XSetErrorHandler(Some(ayaz_x11_nonfatal_error_handler));
        }
    }

    /// Çok iş parçacıklı X11 çağrıları ve geçici BadWindow/XRandR olaylarının
    /// varsayılan Xlib hata işleyicisi yüzünden ayaz-de sürecini çökertmesini önler.
    pub fn init_x11_safety() {
        X11_THREADS_INIT.call_once(|| unsafe {
            let _ = XInitThreads();
        });
        install_x11_error_handler();
    }

    fn parse_xid(win_id_hex: &str) -> Option<c_ulong> {
        let s = win_id_hex.trim();
        let hex = s
            .strip_prefix("0x")
            .or_else(|| s.strip_prefix("0X"))
            .unwrap_or(s);
        c_ulong::from_str_radix(hex, 16).ok().filter(|&v| v != 0)
    }

    unsafe fn read_prop_ulongs(
        dpy: *mut c_void,
        xid: c_ulong,
        prop: c_ulong,
        req_type: c_ulong,
        expected_len: usize,
    ) -> Option<Vec<c_ulong>> {
        let mut actual_type: c_ulong = 0;
        let mut actual_format: c_int = 0;
        let mut nitems: c_ulong = 0;
        let mut bytes_after: c_ulong = 0;
        let mut raw: *mut c_uchar = std::ptr::null_mut();

        let status = XGetWindowProperty(
            dpy,
            xid,
            prop,
            0,
            expected_len as c_long,
            0,
            req_type,
            &mut actual_type,
            &mut actual_format,
            &mut nitems,
            &mut bytes_after,
            &mut raw,
        );
        if status != 0 || raw.is_null() {
            if !raw.is_null() {
                XFree(raw.cast::<c_void>());
            }
            return None;
        }
        let result = if actual_format == 32 && (nitems as usize) >= expected_len {
            let ptr = raw.cast::<c_ulong>();
            let mut out = Vec::with_capacity(nitems as usize);
            for i in 0..(nitems as usize) {
                out.push(std::ptr::read_unaligned(ptr.add(i)));
            }
            Some(out)
        } else {
            None
        };
        XFree(raw.cast::<c_void>());
        result
    }

    /// Ayaz ana penceresine X11 özellik katmanında boyut/taşıma kilidi uygular:
    /// - `_MOTIF_WM_HINTS`: yalnız `CLOSE` işlevi (RESIZE/MOVE/MAXIMIZE kapalı) ve `BORDER`
    ///   (Openbox `client_is_oldfullscreen` devreye girip arka plandaki pencereleri gizlemesin).
    /// - `WM_NORMAL_HINTS`: `min == max == (W, H)` + `NorthWestGravity`, fakat GTK'nın kendi
    ///   `gtk_window_set_resizable(false)` / `800x600` fixed-size kancası ve Tao 5px resize
    ///   oku tetiklenmez.
    pub fn set_ayaz_x11_lock(
        win_id_hex: &str,
        dims: Option<(u32, u32)>,
        lock: bool,
        only_if_unlocked: bool,
    ) {
        let Some(xid) = parse_xid(win_id_hex) else {
            return;
        };
        install_x11_error_handler();
        unsafe {
            let dpy = XOpenDisplay(std::ptr::null());
            if dpy.is_null() {
                return;
            }
            let motif_atom = XInternAtom(dpy, b"_MOTIF_WM_HINTS\0".as_ptr().cast::<c_char>(), 0);
            let want_motif: [c_ulong; 5] = if lock {
                [
                    MWM_HINTS_FUNCTIONS | MWM_HINTS_DECORATIONS,
                    MWM_FUNC_CLOSE,
                    MWM_DECOR_BORDER,
                    0,
                    0,
                ]
            } else {
                [
                    MWM_HINTS_FUNCTIONS | MWM_HINTS_DECORATIONS,
                    MWM_FUNC_ALL,
                    MWM_DECOR_BORDER,
                    0,
                    0,
                ]
            };

            let mut want_normal: [c_long; 18] = [0; 18];
            if lock {
                if let Some((w, h)) =
                    dims.filter(|(w, h)| *w > 0 && *h > 0 && *w <= 16384 && *h <= 8192)
                {
                    want_normal[0] =
                        US_POSITION | P_POSITION | P_MIN_SIZE | P_MAX_SIZE | P_WIN_GRAVITY;
                    want_normal[5] = w as c_long;
                    want_normal[6] = h as c_long;
                    want_normal[7] = w as c_long;
                    want_normal[8] = h as c_long;
                } else {
                    want_normal[0] = US_POSITION | P_POSITION | P_WIN_GRAVITY;
                }
            } else {
                want_normal[0] = P_WIN_GRAVITY;
            }
            want_normal[17] = STATIC_GRAVITY;

            let need_motif = if only_if_unlocked && motif_atom != 0 {
                read_prop_ulongs(dpy, xid, motif_atom, motif_atom, 5)
                    .map(|cur| cur[..5] != want_motif)
                    .unwrap_or(true)
            } else {
                motif_atom != 0
            };

            let need_normal = if only_if_unlocked {
                read_prop_ulongs(dpy, xid, XA_WM_NORMAL_HINTS, XA_WM_SIZE_HINTS, 18)
                    .map(|cur| {
                        cur[0] != want_normal[0] as c_ulong
                            || cur[5] != want_normal[5] as c_ulong
                            || cur[6] != want_normal[6] as c_ulong
                            || cur[7] != want_normal[7] as c_ulong
                            || cur[8] != want_normal[8] as c_ulong
                            || cur[17] != want_normal[17] as c_ulong
                    })
                    .unwrap_or(true)
            } else {
                true
            };

            if need_motif && motif_atom != 0 {
                XChangeProperty(
                    dpy,
                    xid,
                    motif_atom,
                    motif_atom,
                    32,
                    PROP_MODE_REPLACE,
                    want_motif.as_ptr().cast::<c_uchar>(),
                    5,
                );
            }
            if need_normal {
                XChangeProperty(
                    dpy,
                    xid,
                    XA_WM_NORMAL_HINTS,
                    XA_WM_SIZE_HINTS,
                    32,
                    PROP_MODE_REPLACE,
                    want_normal.as_ptr().cast::<c_uchar>(),
                    18,
                );
            }
            if need_motif || need_normal {
                XFlush(dpy);
            }
            XCloseDisplay(dpy);
        }
    }

    pub fn get_ayaz_origin(win_id_hex: &str) -> Option<(i32, i32)> {
        let xid = parse_xid(win_id_hex)?;
        install_x11_error_handler();
        unsafe {
            let dpy = XOpenDisplay(std::ptr::null());
            if dpy.is_null() {
                return None;
            }
            let root = XDefaultRootWindow(dpy);
            let mut dest_x: c_int = 0;
            let mut dest_y: c_int = 0;
            let mut child: c_ulong = 0;
            let ok =
                XTranslateCoordinates(dpy, xid, root, 0, 0, &mut dest_x, &mut dest_y, &mut child);
            XCloseDisplay(dpy);
            if ok != 0 {
                Some((dest_x as i32, dest_y as i32))
            } else {
                None
            }
        }
    }

    pub fn force_ayaz_origin(win_id_hex: &str, rect: Option<(i32, i32, u32, u32)>) {
        let Some(xid) = parse_xid(win_id_hex) else {
            return;
        };
        init_x11_safety();
        unsafe {
            let dpy = XOpenDisplay(std::ptr::null());
            if dpy.is_null() {
                return;
            }
            if let Some((x, y, w, h)) =
                rect.filter(|(_, _, w, h)| *w > 0 && *h > 0 && *w <= 16384 && *h <= 8192)
            {
                XMoveResizeWindow(dpy, xid, x as c_int, y as c_int, w as c_uint, h as c_uint);
            } else if let Some((x, y, _, _)) = rect {
                XMoveWindow(dpy, xid, x as c_int, y as c_int);
            } else {
                XMoveWindow(dpy, xid, 0, 0);
            }
            XFlush(dpy);
            XCloseDisplay(dpy);
        }
    }

    pub fn ayaz_has_wm_state(win_id_hex: &str, state_atom_name: &[u8]) -> Option<bool> {
        let xid = parse_xid(win_id_hex)?;
        install_x11_error_handler();
        unsafe {
            let dpy = XOpenDisplay(std::ptr::null());
            if dpy.is_null() {
                return None;
            }
            let wm_state_atom = XInternAtom(dpy, b"_NET_WM_STATE\0".as_ptr().cast::<c_char>(), 1);
            let target_atom = XInternAtom(dpy, state_atom_name.as_ptr().cast::<c_char>(), 1);
            let res = if wm_state_atom != 0 && target_atom != 0 {
                let mut actual_type: c_ulong = 0;
                let mut actual_format: c_int = 0;
                let mut nitems: c_ulong = 0;
                let mut bytes_after: c_ulong = 0;
                let mut raw: *mut c_uchar = std::ptr::null_mut();
                let status = XGetWindowProperty(
                    dpy,
                    xid,
                    wm_state_atom,
                    0,
                    32,
                    0,
                    XA_ATOM,
                    &mut actual_type,
                    &mut actual_format,
                    &mut nitems,
                    &mut bytes_after,
                    &mut raw,
                );
                let found = if status == 0 && !raw.is_null() && actual_format == 32 {
                    let ptr = raw.cast::<c_ulong>();
                    let mut matched = false;
                    for i in 0..(nitems as usize) {
                        if std::ptr::read_unaligned(ptr.add(i)) == target_atom {
                            matched = true;
                            break;
                        }
                    }
                    Some(matched)
                } else {
                    None
                };
                if !raw.is_null() {
                    XFree(raw.cast::<c_void>());
                }
                found
            } else {
                None
            };
            XCloseDisplay(dpy);
            res
        }
    }

    pub fn get_workarea_rect() -> Option<(i32, i32, u32, u32)> {
        unsafe {
            let dpy = XOpenDisplay(std::ptr::null());
            if dpy.is_null() {
                return None;
            }
            let root = XDefaultRootWindow(dpy);
            let atom = XInternAtom(dpy, b"_NET_WORKAREA\0".as_ptr().cast::<c_char>(), 1);
            let res = if atom != 0 {
                read_prop_ulongs(dpy, root, atom, XA_CARDINAL, 4).and_then(|vals| {
                    let x = vals[0] as i32;
                    let y = vals[1] as i32;
                    let w = vals[2] as u32;
                    let h = vals[3] as u32;
                    (w >= 640 && h >= 420).then_some((x, y, w, h))
                })
            } else {
                None
            };
            XCloseDisplay(dpy);
            res
        }
    }

    pub fn set_ayaz_wm_layer(
        win_id_hex: &str,
        above: bool,
        rect: Option<(i32, i32, u32, u32)>,
    ) -> bool {
        let Some(xid) = parse_xid(win_id_hex) else {
            return false;
        };
        init_x11_safety();
        let (target_name, opposite_name): (&[u8], &[u8]) = if above {
            (b"_NET_WM_STATE_ABOVE\0", b"_NET_WM_STATE_BELOW\0")
        } else {
            (b"_NET_WM_STATE_BELOW\0", b"_NET_WM_STATE_ABOVE\0")
        };
        let (tx, ty) = rect.map(|(x, y, _, _)| (x, y)).unwrap_or((0, 0));
        unsafe {
            let dpy = XOpenDisplay(std::ptr::null());
            if dpy.is_null() {
                return false;
            }
            let wm_state_atom = XInternAtom(dpy, b"_NET_WM_STATE\0".as_ptr().cast::<c_char>(), 0);
            let target_atom = XInternAtom(dpy, target_name.as_ptr().cast::<c_char>(), 0);
            let opposite_atom = XInternAtom(dpy, opposite_name.as_ptr().cast::<c_char>(), 0);
            let ok = if wm_state_atom != 0 && target_atom != 0 {
                let root = XDefaultRootWindow(dpy);
                if opposite_atom != 0 {
                    let mut rem_ev = XEvent {
                        xclient: XClientMessageEvent {
                            event_type: CLIENT_MESSAGE,
                            serial: 0,
                            send_event: 1,
                            display: dpy,
                            window: xid,
                            message_type: wm_state_atom,
                            format: 32,
                            data: [NET_WM_STATE_REMOVE, opposite_atom as c_long, 0, 2, 0],
                        },
                    };
                    XSendEvent(
                        dpy,
                        root,
                        0,
                        SUBSTRUCTURE_REDIRECT_MASK | SUBSTRUCTURE_NOTIFY_MASK,
                        &mut rem_ev,
                    );
                }
                let mut ev = XEvent {
                    xclient: XClientMessageEvent {
                        event_type: CLIENT_MESSAGE,
                        serial: 0,
                        send_event: 1,
                        display: dpy,
                        window: xid,
                        message_type: wm_state_atom,
                        format: 32,
                        data: [NET_WM_STATE_ADD, target_atom as c_long, 0, 2, 0],
                    },
                };
                XSendEvent(
                    dpy,
                    root,
                    0,
                    SUBSTRUCTURE_REDIRECT_MASK | SUBSTRUCTURE_NOTIFY_MASK,
                    &mut ev,
                );
                let mut dest_x: c_int = 0;
                let mut dest_y: c_int = 0;
                let mut child: c_ulong = 0;
                let translated = XTranslateCoordinates(
                    dpy,
                    xid,
                    root,
                    0,
                    0,
                    &mut dest_x,
                    &mut dest_y,
                    &mut child,
                );
                if translated == 0 || (dest_x as i32 - tx).abs() > 1 || (dest_y as i32 - ty).abs() > 1 {
                    if let Some((x, y, w, h)) =
                        rect.filter(|(_, _, w, h)| *w > 0 && *h > 0 && *w <= 16384 && *h <= 8192)
                    {
                        XMoveResizeWindow(dpy, xid, x as c_int, y as c_int, w as c_uint, h as c_uint);
                    } else {
                        XMoveWindow(dpy, xid, tx as c_int, ty as c_int);
                    }
                }
                XFlush(dpy);
                true
            } else {
                false
            };
            XCloseDisplay(dpy);
            ok
        }
    }

    /// Olay güdümlü X11 ConfigureNotify gözcüsü: Openbox veya XRandR AyazDE kök
    /// penceresini birincil ekran köşesi dışına ittiği anda (<1ms içinde)
    /// tek X11 bağlantısından sıfır alt süreçle yerine sabitler.
    pub fn watch_ayaz_configure_events(win_id_hex: &str) {
        let Some(xid) = parse_xid(win_id_hex) else {
            return;
        };
        init_x11_safety();
        unsafe {
            let dpy = XOpenDisplay(std::ptr::null());
            if dpy.is_null() {
                return;
            }
            let root = XDefaultRootWindow(dpy);
            XSelectInput(dpy, xid, STRUCTURE_NOTIFY_MASK);
            XFlush(dpy);
            let mut ev: XEvent = std::mem::zeroed();
            loop {
                if XPending(dpy) > 0 {
                    XNextEvent(dpy, &mut ev);
                    if ev.event_type == CONFIGURE_NOTIFY && ev.xconfigure.window == xid {
                        let mut dest_x: c_int = 0;
                        let mut dest_y: c_int = 0;
                        let mut child: c_ulong = 0;
                        let ok = XTranslateCoordinates(
                            dpy,
                            xid,
                            root,
                            0,
                            0,
                            &mut dest_x,
                            &mut dest_y,
                            &mut child,
                        );
                        let target = super::LAST_AYAZ_SCREEN_RECT
                            .lock()
                            .ok()
                            .and_then(|g| *g);
                        let (tx, ty) = target.map(|(x, y, _, _)| (x, y)).unwrap_or((0, 0));
                        if ok != 0 && ((dest_x as i32 - tx).abs() > 1 || (dest_y as i32 - ty).abs() > 1) {
                            if let Some((x, y, w, h)) = target
                                .filter(|(_, _, w, h)| *w > 0 && *h > 0 && *w <= 16384 && *h <= 8192)
                            {
                                XMoveResizeWindow(
                                    dpy,
                                    xid,
                                    x as c_int,
                                    y as c_int,
                                    w as c_uint,
                                    h as c_uint,
                                );
                            } else {
                                XMoveWindow(dpy, xid, tx as c_int, ty as c_int);
                            }
                            XFlush(dpy);
                        }
                    }
                } else {
                    std::thread::sleep(std::time::Duration::from_millis(40));
                }
            }
        }
    }

    pub fn activate_ayaz_window(win_id_hex: &str) -> bool {
        let Some(xid) = parse_xid(win_id_hex) else {
            return false;
        };
        install_x11_error_handler();
        unsafe {
            let dpy = XOpenDisplay(std::ptr::null());
            if dpy.is_null() {
                return false;
            }
            let active_atom =
                XInternAtom(dpy, b"_NET_ACTIVE_WINDOW\0".as_ptr().cast::<c_char>(), 0);
            if active_atom != 0 {
                let root = XDefaultRootWindow(dpy);
                let mut ev = XEvent {
                    xclient: XClientMessageEvent {
                        event_type: CLIENT_MESSAGE,
                        serial: 0,
                        send_event: 1,
                        display: dpy,
                        window: xid,
                        message_type: active_atom,
                        format: 32,
                        data: [2, 0, 0, 0, 0],
                    },
                };
                XSendEvent(
                    dpy,
                    root,
                    0,
                    SUBSTRUCTURE_REDIRECT_MASK | SUBSTRUCTURE_NOTIFY_MASK,
                    &mut ev,
                );
            }
            let wm_state_atom = XInternAtom(dpy, b"WM_STATE\0".as_ptr().cast::<c_char>(), 1);
            let is_normal_state = wm_state_atom != 0
                && read_prop_ulongs(dpy, xid, wm_state_atom, wm_state_atom, 1)
                    .and_then(|vals| vals.first().copied())
                    == Some(1);
            if is_normal_state {
                XSetInputFocus(dpy, xid, REVERT_TO_PARENT, CURRENT_TIME);
            }
            XFlush(dpy);
            XCloseDisplay(dpy);
            true
        }
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn detect_workarea_rect() -> Option<(i32, i32, u32, u32)> {
    x11_lock::get_workarea_rect().or_else(detect_primary_monitor_rect)
}

#[cfg(target_os = "linux")]
pub(crate) fn is_openbox_active_wm() -> bool {
    let xdg = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_ascii_lowercase();
    let sess = std::env::var("DESKTOP_SESSION").unwrap_or_default().to_ascii_lowercase();
    if xdg.contains("xfce")
        || xdg.contains("kde")
        || xdg.contains("plasma")
        || sess.contains("xfce")
        || sess.contains("plasma")
    {
        return false;
    }
    Command::new("pgrep")
        .args(["-x", "openbox"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn pin_ayaz_window_geometry(rect: Option<(i32, i32, u32, u32)>) {
    if is_standalone_app() {
        return;
    }
    let target = rect.or_else(detect_primary_monitor_rect);
    let target_dims = target.map(|(_, _, w, h)| (w, h));
    let (tx, ty) = target.map(|(x, y, _, _)| (x, y)).unwrap_or((0, 0));
    // StaticGravity (10) ile pencere üst-solu birincil monitör köşesinde (tx, ty) kalır.
    let geom_arg = match target {
        Some((x, y, w, h)) => format!("10,{},{},{},{}", x, y, w, h),
        None => "10,0,0,-1,-1".to_string(),
    };
    if let Some(win_id) = find_ayaz_window_id() {
        x11_lock::set_ayaz_x11_lock(&win_id, target_dims, false, false);
        let _ = Command::new("wmctrl")
            .args([
                "-i",
                "-r",
                &win_id,
                "-b",
                "remove,maximized_vert,maximized_horz,fullscreen",
            ])
            .output();
        let _ = Command::new("wmctrl")
            .args(["-i", "-r", &win_id, "-e", &geom_arg])
            .output();
        let _ = Command::new("wmctrl")
            .args(["-i", "-r", &win_id, "-b", "add,skip_taskbar,skip_pager"])
            .output();
        if let Some((ox, oy)) = x11_lock::get_ayaz_origin(&win_id) {
            if (ox - tx).abs() > 1 || (oy - ty).abs() > 1 {
                x11_lock::force_ayaz_origin(&win_id, target);
            }
        }
        x11_lock::set_ayaz_x11_lock(&win_id, target_dims, true, false);
    } else {
        let _ = Command::new("wmctrl")
            .args([
                "-r",
                "Ayaz · Ankora",
                "-b",
                "remove,maximized_vert,maximized_horz,fullscreen",
            ])
            .output();
        let _ = Command::new("wmctrl")
            .args(["-r", "Ayaz · Ankora", "-e", &geom_arg])
            .output();
        let _ = Command::new("wmctrl")
            .args(["-r", "Ayaz · Ankora", "-b", "add,skip_taskbar,skip_pager"])
            .output();
    }
}

#[cfg(target_os = "linux")]
fn ensure_ayaz_window_locked(dims: Option<(u32, u32)>) {
    let Ok(_guard) = AYAZ_GEOMETRY_PIN_LOCK.try_lock() else {
        return;
    };
    let target = dims.or_else(detect_primary_screen_dimensions);
    if let Some(win_id) = find_ayaz_window_id() {
        x11_lock::set_ayaz_x11_lock(&win_id, target, true, true);
    }
}

#[cfg(target_os = "linux")]
fn pin_ayaz_window_with_app(app: &tauri::AppHandle) {
    use tauri::Manager;
    let _guard = AYAZ_GEOMETRY_PIN_LOCK.lock().ok();
    let Some(win) = app.get_webview_window("main") else {
        pin_ayaz_window_geometry(None);
        return;
    };
    let rect = detect_primary_monitor_rect().or_else(|| {
        win.primary_monitor()
            .or_else(|_| win.current_monitor())
            .ok()
            .flatten()
            .map(|m| {
                let p = m.position();
                let s = m.size();
                (p.x, p.y, s.width, s.height)
            })
            .filter(|(_, _, w, h)| *w >= 640 && *h >= 480)
    });

    if let Some((x, y, w, h)) = rect {
        let cur_size = win.inner_size().ok().map(|s| (s.width, s.height));
        let cur_pos = win.outer_position().ok().map(|p| (p.x, p.y));
        let size_differs = cur_size
            .map(|(cw, ch)| cw.abs_diff(w) > 2 || ch.abs_diff(h) > 2)
            .unwrap_or(true);
        let pos_differs = cur_pos
            .map(|(cx, cy)| (cx - x).abs() > 2 || (cy - y).abs() > 2)
            .unwrap_or(true);
        if size_differs || pos_differs {
            if let Some(win_id) = find_ayaz_window_id() {
                x11_lock::set_ayaz_x11_lock(&win_id, Some((w, h)), false, false);
            }
            let phys_size = tauri::PhysicalSize::new(w, h);
            let _ = win.set_size(tauri::Size::Physical(phys_size));
            let _ = win.set_position(tauri::Position::Physical(
                tauri::PhysicalPosition::new(x, y),
            ));
            std::thread::sleep(Duration::from_millis(45));
        }
        if let Ok(mut last) = LAST_AYAZ_SCREEN_RECT.lock() {
            *last = Some((x, y, w, h));
        }
        pin_ayaz_window_geometry(Some((x, y, w, h)));
    } else {
        pin_ayaz_window_geometry(None);
    }
}

#[cfg(target_os = "linux")]
fn ayaz_window_needs_repin(win: &tauri::WebviewWindow, check_xrandr: bool) -> bool {
    let mon_rect = win
        .primary_monitor()
        .or_else(|_| win.current_monitor())
        .ok()
        .flatten()
        .map(|m| {
            let p = m.position();
            let s = m.size();
            (p.x, p.y, s.width, s.height)
        })
        .filter(|(_, _, w, h)| *w >= 640 && *h >= 480);

    let xrandr_rect = if check_xrandr {
        detect_primary_monitor_rect()
    } else {
        None
    };

    let last_rect = LAST_AYAZ_SCREEN_RECT.lock().ok().and_then(|g| *g);
    let cur_size = win.inner_size().ok().map(|s| (s.width, s.height));
    let cur_pos = win.outer_position().ok().map(|p| (p.x, p.y));

    let target = xrandr_rect.or(mon_rect).or(last_rect);
    let (tx, ty) = target.map(|(x, y, _, _)| (x, y)).unwrap_or((0, 0));
    let size_mismatch = match (target, cur_size) {
        (Some((_, _, tw, th)), Some((cw, ch))) => tw.abs_diff(cw) > 2 || th.abs_diff(ch) > 2,
        _ => false,
    };
    let screen_changed = match (xrandr_rect.or(mon_rect), last_rect) {
        (Some(cur), Some(last)) => cur != last,
        (Some(_), None) => true,
        _ => false,
    };
    let pos_drifted = match cur_pos {
        Some((x, y)) => (x - tx).abs() > 2 || (y - ty).abs() > 2,
        None => false,
    };
    let x11_drifted = find_ayaz_window_id()
        .and_then(|wid| x11_lock::get_ayaz_origin(&wid))
        .map(|(x, y)| (x - tx).abs() > 1 || (y - ty).abs() > 1)
        .unwrap_or(false);

    screen_changed || size_mismatch || pos_drifted || x11_drifted
}

#[cfg(target_os = "linux")]
pub(crate) fn spawn_ayaz_geometry_guardian(app: tauri::AppHandle) {
    use tauri::Manager;
    std::thread::spawn(move || {
        for delay_ms in [120u64, 420, 950] {
            std::thread::sleep(Duration::from_millis(delay_ms));
            if let Some(win) = app.get_webview_window("main") {
                if ayaz_window_needs_repin(&win, true) {
                    pin_ayaz_window_with_app(&app);
                } else {
                    let dims = win
                        .inner_size()
                        .ok()
                        .map(|s| (s.width, s.height))
                        .filter(|(w, h)| *w >= 640 && *h >= 480);
                    ensure_ayaz_window_locked(dims);
                }
            }
        }
        // Olay güdümlü X11 ConfigureNotify gözcüsü: 4 sn polling yerine <1ms anlık kilit
        if let Some(wid) = find_ayaz_window_id() {
            std::thread::spawn(move || {
                x11_lock::watch_ayaz_configure_events(&wid);
            });
        }
        // Düşük frekanslı sağlık, monitör tak-çıkar (hotplug) algılama ve glibc heap iade döngüsü
        let mut tick: u32 = 0;
        loop {
            std::thread::sleep(Duration::from_secs(15));
            tick = tick.wrapping_add(1);
            let Some(win) = app.get_webview_window("main") else {
                break;
            };
            if win.is_minimized().unwrap_or(false) {
                continue;
            }
            if ayaz_window_needs_repin(&win, true) {
                pin_ayaz_window_with_app(&app);
            } else {
                let dims = win
                    .inner_size()
                    .ok()
                    .map(|s| (s.width, s.height))
                    .filter(|(w, h)| *w >= 640 && *h >= 480);
                ensure_ayaz_window_locked(dims);
            }
            #[cfg(target_env = "gnu")]
            if tick % 8 == 0 {
                unsafe {
                    extern "C" {
                        fn malloc_trim(pad: usize) -> i32;
                    }
                    malloc_trim(0);
                }
            }
        }
    });
}

#[cfg(target_os = "linux")]
fn snap_ayaz_origin_immediately(win_id: &str) {
    if is_standalone_app() {
        return;
    }
    let rect = LAST_AYAZ_SCREEN_RECT
        .lock()
        .ok()
        .and_then(|g| *g)
        .or_else(detect_primary_monitor_rect);
    let (tx, ty) = rect.map(|(x, y, _, _)| (x, y)).unwrap_or((0, 0));
    for (idx, delay_ms) in [0u64, 18, 70].into_iter().enumerate() {
        if delay_ms > 0 {
            std::thread::sleep(Duration::from_millis(delay_ms));
        }
        if let Some((x, y)) = x11_lock::get_ayaz_origin(win_id) {
            if (x - tx).abs() <= 1 && (y - ty).abs() <= 1 {
                if idx == 0 {
                    continue;
                }
                return;
            }
        }
        x11_lock::force_ayaz_origin(win_id, rect);
    }
}

#[cfg(target_os = "linux")]
fn activate_ayaz_x11(win_id: &str) {
    if !x11_lock::activate_ayaz_window(win_id) {
        let _ = Command::new("xdotool")
            .args(["windowactivate", win_id])
            .output();
        let _ = Command::new("xdotool")
            .args(["windowfocus", win_id])
            .output();
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn raise_ayaz_window() {
    if is_standalone_app() {
        return;
    }
    // Openbox _NET_WM_STATE_ABOVE uygularken BELOW bayrağını tek atomik geçişte
    // kendisi kaldırır; zaten ABOVE katmanındaysa bile X11 klavye odağını yenile.
    let rect = LAST_AYAZ_SCREEN_RECT
        .lock()
        .ok()
        .and_then(|g| *g)
        .or_else(detect_primary_monitor_rect);
    if let Some(win_id) = find_ayaz_window_id() {
        if x11_lock::ayaz_has_wm_state(&win_id, b"_NET_WM_STATE_ABOVE\0") == Some(true) {
            activate_ayaz_x11(&win_id);
            return;
        }
        if !x11_lock::set_ayaz_wm_layer(&win_id, true, rect) {
            let _ = Command::new("wmctrl")
                .args(["-i", "-r", &win_id, "-b", "add,above"])
                .output();
        }
        snap_ayaz_origin_immediately(&win_id);
        activate_ayaz_x11(&win_id);
    } else {
        let _ = Command::new("wmctrl")
            .args(["-r", "Ayaz · Ankora", "-b", "add,above"])
            .output();
        let _ = Command::new("wmctrl")
            .args(["-a", "Ayaz · Ankora"])
            .output();
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn lower_ayaz_window() {
    if is_standalone_app() {
        return;
    }
    let rect = LAST_AYAZ_SCREEN_RECT
        .lock()
        .ok()
        .and_then(|g| *g)
        .or_else(detect_primary_monitor_rect);
    if let Some(win_id) = find_ayaz_window_id() {
        if x11_lock::ayaz_has_wm_state(&win_id, b"_NET_WM_STATE_BELOW\0") == Some(true) {
            return;
        }
        if !x11_lock::set_ayaz_wm_layer(&win_id, false, rect) {
            let _ = Command::new("wmctrl")
                .args(["-i", "-r", &win_id, "-b", "add,below"])
                .output();
        }
        snap_ayaz_origin_immediately(&win_id);
    } else {
        let _ = Command::new("wmctrl")
            .args(["-r", "Ayaz · Ankora", "-b", "add,below"])
            .output();
    }
}

static STANDALONE_APP_ID: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

static STANDALONE_IS_BUBBLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

pub struct StandaloneAppSpec {
    pub win_id: &'static str,
    pub slug: &'static str,
    pub title: &'static str,
    pub width: u32,
    pub height: u32,
    pub is_bubble: bool,
}

pub(crate) fn standalone_app_spec(raw: &str) -> Option<StandaloneAppSpec> {
    let clean = raw.trim().trim_start_matches("win-").to_ascii_lowercase();
    match clean.as_str() {
        "store" => Some(StandaloneAppSpec {
            win_id: "win-store",
            slug: "store",
            title: "Ankora Yazılım Merkezi",
            width: 960,
            height: 640,
            is_bubble: false,
        }),
        "webapp-store" | "webapp" => Some(StandaloneAppSpec {
            win_id: "win-webapp-store",
            slug: "webapp-store",
            title: "Ankora Web Mağazası",
            width: 860,
            height: 620,
            is_bubble: false,
        }),
        "gaming-hub" | "gaming" => Some(StandaloneAppSpec {
            win_id: "win-gaming-hub",
            slug: "gaming-hub",
            title: "Oyun & Windows Uyumluluk Merkezi",
            width: 860,
            height: 620,
            is_bubble: false,
        }),
        "phone-connect" | "phone" => Some(StandaloneAppSpec {
            win_id: "win-phone-connect",
            slug: "phone-connect",
            title: "Telefon Bağlantısı (KDE Connect)",
            width: 760,
            height: 560,
            is_bubble: false,
        }),
        "installer" => Some(StandaloneAppSpec {
            win_id: "win-installer",
            slug: "installer",
            title: "Ankora Linux Kurulum Aracı",
            width: 820,
            height: 580,
            is_bubble: false,
        }),
        "updater" => Some(StandaloneAppSpec {
            win_id: "win-updater",
            slug: "updater",
            title: "Ankora Güncelleyici",
            width: 720,
            height: 560,
            is_bubble: false,
        }),
        "welcome" | "oobe" => Some(StandaloneAppSpec {
            win_id: "win-welcome",
            slug: "welcome",
            title: "Ankora Karşılayıcı",
            width: 780,
            height: 560,
            is_bubble: false,
        }),
        "flasher" => Some(StandaloneAppSpec {
            win_id: "win-flasher",
            slug: "flasher",
            title: "Ankora USB Yazdırıcı",
            width: 680,
            height: 560,
            is_bubble: false,
        }),
        "settings" => Some(StandaloneAppSpec {
            win_id: "win-settings",
            slug: "settings",
            title: "Ankora Ayarlar",
            width: 920,
            height: 620,
            is_bubble: false,
        }),
        "files" => Some(StandaloneAppSpec {
            win_id: "win-files",
            slug: "files",
            title: "Ankora Dosyalar",
            width: 900,
            height: 600,
            is_bubble: false,
        }),
        "terminal" => Some(StandaloneAppSpec {
            win_id: "win-terminal",
            slug: "terminal",
            title: "Ankora Terminal",
            width: 820,
            height: 520,
            is_bubble: false,
        }),
        "ai" => Some(StandaloneAppSpec {
            win_id: "win-ai",
            slug: "ai",
            title: "Ankora AI Asistan",
            width: 940,
            height: 660,
            is_bubble: false,
        }),
        "ai-bubble" | "bubble" => Some(StandaloneAppSpec {
            win_id: "win-ai",
            slug: "ai-bubble",
            title: "Ankora AI",
            width: 440,
            height: 620,
            is_bubble: true,
        }),
        "browser" => Some(StandaloneAppSpec {
            win_id: "win-browser",
            slug: "browser",
            title: "Ankora Tarayıcı",
            width: 980,
            height: 680,
            is_bubble: false,
        }),
        "calc" => Some(StandaloneAppSpec {
            win_id: "win-calc",
            slug: "calc",
            title: "Hesap Makinesi",
            width: 420,
            height: 580,
            is_bubble: false,
        }),
        "notepad" => Some(StandaloneAppSpec {
            win_id: "win-notepad",
            slug: "notepad",
            title: "Not Defteri",
            width: 760,
            height: 560,
            is_bubble: false,
        }),
        "taskmgr" => Some(StandaloneAppSpec {
            win_id: "win-taskmgr",
            slug: "taskmgr",
            title: "Görev Yöneticisi",
            width: 820,
            height: 580,
            is_bubble: false,
        }),
        "office" => Some(StandaloneAppSpec {
            win_id: "win-office",
            slug: "office",
            title: "Ankora Ofis",
            width: 900,
            height: 640,
            is_bubble: false,
        }),
        "screenshot" => Some(StandaloneAppSpec {
            win_id: "win-screenshot",
            slug: "screenshot",
            title: "Ekran Görüntüsü Aracı",
            width: 640,
            height: 480,
            is_bubble: false,
        }),
        _ => None,
    }
}

pub(crate) fn init_standalone_app_from_args() -> Option<&'static str> {
    let val = STANDALONE_APP_ID.get_or_init(|| {
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            let candidate = if let Some(app_name) = arg.strip_prefix("--app=") {
                Some(app_name.to_string())
            } else if arg == "--app" {
                args.next()
            } else {
                None
            };
            if let Some(app_name) = candidate {
                if let Some(spec) = standalone_app_spec(&app_name) {
                    let _ = STANDALONE_IS_BUBBLE.set(spec.is_bubble);
                    return Some(spec.win_id.to_string());
                }
            }
        }
        let _ = STANDALONE_IS_BUBBLE.set(false);
        None
    });
    val.as_deref()
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DesktopEnvInfo {
    pub id: String,
    pub label: String,
    pub raw: String,
    pub is_standalone: bool,
    pub has_calamares: bool,
    pub is_live: bool,
}

#[tauri::command]
pub fn get_desktop_environment() -> DesktopEnvInfo {
    let raw_xdg = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let raw_sess = std::env::var("DESKTOP_SESSION").unwrap_or_default();
    let combined = format!("{} {}", raw_xdg, raw_sess).to_lowercase();
    let is_standalone = STANDALONE_APP_ID.get().and_then(|v| v.as_ref()).is_some();

    let (id, label) = if combined.contains("kde") || combined.contains("plasma") {
        ("kde", "KDE Plasma")
    } else if combined.contains("xfce") {
        ("xfce", "Xfce")
    } else if combined.contains("ayaz") || !is_standalone {
        ("ayaz", "Ayaz DE")
    } else if !raw_xdg.trim().is_empty() {
        ("other", "Linux Masaüstü")
    } else {
        ("ayaz", "Ayaz DE")
    };

    let has_calamares =
        Path::new("/usr/bin/calamares").is_file() || Path::new("/usr/sbin/calamares").is_file();
    let is_live = is_live_session_inner();

    DesktopEnvInfo {
        id: id.to_string(),
        label: label.to_string(),
        raw: if !raw_xdg.trim().is_empty() {
            raw_xdg
        } else {
            raw_sess
        },
        is_standalone,
        has_calamares,
        is_live,
    }
}

pub(crate) fn is_standalone_app() -> bool {
    STANDALONE_APP_ID.get().and_then(|v| v.as_ref()).is_some()
}

#[tauri::command]
pub fn get_standalone_app() -> Option<String> {
    STANDALONE_APP_ID.get().and_then(|v| v.clone())
}

#[tauri::command]
pub fn is_standalone_bubble() -> bool {
    STANDALONE_IS_BUBBLE.get().copied().unwrap_or(false)
}

#[tauri::command]
pub fn launch_standalone_app(app: String) -> Result<bool, String> {
    let spec = standalone_app_spec(&app)
        .ok_or_else(|| format!("Desteklenmeyen Ayaz uygulama kimliği: {}", app))?;
    #[cfg(target_os = "linux")]
    {
        let bin = std::env::current_exe()
            .ok()
            .filter(|p| p.is_file())
            .unwrap_or_else(|| PathBuf::from("/usr/bin/ayaz-de"));
        let mut cmd = Command::new(&bin);
        cmd.arg(format!("--app={}", spec.slug))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Ok(dsp) = std::env::var("DISPLAY") {
            cmd.env("DISPLAY", dsp);
        }
        spawn_reaped(&mut cmd).map_err(|e| format!("Uygulama başlatılamadı: {}", e))?;
    }
    #[cfg(not(target_os = "linux"))]
    let _ = spec;
    Ok(true)
}

#[tauri::command]
pub fn exit_standalone_app(app: tauri::AppHandle) {
    if STANDALONE_APP_ID.get().and_then(|v| v.as_ref()).is_some() {
        app.exit(0);
    }
}

#[tauri::command]
pub async fn set_desktop_layer(above: bool) -> Result<bool, String> {
    if STANDALONE_APP_ID.get().and_then(|v| v.as_ref()).is_some() {
        return Ok(true);
    }
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            if above || is_session_locked_internal() {
                raise_ayaz_window();
            } else {
                lower_ayaz_window();
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = above;
        Ok(true)
    })
    .await
    .map_err(|e| format!("Masaüstü katmanı ayarlanamadı: {}", e))?
}

#[tauri::command]
pub async fn focus_ayaz_window(app: tauri::AppHandle, raise: Option<bool>) -> Result<bool, String> {
    use tauri::Manager;
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_focus();
    }
    if STANDALONE_APP_ID.get().and_then(|v| v.as_ref()).is_some() {
        return Ok(true);
    }
    let should_raise = raise.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            if should_raise || is_session_locked_internal() {
                raise_ayaz_window();
            } else if let Some(win_id) = find_ayaz_window_id() {
                activate_ayaz_x11(&win_id);
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = should_raise;
        Ok(true)
    })
    .await
    .map_err(|e| format!("Ayaz penceresi odaklanamadı: {}", e))?
}

#[tauri::command]
pub async fn set_openbox_margins(top: u32, bottom: u32) -> Result<bool, String> {
    // Bağımsız uygulama penceresinde (Xfce / KDE içinde ayaz-de --app=...)
    // Openbox kenar boşlukları ve wmctrl pencere kaydırma kesinlikle çalıştırılmaz!
    if is_standalone_app() {
        return Ok(true);
    }
    tauri::async_runtime::spawn_blocking(move || {
        let clamped_top = top.min(120);
        let clamped_bottom = bottom.min(140);
        #[cfg(target_os = "linux")]
        {
            if !is_openbox_active_wm() {
                return Ok(true);
            }
            if let Ok(home) = std::env::var("HOME") {
                let ob_dir = PathBuf::from(&home).join(".config").join("openbox");
                let rc_path = ob_dir.join("rc.xml");
                if !rc_path.is_file() && Path::new("/etc/xdg/openbox/rc.xml").is_file() {
                    let _ = fs::create_dir_all(&ob_dir);
                    let _ = fs::copy("/etc/xdg/openbox/rc.xml", &rc_path);
                }
                if let Ok(mut content) = fs::read_to_string(&rc_path) {
                    if let Some(m_start) = content.find("<margins>") {
                        if let Some(m_end_rel) = content[m_start..].find("</margins>") {
                            let m_end = m_start + m_end_rel + "</margins>".len();
                            let block = format!(
                                "<margins>\n    <top>{}</top>\n    <bottom>{}</bottom>\n    <left>0</left>\n    <right>0</right>\n  </margins>",
                                clamped_top, clamped_bottom
                            );
                            if &content[m_start..m_end] != block {
                                content.replace_range(m_start..m_end, &block);
                                let _ = fs::write(&rc_path, content);
                                let _ = Command::new("openbox").arg("--reconfigure").output();
                                if let Some(win_id) = find_ayaz_window_id() {
                                    snap_ayaz_origin_immediately(&win_id);
                                }
                            }
                        }
                    }
                }
            }
            if clamped_top > 0 {
                let ayaz_wid = find_ayaz_window_id().map(|s| s.to_lowercase());
                if let Ok(out) = Command::new("wmctrl").args(["-lGx"]).output() {
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    for line in stdout.lines() {
                        let cols: Vec<&str> = line.split_whitespace().collect();
                        if cols.len() >= 9 {
                            let wid = cols[0];
                            let wm_class = cols[6].to_lowercase();
                            let title = cols[8..].join(" ").to_lowercase();
                            if ayaz_wid
                                .as_ref()
                                .is_some_and(|aw| wid.eq_ignore_ascii_case(aw))
                                || is_ayaz_wmctrl_entry(&wm_class, &title)
                            {
                                continue;
                            }
                            if let Ok(y) = cols[3].parse::<i32>() {
                                if y < clamped_top as i32 && is_valid_x11_window_id(wid) {
                                    let geom = format!("0,-1,{},-1,-1", clamped_top);
                                    let _ = Command::new("wmctrl")
                                        .args(["-i", "-r", wid, "-e", &geom])
                                        .output();
                                }
                            }
                        }
                    }
                }
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = (clamped_top, clamped_bottom);
        Ok(true)
    })
    .await
    .map_err(|e| format!("Openbox kenar boşluğu ayarlanamadı: {}", e))?
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DisplayModeEntry {
    pub mode: String,
    pub rates: Vec<String>,
    pub current: bool,
    pub preferred: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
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

#[tauri::command]
pub fn get_display_modes() -> Result<DisplayModesInfo, String> {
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

        let mut output_name: Option<String> = None;
        let mut current_mode: Option<String> = None;
        let mut current_rate: Option<String> = None;
        let mut preferred_mode: Option<String> = None;
        let mut modes = Vec::new();

        for line in out.lines() {
            if output_name.is_none() {
                if line.contains(" connected") {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if let Some(name) = parts.first() {
                        output_name = Some(name.to_string());
                    }
                    for part in &parts {
                        if part.contains('x') && part.contains('+') {
                            if let Some(res) = part.split('+').next() {
                                current_mode = Some(res.to_string());
                            }
                        }
                    }
                }
                continue;
            }

            if line.starts_with("   ") || line.starts_with('\t') {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if let Some(m_name) = parts.first() {
                    if m_name.contains('x') {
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
                                    current_rate = Some(clean_rate);
                                }
                            }
                        }
                        let is_current = current_mode.as_deref() == Some(*m_name);
                        if is_preferred && preferred_mode.is_none() {
                            preferred_mode = Some(m_name.to_string());
                        }
                        modes.push(DisplayModeEntry {
                            mode: m_name.to_string(),
                            rates,
                            current: is_current,
                            preferred: is_preferred,
                        });
                    }
                }
            } else if !line.is_empty() && !line.starts_with(' ') {
                break;
            }
        }

        Ok(DisplayModesInfo {
            output: output_name,
            current_mode,
            current_rate,
            preferred_mode,
            modes,
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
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
        let out_name = if !output.trim().is_empty() {
            output.trim().to_string()
        } else {
            let mut detected = String::new();
            if let Ok(o) = Command::new("xrandr").arg("--query").output() {
                let s = String::from_utf8_lossy(&o.stdout);
                for l in s.lines() {
                    if l.contains(" connected") {
                        if let Some(n) = l.split_whitespace().next() {
                            detected = n.to_string();
                            break;
                        }
                    }
                }
            }
            detected
        };

        if mode == "preferred" || mode == "auto" {
            let _ = Command::new("xrandr")
                .args(["--output", &out_name, "--auto"])
                .output();
        } else if !rate.trim().is_empty() {
            let _ = Command::new("xrandr")
                .args([
                    "--output",
                    &out_name,
                    "--mode",
                    mode.trim(),
                    "--rate",
                    rate.trim(),
                ])
                .output();
        } else {
            let _ = Command::new("xrandr")
                .args(["--output", &out_name, "--mode", mode.trim()])
                .output();
        }

        {
            let h = app.clone();
            std::thread::spawn(move || pin_ayaz_window_with_app(&h));
        }

        Ok(DisplayApplyResponse {
            success: true,
            revert_after: 15,
            message: format!("Ekran çözünürlüğü ayarlandı: {}", mode),
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (&app, &rate, &output);
        Ok(DisplayApplyResponse {
            success: true,
            revert_after: 0,
            message: "Simülasyon modu".into(),
        })
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MonitorOutputInfo {
    pub name: String,
    pub connected: bool,
    pub is_primary: bool,
    pub current_mode: Option<String>,
    pub current_rate: Option<String>,
    pub position: Option<String>,
    pub modes: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MultiDisplayStatus {
    pub primary_output: Option<String>,
    pub monitors: Vec<MonitorOutputInfo>,
    pub connected_count: usize,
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

        let mut monitors = Vec::new();
        let mut current_mon: Option<MonitorOutputInfo> = None;
        let mut primary_name: Option<String> = None;

        for line in out.lines() {
            if line.contains(" connected") || line.contains(" disconnected") {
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
                if is_primary {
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
                            if !mon.modes.contains(&m_name.to_string()) {
                                mon.modes.push(m_name.to_string());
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

        Ok(MultiDisplayStatus {
            primary_output: primary_name,
            monitors,
            connected_count,
        })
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

pub(crate) fn is_valid_xrandr_output_name(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 64
        && !trimmed.starts_with('-')
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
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
            // "extend-right" ve "auto": tüm bağlı ekranları birincilin sağından zincirle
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
            .or_else(|| status.primary_output.filter(|s| is_valid_xrandr_output_name(s)))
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

        // Düzeni kalıcı yap (~/.config/ankora/monitors.conf)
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

        // Yeni etkinleşen monitörlerin siyah kalmaması için kayıtlı duvar kağıdını yenile
        if let Ok(wp_raw) = fs::read_to_string(ankora_dir.join("wallpaper")) {
            let wp = wp_raw.trim();
            if !wp.is_empty() && Path::new(wp).is_file() {
                let _ = Command::new("feh").args(["--bg-fill", wp]).output();
                let _ = Command::new("xwallpaper").args(["--zoom", wp]).output();
            }
        }

        let msg = if others.is_empty() {
            format!("Tek ekran etkinleştirildi: {}", pri)
        } else {
            let others_joined = others.join(", ");
            match clean_layout.as_str() {
                "extend-right" => format!("Ekran sağa genişletildi: {} -> {}", pri, others_joined),
                "extend-left" => format!("Ekran sola genişletildi: {} <- {}", others_joined, pri),
                "extend-above" => format!("Ekran yukarı genişletildi: {} ^ {}", pri, others_joined),
                "extend-below" => format!("Ekran aşağı genişletildi: {} v {}", pri, others_joined),
                "mirror" => format!("Ekranlar klonlandı (Ayna modu): {} == {}", pri, others_joined),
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
                pin_ayaz_window_with_app(&h);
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
        Ok("Simüle edildi".to_string())
    }
}

#[tauri::command]
pub fn confirm_display_mode() -> Result<bool, String> {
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
        let out_name = output.unwrap_or_default();
        if !out_name.is_empty() {
            if let Some(m) = mode {
                if let Some(r) = rate {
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
        }
        {
            let h = app.clone();
            std::thread::spawn(move || pin_ayaz_window_with_app(&h));
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (&app, &output, &mode, &rate);
    }
    Ok(true)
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
            let _ = Command::new("xrdb").args(["-merge"]).arg(&xres_path).output();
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
        Ok(format!("Simüle edildi (%{} / {} DPI)", pct.round() as u32, dpi))
    }
}

#[tauri::command]
pub fn get_compositor_status() -> Result<serde_json::Value, String> {
    #[cfg(target_os = "linux")]
    {
        let installed = Command::new("which")
            .arg("picom")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        let running = Command::new("pgrep")
            .args(["-x", "picom"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
        let cfg_path = home.join(".config/ankora/compositor.conf");
        let enabled_pref = fs::read_to_string(&cfg_path)
            .ok()
            .and_then(|c| {
                c.lines()
                    .find_map(|l| l.strip_prefix("ENABLED=").map(|v| v.trim() != "0"))
            })
            .unwrap_or(true);
        Ok(serde_json::json!({
            "installed": installed,
            "running": running,
            "enabled_preference": enabled_pref,
            "vsync_profile": "/usr/share/ayaz/picom.conf"
        }))
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(serde_json::json!({
            "installed": false,
            "running": false,
            "enabled_preference": true,
            "vsync_profile": "/usr/share/ayaz/picom.conf"
        }))
    }
}

#[tauri::command]
pub fn set_compositor_enabled(enabled: bool) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
        let cfg_dir = home.join(".config/ankora");
        let _ = fs::create_dir_all(&cfg_dir);
        let _ = fs::write(
            cfg_dir.join("compositor.conf"),
            format!("ENABLED={}\n", if enabled { 1 } else { 0 }),
        );
        if enabled {
            let picom_cfg = Path::new("/usr/share/ayaz/picom.conf");
            let running = Command::new("pgrep")
                .args(["-x", "picom"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !running && picom_cfg.is_file() {
                let mut cmd = Command::new("picom");
                cmd.args(["--config", "/usr/share/ayaz/picom.conf", "-b"])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                let _ = spawn_reaped(&mut cmd);
            }
            Ok("Yırtılmasız hafif VSync kompozitör etkinleştirildi.".to_string())
        } else {
            let _ = Command::new("pkill").args(["-x", "picom"]).output();
            Ok("Kompozitör kapatıldı (en düşük RAM modu).".to_string())
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(if enabled {
            "Simüle edildi: kompozitör açıldı.".to_string()
        } else {
            "Simüle edildi: kompozitör kapatıldı.".to_string()
        })
    }
}

pub(crate) fn replace_openbox_theme_name(content: &str, theme_name: &str) -> Option<String> {
    let t_start = content.find("<theme>")?;
    let t_end_rel = content[t_start..].find("</theme>")?;
    let theme_slice = &content[t_start..t_start + t_end_rel];
    let n_start_rel = theme_slice.find("<name>")?;
    let n_val_start = t_start + n_start_rel + "<name>".len();
    let n_end_rel = content[n_val_start..t_start + t_end_rel].find("</name>")?;
    let n_val_end = n_val_start + n_end_rel;
    if &content[n_val_start..n_val_end] == theme_name {
        return None;
    }
    let mut updated = String::with_capacity(content.len() + theme_name.len());
    updated.push_str(&content[..n_val_start]);
    updated.push_str(theme_name);
    updated.push_str(&content[n_val_end..]);
    Some(updated)
}

#[tauri::command]
pub fn sync_desktop_theme(isDark: bool, _accent: String) -> Result<bool, String> {
    // Xfce veya KDE içinde açılan tekil Ankora uygulamaları konak masaüstünün
    // GTK/xsettingsd/Openbox temasını ezmemelidir.
    if is_standalone_app() {
        return Ok(true);
    }
    #[cfg(target_os = "linux")]
    {
        if !is_openbox_active_wm() {
            return Ok(true);
        }
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/ankora"));
        let theme_name = if isDark {
            if Path::new("/usr/share/themes/Arc-Dark").is_dir() {
                "Arc-Dark"
            } else {
                "Adwaita-dark"
            }
        } else if Path::new("/usr/share/themes/Arc").is_dir() {
            "Arc"
        } else {
            "Adwaita"
        };
        let icon_name = if isDark {
            if Path::new("/usr/share/icons/FairyWren_Dark").is_dir() {
                "FairyWren_Dark"
            } else if Path::new("/usr/share/icons/FairyWren_Ayaz").is_dir() {
                "FairyWren_Ayaz"
            } else {
                "Papirus-Dark"
            }
        } else if Path::new("/usr/share/icons/FairyWren_Light").is_dir() {
            "FairyWren_Light"
        } else if Path::new("/usr/share/icons/FairyWren_Ayaz").is_dir() {
            "FairyWren_Ayaz"
        } else {
            "Papirus"
        };
        let prefer_dark = if isDark { "1" } else { "0" };
        let color_scheme = if isDark { "prefer-dark" } else { "default" };

        // 1. GTK-3.0
        let gtk3_dir = home.join(".config/gtk-3.0");
        let _ = fs::create_dir_all(&gtk3_dir);
        let gtk3_ini = format!(
            "[Settings]\ngtk-theme-name = {}\ngtk-icon-theme-name = {}\ngtk-application-prefer-dark-theme = {}\ngtk-font-name = Inter 10\ngtk-cursor-theme-name = Adwaita\ngtk-cursor-theme-size = 24\ngtk-decoration-layout = :minimize,maximize,close\ngtk-xft-antialias = 1\ngtk-xft-hinting = 1\ngtk-xft-hintstyle = hintfull\ngtk-xft-rgba = rgb\n",
            theme_name, icon_name, prefer_dark
        );
        let _ = fs::write(gtk3_dir.join("settings.ini"), gtk3_ini);

        // 2. GTK-4.0
        let gtk4_dir = home.join(".config/gtk-4.0");
        let _ = fs::create_dir_all(&gtk4_dir);
        let gtk4_ini = format!(
            "[Settings]\ngtk-theme-name = {}\ngtk-icon-theme-name = {}\ngtk-application-prefer-dark-theme = {}\ngtk-font-name = Inter 10\ngtk-cursor-theme-name = Adwaita\ngtk-cursor-theme-size = 24\n",
            theme_name, icon_name, prefer_dark
        );
        let _ = fs::write(gtk4_dir.join("settings.ini"), gtk4_ini);

        // 3. GTK-2.0
        let gtk2_content = format!(
            "gtk-theme-name=\"{}\"\ngtk-icon-theme-name=\"{}\"\ngtk-font-name=\"Inter 10\"\ngtk-cursor-theme-name=\"Adwaita\"\ngtk-cursor-theme-size=24\n",
            theme_name, icon_name
        );
        let _ = fs::write(home.join(".gtkrc-2.0"), gtk2_content);

        // 4. xsettingsd
        let xsettings_dir = home.join(".config/xsettingsd");
        let _ = fs::create_dir_all(&xsettings_dir);
        let xsettings_conf = format!(
            "Net/ThemeName \"{}\"\nNet/IconThemeName \"{}\"\nGtk/FontName \"Inter 10\"\nGtk/ApplicationPreferDarkTheme {}\nGtk/CursorThemeName \"Adwaita\"\nGtk/CursorThemeSize 24\nGtk/DecorationLayout \":minimize,maximize,close\"\nXft/Antialias 1\nXft/Hinting 1\nXft/HintStyle \"hintfull\"\nXft/RGBA \"rgb\"\n",
            theme_name, icon_name, prefer_dark
        );
        let _ = fs::write(xsettings_dir.join("xsettingsd.conf"), xsettings_conf);
        let _ = Command::new("pkill").args(["-HUP", "xsettingsd"]).output();

        // 5. Openbox pencere dekorasyonu (Ankora-Dark / Ankora-Light)
        let ob_theme = if isDark {
            "Ankora-Dark"
        } else {
            "Ankora-Light"
        };
        let ob_theme_path = Path::new("/usr/share/themes")
            .join(ob_theme)
            .join("openbox-3/themerc");
        if ob_theme_path.is_file() {
            let ob_dir = home.join(".config/openbox");
            let rc_path = ob_dir.join("rc.xml");
            if !rc_path.is_file() && Path::new("/etc/xdg/openbox/rc.xml").is_file() {
                let _ = fs::create_dir_all(&ob_dir);
                let _ = fs::copy("/etc/xdg/openbox/rc.xml", &rc_path);
            }
            if let Ok(content) = fs::read_to_string(&rc_path) {
                if let Some(updated) = replace_openbox_theme_name(&content, ob_theme) {
                    if fs::write(&rc_path, updated).is_ok() {
                        let _ = Command::new("openbox").arg("--reconfigure").output();
                        if let Some(win_id) = find_ayaz_window_id() {
                            snap_ayaz_origin_immediately(&win_id);
                        }
                    }
                }
            }
        }

        // 5b. Qt5/Qt6 harici uygulama görsel uyumu (qt5ct / qt6ct)
        let qt_scheme = if isDark { "darker" } else { "simple" };
        let qt_conf = format!(
            "[Appearance]\ncolor_scheme_path=/usr/share/qt5ct/colors/{}.conf\ncustom_palette=false\nicon_theme={}\nstandard_dialogs=gtk3\nstyle=gtk2\n\n[Fonts]\nfixed=\"DejaVu Sans Mono,10,-1,5,50,0,0,0,0,0\"\ngeneral=\"Inter,10,-1,5,50,0,0,0,0,0\"\n",
            qt_scheme, icon_name
        );
        for qt_dir_name in [".config/qt5ct", ".config/qt6ct"] {
            let qt_dir = home.join(qt_dir_name);
            let _ = fs::create_dir_all(&qt_dir);
            let conf_name = if qt_dir_name.ends_with("qt6ct") {
                "qt6ct.conf"
            } else {
                "qt5ct.conf"
            };
            let _ = fs::write(qt_dir.join(conf_name), &qt_conf);
        }

        // 6. gsettings
        let _ = Command::new("gsettings")
            .args([
                "set",
                "org.gnome.desktop.interface",
                "color-scheme",
                color_scheme,
            ])
            .output();
        let _ = Command::new("gsettings")
            .args([
                "set",
                "org.gnome.desktop.interface",
                "gtk-theme",
                theme_name,
            ])
            .output();
        let _ = Command::new("gsettings")
            .args([
                "set",
                "org.gnome.desktop.interface",
                "icon-theme",
                icon_name,
            ])
            .output();
        let _ = Command::new("gsettings")
            .args([
                "set",
                "org.gnome.desktop.interface",
                "font-name",
                "Inter 10",
            ])
            .output();
    }
    Ok(true)
}

#[tauri::command]
pub fn set_native_workspace(index: u32) -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    {
        let idx_str = index.to_string();
        let _ = Command::new("wmctrl")
            .args(["-s", &idx_str])
            .output()
            .or_else(|_| {
                Command::new("xdotool")
                    .args(["set_desktop", &idx_str])
                    .output()
            });
    }
    Ok(true)
}

#[tauri::command]
pub fn set_desktop_wallpaper(file_path: String) -> Result<String, String> {
    // Yalnızca dosya adı gelirse (ör. tema paketinden 'wallpaper-nordic.svg'),
    // bilinen kurulum dizinlerinde çöz; böylece Ayaz arayüzüne gömülü duvar
    // kağıtları sistem duvar kağıdına da uygulanabilir.
    let mut resolved = PathBuf::from(&file_path);
    if !resolved.exists() {
        let name = Path::new(&file_path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if !name.is_empty() {
            let mut candidates: Vec<PathBuf> = vec![
                PathBuf::from("/usr/share/ayaz").join(&name),
                PathBuf::from("/usr/local/share/ayaz").join(&name),
            ];
            if let Ok(cwd) = std::env::current_dir() {
                candidates.push(cwd.join(&name));
                if let Some(parent) = cwd.parent() {
                    candidates.push(parent.join("src").join(&name));
                }
            }
            if let Some(home) = dirs::home_dir() {
                candidates.push(home.join("src").join(&name));
            }
            if let Some(found) = candidates.into_iter().find(|c| c.exists()) {
                resolved = found;
            }
        }
    }
    if !resolved.exists() {
        return Err("Duvar kağıdı görseli bulunamadı".into());
    }
    let resolved_str = resolved.to_string_lossy().to_string();

    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("feh")
            .args(["--bg-fill", &resolved_str])
            .output();
        let _ = Command::new("xwallpaper")
            .args(["--zoom", &resolved_str])
            .output();

        if let Ok(home) = std::env::var("HOME") {
            let conf_dir = Path::new(&home).join(".config/ankora");
            let _ = fs::create_dir_all(&conf_dir);
            let _ = fs::write(conf_dir.join("wallpaper"), &resolved_str);
        }
    }
    Ok("Duvar kağıdı uygulandı".into())
}

/// Windows 11 / modern Snap Layouts için hedef pencere koordinatını hesaplar.
pub(crate) fn compute_snap_rect(
    workarea: (i32, i32, u32, u32),
    layout: &str,
) -> Option<(i32, i32, u32, u32)> {
    let (wx, wy, ww, wh) = workarea;
    if ww < 320 || wh < 240 {
        return None;
    }
    let half_w = ww / 2;
    let half_h = wh / 2;
    let third_w = ww / 3;
    match layout.trim().to_ascii_lowercase().as_str() {
        "left" => Some((wx, wy, half_w, wh)),
        "right" => Some((wx + half_w as i32, wy, ww - half_w, wh)),
        "top-left" => Some((wx, wy, half_w, half_h)),
        "top-right" => Some((wx + half_w as i32, wy, ww - half_w, half_h)),
        "bottom-left" => Some((wx, wy + half_h as i32, half_w, wh - half_h)),
        "bottom-right" => Some((wx + half_w as i32, wy + half_h as i32, ww - half_w, wh - half_h)),
        "left-third" => Some((wx, wy, third_w, wh)),
        "center-third" => Some((wx + third_w as i32, wy, third_w, wh)),
        "right-third" => Some((wx + (third_w * 2) as i32, wy, ww - third_w * 2, wh)),
        "left-two-thirds" => Some((wx, wy, third_w * 2, wh)),
        "right-two-thirds" => Some((wx + third_w as i32, wy, ww - third_w, wh)),
        "center" => {
            let cw = ((ww as f64) * 0.72).round() as u32;
            let ch = ((wh as f64) * 0.78).round() as u32;
            let cx = wx + ((ww.saturating_sub(cw)) / 2) as i32;
            let cy = wy + ((wh.saturating_sub(ch)) / 2) as i32;
            Some((cx, cy, cw, ch))
        }
        "maximize" => Some((wx, wy, ww, wh)),
        _ => None,
    }
}

#[tauri::command]
pub async fn snap_native_window(id: Option<String>, layout: String) -> Result<bool, String> {
    let clean_layout = layout.trim().to_ascii_lowercase();
    if compute_snap_rect((0, 0, 1920, 1080), &clean_layout).is_none() {
        return Err(format!("Desteklenmeyen pencere yerleşimi: {}", layout));
    }
    let clean_id = id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(ref wid) = clean_id {
        if !is_valid_x11_window_id(wid) {
            return Err("Geçersiz X11 pencere kimliği.".to_string());
        }
    }

    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let target_id = match clean_id {
                Some(wid) => wid,
                None => {
                    let out = Command::new("xdotool")
                        .arg("getactivewindow")
                        .output()
                        .map_err(|e| format!("Aktif pencere alınamadı: {}", e))?;
                    let dec = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    let num = dec
                        .parse::<u64>()
                        .map_err(|_| "Aktif X11 penceresi bulunamadı.".to_string())?;
                    format!("0x{:08x}", num)
                }
            };
            // Ayaz kabuk penceresi asla dış snap ile taşınmaz
            if let Some(ayaz_id) = find_ayaz_window_id() {
                if u64::from_str_radix(ayaz_id.trim_start_matches("0x"), 16).ok()
                    == u64::from_str_radix(target_id.trim_start_matches("0x"), 16).ok()
                {
                    return Ok(false);
                }
            }
            if clean_layout == "maximize" {
                let _ = Command::new("wmctrl")
                    .args(["-i", "-r", &target_id, "-b", "add,maximized_vert,maximized_horz"])
                    .output();
                return Ok(true);
            }
            let workarea = detect_workarea_rect()
                .or_else(detect_primary_monitor_rect)
                .unwrap_or((0, 0, 1280, 752));
            let Some((x, y, w, h)) = compute_snap_rect(workarea, &clean_layout) else {
                return Err("Pencere geometrisi hesaplanamadı.".to_string());
            };
            let _ = Command::new("wmctrl")
                .args([
                    "-i",
                    "-r",
                    &target_id,
                    "-b",
                    "remove,maximized_vert,maximized_horz,shaded",
                ])
                .output();
            let geom = format!("0,{},{},{},{}", x, y, w, h);
            let _ = Command::new("wmctrl")
                .args(["-i", "-r", &target_id, "-e", &geom])
                .output();
            let _ = Command::new("wmctrl").args(["-i", "-a", &target_id]).output();
            Ok(true)
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = clean_id;
            Ok(true)
        }
    })
    .await
    .map_err(|e| format!("Pencere hizalama hatası: {}", e))?
}
