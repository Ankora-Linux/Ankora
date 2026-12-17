// Ayaz DE Modülü: guide.js
// Etkileşimli Sistem Yardımcı Rehberi: İlk 5 Dakika, Windows'tan Geçiş,
// Klavye Kısayolları, Hızlı Sorun Giderme ve Okul/Akıllı Tahta İpuçları.
(() => {
  'use strict';

  const STORAGE_KEY = 'ankora_guide_checklist_v1';

  const FIRST_FIVE_STEPS = [
    {
      id: 'face',
      title: 'Masaüstü yüzünü seç',
      desc: 'Bostan, Bakır, Cıvata veya Arduvaz görünümlerinden gözüne en rahat geleni seç.',
      btnLabel: 'Görünüme Git',
      action: () => GuideManager.openSettingsPane('pane-set-theme')
    },
    {
      id: 'apps',
      title: 'Gerekli uygulamaları kur',
      desc: 'Yazılım Merkezi üzerinden tarayıcı, ofis, medya veya WebApp uygulamalarını tek tıkla yükle.',
      btnLabel: 'Mağazayı Aç',
      action: () => typeof WindowManager !== 'undefined' && WindowManager.open('win-store')
    },
    {
      id: 'update',
      title: 'Güncellemeleri denetle',
      desc: 'Sistem Güncelleyici ile çekirdek ve masaüstü paketlerinin güncel olduğundan emin ol.',
      btnLabel: 'Güncelleyiciyi Aç',
      action: () => typeof WindowManager !== 'undefined' && WindowManager.open('win-updater')
    },
    {
      id: 'net',
      title: 'Ağ ve okul sertifikasını kontrol et',
      desc: 'Kablosuz ağa bağlan; okul internetindeysen MEB Sertifikasını Mağazadan kur.',
      btnLabel: 'Ağ Ayarları',
      action: () => GuideManager.openSettingsPane('pane-set-network')
    }
  ];

  const WINDOWS_MAPPINGS = [
    {
      win: 'Başlat Menüsü',
      ankora: 'Uygulama Menüsü (Sol Alt)',
      note: 'Super (Windows) tuşuna veya sol alttaki Ankora logosuna basarak tüm uygulamalara ulaşabilirsin.',
      openWin: null
    },
    {
      win: 'Denetim Masası / Ayarlar',
      ankora: 'Sistem Ayarları',
      note: 'Ekran, ses, ağ, donanım/sürücü ve güç yönetimi tek pencerede toplanmıştır.',
      openWin: 'win-settings'
    },
    {
      win: 'C:\\Kullanıcılar\\Ad',
      ankora: '/home/kullanıcı (Ev Klasörü)',
      note: 'Belgeler, İndirilenler ve Masaüstü klasörlerin Dosyalar uygulamasında doğrudan açılır.',
      openWin: 'win-files'
    },
    {
      win: '.exe Kurulum Dosyaları',
      ankora: 'Yazılım Merkezi / WebApp / Bottles',
      note: 'Önce Yazılım Merkezinden kur; Web sitelerini WebApp yap; yalnızca Windows programı lazımsa Bottles/Wine kullan.',
      openWin: 'win-store'
    },
    {
      win: 'Görev Yöneticisi',
      ankora: 'Sistem Monitörü',
      note: 'Çalışan uygulamaları, işlemci ve RAM kullanımını izleyip takılan işlemi sonlandırabilirsin.',
      openWin: 'win-taskmgr'
    },
    {
      win: 'Microsoft Edge / Chrome',
      ankora: 'Brave / Chromium / Firefox ESR',
      note: 'Reklam engelleyicili Brave veya açık kaynak Chromium/Firefox Mağazada hazırdır.',
      openWin: 'win-store'
    }
  ];

  const SHORTCUT_GROUPS = [
    {
      title: 'Masaüstü, Arama & Windows Kısayolları',
      items: [
        { keys: ['Super', 'Ctrl+Space'], desc: 'Uygulama Menüsünü aç / kapat' },
        { keys: ['Alt+Space', 'Super+R'], desc: 'Hızlı Arama / Komut Paleti (Spotlight)' },
        { keys: ['Super+E'], desc: 'Dosya Yöneticisini aç' },
        { keys: ['Super+I'], desc: 'Sistem Ayarlarını aç' },
        { keys: ['Super+V'], desc: 'Pano Geçmişini aç' },
        { keys: ['Super+A'], desc: 'Ankora AI hızlı sohbeti aç' },
        { keys: ['Ctrl+Shift+Esc'], desc: 'Görev Yöneticisini aç' },
        { keys: ['PrintScreen', 'Super+Shift+S'], desc: 'Tam ekran veya seçili alan görüntüsü al' },
        { keys: ['Super+L'], desc: 'Ekranı kilitle' }
      ]
    },
    {
      title: 'Pencere, Döşeme & Geliştirici Çalışma Alanları',
      items: [
        { keys: ['Alt+Tab'], desc: 'Açık pencereler arasında geçiş yap' },
        { keys: ['Alt+F4'], desc: 'Aktif pencereyi kapat' },
        { keys: ['Ctrl+Alt+T', 'Super+Enter'], desc: 'Uçbirim (Terminal) penceresini aç' },
        { keys: ['Super+D'], desc: 'Tüm pencereleri küçültüp masaüstünü göster' },
        { keys: ['Super+Sol/Sağ/Yukarı'], desc: 'Pencereyi sola, sağa yasla veya büyüt' },
        { keys: ['Super+Alt+Oklar'], desc: 'Çeyrek ekran döşeme (geliştirici düzeni)' },
        { keys: ['Super+1..4', 'Super+Shift+1..4'], desc: 'Çalışma alanına geç veya pencereyi taşı' }
      ]
    }
  ];

  const TROUBLESHOOT_ITEMS = [
    {
      id: 'wifi',
      label: 'Wi-Fi bağlanmıyor',
      steps: [
        'Sistem Ayarları > Ağ sekmesinden kablosuz kartın açık olduğunu kontrol et.',
        'Eksik sürücü ihtimaline karşı Ayarlar > Donanım & Sürücü bölümünden donanım taramasını çalıştır.'
      ],
      btnLabel: 'Ağ Ayarlarını Aç',
      action: () => GuideManager.openSettingsPane('pane-set-network')
    },
    {
      id: 'blur',
      label: 'Ekran bulanık / büyük',
      steps: [
        'Sistem Ayarları > Ekran sekmesinde "Önerilen Çözünürlük" düğmesine bas.',
        'Birden fazla ekran varsa yansıtma veya genişletme düzenini buradan seç.'
      ],
      btnLabel: 'Ekran Ayarlarını Aç',
      action: () => GuideManager.openSettingsPane('pane-set-display')
    },
    {
      id: 'audio',
      label: 'Ses gelmiyor',
      steps: [
        'Sistem Ayarları > Ses sekmesinden doğru çıkış aygıtını (Hoparlör / HDMI) seç.',
        'Ses seviyesinin kapalı (mute) olmadığından emin ol.'
      ],
      btnLabel: 'Ses Ayarlarını Aç',
      action: () => GuideManager.openSettingsPane('pane-set-audio')
    },
    {
      id: 'pkg',
      label: 'Uygulama kurulmuyor',
      steps: [
        'Önce Sistem Güncelleyici üzerinden "Paket Listesini Yenile (APT)" düğmesine bas.',
        'Hata sürerse internet bağlantını ve saat/tarih ayarını kontrol et.'
      ],
      btnLabel: 'Güncelleyiciyi Aç',
      action: () => typeof WindowManager !== 'undefined' && WindowManager.open('win-updater')
    },
    {
      id: 'meb',
      label: 'Okul ağında site açılmıyor',
      steps: [
        'MEB hattında güvenlik uyarısı görüyorsan Yazılım Merkezinde "MEB Okul Ağı Sertifikası"nı kur.',
        'Kurulum sonrası açık tarayıcı pencerelerini kapatıp yeniden aç.'
      ],
      btnLabel: 'Mağazada Göster',
      action: () => GuideManager.openStoreSearch('MEB')
    }
  ];

  const SCHOOL_TIPS = [
    {
      title: 'Dokunmatik Sağ Tık',
      desc: 'Akıllı tahtada veya dokunmatik ekranda parmağını 1 saniye basılı tutarsan sağ tık menüsü açılır.',
      btnLabel: null
    },
    {
      title: 'Fatih Kalem 2 & Tahta Kalibrasyonu',
      desc: 'Ekran üzerine çizim için Fatih Kalem 2 kullan; tahta dokunmatiği kayarsa Donanım & Sürücü sekmesinden kontrol et.',
      btnLabel: 'Donanım Sekmesi',
      action: () => GuideManager.openSettingsPane('pane-set-hardware')
    },
    {
      title: 'MEB Okul Ağı Sertifikası',
      desc: 'Okul internetindeki SSL uyarılarını kaldırmak için Yazılım Merkezinden tek tıkla MEB sertifikasını kurabilirsin.',
      btnLabel: 'Sertifikaya Git',
      action: () => GuideManager.openStoreSearch('MEB')
    },
    {
      title: 'Ders Sırasında Ekran Kararmasın',
      desc: 'Sistem Ayarları > Güç Yönetimi altından ekran zaman aşımını "Hiçbir Zaman (Kiosk Modu)" yapabilirsin.',
      btnLabel: 'Güç Ayarları',
      action: () => GuideManager.openSettingsPane('pane-set-power')
    }
  ];

  function el(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = String(text);
    return node;
  }

  const GuideManager = {
    activeTab: 'first5',
    selectedSymptom: 'wifi',
    completedSteps: new Set(),
    _initialized: false,

    loadChecklist() {
      try {
        const raw = (typeof SafeStorage !== 'undefined' ? SafeStorage.getItem(STORAGE_KEY) : localStorage.getItem(STORAGE_KEY));
        if (raw) {
          const arr = JSON.parse(raw);
          if (Array.isArray(arr)) this.completedSteps = new Set(arr);
        }
      } catch (_) {}
    },

    saveChecklist() {
      try {
        const data = JSON.stringify(Array.from(this.completedSteps));
        if (typeof SafeStorage !== 'undefined') SafeStorage.setItem(STORAGE_KEY, data);
        else localStorage.setItem(STORAGE_KEY, data);
      } catch (_) {}
    },

    openSettingsPane(paneId) {
      if (typeof WindowManager !== 'undefined') WindowManager.open('win-settings');
      const btn = document.querySelector(`#win-settings .settings-nav-item[data-pane="${paneId}"]`);
      if (btn) btn.click();
    },

    openStoreSearch(query) {
      if (typeof WindowManager !== 'undefined') WindowManager.open('win-store');
      const searchEl = document.getElementById('store-search');
      if (searchEl && typeof StoreManager !== 'undefined') {
        searchEl.value = query;
        StoreManager.currentCat = 'all';
        StoreManager.render(query);
      }
    },

    init() {
      if (this._initialized) return;
      this._initialized = true;
      this.loadChecklist();

      const navBtns = document.querySelectorAll('#win-guide .guide-nav-btn');
      navBtns.forEach((btn) => {
        btn.addEventListener('click', () => {
          this.activeTab = btn.dataset.guideTab || 'first5';
          navBtns.forEach((b) => b.classList.toggle('active', b === btn));
          this.render();
        });
      });

      this.render();
    },

    render() {
      const body = document.getElementById('guide-main-body');
      if (!body) return;
      body.replaceChildren();

      if (this.activeTab === 'first5') this.renderFirstFive(body);
      else if (this.activeTab === 'windows') this.renderWindows(body);
      else if (this.activeTab === 'shortcuts') this.renderShortcuts(body);
      else if (this.activeTab === 'troubleshoot') this.renderTroubleshoot(body);
      else if (this.activeTab === 'school') this.renderSchool(body);
    },

    renderFirstFive(root) {
      const done = FIRST_FIVE_STEPS.filter((s) => this.completedSteps.has(s.id)).length;
      const total = FIRST_FIVE_STEPS.length;
      const pct = Math.round((done / total) * 100);

      const header = el('div', 'guide-section-head');
      const h = el('h3', 'guide-title', 'İlk 5 Dakikada Hazır Ol');
      const sub = el('p', 'guide-sub', 'Kurulumdan sonraki temel adımları sırayla tamamla. İşaretlediklerin kaydedilir.');
      header.append(h, sub);

      const progWrap = el('div', 'guide-progress-wrap');
      const progMeta = el('div', 'guide-progress-meta');
      progMeta.append(
        el('span', null, `${done}/${total} adım tamamlandı`),
        el('span', null, `%${pct}`)
      );
      const track = el('div', 'guide-progress-track');
      const fill = el('div', 'guide-progress-fill');
      fill.style.width = `${pct}%`;
      track.appendChild(fill);
      progWrap.append(progMeta, track);

      const list = el('div', 'guide-step-list');
      FIRST_FIVE_STEPS.forEach((step, idx) => {
        const isDone = this.completedSteps.has(step.id);
        const card = el('div', `guide-step-card${isDone ? ' is-done' : ''}`);

        const chk = document.createElement('input');
        chk.type = 'checkbox';
        chk.className = 'guide-step-check';
        chk.checked = isDone;
        chk.setAttribute('aria-label', step.title);
        chk.addEventListener('change', () => {
          if (chk.checked) this.completedSteps.add(step.id);
          else this.completedSteps.delete(step.id);
          this.saveChecklist();
          this.renderFirstFive(root);
        });

        const info = el('div', 'guide-step-info');
        info.append(
          el('strong', 'guide-step-title', `${idx + 1}. ${step.title}`),
          el('p', 'guide-step-desc', step.desc)
        );

        const btn = el('button', 'btn-pkg', step.btnLabel);
        btn.type = 'button';
        btn.addEventListener('click', () => {
          this.completedSteps.add(step.id);
          this.saveChecklist();
          step.action();
        });

        card.append(chk, info, btn);
        list.appendChild(card);
      });

      root.replaceChildren(header, progWrap, list);
    },

    renderWindows(root) {
      const header = el('div', 'guide-section-head');
      header.append(
        el('h3', 'guide-title', 'Windows’tan Geçiş Sözlüğü'),
        el('p', 'guide-sub', 'Alışık olduğun Windows özelliklerinin Ankora Linux’taki karşılıkları.')
      );

      const search = document.createElement('input');
      search.type = 'search';
      search.className = 'guide-search';
      search.placeholder = 'Ara: örn. Başlat, .exe, C:, Denetim Masası...';
      search.setAttribute('aria-label', 'Windows eşleştirmesi ara');

      const grid = el('div', 'guide-map-grid');

      const drawRows = (q) => {
        grid.replaceChildren();
        const needle = (q || '').trim().toLocaleLowerCase('tr');
        const rows = WINDOWS_MAPPINGS.filter((m) =>
          !needle ||
          m.win.toLocaleLowerCase('tr').includes(needle) ||
          m.ankora.toLocaleLowerCase('tr').includes(needle) ||
          m.note.toLocaleLowerCase('tr').includes(needle)
        );
        if (!rows.length) {
          grid.appendChild(el('p', 'guide-empty', 'Eşleşen kayıt bulunamadı.'));
          return;
        }
        rows.forEach((m) => {
          const card = el('article', 'guide-map-card');
          const pair = el('div', 'guide-map-pair');
          pair.append(
            el('span', 'guide-map-from', m.win),
            el('span', 'guide-map-arrow', '→'),
            el('strong', 'guide-map-to', m.ankora)
          );
          card.append(pair, el('p', 'guide-map-note', m.note));
          if (m.openWin) {
            const btn = el('button', 'guide-inline-link', 'Pencereyi Aç');
            btn.type = 'button';
            btn.addEventListener('click', () => {
              if (typeof WindowManager !== 'undefined') WindowManager.open(m.openWin);
            });
            card.appendChild(btn);
          }
          grid.appendChild(card);
        });
      };

      search.addEventListener('input', () => drawRows(search.value));
      drawRows('');

      root.append(header, search, grid);
    },

    renderShortcuts(root) {
      const header = el('div', 'guide-section-head');
      header.append(
        el('h3', 'guide-title', 'Klavye Kısayolları'),
        el('p', 'guide-sub', 'Fareye uzanmadan hızlanmanı sağlayan temel tuş kombinasyonları.')
      );
      root.appendChild(header);

      const wrap = el('div', 'guide-shortcut-groups');
      SHORTCUT_GROUPS.forEach((grp) => {
        const box = el('section', 'guide-shortcut-box');
        box.appendChild(el('h4', 'guide-group-title', grp.title));
        const list = el('div', 'guide-shortcut-list');
        grp.items.forEach((it) => {
          const row = el('div', 'guide-shortcut-row');
          const keysEl = el('div', 'guide-keys');
          it.keys.forEach((k, i) => {
            if (i > 0) keysEl.appendChild(el('span', 'guide-key-sep', '/'));
            const kbd = document.createElement('kbd');
            kbd.textContent = k;
            keysEl.appendChild(kbd);
          });
          row.append(keysEl, el('span', 'guide-shortcut-desc', it.desc));
          list.appendChild(row);
        });
        box.appendChild(list);
        wrap.appendChild(box);
      });
      root.appendChild(wrap);
    },

    renderTroubleshoot(root) {
      const header = el('div', 'guide-section-head');
      header.append(
        el('h3', 'guide-title', 'Hızlı Sorun Giderme'),
        el('p', 'guide-sub', 'Yaşadığın durumu seç; iki adımda çözüm ve ilgili pencereyi aç.')
      );

      const chips = el('div', 'guide-chip-row');
      const detail = el('div', 'guide-trouble-detail');

      const drawDetail = () => {
        detail.replaceChildren();
        const item = TROUBLESHOOT_ITEMS.find((t) => t.id === this.selectedSymptom) || TROUBLESHOOT_ITEMS[0];
        detail.appendChild(el('h4', 'guide-trouble-title', item.label));
        const ol = el('ol', 'guide-trouble-steps');
        item.steps.forEach((st) => {
          ol.appendChild(el('li', null, st));
        });
        detail.appendChild(ol);
        const btn = el('button', 'btn-pkg', item.btnLabel);
        btn.type = 'button';
        btn.addEventListener('click', item.action);
        detail.appendChild(btn);
      };

      TROUBLESHOOT_ITEMS.forEach((item) => {
        const chip = el('button', `guide-chip${item.id === this.selectedSymptom ? ' active' : ''}`, item.label);
        chip.type = 'button';
        chip.addEventListener('click', () => {
          this.selectedSymptom = item.id;
          chips.querySelectorAll('.guide-chip').forEach((c) => c.classList.remove('active'));
          chip.classList.add('active');
          drawDetail();
        });
        chips.appendChild(chip);
      });

      drawDetail();
      root.append(header, chips, detail);
    },

    renderSchool(root) {
      const header = el('div', 'guide-section-head');
      header.append(
        el('h3', 'guide-title', 'Okul & Akıllı Tahta İpuçları'),
        el('p', 'guide-sub', 'Sınıf içi kullanım, MEB ağı ve FATİH etkileşimli tahta pratikleri.')
      );
      const grid = el('div', 'guide-school-grid');
      SCHOOL_TIPS.forEach((tip) => {
        const card = el('article', 'guide-school-card');
        card.append(
          el('strong', 'guide-school-title', tip.title),
          el('p', 'guide-school-desc', tip.desc)
        );
        if (tip.btnLabel && tip.action) {
          const btn = el('button', 'guide-inline-link', tip.btnLabel);
          btn.type = 'button';
          btn.addEventListener('click', tip.action);
          card.appendChild(btn);
        }
        grid.appendChild(card);
      });
      root.append(header, grid);
    }
  };

  window.GuideManager = GuideManager;
})();
