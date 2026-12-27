// Ayaz DE Modülü: window-switcher.js
// İç AyazDE pencereleri ile harici X11 pencerelerini birleştiren Alt+Tab değiştirici.
(() => {
  'use strict';

  const WindowSwitcher = {
    overlay: null,
    items: [],
    selectedIndex: 0,
    isOpen: false,
    _bound: false,

    init() {
      if (this._bound) return;
      this._bound = true;
      if (document.body && document.body.classList.contains('standalone-app')) return;

      document.addEventListener('keydown', (e) => {
        if (!e) return;
        const isAltTab = e.altKey && !e.metaKey && String(e.key || '').toLowerCase() === 'tab';
        if (isAltTab) {
          e.preventDefault();
          e.stopPropagation();
          if (!this.isOpen) {
            this.open(e.shiftKey ? -1 : 1);
          } else {
            this.step(e.shiftKey ? -1 : 1);
          }
          return;
        }
        if (!this.isOpen) return;
        const k = String(e.key || '').toLowerCase();
        if (k === 'escape') {
          e.preventDefault();
          this.close();
        } else if (k === 'enter') {
          e.preventDefault();
          this.commit();
        } else if (k === 'arrowright') {
          e.preventDefault();
          this.step(1);
        } else if (k === 'arrowleft') {
          e.preventDefault();
          this.step(-1);
        }
      }, true);

      document.addEventListener('keyup', (e) => {
        if (this.isOpen && e.key === 'Alt') {
          this.commit();
        }
      }, true);
    },

    collectItems() {
      const list = [];
      document.querySelectorAll('.window.open:not(.ws-hide)').forEach((win) => {
        const span = win.querySelector('.window-meta span');
        const label = span ? span.textContent.split(/ [-–] /)[0].trim() : (win.id || 'Pencere');
        list.push({ kind: 'internal', id: win.id, title: label.slice(0, 28) });
      });

      const natives = (typeof WindowManager !== 'undefined' && Array.isArray(WindowManager.nativeWindows))
        ? WindowManager.nativeWindows
        : [];
      natives.forEach((nw) => {
        const raw = nw.title || nw.app_name || 'Uygulama';
        list.push({
          kind: 'native',
          id: nw.id,
          title: String(raw).split(/ [-–] /).pop().trim().slice(0, 28) || (nw.app_name || 'Uygulama'),
          appName: nw.app_name || 'X11'
        });
      });
      return list;
    },

    open(initialStep = 0) {
      this.items = this.collectItems();
      if (this.items.length === 0) return;
      this.isOpen = true;
      this.selectedIndex = initialStep === 0 ? 0 : (initialStep + this.items.length) % this.items.length;
      this.render();
    },

    step(delta) {
      if (!this.isOpen || this.items.length === 0) return;
      this.selectedIndex = (this.selectedIndex + delta + this.items.length) % this.items.length;
      this.render();
    },

    commit() {
      if (!this.isOpen) return;
      const target = this.items[this.selectedIndex];
      this.close();
      if (!target) return;
      if (target.kind === 'internal' && typeof WindowManager !== 'undefined') {
        const win = document.getElementById(target.id);
        if (win) {
          win.classList.remove('minimized');
          WindowManager.bringToFront(win);
          WindowManager.syncTabs();
        }
      } else if (target.kind === 'native') {
        if (window.FocusGuard && typeof window.FocusGuard.dropDesktopLayer === 'function') {
          window.FocusGuard.dropDesktopLayer();
        }
        if (typeof TauriBridge !== 'undefined' && typeof TauriBridge.invoke === 'function') {
          TauriBridge.invoke('activate_native_window', { id: target.id }).catch(() => {});
        }
      }
    },

    close() {
      this.isOpen = false;
      if (this.overlay) {
        this.overlay.remove();
        this.overlay = null;
      }
    },

    render() {
      if (!this.overlay) {
        const backdrop = document.createElement('div');
        backdrop.id = 'ayaz-window-switcher';
        backdrop.className = 'ayaz-switcher-backdrop';
        backdrop.setAttribute('role', 'dialog');
        backdrop.setAttribute('aria-modal', 'true');
        backdrop.setAttribute('aria-label', 'Pencere Değiştirici');
        backdrop.addEventListener('click', (e) => {
          if (e.target === backdrop) this.close();
        });
        document.body.appendChild(backdrop);
        this.overlay = backdrop;
      }

      this.overlay.replaceChildren();
      const card = document.createElement('div');
      card.className = 'ayaz-switcher-card';
      const title = document.createElement('p');
      title.className = 'ayaz-switcher-title';
      title.textContent = 'Açık Pencereler (Alt+Tab)';
      const list = document.createElement('div');
      list.className = 'ayaz-switcher-list';

      this.items.forEach((item, idx) => {
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.className = `ayaz-switcher-item${idx === this.selectedIndex ? ' active' : ''}`;
        const nameEl = document.createElement('span');
        nameEl.className = 'ayaz-switcher-name';
        nameEl.textContent = item.title;
        const kindEl = document.createElement('span');
        kindEl.className = 'ayaz-switcher-kind';
        kindEl.textContent = item.kind === 'native' ? (item.appName || 'X11') : 'Ayaz';
        btn.append(nameEl, kindEl);
        btn.addEventListener('click', () => {
          this.selectedIndex = idx;
          this.commit();
        });
        list.appendChild(btn);
      });

      card.append(title, list);
      this.overlay.appendChild(card);
    }
  };

  window.WindowSwitcher = WindowSwitcher;
})();
