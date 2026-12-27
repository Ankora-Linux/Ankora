#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;
mod common;
mod display;
mod files;
mod hardware;
mod installer;
mod memory;
mod power;
mod security;
mod shell_surfaces;
mod spark_compat;
mod storage;
mod store;
mod system;
mod terminal;
mod updater;
mod webapps;
mod wm;

#[cfg(test)]
mod tests;

use std::process::{Command, Stdio};

#[cfg(target_os = "linux")]
use crate::common::spawn_reaped;
use crate::system::configure_render_environment;
#[cfg(target_os = "linux")]
use crate::system::take_screenshot_core;
use crate::wm::init_standalone_app_from_args;
#[cfg(target_os = "linux")]
use crate::wm::{
    detect_primary_monitor_rect, detect_workarea_rect, is_openbox_active_wm, is_standalone_bubble,
    spawn_ayaz_geometry_guardian, standalone_app_spec, x11_lock,
};

fn main() {
    #[cfg(target_os = "linux")]
    x11_lock::init_x11_safety();
    let standalone_win = init_standalone_app_from_args();
    configure_render_environment();
    #[cfg(target_os = "linux")]
    memory::configure_webkit_memory_pressure();
    let safe_mode = std::env::var("ANKORA_SAFE_MODE")
        .map(|v| v == "1")
        .unwrap_or(false);
    let bwrap_supported = Command::new("bwrap")
        .args(["--ro-bind", "/", "/", "/bin/true"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !safe_mode && bwrap_supported {
        std::env::remove_var("WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS");
    } else {
        std::env::set_var("WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS", "1");
    }
    let sys_path = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";
    match std::env::var("PATH") {
        Ok(cur) if cur.contains("/usr/sbin") => {}
        Ok(cur) => std::env::set_var("PATH", format!("{}:{}", sys_path, cur)),
        Err(_) => std::env::set_var("PATH", sys_path),
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            system::get_render_mode,
            wm::drag_window,
            store::scan_xdg_applications,
            store::add_app_to_desktop,
            store::get_application_details,
            store::get_store_package_info,
            store::search_apt_packages,
            store::get_taskbar_pins,
            store::save_taskbar_pins,
            store::toggle_taskbar_pin,
            store::install_deb_package,
            store::install_vendor_package,
            store::inspect_package_file,
            store::install_local_deb_package,
            store::install_appimage,
            store::install_ollama,
            store::install_meb_certificate,
            store::remove_meb_certificate,
            files::get_xdg_user_dirs,
            store::get_app_icon,
            store::remove_deb_package,
            terminal::run_terminal_command,
            files::read_document_file,
            files::read_theme_file,
            files::list_available_documents,
            ai::query_local_ai,
            ai::fetch_ai_models,
            ai::get_ai_hardware_profile,
            ai::pull_ollama_model,
            ai::execute_agent_confirmed_action,
            ai::get_ai_providers_status,
            spark_compat::run_system_doctor,
            ai::ai_explain_doctor,
            ai::ai_summarize_content,
            ai::ai_find_setting,
            hardware::scan_hardware_drivers,
            hardware::check_hardware_drivers,
            hardware::install_recommended_driver,
            hardware::get_gpu_prime_mode,
            hardware::set_gpu_prime_mode,
            security::save_ai_credential,
            security::has_ai_credential,
            security::delete_ai_credential,
            security::is_lock_configured,
            security::is_session_locked,
            security::engage_session_lock,
            security::set_lock_credentials,
            security::verify_lock_credentials,
            security::lock_with_lightdm,
            security::lock_x11_session,
            security::unlock_x11_session,
            installer::get_storage_devices,
            installer::execute_system_installation,
            system::get_system_telemetry,
            system::set_brightness,
            power::get_brightness,
            power::set_hardware_brightness,
            power::set_power_profile,
            power::get_power_status,
            power::set_battery_charge_limit,
            power::set_charge_limit,
            power::set_night_light,
            power::get_touch_status,
            power::reset_touch_calibration,
            system::get_volume,
            system::set_volume,
            system::optimize_system_memory,
            terminal::launch_application,
            spark_compat::launch_app,
            files::execute_desktop_program,
            system::check_first_run,
            system::set_first_run_completed,
            system::set_system_keyboard,
            system::set_keyboard_layout,
            system::get_region_settings,
            system::set_timezone,
            system::sync_time_ntp,
            system::sync_clock_ntp,
            system::get_system_language,
            system::set_system_language,
            updater::check_de_update,
            updater::download_and_apply_de_update,
            updater::restart_desktop_process,
            updater::check_package_updates,
            updater::install_package_updates,
            updater::check_all_updates,
            updater::apply_full_system_upgrade,
            updater::get_update_history,
            files::list_directory,
            files::copy_path_c,
            files::create_symlink,
            files::file_stat,
            files::path_fs_usage,
            files::set_file_permissions,
            files::set_file_executable,
            files::print_file,
            files::email_file,
            files::set_as_default_app,
            files::create_folder,
            files::write_text_file,
            files::open_path,
            files::open_url,
            files::delete_file,
            system::system_poweroff,
            system::system_reboot,
            system::system_suspend,
            system::system_logout,
            system::take_screenshot,
            system::open_pictures_folder,
            system::get_radio_state,
            system::set_radio_state,
            system::scan_wifi_networks,
            system::wifi_connect,
            system::get_network_info,
            system::get_processes,
            system::kill_process,
            wm::get_native_windows,
            wm::activate_native_window,
            wm::close_native_window,
            wm::minimize_native_window,
            wm::minimize_all_windows,
            wm::set_desktop_layer,
            wm::focus_ayaz_window,
            wm::set_openbox_margins,
            display::get_display_modes,
            display::set_display_mode,
            storage::get_removable_drives,
            storage::mount_drive,
            storage::unmount_drive,
            system::get_clipboard_text,
            system::set_clipboard_text,
            store::list_installed_deb_packages,
            files::get_storage_stats,
            terminal::system_browser_available,
            system::get_cpu_governor,
            system::set_cpu_governor,
            display::set_dpms_timeout,
            display::confirm_display_mode,
            display::revert_display_mode,
            display::set_display_scale,
            store::install_flatpak_app,
            store::remove_flatpak_app,
            store::list_installed_flatpaks,
            files::move_to_trash,
            files::list_trash,
            files::restore_trash_item,
            files::empty_trash,
            files::extract_archive,
            files::create_archive,
            files::move_path,
            wm::sync_desktop_theme,
            wm::set_native_workspace,
            system::get_audio_devices,
            system::set_default_audio_device,
            system::get_bluetooth_status,
            system::toggle_bluetooth,
            system::scan_bluetooth,
            system::connect_bluetooth_device,
            system::disconnect_bluetooth_device,
            files::spotlight_search_files,
            files::quick_look_file,
            spark_compat::read_text_file,
            files::command_center_search,
            system::get_system_notifications,
            system::send_desktop_notification,
            system::clear_system_notifications,
            system::get_mpris_status,
            system::send_mpris_command,
            system::get_tray_items,
            system::activate_tray_item,
            system::context_menu_tray_item,
            files::get_open_with_apps,
            wm::set_desktop_wallpaper,
            installer::get_usb_flash_targets,
            installer::flash_iso_to_usb,
            installer::get_flash_progress,
            installer::format_usb_drive,
            system::report_console,
            installer::create_system_snapshot,
            installer::list_system_snapshots,
            installer::restore_system_snapshot,
            installer::delete_system_snapshot,
            terminal::launch_interactive_terminal,
            display::get_all_monitors,
            display::set_multi_monitor_layout,
            system::mark_notifications_read,
            system::list_system_users,
            system::system_user_info,
            system::system_user_add,
            system::system_user_remove,
            store::system_update_apt,
            webapps::webapp_list,
            webapps::webapp_install,
            webapps::webapp_remove,
            webapps::webapp_launch,
            webapps::phone_connect_status,
            webapps::phone_connect_setup,
            webapps::phone_connect_action,
            webapps::phone_connect_qr_info,
            webapps::gaming_hub_status,
            webapps::install_windows_compat_stack,
            webapps::run_windows_executable,
            webapps::list_win_capsules,
            webapps::run_windows_capsule,
            webapps::remove_win_capsule,
            wm::get_standalone_app,
            wm::is_standalone_bubble,
            wm::launch_standalone_app,
            wm::exit_standalone_app,
            wm::get_desktop_environment,
            installer::is_live_session,
            installer::launch_calamares_installer,
            system::get_dev_environment_info,
            system::configure_git_identity,
            system::generate_ssh_ed25519_key,
            system::list_sysv_services,
            system::get_system_version,
            system::suggest_windows_app_alternative,
            system::get_audio_backend_info,
            system::get_dynamic_island_state,
            system::set_dnd_mode,
            system::dropzone_add_item,
            system::dropzone_remove_item,
            system::dropzone_clear,
            hardware::check_firmware_updates,
            wm::get_compositor_status,
            wm::set_compositor_enabled,
            wm::snap_native_window,
            shell_surfaces::get_shell_architecture_status,
            shell_surfaces::set_shell_window_mode,
            shell_surfaces::sync_secondary_surfaces,
            shell_surfaces::open_shell_overlay,
            shell_surfaces::close_shell_overlay,
            shell_surfaces::configure_shelf_surface,
        ])
        .setup(move |app| {
            #[cfg(target_os = "linux")]
            {
                use tauri::Manager;
                use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
                // GDK3 gtk_init() sonrasında ölümcül gdk_x_error işleyicisini güvenli
                // işleyiciyle yeniden değiştir (arka plan X11 çağrıları süreci düşürmesin).
                x11_lock::install_x11_error_handler();
                if let Some(win_id) = standalone_win {
                    let spec_key = if is_standalone_bubble() {
                        "ai-bubble"
                    } else {
                        win_id
                    };
                    if let (Some(win), Some(spec)) = (
                        app.get_webview_window("main"),
                        standalone_app_spec(spec_key),
                    ) {
                        let _ = win.set_title(spec.title);
                        let _ = win.set_decorations(true);
                        let _ = win.set_resizable(true);
                        let _ = win.set_skip_taskbar(false);
                        let min_w = if spec.is_bubble { 360.0 } else { 420.0 };
                        let min_h = if spec.is_bubble { 440.0 } else { 340.0 };
                        let _ = win.set_min_size(Some(tauri::Size::Logical(
                            tauri::LogicalSize::new(min_w, min_h),
                        )));
                        let _ = win.set_max_size(Option::<tauri::Size>::None);
                        let scale = win.scale_factor().unwrap_or(1.0).max(0.5);
                        let (eff_w, eff_h) = if let Some((_, _, wa_w, wa_h)) = detect_workarea_rect()
                        {
                            let max_log_w = ((wa_w as f64 / scale) - 32.0).max(min_w);
                            let max_log_h = ((wa_h as f64 / scale) - 64.0).max(min_h);
                            (
                                (spec.width as f64).min(max_log_w).max(min_w),
                                (spec.height as f64).min(max_log_h).max(min_h),
                            )
                        } else {
                            (spec.width as f64, spec.height as f64)
                        };
                        let _ = win.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
                            eff_w, eff_h,
                        )));
                        if spec.is_bubble {
                            let _ = win.set_always_on_top(true);
                            if let Some((wa_x, wa_y, wa_w, wa_h)) = detect_workarea_rect() {
                                let phys_w = (eff_w * scale).round() as i32;
                                let phys_h = (eff_h * scale).round() as i32;
                                let margin_x = (16.0 * scale).round() as i32;
                                let margin_y = (16.0 * scale).round() as i32;
                                let pos_x = (wa_x + wa_w as i32 - phys_w - margin_x).max(wa_x + margin_x);
                                let pos_y = (wa_y + wa_h as i32 - phys_h - margin_y).max(wa_y + margin_y);
                                let _ = win.set_position(tauri::Position::Physical(
                                    tauri::PhysicalPosition::new(pos_x, pos_y),
                                ));
                            } else {
                                let _ = win.center();
                            }
                        } else if let Some((wa_x, wa_y, wa_w, wa_h)) = detect_workarea_rect() {
                            let phys_w = (eff_w * scale).round() as i32;
                            let phys_h = (eff_h * scale).round() as i32;
                            let pos_x = wa_x + ((wa_w as i32 - phys_w) / 2).max(0);
                            let pos_y = wa_y + ((wa_h as i32 - phys_h) / 2).max(0);
                            let _ = win.set_position(tauri::Position::Physical(
                                tauri::PhysicalPosition::new(pos_x, pos_y),
                            ));
                        } else {
                            let _ = win.center();
                        }
                        let _ = win.show();
                        memory::apply_webkit_document_viewer_cache_model();
                        memory::spawn_post_boot_heap_trimmer();
                    }
                    return Ok(());
                }
                if let Some(win) = app.get_webview_window("main") {
                    // Ana masaüstü penceresi tauri.conf.json içinde visible=false ve
                    // decorations=false ile başlar; monitör boyutuna oturtulduktan sonra
                    // tek seferde gösterilerek giriş sonrası titreme ve boyut sıçraması önlenir.
                    let _ = win.set_decorations(false);
                    let _ = win.set_min_size(Option::<tauri::Size>::None);
                    let _ = win.set_max_size(Option::<tauri::Size>::None);
                    let _ = win.set_resizable(true);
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
                    });
                    if let Some((x, y, w, h)) = rect {
                        let _ = win.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(w, h)));
                        let _ = win.set_position(tauri::Position::Physical(
                            tauri::PhysicalPosition::new(x, y),
                        ));
                    }
                    let _ = win.show();
                    memory::apply_webkit_document_viewer_cache_model();
                    memory::spawn_post_boot_heap_trimmer();
                    spawn_ayaz_geometry_guardian(app.handle().clone());
                    files::spawn_desktop_and_apps_watcher(app.handle().clone());
                    display::spawn_display_hotplug_watcher(app.handle().clone());
                    storage::spawn_usb_drive_watcher(app.handle().clone());
                    // Sağlıklı önyükleme damgası (Btrfs Zaman Makinesi sağlık kaydı)
                    if std::path::Path::new("/usr/local/sbin/ankora-boot-health").exists() {
                        let mut bh = Command::new("/usr/local/sbin/ankora-boot-health");
                        bh.arg("mark-good")
                            .stdin(Stdio::null())
                            .stdout(Stdio::null())
                            .stderr(Stdio::null());
                        let _ = spawn_reaped(&mut bh);
                    }
                }
                // Openbox aktifken PrintScreen zaten openbox-rc.xml ile yakalanır;
                // ikinci XGrabKey (BadAccess) çakışmasını önlemek için yalnızca Openbox dışında kaydet.
                if !is_openbox_active_wm() {
                    if let Ok(shortcut) = "PrintScreen".parse::<Shortcut>() {
                        let _ = app.global_shortcut().on_shortcut(
                            shortcut,
                            |app_handle, _shortcut, event| {
                                if event.state() != ShortcutState::Pressed {
                                    return;
                                }
                                if let Some(win) = app_handle.get_webview_window("main") {
                                    if let Ok(true) = win.is_focused() {
                                        return;
                                    }
                                }
                                std::thread::spawn(|| {
                                    if let Ok(res) = take_screenshot_core(
                                        Some("fullscreen".to_string()),
                                        Some(0),
                                        Some(true),
                                        Some(true),
                                    ) {
                                        let mut ncmd = Command::new("notify-send");
                                        ncmd.args(["-a", "AyazDE", "-i", "camera"])
                                            .arg("Ekran görüntüsü kaydedildi")
                                            .arg(res.file_path)
                                            .stdin(Stdio::null())
                                            .stdout(Stdio::null())
                                            .stderr(Stdio::null());
                                        let _ = spawn_reaped(&mut ncmd);
                                    }
                                });
                            },
                        );
                    }
                }
            }
            #[cfg(not(target_os = "linux"))]
            {
                use tauri::Manager;
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.set_decorations(true);
                    let _ = win.show();
                }
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| {
            eprintln!("Ankora DE başlatılırken hata oluştu: {}", e);
            std::process::exit(1);
        });
}
