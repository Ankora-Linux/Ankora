// Ayaz DE Ana Başlatıcı (Orchestrator)
// Tüm alt modüller src/js/*.js altında sorumluluklarına göre ayrılmıştır.
(() => {
  'use strict';

  function loadOptionalAsset(type, href) {
    return new Promise((resolve) => {
      if (type === 'css') {
        if (document.querySelector(`link[href^="${href}"]`)) return resolve();
        const link = document.createElement('link');
        link.rel = 'stylesheet';
        link.href = `${href}?v=5.2.0`;
        link.onload = resolve;
        link.onerror = resolve;
        document.head.appendChild(link);
        return;
      }
      if (document.querySelector(`script[src^="${href}"]`)) return resolve();
      const s = document.createElement('script');
      s.src = `${href}?v=5.2.0`;
      s.onload = resolve;
      s.onerror = resolve;
      document.body.appendChild(s);
    });
  }

  async function boot() {
    await Promise.all([
      loadOptionalAsset('css', 'guide-store.css'),
      loadOptionalAsset('js', 'js/guide.js'),
      loadOptionalAsset('js', 'js/store-modern.js'),
      loadOptionalAsset('js', 'js/settings-hw.js')
    ]);
    if (typeof SettingsHwEnhancer !== 'undefined') {
      safeInit('SettingsHwEnhancer', () => SettingsHwEnhancer.init());
    }
    const surfaceRole = (typeof SurfaceRoles !== 'undefined' && typeof SurfaceRoles.parseFromLocation === 'function')
      ? SurfaceRoles.parseFromLocation()
      : null;
    if (surfaceRole) {
      safeInit('SurfaceRoles', () => SurfaceRoles.boot(surfaceRole));
      window.SurfaceRoles = SurfaceRoles;
      window.ShellSurfaces = (typeof ShellSurfaces !== 'undefined') ? ShellSurfaces : null;
      return;
    }
    let standaloneWin = null;
    let isStandaloneBubble = false;
    const hasNativeBridge = Boolean(
      window.__TAURI__ ||
      window.__TAURI_INTERNALS__ ||
      (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.ayazIpc) ||
      (window.location && window.location.origin && window.location.origin.includes('49152'))
    );
    if (hasNativeBridge) {
      try {
        standaloneWin = await TauriBridge.invoke('get_standalone_app');
        if (standaloneWin) {
          isStandaloneBubble = Boolean(await TauriBridge.invoke('is_standalone_bubble'));
        }
      } catch (e) { /* web önizleme fallback */ }
    }
    if (!standaloneWin) {
      const qs = new URLSearchParams(window.location.search);
      const qApp = qs.get('app');
      if (qApp && /^[a-z0-9-]+$/i.test(qApp)) {
        const low = qApp.toLowerCase();
        if (low === 'ai-bubble' || low === 'bubble') {
          standaloneWin = 'win-ai';
          isStandaloneBubble = true;
        } else {
          standaloneWin = low.startsWith('win-') ? low : `win-${low}`;
          if (qs.get('bubble') === '1') isStandaloneBubble = true;
        }
      }
    }
    const isStandalone = Boolean(standaloneWin);
    window.__AYAZ_STANDALONE_WIN__ = standaloneWin || null;
    window.__AYAZ_STANDALONE_BUBBLE__ = isStandaloneBubble;
    if (isStandalone) {
      document.body.classList.add('standalone-app');
      if (isStandaloneBubble) {
        document.body.classList.add('standalone-ai-bubble');
      }
    }

    // Oturum işareti en başta okunur: çökme sayacı ve geri yükleme
    // kararı diğer modüllerden önce belirlenir.
    if (!isStandalone) {
      safeInit('Session', () => SessionManager.begin());
    }

    // 1. Temel pencere yöneticisini ve masaüstü kontrollerini ÖNCELİKLİ ve GARANTİ olarak başlat
    safeInit('WindowManager', () => WindowManager.init());
    if (!isStandalone) {
      safeInit('FocusGuard', () => typeof FocusGuard !== 'undefined' && FocusGuard.init());
      safeInit('WindowSwitcher', () => typeof WindowSwitcher !== 'undefined' && WindowSwitcher.init());
      safeInit('DesktopControls', () => initDesktopControls());
    }
    safeInit('ThemeManager', () => ThemeManager.init());
    if (!isStandalone) {
      safeInit('Studio', () => Studio.init());
      safeInit('PanelPrefs', () => PanelPrefs.load());
    }

    // 2. Diğer sistem uygulamalarını ve arka plan servislerini bağımsız olarak güvenle çalıştır
    if (!isStandalone) {
      safeInit('XdgDesktopEngine', () => XdgDesktopEngine.init());
    }
    if (!isStandalone || standaloneWin === 'win-store' || standaloneWin === 'win-welcome') {
      safeInit('StoreManager', () => StoreManager.init());
      safeInit('StoreModernEnhancer', () => typeof StoreModernEnhancer !== 'undefined' && StoreModernEnhancer.init());
    }
    if (!isStandalone || standaloneWin === 'win-terminal') {
      safeInit('Terminal', () => Terminal.init());
    }
    if (!isStandalone || standaloneWin === 'win-office') {
      safeInit('OfficeManager', () => OfficeManager.init());
    }
    if (!isStandalone || standaloneWin === 'win-files') {
      safeInit('FileManager', () => FileManager.init());
    }
    if (!isStandalone) {
      safeInit('DesktopFiles', () => {
        DesktopFiles.refresh();
        // Rust inotify olayı aktifse anlık yenileme yapılır; yoklama yedek olarak seyreltilir.
        let desktopEventActive = false;
        if (typeof TauriBridge !== 'undefined' && typeof TauriBridge.listen === 'function') {
          try {
            const maybe = TauriBridge.listen('ankora://desktop-changed', () => {
              if (!document.hidden) DesktopFiles.refresh();
            });
            if (maybe) desktopEventActive = true;
          } catch (_) {}
        }
        const desktopPollMs = desktopEventActive ? 120000 : 30000;
        setInterval(() => {
          if (!document.hidden && !(window.LockManager && window.LockManager.isLocked)) {
            DesktopFiles.refresh();
          }
        }, desktopPollMs);
      });
    }
    // Faz tahta ve dokunmatik dizüstü: parmak hedefleri + uzun-basım sağ tık.
    safeInit('Touch', () => {
      TouchHelpers.markTouchCapable();
      TouchHelpers.initLongPress();
    });
    if (!isStandalone || standaloneWin === 'win-ai' || standaloneWin === 'win-welcome') {
      safeInit('AIAgent', () => {
        AIAgent.init();
        LinksManager.init();
        LinksManager.cleanupSecrets();
      });
    }
    if (!isStandalone || standaloneWin === 'win-welcome') {
      safeInit('WelcomeManager', () => WelcomeManager.init());
      safeInit('OobeWizard', () => typeof OobeWizard !== 'undefined' && OobeWizard.init());
    }
    if (!isStandalone || standaloneWin === 'win-guide') {
      safeInit('GuideManager', () => typeof GuideManager !== 'undefined' && GuideManager.init());
    }
    if (!isStandalone || standaloneWin === 'win-phone-connect') {
      safeInit('PhoneConnectManager', () => typeof PhoneConnectManager !== 'undefined' && PhoneConnectManager.init());
    }
    if (!isStandalone || standaloneWin === 'win-webapp-store') {
      safeInit('WebAppStoreManager', () => typeof WebAppStoreManager !== 'undefined' && WebAppStoreManager.init());
    }
    if (!isStandalone || standaloneWin === 'win-gaming-hub') {
      safeInit('GamingHubManager', () => typeof GamingHubManager !== 'undefined' && GamingHubManager.init());
    }
    if (!isStandalone || standaloneWin === 'win-installer') {
      safeInit('InstallerWizard', () => InstallerWizard.init());
    }
    if (!isStandalone || standaloneWin === 'win-settings') {
      safeInit('SettingsManager', () => SettingsManager.init());
    }
    if (!isStandalone || standaloneWin === 'win-updater') {
      safeInit('UpdaterManager', () => UpdaterManager.init());
    }
    if (!isStandalone || standaloneWin === 'win-taskmgr') {
      safeInit('TaskManager', () => TaskManager.init());
    }
    if (!isStandalone || standaloneWin === 'win-notepad') {
      safeInit('NotepadManager', () => NotepadManager.init());
    }
    if (!isStandalone || standaloneWin === 'win-calc') {
      safeInit('CalcManager', () => CalcManager.init());
    }
    if (!isStandalone || standaloneWin === 'win-browser') {
      safeInit('BrowserManager', () => BrowserManager.init());
    }
    if (!isStandalone) {
      safeInit('WidgetManager', () => WidgetManager.init());
      safeInit('MemoryManager', () => MemoryManager.init());
      safeInit('RamOptimizer', () => typeof RamOptimizer !== 'undefined' && RamOptimizer.init());
      safeInit('Radio', () => RadioManager.init());
    }
    safeInit('ReportManager', () => ReportManager.init());
    if (!isStandalone) {
      safeInit('LockManager', () => LockManager.init());
      safeInit('ScreenshotManager', () => ScreenshotManager.init());
      safeInit('PowerManager', () => PowerManager.init());
      safeInit('ClipboardManager', () => ClipboardManager.init());
      safeInit('UsbDriveWatcher', () => UsbDriveWatcher.init());
    }
    if (!isStandalone || standaloneWin === 'win-files') {
      safeInit('DriveStore', () => typeof DriveStore !== 'undefined' && DriveStore.init());
    }
    if (!isStandalone) {
      safeInit('ShellSurfaces', () => typeof ShellSurfaces !== 'undefined' && ShellSurfaces.init());
      safeInit('ShortcutManager', () => ShortcutManager.init());
      safeInit('NotificationManager', () => NotificationManager.init());
      safeInit('AudioDeviceManager', () => AudioDeviceManager.init());
      safeInit('BluetoothManager', () => BluetoothManager.init());
      safeInit('SpotlightManager', () => SpotlightManager.init());
      safeInit('MprisManager', () => MprisManager.init());
      safeInit('SystrayManager', () => SystrayManager.init());
    }
    if (!isStandalone || standaloneWin === 'win-flasher') {
      safeInit('FlasherManager', () => FlasherManager.init());
    }
    if (!isStandalone || standaloneWin === 'win-settings') {
      safeInit('DisplayManager', () => typeof DisplayManager !== 'undefined' && DisplayManager.init());
      safeInit('SnapshotManager', () => SnapshotManager.init());
      safeInit('UsersManager', () => UsersManager.init());
    }
    if (!isStandalone) {
      safeInit('MenuEditor', () => MenuEditor.init());
      safeInit('DynamicIsland', () => DynamicIsland.init());
    }

    if (isStandalone) {
      safeInit('StandaloneOpen', () => {
        WindowManager.open(standaloneWin);
        if (standaloneWin === 'win-ai') {
          const aiWin = document.getElementById('win-ai');
          if (isStandaloneBubble && aiWin) {
            aiWin.classList.add('sidebar-collapsed');
          }
          setTimeout(() => {
            const inp = document.getElementById('ai-prompt-input');
            if (inp) inp.focus();
          }, 150);
          if (isStandaloneBubble) {
            document.addEventListener('keydown', (e) => {
              if (e.key !== 'Escape') return;
              const confirmModal = document.getElementById('confirm-modal');
              if (confirmModal && confirmModal.classList.contains('open')) {
                confirmModal.classList.remove('open');
                return;
              }
              const drawer = document.getElementById('ai-config-drawer');
              if (drawer && drawer.classList.contains('open')) {
                drawer.classList.remove('open');
                return;
              }
              TauriBridge.invoke('exit_standalone_app').catch(() => {});
            });
          }
        }
      });
    } else {
      // 3. Kayıtlı oturum geri yüklenir; çökme sayacı eşiği aşıldıysa
      // SessionManager.restore bunu kendi içinde değerlendirir.
      safeInit('SessionRestore', () => SessionManager.restore());

      // Açılışta kilit: yalnız PIN gerçekten ayarlıysa. İlk açılışta PIN yoksa
      // kullanıcıyı kilitleyip Hoş Geldiniz penceresini zorla açmayız.
      safeInit('StartupLock', () => {
        if (SafeStorage.getItem('ankora_lock_on_startup') === '0') return;
        setTimeout(async () => {
          if (typeof LockManager === 'undefined' || !LockManager.overlay) return;
          if (LockManager.isLocked || LockManager.overlay.classList.contains('show')) return;
          let configured = false;
          try {
            configured = await TauriBridge.invoke('is_lock_configured');
          } catch (e) {
            return;
          }
          if (configured) LockManager.lock();
        }, 1200);
      });
    }

    // Ayaz DE modüllerini pencere nesnesine bağla (test, otomasyon ve dış kontrol)
    window.AyazDE = {
      WindowManager,
      ThemeManager,
      ShortcutManager,
      NotificationManager,
      AudioDeviceManager,
      BluetoothManager,
      SpotlightManager,
      ScreenshotManager,
      PowerManager,
      ReportManager,
      InstallerWizard,
      UpdaterManager,
      TaskManager,
      AIAgent,
      Terminal,
      ClipboardManager,
      UsbDriveWatcher,
      DriveStore: (typeof DriveStore !== 'undefined') ? DriveStore : null,
      DisplayManager: (typeof DisplayManager !== 'undefined') ? DisplayManager : null,
      FocusGuard: (typeof FocusGuard !== 'undefined') ? FocusGuard : null,
      KiyiShelf: (typeof KiyiShelf !== 'undefined') ? KiyiShelf : null,
      WindowSwitcher: (typeof WindowSwitcher !== 'undefined') ? WindowSwitcher : null,
      ShellSurfaces: (typeof ShellSurfaces !== 'undefined') ? ShellSurfaces : null,
      SurfaceRoles: (typeof SurfaceRoles !== 'undefined') ? SurfaceRoles : null,
      RamOptimizer: (typeof RamOptimizer !== 'undefined') ? RamOptimizer : null,
      MprisManager,
      SystrayManager,
      FlasherManager,
      SnapshotManager,
      StoreManager,
      DynamicIsland
    };
    window.DynamicIsland = DynamicIsland;
    window.WindowManager = WindowManager;
    window.FileManager = FileManager;
    window.StoreManager = StoreManager;
    window.ThemeManager = ThemeManager;
    window.Studio = Studio;
    window.ShortcutManager = ShortcutManager;
    window.NotificationManager = NotificationManager;
    window.AudioDeviceManager = AudioDeviceManager;
    window.BluetoothManager = BluetoothManager;
    window.SpotlightManager = SpotlightManager;
    window.ScreenshotManager = ScreenshotManager;
    window.PowerManager = PowerManager;
    window.ClipboardManager = ClipboardManager;
    window.UsbDriveWatcher = UsbDriveWatcher;
    window.DriveStore = (typeof DriveStore !== 'undefined') ? DriveStore : null;
    window.DisplayManager = (typeof DisplayManager !== 'undefined') ? DisplayManager : null;
    window.FocusGuard = (typeof FocusGuard !== 'undefined') ? FocusGuard : null;
    window.KiyiShelf = (typeof KiyiShelf !== 'undefined') ? KiyiShelf : null;
    window.WindowSwitcher = (typeof WindowSwitcher !== 'undefined') ? WindowSwitcher : null;
    window.ShellSurfaces = (typeof ShellSurfaces !== 'undefined') ? ShellSurfaces : null;
    window.SurfaceRoles = (typeof SurfaceRoles !== 'undefined') ? SurfaceRoles : null;
    window.RamOptimizer = (typeof RamOptimizer !== 'undefined') ? RamOptimizer : null;
    window.MprisManager = MprisManager;
    window.SystrayManager = SystrayManager;
    window.FlasherManager = FlasherManager;
    window.SnapshotManager = SnapshotManager;
    window.MenuEditor = MenuEditor;
    window.UsersManager = UsersManager;
    window.XdgDesktopEngine = XdgDesktopEngine;
    window.WorkspaceManager = WorkspaceManager;
    window.AppPinManager = AppPinManager;
    window.SafeStorage = SafeStorage;
    window.TauriBridge = TauriBridge;
    window.WeatherManager = (typeof WeatherManager !== 'undefined') ? WeatherManager : null;
    window.ReportManager = (typeof ReportManager !== 'undefined') ? ReportManager : null;
    window.IconResolver = IconResolver;

    // Satır içi onclick kaldırıldı (CSP: script-src 'self').
    // Paket yükleyici "İptal" düğmesi burada bağlanır.
    const pkgCancelBtn = document.getElementById('btn-pkg-inst-cancel');
    if (pkgCancelBtn) {
      pkgCancelBtn.addEventListener('click', () => WindowManager.close('win-pkg-installer'));
    }

    // Açılışta kapalı duran pencereleri boşta DOM'dan ayır (RAM ve çizim yükü düşer).
    if (!isStandalone && typeof WindowManager.detachClosedWindowsOnIdle === 'function') {
      WindowManager.detachClosedWindowsOnIdle();
    }
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', boot);
  } else {
    boot();
  }
})();
