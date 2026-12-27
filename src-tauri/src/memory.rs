use std::path::Path;
use std::process::Command;

/// Yalnızca AyazDE masaüstü kabuğuna uygulanan bellek ve portal ortam değişkenleri.
/// Kullanıcı uygulamaları, tarayıcılar ve oyunlar tam performansla (varsayılan
/// Mesa shader önbelleği, glibc malloc ve GVFS/Portal) çalışsın diye alt süreçlerden temizlenir.
pub(crate) const SHELL_ONLY_MEM_ENV_VARS: &[&str] = &[
    "MALLOC_ARENA_MAX",
    "MALLOC_TRIM_THRESHOLD_",
    "MALLOC_MMAP_THRESHOLD_",
    "MESA_SHADER_CACHE_MAX_SIZE",
    "JSC_useFTLJIT",
    "JSC_useDFGJIT",
    "JSC_useBBQJIT",
    "JSC_useOMGJIT",
    "JSC_gcMaxHeapSize",
    "JSC_maxPerThreadStackUsage",
    "WEBKIT_NICOSIA_PAINTING_THREADS",
    "GST_REGISTRY_UPDATE",
    "GTK_USE_PORTAL",
    "GIO_USE_VFS",
    "GIO_USE_VOLUME_MONITOR",
    "NO_AT_BRIDGE",
    "GDK_GL",
];

/// Alt süreçler başlatılırken kabuk-özel bellek kısıtlarının kullanıcı uygulamalarına
/// sızmasını önler; `ayaz-de` ikincil pencereleri ve `lxpolkit` için hafif profili korur.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn apply_child_memory_env_policy(cmd: &mut Command) {
    let prog = cmd.get_program().to_string_lossy();
    let base = Path::new(prog.as_ref())
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(prog.as_ref());

    if matches!(base, "ayaz-de" | "ayaz") {
        return;
    }

    if matches!(
        base,
        "lxpolkit" | "polkit-gnome-authentication-agent-1"
    ) {
        cmd.env("GDK_GL", "disable")
            .env("NO_AT_BRIDGE", "1")
            .env("MALLOC_ARENA_MAX", "1")
            .env("MALLOC_TRIM_THRESHOLD_", "65536");
        return;
    }

    for key in SHELL_ONLY_MEM_ENV_VARS {
        cmd.env_remove(key);
    }
}

/// WebKitGTK ağ/içerik süreçleri için toplam RAM'e göre düşük bellek sınırı (MB).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn compute_webkit_memory_limit_mb(total_ram_mb: u64) -> u32 {
    if total_ram_mb <= 2048 {
        140
    } else if total_ram_mb <= 4096 {
        180
    } else if total_ram_mb <= 8192 {
        210
    } else {
        240
    }
}

/// Bağımsız `--app=...` araç pencereleri için daha sıkı bellek sınırı (MB).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn compute_standalone_webkit_memory_limit_mb(total_ram_mb: u64) -> u32 {
    if total_ram_mb <= 2048 {
        112
    } else if total_ram_mb <= 4096 {
        128
    } else {
        160
    }
}

#[cfg(target_os = "linux")]
fn read_total_ram_mb() -> u64 {
    std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|raw| {
            raw.lines()
                .find(|l| l.starts_with("MemTotal:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|v| v.parse::<u64>().ok())
                .map(|kb| kb / 1024)
        })
        .filter(|&mb| mb > 0)
        .unwrap_or(4096)
}

/// WebKitGTK 4.1 ağ süreci için resmi C API bellek baskısı politikasını
/// (WebsiteDataManager oluşturulmadan önce) uygular.
/// `kill_threshold = 0.0` ile masaüstü kabuğunun öldürülmesi kesin olarak engellenir.
#[cfg(target_os = "linux")]
pub(crate) fn configure_webkit_memory_pressure() {
    use std::ffi::{c_double, c_void};

    if std::env::var("ANKORA_SAFE_MODE")
        .map(|v| v == "1")
        .unwrap_or(false)
    {
        return;
    }

    extern "C" {
        fn webkit_memory_pressure_settings_new() -> *mut c_void;
        fn webkit_memory_pressure_settings_set_memory_limit(
            settings: *mut c_void,
            memory_limit: u32,
        );
        fn webkit_memory_pressure_settings_set_conservative_threshold(
            settings: *mut c_void,
            value: c_double,
        );
        fn webkit_memory_pressure_settings_set_strict_threshold(
            settings: *mut c_void,
            value: c_double,
        );
        fn webkit_memory_pressure_settings_set_kill_threshold(
            settings: *mut c_void,
            value: c_double,
        );
        fn webkit_memory_pressure_settings_set_poll_interval(
            settings: *mut c_void,
            value: c_double,
        );
        fn webkit_memory_pressure_settings_free(settings: *mut c_void);
        fn webkit_website_data_manager_set_memory_pressure_settings(settings: *mut c_void);
    }

    let total_ram_mb = read_total_ram_mb();
    let limit_mb = if crate::wm::is_standalone_app() {
        compute_standalone_webkit_memory_limit_mb(total_ram_mb)
    } else {
        compute_webkit_memory_limit_mb(total_ram_mb)
    };
    unsafe {
        let settings = webkit_memory_pressure_settings_new();
        if !settings.is_null() {
            webkit_memory_pressure_settings_set_memory_limit(settings, limit_mb);
            webkit_memory_pressure_settings_set_conservative_threshold(settings, 0.50);
            webkit_memory_pressure_settings_set_strict_threshold(settings, 0.75);
            webkit_memory_pressure_settings_set_kill_threshold(settings, 0.0);
            webkit_memory_pressure_settings_set_poll_interval(settings, 15.0);
            webkit_website_data_manager_set_memory_pressure_settings(settings);
            webkit_memory_pressure_settings_free(settings);
        }
    }
}

/// WebKitGTK 4.1 önbellek modelini resmi C API ile `WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER` (0)
/// olarak uygular. AyazDE tek sayfalık yerel kabuk olduğundan tarayıcı geri/ileri ve
/// uzak kaynak önbellek katmanını devre dışı bırakarak performansı bozmadan RAM azaltır.
#[cfg(target_os = "linux")]
pub(crate) fn apply_webkit_document_viewer_cache_model() {
    use std::ffi::{c_int, c_void};

    const WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER: c_int = 0;

    #[repr(C)]
    struct GList {
        data: *mut c_void,
        next: *mut GList,
        prev: *mut GList,
    }

    extern "C" {
        fn webkit_web_context_get_default() -> *mut c_void;
        fn webkit_web_context_set_cache_model(context: *mut c_void, cache_model: c_int);
        fn webkit_web_view_get_type() -> usize;
        fn webkit_web_view_get_context(web_view: *mut c_void) -> *mut c_void;
        fn gtk_window_list_toplevels() -> *mut GList;
        fn gtk_container_get_type() -> usize;
        fn gtk_container_get_children(container: *mut c_void) -> *mut GList;
        fn g_type_check_instance_is_a(instance: *mut c_void, iface_type: usize) -> c_int;
        fn g_list_free(list: *mut GList);
    }

    unsafe fn walk_widget(
        widget: *mut c_void,
        webview_ty: usize,
        container_ty: usize,
        depth: u8,
    ) {
        if widget.is_null() || depth == 0 {
            return;
        }
        if webview_ty != 0 && g_type_check_instance_is_a(widget, webview_ty) != 0 {
            let ctx = webkit_web_view_get_context(widget);
            if !ctx.is_null() {
                webkit_web_context_set_cache_model(ctx, WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER);
            }
            return;
        }
        if container_ty != 0 && g_type_check_instance_is_a(widget, container_ty) != 0 {
            let children = gtk_container_get_children(widget);
            let mut cur = children;
            while !cur.is_null() {
                walk_widget((*cur).data, webview_ty, container_ty, depth - 1);
                cur = (*cur).next;
            }
            if !children.is_null() {
                g_list_free(children);
            }
        }
    }

    unsafe {
        let default_ctx = webkit_web_context_get_default();
        if !default_ctx.is_null() {
            webkit_web_context_set_cache_model(default_ctx, WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER);
        }
        let webview_ty = webkit_web_view_get_type();
        let container_ty = gtk_container_get_type();
        let toplevels = gtk_window_list_toplevels();
        let mut cur = toplevels;
        while !cur.is_null() {
            walk_widget((*cur).data, webview_ty, container_ty, 16);
            cur = (*cur).next;
        }
        if !toplevels.is_null() {
            g_list_free(toplevels);
        }
    }
}

/// Parçalanmış glibc yığın sayfalarını çekirdeğe iade eder (Linux glibc dışında no-op).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn trim_process_heap() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        malloc_trim(0);
    }
}

/// Açılış tahsisleri (GTK tema, XDG tarama, ilk yerleşim) oturduktan sonra
/// ve düzenli aralıklarla parçalanmış glibc yığın sayfalarını çekirdeğe iade eder.
#[cfg(target_os = "linux")]
pub(crate) fn spawn_post_boot_heap_trimmer() {
    #[cfg(target_env = "gnu")]
    std::thread::spawn(|| {
        for secs in [12u64, 45u64] {
            std::thread::sleep(std::time::Duration::from_secs(secs));
            trim_process_heap();
        }
        loop {
            std::thread::sleep(std::time::Duration::from_secs(300));
            trim_process_heap();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn test_webkit_memory_limit_tiers() {
        assert_eq!(compute_webkit_memory_limit_mb(1024), 140);
        assert_eq!(compute_webkit_memory_limit_mb(2048), 140);
        assert_eq!(compute_webkit_memory_limit_mb(4096), 180);
        assert_eq!(compute_webkit_memory_limit_mb(8192), 210);
        assert_eq!(compute_webkit_memory_limit_mb(16384), 240);

        assert_eq!(compute_standalone_webkit_memory_limit_mb(2048), 112);
        assert_eq!(compute_standalone_webkit_memory_limit_mb(4096), 128);
        assert_eq!(compute_standalone_webkit_memory_limit_mb(8192), 160);
    }

    #[test]
    fn test_child_memory_env_policy_isolation() {
        let mut browser = Command::new("/usr/bin/brave-browser");
        apply_child_memory_env_policy(&mut browser);
        let browser_envs: Vec<(&OsStr, Option<&OsStr>)> = browser.get_envs().collect();
        assert!(browser_envs.contains(&(OsStr::new("MESA_SHADER_CACHE_MAX_SIZE"), None)));
        assert!(browser_envs.contains(&(OsStr::new("GTK_USE_PORTAL"), None)));
        assert!(browser_envs.contains(&(OsStr::new("GIO_USE_VFS"), None)));
        assert!(browser_envs.contains(&(OsStr::new("MALLOC_ARENA_MAX"), None)));
        assert!(browser_envs.contains(&(OsStr::new("JSC_maxPerThreadStackUsage"), None)));
        assert!(browser_envs.contains(&(OsStr::new("WEBKIT_NICOSIA_PAINTING_THREADS"), None)));

        let mut ayaz = Command::new("/usr/bin/ayaz-de");
        apply_child_memory_env_policy(&mut ayaz);
        assert_eq!(ayaz.get_envs().count(), 0);

        let mut polkit = Command::new("/usr/bin/lxpolkit");
        apply_child_memory_env_policy(&mut polkit);
        let polkit_envs: Vec<(&OsStr, Option<&OsStr>)> = polkit.get_envs().collect();
        assert!(polkit_envs.contains(&(OsStr::new("GDK_GL"), Some(OsStr::new("disable")))));
        assert!(polkit_envs.contains(&(OsStr::new("MALLOC_ARENA_MAX"), Some(OsStr::new("1")))));
    }
}
