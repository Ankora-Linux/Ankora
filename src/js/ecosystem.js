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
  // 1. İLK AÇILIŞ SİHİRBAZI (OOBE WIZARD)
  // ============================================================================
  const OobeWizard = {
    currentStep: 1,
    totalSteps: 4,
    _wifiSelectedSsid: null,
    _installingBundle: false,

    starterPackages: [
      { id: 'brave', name: 'Brave Tarayıcı', desc: 'Reklam engelleyicili hızlı web tarayıcısı', vendor: 'brave', deb: 'brave-browser' },
      { id: 'firefox-esr', name: 'Firefox ESR', desc: 'Mozilla kurumsal güvenlik odaklı tarayıcı', deb: 'firefox-esr' },
      { id: 'libreoffice', name: 'LibreOffice', desc: 'Word, Excel ve PowerPoint uyumlu tam ofis', deb: 'libreoffice' },
      { id: 'vlc', name: 'VLC Media Player', desc: 'Her ses ve video biçimini açan oynatıcı', deb: 'vlc' },
      { id: 'p7zip-full', name: '7-Zip Arşiv', desc: 'ZIP, 7z ve RAR arşiv açma/sıkıştırma aracı', deb: '7zip' }
    ],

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

      const bundleBtn = document.getElementById('oobe-btn-install-bundle');
      if (bundleBtn) bundleBtn.addEventListener('click', () => this.installStarterBundle());

      document.querySelectorAll('[data-oobe-open]').forEach((btn) => {
        btn.addEventListener('click', () => {
          const target = btn.getAttribute('data-oobe-open');
          if (target && typeof WindowManager !== 'undefined') WindowManager.open(target);
        });
      });

      this.renderStarterList();
      this.goToStep(1);
    },

    goToStep(step) {
      this.currentStep = Math.max(1, Math.min(this.totalSteps, step));
      document.querySelectorAll('[data-oobe-step]').forEach((btn) => {
        const s = Number(btn.getAttribute('data-oobe-step'));
        btn.classList.toggle('active', s === this.currentStep);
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
      } else if (this.currentStep === 3) {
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
          if (pkg.vendor) {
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
      const chk = document.getElementById('chk-show-on-startup');
      if (chk) {
        SafeStorage.setItem('ankora_show_welcome_startup', chk.checked ? 'true' : 'false');
        try {
          await TauriBridge.invoke('set_first_run_completed', { dontShowAgain: !chk.checked });
        } catch (e) {}
      }
      toast('Ankora Linux kurulum sihirbazı tamamlandı.', 'success');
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
  // 3. ANKORA ANDROİD DESTEĞİ (WAYDROİD + WESTON + SYSVİNİT)
  // ============================================================================
  const AndroidSupportManager = {
    _busy: false,
    _removeArmed: false,

    init() {
      const bind = (id, fn) => {
        const el = document.getElementById(id);
        if (el) el.addEventListener('click', fn);
      };
      bind('android-btn-install', () => this.runAction('install', 'Waydroid + Weston (SysVinit) kuruluyor ve Android imajı hazırlanıyor...'));
      bind('android-btn-stores', () => this.runAction('install-stores', 'F-Droid ve Aurora Store kuruluyor...'));
      bind('android-btn-start', () => this.runAction('start-session', 'Android penceresi (Weston) başlatılıyor...'));
      bind('android-btn-stop', () => this.runAction('stop-session', 'Android oturumu durduruluyor...'));
      bind('android-btn-refresh', () => this.refresh());
      bind('android-btn-open-files', () => {
        if (typeof WindowManager !== 'undefined') WindowManager.open('win-files');
      });
      bind('android-btn-remove', () => this.handleRemove());
    },

    async handleRemove() {
      const btn = document.getElementById('android-btn-remove');
      if (!this._removeArmed) {
        this._removeArmed = true;
        if (btn) btn.textContent = 'Kaldırmayı Onayla';
        setTimeout(() => {
          this._removeArmed = false;
          if (btn && !this._busy) btn.textContent = 'Waydroid Desteğini Kaldır';
        }, 5000);
        return;
      }
      this._removeArmed = false;
      if (btn) btn.textContent = 'Waydroid Desteğini Kaldır';
      await this.runAction('remove', 'Waydroid Android desteği sistemden kaldırılıyor...');
    },

    setButtonsDisabled(disabled) {
      ['android-btn-install', 'android-btn-stores', 'android-btn-start', 'android-btn-stop', 'android-btn-remove']
        .forEach((id) => {
          const el = document.getElementById(id);
          if (el) el.disabled = disabled;
        });
    },

    async runAction(action, logMsg) {
      if (this._busy) return;
      this._busy = true;
      this.setButtonsDisabled(true);
      const logEl = document.getElementById('android-log-output');
      if (logEl) logEl.textContent = logMsg;
      try {
        const out = await TauriBridge.invoke('android_support_action', { action });
        if (logEl) logEl.textContent = out || 'İşlem tamamlandı.';
        toast(out || 'Android işlemi tamamlandı.', 'success');
        await this.refresh();
      } catch (err) {
        const msg = String((err && err.message) || err || 'Android işlemi başarısız.');
        if (logEl) logEl.textContent = msg;
        toast(msg, 'error');
      } finally {
        this._busy = false;
        this.setButtonsDisabled(false);
        await this.refresh();
      }
    },

    async refresh() {
      const setChip = (id, ready, yesText = 'Hazır', noText = 'Kurulu Değil') => {
        const el = document.getElementById(id);
        if (!el) return;
        el.className = `eco-state-chip${ready ? ' is-ready' : ''}`;
        el.textContent = ready ? yesText : noText;
      };

      try {
        const st = await TauriBridge.invoke('android_support_status', {});
        setChip('android-st-waydroid', Boolean(st && st.waydroid_installed), 'Kurulu', 'Kurulu Değil');
        setChip('android-st-weston', Boolean(st && st.weston_installed), 'Kurulu', 'Kurulu Değil');
        setChip('android-st-binder', Boolean(st && st.binderfs_ready), 'Etkin', 'Bekleniyor');
        setChip('android-st-container', Boolean(st && st.container_running), 'Çalışıyor', 'Durdurulmuş');
        setChip('android-st-stores', Boolean(st && (st.fdroid_installed || st.aurora_installed)), 'Kurulu', 'Henüz Yok');

        const installed = Boolean(st && st.waydroid_installed);
        const btnStart = document.getElementById('android-btn-start');
        const btnStop = document.getElementById('android-btn-stop');
        const btnStores = document.getElementById('android-btn-stores');
        const btnRemove = document.getElementById('android-btn-remove');
        if (btnStart && !this._busy) btnStart.disabled = !installed && !(st && st.demo);
        if (btnStop && !this._busy) btnStop.disabled = !installed && !(st && st.demo);
        if (btnStores && !this._busy) btnStores.disabled = !installed && !(st && st.demo);
        if (btnRemove && !this._busy) btnRemove.disabled = !installed && !(st && st.demo);
      } catch (err) {}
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

  Object.assign(window, { OobeWizard, PhoneConnectManager, AndroidSupportManager, GamingHubManager });
})();
