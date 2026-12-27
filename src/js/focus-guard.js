// Ayaz DE Modülü: focus-guard.js
// X11 / WebKitGTK odak geçişi, katman bırakma ve masaüstü klavye kısayolları.
(() => {
  'use strict';

  const FocusGuard = {
    _lastX11FocusAt: 0,
    _lastInvokeAt: 0,
    _desktopMinimizedIds: [],
    _nativeDesktopHidden: false,
    _bound: false,

    init() {
      if (this._bound) return;
      this._bound = true;

      window.addEventListener('blur', () => {
        this._lastX11FocusAt = 0;
      });
      window.addEventListener('focus', () => {
        this._lastX11FocusAt = Date.now();
      });

      if (!document.body || !document.body.classList.contains('standalone-app')) {
        document.addEventListener('keydown', (e) => this._handleGlobalShortcut(e), true);
      }
    },

    hasBridge() {
      return typeof TauriBridge !== 'undefined' && TauriBridge && typeof TauriBridge.invoke === 'function';
    },

    ensureInputFocus(el, opts = {}) {
      const raise = Boolean(opts.raise);
      const now = Date.now();
      const staleX11 = (now - this._lastX11FocusAt) > 350;
      const needsBackendFocus = raise || !document.hasFocus() || staleX11;

      if (document.body) document.body.classList.remove('is-dragging');
      document.querySelectorAll('.window.is-dragging').forEach((w) => w.classList.remove('is-dragging'));

      if (this.hasBridge() && needsBackendFocus && (raise || (now - this._lastInvokeAt) > 120)) {
        this._lastInvokeAt = now;
        if (raise && typeof WindowManager !== 'undefined') {
          WindowManager._isLayerAbove = true;
        }
        TauriBridge.invoke('focus_ayaz_window', { raise })
          .then(() => {
            this._lastX11FocusAt = Date.now();
          })
          .catch(() => {
            if (raise) {
              TauriBridge.invoke('set_desktop_layer', { above: true }).catch(() => {});
            }
          });
      }

      const focusTarget = () => {
        try { window.focus(); } catch (_) {}
        if (!el || !el.isConnected || el.disabled) return;
        try {
          el.focus({ preventScroll: true });
        } catch (_) {
          try { el.focus(); } catch (_2) {}
        }
      };
      focusTarget();
      if (el) {
        [50, 140].forEach((ms) => {
          setTimeout(() => {
            if (el.isConnected && !el.disabled && el.offsetParent !== null && document.activeElement !== el) {
              focusTarget();
            }
          }, ms);
        });
      }
    },

    dropDesktopLayer() {
      if (typeof WindowManager !== 'undefined' && typeof WindowManager.ensureDesktopLayer === 'function') {
        WindowManager.ensureDesktopLayer(false, true);
      } else if (this.hasBridge()) {
        TauriBridge.invoke('set_desktop_layer', { above: false }).catch(() => {});
      }
    },

    shouldMinimizeNative(nw) {
      if (!nw || !nw.is_active) return false;
      const layerAbove = Boolean(typeof WindowManager !== 'undefined' && WindowManager._isLayerAbove);
      return !layerAbove && !document.hasFocus();
    },

    toggleShowDesktop() {
      if (typeof WindowManager === 'undefined') return;
      const openWins = Array.from(document.querySelectorAll('.window.open:not(.minimized)'));
      if (openWins.length > 0) {
        this._desktopMinimizedIds = openWins.map((w) => w.id).filter(Boolean);
        openWins.forEach((w) => WindowManager.minimize(w));
        this.dropDesktopLayer();
        if (this.hasBridge()) {
          TauriBridge.invoke('minimize_all_windows', {}).catch(() => {});
        }
        this._nativeDesktopHidden = true;
        return;
      }

      if (this._desktopMinimizedIds.length > 0) {
        const ids = this._desktopMinimizedIds.slice();
        this._desktopMinimizedIds = [];
        ids.forEach((id) => {
          const w = document.getElementById(id);
          if (w && w.classList.contains('open')) {
            w.classList.remove('minimized');
          }
        });
        const last = document.getElementById(ids[ids.length - 1]);
        if (last) WindowManager.bringToFront(last);
        WindowManager.syncTabs();
      }
      this._nativeDesktopHidden = false;
    },

    _isEditableTarget(target) {
      if (!target || typeof target.closest !== 'function') return false;
      return Boolean(target.closest('input, textarea, select, [contenteditable="true"]'));
    },

    _handleGlobalShortcut(e) {
      if (!e) return;
      const k = String(e.key || '').toLowerCase();
      const ctrl = Boolean(e.ctrlKey);
      const alt = Boolean(e.altKey);
      const meta = Boolean(e.metaKey);
      const shift = Boolean(e.shiftKey);

      // Görev Yöneticisi (Ctrl+Shift+Escape)
      if (ctrl && shift && !alt && !meta && k === 'escape') {
        e.preventDefault();
        if (typeof WindowManager !== 'undefined') WindowManager.open('win-taskmgr');
        return;
      }

      // Masaüstünü Göster (Super+D veya Ctrl+Alt+D)
      if (((meta && !ctrl && !alt) || (ctrl && alt && !meta)) && !shift && k === 'd') {
        e.preventDefault();
        this.toggleShowDesktop();
        return;
      }

      // Ekran Kilitle (Super+L)
      if (meta && !ctrl && !alt && !shift && k === 'l') {
        e.preventDefault();
        if (typeof LockManager !== 'undefined' && typeof LockManager.lock === 'function') {
          LockManager.lock();
        }
        return;
      }

      // Dosya Yöneticisi (Super+E) ve Ayarlar (Super+I)
      if (meta && !ctrl && !alt && !shift && k === 'e') {
        e.preventDefault();
        if (typeof WindowManager !== 'undefined') WindowManager.open('win-files');
        return;
      }
      if (meta && !ctrl && !alt && !shift && k === 'i') {
        e.preventDefault();
        if (typeof WindowManager !== 'undefined') WindowManager.open('win-settings');
        return;
      }

      // Pencere Döşeme (Super + Ok Tuşları)
      if (meta && !ctrl && !alt && !shift && !this._isEditableTarget(e.target)) {
        const snapMap = {
          arrowleft: 'left',
          arrowright: 'right',
          arrowup: 'max',
          arrowdown: 'restore'
        };
        const layout = snapMap[k];
        if (!layout || typeof WindowManager === 'undefined') return;
        e.preventDefault();

        const activeWin = typeof WindowManager.getActiveWindow === 'function'
          ? WindowManager.getActiveWindow()
          : document.querySelector('.window.open.active:not(.minimized)');
        if (activeWin) {
          if (layout === 'max') {
            if (!activeWin.classList.contains('maximized')) WindowManager.toggleMaximize(activeWin);
          } else if (layout === 'restore') {
            if (activeWin.classList.contains('maximized')) WindowManager.toggleMaximize(activeWin);
            else WindowManager.minimize(activeWin);
          } else if (typeof WindowManager.snapWindow === 'function') {
            WindowManager.snapWindow(activeWin, layout);
          }
          return;
        }
        const activeNative = Array.isArray(WindowManager.nativeWindows)
          ? WindowManager.nativeWindows.find((nw) => nw && nw.is_active)
          : null;
        if (activeNative && this.hasBridge()) {
          TauriBridge.invoke('snap_native_window', { id: activeNative.id, layout }).catch(() => {});
        }
      }
    }
  };

  window.FocusGuard = FocusGuard;
})();
