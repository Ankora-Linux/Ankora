// Ayaz DE Modulu: modern-oobe.js
// Sade, neonsuz, gercek Ankora logolu ve gercek sistem ikonlu kurulum sihirbazi.
// Guvenli DOM dugumleriyle (sifir innerHTML), CSP uyumlu, tembel (lazy) olusturma ile bosta 0 RAM yuku.
(() => {
  'use strict';

  const FACES = [
    { id: 'default', name: 'Arduvaz', sub: 'Sade ve dengeli', color: '#334e68' },
    { id: '2', name: 'Bakır', sub: 'Sıcak taş ve bakır', color: '#7a4b2a' },
    { id: '3', name: 'Bostan', sub: 'Adaçayı ve doğal yeşil', color: '#2e5a44' },
    { id: '8', name: 'Cıvata', sub: 'Kompakt geliştirici', color: '#374151' },
    { id: '5', name: 'Kıyı', sub: 'Sol dikey raf düzeni', color: '#2a5c66' }
  ];

  const SVG_NS = 'http://www.w3.org/2000/svg';

  const ICON_FALLBACKS = {
    'ico-check': [{ tag: 'polyline', points: '20 6 9 17 4 12' }],
    'ico-bulb': [
      { d: 'M9 18h6M10 22h4' },
      { d: 'M12 2a6 6 0 0 0-3.6 10.8c.7.5 1 1.2 1.1 1.9l.1.6h4.8l.1-.7c.1-.7.4-1.4 1.1-1.9A6 6 0 0 0 12 2z' }
    ],
    'ico-zap': [{ d: 'M3 12h3.5l2.5 6.5 4.5-13 2.5 6.5H21' }],
    'ico-eye': [
      { d: 'M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z' },
      { tag: 'circle', cx: '12', cy: '12', r: '3' }
    ]
  };

  function createSvg(paths) {
    const svg = document.createElementNS(SVG_NS, 'svg');
    svg.setAttribute('viewBox', '0 0 24 24');
    svg.setAttribute('aria-hidden', 'true');
    svg.setAttribute('class', 'oobe-ico');
    paths.forEach((def) => {
      const node = document.createElementNS(SVG_NS, def.tag || 'path');
      Object.keys(def).forEach((k) => {
        if (k !== 'tag') node.setAttribute(k, def[k]);
      });
      svg.appendChild(node);
    });
    return svg;
  }

  function createSpriteIcon(symbolId) {
    if (document.getElementById(symbolId)) {
      const svg = document.createElementNS(SVG_NS, 'svg');
      svg.setAttribute('viewBox', '0 0 24 24');
      svg.setAttribute('aria-hidden', 'true');
      svg.setAttribute('class', 'glyph oobe-ico');
      const use = document.createElementNS(SVG_NS, 'use');
      use.setAttribute('href', `#${symbolId}`);
      svg.appendChild(use);
      return svg;
    }
    return createSvg(ICON_FALLBACKS[symbolId] || [{ d: 'M12 12h.01' }]);
  }

  function createThemeIcon(isDark) {
    if (isDark) {
      return createSvg([
        { tag: 'circle', cx: '12', cy: '12', r: '5' },
        { tag: 'line', x1: '12', y1: '1', x2: '12', y2: '3' },
        { tag: 'line', x1: '12', y1: '21', x2: '12', y2: '23' },
        { tag: 'line', x1: '4.22', y1: '4.22', x2: '5.64', y2: '5.64' },
        { tag: 'line', x1: '18.36', y1: '18.36', x2: '19.78', y2: '19.78' },
        { tag: 'line', x1: '1', y1: '12', x2: '3', y2: '12' },
        { tag: 'line', x1: '21', y1: '12', x2: '23', y2: '12' },
        { tag: 'line', x1: '4.22', y1: '19.78', x2: '5.64', y2: '18.36' },
        { tag: 'line', x1: '18.36', y1: '5.64', x2: '19.78', y2: '4.22' }
      ]);
    }
    return createSvg([{ d: 'M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z' }]);
  }

  function createLogoImg(cls, size) {
    const img = document.createElement('img');
    img.className = cls;
    img.src = 'logo.png';
    img.width = size;
    img.height = size;
    img.alt = '';
    img.setAttribute('aria-hidden', 'true');
    img.addEventListener('error', () => {
      if (img.dataset.fallbackTried !== '1') {
        img.dataset.fallbackTried = '1';
        img.src = 'logo.svg';
      }
    });
    return img;
  }

  function el(tag, cls, text) {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    if (typeof text === 'string') node.textContent = text;
    return node;
  }

  const AnkoraModernOobe = {
    _root: null,
    _step: 1,
    _totalSteps: 4,
    _mode: 'install',
    _selectedFace: 'default',
    _isDark: false,
    _prefs: {
      nightLight: false,
      ecoRam: false,
      reducedMotion: false
    },
    _refs: {},
    _keyHandler: null,

    init() {
      this._syncFromEnvironment();
      this._injectLaunchers();

      const params = new URLSearchParams(window.location.search);
      if (params.get('oobe') === '1') {
        this.open(1);
      }
    },

    _syncFromEnvironment() {
      const bodyFace = (document.body && document.body.getAttribute('data-face')) || 'default';
      this._selectedFace = FACES.some((f) => f.id === bodyFace) ? bodyFace : 'default';
      this._isDark = Boolean(
        document.body &&
        (document.body.classList.contains('theme-dark') ||
          document.body.classList.contains('theme-bakir') ||
          document.body.classList.contains('theme-classic-dark'))
      );
      this._prefs.ecoRam = Boolean(document.body && document.body.classList.contains('eco-ram-mode'));
      this._prefs.nightLight = Boolean(document.body && document.body.classList.contains('night-light-active'));
      const savedMotion = window.SafeStorage ? window.SafeStorage.getItem('ankora_reduced_motion') : null;
      this._prefs.reducedMotion = savedMotion === 'true';
    },

    _injectLaunchers() {
      const welcomeTopbar = document.querySelector('#win-welcome .wslide-topbar');
      if (welcomeTopbar && !document.getElementById('btn-open-modern-oobe')) {
        const btn = el('button', 'oobe-launcher-btn');
        btn.id = 'btn-open-modern-oobe';
        btn.type = 'button';
        btn.title = 'Tam ekran modern kurulum ve ilk açılış sihirbazını aç';
        btn.append(createLogoImg('oobe-launcher-logo', 16), el('span', '', 'Modern Kurulum'));
        btn.addEventListener('click', () => this.open(1));
        welcomeTopbar.appendChild(btn);
      }
    },

    _buildDom() {
      if (this._root) return this._root;

      const root = el('div', 'ankora-modern-oobe');
      root.id = 'ankora-modern-oobe';
      root.setAttribute('role', 'dialog');
      root.setAttribute('aria-modal', 'true');
      root.setAttribute('aria-labelledby', 'oobe-heading-step-1');

      const dialog = el('section', 'oobe-dialog');

      const progress = el('div', 'oobe-progress');
      progress.setAttribute('role', 'progressbar');
      progress.setAttribute('aria-valuemin', '1');
      progress.setAttribute('aria-valuemax', String(this._totalSteps));
      progress.setAttribute('aria-valuenow', '1');
      progress.setAttribute('aria-label', 'Kurulum ilerlemesi');
      const progressFill = el('div', 'oobe-progress-fill');
      progress.appendChild(progressFill);

      // Ust bar
      const topbar = el('header', 'oobe-topbar');
      const btnBack = el('button', 'oobe-btn-back');
      btnBack.type = 'button';
      btnBack.disabled = true;
      btnBack.append(
        createSvg([{ d: 'M15 18l-6-6 6-6' }]),
        el('span', '', 'Geri')
      );
      btnBack.addEventListener('click', () => this._prevStep());

      const topRight = el('div', 'oobe-topbar-right');
      const btnTheme = el('button', 'oobe-btn-ghost');
      btnTheme.type = 'button';
      btnTheme.setAttribute('aria-label', 'Aydınlık veya koyu moda geç');
      const themeIconSlot = el('span', 'oobe-theme-ico-slot');
      themeIconSlot.appendChild(createThemeIcon(this._isDark));
      const themeLabel = el('span', '', this._isDark ? 'Açık Mod' : 'Koyu Mod');
      btnTheme.append(themeIconSlot, themeLabel);
      btnTheme.addEventListener('click', () => this._toggleTheme());

      const btnClose = el('button', 'oobe-btn-ghost');
      btnClose.type = 'button';
      btnClose.setAttribute('aria-label', 'Kurulum sihirbazını kapat');
      btnClose.append(
        createSvg([
          { tag: 'line', x1: '18', y1: '6', x2: '6', y2: '18' },
          { tag: 'line', x1: '6', y1: '6', x2: '18', y2: '18' }
        ]),
        el('span', '', 'Kapat')
      );
      btnClose.addEventListener('click', () => this.close());

      topRight.append(btnTheme, btnClose);
      topbar.append(btnBack, topRight);

      // Govde
      const body = el('div', 'oobe-body');
      const step1 = this._buildStep1();
      const step2 = this._buildStep2();
      const step3 = this._buildStep3();
      const step4 = this._buildStep4();
      body.append(step1, step2, step3, step4);

      // Alt bar
      const footer = el('footer', 'oobe-footer');
      const meta = el('span', 'oobe-meta', 'Adım 1 / 4 · Ankora Linux 5.2');
      const btnNext = el('button', 'oobe-btn-primary');
      btnNext.type = 'button';
      const nextLabel = el('span', '', 'İleri');
      btnNext.append(nextLabel, createSvg([{ d: 'M9 18l6-6-6-6' }]));
      btnNext.addEventListener('click', () => this._nextStep());

      footer.append(meta, btnNext);
      dialog.append(progress, topbar, body, footer);
      root.appendChild(dialog);
      document.body.appendChild(root);

      this._root = root;
      this._refs = {
        progress,
        progressFill,
        btnBack,
        btnNext,
        nextLabel,
        themeLabel,
        themeIconSlot,
        meta,
        steps: [step1, step2, step3, step4]
      };

      return root;
    },

    _makeBrandLockup() {
      const wrap = el('div', 'oobe-brand');
      wrap.append(
        createLogoImg('oobe-brand-icon', 38),
        el('span', 'oobe-brand-name', 'Ankora Linux')
      );
      return wrap;
    },

    _updateThemeButton() {
      if (this._refs.themeLabel) {
        this._refs.themeLabel.textContent = this._isDark ? 'Açık Mod' : 'Koyu Mod';
      }
      if (this._refs.themeIconSlot) {
        while (this._refs.themeIconSlot.firstChild) {
          this._refs.themeIconSlot.removeChild(this._refs.themeIconSlot.firstChild);
        }
        this._refs.themeIconSlot.appendChild(createThemeIcon(this._isDark));
      }
    },

    _buildStep1() {
      const step = el('div', 'oobe-step is-active');
      step.dataset.step = '1';

      const split = el('div', 'oobe-split');
      const left = el('div', 'oobe-left');
      const title = el('h1', 'oobe-title', "Ankora Linux 5.2'yi kullanmaya başla");
      title.id = 'oobe-heading-step-1';
      const p1 = el(
        'p',
        'oobe-copy',
        "En yüksek hız ve kalıcı ayarlar için Ankora Linux'u dahili diske kurabilirsin. İstersen daha sonra masaüstünden de kurulum başlatabilirsin."
      );
      const p2 = el(
        'p',
        'oobe-copy',
        'Kuruluma henüz hazır değilsen USB bellek üzerinden canlı dene. Mevcut işletim sistemine ve verilerine dokunulmaz.'
      );
      left.append(this._makeBrandLockup(), title, p1, p2);

      const right = el('div', 'oobe-right');
      right.setAttribute('role', 'radiogroup');
      right.setAttribute('aria-label', 'Başlangıç yöntemi');

      const cardInstall = this._makeChoiceCard(
        'install',
        "Ankora Linux'u diske kur",
        'Calamares ile GPT/UEFI ve Btrfs bölümlemesini hazırla',
        'icons/linux/installer.svg',
        true
      );
      const cardLive = this._makeChoiceCard(
        'live',
        'Önce canlı dene',
        "Diski değiştirmeden AyazDE masaüstünü USB'den çalıştır",
        'icons/linux/apps.svg',
        false
      );

      this._bindRadioGroup([cardInstall, cardLive], (selected) => {
        this._mode = selected.dataset.value;
      });

      right.append(cardInstall, cardLive);
      split.append(left, right);
      step.appendChild(split);
      return step;
    },

    _makeChoiceCard(value, titleText, descText, iconSrc, checked) {
      const btn = el('button', 'oobe-choice-card');
      btn.type = 'button';
      btn.setAttribute('role', 'radio');
      btn.setAttribute('aria-checked', String(checked));
      btn.dataset.value = value;

      const icoWrap = el('span', 'oobe-choice-icon');
      icoWrap.setAttribute('aria-hidden', 'true');
      const img = document.createElement('img');
      img.className = 'oobe-choice-img';
      img.src = iconSrc;
      img.width = 36;
      img.height = 36;
      img.alt = '';
      icoWrap.appendChild(img);

      const textWrap = el('span', 'oobe-choice-text');
      textWrap.append(
        el('span', 'oobe-choice-title', titleText),
        el('span', 'oobe-choice-desc', descText)
      );

      const checkWrap = el('span', 'oobe-choice-check');
      checkWrap.setAttribute('aria-hidden', 'true');
      checkWrap.appendChild(createSpriteIcon('ico-check'));

      btn.append(icoWrap, textWrap, checkWrap);
      return btn;
    },

    _buildStep2() {
      const step = el('div', 'oobe-step');
      step.dataset.step = '2';

      const split = el('div', 'oobe-split');
      const left = el('div', 'oobe-left');
      left.append(
        this._makeBrandLockup(),
        el('h2', 'oobe-title', 'Masaüstü yüzünü seç'),
        el(
          'p',
          'oobe-copy',
          "Seçtiğin yüz ve renk modu AyazDE masaüstüne anında uygulanır. İstediğin zaman Ayarlar'dan değiştirebilirsin."
        )
      );

      const right = el('div', 'oobe-right');
      const grid = el('div', 'oobe-face-grid');
      grid.setAttribute('role', 'radiogroup');
      grid.setAttribute('aria-label', 'Masaüstü yüzleri');

      const buttons = FACES.map((face) => {
        const btn = el('button', 'oobe-face-btn');
        btn.type = 'button';
        btn.setAttribute('role', 'radio');
        btn.setAttribute('aria-checked', String(face.id === this._selectedFace));
        btn.dataset.value = face.id;

        const dot = el('span', 'oobe-face-dot');
        dot.style.backgroundColor = face.color;
        dot.setAttribute('aria-hidden', 'true');

        const meta = el('span', 'oobe-face-meta');
        meta.append(
          el('span', 'oobe-face-name', face.name),
          el('span', 'oobe-face-sub', face.sub)
        );

        btn.append(dot, meta);
        return btn;
      });

      this._bindRadioGroup(buttons, (selected) => {
        this._selectedFace = selected.dataset.value;
        if (window.FaceManager && typeof window.FaceManager.setFace === 'function') {
          window.FaceManager.setFace(this._selectedFace, true);
        } else if (document.body) {
          document.body.setAttribute('data-face', this._selectedFace);
        }
        this._syncFromEnvironment();
        this._updateThemeButton();
      });

      buttons.forEach((b) => grid.appendChild(b));
      right.appendChild(grid);
      split.append(left, right);
      step.appendChild(split);
      this._faceButtons = buttons;
      return step;
    },

    _buildStep3() {
      const step = el('div', 'oobe-step');
      step.dataset.step = '3';

      const split = el('div', 'oobe-split');
      const left = el('div', 'oobe-left');
      left.append(
        this._makeBrandLockup(),
        el('h2', 'oobe-title', 'Konfor ve performans'),
        el(
          'p',
          'oobe-copy',
          'Donanımına göre göz konforunu ve bellek tasarrufunu şimdi açabilirsin. Tüm ayarlar sistemini yormadan anında işlenir.'
        )
      );

      const right = el('div', 'oobe-right');
      right.append(
        this._makePrefRow(
          'ico-bulb',
          'Gece Işığı',
          'Akşam saatlerinde sıcak ekran tonu ile göz yorgunluğunu azalt',
          this._prefs.nightLight,
          (on) => {
            this._prefs.nightLight = on;
            const qsBtn = document.getElementById('qs-nightlight-toggle');
            const isCurrentlyOn = document.body && document.body.classList.contains('night-light-active');
            if (qsBtn && isCurrentlyOn !== on) {
              qsBtn.click();
            } else if (document.body) {
              document.body.classList.toggle('night-light-active', on);
            }
          }
        ),
        this._makePrefRow(
          'ico-zap',
          'Düşük RAM Eko Modu',
          '2 GB ve 4 GB RAM cihazlarda bulanıklığı kapatıp belleği korur',
          this._prefs.ecoRam,
          (on) => {
            this._prefs.ecoRam = on;
            if (window.MemoryManager && typeof window.MemoryManager.setEcoMode === 'function') {
              window.MemoryManager.setEcoMode(on, true);
            } else if (document.body) {
              document.body.classList.toggle('eco-ram-mode', on);
            }
          }
        ),
        this._makePrefRow(
          'ico-eye',
          'Hareketi Azalt',
          'Pencere ve panel geçişlerini sadeleştirir',
          this._prefs.reducedMotion,
          (on) => {
            this._prefs.reducedMotion = on;
            if (document.body) document.body.classList.toggle('reduced-motion', on);
            if (window.SafeStorage) window.SafeStorage.setItem('ankora_reduced_motion', String(on));
          }
        )
      );

      split.append(left, right);
      step.appendChild(split);
      return step;
    },

    _makePrefRow(iconId, titleText, descText, initial, onChange) {
      const row = el('div', 'oobe-pref-row');
      const lead = el('div', 'oobe-pref-lead');
      const ico = el('span', 'oobe-pref-icon');
      ico.setAttribute('aria-hidden', 'true');
      ico.appendChild(createSpriteIcon(iconId));

      const info = el('div', 'oobe-pref-info');
      info.append(
        el('span', 'oobe-pref-title', titleText),
        el('span', 'oobe-pref-desc', descText)
      );
      lead.append(ico, info);

      const sw = el('button', 'oobe-switch');
      sw.type = 'button';
      sw.setAttribute('role', 'switch');
      sw.setAttribute('aria-checked', String(Boolean(initial)));
      sw.setAttribute('aria-label', titleText);
      sw.addEventListener('click', () => {
        const next = sw.getAttribute('aria-checked') !== 'true';
        sw.setAttribute('aria-checked', String(next));
        onChange(next);
      });
      row.append(lead, sw);
      return row;
    },

    _buildStep4() {
      const step = el('div', 'oobe-step');
      step.dataset.step = '4';

      const split = el('div', 'oobe-split');
      const left = el('div', 'oobe-left');
      left.append(
        this._makeBrandLockup(),
        el('h2', 'oobe-title', 'Başlamaya hazırsın'),
        el(
          'p',
          'oobe-copy',
          'Seçimlerin kaydedildi. Kurulumu seçtiysen Calamares kurulum ekranı açılır; canlı denemeyi seçtiysen doğrudan masaüstüne geçersin.'
        )
      );

      const right = el('div', 'oobe-right');
      const summary = el('div', 'oobe-summary');

      this._sumMode = el('span', 'oobe-summary-val', 'Diske Kur');
      this._sumFace = el('span', 'oobe-summary-val', 'Arduvaz');
      this._sumTheme = el('span', 'oobe-summary-val', 'Açık');
      this._sumEco = el('span', 'oobe-summary-val', 'Standart');

      const rows = [
        ['Başlangıç Modu', this._sumMode],
        ['Masaüstü Yüzü', this._sumFace],
        ['Renk Modu', this._sumTheme],
        ['Bellek Profili', this._sumEco]
      ];
      rows.forEach(([k, vNode]) => {
        const r = el('div', 'oobe-summary-row');
        r.append(el('span', 'oobe-summary-key', k), vNode);
        summary.appendChild(r);
      });

      this._statusNote = el('div', 'oobe-status-note', '');
      this._statusNote.setAttribute('role', 'status');

      right.append(summary, this._statusNote);
      split.append(left, right);
      step.appendChild(split);
      return step;
    },

    _bindRadioGroup(items, onSelect) {
      items.forEach((btn, idx) => {
        btn.addEventListener('click', () => {
          items.forEach((i) => i.setAttribute('aria-checked', String(i === btn)));
          onSelect(btn);
        });
        btn.addEventListener('keydown', (e) => {
          if (e.key === 'ArrowDown' || e.key === 'ArrowRight') {
            e.preventDefault();
            const next = items[(idx + 1) % items.length];
            next.focus();
            next.click();
          } else if (e.key === 'ArrowUp' || e.key === 'ArrowLeft') {
            e.preventDefault();
            const prev = items[(idx - 1 + items.length) % items.length];
            prev.focus();
            prev.click();
          }
        });
      });
    },

    _toggleTheme() {
      this._isDark = !this._isDark;
      const targetTheme = this._isDark ? 'theme-dark' : 'theme-light';
      if (window.ThemeManager && typeof window.ThemeManager.setTheme === 'function') {
        window.ThemeManager.setTheme(targetTheme, true);
      } else if (document.body) {
        document.body.classList.toggle('theme-dark', this._isDark);
        document.body.classList.toggle('theme-light', !this._isDark);
        document.body.classList.toggle('is-light-theme', !this._isDark);
      }
      this._updateThemeButton();
      this._updateSummary();
    },

    _updateSummary() {
      if (!this._sumMode) return;
      const faceObj = FACES.find((f) => f.id === this._selectedFace) || FACES[0];
      this._sumMode.textContent = this._mode === 'install' ? 'Diske Kur (Calamares)' : 'USB Canlı Oturum';
      this._sumFace.textContent = faceObj.name;
      this._sumTheme.textContent = this._isDark ? 'Koyu' : 'Açık';
      this._sumEco.textContent = this._prefs.ecoRam ? 'Eko RAM (600 MB altı)' : 'Standart';
    },

    _renderStep() {
      if (!this._refs.steps) return;
      this._refs.steps.forEach((s) => {
        s.classList.toggle('is-active', Number(s.dataset.step) === this._step);
      });
      const pct = Math.round((this._step / this._totalSteps) * 100);
      this._refs.progressFill.style.width = `${pct}%`;
      this._refs.progress.setAttribute('aria-valuenow', String(this._step));
      this._refs.btnBack.disabled = this._step === 1;
      this._refs.meta.textContent = `Adım ${this._step} / ${this._totalSteps} · Ankora Linux 5.2`;
      this._refs.nextLabel.textContent =
        this._step === this._totalSteps
          ? (this._mode === 'install' ? 'Kurulumu Başlat' : 'Masaüstüne Geç')
          : 'İleri';

      if (this._step === this._totalSteps) {
        this._updateSummary();
      }
    },

    _prevStep() {
      if (this._step > 1) {
        this._step -= 1;
        this._renderStep();
      }
    },

    async _nextStep() {
      if (this._step < this._totalSteps) {
        this._step += 1;
        this._renderStep();
        return;
      }

      if (window.SafeStorage) {
        window.SafeStorage.setItem('ankora_oobe_completed', 'true');
      }

      if (this._mode === 'install') {
        if (window.TauriBridge && typeof window.TauriBridge.invoke === 'function') {
          this._statusNote.textContent = 'Calamares kurulum aracı başlatılıyor...';
          try {
            await window.TauriBridge.invoke('launch_calamares_installer', {});
            this.close();
            return;
          } catch (_) {
            try {
              await window.TauriBridge.invoke('launch_application', { exec: 'ankora-calamares-launch' });
              this.close();
              return;
            } catch (__) {
              this._statusNote.textContent = 'Calamares yalnızca canlı Ankora Linux oturumunda başlatılabilir.';
              return;
            }
          }
        }
        this._statusNote.textContent = 'Calamares başlatma komutu hazır (canlı Linux oturumu bekleniyor).';
        return;
      }

      this.close();
    },

    open(startStep = 1) {
      this._syncFromEnvironment();
      this._buildDom();
      this._step = Math.max(1, Math.min(this._totalSteps, Number(startStep) || 1));
      if (this._faceButtons) {
        this._faceButtons.forEach((b) => {
          b.setAttribute('aria-checked', String(b.dataset.value === this._selectedFace));
        });
      }
      this._updateThemeButton();
      this._renderStep();
      this._root.classList.add('is-open');

      if (!this._keyHandler) {
        this._keyHandler = (e) => {
          if (e.key === 'Escape' && this.isOpen()) {
            this.close();
          }
        };
        document.addEventListener('keydown', this._keyHandler);
      }

      requestAnimationFrame(() => {
        if (this._refs.btnNext) this._refs.btnNext.focus();
      });
    },

    close() {
      if (this._root) {
        this._root.classList.remove('is-open');
      }
      if (this._keyHandler) {
        document.removeEventListener('keydown', this._keyHandler);
        this._keyHandler = null;
      }
    },

    isOpen() {
      return Boolean(this._root && this._root.classList.contains('is-open'));
    }
  };

  window.AnkoraModernOobe = AnkoraModernOobe;

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', () => AnkoraModernOobe.init(), { once: true });
  } else {
    AnkoraModernOobe.init();
  }
})();
