// Ayaz DE Modulu: modern-boot-splash.js
// Plymouth -> LightDM -> AyazDE gecisinde kirpismasiz, sade yatay Ankora Linux on yukleme ekrani.
// Sifir innerHTML, CSP uyumlu; gecis bitince DOM'dan tamamen kaldirilir (0 RAM yuku).
(() => {
  'use strict';

  function el(tag, cls, text) {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    if (typeof text === 'string') node.textContent = text;
    return node;
  }

  const AnkoraBootSplash = {
    _el: null,
    _hideTimer: null,

    _build() {
      if (this._el) return this._el;

      const root = el('div', 'ankora-boot-splash');
      root.id = 'ankora-boot-splash';
      root.setAttribute('role', 'status');
      root.setAttribute('aria-live', 'polite');
      root.setAttribute('aria-label', 'Ankora Linux başlatılıyor');

      const lockup = el('div', 'boot-lockup');

      const img = document.createElement('img');
      img.className = 'boot-logo';
      img.src = 'logo.png';
      img.width = 52;
      img.height = 52;
      img.alt = '';
      img.setAttribute('aria-hidden', 'true');
      img.addEventListener('error', () => {
        if (img.dataset.fallbackTried !== '1') {
          img.dataset.fallbackTried = '1';
          img.src = 'logo.svg';
        }
      });

      const wordmark = el('div', 'boot-wordmark');
      wordmark.append(
        el('span', 'boot-wordmark-brand', 'Ankora'),
        el('span', 'boot-wordmark-os', 'Linux')
      );

      lockup.append(img, wordmark);
      root.appendChild(lockup);
      document.body.appendChild(root);

      this._el = root;
      return root;
    },

    show(autoHideMs) {
      if (!document.body) return;
      if (this._hideTimer) {
        clearTimeout(this._hideTimer);
        this._hideTimer = null;
      }
      const root = this._build();
      root.classList.remove('is-hidden');
      if (typeof autoHideMs === 'number' && autoHideMs > 0) {
        this._hideTimer = setTimeout(() => this.hide(), autoHideMs);
      }
    },

    hide() {
      if (!this._el) return;
      const node = this._el;
      node.classList.add('is-hidden');
      setTimeout(() => {
        if (node.parentNode) node.parentNode.removeChild(node);
        if (this._el === node) this._el = null;
      }, 280);
    },

    init() {
      const params = new URLSearchParams(window.location.search);
      if (params.get('boot') === '1') {
        this.show(0);
        return;
      }
      if (params.get('noboot') === '1') {
        return;
      }

      this.show(0);
      const finish = () => {
        this._hideTimer = setTimeout(() => this.hide(), 320);
      };
      if (document.readyState === 'complete') {
        finish();
      } else {
        window.addEventListener('load', finish, { once: true });
      }
    }
  };

  window.AnkoraBootSplash = AnkoraBootSplash;

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', () => AnkoraBootSplash.init(), { once: true });
  } else {
    AnkoraBootSplash.init();
  }
})();
