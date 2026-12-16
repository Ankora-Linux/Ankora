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
    // 1. Güncelleyici sabit v5.0.2 -> v5.0.6 cilası
    const updVer = document.getElementById('updater-curr-ver');
    if (updVer && updVer.textContent.trim() === 'v5.0.2') {
      updVer.textContent = 'v5.0.6';
    }
    const updName = document.getElementById('updater-app-name');
    if (updName && updName.textContent.includes('5.0 Güncelleyici')) {
      updName.textContent = 'Ankora Linux 5.0.6 Güncelleyici';
    }

    // 2. Ayarlar > Donanım & Sürücü sekmesi
    const navList = document.querySelector('#win-settings .settings-nav-list');
    const aboutBtn = navList ? navList.querySelector('[data-pane="pane-set-about"]') : null;
    const contentWrap = document.querySelector('#win-settings .settings-content');
    const storagePane = document.getElementById('pane-set-storage');

    if (navList && !navList.querySelector('[data-pane="pane-set-hardware"]')) {
      const hwBtn = el('button', 'settings-nav-item');
      hwBtn.setAttribute('data-pane', 'pane-set-hardware');
      hwBtn.appendChild(el('span', null, 'Donanım & Sürücü'));
      hwBtn.addEventListener('click', () => {
        navList.querySelectorAll('.settings-nav-item').forEach((b) => b.classList.remove('active'));
        hwBtn.classList.add('active');
        document.querySelectorAll('#win-settings .settings-pane').forEach((p) => p.classList.remove('active'));
        const pane = document.getElementById('pane-set-hardware');
        if (pane) pane.classList.add('active');
      });
      if (aboutBtn) navList.insertBefore(hwBtn, aboutBtn);
      else navList.appendChild(hwBtn);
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

    await renderHwSummary();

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
    WindowManager.open = function (winInput) {
      const targetId = typeof winInput === 'string' ? winInput : (winInput && winInput.id);
      if (targetId === 'win-webapp-store' && typeof StoreManager !== 'undefined' && typeof StoreManager.openUnifiedSection === 'function') {
        origOpen('win-store');
        StoreManager.openUnifiedSection('webapps');
        return;
      }
      if (targetId === 'win-gaming-hub' && typeof StoreManager !== 'undefined' && typeof StoreManager.openUnifiedSection === 'function') {
        origOpen('win-store');
        StoreManager.openUnifiedSection('gaming');
        return;
      }
      origOpen(winInput);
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
      hookWindowManagerRouting();
    }
  };
})();
