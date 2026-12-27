// Ayaz DE Modülü: kiyi-shelf.js
// Yüz 5 · Kıyı: ChromeOS sol dikey raf (varsayılan) ve Windows/ChromeOS alt yatay mod.
(() => {
  'use strict';

  function makeSvg(viewBox, paths) {
    const NS = 'http://www.w3.org/2000/svg';
    const svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('viewBox', viewBox);
    svg.setAttribute('aria-hidden', 'true');
    paths.forEach(([tag, attrs]) => {
      const el = document.createElementNS(NS, tag);
      Object.entries(attrs).forEach(([k, v]) => el.setAttribute(k, v));
      svg.appendChild(el);
    });
    return svg;
  }

  const KiyiShelf = {
    orientation: 'vertical',
    _unreadCount: 0,

    loadSavedOrientation() {
      const saved = (typeof SafeStorage !== 'undefined' && SafeStorage.getItem('ankora_kiyi_orientation')) || 'vertical';
      return saved === 'horizontal' ? 'horizontal' : 'vertical';
    },

    applyOrientation(orient, persist = true) {
      const clean = orient === 'horizontal' ? 'horizontal' : 'vertical';
      this.orientation = clean;
      const isHoriz = clean === 'horizontal';
      document.documentElement.classList.toggle('kiyi-horizontal', isHoriz);
      document.body.classList.toggle('kiyi-horizontal', isHoriz);

      document.querySelectorAll('#group-kiyi-orientation .option-pill-btn').forEach((btn) => {
        btn.classList.toggle('active', btn.getAttribute('data-kiyi-orient') === clean);
      });

      if (persist && typeof SafeStorage !== 'undefined') {
        SafeStorage.setItem('ankora_kiyi_orientation', clean);
      }

      if (typeof XdgDesktopEngine !== 'undefined' && typeof XdgDesktopEngine.layoutDesktopIcons === 'function') {
        XdgDesktopEngine.layoutDesktopIcons();
        requestAnimationFrame(() => XdgDesktopEngine.layoutDesktopIcons());
      }
      if (typeof WindowManager !== 'undefined' && typeof WindowManager.clampAllWindows === 'function') {
        WindowManager.clampAllWindows();
        requestAnimationFrame(() => WindowManager.clampAllWindows());
      }
      this.syncOpenboxMargins();
      if (window.ShellSurfaces && typeof window.ShellSurfaces.syncShelfSurface === 'function') {
        window.ShellSurfaces.syncShelfSurface();
      }
    },

    syncOpenboxMargins() {
      if (typeof TauriBridge === 'undefined' || typeof TauriBridge.invoke !== 'function') return;
      const isHoriz = this.orientation === 'horizontal';
      const payload = isHoriz
        ? { top: 0, bottom: 52, left: 0, right: 0 }
        : { top: 0, bottom: 0, left: 56, right: 0 };
      TauriBridge.invoke('set_openbox_margins', payload).catch(() => {
        TauriBridge.invoke('set_openbox_margins', { top: 0, bottom: isHoriz ? 52 : 0 }).catch(() => {});
      });
    },

    render(topPanel, dock, meta) {
      if (meta) meta.textContent = '';
      if (topPanel) topPanel.style.display = 'none';
      if (!dock) return;

      const orient = this.loadSavedOrientation();
      this.orientation = orient;
      const isHoriz = orient === 'horizontal';
      document.documentElement.classList.toggle('kiyi-horizontal', isHoriz);
      document.body.classList.toggle('kiyi-horizontal', isHoriz);

      // 1. Başlatıcı (üst dairesel düğme)
      const launcherWrap = document.createElement('div');
      launcherWrap.className = 'kiyi-launcher-wrap';
      const startBtn = document.createElement('button');
      startBtn.type = 'button';
      startBtn.className = 'face-dock-app kiyi-start-btn ayaz-start-trigger';
      startBtn.title = 'Uygulamalar (Ctrl + Boşluk)';
      startBtn.setAttribute('aria-label', 'Ankora Başlat menüsünü aç');
      const logo = document.createElement('img');
      logo.src = 'logo.svg';
      logo.width = 20;
      logo.height = 20;
      logo.alt = '';
      logo.setAttribute('aria-hidden', 'true');
      startBtn.appendChild(logo);
      startBtn.addEventListener('click', (e) => {
        if (window.FaceManager && typeof window.FaceManager.toggleStartMenu === 'function') {
          window.FaceManager.toggleStartMenu(e);
        }
      });
      launcherWrap.appendChild(startBtn);
      dock.appendChild(launcherWrap);

      // 2. Sabit + açık uygulama ikonları alanı
      const appSlot = document.createElement('div');
      appSlot.id = 'kiyi-apps-slot';
      appSlot.className = 'kiyi-apps-scroll';

      const fm = window.FaceManager;
      const staticApps = [
        { id: 'brave', winId: 'win-browser', title: 'Brave Web Tarayıcısı', action: () => fm && fm.launchOrToggleBrave() },
        { id: 'files', winId: 'win-files', title: 'Dosyalar', action: () => fm && fm.openApp('win-files') },
        { id: 'store', winId: 'win-store', title: 'Yazılım Mağazası', action: () => fm && fm.openApp('win-store') },
        { id: 'terminal', winId: 'win-terminal', title: 'Uçbirim', action: () => fm && fm.openApp('win-terminal') },
        { id: 'settings', winId: 'win-settings', title: 'Sistem Ayarları', action: () => fm && fm.openApp('win-settings') },
        { id: 'ai', winId: 'win-ai', title: 'Ankora AI', action: () => (typeof window.toggleAiMiniChat === 'function' ? window.toggleAiMiniChat() : fm && fm.openApp('win-ai')) }
      ];

      staticApps.forEach((app) => {
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.className = 'face-dock-app';
        btn.setAttribute('data-app-id', app.id);
        if (app.winId) btn.setAttribute('data-win-id', app.winId);
        btn.title = app.title;
        btn.setAttribute('aria-label', app.title);
        const iconMap = {
          files: 'icons/linux/files.svg',
          brave: 'icons/linux/brave.svg',
          store: 'icons/linux/ankora-store.png',
          terminal: 'icons/linux/terminal.svg',
          settings: 'icons/linux/settings.svg',
          ai: 'logo.svg'
        };
        const img = document.createElement('img');
        img.className = 'dock-colloid-icon';
        img.src = iconMap[app.id];
        img.width = 32;
        img.height = 32;
        img.alt = '';
        img.draggable = false;
        btn.appendChild(img);
        btn.addEventListener('click', (e) => app.action(e));
        appSlot.appendChild(btn);
      });
      dock.appendChild(appSlot);

      // 3. Alt ChromeOS durum kapsül yığını
      const stack = document.createElement('div');
      stack.className = 'kiyi-status-stack';
      stack.setAttribute('role', 'region');
      stack.setAttribute('aria-label', 'Sistem Durumu');

      // 3a. Medya kapsülü
      const mediaBtn = document.createElement('button');
      mediaBtn.type = 'button';
      mediaBtn.id = 'kiyi-media-btn';
      mediaBtn.className = 'kiyi-media-pill';
      mediaBtn.title = 'Medya denetimi';
      mediaBtn.setAttribute('aria-label', 'Medya denetimini aç');
      mediaBtn.appendChild(makeSvg('0 0 24 24', [
        ['line', { x1: '4', y1: '7', x2: '13', y2: '7' }],
        ['line', { x1: '4', y1: '12', x2: '11', y2: '12' }],
        ['line', { x1: '4', y1: '17', x2: '11', y2: '17' }],
        ['path', { d: 'M15 17V6l5-1.5V15' }],
        ['circle', { cx: '13.5', cy: '17', r: '1.8' }],
        ['circle', { cx: '18.5', cy: '15', r: '1.8' }]
      ]));
      mediaBtn.addEventListener('click', (e) => {
        e.stopPropagation();
        if (window.MprisManager && window.MprisManager.currentStatus) {
          window.MprisManager.sendCommand('play-pause');
        } else if (window.NotificationManager && typeof window.NotificationManager.toggleDrawer === 'function') {
          window.NotificationManager.toggleDrawer();
        }
      });

      // 3b. Bildirim sayısı kapsülü
      const notifBtn = document.createElement('button');
      notifBtn.type = 'button';
      notifBtn.id = 'kiyi-notif-btn';
      notifBtn.className = 'kiyi-notif-pill';
      notifBtn.title = 'Bildirim Merkezi';
      notifBtn.setAttribute('aria-label', 'Bildirim merkezini aç');
      const notifCount = document.createElement('span');
      notifCount.id = 'kiyi-notif-count';
      notifCount.className = 'kiyi-notif-count is-zero';
      notifCount.textContent = String(this._unreadCount);
      notifBtn.appendChild(notifCount);
      notifBtn.addEventListener('click', (e) => {
        e.stopPropagation();
        if (window.NotificationManager && typeof window.NotificationManager.toggleDrawer === 'function') {
          window.NotificationManager.toggleDrawer();
        }
      });

      // 3c. Canlı takvim günü kapsülü
      const calBtn = document.createElement('button');
      calBtn.type = 'button';
      calBtn.id = 'kiyi-cal-btn';
      calBtn.className = 'kiyi-cal-pill';
      calBtn.title = 'Takvim';
      calBtn.setAttribute('aria-label', 'Takvimi aç');
      const calFrame = document.createElement('span');
      calFrame.className = 'kiyi-cal-frame';
      const calDay = document.createElement('span');
      calDay.id = 'kiyi-cal-day';
      calDay.className = 'kiyi-cal-day';
      calDay.textContent = String(new Date().getDate());
      calFrame.appendChild(calDay);
      calBtn.appendChild(calFrame);
      calBtn.addEventListener('click', (e) => {
        e.stopPropagation();
        const clk = document.getElementById('tray-clock');
        if (clk) clk.click();
      });

      // 3d. İki satırlı saat + Wi-Fi + Pil kapsülü
      const statusBtn = document.createElement('button');
      statusBtn.type = 'button';
      statusBtn.id = 'kiyi-status-btn';
      statusBtn.className = 'kiyi-status-capsule';
      statusBtn.title = 'Hızlı Ayarlar, Ağ ve Pil';
      statusBtn.setAttribute('aria-label', 'Hızlı ayarları aç');

      const clockWrap = document.createElement('span');
      clockWrap.className = 'kiyi-clock-stacked';
      const hh = document.createElement('span');
      hh.id = 'kiyi-clock-hh';
      hh.className = 'kiyi-clock-hh';
      const mm = document.createElement('span');
      mm.id = 'kiyi-clock-mm';
      mm.className = 'kiyi-clock-mm';
      clockWrap.append(hh, mm);

      const trayIcons = document.createElement('span');
      trayIcons.className = 'kiyi-tray-icons';
      const wifiSvg = makeSvg('0 0 24 24', [
        ['path', { d: 'M3.5 11.5a12.5 12.5 0 0 1 17 0' }],
        ['path', { d: 'M7 15a7.5 7.5 0 0 1 10 0' }],
        ['circle', { cx: '12', cy: '18.5', r: '1.1', fill: 'currentColor' }]
      ]);
      wifiSvg.classList.add('kiyi-tray-wifi');
      const battSvg = makeSvg('0 0 24 24', [
        ['rect', { x: '7', y: '4', width: '10', height: '17', rx: '2' }],
        ['line', { x1: '10', y1: '2.2', x2: '14', y2: '2.2' }],
        ['rect', { class: 'kiyi-tray-batt-fill', x: '9.2', y: '10', width: '5.6', height: '8.6', rx: '1' }]
      ]);
      battSvg.classList.add('kiyi-tray-batt');
      trayIcons.append(wifiSvg, battSvg);
      statusBtn.append(clockWrap, trayIcons);
      statusBtn.addEventListener('click', (e) => {
        e.stopPropagation();
        const island = document.getElementById('tray-status-island');
        if (island) island.click();
      });

      stack.append(mediaBtn, notifBtn, calBtn, statusBtn);
      dock.appendChild(stack);

      if (!dock.dataset.kiyiCtxBound) {
        dock.dataset.kiyiCtxBound = '1';
        dock.addEventListener('contextmenu', (e) => {
          if (e.target.closest('.face-dock-app')) return;
          if (!window.WindowManager || typeof window.WindowManager.showTabMenu !== 'function') return;
          if (document.body.getAttribute('data-face') !== '5') return;
          e.preventDefault();
          e.stopPropagation();
          const nextOrient = this.orientation === 'horizontal' ? 'vertical' : 'horizontal';
          const nextLabel = nextOrient === 'horizontal' ? 'Alt Yatay Rafa Geç (Windows)' : 'Sol Dikey Rafa Geç (ChromeOS)';
          window.WindowManager.showTabMenu(e, [
            { label: nextLabel, run: () => this.applyOrientation(nextOrient, true) },
            { label: 'Pencere Değiştir (Alt+Tab)', run: () => window.WindowSwitcher && window.WindowSwitcher.open() },
            { label: 'Masaüstünü Göster (Super+D)', run: () => window.FocusGuard && window.FocusGuard.toggleShowDesktop() },
            { label: 'Görev Yöneticisi', run: () => window.WindowManager.open('win-taskmgr') },
            { label: 'Ekran ve Monitör Ayarları', run: () => this.openSettingsPane('pane-set-display') },
            { label: 'Görünüm ve Tema Ayarları', run: () => this.openSettingsPane('pane-set-appearance') }
          ]);
        });
      }

      this.updateClock(new Date());
      this.updateNotifications(this._unreadCount);
      if (window.MprisManager && window.MprisManager.currentStatus) {
        this.updateMedia(window.MprisManager.currentStatus);
      }
      this.syncOpenboxMargins();
    },

    openSettingsPane(paneId) {
      if (!window.WindowManager) return;
      window.WindowManager.open('win-settings');
      setTimeout(() => {
        const nav = document.querySelector(`.settings-nav-item[data-pane="${paneId}"]`);
        if (nav) nav.click();
      }, 60);
    },

    updateClock(now) {
      const d = now instanceof Date ? now : new Date();
      const pad = (n) => String(n).padStart(2, '0');
      const hhEl = document.getElementById('kiyi-clock-hh');
      const mmEl = document.getElementById('kiyi-clock-mm');
      const dayEl = document.getElementById('kiyi-cal-day');
      const statusBtn = document.getElementById('kiyi-status-btn');
      if (hhEl) hhEl.textContent = pad(d.getHours());
      if (mmEl) mmEl.textContent = pad(d.getMinutes());
      if (dayEl) dayEl.textContent = String(d.getDate());
      if (statusBtn) {
        const months = ['Oca', 'Şub', 'Mar', 'Nis', 'May', 'Haz', 'Tem', 'Ağu', 'Eyl', 'Eki', 'Kas', 'Ara'];
        const days = ['Pazar', 'Pazartesi', 'Salı', 'Çarşamba', 'Perşembe', 'Cuma', 'Cumartesi'];
        statusBtn.title = `${d.getDate()} ${months[d.getMonth()]} ${days[d.getDay()]} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
      }
    },

    updateNotifications(count) {
      const n = Math.max(0, parseInt(count, 10) || 0);
      this._unreadCount = n;
      const badge = document.getElementById('kiyi-notif-count');
      if (!badge) return;
      badge.textContent = n > 99 ? '99+' : String(n);
      badge.classList.toggle('is-zero', n === 0);
    },

    updateMedia(status) {
      const btn = document.getElementById('kiyi-media-btn');
      if (!btn) return;
      const playing = Boolean(status && String(status.playback_status || '').toLowerCase() === 'playing');
      btn.classList.toggle('is-playing', playing);
      if (status && status.title) {
        btn.title = `${status.title}${status.artist ? ` (${status.artist})` : ''}`;
      } else {
        btn.title = 'Medya denetimi';
      }
    }
  };

  window.KiyiShelf = KiyiShelf;
})();
