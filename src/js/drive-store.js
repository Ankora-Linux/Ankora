// Ayaz DE Modülü: drive-store.js
// DOM'dan bağımsız USB / çıkarılabilir sürücü deposu.
// Kapalı #win-files penceresi DOM'dan sökülse bile sürücü listesi bellekte tutulur
// ve pencere yeniden açıldığında anında çizilir.
(() => {
  'use strict';

  function createDriveSvg(isRemovable) {
    const NS = 'http://www.w3.org/2000/svg';
    const svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('viewBox', '0 0 24 24');
    svg.setAttribute('fill', 'none');
    svg.setAttribute('stroke', 'currentColor');
    svg.setAttribute('stroke-width', '1.8');
    svg.setAttribute('stroke-linecap', 'round');
    svg.setAttribute('stroke-linejoin', 'round');
    svg.setAttribute('aria-hidden', 'true');
    svg.classList.add('files-sidebar-glyph', isRemovable ? 'drive-glyph-usb' : 'drive-glyph-hdd');

    if (isRemovable) {
      const body = document.createElementNS(NS, 'rect');
      body.setAttribute('x', '7');
      body.setAttribute('y', '8');
      body.setAttribute('width', '10');
      body.setAttribute('height', '12');
      body.setAttribute('rx', '2.5');
      const plug = document.createElementNS(NS, 'path');
      plug.setAttribute('d', 'M9.5 8V4.5a1 1 0 0 1 1-1h3a1 1 0 0 1 1 1V8');
      const line = document.createElementNS(NS, 'line');
      line.setAttribute('x1', '10');
      line.setAttribute('y1', '15');
      line.setAttribute('x2', '14');
      line.setAttribute('y2', '15');
      svg.append(body, plug, line);
    } else {
      const box = document.createElementNS(NS, 'rect');
      box.setAttribute('x', '3');
      box.setAttribute('y', '5');
      box.setAttribute('width', '18');
      box.setAttribute('height', '14');
      box.setAttribute('rx', '2.5');
      const sep = document.createElementNS(NS, 'line');
      sep.setAttribute('x1', '3');
      sep.setAttribute('y1', '14');
      sep.setAttribute('x2', '21');
      sep.setAttribute('y2', '14');
      const led = document.createElementNS(NS, 'circle');
      led.setAttribute('cx', '7');
      led.setAttribute('cy', '16.5');
      led.setAttribute('r', '0.9');
      led.setAttribute('fill', 'currentColor');
      svg.append(box, sep, led);
    }
    return svg;
  }

  function createEjectSvg() {
    const NS = 'http://www.w3.org/2000/svg';
    const svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('viewBox', '0 0 24 24');
    svg.setAttribute('width', '13');
    svg.setAttribute('height', '13');
    svg.setAttribute('fill', 'none');
    svg.setAttribute('stroke', 'currentColor');
    svg.setAttribute('stroke-width', '2');
    svg.setAttribute('aria-hidden', 'true');
    const tri = document.createElementNS(NS, 'polygon');
    tri.setAttribute('points', '12 5 5 14 19 14');
    const bar = document.createElementNS(NS, 'line');
    bar.setAttribute('x1', '5');
    bar.setAttribute('y1', '19');
    bar.setAttribute('x2', '19');
    bar.setAttribute('y2', '19');
    svg.append(tri, bar);
    return svg;
  }

  function createRefreshSvg() {
    const NS = 'http://www.w3.org/2000/svg';
    const svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('viewBox', '0 0 24 24');
    svg.setAttribute('width', '13');
    svg.setAttribute('height', '13');
    svg.setAttribute('fill', 'none');
    svg.setAttribute('stroke', 'currentColor');
    svg.setAttribute('stroke-width', '1.8');
    svg.setAttribute('stroke-linecap', 'round');
    svg.setAttribute('stroke-linejoin', 'round');
    svg.setAttribute('aria-hidden', 'true');
    const path = document.createElementNS(NS, 'path');
    path.setAttribute('d', 'M21 12a9 9 0 1 1-2.64-6.36L21 8');
    const arrow = document.createElementNS(NS, 'polyline');
    arrow.setAttribute('points', '21 3 21 8 16 8');
    svg.append(path, arrow);
    return svg;
  }

  const DriveStore = {
    drives: [],
    status: 'idle',
    lastError: '',
    busyMap: new Map(),
    knownDrives: new Set(),
    _eventActive: false,
    _pollBusy: false,
    _timer: null,
    _inited: false,

    init() {
      if (this._inited) return;
      this._inited = true;

      if (typeof TauriBridge !== 'undefined' && typeof TauriBridge.listen === 'function') {
        try {
          const r1 = TauriBridge.listen('ankora://drives-changed', () => this.refresh(false, { forceRender: true }));
          const r2 = TauriBridge.listen('drives-changed', () => this.refresh(false, { forceRender: true }));
          if (r1 || r2) this._eventActive = true;
        } catch (_) {}
      }

      this.refresh(true);
      let tick = 0;
      const intervalMs = this._eventActive ? 30000 : 12000;
      this._timer = setInterval(() => {
        if (document.hidden || (window.LockManager && window.LockManager.isLocked)) return;
        tick = (tick + 1) % 2;
        if (document.body.classList.contains('low-spec') && tick === 1) return;
        this.refresh(false);
      }, intervalMs);
    },

    onFilesWindowOpened() {
      this.render();
      this.refresh(false, { forceRender: true });
    },

    async refresh(isFirst = false, opts = {}) {
      if ((document.hidden && !isFirst && !opts.forceRender) || this._pollBusy) return;
      this._pollBusy = true;
      if (this.status === 'idle' || opts.showLoading) {
        this.status = 'loading';
        this.render();
      }
      try {
        if (typeof TauriBridge === 'undefined' || typeof TauriBridge.invoke !== 'function') {
          throw new Error('Sistem depolama köprüsü kullanılamıyor');
        }
        const drives = await TauriBridge.invoke('get_removable_drives');
        if (!Array.isArray(drives)) {
          throw new Error('Beklenmeyen sürücü listesi yanıtı');
        }

        const currentNames = new Set(drives.map((d) => d.name));
        if (!isFirst && this.status === 'ready') {
          drives.forEach((d) => {
            if (!this.knownDrives.has(d.name)) {
              const label = d.label || d.name;
              if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
                ReportManager.showToast(`USB sürücü algılandı: ${label}${d.size ? ` (${d.size})` : ''}`);
              }
              if (d.mountpoint) {
                const filesWin = document.getElementById('win-files');
                if (filesWin && filesWin.classList.contains('open') && typeof FileManager !== 'undefined') {
                  FileManager.loadDirectory(d.mountpoint);
                }
              }
            }
          });
        }

        this.knownDrives = currentNames;
        this.drives = drives;
        this.status = 'ready';
        this.lastError = '';
        this.render();
      } catch (err) {
        this.status = 'error';
        this.lastError = err && err.message ? String(err.message) : 'Sürücü listesi okunamadı';
        this.render();
      } finally {
        this._pollBusy = false;
      }
    },

    async mountDrive(drive) {
      if (!drive || !drive.name || this.busyMap.get(drive.name)) return;
      this.busyMap.set(drive.name, 'mounting');
      this.render();
      try {
        if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
          ReportManager.showToast(`Disk bağlanıyor: ${drive.label || drive.name}`);
        }
        const mp = await TauriBridge.invoke('mount_drive', { device: drive.name });
        if (mp) {
          drive.mountpoint = mp;
          if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
            ReportManager.showToast(`Bağlandı: ${mp}`);
          }
          if (typeof FileManager !== 'undefined' && typeof FileManager.loadDirectory === 'function') {
            FileManager.loadDirectory(mp);
          }
          await this.refresh(false, { forceRender: true });
        }
      } catch (err) {
        const msg = err && err.message ? String(err.message) : String(err);
        this.lastError = `${drive.label || drive.name} bağlanamadı: ${msg}`;
        if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
          ReportManager.showToast(this.lastError, 'error');
        }
      } finally {
        this.busyMap.delete(drive.name);
        this.render();
      }
    },

    async unmountDrive(drive) {
      if (!drive || !drive.name || this.busyMap.get(drive.name)) return;
      this.busyMap.set(drive.name, 'unmounting');
      this.render();
      try {
        const msg = await TauriBridge.invoke('unmount_drive', { device: drive.name });
        if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
          ReportManager.showToast(msg || 'Sürücü güvenle çıkarıldı.');
        }
        await this.refresh(false, { forceRender: true });
      } catch (err) {
        const msg = err && err.message ? String(err.message) : String(err);
        if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
          ReportManager.showToast(`Sürücü çıkarılamadı: ${msg}`, 'error');
        }
      } finally {
        this.busyMap.delete(drive.name);
        this.render();
      }
    },

    render() {
      const container = document.getElementById('side-nav-usb-drives')
        || document.getElementById('side-nav-drives');
      if (!container) return;

      container.replaceChildren();

      const header = document.createElement('div');
      header.className = 'drive-store-header';
      const title = document.createElement('span');
      title.textContent = 'USB ve Diskler';
      const btnRefresh = document.createElement('button');
      btnRefresh.type = 'button';
      btnRefresh.className = 'drive-refresh-btn';
      btnRefresh.title = 'Sürücüleri yenile';
      btnRefresh.setAttribute('aria-label', 'Sürücüleri yenile');
      btnRefresh.appendChild(createRefreshSvg());
      btnRefresh.addEventListener('click', (e) => {
        e.stopPropagation();
        this.refresh(false, { forceRender: true, showLoading: true });
      });
      header.append(title, btnRefresh);
      container.appendChild(header);

      if (this.status === 'loading' && this.drives.length === 0) {
        const row = document.createElement('div');
        row.className = 'drive-store-state';
        row.textContent = 'Sürücüler taranıyor...';
        container.appendChild(row);
        return;
      }

      if (this.status === 'error' && this.drives.length === 0) {
        const errBox = document.createElement('div');
        errBox.className = 'drive-store-state is-error';
        const txt = document.createElement('span');
        txt.textContent = this.lastError || 'Sürücüler okunamadı.';
        const retry = document.createElement('button');
        retry.type = 'button';
        retry.className = 'drive-retry-btn';
        retry.textContent = 'Tekrar Dene';
        retry.addEventListener('click', () => this.refresh(false, { forceRender: true, showLoading: true }));
        errBox.append(txt, retry);
        container.appendChild(errBox);
        return;
      }

      if (this.drives.length === 0) {
        const empty = document.createElement('div');
        empty.className = 'drive-store-state';
        empty.textContent = 'Takılı çıkarılabilir sürücü yok';
        container.appendChild(empty);
        return;
      }

      this.drives.forEach((d) => {
        const hasMount = Boolean(d.mountpoint);
        const isRemovable = d.removable !== false;
        const busyState = this.busyMap.get(d.name);

        const row = document.createElement('div');
        row.className = 'usb-drive-row usb-dynamic-drive';

        const btn = document.createElement('button');
        btn.type = 'button';
        btn.className = `files-sidebar-item${isRemovable ? ' is-removable' : ''}${busyState ? ' is-busy' : ''}`;
        btn.setAttribute('data-path', d.mountpoint || d.name);
        btn.disabled = Boolean(busyState);

        let hint = '';
        if (busyState === 'mounting') hint = ' (Bağlanıyor...)';
        else if (busyState === 'unmounting') hint = ' (Çıkarılıyor...)';
        else if (!hasMount) hint = ' (Bağla)';

        const labelSpan = document.createElement('span');
        labelSpan.className = 'drive-item-label';
        labelSpan.textContent = `${d.label || d.name}${hint}`;
        btn.append(createDriveSvg(isRemovable), labelSpan);

        const fsTag = d.fstype ? ` (${String(d.fstype).toUpperCase()})` : '';
        btn.title = hasMount
          ? `${d.label || d.name}${d.size ? ` (${d.size})` : ''}${fsTag}: ${d.mountpoint}`
          : `${d.label || d.name}${d.size ? ` (${d.size})` : ''}${fsTag}: Bağlamak için tıklayın`;

        btn.addEventListener('click', () => {
          document.querySelectorAll('.files-sidebar-item').forEach((i) => i.classList.remove('active'));
          btn.classList.add('active');
          if (d.mountpoint) {
            if (typeof FileManager !== 'undefined' && typeof FileManager.loadDirectory === 'function') {
              FileManager.loadDirectory(d.mountpoint);
            }
          } else {
            this.mountDrive(d);
          }
        });

        row.appendChild(btn);

        if (isRemovable && hasMount) {
          const ejectBtn = document.createElement('button');
          ejectBtn.type = 'button';
          ejectBtn.className = 'drive-eject-btn';
          ejectBtn.title = 'Güvenle çıkar';
          ejectBtn.setAttribute('aria-label', `${d.label || d.name} sürücüsünü güvenle çıkar`);
          ejectBtn.disabled = Boolean(busyState);
          ejectBtn.appendChild(createEjectSvg());
          ejectBtn.addEventListener('click', (ev) => {
            ev.stopPropagation();
            this.unmountDrive(d);
          });
          row.appendChild(ejectBtn);
        }

        container.appendChild(row);
      });
    }
  };

  window.DriveStore = DriveStore;
})();
