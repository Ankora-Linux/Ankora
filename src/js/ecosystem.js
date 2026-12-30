// Ayaz DE Modülü: ecosystem.js
// İlk Açılış Sihirbazı (OOBE), Telefon Bağlantısı (KDE Connect),
// Android Uygulama Desteği (Waydroid) ve Oyun & Windows Uyumluluk Merkezi
(() => {
  'use strict';

  function toast(msg, type = 'info') {
    if (typeof ReportManager !== 'undefined' && typeof ReportManager.showToast === 'function') {
      ReportManager.showToast(msg, type);
    }
  }

  function makeEl(tag, className, text) {
    const el = document.createElement(tag);
    if (className) el.className = className;
    if (text !== undefined && text !== null) el.textContent = String(text);
    return el;
  }

  // ============================================================================
  // 1. EVRENSEL 5 SLAYTLI ANKORA KARŞILAYICI (OOBE WIZARD)
  // ============================================================================
  const OobeWizard = {
    currentStep: 1,
    totalSteps: 5,
    _wifiSelectedSsid: null,
    _installingBundle: false,
    activeProfile: 'daily',
    desktopEnv: {
      id: 'ayaz',
      label: 'Ayaz DE',
      is_standalone: false,
      has_calamares: false,
      is_live: false
    },

    profiles: {
      daily: [
        { id: 'brave', name: 'Brave Tarayıcı', desc: 'Reklam engelleyicili hızlı web tarayıcısı', vendor: 'brave', deb: 'brave-browser' },
        { id: 'libreoffice', name: 'LibreOffice', desc: 'Word, Excel ve PowerPoint uyumlu tam ofis', deb: 'libreoffice' },
        { id: 'vlc', name: 'VLC Media Player', desc: 'Her ses ve video biçimini açan oynatıcı', deb: 'vlc' },
        { id: 'p7zip-full', name: '7-Zip Arşiv', desc: 'ZIP, 7z ve RAR arşiv açma ve sıkıştırma aracı', deb: '7zip' }
      ],
      student: [
        { id: 'libreoffice', name: 'LibreOffice', desc: 'Ödev, sunum ve tablo düzenleme ofis paketi', deb: 'libreoffice' },
        { id: 'geogebra', name: 'GeoGebra', desc: 'Matematik ve geometri çizim aracı (Flathub)', flatpak: 'org.geogebra.GeoGebra' },
        { id: 'anki', name: 'Anki', desc: 'Aralıklı tekrar bilgi kartı uygulaması (Flathub)', flatpak: 'net.ankiweb.Anki' },
        { id: 'evince', name: 'Evince PDF', desc: 'Hızlı PDF ve belge okuyucu', deb: 'evince' }
      ],
      dev: [
        { id: 'git', name: 'Git', desc: 'Dağıtık sürüm kontrol sistemi', deb: 'git' },
        { id: 'neovim', name: 'Neovim', desc: 'Modern uçbirim kod düzenleyici', deb: 'neovim' },
        { id: 'tmux', name: 'Tmux', desc: 'Bölünmüş terminal ve kalıcı oturum yöneticisi', deb: 'tmux' },
        { id: 'python3-venv', name: 'Python 3 Geliştirme', desc: 'Python sanal ortam ve paket araçları', deb: 'python3-venv' },
        { id: 'build-essential', name: 'Build Essential (GCC/Make)', desc: 'C/C++ derleme araç takımı', deb: 'build-essential' },
        { id: 'podman', name: 'Podman Konteyner', desc: 'Debian 13 ve systemd uyumlu köksüz OCI konteyner motoru', deb: 'podman' }
      ],
      windows: [
        { id: 'brave', name: 'Brave Tarayıcı', desc: 'Hızlı ve gizlilik odaklı web tarayıcısı', vendor: 'brave', deb: 'brave-browser' },
        { id: 'libreoffice', name: 'LibreOffice', desc: 'Word, Excel ve PowerPoint belgeleriyle tam uyumlu ofis', deb: 'libreoffice' },
        { id: 'vlc', name: 'VLC Media Player', desc: 'Tüm video ve ses biçimlerini oynatan medya aracı', deb: 'vlc' },
        { id: 'p7zip-full', name: '7-Zip Arşiv', desc: 'ZIP, RAR ve 7z arşiv açma ve sıkıştırma', deb: '7zip' },
        { id: 'wine', name: 'Wine Uyumluluk Katmanı', desc: 'Gerekli Windows programlarını doğrudan çalıştırır', deb: 'wine' }
      ],
      lowspec: [
        { id: 'abiword', name: 'AbiWord Hafif Kelime İşlemci', desc: 'Eski PC’ler için çok az RAM tüketen belge editörü', deb: 'abiword' },
        { id: 'gnumeric', name: 'Gnumeric Hafif Tablo', desc: 'Hızlı ve hafif hesap tablosu aracı', deb: 'gnumeric' },
        { id: 'zathura', name: 'Zathura PDF Okuyucu', desc: 'Saniyeler içinde açılan minimalist PDF okuyucu', deb: 'zathura' },
        { id: 'geany', name: 'Geany Hafif IDE', desc: 'Düşük bellekli hızlı kod ve metin düzenleyici', deb: 'geany' }
      ],
      school: [
        { id: 'gcompris', name: 'GCompris', desc: 'İlköğretim için etkileşimli eğitim etkinlikleri', deb: 'gcompris-qt' },
        { id: 'tuxmath', name: 'TuxMath', desc: 'Eğitici matematik alıştırma oyunu', deb: 'tuxmath' },
        { id: 'stellarium', name: 'Stellarium', desc: 'Etkileşimli gökyüzü ve astronomi haritası', deb: 'stellarium' },
        { id: 'xournalpp', name: 'Xournal++', desc: 'Akıllı tahta ve kalem not alma uygulaması', deb: 'xournalpp' }
      ]
    },

    get starterPackages() {
      return this.profiles[this.activeProfile] || this.profiles.daily;
    },

    async detectDesktopEnv() {
      try {
        const info = await TauriBridge.invoke('get_desktop_environment', {});
        if (info && info.id) {
          this.desktopEnv = info;
        }
      } catch (e) {
        if (window.__AYAZ_STANDALONE_WIN__) {
          this.desktopEnv.is_standalone = true;
        }
      }
      this.applyDesktopAdaptation();
    },

    applyDesktopAdaptation() {
      const de = this.desktopEnv || { id: 'ayaz', label: 'Ayaz DE' };
      const isAyaz = de.id === 'ayaz';

      const badge = document.getElementById('welcome-de-badge');
      const nameEl = document.getElementById('welcome-de-name');
      const subEl = document.getElementById('welcome-de-subtitle');
      const descEl = document.getElementById('welcome-de-desc');
      const aiBubbleDesc = document.getElementById('welcome-ai-bubble-desc');
      const extBox = document.getElementById('welcome-external-de-appearance');
      const extLabel = document.getElementById('welcome-ext-de-label');
      const extNote = document.getElementById('welcome-ext-de-note');
      const instDesc = document.getElementById('welcome-installer-desc');

      if (badge) badge.textContent = de.label || 'Ayaz DE';
      if (nameEl) nameEl.textContent = de.label || 'Ayaz DE';
      if (subEl) subEl.textContent = `Spark · ${de.label || 'Ayaz DE'}`;

      if (descEl) {
        if (de.id === 'kde') {
          descEl.textContent = 'KDE Plasma masaüstü, yüzer görev çubuğu, KWin efektleri ve FairyWren simge seti ile hazır.';
        } else if (de.id === 'xfce') {
          descEl.textContent = 'Xfce masaüstü, düşük bellek tüketimi, alt panel düzeni ve FairyWren simgeleriyle kararlı çalışma sunar.';
        } else {
          descEl.textContent = 'Düşük bellek tüketimli yerleşik Ayaz masaüstü, çoklu yüz profilleri ve tek tıkla araç erişimi.';
        }
      }

      if (aiBubbleDesc) {
        if (de.id === 'kde') {
          aiBubbleDesc.textContent = 'KDE Plasma alt dock üzerindeki Ankora AI simgesine tıklayarak mevcut pencerenden çıkmadan hızlı sohbet balonunu açabilirsin.';
        } else if (de.id === 'xfce') {
          aiBubbleDesc.textContent = 'Xfce görev çubuğundaki Ankora AI simgesine tıklayarak hızlı sohbet balonunu açıp kapatabilirsin.';
        } else {
          aiBubbleDesc.textContent = 'Ayaz DE görev çubuğundaki Ankora AI simgesiyle sistem teşhisi ve günlük sorular için sohbet balonunu anında açabilirsin.';
        }
      }

      document.querySelectorAll('.wslide-ayaz-only').forEach((el) => {
        el.hidden = !isAyaz;
      });
      if (extBox) {
        extBox.hidden = isAyaz;
        if (!isAyaz) {
          if (extLabel) extLabel.textContent = `${de.label} Görünüm Uyumu`;
          if (extNote) {
            extNote.textContent = de.id === 'kde'
              ? 'Ankora uygulamaları açık/koyu mod seçimini saklar. Panel, duvar kağıdı ve KWin ayarlarını KDE Sistem Ayarlarından yönetebilirsin.'
              : 'Ankora uygulamaları açık/koyu mod seçimini saklar. Panel, duvar kağıdı ve tema ayarlarını Xfce Ayar Yöneticisinden yönetebilirsin.';
          }
        }
      }

      if (instDesc && de.has_calamares) {
        instDesc.textContent = 'Calamares kurulum sihirbazı ile Ankora Linux 5.2 sistemini diske kurabilir, tarayıcı ve paket gruplarını seçebilirsin.';
      }
    },

    init() {
      const tabs = document.querySelectorAll('[data-oobe-step]');
      tabs.forEach((btn) => {
        btn.addEventListener('click', () => {
          const step = Number(btn.getAttribute('data-oobe-step')) || 1;
          this.goToStep(step);
        });
      });

      const prevBtn = document.getElementById('oobe-btn-prev');
      const nextBtn = document.getElementById('oobe-btn-next');
      const finishBtn = document.getElementById('oobe-btn-finish');

      if (prevBtn) prevBtn.addEventListener('click', () => this.goToStep(Math.max(1, this.currentStep - 1)));
      if (nextBtn) nextBtn.addEventListener('click', () => this.goToStep(Math.min(this.totalSteps, this.currentStep + 1)));
      if (finishBtn) finishBtn.addEventListener('click', () => this.completeWizard());

      // Klavye ok tuşlarıyla slayt geçişi
      const welcomeWin = document.getElementById('win-welcome');
      if (welcomeWin) {
        welcomeWin.addEventListener('keydown', (e) => {
          const tag = (e.target && e.target.tagName) ? e.target.tagName.toLowerCase() : '';
          if (tag === 'input' || tag === 'textarea' || tag === 'select') return;
          if (e.key === 'ArrowRight' && this.currentStep < this.totalSteps) {
            this.goToStep(this.currentStep + 1);
          } else if (e.key === 'ArrowLeft' && this.currentStep > 1) {
            this.goToStep(this.currentStep - 1);
          }
        });
      }

      // Slayt 1: Hızlı klavye düzeni seçimi
      document.querySelectorAll('[data-welcome-kb]').forEach((btn) => {
        btn.addEventListener('click', async () => {
          const layout = btn.getAttribute('data-welcome-kb');
          if (!layout) return;
          document.querySelectorAll('[data-welcome-kb]').forEach((b) => b.classList.toggle('active', b === btn));
          const kbStatus = document.getElementById('welcome-kb-status');
          try {
            await TauriBridge.invoke('set_keyboard_layout', { layout });
            if (kbStatus) kbStatus.textContent = `${btn.textContent} klavye düzeni etkinleştirildi.`;
            toast(`Klavye düzeni: ${btn.textContent}`, 'success');
          } catch (err) {
            if (kbStatus) kbStatus.textContent = `${btn.textContent} seçildi (oturum dışında önizleme).`;
          }
        });
      });

      // Slayt 2: Tema seçimi
      document.querySelectorAll('[data-oobe-theme]').forEach((btn) => {
        btn.addEventListener('click', () => {
          const themeId = btn.getAttribute('data-oobe-theme');
          if (themeId && typeof ThemeManager !== 'undefined' && ThemeManager.setTheme) {
            ThemeManager.setTheme(themeId);
          }
          document.querySelectorAll('[data-oobe-theme]').forEach((b) => b.classList.toggle('active', b === btn));
        });
      });

      const wifiRefresh = document.getElementById('oobe-wifi-refresh');
      if (wifiRefresh) wifiRefresh.addEventListener('click', () => this.scanWifi());

      const wifiConnectBtn = document.getElementById('oobe-wifi-connect-btn');
      if (wifiConnectBtn) wifiConnectBtn.addEventListener('click', () => this.connectWifi());

      const wifiPass = document.getElementById('oobe-wifi-pass');
      if (wifiPass) {
        wifiPass.addEventListener('keydown', (e) => {
          if (e.key === 'Enter') this.connectWifi();
        });
      }

      const wifiCancelBtn = document.getElementById('oobe-wifi-cancel-btn');
      if (wifiCancelBtn) {
        wifiCancelBtn.addEventListener('click', () => {
          const box = document.getElementById('oobe-wifi-connect-box');
          if (box) box.hidden = true;
          this._wifiSelectedSsid = null;
        });
      }

      // Slayt 4: Profil öneri düğmeleri
      document.querySelectorAll('[data-welcome-profile]').forEach((btn) => {
        btn.addEventListener('click', () => {
          const prof = btn.getAttribute('data-welcome-profile');
          if (!prof || !this.profiles[prof]) return;
          this.activeProfile = prof;
          document.querySelectorAll('[data-welcome-profile]').forEach((b) => b.classList.toggle('active', b === btn));
          if (prof === 'windows' && typeof ThemeManager !== 'undefined') {
            if (typeof FaceManager !== 'undefined' && FaceManager.setFace) FaceManager.setFace('default', true);
            if (ThemeManager.setTaskbarAlign) ThemeManager.setTaskbarAlign('left', true);
            toast('Windows düzeni (sol hizalı görev çubuğu + Windows kısayolları) hazır.');
          } else if (prof === 'lowspec' && typeof ThemeManager !== 'undefined' && ThemeManager.setLowSpecMode) {
            ThemeManager.setLowSpecMode('on', true);
          }
          this.renderStarterList();
        });
      });

      const bundleBtn = document.getElementById('oobe-btn-install-bundle');
      if (bundleBtn) bundleBtn.addEventListener('click', () => this.installStarterBundle());

      // Slayt 5: Calamares / Ayaz Kurulum Aracı akıllı yönlendirme
      const installOsBtn = document.getElementById('welcome-btn-install-os');
      if (installOsBtn) {
        installOsBtn.addEventListener('click', async () => {
          try {
            const launched = await TauriBridge.invoke('launch_calamares_installer', {});
            if (launched) {
              toast('Calamares kurulum sihirbazı başlatılıyor.', 'info');
              return;
            }
          } catch (err) {}
          if (typeof WindowManager !== 'undefined') WindowManager.open('win-installer');
        });
      }

      document.querySelectorAll('[data-oobe-open]').forEach((btn) => {
        btn.addEventListener('click', () => {
          const target = btn.getAttribute('data-oobe-open');
          if (target && typeof WindowManager !== 'undefined') WindowManager.open(target);
        });
      });

      this.detectDesktopEnv();
      this.renderStarterList();
      this.goToStep(1);
    },

    goToStep(step) {
      this.currentStep = Math.max(1, Math.min(this.totalSteps, step));
      document.querySelectorAll('[data-oobe-step]').forEach((btn) => {
        const s = Number(btn.getAttribute('data-oobe-step'));
        btn.classList.toggle('active', s === this.currentStep);
        btn.classList.toggle('is-done', s < this.currentStep);
        btn.setAttribute('aria-selected', s === this.currentStep ? 'true' : 'false');
      });
      document.querySelectorAll('[data-oobe-panel]').forEach((panel) => {
        const s = Number(panel.getAttribute('data-oobe-panel'));
        panel.hidden = s !== this.currentStep;
      });

      const prevBtn = document.getElementById('oobe-btn-prev');
      const nextBtn = document.getElementById('oobe-btn-next');
      const finishBtn = document.getElementById('oobe-btn-finish');
      if (prevBtn) prevBtn.disabled = this.currentStep === 1;
      if (nextBtn) nextBtn.hidden = this.currentStep === this.totalSteps;
      if (finishBtn) finishBtn.hidden = this.currentStep !== this.totalSteps;

      if (this.currentStep === 2) {
        this.scanWifi();
      } else if (this.currentStep === 4) {
        this.renderStarterList();
      }
    },

    async scanWifi() {
      const list = document.getElementById('oobe-wifi-list');
      const status = document.getElementById('oobe-wifi-status');
      if (!list) return;
      list.textContent = '';
      if (status) status.textContent = 'Yakındaki kablosuz ağlar taranıyor...';

      try {
        const nets = await TauriBridge.invoke('scan_wifi_networks', {});
        if (!Array.isArray(nets) || nets.length === 0) {
          if (status) status.textContent = 'Kablosuz ağ algılanmadı veya kablolu bağlantı kullanıyorsunuz.';
          list.appendChild(makeEl('div', 'oobe-empty-note', 'Ağ bulunamadı. Kablolu ağ kullanıyorsanız doğrudan sonraki adıma geçebilirsiniz.'));
          return;
        }
        if (status) status.textContent = `${nets.length} kablosuz ağ bulundu.`;
        nets.slice(0, 8).forEach((net) => {
          const row = makeEl('div', 'oobe-wifi-row');
          const left = makeEl('div', 'oobe-wifi-info');
          const nameEl = makeEl('span', 'oobe-wifi-ssid', net.ssid || 'Gizli Ağ');
          const metaEl = makeEl('span', 'oobe-wifi-meta', `Sinyal %${net.signal || 0} · ${net.security || 'Açık'}`);
          left.appendChild(nameEl);
          left.appendChild(metaEl);

          const btn = makeEl('button', `preview-action-btn${net.active ? ' is-connected' : ''}`, net.active ? 'Bağlı' : 'Bağlan');
          btn.type = 'button';
          btn.disabled = Boolean(net.active);
          btn.addEventListener('click', () => {
            if (!net.ssid) return;
            if (!net.security || String(net.security).toLowerCase() === 'open' || String(net.security) === '--' || net.saved) {
              this._wifiSelectedSsid = net.ssid;
              const passInput = document.getElementById('oobe-wifi-pass');
              if (passInput) passInput.value = '';
              this.connectWifi();
            } else {
              this._wifiSelectedSsid = net.ssid;
              const box = document.getElementById('oobe-wifi-connect-box');
              const lbl = document.getElementById('oobe-wifi-ssid-label');
              const passInput = document.getElementById('oobe-wifi-pass');
              if (lbl) lbl.textContent = `Ağ parolası: ${net.ssid}`;
              if (box) box.hidden = false;
              if (passInput) {
                passInput.value = '';
                passInput.focus();
              }
            }
          });
          row.appendChild(left);
          row.appendChild(btn);
          list.appendChild(row);
        });
      } catch (err) {
        if (status) status.textContent = 'Wi-Fi taraması bu ortamda desteklenmiyor; adımı atlayabilirsiniz.';
        list.appendChild(makeEl('div', 'oobe-empty-note', String((err && err.message) || err || 'Ağ taraması yapılamadı.')));
      }
    },

    async connectWifi() {
      if (!this._wifiSelectedSsid) return;
      const passInput = document.getElementById('oobe-wifi-pass');
      const status = document.getElementById('oobe-wifi-status');
      const btn = document.getElementById('oobe-wifi-connect-btn');
      const password = passInput && passInput.value ? passInput.value : null;

      if (btn) btn.disabled = true;
      if (status) status.textContent = `${this._wifiSelectedSsid} ağına bağlanılıyor...`;
      try {
        await TauriBridge.invoke('wifi_connect', { ssid: this._wifiSelectedSsid, password });
        const box = document.getElementById('oobe-wifi-connect-box');
        if (box) box.hidden = true;
        toast(`${this._wifiSelectedSsid} ağına bağlandı.`, 'success');
        await this.scanWifi();
      } catch (err) {
        const msg = String((err && err.message) || err || 'Bağlantı başarısız.');
        if (status) status.textContent = msg;
        toast(msg, 'error');
      } finally {
        if (btn) btn.disabled = false;
      }
    },

    renderStarterList() {
      const wrap = document.getElementById('oobe-starter-list');
      if (!wrap) return;
      wrap.textContent = '';

      const installedMap = new Map();
      if (typeof StoreManager !== 'undefined' && Array.isArray(StoreManager.packages)) {
        StoreManager.packages.forEach((p) => installedMap.set(p.id, Boolean(p.installed)));
      }

      this.starterPackages.forEach((item) => {
        const isInstalled = installedMap.get(item.id) || false;
        const row = makeEl('label', 'oobe-starter-row');

        const chk = document.createElement('input');
        chk.type = 'checkbox';
        chk.className = 'oobe-starter-chk';
        chk.value = item.id;
        chk.checked = !isInstalled;
        chk.disabled = isInstalled || this._installingBundle;

        const txt = makeEl('div', 'oobe-starter-text');
        txt.appendChild(makeEl('span', 'feature-name', item.name));
        txt.appendChild(makeEl('span', 'feature-desc', item.desc));

        const state = makeEl('span', `oobe-starter-badge${isInstalled ? ' is-done' : ''}`, isInstalled ? 'Kurulu' : 'Seçili');
        state.id = `oobe-badge-${item.id}`;

        row.appendChild(chk);
        row.appendChild(txt);
        row.appendChild(state);
        wrap.appendChild(row);
      });
    },

    async installStarterBundle() {
      if (this._installingBundle) return;
      const checks = Array.from(document.querySelectorAll('.oobe-starter-chk:checked:not(:disabled)'));
      if (checks.length === 0) {
        toast('Kurulacak yeni başlangıç paketi seçilmedi.', 'info');
        return;
      }

      this._installingBundle = true;
      const btn = document.getElementById('oobe-btn-install-bundle');
      const status = document.getElementById('oobe-bundle-status');
      if (btn) {
        btn.disabled = true;
        btn.textContent = 'Paketler Kuruluyor...';
      }

      let okCount = 0;
      let failCount = 0;
      for (const chk of checks) {
        const pkg = this.starterPackages.find((p) => p.id === chk.value);
        if (!pkg) continue;
        const badge = document.getElementById(`oobe-badge-${pkg.id}`);
        if (badge) {
          badge.className = 'oobe-starter-badge is-busy';
          badge.textContent = 'Kuruluyor...';
        }
        if (status) status.textContent = `${pkg.name} kuruluyor...`;
        try {
          if (pkg.flatpak) {
            await TauriBridge.invoke('install_flatpak_app', { appId: pkg.flatpak });
          } else if (pkg.vendor) {
            await TauriBridge.invoke('install_vendor_package', { vendor: pkg.vendor });
          } else {
            await TauriBridge.invoke('install_deb_package', { packageName: pkg.deb });
          }
          okCount++;
          chk.disabled = true;
          if (badge) {
            badge.className = 'oobe-starter-badge is-done';
            badge.textContent = 'Kuruldu';
          }
          if (typeof StoreManager !== 'undefined' && typeof StoreManager.syncInstalledState === 'function') {
            StoreManager.syncInstalledState(pkg.id, true);
            StoreManager.saveInstalledState();
          }
        } catch (err) {
          failCount++;
          if (badge) {
            badge.className = 'oobe-starter-badge is-err';
            badge.textContent = 'Hata';
          }
        }
      }

      this._installingBundle = false;
      if (btn) {
        btn.disabled = false;
        btn.textContent = 'Seçili Paketleri Tek Tıkla Kur';
      }
      if (typeof XdgDesktopEngine !== 'undefined' && typeof XdgDesktopEngine.rescanXdgApps === 'function') {
        XdgDesktopEngine.rescanXdgApps(false);
      }
      const summary = `${okCount} paket kuruldu${failCount ? `, ${failCount} paket atlandı` : ''}.`;
      if (status) status.textContent = summary;
      toast(summary, failCount ? 'info' : 'success');
    },

    async completeWizard() {
      SafeStorage.setItem('ankora_oobe_completed', 'true');
      const chkDontShow = document.getElementById('chk-welcome-dont-show');
      const chkStartup = document.getElementById('chk-show-on-startup');
      const dontShow = chkDontShow ? Boolean(chkDontShow.checked) : (chkStartup ? !chkStartup.checked : true);
      SafeStorage.setItem('ankora_show_welcome_startup', dontShow ? 'false' : 'true');
      try {
        await TauriBridge.invoke('set_first_run_completed', { dontShowAgain: dontShow });
      } catch (e) {}
      toast('Ankora Karşılayıcı tamamlandı.', 'success');
      if (typeof WindowManager !== 'undefined') WindowManager.close('win-welcome');
    }
  };

  // ============================================================================
  // 2. TELEFON BAĞLANTISI (KDE CONNECT TABANLI)
  // ============================================================================
  const PhoneConnectManager = {
    _busy: false,

    init() {
      const btnRefresh = document.getElementById('phone-btn-refresh');
      if (btnRefresh) btnRefresh.addEventListener('click', () => this.refresh(true));

      const btnInstall = document.getElementById('phone-btn-install');
      if (btnInstall) btnInstall.addEventListener('click', () => this.installKdeConnect());
    },

    async installKdeConnect() {
      if (this._busy) return;
      this._busy = true;
      const btn = document.getElementById('phone-btn-install');
      const statusEl = document.getElementById('phone-action-log');
      if (btn) {
        btn.disabled = true;
        btn.textContent = 'KDE Connect Kuruluyor...';
      }
      if (statusEl) statusEl.textContent = 'KDE Connect (.deb) indiriliyor ve eşleştirme servisi başlatılıyor...';
      try {
        const msg = await TauriBridge.invoke('phone_connect_setup', {});
        toast(msg || 'KDE Connect hazır.', 'success');
        if (statusEl) statusEl.textContent = msg;
        if (typeof StoreManager !== 'undefined' && StoreManager.syncInstalledState) {
          StoreManager.syncInstalledState('kdeconnect', true);
          StoreManager.saveInstalledState();
        }
        await this.refresh(true);
      } catch (err) {
        const msg = String((err && err.message) || err || 'Kurulum başarısız.');
        if (statusEl) statusEl.textContent = msg;
        toast(msg, 'error');
      } finally {
        this._busy = false;
        if (btn) {
          btn.disabled = false;
          btn.textContent = 'KDE Connect Kur';
        }
      }
    },

    async refresh(activeRefresh = false) {
      const pill = document.getElementById('phone-status-pill');
      const banner = document.getElementById('phone-install-banner');
      const list = document.getElementById('phone-devices-list');
      const logEl = document.getElementById('phone-action-log');
      if (!list) return;

      try {
        if (activeRefresh) {
          await TauriBridge.invoke('phone_connect_action', { action: 'refresh' }).catch(() => {});
        }
        const st = await TauriBridge.invoke('phone_connect_status', {});
        if (banner) banner.hidden = Boolean(st && st.installed);
        if (pill) {
          if (st && st.demo) {
            pill.textContent = 'Önizleme Modu';
          } else if (st && st.installed) {
            pill.textContent = st.daemon_running ? 'Servis Aktif' : 'Servis Hazır';
          } else {
            pill.textContent = 'Kurulu Değil';
          }
        }

        list.textContent = '';
        const devices = (st && Array.isArray(st.devices)) ? st.devices : [];
        if (!st || !st.installed) {
          list.appendChild(makeEl('div', 'eco-empty-card', 'Başlamak için yukarıdan "KDE Connect Kur" düğmesine tıklayın ve telefonunuza Android Play Store / F-Droid veya iOS App Store üzerinden KDE Connect yükleyin.'));
          return;
        }
        if (devices.length === 0) {
          list.appendChild(makeEl('div', 'eco-empty-card', 'Aynı Wi-Fi ağında cihaz aranıyor. Telefonunuzda KDE Connect uygulamasını açıp "Yeni Cihaz Ekle" bölümünden bu bilgisayarı seçebilirsiniz.'));
          return;
        }

        devices.forEach((dev) => {
          const card = makeEl('article', 'eco-device-card');
          const head = makeEl('div', 'eco-device-head');
          const titleWrap = makeEl('div', 'eco-device-titles');
          titleWrap.appendChild(makeEl('strong', 'eco-device-name', dev.name || dev.id));
          titleWrap.appendChild(makeEl('span', 'eco-device-sub', `${dev.paired ? 'Eşleştirildi' : 'Eşleşme Bekliyor'} · ${dev.reachable ? 'Çevrimiçi' : 'Ulaşılamıyor'}`));

          const badge = makeEl('span', `eco-state-chip${dev.reachable ? ' is-ready' : ''}`, dev.reachable ? 'Bağlı' : 'Çevrimdışı');
          head.appendChild(titleWrap);
          head.appendChild(badge);
          card.appendChild(head);

          const actions = makeEl('div', 'eco-device-actions');
          const addBtn = (label, act, payloadFn) => {
            const b = makeEl('button', 'btn-pkg-sm', label);
            b.type = 'button';
            b.addEventListener('click', async () => {
              const payload = typeof payloadFn === 'function' ? payloadFn() : null;
              if (payloadFn && payload === null) return;
              b.disabled = true;
              try {
                const res = await TauriBridge.invoke('phone_connect_action', {
                  action: act,
                  deviceId: dev.id,
                  payload
                });
                if (logEl) logEl.textContent = res || `${label} gönderildi.`;
                toast(`${dev.name || 'Cihaz'}: ${label} tamamlandı.`, 'success');
                if (act === 'pair' || act === 'unpair') this.refresh(false);
              } catch (err) {
                const errStr = String((err && err.message) || err || 'İşlem başarısız.');
                if (logEl) logEl.textContent = errStr;
                toast(errStr, 'error');
              } finally {
                b.disabled = false;
              }
            });
            actions.appendChild(b);
          };

          if (dev.paired) {
            addBtn('Ping Gönder', 'ping');
            addBtn('Telefonu Çaldır', 'ring');
            addBtn('Panoyu Gönder', 'send-clipboard');
            addBtn('Eşleşmeyi Kaldır', 'unpair');
          } else {
            addBtn('Eşleştirme İsteği Gönder', 'pair');
          }
          card.appendChild(actions);

          if (dev.paired) {
            const shareRow = makeEl('div', 'eco-share-row');
            const txtInput = document.createElement('input');
            txtInput.type = 'text';
            txtInput.className = 'eco-input';
            txtInput.placeholder = 'Telefona metin veya bağlantı gönder...';
            const btnTxt = makeEl('button', 'btn-pkg-sm', 'Metin Gönder');
            btnTxt.type = 'button';
            btnTxt.addEventListener('click', async () => {
              const val = txtInput.value.trim();
              if (!val) return;
              btnTxt.disabled = true;
              try {
                await TauriBridge.invoke('phone_connect_action', {
                  action: 'send-text',
                  deviceId: dev.id,
                  payload: val
                });
                txtInput.value = '';
                toast('Metin telefona gönderildi.', 'success');
              } catch (err) {
                toast(String((err && err.message) || err), 'error');
              } finally {
                btnTxt.disabled = false;
              }
            });

            const fileInput = document.createElement('input');
            fileInput.type = 'text';
            fileInput.className = 'eco-input';
            fileInput.placeholder = 'Dosya yolu (/home/ankora/...)';
            const btnFile = makeEl('button', 'btn-pkg-sm', 'Dosya Gönder');
            btnFile.type = 'button';
            btnFile.addEventListener('click', async () => {
              const val = fileInput.value.trim();
              if (!val) return;
              btnFile.disabled = true;
              try {
                await TauriBridge.invoke('phone_connect_action', {
                  action: 'send-file',
                  deviceId: dev.id,
                  payload: val
                });
                toast('Dosya aktarımı başlatıldı.', 'success');
              } catch (err) {
                toast(String((err && err.message) || err), 'error');
              } finally {
                btnFile.disabled = false;
              }
            });

            shareRow.appendChild(txtInput);
            shareRow.appendChild(btnTxt);
            shareRow.appendChild(fileInput);
            shareRow.appendChild(btnFile);
            card.appendChild(shareRow);
          }

          list.appendChild(card);
        });
      } catch (err) {
        if (logEl) logEl.textContent = String((err && err.message) || err);
      }
    }
  };

  // ============================================================================
  // 3. ANKORA WEB MAĞAZASI (WEBAPP KURULUM VE YÖNETİMİ)
  // ============================================================================
  const WebAppStoreManager = {
    _busy: false,
    _activeCat: 'all',
    _searchQuery: '',
    _installedApps: [],
    _defaultEngine: 'brave-browser',

    presets: [
      { slug: 'instagram', name: 'Instagram', url: 'https://www.instagram.com', category: 'Sosyal', desc: 'Fotoğraf, Reels ve mesajlaşma için ayrı pencereli Instagram WebApp' },
      { slug: 'whatsapp-web', name: 'WhatsApp Web', url: 'https://web.whatsapp.com', category: 'Sosyal', desc: 'QR kodla masaüstünden kesintisiz WhatsApp sohbet penceresi' },
      { slug: 'x-twitter', name: 'X (Twitter)', url: 'https://x.com', category: 'Sosyal', desc: 'Canlı akış ve gündem takibi için özel X masaüstü uygulaması' },
      { slug: 'telegram-web', name: 'Telegram Web', url: 'https://web.telegram.org', category: 'Sosyal', desc: 'Kurulum gerektirmeden tarayıcı tabanlı hızlı Telegram istemcisi' },
      { slug: 'discord-web', name: 'Discord Web', url: 'https://discord.com/app', category: 'Sosyal', desc: 'Tarayıcı tabanlı Discord ses ve topluluk kanalları penceresi' },
      { slug: 'youtube', name: 'YouTube', url: 'https://www.youtube.com', category: 'Medya', desc: 'Reklamsız tam ekran hissiyatlı ayrı YouTube video uygulaması' },
      { slug: 'youtube-music', name: 'YouTube Music', url: 'https://music.youtube.com', category: 'Medya', desc: 'Çalma listeleri ve albümler için hafif masaüstü müzik çalar' },
      { slug: 'spotify-web', name: 'Spotify Web Player', url: 'https://open.spotify.com', category: 'Medya', desc: 'Flatpak kurmadan Spotify müzik ve podcast masaüstü penceresi' },
      { slug: 'netflix', name: 'Netflix', url: 'https://www.netflix.com', category: 'Medya', desc: 'Dizi ve filmler için izole masaüstü izleme penceresi' },
      { slug: 'twitch', name: 'Twitch', url: 'https://www.twitch.tv', category: 'Medya', desc: 'Canlı yayınlar ve sohbet takibi için masaüstü uygulaması' },
      { slug: 'chatgpt', name: 'ChatGPT', url: 'https://chatgpt.com', category: 'Yapay Zekâ', desc: 'OpenAI ChatGPT sohbet ve kod asistanına tek tıkla erişim' },
      { slug: 'gemini', name: 'Google Gemini', url: 'https://gemini.google.com', category: 'Yapay Zekâ', desc: 'Google Gemini masaüstü WebApp çalışma alanı' },
      { slug: 'claude', name: 'Claude AI', url: 'https://claude.ai', category: 'Yapay Zekâ', desc: 'Anthropic Claude yapay zekâ sohbet ve analiz penceresi' },
      { slug: 'eba', name: 'EBA (Eğitim Bilişim Ağı)', url: 'https://www.eba.gov.tr', category: 'Okul & MEB', desc: 'Öğretmen ve öğrenciler için ders içeriklerine doğrudan masaüstü kısayolu' },
      { slug: 'e-okul-vbs', name: 'e-Okul VBS', url: 'https://eokulyd.meb.gov.tr', category: 'Okul & MEB', desc: 'MEB e-Okul veli ve öğrenci bilgilendirme sistemi uygulaması' },
      { slug: 'canva', name: 'Canva Tasarım', url: 'https://www.canva.com', category: 'Ofis & Tasarım', desc: 'Sunum, afiş ve sosyal medya tasarımı için masaüstü uygulaması' },
      { slug: 'figma', name: 'Figma', url: 'https://www.figma.com', category: 'Ofis & Tasarım', desc: 'Arayüz ve ortak tasarım çalışmaları için izole Figma penceresi' },
      { slug: 'notion', name: 'Notion', url: 'https://www.notion.so', category: 'Ofis & Tasarım', desc: 'Notlar, proje takibi ve dokümanlar için Notion masaüstü penceresi' },
      { slug: 'google-docs', name: 'Google Dokümanlar', url: 'https://docs.google.com', category: 'Ofis & Tasarım', desc: 'Bulut tabanlı belge düzenleyici için doğrudan masaüstü kısayolu' },
      { slug: 'gmail', name: 'Gmail', url: 'https://mail.google.com', category: 'Ofis & Tasarım', desc: 'E-posta kutunuzu tarayıcı sekmelerinden ayrı pencerede tutun' }
    ],

    init() {
      const form = document.getElementById('webapp-custom-form');
      if (form) {
        form.addEventListener('submit', (e) => {
          e.preventDefault();
          this.handleCustomInstall();
        });
      }

      const searchEl = document.getElementById('webapp-search-input');
      if (searchEl) {
        searchEl.addEventListener('input', () => {
          this._searchQuery = searchEl.value.trim().toLowerCase();
          this.renderGrid();
        });
      }

      const pillsWrap = document.getElementById('webapp-cat-pills');
      if (pillsWrap) {
        pillsWrap.querySelectorAll('[data-webapp-cat]').forEach((btn) => {
          btn.addEventListener('click', () => {
            this._activeCat = btn.getAttribute('data-webapp-cat') || 'all';
            pillsWrap.querySelectorAll('[data-webapp-cat]').forEach((b) => {
              b.classList.toggle('active', b === btn);
            });
            this.renderGrid();
          });
        });
      }

      const btnRefresh = document.getElementById('webapp-btn-refresh');
      if (btnRefresh) btnRefresh.addEventListener('click', () => this.refresh());

      this.syncEngineSelect(['brave-browser', 'chromium', 'firefox-esr'], 'brave-browser');
      this.renderGrid();
    },

    syncEngineSelect(engines, defaultEngine) {
      this._defaultEngine = defaultEngine || 'brave-browser';
      const sel = document.getElementById('webapp-engine-select');
      const pill = document.getElementById('webapp-engine-pill');
      const labels = {
        'brave-browser': 'Brave (App Modu)',
        'chromium': 'Chromium (App Modu)',
        'google-chrome': 'Google Chrome',
        'firefox-esr': 'Firefox ESR',
        'firefox': 'Firefox',
        'xdg-open': 'Sistem Tarayıcısı'
      };
      if (sel && Array.isArray(engines) && engines.length > 0) {
        const prev = sel.value;
        sel.textContent = '';
        engines.forEach((eng) => {
          const opt = document.createElement('option');
          opt.value = eng;
          opt.textContent = labels[eng] || eng;
          sel.appendChild(opt);
        });
        if (prev && engines.includes(prev)) {
          sel.value = prev;
        } else if (engines.includes(this._defaultEngine)) {
          sel.value = this._defaultEngine;
        }
      }
      if (pill) {
        pill.textContent = labels[this._defaultEngine] || this._defaultEngine;
      }
    },

    normalizeUrl(raw) {
      let val = String(raw || '').trim();
      if (!val) return '';
      if (!/^https?:\/\//i.test(val)) {
        val = `https://${val}`;
      }
      try {
        const u = new URL(val);
        if (!['http:', 'https:'].includes(u.protocol) || !u.hostname) return '';
        return u.toString();
      } catch (e) {
        return '';
      }
    },

    async handleCustomInstall() {
      const nameEl = document.getElementById('webapp-custom-name');
      const urlEl = document.getElementById('webapp-custom-url');
      const catEl = document.getElementById('webapp-custom-cat');
      if (!nameEl || !urlEl) return;

      const name = nameEl.value.trim();
      const normalizedUrl = this.normalizeUrl(urlEl.value);
      const category = (catEl && catEl.value) ? catEl.value : 'Web';

      if (!name) {
        toast('Lütfen WebApp için bir uygulama adı girin.', 'error');
        nameEl.focus();
        return;
      }
      if (!normalizedUrl) {
        toast('Lütfen geçerli bir http:// veya https:// adresi girin.', 'error');
        urlEl.focus();
        return;
      }

      const ok = await this.installApp({ name, url: normalizedUrl, category });
      if (ok) {
        nameEl.value = '';
        urlEl.value = '';
      }
    },

    async installApp(item) {
      if (this._busy) return false;
      this._busy = true;
      const logEl = document.getElementById('webapp-status-log');
      const isoEl = document.getElementById('webapp-opt-isolated');
      const deskEl = document.getElementById('webapp-opt-desktop');
      const engEl = document.getElementById('webapp-engine-select');

      const isolated = isoEl ? isoEl.checked : true;
      const addDesktop = deskEl ? deskEl.checked : true;
      const engine = (engEl && engEl.value) ? engEl.value : this._defaultEngine;

      if (logEl) logEl.textContent = `${item.name} masaüstü WebApp olarak kuruluyor...`;
      try {
        await TauriBridge.invoke('webapp_install', {
          name: item.name,
          url: item.url,
          category: item.category || 'Web',
          engine,
          isolated,
          addDesktop
        });
        toast(`${item.name} WebApp olarak kuruldu ve menüye eklendi.`, 'success');
        if (logEl) logEl.textContent = `${item.name} hazır (${item.url}).`;
        if (typeof XdgDesktopEngine !== 'undefined' && typeof XdgDesktopEngine.rescanXdgApps === 'function') {
          XdgDesktopEngine.rescanXdgApps(false);
        }
        await this.refresh();
        return true;
      } catch (err) {
        const msg = String((err && err.message) || err || 'WebApp kurulumu başarısız.');
        if (logEl) logEl.textContent = msg;
        toast(msg, 'error');
        return false;
      } finally {
        this._busy = false;
      }
    },

    async removeApp(slug, name) {
      if (this._busy) return;
      this._busy = true;
      const logEl = document.getElementById('webapp-status-log');
      if (logEl) logEl.textContent = `${name} kaldırılıyor...`;
      try {
        const msg = await TauriBridge.invoke('webapp_remove', { slug });
        toast(msg || `${name} kaldırıldı.`, 'success');
        if (logEl) logEl.textContent = msg || `${name} kaldırıldı.`;
        if (typeof XdgDesktopEngine !== 'undefined' && typeof XdgDesktopEngine.rescanXdgApps === 'function') {
          XdgDesktopEngine.rescanXdgApps(true);
        }
        await this.refresh();
      } catch (err) {
        const msg = String((err && err.message) || err || 'Kaldırılamadı.');
        if (logEl) logEl.textContent = msg;
        toast(msg, 'error');
      } finally {
        this._busy = false;
      }
    },

    async launchApp(slug, name) {
      const logEl = document.getElementById('webapp-status-log');
      try {
        const msg = await TauriBridge.invoke('webapp_launch', { slug });
        toast(`${name} başlatıldı.`, 'success');
        if (logEl) logEl.textContent = msg || `${name} açıldı.`;
      } catch (err) {
        const msg = String((err && err.message) || err || 'Başlatılamadı.');
        if (logEl) logEl.textContent = msg;
        toast(msg, 'error');
      }
    },

    mergedCatalog() {
      const installedBySlug = new Map();
      const installedByUrl = new Map();
      this._installedApps.forEach((app) => {
        if (!app) return;
        if (app.slug) installedBySlug.set(app.slug, app);
        if (app.url) installedByUrl.set(app.url.replace(/\/+$/, '').toLowerCase(), app);
      });

      const list = [];
      const seenSlugs = new Set();
      this.presets.forEach((p) => {
        const normUrl = p.url.replace(/\/+$/, '').toLowerCase();
        const match = installedBySlug.get(p.slug) || installedByUrl.get(normUrl);
        if (match) seenSlugs.add(match.slug);
        list.push({
          slug: match ? match.slug : p.slug,
          name: p.name,
          url: p.url,
          category: p.category,
          desc: p.desc,
          installed: Boolean(match),
          engine: match ? match.engine : this._defaultEngine
        });
      });

      this._installedApps.forEach((app) => {
        if (!app || !app.slug || seenSlugs.has(app.slug)) return;
        list.unshift({
          slug: app.slug,
          name: app.name || app.slug,
          url: app.url,
          category: app.category || 'Özel Site',
          desc: app.url,
          installed: true,
          custom: true,
          engine: app.engine || this._defaultEngine
        });
      });
      return list;
    },

    renderGrid() {
      const grid = document.getElementById('webapp-catalog-grid');
      if (!grid) return;
      grid.textContent = '';

      const items = this.mergedCatalog().filter((item) => {
        if (this._activeCat === 'installed' && !item.installed) return false;
        if (this._activeCat !== 'all' && this._activeCat !== 'installed' && item.category !== this._activeCat) return false;
        if (this._searchQuery) {
          const hay = `${item.name} ${item.url} ${item.category} ${item.desc}`.toLowerCase();
          if (!hay.includes(this._searchQuery)) return false;
        }
        return true;
      });

      if (items.length === 0) {
        grid.appendChild(makeEl('div', 'eco-empty-card', 'Bu filtreyle eşleşen WebApp bulunamadı. Yukarıdaki formdan dilediğiniz web adresini doğrudan ekleyebilirsiniz.'));
        return;
      }

      items.forEach((item) => {
        const card = makeEl('article', 'eco-gaming-card webapp-card');
        const top = makeEl('div', 'eco-gaming-top');
        const titles = makeEl('div', 'eco-gaming-titles');
        titles.appendChild(makeEl('strong', 'eco-gaming-name', item.name));
        titles.appendChild(makeEl('span', 'eco-gaming-cat', item.category));
        const pill = makeEl('span', `eco-state-chip${item.installed ? ' is-ready' : ''}`, item.installed ? 'Kurulu' : 'WebApp');
        top.appendChild(titles);
        top.appendChild(pill);

        const desc = makeEl('p', 'eco-gaming-desc', item.desc);
        const hostEl = makeEl('div', 'webapp-url-tag', item.url);
        const footer = makeEl('div', 'eco-gaming-footer');

        if (item.installed) {
          const btnOpen = makeEl('button', 'btn-pkg btn-pkg-open', 'Aç');
          btnOpen.type = 'button';
          btnOpen.addEventListener('click', () => this.launchApp(item.slug, item.name));

          const btnDel = makeEl('button', 'btn-pkg installed', 'Kaldır');
          btnDel.type = 'button';
          btnDel.disabled = this._busy;
          btnDel.addEventListener('click', () => this.removeApp(item.slug, item.name));

          footer.appendChild(btnOpen);
          footer.appendChild(btnDel);
        } else {
          const btnInst = makeEl('button', 'btn-pkg', 'Uygulama Kur');
          btnInst.type = 'button';
          btnInst.disabled = this._busy;
          btnInst.addEventListener('click', () => this.installApp(item));
          footer.appendChild(btnInst);
        }

        card.appendChild(top);
        card.appendChild(desc);
        card.appendChild(hostEl);
        card.appendChild(footer);
        grid.appendChild(card);
      });
    },

    async refresh() {
      const logEl = document.getElementById('webapp-status-log');
      try {
        const st = await TauriBridge.invoke('webapp_list', {});
        this._installedApps = (st && Array.isArray(st.apps)) ? st.apps : [];
        if (st && Array.isArray(st.available_engines)) {
          this.syncEngineSelect(st.available_engines, st.default_engine || 'brave-browser');
        }
        const pill = document.getElementById('webapp-engine-pill');
        if (pill && st && st.demo) {
          pill.textContent = 'Önizleme Modu';
        }
        this.renderGrid();
      } catch (err) {
        if (logEl) logEl.textContent = String((err && err.message) || err);
      }
    }
  };

  // ============================================================================
  // 4. OYUN & WİNDOWS UYUMLULUK MERKEZİ
  // ============================================================================
  const GamingHubManager = {
    _busy: false,

    catalog: [
      { key: 'steam', storeId: 'steam', name: 'Steam (Proton)', flatpak: 'com.valvesoftware.Steam', cat: 'Oyun Platformu', desc: 'Valve resmi istemcisi ve Windows oyunları için Proton katmanı' },
      { key: 'heroic', storeId: 'flatpak-heroic', name: 'Heroic Games Launcher', flatpak: 'com.heroicgameslauncher.hgl', cat: 'Epic & GOG', desc: 'Epic Games ve GOG kütüphaneleri için açık kaynak başlatıcı' },
      { key: 'lutris', storeId: 'flatpak-lutris', name: 'Lutris', flatpak: 'net.lutris.Lutris', cat: 'Evrensel', desc: 'Tüm oyun ve emülatör kütüphanelerini tek yerden yönetir' },
      { key: 'bottles', storeId: 'flatpak-bottles', name: 'Bottles', flatpak: 'com.usebottles.bottles', cat: 'Windows Kapsayıcı', desc: '.exe program ve oyunları izole Wine şişelerinde çalıştırır' },
      { key: 'wine', storeId: 'wine', name: 'Wine', deb: 'wine', cat: 'Uyumluluk', desc: 'Windows ikili dosyalarını (.exe / .msi) doğrudan çalıştırır', exec: 'winecfg' },
      { key: 'winetricks', storeId: 'winetricks', name: 'Winetricks', deb: 'winetricks', cat: 'Ek Bileşen', desc: 'DirectX, VC++ Runtime ve .NET yardımcılarını kurar' },
      { key: 'gamemode', storeId: 'gamemode', name: 'Feral GameMode', deb: 'gamemode', cat: 'Performans', desc: 'Oyun sırasında işlemci ve G/Ç önceliğini otomatik artırır' },
      { key: 'win_fonts', storeId: 'fonts-liberation', name: 'Temel Windows Yazı Tipleri', debs: ['fonts-liberation', 'fonts-crosextra-carlito', 'fonts-crosextra-caladea'], cat: 'Yazı Tipi Uyumu', desc: 'Calibri, Cambria ve Arial metrikleriyle birebir uyumlu açık yazı tipleri' },
      { key: 'vulkan_tools', storeId: 'vulkan-tools', name: 'Vulkan Araçları', deb: 'vulkan-tools', cat: 'Grafik API', desc: 'Proton/DXVK donanım uyumluluğunu ve Vulkan desteğini doğrular' }
    ],

    profiles: {
      gamer: { label: 'Standart Oyuncu Paketi', keys: ['steam', 'gamemode', 'vulkan_tools'] },
      epic: { label: 'Epic / GOG & Lutris Paketi', keys: ['heroic', 'lutris', 'gamemode'] },
      windows: { label: 'Windows Program Uyumu Paketi', keys: ['bottles', 'wine', 'winetricks', 'win_fonts'] }
    },

    init() {
      const bind = (id, fn) => {
        const el = document.getElementById(id);
        if (el) el.addEventListener('click', fn);
      };
      bind('gaming-btn-refresh', () => this.refresh());
      bind('gaming-prof-gamer', () => this.installProfile('gamer'));
      bind('gaming-prof-epic', () => this.installProfile('epic'));
      bind('gaming-prof-windows', () => this.installProfile('windows'));
      this.renderCatalog({});
    },

    async installEntry(item) {
      if (item.flatpak) {
        await TauriBridge.invoke('install_flatpak_app', { appId: item.flatpak });
      } else if (Array.isArray(item.debs)) {
        for (const pkg of item.debs) {
          await TauriBridge.invoke('install_deb_package', { packageName: pkg });
        }
      } else if (item.deb) {
        await TauriBridge.invoke('install_deb_package', { packageName: item.deb });
      }
      if (typeof StoreManager !== 'undefined' && StoreManager.syncInstalledState && item.storeId) {
        StoreManager.syncInstalledState(item.storeId, true);
        StoreManager.saveInstalledState();
      }
    },

    async installProfile(profileKey) {
      const prof = this.profiles[profileKey];
      if (!prof || this._busy) return;
      this._busy = true;
      const statusEl = document.getElementById('gaming-status-log');
      if (statusEl) statusEl.textContent = `${prof.label} kuruluyor...`;

      let ok = 0;
      let errCount = 0;
      for (const k of prof.keys) {
        const item = this.catalog.find((c) => c.key === k);
        if (!item) continue;
        if (statusEl) statusEl.textContent = `${prof.label}: ${item.name} kuruluyor...`;
        try {
          await this.installEntry(item);
          ok++;
        } catch (err) {
          errCount++;
        }
      }

      this._busy = false;
      if (typeof XdgDesktopEngine !== 'undefined' && XdgDesktopEngine.rescanXdgApps) {
        XdgDesktopEngine.rescanXdgApps(false);
      }
      const msg = `${prof.label}: ${ok} bileşen kuruldu${errCount ? `, ${errCount} başarısız` : ''}.`;
      if (statusEl) statusEl.textContent = msg;
      toast(msg, errCount ? 'info' : 'success');
      await this.refresh();
    },

    renderCatalog(itemsState = {}) {
      const grid = document.getElementById('gaming-items-grid');
      const statusEl = document.getElementById('gaming-status-log');
      if (!grid) return;

      grid.textContent = '';
      this.catalog.forEach((item) => {
        const isInstalled = Boolean(itemsState[item.key]);
        const card = makeEl('article', 'eco-gaming-card');

        const top = makeEl('div', 'eco-gaming-top');
        const titles = makeEl('div', 'eco-gaming-titles');
        titles.appendChild(makeEl('strong', 'eco-gaming-name', item.name));
        titles.appendChild(makeEl('span', 'eco-gaming-cat', item.cat));
        const pill = makeEl('span', `eco-state-chip${isInstalled ? ' is-ready' : ''}`, isInstalled ? 'Kurulu' : 'Kurulabilir');
        top.appendChild(titles);
        top.appendChild(pill);

        const desc = makeEl('p', 'eco-gaming-desc', item.desc);
        const footer = makeEl('div', 'eco-gaming-footer');

        if (isInstalled && (item.flatpak || item.exec)) {
          const btnOpen = makeEl('button', 'btn-pkg btn-pkg-open', 'Aç');
          btnOpen.type = 'button';
          btnOpen.addEventListener('click', () => {
            const execCmd = item.flatpak ? `flatpak run ${item.flatpak}` : item.exec;
            TauriBridge.invoke('launch_application', { exec: execCmd }).catch((err) => {
              toast(String((err && err.message) || err), 'error');
            });
          });
          footer.appendChild(btnOpen);
        }

        if (!isInstalled) {
          const btnInstall = makeEl('button', 'btn-pkg', 'Tek Tıkla Kur');
          btnInstall.type = 'button';
          btnInstall.disabled = this._busy;
          btnInstall.addEventListener('click', async () => {
            if (this._busy) return;
            this._busy = true;
            btnInstall.disabled = true;
            btnInstall.textContent = 'Kuruluyor...';
            if (statusEl) statusEl.textContent = `${item.name} kuruluyor...`;
            try {
              await this.installEntry(item);
              toast(`${item.name} kuruldu.`, 'success');
              if (statusEl) statusEl.textContent = `${item.name} başarıyla kuruldu.`;
              if (typeof XdgDesktopEngine !== 'undefined' && XdgDesktopEngine.rescanXdgApps) {
                XdgDesktopEngine.rescanXdgApps(false);
              }
            } catch (err) {
              const msg = String((err && err.message) || err || 'Kurulum başarısız.');
              if (statusEl) statusEl.textContent = msg;
              toast(msg, 'error');
            } finally {
              this._busy = false;
              await this.refresh();
            }
          });
          footer.appendChild(btnInstall);
        } else {
          footer.appendChild(makeEl('span', 'eco-ready-note', 'Kullanıma hazır'));
        }

        card.appendChild(top);
        card.appendChild(desc);
        card.appendChild(footer);
        grid.appendChild(card);
      });
    },

    async refresh() {
      const grid = document.getElementById('gaming-items-grid');
      const vulkanBadge = document.getElementById('gaming-vulkan-pill');
      const statusEl = document.getElementById('gaming-status-log');
      if (!grid) return;

      if (grid.childElementCount === 0) {
        this.renderCatalog({});
      }

      try {
        const st = await TauriBridge.invoke('gaming_hub_status', {});
        const itemsState = (st && st.items) ? st.items : {};
        if (vulkanBadge) {
          if (st && st.demo) {
            vulkanBadge.textContent = 'Önizleme Modu';
          } else {
            vulkanBadge.className = `eco-state-chip${st && st.vulkan_ready ? ' is-ready' : ''}`;
            vulkanBadge.textContent = (st && st.vulkan_ready) ? 'Vulkan ICD Hazır' : 'Vulkan Kontrol Edilmedi';
          }
        }
        this.renderCatalog(itemsState);
      } catch (err) {
        if (statusEl) statusEl.textContent = String((err && err.message) || err);
      }
    }
  };

  Object.assign(window, { OobeWizard, PhoneConnectManager, WebAppStoreManager, GamingHubManager });
})();
