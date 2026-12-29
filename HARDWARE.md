# Ankora Linux Donanım Uyumluluk Rehberi (5.2.0 Spark & Debian 13 Hattı)

Bu belge; yayımlanan kararlı **Ankora Linux 5.2.0 "Spark"** (Devuan 6.0 Excalibur tabanlı, SysVinit) ile güncel `main` geliştirme dalındaki deneysel **5.2 (Debian)** (**Debian 13 Trixie + systemd**, Linux 6.12 LTS ve Ayaz DE Tauri 2.0 / WebKitGTK 4.1) için hedeflenen donanım profillerini ve doğrulama durumunu listeler.

> **Doğrulama durumu:** Yayımlanan kararlı `v5.2.0` ("Spark", `4af63529`) sürümünde 2 GB QEMU canlı testinde `341 MB` net boşta RAM (önceki `639f9ae6` ön derlemesinde `382 MB`, `986,8 MB` `zstd` ZRAM, `127` süreç, `0` dış port, `ankora-doctor` `7/7`) ve BIOS/UEFI önyükleme doğrulanmıştır. `main` dalındaki **Debian 13 (Trixie) + systemd** (`5.2 (Debian)`) hattı için canlı QEMU RAM ölçümü ve gerçek fiziksel donanım (FATİH FAZ 1/2/3 tahtalar, dizüstü güç eşikleri ve çıplak metal kurulum) doğrulaması henüz tamamlanmamıştır.

---

## 1. Etkileşimli Akıllı Tahtalar (FATİH Projesi)

Ankora Linux; okullardaki FAZ 1, FAZ 2 ve FAZ 3 etkileşimli tahtaların kızılötesi (IR) ve kapasitif dokunmatik çerçevelerini `scripts/xinitrc`, `scripts/ayaz-session`, `scripts/99-faz-touch.conf`, `scripts/99-faz-touch.rules` ve `scripts/eta-touchdrv` üzerinden yönetir. `ayaz-pkg-helper.sh` içindeki `vendor_eta_touchdrv` akışı resmî Pardus ETAP 25 `eta-touchdrv` (`0.5.1`) paketini sabitlenmiş SHA-256 doğrulamasıyla kurar ve `main` dalında `systemd` + udev (`99-ankora-eta-touchdrv.rules`) köprüsüyle (kararlı `5.2.0` içinde SysVinit + udev) çalıştırır.

| Tahta Nesli | Üretici | Dokunmatik Çerçeve | Yazılım Desteği | Donanımda Doğrulandı |
| :--- | :--- | :--- | :--- | :--- |
| **FAZ 1** | Vestel | IR / eGalax (USB HID, `VID 6615`/`2621`) | `evdev` yönlendirmesi + `eta-touchdrv` `0.5.1` SysVinit/udev köprüsü + 4 noktalı GTK3 kalibratör | Hayır |
| **FAZ 2** | Vestel | IR, çoklu dokunmatik | `libinput` + `eta-touchdrv` + `xinput-calibrator` | Hayır |
| **FAZ 3** | Arçelik / Vestel | IR / kapasitif HID | `eta-touchdrv` + `xinput-calibrator`, UEFI Secure Boot (`shim-signed`) uyumu | Hayır |

### Akıllı Tahta ve Okul Yazılımları
* **Fatih Kalem 2 (`fatih-kalem`)**: ISO içinde yerleşik gelir; ekran üzerindeki her pencerenin üstüne çizim, fosforlu kalem ve şekil ekler.
* **MEB Sertifikası (`meb-cert`)**: Yazılım Mağazası > Okul & Eğitim sekmesinden `sertifika.meb.gov.tr` ve sabitlenmiş SHA-256 yedek kaynağı üzerinden `CA:TRUE` doğrulamasıyla sistem ve tarayıcı (`~/.pki/nssdb`) sertifika deposuna kurulur.
* **OpenBoard, GeoGebra, Scratch 3, GCompris, Stellarium**: Yazılım Mağazası üzerinden doğrudan kurulabilir.

---

## 2. Ekran Kartları (GPU) ve Görüntü Sürücüleri

Canlı ISO imajında açık kaynak Mesa sürücüleri ve ikili (binary) çekirdek firmware paketleri (`firmware-linux-free`, `firmware-linux-nonfree`, `firmware-amd-graphics`, `firmware-misc-nonfree`) birlikte yer alır. `4 GB` üstü GPU'larda donanımsal VSync, düşük donanımda otomatik yazılım kipine düşüş uygulanır.

| GPU Ailesi | Örnek Modeller | Çekirdek / Mesa Sürücüsü | Firmware / Durum |
| :--- | :--- | :--- | :--- |
| **AMD / ATI Eski Nesil (TeraScale)** | Mobility Radeon HD 4300, HD 4350, HD 4500, HD 5450 | `radeon` + Mesa `r600` | `/lib/firmware/radeon` ISO içinde doğrulanır, boşsa derleme durur. Fiziksel donanımda tam doğrulama bekleniyor. |
| **AMD GCN / RDNA** | Radeon RX 400/500, Vega APU, RX 6000 | `amdgpu` + Mesa `radeonsi` | `/lib/firmware/amdgpu` yerleşik; donanımsal hızlandırma açık. |
| **Intel Entegre GPU** | GMA 4500, HD 2000/3000/4000, UHD 600, Iris Xe | `i915` + Mesa `crocus` / `iris` | Ek paket gerektirmez; tam KMS ve WebKitGTK uyumu. |
| **NVIDIA (Eski ve Orta Nesil)** | GeForce GT 210, GT 710, GTX 750/960/1050 | `nouveau` (açık kaynak) | Canlı oturumda `nouveau` ile açılır. Görüntü sorunu yaşanırsa önyükleme menüsünden **Güvenli Grafik (nomodeset)** seçilebilir. |

---

## 3. Düşük Bellekli Bilgisayarlar ve ZRAM / Bellek Politikası

Ankora Linux 5.2.0 Spark, eski masaüstü ve dizüstü bilgisayarlarda performans kaybı olmadan bellek baskısını azaltmak için çok katmanlı bellek yönetimi uygular:

* **ZRAM algoritması ve boyutu:** `zstd` > `lz4` > `lzo`; toplam fiziksel RAM'in `%50`'si (`DISKSIZE = MemTotal / 2`), takas önceliği `100`, `vm.swappiness=130`.
* **Çekirdek ve çalışma anı ayarı (`ankora-mem-tune` + `memory.rs`):** Linux 6.12 üzerinde `transparent_hugepage=madvise`, `MGLRU` (`0x0007`), `vm.vfs_cache_pressure=100`, WebKitGTK 4.1 C API bellek baskısı (`WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER`) ve açılış sonrası `malloc_trim(0)` uygulanır. `4 GB` üstü sistemlerde `JSC_useDFGJIT` açık tutulur.
* **Ölçülen QEMU 11.2.0 canlı bellek değerleri (`2048 MB` RAM, `2` vCPU):**
  * **Ankora Linux 5.1.5:** `491,5 MB` net boşta RAM (`128` süreç, `986,8 MB` `zstd` ZRAM).
  * **Ankora Linux 5.2.0 Spark (`639f9ae6` / `4af63529`):** **`382 MB`** (`639f9ae6` ön derleme) ve **`341 MB`** (`4af63529` final) net boşta RAM (`986,8 MB` `zstd` ZRAM).
  * **Debian 13 + systemd (`main` / deneysel `5.2 (Debian)`):** ISO derlemesi ve QEMU canlı RAM ölçümü bekleniyor.

| Bellek Miktarı | Öneri |
| :--- | :--- |
| **2 GB RAM** | Canlı oturum açılır (`382 MB` net boşta RAM); ağır harici tarayıcı sekmeleri + ofis eşzamanlı kullanımında ZRAM devreye girer. |
| **4 GB RAM** | Tüm yüzler, günlük kullanım ve ofis işleri için önerilen alt sınır. |
| **8 GB+ RAM** | Yerel AI (Ollama) modelleri ve Windows Uygulama Kapsülü için önerilir. |

---

## 4. Yazıcı, Tarayıcı ve Çevre Birimleri

5.2.0 Spark ISO üretim betiklerinde yazdırma ve belge tarama altyapısı öntanımlı olarak kurulur:

* **Yazıcı Desteği (CUPS)**: `cups`, `cups-client`, `cups-bsd`, `printer-driver-gutenprint` ve `system-config-printer` kurulu gelir. `main` dalında `cups.socket` soket aktivasyonuyla (kararlı `5.2.0` içinde SysVinit `cups` servisiyle) talep üzerine dinler (`127.0.0.1:631`); `ankora` kullanıcısı `lp` grubuna üyedir.
* **Tarayıcı Desteği (SANE)**: `sane-utils`, `libsane1` ve `simple-scan` (Belge Tarayıcı) kurulu gelir; `ankora` kullanıcısı `scanner` grubuna üyedir.
* **Kablosuz Ağ ve Ses**: `firmware-iwlwifi`, `firmware-realtek`, `firmware-atheros`, `firmware-brcm80211`, PipeWire / WirePlumber ve Bluetooth (`bluez`, `blueman`) yerleşiktir.

---

## 5. Sanal Makine Ayarları (QEMU / KVM, VirtualBox, VMware)

Ayaz DE oturum başlatıcısı (`scripts/xinitrc` ve `scripts/ayaz-session`), DMI kimliklerinden sanal makine ortamını otomatik algılar ve sanal GPU sürücülerindeki (VMSVGA / QXL) DRI çökmelerini önlemek için `LIBGL_ALWAYS_SOFTWARE=1` (Mesa `llvmpipe`) değişkenini devreye alır.

| Sanallaştırma Platformu | Önerilen Görüntü Denetleyicisi | Önerilen Bellek / CPU | Notlar |
| :--- | :--- | :--- | :--- |
| **QEMU / KVM (virt-manager)** | `std` (`VGA`) veya `Virtio` | En az 2048 MB RAM, 2 vCPU | BIOS (`isohdpfx`) ve UEFI (`OVMF`, `shim-signed`) önyüklemesi QEMU 11.2.0 üzerinde doğrulandı. |
| **Oracle VirtualBox** | `VMSVGA` / `VBoxSVGA` (64 MB+ VRAM, 3B hızlandırma kapalı) | En az 2048 MB RAM, 2 vCPU | `xrandr` düşük çözünürlüğü otomatik olarak `1280x800` veya `1024x768` seviyesine yükseltir. |
| **VMware Workstation / Player** | Varsayılan SVGA | En az 2048 MB RAM, 2 vCPU | Fiziksel disk kurulumu için en az 16 GB sanal disk önerilir. |
