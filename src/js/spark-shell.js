/* Ankora Linux 5.2 Spark - Birlesik Arayuz Modulu
 *
 * Icerik:
 * 1. Ankora Komut Merkezi (Alt+Space): uygulama, dosya, ayar,
 *    guvenli hesap makinesi ve yerel Ollama / Antigravity AI entegrasyonu.
 * 2. Hizli Bakis (Quick Look): Dosyalar icinde Space ile anlik onizleme.
 * 3. Gelismis Dinamik Ada: #di-expanded-card icine gomulu gizlilik isigi,
 *    canli indirme ilerlemesi, Rahatsiz Etmeyin (DND), Bluetooth pil yuzdesi
 *    ve Drop Zone dosya rafi.
 * 4. Snap Layouts + Odak Modu: Alt+Shift+S secici, Super+Ok ve native X11 snap.
 * 5. Acik pencere dugmelerinde sag tikla gorev cubuguna sabitleme (AppPinManager).
 * 6. Ilk acilis "Eski Aliskanlik" secicisi (Windows / macOS / Sade Odak) + TR/EN.
 *
 * Bellek ilkesi: ek setInterval baslatmaz, kapanan onizleme DOM dugumlerini temizler.
 */
(function (window) {
  'use strict';

  const LAYOUT_KEY = 'ankora_spark_layout_done';
  const DND_KEY = 'ankora_spark_dnd';
  const DROP_KEY = 'ankora_spark_drop_zone';

  const t = (key, fallback) =>
    (window.AnkoraI18n && typeof window.AnkoraI18n.t === 'function')
      ? window.AnkoraI18n.t(key, fallback)
      : (fallback || key);

  const toast = (msg) => {
    if (window.ReportManager && typeof window.ReportManager.showToast === 'function') {
      window.ReportManager.showToast(msg);
    }
  };

  function safeInvoke(cmd, args) {
    if (window.TauriBridge && typeof window.TauriBridge.invoke === 'function') {
      return window.TauriBridge.invoke(cmd, args || {}).catch(() => null);
    }
    return Promise.resolve(null);
  }

  function isEditableTarget(el) {
    if (!el) return false;
    const tag = (el.tagName || '').toUpperCase();
    return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || el.isContentEditable;
  }

  function raiseOverlayLayer(focusEl) {
    if (window.WindowManager && typeof window.WindowManager.ensureDesktopLayer === 'function') {
      window.WindowManager.ensureDesktopLayer(true, true);
    }
    if (focusEl) {
      if (typeof window.focusDesktopInput === 'function') {
        window.focusDesktopInput(focusEl, { raise: true });
      } else if (typeof focusEl.focus === 'function') {
        try { focusEl.focus(); } catch (e) {}
      }
    }
  }

  function releaseOverlayLayer() {
    if (window.LockManager && window.LockManager.isLocked) return;
    if (window.WindowManager && typeof window.WindowManager.syncDesktopLayer === 'function') {
      window.WindowManager.syncDesktopLayer();
    }
  }

  // Guvenli aritmetik hesaplayici (eval / new Function kullanmaz).
  function evaluateMath(raw) {
    const expr = (raw || '').replace(/,/g, '.').trim();
    if (!expr || !/^[0-9+\-*/().%\s^]+$/.test(expr)) return null;
    if (!/[+\-*/%^]/.test(expr)) return null;
    const tokens = expr.match(/\d+(?:\.\d+)?|[+\-*/()%^]/g);
    if (!tokens || tokens.length < 3 || tokens.length > 64) return null;

    let pos = 0;
    const peek = () => tokens[pos];
    const eat = () => tokens[pos++];

    function parseExpr() {
      let left = parseTerm();
      while (peek() === '+' || peek() === '-') {
        const op = eat();
        const right = parseTerm();
        left = op === '+' ? left + right : left - right;
      }
      return left;
    }

    function parseTerm() {
      let left = parsePower();
      while (peek() === '*' || peek() === '/' || peek() === '%') {
        const op = eat();
        const right = parsePower();
        if ((op === '/' || op === '%') && right === 0) return NaN;
        if (op === '*') left *= right;
        else if (op === '/') left /= right;
        else left %= right;
      }
      return left;
    }

    function parsePower() {
      let base = parsePrimary();
      if (peek() === '^') {
        eat();
        const exp = parsePower();
        base = Math.pow(base, exp);
      }
      return base;
    }

    function parsePrimary() {
      const tok = peek();
      if (tok === '-') {
        eat();
        return -parsePrimary();
      }
      if (tok === '+') {
        eat();
        return parsePrimary();
      }
      if (tok === '(') {
        eat();
        const val = parseExpr();
        if (peek() !== ')') return NaN;
        eat();
        return val;
      }
      if (tok && /^\d/.test(tok)) {
        eat();
        return parseFloat(tok);
      }
      return NaN;
    }

    const val = parseExpr();
    if (pos !== tokens.length || !Number.isFinite(val)) return null;
    const rounded = Math.round(val * 1e8) / 1e8;
    return String(rounded);
  }

  function isSafePreviewUrl(raw) {
    if (typeof raw !== 'string') return false;
    const s = raw.trim();
    if (!s || /^javascript:|^vbscript:|^data:text\/html/i.test(s)) return false;
    return /^(asset:|blob:|https:\/\/asset\.localhost\/|http:\/\/127\.0\.0\.1:49152\/|https:\/\/)/i.test(s);
  }

  function resolveSafePreviewUrl(rawUrl, fallbackPath) {
    if (isSafePreviewUrl(rawUrl)) return rawUrl.trim();
    if (fallbackPath && window.__TAURI__?.core?.convertFileSrc) {
      try {
        const converted = window.__TAURI__.core.convertFileSrc(String(fallbackPath));
        if (isSafePreviewUrl(converted)) return converted.trim();
      } catch (e) {}
    }
    return '';
  }

  function getActiveWindowEl() {
    const wins = Array.from(document.querySelectorAll('.window.open, .app-window.open, .window.active, .app-window.active'));
    if (!wins.length) return null;
    wins.sort((a, b) => (parseInt(getComputedStyle(b).zIndex, 10) || 0) - (parseInt(getComputedStyle(a).zIndex, 10) || 0));
    return wins[0];
  }

  function openAppWindow(id) {
    if (window.WindowManager && typeof window.WindowManager.open === 'function') {
      window.WindowManager.open(id);
      return true;
    }
    const el = document.getElementById(id);
    if (el) {
      el.style.display = '';
      el.classList.add('open');
      return true;
    }
    return false;
  }

  function openAiWithPrompt(promptText) {
    openAppWindow('win-ai');
    const input = document.querySelector('#win-ai textarea, #win-ai input[type="text"], #ai-input');
    if (input && promptText) {
      input.value = promptText;
      input.focus();
      input.dispatchEvent(new Event('input', { bubbles: true }));
    }
  }

  function collectSystemCommands() {
    return [
      {
        id: 'cmd-theme-dark',
        title: () => window.AnkoraI18n?.getLanguage() === 'en' ? 'Enable Dark Mode' : 'Gece modunu aç',
        sub: () => window.AnkoraI18n?.getLanguage() === 'en' ? 'Switch desktop to dark palette' : 'Masaüstünü koyu görünüme geçir',
        cat: 'palette_cat_setting',
        keywords: 'gece dark koyu tema theme',
        run: () => {
          if (window.ThemeManager && typeof window.ThemeManager.setTheme === 'function') {
            window.ThemeManager.setTheme('theme-dark', true);
          }
        }
      },
      {
        id: 'cmd-theme-light',
        title: () => window.AnkoraI18n?.getLanguage() === 'en' ? 'Enable Light Mode' : 'Aydınlık modu aç',
        sub: () => window.AnkoraI18n?.getLanguage() === 'en' ? 'Switch desktop to light palette' : 'Masaüstünü açık görünüme geçir',
        cat: 'palette_cat_setting',
        keywords: 'aydinlik light acik tema theme',
        run: () => {
          if (window.ThemeManager && typeof window.ThemeManager.setTheme === 'function') {
            window.ThemeManager.setTheme('theme-light', true);
          }
        }
      },
      {
        id: 'cmd-lang-en',
        title: () => 'Switch interface to English',
        sub: () => 'Arayüz dilini İngilizce yap',
        cat: 'palette_cat_setting',
        keywords: 'english ingilizce lang dil en',
        run: () => window.AnkoraI18n?.setLanguage('en')
      },
      {
        id: 'cmd-lang-tr',
        title: () => 'Arayüzü Türkçeye geçir',
        sub: () => 'Switch interface to Turkish',
        cat: 'palette_cat_setting',
        keywords: 'turkce turkish lang dil tr',
        run: () => window.AnkoraI18n?.setLanguage('tr')
      },
      {
        id: 'cmd-display-extend',
        title: () => window.AnkoraI18n?.getLanguage() === 'en' ? 'Extend second display' : 'İkinci ekranı genişlet',
        sub: () => 'monitors.conf / xrandr',
        cat: 'palette_cat_setting',
        keywords: 'ekran monitor display extend genislet ikinci',
        run: () => {
          openAppWindow('win-settings');
          toast(window.AnkoraI18n?.getLanguage() === 'en' ? 'Display settings opened.' : 'Ekran ayarları açıldı.');
        }
      },
      {
        id: 'cmd-dnd-toggle',
        title: () => window.AnkoraI18n?.getLanguage() === 'en' ? 'Toggle Do Not Disturb' : 'Rahatsız Etmeyin aç/kapat',
        sub: () => t('island_dnd'),
        cat: 'palette_cat_setting',
        keywords: 'dnd rahatsiz sessiz mute bildirim',
        run: () => window.AnkoraIsland?.toggleDnd()
      },
      {
        id: 'cmd-doctor-ai',
        title: () => t('palette_doctor_explain'),
        sub: () => 'ankora-doctor + AI',
        cat: 'palette_cat_ai',
        keywords: 'doktor doctor saglik tanilama ai',
        run: async () => {
          const out = await safeInvoke('run_system_doctor');
          const text = (typeof out === 'string' && out.trim())
            ? out.trim().slice(0, 1200)
            : 'ankora-doctor';
          const q = window.AnkoraI18n?.getLanguage() === 'en'
            ? `Explain this ankora-doctor report in plain language:\n${text}`
            : `Bu ankora-doctor çıktısını sade Türkçeyle açıkla:\n${text}`;
          openAiWithPrompt(q);
        }
      },
      {
        id: 'cmd-antigravity',
        title: () => t('palette_ai_antigravity'),
        sub: () => 'Ollama / Antigravity BYO quota',
        cat: 'palette_cat_ai',
        keywords: 'antigravity ai ollama sohbet chat asistan',
        run: () => openAppWindow('win-ai')
      },
      {
        id: 'cmd-oobe-layout',
        title: () => t('oobe_layout_title'),
        sub: () => 'Windows / macOS / Sade Odak',
        cat: 'palette_cat_setting',
        keywords: 'duzen layout windows macos odak oobe karsilayici',
        run: () => window.AnkoraSparkOobe?.open()
      }
    ];
  }

  function collectApps() {
    const out = [];
    const seen = new Set();
    const builtins = [
      ['win-files', 'Dosyalar / Files'],
      ['win-store', 'Yazılım Mağazası / Software Store'],
      ['win-settings', 'Ayarlar / Settings'],
      ['win-terminal', 'Uçbirim / Terminal'],
      ['win-ai', 'Ankora AI / Antigravity'],
      ['win-notepad', 'Not Defteri / Notepad']
    ];
    builtins.forEach(([id, label]) => {
      seen.add(id);
      out.push({
        id: 'app-' + id,
        title: () => label,
        sub: () => 'AyazDE',
        cat: 'palette_cat_app',
        keywords: label.toLowerCase(),
        run: () => openAppWindow(id)
      });
    });

    out.push({
      id: 'app-trash',
      title: () => 'Çöp Kutusu / Trash',
      sub: () => 'AyazDE',
      cat: 'palette_cat_app',
      keywords: 'cop kutusu trash silinen',
      run: () => {
        openAppWindow('win-files');
        if (window.FileManager && typeof window.FileManager.loadTrash === 'function') {
          window.FileManager.loadTrash();
        }
      }
    });

    if (window.XdgDesktopEngine && Array.isArray(window.XdgDesktopEngine.installedApps)) {
      window.XdgDesktopEngine.installedApps.slice(0, 80).forEach((app) => {
        if (!app || !app.id || seen.has(app.id)) return;
        seen.add(app.id);
        out.push({
          id: 'xdg-' + app.id,
          title: () => app.name || app.id,
          sub: () => app.cat || app.exec || '',
          cat: 'palette_cat_app',
          keywords: `${app.name || ''} ${app.id} ${app.cat || ''}`.toLowerCase(),
          run: () => {
            if (window.XdgDesktopEngine.launchApp) {
              window.XdgDesktopEngine.launchApp(app);
            } else {
              safeInvoke('launch_app', { cmd: app.exec || app.id });
            }
          }
        });
      });
    }
    return out;
  }

  // 1. Ankora Komut Merkezi
  function initCommandPalette() {
    const overlay = document.createElement('div');
    overlay.id = 'spark-cmd-overlay';
    overlay.className = 'spark-cmd-overlay';
    overlay.hidden = true;
    overlay.setAttribute('role', 'dialog');
    overlay.setAttribute('aria-modal', 'true');
    overlay.setAttribute('aria-label', t('palette_aria'));

    const panel = document.createElement('div');
    panel.className = 'spark-cmd-panel';

    const head = document.createElement('div');
    head.className = 'spark-cmd-head';
    const badge = document.createElement('span');
    badge.className = 'spark-cmd-badge';
    badge.textContent = 'Spark';
    const input = document.createElement('input');
    input.type = 'text';
    input.className = 'spark-cmd-input';
    input.autocomplete = 'off';
    input.spellcheck = false;
    input.setAttribute('role', 'combobox');
    input.setAttribute('aria-expanded', 'true');
    input.setAttribute('aria-controls', 'spark-cmd-list');
    input.placeholder = t('palette_placeholder');
    head.append(badge, input);

    const list = document.createElement('div');
    list.id = 'spark-cmd-list';
    list.className = 'spark-cmd-list';
    list.setAttribute('role', 'listbox');

    const foot = document.createElement('div');
    foot.className = 'spark-cmd-foot';
    const hint = document.createElement('span');
    hint.textContent = t('palette_hint');
    foot.append(hint);

    panel.append(head, list, foot);
    overlay.append(panel);
    document.body.append(overlay);

    let items = [];
    let activeIdx = 0;
    let prevFocus = null;
    let searchTimer = 0;
    let searchSeq = 0;

    function syncLocaleTexts() {
      overlay.setAttribute('aria-label', t('palette_aria'));
      input.placeholder = t('palette_placeholder');
      hint.textContent = t('palette_hint');
    }

    function paintList() {
      list.replaceChildren();
      if (!items.length) {
        input.removeAttribute('aria-activedescendant');
        const empty = document.createElement('div');
        empty.className = 'spark-cmd-empty';
        empty.textContent = t('palette_empty');
        list.append(empty);
        return;
      }

      if (activeIdx >= items.length) activeIdx = 0;
      items.forEach((it, idx) => {
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.id = `spark-cmd-opt-${idx}`;
        btn.className = 'spark-cmd-item';
        btn.setAttribute('role', 'option');
        btn.setAttribute('aria-selected', idx === activeIdx ? 'true' : 'false');

        const main = document.createElement('div');
        main.className = 'spark-cmd-item-main';
        const ttl = document.createElement('span');
        ttl.className = 'spark-cmd-item-title';
        ttl.textContent = it.title;
        const sub = document.createElement('span');
        sub.className = 'spark-cmd-item-sub';
        sub.textContent = it.sub || '';
        main.append(ttl, sub);

        const cat = document.createElement('span');
        cat.className = 'spark-cmd-item-cat';
        cat.textContent = it.cat || '';

        btn.append(main, cat);
        btn.addEventListener('click', () => {
          close(false);
          it.run();
        });
        list.append(btn);
      });
      input.setAttribute('aria-activedescendant', `spark-cmd-opt-${activeIdx}`);
    }

    function buildLocalItems(q) {
      const ql = q.toLowerCase();
      const out = [];

      const math = evaluateMath(q);
      if (math !== null) {
        out.push({
          key: `math:${math}`,
          title: `= ${math}`,
          sub: t('palette_calc_copy'),
          cat: t('palette_cat_calc'),
          run: () => {
            navigator.clipboard?.writeText(math).catch(() => {});
            toast(`${math}: ${t('toast_copied')}`);
          }
        });
      }

      const pool = [...collectSystemCommands(), ...collectApps()];
      pool.forEach((entry) => {
        const titleStr = typeof entry.title === 'function' ? entry.title() : entry.title;
        const subStr = typeof entry.sub === 'function' ? entry.sub() : entry.sub;
        if (!ql || titleStr.toLowerCase().includes(ql) || (entry.keywords || '').includes(ql) || (subStr || '').toLowerCase().includes(ql)) {
          out.push({
            key: entry.id || titleStr,
            title: titleStr,
            sub: subStr,
            cat: t(entry.cat, ''),
            run: entry.run
          });
        }
      });

      return out;
    }

    function render(query, remoteFiles) {
      const q = (query || '').trim();
      const local = buildLocalItems(q);
      const seenTitles = new Set(local.map((x) => `${x.title}|${x.sub}`));
      const fileEntries = [];

      if (Array.isArray(remoteFiles)) {
        remoteFiles.slice(0, 5).forEach((f) => {
          if (!f || !f.path) return;
          const label = f.name || String(f.path).split(/[\\/]/).pop() || String(f.path);
          const sub = String(f.path);
          if (seenTitles.has(`${label}|${sub}`)) return;
          seenTitles.add(`${label}|${sub}`);
          fileEntries.push({
            key: `file:${sub}`,
            title: label,
            sub,
            cat: t('palette_cat_file'),
            filePath: sub,
            run: () => safeInvoke('open_path', { path: sub })
          });
        });
      }

      const aiTail = (q.length >= 2) ? [{
        key: `ai:${q}`,
        title: `${t('palette_ai_ask')}: "${q}"`,
        sub: 'Ollama / Antigravity',
        cat: t('palette_cat_ai'),
        run: () => openAiWithPrompt(q)
      }] : [];

      items = [...local, ...fileEntries, ...aiTail].slice(0, 12);
      activeIdx = 0;
      paintList();
    }

    function scheduleRemoteSearch(rawQuery) {
      if (searchTimer) {
        clearTimeout(searchTimer);
        searchTimer = 0;
      }
      const q = (rawQuery || '').trim();
      const seq = ++searchSeq;
      if (q.length < 2) return;
      searchTimer = setTimeout(() => {
        safeInvoke('command_center_search', { query: q }).then((res) => {
          if (seq !== searchSeq || overlay.hidden) return;
          if (res && Array.isArray(res.files) && res.files.length) {
            render(input.value, res.files);
          }
        });
      }, 180);
    }

    function updateActive() {
      Array.from(list.querySelectorAll('.spark-cmd-item')).forEach((el, idx) => {
        el.setAttribute('aria-selected', idx === activeIdx ? 'true' : 'false');
        if (idx === activeIdx) {
          input.setAttribute('aria-activedescendant', el.id);
          el.scrollIntoView({ block: 'nearest' });
        }
      });
    }

    function open() {
      if (window.SpotlightManager && window.SpotlightManager.isOpen && typeof window.SpotlightManager.close === 'function') {
        window.SpotlightManager.close();
      }
      prevFocus = document.activeElement;
      syncLocaleTexts();
      overlay.hidden = false;
      input.value = '';
      render('');
      requestAnimationFrame(() => raiseOverlayLayer(input));
    }

    function close(restoreFocus = true) {
      if (searchTimer) {
        clearTimeout(searchTimer);
        searchTimer = 0;
      }
      searchSeq++;
      overlay.hidden = true;
      input.removeAttribute('aria-activedescendant');
      list.replaceChildren();
      releaseOverlayLayer();
      if (restoreFocus && prevFocus && typeof prevFocus.focus === 'function') {
        try { prevFocus.focus(); } catch (e) {}
      }
      prevFocus = null;
    }

    function toggle() {
      if (overlay.hidden) open();
      else close(true);
    }

    input.addEventListener('input', () => {
      render(input.value);
      scheduleRemoteSearch(input.value);
    });
    input.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        close(true);
      } else if (e.key === 'ArrowDown') {
        e.preventDefault();
        if (items.length) {
          activeIdx = (activeIdx + 1) % items.length;
          updateActive();
        }
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        if (items.length) {
          activeIdx = (activeIdx - 1 + items.length) % items.length;
          updateActive();
        }
      } else if (e.key === 'Enter') {
        e.preventDefault();
        const chosen = items[activeIdx];
        const q = input.value.trim();
        if (e.shiftKey && chosen && chosen.filePath && window.AnkoraQuickLook) {
          close(false);
          window.AnkoraQuickLook.preview({ path: chosen.filePath, name: chosen.title });
          return;
        }
        close(false);
        if (chosen) chosen.run();
        else if (q) openAiWithPrompt(q);
      }
    });

    overlay.addEventListener('click', (e) => {
      if (e.target === overlay) close(true);
    });

    window.addEventListener('ankora:lang-changed', syncLocaleTexts);
    window.AnkoraCommandPalette = { open, close, toggle };
  }

  // 2. Hizli Bakis (Quick Look)
  function initQuickLook() {
    const overlay = document.createElement('div');
    overlay.id = 'spark-ql-overlay';
    overlay.className = 'spark-ql-overlay';
    overlay.hidden = true;
    overlay.setAttribute('role', 'dialog');
    overlay.setAttribute('aria-modal', 'true');
    overlay.setAttribute('aria-label', t('quicklook_aria'));

    const card = document.createElement('div');
    card.className = 'spark-ql-card';
    const head = document.createElement('div');
    head.className = 'spark-ql-head';
    const title = document.createElement('strong');
    title.textContent = t('quicklook_title');
    const closeBtn = document.createElement('button');
    closeBtn.type = 'button';
    closeBtn.className = 'spark-secondary-btn';
    closeBtn.textContent = t('quicklook_hint');
    head.append(title, closeBtn);

    const body = document.createElement('div');
    body.className = 'spark-ql-body';
    card.append(head, body);
    overlay.append(card);
    document.body.append(overlay);

    let prevFocus = null;
    let previewSeq = 0;

    function syncLocaleTexts() {
      overlay.setAttribute('aria-label', t('quicklook_aria'));
      closeBtn.textContent = t('quicklook_hint');
      if (overlay.hidden) title.textContent = t('quicklook_title');
    }

    function appendMetaFallback(path, name, payload) {
      const metaBox = document.createElement('div');
      metaBox.className = 'spark-ql-meta';
      const ttl = document.createElement('strong');
      ttl.textContent = (payload && payload.name) || name;
      const info = document.createElement('span');
      const parts = [];
      if (payload && payload.mime) parts.push(payload.mime);
      if (payload && payload.size_str) parts.push(payload.size_str);
      if (payload && payload.line_count) parts.push(`${payload.line_count}`);
      info.textContent = parts.length ? parts.join(' | ') : t('quicklook_unsupported');
      metaBox.append(ttl, info);

      const actions = document.createElement('div');
      actions.className = 'spark-ql-actions';
      const openBtn = document.createElement('button');
      openBtn.type = 'button';
      openBtn.className = 'spark-primary-btn';
      openBtn.textContent = t('quicklook_open');
      openBtn.addEventListener('click', () => {
        safeInvoke('open_path', { path });
        close();
      });
      actions.append(openBtn);
      body.append(metaBox, actions);
    }

    function close() {
      previewSeq++;
      body.querySelectorAll('video, audio').forEach((m) => {
        try { m.pause(); m.removeAttribute('src'); } catch (e) {}
      });
      body.replaceChildren();
      overlay.hidden = true;
      releaseOverlayLayer();
      if (prevFocus && typeof prevFocus.focus === 'function') {
        try { prevFocus.focus(); } catch (e) {}
      }
      prevFocus = null;
    }

    async function preview(fileInfo) {
      if (!fileInfo || !fileInfo.path) return;
      const path = String(fileInfo.path);
      const name = fileInfo.name || path.split(/[\\/]/).pop() || path;
      const ext = (name.split('.').pop() || '').toLowerCase();
      const seq = ++previewSeq;

      prevFocus = document.activeElement;
      overlay.setAttribute('aria-label', t('quicklook_aria'));
      closeBtn.textContent = t('quicklook_hint');
      title.textContent = `${t('quicklook_title')}: ${name}`;
      body.replaceChildren();
      overlay.hidden = false;
      requestAnimationFrame(() => raiseOverlayLayer(closeBtn));

      if (['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg', 'bmp'].includes(ext)) {
        const src = resolveSafePreviewUrl(fileInfo.url, path);
        if (!src) {
          const payload = await safeInvoke('quick_look_file', { path });
          if (seq !== previewSeq || overlay.hidden) return;
          appendMetaFallback(path, name, payload);
          return;
        }
        const img = document.createElement('img');
        img.alt = name;
        img.src = src;
        body.append(img);
      } else if (['mp4', 'webm', 'ogg', 'mov'].includes(ext)) {
        const src = resolveSafePreviewUrl(fileInfo.url, path);
        if (!src) {
          const payload = await safeInvoke('quick_look_file', { path });
          if (seq !== previewSeq || overlay.hidden) return;
          appendMetaFallback(path, name, payload);
          return;
        }
        const vid = document.createElement('video');
        vid.controls = true;
        vid.src = src;
        body.append(vid);
      } else if (ext === 'pdf') {
        const payload = await safeInvoke('quick_look_file', { path });
        if (seq !== previewSeq || overlay.hidden) return;
        if (payload && typeof payload.preview_text === 'string' && payload.preview_text.trim()) {
          const pre = document.createElement('pre');
          pre.className = 'spark-ql-text';
          pre.textContent = payload.preview_text.slice(0, 60000);
          body.append(pre);
          return;
        }
        const src = resolveSafePreviewUrl(fileInfo.url, path);
        if (src) {
          const frame = document.createElement('iframe');
          frame.title = name;
          frame.setAttribute('sandbox', '');
          frame.setAttribute('referrerpolicy', 'no-referrer');
          frame.src = src;
          body.append(frame);
          return;
        }
        appendMetaFallback(path, name, payload);
      } else if (['txt', 'md', 'json', 'js', 'ts', 'py', 'rs', 'sh', 'css', 'html', 'xml', 'toml', 'yaml', 'yml', 'log', 'csv'].includes(ext)) {
        let content = (typeof fileInfo.content === 'string') ? fileInfo.content : null;
        if (content === null) {
          const payload = await safeInvoke('quick_look_file', { path });
          if (seq !== previewSeq || overlay.hidden) return;
          if (payload && typeof payload.preview_text === 'string') {
            content = payload.preview_text;
          } else {
            const fallback = await safeInvoke('read_text_file', { path });
            if (seq !== previewSeq || overlay.hidden) return;
            content = (typeof fallback === 'string') ? fallback : null;
          }
        }
        if (typeof content === 'string') {
          const pre = document.createElement('pre');
          pre.className = 'spark-ql-text';
          pre.textContent = content.slice(0, 60000);
          body.append(pre);
        } else {
          appendMetaFallback(path, name, null);
        }
      } else {
        const payload = await safeInvoke('quick_look_file', { path });
        if (seq !== previewSeq || overlay.hidden) return;
        appendMetaFallback(path, name, payload);
      }
    }

    closeBtn.addEventListener('click', close);
    overlay.addEventListener('click', (e) => { if (e.target === overlay) close(); });

    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && !overlay.hidden) {
        e.preventDefault();
        close();
        return;
      }
      if (e.code === 'Space' && !e.ctrlKey && !e.altKey && !e.metaKey && !isEditableTarget(e.target)) {
        if (!overlay.hidden) {
          e.preventDefault();
          close();
          return;
        }
        const winFiles = document.getElementById('win-files');
        if (!winFiles || !winFiles.classList.contains('open')) return;
        const targetInsideFiles = !!(e.target && e.target.closest && e.target.closest('#win-files'));
        if (!winFiles.classList.contains('active') && !targetInsideFiles) return;

        const selected = winFiles.querySelector('.files-item-card.selected[data-path], .file-item.selected[data-path], [aria-selected="true"][data-path]');
        if (selected && selected.getAttribute('data-path')) {
          e.preventDefault();
          preview({
            path: selected.getAttribute('data-path'),
            name: selected.getAttribute('data-name') || selected.textContent.trim()
          });
          return;
        }
        const fmSel = window.FileManager && window.FileManager.selectedItem;
        if (fmSel && fmSel.path) {
          e.preventDefault();
          preview({ path: fmSel.path, name: fmSel.name || '' });
        }
      }
    });

    window.addEventListener('ankora:lang-changed', syncLocaleTexts);
    window.AnkoraQuickLook = { preview, close };
  }

  // 3. Gelismis Dinamik Ada (#di-expanded-card icine gomulu)
  function initDynamicIsland() {
    const islandRoot = document.getElementById('dynamic-island');
    const expandedCard = document.getElementById('di-expanded-card');
    const idleView = islandRoot ? islandRoot.querySelector('.di-view-idle') : null;

    const indicators = document.createElement('span');
    indicators.className = 'spark-di-indicators';
    indicators.hidden = true;
    const idlePrivacyDot = document.createElement('span');
    idlePrivacyDot.className = 'spark-privacy-dot';
    idlePrivacyDot.hidden = true;
    idlePrivacyDot.title = t('island_privacy_mic');
    const idleDndTag = document.createElement('span');
    idleDndTag.className = 'spark-dnd-tag';
    idleDndTag.textContent = 'DND';
    idleDndTag.hidden = true;
    indicators.append(idlePrivacyDot, idleDndTag);
    if (idleView) idleView.append(indicators);

    const bar = document.createElement('div');
    bar.id = 'spark-island-bar';
    bar.className = 'spark-island-bar';
    bar.setAttribute('aria-label', t('island_aria'));

    const privacyDot = document.createElement('span');
    privacyDot.className = 'spark-privacy-dot';
    privacyDot.hidden = true;
    privacyDot.title = t('island_privacy_mic');

    const dndBtn = document.createElement('button');
    dndBtn.type = 'button';
    dndBtn.className = 'spark-pill-btn';
    let dndOn = false;
    try { dndOn = localStorage.getItem(DND_KEY) === '1'; } catch (e) {}

    function syncIndicators() {
      idleDndTag.hidden = !dndOn;
      idleDndTag.title = t('island_dnd');
      indicators.hidden = idlePrivacyDot.hidden && idleDndTag.hidden;
    }

    function syncDnd() {
      dndBtn.setAttribute('aria-pressed', dndOn ? 'true' : 'false');
      dndBtn.textContent = dndOn ? `${t('island_dnd')}: ${t('island_dnd_on')}` : t('island_dnd');
      document.body.dataset.dnd = dndOn ? '1' : '0';
      syncIndicators();
    }
    syncDnd();

    dndBtn.addEventListener('click', (e) => {
      e.stopPropagation();
      dndOn = !dndOn;
      try { localStorage.setItem(DND_KEY, dndOn ? '1' : '0'); } catch (e2) {}
      syncDnd();
      safeInvoke('set_dnd_mode', { enabled: dndOn });
    });

    const btLabel = document.createElement('span');
    btLabel.className = 'spark-bt-label';
    btLabel.hidden = true;

    const prog = document.createElement('span');
    prog.className = 'spark-progress';
    prog.hidden = true;
    const progFill = document.createElement('span');
    prog.append(progFill);

    const dropBtn = document.createElement('button');
    dropBtn.type = 'button';
    dropBtn.className = 'spark-pill-btn';

    const clearDropBtn = document.createElement('button');
    clearDropBtn.type = 'button';
    clearDropBtn.className = 'spark-pill-btn';
    clearDropBtn.hidden = true;

    let droppedFiles = [];
    try {
      const saved = JSON.parse(localStorage.getItem(DROP_KEY) || '[]');
      if (Array.isArray(saved)) droppedFiles = saved.slice(-12);
    } catch (e) {}

    function getDropName(entry) {
      if (typeof entry === 'string') return entry;
      if (entry && typeof entry === 'object') return entry.name || entry.path || '';
      return '';
    }

    function syncDrop() {
      const count = droppedFiles.length;
      dropBtn.textContent = count ? `${t('island_drop')} (${count})` : t('island_drop');
      clearDropBtn.textContent = t('island_drop_clear');
      clearDropBtn.hidden = count === 0;
    }
    syncDrop();

    dropBtn.addEventListener('click', (e) => {
      e.stopPropagation();
      if (!droppedFiles.length) {
        toast(t('island_drop_empty'));
        return;
      }
      toast(droppedFiles.map(getDropName).filter(Boolean).join(', '));
    });

    clearDropBtn.addEventListener('click', (e) => {
      e.stopPropagation();
      droppedFiles = [];
      try { localStorage.removeItem(DROP_KEY); } catch (e2) {}
      syncDrop();
      safeInvoke('dropzone_clear', {});
    });

    function handleDragOver(e) {
      e.preventDefault();
      bar.dataset.dropActive = 'true';
    }
    function handleDragLeave() {
      delete bar.dataset.dropActive;
    }
    function handleDrop(e) {
      e.preventDefault();
      e.stopPropagation();
      delete bar.dataset.dropActive;
      const uriRaw = (e.dataTransfer?.getData('text/plain') || '').trim();
      const firstLine = uriRaw.split(/\r?\n/)[0].trim();
      if (firstLine.startsWith('/')) {
        safeInvoke('dropzone_add_item', { path: firstLine }).then((res) => {
          if (Array.isArray(res)) {
            droppedFiles = res.slice(-16);
            syncDrop();
          } else {
            const base = firstLine.split('/').pop() || firstLine;
            droppedFiles = Array.from(new Set([...droppedFiles.map(getDropName), base])).slice(-12);
            try { localStorage.setItem(DROP_KEY, JSON.stringify(droppedFiles)); } catch (e2) {}
            syncDrop();
          }
        });
        return;
      }
      const files = Array.from(e.dataTransfer?.files || []).map((f) => f.name).filter(Boolean);
      const incoming = files.length ? files : (firstLine ? [firstLine.split(/[\\/]/).pop()] : []);
      if (incoming.length) {
        droppedFiles = Array.from(new Set([...droppedFiles.map(getDropName), ...incoming])).slice(-12);
        try { localStorage.setItem(DROP_KEY, JSON.stringify(droppedFiles)); } catch (e2) {}
        syncDrop();
      }
    }

    bar.addEventListener('dragover', handleDragOver);
    bar.addEventListener('dragleave', handleDragLeave);
    bar.addEventListener('drop', handleDrop);

    const cmdBtn = document.createElement('button');
    cmdBtn.type = 'button';
    cmdBtn.className = 'spark-pill-btn';
    cmdBtn.textContent = 'Spark';
    cmdBtn.title = 'Alt+Space';
    cmdBtn.addEventListener('click', (e) => {
      e.stopPropagation();
      if (window.DynamicIsland && typeof window.DynamicIsland.collapse === 'function') {
        window.DynamicIsland.collapse();
      }
      window.AnkoraCommandPalette?.toggle();
    });

    bar.append(privacyDot, dndBtn, btLabel, prog, dropBtn, clearDropBtn, cmdBtn);

    // #di-expanded-card varsa onun icine gom (asla document.body ustune yuzen cubuk koyma).
    if (expandedCard) {
      const footer = expandedCard.querySelector('.di-card-footer');
      if (footer) expandedCard.insertBefore(bar, footer);
      else expandedCard.append(bar);
    }

    function applyPrivacy(active, kind) {
      const tip = kind === 'screen' ? t('island_privacy_rec') : t('island_privacy_mic');
      privacyDot.hidden = !active;
      privacyDot.title = tip;
      idlePrivacyDot.hidden = !active;
      idlePrivacyDot.title = tip;
      syncIndicators();
    }

    function refresh() {
      return safeInvoke('get_dynamic_island_state', {}).then((st) => {
        if (!st || typeof st !== 'object') return null;
        if (typeof st.dnd_enabled === 'boolean') {
          dndOn = st.dnd_enabled;
          try { localStorage.setItem(DND_KEY, dndOn ? '1' : '0'); } catch (e) {}
          syncDnd();
        }
        if (st.screen_recording) applyPrivacy(true, 'screen');
        else if (st.mic_active) applyPrivacy(true, 'mic');
        else applyPrivacy(false, 'mic');

        if (Array.isArray(st.bt_batteries) && st.bt_batteries.length > 0) {
          const bt = st.bt_batteries[0];
          btLabel.hidden = false;
          btLabel.textContent = `${bt.name || 'BT'} ${bt.percent}%`;
        } else {
          btLabel.hidden = true;
        }

        if (Array.isArray(st.dropzone_items)) {
          droppedFiles = st.dropzone_items.slice(-16);
          syncDrop();
        }
        return st;
      });
    }

    if (islandRoot) {
      islandRoot.addEventListener('dragover', handleDragOver);
      islandRoot.addEventListener('dragleave', handleDragLeave);
      islandRoot.addEventListener('drop', handleDrop);
      islandRoot.addEventListener('click', () => {
        setTimeout(() => {
          if (islandRoot.classList.contains('expanded') || islandRoot.classList.contains('state-expanded')) {
            refresh();
          }
        }, 0);
      });
    }

    refresh();

    window.addEventListener('ankora:lang-changed', () => {
      bar.setAttribute('aria-label', t('island_aria'));
      syncDnd();
      syncDrop();
    });

    window.AnkoraIsland = {
      refresh,
      toggleDnd: () => {
        dndOn = !dndOn;
        try { localStorage.setItem(DND_KEY, dndOn ? '1' : '0'); } catch (e) {}
        syncDnd();
        safeInvoke('set_dnd_mode', { enabled: dndOn });
      },
      setPrivacy: applyPrivacy,
      setDownload: (label, percent) => {
        if (percent === null || percent >= 100) {
          prog.hidden = true;
          progFill.style.width = '0%';
          return;
        }
        prog.hidden = false;
        progFill.style.width = `${Math.max(0, Math.min(100, Number(percent) || 0))}%`;
        prog.title = `${label || ''} ${percent}%`.trim();
      },
      setBluetoothBattery: (name, percent) => {
        if (percent === null || percent === undefined) {
          btLabel.hidden = true;
          return;
        }
        btLabel.hidden = false;
        btLabel.textContent = `${name || 'BT'} ${percent}%`;
      },
      clearDropZone: () => {
        droppedFiles = [];
        try { localStorage.removeItem(DROP_KEY); } catch (e) {}
        syncDrop();
        safeInvoke('dropzone_clear', {});
      }
    };
  }

  // 4. Snap Layouts (Alt+Shift+S) + Super + Ok + native X11 snap
  function applySnap(win, zone) {
    if (!win) return;
    const wmMap = {
      left: 'left-half',
      right: 'right-half',
      tl: 'corner-tl',
      tr: 'corner-tr',
      bl: 'corner-bl',
      br: 'corner-br'
    };
    if (wmMap[zone] && window.WindowManager && typeof window.WindowManager.snapWindow === 'function') {
      window.WindowManager.snapWindow(win, wmMap[zone]);
      return;
    }

    const wa = (window.WindowManager && typeof window.WindowManager.getWorkArea === 'function')
      ? window.WindowManager.getWorkArea()
      : { top: 0, width: window.innerWidth, height: Math.max(240, window.innerHeight - 44) };
    const top = wa.top || 0;
    const sw = wa.width || window.innerWidth;
    const sh = wa.height || Math.max(240, window.innerHeight - 44);
    const presets = {
      left: [0, top, sw * 0.5, sh],
      right: [sw * 0.5, top, sw * 0.5, sh],
      top: [0, top, sw, sh * 0.5],
      bottom: [0, top + sh * 0.5, sw, sh * 0.5],
      tl: [0, top, sw * 0.5, sh * 0.5],
      tr: [sw * 0.5, top, sw * 0.5, sh * 0.5],
      bl: [0, top + sh * 0.5, sw * 0.5, sh * 0.5],
      br: [sw * 0.5, top + sh * 0.5, sw * 0.5, sh * 0.5],
      max: [0, top, sw, sh],
      focus: [sw * 0.1, top + sh * 0.06, sw * 0.8, sh * 0.88]
    };
    const p = presets[zone];
    if (!p) return;
    win.classList.remove('maximized', 'minimized');
    win.classList.add('open');
    win.style.left = `${Math.round(p[0])}px`;
    win.style.top = `${Math.round(p[1])}px`;
    win.style.width = `${Math.round(p[2])}px`;
    win.style.height = `${Math.round(p[3])}px`;
  }

  function initSnapLayouts() {
    const pop = document.createElement('div');
    pop.className = 'spark-snap-popover';
    pop.hidden = true;
    pop.setAttribute('role', 'menu');
    pop.setAttribute('aria-label', t('snap_aria'));
    let targetWin = null;
    let prevFocus = null;

    const zones = [
      ['tl', 'TL', 'snap_tl'],
      ['top', 'T', 'snap_top'],
      ['tr', 'TR', 'snap_tr'],
      ['left', 'L', 'snap_left'],
      ['focus', 'F', 'snap_focus'],
      ['right', 'R', 'snap_right'],
      ['bl', 'BL', 'snap_bl'],
      ['bottom', 'B', 'snap_bottom'],
      ['br', 'BR', 'snap_br']
    ];
    const zoneButtons = zones.map(([key, label, i18nKey]) => {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'spark-snap-btn';
      btn.setAttribute('role', 'menuitem');
      btn.textContent = label;
      btn.title = t(i18nKey);
      btn.setAttribute('aria-label', t(i18nKey));
      btn.addEventListener('click', () => {
        applySnap(targetWin || getActiveWindowEl(), key);
        close(true);
      });
      pop.append(btn);
      return { btn, i18nKey };
    });
    document.body.append(pop);

    function syncLocaleTexts() {
      pop.setAttribute('aria-label', t('snap_aria'));
      zoneButtons.forEach(({ btn, i18nKey }) => {
        btn.title = t(i18nKey);
        btn.setAttribute('aria-label', t(i18nKey));
      });
    }

    function open(anchorEl) {
      prevFocus = document.activeElement;
      const anchor = anchorEl || getActiveWindowEl();
      targetWin = anchor && anchor.closest ? (anchor.closest('.window, .app-window') || getActiveWindowEl()) : getActiveWindowEl();
      const rect = (anchor && anchor.getBoundingClientRect)
        ? anchor.getBoundingClientRect()
        : { left: window.innerWidth / 2 - 80, bottom: 96 };
      pop.style.left = `${Math.max(8, Math.min(window.innerWidth - 170, rect.left))}px`;
      pop.style.top = `${Math.max(8, Math.min(window.innerHeight - 170, rect.bottom + 6))}px`;
      syncLocaleTexts();
      pop.hidden = false;
      if (zoneButtons[0]) requestAnimationFrame(() => zoneButtons[0].btn.focus());
    }

    function close(restoreFocus = false) {
      if (pop.hidden) return;
      pop.hidden = true;
      if (restoreFocus && prevFocus && typeof prevFocus.focus === 'function') {
        try { prevFocus.focus(); } catch (e) {}
      }
      prevFocus = null;
    }

    pop.addEventListener('mouseleave', () => close(false));

    window.addEventListener('resize', () => close(false));
    window.addEventListener('blur', () => close(false));

    document.addEventListener('click', (e) => {
      if (pop.hidden) return;
      if (e.target && e.target.closest && e.target.closest('.ctrl-btn.close, .face-dock-app')) {
        close(false);
        return;
      }
      if (!pop.contains(e.target)) close(false);
    }, true);

    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && !pop.hidden) {
        e.preventDefault();
        close(true);
        return;
      }
      if (e.altKey && e.shiftKey && !e.ctrlKey && !e.metaKey && (e.code === 'KeyS' || e.key === 'S' || e.key === 's')) {
        if (!isEditableTarget(e.target)) {
          e.preventDefault();
          if (pop.hidden) open(getActiveWindowEl());
          else close(true);
        }
        return;
      }
      if (!e.metaKey || isEditableTarget(e.target)) return;
      const active = getActiveWindowEl();
      const keyMap = {
        ArrowLeft: { internal: 'left', native: 'left' },
        ArrowRight: { internal: 'right', native: 'right' },
        ArrowUp: { internal: 'max', native: 'maximize' },
        ArrowDown: { internal: 'bottom', native: 'center' }
      };
      let hit = keyMap[e.key] || null;
      if (!hit && e.shiftKey && (e.key === 'F' || e.key === 'f')) {
        hit = { internal: 'focus', native: 'center' };
      }
      if (!hit) return;
      e.preventDefault();
      if (active) {
        applySnap(active, hit.internal);
      } else {
        safeInvoke('snap_native_window', { id: null, layout: hit.native });
      }
    });

    window.addEventListener('ankora:lang-changed', syncLocaleTexts);
    window.AnkoraSnapLayouts = { open, close, applySnap };
  }

  // 5. Acik pencere dugmelerine sag tikla sabitleme (yalnizca AppPinManager.toggleTaskbarPin)
  function initTaskbarContextPin() {
    document.addEventListener('contextmenu', (e) => {
      if (!e.target || !e.target.closest) return;
      if (e.target.closest('.desktop-item, .taskbar-pin-btn')) return;
      const item = e.target.closest('.task-tab[data-win], .taskbar-item[data-app-id], .dock-item[data-app-id], [data-window-id]');
      if (!item || !window.AppPinManager || typeof window.AppPinManager.toggleTaskbarPin !== 'function') return;
      const id = item.getAttribute('data-app-id') || item.getAttribute('data-window-id') || item.getAttribute('data-win');
      if (!id) return;
      const name = item.getAttribute('title') || item.textContent.trim() || id;
      const exec = id.startsWith('win-') ? `internal:${id}` : id;
      e.preventDefault();
      window.AppPinManager.toggleTaskbarPin({ id, name, exec });
    });
  }

  // 6. Ilk acilis "Eski Aliskanlik" + TR/EN secicisi
  function initSparkOobe() {
    const overlay = document.createElement('div');
    overlay.id = 'spark-oobe-overlay';
    overlay.className = 'spark-oobe-overlay';
    overlay.hidden = true;
    overlay.setAttribute('role', 'dialog');
    overlay.setAttribute('aria-modal', 'true');
    overlay.setAttribute('aria-label', t('oobe_layout_title'));

    const card = document.createElement('div');
    card.className = 'spark-oobe-card';
    const head = document.createElement('div');
    head.className = 'spark-oobe-head';
    const h2 = document.createElement('h2');
    const closeBtn = document.createElement('button');
    closeBtn.type = 'button';
    closeBtn.className = 'spark-oobe-close';
    head.append(h2, closeBtn);

    const sub = document.createElement('p');
    sub.className = 'spark-oobe-sub';

    let chosen = 'windows';
    let prevFocus = null;
    const grid = document.createElement('div');
    grid.className = 'spark-layout-grid';

    const layoutDefs = [
      { id: 'windows', face: 'default', title: 'oobe_win_title', desc: 'oobe_win_desc' },
      { id: 'macos', face: '3', title: 'oobe_mac_title', desc: 'oobe_mac_desc' },
      { id: 'focus', face: '2', title: 'oobe_focus_title', desc: 'oobe_focus_desc' }
    ];

    const buttons = layoutDefs.map((def) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'spark-layout-card';
      b.dataset.layout = def.id;
      const st = document.createElement('strong');
      const sp = document.createElement('span');
      b.append(st, sp);
      b.addEventListener('click', () => {
        chosen = def.id;
        syncTexts();
      });
      grid.append(b);
      return { def, b, st, sp };
    });

    const foot = document.createElement('div');
    foot.className = 'spark-oobe-foot';
    const langGroup = document.createElement('div');
    langGroup.className = 'spark-lang-group';

    const langLbl = document.createElement('span');
    langLbl.className = 'spark-oobe-sub';
    langLbl.style.margin = '0';

    const btnTr = document.createElement('button');
    btnTr.type = 'button';
    btnTr.className = 'spark-secondary-btn';
    btnTr.dataset.langSwitch = 'tr';
    btnTr.textContent = 'Türkçe';
    btnTr.addEventListener('click', () => window.AnkoraI18n?.setLanguage('tr'));

    const btnEn = document.createElement('button');
    btnEn.type = 'button';
    btnEn.className = 'spark-secondary-btn';
    btnEn.dataset.langSwitch = 'en';
    btnEn.textContent = 'English';
    btnEn.addEventListener('click', () => window.AnkoraI18n?.setLanguage('en'));

    langGroup.append(langLbl, btnTr, btnEn);

    const applyBtn = document.createElement('button');
    applyBtn.type = 'button';
    applyBtn.className = 'spark-primary-btn';
    applyBtn.addEventListener('click', () => {
      const sel = layoutDefs.find((d) => d.id === chosen) || layoutDefs[0];
      document.body.dataset.sparkLayout = sel.id;
      if (window.FaceManager) {
        if (typeof window.FaceManager.setFace === 'function') {
          window.FaceManager.setFace(sel.face);
        } else if (typeof window.FaceManager.applyFace === 'function') {
          window.FaceManager.applyFace(sel.face);
        }
      }
      try { localStorage.setItem(LAYOUT_KEY, sel.id); } catch (e) {}
      close();
    });

    foot.append(langGroup, applyBtn);
    card.append(head, sub, grid, foot);
    overlay.append(card);
    document.body.append(overlay);

    function syncTexts() {
      const titleText = t('oobe_layout_title');
      overlay.setAttribute('aria-label', titleText);
      h2.textContent = titleText;
      closeBtn.textContent = t('oobe_close');
      closeBtn.setAttribute('aria-label', t('oobe_close'));
      sub.textContent = t('oobe_layout_sub');
      langLbl.textContent = `${t('oobe_lang_label')}:`;
      applyBtn.textContent = t('oobe_done');
      const cur = window.AnkoraI18n?.getLanguage() || 'tr';
      btnTr.setAttribute('aria-pressed', cur === 'tr' ? 'true' : 'false');
      btnEn.setAttribute('aria-pressed', cur === 'en' ? 'true' : 'false');
      buttons.forEach(({ def, b, st, sp }) => {
        st.textContent = t(def.title);
        sp.textContent = t(def.desc);
        b.setAttribute('aria-pressed', chosen === def.id ? 'true' : 'false');
      });
    }

    function open() {
      prevFocus = document.activeElement;
      syncTexts();
      overlay.hidden = false;
      if (buttons[0]) requestAnimationFrame(() => raiseOverlayLayer(buttons[0].b));
      else requestAnimationFrame(() => raiseOverlayLayer(null));
    }

    function close() {
      if (overlay.hidden) return;
      overlay.hidden = true;
      releaseOverlayLayer();
      if (prevFocus && typeof prevFocus.focus === 'function') {
        try { prevFocus.focus(); } catch (e) {}
      }
      prevFocus = null;
    }

    syncTexts();
    window.addEventListener('ankora:lang-changed', syncTexts);

    closeBtn.addEventListener('click', close);
    overlay.addEventListener('click', (e) => {
      if (e.target === overlay) close();
    });
    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && !overlay.hidden) {
        e.preventDefault();
        close();
      }
    });

    window.AnkoraSparkOobe = { open, close };
  }

  function boot() {
    if (document.body && (document.body.classList.contains('standalone-app') || document.body.hasAttribute('data-shell-role'))) return;
    initCommandPalette();
    initQuickLook();
    initDynamicIsland();
    initSnapLayouts();
    initTaskbarContextPin();
    initSparkOobe();
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', boot);
  } else {
    boot();
  }
})(window);
