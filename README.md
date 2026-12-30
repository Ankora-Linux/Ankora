<div align="center">
  <img src="assets/logo.png" alt="Ayaz DE Logo" width="200" style="border-radius: 16px; box-shadow: 0 10px 30px rgba(0,0,0,0.8);">
  <br><br>
  <h1>Ankora Linux 5.2.0 (Spark)</h1>
  <p><b>Resmî ana depo · 5.2.0 Spark · Ayaz Desktop Environment (Ayaz DE)</b></p>

  <p>
    <img src="https://img.shields.io/badge/S%C3%9CR%C3%9CM-5.3.0-rc1-ffffff?style=for-the-badge&labelColor=111111" alt="Sürüm">
    <img src="https://img.shields.io/badge/HEDEF-ANKORA_LINUX-2563eb?style=for-the-badge&labelColor=111111" alt="Dağıtım">
  </p>
  <p>
    <a href="https://github.com/Ankora-Linux/Ankora/actions/workflows/ci.yml"><img src="https://github.com/Ankora-Linux/Ankora/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
    <a href="https://github.com/Ankora-Linux/Ankora/actions/workflows/build-iso.yml"><img src="https://github.com/Ankora-Linux/Ankora/actions/workflows/build-iso.yml/badge.svg" alt="ISO Derleme"></a>
    <img src="https://img.shields.io/badge/%C3%87EK%C4%B0RDEK-TAURI_%2B_RUST-059669?style=flat-square&labelColor=111111" alt="Çekirdek">
    <img src="https://img.shields.io/badge/L%C4%B0SANS-GPL--3.0-41a013?style=flat-square&labelColor=111111" alt="Lisans">
  </p>

  <p><a href="https://ankora-linux.github.io/">Web sitesi</a> ·
     <a href="https://github.com/Ankora-Linux/Ankora/releases">Sürümler</a> ·
     <a href="CHANGELOG.md">Sürüm notları</a> ·
     <a href="HARDWARE.md">Donanım uyumu</a> ·
     <a href="SECURITY.md">Güvenlik</a> ·
     <a href="https://www.instagram.com/ankoralinux/">Instagram</a> ·
     <a href="https://x.com/ankoralinux">X</a> ·
     <a href="https://www.youtube.com/@AnkoraLinux">YouTube</a></p>
</div>

## Ana depo

Bu depo, Ankora Linux projesinin resmî ana deposudur. Canlı ISO üretimi,
sistem paketleme, Ayaz DE geliştirme akışı ve dağıtım altyapısı burada
yönetilir.

Depoda yer alan temel bileşenler:

- **Ayaz Desktop Environment (Ayaz DE)**: Rust + WebKitGTK 4.1 (Tauri 2.0)
  üzerine kurulu, hafif masaüstü ortamı (`236` Tauri IPC komutu)
- **Ankora Yapay Zekâ Asistanı**: yerel Ollama ve bulut sağlayıcılarla
  çalışan, beyaz liste denetimli sistem ajanı
- **Yazılım Mağazası ve İç Güncelleme Kanalı**: Flathub/APT kaynaklarını
  birleştiren **565 paketlik** mağaza (`507` `.deb`, `52` Flatpak, `3` vendor,
  `2` sistem eylemi, `1` harici bağlantı) ve yayımlanan `.deb` paketi üzerinden
  sürüm içi yükseltme
- **Çift taban geçişi (`5.2.0 Spark` ve `main` Debian 13 hattı)**:
  Yayımlanan kararlı `5.2.0 (Spark)` sürümü Devuan 6 Excalibur (SysVinit)
  tabanlıdır. Güncel `main` geliştirme dalı ve deneysel `5.2 (Debian)` ön
  sürüm hattı **Debian 13 (Trixie) + `systemd`** tabanına geçirilmiştir;
  debootstrap düşük seviye hattı, UEFI Secure Boot (`shim-signed`), Btrfs
  Zaman Makinesi (`/@` ve `/@home`), GRUB/Plymouth Spark temaları, MEB okul
  sertifikasyon araçları, CUPS/SANE yazıcı ve tarayıcı altyapısı sunulur
- **ISO üretim betikleri ve doğrulama araçları**

Ayaz DE yalnız **Ankora Linux** ile dağıtılır. Tek kaynaklı ikili dosya
`/usr/bin/ayaz-de` (`/usr/bin/ayaz` bunun sembolik bağıdır) hem canlı ISO
içine yerleştirilir hem de yardımcı betikler ve sudoers tanımıyla birlikte
`ayaz-de-latest-amd64.deb` paketine derlenip GitHub Releases sayfasına yüklenir.
Kurulu `4.7.x`, `5.0.x` ve `5.1.x` sistemler **Ayaz Güncelleyici** üzerinden
sürüm içi güncelleme alır; `4.6.x` (Daedalus) tabanından `5.x` (Excalibur)
sürümüne geçiş için temiz ISO kurulumu gerekir.

## Ayaz DE nedir?

Ayaz DE, Ankora Linux için geliştirilmiş hafif ve kiosk odaklı bir masaüstü
ortamıdır. GNOME ve KDE'nin aksine arayüz tamamen Rust + WebKitGTK 4.1
(Tauri 2.0) üzerine kurulur; pencere yönetimi, panel, başlat menüsü,
dosya yöneticisi, yazılım merkezi ve ayarlar tek bir yerel webview
kabuğunda yaşar. Sistem, kalıcı DOM ağacı yerine tembel görünüm devri
kullanır: kapatılan pencere 30 saniye sonra DOM'dan çıkarılır ve
kaynakları boşalır; yeniden açılışta geri takılır.

Ölçülen kaynak kullanımı ve bellek politikası:

- **QEMU 11.2.0 canlı oturum ölçümü (`2048 MB` RAM, `2` vCPU, `5.2.0 Spark`):**
  Yayımlanan son kararlı `5.2.0 Spark` (`4af63529`) sürümünde **net boşta RAM
  kullanımı `341 MB`** (önceki `639f9ae6` ön derlemesinde `382 MB`, `5.1.5`
  sürümünde `491,5 MB`), `127` süreç ve `0` dış açık port olarak ölçülmüştür.
  `main` dalındaki Debian 13 (Trixie) + `systemd` tabanlı deneysel
  `5.2 (Debian)` hattında canlı QEMU toplam sistem RAM ölçümü (`<= 600 MB`
  hedefi) ISO derlemesi sonrası ayrıca doğrulanacaktır.
- **Çok katmanlı bellek motoru (`memory.rs`, `ram-optimizer.js` ve `ankora-mem-tune`):**
  WebKitGTK 4.1 C API üzerinden RAM boyutuna uyarlanabilir
  `WebKitMemoryPressureSettings` ve `WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER`,
  açılış sonrası `malloc_trim(0)`, modüler `RamOptimizer` önbellek temizliği,
  Linux 6.12 `THP=madvise`, `MGLRU` ve **ZRAM** (`zstd`/`lz4`, RAM'in `%50`'si)
  birlikte çalışır.
- **Çift dil (TR / EN) kabuk ve sistem:** Açılış sihirbazı, GRUB canlı oturum
  seçeneği ve çalışma anı arayüz çevirisi (`src/js/i18n.js`) Türkçe ve İngilizce
  olarak sunulur; klavye düzeninde Türkçe, İngilizce, Almanca, Fransızca ve
  İngiliz (GB) seçenekleri bulunur.

## Özellikler

### Masaüstü ve 5.2.0 Spark Yenilikleri

* **5 masaüstü yüzü (`Arduvaz` [varsayılan], `Bostan`, `Bakır`, `Cıvata`, `Klasik`, `Yüz 5 Kıyı`) ve 12 tam sistem teması**:
  Aydınlık, Arduvaz Koyu, Klasik Koyu, Gece Yarısı, Nordik, Orman, Kor,
  Arktik, Bakır, Bostan, Cıvata ve Cumhuriyet temaları (artı özel tema desteği)
  ile kabuk düzenleri arasında anında geçiş yapılabilir; açık iç ve harici
  X11 uygulamaları (Brave, VLC, LibreOffice vb.) tüm yüzlerin dock ve
  panellerinde listelenir. `main` dalında tam ekran duvar kâğıdı ve tek perde
  bulanıklık (`blur(10px)`) kullanan kilit ekranı ile CSS `@layer` katman
  mimarisini içerir.
* **14 duvar kağıdı seçici kartı (SVG + fotoğraf)**: Kobalt Dalgalar, Kozmik
  Küreler, Karlı Şafak, Gece Zirve Yolu, Sonbahar Sisi ve yüzlere özel fotoğraf
  arka planların yanında vektörel SVG duvar kağıtları Ayarlar içinden seçilebilir.
* **Komut Merkezi (`Alt+Space`), Hızlı Bakış ve Pencere Yerleşimleri (`src/js/spark-shell.js`)**:
  Uygulama, ayar, dosya ve hesap makinesi araması sunan Komut Merkezi; önizleme
  kısayoluyla Hızlı Bakış (Quick Look); üçlü sütun dahil Snap Layouts ve Odak Modu.
* **Sıfır bağımlılıklı Linux `inotify` izleyici**: Masaüstü, uygulama menüsü ve
  çöp kutusu değişiklikleri çekirdek olaylarıyla izlenir.
* **Dinamik Ada (Dynamic Island)**: Ekranın üstünde mat kapsül: MPRIS medya
  oynatıcı kontrolleri, bildirim tostları, indirme ilerlemesi, mikrofon/kayıt/DND
  durumları, AI işlem mikro etkileşimi ve canlı CPU/RAM telemetrisi.
* **Btrfs Zaman Makinesi ve deneysel Wayland oturumu**: Calamares kurulumunda
  varsayılan `/@` ve `/@home` Btrfs alt birimleri, yükseltme öncesi otomatik
  anlık görüntü + GRUB girişi yenileme (`ankora-pre-upgrade-snap.sh`) ve
  `labwc` tabanlı deneysel `ayaz-wayland-session` seçeneği.
* **Görev çubuğu ve başlat menüsü (`Super` / `Ctrl+Space`)**: Ortalanmış düzen;
  atomik `~/.config/ankora/taskbar-pins.json` kaydıyla Başlat menüsüne, Araç
  Çubuğuna ve Masaüstüne sabitleme.
* **Dosya yöneticisi ve çöp kutusu**: Kes/kopyala/yapıştır ilerleme çubukları,
  özellikler/izinler penceresi, çıkarılabilir disk algılama, RFC-2396 uyumlu
  çöp kutusu çözümleme, harici `.Trash-<uid>` desteği ve `.deb`/`.AppImage`
  grafik paket kurucu.
* **Fatih Kalem 2 ve ETA dokunmatik tahta desteği**: FAZ 1/2/3 etkileşimli
  tahtalar için `eta-touchdrv` `0.5.1` (`VID 6615` / `2621`, `main` dalında
  `systemd` + udev; kararlı `5.2.0` içinde SysVinit + udev köprüsü) ve 4 noktalı
  kalibrasyon aracı.
* **MEB Okul Sertifikası**: `sertifika.meb.gov.tr` ve sabitlenmiş SHA-256 yedek
  kaynaklı `meb-cert` kurulumu ile `mebcert-remove` eksiksiz kaldırma akışı.

### Yazılım Mağazası ve Güncelleme

* **565 doğrulanmış paket**: okul/eğitim, bilim, geliştirme, medya, grafik,
  ağ, ofis ve sistem kategorilerinde (`507` `.deb`, `52` Flatpak, `3` vendor,
  `2` sistem eylemi, `1` harici bağlantı); kaynak rozetleri (Flathub / Devuan
  APT / Sistem deposu), uygulama detay görünümü, mimari uyum tespiti.
* **Ekosistem & Uyumluluk Araçları**: İlk Açılış (OOBE) düzen ve dil seçicisi,
  Telefon Bağlantısı QR köprüsü, **Ankora Web Mağazası (WebApp)**, Windows
  Uygulama Kapsülü (`ankora-win-runner.sh`) ve Oyun & Windows Uyumluluk
  Merkezi (Steam Proton, Heroic, Lutris, Bottles, Wine).
* **Ayaz Güncelleyici**: GitHub Releases tabanlı sürüm kontrolü ve doğrulamalı
  güncelleme (`ayaz-update-helper --fetch-and-install`); paketi doğrudan root
  izole dizininde indirir, SHA-256 ve isteğe bağlı `gpgv` imzasını doğrular,
  hata halinde önceki sürüme otomatik geri döner (rollback).

### Yapay Zekâ Ajanı

* **Sağlayıcılar:** Ollama (localhost, tek tıkla yerel model indirme),
  Google Gemini, Groq, OpenAI, OpenRouter, Anthropic ve Antigravity yerel
  köprü desteği; seçim panelden yapılır.
* **Görüntü anlama ("Ekranı İzle", "Bak ve Anlat")**: Gemini, OpenAI ve
  OpenRouter görüntü girdisi kabul eder; Ollama ve Groq metin notu verir.
* **Beyaz liste denetimli eylemler**: `28` izinli yardımcı ikili
  (`ALLOWED_UTILITIES`) ve doğrulamalı ajan eylemleri; her yürütme tek
  vuruşluk jeton ister, jeton başka eylemde yeniden kullanılamaz.
* **Kasa:** AI sağlayıcı anahtarları Rust tarafındaki şifreli kasada
  tutulur (`get_ai_credential`), düz `localStorage`'a yazılmaz.
* **Mini sohbet balonu ve Sistem Doktoru**: Görev çubuğu ve yüzlerde sağ
  üst balon; dosya bırakma (özetle/kod analiz) ve `ankora-doctor` (`7/7`)
  ile tek tıkla sistem teşhis/onarım eylemi.

### Güvenlik

* **Kilit ekranı ve pano koruması**: Girişim sınırlayıcı (`LOCK_ATTEMPTS`),
  30 saniyelik tek vuruşluk kilit açma yetkisi, `main` dalında kurulu sistemlerde
  kabuksuz `unix_chkpwd` parola doğrulaması (`verify_lock_credentials`),
  `ankora_lock_on_startup` ve kilitliyken pano sızıntısı engeli.
* **Tauri 2.0 IPC ve sıkı CSP**: `withGlobalTauri: false`, `dragDropEnabled: false`;
  `tauri.conf.json` ve `index.html` aynı CSP dizesini paylaşır (`script-src 'self' file:`,
  `object-src 'none'`; `img-src`, `connect-src`, `frame-src` beyaz listelidir).
* **Çalışma anı WebKitGTK sandbox denetimi**: `xinitrc`, `ayaz-session` ve
  `ayaz-de` açılışta `bubblewrap` (`bwrap --ro-bind / / /bin/true`) testini
  çalıştırır; unprivileged user namespace destekleyen çekirdeklerde WebKit
  sandbox açık tutulur.
* **En az ayrıcalık, `ufw` ve kapsül izolasyonu**: Paket kurma/kaldırma, USB
  yazma/biçimlendirme ve anlık görüntü işlemleri için `pkexec` ile yönetici
  onayı istenir; USB yardımcıları yalnızca çıkarılabilir/USB taşıma
  aygıtlarına yazar (`validate_usb_block_device`); `ankora-win-runner.sh`
  kapsül işlemlerinde slug ve kanonik yol (`readlink -f`) denetimi uygular.
* **Bağımlılık, gizli bilgi ve imza bütünlüğü**: CI hattında `cargo audit`,
  `npm audit`, SHA-256 doğrulamalı Gitleaks taraması (`secret-scan.yml` +
  `.gitleaks.toml`) çalıştırılır ve sürüm varlıkları `SHA256SUMS` + isteğe
  bağlı GPG `.asc` imzalarıyla yayımlanır.
* **Güvenlik geçmişi**: Ayrıntılar `CHANGELOG.md` ve `SECURITY.md` dosyalarındadır.

### Sistem

* **Taban Sistem (`main`: Debian 13 Trixie + `systemd` | Kararlı `5.2.0`: Devuan 6.0 Excalibur + SysVinit)**:
  `main` geliştirme dalında `systemd`, `systemd-sysv`, `libpam-systemd`,
  `live-config-systemd`, `deb.debian.org` (`trixie`, `trixie-updates`) /
  `security.debian.org/debian-security` (`trixie-security`) depoları ve resmi
  `debian-archive-keyring.gpg` anahtarlığı kullanılır; `ufw` güvenlik duvarı
  öntanımlı etkinken tek kaynak `ankora-zram.service` (`zramswap.service`
  maskeli) ile bellek sıkıştırılır. Yayımlanan kararlı `5.2.0 (Spark)`
  sürümü ise Devuan 6.0 Excalibur (SysVinit) tabanını korur.
* **Hibrit canlı ISO & UEFI Secure Boot**: Aynı dosya hem BIOS (`isohdpfx` MBR)
  hem UEFI (`GPT bas-dat`, `shim-signed` + `grub-efi-amd64-signed`, `EFI/BOOT`,
  `EFI/debian`, `EFI/devuan`) firmware'den başlatılabilir; derleme sonunda
  sistem alanı bayt düzeyinden doğrulanır ve CI'da QEMU BIOS/UEFI önyükleme
  duman testinden geçirilir.
* **GPU firmware ve çevre birimi desteği**: AMD/Radeon (`firmware-amd-graphics`),
  Intel ve Wi-Fi firmware paketleri, **CUPS** yazıcı ve **SANE** tarayıcı
  altyapısı ISO üretim hattında öntanımlı kurulur (ayrıntılar için bkz. [HARDWARE.md](HARDWARE.md)).

## İndir

En son sürüm [GitHub Releases sayfasında](https://github.com/Ankora-Linux/Ankora/releases/latest) yayımlanır:

| Asset | Amaç |
|---|---|
| `ankora-linux-<sürüm>-ayaz-amd64.iso` | Canlı ISO: USB'ye yazdırıp başlatılır |
| `ankora-linux-<sürüm>-ayaz-amd64.iso.sha256` | ISO SHA-256 bütünlük özeti |
| `ayaz-de-latest-amd64.deb` | Excalibur tabanlı (`4.7.x` / `5.x`) sürüm içi masaüstü ve yardımcı güncelleme paketi |
| `ayaz-de-latest-amd64.deb.sha256` | `.deb` SHA-256 bütünlük özeti |
| `SHA256SUMS` (+ isteğe bağlı `.asc` imzalar) | Birleşik sağlama toplamı ve GPG imza dosyaları |

Bütünlük ve (anahtar yayınlandığında) GPG imza doğrulaması:

```bash
sha256sum -c SHA256SUMS
# İsteğe bağlı GPG imza doğrulaması (imza dosyaları mevcutsa):
gpg --verify SHA256SUMS.asc SHA256SUMS
```

Not: `4.6.x` (Devuan 5 Daedalus / Tauri 1.5) kurulu sistemlerden `5.x`
(Devuan 6 Excalibur / Tauri 2.0) sürümüne yerinde `.deb` yükseltmesi
yapılmaz; lütfen canlı ISO ile temiz kurulum yapın.

## USB'ye yazdırma ve başlatma

ISO hibritleştirilmiştir: aynı imaj BIOS ve UEFI firmware'den başlatılabilir.
Yazdırmadan önce doğru disk harfini belirleyin (`lsblk -d -o NAME,SIZE,MODEL`)
ve yazdırma hedefinin başında bölüm numarası **olmayan** cihaz
(`/dev/sdX`, `/dev/sdb` gibi) kullandığınızdan emin olun:

```bash
# Uyarı: /dev/sdX yerine kendi cihazınızı yazın. Yanlış hedef diskteki
# tüm verileri siler.
sudo dd if=ankora-linux-5.2.0-ayaz-amd64.iso of=/dev/sdX bs=4M oflag=direct status=progress
sync
```

`dd` yerine Balena Etcher veya Rufus (ikisinde de **DD modunu** seçin)
görsel yazıcılar da kullanılabilir. ISO'yu dosya olarak kopyalamak değil,
**imaj yazdırma** şarttır; aksi takdirde önyükleme yapmaz.

Belleği cihaza taktıktan sonra bilgisayarın BIOS/UEFI önyükleme menüsünden
belleği seçin. Canlı sistemi başlatmak diskteki verilere dokunmaz;
kurulum istediğinizde masaüstündeki "Sistemi Kur" simgesi Calamares
Kurulum Sihirbazı'nı açar ve adım adım yol gösterir.

## Sanal makinede çalıştırma

Canlı ISO, VirtualBox ve QEMU altında açılır. Önerilen ayarlar:

| Ayar | Değer |
|---|---|
| Grafik denetleyicisi | QEMU: `std` (`VGA`) veya `Virtio`; VirtualBox: `VBoxSVGA` veya `VMSVGA` (64 MB+ VRAM) |
| Video belleği | 64 MB veya üzeri |
| 3D hızlandırma | Kapalı (canlı VM oturumunda) |
| Bellek | 2048 MB veya üzeri |
| Önyükleme sırası | DVD/ISO ilk sırada; disket yok |

VMSVGA + 16 MB video belleği birleşiminde sanal GPU sürücüsü
kilitlenebiliyor. Bu durumda video belleğini yükseltin ya da GRUB menüsünden
**Güvenli Mod (Failsafe)** (`nomodeset`) ile açın. Masaüstü başlatılamazsa
hata, `/tmp/ayaz.log` günlüğüyle birlikte bir terminal penceresinde gösterilir.

## Sürüm dağıtımı ve güncellenme akışı

```text
git tag v5.2.0           # Kararlı sürüm (Latest)
git tag v5.2.0-debian    # Deneysel Debian 13 ön sürümü (Pre-release: "Ankora Linux 5.2 (Debian)")
git push origin <etiket>
```

`build-iso.yml` iş akışı tetiklenir ve sırasıyla:

1. Sürüm damgalarını doğrular (`tauri.conf.json` = `VERSION` = `Cargo.toml`
   = `Cargo.lock` = `package.json`).
2. Güvenlik ve bütünlük denetimini çalıştırır (`verify_all.py`, `validate_yaml.py`,
   `verify_plymouth.py`, `test_bridge_logic.py`, `test_store_data.js`,
   `test_x11_openbox_smoke.py --xml-only`, `test_iso_usb_multimonitor_gates.py`,
   `test_debian13_systemd_ram_gates.py`, `cargo audit`).
3. Ayaz DE `.deb` paketini derler (`scripts/package-deb.sh`).
4. `build-iso.sh` ile hibrit canlı ISO'yu üretir ve sistem alanını bayt
   düzeyinde doğrular (MBR 1 `0x80`, MBR 2 `0xef`, GPT `EFI PART`, `isohdpfx`).
5. `SHA256SUMS` (+ isteğe bağlı GPG `.asc`) üretir, ISO'da GRUB `bg.png`/sürüm
   kapısı ve paket manifesti denetimini çalıştırır, QEMU BIOS/UEFI önyükleme
   kanıtı alır ve `publish-release` ile GitHub Releases'a yükler. `-` içeren
   etiketler (`v5.2.0-debian` gibi) kararlı `Latest` sürümünü ve web sitesi
   indirme bağlantısını ezmemek için otomatik olarak `prerelease: true` ile
   yayınlanır (`-debian` etiketleri `Ankora Linux 5.2 (Debian)` başlığını alır).

## Dizin yapısı

```text
Ankora/
├── .github/workflows/
│   ├── build-iso.yml            # Canlı ISO + DEB + QA + QEMU test + yayın akışı
│   ├── ci.yml                   # Kalite denetimi (cargo check/clippy/audit, 5 dosya sürüm uyumu, sözleşme/UI testleri)
│   └── secret-scan.yml          # SHA-256 doğrulamalı Gitleaks gizli bilgi taraması
├── .gitleaks.toml               # Klavye kısayolu yanlış pozitif istisnası
├── assets/                      # Logo, duvar kağıdı önizlemeleri, masaüstü ekran görseli
├── scripts/
│   ├── ankora-boot-health.sh    # Btrfs / açılış sağlığı doğrulama betiği
│   ├── ankora-doctor.sh         # Sistem doktoru ve hızlı onarım aracı
│   ├── ankora-grub-default      # Kurulum aracının /etc/default/grub yazımı
│   ├── ankora-pre-upgrade-snap.sh # Yükseltme öncesi Btrfs anlık görüntü ve GRUB yenileme
│   ├── ankora-updater-sudoers   # Dar kapsamlı sudoers güncelleme/bakım izinleri
│   ├── ankora-win-runner.sh     # Windows Uygulama Kapsülü (izole Wine öneki)
│   ├── ayaz-ctl                 # Masaüstü ve X11 uyumluluk köprüsü (Super debounce)
│   ├── ayaz-pkg-helper.sh       # Root yetkisiyle paket ve çıkarılabilir USB yardımcısı
│   ├── ayaz-session             # Ayaz DE X11 oturum başlatıcı (openbox + ayaz-de)
│   ├── ayaz-wayland-session     # Deneysel labwc Wayland oturumu
│   ├── ayaz-update-helper.sh    # Doğrulanmış --fetch-and-install .deb güncelleyici + rollback
│   ├── build-iso.sh             # Hibrit canlı ISO derleme betiği (iso-stages/ ile)
│   ├── eta-touchdrv             # FATİH FAZ/eGalax/ETAP dokunmatik tahta sürücü yardımcısı
│   ├── grub-theme-ankora/       # GRUB teması (bg.png.b64 dahil)
│   ├── iso-stages/              # 01-debootstrap, 02-chroot-setup, 02b-core-tuning, 03-desktop-assets, 04-squashfs-iso
│   ├── openbox-rc.xml           # X pencere yöneticisi yapılandırması
│   ├── package-deb.sh           # Tam Ayaz DE .deb paketleme
│   ├── plymouth-theme-ankora/   # Açılış Spark splash teması
│   └── xinitrc                  # X oturum başlangıç betiği (/usr/bin/ayaz-de + bwrap denemesi)
├── src/                         # Arayüz
│   ├── css/                     # Kabuk, kilit ekranı, Kıyı rafı ve performans katmanları (5 dosya)
│   ├── js/                      # 24 modüler alt sistem (core, wm, store [565 paket], store-modern, apps, files, desktop, display-manager, drive-store, ecosystem, focus-guard, guide, i18n, kiyi-shelf, ram-optimizer, settings, settings-hw, shell-surfaces, shell-ui, spark-shell, surface-roles, system, window-switcher, wm)
│   ├── app.js                   # Ayaz DE ana başlatıcısı (orchestrator)
│   ├── faces.js                 # Masaüstü yüzleri (Arduvaz, Bostan, Bakır, Cıvata, Klasik, Yüz 5 Kıyı) ve dock senkronu
│   ├── faces.css                # Yüzlere özel tasarım kuralları ve açık yüzey kontrastı
│   ├── guide-store.css          # Rehber ve mağaza yüzeyi stilleri
│   ├── index.html               # Masaüstü, kilit ekranı, pencereler, başlat menüsü, mağaza
│   ├── style.css                # Tasarım sistemi, CSS @layer katmanları ve 12 tema
│   └── wallpaper-*.{svg,jpg}    # Vektörel SVG ve fotoğraf duvar kağıtları
├── src-tauri/                   # Rust arka ucu (Tauri 2.0, 236 IPC komutu)
│   ├── Cargo.toml
│   ├── tauri.conf.json          # Kiosk pencere kuralları, CSP, sürüm damgası
│   └── src/                     # main.rs, ai.rs, common.rs, display.rs, files.rs, hardware.rs, installer.rs, memory.rs, power.rs, security.rs, shell_surfaces.rs, spark_compat.rs, storage.rs, store.rs, system.rs, terminal.rs, tests.rs, updater.rs, webapps.rs, wm.rs
├── docs/dev-orchestrator/       # Yapılandırma orkestratörü ve beceri tanımları
├── tests/
│   ├── test_bridge_logic.py     # Tek kaynak arka uç, kilit/tarayıcı ve güvenlik sözleşme testleri
│   ├── test_debian13_systemd_ram_gates.py # Debian 13, systemd, ZRAM/UFW ve RAM kapıları
│   ├── test_iso_usb_multimonitor_gates.py # ISO/USB/polkit ve çoklu monitör kapıları
│   ├── test_store_data.js       # Mağaza veri doğrulama testi (565 paket)
│   ├── test_ui_comprehensive.py # Headless tarayıcıda tema, yüz, kilit ekranı, dock ve mağaza testi
│   ├── test_x11_openbox_smoke.py # X11 + Openbox XML ve Xvfb duman testi
│   ├── validate_yaml.py         # GitHub Actions ve Calamares YAML doğrulaması
│   ├── verify_all.py            # ISO/GRUB/plymouth/kurulum betik yapısı denetimi
│   └── verify_plymouth.py       # Plymouth Spark betik sözleşme denetimi
├── third_party/                 # Devuan keyring, Fatih Kalem 2, üçüncü parti paketler
├── AGENTS.md                    # Depo geliştirici kuralları ve oturum hafızası
├── CHANGELOG.md                 # Sürüm notları
├── HARDWARE.md                  # Desteklenen donanım ve akıllı tahta uyumluluk tablosu
├── LICENSE                      # GPL-3.0
├── SECURITY.md                  # Güvenlik mimarisi ve tehdit modeli
├── VERSION                      # Tek sürüm dosyası (5.2.0)
├── package.json
└── README.md
```

## Geliştirme ve derleme

### Gereksinimler

* Rust (`https://sh.rustup.rs`)
* Node.js v22 (veya v18/v20)
* Debian/Devuan kütüphaneleri:
  ```bash
  sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential curl wget file libssl-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev bubblewrap xdg-dbus-proxy
  ```

### Geliştirme modunda çalıştırma

```bash
cargo install tauri-cli --version "^2"
cargo tauri dev
```

Yapı değişimlerinde hızlı sözdizimi ve sözleşme kapısı:

```bash
node --check src/app.js
node --check src/faces.js
for f in src/js/*.js; do node --check "$f"; done
for f in scripts/*.sh scripts/iso-stages/*.sh scripts/ayaz-session scripts/xinitrc scripts/ayaz-ctl scripts/eta-touchdrv; do bash -n "$f"; done
python3 tests/verify_all.py         # ISO/GRUB/plymouth/kurulum betik denetimi
python3 tests/test_bridge_logic.py  # Tek kaynak Tauri 2 ve güvenlik sözleşme testleri
node tests/test_store_data.js       # Mağaza veri doğrulaması (565 paket)
```

### Üretim derlemesi (Canlı ISO ve `.deb`)

```bash
sudo bash scripts/build-iso.sh
sudo bash scripts/package-deb.sh
```

Sürüm damgası her sürümde beş dosyada da güncellenmelidir:
`src-tauri/tauri.conf.json` (tek kaynak), `VERSION`, `src-tauri/Cargo.toml`,
`src-tauri/Cargo.lock`, `package.json`. CI bu beşi karşılaştırır ve uyuşmazlıkta işi durdurur.

## Web sitesi ve topluluk

- Site: [https://ankora-linux.github.io/](https://ankora-linux.github.io/)
- Hata bildirimi: depo GitHub **Issues** sekmesi.
- Güvenlik açığı bildirimi: `linuxankora@gmail.com` adresine e-posta
  gönderin; duyarlı bildirimleri genel Issues'ta açmayın.
- Sosyal medya: [Instagram](https://www.instagram.com/ankoralinux/) ·
  [X](https://x.com/ankoralinux) ·
  [YouTube](https://www.youtube.com/@AnkoraLinux).

## Lisans

Bu proje GNU General Public License v3.0 ile lisanslıdır; tam metin
`LICENSE` dosyasındadır.
