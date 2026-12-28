use base64::Engine;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(target_os = "linux")]
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use crate::common::*;
#[cfg(target_os = "linux")]
use crate::wm::{is_ayaz_wmctrl_entry, raise_ayaz_window};

static PRIVATE_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Hassas dosyaları sembolik bağ izlemeden ve Unix'te 0600 izinle atomik olarak yazar.
pub(crate) fn write_private_file(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(
                "Güvenlik Hatası: Sembolik bağ üzerine hassas dosya yazılamaz.".to_string(),
            );
        }
    }
    let parent = path
        .parent()
        .ok_or_else(|| "Geçersiz dosya yolu.".to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("Hedef dizin oluşturulamadı: {}", e))?;

    let seq = PRIVATE_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp_name = format!(".ankora-priv-{}-{}-{}.tmp", std::process::id(), nanos, seq);
    let tmp_path = parent.join(tmp_name);

    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }

    let mut file = opts
        .open(&tmp_path)
        .map_err(|e| format!("Geçici güvenli dosya oluşturulamadı: {}", e))?;
    if let Err(e) = file.write_all(data) {
        drop(file);
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Hassas dosya yazılamadı: {}", e));
    }
    let _ = file.sync_all();
    drop(file);

    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Hassas dosya hedefe taşınamadı: {}", e));
    }
    Ok(())
}

pub(crate) fn validate_lock_file_integrity(path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("Kilit dosyası okunamadı: {}", e))?;
    if meta.file_type().is_symlink() {
        return Err(
            "Güvenlik Hatası: Sembolik bağ üzerinden kilit dosyası kabul edilmez.".to_string(),
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() > 1 {
            return Err(
                "Güvenlik Hatası: Kilit dosyası çoklu bağlantıya (hard link) sahip, erişim reddedildi."
                    .to_string(),
            );
        }
    }
    Ok(())
}

fn get_credentials_path() -> PathBuf {
    get_ankora_config_dir().join("credentials.dat")
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Standart RFC 2104 HMAC-SHA256 Gerçekleştirmesi
fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        let hash = Sha256::digest(key);
        k[..32].copy_from_slice(&hash);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Sha256::new();
    inner.update(&ipad);
    inner.update(message);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(&opad);
    outer.update(&inner_hash);
    let result = outer.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&result);
    out
}

pub(crate) fn fill_secure_random_bytes(buf: &mut [u8]) {
    #[cfg(unix)]
    {
        if let Ok(mut f) = fs::File::open("/dev/urandom") {
            if f.read_exact(buf).is_ok() {
                return;
            }
        }
        if let Ok(mut f) = fs::File::open("/dev/random") {
            if f.read_exact(buf).is_ok() {
                return;
            }
        }
        panic!("Güvenli rastgelelik kaynağı (/dev/urandom, /dev/random) okunamadı; işlem güvenlik gerekçesiyle durduruldu.");
    }
    #[cfg(not(unix))]
    {
        let _ = buf;
        panic!("Bu platformda güvenli CSPRNG kaynağı tanımlı değil; işlem güvenlik gerekçesiyle durduruldu.");
    }
}

/// RFC 2898 / RFC 8018 PBKDF2-HMAC-SHA256 Anahtar Türetim Fonksiyonu (Key Derivation Function)
pub(crate) fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut initial = salt.to_vec();
    initial.extend_from_slice(&1u32.to_be_bytes());
    let mut u = hmac_sha256(password, &initial);
    let mut f = u;
    for _ in 1..iterations {
        u = hmac_sha256(password, &u);
        for i in 0..32 {
            f[i] ^= u[i];
        }
    }
    f
}

fn get_machine_key() -> [u8; 32] {
    // 1. Kullanıcıya özel CSPRNG gizli anahtar dosyası (~/.config/ankora/.vault_secret, 0600)
    let secret_path = get_ankora_config_dir().join(".vault_secret");
    let mut user_secret = [0u8; 32];
    let mut loaded = false;

    if secret_path.exists() {
        if let Ok(bytes) = fs::read(&secret_path) {
            if bytes.len() >= 32 {
                user_secret.copy_from_slice(&bytes[..32]);
                loaded = true;
            }
        }
    }

    if !loaded {
        fill_secure_random_bytes(&mut user_secret);
        let _ = write_private_file(&secret_path, &user_secret);
    }

    // 2. Makine kimliği + Kullanıcı adı + Gizli anahtar ile PBKDF2-HMAC-SHA256 türetimi (60.000 tur)
    let mut seed = Vec::new();
    seed.extend_from_slice(&user_secret);
    if let Ok(id) = fs::read_to_string("/etc/machine-id") {
        seed.extend_from_slice(id.trim().as_bytes());
    } else if let Ok(id) = fs::read_to_string("/var/lib/dbus/machine-id") {
        seed.extend_from_slice(id.trim().as_bytes());
    }
    if let Ok(host) = fs::read_to_string("/etc/hostname") {
        seed.extend_from_slice(host.trim().as_bytes());
    }
    if let Ok(user) = std::env::var("USER") {
        seed.extend_from_slice(user.as_bytes());
    } else if let Ok(user) = std::env::var("USERNAME") {
        seed.extend_from_slice(user.as_bytes());
    }
    seed.extend_from_slice(b"ankora-os-ayaz-credential-vault-salt-v3");

    pbkdf2_hmac_sha256(&user_secret, &seed, 60_000)
}

pub(crate) fn encrypt_vault_payload(plaintext: &[u8]) -> Vec<u8> {
    let master_key = get_machine_key();
    let mut salt = [0u8; 16];
    fill_secure_random_bytes(&mut salt);

    // PBKDF2 ile oturum anahtarları türetimi (10.000 tur)
    let session_key = pbkdf2_hmac_sha256(&master_key, &salt, 10_000);
    let mac_key = hmac_sha256(&session_key, b"ANKORA_VAULT_HMAC_KEY_V2");
    let enc_key = hmac_sha256(&session_key, b"ANKORA_VAULT_ENC_KEY_V2");

    let mut ciphertext = Vec::with_capacity(plaintext.len());
    let mut block_idx = 0u64;
    for chunk in plaintext.chunks(32) {
        let mut b_hasher = Sha256::new();
        b_hasher.update(&enc_key);
        b_hasher.update(&block_idx.to_le_bytes());
        let stream_block = b_hasher.finalize();
        for (p_byte, s_byte) in chunk.iter().zip(stream_block.iter()) {
            ciphertext.push(p_byte ^ s_byte);
        }
        block_idx += 1;
    }

    // Encrypt-then-MAC: Salt + Ciphertext üzerinde HMAC-SHA256
    let mut mac_msg = salt.to_vec();
    mac_msg.extend_from_slice(&ciphertext);
    let mac = hmac_sha256(&mac_key, &mac_msg);

    let mut out = Vec::with_capacity(16 + 16 + 32 + ciphertext.len());
    out.extend_from_slice(b"ANKORA_VAULT_V2\n");
    out.extend_from_slice(&salt);
    out.extend_from_slice(&mac);
    out.extend_from_slice(&ciphertext);
    out
}

pub(crate) fn decrypt_vault_payload(data: &[u8]) -> Option<Vec<u8>> {
    let magic = b"ANKORA_VAULT_V2\n";
    if data.len() < magic.len() + 16 + 32 || &data[..magic.len()] != magic {
        return None;
    }
    let offset = magic.len();
    let salt = &data[offset..offset + 16];
    let expected_mac = &data[offset + 16..offset + 48];
    let ciphertext = &data[offset + 48..];

    let master_key = get_machine_key();

    // 1. Yeni PBKDF2 türetimli doğrulama ve çözme
    let session_key = pbkdf2_hmac_sha256(&master_key, salt, 10_000);
    let mac_key = hmac_sha256(&session_key, b"ANKORA_VAULT_HMAC_KEY_V2");
    let enc_key = hmac_sha256(&session_key, b"ANKORA_VAULT_ENC_KEY_V2");

    let mut mac_msg = salt.to_vec();
    mac_msg.extend_from_slice(ciphertext);
    let computed_mac = hmac_sha256(&mac_key, &mac_msg);

    if constant_time_eq(&computed_mac, expected_mac) {
        let mut plaintext = Vec::with_capacity(ciphertext.len());
        let mut block_idx = 0u64;
        for chunk in ciphertext.chunks(32) {
            let mut b_hasher = Sha256::new();
            b_hasher.update(&enc_key);
            b_hasher.update(&block_idx.to_le_bytes());
            let stream_block = b_hasher.finalize();
            for (c_byte, s_byte) in chunk.iter().zip(stream_block.iter()) {
                plaintext.push(c_byte ^ s_byte);
            }
            block_idx += 1;
        }
        return Some(plaintext);
    }

    // 2. Geriye dönük uyumluluk: Eski tek-tur türetimli format desteği
    let mut k_hasher = Sha256::new();
    k_hasher.update(&master_key);
    k_hasher.update(salt);
    let legacy_session_key = k_hasher.finalize();
    let legacy_computed_mac = hmac_sha256(&legacy_session_key, ciphertext);

    if constant_time_eq(&legacy_computed_mac, expected_mac) {
        let mut plaintext = Vec::with_capacity(ciphertext.len());
        let mut block_idx = 0u64;
        for chunk in ciphertext.chunks(32) {
            let mut b_hasher = Sha256::new();
            b_hasher.update(&legacy_session_key);
            b_hasher.update(&block_idx.to_le_bytes());
            let stream_block = b_hasher.finalize();
            for (c_byte, s_byte) in chunk.iter().zip(stream_block.iter()) {
                plaintext.push(c_byte ^ s_byte);
            }
            block_idx += 1;
        }
        return Some(plaintext);
    }

    None
}

pub(crate) fn load_credentials() -> std::collections::HashMap<String, String> {
    let path = get_credentials_path();
    if let Ok(data) = fs::read(&path) {
        // 1. Yeni şifreli formatı çöz
        if let Some(decrypted) = decrypt_vault_payload(&data) {
            if let Ok(map) =
                serde_json::from_slice::<std::collections::HashMap<String, String>>(&decrypted)
            {
                return map;
            }
        }
        // 2. Eski Base64 formatı varsa çöz ve güvenli formata otomatik terfi et
        if let Ok(decoded) = base64::engine::general_purpose::STANDARD.decode(&data) {
            if let Ok(map) =
                serde_json::from_slice::<std::collections::HashMap<String, String>>(&decoded)
            {
                let _ = save_credentials(&map);
                return map;
            }
        }
    }
    std::collections::HashMap::new()
}

fn save_credentials(map: &std::collections::HashMap<String, String>) -> Result<(), String> {
    let path = get_credentials_path();
    let json_bytes = serde_json::to_vec(map).map_err(|e| e.to_string())?;
    let encrypted = encrypt_vault_payload(&json_bytes);
    write_private_file(&path, &encrypted)
}

#[tauri::command]
pub fn save_ai_credential(provider: String, api_key: String) -> Result<(), String> {
    let clean_prov = provider.trim().to_lowercase();
    let clean_key = api_key.trim().to_string();
    let mut map = load_credentials();
    if clean_key.is_empty() {
        map.remove(&clean_prov);
    } else {
        map.insert(clean_prov, clean_key);
    }
    save_credentials(&map)
}

#[tauri::command]
pub fn has_ai_credential(provider: String) -> Result<bool, String> {
    let clean_prov = provider.trim().to_lowercase();
    let map = load_credentials();
    Ok(map.get(&clean_prov).map(|k| !k.is_empty()).unwrap_or(false))
}

#[tauri::command]
pub fn delete_ai_credential(provider: String) -> Result<(), String> {
    let clean_prov = provider.trim().to_lowercase();
    let mut map = load_credentials();
    map.remove(&clean_prov);
    save_credentials(&map)
}

fn get_lock_hash_path() -> PathBuf {
    let var_path = PathBuf::from("/var/lib/ankora/lock.hash");
    let cfg_path = get_ankora_config_dir().join("lock.hash");
    if var_path.exists() {
        return var_path;
    }
    if cfg_path.exists() {
        return cfg_path;
    }
    let var_dir = Path::new("/var/lib/ankora");
    if var_dir.is_dir() {
        let probe = var_dir.join(format!(".lock_probe_{}", std::process::id()));
        if fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)
            .is_ok()
        {
            let _ = fs::remove_file(&probe);
            return var_path;
        }
    }
    cfg_path
}

static LOCK_ATTEMPTS: Mutex<(u32, Option<Instant>)> = Mutex::new((0, None));

pub(crate) static SESSION_UNLOCK_PERMITTED_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);

fn get_lock_active_path() -> PathBuf {
    get_ankora_config_dir().join("lock.active")
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LockContextInfo {
    pub username: String,
    pub full_name: String,
    pub hostname: String,
    pub pin_configured: bool,
    pub system_password_supported: bool,
    pub is_live: bool,
}

fn is_installed_system() -> bool {
    Path::new("/etc/ankora/installed").is_file()
}

fn find_unix_chkpwd() -> Option<&'static Path> {
    for candidate in ["/sbin/unix_chkpwd", "/usr/sbin/unix_chkpwd"] {
        let p = Path::new(candidate);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn is_valid_posix_username(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

fn parse_real_uid_from_proc_status(status_text: &str) -> Option<u32> {
    for line in status_text.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            if let Some(first) = rest.split_whitespace().next() {
                if let Ok(uid) = first.parse::<u32>() {
                    return Some(uid);
                }
            }
        }
    }
    None
}

fn parse_passwd_entry_for_uid(passwd_text: &str, uid: u32) -> Option<(String, String)> {
    for line in passwd_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = trimmed.split(':').collect();
        if fields.len() < 5 {
            continue;
        }
        if fields[2].parse::<u32>().ok() == Some(uid) {
            let username = fields[0].trim().to_string();
            let gecos_name = fields[4].split(',').next().unwrap_or("").trim();
            let full_name = if gecos_name.is_empty() {
                username.clone()
            } else {
                gecos_name.to_string()
            };
            return Some((username, full_name));
        }
    }
    None
}

fn parse_passwd_entry_for_name(passwd_text: &str, target_user: &str) -> Option<String> {
    for line in passwd_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = trimmed.split(':').collect();
        if fields.len() < 5 {
            continue;
        }
        if fields[0].trim() == target_user {
            let gecos_name = fields[4].split(',').next().unwrap_or("").trim();
            if !gecos_name.is_empty() {
                return Some(gecos_name.to_string());
            }
        }
    }
    None
}

fn resolve_current_user_identity() -> (String, String) {
    if let (Ok(status_text), Ok(passwd_text)) = (
        fs::read_to_string("/proc/self/status"),
        fs::read_to_string("/etc/passwd"),
    ) {
        if let Some(uid) = parse_real_uid_from_proc_status(&status_text) {
            if let Some(identity) = parse_passwd_entry_for_uid(&passwd_text, uid) {
                return identity;
            }
        }
    }

    let username = std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "ankora".to_string());

    let full_name = fs::read_to_string("/etc/passwd")
        .ok()
        .and_then(|txt| parse_passwd_entry_for_name(&txt, &username))
        .unwrap_or_else(|| username.clone());

    (username, full_name)
}

fn resolve_system_hostname() -> String {
    if let Ok(raw) = fs::read_to_string("/etc/hostname") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "ankora".to_string())
}

fn verify_linux_system_password(username: &str, password: &str) -> Result<bool, String> {
    if password.is_empty() || password.contains('\0') || !is_valid_posix_username(username) {
        return Ok(false);
    }
    #[cfg(target_os = "linux")]
    {
        let chkpwd = match find_unix_chkpwd() {
            Some(p) => p,
            None => return Ok(false),
        };
        let mut child = Command::new(chkpwd)
            .args([username, "nonull"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Sistem parola doğrulayıcısı başlatılamadı: {}", e))?;

        if let Some(mut stdin) = child.stdin.take() {
            let mut payload = Vec::with_capacity(password.len() + 1);
            payload.extend_from_slice(password.as_bytes());
            payload.push(0u8);
            let _ = stdin.write_all(&payload);
            let _ = stdin.flush();
            payload.fill(0);
        }

        let status = child
            .wait()
            .map_err(|e| format!("Sistem parola doğrulama sonucu okunamadı: {}", e))?;
        Ok(status.success())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (username, password);
        Ok(false)
    }
}

pub(crate) fn is_session_locked_internal() -> bool {
    get_lock_active_path().exists()
}

#[tauri::command]
pub fn get_lock_context() -> Result<LockContextInfo, String> {
    let (username, full_name) = resolve_current_user_identity();
    let hostname = resolve_system_hostname();
    let pin_configured = is_lock_configured().unwrap_or(false);
    let is_live = !is_installed_system();
    let system_password_supported =
        cfg!(target_os = "linux") && !is_live && find_unix_chkpwd().is_some();

    Ok(LockContextInfo {
        username,
        full_name,
        hostname,
        pin_configured,
        system_password_supported,
        is_live,
    })
}

pub(crate) fn compute_salted_pin_hash(salt: &[u8], pin: &str) -> [u8; 32] {
    let mut state = salt.to_vec();
    state.extend_from_slice(pin.as_bytes());

    let mut current_hash = Sha256::digest(&state);
    // 50,000 tur iterative SHA-256 PBKDF2 zorluğu
    for i in 0..50_000u32 {
        let mut h = Sha256::new();
        h.update(&current_hash);
        h.update(salt);
        h.update(&i.to_le_bytes());
        current_hash = h.finalize();
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&current_hash);
    out
}

#[tauri::command]
pub fn is_lock_configured() -> Result<bool, String> {
    let path = get_lock_hash_path();
    if fs::symlink_metadata(&path).is_err() {
        return Ok(false);
    }
    validate_lock_file_integrity(&path)?;
    let data = fs::read(&path).map_err(|e| e.to_string())?;
    if data.len() < 48 {
        return Err(
            "Güvenlik Hatası: Kilit dosyası bozulmuş veya geçersiz boyutta (48 bayttan kısa)."
                .to_string(),
        );
    }
    Ok(true)
}

#[tauri::command]
pub fn set_lock_credentials(current_pin: Option<String>, new_pin: String) -> Result<(), String> {
    let clean_new = new_pin.trim();
    if clean_new.len() < 4 {
        return Err("Yeni PIN veya parola en az 4 karakter olmalıdır.".to_string());
    }
    if is_session_locked_internal() {
        return Err("Oturum kilitliyken kilit parolası değiştirilemez.".to_string());
    }

    let is_configured = is_lock_configured()?;
    if is_configured {
        let cur = current_pin.unwrap_or_default();
        if !verify_lock_credentials(cur)? {
            return Err("Mevcut PIN hatalı, değişiklik uygulanmadı.".to_string());
        }
    }

    let mut salt = [0u8; 16];
    fill_secure_random_bytes(&mut salt);

    let hash = compute_salted_pin_hash(&salt, clean_new);

    let path = get_lock_hash_path();
    let mut out = Vec::with_capacity(48);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&hash);
    if let Err(e) = write_private_file(&path, &out) {
        let fallback_path = get_ankora_config_dir().join("lock.hash");
        write_private_file(&fallback_path, &out)
            .map_err(|e2| format!("Kilit dosyası yazılamadı: {} / {}", e, e2))?;
    }

    if let Ok(mut lock) = LOCK_ATTEMPTS.lock() {
        lock.0 = 0;
        lock.1 = None;
    }

    Ok(())
}

#[tauri::command]
pub fn verify_lock_credentials(pin: String) -> Result<bool, String> {
    if let Ok(lock) = LOCK_ATTEMPTS.lock() {
        if let Some(cooldown) = lock.1 {
            let elapsed = cooldown.elapsed();
            // Üstel bekleme: 2^(deneme-2) saniye, en fazla 300 saniye
            let penalty_duration = if lock.0 >= 3 {
                let exp = (lock.0 as u32).saturating_sub(2);
                // checked_pow: 64. denemeden sonra 2^64 taşar ve bekleme kalkmasın
                let secs = 2u64.checked_pow(exp).unwrap_or(3600).min(300);
                Duration::from_secs(secs)
            } else {
                Duration::from_secs(0)
            };
            if elapsed < penalty_duration {
                let remaining = (penalty_duration - elapsed).as_secs();
                return Err(format!(
                    "Çok fazla hatalı deneme yapıldı. {} saniye sonra tekrar deneyin.",
                    remaining + 1
                ));
            }
        }
    }

    let path = get_lock_hash_path();
    let is_valid = if fs::symlink_metadata(&path).is_ok() {
        validate_lock_file_integrity(&path)?;

        let data = fs::read(&path).map_err(|e| e.to_string())?;
        if data.len() < 48 {
            return Err("Güvenlik Hatası: Kilit verisi bozulmuş veya eksik.".to_string());
        }

        let salt = &data[..16];
        let expected_hash = &data[16..48];
        let computed_hash = compute_salted_pin_hash(salt, pin.trim());

        let mut diff = 0u8;
        for (a, b) in computed_hash.iter().zip(expected_hash.iter()) {
            diff |= a ^ b;
        }
        diff == 0
    } else if cfg!(target_os = "linux") && is_installed_system() && find_unix_chkpwd().is_some() {
        let (real_user, _) = resolve_current_user_identity();
        verify_linux_system_password(&real_user, &pin)?
    } else {
        !is_installed_system()
    };

    if let Ok(mut lock) = LOCK_ATTEMPTS.lock() {
        if is_valid {
            lock.0 = 0;
            lock.1 = None;
            let _ = fs::remove_file(get_lock_active_path());
            if let Ok(mut auth) = SESSION_UNLOCK_PERMITTED_UNTIL.lock() {
                *auth = Some(Instant::now() + Duration::from_secs(30));
            }
        } else {
            lock.0 += 1;
            lock.1 = Some(Instant::now());
        }
    }

    Ok(is_valid)
}

#[tauri::command]
pub fn is_session_locked() -> Result<bool, String> {
    Ok(is_session_locked_internal())
}

#[tauri::command]
pub fn engage_session_lock() -> Result<bool, String> {
    let pin_configured = is_lock_configured()?;
    let is_live = !is_installed_system();
    let system_password_supported =
        cfg!(target_os = "linux") && !is_live && find_unix_chkpwd().is_some();
    if !(pin_configured || system_password_supported || is_live) {
        return Ok(false);
    }
    if let Ok(mut auth) = SESSION_UNLOCK_PERMITTED_UNTIL.lock() {
        *auth = None;
    }
    let active_path = get_lock_active_path();
    write_private_file(&active_path, b"1")
        .map_err(|e| format!("Kilit oturum işareti yazılamadı: {}", e))?;
    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = Command::new("wmctrl").args(["-l", "-x"]).output() {
            if out.status.success() {
                for line in String::from_utf8_lossy(&out.stdout).lines() {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() < 4 || !is_valid_x11_window_id(parts[0]) {
                        continue;
                    }
                    let wm_class = parts[2].to_lowercase();
                    let title = if parts.len() >= 5 {
                        parts[4..].join(" ").to_lowercase()
                    } else {
                        String::new()
                    };
                    if is_ayaz_wmctrl_entry(&wm_class, &title) {
                        continue;
                    }
                    let _ = Command::new("wmctrl")
                        .args(["-i", "-r", parts[0], "-b", "remove,fullscreen,above"])
                        .output();
                }
            }
        }
        raise_ayaz_window();
    }
    Ok(true)
}

#[tauri::command]
pub fn lock_with_lightdm() -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    {
        let lightdm_active = std::env::var("XDG_SEAT_PATH")
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
            || Path::new("/run/lightdm.pid").exists()
            || Command::new("pgrep")
                .args(["-x", "lightdm"])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
        if !lightdm_active {
            return Ok(false);
        }
        if Path::new("/usr/bin/light-locker-command").is_file() {
            if let Ok(s) = Command::new("/usr/bin/light-locker-command")
                .arg("-l")
                .status()
            {
                if s.success() {
                    return Ok(true);
                }
            }
        }
        if let Ok(s) = Command::new("dm-tool").arg("lock").status() {
            if s.success() {
                return Ok(true);
            }
        }
        if let Ok(s) = Command::new("dm-tool").arg("switch-to-greeter").status() {
            if s.success() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    #[cfg(not(target_os = "linux"))]
    {
        Ok(false)
    }
}

#[tauri::command]
pub fn lock_x11_session() -> Result<String, String> {
    if let Ok(mut auth) = SESSION_UNLOCK_PERMITTED_UNTIL.lock() {
        *auth = None;
    }
    #[cfg(target_os = "linux")]
    {
        let xtrlock_path = Path::new("/usr/bin/xtrlock");
        if xtrlock_path.exists() {
            let mut cmd = Command::new("/usr/bin/xtrlock");
            cmd.arg("-b");
            match spawn_reaped(&mut cmd) {
                Ok(_) => Ok("X11 xtrlock oturumu kilitlendi.".to_string()),
                Err(e) => Err(format!("xtrlock başlatılamadı: {}", e)),
            }
        } else {
            Ok("xtrlock bulunamadı; kiosk UI kilit ekranı devrede.".to_string())
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        Ok("Geliştirme ortamında kilit ekranı arayüz modu aktif.".to_string())
    }
}

/// Kilit açıldığında xtrlock sonlandırılır: süreç canlı kalırsa imleç kilit
/// simgesinde kalır ve masaüstünde hiçbir yere tıklanamaz.
/// H1: Yetkisiz çağrı engeli: Kilit yapılandırılmışsa, kilit açma ancak geçerli
/// PIN doğrulamasından sonraki 30 saniye içinde yapılabilir (tek kullanımlık yetki).
#[tauri::command]
pub fn unlock_x11_session() -> Result<String, String> {
    let requires_auth = get_lock_hash_path().exists()
        || (cfg!(target_os = "linux") && is_installed_system() && find_unix_chkpwd().is_some());
    if requires_auth {
        let is_auth = SESSION_UNLOCK_PERMITTED_UNTIL
            .lock()
            .ok()
            .and_then(|mut guard| {
                if let Some(valid_until) = *guard {
                    if Instant::now() <= valid_until {
                        *guard = None; // Tek kullanımlık token: kilit açıldıktan sonra sıfırlanır
                        return Some(true);
                    }
                }
                None
            })
            .unwrap_or(false);

        if !is_auth {
            return Err("Güvenlik İlkesi İhlali: Kilit açma yetkisi yok veya süresi doldu. Lütfen önce kimlik doğrulayın.".to_string());
        }
    }
    let _ = fs::remove_file(get_lock_active_path());

    #[cfg(target_os = "linux")]
    {
        let status = Command::new("pkill").args(["-x", "xtrlock"]).status();
        match status {
            Ok(s) if s.success() => Ok("X11 kilidi açıldı (xtrlock sonlandırıldı).".to_string()),
            Ok(_) => Ok("Çalışan xtrlock süreci yoktu; X11 kilidi zaten açıktı.".to_string()),
            Err(e) => Err(format!("X11 kilidi açılamadı: {}", e)),
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        Ok("Geliştirme ortamında kilit ekranı arayüz modu aktif.".to_string())
    }
}

#[cfg(test)]
mod lock_context_tests {
    use super::*;

    #[test]
    fn parse_uid_and_passwd_extracts_real_user_and_gecos() {
        let status = "Name:\tayaz-de\nUid:\t1000\t1000\t1000\t1000\nGid:\t1000\t1000\t1000\t1000\n";
        assert_eq!(parse_real_uid_from_proc_status(status), Some(1000));

        let passwd = "root:x:0:0:root:/root:/bin/bash\n\
                      pars:x:1000:1000:Pars Ozkan,101,,:/home/pars:/bin/bash\n\
                      live:x:1001:1001::/home/live:/bin/bash\n";
        assert_eq!(
            parse_passwd_entry_for_uid(passwd, 1000),
            Some(("pars".to_string(), "Pars Ozkan".to_string()))
        );
        assert_eq!(
            parse_passwd_entry_for_uid(passwd, 1001),
            Some(("live".to_string(), "live".to_string()))
        );
        assert_eq!(parse_passwd_entry_for_uid(passwd, 9999), None);
    }

    #[test]
    fn verify_linux_password_rejects_empty_nul_and_bad_username() {
        assert!(!verify_linux_system_password("pars", "").unwrap());
        assert!(!verify_linux_system_password("pars", "abc\0def").unwrap());
        assert!(!verify_linux_system_password("-bad", "secret").unwrap());
        assert!(!verify_linux_system_password("bad;user", "secret").unwrap());
        assert!(!verify_linux_system_password("", "secret").unwrap());
    }

    #[test]
    fn get_lock_context_populates_identity_fields() {
        let ctx = get_lock_context().expect("get_lock_context should succeed");
        assert!(!ctx.username.is_empty());
        assert!(!ctx.full_name.is_empty());
        assert!(!ctx.hostname.is_empty());
        if ctx.is_live {
            assert!(!ctx.system_password_supported);
        }
    }
}
