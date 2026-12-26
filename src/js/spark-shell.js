/* Ankora Linux 5.2 Spark - Birlesik Arayuz Modulu
 *
 * Icerik:
 * 1. Ankora Komut Merkezi (Alt+Space): uygulama, dosya, ayar,
 *    guvenli hesap makinesi ve yerel Ollama / Antigravity AI entegrasyonu.
 * 2. Hizli Bakis (Quick Look): Dosyalar icinde Space ile anlik onizleme.
 * 3. Gelismis Dinamik Ada: gizlilik isigi, canli indirme ilerlemesi,
 *    Rahatsiz Etmeyin (DND), Bluetooth pil yuzdesi ve Drop Zone dosya rafi.
 * 4. Snap Layouts + Odak Modu: buyutme dugmesinde yerlesim secici ve Super+Ok.
 * 5. Acik pencere dugmelerinde sag tikla gorev cubuguna sabitleme.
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
          document.body.classList.remove('is-light-theme');
          document.body.classList.add('is-dark-theme');
          if (window.ThemeManager?.setTheme) window.ThemeManager.setTheme('theme-dark');
        }
      },
      {
        id: 'cmd-theme-light',
        title: () => window.AnkoraI18n?.getLanguage() === 'en' ? 'Enable Light Mode' : 'Aydınlık modu aç',
        sub: () => window.AnkoraI18n?.getLanguage() === 'en' ? 'Switch desktop to light palette' : 'Masaüstünü açık görünüme geçir',
        cat: 'palette_cat_setting',
        keywords: 'aydinlik light acik tema theme',
        run: () => {
          document.body.classList.remove('is-dark-theme');
          document.body.classList.add('is-light-theme');
          if (window.ThemeManager?.setTheme) window.ThemeManager.setTheme('theme-light');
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
      ['win-notepad', 'Not Defteri / Notes']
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
    overlay.setAttribute('aria-label', 'Ankora Komut Merkezi');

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
    input.placeholder = t('palette_placeholder');
    head.append(badge, input);

    const list = document.createElement('div');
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

    function render(query) {
      const q = (query || '').trim();
      const ql = q.toLowerCase();
      items = [];

      const math = evaluateMath(q);
      if (math !== null) {
        items.push({
          title: `= ${math}`,
          sub: t('palette_calc_copy'),
          cat: t('palette_cat_calc'),
          run: () => {
            navigator.clipboard?.writeText(math).catch(() => {});
            toast(`${math} - ${t('toast_copied')}`);
          }
        });
      }

      const pool = [...collectSystemCommands(), ...collectApps()];
      pool.forEach((entry) => {
        const titleStr = typeof entry.title === 'function' ? entry.title() : entry.title;
        const subStr = typeof entry.sub === 'function' ? entry.sub() : entry.sub;
        if (!ql || titleStr.toLowerCase().includes(ql) || (entry.keywords || '').includes(ql) || (subStr || '').toLowerCase().includes(ql)) {
          items.push({
            title: titleStr,
            sub: subStr,
            cat: t(entry.cat, ''),
            run: entry.run
          });
        }
      });

      if (q.length >= 2) {
        items.push({
          title: `${t('palette_ai_ask')}: "${q}"`,
          sub: 'Ollama / Antigravity',
          cat: t('palette_cat_ai'),
          run: () => openAiWithPrompt(q)
        });
      }

      items = items.slice(0, 12);
      activeIdx = 0;
      list.replaceChildren();

      if (!items.length) {
        const empty = document.createElement('div');
        empty.className = 'spark-cmd-empty';
        empty.textContent = t('palette_empty');
        list.append(empty);
        return;
      }

      items.forEach((it, idx) => {
        const btn = document.createElement('button');
        btn.type = 'button';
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
          close();
          it.run();
        });
        list.append(btn);
      });
    }

    function updateActive() {
      Array.from(list.querySelectorAll('.spark-cmd-item')).forEach((el, idx) => {
        el.setAttribute('aria-selected', idx === activeIdx ? 'true' : 'false');
        if (idx === activeIdx) el.scrollIntoView({ block: 'nearest' });
      });
    }

    function open() {
      input.placeholder = t('palette_placeholder');
      hint.textContent = t('palette_hint');
      overlay.hidden = false;
      input.value = '';
      render('');
      requestAnimationFrame(() => input.focus());
    }

    function close() {
      overlay.hidden = true;
      list.replaceChildren();
    }

    function toggle() {
      if (overlay.hidden) open();
      else close();
    }

    input.addEventListener('input', () => render(input.value));
    input.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        close();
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
        close();
        if (chosen) chosen.run();
        else if (q) openAiWithPrompt(q);
      }
    });

    overlay.addEventListener('click', (e) => {
      if (e.target === overlay) close();
    });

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

    function close() {
      body.querySelectorAll('video, audio').forEach((m) => {
        try { m.pause(); m.removeAttribute('src'); } catch (e) {}
      });
      body.replaceChildren();
      overlay.hidden = true;
    }

    function resolveSafePreviewUrl(rawUrl, fallbackPath) {
      const candidate = rawUrl || (window.TauriBridge?.convertFileSrc ? window.TauriBridge.convertFileSrc(fallbackPath) : '');
      if (!candidate || typeof candidate !== 'string') return '';
      try {
        const parsed = new URL(candidate, window.location.href);
        if (['asset:', 'blob:', 'https:', 'http:'].includes(parsed.protocol)) {
          return parsed.href;
        }
      } catch (e) {}
      return '';
    }

    async function preview(fileInfo) {
      if (!fileInfo || !fileInfo.path) return;
      const path = String(fileInfo.path);
      const name = fileInfo.name || path.split(/[\\/]/).pop() || path;
      const ext = (name.split('.').pop() || '').toLowerCase();
      title.textContent = `${t('quicklook_title')} - ${name}`;
      body.replaceChildren();
      overlay.hidden = false;

      if (['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg', 'bmp'].includes(ext)) {
        const src = resolveSafePreviewUrl(fileInfo.url, path);
        if (!src) {
          const msg = document.createElement('div');
          msg.className = 'spark-cmd-empty';
          msg.textContent = t('quicklook_unsupported');
          body.append(msg);
          return;
        }
        const img = document.createElement('img');
        img.alt = name;
        img.src = src;
        body.append(img);
      } else if (['mp4', 'webm', 'ogg', 'mov'].includes(ext)) {
        const src = resolveSafePreviewUrl(fileInfo.url, path);
        if (!src) {
          const msg = document.createElement('div');
          msg.className = 'spark-cmd-empty';
          msg.textContent = t('quicklook_unsupported');
          body.append(msg);
          return;
        }
        const vid = document.createElement('video');
        vid.controls = true;
        vid.src = src;
        body.append(vid);
      } else if (ext === 'pdf') {
        const src = resolveSafePreviewUrl(fileInfo.url, path);
        if (!src) {
          const msg = document.createElement('div');
          msg.className = 'spark-cmd-empty';
          msg.textContent = t('quicklook_unsupported');
          body.append(msg);
          return;
        }
        const frame = document.createElement('iframe');
        frame.title = name;
        frame.setAttribute('sandbox', 'allow-same-origin');
        frame.src = src;
        body.append(frame);
      } else if (['txt', 'md', 'json', 'js', 'ts', 'py', 'rs', 'sh', 'css', 'html', 'xml', 'toml', 'yaml', 'yml', 'log', 'csv'].includes(ext)) {
        const pre = document.createElement('pre');
        pre.className = 'spark-ql-text';
        const content = (typeof fileInfo.content === 'string')
          ? fileInfo.content
          : await safeInvoke('read_text_file', { path });
        pre.textContent = (typeof content === 'string') ? content.slice(0, 60000) : t('quicklook_unsupported');
        body.append(pre);
      } else {
        const msg = document.createElement('div');
        msg.className = 'spark-cmd-empty';
        msg.textContent = t('quicklook_unsupported');
        body.append(msg);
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
        const selected = document.querySelector('#win-files .files-item-card.selected[data-path], #win-files .file-item.selected[data-path], #win-files [aria-selected="true"][data-path]');
        if (selected && selected.getAttribute('data-path')) {
          e.preventDefault();
          preview({
            path: selected.getAttribute('data-path'),
            name: selected.getAttribute('data-name') || selected.textContent.trim()
          });
        }
      }
    });

    window.AnkoraQuickLook = { preview, close };
  }

  // 3. Gelismis Dinamik Ada
  function initDynamicIsland() {
    const bar = document.createElement('div');
    bar.id = 'spark-island-bar';
    bar.className = 'spark-island-bar';
    bar.setAttribute('aria-label', 'Dinamik Ada');

    const privacyDot = document.createElement('span');
    privacyDot.className = 'spark-privacy-dot';
    privacyDot.hidden = true;
    privacyDot.title = t('island_privacy_mic');

    const dndBtn = document.createElement('button');
    dndBtn.type = 'button';
    dndBtn.className = 'spark-pill-btn';
    let dndOn = false;
    try { dndOn = localStorage.getItem(DND_KEY) === '1'; } catch (e) {}

    function syncDnd() {
      dndBtn.setAttribute('aria-pressed', dndOn ? 'true' : 'false');
      dndBtn.textContent = dndOn ? `${t('island_dnd')}: ${t('island_dnd_on')}` : t('island_dnd');
      document.body.dataset.dnd = dndOn ? '1' : '0';
    }
    syncDnd();
    dndBtn.addEventListener('click', () => {
      dndOn = !dndOn;
      try { localStorage.setItem(DND_KEY, dndOn ? '1' : '0'); } catch (e) {}
      syncDnd();
    });

    const btLabel = document.createElement('span');
    btLabel.hidden = true;

    const prog = document.createElement('span');
    prog.className = 'spark-progress';
    prog.hidden = true;
    const progFill = document.createElement('span');
    prog.append(progFill);

    const dropBtn = document.createElement('button');
    dropBtn.type = 'button';
    dropBtn.className = 'spark-pill-btn';
    let droppedFiles = [];
    try {
      const saved = JSON.parse(localStorage.getItem(DROP_KEY) || '[]');
      if (Array.isArray(saved)) droppedFiles = saved.slice(-12);
    } catch (e) {}

    function syncDrop() {
      dropBtn.textContent = droppedFiles.length
        ? `${t('island_drop')} (${droppedFiles.length})`
        : t('island_drop');
    }
    syncDrop();

    dropBtn.addEventListener('click', () => {
      if (!droppedFiles.length) {
        toast(t('island_drop_empty'));
        return;
      }
      toast(droppedFiles.join(', '));
    });

    bar.addEventListener('dragover', (e) => {
      e.preventDefault();
      bar.dataset.dropActive = 'true';
    });
    bar.addEventListener('dragleave', () => {
      delete bar.dataset.dropActive;
    });
    bar.addEventListener('drop', (e) => {
      e.preventDefault();
      delete bar.dataset.dropActive;
      const files = Array.from(e.dataTransfer?.files || []).map((f) => f.name).filter(Boolean);
      const uri = e.dataTransfer?.getData('text/plain');
      const incoming = files.length ? files : (uri ? [uri.split(/[\\/]/).pop()] : []);
      if (incoming.length) {
        droppedFiles = Array.from(new Set([...droppedFiles, ...incoming])).slice(-12);
        try { localStorage.setItem(DROP_KEY, JSON.stringify(droppedFiles)); } catch (e2) {}
        syncDrop();
      }
    });

    const cmdBtn = document.createElement('button');
    cmdBtn.type = 'button';
    cmdBtn.className = 'spark-pill-btn';
    cmdBtn.textContent = 'Spark';
    cmdBtn.title = 'Alt+Space';
    cmdBtn.addEventListener('click', () => window.AnkoraCommandPalette?.toggle());

    bar.append(privacyDot, dndBtn, btLabel, prog, dropBtn, cmdBtn);
    document.body.append(bar);

    window.addEventListener('ankora:lang-changed', () => {
      syncDnd();
      syncDrop();
    });

    window.AnkoraIsland = {
      toggleDnd: () => dndBtn.click(),
      setPrivacy: (active, kind) => {
        privacyDot.hidden = !active;
        privacyDot.title = kind === 'screen' ? t('island_privacy_rec') : t('island_privacy_mic');
      },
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
      }
    };
  }

  // 4. Snap Layouts + Super + Ok
  function applySnap(win, zone) {
    if (!win) return;
    const sw = window.innerWidth;
    const sh = window.innerHeight - 44;
    const top = 0;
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
    pop.setAttribute('aria-label', t('snap_title'));
    let targetWin = null;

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
    zones.forEach(([key, label, i18nKey]) => {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'spark-snap-btn';
      btn.textContent = label;
      btn.title = t(i18nKey);
      btn.setAttribute('aria-label', t(i18nKey));
      btn.addEventListener('click', () => {
        applySnap(targetWin || getActiveWindowEl(), key);
        pop.hidden = true;
      });
      pop.append(btn);
    });
    document.body.append(pop);

    function openSnapPopover(maxBtn) {
      if (!maxBtn) return;
      targetWin = maxBtn.closest('.window, .app-window');
      const rect = maxBtn.getBoundingClientRect();
      pop.style.left = `${Math.max(8, Math.min(window.innerWidth - 160, rect.left - 110))}px`;
      pop.style.top = `${rect.bottom + 6}px`;
      pop.hidden = false;
    }

    const MAX_BTN_SELECTOR = '.ctrl-btn.max, .win-btn-max, .btn-maximize, [data-action="maximize"]';
    document.addEventListener('mouseover', (e) => {
      const maxBtn = e.target.closest?.(MAX_BTN_SELECTOR);
      if (maxBtn) openSnapPopover(maxBtn);
    });
    document.addEventListener('focusin', (e) => {
      const maxBtn = e.target.closest?.(MAX_BTN_SELECTOR);
      if (maxBtn) openSnapPopover(maxBtn);
    });

    document.addEventListener('click', (e) => {
      if (!pop.hidden && !pop.contains(e.target)) pop.hidden = true;
    });

    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && !pop.hidden) {
        e.preventDefault();
        pop.hidden = true;
        return;
      }
      if (!e.metaKey || isEditableTarget(e.target)) return;
      const active = getActiveWindowEl();
      if (!active) return;
      if (e.key === 'ArrowLeft') { e.preventDefault(); applySnap(active, 'left'); }
      else if (e.key === 'ArrowRight') { e.preventDefault(); applySnap(active, 'right'); }
      else if (e.key === 'ArrowUp') { e.preventDefault(); applySnap(active, 'max'); }
      else if (e.key === 'ArrowDown') { e.preventDefault(); applySnap(active, 'bottom'); }
      else if (e.shiftKey && (e.key === 'F' || e.key === 'f')) { e.preventDefault(); applySnap(active, 'focus'); }
    });
  }

  // 5. Acik pencere dugmelerine sag tikla sabitleme
  function initTaskbarContextPin() {
    document.addEventListener('contextmenu', (e) => {
      const item = e.target.closest?.('[data-window-id], .taskbar-item[data-app-id], .dock-item[data-app-id]');
      if (!item) return;
      const id = item.getAttribute('data-app-id') || item.getAttribute('data-window-id');
      if (!id) return;
      const name = item.getAttribute('title') || item.textContent.trim() || id;
      if (window.AppPinManager && typeof window.AppPinManager.togglePin === 'function') {
        e.preventDefault();
        window.AppPinManager.togglePin(id);
      } else if (typeof window.TaskbarPinManager?.toggleTaskbarPin === 'function') {
        e.preventDefault();
        window.TaskbarPinManager.toggleTaskbarPin({ id, name, exec: id });
      }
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

    const card = document.createElement('div');
    card.className = 'spark-oobe-card';
    const h2 = document.createElement('h2');
    const sub = document.createElement('p');
    sub.className = 'spark-oobe-sub';

    let chosen = 'windows';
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
      overlay.hidden = true;
    });

    foot.append(langGroup, applyBtn);
    card.append(h2, sub, grid, foot);
    overlay.append(card);
    document.body.append(overlay);

    function syncTexts() {
      h2.textContent = t('oobe_layout_title');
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

    syncTexts();
    window.addEventListener('ankora:lang-changed', syncTexts);

    overlay.addEventListener('click', (e) => {
      if (e.target === overlay) overlay.hidden = true;
    });
    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && !overlay.hidden) {
        e.preventDefault();
        overlay.hidden = true;
      }
    });

    window.AnkoraSparkOobe = {
      open: () => {
        syncTexts();
        overlay.hidden = false;
      },
      close: () => {
        overlay.hidden = true;
      }
    };
  }

  function boot() {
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
