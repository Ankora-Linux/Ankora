use crate::ai::is_private_or_restricted_ip;
use crate::common::*;
use crate::security::{
    compute_salted_pin_hash, decrypt_vault_payload, encrypt_vault_payload, pbkdf2_hmac_sha256,
};
use crate::store::{find_icon_file, is_valid_flatpak_app_id};
use crate::system::split_nmcli_terse_fields;
use crate::terminal::{
    has_disallowed_shell_metachars, is_allowed_pkexec_gui_app, is_terminal_command_permitted,
    parse_apt_passthrough, split_exec_args,
};
use crate::updater::{
    extract_sha256_from_digest, is_newer_version, parse_semver, process_github_release,
    process_manifest_feed, GitHubAsset, GitHubRelease, UpdateManifest,
};
use crate::webapps::{
    is_valid_kdeconnect_id, is_valid_webapp_slug, sanitize_webapp_slug, validate_webapp_url,
};
use crate::wm::replace_openbox_theme_name;
#[cfg(target_os = "linux")]
use crate::wm::{parse_screen_wxh, parse_xrandr_output_mode};
use std::net::IpAddr;

#[test]
fn test_is_valid_disk_target() {
    assert!(is_valid_disk_target("/dev/sda"));
    assert!(is_valid_disk_target("/dev/sdb"));
    assert!(is_valid_disk_target("/dev/vda"));
    assert!(is_valid_disk_target("/dev/mmcblk0"));
    assert!(is_valid_disk_target("/dev/mmcblk1"));
    assert!(is_valid_disk_target("/dev/nvme0n1"));
    assert!(is_valid_disk_target("/dev/nvme1n1"));

    assert!(!is_valid_disk_target("/dev/sda1"));
    assert!(!is_valid_disk_target("/dev/sda2"));
    assert!(!is_valid_disk_target("/dev/vda1"));
    assert!(!is_valid_disk_target("/dev/mmcblk0p1"));
    assert!(!is_valid_disk_target("/dev/mmcblk0p2"));
    assert!(!is_valid_disk_target("/dev/nvme0n1p1"));
    assert!(!is_valid_disk_target("/dev/nvme0n1p2"));

    assert!(!is_valid_disk_target("/dev/random"));
    assert!(!is_valid_disk_target("/dev/null"));
    assert!(!is_valid_disk_target("/etc/shadow"));
    assert!(!is_valid_disk_target("sda"));
}

#[test]
fn test_is_valid_username() {
    assert!(is_valid_username("pars"));
    assert!(is_valid_username("ankora_user"));
    assert!(is_valid_username("user-1"));

    assert!(!is_valid_username(""));
    assert!(!is_valid_username("1user"));
    assert!(!is_valid_username("User"));
    assert!(!is_valid_username("user;rm"));
}

#[test]
fn test_is_valid_deb_package_name() {
    assert!(is_valid_deb_package_name("firefox-esr"));
    assert!(is_valid_deb_package_name("vlc"));
    assert!(is_valid_deb_package_name("libgtk-3-0"));
    assert!(is_valid_deb_package_name("g++"));

    assert!(!is_valid_deb_package_name("a"));
    assert!(!is_valid_deb_package_name("-firefox"));
    assert!(!is_valid_deb_package_name("pkg;rm -rf"));
}

#[test]
fn test_forbidden_launch_binaries() {
    assert!(FORBIDDEN_LAUNCH_BINARIES.contains(&"sudo"));
    assert!(FORBIDDEN_LAUNCH_BINARIES.contains(&"su"));
    assert!(FORBIDDEN_LAUNCH_BINARIES.contains(&"pkexec"));
    assert!(FORBIDDEN_LAUNCH_BINARIES.contains(&"bash"));
    assert!(FORBIDDEN_LAUNCH_BINARIES.contains(&"dd"));
}

#[test]
fn test_semver_and_updater() {
    assert_eq!(parse_semver("v2.0.0"), (2, 0, 0, 0));
    assert_eq!(parse_semver("2.1.3"), (2, 1, 3, 0));
    assert_eq!(parse_semver("V1.9.0"), (1, 9, 0, 0));

    assert!(is_newer_version("v2.0.1", "2.0.0"));
    assert!(is_newer_version("2.1.0", "2.0.9"));
    assert!(is_newer_version("3.0.0", "2.9.9"));

    assert!(!is_newer_version("2.0.0", "2.0.0"));
    assert!(!is_newer_version("v2.0.0", "2.0.1"));
    assert!(!is_newer_version("1.9.9", "2.0.0"));
}

#[test]
fn test_encrypted_vault_roundtrip() {
    let sample = b"{\"openai\":\"sk-secret-key-12345\"}";
    let enc = encrypt_vault_payload(sample);
    assert!(enc.starts_with(b"ANKORA_VAULT_V2\n"));
    let dec = decrypt_vault_payload(&enc).unwrap_or_default();
    assert_eq!(dec, sample);
}

#[test]
fn test_salted_pin_hash() {
    let salt = [42u8; 16];
    let h1 = compute_salted_pin_hash(&salt, "1234");
    let h2 = compute_salted_pin_hash(&salt, "1234");
    let h3 = compute_salted_pin_hash(&salt, "5678");
    assert_eq!(h1, h2);
    assert_ne!(h1, h3);
}

#[test]
fn test_ssrf_ip_filtering() {
    let link_local = IpAddr::V4(std::net::Ipv4Addr::new(169, 254, 169, 254));
    assert!(is_private_or_restricted_ip(&link_local));

    let priv_10 = IpAddr::V4(std::net::Ipv4Addr::new(10, 0, 0, 1));
    assert!(is_private_or_restricted_ip(&priv_10));

    let priv_192 = IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 1, 1));
    assert!(is_private_or_restricted_ip(&priv_192));

    let pub_ip = IpAddr::V4(std::net::Ipv4Addr::new(8, 8, 8, 8));
    assert!(!is_private_or_restricted_ip(&pub_ip));
}

#[test]
fn test_directory_item_structure() {
    let item = DirectoryItem {
        name: "test.txt".to_string(),
        path: "/home/ankora/test.txt".to_string(),
        is_dir: false,
        size_str: "1.2 KB".to_string(),
        ext: "txt".to_string(),
        is_hidden: false,
        size_bytes: 1234,
        mtime: 1700000000,
    };
    assert_eq!(item.name, "test.txt");
    assert!(!item.is_dir);
    assert_eq!(item.ext, "txt");
}

#[test]
fn test_terminal_command_whitelist() {
    assert!(is_terminal_command_permitted("uname -a").is_ok());
    assert!(is_terminal_command_permitted("free -h").is_ok());
    assert!(is_terminal_command_permitted("ls -la").is_ok());
    assert!(is_terminal_command_permitted("echo hello").is_ok());
    assert!(is_terminal_command_permitted("cat /etc/os-release").is_ok());

    assert!(is_terminal_command_permitted("sudo rm -rf /").is_err());
    assert!(is_terminal_command_permitted("cat /etc/shadow").is_err());
    assert!(is_terminal_command_permitted("ls; rm -rf /").is_err());
    assert!(is_terminal_command_permitted("whoami && id").is_err());
    assert!(is_terminal_command_permitted("bash").is_err());
    assert!(is_terminal_command_permitted("cat /etc/sudoers").is_err());
}

#[test]
fn test_root_requiring_commands_not_in_terminal_whitelist() {
    assert!(is_terminal_command_permitted("apt-get update").is_err());
    assert!(is_terminal_command_permitted("apt-get upgrade -y").is_err());
    assert!(is_terminal_command_permitted("apt-get update && apt-get upgrade -y").is_err());
    assert!(is_terminal_command_permitted("echo 3 > /proc/sys/vm/drop_caches").is_err());
    assert!(is_terminal_command_permitted("apt-get clean").is_ok());
    assert!(is_terminal_command_permitted("df -h / && free -m").is_ok());
}

#[test]
fn test_pbkdf2_derivation() {
    let key = pbkdf2_hmac_sha256(b"password", b"salt", 100);
    let key2 = pbkdf2_hmac_sha256(b"password", b"salt", 100);
    let key3 = pbkdf2_hmac_sha256(b"password", b"salt2", 100);
    assert_eq!(key, key2);
    assert_ne!(key, key3);
}

#[test]
fn test_icon_candidate_safety() {
    assert!(find_icon_file(&[]).is_none());
    assert!(find_icon_file(&["".to_string()]).is_none());
    assert!(find_icon_file(&["/etc/shadow".to_string()]).is_none());
    assert!(find_icon_file(&["kurulu-olmayan-ikon-xyz".to_string()]).is_none());
}

#[test]
fn test_split_nmcli_terse_fields() {
    let row = split_nmcli_terse_fields(r"yes:Ev\:WiFi\\5G:84:WPA2");
    assert_eq!(row, vec!["yes", r"Ev:WiFi\5G", "84", "WPA2"]);
    let open_row = split_nmcli_terse_fields("no:Misafir:52:--");
    assert_eq!(open_row, vec!["no", "Misafir", "52", "--"]);
}

#[test]
fn test_split_exec_args_handles_quotes_and_flags() {
    assert_eq!(
        split_exec_args("\"/usr/bin/my app\" --flag='hello world' %U"),
        vec!["/usr/bin/my app", "--flag=hello world", "%U"]
    );
    assert_eq!(
        split_exec_args("  /usr/bin/firefox-esr   --new-window  "),
        vec!["/usr/bin/firefox-esr", "--new-window"]
    );
}

#[test]
fn test_is_valid_flatpak_app_id() {
    assert!(is_valid_flatpak_app_id("edu.mit.Scratch"));
    assert!(is_valid_flatpak_app_id("io.github.cudatext.CudaText-Qt"));
    assert!(is_valid_flatpak_app_id("com.valvesoftware.Steam"));

    assert!(!is_valid_flatpak_app_id(""));
    assert!(!is_valid_flatpak_app_id("-rf"));
    assert!(!is_valid_flatpak_app_id("vlc"));
    assert!(!is_valid_flatpak_app_id("../foo.Bar"));
    assert!(!is_valid_flatpak_app_id("com.foo;rm"));
}

#[test]
fn test_is_allowed_pkexec_gui_app() {
    assert!(is_allowed_pkexec_gui_app("gparted"));
    assert!(is_allowed_pkexec_gui_app("/usr/sbin/gparted"));
    assert!(is_allowed_pkexec_gui_app("/usr/sbin/synaptic"));
    assert!(is_allowed_pkexec_gui_app("timeshift-gtk"));

    assert!(!is_allowed_pkexec_gui_app(""));
    assert!(!is_allowed_pkexec_gui_app("bash"));
    assert!(!is_allowed_pkexec_gui_app("/tmp/gparted"));
    assert!(!is_allowed_pkexec_gui_app("/usr/sbin/../bin/bash"));

    assert!(!has_disallowed_shell_metachars("/opt/My\\ App/run --flag"));
    assert!(has_disallowed_shell_metachars("gparted; rm -rf /"));
    assert!(has_disallowed_shell_metachars("app\\n"));
    assert_eq!(
        split_exec_args("/opt/My\\ App/run --ok"),
        vec!["/opt/My App/run", "--ok"]
    );
}

#[test]
fn test_process_github_release_and_sha256() {
    const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    assert_eq!(
        extract_sha256_from_digest(Some(&format!("sha256:{}", HASH))),
        Some(HASH.to_string())
    );
    assert_eq!(
        extract_sha256_from_digest(Some(&format!("SHA256:{}", HASH.to_uppercase()))),
        Some(HASH.to_string())
    );
    assert_eq!(extract_sha256_from_digest(Some("sha256:bad")), None);

    let release = GitHubRelease {
        tag_name: "v4.8.0".to_string(),
        name: Some("Ankora 4.8.0".to_string()),
        body: Some("Yeni sürüm notları".to_string()),
        published_at: Some("2026-11-20T00:00:00Z".to_string()),
        assets: Some(vec![
            GitHubAsset {
                name: "ayaz-de-latest-amd64.deb".to_string(),
                browser_download_url: "https://github.com/Ankora-Linux/Ankora/releases/download/v4.8.0/ayaz-de-latest-amd64.deb".to_string(),
                size: 7_340_032,
                digest: Some(format!("sha256:{}", HASH)),
            },
            GitHubAsset {
                name: "SHA256SUMS".to_string(),
                browser_download_url: "https://github.com/Ankora-Linux/Ankora/releases/download/v4.8.0/SHA256SUMS".to_string(),
                size: 256,
                digest: None,
            },
        ]),
        draft: false,
        prerelease: false,
    };

    let info = process_github_release(release, "4.7.0");
    assert!(info.has_update);
    assert_eq!(info.latest_version, "v4.8.0");
    assert_eq!(
        info.download_url.as_deref(),
        Some("https://github.com/Ankora-Linux/Ankora/releases/download/v4.8.0/ayaz-de-latest-amd64.deb")
    );
    assert_eq!(info.expected_sha256.as_deref(), Some(HASH));
    assert_eq!(
        info.sha256_url.as_deref(),
        Some("https://github.com/Ankora-Linux/Ankora/releases/download/v4.8.0/SHA256SUMS")
    );

    let same_release = GitHubRelease {
        tag_name: "v4.8.0".to_string(),
        name: None,
        body: None,
        published_at: None,
        assets: None,
        draft: false,
        prerelease: false,
    };
    assert!(!process_github_release(same_release, "4.8.0").has_update);
}

#[test]
fn test_process_manifest_feed() {
    const HASH: &str = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789";
    let manifest = UpdateManifest {
        version: "5.1.0".to_string(),
        release_name: Some("Ankora Linux 5.1".to_string()),
        release_notes: Some("Güvenlik ve masaüstü iyileştirmeleri".to_string()),
        published_at: Some("2026-12-06T00:00:00Z".to_string()),
        download_url: Some(
            "https://ankora-linux.github.io/updates/ayaz-de_5.1.0_amd64.deb".to_string(),
        ),
        package_size_bytes: Some(8_000_000),
        sha256: Some(HASH.to_string()),
        sha256_url: Some("https://ankora-linux.github.io/updates/SHA256SUMS".to_string()),
        gpg_sig_url: Some("https://ankora-linux.github.io/updates/SHA256SUMS.asc".to_string()),
    };
    let info = process_manifest_feed(manifest, "5.0.0");
    assert!(info.has_update);
    assert_eq!(info.source, "Ankora Merkezi Panel");
    assert_eq!(info.expected_sha256.as_deref(), Some(HASH));
    assert!(info.download_url.is_some());

    let untrusted = UpdateManifest {
        version: "5.2.0".to_string(),
        release_name: None,
        release_notes: None,
        published_at: None,
        download_url: Some("https://evil.example.com/ayaz-de.deb".to_string()),
        package_size_bytes: None,
        sha256: None,
        sha256_url: Some("https://evil.example.com/SHA256SUMS".to_string()),
        gpg_sig_url: None,
    };
    let info2 = process_manifest_feed(untrusted, "5.0.0");
    assert!(info2.download_url.is_none());
    assert!(info2.sha256_url.is_none());
}

#[test]
fn test_apt_passthrough_validation() {
    assert!(parse_apt_passthrough("apt update").is_some());
    assert!(parse_apt_passthrough("sudo apt update && sudo apt upgrade -y").is_some());
    assert!(parse_apt_passthrough("sudo apt-get install -y htop git").is_some());
    assert!(parse_apt_passthrough("apt remove htop").is_some());
    assert!(parse_apt_passthrough("apt search gimp").is_some());
    assert!(parse_apt_passthrough("apt show vlc").is_some());

    assert!(parse_apt_passthrough("sudo rm -rf /").is_none());
    assert!(parse_apt_passthrough("apt install -o DPkg::Pre-Invoke=sh").is_none());
    assert!(parse_apt_passthrough("apt update; id").is_none());
    assert!(parse_apt_passthrough("sudo bash").is_none());
    assert!(is_terminal_command_permitted("apt-get update").is_err());
}

#[test]
fn test_ecosystem_validators() {
    assert!(is_valid_webapp_slug("instagram"));
    assert!(is_valid_webapp_slug("e-okul-vbs"));
    assert!(!is_valid_webapp_slug("-bad"));
    assert!(!is_valid_webapp_slug("bad/slug"));

    assert_eq!(
        sanitize_webapp_slug("Instagram Web", "https://instagram.com"),
        "instagram-web"
    );
    assert_eq!(
        sanitize_webapp_slug("Şebeke Önizleme", "https://example.com"),
        "sebeke-onizleme"
    );

    assert!(validate_webapp_url("https://www.instagram.com/").is_ok());
    assert!(validate_webapp_url("http://127.0.0.1:8080").is_ok());
    assert!(validate_webapp_url("javascript:alert(1)").is_err());
    assert!(validate_webapp_url("file:///etc/passwd").is_err());
    assert!(validate_webapp_url("https://bad url.com").is_err());

    assert!(is_valid_kdeconnect_id("a1b2c3d4_e5f6"));
    assert!(is_valid_kdeconnect_id("pixel-9-pro:01"));
    assert!(!is_valid_kdeconnect_id("ab"));
    assert!(!is_valid_kdeconnect_id("bad;id"));
    assert!(!is_valid_kdeconnect_id("../etc/passwd"));
}

#[test]
fn test_passwordless_polkit_helper_classification() {
    assert!(is_passwordless_polkit_helper(
        "/usr/local/bin/ayaz-pkg-helper",
        &["mebcert"]
    ));
    assert!(is_passwordless_polkit_helper(
        "/usr/local/bin/ayaz-pkg-helper",
        &["apt-update"]
    ));
    assert!(is_passwordless_polkit_helper(
        "/usr/local/bin/ayaz-pkg-helper",
        &["set-timezone", "Europe/Istanbul"]
    ));
    assert!(is_passwordless_polkit_helper(
        "/usr/local/bin/ayaz-pkg-helper",
        &["snapshot-create", "pre-upgrade"]
    ));
    assert!(is_passwordless_polkit_helper(
        "/usr/local/bin/ayaz-pkg-helper",
        &["set-brightness", "75"]
    ));
    assert!(is_passwordless_polkit_helper(
        "/usr/local/bin/ayaz-pkg-helper",
        &["set-power-profile", "balanced"]
    ));
    assert!(is_passwordless_polkit_helper(
        "/usr/local/bin/ayaz-pkg-helper",
        &["set-charge-limit", "80"]
    ));
    assert!(!is_passwordless_polkit_helper(
        "/usr/local/bin/ayaz-pkg-helper",
        &["install", "vlc"]
    ));
    assert!(!is_passwordless_polkit_helper(
        "/usr/local/bin/ayaz-pkg-helper",
        &["remove", "vlc"]
    ));
    assert!(!is_passwordless_polkit_helper(
        "/usr/local/bin/ayaz-pkg-helper",
        &["vendor", "brave"]
    ));
    assert!(!is_passwordless_polkit_helper(
        "/usr/local/bin/ayaz-pkg-helper",
        &["driver-install", "nvidia-driver"]
    ));
    assert!(!is_passwordless_polkit_helper(
        "/usr/local/bin/ayaz-pkg-helper",
        &["usb-flash", "/tmp/a.iso", "/dev/sdb"]
    ));
    assert!(!is_passwordless_polkit_helper(
        "/usr/local/bin/ayaz-pkg-helper",
        &["install-deb-file", "/tmp/a.deb"]
    ));
    assert!(!is_passwordless_polkit_helper(
        "apt-get",
        &["install", "vlc"]
    ));
}

#[test]
fn test_ollama_endpoint_ssrf_guard() {
    use crate::ai::validate_ollama_endpoint;
    assert!(validate_ollama_endpoint("http://127.0.0.1:11434/api/generate").is_ok());
    assert!(validate_ollama_endpoint("http://localhost:11434/api/tags").is_ok());
    assert!(validate_ollama_endpoint("http://localhost:11434@evil.com/api/generate").is_err());
    assert!(validate_ollama_endpoint("http://127.0.0.1:80@169.254.169.254/latest").is_err());
    assert!(validate_ollama_endpoint("https://127.0.0.1:11434/api/generate").is_err());
    assert!(validate_ollama_endpoint("http://example.com:11434/api/generate").is_err());
}

#[test]
fn test_replace_openbox_theme_name() {
    let xml = "<openbox_config><theme><name>Clearlooks</name><font><name>Inter</name></font></theme></openbox_config>";
    let updated = replace_openbox_theme_name(xml, "Ankora-Dark").expect("should update");
    assert!(updated.contains("<theme><name>Ankora-Dark</name>"));
    assert!(updated.contains("<font><name>Inter</name></font>"));
    assert_eq!(replace_openbox_theme_name(&updated, "Ankora-Dark"), None);
    let light = replace_openbox_theme_name(&updated, "Ankora-Light").expect("should switch");
    assert!(light.contains("<theme><name>Ankora-Light</name>"));
}

#[cfg(target_os = "linux")]
#[test]
fn test_xrandr_output_parsing() {
    assert_eq!(parse_screen_wxh("1920x1080"), Some((1920, 1080)));
    assert_eq!(parse_screen_wxh("320x240"), None);
    assert_eq!(
        parse_xrandr_output_mode("Virtual-1 connected primary 1920x1080+0+0 (normal)"),
        Some((1920, 1080))
    );
    assert_eq!(
        parse_xrandr_output_mode("eDP-1 connected 1366x768+1920+0 (normal)"),
        Some((1366, 768))
    );
}

#[cfg(target_os = "linux")]
#[test]
fn test_activate_ayaz_window_invalid_id() {
    assert!(!crate::wm::x11_lock::activate_ayaz_window("not-a-hex-id"));
    assert!(!crate::wm::x11_lock::activate_ayaz_window("0x0"));
    assert!(!crate::wm::x11_lock::activate_ayaz_window(""));
}

#[test]
fn test_dev_identity_validation() {
    use crate::system::{validate_git_identity_field, validate_ssh_comment};
    assert_eq!(
        validate_git_identity_field("  Ada Lovelace ", false).unwrap(),
        "Ada Lovelace"
    );
    assert_eq!(
        validate_git_identity_field("ada@ankora.org", true).unwrap(),
        "ada@ankora.org"
    );
    assert!(validate_git_identity_field("--upload-pack=evil", false).is_err());
    assert!(validate_git_identity_field("line1\nline2", false).is_err());
    assert!(validate_git_identity_field("invalid-email", true).is_err());
    assert!(validate_git_identity_field("a b@c.com", true).is_err());
    assert!(validate_git_identity_field("@", true).is_err());
    assert!(validate_git_identity_field("foo@", true).is_err());
    assert!(validate_git_identity_field("@ankora.org", true).is_err());
    assert!(validate_git_identity_field("a@b@c.org", true).is_err());
    assert_eq!(validate_ssh_comment("").unwrap(), "ankora-dev");
    assert_eq!(
        validate_ssh_comment("dev@ankora-pc").unwrap(),
        "dev@ankora-pc"
    );
    assert!(validate_ssh_comment("bad;rm -rf /").is_err());
    assert!(validate_ssh_comment("-bad").is_err());
}

#[test]
fn test_resolve_selected_browser_bin() {
    use crate::terminal::resolve_selected_browser_bin;
    assert_eq!(
        resolve_selected_browser_bin("brave"),
        Some("/usr/bin/brave-browser")
    );
    assert_eq!(
        resolve_selected_browser_bin("brave-origin\n"),
        Some("/usr/bin/brave-origin")
    );
    assert_eq!(
        resolve_selected_browser_bin("chrome"),
        Some("/usr/bin/google-chrome-stable")
    );
    assert_eq!(
        resolve_selected_browser_bin("firefox"),
        Some("/usr/bin/firefox-esr")
    );
    assert_eq!(
        resolve_selected_browser_bin("zen"),
        Some("/usr/local/bin/ankora-zen-browser")
    );
    assert_eq!(resolve_selected_browser_bin("../evil"), None);
    assert_eq!(resolve_selected_browser_bin(""), None);
}

#[test]
fn test_parse_ankora_base_files_str() {
    let base_raw = r#"
# Merkezi kimlik
ANKORA_NAME="Ankora Linux"
ANKORA_ID="ankora"
ANKORA_VERSION="5.0.9"
ANKORA_CODENAME="Bora"
ANKORA_PRETTY_NAME="Ankora Linux 5.0.9 (Bora)"
"#;
    let parsed = parse_ankora_base_files_str(base_raw, "/etc/ankora/base-files")
        .expect("base-files parsed");
    assert_eq!(parsed.version, "5.0.9");
    assert_eq!(parsed.codename, "Bora");
    assert_eq!(parsed.pretty_name, "Ankora Linux 5.0.9 (Bora)");
    assert_eq!(parsed.id, "ankora");

    let os_rel = r#"
PRETTY_NAME="Ankora Linux 5.1.0 (Bora)"
VERSION_ID="5.1.0"
VERSION_CODENAME=bora
ID=ankora
"#;
    let parsed2 =
        parse_ankora_base_files_str(os_rel, "/etc/os-release").expect("os-release parsed");
    assert_eq!(parsed2.version, "5.1.0");
    assert_eq!(parsed2.codename, "Bora");
    assert_eq!(parsed2.pretty_name, "Ankora Linux 5.1.0 (Bora)");

    assert!(parse_ankora_base_files_str("# empty\nNAME=\"Ankora\"\n", "empty").is_none());
}

#[test]
fn test_lookup_windows_app_alternative() {
    use crate::system::lookup_windows_app_alternative;

    let ps = lookup_windows_app_alternative("/home/user/Downloads/Adobe_Photoshop_Setup.exe")
        .expect("photoshop alternative");
    assert_eq!(ps.package_id, "gimp");

    let vsc = lookup_windows_app_alternative("VSCodeSetup-x64.exe").expect("vscode alternative");
    assert_eq!(vsc.package_id, "code");

    let rufus = lookup_windows_app_alternative("rufus-4.6.exe").expect("rufus alternative");
    assert_eq!(rufus.source, "builtin");

    assert!(lookup_windows_app_alternative("bilinmeyen-ozel-arac.exe").is_none());
    assert!(lookup_windows_app_alternative("").is_none());
}

#[test]
fn test_allowed_driver_profiles_and_hidpi_audio_helpers() {
    use crate::hardware::is_allowed_driver_id;
    use crate::installer::SystemSnapshotInfo;
    use crate::system::parse_audio_backend_from_pactl;
    use crate::wm::compute_xft_dpi_scaled;

    assert!(is_allowed_driver_id("pipewire-audio"));
    assert!(is_allowed_driver_id("gaming-stack"));
    assert!(is_allowed_driver_id("printer-drivers"));
    assert!(is_allowed_driver_id("nvidia-driver"));
    assert!(!is_allowed_driver_id("evil;rm -rf /"));
    assert!(!is_allowed_driver_id("unknown-driver"));

    assert_eq!(compute_xft_dpi_scaled(100.0), (96, 98_304));
    assert_eq!(compute_xft_dpi_scaled(125.0), (120, 122_880));
    assert_eq!(compute_xft_dpi_scaled(150.0), (144, 147_456));
    assert_eq!(compute_xft_dpi_scaled(10.0), (48, 49_152));
    assert_eq!(compute_xft_dpi_scaled(500.0), (288, 294_912));

    assert_eq!(
        parse_audio_backend_from_pactl("Server Name: PulseAudio (on PipeWire 1.2.7)"),
        "pipewire"
    );
    assert_eq!(
        parse_audio_backend_from_pactl("Server Name: pulseaudio"),
        "pulseaudio"
    );
    assert_eq!(parse_audio_backend_from_pactl(""), "alsa");

    let snap_btrfs: SystemSnapshotInfo = serde_json::from_str(
        r#"{"id":"1700000000_auto_apt","name":"auto_apt","is_btrfs":true}"#,
    )
    .expect("btrfs snapshot json");
    assert!(snap_btrfs.is_btrfs);

    let snap_ext4: SystemSnapshotInfo =
        serde_json::from_str(r#"{"id":"1700000001_manual","name":"manual"}"#)
            .expect("ext4 snapshot json");
    assert!(!snap_ext4.is_btrfs);
}

#[test]
fn test_package_update_parsers_and_windows_compat_guards() {
    use crate::hardware::is_allowed_driver_id;
    use crate::updater::{parse_apt_upgradable_lines, parse_flatpak_updates_lines};
    use crate::webapps::is_supported_windows_binary_path;

    let apt_sample = "\
Listing... Done
openssl/excalibur-security 3.5.0-2 amd64 [upgradable from: 3.5.0-1]
mesa-vulkan-drivers/excalibur 25.0.2-1 amd64 [upgradable from: 25.0.1-1]
WARNING: apt does not have a stable CLI interface.
";
    let apt_items = parse_apt_upgradable_lines(apt_sample);
    assert_eq!(apt_items.len(), 2);
    assert_eq!(apt_items[0].name, "openssl");
    assert_eq!(apt_items[0].current_version, "3.5.0-1");
    assert_eq!(apt_items[0].new_version, "3.5.0-2");
    assert!(apt_items[0].is_security);
    assert_eq!(apt_items[0].source, "apt");
    assert!(!apt_items[1].is_security);

    let fp_sample = "com.spotify.Client\t1.2.50\norg.mozilla.firefox\t134.0\ninvalidline\n";
    let fp_items = parse_flatpak_updates_lines(fp_sample);
    assert_eq!(fp_items.len(), 2);
    assert_eq!(fp_items[0].name, "com.spotify.Client");
    assert_eq!(fp_items[0].new_version, "1.2.50");
    assert_eq!(fp_items[0].source, "flatpak");

    assert!(is_supported_windows_binary_path("/home/user/Downloads/setup.exe"));
    assert!(is_supported_windows_binary_path("/home/user/Downloads/app.MSI"));
    assert!(!is_supported_windows_binary_path("/home/user/script.sh"));
    assert!(!is_supported_windows_binary_path("/home/user/bad\n.exe"));
    assert!(!is_supported_windows_binary_path(""));

    assert!(is_allowed_driver_id("windows-compat"));
    assert!(is_passwordless_polkit_helper(
        "/usr/local/bin/ayaz-pkg-helper",
        &["apt-list-upgradable"]
    ));
    assert!(!is_passwordless_polkit_helper(
        "/usr/local/bin/ayaz-pkg-helper",
        &["driver-install", "windows-compat"]
    ));
}

#[test]
fn test_multimonitor_rect_validation_and_xrandr_args() {
    use crate::wm::{
        build_xrandr_layout_args, is_valid_xrandr_output_name, parse_xrandr_output_rect,
    };

    assert_eq!(
        parse_xrandr_output_rect("DP-1 connected primary 2560x1440+1920+0 (normal)"),
        Some((1920, 0, 2560, 1440))
    );
    assert_eq!(
        parse_xrandr_output_rect("HDMI-A-1 connected 1920x1080+0+1080 (normal)"),
        Some((0, 1080, 1920, 1080))
    );
    assert_eq!(
        parse_xrandr_output_rect("DP-2 connected 5120x1440+0+0 (normal)"),
        Some((0, 0, 5120, 1440))
    );
    assert_eq!(parse_xrandr_output_rect("HDMI-2 disconnected"), None);

    assert!(is_valid_xrandr_output_name("eDP-1"));
    assert!(is_valid_xrandr_output_name("HDMI-A-1"));
    assert!(is_valid_xrandr_output_name("DP-1.2"));
    assert!(!is_valid_xrandr_output_name(""));
    assert!(!is_valid_xrandr_output_name("--output"));
    assert!(!is_valid_xrandr_output_name("DP-1; rm -rf /"));

    let args_right = build_xrandr_layout_args(
        "extend-right",
        "eDP-1",
        &["HDMI-1".to_string(), "DP-1".to_string()],
    );
    assert_eq!(
        args_right,
        vec![
            "--output", "eDP-1", "--auto", "--primary", "--output", "HDMI-1", "--auto",
            "--right-of", "eDP-1", "--output", "DP-1", "--auto", "--right-of", "HDMI-1"
        ]
    );

    let args_left = build_xrandr_layout_args("extend-left", "eDP-1", &["HDMI-1".to_string()]);
    assert_eq!(
        args_left,
        vec![
            "--output", "eDP-1", "--auto", "--primary", "--output", "HDMI-1", "--auto",
            "--left-of", "eDP-1"
        ]
    );

    let args_mirror = build_xrandr_layout_args("mirror", "eDP-1", &["HDMI-1".to_string()]);
    assert_eq!(
        args_mirror,
        vec![
            "--output", "eDP-1", "--auto", "--primary", "--output", "HDMI-1", "--auto",
            "--same-as", "eDP-1"
        ]
    );

    let args_single = build_xrandr_layout_args("single-primary", "eDP-1", &["HDMI-1".to_string()]);
    assert_eq!(
        args_single,
        vec![
            "--output", "eDP-1", "--auto", "--primary", "--output", "HDMI-1", "--off"
        ]
    );
}

#[test]
fn test_calamares_desktop_wrapper_passes_launch_filter() {
    let wrapper_exec = "/usr/local/bin/ankora-calamares-launch";
    assert!(!has_disallowed_shell_metachars(wrapper_exec));
    let base = std::path::Path::new(wrapper_exec)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    assert!(!FORBIDDEN_LAUNCH_BINARIES.contains(&base));

    let legacy_shell_exec = "/bin/sh -c 'if sudo -n true 2>/dev/null; then exec sudo -n env calamares; fi'";
    assert!(has_disallowed_shell_metachars(legacy_shell_exec));
}

#[test]
fn test_terminal_shell_interpolation_and_quote_bypass_blocked() {
    use crate::terminal::validate_interactive_terminal_command;

    assert!(is_terminal_command_permitted("cat /home/ankora/.config/ankora/.vault_''secret").is_err());
    assert!(is_terminal_command_permitted("cat /home/ankora/.{s,x}sh/id_{r,x}sa").is_err());
    assert!(is_terminal_command_permitted("cat /home/ankora/.config/ankora/.vault_s*").is_err());
    assert!(is_terminal_command_permitted("FOO=1 cat /etc/os-release").is_err());
    assert!(is_terminal_command_permitted("grep 'Ankora' /etc/os-release").is_ok());

    assert!(validate_interactive_terminal_command("nano notlar.txt").is_ok());
    assert!(validate_interactive_terminal_command("htop").is_ok());
    assert!(validate_interactive_terminal_command("FOO=1 sh").is_err());
    assert!(validate_interactive_terminal_command("'sh'").is_err());
    assert!(validate_interactive_terminal_command("{sudo,id}").is_err());
    assert!(validate_interactive_terminal_command("sudo ls").is_err());
    assert!(validate_interactive_terminal_command("nano /etc/shadow").is_err());
}

#[test]
fn test_archive_entry_and_mime_validation() {
    use crate::files::{is_safe_archive_entry, is_valid_mime_type};

    assert!(is_safe_archive_entry("belgeler/rapor.pdf"));
    assert!(is_safe_archive_entry("src/main.rs"));
    assert!(!is_safe_archive_entry("../.bashrc"));
    assert!(!is_safe_archive_entry("/etc/cron.d/backdoor"));
    assert!(!is_safe_archive_entry(".ssh/authorized_keys"));
    assert!(!is_safe_archive_entry("home/.config/autostart/evil.desktop"));
    assert!(!is_safe_archive_entry("backup/.vault_secret"));

    assert!(is_valid_mime_type("text/plain"));
    assert!(is_valid_mime_type("application/vnd.oasis.opendocument.text"));
    assert!(!is_valid_mime_type("-rf"));
    assert!(!is_valid_mime_type("text/plain;rm -rf /"));
    assert!(!is_valid_mime_type("invalid"));
}

#[test]
fn test_private_file_write_and_lock_integrity() {
    use crate::security::{validate_lock_file_integrity, write_private_file};

    let tmp_dir = std::env::temp_dir().join(format!("ankora-sec-test-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp_dir);
    let target = tmp_dir.join("lock.hash");
    write_private_file(&target, &[0xAB; 48]).expect("private file write");
    assert!(validate_lock_file_integrity(&target).is_ok());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&target).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn test_native_window_filtering_and_app_name() {
    use crate::wm::{derive_native_app_name, should_skip_native_window};

    assert!(should_skip_native_window("ayaz-de.Ayaz-de", "Ayaz · Ankora Linux"));
    assert!(should_skip_native_window("desktop_window.Desktop", "Desktop"));
    assert!(should_skip_native_window("openbox", "Openbox"));
    assert!(!should_skip_native_window("vlc.vlc", "VLC media player"));
    assert!(!should_skip_native_window("gimp-3.0.Gimp-3.0", "GNU Image Manipulation Program"));
    assert!(!should_skip_native_window("com.spotify.Client", "Spotify"));

    assert_eq!(derive_native_app_name("vlc.Vlc", "VLC media player"), "Vlc");
    assert_eq!(derive_native_app_name("N/A", "Not Defteri"), "Not Defteri");
    assert_eq!(derive_native_app_name("", ""), "Uygulama");
}

#[test]
fn test_desktop_exec_cleaning_and_env_prefix_stripping() {
    use crate::store::clean_desktop_exec;
    use crate::terminal::strip_env_prefix;

    assert_eq!(
        clean_desktop_exec("/usr/bin/vlc --started-from-file %U"),
        "/usr/bin/vlc --started-from-file"
    );
    assert_eq!(
        clean_desktop_exec("/usr/bin/gimp \"%U\" --new-instance"),
        "/usr/bin/gimp --new-instance"
    );
    assert_eq!(
        clean_desktop_exec("/usr/bin/app --ratio 100%% %f"),
        "/usr/bin/app --ratio 100%"
    );

    let mut env_parts = split_exec_args("/usr/bin/env -u WAYLAND_DISPLAY BAMF_DESKTOP_FILE_HINT=/a.desktop /usr/bin/vlc --play");
    strip_env_prefix(&mut env_parts);
    assert_eq!(env_parts, vec!["/usr/bin/vlc", "--play"]);

    assert!(is_allowed_pkexec_gui_app("synaptic-pkexec"));
    assert!(is_allowed_pkexec_gui_app("/usr/bin/gsmartcontrol-root"));
    assert!(is_allowed_pkexec_gui_app("wireshark"));
    assert!(!is_allowed_pkexec_gui_app("/usr/bin/sh"));

    assert!(parse_apt_passthrough("sudo apt-get install -y -f --reinstall vlc").is_some());
    assert!(parse_apt_passthrough("apt install -o Acquire::http::Proxy=evil vlc").is_none());
}

#[test]
fn test_live_session_and_xdg_menu_visibility() {
    use crate::store::{parse_desktop_entry_str, should_hide_for_only_show_in};
    use std::path::Path;

    assert!(!is_live_session_paths(true, true, "boot=live"));
    assert!(is_live_session_paths(false, true, "quiet splash"));
    assert!(is_live_session_paths(false, false, "quiet boot=live splash"));
    assert!(!is_live_session_paths(false, false, "quiet splash"));

    // pavucontrol benzeri OnlyShowIn=XFCE;GNOME; uygulamaları AyazDE menüsünde görünmelidir
    let pavu_desktop = "\
[Desktop Entry]
Type=Application
Name=PulseAudio Volume Control
Name[tr]=PulseAudio Ses Denetimi
Comment=Adjust the volume level
Comment[tr]=Ses seviyesini ayarlayın
Exec=pavucontrol
Icon=multimedia-volume-control
Categories=AudioVideo;Audio;Mixer;Settings;
OnlyShowIn=XFCE;GNOME;MATE;
";
    let parsed = parse_desktop_entry_str(
        pavu_desktop,
        Path::new("/usr/share/applications/org.pulseaudio.pavucontrol.desktop"),
        false,
        false,
    )
    .expect("pavucontrol must appear in menu");
    assert_eq!(parsed.name, "PulseAudio Ses Denetimi");
    assert_eq!(parsed.exec, "pavucontrol");

    // Kurulu sistemde (is_live=false) yükleyici gizlenmeli; canlı oturumda görünmelidir
    let inst_desktop = "\
[Desktop Entry]
Type=Application
Name=Ankora Linux'u Kur
Exec=/usr/local/bin/ankora-calamares-launch
Icon=ayaz-de
";
    assert!(parse_desktop_entry_str(
        inst_desktop,
        Path::new("/usr/share/applications/ankora-install.desktop"),
        false,
        false,
    )
    .is_none());
    assert!(parse_desktop_entry_str(
        inst_desktop,
        Path::new("/usr/share/applications/ankora-install.desktop"),
        true,
        false,
    )
    .is_some());

    // KDE-only KCM ve Xfce panel iç bileşenleri gizli kalmalıdır
    assert!(should_hide_for_only_show_in(&["kde".to_string()], "kcm_kwin"));
    assert!(should_hide_for_only_show_in(
        &["xfce".to_string()],
        "xfce4-panel"
    ));
    assert!(!should_hide_for_only_show_in(
        &["xfce".to_string(), "gnome".to_string()],
        "pavucontrol"
    ));
}

#[test]
fn test_updater_candidate_selection_and_store_search_guards() {
    use crate::files::{classify_drive_kind, unique_trash_name};
    use crate::store::{
        is_non_removable_system_package, is_valid_apt_search_query, parse_apt_search_lines,
    };
    use crate::system::{decode_file_uri_path, resolve_mpris_art_url};
    use crate::updater::{
        parse_update_state_str, pick_best_release_candidate, UpdateReleaseInfo,
    };

    let older_manifest = UpdateReleaseInfo {
        has_update: false,
        current_version: "5.1.3".to_string(),
        latest_version: "5.1.3".to_string(),
        release_name: "Ankora 5.1.3".to_string(),
        release_notes: String::new(),
        download_url: None,
        published_at: String::new(),
        package_size_bytes: 0,
        expected_sha256: None,
        sha256_url: None,
        gpg_sig_url: None,
        source: "Ankora Merkezi Panel".to_string(),
    };
    let newer_github = UpdateReleaseInfo {
        has_update: true,
        current_version: "5.1.3".to_string(),
        latest_version: "v5.1.5".to_string(),
        release_name: "Ankora 5.1.5".to_string(),
        release_notes: "Yeni sürüm".to_string(),
        download_url: Some(
            "https://github.com/Ankora-Linux/Ankora/releases/download/v5.1.5/ayaz-de-latest-amd64.deb"
                .to_string(),
        ),
        published_at: String::new(),
        package_size_bytes: 12_000_000,
        expected_sha256: None,
        sha256_url: None,
        gpg_sig_url: None,
        source: "GitHub Releases".to_string(),
    };
    let best = pick_best_release_candidate(Some(older_manifest), Some(newer_github))
        .expect("best candidate");
    assert_eq!(best.latest_version, "v5.1.5");
    assert!(best.download_url.is_some());

    let st = parse_update_state_str(
        "state=committed\nnote=kurulu sürüm: 5.1.5\npackage=ayaz-de\nprevious=5.1.3\nnew=5.1.5\ntime=2026-12-25T10:00:00Z\n",
        true,
    );
    assert_eq!(st.state, "committed");
    assert_eq!(st.new_version, "5.1.5");
    assert!(st.rollback_available);

    assert!(is_passwordless_polkit_helper(
        "/usr/local/bin/ayaz-pkg-helper",
        &["apt-full-upgrade"]
    ));
    assert!(is_passwordless_polkit_helper(
        "/usr/local/bin/ayaz-update-helper",
        &["--fetch-and-install", "https://github.com/Ankora-Linux/Ankora/releases/download/v5.1.5/ayaz-de-latest-amd64.deb"]
    ));

    assert!(is_valid_apt_search_query("pavucontrol"));
    assert!(is_valid_apt_search_query("gimp 2.10"));
    assert!(!is_valid_apt_search_query("-rf"));
    assert!(!is_valid_apt_search_query("vlc;rm -rf /"));
    assert!(is_non_removable_system_package("ayaz-de"));
    assert!(is_non_removable_system_package("linux-image-6.12-amd64"));
    assert!(!is_non_removable_system_package("vlc"));

    let mut installed = std::collections::HashSet::new();
    installed.insert("pavucontrol".to_string());
    let hits = parse_apt_search_lines(
        "pavucontrol - PulseAudio Volume Control\nvlc - multimedia player and streamer\n",
        &installed,
        10,
    );
    assert_eq!(hits.len(), 2);
    assert!(hits[0].installed);
    assert!(!hits[1].installed);

    assert_eq!(classify_drive_kind("sdb1", "usb", true, true, false), "usb");
    assert_eq!(classify_drive_kind("mmcblk0p1", "mmc", true, true, false), "sdcard");
    assert_eq!(classify_drive_kind("nvme0n1p2", "nvme", false, false, false), "nvme");
    assert_eq!(classify_drive_kind("sda2", "sata", false, false, false), "ssd");
    assert_eq!(classify_drive_kind("sda3", "sata", false, false, true), "hdd");

    let tmp_trash = std::env::temp_dir().join(format!("ankora-trash-test-{}", std::process::id()));
    let fdir = tmp_trash.join("files");
    let idir = tmp_trash.join("info");
    let _ = std::fs::create_dir_all(&fdir);
    let _ = std::fs::create_dir_all(&idir);
    let _ = std::fs::write(fdir.join("notlar.txt"), "1");
    assert_eq!(unique_trash_name(&fdir, &idir, "notlar.txt"), "notlar.txt.2");
    let _ = std::fs::remove_dir_all(&tmp_trash);

    assert_eq!(
        decode_file_uri_path("file:///tmp/my%20cover.png").as_deref(),
        Some("/tmp/my cover.png")
    );
    assert_eq!(
        resolve_mpris_art_url("https://example.com/cover.jpg"),
        "https://example.com/cover.jpg"
    );
    assert_eq!(resolve_mpris_art_url("javascript:alert(1)"), "");
    assert_eq!(resolve_mpris_art_url("file:///etc/shadow"), "");
}

#[test]
fn test_english_locale_resolution_xdg_and_taskbar_pins() {
    use crate::common::{resolve_language_from_sources, TaskbarPin};
    use crate::store::{
        parse_desktop_entry_str_for_lang, sanitize_taskbar_pins, toggle_taskbar_pin_list,
    };
    use std::path::Path;

    // Dil öncelik sırası: kullanıcı locale.env > ortam LANG > canlı cmdline > /etc/default/locale > varsayılan
    assert_eq!(
        resolve_language_from_sources(
            Some("LANG=en_US.UTF-8\nLANGUAGE=en_US:en\n"),
            Some("tr_TR.UTF-8"),
            Some("boot=live locales=tr_TR.UTF-8"),
            &["LANG=tr_TR.UTF-8\n"]
        ),
        "en_US.UTF-8"
    );
    assert_eq!(
        resolve_language_from_sources(
            None,
            None,
            Some("quiet boot=live locales=en_US.UTF-8 keyboard-layouts=us"),
            &["LANG=tr_TR.UTF-8\n"]
        ),
        "en_US.UTF-8"
    );
    assert_eq!(
        resolve_language_from_sources(None, None, None, &["LANG=en_US.UTF-8\n"]),
        "en_US.UTF-8"
    );
    assert_eq!(
        resolve_language_from_sources(Some("LANG=evil_XX.UTF-8\n"), None, None, &[]),
        "tr_TR.UTF-8"
    );

    // XDG .desktop ayrıştırma: İngilizce ve Türkçe ad/açıklama + StartupWMClass
    let inst_desktop = "\
[Desktop Entry]
Type=Application
Name=Ankora Linux'u Kur
Name[en]=Install Ankora Linux
Comment=Ankora Linux işletim sistemini diskinize kurun
Comment[en]=Install Ankora Linux to your disk
Exec=/usr/local/bin/ankora-calamares-launch
Icon=ayaz-de
StartupWMClass=calamares
";
    let en_app = parse_desktop_entry_str_for_lang(
        inst_desktop,
        Path::new("/usr/share/applications/ankora-install.desktop"),
        true,
        false,
        "en_US.UTF-8",
    )
    .expect("live installer must be visible in English");
    assert_eq!(en_app.name, "Install Ankora Linux");
    assert_eq!(en_app.comment, "Install Ankora Linux to your disk");
    assert_eq!(en_app.startup_wm_class, "calamares");

    let tr_app = parse_desktop_entry_str_for_lang(
        inst_desktop,
        Path::new("/usr/share/applications/ankora-install.desktop"),
        true,
        false,
        "tr_TR.UTF-8",
    )
    .expect("live installer must be visible in Turkish");
    assert_eq!(tr_app.name, "Ankora Linux'u Kur");

    // Görev çubuğu sabitleme temizliği, tekilleştirme ve ekle/kaldır davranışı
    let good_pin = TaskbarPin {
        id: "org.pulseaudio.pavucontrol".to_string(),
        name: "PulseAudio Volume Control".to_string(),
        exec: "pavucontrol".to_string(),
        icon: "multimedia-volume-control".to_string(),
        cat: "media".to_string(),
        deb: "pavucontrol".to_string(),
        flatpak: String::new(),
        desktop_file: "/usr/share/applications/org.pulseaudio.pavucontrol.desktop".to_string(),
        wm_class: "pavucontrol".to_string(),
        terminal: false,
    };
    let evil_pin = TaskbarPin {
        id: "../evil".to_string(),
        name: "Bad".to_string(),
        exec: "sh; rm -rf /".to_string(),
        icon: String::new(),
        cat: String::new(),
        deb: String::new(),
        flatpak: String::new(),
        desktop_file: String::new(),
        wm_class: String::new(),
        terminal: false,
    };
    let cleaned = sanitize_taskbar_pins(&[good_pin.clone(), good_pin.clone(), evil_pin.clone()]);
    assert_eq!(cleaned.len(), 1);
    assert_eq!(cleaned[0].id, "org.pulseaudio.pavucontrol");

    let after_add = toggle_taskbar_pin_list(&[], &good_pin).expect("pin add");
    assert_eq!(after_add.len(), 1);
    let after_remove = toggle_taskbar_pin_list(&after_add, &good_pin).expect("pin remove");
    assert!(after_remove.is_empty());
    assert!(toggle_taskbar_pin_list(&[], &evil_pin).is_err());
}

#[test]
fn test_eta_touchdrv_vendor_and_driver_allowlist() {
    use crate::hardware::is_allowed_driver_id;
    use crate::store::resolve_vendor_package;

    assert_eq!(
        resolve_vendor_package("eta-touchdrv"),
        Some(("eta-touchdrv", "eta-touchdrv"))
    );
    assert_eq!(
        resolve_vendor_package("brave"),
        Some(("brave", "brave-browser"))
    );
    assert_eq!(resolve_vendor_package("unknown;rm -rf /"), None);

    assert!(is_allowed_driver_id("eta-touchdrv"));
    assert!(is_allowed_driver_id("touch-modules"));
    assert!(!is_allowed_driver_id("eta-touchdrv;id"));
    assert!(is_valid_deb_package_name("eta-touchdrv"));
}

#[test]
fn test_spark_52_trash_codec_math_snap_and_capsules() {
    use crate::files::{
        eval_safe_math, match_system_actions, percent_decode_trash_path, percent_encode_trash_path,
    };
    use crate::webapps::is_valid_capsule_slug;
    use crate::wm::compute_snap_rect;

    // 1. FreeDesktop Trash RFC-2396 yol kodlama / çözme (boşluk, Türkçe UTF-8 ve %)
    let orig = "/home/ankora/Masaüstü/Rapor 50% (Final).pdf";
    let enc = percent_encode_trash_path(orig);
    assert!(!enc.contains(' '));
    assert!(enc.contains("%25"));
    assert_eq!(percent_decode_trash_path(&enc), orig);

    // 2. Güvenli Komut Merkezi aritmetik değerlendirici
    assert_eq!(eval_safe_math("(125 * 4) / 2"), Some("250".to_string()));
    assert_eq!(eval_safe_math("10 + 2.5 * 4"), Some("20".to_string()));
    assert_eq!(eval_safe_math("10 / 0"), None);
    assert_eq!(eval_safe_math("rm -rf /"), None);

    // 3. Doğal dil sistem eylem eşleştirme (TR + EN)
    let tr_hits = match_system_actions("gece modu");
    assert!(tr_hits.iter().any(|a| a.id == "night-light"));
    let en_hits = match_system_actions("time machine");
    assert!(en_hits.iter().any(|a| a.id == "time-machine"));

    // 4. Snap Layouts koordinat hesaplaması (yarım, çeyrek, üçlü sütun)
    assert_eq!(compute_snap_rect((0, 0, 1920, 1032), "left"), Some((0, 0, 960, 1032)));
    assert_eq!(compute_snap_rect((0, 0, 1920, 1032), "right"), Some((960, 0, 960, 1032)));
    assert_eq!(compute_snap_rect((0, 0, 1920, 1032), "center-third"), Some((640, 0, 640, 1032)));
    assert_eq!(compute_snap_rect((0, 0, 1920, 1032), "invalid-layout"), None);

    // 5. Windows Uygulama Kapsülü slug güvenlik doğrulaması
    assert!(is_valid_capsule_slug("notepad-plus-plus"));
    assert!(!is_valid_capsule_slug("../etc"));
    assert!(!is_valid_capsule_slug("app/evil"));

    // 6. Spark kod adı ayrıştırması
    let spark_raw = "ANKORA_VERSION=\"5.2.0\"\nANKORA_CODENAME=\"Spark\"\n";
    let parsed = parse_ankora_base_files_str(spark_raw, "test").expect("spark parse");
    assert_eq!(parsed.version, "5.2.0");
    assert_eq!(parsed.codename, "Spark");
    assert_eq!(parsed.pretty_name, "Ankora Linux 5.2.0 (Spark)");

    // 7. Ağ paylaşımı URI doğrulaması (SMB/SFTP/FTP)
    assert!(crate::files::is_safe_network_share_uri("smb://192.168.1.10/paylasim"));
    assert!(crate::files::is_safe_network_share_uri("sftp://user@nas.local:22/home"));
    assert!(crate::files::is_safe_network_share_uri("ftp://files.example.org/pub"));
    assert!(!crate::files::is_safe_network_share_uri("file:///etc/passwd"));
    assert!(!crate::files::is_safe_network_share_uri("javascript:alert(1)"));
    assert!(!crate::files::is_safe_network_share_uri("smb://-evil/share"));
    assert!(!crate::files::is_safe_network_share_uri("smb://host/share;id"));
    assert!(!crate::files::is_safe_network_share_uri("smb://host/share\n--flag"));
}
