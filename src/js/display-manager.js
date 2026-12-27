// Ayaz DE Modülü: display-manager.js
// Çoklu monitör yerleşim haritası, monitör bazlı mod/yenileme hızı,
// gerçek 15 sn geri alma sayacı ve tek kaynak parlaklık/gece ışığı/ölçekleme.
(() => {
  'use strict';

  const DisplayManager = {
    monitors: [],
    primaryOutput: '',
    selectedOutput: '',
    selectedModesInfo: null,
    revertTimer: null,
    pendingRevert: null,
    loading: false,
    _bound: false,

    hasBridge() {
      return typeof TauriBridge !== 'undefined' && TauriBridge && typeof TauriBridge.invoke === 'function';
    },

    init() {
      if (this._bound) return;
      this._bound = true;

      const btnMakePrimary = document.getElementById('btn-make-primary');
      if (btnMakePrimary) {
        btnMakePrimary.addEventListener('click', () => this.makeSelectedPrimary());
      }
      const btnApplyLayout = document.getElementById('btn-apply-multimonitor');
      if (btnApplyLayout) {
        btnApplyLayout.addEventListener('click', () => this.applyLayout());
      }
      const btnKeep = document.getElementById('btn-display-keep');
      if (btnKeep) {
        btnKeep.addEventListener('click', () => this.confirmNow());
      }
      const btnRevert = document.getElementById('btn-display-revert');
      if (btnRevert) {
        btnRevert.addEventListener('click', () => this.revertNow());
      }
      if (this.hasBridge() && typeof TauriBridge.listen === 'function') {
        try {
          TauriBridge.listen('display-topology-changed', () => this.refresh());
        } catch (_) {}
      }
    },

    parseMonitorRect(m) {
      if (!m || typeof m !== 'object') return null;
      const nx = Number(m.x);
      const ny = Number(m.y);
      const nw = Number(m.width);
      const nh = Number(m.height);
      if (Number.isFinite(nx) && Number.isFinite(ny) && nw > 0 && nh > 0) {
        return { x: nx, y: ny, width: nw, height: nh };
      }
      const modeStr = typeof m.current_mode === 'string' ? m.current_mode.trim() : '';
      const dims = modeStr.split('x');
      if (dims.length !== 2) return null;
      const width = parseInt(dims[0], 10);
      const height = parseInt(dims[1], 10);
      if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) {
        return null;
      }
      let x = 0;
      let y = 0;
      if (typeof m.position === 'string' && m.position.includes('+')) {
        const posParts = m.position.trim().split('+');
        const px = parseInt(posParts[0], 10);
        const py = parseInt(posParts[1], 10);
        if (Number.isFinite(px)) x = px;
        if (Number.isFinite(py)) y = py;
      }
      return { x, y, width, height };
    },

    async refresh() {
      this.init();
      const lblStatus = document.getElementById('label-multi-monitor-status');
      const mapEl = document.getElementById('display-arrangement-map');
      const boxDetected = document.getElementById('box-detected-monitors');
      const listDetected = document.getElementById('list-detected-monitors');
      this.loading = true;

      let multiData = null;
      let modeInfo = null;
      if (this.hasBridge()) {
        try {
          multiData = await TauriBridge.invoke('get_all_monitors');
        } catch (_) {
          multiData = null;
        }
        try {
          modeInfo = await TauriBridge.invoke('get_display_modes', this.selectedOutput ? { output: this.selectedOutput } : {});
        } catch (_) {
          modeInfo = null;
        }
      }

      if (multiData && Array.isArray(multiData.monitors) && multiData.monitors.length > 0) {
        this.monitors = multiData.monitors;
        this.primaryOutput = multiData.primary_output || '';
        const connected = this.monitors.filter((m) => m.connected);
        if (!this.selectedOutput || !connected.some((m) => m.name === this.selectedOutput)) {
          this.selectedOutput = this.primaryOutput || (connected[0] && connected[0].name) || this.monitors[0].name;
        }
        if (lblStatus) {
          lblStatus.textContent = `${connected.length} ekran bağlı (Birincil: ${this.primaryOutput || 'Belirlenmedi'})`;
        }
      } else if (modeInfo && modeInfo.output) {
        this.monitors = [{
          name: modeInfo.output,
          connected: true,
          is_primary: true,
          current_mode: modeInfo.current_mode || '',
          current_rate: modeInfo.current_rate || '',
          preferred_mode: modeInfo.preferred_mode || '',
          modes: modeInfo.modes || []
        }];
        this.primaryOutput = modeInfo.output;
        this.selectedOutput = modeInfo.output;
        if (lblStatus) lblStatus.textContent = `1 ekran bağlı (Birincil: ${modeInfo.output})`;
      } else {
        this.monitors = [];
        this.primaryOutput = '';
        this.selectedOutput = '';
        if (lblStatus) lblStatus.textContent = 'Ekran arka ucu yanıt vermiyor (önizleme modu)';
      }

      this.renderArrangementMap(mapEl);
      this.renderDetectedChips(boxDetected, listDetected);
      await this.loadModesForSelected(modeInfo);
      this.loading = false;
    },

    renderArrangementMap(mapEl) {
      if (!mapEl) return;
      mapEl.replaceChildren();
      const connected = this.monitors.filter((m) => m.connected);

      if (connected.length === 0) {
        mapEl.classList.remove('is-spatial');
        const empty = document.createElement('div');
        empty.className = 'display-map-empty';
        empty.textContent = 'Bağlı monitör bilgisi alınamadı. Linux oturumunda ekranlar burada düzenlenir.';
        mapEl.appendChild(empty);
        this.updateSelectedBar();
        return;
      }

      const rectEntries = connected.map((m) => ({ monitor: m, rect: this.parseMonitorRect(m) }));
      const hasCoords = rectEntries.every((entry) => entry.rect !== null);
      if (hasCoords && connected.length >= 2) {
        mapEl.classList.add('is-spatial');
        let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
        rectEntries.forEach(({ rect }) => {
          minX = Math.min(minX, rect.x);
          minY = Math.min(minY, rect.y);
          maxX = Math.max(maxX, rect.x + rect.width);
          maxY = Math.max(maxY, rect.y + rect.height);
        });
        const spanW = Math.max(1, maxX - minX);
        const spanH = Math.max(1, maxY - minY);
        const pad = 12;
        const innerW = Math.max(220, (mapEl.clientWidth || 440) - pad * 2);
        const innerH = Math.max(100, 168 - pad * 2);
        const scale = Math.min(innerW / spanW, innerH / spanH);
        const offX = pad + (innerW - spanW * scale) / 2;
        const offY = pad + (innerH - spanH * scale) / 2;

        rectEntries.forEach(({ monitor: m, rect }) => {
          const tile = this._createMonitorTile(m);
          tile.style.left = `${Math.round(offX + (rect.x - minX) * scale)}px`;
          tile.style.top = `${Math.round(offY + (rect.y - minY) * scale)}px`;
          tile.style.width = `${Math.max(88, Math.round(rect.width * scale))}px`;
          tile.style.height = `${Math.max(58, Math.round(rect.height * scale))}px`;
          mapEl.appendChild(tile);
        });
      } else {
        mapEl.classList.remove('is-spatial');
        connected.forEach((m) => mapEl.appendChild(this._createMonitorTile(m)));
      }
      this.updateSelectedBar();
    },

    _createMonitorTile(m) {
      const tile = document.createElement('button');
      tile.type = 'button';
      const isSelected = m.name === this.selectedOutput;
      const isPrimary = Boolean(m.is_primary || m.name === this.primaryOutput);
      tile.className = `display-map-tile${isSelected ? ' selected' : ''}${isPrimary ? ' primary' : ''}`;
      tile.setAttribute('data-output', m.name);
      tile.setAttribute('aria-pressed', String(isSelected));

      const nameEl = document.createElement('span');
      nameEl.className = 'display-map-tile-name';
      nameEl.textContent = m.name;

      const metaEl = document.createElement('span');
      metaEl.className = 'display-map-tile-meta';
      const modeStr = m.current_mode ? String(m.current_mode).replace('x', ' x ') : 'Otomatik';
      const rateStr = m.current_rate ? ` ${parseFloat(m.current_rate)} Hz` : '';
      metaEl.textContent = `${modeStr}${rateStr}`;

      tile.append(nameEl, metaEl);
      if (isPrimary) {
        const tag = document.createElement('span');
        tag.className = 'display-map-tile-tag';
        tag.textContent = 'Birincil';
        tile.appendChild(tag);
      }

      tile.addEventListener('click', () => this.selectOutput(m.name));
      return tile;
    },

    renderDetectedChips(boxDetected, listDetected) {
      if (!boxDetected || !listDetected) return;
      if (this.monitors.length === 0) {
        boxDetected.style.display = 'none';
        return;
      }
      boxDetected.style.display = 'block';
      listDetected.replaceChildren();
      this.monitors.forEach((m) => {
        const chip = document.createElement('button');
        chip.type = 'button';
        const isSelected = m.name === this.selectedOutput;
        chip.className = `display-chip-btn${isSelected ? ' selected' : ''}${m.connected ? '' : ' is-off'}`;
        chip.disabled = !m.connected;
        const statusText = m.connected
          ? `${m.current_mode || 'Bağlı'}${m.is_primary ? ' (Birincil)' : ''}`
          : 'Bağlı değil';
        chip.textContent = `${m.name}: ${statusText}`;
        chip.addEventListener('click', () => this.selectOutput(m.name));
        listDetected.appendChild(chip);
      });
    },

    updateSelectedBar() {
      const lbl = document.getElementById('display-selected-title');
      const btnPri = document.getElementById('btn-make-primary');
      const mon = this.monitors.find((m) => m.name === this.selectedOutput);
      if (lbl) {
        if (mon) {
          const isPri = Boolean(mon.is_primary || mon.name === this.primaryOutput);
          lbl.textContent = `Seçili ekran: ${mon.name}${isPri ? ' (Birincil)' : ''}`;
        } else {
          lbl.textContent = 'Seçili ekran: Yok';
        }
      }
      if (btnPri) {
        const isPri = Boolean(mon && (mon.is_primary || mon.name === this.primaryOutput));
        btnPri.disabled = !mon || !mon.connected || isPri;
      }
    },

    async selectOutput(outputName) {
      this.selectedOutput = outputName;
      this.renderArrangementMap(document.getElementById('display-arrangement-map'));
      this.renderDetectedChips(
        document.getElementById('box-detected-monitors'),
        document.getElementById('list-detected-monitors')
      );
      await this.loadModesForSelected(null);
    },

    async loadModesForSelected(preloaded) {
      const selMode = document.getElementById('ctrl-resolution');
      const selRate = document.getElementById('ctrl-refresh-rate');
      const btnPreferred = document.getElementById('btn-preferred-mode');
      if (!selMode) return;

      const selectedMon = this.monitors.find((m) => m.name === this.selectedOutput);
      let info = preloaded;
      if (!info && this.hasBridge()) {
        try {
          info = await TauriBridge.invoke('get_display_modes', this.selectedOutput ? { output: this.selectedOutput } : {});
        } catch (_) {
          info = null;
        }
      }
      if (selectedMon && (!info || (info.output && info.output !== selectedMon.name))) {
        if (Array.isArray(selectedMon.modes) && selectedMon.modes.length > 0) {
          const normModes = selectedMon.modes
            .map((entry) => {
              if (typeof entry === 'string') {
                const token = entry.trim();
                if (!token) return null;
                return {
                  mode: token,
                  rates: [selectedMon.current_rate || '60'],
                  current: token === selectedMon.current_mode,
                  preferred: Boolean(selectedMon.preferred_mode && token === selectedMon.preferred_mode)
                };
              }
              return entry && entry.mode ? entry : null;
            })
            .filter(Boolean);
          info = {
            output: selectedMon.name,
            current_mode: selectedMon.current_mode || '',
            current_rate: selectedMon.current_rate || '',
            preferred_mode: selectedMon.preferred_mode || '',
            modes: normModes
          };
        }
      }
      this.selectedModesInfo = info;

      if (btnPreferred) {
        btnPreferred.onclick = async () => {
          if (!info || !info.preferred_mode) {
            if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
              ReportManager.showToast('Ekranın önerilen çözünürlüğü bulunamadı.');
            }
            return;
          }
          await this.applySelectedMode('preferred', '', info.output || this.selectedOutput);
        };
      }

      if (!info || !Array.isArray(info.modes) || info.modes.length === 0) {
        selMode.onchange = () => this.applySelectedMode(selMode.value, selRate ? selRate.value : '', this.selectedOutput);
        if (selRate) selRate.onchange = () => this.applySelectedMode(selMode.value, selRate.value, this.selectedOutput);
        return;
      }

      const fillRates = (modeObj) => {
        if (!selRate) return;
        selRate.replaceChildren();
        if (!modeObj) return;
        (modeObj.rates || []).forEach((r) => {
          const opt = document.createElement('option');
          opt.value = r;
          opt.textContent = `${parseFloat(r)} Hz`;
          if (r === info.current_rate) opt.selected = true;
          selRate.appendChild(opt);
        });
      };

      selMode.replaceChildren();
      info.modes.forEach((m) => {
        const opt = document.createElement('option');
        opt.value = m.mode;
        const tags = [];
        if (m.current) tags.push('aktif');
        if (m.preferred || m.mode === info.preferred_mode) tags.push('önerilen');
        opt.textContent = `${String(m.mode).replace('x', ' x ')}${tags.length ? ` (${tags.join(', ')})` : ''}`;
        if (m.mode === info.current_mode) opt.selected = true;
        selMode.appendChild(opt);
        if (m.current) fillRates(m);
      });

      selMode.onchange = () => {
        const nextMode = info.modes.find((m) => m.mode === selMode.value);
        fillRates(nextMode);
        if (nextMode && selRate && selRate.value) {
          this.applySelectedMode(selMode.value, selRate.value, info.output || this.selectedOutput);
        }
      };
      if (selRate) {
        selRate.onchange = () => this.applySelectedMode(selMode.value, selRate.value, info.output || this.selectedOutput);
      }
    },

    async applySelectedMode(mode, rate, output) {
      const targetOutput = output || (this.selectedModesInfo && this.selectedModesInfo.output) || this.selectedOutput || '';
      const mon = this.monitors.find((m) => m.name === targetOutput);
      const prevMode = (this.selectedModesInfo && this.selectedModesInfo.output === targetOutput && this.selectedModesInfo.current_mode)
        || (mon && mon.current_mode)
        || null;
      const prevRate = (this.selectedModesInfo && this.selectedModesInfo.output === targetOutput && this.selectedModesInfo.current_rate)
        || (mon && mon.current_rate)
        || null;

      this.pendingRevert = { output: targetOutput, mode: prevMode, rate: prevRate };
      try {
        const res = await TauriBridge.invoke('set_display_mode', {
          mode,
          rate: rate || '',
          output: targetOutput
        });
        const after = (res && typeof res === 'object') ? Number(res.revert_after) || 15 : 15;
        this.startRevertCountdown(after);
      } catch (err) {
        this.pendingRevert = null;
        if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
          ReportManager.showToast(`Ekran modu uygulanamadı: ${err.message || err}`, 'error');
        }
      }
    },

    startRevertCountdown(sec) {
      const bar = document.getElementById('display-revert-bar');
      const label = document.getElementById('display-revert-label');
      if (!bar) return;
      if (this.revertTimer) {
        clearInterval(this.revertTimer);
        this.revertTimer = null;
      }
      if (!sec || sec <= 0) {
        bar.style.display = 'none';
        return;
      }
      let left = Math.round(sec);
      const tick = () => {
        if (label) {
          label.textContent = `Ekran modu uygulandı. ${left} saniye içinde onaylanmazsa eski ayara dönülecek.`;
        }
      };
      tick();
      bar.style.display = 'flex';
      this.revertTimer = setInterval(() => {
        left -= 1;
        if (left <= 0) {
          this.revertNow();
          return;
        }
        tick();
      }, 1000);
    },

    async confirmNow() {
      if (this.revertTimer) {
        clearInterval(this.revertTimer);
        this.revertTimer = null;
      }
      const bar = document.getElementById('display-revert-bar');
      if (bar) bar.style.display = 'none';
      try {
        await TauriBridge.invoke('confirm_display_mode');
        this.pendingRevert = null;
        if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
          ReportManager.showToast('Ekran ayarı kalıcı olarak kaydedildi.');
        }
      } catch (err) {
        if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
          ReportManager.showToast(`Onay gönderilemedi: ${err.message || err}`, 'error');
        }
      }
    },

    async revertNow() {
      if (this.revertTimer) {
        clearInterval(this.revertTimer);
        this.revertTimer = null;
      }
      const bar = document.getElementById('display-revert-bar');
      const payload = this.pendingRevert && this.pendingRevert.output
        ? {
          output: this.pendingRevert.output,
          mode: this.pendingRevert.mode || undefined,
          rate: this.pendingRevert.rate || undefined
        }
        : {};
      try {
        await TauriBridge.invoke('revert_display_mode', payload);
        if (bar) bar.style.display = 'none';
        this.pendingRevert = null;
        if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
          ReportManager.showToast('Önceki ekran çözünürlüğüne dönüldü.');
        }
        this.refresh();
      } catch (err) {
        if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
          ReportManager.showToast(`Ekran modu geri alınamadı: ${err.message || err}`, 'error');
        }
      }
    },

    async applyLayout(overridePrimary) {
      const selLayout = document.getElementById('ctrl-multi-monitor-layout');
      const btnApply = document.getElementById('btn-apply-multimonitor');
      const layout = (selLayout && selLayout.value) || 'auto';
      const connected = this.monitors.filter((m) => m.connected).map((m) => m.name);
      const primary = overridePrimary || this.primaryOutput || this.selectedOutput || connected[0] || undefined;
      const secondary = connected.find((name) => name !== primary) || undefined;

      if (btnApply) {
        btnApply.disabled = true;
        btnApply.textContent = 'Uygulanıyor...';
      }
      try {
        const res = await TauriBridge.invoke('set_multi_monitor_layout', { layout, primary, secondary });
        if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
          ReportManager.showToast(String(res || 'Ekran düzeni uygulandı.'));
        }
        setTimeout(() => this.refresh(), 800);
      } catch (err) {
        if (typeof ReportManager !== 'undefined' && ReportManager.showToast) {
          ReportManager.showToast(`Ekran düzeni uygulanamadı: ${err.message || err}`, 'error');
        }
      } finally {
        if (btnApply) {
          btnApply.disabled = false;
          btnApply.textContent = 'Uygula';
        }
      }
    },

    async makeSelectedPrimary() {
      if (!this.selectedOutput) return;
      await this.applyLayout(this.selectedOutput);
    },

    async applyScale(percent, persist = true) {
      const pct = Math.max(75, Math.min(200, Number(percent) || 100));
      // style.zoom hit-test ve koordinatları bozduğu için temizlenir; DPI + CSS ölçek kullanılır.
      document.documentElement.style.zoom = '';
      document.documentElement.style.setProperty('--ui-scale', String(pct / 100));
      document.documentElement.style.fontSize = `${Math.round(16 * (pct / 100) * 100) / 100}px`;
      if (persist && typeof SafeStorage !== 'undefined') {
        SafeStorage.setItem('ankora_display_scale', String(pct));
      }
      if (this.hasBridge()) {
        try {
          await TauriBridge.invoke('set_display_scale', { percent: pct });
        } catch (err) {
          if (persist && typeof ReportManager !== 'undefined' && ReportManager.showToast) {
            ReportManager.showToast(`Ölçek uygulanamadı: ${err.message || err}`, 'error');
          }
        }
      }
    },

    setBrightness(val, persist = true) {
      const level = Math.max(20, Math.min(100, parseInt(val, 10) || 100));
      const label = document.getElementById('brightness-val-label');
      const slider = document.getElementById('ctrl-brightness');
      const quickSlider = document.getElementById('quick-brightness-slider');
      const quickLabel = document.getElementById('quick-brightness-label');
      const dimmer = document.getElementById('screen-dimmer');

      if (label) label.textContent = `%${level}`;
      if (slider && slider.value !== String(level)) slider.value = String(level);
      if (quickSlider && quickSlider.value !== String(level)) quickSlider.value = String(level);
      if (quickLabel) quickLabel.textContent = `%${level}`;
      if (dimmer) {
        const dimOpacity = ((100 - level) / 100) * 0.72;
        dimmer.style.display = dimOpacity > 0.005 ? 'block' : 'none';
        dimmer.style.opacity = String(dimOpacity);
      }
      if (persist && typeof SafeStorage !== 'undefined') {
        SafeStorage.setItem('ankora_brightness', String(level));
      }
      if (this.hasBridge()) {
        TauriBridge.invoke('set_brightness', { level }).catch(() => {});
      }
    },

    setNightLight(enabled, persist = true) {
      const on = Boolean(enabled);
      const chkNight = document.getElementById('ctrl-night');
      const qsNight = document.getElementById('qs-nightlight-toggle');
      const qsNightSub = document.getElementById('qs-nightlight-sub');
      if (chkNight) chkNight.checked = on;
      if (qsNight) qsNight.classList.toggle('active', on);
      if (qsNightSub) qsNightSub.textContent = on ? 'Açık' : 'Kapalı';
      document.documentElement.classList.toggle('ankora-night-light', on);
      if (persist && typeof SafeStorage !== 'undefined') {
        SafeStorage.setItem('ankora_night_light', on ? '1' : '0');
      }
      if (this.hasBridge()) {
        TauriBridge.invoke('set_night_light', { enabled: on }).catch(() => {});
      }
    }
  };

  window.DisplayManager = DisplayManager;
})();
