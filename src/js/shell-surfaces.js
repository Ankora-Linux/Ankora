// Ayaz DE Modülü: shell-surfaces.js
// ChromiumOS / FydeOS ayrık pencere ve yüzey denetleyicisi (kopyasız, sıfırdan).
// Çekirdek PR #81 (`src-tauri/src/shell_surfaces.rs`) IPC sözleşmesiyle birebir uyumludur.
(() => {
  'use strict';

  const STANDALONE_APPS = new Set([
    'win-store',
    'win-webapp-store',
    'win-gaming-hub',
    'win-phone-connect',
    'win-installer',
    'win-updater',
    'win-welcome',
    'win-flasher',
    'win-settings',
    'win-files',
    'win-terminal',
    'win-ai',
    'win-browser',
    'win-calc',
    'win-notepad',
    'win-taskmgr',
    'win-office',
    'win-screenshot'
  ]);

  const OVERLAY_KINDS = new Set([
    'launcher',
    'quick-settings',
    'calendar',
    'spotlight',
    'notifications'
  ]);

  const SHELF_EDGES = new Set(['left', 'right', 'top', 'bottom']);

  const ShellSurfaces = {
    windowMode: 'legacy',
    secondaryEnabled: false,
    displayServer: 'preview',
    activeSurfaces: [],
    backendAvailable: false,
    _openOverlay: null,
    _inited: false,

    hasNativeTauriBridge() {
      return Boolean(
        window.__TAURI__ ||
        window.__TAURI_INTERNALS__ ||
        (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.ayazIpc)
      );
    },

    hasBridge() {
      return typeof TauriBridge !== 'undefined' && TauriBridge && typeof TauriBridge.invoke === 'function';
    },

    init() {
      if (this._inited) return;
      this._inited = true;

      const savedMode = (typeof SafeStorage !== 'undefined' && SafeStorage.getItem('ankora_shell_window_mode')) || 'legacy';
      this.windowMode = savedMode === 'separated' ? 'separated' : 'legacy';
      this.secondaryEnabled = (typeof SafeStorage !== 'undefined' && SafeStorage.getItem('ankora_secondary_surfaces') === '1');

      this._bindControls();
      this._bindEvents();
      this.renderStatusUI();
      this.probeBackend();
    },

    _bindControls() {
      const modeGroup = document.getElementById('group-shell-window-mode');
      if (modeGroup && !modeGroup.dataset.shellBound) {
        modeGroup.dataset.shellBound = '1';
        modeGroup.addEventListener('click', (e) => {
          const btn = e.target && e.target.closest ? e.target.closest('.option-pill-btn[data-shell-mode]') : null;
          if (!btn) return;
          const mode = btn.getAttribute('data-shell-mode');
          if (mode === 'legacy' || mode === 'separated') {
            this.setWindowMode(mode, true);
          }
        });
      }

      const secToggle = document.getElementById('ctrl-secondary-surfaces');
      if (secToggle && !secToggle.dataset.shellBound) {
        secToggle.dataset.shellBound = '1';
        secToggle.addEventListener('change', () => {
          this.setSecondarySurfaces(Boolean(secToggle.checked), true);
        });
      }
    },

    _bindEvents() {
      if (!this.hasBridge() || typeof TauriBridge.listen !== 'function') return;
      try {
        TauriBridge.listen('shell-window-mode-changed', (evt) => {
          const raw = evt && evt.payload ? String(evt.payload) : '';
          if (raw === 'separated' || raw === 'legacy') {
            this.windowMode = raw;
            this.renderStatusUI();
          }
        });
        TauriBridge.listen('display-topology-changed', () => {
          if (this.secondaryEnabled && this.backendAvailable) {
            this.probeBackend(false);
          }
        });
      } catch (_) {}
    },

    async probeBackend(applySaved = true) {
      if (!this.hasBridge()) {
        this.backendAvailable = false;
        this.displayServer = 'preview';
        this.renderStatusUI();
        return null;
      }
      try {
        const status = await TauriBridge.invoke('get_shell_architecture_status');
        if (status && typeof status === 'object' && status.window_mode && status.display_server) {
          this.backendAvailable = this.hasNativeTauriBridge();
          this.displayServer = String(status.display_server);
          this.activeSurfaces = Array.isArray(status.active_surfaces) ? status.active_surfaces : [];
          if (!applySaved) {
            this.windowMode = status.window_mode === 'separated' ? 'separated' : 'legacy';
            this.secondaryEnabled = Boolean(status.secondary_surfaces_enabled);
          } else if (this.backendAvailable) {
            if (this.windowMode === 'separated' && status.window_mode !== 'separated') {
              await this.setWindowMode('separated', false);
            }
            if (this.secondaryEnabled && !status.secondary_surfaces_enabled) {
              await this.setSecondarySurfaces(true, false);
            }
          }
          this.renderStatusUI();
          return status;
        }
      } catch (_) {
        this.backendAvailable = false;
        this.displayServer = 'unavailable';
      }
      this.renderStatusUI();
      return null;
    },

    isSeparated() {
      return this.windowMode === 'separated' && this.backendAvailable;
    },

    getShelfSpec() {
      const face = (window.FaceManager && window.FaceManager.currentFace)
        || (document.body && document.body.getAttribute('data-face'))
        || 'default';
      if (face === '5') {
        if (document.body && document.body.classList.contains('kiyi-horizontal')) {
          return { edge: 'bottom', thickness: 52 };
        }
        return { edge: 'left', thickness: 56 };
      }
      if (face === '8') {
        return { edge: 'top', thickness: 46 };
      }
      if (document.body && document.body.classList.contains('panel-top')) {
        return { edge: 'top', thickness: 48 };
      }
      return { edge: 'bottom', thickness: 48 };
    },

    async setWindowMode(mode, persist = true) {
      const clean = mode === 'separated' ? 'separated' : 'legacy';
      this.windowMode = clean;
      if (persist && typeof SafeStorage !== 'undefined') {
        SafeStorage.setItem('ankora_shell_window_mode', clean);
      }

      if (this.hasBridge()) {
        const spec = this.getShelfSpec();
        try {
          await TauriBridge.invoke('set_shell_window_mode', { mode: clean });
          if (this.hasNativeTauriBridge()) {
            this.backendAvailable = true;
          }
          if (clean === 'separated') {
            await TauriBridge.invoke('configure_shelf_surface', {
              edge: spec.edge,
              thickness: spec.thickness,
              enabled: true
            });
          } else {
            await TauriBridge.invoke('configure_shelf_surface', {
              edge: spec.edge,
              thickness: spec.thickness,
              enabled: false
            });
            await TauriBridge.invoke('close_shell_overlay', { kind: null });
            this._openOverlay = null;
          }
          const updated = await TauriBridge.invoke('get_shell_architecture_status').catch(() => null);
          if (updated && Array.isArray(updated.active_surfaces)) {
            this.activeSurfaces = updated.active_surfaces;
          }
          if (persist && typeof ReportManager !== 'undefined' && ReportManager.showToast) {
            const label = clean === 'separated' ? 'Ayrık yüzeyler modu kaydedildi.' : 'Klasik tek pencere modu etkin.';
            ReportManager.showToast(label);
          }
        } catch (err) {
          this.backendAvailable = false;
          if (persist && typeof ReportManager !== 'undefined' && ReportManager.showToast) {
            ReportManager.showToast(`Kabuk modu uygulanamadı: ${err && err.message ? err.message : err}`, 'error');
          }
        }
      }
      this.renderStatusUI();
    },

    async setSecondarySurfaces(enabled, persist = true) {
      this.secondaryEnabled = Boolean(enabled);
      if (persist && typeof SafeStorage !== 'undefined') {
        SafeStorage.setItem('ankora_secondary_surfaces', this.secondaryEnabled ? '1' : '0');
      }

      if (this.hasBridge()) {
        try {
          const surfaces = await TauriBridge.invoke('sync_secondary_surfaces', { enabled: this.secondaryEnabled });
          if (Array.isArray(surfaces)) {
            const kept = this.activeSurfaces.filter((s) => s && s.role !== 'secondary');
            this.activeSurfaces = kept.concat(surfaces);
          }
          if (persist && typeof ReportManager !== 'undefined' && ReportManager.showToast) {
            ReportManager.showToast(
              this.secondaryEnabled
                ? 'İkincil monitör kabuk yüzeyi açıldı.'
                : 'İkincil monitör kabuk yüzeyi kapatıldı.'
            );
          }
        } catch (err) {
          if (persist && typeof ReportManager !== 'undefined' && ReportManager.showToast) {
            ReportManager.showToast(`İkincil ekran yüzeyi güncellenemedi: ${err && err.message ? err.message : err}`, 'error');
          }
        }
      }
      this.renderStatusUI();
    },

    syncShelfSurface() {
      if (!this.isSeparated() || !this.hasBridge()) return;
      const spec = this.getShelfSpec();
      if (!SHELF_EDGES.has(spec.edge)) return;
      TauriBridge.invoke('configure_shelf_surface', {
        edge: spec.edge,
        thickness: spec.thickness,
        enabled: true
      }).catch(() => {});
    },

    shouldLaunchStandalone(winId) {
      return Boolean(this.isSeparated() && typeof winId === 'string' && STANDALONE_APPS.has(winId));
    },

    launchStandalone(winId) {
      if (!this.hasBridge() || !STANDALONE_APPS.has(winId)) return;
      TauriBridge.invoke('set_desktop_layer', { above: false }).catch(() => {});
      TauriBridge.invoke('launch_standalone_app', { app: winId })
        .then(() => {
          if (typeof WindowManager !== 'undefined' && typeof WindowManager.refreshNativeWindows === 'function') {
            setTimeout(() => WindowManager.refreshNativeWindows(true), 400);
            setTimeout(() => WindowManager.refreshNativeWindows(true), 1200);
          }
        })
        .catch((err) => {
          if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
            ReportManager.showToast(`Pencere açılamadı: ${err && err.message ? err.message : err}`, 'error');
          }
          if (typeof WindowManager !== 'undefined' && typeof WindowManager.open === 'function') {
            WindowManager.open(winId, { forceInternal: true });
          }
        });
    },

    async openOverlay(kind, dims = {}) {
      if (!OVERLAY_KINDS.has(kind) || !this.hasBridge()) return false;
      const spec = this.getShelfSpec();
      const payload = {
        kind,
        width: Number.isFinite(dims.width) ? dims.width : null,
        height: Number.isFinite(dims.height) ? dims.height : null,
        shelfEdge: spec.edge,
        shelfThickness: spec.thickness
      };
      try {
        await TauriBridge.invoke('open_shell_overlay', payload);
        this._openOverlay = kind;
        return true;
      } catch (_) {
        this._openOverlay = null;
        return false;
      }
    },

    async closeOverlay(kind = null) {
      if (!this.hasBridge()) return false;
      const cleanKind = kind && OVERLAY_KINDS.has(kind) ? kind : null;
      try {
        await TauriBridge.invoke('close_shell_overlay', { kind: cleanKind });
        if (!cleanKind || this._openOverlay === cleanKind) {
          this._openOverlay = null;
        }
        return true;
      } catch (_) {
        return false;
      }
    },

    toggleOverlay(kind, forceState) {
      if (!this.isSeparated() || !OVERLAY_KINDS.has(kind)) return false;
      const wantOpen = typeof forceState === 'boolean' ? forceState : (this._openOverlay !== kind);
      if (wantOpen) {
        this.openOverlay(kind);
      } else {
        this.closeOverlay(kind);
      }
      return true;
    },

    renderStatusUI() {
      document.querySelectorAll('#group-shell-window-mode .option-pill-btn[data-shell-mode]').forEach((btn) => {
        const mode = btn.getAttribute('data-shell-mode');
        const active = mode === this.windowMode;
        btn.classList.toggle('active', active);
        btn.setAttribute('aria-pressed', String(active));
      });

      const secToggle = document.getElementById('ctrl-secondary-surfaces');
      if (secToggle) {
        secToggle.checked = Boolean(this.secondaryEnabled);
      }

      const statusEl = document.getElementById('shell-arch-status-text');
      if (!statusEl) return;
      const modeLabel = this.windowMode === 'separated' ? 'Ayrık Yüzeyler' : 'Klasik (Tek Pencere)';
      if (!this.backendAvailable) {
        const reason = this.displayServer === 'unavailable' ? 'Arka uç henüz hazır değil' : 'Önizleme';
        statusEl.textContent = `Mod: ${modeLabel} (${reason})`;
        return;
      }
      const serverLabel = this.displayServer.toUpperCase();
      statusEl.textContent = `Mod: ${modeLabel} | Oturum: ${serverLabel} | Aktif yüzey: ${this.activeSurfaces.length}`;
    }
  };

  window.ShellSurfaces = ShellSurfaces;
})();
