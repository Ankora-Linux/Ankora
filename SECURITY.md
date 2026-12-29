# Ankora Linux (5.2.0 Spark & Debian 13 Hattı) & Ayaz DE: Güvenlik Mimarisi ve Tehdit Modeli (SECURITY.md)

Bu belge; yayımlanan kararlı **Ankora Linux 5.2.0 "Spark" (Devuan 6.0 Excalibur)** ile güncel `main` geliştirme dalındaki **Debian 13 (Trixie) + systemd** tabanı ve **Ayaz Desktop Environment (Ayaz DE, Tauri 2.0 + Rust + WebKitGTK 4.1)** için DevSecOps standartları, tehdit modeli (STRIDE), güvenlik sınırları ve güvenlik politikalarını tanımlar.

---

## 1. Güvenlik Tasarım İlkeleri

1. **En Az Ayrıcalık İlkesi (Principle of Least Privilege):** Canlı sistem ve kurulu sistem kullanıcılarına sınırsız `NOPASSWD` sudo yetkisi verilmez. `scripts/ankora-updater-sudoers` yalnızca dar kapsamlı güncelleme ve bakım komutlarına (`ayaz-update-helper --fetch-and-install https://github.com/Ankora-Linux/*`, `--check-and-apply`, `apt-update`, `apt-upgrade`, `mebcert`, `mebcert-remove`, `set-timezone *`, `set-keyboard *`, `set-language *`, `sync-ntp`, `drop-caches`, `suspend`, `ankora-doctor`, `ankora-ollama-install`, güç komutları) izin verir. Yerel `.deb` kurma/kaldırma (`install`, `remove`, `vendor`), USB yazdırma/biçimlendirme (`usb-flash`, `usb-format`) ve anlık görüntü (`snapshot-*`) işlemleri Polkit (`pkexec`) ile yönetici parolası gerektirir.
2. **Derinlemesine Savunma (Defense in Depth):** Tauri 2.0 capability izin modeli (`withGlobalTauri: false`), WebKitGTK sıkı CSP politikası (çıplak `https:` jokeri olmadan), `dragDropEnabled: false`, çalışma anı `bwrap` WebKit sandbox denetimi, yol kanonikleştirme, `ufw` güvenlik duvarı ve ikili/komut beyaz listeleri katmanlı olarak uygulanır.
3. **Doğrulanmış Dağıtım, Secure Boot ve Güvenli Varsayılanlar:** Açılışta root hesabı kilitlidir. Güncelleyicinin kullanıcı dosya sahneleme modu (`--stage`) kalıcı olarak kapatılmıştır; güncellemeler yalnızca `--fetch-and-install` modunda doğrudan root izole dizininde (`0700`) indirilir, SHA-256 + GitHub Releases özet doğrulaması ve `gpgv` imza denetimi (`/etc/ankora/require-gpg-signature` varlığında zorunlu) ile kurulur. Canlı ISO ve kurulum hattında `shim-signed` + `grub-efi-amd64-signed` UEFI Secure Boot desteği (`EFI/BOOT`, `EFI/debian`) ile Btrfs `/@` ve `/@home` yükseltme öncesi anlık görüntüleri (`ankora-pre-upgrade-snap.sh`) sunulur. `main` dalında `ufw.service` (`ENABLED=yes`, `default deny incoming`) hem chroot hem kurulum sonrası aşamada etkinleştirilir.

---

## 2. Tehdit Modellemesi (STRIDE)

| Tehdit Kategorisi (STRIDE) | Risk Senaryosu | Uygulanan Güvenlik Kontrolleri |
|---|---|---|
| **S - Spoofing (Kimlik Sahteciliği)** | Yerel veya harici kaynakların sahte güncelleme ya da yetkisiz IPC çağrısı tetiklemesi | `withGlobalTauri: false`, `protocol_4_endpoint` için `https://api.github.com/repos/Ankora-Linux/` sınırlandırması, `--fetch-and-install` URL regex zorunluluğu ve `gpgv` imza doğrulaması. |
| **T - Tampering (Bütünlük İhlali)** | Paket, ISO, kilit dosyası veya anahtar kasasının değiştirilmesi | `SHA256SUMS` + `.sha256` + GPG `.asc` imzaları, `vendor_helium()` için sabitlenmiş GPG parmak izi (`BE677C1989D35EAB2C5F26C9351601AD01D6378E`), `eta-touchdrv` `0.5.1` ve `eba-certs` sabitlenmiş SHA-256 denetimleri, `main` dalında resmi `debian-archive-keyring.gpg` (`5.2.0` kararlıda `devuan-keyring` GPG parmak izi) kontrolü, `shim-signed` Secure Boot ve PBKDF2-HMAC-SHA256 anahtar kasası. |
| **R - Repudiation (İnkar Edilebilirlik)** | Paket kurulumları ve sistem bakım işlemlerinin kayıtsız yürütülmesi | Yardımcı betikler (`ayaz-pkg-helper`, `ayaz-update-helper`, `ankora-boot-health`) işlemleri sistem günlüklerine ve `/var/log` kayıtlarına işler; başarısız `.deb` yükseltmelerinde otomatik geri dönüş (`rollback`) ve Btrfs anlık görüntüleri uygulanır. |
| **I - Information Disclosure (Bilgi Sızması)** | Hassas sistem dosyalarının (`/etc/shadow`, SSH anahtarları, vault dosyaları) veya gizli anahtarların sızması | `SENSITIVE_FILE_PATTERNS` kara listesi, `ALLOWED_CAT_FILES` telemetri beyaz listesi, `validate_non_system_path` (`.vault_secret`, `vault.enc`, `/etc/ankora/update-endpoint` erişim engeli), daraltılmış CSP ve CI hattında SHA-256 doğrulamalı Gitleaks taraması (`secret-scan.yml`). |
| **D - Denial of Service (Hizmet Engelleme)** | PIN kaba kuvvet saldırısı, bellek tükenmesi veya dahili diskin yanlışlıkla silinmesi | Kilit ekranında tüm doğrulama dallarında (`lock.hash`, `unix_chkpwd`, canlı oturum) üstel bekleme cezası (`LOCK_ATTEMPTS`), dosya okuma ve yürütme çıktı sınırları, `earlyoom` erken bellek koruması, `ankora-win-runner.sh` slug/sembolik bağ/kanonik yol (`readlink -f`) denetimi ve USB işlemlerinde `validate_usb_block_device` (`removable == 1` / `TRAN=usb`) zorunluluğu. |
| **E - Elevation of Privilege (Yetki Yükseltme)** | Sudoers, autostart/masaüstü girişleri veya çalıştırılabilir dosya yazımı ile root/kod çalıştırma | `--stage` kaldırması, wildcard sudoers temizliği, `write_text_file` betik/dotfile engeli, `set_file_permissions` çalıştırma biti engeli, `execute_desktop_program` otomatik `chmod +x` kaldırması ve `spark_compat` komutlarının mevcut beyaz liste yollarına delege edilmesi. |

---

## 3. Temel Güvenlik Mekanizmaları

### 3.1. WebKitGTK Sandbox, Tauri 2.0 IPC ve Alt Süreç İzolasyonu
- `scripts/xinitrc`, `scripts/ayaz-session` ve `src-tauri/src/main.rs` açılışta `bwrap --ro-bind / / /bin/true` ile unprivileged user namespace desteğini sınar; desteklenen çekirdeklerde WebKitGTK sandbox etkin tutulur. Yalnızca container/kısıtlı VM ortamlarında `WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1` fallback'i uygulanır.
- `src-tauri/tauri.conf.json` ve `src/index.html` aynı sıkı CSP politikasını uygular: `script-src 'self' file:`, `object-src 'none'`; `img-src`, `connect-src` ve `frame-src` yönergelerinde çıplak `https:` jokeri yoktur. `dragDropEnabled: false` varsayılan sürükle-bırak sızıntısını önler.
- `src-tauri/src/common.rs` içindeki `spawn_reaped` kabuğa özel bellek kısıtlarını temizleyerek kullanıcı uygulamalarını ve oyunları temiz ortamla başlatır; `spark_compat.rs` içindeki `run_system_doctor`, `launch_app` ve `read_text_file` mevcut sabit yol ve güvenli okuma/yürütme kontrollerini korur.

### 3.2. Güvenli Terminal Motoru (Terminal Whitelist Engine)
- **Kesin İzin Listesi (`EXACT_ALLOWED_COMMANDS`):** Yetkisiz kabuk komutlarını engeller; yalnızca onaylı sorgulara ve tek vuruşluk jetonlu bakım işlemlerine izin verilir.
- **Parametreli İzin Listesi (`ALLOWED_UTILITIES`):** `28` onaylı yardımcı ikili, kabuk metakarakterleri içermemek ve `SENSITIVE_FILE_PATTERNS`'e dokunmamak koşuluyla çalıştırılır.
- **Yasaklı İkili Kara Listesi (`FORBIDDEN_LAUNCH_BINARIES`):** `sudo`, `su`, `pkexec`, `dd`, `bash`, `sh`, `passwd`, `chmod`, `curl`, `wget` gibi ikililer doğrudan çalıştırılamaz.

### 3.3. Kasa (Credential Vault) Kriptografisi
- **Rastgelelik:** Anahtar ve tuz (salt) üretiminde CSPRNG (`/dev/urandom`) kullanılır.
- **Anahtar Türetimi (KDF):** RFC 2898 / RFC 8018 uyumlu `pbkdf2_hmac_sha256` ile ana türetimde `60_000` tur, oturum anahtarı türetiminde `10_000` tur kullanılır.
- **Depo Koruması:** Kasa dosyaları (`.vault_secret`, `vault.enc`) kullanıcı dosya API'lerinden yalıtılmıştır; AI ve Antigravity/BYOK sağlayıcı bilgileri `0600` izinle korunur.

### 3.4. Dosya Sistemi, Kapsül ve Yürütme Kısıtlamaları
- `validate_non_system_path`: `.vault_secret`, `vault.enc`, `/etc/ankora/update-endpoint`, `.config/autostart` ve `.local/share/applications` yollarını korur; kritik sistem dizinlerini ve `..` geçişlerini reddeder.
- `write_text_file`, `set_file_permissions` ve `set_file_executable`: `.sh`/`.py`/`.desktop`/dotfile yazımını ve dosya izinleriyle çalıştırma biti (`1/3/5/7`) eklenmesini engeller.
- `execute_desktop_program`: Dosyalara otomatik `chmod +x` vermez; yalnızca izinli `.desktop` kısayollarını ve gizli/`/tmp` dışı ELF `.AppImage` dosyalarını çalıştırır.
- `scripts/ankora-win-runner.sh`: `--capsule` ve `--remove-capsule` parametrelerinde `is_valid_slug` (`.` / `..` ve geçersiz karakter reddi), sembolik bağ (`-L`) reddi ve `readlink -f` kanonik önek doğrulaması uygular.

### 3.5. Çevre Birimi, Ağ ve Sürekli Güvenlik Denetimi
- `ayaz-pkg-helper.sh` içindeki `validate_usb_block_device`, `usb-flash` ve `usb-format` çağrılarında hedef diskin çıkarılabilir (`removable == 1`) veya USB taşıma (`TRAN == usb`) aygıtı olduğunu doğrular; dahili NVMe/SATA diskleri reddeder.
- Canlı QEMU 11.2.0 (`v5.2.0`) testinde dış ağa açık port **`0`** (`sshd` yok; yalnızca loopback `127.0.0.1:631` `cupsd` ve `127.0.0.1:323` `chronyd`) olarak doğrulanmıştır; `main` dalında `ufw.service` (`ENABLED=yes`, `default deny incoming`) etkinleştirilmiştir.
- CI hattında her commit ve PR üzerinde `cargo audit`, `npm audit --audit-level=high` ve SHA-256 doğrulamalı Gitleaks v8.24.3 gizli bilgi taraması (`.github/workflows/secret-scan.yml`, `.gitleaks.toml`) çalıştırılır.

---

## 4. Güvenlik Açığı Bildirimi (Vulnerability Disclosure)

Ankora Linux projesinde tespit ettiğiniz güvenlik açıklarını lütfen herkese açık bir sorun kaydı (issue) olarak açmak yerine:
- **E-posta:** `linuxankora@gmail.com` veya proje yöneticisine doğrudan iletiniz.
- Raporunuzda etkilenen bileşeni, yeniden üretim adımlarını (PoC) ve mümkünse önerilen yamayı belirtiniz.
- Güvenlik açıkları sorumlu bildirim (coordinated disclosure) ilkelerine uygun olarak incelenir ve 48 saat içinde yanıtlanır.
