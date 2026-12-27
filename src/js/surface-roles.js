// Ayaz DE Modülü: surface-roles.js
// Ayrık Tauri WebviewWindow rolleri: secondary (ikincil monitör), overlay (geçici popover), shelf (raf).
// Yalnızca allowlist tabanlı URL parametrelerini kabul eder; sıfır innerHTML kullanır.
(() => {
  'use strict';

  const ALLOWED_ROLES = new Set(['secondary', 'overlay', 'shelf']);
  const ALLOWED_OVERLAYS = new Set([
    'launcher',
    'quick-settings',
    'calendar',
    'spotlight',
    'notifications'
  ]);
  const ALLOWED_EDGES = new Set(['left', 'right', 'top', 'bottom']);
  const OUTPUT_NAME_RE = /^[A-Za-z0-9][A-Za-z0-9._-]{0,31}$/;
  const APPEARANCE_KEYS = new Set([
    'ankora_theme_mode',
    'ankora_face',
    'ankora_accent_color',
    'ankora_wallpaper',
    'ankora_kiyi_orientation'
  ]);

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

  function hasNativeTauriBridge() {
    return Boolean(
      window.__TAURI__ ||
      window.__TAURI_INTERNALS__ ||
      (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.ayazIpc)
    );
  }

  const SurfaceRoles = {
    _storageBound: false,
    _clockTimer: null,
    _nativeTimer: null,

    parseFromLocation(search = window.location.search) {
      let params;
      try {
        params = new URLSearchParams(String(search || ''));
      } catch (_) {
        return null;
      }
      const rawRole = String(params.get('role') || '').trim().toLowerCase();
      if (!ALLOWED_ROLES.has(rawRole)) return null;

      const rawOverlay = String(params.get('overlay') || '').trim().toLowerCase();
      const overlay = ALLOWED_OVERLAYS.has(rawOverlay) ? rawOverlay : 'launcher';

      const rawEdge = String(params.get('edge') || '').trim().toLowerCase();
      const edge = ALLOWED_EDGES.has(rawEdge) ? rawEdge : 'bottom';

      const parsedThick = parseInt(params.get('thickness') || '', 10);
      const thickness = Number.isFinite(parsedThick)
        ? Math.max(36, Math.min(96, parsedThick))
        : 48;

      const rawOutput = String(params.get('output') || '').trim();
      const output = OUTPUT_NAME_RE.test(rawOutput) ? rawOutput : 'İkincil Ekran';

      return { role: rawRole, overlay, edge, thickness, output };
    },

    applyRoleAttributes(spec) {
      if (!spec || !spec.role) return;
      const root = document.documentElement;
      const body = document.body;
      if (root) {
        root.setAttribute('data-shell-role', spec.role);
        if (spec.role === 'overlay') root.setAttribute('data-overlay-kind', spec.overlay);
        if (spec.role === 'shelf') root.setAttribute('data-shelf-edge', spec.edge);
      }
      if (body) {
        body.setAttribute('data-shell-role', spec.role);
        body.classList.remove('shell-surface-secondary', 'shell-surface-overlay', 'shell-surface-shelf');
        body.classList.add(`shell-surface-${spec.role}`);
        if (spec.role === 'overlay') {
          body.setAttribute('data-overlay-kind', spec.overlay);
        } else if (spec.role === 'shelf') {
          body.setAttribute('data-shelf-edge', spec.edge);
        } else if (spec.role === 'secondary') {
          body.setAttribute('data-output', spec.output);
        }
      }
    },

    syncSharedAppearance() {
      const storage = typeof SafeStorage !== 'undefined' ? SafeStorage : null;
      if (!storage) return;

      const theme = storage.getItem('ankora_theme_mode');
      const face = storage.getItem('ankora_face');
      const accent = storage.getItem('ankora_accent_color');
      const wp = storage.getItem('ankora_wallpaper');
      const orient = storage.getItem('ankora_kiyi_orientation');

      if (face && ['default', 'legacy', '2', '3', '5', '8'].includes(face)) {
        document.documentElement.setAttribute('data-face', face);
        if (document.body) document.body.setAttribute('data-face', face);
      }

      if (orient === 'horizontal' || orient === 'vertical') {
        const isHoriz = orient === 'horizontal';
        document.documentElement.classList.toggle('kiyi-horizontal', isHoriz);
        if (document.body) document.body.classList.toggle('kiyi-horizontal', isHoriz);
      }

      if (theme && typeof ThemeManager !== 'undefined' && typeof ThemeManager.setTheme === 'function') {
        ThemeManager.setTheme(theme, false, false);
      } else if (theme && document.body) {
        Array.from(document.body.classList)
          .filter((c) => c.startsWith('theme-'))
          .forEach((c) => document.body.classList.remove(c));
        if (theme !== 'theme-dark') document.body.classList.add(theme);
        const isLight = ['theme-light', 'theme-bostan', 'theme-civata', 'theme-kiyi-light', 'theme-arctic'].includes(theme);
        document.body.classList.toggle('is-light-theme', isLight);
        document.documentElement.classList.toggle('is-light-theme', isLight);
      }

      if (accent && /^#[0-9a-f]{3,8}$/i.test(accent)) {
        document.documentElement.style.setProperty('--accent-active', accent);
        document.documentElement.style.setProperty('--border-active-window', accent);
      }

      if (wp && typeof wp === 'string') {
        const cleanWp = wp.replace(/["'\\()]/g, '').trim();
        const wpEl = document.getElementById('desktop-wallpaper');
        if (wpEl && cleanWp && !/^(javascript|vbscript|data:text\/html):/i.test(cleanWp)) {
          wpEl.style.backgroundImage = `url("${encodeURI(cleanWp)}")`;
        }
      }

      if (!this._storageBound) {
        this._storageBound = true;
        window.addEventListener('storage', (ev) => {
          if (ev && APPEARANCE_KEYS.has(ev.key)) {
            this.syncSharedAppearance();
          }
        });
      }
    },

    _detachUnusedWindows() {
      document.querySelectorAll('.window').forEach((w) => {
        w.classList.remove('open', 'active');
        w.remove();
      });
    },

    _safeInit(name, fn) {
      try {
        fn();
      } catch (err) {
        console.warn(`[SurfaceRoles:${name}]`, err);
      }
    },

    _redirectWindowOpensToStandalone(closeOverlayKind = null) {
      if (typeof WindowManager === 'undefined') return;
      const origOpen = WindowManager.open.bind(WindowManager);
      WindowManager.open = (winId, opts) => {
        const targetId = typeof winId === 'string' ? winId : (winId && winId.id ? winId.id : null);
        if (targetId && typeof TauriBridge !== 'undefined' && typeof TauriBridge.invoke === 'function') {
          TauriBridge.invoke('set_desktop_layer', { above: false }).catch(() => {});
          TauriBridge.invoke('launch_standalone_app', { app: targetId }).catch(() => {});
          if (closeOverlayKind) {
            TauriBridge.invoke('close_shell_overlay', { kind: closeOverlayKind }).catch(() => {});
          }
          return;
        }
        return origOpen(winId, opts);
      };
    },

    boot(spec) {
      const resolved = spec || this.parseFromLocation();
      if (!resolved) return false;
      window.__AYAZ_SURFACE_ROLE__ = resolved;
      this.applyRoleAttributes(resolved);
      this.syncSharedAppearance();

      if (resolved.role === 'secondary') {
        this._detachUnusedWindows();
        this._bootSecondary(resolved);
        return true;
      }
      if (resolved.role === 'overlay') {
        this._bootOverlay(resolved);
        return true;
      }
      if (resolved.role === 'shelf') {
        this._detachUnusedWindows();
        this._bootShelf(resolved);
        return true;
      }
      return false;
    },

    _bootSecondary(spec) {
      const existing = document.getElementById('ayaz-secondary-shelf');
      if (existing) existing.remove();

      const shelf = document.createElement('nav');
      shelf.id = 'ayaz-secondary-shelf';
      shelf.className = 'ayaz-secondary-shelf';
      shelf.setAttribute('aria-label', `${spec.output} görev çubuğu`);

      const left = document.createElement('div');
      left.className = 'secondary-shelf-left';

      const launcherBtn = document.createElement('button');
      launcherBtn.type = 'button';
      launcherBtn.className = 'secondary-shelf-btn';
      launcherBtn.title = 'Uygulamalar';
      launcherBtn.setAttribute('aria-label', 'Uygulamalar menüsünü aç');
      const logoImg = document.createElement('img');
      logoImg.className = 'secondary-logo-img';
      logoImg.src = 'logo.svg';
      logoImg.width = 18;
      logoImg.height = 18;
      logoImg.alt = '';
      logoImg.setAttribute('aria-hidden', 'true');
      launcherBtn.appendChild(logoImg);
      launcherBtn.addEventListener('click', () => {
        if (typeof TauriBridge !== 'undefined' && typeof TauriBridge.invoke === 'function') {
          TauriBridge.invoke('open_shell_overlay', {
            kind: 'launcher',
            shelfEdge: 'bottom',
            shelfThickness: 44
          }).catch(() => {});
        }
      });

      const badge = document.createElement('span');
      badge.className = 'secondary-output-badge';
      badge.textContent = spec.output;
      left.append(launcherBtn, badge);

      const strip = document.createElement('div');
      strip.id = 'secondary-window-strip';
      strip.className = 'secondary-shelf-center';
      strip.setAttribute('role', 'region');
      strip.setAttribute('aria-label', 'Açık pencereler');

      const right = document.createElement('div');
      right.className = 'secondary-shelf-right';

      const settingsBtn = document.createElement('button');
      settingsBtn.type = 'button';
      settingsBtn.className = 'secondary-shelf-btn';
      settingsBtn.title = 'Ekran ayarları';
      settingsBtn.setAttribute('aria-label', 'Ekran ayarlarını aç');
      settingsBtn.appendChild(makeSvg('0 0 24 24', [
        ['rect', { x: '2', y: '3', width: '20', height: '14', rx: '2' }],
        ['line', { x1: '8', y1: '21', x2: '16', y2: '21' }],
        ['line', { x1: '12', y1: '17', x2: '12', y2: '21' }]
      ]));
      settingsBtn.addEventListener('click', () => {
        if (typeof TauriBridge !== 'undefined' && typeof TauriBridge.invoke === 'function') {
          TauriBridge.invoke('launch_standalone_app', { app: 'win-settings' }).catch(() => {});
        }
      });

      const clockEl = document.createElement('span');
      clockEl.id = 'secondary-clock';
      clockEl.className = 'secondary-clock';
      right.append(settingsBtn, clockEl);

      shelf.append(left, strip, right);
      document.body.appendChild(shelf);

      const updateClock = () => {
        const d = new Date();
        const pad = (n) => String(n).padStart(2, '0');
        clockEl.textContent = `${pad(d.getHours())}:${pad(d.getMinutes())}`;
      };
      updateClock();
      if (this._clockTimer) clearInterval(this._clockTimer);
      this._clockTimer = setInterval(() => {
        if (!document.hidden) updateClock();
      }, 10000);

      const refreshNativeStrip = async () => {
        if (document.hidden || typeof TauriBridge === 'undefined' || typeof TauriBridge.invoke !== 'function') {
          return;
        }
        try {
          const list = await TauriBridge.invoke('get_native_windows');
          strip.replaceChildren();
          if (!Array.isArray(list) || list.length === 0) {
            const empty = document.createElement('span');
            empty.className = 'secondary-empty-hint';
            empty.textContent = 'Açık pencere yok';
            strip.appendChild(empty);
            return;
          }
          list.forEach((nw) => {
            if (!nw || !nw.id) return;
            const pill = document.createElement('button');
            pill.type = 'button';
            pill.className = `secondary-window-pill${nw.is_active ? ' active' : ''}`;
            const rawTitle = String(nw.title || nw.app_name || 'Uygulama');
            pill.textContent = rawTitle.split(/ [-–] /).pop().trim().slice(0, 28) || (nw.app_name || 'Uygulama');
            pill.title = rawTitle;
            pill.addEventListener('click', () => {
              TauriBridge.invoke('activate_native_window', { id: nw.id }).catch(() => {});
            });
            strip.appendChild(pill);
          });
        } catch (_) {
          strip.replaceChildren();
          const empty = document.createElement('span');
          empty.className = 'secondary-empty-hint';
          empty.textContent = 'Pencere listesi alınamadı';
          strip.appendChild(empty);
        }
      };

      refreshNativeStrip();
      if (this._nativeTimer) clearInterval(this._nativeTimer);
      this._nativeTimer = setInterval(refreshNativeStrip, 3000);

      if (typeof TauriBridge !== 'undefined' && typeof TauriBridge.listen === 'function') {
        try {
          TauriBridge.listen('display-topology-changed', () => {
            this.syncSharedAppearance();
            refreshNativeStrip();
          });
        } catch (_) {}
      }
    },

    _bootOverlay(spec) {
      const kind = spec.overlay;
      const mountedAt = Date.now();
      const closeSelf = () => {
        if (typeof TauriBridge !== 'undefined' && typeof TauriBridge.invoke === 'function') {
          TauriBridge.invoke('close_shell_overlay', { kind }).catch(() => {});
        }
      };

      this._redirectWindowOpensToStandalone(kind);

      if (kind === 'launcher') {
        this._safeInit('XdgDesktopEngine', () => typeof XdgDesktopEngine !== 'undefined' && XdgDesktopEngine.init());
        this._safeInit('StartMenuManager', () => typeof StartMenuManager !== 'undefined' && StartMenuManager.init());
        this._safeInit('DesktopControls', () => typeof initDesktopControls === 'function' && initDesktopControls());
        const flyout = document.getElementById('start-flyout');
        if (flyout) flyout.classList.add('open');
        const search = document.getElementById('start-search');
        if (search) {
          setTimeout(() => {
            try { search.focus({ preventScroll: true }); } catch (_) {
              try { search.focus(); } catch (_2) {}
            }
          }, 50);
        }
      } else if (kind === 'quick-settings') {
        this._safeInit('RadioManager', () => typeof RadioManager !== 'undefined' && RadioManager.init());
        this._safeInit('AudioDeviceManager', () => typeof AudioDeviceManager !== 'undefined' && AudioDeviceManager.init());
        this._safeInit('BluetoothManager', () => typeof BluetoothManager !== 'undefined' && BluetoothManager.init());
        this._safeInit('PowerManager', () => typeof PowerManager !== 'undefined' && PowerManager.init());
        this._safeInit('DisplayManager', () => typeof DisplayManager !== 'undefined' && DisplayManager.init());
        this._safeInit('DesktopControls', () => typeof initDesktopControls === 'function' && initDesktopControls());
        const pop = document.getElementById('quick-settings-popover');
        if (pop) pop.classList.add('open');
      } else if (kind === 'calendar') {
        this._safeInit('DesktopControls', () => typeof initDesktopControls === 'function' && initDesktopControls());
        if (typeof window.toggleCalendar === 'function') {
          window.toggleCalendar(true);
        }
        const cal = document.getElementById('calendar-flyout');
        if (cal) cal.classList.add('open');
      } else if (kind === 'spotlight') {
        this._safeInit('XdgDesktopEngine', () => typeof XdgDesktopEngine !== 'undefined' && XdgDesktopEngine.init());
        this._safeInit('SpotlightManager', () => typeof SpotlightManager !== 'undefined' && SpotlightManager.init());
        if (typeof SpotlightManager !== 'undefined' && typeof SpotlightManager.open === 'function') {
          SpotlightManager.open();
        }
      } else if (kind === 'notifications') {
        this._safeInit('NotificationManager', () => typeof NotificationManager !== 'undefined' && NotificationManager.init());
        this._safeInit('MprisManager', () => typeof MprisManager !== 'undefined' && MprisManager.init());
        const drawer = document.getElementById('notification-center-drawer');
        if (drawer) {
          drawer.hidden = false;
          drawer.classList.add('open');
        }
      }

      document.addEventListener('keydown', (e) => {
        if (e && e.key === 'Escape') {
          e.preventDefault();
          closeSelf();
        }
      }, true);

      if (hasNativeTauriBridge()) {
        window.addEventListener('blur', () => {
          if (Date.now() - mountedAt > 300) {
            closeSelf();
          }
        });
      }
    },

    _bootShelf(spec) {
      this._safeInit('WindowManager', () => typeof WindowManager !== 'undefined' && WindowManager.init());
      this._safeInit('FaceManager', () => {
        if (typeof FaceManager !== 'undefined' && typeof FaceManager.init === 'function') {
          FaceManager.init();
        }
      });
      if (window.KiyiShelf && typeof window.KiyiShelf.applyOrientation === 'function') {
        const face = (window.FaceManager && window.FaceManager.currentFace) || document.body.getAttribute('data-face');
        if (face === '5') {
          const orient = (spec.edge === 'left' || spec.edge === 'right') ? 'vertical' : 'horizontal';
          window.KiyiShelf.applyOrientation(orient, false);
        }
      }
      window.toggleStartMenu = () => {
        if (typeof TauriBridge !== 'undefined' && typeof TauriBridge.invoke === 'function') {
          TauriBridge.invoke('open_shell_overlay', {
            kind: 'launcher',
            shelfEdge: spec.edge,
            shelfThickness: spec.thickness
          }).catch(() => {});
        }
      };
      this._redirectWindowOpensToStandalone(null);
    }
  };

  window.SurfaceRoles = SurfaceRoles;

  // faces.js ve spark-shell.js DOMContentLoaded'den önce rolü görebilsin diye senkron işaretle.
  const initialRole = SurfaceRoles.parseFromLocation();
  if (initialRole) {
    SurfaceRoles.applyRoleAttributes(initialRole);
  }
})();
