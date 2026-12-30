// Ayaz DE Modulu: modern-features.js
// Sistemi bozmayan, gercek AyazDE sprite ikonlu, sifir bosta RAM tuketimli araclar:
// 1) Guvenli Pano Gecmisi (Alt+Shift+V) - yalnizca oturum ici, parola/kilit ekraninda ve sir/token kaliplarinda otomatik duraklar.
// 2) Hafif Odak Sayaci (25 dk + Rahatsiz Etme) - yalnizca aktifken zamanlayici calisir.
// 3) Evrensel Komut Paleti (Ctrl+Space / Alt+Space) - uygulama, ayar sekmesi, tema/yuz, sistem eylemi ve guvenli hesap makinesi.
// 4) Akilli Pencere Yerlestirme (Alt+Sol/Sag/Yukari/Asagi) - mevcut WindowManager'i bozmadan hizli hizalama.
// 5) Ayarlar arama kutusunda Enter ile ilk sonuca atlama ve Escape ile temizleme.
(() => {
  'use strict';

  const SVG_NS = 'http://www.w3.org/2000/svg';

  const ICON_FALLBACKS = {
    'ico-file-text': [
      { d: 'M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z' },
      { d: 'M14 2v6h6' },
      { d: 'M16 13H8M16 17H8' }
    ],
    'ico-clock': [
      { tag: 'circle', cx: '12', cy: '12', r: '9' },
      { d: 'M12 7v5l3 2' }
    ],
    'ico-download': [
      { d: 'M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4' },
      { tag: 'polyline', points: '7 10 12 15 17 10' },
      { tag: 'line', x1: '12', y1: '15', x2: '12', y2: '3' }
    ],
    'ico-trash': [
      { d: 'M3 6h18' },
      { d: 'M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2' }
    ],
    'ico-search': [
      { tag: 'circle', cx: '11', cy: '11', r: '7' },
      { d: 'M20 20l-4.2-4.2' }
    ],
    'ico-grid': [
      { tag: 'rect', x: '3', y: '3', width: '7', height: '7', rx: '1.5' },
      { tag: 'rect', x: '14', y: '3', width: '7', height: '7', rx: '1.5' },
      { tag: 'rect', x: '3', y: '14', width: '7', height: '7', rx: '1.5' },
      { tag: 'rect', x: '14', y: '14', width: '7', height: '7', rx: '1.5' }
    ],
    'ico-sliders': [
      { d: 'M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M1 14h6M9 8h6M17 16h6' }
    ],
    'ico-sun': [
      { tag: 'circle', cx: '12', cy: '12', r: '4' },
      { d: 'M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M4.93 19.07l1.41-1.41M17.66 6.34l1.41-1.41' }
    ],
    'ico-layout': [
      { tag: 'rect', x: '3', y: '4', width: '18', height: '16', rx: '2' },
      { d: 'M12 4v16' }
    ]
  };

  function createSpriteIcon(symbolId) {
    const svg = document.createElementNS(SVG_NS, 'svg');
    svg.setAttribute('viewBox', '0 0 24 24');
    svg.setAttribute('aria-hidden', 'true');
    svg.setAttribute('class', 'glyph ayaz-feat-ico');
    if (document.getElementById(symbolId)) {
      const use = document.createElementNS(SVG_NS, 'use');
      use.setAttribute('href', `#${symbolId}`);
      svg.appendChild(use);
      return svg;
    }
    const defs = ICON_FALLBACKS[symbolId] || [{ d: 'M12 12h.01' }];
    defs.forEach((def) => {
      const node = document.createElementNS(SVG_NS, def.tag || 'path');
      Object.keys(def).forEach((k) => {
        if (k !== 'tag') node.setAttribute(k, def[k]);
      });
      svg.appendChild(node);
    });
    return svg;
  }

  function el(tag, cls, text) {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    if (typeof text === 'string') node.textContent = text;
    return node;
  }

  function isLockScreenVisible() {
    const lock = document.getElementById('screen-lock');
    return Boolean(lock && lock.classList.contains('show'));
  }

  function isSensitiveField(target) {
    if (!target || typeof target.matches !== 'function') return false;
    return target.matches('input[type="password"], [data-sensitive="true"], [autocomplete="current-password"], [autocomplete="new-password"], [autocomplete="one-time-code"]');
  }

  function isEditableTarget(target) {
    if (!target || typeof target.matches !== 'function') return false;
    return target.matches('input, textarea, select, [contenteditable="true"]');
  }

  const SECRET_PATTERNS = [
    /\bgh[pousr]_[A-Za-z0-9_]{20,}\b/,
    /\bgithub_pat_[A-Za-z0-9_]{20,}\b/,
    /\bsk-[A-Za-z0-9_-]{20,}\b/,
    /\bAKIA[0-9A-Z]{16}\b/,
    /\bAIza[0-9A-Za-z_-]{30,}\b/,
    /\bBearer\s+[A-Za-z0-9._~+/=-]{16,}/i,
    /-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----/,
    /\beyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\b/
  ];

  function looksLikeSecret(text) {
    if (!text) return false;
    for (let i = 0; i < SECRET_PATTERNS.length; i += 1) {
      if (SECRET_PATTERNS[i].test(text)) return true;
    }
    return false;
  }

  /* --------------------------------------------------------------------------
     GUVENLI ARITMETIK HESAPLAYICI (eval / Function kullanmadan)
     -------------------------------------------------------------------------- */
  function safeCalculate(rawExpr) {
    const cleaned = String(rawExpr || '').replace(/,/g, '.').trim();
    if (!cleaned || cleaned.length > 64) return null;
    if (!/^[0-9+\-*/().\s]+$/.test(cleaned)) return null;
    if (!/[+\-*/]/.test(cleaned)) return null;

    const tokens = [];
    let i = 0;
    while (i < cleaned.length) {
      const ch = cleaned[i];
      if (ch === ' ') {
        i += 1;
        continue;
      }
      if ((ch >= '0' && ch <= '9') || ch === '.') {
        let numStr = '';
        let dots = 0;
        while (i < cleaned.length && ((cleaned[i] >= '0' && cleaned[i] <= '9') || cleaned[i] === '.')) {
          if (cleaned[i] === '.') dots += 1;
          if (dots > 1) return null;
          numStr += cleaned[i];
          i += 1;
        }
        const val = Number(numStr);
        if (!Number.isFinite(val)) return null;
        tokens.push({ type: 'num', val });
        continue;
      }
      if ('+-*/()'.includes(ch)) {
        tokens.push({ type: 'op', val: ch });
        i += 1;
        continue;
      }
      return null;
    }

    let pos = 0;
    function parseExpr() {
      let left = parseTerm();
      if (left === null) return null;
      while (pos < tokens.length && tokens[pos].type === 'op' && (tokens[pos].val === '+' || tokens[pos].val === '-')) {
        const op = tokens[pos].val;
        pos += 1;
        const right = parseTerm();
        if (right === null) return null;
        left = op === '+' ? left + right : left - right;
      }
      return left;
    }

    function parseTerm() {
      let left = parseFactor();
      if (left === null) return null;
      while (pos < tokens.length && tokens[pos].type === 'op' && (tokens[pos].val === '*' || tokens[pos].val === '/')) {
        const op = tokens[pos].val;
        pos += 1;
        const right = parseFactor();
        if (right === null) return null;
        if (op === '/' && right === 0) return null;
        left = op === '*' ? left * right : left / right;
      }
      return left;
    }

    function parseFactor() {
      if (pos >= tokens.length) return null;
      const tok = tokens[pos];
      if (tok.type === 'op' && (tok.val === '+' || tok.val === '-')) {
        pos += 1;
        const v = parseFactor();
        if (v === null) return null;
        return tok.val === '-' ? -v : v;
      }
      if (tok.type === 'op' && tok.val === '(') {
        pos += 1;
        const v = parseExpr();
        if (v === null || pos >= tokens.length || tokens[pos].val !== ')') return null;
        pos += 1;
        return v;
      }
      if (tok.type === 'num') {
        pos += 1;
        return tok.val;
      }
      return null;
    }

    const res = parseExpr();
    if (res === null || pos !== tokens.length || !Number.isFinite(res)) return null;
    return Math.round(res * 1e6) / 1e6;
  }

  /* --------------------------------------------------------------------------
     1. GUVENLI PANO GECMISI (ClipboardHistory)
     -------------------------------------------------------------------------- */
  const ClipboardHistory = {
    MAX_ITEMS: 15,
    MAX_CHARS: 2000,
    _items: [],
    _blockedCount: 0,
    _popover: null,
    _listEl: null,
    _searchEl: null,
    _statusEl: null,

    init() {
      document.addEventListener('copy', (e) => this._onCopyOrCut(e));
      document.addEventListener('cut', (e) => this._onCopyOrCut(e));
      window.addEventListener('beforeunload', () => this.clear());
      window.addEventListener('pagehide', () => this.clear());
      document.addEventListener('keydown', (e) => {
        if (e.altKey && e.shiftKey && String(e.key || '').toLowerCase() === 'v') {
          e.preventDefault();
          this.toggle();
        } else if (e.key === 'Escape' && this.isOpen()) {
          this.close();
        }
      });

      const lockEl = document.getElementById('screen-lock');
      if (lockEl && typeof MutationObserver !== 'undefined') {
        const obs = new MutationObserver(() => {
          if (lockEl.classList.contains('show')) {
            this.close();
          }
        });
        obs.observe(lockEl, { attributes: true, attributeFilter: ['class'] });
      }
    },

    _onCopyOrCut(e) {
      if (isLockScreenVisible() || isSensitiveField(document.activeElement) || isSensitiveField(e.target)) {
        return;
      }
      const sel = window.getSelection ? String(window.getSelection()).trim() : '';
      if (!sel) return;
      this.push(sel);
    },

    clear() {
      this._items = [];
      if (this.isOpen()) {
        this._renderList();
      }
    },

    push(rawText) {
      const text = String(rawText || '').trim().slice(0, this.MAX_CHARS);
      if (!text) return false;
      if (looksLikeSecret(text)) {
        this._blockedCount += 1;
        if (this._statusEl) {
          this._statusEl.textContent = 'Gizli anahtar algılandı, geçmişe eklenmedi';
        }
        return false;
      }
      this._items = this._items.filter((item) => item.text !== text);
      const now = new Date();
      const hh = String(now.getHours()).padStart(2, '0');
      const mm = String(now.getMinutes()).padStart(2, '0');
      this._items.unshift({ text, time: `${hh}:${mm}` });
      if (this._items.length > this.MAX_ITEMS) {
        this._items.length = this.MAX_ITEMS;
      }
      if (this.isOpen()) {
        this._renderList();
      }
      return true;
    },

    _buildPopover() {
      if (this._popover) return this._popover;

      const pop = el('aside', 'ankora-clipboard-popover');
      pop.id = 'ankora-clipboard-popover';
      pop.setAttribute('role', 'dialog');
      pop.setAttribute('aria-label', 'Pano geçmişi');

      const head = el('div', 'clip-head');
      const titleWrap = el('div', 'clip-title-wrap');
      titleWrap.append(createSpriteIcon('ico-file-text'), el('span', 'clip-title', 'Pano geçmişi'));
      head.appendChild(titleWrap);

      const actions = el('div', 'clip-actions');
      const btnClear = el('button', 'clip-head-btn');
      btnClear.type = 'button';
      btnClear.append(createSpriteIcon('ico-trash'), el('span', '', 'Temizle'));
      btnClear.addEventListener('click', () => this.clear());
      const btnClose = el('button', 'clip-head-btn', 'Kapat');
      btnClose.type = 'button';
      btnClose.addEventListener('click', () => this.close());
      actions.append(btnClear, btnClose);
      head.appendChild(actions);

      const searchWrap = el('div', 'clip-search-wrap');
      const search = el('input', 'clip-search');
      search.type = 'search';
      search.placeholder = 'Panoda ara';
      search.setAttribute('aria-label', 'Pano geçmişinde ara');
      search.addEventListener('input', () => this._renderList());
      searchWrap.appendChild(search);

      const list = el('div', 'clip-list');
      const foot = el('div', 'clip-foot', 'Alt+Shift+V · Sır filtreli · Oturum içi');

      pop.append(head, searchWrap, list, foot);
      document.body.appendChild(pop);

      this._popover = pop;
      this._listEl = list;
      this._searchEl = search;
      this._statusEl = foot;
      return pop;
    },

    _renderList() {
      if (!this._listEl) return;
      while (this._listEl.firstChild) {
        this._listEl.removeChild(this._listEl.firstChild);
      }

      const q = (this._searchEl ? this._searchEl.value : '').trim().toLowerCase();
      const filtered = q
        ? this._items.filter((i) => i.text.toLowerCase().includes(q))
        : this._items;

      if (filtered.length === 0) {
        this._listEl.appendChild(
          el('div', 'clip-empty', q ? 'Eşleşen kayıt yok' : 'Henüz kopyalanmış metin yok')
        );
        return;
      }

      filtered.forEach((item) => {
        const btn = el('button', 'clip-item');
        btn.type = 'button';
        btn.append(
          el('span', 'clip-text', item.text),
          el('span', 'clip-time', item.time)
        );
        btn.addEventListener('click', async () => {
          try {
            if (navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
              await navigator.clipboard.writeText(item.text);
            }
            if (this._statusEl) {
              this._statusEl.textContent = 'Panoya kopyalandı';
            }
          } catch (_) {
            if (this._statusEl) {
              this._statusEl.textContent = 'Pano erişimi engellendi';
            }
          }
          setTimeout(() => this.close(), 180);
        });
        this._listEl.appendChild(btn);
      });
    },

    open() {
      if (isLockScreenVisible()) return;
      this._buildPopover();
      this._renderList();
      this._popover.classList.add('is-open');
      if (this._searchEl) {
        this._searchEl.value = '';
        requestAnimationFrame(() => this._searchEl.focus());
      }
    },

    close() {
      if (this._popover) {
        this._popover.classList.remove('is-open');
      }
    },

    toggle() {
      if (this.isOpen()) this.close();
      else this.open();
    },

    isOpen() {
      return Boolean(this._popover && this._popover.classList.contains('is-open'));
    }
  };

  /* --------------------------------------------------------------------------
     2. HAFIF ODAK SAYACI (FocusTimer)
     -------------------------------------------------------------------------- */
  const FocusTimer = {
    DEFAULT_SECONDS: 25 * 60,
    _remaining: 25 * 60,
    _timerId: null,
    _pill: null,
    _timeEl: null,
    _toggleBtn: null,
    _qsBtn: null,

    _ensurePill() {
      if (this._pill) return this._pill;
      const pill = el('div', 'ankora-focus-pill');
      pill.id = 'ankora-focus-pill';
      pill.setAttribute('role', 'status');
      pill.setAttribute('aria-label', 'Odak sayacı');

      const label = el('span', '', 'Odak');
      const timeEl = el('span', 'focus-pill-time', '25:00');
      const btnToggle = el('button', 'focus-pill-btn', 'Duraklat');
      btnToggle.type = 'button';
      btnToggle.addEventListener('click', () => {
        if (this._timerId) this.pause();
        else this.start(this._remaining);
      });
      const btnStop = el('button', 'focus-pill-btn', 'Bitir');
      btnStop.type = 'button';
      btnStop.addEventListener('click', () => this.stop());

      pill.append(createSpriteIcon('ico-clock'), label, timeEl, btnToggle, btnStop);
      document.body.appendChild(pill);

      this._pill = pill;
      this._timeEl = timeEl;
      this._toggleBtn = btnToggle;
      return pill;
    },

    _renderTime() {
      if (!this._timeEl) return;
      const m = String(Math.floor(this._remaining / 60)).padStart(2, '0');
      const s = String(this._remaining % 60).padStart(2, '0');
      this._timeEl.textContent = `${m}:${s}`;
    },

    start(seconds) {
      this._ensurePill();
      if (typeof seconds === 'number' && seconds > 0) {
        this._remaining = seconds;
      } else if (this._remaining <= 0) {
        this._remaining = this.DEFAULT_SECONDS;
      }
      if (this._timerId) clearInterval(this._timerId);

      document.body.setAttribute('data-dnd', 'true');
      this._pill.classList.add('is-visible');
      this._toggleBtn.textContent = 'Duraklat';
      if (this._qsBtn) this._qsBtn.setAttribute('aria-pressed', 'true');
      this._renderTime();

      this._timerId = setInterval(() => {
        this._remaining -= 1;
        this._renderTime();
        if (this._remaining <= 0) {
          this.stop();
        }
      }, 1000);
    },

    pause() {
      if (this._timerId) {
        clearInterval(this._timerId);
        this._timerId = null;
      }
      if (this._toggleBtn) this._toggleBtn.textContent = 'Devam';
    },

    stop() {
      if (this._timerId) {
        clearInterval(this._timerId);
        this._timerId = null;
      }
      this._remaining = this.DEFAULT_SECONDS;
      document.body.removeAttribute('data-dnd');
      if (this._pill) this._pill.classList.remove('is-visible');
      if (this._qsBtn) this._qsBtn.setAttribute('aria-pressed', 'false');
    },

    toggle() {
      if (this._pill && this._pill.classList.contains('is-visible')) {
        this.stop();
      } else {
        this.start(this.DEFAULT_SECONDS);
      }
    }
  };

  /* --------------------------------------------------------------------------
     3. AKILLI PENCERE YERLESTIRME (WindowSnap)
     Alt + Sol / Sag / Yukari / Asagi ile aktif pencereyi hizalar.
     -------------------------------------------------------------------------- */
  const WindowSnap = {
    _previewEl: null,
    _previewTimer: null,

    init() {
      document.addEventListener('keydown', (e) => {
        if (!e || !e.altKey || e.ctrlKey || e.shiftKey || e.metaKey) return;
        if (isLockScreenVisible() || isEditableTarget(e.target)) return;
        const k = e.key;
        if (k === 'ArrowLeft') {
          if (this.snapActive('left')) e.preventDefault();
        } else if (k === 'ArrowRight') {
          if (this.snapActive('right')) e.preventDefault();
        } else if (k === 'ArrowUp') {
          if (this.snapActive('max')) e.preventDefault();
        } else if (k === 'ArrowDown') {
          if (this.snapActive('center')) e.preventDefault();
        }
      });
    },

    _getActiveWindow() {
      const wins = Array.from(document.querySelectorAll('.window.open:not(.minimized):not(.ws-hide)'));
      if (wins.length === 0) return null;
      wins.sort((a, b) => (parseInt(getComputedStyle(b).zIndex, 10) || 0) - (parseInt(getComputedStyle(a).zIndex, 10) || 0));
      return wins[0];
    },

    _getWorkArea() {
      const vw = window.innerWidth || 1280;
      const vh = window.innerHeight || 720;
      const topBar = document.querySelector('#top-bar, .top-bar');
      const dock = document.querySelector('#dock, #taskbar, .kiyi-shelf');
      const topH = topBar ? Math.min(topBar.getBoundingClientRect().height || 0, 56) : 0;
      const botH = dock ? Math.min(dock.getBoundingClientRect().height || 0, 72) : 0;
      const gap = 8;
      return {
        x: gap,
        y: topH + gap,
        w: Math.max(320, vw - gap * 2),
        h: Math.max(240, vh - topH - botH - gap * 2),
        gap
      };
    },

    _flashPreview(rect) {
      if (!this._previewEl) {
        const box = el('div', 'ankora-snap-preview');
        box.id = 'ankora-snap-preview';
        box.setAttribute('aria-hidden', 'true');
        document.body.appendChild(box);
        this._previewEl = box;
      }
      const box = this._previewEl;
      box.style.left = `${rect.x}px`;
      box.style.top = `${rect.y}px`;
      box.style.width = `${rect.w}px`;
      box.style.height = `${rect.h}px`;
      box.classList.add('is-visible');
      if (this._previewTimer) clearTimeout(this._previewTimer);
      this._previewTimer = setTimeout(() => {
        box.classList.remove('is-visible');
      }, 220);
    },

    snapActive(mode) {
      const win = this._getActiveWindow();
      if (!win) return false;
      return this.snapWindow(win, mode);
    },

    snapWindow(win, mode) {
      if (!win) return false;
      const area = this._getWorkArea();
      const halfW = Math.floor((area.w - area.gap) / 2);
      let rect;

      if (mode === 'left') {
        rect = { x: area.x, y: area.y, w: halfW, h: area.h };
      } else if (mode === 'right') {
        rect = { x: area.x + halfW + area.gap, y: area.y, w: halfW, h: area.h };
      } else if (mode === 'max') {
        rect = { x: area.x, y: area.y, w: area.w, h: area.h };
      } else {
        const cw = Math.min(920, Math.floor(area.w * 0.78));
        const ch = Math.min(620, Math.floor(area.h * 0.82));
        rect = {
          x: Math.floor(area.x + (area.w - cw) / 2),
          y: Math.floor(area.y + (area.h - ch) / 2),
          w: cw,
          h: ch
        };
      }

      win.classList.remove('maximized');
      win.dataset.snapState = mode;
      win.style.left = `${rect.x}px`;
      win.style.top = `${rect.y}px`;
      win.style.width = `${rect.w}px`;
      win.style.height = `${rect.h}px`;
      this._flashPreview(rect);
      return true;
    }
  };

  /* --------------------------------------------------------------------------
     4. EVRENSEL KOMUT PALETI (CommandPalette)
     Ctrl+Space veya Alt+Space ile acilir; yalnizca acildiginda DOM olusturur.
     -------------------------------------------------------------------------- */
  const CommandPalette = {
    _backdrop: null,
    _inputEl: null,
    _listEl: null,
    _items: [],
    _selected: 0,

    init() {
      document.addEventListener('keydown', (e) => {
        if (!e) return;
        const isTrigger = (e.ctrlKey && !e.altKey && !e.metaKey && e.code === 'Space')
          || (e.altKey && !e.ctrlKey && !e.metaKey && e.code === 'Space');
        if (isTrigger) {
          if (isLockScreenVisible()) return;
          e.preventDefault();
          this.toggle();
          return;
        }
        if (!this.isOpen()) return;
        if (e.key === 'Escape') {
          e.preventDefault();
          this.close();
        } else if (e.key === 'ArrowDown') {
          e.preventDefault();
          this._move(1);
        } else if (e.key === 'ArrowUp') {
          e.preventDefault();
          this._move(-1);
        } else if (e.key === 'Enter') {
          e.preventDefault();
          this._runSelected();
        }
      });
    },

    _collectActions(query) {
      const actions = [];

      const calcRes = safeCalculate(query);
      if (calcRes !== null) {
        actions.push({
          title: `= ${calcRes}`,
          meta: query.trim(),
          shortcut: 'Kopyala',
          group: 'Hesap',
          icon: 'ico-sliders',
          keywords: 'hesapla',
          run: async () => {
            try {
              if (navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
                await navigator.clipboard.writeText(String(calcRes));
              }
            } catch (_) {}
          }
        });
      }

      actions.push(
        {
          title: 'Açık / Koyu modu değiştir',
          shortcut: '',
          group: 'Hızlı eylemler',
          icon: 'ico-sun',
          keywords: 'tema karanlik aydinlik dark light',
          run: () => {
            if (window.ThemeManager && typeof window.ThemeManager.toggle === 'function') {
              window.ThemeManager.toggle();
            } else {
              document.body.classList.toggle('light-mode');
            }
          }
        },
        {
          title: 'Pano geçmişini aç',
          shortcut: 'Alt+Shift+V',
          group: 'Hızlı eylemler',
          icon: 'ico-file-text',
          keywords: 'kopya clipboard',
          run: () => ClipboardHistory.open()
        },
        {
          title: 'Odak sayacı (25 dk)',
          shortcut: '',
          group: 'Hızlı eylemler',
          icon: 'ico-clock',
          keywords: 'pomodoro rahatsiz etme dnd',
          run: () => FocusTimer.toggle()
        },
        {
          title: 'Pencereyi sola yasla',
          shortcut: 'Alt+←',
          group: 'Pencere',
          icon: 'ico-layout',
          keywords: 'snap sol yarim hizala',
          run: () => WindowSnap.snapActive('left')
        },
        {
          title: 'Pencereyi sağa yasla',
          shortcut: 'Alt+→',
          group: 'Pencere',
          icon: 'ico-layout',
          keywords: 'snap sag yarim hizala',
          run: () => WindowSnap.snapActive('right')
        },
        {
          title: 'Pencereyi tam ekran yap',
          shortcut: 'Alt+↑',
          group: 'Pencere',
          icon: 'ico-grid',
          keywords: 'snap buyut maximize',
          run: () => WindowSnap.snapActive('max')
        },
        {
          title: 'Kurulum sihirbazı',
          shortcut: '',
          group: 'Sistem',
          icon: 'ico-download',
          keywords: 'oobe ilk acilis',
          run: () => {
            if (window.AnkoraModernOobe && typeof window.AnkoraModernOobe.open === 'function') {
              window.AnkoraModernOobe.open(1);
            }
          }
        }
      );

      const faces = [
        { id: 'default', label: 'Arduvaz yüzü' },
        { id: '2', label: 'Bakır yüzü' },
        { id: '3', label: 'Bostan yüzü' },
        { id: '8', label: 'Cıvata yüzü' },
        { id: '5', label: 'Kıyı yüzü' }
      ];
      faces.forEach((f) => {
        actions.push({
          title: f.label,
          shortcut: '',
          group: 'Yüzler',
          icon: 'ico-sliders',
          keywords: 'tema gorunum face',
          run: () => {
            if (window.FaceManager && typeof window.FaceManager.apply === 'function') {
              window.FaceManager.apply(f.id);
            } else {
              document.body.setAttribute('data-face', f.id);
            }
          }
        });
      });

      document.querySelectorAll('#win-settings .settings-nav-item').forEach((nav) => {
        const label = (nav.textContent || '').trim();
        if (!label) return;
        actions.push({
          title: label,
          shortcut: '',
          group: 'Ayarlar',
          icon: 'ico-sliders',
          keywords: 'ayarlar settings',
          run: () => {
            const win = document.getElementById('win-settings');
            if (win && typeof WindowManager !== 'undefined' && typeof WindowManager.open === 'function') {
              WindowManager.open('win-settings');
            }
            nav.click();
          }
        });
      });

      document.querySelectorAll('.window.open:not(.ws-hide)').forEach((win) => {
        const span = win.querySelector('.window-meta span, .window-title');
        const label = span ? span.textContent.trim() : win.id;
        if (!label) return;
        actions.push({
          title: label,
          shortcut: '',
          group: 'Açık pencereler',
          icon: 'ico-grid',
          keywords: 'pencere window',
          run: () => {
            win.classList.remove('minimized');
            if (typeof WindowManager !== 'undefined' && typeof WindowManager.bringToFront === 'function') {
              WindowManager.bringToFront(win);
            }
          }
        });
      });

      const q = String(query || '').trim().toLowerCase();
      if (!q) return actions.slice(0, 6);
      return actions.filter((a) =>
        a.title.toLowerCase().includes(q)
        || a.group.toLowerCase().includes(q)
        || (a.keywords && a.keywords.includes(q))
      ).slice(0, 8);
    },

    _build() {
      if (this._backdrop) return this._backdrop;

      const backdrop = el('div', 'ankora-palette-backdrop');
      backdrop.id = 'ankora-command-palette';
      backdrop.setAttribute('role', 'dialog');
      backdrop.setAttribute('aria-modal', 'true');
      backdrop.setAttribute('aria-label', 'Komut paleti');
      backdrop.addEventListener('click', (e) => {
        if (e.target === backdrop) this.close();
      });

      const card = el('div', 'ankora-palette-card');

      const searchRow = el('div', 'palette-search-row');
      searchRow.appendChild(createSpriteIcon('ico-search'));
      const input = el('input', 'palette-input');
      input.type = 'search';
      input.placeholder = 'Komut, ayar veya hesaplama ara';
      input.setAttribute('aria-label', 'Komut ara');
      input.addEventListener('input', () => {
        this._selected = 0;
        this._render();
      });
      const kbd = el('kbd', 'palette-kbd', 'Esc');
      searchRow.append(input, kbd);

      const list = el('div', 'palette-list');
      list.setAttribute('role', 'listbox');

      const foot = el('div', 'palette-foot');
      const footLeft = el('div', 'palette-foot-hints');
      footLeft.append(
        el('kbd', 'palette-kbd', '↑↓'),
        el('span', '', 'Seç'),
        el('kbd', 'palette-kbd', 'Enter'),
        el('span', '', 'Çalıştır')
      );
      const footRight = el('div', 'palette-foot-hints');
      footRight.append(
        el('kbd', 'palette-kbd', 'Ctrl+Space'),
        el('span', '', 'Aç / Kapat')
      );
      foot.append(footLeft, footRight);

      card.append(searchRow, list, foot);
      backdrop.appendChild(card);
      document.body.appendChild(backdrop);

      this._backdrop = backdrop;
      this._inputEl = input;
      this._listEl = list;
      return backdrop;
    },

    _render() {
      if (!this._listEl) return;
      const q = this._inputEl ? this._inputEl.value : '';
      this._items = this._collectActions(q);
      if (this._selected >= this._items.length) this._selected = 0;

      while (this._listEl.firstChild) {
        this._listEl.removeChild(this._listEl.firstChild);
      }

      if (this._items.length === 0) {
        this._listEl.appendChild(el('div', 'palette-empty', 'Eşleşen komut bulunamadı'));
        return;
      }

      let lastGroup = '';
      this._items.forEach((item, idx) => {
        if (item.group !== lastGroup) {
          lastGroup = item.group;
          this._listEl.appendChild(el('div', 'palette-section-label', item.group));
        }

        const btn = el('button', `palette-item${idx === this._selected ? ' is-selected' : ''}`);
        btn.type = 'button';
        btn.setAttribute('role', 'option');
        btn.setAttribute('aria-selected', idx === this._selected ? 'true' : 'false');

        const main = el('div', 'palette-item-main');
        main.append(createSpriteIcon(item.icon || 'ico-sliders'), el('span', 'palette-item-title', item.title));
        if (item.meta) {
          main.appendChild(el('span', 'palette-item-meta', item.meta));
        }
        btn.appendChild(main);

        if (item.shortcut) {
          btn.appendChild(el('kbd', 'palette-kbd', item.shortcut));
        }

        btn.addEventListener('mouseenter', () => {
          this._selected = idx;
          this._updateSelection();
        });
        btn.addEventListener('click', () => {
          this._selected = idx;
          this._runSelected();
        });

        this._listEl.appendChild(btn);
      });
    },

    _updateSelection() {
      if (!this._listEl) return;
      const nodes = this._listEl.querySelectorAll('.palette-item');
      nodes.forEach((n, i) => {
        const active = i === this._selected;
        n.classList.toggle('is-selected', active);
        n.setAttribute('aria-selected', active ? 'true' : 'false');
      });
    },

    _move(delta) {
      if (this._items.length === 0) return;
      this._selected = (this._selected + delta + this._items.length) % this._items.length;
      this._updateSelection();
    },

    _runSelected() {
      const item = this._items[this._selected];
      this.close();
      if (item && typeof item.run === 'function') {
        item.run();
      }
    },

    open() {
      if (isLockScreenVisible()) return;
      this._build();
      this._selected = 0;
      if (this._inputEl) this._inputEl.value = '';
      this._render();
      this._backdrop.classList.add('is-open');
      if (this._inputEl) requestAnimationFrame(() => this._inputEl.focus());
    },

    close() {
      if (this._backdrop) {
        this._backdrop.classList.remove('is-open');
      }
    },

    toggle() {
      if (this.isOpen()) this.close();
      else this.open();
    },

    isOpen() {
      return Boolean(this._backdrop && this._backdrop.classList.contains('is-open'));
    }
  };

  /* --------------------------------------------------------------------------
     5. HIZLI AYARLAR ARAC CUBUGU & AYARLAR ARAMA KLAVYE DESTEGI
     -------------------------------------------------------------------------- */
  function enhanceQuickSettings() {
    const qs = document.getElementById('quick-settings-popover');
    if (!qs || qs.querySelector('.qs-modern-tools')) return;

    const bar = el('div', 'qs-modern-tools');

    const btnSearch = el('button', 'qs-modern-tool-btn');
    btnSearch.type = 'button';
    btnSearch.title = 'Komut paleti (Ctrl+Space)';
    btnSearch.append(createSpriteIcon('ico-search'), el('span', '', 'Ara'));
    btnSearch.addEventListener('click', () => CommandPalette.open());

    const btnClip = el('button', 'qs-modern-tool-btn');
    btnClip.type = 'button';
    btnClip.title = 'Pano geçmişi (Alt+Shift+V)';
    btnClip.append(createSpriteIcon('ico-file-text'), el('span', '', 'Pano'));
    btnClip.addEventListener('click', () => ClipboardHistory.toggle());

    const btnFocus = el('button', 'qs-modern-tool-btn');
    btnFocus.type = 'button';
    btnFocus.setAttribute('aria-pressed', 'false');
    btnFocus.title = '25 dakikalık odak sayacı';
    btnFocus.append(createSpriteIcon('ico-clock'), el('span', '', 'Odak'));
    btnFocus.addEventListener('click', () => FocusTimer.toggle());
    FocusTimer._qsBtn = btnFocus;

    const btnOobe = el('button', 'qs-modern-tool-btn');
    btnOobe.type = 'button';
    btnOobe.title = 'Kurulum sihirbazı';
    btnOobe.append(createSpriteIcon('ico-download'), el('span', '', 'Kurulum'));
    btnOobe.addEventListener('click', () => {
      if (window.AnkoraModernOobe && typeof window.AnkoraModernOobe.open === 'function') {
        window.AnkoraModernOobe.open(1);
      }
    });

    bar.append(btnSearch, btnClip, btnFocus, btnOobe);
    qs.appendChild(bar);
  }

  function enhanceSettingsSearch() {
    const filter = document.getElementById('settings-filter');
    if (!filter || filter.dataset.modernBound === 'true') return;
    filter.dataset.modernBound = 'true';
    filter.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') {
        const firstVisible = document.querySelector('#win-settings .settings-nav-item:not([style*="display: none"])');
        if (firstVisible) firstVisible.click();
      } else if (e.key === 'Escape' && filter.value) {
        filter.value = '';
        filter.dispatchEvent(new Event('input', { bubbles: true }));
      }
    });
  }

  function bootstrap() {
    ClipboardHistory.init();
    WindowSnap.init();
    CommandPalette.init();
    enhanceQuickSettings();
    enhanceSettingsSearch();
    const savedMotion = window.SafeStorage ? window.SafeStorage.getItem('ankora_reduced_motion') : null;
    if (savedMotion === 'true' && document.body) {
      document.body.classList.add('reduced-motion');
    }
  }

  window.AnkoraClipboardHistory = ClipboardHistory;
  window.AnkoraFocusTimer = FocusTimer;
  window.AnkoraWindowSnap = WindowSnap;
  window.AnkoraCommandPalette = CommandPalette;

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', bootstrap, { once: true });
  } else {
    bootstrap();
  }
})();
