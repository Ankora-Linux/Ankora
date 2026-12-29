# AGENTS.md: Ankora Linux / Ayaz DE

Bu depo, Ankora Linux projesinin resmî ana deposudur. Burada Ayaz Desktop Environment (Ayaz DE) geliştirilir, paketlenir ve canlı ISO yapılandırması sürdürülür.

## Proje genel bakış

- Ana kullanım amacı: Ankora Linux (`main` dalında Debian 13 Trixie + `systemd`; yayımlanan kararlı `5.2.0 Spark` sürümünde Devuan 6 Excalibur + SysVinit) için hafif, kiosk odaklı masaüstü ortamı.
- Güncel hedef sürüm: `5.2.0` (`Spark` kararlı; `v5.2.0-debian` deneysel `5.2 (Debian)` ön sürüm hattı)
- Teknoloji yığını: Tauri 2.0 + Rust + WebKitGTK 4.1 (`libwebkit2gtk-4.1-dev`)
- Sistem modeli: `main` dalında Debian 13 (Trixie) + `systemd` (`systemctl`, `loginctl`, `journalctl`); yayımlanan `5.2.0` sürümünde SysVinit
- Paketleme: Canlı ISO üretimi (`scripts/build-iso.sh`) ve tam payload içeren `ayaz-de-latest-amd64.deb` (`scripts/package-deb.sh`, `/usr/bin/ayaz-de` ikilisi + `/usr/bin/ayaz` sembolik bağı)

## Kaynak haritası

| Dosya | İçerik |
|---|---|
| `src/index.html` | Masaüstü arayüzü, ChromeOS Flex çizgisinde kilit ekranı, pencereler, başlat menüsü |
| `src/app.js` | Ayaz DE ana başlatıcısı (orchestrator) |
| `src/js/*.js` | 24 modüler alt sistem (565 paketlik mağaza, WM, dosya yöneticisi, Kıyı rafı, `ram-optimizer.js`, Komut Merkezi, Quick Look, i18n, AI, ayarlar) |
| `src/faces.js` | Masaüstü yüzleri (Arduvaz, Bostan, Bakır, Cıvata, Klasik, Yüz 5 Kıyı) ve dock senkronu |
| `src/faces.css` | Yüzlere özel tasarım kuralları ve açık yüzey kontrastı |
| `src/style.css` & `src/css/` | CSS `@layer` katmanları, 12 tema, kilit ekranı ve Spark/Kıyı kabuk stilleri (5 dosya) |
| `src-tauri/src/` | Rust arka ucu (236 IPC komutu, `memory.rs`, `display.rs`, `storage.rs`, `shell_surfaces.rs`, `spark_compat.rs`, `security.rs`, `wm.rs`, `store.rs`, `files.rs`, `ai.rs`, `updater.rs`) |
| `scripts/*.sh` & `scripts/iso-stages/` | Debian 13 + `systemd` ISO üretimi, `ankora-win-runner.sh`, `ankora-pre-upgrade-snap.sh`, `ayaz-wayland-session` ve güvenli yardımcılar |
| `tests/` | 9 doğrulama paketi (`verify_all.py`, `test_bridge_logic.py`, `test_debian13_systemd_ram_gates.py`, `test_iso_usb_multimonitor_gates.py`, `test_ui_comprehensive.py`, `test_x11_openbox_smoke.py`, `test_store_data.js`, `validate_yaml.py`, `verify_plymouth.py`) |
| `HARDWARE.md` | Desteklenen donanım ve akıllı tahta uyumluluk tablosu |
| `SECURITY.md` | Güvenlik mimarisi ve STRIDE tehdit modeli |
| `CHANGELOG.md` | Sürüm notları |
| `third_party/` | Üçüncü parti paketler (`fairywren`, `fatih-kalem`) ve arşiv anahtarlık dosyaları |

## Geliştirme kuralları

- Değişiklikleri küçük ve odaklı tut.
- Mevcut yapıyı bozacak değişikliklerden kaçın.
- Yeni betik eklerken `bash -n` çalıştır.
- JavaScript/Node tarafı için mümkünse `node --check` uygulayın.
- Bu depo, Ankora Linux ana deposudur; dosyalar ve açıklamalar buna göre güncellenmelidir.

## Dış görünüm ve metin

- Kullanıcıya dönük metinlerde netlik ve güvenilirlik önceliklidir.
- Gereksiz slogan, sahte övgü ve gereksiz emoji kullanımından kaçın.
- Açıklayıcı, teknik ve kısa metin yaz.

## Altyapı ve paketleme

- ISO üretimi ve iç güncelleme akışı için mevcut betikler ve iş akışları korunmalı, desteklenmelidir.
- Değişiklikler dağıtım akışını etkileyecekse, ilgili betik veya workflow dosyası da güncellenmelidir.

## Geliştirici notları (oturum hafızası)

Bu bölüm kararların ve çalışma geçmişinin kaydıdır. Yeni karar verildikçe
tarihli satır olarak eklenir; silinmez.

- 2026-10-29 ( finalized): v4.0.0 yayınlandı. İlk ISO derlemesi
  (`40884939190`) doğrulama suzgecinde dustu: xorriso 1.5.4 'as_mkisofs'
  raporu '-isohybrid-gpt-basdat' satırını basmıyor. Dogrulama bayt
  duzeyine taşındı (MBR1=0x80 @446, MBR2=0xef @466, GPT imza @512);
  pozitif/negatif mini ISO ile hem doğrulandı. Sabit volid ANKORA_3_3 →
  $AYAZ_VERSION'dan türetilen VOLID (ANKORA_4_0_0), grub.cfg 'search
  --label' yer tutucu üzerinden aynı kaynaktan (commit `3ec1b19`).
  İkinci derleme (`40887780635`) 12m54s'de yeşil; release v4.0.0
  yayınlandı (draft:false): ankora-linux-4.0.0-ayaz-amd64.iso (877 MB) +
  .sha256 + ayaz-de-latest-amd64.deb (3.2 MB). releases/latest artık
  4.0.0 → güncelleyici sürümü görür. Yayınlanan ISO'nun sistem alanı
  HTTP Range isteğiyle yeniden doğrulandı (MBR1 0x80, MBR2 0xef,
  'EFI PART' imza). CI main yeşil.
- 2026-10-28: Dinamik Ada her yerden açma/kapatma (Quick Settings flyout, masaüstü sağ tık menüsü, kapsül sağ tık menüsü, kapsül içi 'Gizle' butonu ve Ayarlar) kontrollerine kavuşturuldu. Masaüstündeki simge ve klasör kalabalığı temizlendi; varsayılan olarak yalnızca 4 temel simge (Sistemi Kur, Dosyalar, Brave, Mağaza) ve Çöp Kutusu bırakıldı, diğerleri Başlat menüsüne alındı. Mağazaya 100 yeni doğrulanmış Linux uygulaması (eğitim, bilim, geliştirme, medya, ofis, sistem) eklenerek paket sayısı 278'e ulaştı. Ankora AI yerel teşhis motoru (fallback diagnostic engine) ile güçlendirildi. Derleme yapılmadı.
- 2026-10-28: Modern lüks koyu cam masaüstü ekosistemi entegrasyonu tamamlandı (`9577d47`). Mağazaya tam detay görünüm katmanı (Store App Detail View; teyit rozeti, mimari/sandbox güvenlik izolasyonu dökümü, dinamik yükle/kaldır/çalıştır aksiyonları) eklendi. Dinamik Durum Kapsülü telemetri (CPU/RAM) yanına hava durumu canlı entegre edildi. Yapay zekâ asistanına tek tıkla eyleme geçirilebilir hızlı yönlendiriciler (Günün Planı, Sistem Durumu, Uygulama Öner, Uçbirim) eklendi. Masaüstü araçları ve kategori klasörleri birleşik lüks cam (`backdrop-filter: blur`) tasarım diliyle rafine edildi.
- 2026-10-28: Dinamik Durum Kapsülü ve Yazılım Mağazası antislop ilkeleriyle rafine edildi (`1d72578`). Kapsüldeki AI-slop göstergeleri (emojiler, neon noktalar, yapay dalgalar, hover sıçraması) kaldırıldı; üst kenara tam oturan monokrom cam mimarisine geçildi; çift bildirim ve tıklama toggle bugları giderildi. Mağaza arayüzü sol kenar çubuğu (kategoriler ve depo kaynağı) ile editoryal spotlight vitrini düzenine kavuşturuldu.
- 2026-10-28: Dinamik Ada (Dynamic Island) ve Fatih Kalem 2 akıllı tahta çizim aracı entegre edildi. Dinamik ada; animasyonlu cam teması, durumsal durumlar (idle, bildirim, indirme, AI dalgası), hızlı araçlar kartı ve Ayarlar'dan açma/kapama seçeneğiyle donatıldı. Fatih Kalem 2 ISO kurulum hattına ve Mağazaya eklendi (`051e7f5`).
- 2026-10-28: Ayaz DE Mağaza modern cam tasarım sistemi ile yenilendi; masaüstü kategori klasörlerine tek tıkla çıkarma ve hava durumuna anlık yenileme desteği geldi; CHANGELOG.md 3.7.0 için güncellendi.
- 2026-10-29: Sürüm 4.0.0 namı: güvenlik denetimi (reqwest 0.12.28 h2 yaması, cargo-audit 0 açık), USB boot sertleştirmesi, Cumhuriyet teması, duvar kağıdı düzeltmesi yapıldı. Site deposuna (83f7554) 4.0 damgaları; sonrasında 29 Ekim "Bayramınız kutlu olsun" bandı (5 dilde, tüm sayfalarda `.bayram` şeridi) + footer sosyal sütun YouTube/Instagram/X (ankoralinux) ikon linkleri eklendi; check-site.py em-dash (R-02) eleştirisi @ from @ metinleri parantezleme ile giderildi; check-site.py yeşil (exit 0). Mağaza veri duman testi 278 paket, öne çıkan 14; verify_all.py tam yeşil; baglanti/`node --check` + `bash -n`; Dinamik Ada beş ac/kapa yolu headless Chromium duman testinde (CSP aşmılamak için seed.js tekniği) 18/18 OK. Kurulum aracı ../.. ayarlar + yollar unparked. Yerel commitleme (48c3cbe) wallpaper; site deposu commut haking onay bekliyor. Durum: v4.0.0 tag 5525110'da, duvar kağıdı commit'i sonrası tag düzeltme + ISO derlemesi tekrar tetiklenecek (kullanıcı onayının olduğu yere geliyor).
- 2026-10-29: Güvenlik denetimi + sürüm 4.0.0 hazırlığı pushlandı (`7031e67` CSP senkronu, `fc17ec1` büyük paket). Sürüm 3.7.0 etiketi İPTAL; 3.6.0'dan doğrudan 4.0.0 sürülüyor (dört dosya 4.0.0 + README + main.rs'te CARGO_PKG_VERSION türetimi). reqwest 0.11→0.12.28 (h2 0.4.20, RUSTSEC-2026-0258 kapatıldı; cargo-audit açık sayısı 0, kalan 5 uyarı Tauri 1.5 yığınından bakım-dışı crate'ler). USB başlatma sorunu kök nedeni: build-iso.sh hibrit adımının sessiz CD-only fallback'i + isohdpfx sessiz atlaması + stderr yutma; üçü kaldırıldı (fatal hata), ISO sonrası xorriso report_system_area ile isohybrid MBR + UEFI gpt-basdat doğrulaması eklendi, efi.img mtools'la zorunlu hale getirildi. README'ye USB yazdırma talimatı geldi. Yeni tema "Cumhuriyet" (29 Ekim; bayrak kırmızısı #e23744 vurgu, wallpaper-cumhuriyet.svg, monokrom ikon seti) tema seçici + duvar kağıdı galerisinde; duvar kağıdı Galerisi "15 Vektörel" oldu. Mağaza 278 paket (doğrulandı, scroll-up), güncelleyici akışı sağlam: hedef repo sabit Ankora-Linux/Ankora, release draft olursa güncelleyici görmüyor (tag akışında risk yok), asset adı her sürümde ayaz-de-latest-amd64.deb olarak sabit. Site deposu 83f7554 pushlandı: 4.0 sürüm damgaları, 5 dilde 29 Ekim duyuru ledesi, 14 tema sayısı, 278 mağaza iddiası (176→278 düzeltilmişti, gerçek veri), de/es/ru da i18n_extra'dan 4.0'a taşındı. CI fc17ec1'de yeşil. Sonraki adım: kullanıcı onayıyla v4.0.0 tag push → build-iso.yml ISO + .deb üretir.
- 2026-10-26: Sürümün tek kaynağı `src-tauri/tauri.conf.json` içindeki
  `"version"` alanıdır. `Cargo.toml`, `package.json` ve `VERSION` aynı
  değeri taşır; `ci.yml` dördünü karşılaştırır ve uyuşmazlıkta işi durdurur.
- 2026-10-26: Son yayın 3.6.0 (2026-10-25). Sürüm notları `CHANGELOG.md`,
  ISO çıktısı `dist/ankora-linux-3.6.0-ayaz-amd64.iso`.
- 2026-10-26: Tema eki tek pakettir: `src/style.css` içindeki tema
  değişkenleri, eşleşen duvar kağıdı ve ikon seti birlikte eklenir
  (örnek: Çınar, Meltem, Kor, Dem, Boğaz, Ayna).
- 2026-10-26: Betik ve doğrulama komutları, ISO adımları ve yayın akışı
  için `ankora-iso` skill'i (`~/.config/opencode/skills/ankora-iso/`)
  kullanılır.
- 2026-10-26: Oturumlar arası hafıza (tercihler, yol haritası, yarım işler)
  küresel `~/.config/opencode/AGENTS.md` dosyasında tutulur. Bu dosya depo
  içi kuralları, orası kişisel hafızayı taşır.
- 2026-11-02: 5 temel yetenek ve arayüz sertleştirmesi tamamlandı:
  (1) Dinamik Ada (Dynamic Island) MPRIS Medya Entegrasyonu: Chromium, Brave, Spotify ve VLC gibi medya oynatıcılarında çalan şarkı/sanatçı bilgisi, duraklat/geç kontrolleri ve çalma durumuna göre canlı animasyonlu ses dalgaları entegre edildi.
  (2) Eco RAM+ (ZRAM): 4 GB altı belleğe sahip MEB ve düşük donanımlı cihazlarda lz4/zstd sıkıştırmalı RAM içi takas alanının açılışta otomatik devreye alınması (ayaz-session, xinitrc, build-iso).
  (3) Tek Tıkla Yerel Model Kurulumu: Ollama modelleri (qwen2.5-coder:1.5b, llama3.2:1b, gemma2:2b) için AI Ayarları çekmecesine tek tıkla indirme ilerlemesi ve model seçici entegre edildi.
  (4) Sistem Doktoru Eylemi: Ankora AI mini popover'ına "Sistem Doktoru" hızlı çipi eklendi; ankora-doctor raporuyla sistem sorunlarını analiz edip tek tıkla güvenli onarım yaptırma desteği bağlandı.
  (5) Görsel .deb ve .AppImage Yükleyici: Çift tıklanan .deb veya .AppImage dosyalarını terminale gerek kalmadan dpkg-deb meta verileriyle doğrulayıp kuran "win-pkg-installer" grafik arayüzü ve backend IPC uçları (inspect_package_file, install_local_deb_package) eklendi.
  (6) İkon Çözümleyici ve Yüzler Düzeltmesi: IconResolver eksik getIconSvg metodu, menu ve taskbar pin ikon yükseltmeleri, doğrudan alias eşlemeleri ve Yüz 3/8 dev saat hero alanında canlı hava durumu senkronizasyonu sağlandı.
- 2026-11-02: Sürüm 4.5.0'a yükseltildi (VERSION, Cargo.toml, Cargo.lock, tauri.conf.json, package.json, CHANGELOG.md).
- 2026-11-02: Ankora 4.5 için iki resmî tanıtım videosu üretildi:
  (1) Instagram Reels (9:16 dikey Full HD 1080x1920, 32 sn): `~/Projeler/ankora-reels/ankora-4.5-reels.mp4` ve `~/Videolar/ankora-4.5-reels.mp4`.
  (2) YouTube Tanıtım Videosu (16:9 yatay 1280x720, 36 sn): `~/Projeler/ankora-tanitim/ankora-4.5-tanitim.mp4` ve `~/Videolar/ankora-4.5-tanitim.mp4`.
  İki videoda da Antislop/Humanizer ilkeleriyle iddialı/abartılı sloganlar ve robotik seslendirme tamamen elendi; saf atmosferik ambient müzik, gerçek 1920x1080 masaüstü yakalamaları, her sahnede net Ankora logosu ve yalın teknik metrikler kullanıldı.

- 2026-11-07: Baslatma riskleri kapatildi. .xinitrc artik tek kaynaktan uretiliyor:
  depodaki scripts/xinitrc, ISO derlemesinde chroot'a kopyalanip kuruluyor
  (onceden build-iso.sh icinde ayri bir heredoc kopyasi vardi; dokunmatik ped
  ayarlari ve FAZ/Arcelik desenleri iki dosyada ayrisabiliyordu). .xinitrcye
  WebKit2 typelib on kontrolu eklendi: 4.0 ve 4.1 typelib'lerinin ikisi de yoksa
  /tmp/ayaz.log dosyasina okunur bir uyari yaziliyor ve sessiz siyah ekran
  yerine mevcut xterm hata penceresi devreye giriyor. ISO paket listesine
  gir1.2-webkit2-4.1 eklendi; Python koprusu 4.0 bulamazsa 4.1'e dusecek ve
  typelib artik kurulu olacak. dist/ayaz-de-latest-amd64.deb kaynaktan
  eskiyse build-iso.sh once yeniden derliyor (eski gomulu arayuz tasinmasin).

- 2026-11-07: Surum 4.5.1 hazirlandi. CSP sikilastirmasi, .xinitrc tek kaynak,
  WebKit2 typelib on kontrolu, yuz 2/3/8 AI balonu ve magaza tema duzeltmeleri
  bu surumde. Ana derleme main'den workflow_dispatch ile test edildi (run
  42410776116, 19 dk, success, ISO 864 MB); hibrit MBR/UEFI dogrulamasi gecti.

- 2026-11-10: v4.5.2 kapsaminda arayuz, dock, magaza ve sistem altyapisi
  iyilestirmeleri tamamlandi:
  (1) Yuz 8 (Civata) dikey masaustu simge tasmasi, Yuz 3 (Bostan) + Yuz 8
      masaustu simge kontrasti ve Magaza kaynak secici (`store-source-selector`,
      `store-source-btn`) acik yuz/tema uyumu giderildi.
  (2) Harici X11 uygulamalarinin (Brave, VLC vb.) ve acik pencerelerin Yuz 2
      (Bakir), Yuz 3 (Bostan) ve Yuz 8 (Civata) alt dock'larinda ve Civata ust
      barinda dinamik listelenmesi, odaklanmasi/kucultulmesi ve kapatilmasi
      baglandi; `wmctrl -l -x` pencere basligi ayristirmasi duzeltildi, Openbox
      alt kenar boslugu 68 px yapildi.
  (3) Magazaya 100 yeni dogrulanmis Linux paketi eklendi (toplam 378 benzersiz
      paket) ve "Tum Paketler" gorunumunun 378 kartin tamamini cizmesi
      dogrulandi.
  (4) ISO kurulumuna CUPS (`cups`, `printer-driver-gutenprint`,
      `system-config-printer`) ve SANE (`sane-utils`, `simple-scan`) yazici ve
      tarayici destegi eklendi; ZRAM politikasi (`zstd > lz4 > lzo`, RAM'in
      %50'si) `build-iso.sh`, `ayaz-session` ve `xinitrc` arasinda esitlendi.
  (5) `HARDWARE.md` olusturuldu, `README.md` (v4.5.2 rozeti, 24 tema, 4 yuz,
      378 paket, sifir em-dash), `ci.yml` (5 dosya surum kontrolu),
      `build-iso.yml` (CHANGELOG surum notu cikarma) ve `verify_all.py`
      guncellendi.

- 2026-11-16: v4.7.0 yayın öncesi P0/P1/P2 mimari ve güvenlik sertleştirmeleri tamamlandı:
  - `scripts/build-iso.sh` içindeki ~5.510 satırlık eski `AYAZ_PY` Python köprüsü tamamen kaldırıldı; tek masaüstü arka ucu olarak `/usr/bin/ayaz-de` (Tauri 2.0) belirlendi, `/usr/bin/ayaz` buna sembolik bağlandı ve `scripts/package-deb.sh` tam sistem payload'ını (.deb içinde yardımcı betikler, `eta-touchdrv`, `ayaz-session`, sudoers) paketleyecek şekilde yenilendi.
  - Devuan 6 Excalibur / HTTPS depo (`https://deb.devuan.org/merged`) + `ca-certificates` + `devuan-keyring` GPG parmak izi denetimi eklendi; `ayaz-update-helper --stage` root bypass'ı kalıcı olarak kapatıldı (`--fetch-and-install` + SHA-256 + `gpgv`), `ankora-updater-sudoers` en az ayrıcalık ilkesine indirildi, `ayaz-pkg-helper` içinde çıkarılabilir/USB blok aygıtı zorunluluğu ve Helium GPG parmak izi (`BE677C1989D35EAB2C5F26C9351601AD01D6378E`) sabitlendi.
  - `withGlobalTauri: false`, çıplak `https:` olmayan sıkı CSP, çalışma anı `bwrap` WebKit sandbox denemesi, `validate_non_system_path`, `set_file_permissions`, `execute_desktop_program` sertleştirmeleri, SHA-sabitlenmiş CI/CD iş akışları (5 sürüm dosyası + `cargo audit` + QEMU ISO duman testi + `SHA256SUMS`/GPG imzalama) ve güncel `CHANGELOG.md` / `README.md` / `HARDWARE.md` / `SECURITY.md` dokümantasyonu tamamlandı.

- 2026-12-16: v5.0.8 yayınlandı:
  - Giriş kutuları odak hatası (Ankora AI mini/tam pencere, Başlat araması, Spotlight, Mağaza) Rust X11 `_NET_ACTIVE_WINDOW` + `XSetInputFocus` (`focus_ayaz_window`), `window.focusDesktopInput`, yapışkan `body.is-dragging` temizliği ve çift `Meta` `keydown` çakışmasının giderilmesiyle çözüldü.
  - Arduvaz yüzü Başlat etiketi geri getirilerek CI düzeltildi; `src/guide-store.css` üzerinden tüm iç yüzeyler antislop ilkesiyle matlaştırıldı; 4 GB RAM/yazılım render için otomatik `body.low-spec` Hafif Modu ve pencere-duyarlı arka plan polling optimizasyonu eklendi.
  - Yazılımcılar için `podman`/`distrobox`/`build-essential`/`python3-venv` + Mağaza Hazır Yığınlar, Openbox `Super+1..4` çalışma alanı ve çeyrek ekran döşeme, Spotlight önekleri (`ai`, `kur`, `~/`, `pano`) ve Ayarlar > Geliştirici & SysVinit Servisleri sekmesi eklendi; Windows'tan geçenler için `Super+E/I/R/V/A/Shift+S` / `Ctrl+Shift+Esc` kısayolları, akıllı `.exe` alternatifi diyaloğu, *Windows’tan Geçtim* / *Eski Bilgisayar* OOBE profilleri ve Office fontları eklendi.

- 2026-12-26: 5.2.0 Spark dokümantasyonu ve ön doğrulama (`639f9ae6`):
  - PR #65-#71 ile Spark kabuk araçları (Komut Merkezi, Quick Look, Snap Layouts, Dinamik Ada, OOBE, TR/EN i18n, Linux `inotify`), performans kayıpsız düşük RAM motoru (`memory.rs` WebKitGTK C API, `malloc_trim(0)`, `THP=madvise`, `MGLRU`, `spawn_reaped`), UEFI Secure Boot (`shim-signed`, `EFI/BOOT`/`EFI/debian`/`EFI/devuan`), Btrfs `/@` + `/@home` Zaman Makinesi, `ankora-win-runner.sh` kapsül izolasyonu, Gitleaks CI (`secret-scan.yml`) ve ISO QA kapıları (`build-iso.yml`) `main` dalına (`639f9ae6`) alındı.
  - Yerel QEMU 11.2.0 canlı ölçümünde (`2048 MB` RAM, `2` vCPU) net boşta RAM kullanımı `v5.1.5` (`491,5 MB`) tabanından `382 MB` düzeyine (`free -m` `used`, sayfa önbelleği hariç; `1590 MB` kullanılabilir, `1002 MB` brüt ayrılmış) indi; `ankora-doctor` `7/7` ve `0` dış açık port doğrulandı.
  - `02b-core-tuning.sh` paket kurulumlarının (`earlyoom`, `grub-btrfs`, `tlp`, `acpid`, `thermald`, `picom`, CPU microcode) apt önbelleği temizlendikten sonra atlandığı saptanarak ilk `v5.2.0` yayını geri çekildi; `CHANGELOG.md`, `README.md`, `HARDWARE.md`, `SECURITY.md`, `AGENTS.md` ve Calamares `show.qml` / `ankora-install.desktop` metinleri `5.2.0 Spark` verileriyle güncellendi.
- 2026-12-29: Debian 13 (Trixie) + `systemd` geçişi ve dokümantasyon senkronu (`#85`-`#91` sonrası):
  - `main` dalı PR #85-#91 ile Debian 13 (`trixie`) + `systemd` tabanına, tek kaynak `ankora-zram.service` + maskeli `zramswap.service`, etkin `ufw.service`, ChromeOS Flex çizgisinde kilit ekranı + kabuksuz `unix_chkpwd` doğrulaması, dinamik tarayıcı seçimi, `RamOptimizer` (`src/js/ram-optimizer.js`), CSS `@layer` katmanları ve `-debian` ön sürüm (`prerelease: true`, `Ankora Linux 5.2 (Debian)`) iş akışına taşındı; `README.md`, `AGENTS.md`, `HARDWARE.md`, `SECURITY.md` ve `CHANGELOG.md` dosyaları `5.2.0` kararlı ile `main` Debian 13 hattını açıkça ayıracak şekilde eşitlendi (canlı Debian 13 ISO / `<= 600 MB` QEMU RAM ölçümü henüz bekleniyor).

## Not

Bu repo, Ankora Linux'un resmî merkez deposudur. Tüm proje mantığı, geliştirici ve yayın akışı burada bulunur.
