// Ayaz DE Modülü: store-modern.js
// Modern & Antislop Yazılım Mağazası eklentileri:
// - Kurulu Uygulamalar filtresi & Toplu Kurulum Kuyruğu
// - WebApp Mağazası (WhatsApp dahil) ve Oyun Uyumluluk Merkezi birleşimi
// - Doğrulanmış yeni paketler (OpenBot, T3 Code, Codex, Claude, OpenCode, Pardus araçları)
// - Antigravity & Pardus kurulum hata rehberi
(() => {
  'use strict';

  const NEW_OR_UPDATED_PACKAGES = [
    { id: 'antigravity', name: 'Antigravity Yapay Zekâ IDE', deb: 'antigravity', vendor: 'antigravity', extUrlFallback: 'https://antigravity.google/download', desc: 'Google’ın ajan destekli yapay zekâ kod editörü (resmî APT deposu)', cat: 'dev', size: '420 MB', featured: true, installed: false },
    { id: 'opencode-desktop', name: 'OpenCode Masaüstü (AI Kod Ajanı)', deb: '', extUrl: 'https://github.com/anomalyco/opencode/releases', desc: 'Resmî .deb ve .AppImage paketleriyle sunulan açık kaynak yapay zekâ kod ajanı', cat: 'dev', size: 'AppImage/.deb', installed: false },
    { id: 'openbot', name: 'OpenBot Masaüstü AI Ajanı', deb: '', extUrl: 'https://github.com/openbot-hub/openbot/releases', desc: 'Linux x86_64 ve ARM64 için resmî AppImage olarak sunulan yerel yapay zekâ ajanı', cat: 'dev', size: 'AppImage', featured: true, installed: false },
    { id: 't3-code', name: 'T3 Code (Kod Ajanı Arayüzü)', deb: '', extUrl: 'https://github.com/pingdotgg/t3code/releases', desc: 'Claude Code ve Codex ajanları için resmî .deb ve .AppImage masaüstü kontrol arayüzü', cat: 'dev', size: '.deb/AppImage', installed: false },
    { id: 'openai-codex', name: 'OpenAI Codex CLI', deb: '', extUrl: 'https://github.com/openai/codex', desc: 'Uçbirim tabanlı kod ajanı (@openai/codex npm paketi veya resmî kurulum betiği)', cat: 'dev', size: 'CLI', installed: false },
    { id: 'claude-desktop', name: 'Claude Desktop (Linux Beta)', deb: '', extUrl: 'https://code.claude.com/docs/en/desktop-linux', desc: 'Anthropic resmî Debian/Ubuntu (.deb) masaüstü uygulaması ve Claude Code desteği', cat: 'dev', size: '.deb', installed: false },
    { id: 'whatsapp-webapp', name: 'WhatsApp (Masaüstü WebApp)', action: 'webapp-preset', presetSlug: 'whatsapp-web', desc: 'QR kodla masaüstünde ayrı pencere olarak çalışan WhatsApp Web uygulaması', cat: 'net', size: 'WebApp', featured: true, installed: false },
    { id: 'chatgpt-webapp', name: 'ChatGPT (Masaüstü WebApp)', action: 'webapp-preset', presetSlug: 'chatgpt', desc: 'OpenAI ChatGPT sohbet ve Codex çalışma alanı için ayrı pencere WebApp', cat: 'net', size: 'WebApp', installed: false },
    { id: 'claude-webapp', name: 'Claude AI (Masaüstü WebApp)', action: 'webapp-preset', presetSlug: 'claude', desc: 'Anthropic Claude için tarayıcı sekmelerinden bağımsız WebApp penceresi', cat: 'net', size: 'WebApp', installed: false },
    { id: 'fatih-kalem', name: 'Fatih Kalem 2 (Akıllı Tahta)', deb: 'fatih-kalem', extUrlFallback: 'https://github.com/Ankora-Linux/Ankora/tree/main/third_party/fatih-kalem', desc: 'Etkileşimli tahtalar için ekran kalemi; sistemle ön kurulu gelir ve Ankora kaynağından yönetilir', cat: 'office', school: true, size: '2 MB', featured: true, installed: false },
    { id: 'pardus-image-writer', name: 'Pardus Disk Kalıbı Yazıcı', deb: 'pardus-image-writer', extUrlFallback: 'https://depo.pardus.org.tr/pardus/pool/main/p/pardus-image-writer/pardus-image-writer_0.9.0_all.deb', desc: 'TÜBİTAK ULAKBİM tarafından geliştirilen ISO/IMG dosyalarını USB belleğe güvenli yazdırma aracı', cat: 'sys', school: true, size: '1 MB', featured: true, installed: false },
    { id: 'pardus-usb-formatter', name: 'Pardus USB Biçimlendirici', deb: 'pardus-usb-formatter', extUrlFallback: 'https://depo.pardus.org.tr/pardus/pool/main/p/pardus-usb-formatter/pardus-usb-formatter_0.7.2_all.deb', desc: 'TÜBİTAK ULAKBİM USB bellek biçimlendirme aracı (FAT32, NTFS, exFAT, EXT4)', cat: 'sys', school: true, size: '1 MB', featured: true, installed: false }
  ];

  function el(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = String(text);
    return node;
  }

  function enhanceStore() {
    if (typeof StoreManager === 'undefined') return;

    NEW_OR_UPDATED_PACKAGES.forEach((entry) => {
      const idx = StoreManager.packages.findIndex((p) => p.id === entry.id);
      if (idx >= 0) {
        const wasInstalled = Boolean(StoreManager.packages[idx].installed);
        StoreManager.packages[idx] = { ...StoreManager.packages[idx], ...entry, installed: wasInstalled };
      } else {
        StoreManager.packages.unshift(entry);
      }
    });

    const exploreGroup = document.querySelector('#win-store .store-sidebar .store-sidebar-group');
    if (exploreGroup && !exploreGroup.querySelector('[data-cat="installed"]')) {
      const extraTabs = [
        { cat: 'installed', label: 'Kurulu Uygulamalar' },
        { cat: 'webapps', label: 'Web Uygulamaları' },
        { cat: 'gaming', label: 'Oyun & Uyumluluk' }
      ];
      extraTabs.forEach((t) => {
        const btn = el('button', 'store-filter-btn', t.label);
        btn.type = 'button';
        btn.setAttribute('data-cat', t.cat);
        btn.addEventListener('click', () => {
          document.querySelectorAll('#win-store .store-filter-btn').forEach((b) => b.classList.remove('active'));
          btn.classList.add('active');
          StoreManager.currentCat = t.cat;
          const q = document.getElementById('store-search')?.value || '';
          StoreManager.render(q);
        });
        exploreGroup.appendChild(btn);
      });
    }

    const mainPanel = document.querySelector('#win-store .store-main-panel');
    const scrollBox = document.getElementById('store-content-scroll');
    if (mainPanel && scrollBox && !document.getElementById('store-packs-bar')) {
      const packsBar = el('div', 'store-packs-bar');
      packsBar.id = 'store-packs-bar';
      packsBar.appendChild(el('span', 'store-packs-label', 'Hazır Yığınlar:'));
      const packs = [
        { id: 'web', label: 'Web', ids: ['git', 'nodejs', 'npm', 'flatpak-vscodium'] },
        { id: 'py', label: 'Python & AI', ids: ['python3-venv', 'thonny', 'git', 'neovim'] },
        { id: 'sys', label: 'Sistem C/Rust/Go', ids: ['build-essential', 'cmake', 'rustc', 'cargo', 'golang-go', 'gdb'] },
        { id: 'ctr', label: 'Konteyner (Podman)', ids: ['podman', 'distrobox', 'tmux', 'ripgrep'] },
        { id: 'win', label: 'Windows’tan Geçenler', ids: ['flatpak-onlyoffice', 'vlc', 'p7zip-full', 'flatpak-bottles'] },
        { id: 'low', label: 'Eski PC Hafif', ids: ['abiword', 'gnumeric', 'zathura', 'mousepad', 'geany'] }
      ];
      packs.forEach((pk) => {
        const chip = el('button', 'store-pack-chip', pk.label);
        chip.type = 'button';
        chip.title = `${pk.label} paketlerini toplu kurulum sırasına ekle`;
        chip.addEventListener('click', () => {
          StoreManager._queue = StoreManager._queue || new Set();
          let added = 0;
          pk.ids.forEach((pid) => {
            const p = StoreManager.packages.find((x) => x.id === pid);
            if (p && !p.installed && !p.extUrl && !p.action && !StoreManager._queue.has(p.id)) {
              StoreManager._queue.add(p.id);
              added++;
            }
          });
          StoreManager.updateBatchBar();
          StoreManager.render(document.getElementById('store-search')?.value || '');
          if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
            ReportManager.showToast(added > 0
              ? `${pk.label}: ${added} paket kurulum sırasına eklendi.`
              : `${pk.label} paketleri zaten kurulu veya sırada.`);
          }
        });
        packsBar.appendChild(chip);
      });
      mainPanel.insertBefore(packsBar, scrollBox);
    }

    if (mainPanel && scrollBox && !document.getElementById('store-batch-bar')) {
      const bar = el('div', 'store-batch-bar');
      bar.id = 'store-batch-bar';
      bar.hidden = true;
      const countEl = el('span', null, '0 uygulama sırada');
      countEl.id = 'store-batch-count';
      const actions = el('div', 'store-batch-actions');
      const btnClear = el('button', 'btn-pkg btn-pkg-open', 'Temizle');
      btnClear.type = 'button';
      btnClear.id = 'store-batch-clear';
      const btnRun = el('button', 'btn-pkg', 'Seçilenleri Kur');
      btnRun.type = 'button';
      btnRun.id = 'store-batch-run';
      actions.append(btnClear, btnRun);
      bar.append(countEl, actions);
      mainPanel.insertBefore(bar, scrollBox);

      btnClear.addEventListener('click', () => {
        StoreManager._queue.clear();
        StoreManager.updateBatchBar();
        StoreManager.render(document.getElementById('store-search')?.value || '');
      });
      btnRun.addEventListener('click', () => StoreManager.installQueue());
    }

    StoreManager._queue = StoreManager._queue || new Set();
    StoreManager._batchRunning = false;

    StoreManager.openUnifiedSection = function (section) {
      this.currentCat = section;
      document.querySelectorAll('#win-store .store-filter-btn').forEach((b) => {
        b.classList.toggle('active', b.getAttribute('data-cat') === section);
      });
      this.render(document.getElementById('store-search')?.value || '');
    };

    StoreManager.toggleQueue = function (pkg) {
      if (!pkg || !pkg.id || pkg.installed || pkg.extUrl || pkg.action) return;
      if (this._queue.has(pkg.id)) this._queue.delete(pkg.id);
      else this._queue.add(pkg.id);
      this.updateBatchBar();
    };

    StoreManager.updateBatchBar = function () {
      const bar = document.getElementById('store-batch-bar');
      const countEl = document.getElementById('store-batch-count');
      const runBtn = document.getElementById('store-batch-run');
      if (!bar) return;
      const n = this._queue.size;
      bar.hidden = n === 0;
      if (countEl) countEl.textContent = `${n} uygulama sırada`;
      if (runBtn) {
        runBtn.disabled = this._batchRunning;
        runBtn.textContent = this._batchRunning ? 'Kuruluyor...' : 'Seçilenleri Kur';
      }
    };

    StoreManager.installQueue = async function () {
      if (this._batchRunning || this._queue.size === 0) return;
      this._batchRunning = true;
      this.updateBatchBar();
      const ids = Array.from(this._queue);
      let ok = 0;
      let fail = 0;
      for (const id of ids) {
        const pkg = this.packages.find((p) => p.id === id);
        if (!pkg || pkg.installed) {
          this._queue.delete(id);
          continue;
        }
        await this.togglePackage(pkg, null);
        if (pkg.installed) ok++;
        else fail++;
        this._queue.delete(id);
        this.updateBatchBar();
      }
      this._batchRunning = false;
      this.updateBatchBar();
      if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
        ReportManager.showToast(`Toplu kurulum: ${ok} başarılı${fail ? `, ${fail} başarısız` : ''}.`, fail ? 'info' : 'success');
      }
      this.render(document.getElementById('store-search')?.value || '');
    };

    StoreManager.buildUnifiedWebApps = function (frag, countEl) {
      const wrap = el('div', 'store-unified-wrap');
      const presets = (typeof WebAppStoreManager !== 'undefined' && Array.isArray(WebAppStoreManager.presets))
        ? WebAppStoreManager.presets
        : [];
      if (countEl) countEl.textContent = `${presets.length} web uygulaması`;

      const formBox = document.createElement('form');
      formBox.className = 'store-webapp-custom-bar';
      const inName = document.createElement('input');
      inName.type = 'text';
      inName.className = 'store-search';
      inName.placeholder = 'Uygulama adı (örn. E-Devlet)';
      const inUrl = document.createElement('input');
      inUrl.type = 'url';
      inUrl.className = 'store-search';
      inUrl.placeholder = 'https://...';
      const btnAdd = el('button', 'btn-pkg', 'WebApp Ekle');
      btnAdd.type = 'submit';
      formBox.append(inName, inUrl, btnAdd);
      formBox.addEventListener('submit', async (e) => {
        e.preventDefault();
        const name = inName.value.trim();
        const url = inUrl.value.trim();
        if (!name || !url) return;
        const slug = name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'webapp';
        btnAdd.disabled = true;
        btnAdd.textContent = 'Ekleniyor...';
        try {
          const engine = (typeof WebAppStoreManager !== 'undefined' && WebAppStoreManager._defaultEngine) || 'firefox-esr';
          await TauriBridge.invoke('webapp_install', { slug, name, url, category: 'Özel', engine });
          inName.value = '';
          inUrl.value = '';
          if (typeof XdgDesktopEngine !== 'undefined') await XdgDesktopEngine.rescanXdgApps(false);
          if (typeof ReportManager !== 'undefined') ReportManager.showToast(`${name} WebApp olarak eklendi!`, 'success');
        } catch (err) {
          this.showStoreStatus(`WebApp eklenemedi: ${err.message || err}`);
        } finally {
          btnAdd.disabled = false;
          btnAdd.textContent = 'WebApp Ekle';
        }
      });
      wrap.appendChild(formBox);

      const grid = el('div', 'store-grid');
      presets.forEach((p) => {
        const card = el('article', 'store-card');
        const body = el('div', 'store-card-body');
        const titles = el('div', 'store-card-titles');
        const nameEl = el('div', 'store-card-name', p.name);
        const meta = el('div', 'store-card-meta-line');
        meta.appendChild(el('span', 'store-card-source badge-cert', p.category || 'WebApp'));
        titles.append(nameEl, meta);
        body.append(titles, el('p', 'store-card-desc', p.desc));

        const footer = el('div', 'store-card-footer');
        const actions = el('div', 'store-card-actions');
        const btnOpen = el('button', 'btn-pkg btn-pkg-open', 'Tarayıcıda Aç');
        btnOpen.type = 'button';
        btnOpen.addEventListener('click', () => TauriBridge.invoke('open_url', { url: p.url }).catch(() => {}));

        const btnInstall = el('button', 'btn-pkg', 'Uygulama Kur');
        btnInstall.type = 'button';
        btnInstall.addEventListener('click', async () => {
          btnInstall.disabled = true;
          btnInstall.textContent = 'Kuruluyor...';
          try {
            const engine = (typeof WebAppStoreManager !== 'undefined' && WebAppStoreManager._defaultEngine) || 'firefox-esr';
            await TauriBridge.invoke('webapp_install', {
              slug: p.slug,
              name: p.name,
              url: p.url,
              category: p.category || 'WebApp',
              engine
            });
            if (typeof XdgDesktopEngine !== 'undefined') await XdgDesktopEngine.rescanXdgApps(false);
            btnInstall.textContent = 'Kuruldu';
            if (typeof ReportManager !== 'undefined') ReportManager.showToast(`${p.name} masaüstü uygulaması olarak kuruldu.`, 'success');
          } catch (err) {
            btnInstall.disabled = false;
            btnInstall.textContent = 'Uygulama Kur';
            this.showStoreStatus(`${p.name} kurulamadı: ${err.message || err}`);
          }
        });
        actions.append(btnOpen, btnInstall);
        footer.appendChild(actions);
        card.append(body, footer);
        grid.appendChild(card);
      });
      wrap.appendChild(grid);
      frag.appendChild(wrap);
    };

    StoreManager.buildUnifiedGaming = function (frag, countEl) {
      const wrap = el('div', 'store-unified-wrap');
      const catalog = (typeof GamingHubManager !== 'undefined' && Array.isArray(GamingHubManager.catalog))
        ? GamingHubManager.catalog
        : [];
      const profiles = (typeof GamingHubManager !== 'undefined' && GamingHubManager.profiles)
        ? GamingHubManager.profiles
        : {};
      if (countEl) countEl.textContent = `${catalog.length} bileşen`;

      const profRow = el('div', 'store-gaming-profiles');
      Object.entries(profiles).forEach(([key, prof]) => {
        const pBtn = el('button', 'btn-pkg', prof.label);
        pBtn.type = 'button';
        pBtn.addEventListener('click', () => {
          if (typeof GamingHubManager !== 'undefined') GamingHubManager.installProfile(key);
        });
        profRow.appendChild(pBtn);
      });
      wrap.appendChild(profRow);

      const grid = el('div', 'store-grid');
      catalog.forEach((item) => {
        const card = el('article', 'store-card');
        const body = el('div', 'store-card-body');
        const titles = el('div', 'store-card-titles');
        const meta = el('div', 'store-card-meta-line');
        meta.appendChild(el('span', `store-card-source ${item.flatpak ? 'badge-flatpak' : 'badge-apt'}`, item.cat));
        titles.append(el('div', 'store-card-name', item.name), meta);
        body.append(titles, el('p', 'store-card-desc', item.desc));
        const footer = el('div', 'store-card-footer');
        const actions = el('div', 'store-card-actions');
        const btn = el('button', 'btn-pkg', 'Tek Tıkla Kur');
        btn.type = 'button';
        btn.addEventListener('click', async () => {
          if (typeof GamingHubManager === 'undefined') return;
          btn.disabled = true;
          btn.textContent = 'Kuruluyor...';
          try {
            await GamingHubManager.installEntry(item);
            btn.textContent = 'Kuruldu';
            if (typeof ReportManager !== 'undefined') ReportManager.showToast(`${item.name} kuruldu.`, 'success');
          } catch (err) {
            btn.disabled = false;
            btn.textContent = 'Tek Tıkla Kur';
            this.showStoreStatus(`${item.name} kurulamadı: ${err.message || err}`);
          }
        });
        actions.appendChild(btn);
        footer.appendChild(actions);
        card.append(body, footer);
        grid.appendChild(card);
      });
      wrap.appendChild(grid);
      frag.appendChild(wrap);
    };

    const origRender = StoreManager.render.bind(StoreManager);
    StoreManager.render = function (query = '') {
      const qRaw = String(query || '').trim();
      const titleEl = document.getElementById('store-view-title');
      const countEl = document.getElementById('store-view-count');
      this.updateBatchBar();

      if (!qRaw && this.currentCat === 'webapps' && this.tableBody) {
        this.tableBody.replaceChildren();
        if (titleEl) titleEl.textContent = 'Web Uygulamaları (WebApp)';
        const frag = document.createDocumentFragment();
        this.buildUnifiedWebApps(frag, countEl);
        this.tableBody.appendChild(frag);
        return;
      }
      if (!qRaw && this.currentCat === 'gaming' && this.tableBody) {
        this.tableBody.replaceChildren();
        if (titleEl) titleEl.textContent = 'Oyun & Windows Uyumu';
        const frag = document.createDocumentFragment();
        this.buildUnifiedGaming(frag, countEl);
        this.tableBody.appendChild(frag);
        return;
      }
      if (this.currentCat === 'installed' && this.tableBody) {
        this.tableBody.replaceChildren();
        const installedList = this.packages.filter((p) => p.installed && (!qRaw || p.name.toLocaleLowerCase('tr').includes(qRaw.toLocaleLowerCase('tr'))));
        if (titleEl) titleEl.textContent = 'Kurulu Uygulamalar';
        if (countEl) countEl.textContent = `${installedList.length} paket`;
        const frag = document.createDocumentFragment();
        if (installedList.length === 0) {
          frag.appendChild(el('div', 'store-empty-notice', 'Henüz kurulu olarak işaretlenmiş paket yok.'));
        } else {
          installedList.forEach((p) => frag.appendChild(this.buildStoreCard(p)));
        }
        this.tableBody.appendChild(frag);
        if (typeof IconResolver !== 'undefined') IconResolver.upgradeScope(this.tableBody);
        return;
      }
      return origRender(query);
    };

    const origBuildCard = StoreManager.buildStoreCard.bind(StoreManager);
    StoreManager.buildStoreCard = function (pkg, big = false) {
      const card = origBuildCard(pkg, big);
      const actions = card.querySelector('.store-card-actions');
      if (actions && !pkg.installed && !pkg.extUrl && !pkg.action && !actions.querySelector('.btn-pkg-queue')) {
        const queued = this._queue && this._queue.has(pkg.id);
        const qBtn = el('button', `btn-pkg-queue${queued ? ' is-queued' : ''}`, queued ? 'Sırada ✓' : '+ Sıra');
        qBtn.type = 'button';
        qBtn.title = queued ? 'Sıradan çıkar' : 'Toplu kurulum sırasına ekle';
        qBtn.addEventListener('click', (e) => {
          e.stopPropagation();
          this.toggleQueue(pkg);
          const nowQueued = this._queue.has(pkg.id);
          qBtn.classList.toggle('is-queued', nowQueued);
          qBtn.textContent = nowQueued ? 'Sırada ✓' : '+ Sıra';
        });
        actions.insertBefore(qBtn, actions.firstChild);
      }
      if (actions && pkg.action === 'webapp-preset') {
        const btn = actions.querySelector('.btn-pkg:not(.btn-pkg-open)');
        if (btn && !pkg.installed) btn.textContent = 'WebApp Kur';
      }
      return card;
    };

    const origToggle = StoreManager.togglePackage.bind(StoreManager);
    StoreManager.togglePackage = async function (pkg, row = null) {
      if (pkg && pkg.action === 'webapp-store') {
        this.openUnifiedSection('webapps');
        return;
      }
      if (pkg && pkg.action === 'webapp-preset' && pkg.presetSlug) {
        const preset = (typeof WebAppStoreManager !== 'undefined' && Array.isArray(WebAppStoreManager.presets))
          ? WebAppStoreManager.presets.find((pr) => pr.slug === pkg.presetSlug)
          : null;
        if (preset) {
          try {
            if (pkg.installed) {
              await TauriBridge.invoke('webapp_remove', { slug: preset.slug });
              this.syncInstalledState(pkg.id, false);
              this.saveInstalledState();
              if (typeof XdgDesktopEngine !== 'undefined') await XdgDesktopEngine.rescanXdgApps(true);
              if (typeof ReportManager !== 'undefined') ReportManager.showToast(`${preset.name} WebApp kaldırıldı.`, 'success');
            } else {
              const engine = (typeof WebAppStoreManager !== 'undefined' && WebAppStoreManager._defaultEngine) || 'firefox-esr';
              await TauriBridge.invoke('webapp_install', {
                slug: preset.slug,
                name: preset.name,
                url: preset.url,
                category: preset.category || 'WebApp',
                engine
              });
              this.syncInstalledState(pkg.id, true);
              this.saveInstalledState();
              if (typeof XdgDesktopEngine !== 'undefined') await XdgDesktopEngine.rescanXdgApps(false);
              if (typeof ReportManager !== 'undefined') ReportManager.showToast(`${preset.name} WebApp olarak kuruldu.`, 'success');
            }
            this.render(document.getElementById('store-search')?.value || '');
          } catch (err) {
            this.showStoreStatus(`${preset.name} işlemi başarısız: ${err.message || err}`);
          }
        }
        return;
      }
      await origToggle(pkg, row);
      if (pkg && !pkg.installed && (pkg.id === 'antigravity' || pkg.extUrlFallback)) {
        const banner = document.getElementById('store-status-banner');
        const textEl = document.getElementById('store-status-banner-text');
        if (banner && !banner.hidden && textEl) {
          if (pkg.id === 'antigravity') {
            textEl.textContent = `Antigravity kurulamadı: i386 çoklu mimari açıkken APT deposu Architectures: amd64 ister. Resmî indirme: ${pkg.extUrlFallback}`;
          } else {
            textEl.textContent = `${pkg.name} varsayılan APT deposunda bulunamadı. Resmî kaynak: ${pkg.extUrlFallback}`;
          }
        }
      }
    };

    // Sonradan eklenen .deb (Pardus araçları) ve WebApp önayarlarının kurulum durumunu eşitle
    if (typeof TauriBridge !== 'undefined' && typeof TauriBridge.invoke === 'function') {
      TauriBridge.invoke('list_installed_deb_packages').then((list) => {
        if (!Array.isArray(list)) return;
        const installed = new Set(list.map((s) => String(s).trim()).filter(Boolean));
        let changed = false;
        NEW_OR_UPDATED_PACKAGES.forEach((entry) => {
          if (!entry.deb) return;
          const pkg = StoreManager.packages.find((p) => p.id === entry.id);
          if (pkg && !pkg.installed && installed.has(entry.deb)) {
            pkg.installed = true;
            changed = true;
          }
        });
        if (changed) {
          StoreManager.saveInstalledState();
          StoreManager.scheduleRenderIfOpen();
        }
      }).catch(() => {});

      TauriBridge.invoke('webapp_list', {}).then((st) => {
        const apps = st && Array.isArray(st.apps) ? st.apps : [];
        const slugs = new Set(apps.map((a) => a && a.slug).filter(Boolean));
        let changed = false;
        NEW_OR_UPDATED_PACKAGES.forEach((entry) => {
          if (entry.action !== 'webapp-preset' || !entry.presetSlug) return;
          const pkg = StoreManager.packages.find((p) => p.id === entry.id);
          if (pkg && pkg.installed !== slugs.has(entry.presetSlug)) {
            pkg.installed = slugs.has(entry.presetSlug);
            changed = true;
          }
        });
        if (changed) {
          StoreManager.saveInstalledState();
          StoreManager.scheduleRenderIfOpen();
        }
      }).catch(() => {});
    }

    if (StoreManager.tableBody) {
      StoreManager.render(document.getElementById('store-search')?.value || '');
    }
  }

  window.StoreModernEnhancer = { init: enhanceStore };
})();
