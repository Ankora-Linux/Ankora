// Ayaz DE Modulu: modern-features.js
// Sistemi bozmayan, gercek AyazDE sprite ikonlu, sifir bosta RAM tuketimli araclar:
// 1) Guvenli Pano Gecmisi (Alt+Shift+V) - yalnizca oturum ici, parola/kilit ekraninda otomatik duraklar.
// 2) Hafif Odak Sayaci (25 dk + Rahatsiz Etme) - yalnizca aktifken zamanlayici calisir.
// 3) Ayarlar arama kutusunda Enter ile ilk sonuca atlama ve Escape ile temizleme.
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
    return target.matches('input[type="password"], [data-sensitive="true"]');
  }

  /* --------------------------------------------------------------------------
     1. GUVENLI PANO GECMISI (ClipboardHistory)
     -------------------------------------------------------------------------- */
  const ClipboardHistory = {
    MAX_ITEMS: 15,
    MAX_CHARS: 2000,
    _items: [],
    _popover: null,
    _listEl: null,
    _searchEl: null,
    _statusEl: null,

    init() {
      document.addEventListener('copy', (e) => this._onCopyOrCut(e));
      document.addEventListener('cut', (e) => this._onCopyOrCut(e));
      document.addEventListener('keydown', (e) => {
        if (e.altKey && e.shiftKey && e.key.toLowerCase() === 'v') {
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

    push(rawText) {
      const text = String(rawText || '').trim().slice(0, this.MAX_CHARS);
      if (!text) return;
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
    },

    _buildPopover() {
      if (this._popover) return this._popover;

      const pop = el('aside', 'ankora-clipboard-popover');
      pop.id = 'ankora-clipboard-popover';
      pop.setAttribute('role', 'dialog');
      pop.setAttribute('aria-label', 'Pano Geçmişi');

      const head = el('div', 'clip-head');
      const titleWrap = el('div', 'clip-title-wrap');
      titleWrap.append(createSpriteIcon('ico-file-text'), el('span', 'clip-title', 'Pano Geçmişi'));
      head.appendChild(titleWrap);

      const actions = el('div', 'clip-actions');
      const btnClear = el('button', 'clip-head-btn');
      btnClear.type = 'button';
      btnClear.append(createSpriteIcon('ico-trash'), el('span', '', 'Temizle'));
      btnClear.addEventListener('click', () => {
        this._items = [];
        this._renderList();
      });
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
      const foot = el('div', 'clip-foot', 'Kısayol: Alt+Shift+V · Yalnızca bu oturumda tutulur');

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
          el('div', 'clip-empty', q ? 'Eşleşen pano kaydı yok' : 'Henüz kopyalanmış metin yok')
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
     3. HIZLI AYARLAR ARAC CUBUGU & AYARLAR ARAMA KLAVYE DESTEGI
     -------------------------------------------------------------------------- */
  function enhanceQuickSettings() {
    const qs = document.getElementById('quick-settings-popover');
    if (!qs || qs.querySelector('.qs-modern-tools')) return;

    const bar = el('div', 'qs-modern-tools');

    const btnClip = el('button', 'qs-modern-tool-btn');
    btnClip.type = 'button';
    btnClip.title = 'Pano Geçmişi (Alt+Shift+V)';
    btnClip.append(createSpriteIcon('ico-file-text'), el('span', '', 'Pano'));
    btnClip.addEventListener('click', () => ClipboardHistory.toggle());

    const btnFocus = el('button', 'qs-modern-tool-btn');
    btnFocus.type = 'button';
    btnFocus.setAttribute('aria-pressed', 'false');
    btnFocus.title = '25 dakikalık odak sayacı ve Rahatsız Etme';
    btnFocus.append(createSpriteIcon('ico-clock'), el('span', '', 'Odak 25dk'));
    btnFocus.addEventListener('click', () => FocusTimer.toggle());
    FocusTimer._qsBtn = btnFocus;

    const btnOobe = el('button', 'qs-modern-tool-btn');
    btnOobe.type = 'button';
    btnOobe.title = 'Modern Kurulum ve İlk Açılış Sihirbazı';
    btnOobe.append(createSpriteIcon('ico-download'), el('span', '', 'Kurulum'));
    btnOobe.addEventListener('click', () => {
      if (window.AnkoraModernOobe && typeof window.AnkoraModernOobe.open === 'function') {
        window.AnkoraModernOobe.open(1);
      }
    });

    bar.append(btnClip, btnFocus, btnOobe);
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
    enhanceQuickSettings();
    enhanceSettingsSearch();
    const savedMotion = window.SafeStorage ? window.SafeStorage.getItem('ankora_reduced_motion') : null;
    if (savedMotion === 'true' && document.body) {
      document.body.classList.add('reduced-motion');
    }
  }

  window.AnkoraClipboardHistory = ClipboardHistory;
  window.AnkoraFocusTimer = FocusTimer;

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', bootstrap, { once: true });
  } else {
    bootstrap();
  }
})();
