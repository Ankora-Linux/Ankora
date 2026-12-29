// Ayaz DE Modulu: ram-optimizer.js
// Toplam 600 MB alti RAM butcesi icin moduler DOM, onbellek ve bellek geri kazanim yoneticisi.
// Sifir innerHTML, sifir sizdiran setInterval.
(() => {
  'use strict';

  const RamOptimizer = {
    BUDGET_TARGET_MB: 580,
    ELEVATED_THRESHOLD_MB: 460,
    LOW_SPEC_THRESHOLD_MB: 4096,
    ICON_CACHE_MAX: 80,
    TERMINAL_MAX_LINES: 40,
    AI_MAX_MESSAGES: 12,
    IPC_COOLDOWN_MS: 15000,
    CLOSE_DEBOUNCE_MS: 2500,

    _inited: false,
    _reclaimTimer: null,
    _lastIpcTrimAt: 0,
    reclaimCount: 0,
    lastReclaimAt: 0,
    lastTelemetry: null,
    pressureState: 'normal',

    init() {
      if (this._inited) return;
      this._inited = true;

      if (document.body) {
        document.body.setAttribute('data-ram-pressure', this.pressureState);
      }

      document.addEventListener('visibilitychange', () => {
        if (document.hidden) {
          this.scheduleReclaim('hidden', 1200);
        }
      });

      if (typeof window.__TAURI_INTERNALS__ !== 'undefined' && !window.__TEST_LOG__) {
        this.scheduleReclaim('startup-settle', 8000);
      }
    },

    onTelemetry(tele) {
      if (!tele || typeof tele !== 'object') return;
      this.lastTelemetry = tele;

      const used = Number(tele.memory_used_mb || 0);
      const total = Number(tele.memory_total_mb || 0);
      const ratio = total > 0 ? used / total : 0;
      const isLowSpec = total <= 0 || total <= this.LOW_SPEC_THRESHOLD_MB;

      let nextState = 'normal';
      if ((isLowSpec && used >= this.BUDGET_TARGET_MB) || (total > 0 && ratio >= 0.78)) {
        nextState = 'high';
      } else if ((isLowSpec && used >= this.ELEVATED_THRESHOLD_MB) || (total > 0 && ratio >= 0.65)) {
        nextState = 'elevated';
      }
      this.pressureState = nextState;

      if (document.body) {
        document.body.setAttribute('data-ram-pressure', nextState);
      }

      const savedEco = typeof SafeStorage !== 'undefined'
        ? SafeStorage.getItem('ankora_eco_ram_mode')
        : null;
      if (savedEco !== 'false' && nextState === 'high') {
        if (typeof MemoryManager !== 'undefined' && typeof MemoryManager.setEcoMode === 'function' && !MemoryManager.isEcoMode) {
          MemoryManager.setEcoMode(true, false);
        }
        this.scheduleReclaim('pressure', 1500);
      }
    },

    onWindowClosed(winId) {
      if (winId === 'win-settings' && typeof ThemeManager !== 'undefined' && typeof ThemeManager.releaseWallpaperThumbs === 'function') {
        const winSettings = document.getElementById('win-settings');
        ThemeManager.releaseWallpaperThumbs(winSettings || undefined);
      } else if (winId === 'win-office' && typeof OfficeManager !== 'undefined' && typeof OfficeManager.clearFrame === 'function') {
        OfficeManager.clearFrame();
      } else if (winId === 'win-browser') {
        const frame = document.getElementById('browser-iframe') || document.getElementById('browser-frame');
        if (frame) frame.src = 'about:blank';
      }

      this.scheduleReclaim('window-close', this.CLOSE_DEBOUNCE_MS);
    },

    scheduleReclaim(reason, delayMs) {
      if (this._reclaimTimer) {
        clearTimeout(this._reclaimTimer);
        this._reclaimTimer = null;
      }
      const wait = Number.isFinite(delayMs) && delayMs >= 0 ? delayMs : this.CLOSE_DEBOUNCE_MS;
      this._reclaimTimer = setTimeout(() => {
        this._reclaimTimer = null;
        this.reclaim({ reason: reason || 'scheduled', dropCaches: false });
      }, wait);
    },

    _trimChildList(container, maxCount) {
      if (!container || !container.children) return 0;
      let removed = 0;
      while (container.children.length > maxCount) {
        container.removeChild(container.firstChild);
        removed++;
      }
      return removed;
    },

    async reclaim(opts = {}) {
      let trimmedNodes = 0;

      if (typeof Terminal !== 'undefined' && Terminal && Terminal.logs) {
        trimmedNodes += this._trimChildList(Terminal.logs, this.TERMINAL_MAX_LINES);
      }

      if (typeof AIAgent !== 'undefined' && AIAgent) {
        trimmedNodes += this._trimChildList(AIAgent.feed, this.AI_MAX_MESSAGES);
        trimmedNodes += this._trimChildList(AIAgent.miniFeed, this.AI_MAX_MESSAGES);
      }

      let trimmedIcons = 0;
      if (typeof IconResolver !== 'undefined' && IconResolver && typeof IconResolver.trimCache === 'function') {
        trimmedIcons = IconResolver.trimCache(this.ICON_CACHE_MAX);
      }

      const winSettings = document.getElementById('win-settings');
      if (
        (!winSettings || !winSettings.classList.contains('open')) &&
        typeof ThemeManager !== 'undefined' &&
        typeof ThemeManager.releaseWallpaperThumbs === 'function'
      ) {
        ThemeManager.releaseWallpaperThumbs();
      }

      const winOffice = document.getElementById('win-office');
      if (
        (!winOffice || !winOffice.classList.contains('open')) &&
        typeof OfficeManager !== 'undefined' &&
        typeof OfficeManager.clearFrame === 'function'
      ) {
        OfficeManager.clearFrame();
      }

      const winBrowser = document.getElementById('win-browser');
      if (!winBrowser || !winBrowser.classList.contains('open')) {
        const frame = document.getElementById('browser-iframe') || document.getElementById('browser-frame');
        if (frame && frame.src && frame.src !== 'about:blank') {
          frame.src = 'about:blank';
        }
      }

      if (
        typeof window.__TAURI_INTERNALS__ !== 'undefined' &&
        !window.__TEST_LOG__ &&
        typeof WindowManager !== 'undefined' &&
        typeof WindowManager.detachClosedWindowsOnIdle === 'function'
      ) {
        WindowManager.detachClosedWindowsOnIdle();
      }

      const now = Date.now();
      const shouldInvokeIpc =
        !opts.skipIpc &&
        typeof TauriBridge !== 'undefined' &&
        typeof TauriBridge.invoke === 'function' &&
        (Boolean(opts.force) || (now - this._lastIpcTrimAt >= this.IPC_COOLDOWN_MS));

      if (shouldInvokeIpc) {
        this._lastIpcTrimAt = now;
        try {
          await TauriBridge.invoke('optimize_system_memory', {
            dropCaches: Boolean(opts.dropCaches)
          });
        } catch (_) {}
      }

      this.reclaimCount += 1;
      this.lastReclaimAt = Date.now();

      return {
        reason: opts.reason || 'manual',
        trimmedNodes,
        trimmedIcons,
        reclaimCount: this.reclaimCount,
        pressureState: this.pressureState
      };
    },

    getStats() {
      const detachedCount = (typeof WindowManager !== 'undefined' && WindowManager && WindowManager.detached && typeof WindowManager.detached.size === 'number')
        ? WindowManager.detached.size
        : 0;
      const iconCacheSize = (typeof IconResolver !== 'undefined' && IconResolver && IconResolver._cache && typeof IconResolver._cache.size === 'number')
        ? IconResolver._cache.size
        : 0;
      const ecoMode = Boolean(
        (typeof MemoryManager !== 'undefined' && MemoryManager && MemoryManager.isEcoMode) ||
        (document.body && document.body.classList.contains('eco-ram-mode'))
      );
      const lowSpec = Boolean(document.body && document.body.classList.contains('low-spec'));

      return {
        budgetTargetMb: this.BUDGET_TARGET_MB,
        pressureState: this.pressureState,
        reclaimCount: this.reclaimCount,
        lastReclaimAt: this.lastReclaimAt,
        ecoMode,
        lowSpec,
        detachedCount,
        iconCacheSize
      };
    }
  };

  window.RamOptimizer = RamOptimizer;
})();
