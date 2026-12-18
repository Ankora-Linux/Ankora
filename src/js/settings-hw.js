// Ayaz DE Modülü: settings-hw.js
// Ayarlar > Donanım & Sürücü, Dizüstü Güç Yönetimi, Sistem Rehberi penceresi ve Güncelleyici sürüm cilası
(() => {
  'use strict';

  function el(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = String(text);
    return node;
  }

  function injectGuideWindow() {
    if (document.getElementById('win-guide')) return;
    const win = el('section', 'window');
    win.id = 'win-guide';
    win.style.cssText = 'top: 56px; left: 140px; width: 820px; height: 560px;';
    win.setAttribute('aria-labelledby', 'guide-header-title');

    const header = el('div', 'window-header');
    const meta = el('div', 'window-meta');
    const title = el('span', null, 'Ankora Sistem Rehberi');
    title.id = 'guide-header-title';
    meta.appendChild(title);

    const ctrls = el('div', 'window-controls');
    const bMin = el('button', 'ctrl-btn min', '−');
    bMin.title = 'Küçült';
    const bMax = el('button', 'ctrl-btn max', '□');
    bMax.title = 'Büyüt';
    const bClose = el('button', 'ctrl-btn close', '✕');
    bClose.title = 'Kapat';
    ctrls.append(bMin, bMax, bClose);
    header.append(meta, ctrls);

    const view = el('div', 'window-view');
    const shell = el('div', 'guide-shell');
    const sidebar = el('aside', 'guide-sidebar');
    sidebar.setAttribute('aria-label', 'Rehber Bölümleri');

    const tabs = [
      { id: 'first5', label: 'İlk 5 Dakika' },
      { id: 'windows', label: 'Windows’tan Geçiş' },
      { id: 'shortcuts', label: 'Klavye Kısayolları' },
      { id: 'troubleshoot', label: 'Hızlı Sorun Giderme' },
      { id: 'school', label: 'Okul & Tahta' }
    ];
    tabs.forEach((t, i) => {
      const btn = el('button', `guide-nav-btn${i === 0 ? ' active' : ''}`, t.label);
      btn.type = 'button';
      btn.setAttribute('data-guide-tab', t.id);
      sidebar.appendChild(btn);
    });

    const main = el('main', 'guide-main');
    main.id = 'guide-main-body';
    shell.append(sidebar, main);
    view.appendChild(shell);
    win.append(header, view);
    document.body.appendChild(win);

    // Başlat menüsüne Sistem Rehberi kartı ekle
    const pinnedGrid = document.querySelector('#start-menu .pinned-apps-grid');
    if (pinnedGrid && !pinnedGrid.querySelector('[data-open="win-guide"]')) {
      const card = el('div', 'pinned-app-card');
      card.setAttribute('data-open', 'win-guide');
      card.setAttribute('data-cats', 'favorites system');
      card.setAttribute('tabindex', '0');
      card.setAttribute('role', 'button');
      const iconBox = el('div', 'pinned-icon-box', '?');
      iconBox.style.fontWeight = '700';
      const cMeta = el('div', 'pinned-app-meta');
      cMeta.append(el('span', 'app-title', 'Sistem Rehberi'), el('span', 'app-desc', 'Hızlı Başlangıç'));
      card.append(iconBox, cMeta);
      card.addEventListener('click', () => {
        if (typeof WindowManager !== 'undefined') WindowManager.open('win-guide');
      });
      pinnedGrid.appendChild(card);
    }
  }

  function injectHardwareAndPowerSettings() {
    // 1. Merkezi base-files sürüm bilgisini dinamik olarak oku
    if (typeof TauriBridge !== 'undefined' && typeof TauriBridge.invoke === 'function') {
      TauriBridge.invoke('get_system_version').then((info) => {
        const ver = info && (info.version || info.VERSION_ID);
        if (!ver) return;
        const cleanVer = String(ver).replace(/^v/i, '');
        const updVer = document.getElementById('updater-curr-ver');
        if (updVer) updVer.textContent = `v${cleanVer}`;
        const updName = document.getElementById('updater-app-name');
        if (updName) updName.textContent = `Ankora Linux ${cleanVer} Güncelleyici`;
        const profVer = document.getElementById('desktop-profile-version');
        if (profVer) profVer.textContent = info.pretty_name || `Ankora Linux ${cleanVer}`;
      }).catch(() => {});
    }

    // 1b. Görünüm & Tema > Hafif Mod (Eski Bilgisayar)
    const themePane = document.getElementById('pane-set-theme');
    if (themePane && !document.getElementById('group-low-spec')) {
      const grp = el('div', 'settings-card-group');
      grp.appendChild(el('span', 'card-group-title', 'Hafif Mod (Eski Bilgisayar)'));
      const desc = el('p', null, '4 GB altı RAM veya yazılım grafik modunda bulanıklık ve animasyonları otomatik kapatır.');
      desc.style.cssText = 'font-size:12px;color:var(--text-muted);margin:4px 0 10px;line-height:1.45;';
      const pills = el('div', 'option-pill-group');
      pills.id = 'group-low-spec';
      const curMode = (typeof ThemeManager !== 'undefined' && ThemeManager.currentLowSpecMode)
        || (typeof SafeStorage !== 'undefined' && SafeStorage.getItem('ankora_low_spec_mode'))
        || 'auto';
      [
        { val: 'auto', label: 'Otomatik' },
        { val: 'on', label: 'Açık (Performans)' },
        { val: 'off', label: 'Kapalı' }
      ].forEach((opt) => {
        const btn = el('button', `option-pill-btn${curMode === opt.val ? ' active' : ''}`, opt.label);
        btn.type = 'button';
        btn.setAttribute('data-low-spec', opt.val);
        pills.appendChild(btn);
      });
      grp.append(desc, pills);
      themePane.appendChild(grp);
    }

    // 2. Ayarlar > Donanım & Sürücü ve Geliştirici & Servisler sekmeleri
    const navList = document.querySelector('#win-settings .settings-nav-list');
    const aboutBtn = navList ? navList.querySelector('[data-pane="pane-set-about"]') : null;
    const storagePane = document.getElementById('pane-set-storage');
    const contentWrap = document.querySelector('#win-settings .settings-panes-view, #win-settings .settings-content')
      || (storagePane ? storagePane.parentElement : null);

    const activatePane = (targetBtn, targetPaneId) => {
      if (navList) navList.querySelectorAll('.settings-nav-item').forEach((b) => b.classList.remove('active'));
      targetBtn.classList.add('active');
      document.querySelectorAll('#win-settings .settings-pane').forEach((p) => p.classList.remove('active'));
      const pane = document.getElementById(targetPaneId);
      if (pane) pane.classList.add('active');
    };

    if (navList && !navList.querySelector('[data-pane="pane-set-hardware"]')) {
      const hwBtn = el('button', 'settings-nav-item');
      hwBtn.setAttribute('data-pane', 'pane-set-hardware');
      hwBtn.appendChild(el('span', null, 'Donanım & Sürücü'));
      hwBtn.addEventListener('click', () => activatePane(hwBtn, 'pane-set-hardware'));
      if (aboutBtn) navList.insertBefore(hwBtn, aboutBtn);
      else navList.appendChild(hwBtn);
    }

    if (navList && !navList.querySelector('[data-pane="pane-set-dev"]')) {
      const devBtn = el('button', 'settings-nav-item');
      devBtn.setAttribute('data-pane', 'pane-set-dev');
      devBtn.appendChild(el('span', null, 'Geliştirici & Servisler'));
      devBtn.addEventListener('click', () => activatePane(devBtn, 'pane-set-dev'));
      if (aboutBtn) navList.insertBefore(devBtn, aboutBtn);
      else navList.appendChild(devBtn);
    }

    if (contentWrap && !document.getElementById('pane-set-hardware')) {
      const pane = el('div', 'settings-pane');
      pane.id = 'pane-set-hardware';
      const head = el('div', 'pane-header');
      head.append(
        el('h3', null, 'Donanım & Sürücü'),
        el('p', null, 'Algılanan sistem donanımı, grafik, ağ ve tahta sürücü durumu.')
      );

      const topRow = el('div', 'setting-row-item');
      const rDesc = el('div', 'row-desc');
      const rTitle = el('strong', null, 'Donanım Durumu');
      const rSub = el('span', null, 'Sistem bilgisi okunuyor...');
      rSub.id = 'hw-summary-status';
      rDesc.append(rTitle, rSub);

      const rCtrl = el('div', 'row-control');
      const btnScan = el('button', 'btn-pkg', 'Donanım & Sürücü Tara');
      btnScan.type = 'button';
      btnScan.id = 'btn-hw-scan';
      rCtrl.appendChild(btnScan);
      topRow.append(rDesc, rCtrl);

      const detailList = el('div');
      detailList.id = 'hw-detail-list';
      pane.append(head, topRow, detailList);

      if (storagePane) contentWrap.insertBefore(pane, storagePane);
      else contentWrap.appendChild(pane);
    }

    if (contentWrap && !document.getElementById('pane-set-dev')) {
      const pane = el('div', 'settings-pane');
      pane.id = 'pane-set-dev';
      const head = el('div', 'pane-header');
      head.append(
        el('h3', null, 'Geliştirici & SysVinit Servisleri'),
        el('p', null, 'Kurulu geliştirme araçları, Git kimliği, Ed25519 SSH anahtarı ve Devuan SysVinit servisleri.')
      );

      const grid = el('div', 'dev-panel-grid');

      const toolsCard = el('div', 'setting-row-item');
      toolsCard.style.flexDirection = 'column';
      toolsCard.style.alignItems = 'stretch';
      const tHead = el('div', 'row-desc');
      tHead.append(el('strong', null, 'Araç Zinciri Durumu'), el('span', null, 'Sistemde algılanan derleyici, çalışma zamanı ve konteyner araçları'));
      const tBadges = el('div', 'dev-tool-badges');
      tBadges.id = 'dev-tools-badges';
      toolsCard.append(tHead, tBadges);

      const gitCard = el('div', 'setting-row-item');
      gitCard.style.flexDirection = 'column';
      gitCard.style.alignItems = 'stretch';
      const gHead = el('div', 'row-desc');
      gHead.append(el('strong', null, 'Git Küresel Kimlik'), el('span', null, 'Yeni depolarda commit imzası için ad ve e-posta'));
      const gForm = el('form', 'dev-inline-form');
      gForm.id = 'dev-git-form';
      const gName = document.createElement('input');
      gName.type = 'text';
      gName.id = 'dev-git-name';
      gName.placeholder = 'Ad Soyad';
      const gMail = document.createElement('input');
      gMail.type = 'email';
      gMail.id = 'dev-git-email';
      gMail.placeholder = 'ad@ornek.com';
      const gSave = el('button', 'btn-pkg', 'Kaydet');
      gSave.type = 'submit';
      gForm.append(gName, gMail, gSave);
      gitCard.append(gHead, gForm);

      const sshCard = el('div', 'setting-row-item');
      sshCard.style.flexDirection = 'column';
      sshCard.style.alignItems = 'stretch';
      const sRowTop = el('div');
      sRowTop.style.cssText = 'display:flex;justify-content:space-between;align-items:center;gap:10px;flex-wrap:wrap;';
      const sDesc = el('div', 'row-desc');
      sDesc.append(el('strong', null, 'SSH Anahtarı (Ed25519)'), el('span', null, 'GitHub/GitLab bağlantısı için ~/.ssh/id_ed25519.pub'));
      const sBtns = el('div');
      sBtns.style.cssText = 'display:flex;gap:8px;';
      const btnGenSsh = el('button', 'btn-pkg', 'Anahtar Oluştur / Yenile');
      btnGenSsh.type = 'button';
      btnGenSsh.id = 'btn-dev-ssh-gen';
      const btnCopySsh = el('button', 'btn-pkg btn-pkg-open', 'Açık Anahtarı Kopyala');
      btnCopySsh.type = 'button';
      btnCopySsh.id = 'btn-dev-ssh-copy';
      btnCopySsh.hidden = true;
      sBtns.append(btnCopySsh, btnGenSsh);
      sRowTop.append(sDesc, sBtns);
      const sshBox = el('div', 'dev-ssh-box', 'Henüz Ed25519 açık anahtar oluşturulmamış.');
      sshBox.id = 'dev-ssh-pubkey-box';
      sshCard.append(sRowTop, sshBox);

      const svcCard = el('div', 'setting-row-item');
      svcCard.style.flexDirection = 'column';
      svcCard.style.alignItems = 'stretch';
      const svcTop = el('div');
      svcTop.style.cssText = 'display:flex;justify-content:space-between;align-items:center;gap:10px;';
      const svcDesc = el('div', 'row-desc');
      svcDesc.append(el('strong', null, 'SysVinit Servis Durumu'), el('span', null, 'Devuan systemd’siz ortamında kurulu servisler (service <ad> status)'));
      const btnSvcRefresh = el('button', 'btn-pkg btn-pkg-open', 'Yenile');
      btnSvcRefresh.type = 'button';
      btnSvcRefresh.id = 'btn-dev-svc-refresh';
      svcTop.append(svcDesc, btnSvcRefresh);
      const svcList = el('div', 'dev-service-list');
      svcList.id = 'dev-sysv-service-list';
      svcCard.append(svcTop, svcList);

      grid.append(toolsCard, gitCard, sshCard, svcCard);
      pane.append(head, grid);
      if (storagePane) contentWrap.insertBefore(pane, storagePane);
      else contentWrap.appendChild(pane);
    }

    // 3. Güç Yönetimi > Dizüstü kontrolleri (Parlaklık, %80 Şarj, Gece Işığı)
    const powerPane = document.getElementById('pane-set-power');
    if (powerPane && !document.getElementById('ctrl-hw-brightness')) {
      const mkToggleRow = (id, title, sub) => {
        const row = el('div', 'setting-row-item');
        const d = el('div', 'row-desc');
        d.append(el('strong', null, title), el('span', null, sub));
        const c = el('div', 'row-control');
        const lbl = el('label', 'toggle-switch');
        const inp = document.createElement('input');
        inp.type = 'checkbox';
        inp.id = id;
        lbl.append(inp, el('span', 'toggle-slider'));
        c.appendChild(lbl);
        row.append(d, c);
        return row;
      };

      const bRow = el('div', 'setting-row-item');
      const bd = el('div', 'row-desc');
      bd.append(el('strong', null, 'Ekran Parlaklığı (Dizüstü)'), el('span', null, 'Donanım arka ışık seviyesini ayarlar'));
      const bc = el('div', 'row-control');
      bc.style.cssText = 'display:flex;align-items:center;gap:10px;';
      const slider = document.createElement('input');
      slider.type = 'range';
      slider.id = 'ctrl-hw-brightness';
      slider.min = '20';
      slider.max = '100';
      slider.value = '85';
      const valSpan = el('span', 'select-mono', '%85');
      valSpan.id = 'ctrl-hw-brightness-val';
      bc.append(slider, valSpan);
      bRow.append(bd, bc);

      powerPane.append(
        bRow,
        mkToggleRow('ctrl-charge-limit', 'Pil Koruma (%80 Şarj Sınırı)', 'Destekleyen dizüstü bilgisayarlarda batarya ömrünü uzatır'),
        mkToggleRow('ctrl-night-light', 'Gece Işığı (Mavi Işık Filtresi)', 'Akşam saatlerinde göz yorgunluğunu azaltmak için sıcak ton uygular')
      );
    }
  }

  async function bindDeveloperControls() {
    const badgesEl = document.getElementById('dev-tools-badges');
    const gName = document.getElementById('dev-git-name');
    const gEmail = document.getElementById('dev-git-email');
    const gForm = document.getElementById('dev-git-form');
    const sshBox = document.getElementById('dev-ssh-pubkey-box');
    const btnGenSsh = document.getElementById('btn-dev-ssh-gen');
    const btnCopySsh = document.getElementById('btn-dev-ssh-copy');
    const svcList = document.getElementById('dev-sysv-service-list');
    const btnSvcRefresh = document.getElementById('btn-dev-svc-refresh');

    const refreshDevInfo = async () => {
      try {
        const info = await TauriBridge.invoke('get_dev_environment_info', {});
        if (!info) return;
        if (badgesEl && Array.isArray(info.tools)) {
          badgesEl.replaceChildren();
          info.tools.forEach((t) => {
            const label = t.installed ? `${t.name}: kurulu` : `${t.name}: yok`;
            const badge = el('span', `dev-tool-badge${t.installed ? ' is-present' : ''}`, label);
            if (t.version) badge.title = t.version;
            badgesEl.appendChild(badge);
          });
        }
        if (gName && info.git_name) gName.value = info.git_name;
        if (gEmail && info.git_email) gEmail.value = info.git_email;
        if (sshBox && info.has_ssh_key && info.ssh_public_key) {
          sshBox.textContent = info.ssh_public_key;
          if (btnCopySsh) btnCopySsh.hidden = false;
        }
      } catch (_) {}
    };

    const refreshServices = async () => {
      if (!svcList) return;
      svcList.replaceChildren();
      try {
        const list = await TauriBridge.invoke('list_sysv_services', {});
        if (!Array.isArray(list) || list.length === 0) {
          svcList.appendChild(el('span', 'dev-service-state', 'Kayıtlı SysVinit servisi bulunamadı.'));
          return;
        }
        list.forEach((s) => {
          const row = el('div', 'dev-service-row');
          const left = el('div');
          left.append(el('strong', null, s.name), el('div', 'dev-service-state', s.running ? 'çalışıyor' : 'durmuş'));
          const copyBtn = el('button', 'btn-pkg btn-pkg-open', 'Komut');
          copyBtn.type = 'button';
          copyBtn.title = `sudo service ${s.name} ${s.running ? 'restart' : 'start'} kopyala`;
          copyBtn.addEventListener('click', () => {
            const cmd = `sudo service ${s.name} ${s.running ? 'restart' : 'start'}`;
            navigator.clipboard?.writeText(cmd).catch(() => {});
            if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
              ReportManager.showToast(`Kopyalandı: ${cmd}`);
            }
          });
          row.append(left, copyBtn);
          svcList.appendChild(row);
        });
      } catch (_) {
        svcList.appendChild(el('span', 'dev-service-state', 'Servis bilgisi Tauri oturumunda okunur.'));
      }
    };

    let devLoaded = false;
    const ensureDevLoaded = () => {
      if (devLoaded) return;
      devLoaded = true;
      Promise.all([refreshDevInfo(), refreshServices()]).catch(() => {});
    };
    const devNavBtn = document.querySelector('#win-settings .settings-nav-item[data-pane="pane-set-dev"]');
    if (devNavBtn) {
      devNavBtn.addEventListener('click', ensureDevLoaded);
    }

    if (gForm) {
      gForm.addEventListener('submit', async (e) => {
        e.preventDefault();
        const name = (gName?.value || '').trim();
        const email = (gEmail?.value || '').trim();
        try {
          await TauriBridge.invoke('configure_git_identity', { name, email });
          if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
            ReportManager.showToast('Git küresel kimliği kaydedildi.', 'success');
          }
        } catch (err) {
          if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
            ReportManager.showToast(`Git kaydedilemedi: ${err.message || err}`, 'error');
          }
        }
      });
    }

    if (btnGenSsh) {
      btnGenSsh.addEventListener('click', async () => {
        const comment = (gEmail?.value || '').trim() || 'ankora-dev';
        try {
          const pub = await TauriBridge.invoke('generate_ssh_ed25519_key', { comment });
          if (sshBox && pub) sshBox.textContent = pub;
          if (btnCopySsh && pub) btnCopySsh.hidden = false;
          if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
            ReportManager.showToast('Ed25519 SSH açık anahtarı hazır.', 'success');
          }
        } catch (err) {
          if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
            ReportManager.showToast(`SSH anahtarı üretilemedi: ${err.message || err}`, 'error');
          }
        }
      });
    }

    if (btnCopySsh && sshBox) {
      btnCopySsh.addEventListener('click', () => {
        const keyTxt = sshBox.textContent.trim();
        if (!keyTxt.startsWith('ssh-')) return;
        navigator.clipboard?.writeText(keyTxt).catch(() => {});
        if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
          ReportManager.showToast('SSH açık anahtarı panoya kopyalandı.', 'success');
        }
      });
    }

    if (btnSvcRefresh) {
      btnSvcRefresh.addEventListener('click', () => {
        refreshServices();
        refreshDevInfo();
      });
    }
  }

  async function bindHardwareAndPowerControls() {
    const hwSummary = document.getElementById('hw-summary-status');
    const hwDetail = document.getElementById('hw-detail-list');
    const btnHwScan = document.getElementById('btn-hw-scan');

    const renderHwSummary = async () => {
      if (!hwDetail) return;
      hwDetail.replaceChildren();
      let cpu = 'Bilinmiyor';
      let ram = 'Bilinmiyor';
      let net = 'Kontrol ediliyor';
      try {
        const tel = await TauriBridge.invoke('get_system_telemetry');
        if (tel) {
          if (tel.cpu_model) cpu = tel.cpu_model;
          if (tel.ram_total_mb) ram = `${Math.round(tel.ram_total_mb / 1024)} GB RAM`;
        }
      } catch (_) {}
      try {
        const ni = await TauriBridge.invoke('get_network_info');
        if (ni && ni.connected) net = ni.ssid ? `Bağlı (${ni.ssid})` : 'Kablolu / Bağlı';
        else net = 'Bağlı değil';
      } catch (_) {}

      const rows = [
        { label: 'İşlemci & Bellek', val: `${cpu} · ${ram}` },
        { label: 'Ağ Arabirimi', val: net },
        { label: 'Grafik & Dokunmatik', val: 'Açık kaynak Mesa / X11 sürücüleri' }
      ];
      rows.forEach((r) => {
        const row = el('div', 'setting-row-item');
        const desc = el('div', 'row-desc');
        desc.append(el('strong', null, r.label), el('span', null, r.val));
        row.appendChild(desc);
        hwDetail.appendChild(row);
      });
      if (hwSummary) hwSummary.textContent = 'Temel donanım algılandı';
    };

    let hwLoaded = false;
    const ensureHwLoaded = () => {
      if (hwLoaded) return;
      hwLoaded = true;
      renderHwSummary().catch(() => {});
    };
    const hwNavBtn = document.querySelector('#win-settings .settings-nav-item[data-pane="pane-set-hardware"]');
    if (hwNavBtn) {
      hwNavBtn.addEventListener('click', ensureHwLoaded);
    }

    if (btnHwScan) {
      btnHwScan.addEventListener('click', async () => {
        btnHwScan.disabled = true;
        btnHwScan.textContent = 'Taranıyor...';
        try {
          const res = await TauriBridge.invoke('check_hardware_drivers', {});
          if (hwSummary) hwSummary.textContent = (res && res.summary) ? res.summary : 'Donanım taraması tamamlandı.';
        } catch (_) {
          await renderHwSummary();
          if (hwSummary) hwSummary.textContent = 'Donanım özeti yenilendi. Eksik sürücü için uçbirimde ankora-doctor çalıştırabilirsin.';
        } finally {
          btnHwScan.disabled = false;
          btnHwScan.textContent = 'Donanım & Sürücü Tara';
        }
      });
    }

    const brightSlider = document.getElementById('ctrl-hw-brightness');
    const brightLabel = document.getElementById('ctrl-hw-brightness-val');
    if (brightSlider) {
      const savedB = Number((typeof SafeStorage !== 'undefined' ? SafeStorage.getItem('ankora_hw_brightness') : null) || 85);
      brightSlider.value = String(savedB);
      if (brightLabel) brightLabel.textContent = `%${savedB}`;
      brightSlider.addEventListener('input', () => {
        const val = Number(brightSlider.value);
        if (brightLabel) brightLabel.textContent = `%${val}`;
        if (typeof SafeStorage !== 'undefined') SafeStorage.setItem('ankora_hw_brightness', String(val));
        TauriBridge.invoke('set_brightness', { value: val }).catch(() => {});
      });
    }

    const chkCharge = document.getElementById('ctrl-charge-limit');
    if (chkCharge) {
      chkCharge.checked = typeof SafeStorage !== 'undefined' && SafeStorage.getItem('ankora_charge_limit_80') === '1';
      chkCharge.addEventListener('change', async () => {
        const enabled = chkCharge.checked;
        if (typeof SafeStorage !== 'undefined') SafeStorage.setItem('ankora_charge_limit_80', enabled ? '1' : '0');
        try {
          await TauriBridge.invoke('set_charge_limit', { enabled });
        } catch (_) {}
        if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
          ReportManager.showToast(enabled ? 'Pil koruma (%80 şarj sınırı) tercihi kaydedildi.' : 'Pil koruma sınırı kapatıldı.');
        }
      });
    }

    const chkNight = document.getElementById('ctrl-night-light');
    const applyNight = (on) => document.documentElement.classList.toggle('ankora-night-light', Boolean(on));
    if (chkNight) {
      const isOn = typeof SafeStorage !== 'undefined' && SafeStorage.getItem('ankora_night_light') === '1';
      chkNight.checked = isOn;
      applyNight(isOn);
      chkNight.addEventListener('change', () => {
        const on = chkNight.checked;
        if (typeof SafeStorage !== 'undefined') SafeStorage.setItem('ankora_night_light', on ? '1' : '0');
        applyNight(on);
        TauriBridge.invoke('set_night_light', { enabled: on }).catch(() => {});
      });
    }
  }

  function hookWindowManagerRouting() {
    if (typeof WindowManager === 'undefined' || typeof WindowManager.open !== 'function' || WindowManager._ankoraEnhanced) return;
    WindowManager._ankoraEnhanced = true;
    const origOpen = WindowManager.open.bind(WindowManager);
    WindowManager.open = function (winInput, opts) {
      const targetId = typeof winInput === 'string' ? winInput : (winInput && winInput.id);
      if (targetId === 'win-webapp-store' && typeof StoreManager !== 'undefined' && typeof StoreManager.openUnifiedSection === 'function') {
        origOpen('win-store', opts);
        StoreManager.openUnifiedSection('webapps');
        return;
      }
      if (targetId === 'win-gaming-hub' && typeof StoreManager !== 'undefined' && typeof StoreManager.openUnifiedSection === 'function') {
        origOpen('win-store', opts);
        StoreManager.openUnifiedSection('gaming');
        return;
      }
      origOpen(winInput, opts);
      if (targetId === 'win-guide' && typeof GuideManager !== 'undefined') {
        GuideManager.init();
      }
    };
  }

  window.SettingsHwEnhancer = {
    init() {
      injectGuideWindow();
      injectHardwareAndPowerSettings();
      bindHardwareAndPowerControls();
      bindDeveloperControls();
      hookWindowManagerRouting();
    }
  };
})();
