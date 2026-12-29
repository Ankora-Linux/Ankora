# Ankora Linux: Sürüm Notları


## [Unreleased] - 5.2 (Debian 13 Trixie + systemd Geliştirme Hattı)

### Taban Geçişi, Kilit Ekranı, Yüz 5 Kıyı ve Ön Sürüm Yayını
- **Debian 13 (Trixie) ve `systemd` Altyapısı (`#85`, `#86`, `#88`):** `01-debootstrap.sh`, `02-chroot-setup.sh`, `02b-core-tuning.sh`, `04-squashfs-iso.sh`, Calamares (`machineid.conf` `systemd: true`) ve Rust çekirdek modülleri (`system.rs`, `installer.rs`, `store.rs`, `ai.rs`, `hardware.rs`) `deb.debian.org` (`trixie`), `debian-archive-keyring`, `systemd`, `systemd-sysv`, `libpam-systemd` ve `live-config-systemd` yapısına geçirildi. Tek kaynak `ankora-zram.service` (`zramswap.service` maskeli) ve `ufw.service` (`ENABLED=yes`, `default deny incoming`) etkinleştirildi; Calamares tarayıcı betiği `.deb`/`.exe` MIME ilişkilerini koruyacak biçimde idempotent yapıldı.
- **Yüz 5 Kıyı, Çoklu Monitör, USB Deposu ve `RamOptimizer` (`#81`, `#82`, `#84`, `#87`):** Modüler `display.rs` (`display-manager.js`) ve olay tabanlı `storage.rs` (`drive-store.js`), Yüz 5 Kıyı (`kiyi-shelf`) rafı, `src/js/ram-optimizer.js` modülü, CSS `@layer` (`kiyi`, `surfaces`, `overrides`) katmanlaması ve görünür metinlerin Debian 13 / `systemd` uyumu tamamlandı.
- **ChromeOS Flex Kilit Ekranı, `unix_chkpwd` ve LightDM Cilası (`#88`, `#89`, `#90`):** Tam ekran duvar kâğıdı, tek perde `blur(10px)` (`!important` yok), durum hapları ve 3 güç düğmesiyle yenilenen `#screen-lock` (`src/css/lock-screen.css`) eklendi. Rust tarafında `get_lock_context`, `get_default_browser_info` ve tüm dallarda `LOCK_ATTEMPTS` üstel beklemesini koruyan kabuksuz `unix_chkpwd` kilit doğrulaması (`236` IPC komutu) eklendi; CSP içindeki `pkginfo.devuan.org` kalıntısı temizlendi ve yeni regresyon kapıları (`tests/test_debian13_systemd_ram_gates.py`, `tests/test_iso_usb_multimonitor_gates.py`, `tests/test_x11_openbox_smoke.py`) eklendi.
- **Deneysel `5.2 (Debian)` Ön Sürüm Koruması (`.github/workflows/build-iso.yml`, `#91`):** `-` içeren etiketler (`v5.2.0-debian` gibi) kararlı `Latest` (`v5.2.0`) sürümünü ve web sitesini bozmaması için otomatik `prerelease: true` ile yayımlanır (`-debian` etiketleri `Ankora Linux 5.2 (Debian)` başlığını alır).
- **Doğrulama Durumu:** CI kapıları yeşil geçmektedir; canlı Debian 13 ISO derlemesi ve `<= 600 MB` hedefi için QEMU RAM ölçümü henüz tamamlanmamıştır.


## [5.2.0] - 2026-12-26

### Spark: Düşük Bellek Motoru, Yeni Kabuk Araçları, UEFI Secure Boot ve Btrfs Zaman Makinesi
- **Performans Kayıpsız Düşük RAM Motoru (`src-tauri/src/memory.rs`, `common.rs`, `scripts/iso-stages/02b-core-tuning.sh`, `scripts/ayaz-session`, `scripts/xinitrc`):** WebKitGTK 4.1 C API üzerinden fiziksel belleğe uyarlanabilir `WebKitMemoryPressureSettings` (160/220/300/384 MB, `kill_threshold=0.0`) ve `WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER` önbellek modeli eklendi. Açılış tahsisleri oturduktan sonra tek seferlik `malloc_trim(0)` (`t=15s`, `t=45s`), Linux 6.12 `transparent_hugepage=madvise`, `MGLRU`, uyarlanabilir `min_free_kbytes`, `vm.vfs_cache_pressure=100`, `lxpolkit` için `GDK_GL=disable` ve boşta `ModemManager`/`speech-dispatcher` temizliği devreye alındı. Kabuk kısıtları `spawn_reaped` içinde yalnızca AyazDE ile sınırlandırıldı; kullanıcı uygulamaları ve oyunlar tam Mesa/glibc/GVFS varsayılanlarıyla ve 4 GB üstü cihazlarda açık `JSC_useDFGJIT` ile çalışır.
- **Spark Arayüz Paketi (`src/js/spark-shell.js`, `src/css/spark-shell.css`, `src/js/i18n.js`, `src/js/shell-ui.js`, `src/faces.js`):** Komut Merkezi (`Alt+Space`), Başlat Menüsü (`Super` / `Ctrl+Space` ayrımı ve `ayaz-ctl` milisaniye debounce koruması), Hızlı Bakış (Quick Look), Pencere Yerleşimleri (Snap Layouts) ve Odak Modu, Dinamik Ada medya/telemetri/DND/mikrofon/kayıt denetimleri, İlk Açılış (OOBE) düzen (`default`/`3`/`2`) ve TR/EN çalışma anı dil seçicisi (`i18n.js`), görev çubuğu sabitleme ve sıfır bağımlılıklı Linux `inotify` canlı dosya/uygulama/çöp kutusu izleyicisi eklendi.
- **Çekirdek, Btrfs Zaman Makinesi ve UEFI Secure Boot (`scripts/calamares/`, `scripts/iso-stages/04-squashfs-iso.sh`, `scripts/ankora-boot-health.sh`, `scripts/ankora-pre-upgrade-snap.sh`, `src-tauri/src/spark_compat.rs`):** `shim-signed` ve `grub-efi-amd64-signed` ile UEFI Secure Boot uyumu (`EFI/BOOT`, `EFI/debian` ve `EFI/devuan` altına `grub.cfg` yazımı), Calamares varsayılan `/@` ve `/@home` Btrfs alt birimleri, yükseltme öncesi otomatik anlık görüntü + GRUB yenileme, `bg.png.b64` ile GRUB `null src bitmap` düzeltmesi, antislop Plymouth Spark teması, deneysel `labwc` Wayland oturumu (`ayaz-wayland-session`) ve `spark_compat` (`run_system_doctor`, `launch_app`, `read_text_file`) dahil 228 kayıtlı IPC komutu eklendi.
- **Güvenlik, Windows Uygulama Kapsülü ve QA Kapıları (`scripts/ankora-win-runner.sh`, `.github/workflows/secret-scan.yml`, `.gitleaks.toml`, `.github/workflows/build-iso.yml`):** `ufw`, `dragDropEnabled: false`, RFC-2396 çöp kutusu URL çözümü ve harici `.Trash-<uid>` desteği, `ankora-win-runner.sh` için `is_valid_slug`/sembolik bağ reddi/`readlink -f` kanonik önek doğrulaması, SHA-256 doğrulamalı Gitleaks gizli bilgi taraması ve ISO QA/QEMU önyükleme ekran + günlük tarama kapıları eklendi.
- **Canlı QEMU 11.2.0 Ölçümü (`639f9ae6`, 2048 MB RAM, 2 vCPU):** Net boşta RAM `382 MB` (`free -m` `used`, sayfa önbelleği hariç `1590 MB` kullanılabilir; `5.1.5` sürümündeki `491,5 MB` net tabanına göre `-109,5 MB` / `-%22,3`; brüt ayrılmış bellek `1002 MB`), `/dev/zram0` `986,8 MB` `zstd`, `127` süreç, `0` dış açık port, `ankora-doctor` `7/7` geçiş doğrulandı.


## [5.1.5] - 2026-12-21

### GRUB Önyükleme, Arduvaz Görev Çubuğu, Mağaza APT Güvenliği ve Sonraki 5.2 Hazırlıkları
- **GRUB, Taskbar ve Mağaza Düzeltmeleri (`#58`, `#59`, `aa12664c`):** `early-bios.cfg` kurtarma ayrıştırıcı hatası ve `set have_font` düzeltmesi, `/.disk/ankora-live` + `findiso` çoklu disk/Ventoy uyumu, Arduvaz varsayılan yüzünde açık X11 pencere/dock senkronizasyonu (`syncRunningState` + `wm_class` ikon eşleşmesi), CLI/APT mağaza uygulamaları için güvenli sistem uçbirimi ve `pkexec` yolu ayrımı ile dinamik boyutlu `efi.img` (`16 MiB+`) düzeltmeleri yayımlandı.
- **Canlı QEMU 11.2.0 Karşılaştırma Tabanı (2048 MB RAM, 2 vCPU):** Ankora 5.1.5 `491,5 MB` net boşta RAM (`128` süreç, `986,8 MB` `zstd` ZRAM, `0` dış açık port, `ankora-doctor` `7/7`) ile ölçülerek Pardus 23.5 (`541,2 MB`, `163` süreç, `4` UDP port) karşısında doğrulandı.
- **5.2.0 Spark İçinde Birleştirilen Ön Çalışmalar (`#60`-`#63`):** `5.1.6` ara sürümü yerine doğrudan `5.2.0 Spark` hedefine geçildiği için sağ tık/çöpe sürükle-bırak/disk simgeleri (`#60`), kurulu sistemde yükleyici temizliği ve doğrudan sistem yükseltme arka ucu (`#61`), canlı Calamares koruması + tam İngilizce yerel ayar + görev çubuğu sabitleme (`#62`) ve FATİH/ETAP `eta-touchdrv` `0.5.1` SysVinit/udev köprüsü + `sertifika.meb.gov.tr` güncellemesi (`#63`) `5.2.0` içine alındı.


## [5.1.3] - 2026-12-20

### X11 Koruma, Calamares Sarmalayıcı ve Güvenlik Sertleştirmesi
- **Çekirdek, Calamares ve Güvenlik (`#55`, `#56`, `#57`):** AyazDE X11 hata işleyici koruması, Calamares başlatıcı sarmalayıcısı, çekirdek IPC/MEB NSS/sudoers/Polkit sertleştirmesi, sistem metin yenilemesi ve `guide-store.css` tasarım/odak halkası düzeltmeleri yayımlandı.


## [5.1.2] - 2026-12-19

### Kararlılık ve Paketleme Güncellemesi
- **5.1.2 Yayını:** AyazDE kararlılık iyileştirmeleri ve güncellenmiş canlı ISO / `.deb` varlıkları yayımlandı.


## [5.0.8] - 2026-12-16

### Odak Düzeltmesi, Antislop Arayüz, Eski PC Hafif Modu, Geliştirici Akışı ve Windows Geçiş İyileştirmeleri
- **Giriş Kutusu ve X11 Pencere Odağı Düzeltmesi (`src-tauri/src/wm.rs`, `main.rs`, `src/js/wm.js`, `shell-ui.js`, `system.js`, `apps.js`, `scripts/ayaz-ctl`):** `x11_lock::activate_ayaz_window` (`_NET_ACTIVE_WINDOW` + `XSetInputFocus`) ve `focus_ayaz_window` Tauri komutu eklendi; `raise_ayaz_window` zaten üst katmandayken bile X11 klavye odağını yeniler. Başlat Menüsü araması (`#start-search`), Ankora AI mini sohbeti (`#ai-mini-input`), tam AI penceresi (`#ai-prompt-input`), Spotlight ve Mağaza arama kutularında takılan `body.is-dragging` durumu temizlenip odak güvenli biçimde geri kazanılır; `apps.js` içindeki çift `Meta` `keydown` çakışması kaldırıldı ve `LauncherSearch` XDG önbelleği güncellendi.
- **Sade Antislop Arayüz ve LightDM/Openbox/Xfce Cilası (`src/guide-store.css`, `scripts/ankora-openbox/`, `scripts/ankora-lightdm/`, `scripts/ankora-xfce/`):** Arduvaz (`default`) yüzü mat `44 px` alt görev çubuğuna (`logo.svg` + görünür Başlat etiketi, kutusuz masaüstü saati) kavuşturuldu; iç pencereler ve kartlarda gereksiz `backdrop-filter` / gölge / gradyan katmanları temizlendi. LightDM’deki Devuan artıkları kaldırıldı, `Ankora-Dark`/`Ankora-Light` Openbox pencere temaları eklendi ve Xfce alt panel hizalama taşması giderildi.
- **Eski Bilgisayarlar İçin Hafif Mod & Polling Optimizasyonu (`src/js/settings.js`, `settings-hw.js`, `apps.js`, `system.js`, `wm.js`):** 4 GB ve altı RAM ya da yazılım grafik (`software`) algılandığında `body.low-spec` modunu otomatik açan (Ayarlar > Görünüm'den `Otomatik / Açık / Kapalı` seçilebilen) Hafif Mod eklendi; kapalı/küçültülmüş pencerelerde `TaskManager`, bellek telemetrisi, ağ, USB ve MPRIS arka plan yoklamaları kısıtlandı.
- **Yazılımcılar İçin İş Akışı (`src/js/store.js`, `store-modern.js`, `system.js`, `settings-hw.js`, `src-tauri/src/system.rs`, `scripts/openbox-rc.xml`):** Mağazaya `podman`, `distrobox`, `build-essential`, `python3-venv` paketleri ve 6 tek tık **Hazır Yığınlar** çubuğu eklendi; Openbox'a `Super+1..4` çalışma alanı ve `Super+Alt+Oklar` çeyrek ekran döşeme bağlandı; Spotlight'a `ai`, `kur`/`pkg`, `~/`, `pano` komut önekleri getirildi; Ayarlar'a **Geliştirici & SysVinit Servisleri** sekmesi (araç sürümleri, Git kimliği, Ed25519 SSH anahtarı üretme ve `service <ad> status` izleme) eklendi.
- **Windows'tan Geçenler İçin Ergonomi (`scripts/openbox-rc.xml`, `scripts/ayaz-ctl`, `src/js/files.js`, `ecosystem.js`, `guide.js`, `scripts/iso-stages/02b-core-tuning.sh`):** `Super+E`, `Super+I`, `Super+R`, `Super+V`, `Super+A`, `Super+Shift+S` (bölgesel ekran görüntüsü) ve `Ctrl+Shift+Esc` kısayolları eklendi; `.exe`/`.msi` dosyaları için Mağaza Linux alternatifini öneren akıllı karşılama penceresi (`#win-exe-assistant-modal`) yapıldı; İlk Açılış Sihirbazına *Windows’tan Geçtim* ve *Eski Bilgisayar* profilleri ile Office belge uyumu için metrik-uyumlu fontlar eklendi.


## [5.0.7] - 2026-12-16

### Sistem Rehberi, Modern Yazılım Mağazası, FATİH FAZ-1 Dokunmatik, Güç Yönetimi ve MEB Sertifikası
- **Etkileşimli Sistem Yardımcı Rehberi (src/js/guide.js, src/guide-store.css):** İlk 5 Dakika kontrol listesi, Windows'tan Geçiş sözlüğü, kısayollar, sorun giderme ve okul/akıllı tahta ipuçlarını içeren yerleşik rehber (win-guide) eklendi.
- **Modern Yazılım Mağazası ve Uygulama Birleşimi (src/js/store-modern.js, scripts/ayaz-pkg-helper.sh):** Kurulu Uygulamalar filtresi ve toplu kurulum kuyruğu eklendi; WebApp'ler (WhatsApp, ChatGPT, Claude) ve Oyun/Windows Uyumluluk Merkezi tek mağaza altında birleştirildi. OpenBot, T3 Code, Antigravity (Architectures: amd64 düzeltmesiyle), OpenAI Codex, Claude, OpenCode ile resmî depo.pardus.org.tr üzerinden sabitlenmiş SHA-256 doğrulamalı pardus-image-writer ve pardus-usb-formatter eklendi.
- **FATİH FAZ-1 Dokunmatik ve Kalibrasyon (scripts/99-faz-touch.conf, 99-faz-touch.rules, eta-touchdrv, src-tauri/src/terminal.rs):** FAZ-1 optik paneller X11 evdev sürücüsüne yönlendirildi; FAZ-2/3 çoklu dokunmatik paneller libinput'ta korundu. eta-touchdrv içine hem evdev hem libinput destekleyen GTK3 4 noktalı kalibratör ve kalıcı matris kaydı eklendi.
- **RAM Azaltma ve Erken Bellek Koruması (scripts/iso-stages/02b-core-tuning.sh, ayaz-session, xinitrc):** earlyoom SysVinit servisi, ZRAM çekirdek ayarı (vm.swappiness=130), PulseAudio boşta uyku ayarı, tty3..6 kapatma ve WebKit/JSC dinamik heap sınırı eklendi.
- **Ankora AI Güvenlik ve GPU Desteği (src-tauri/src/ai.rs, scripts/ankora-ollama-install.sh):** Ollama yerel URL SSRF koruması, Gemini yol geçişi engeli, 12 MB görsel sınırı, sabit zamanlı token karşılaştırması, video/render GPU erişimi ve RAM/VRAM tabanlı yerel model seçici eklendi.
- **Akıllı Donanım/Sürücü Yöneticisi ve Gerçek Dizüstü Güç Yönetimi (src-tauri/src/hardware.rs, power.rs, system.rs, src/js/settings-hw.js):** Beyaz listeli sürücü tarama/kurulum, PRIME seçimi, /sys/class/backlight donanım parlaklığı, tlp/thermald, %60-%100 pil şarj sınırı ve Gece Işığı eklendi; arayüz ve arka uç komutları hizalandı.
- **MEB Okul Ağı Sertifikası (scripts/ayaz-pkg-helper.sh, ankora-doctor.sh):** Birincil HTTPS (sertifika.meb.gov.tr) ve resmî Pardus eba-certs sabitlenmiş SHA-256 yedeğiyle sistem CA, p11-kit, ~/.pki/nssdb ve Firefox politikalarına kurulum eklendi.
- **Doğrulama Notu:** Tüm Rust, arayüz, sözleşme ve kabuk betik CI kontrolleri geçti; FATİH FAZ-1 tahta, dizüstü donanım parlaklığı/pil şarj eşiği ve okul içi MEB proxy ağı fiziksel cihazda ilk kurulum sonrası doğrulanmalıdır.

## [5.0.6] - 2026-12-13

### AyazDE Arayüz Tutarlılığı, Ankora AI Model Seçici, KDE Kurulumu ve Modern LightDM
- **Üst Panel Medya Çubuğu Hizalaması (`src/faces.js`, `src/faces.css`):** Yüz 2 (Bakır) ve Yüz 3 (Bostan) üst panelinde MPRIS medya kontrolünün `.face-top-right` kapsayıcısı içine alınmasıyla sağ tepsi simgelerinin alta ikinci satır açma sorunu giderildi.
- **Pencere Tasarımı, Takvim ve Katman Senkronizasyonu (`src/faces.css`, `src/js/shell-ui.js`, `src/js/system.js`):** Tüm yüzlerde ortak pencere başlığı/yüzey değişkenleri birleştirildi, ortalı saat altındaki takvim menüsü merkeze hizalandı ve açılır menüler/bildirim çekmecesi açık yerel uygulamaların üstüne çıkacak şekilde katmanlandı.
- **Wi-Fi ve Ses Durumu Senkronizasyonu (`src-tauri/src/system.rs`, `src/js/system.js`, `src/js/shell-ui.js`, `src/js/settings.js`):** Ses `0` / sessiz ve Wi-Fi kapalı durumları arka uçta (`pactl`/`amixer`/`nmcli`/`rfkill`) doğrulanıp tüm yüzlerin tepsi ve hızlı ayar simgelerine anında yansıtıldı.
- **Ankora AI Düzeltmesi ve Canlı API Model Seçici (`src-tauri/src/ai.rs`, `src/js/ai.js`, `src/index.html`, `src-tauri/tauri.conf.json`):** Anthropic (`sk-ant-`) desteği eklendi, `fetch_ai_models` komutu ile API anahtarı bağlandığında sağlayıcıdaki güncel modelleri listeleyen ve seçtiren ekran eklendi, hata iletileri netleştirildi.
- **KDE Plasma Calamares Kurulumu ve Hız İyileştirmesi (`scripts/calamares/`, `scripts/build-iso.sh`, `scripts/iso-stages/02-chroot-setup.sh`):** Yavaşlayan `pkgmaster.devuan.org` yerine `deb.devuan.org` kullanıldı, `welcome.conf` internet kontrolü güncellendi, KDE Plasma 6 çekirdek paket listesi netleştirilerek isteğe bağlı Qt6/QML paketleri `ankora-calamares-postinstall.sh` içine alındı ve `shellprocess-ankora` zaman aşımı 900 sn yapıldı.
- **Modern LightDM Giriş Ekranı (`scripts/ankora-lightdm/50-ankora.conf`, `scripts/ankora-lightdm/gtk.css`):** Üst şeffaf panel, kullanıcı avatarı ve koyu yarı saydam cam giriş kartı tasarımı uygulandı.


## [5.0.5] - 2026-12-12

### Kararlılık, Bellek, LightDM ve Calamares Masaüstü Seçimi
- **AyazDE Katman Sıçraması ve Donma Önlemleri (`src-tauri/src/wm.rs`, `src/js/wm.js`):** X11 pencere kökeni kontrolü (`XTranslateCoordinates`) eklendi; pencere zaten `(0,0)` konumundayken gereksiz yeniden konumlandırma engellendi. Yardımcı arka plan pencereleri harici uygulama sayımından çıkarıldı, katman kontrolü yalnızca görünür pencerelere indirildi, geometri bekçisi 15 saniyeye çekildi ve `xrandr` çağrısı rutin döngüden kaldırıldı.
- **Oturum Kilitlenmesi ve Arka Plan Komutları (`scripts/ayaz-session`, `system.rs`, `files.rs`, `updater.rs`):** Otomatik boşta ekran kilitleme tetikleyen `light-locker` başlangıcı kaldırıldı; ses, Bluetooth, disk kullanımı, birlikte aç ve güncelleme yardımcısı çalıştıran komutlar UI iş parçacığını bloklamaması için `spawn_blocking` içine taşındı.
- **Tek Görüntü Yöneticisi LightDM ve SDDM Yasağı (`02-chroot-setup.sh`, `ankora-calamares-postinstall.sh`):** `/etc/apt/preferences.d/99-no-sddm` ile SDDM kurulumu engellendi, varsa SDDM kalıntıları temizlendi ve yalnızca LightDM doğrulandı.
- **Görev Yöneticisi Çoklu Masaüstü Desteği (`package-deb.sh`, `03-desktop-assets.sh`, Xfce/KDE):** `ankora-taskmgr.desktop` ve simgesi paketlendi; Xfce Whisker menü ve KDE Kickoff/görev çubuğu sabitlerine eklendi.
- **Düşük Bellek İyileştirmeleri (`ayaz-session`, `xinitrc`, `wm.js`, `02-chroot-setup.sh`):** `JSC_useDFGJIT=0` ve `JSC_maxPerThreadStackUsage=524288` eklendi, kapalı pencerelerin DOM boşaltma süresi 10 saniyeye indirildi, `cups-browsed` devre dışı bırakıldı ve `vm.min_free_kbytes = 32768` uygulandı.
- **Varsayılan AyazDE ISO ve Calamares Masaüstü Seçimi (`build-iso.sh`, `netinstall-groups.yaml`, `ankora-calamares-postinstall.sh`):** Varsayılan ISO artık AyazDE + LightDM ile açılır; kurulumda Calamares üzerinden isteğe bağlı hafif ve tam özelleştirilmiş Ankora Xfce veya KDE Plasma 6 seçilip varsayılan oturum yapılabilir.
- **Calamares Hızlı Kurulum ve Takılma Koruması (`02-chroot-setup.sh`, `03-desktop-assets.sh`, `shellprocess-ankora.conf`):** `APT::Install-Recommends "false"`, `DPkg::Options` (`--force-confdef --force-confold`), `Acquire::ForceIPv4 "true"` eklendi; Xfce `/etc/xdg/xfce4` yapılandırma kopyalaması kurulum sonrasına taşınarak `%80` dpkg conffile takılması giderildi.


## 5.0.2 (2026-12-11)

### Calamares Otomatik Giriş ve LightDM Siyah Ekran Düzeltmesi
- **Calamares Varsayılan Masaüstü Tanımı (`displaymanager.conf`):** `defaultDesktopEnvironment` (`ayaz` / `/usr/bin/ayaz-session`) eklendi; Calamares'in `/etc/lightdm/lightdm.conf` içine var olmayan `plasma` veya kaldırılmış `openbox` oturumunu yazıp açılış sonrası siyah ekrana düşürmesi engellendi.
- **Kurulum Sonrası LightDM ve `autologin` Doğrulaması (`ankora-calamares-postinstall.sh`):** Kurulumda "Şifre sormasın" (otomatik giriş) seçildiğinde kullanıcı `autologin` grubuna eklenir, `/etc/lightdm/lightdm.conf` ve `50-ankora.conf` içinde `user-session` ile `autologin-session` değerleri geçerli oturuma (`ayaz` / `xfce` / `plasmax11`) sabitlenir ve `/var/lib/ankora` izinleri (`root:sudo`, `0770`) ayarlanır.
- **Plymouth Geçiş Güvenliği (`scripts/ayaz-session`):** Etkileşimli parola beklememesi için `sudo plymouth quit` çağrısı `sudo -n plymouth quit` olarak güncellendi.


## 5.0.1 (2026-12-11)

### Calamares Önyükleyici (GRUB) Kurulum Düzeltmesi
- **Hedef Chroot Bağları (`mount.conf` & `umount.conf`):** Calamares'in kurulum sırasında `/proc`, `/sys`, `/dev`, `/dev/pts`, `/run`, `/run/udev` ve UEFI ortamlarında `efivarfs` (`/sys/firmware/efi/efivars`) dizinlerini `/target` içine bağlaması sağlandı (`scripts/calamares/modules/mount.conf`).
- **GRUB Tema ve Yapılandırma Ön Yerleştirmesi (`theme.txt` / `00_header`):** `bootloader` modülü çalışmadan önce `/boot/grub/themes/ankora/theme.txt`, `/boot/grub/fonts/unicode.pf2` ve `/etc/default/grub` dosyalarının hedef kökte hazır olması sağlandı (`scripts/iso-stages/03-desktop-assets.sh`).
- **UEFI NVRAM ve BIOS Dayanıklılığı (`ankora-grub-install`, `ankora-grub-mkconfig`):** NVRAM'i dolu veya salt okunur anakartlarda `efibootmgr` hatası kurulumu yarıda kesmeden `--no-nvram` + `--removable` (`/EFI/BOOT/BOOTX64.EFI`) yedeğine düşer; BIOS kurulumlarında bölüm yerine ana diski algılar; `grub-mkconfig` sırasında olası tema veya `os-prober` hatalarını güvenle yönetir.
- **Kurulum Sonrası Canlı Paket Temizliği (`ankora-calamares-postinstall.sh`):** Kurulu sistemden `live-boot` / `live-config` paketleri kaldırılır, `initramfs` ve `/boot/grub/grub.cfg` yeniden üretilir.

### Xfce ve LightDM İyileştirmeleri
- **Xfce Alt Panel Konum Düzeltmesi:** Alt panel konumu `p=12;x=0;y=0` yerine kararlı `p=8;x=0;y=0` (`SNAP_POSITION_SW`) değerine geçirildi, panel yüksekliği `44 px` ve `disable-struts=false` olarak güncellendi, monitör alt çerçevesine taşmayı önlemek için GTK3 düğme alt boşluğu (`margin-bottom: 5px`) eklendi (`scripts/ankora-xfce/xfce4-panel.xml`, `scripts/ankora-xfce/ankora-xfce-firstboot`, `scripts/iso-stages/03-desktop-assets.sh`).
- **LightDM Oturum Seçici Temizliği:** Karşılığı olmayan Wayland oturumları ve ham Openbox girdisi gizlenerek giriş menüsünde yalnızca çalışan masaüstü oturumları (`Ayaz`, `Plasma (X11)`, `Xfce Oturumu`) bırakıldı.


## 5.0.0 (2026-12-10)

### Çoklu Masaüstü Ortamı, Kilit Ekranı ve Calamares Kurulum
- **Üç Masaüstü Seçeneği (`ANKORA_DE=all`):** Varsayılan **Ayaz DE** ile birlikte tam yapılandırılmış **KDE Plasma 6** ve **Xfce** oturumları canlı ISO ve kurulu sistem için tek imajda birleştirildi.
- **LightDM Giriş ve Kilit Ekranı:** Tüm masaüstü oturumlarında (`Ayaz`, `Plasma`, `Xfce`) birleşik LightDM giriş ve kilit ekranı yapılandırıldı (`scripts/ankora-lightdm/`).
- **Calamares Varsayılan Kurucu (`scripts/calamares/`):** Sistem kurucusu olarak Calamares varsayılan hale getirildi; Devuan Excalibur / SysVinit için `initramfs.conf`, doğrulanmış `netinstall-groups.yaml`, düzeltilmiş masaüstü başlatıcı ortam aktarımı (`ankora-install.desktop`) ve kurulum sonrası temizlik/kimlik betiği (`ankora-calamares-postinstall.sh`) eklendi.

### KDE Plasma 6, AyazDE ve Xfce İyileştirmeleri
- **KDE Plasma 6 Görsel ve Bileşen Düzeltmeleri:** Yeni gece/gündüz **Ankora Zirve** duvar kağıtları (`wallpaper-kde-dark.png`, `wallpaper-kde-light.png`) eklendi; alt görev çubuğu 38 px tam genişlikte ortalanmış yarı saydam düzene geçirildi; masaüstü saati (`org.ankora.desktopclock`) simgelerle çakışmaması için sağ üst köşeye hizalandı; Plasma 6.3 ile uyumsuz `multiplexerEnabled` hatası (`org.ankora.nowplaying`) giderildi ve ilk açılış ekran göz kırpması tek atomik düzen yüklemesiyle kaldırıldı.
- **AyazDE X11 Katman Sıçraması Giderildi:** Harici X11 penceresi yokken dahili pencere işlemlerinde gereksiz `set_desktop_layer` geçişi devre dışı bırakıldı (`src/js/wm.js`); arka uçta doğrudan Xlib `_NET_WM_STATE` okuma ve atomik katman geçişi (`src-tauri/src/wm.rs`) uygulandı.
- **Xfce Panel ve Açılış:** Alt panel 40 px yüksekliğe inceltildi; ilk açılışta gereksiz `xfdesktop --reload` yenilemesi kaldırıldı.

### 4 Çekirdek Anti-Slop Masaüstü Mimarisi ve Varsayılan Yüz 3 · Bostan
- **Yeni Varsayılan Masaüstü (Yüz 3 · Bostan):** Açık keten/adaçayı paleti (`#eef1e2` / `#f8f7ef` / `#3b7230`), 36 px üst çubuk (gerçek `logo.svg`, çalışma alanları, aktif pencere başlığı, Wi-Fi/Ses/Ayarlar/Saat) ve alt kapsül dock ile ilk açılış varsayılanı olarak ayarlandı.
- **4 Prototip Yüz Hizalaması + Korunan 4.7 Klasik Seçeneği:** **Yüz 1 · Arduvaz** (sol hizalı 38 px mat görev çubuğu), **Yüz 2 · Bakır** (sıcak grafit ve `#d1794f` bakır vurgu), **Yüz 3 · Bostan** (varsayılan) ve **Yüz 8 · Cıvata** (teknik kâğıt kontür ve tam genişlikli alt monospaced şerit) prototiplerle birebir hizalandı; önceki 4.7 Klasik görünüm isteğe bağlı seçenek olarak korundu.
- **Tüm Yüzlere Uyumlu Ankora AI Konuşma Balonu:** Sağ alt köşeye her yüzün kendi tasarım diline uyan kompakt **Ankora AI** konuşma balonu eklendi; tek tıkla mini sohbet penceresini açar ve doğrudan etkileşimli eylem onay kartlarını gösterir.

### Ankora AI, Ekosistem ve Mağaza (561 Paket)
- **Masaüstü Ajan Eylemleri:** Ankora AI yerel komutlarla yerleşik uygulamaları açabilir, masaüstü yüz/tema geçişi yapabilir, gece ışığını yönetebilir, görev ekleyebilir ve mağaza kurulum planı üretebilir (`query_local_ai`, son 6 tur bağlam ve tek kullanımlık kriptografik onay jetonu).
- **20 Yerleşik Uygulama ve Ekosistem:** İlk Açılış Sihirbazı (`win-welcome`), Telefon Bağlantısı (`win-phone-connect`), Web Uygulama Mağazası (`win-webapp-store`), Oyun & Windows Uyumluluk Merkezi (`win-gaming-hub`) eklendi; tüm açık tema kontrast ve büyütülmüş pencere kenarlık sorunları giderildi.
- **Yazılım Merkezi (561 Paket):** Devuan APT ve Flathub kaynaklarından doğrulanan 561 paket ile tam mağaza kataloğu doğrulandı.

### Mimari, Güvenlik ve Doğrulama
- **Rust ve ISO Modülerleştirme:** `src-tauri/src/` 13 modüle, ISO üretim hattı 4 aşamalı betik yapısına (`scripts/iso-stages/`) ayrıldı; `safeHtml` / `trustedHtml` ile XSS koruması sıkılaştırıldı, `tokio` özellikleri asgari düzeye indirildi.
- **Bağımlılık ve CI Sertleştirmesi:** `serde_json 1.0.157` ve `sha2 0.11.3` sürümlerine güncellendi (`cargo audit` 0 açık, `npm audit --omit=dev` 0 açık); `cargo test`, `shellcheck` ve QEMU BIOS+UEFI önyükleme doğrulaması eklendi.


## 4.7.0 "Bora" (2026-11-16)

### Taban Sistem ve Masaüstü Çalışma Zamanı Geçişi (Önemli Değişiklik)
- **Taban Dağıtım Yükseltmesi:** `Devuan 5.0 Daedalus` tabanından **Devuan 6.0 Excalibur** (`SysVinit`, Linux 6.12 LTS çekirdek hattı, HTTPS `https://pkgmaster.devuan.org/merged` depoları) tabanına geçildi; `debootstrap --include` içine `ca-certificates` eklendi ve `devuan-keyring` indirimi GPG parmak izi doğrulamasına bağlandı.
- **Masaüstü Altyapısı Yükseltmesi:** Ayaz DE **Tauri 1.5 (`libwebkit2gtk-4.0`)** yığınından **Tauri 2.0 (`libwebkit2gtk-4.1`)** yığınına taşındı.
- **Tek Doğru Kaynak (`/usr/bin/ayaz-de`):** `scripts/build-iso.sh` içindeki eski gömülü Python/WebKit köprüsü (`AYAZ_PY`) tamamen kaldırıldı. ISO ve `.deb` paketi artık tek derlenen Rust/Tauri ikilisini (`/usr/bin/ayaz-de`) taşır; `/usr/bin/ayaz` yalnızca `/usr/bin/ayaz-de` ikilisine sembolik bağdır.
- **Sürüm Damgası Uyumu:** `VERSION`, `package.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/tauri.conf.json`, GRUB teması ve `/etc/ankora/version` tek sürüm numarasında (`4.7.0`) eşitlendi.

### Yükseltme ve Geri Dönüş Politikası (`4.6.x` -> `4.7.0`)
- **v4.6.x (Daedalus) -> v4.7.0 (Excalibur) Temiz Kurulum Gerektirir:** Taban OS, ABI (`libwebkit2gtk-4.0` -> `4.1`) ve masaüstü mimarisi değiştiği için `4.6.x` kurulu sistemlerde yerinde yükseltme desteklenmez; temiz ISO kurulumu önerilir.
- **4.7.x Serisi İçi Yükseltme ve Geri Dönüş:** `scripts/package-deb.sh` artık `/usr/bin/ayaz-de`, `/usr/bin/ayaz` sembolik bağı, `/usr/bin/ayaz-session`, `/usr/bin/ayaz-ctl`, `/usr/bin/eta-touchdrv`, `/usr/local/bin/ayaz-update-helper`, `/usr/local/bin/ayaz-pkg-helper`, `/usr/local/bin/ankora-doctor`, `/usr/local/bin/ankora-ollama-install`, `/etc/sudoers.d/ankora-updater` ve masaüstü yardımcılarını içeren tam `.deb` paketini üretir. Kurulum başarısız olursa `ayaz-update-helper.sh` önceki yedeği (`rollback`) otomatik geri yükler; başarı durumunda oturum `/tmp/ayaz-restart-requested` üzerinden temiz yeniden başlatılır.

### Güvenlik ve Bütünlük Sertleştirmesi
- **Güncelleyici Yetki Bypass Kapatıldı:** `ayaz-update-helper.sh --stage` modu kalıcı olarak kapatıldı (açık ret kodu `9`). Güncellemeler yalnızca `--fetch-and-install <url> <sha256> [sürüm]` üzerinden `https://github.com/Ankora-Linux/` adresinden root izole dizininde (`0700`) indirilip SHA-256 + GitHub Releases özet karşılaştırması ve `gpgv` imza doğrulaması (`/etc/ankora/require-gpg-signature` ile zorunlu kılınabilir) yapılarak kurulur.
- **Sudoers En Az Ayrıcalık Düzenlemesi:** `scripts/ankora-updater-sudoers` dosyasından wildcard `NOPASSWD` kuralları (`install *`, `remove *`, `vendor *`, `usb-flash *`, `usb-format *`, `snapshot-*`, çıplak `ayaz-update-helper`) kaldırıldı; paket kurma/kaldırma, USB yazma/biçimlendirme ve anlık görüntü işlemleri `pkexec` ile yönetici onayı ister.
- **USB Medya Koruması & Pinned GPG:** `ayaz-pkg-helper.sh` USB yazma ve biçimlendirme işlemlerinde yalnızca çıkarılabilir/USB taşıma aygıtlarını (`/sys/block/*/removable == 1` veya `TRAN=usb`) kabul eder; `vendor_helium()` indirilen GPG anahtarının parmak izini `BE677C1989D35EAB2C5F26C9351601AD01D6378E` ile doğrular.
- **WebKit Sandbox & Tauri 2 IPC Kısıtlamaları:** `scripts/xinitrc`, `scripts/ayaz-session` ve `src-tauri/src/main.rs` açılışta `bwrap --ro-bind / / /bin/true` denemesi yapar ve destekleyen ortamlarda WebKit sandbox'ı açık tutar. `withGlobalTauri: false` etkinleştirildi, `tauri.conf.json` ve `src/index.html` CSP yönergelerinden çıplak `https:` jokeri çıkarıldı, `validate_non_system_path` (`.vault_secret`, `vault.enc`, `/etc/ankora/update-endpoint`, `.config/autostart`, `.local/share/applications`), `write_text_file`, `set_file_permissions` ve `execute_desktop_program` (otomatik `chmod +x` kaldırıldı) sertleştirildi.
- **Sürüm Bütünlüğü & CI/CD:** GitHub Actions iş akışları 40 karakterli commit SHA'larına sabitlendi; `ci.yml` ve `build-iso.yml` 5 sürüm dosyasının tamamını ve `cargo audit` denetimini uygular; release varlıklarına `.iso.sha256`, `.deb.sha256`, birleşik `SHA256SUMS` ve isteğe bağlı `.asc` GPG imzaları eklendi, `build-iso.yml` içine QEMU BIOS/UEFI önyükleme duman testi eklendi.

### Masaüstü Yüzleri, Mağaza, Ses ve Donanım
- 4 yeni fotoğraf duvar kağıdı (`Kobalt Dalgalar`, `Kozmik Küreler`, `Karlı Şafak`, `Gece Zirve Yolu`) 24 temaya varsayılan olarak bağlandı; önceki 15 vektörel duvar kağıdı Ayarlar içinde seçilebilir durumda korundu.
- Bakır, Bostan ve Cıvata yüzlerinde masaüstü duvar kağıdı değiştirme, `faces.js` açılış takılmasının giderilmesi ve tema okuma XSS koruması tamamlandı.
- Mağaza detay penceresi indirme/kaldırma kilidi, ses/Bluetooth hata bildirimleri, `open-as-root` / hızlı ayar dinleyici temizliği ve X11 soketlerini koruyan `/tmp` temizliği eklendi.
- AppImage kurulumu (`install_appimage`), Ollama kurulumu (`install_ollama`), tema okuma (`read_theme_file`) ve semver güncelleme denetimi (`parse_semver` / `is_newer_version`) Rust Tauri 2 ikilisinde birleştirildi.


## 4.6.0 "Karayel" (2026-11-12)

### Sürüm ve Sistem Bilgisi Güncellemesi
- **4.6.0 Taban Sürümü**: Sistem sürümü resmi olarak 4.6.0'a yükseltildi. Ayarlar, Telemetri, Terminal, Kiosk raporları ve Hakkında pencerelerindeki eski 3.6 ve 3.7 sabit metinleri temizlendi. Canlı telemetri motoru dinamik olarak `/etc/os-release` ve `UpdaterManager` sürümünü yansıtır.

### Uygulama Menüsü ve XDG Entegrasyonu
- **Sistem Uygulamaları Menü Görünürlüğü (PulseAudio vb.)**: İlk taramadaki filtre mantığı düzeltildi; PulseAudio Ses Denetimi (pavucontrol), GParted ve önceden kurulu gelen tüm geçerli XDG uygulamaları Başlat Menüsündeki yüklü uygulamalar listesine ve arama motoruna dahil edildi. Masaüstü temizliği (`on_desktop: false`) korunurken menü erişimi eksiksiz hale getirildi.

### Tema ve Arayüz Kontrastı
- **Açılır Menü (Select/Dropdown) Renk Çakışması Giderildi**: Açık temalarda (Açık, Kutup, Çınar, Meltem, Yüz 3 Bostan, Yüz 8 Cıvata) açılır menü ve seçeneklerin beyaz arka plan üstünde beyaz kalarak okunamaz hale gelmesi engellendi; evrensel yüksek kontrastlı zıt renk kuralları tanımlandı. Ses giriş ve çıkış aygıtı seçicilerindeki satır içi beyaz renk zorlaması kaldırıldı.

### Bildirim Merkezi
- **Tümünü Temizle Kararlılığı**: Bildirim merkezinde "Tümünü Temizle" tıklandığında son temizlenen bildirimlerin arka plan yoklamasında yeniden ekrana gelmesi sorunu giderildi; silinen bildirim kimlikleri ve temizleme zaman damgası korunarak yalnızca yeni gelen sistem bildirimlerinin listelenmesi sağlandı.

### Paket Yöneticisi ve Ayaz Güncelleyici
- **Güvenlik İlkesi ve Root Yetkisi İyileştirmeleri**: Sudoers yapılandırmasına `%sudo` grubu NOPASSWD erişimi eklendi; farklı kullanıcı adlarıyla yapılan kurulumlarda şifresiz güncelleme ve bakım yardımcılarının çalışması garanti altına alındı.
- **Ayaz Güncelleyici Staging ve Sudo Entegrasyonu**: Rust backend'indeki güncelleme çağrısına `-n` ve `--stage` adımları entegre edildi, `/bin/true` ve `/usr/bin/true` üzerinden tam yollu sudo kontrolü sağlandı.
### Masaüstü Widget Saat Uygulamacığı
- **Takılmayan Senkronize Saat**: Masaüstü saat widget'ı tek seferlik gecikmeli zamanlayıcı yerine saniyelik kaymasız döngüye ve görev çubuğu saatiyle doğrudan senkronizasyona bağlandı. Sekme/ekran odak değişimlerinde anlık uyanma sağlandı, saat takılması sorunu çözüldü.

## Yayınlanmamış (Önceki İyileştirmeler)

### Arayüz, Dock ve Harici X11 Pencere Entegrasyonu
- **Yüz 8 (Cıvata) ve Yüz 3 (Bostan) Masaüstü Izgarası**: `XdgDesktopEngine._gridSize()` artık `getBoundingClientRect()` ile gerçek kullanılabilir yüksekliği hesaplar; Yüz 8'de üst saat/hava kartı nedeniyle oluşan dikey simge taşması giderildi. Yüz 3 ve Yüz 8 açık zeminlerinde masaüstü SVG/IMG simgeleri koyu mürekkep konturu (`#26321f` / `#161309`) ile çizilir.
- **Mağaza Açık Yüz ve Açık Tema Kontrastı**: `#win-store .store-source-selector`, `.store-source-btn`, `.store-filter-btn` ve `.store-search-box` bileşenleri Yüz 3 (Bostan), Yüz 8 (Cıvata) ve tüm `body.is-light-theme` / `body.theme-light` açık temalarda yüzey paletine bağlandı.
- **Tüm Yüzlerde Harici Uygulama (Brave, VLC vb.) Dock/Panel Sekmeleri**: Açık iç pencereler ve harici X11 pencereleri (`WindowManager.nativeWindows`) Yüz 2 (Bakır), Yüz 3 (Bostan) ve Yüz 8 (Cıvata) alt dock'larında ve Cıvata üst barında dinamik listelenir; tıklanınca odaklanır veya küçültülür, orta tık ve sağ tık menüsüyle kapatılır. `wmctrl -l -x` ayrıştırmasında `client_machine` makine adının pencere başlığına karışması düzeltildi, Openbox alt kenar boşluğu `<bottom>68</bottom>` olarak güncellendi.

### Yazılım Mağazası (378 Paket) ve Sistem Altyapısı (CUPS, SANE, ZRAM)
- **Mağaza Kataloğu (278 -> 378 Paket)**: Okul/eğitim, geliştirici, medya, grafik, ağ, ofis ve sistem kategorilerine 100 yeni doğrulanmış Debian/Devuan APT ve Flathub paketi eklendi. "Tüm Paketler" (`data-cat="all"`) görünümünün 378 paketin tamamını kart olarak çizmesi sağlandı.
- **Yazıcı ve Tarayıcı Desteği (CUPS + SANE)**: ISO kurulumuna `cups`, `cups-client`, `cups-bsd`, `printer-driver-gutenprint`, `system-config-printer`, `sane-utils`, `libsane1` ve `simple-scan` eklendi; `ankora` kullanıcısı `lp` ve `scanner` gruplarına dahil edildi.
- **ZRAM Politikası Eşitlemesi**: `scripts/build-iso.sh` (`/etc/init.d/zram-swap`), `scripts/ayaz-session` ve `scripts/xinitrc` genelinde ZRAM sıkıştırma algoritması önceliği (`zstd > lz4 > lzo`) ve boyut oranı (`MemTotal / 2`) eşitlendi.
- **Donanım Uyumluluk Rehberi ve CI**: `HARDWARE.md` eklendi; `ci.yml` 5 sürüm dosyasının tamamını (`tauri.conf.json`, `Cargo.toml`, `Cargo.lock`, `package.json`, `VERSION`) denetler, `build-iso.yml` sürüm notlarını `CHANGELOG.md` içinden çıkarır.

## 4.5.2 (2026-11-08)

### Kritik: AMD/Radeon GPU firmware
- ISO, GPU firmware olmadan derleniyordu. `firmware-linux-nonfree`, `firmware-amd-graphics` ve `firmware-radeon` tek bir `apt-get install` satirindaydi; daedalus deposunda bulunmayan `firmware-radeon` adi komutun tamamini dusuruyor, `2>/dev/null || true` da hatayi yutuyordu.
- Sonuc: `/lib/firmware/radeon` ve `/lib/firmware/amdgpu` dizinleri bos kaliyordu. Radeon (r600/HD 4000 serisi) kartlarda surucu firmware beklemeden init etmedigi icin acilis konsolda kilitleniyor, masaustu hic acilmiyordu.
- Paketler artik tek tek kuruluyor, hata gizlenmiyor. Kurulumdan sonra firmware dizinleri dogrulaniyor; ikisi de bos ise derleme acik hatayla duruyor.

### Dogrulama
- ISO icindeki squashfs denetlendi: 4.5.1 imajinda `firmware-amd-graphics` kurulu degildi, `/lib/firmware/radeon` yoktu. Bu surumde derleme bunu yakalar.

## 4.5.1 (2026-11-07)

### Güvenlik
- CSP sıkılaştırıldı: `script-src` içinden `'unsafe-inline'` ve `'unsafe-eval'` kaldırıldı (`index.html` + `tauri.conf.json` senkron). İki satır içi `onclick` bağlantısı kaldırıldı, iptal düğmesi `app.js` içinde bağlandı.
- 36 boş `innerHTML` ataması `replaceChildren()` ile değiştirildi.
- Masaüstü simge listesinde `.`, `..` ve gizli dosyalar filtreleniyor.

### Arayüz
- Yüz 2 (Bakır), 3 (Bostan) ve 8 (Cıvata) için sağ üstte, yüz paletine uyan küçük `Ankora AI` balonu eklendi. Bu yüzlerde görev çubuğu gizli olduğu için AI'a giriş noktası kalmıyordu.
- Yüz 2: masaüstü simgeleri 36 px'lik üst panelin altında kalıyordu, ızgara 46 px'e indirildi; meta notu sol alta taşındı.
- Mağaza penceresi açık yüzlerde koyu kalıyordu; yüz 3 ve 8 için pencere kapsamında yüzey/metin değişkenleri eşitlendi, vitrin kartı ve birincil düğme yüz paletine bağlandı.
- 55 `transition: all` bildirimi açık özellik listelerine çevrildi.
- README sürüm rozeti 4.5.0'a çekildi.

### ISO ve başlatma
- `.xinitrc` artık tek kaynaktan üretiliyor: `build-iso.sh` içindeki kopya heredoc kaldırıldı, depodaki `scripts/xinitrc` chroot'a kuruluyor. Dokunmatik ped ayarları ve FAZ/Arçelik desenleri iki dosyada ayrışamaz.
- `.xinitrc` içine WebKit2 typelib ön kontrolü eklendi: 4.0 ve 4.1 typelib'lerinin ikisi de yoksa `/tmp/ayaz.log` dosyasına okunur uyarı yazılır, sessiz siyah ekran yerine xterm hata penceresi açılır.
- ISO paket listesine `gir1.2-webkit2-4.1` eklendi; Python köprüsü 4.0 bulamazsa 4.1'e düşer.
- `dist/ayaz-de-latest-amd64.deb` kaynaktan eskiyse `build-iso.sh` önce yeniden derler.

### Test
- Arayüz duman testi taşınabilir hale getirildi: `tempfile` ile geçici dizin, `CHROME_BIN`/chromium/chrome keşfi, 8 s + 20 s iki deneme, utf-8 çözümleme ve stderr kuyruğu raporu.

---

## 4.5.0 (2026-11-03)

### MPRIS+ Medya Entegrasyonu (Dinamik Ada + Bildirim Merkezi + Bakır/Bostan/Cıvata Panelleri)
- **Dinamik Ada**: Çalan medyada şarkı adı, sanatçı, albüm kapağı, duraklat/önceki/sonraki kontrolleri, canlı ses dalgası animasyonu ve parça ilerleme çubuğu (1 sn yumuşak interpolasyon).
- **Bildirim Merkezi Kartı**: Aynı kontroller, ilerleme çubuğu ve birden fazla oynatıcı (Chromium, Brave, Spotify, VLC, mpv) arasında seçim yapan **oynatıcı çipleri** (seçim `ankora_mpris_player` anahtarıyla kalıcı).
- **Akıllı Filtreleme**: Yalnız **Playing > Paused** durumundaki oynatıcı gösterilir; Stopped/durdurulanlar eskimiş metadata taşımadığı için gizlenir. Komutlar seçili oynatıcıya hedeflenir (`playerctl -p <name>`).
- **Yüz Panelleri (Bakır/Bostan/Cıvata)**: Üst panellere entegre medya şeridi: önceki/oynat/sonraki + başlık/sanatçı + ilerleme çubuğu; her yüzün paletiyle (bakır/yeşil/mürekkep) renklendirilmiş, açık temalarda kontrast düzeltmesi.

### Yerel AI Kurulum Sihirbazı (Ollama)
- ISO içine `/usr/local/bin/ankora-ollama-install` yardımcısı eklendi (GitHub resmî `ollama-linux-amd64.tgz` + sha256 doğrulama, `/usr/local` kurulum, **SysVinit `ollama` servisi** otomatik etkinleştirme).
- AI Ayarları -> "Yerel Modeller (Ollama)" bölümüne **"Ollama'yı Kur"** düğmesi (offline görünür, kurulum sonrası servis denetlenip model listesi yüklenir).
- **Varsayılan model** `qwen2.5:0.5b` öneri listesine eklendi (4 GB ve altı RAM için optimize).
- Önerilen modeller: `qwen2.5:0.5b` (398 MB), `qwen2.5-coder:1.5b` (986 MB), `llama3.2:1b` (1.3 GB), `gemma2:2b` (1.6 GB).

### ZRAM Desteği (Eco RAM+)
- 4 GB altı bellekli cihazlarda açılışta otomatik `lz4`/`zstd` sıkıştırmalı ZRAM takas havuzu (`ayaz-session`, `xinitrc`, `build-iso` entegrasyonu).
- *Not: Init scripti henüz RAM eşiğini gözetmiyor (boyut politikası init=RAM/2, session=RAM); 4.5.1'de iyileştirilecek.*

### Görsel Paket Yükleyici (.deb + .AppImage)
- Çift tıklanan `.deb` / `.AppImage` dosyaları için **win-pkg-installer** grafik arayüzü.
- **Backend IPC**: `inspect_package_file` (meta: ad, sürüm, mimari, boyut, **bağımlılıklar Depends**), `install_local_deb_package`, `install_appimage`.
- Kurulum öncesi bağımlılık listesi gösterilir; hata ayrıntısı pencere içi `<pre>` kutusunda okunur (toast yerine).
- **AppImage kalıcı kurulum**: `~/.local/bin` kopyası + `0755` + `~/.local/share/applications/*.desktop` menü girişi; ikinci tık "Uygulamayı Başlat".

### Sistem Doktoru Eylemi
- Ankora AI mini popover'ına "Sistem Doktoru" hızlı çipi.
- `ankora-doctor` raporuyla sistem sorunlarını analiz edip **tek tıkla güvenli onarım onay kartı** sunar.

### İkon Çözümleyici ve Yüzler Düzeltmeleri
- **IconResolver**: Eksik `getIconSvg` metodu, menu/taskbar pin ikon yükseltmeleri, doğrudan alias eşlemeleri (`files`->`org.gnome.Nautilus`, `terminal`->`utilities-terminal`, vb.).
- **Yüz 3 (Bostan) / Yüz 8 (Cıvata)**: Dev saat hero alanında canlı hava durumu senkronizasyonu.
- **Düzeltme**: Bakır/Bostan panellerinde görev çubuğuna uygulama sabitlendiğinde ikon **devasa/bozuk görünüyordu**. Nedeni: pin kaydı yalnız `id/name/exec` taşıyor, gerçek ikon yükseltmesi 512 px SVG/PNG gelince 34×32 px düğmeyi aşıyordu.
  - `AppPinManager.toggleTaskbarPin` artık tam kayıt (`icon/exec/cat/deb/flatpak`) yazar; yeniden çizimde yer tutucu yerine uygulamanın kendi glifi gelir.
  - Panel pin düğmesi: `.taskbar-pin-icon` sarmalayıcı, `max-width/height: 17px`, `object-fit: contain`. 512 px ikon bile 17×17 kutuda kalır.
  - Yüz 2/3 dock: `.face-dock-app img/.real-app-icon` → `max 22×22` / `20×20` px.
  - Başlat menüsü sabitleme kartı: `.pinned-icon-box .real-app-icon` → `max 22×22` px.
  - Headless regression testleri eklendi (`scratch/test_ui_comprehensive.py`).

---

## 4.0.1 (2026-10-29)
...
## 4.0.1 (2026-10-29)
- Siyah Ekran Güvencesi: Canlı oturumda masaüstü (`ayaz`) başlatılamazsa ekran artık sessiz siyah kalmıyor. Hata günlüğü `/tmp/ayaz.log` dosyasına yazılıp xterm penceresinde son 60 satır gösteriliyor ve kabuk açılıyor. Otomatik `startx` yeniden deneme döngüsü `/tmp/ankora-desktop-failed` işaretiyle kırılıyor; kullanıcı `rm /tmp/ankora-desktop-failed && startx` ile bilinçli olarak yeniden deniyor.
- VT Kaçışı: tty1 otomatik girişinde `startx -- -keeptty` yerine `startx` kullanılıyor. Önceki davranışta siyah ekranda kalan kullanıcı Ctrl+Alt+F2 ile metin konsoluna geçemiyordu.
- Ses Sunucusu: `pulseaudio --start` arka planda başlatılıyor; ses sunucusu takılsa bile oturum başlatmayı bloklamıyor.
- Sanal Makine Notu: VirtualBox'ta VMSVGA + 16 MB VRAM birleşiminde sanal GPU kilitlenmesi (guest %0 CPU, ACPI yanıtsız) gözlendi. Önerilen ayar VBoxSVGA veya VMSVGA + VRAM ≥ 64 MB, 3D kapalı. Kurtarma için GRUB "Güvenli Mod (Failsafe)" (`nomodeset`) girdisi kullanılabilir.

## 4.0.0 (2026-10-29)
- Sanal Makine ve Fiziksel Donanım Ekran Çizim Düzeltmesi (Siyah Ekran Çözümü): WebKitGTK 2.40/2.50+ sürümlerinde sanal makine ve düşük donanım ortamlarında boş/siyah ekrana neden olan tüm engeller giderildi: Sanal makine (VirtualBox, QEMU, KVM, VMware) DMI tespiti ile otomatik `LIBGL_ALWAYS_SOFTWARE=1` ve yazılımsal rasterizer (llvmpipe) devreye alındı, fiziksel GPU'larda (Intel, AMD, Nvidia) tam donanım hızlandırması korundu; WebKitWebProcess sandbox çökmesini engelleyen `WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1` ve `kernel.unprivileged_userns_clone=1` eklendi; bubblewrap ve xdg-dbus-proxy chroot paketlerine dahil edildi; pencere boyutu tam ekran ekran geometrisi ile Openbox öncesi garantiye alındı; yerel dosya ve WebKit CSP'sine `file:` şeması entegre edildi. Kurulum aracı 4.0 damgasıyla güncellendi.
- Cumhuriyet Teması (29 Ekim özel): Bayrak kırmızısı zeminli, ay-yıldız beyazı metinli koyu tema; eşleşen vektörel duvar kağıdı ve tema seçici kartı ile birlikte gelir. Monokrom cam tasarım sisteminin palet varyantıdır.
- Güvenlik Sertleştirmeleri: 14 tarama bulgusu kapatıldı: kilit ekranı girişim sınırlayıcı ve tek kullanımlık kilit açma yetkisi (30 sn), pano sızıntısının kilitliyken engellenmesi, sembolik bağ üzerine yazma ataklarının durdurulması, polkit ajan denetimli pkexec geçidi, IPC'de Origin + 256-bit token + zaman-sabitli karşılaştırma + 50 denemede kalıcı blok, komut yürütmede katmanlı beyaz liste, çıktı boyutu DoS sınırları, MEB sertifikasına CA:TRUE Basic Constraints doğrulaması, CSP sıkılaştırması (object-src 'none').
- Bağımlılık Güvenliği: reqwest 0.12'ye yükseltildi; h2 (RUSTSEC-2026-0258, unbounded empty DATA frames DoS) kapatıldı. cargo-audit taramasında açık sayısı 0.
- USB Başlatma Güvencesi: Hibrit ISO derlemesinin sessiz CD-only fallback'i kaldırıldı; isohdpfx MBR eksikse veya hibrit xorriso adımı başarısızsa derleme açık hatayla durur. Derleme sonunda xorriso report_system_area ile isohybrid MBR + UEFI gpt-basdat bayrakları otomatik doğrulanır. UEFI efi.img mtools yokluğunda boş üretilemez (fatal). README'ye USB'ye yazdırma talimatı eklendi.
- boot.cfg spor adımları: early-bios.cfg aramasına --no-floppy eklendi; sürüm dizgeleri CARGO_PKG_VERSION'dan türetildi (4.0.0'dan itibaren otomatik).
## 3.7.0 (2026-10-28)
- Dinamik Ada (Ayaz Dynamic Island): Ekranın üst-ortasında akıcı cam kapsül; bildirimler, indirme ilerlemesi, AI işlem nabzı ve canlı CPU/RAM göstergesiyle sistemi yormayan dinamik durum alanı; Ayarlar'dan açılıp kapatılabilir
- Fatih Kalem 2 Entegrasyonu: Etkileşimli akıllı tahta ve ekran çizim/not alma kalemi sisteme entegre edildi; Dinamik Ada kontrol kartından, Yazılım Mağazasından ve Başlat menüsünden tek tıkla başlatılabilir
- Ankora Mağaza (Yazılım Merkezi): Modern cam tasarım sistemi ile baştan aşağı yenilendi; paket kaynak rozetleri (Flathub, APT, Sistem), vitrin hero alanı, akıcı hover geçişleri ve yüksek kontrastlı kurulum butonları eklendi
- Masaüstü Kategori Klasörleri: Android/iOS benzeri 2x2 mini önizleme karoları, modern overlay pencere görünümü, uygulamayı klasör üzerine sürükleyerek gruplama, sağ tık seçenekleri ve tek tıkla masaüstüne çıkarma (eject) desteği
- Canlı Hava Durumu Widget'ı: Open-Meteo entegrasyonu (API anahtarsız), 3 günlük tahmin şeridi, anlık şehir arama, yerel önbellek, anlık yenileme düğmesi ve 15 dakikalık periyodik otomatik güncelleme
- Açılışta Kilit Güvenliği: Ayarlar üzerinden açılıp kapatılabilen, PIN ayarlandığında sistem açılışında otomatik devreye giren kilit ekranı koruması
- AI Sistem Asistanı & Görev Çubuğu Mini Sohbeti: Gemini düzeninde avatar+gövde satırları, görev çubuğu üzerinde cam mini AI sohbet balonu, ekrandan anlık görüntü alarak analiz eden "Bak ve Anlat" vizyon gözü, balona dosya bırakma (özetleme/kod analizi) ve Günün Planı widget'ı
- MEB Okul Sertifikası Tam Temizleme: `mebcert-remove` betiği ve arayüz IPC entegrasyonu ile kök sertifikanın sistem ve tarayıcı NSS depolarından eksiksiz kaldırılması
- Tembel Render Düzeltmesi: Kapatılan pencereler 30 sn sonra DOM'dan çıkarıldığında yeniden açılamama sorunu giderildi
- 16 IPC Komutu Eşitlemesi: Canlı ISO kabuğu ve Rust çekirdeğine eksik komutlar (dosya izinleri, sembolik bağlar, kullanıcı yönetimi, depolama sorguları) eklendi
- Güvenlik ve Kimlik Kasası: AI sağlayıcı anahtarları ve hassas veriler Rust tarafındaki şifreli kasaya taşındı; snapshot yedek izinleri 0700/0600 olarak sıkılaştırıldı
- Dağıtım ve Güncelleyici: GitHub Release iş akışına `ayaz-de-latest-amd64.deb` paketi dahil edildi; Ayaz DE tespiti kilidi ile güncelleme doğrulaması güvenli hale getirildi
## 3.6.0 (2026-10-25)
- Düşük RAM (< 4 GB) sistemlerde Eco RAM Modu ilk açılışta varsayılan açık (kullanıcı tercihi yoksa)
- Tembel render: kapatılan pencere 30 sn sonra DOM'dan çıkarılır, iframe kaynakları boşaltılır; yeniden açılışta geri takılır
- Görev çubuğu / başlat menüsü cam zemini ve masaüstü zemini tema değişkenlerine bağlandı
- Yeni temalar: Çınar, Meltem, Kor, Dem, Boğaz; her biri eşleşen duvar kağıdı + ikon seti + vurgu paketiyle
- Duvar kağıdı sayısı 13'e çıktı; tema seçici paketleri Ayarlar'dan tek tıkla değişiyor

## 3.5.0 (2026-10-24)
- Ayaz DE: dosya yöneticisi sağ-tık menüsü, menü çubuğu (Dosya/Düzen/Görünüm), kopyala-yapıştır canlı ilerleme, özellikler/izinler, yazdırma ve "şuraya kopyala"
- Uygulama sabitleme: Başlat menüsüne Sabitle, Araç Çubuna Ekle, Masaüstüne Ekle, Kaldır (sağ tık)
- Güncelleyici repo hedefi düzeltildi (eski 3.4.0 kurulumları 3.5'i görebilir)
- Kapatma/Yeniden Başlatma: sudo NOPASSWD + loginctl polkit zinciri (root şifresi gerekmez)
- Removable/dahili disklerin dosya yöneticisinde görünmesi (udisks otomatik bağlama)
- Aktif oturum kullanıcısı tespit düzeltmesi (SUDO_USER fallback)
- Düşük çözünürlükte Başlat menüsü taşma düzeltmesi
- Repo altyapısı: CI, şablonlar, Dependabot, BUILD-ISO dinamik sürüm

## 3.4.0 (2026-10-20)
- Ayaz DE 3.4: tam sistem teması, bildirim/disk/kullanıcı/apt düzeltmeleri
- Uygulama menüsü düzenleyici, simge sıralama, 8 ikon seti
- RAM optimizasyonu; ISO doğrulama toplamı (SHA256SUMS-3.4.txt)

## 3.3.0 (2026-10-19)
- AI asistan geliştirmeleri, güvenlik sıkılaştırmaları ve sistem onarımları
- Ayaz Güncelleyici: GitHub Releases tabanlı güncelleme kanalı

## 3.2.0 (2026-10-19)
- Sürüm damgaları tutarlılaştırıldı; paketleme akışı düzeltildi

## 3.1.0 (2026-10-18)
- Gerçek donanım açılışı + Wi-Fi firmware kapsama

## 2.0.9 (2026-10-17)
- GRUB menü regresyonu düzeltmesi + kurtarma noktası yetki hatası
