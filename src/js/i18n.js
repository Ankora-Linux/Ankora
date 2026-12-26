/* Ankora Linux 5.2 Spark - Çalışma zamanı TR / EN arayüz çeviri motoru.
 * Hafif, ek zamanlayıcı (polling) oluşturmayan, olay güdümlü i18n katmanı.
 */
(function (window) {
  'use strict';

  const STORAGE_KEY = 'ankora_lang';
  const TEXT_ORIGINAL = new WeakMap();
  const ATTR_ORIGINAL = new WeakMap();

  const MESSAGES = {
    tr: {
      palette_aria: 'Ankora Komut Merkezi',
      palette_placeholder: 'Uygulama, dosya, ayar, hesaplama veya AI sorusu...',
      palette_hint: 'Enter: çalıştır  |  Esc: kapat  |  Alt+Space',
      palette_empty: 'Eşleşen sonuç bulunamadı. Yerel veya Antigravity AI ile sormak için Enter tuşuna basın.',
      palette_cat_app: 'Uygulama',
      palette_cat_setting: 'Sistem Ayarı',
      palette_cat_calc: 'Hesap',
      palette_cat_ai: 'AI Asistanı',
      palette_cat_file: 'Dosya',
      palette_calc_copy: 'Sonucu kopyala',
      palette_ai_ask: 'AI asistanına sor',
      palette_ai_antigravity: 'Antigravity / AI sohbetini aç',
      palette_doctor_explain: 'ankora-doctor çıktısını sade dille açıkla',
      quicklook_aria: 'Hızlı Bakış önizleme',
      quicklook_title: 'Hızlı Bakış',
      quicklook_empty: 'Önizlenecek dosya seçilmedi.',
      quicklook_unsupported: 'Bu dosya türü için doğrudan önizleme yok.',
      quicklook_open: 'Uygulamada aç',
      quicklook_hint: 'Space veya Esc ile kapat',
      snap_aria: 'Pencere yerleştirme seçenekleri',
      snap_title: 'Pencere Yerleştirme',
      snap_left: 'Sol yarı',
      snap_right: 'Sağ yarı',
      snap_top: 'Üst yarı',
      snap_bottom: 'Alt yarı',
      snap_tl: 'Sol üst',
      snap_tr: 'Sağ üst',
      snap_bl: 'Sol alt',
      snap_br: 'Sağ alt',
      snap_focus: 'Odak modu',
      snap_max: 'Tam ekran',
      island_aria: 'Dinamik Ada denetimleri',
      island_dnd: 'Rahatsız Etmeyin',
      island_dnd_on: 'Sessiz',
      island_dnd_off: 'Açık',
      island_drop: 'Dosya rafı',
      island_drop_empty: 'Dosya bırakın',
      island_drop_clear: 'Rafı temizle',
      island_privacy_mic: 'Mikrofon etkin',
      island_privacy_rec: 'Ekran kaydı etkin',
      oobe_layout_title: 'Başlamadan önce alışkanlığınızı seçin',
      oobe_layout_sub: 'Dil ve masaüstü düzenini istediğiniz an Ayarlar ekranından değiştirebilirsiniz.',
      oobe_win_title: 'Windows düzeni',
      oobe_win_desc: 'Alt panel, klasik menü ve sağda sistem tepsisi.',
      oobe_mac_title: 'macOS düzeni',
      oobe_mac_desc: 'Üst çubuk ve ortalanmış uygulama yuvası.',
      oobe_focus_title: 'Sade Odak',
      oobe_focus_desc: 'Sakin, sade ve dikkat dağıtmayan çalışma yüzeyi.',
      oobe_done: 'Seçimi Uygula',
      oobe_close: 'Kapat',
      oobe_lang_label: 'Arayüz dili',
      pin_add: 'Görev çubuğuna sabitle',
      pin_remove: 'Görev çubuğundan kaldır',
      toast_pinned: 'Uygulama görev çubuğuna eklendi.',
      toast_unpinned: 'Panel simgesi kaldırıldı.',
      toast_lang_tr: 'Arayüz dili Türkçe olarak ayarlandı.',
      toast_lang_en: 'Interface language switched to English.',
      toast_copied: 'Panoya kopyalandı.'
    },
    en: {
      palette_aria: 'Ankora Command Center',
      palette_placeholder: 'Search apps, files, settings, math, or ask AI...',
      palette_hint: 'Enter: run  |  Esc: close  |  Alt+Space',
      palette_empty: 'No matching results. Press Enter to ask local or Antigravity AI.',
      palette_cat_app: 'App',
      palette_cat_setting: 'Setting',
      palette_cat_calc: 'Calc',
      palette_cat_ai: 'AI Assistant',
      palette_cat_file: 'File',
      palette_calc_copy: 'Copy result',
      palette_ai_ask: 'Ask AI assistant',
      palette_ai_antigravity: 'Open Antigravity / AI chat',
      palette_doctor_explain: 'Explain ankora-doctor output in plain words',
      quicklook_aria: 'Quick Look preview',
      quicklook_title: 'Quick Look',
      quicklook_empty: 'No file selected for preview.',
      quicklook_unsupported: 'Inline preview is not available for this file type.',
      quicklook_open: 'Open in app',
      quicklook_hint: 'Press Space or Esc to close',
      snap_aria: 'Window snap layout options',
      snap_title: 'Snap Layouts',
      snap_left: 'Left half',
      snap_right: 'Right half',
      snap_top: 'Top half',
      snap_bottom: 'Bottom half',
      snap_tl: 'Top left',
      snap_tr: 'Top right',
      snap_bl: 'Bottom left',
      snap_br: 'Bottom right',
      snap_focus: 'Focus mode',
      snap_max: 'Maximize',
      island_aria: 'Dynamic Island controls',
      island_dnd: 'Do Not Disturb',
      island_dnd_on: 'Muted',
      island_dnd_off: 'On',
      island_drop: 'Drop Zone',
      island_drop_empty: 'Drop files here',
      island_drop_clear: 'Clear shelf',
      island_privacy_mic: 'Microphone active',
      island_privacy_rec: 'Screen recording active',
      oobe_layout_title: 'Choose your familiar layout',
      oobe_layout_sub: 'You can change language and layout anytime from Settings.',
      oobe_win_title: 'Windows layout',
      oobe_win_desc: 'Bottom panel, classic menu, and right system tray.',
      oobe_mac_title: 'macOS layout',
      oobe_mac_desc: 'Top menu bar with a centered floating dock.',
      oobe_focus_title: 'Minimal Focus',
      oobe_focus_desc: 'Quiet workspace with fewer visual distractions.',
      oobe_done: 'Apply Layout',
      oobe_close: 'Close',
      oobe_lang_label: 'Interface language',
      pin_add: 'Pin to taskbar',
      pin_remove: 'Unpin from taskbar',
      toast_pinned: 'Pinned to taskbar.',
      toast_unpinned: 'Removed from taskbar.',
      toast_lang_tr: 'Arayüz dili Türkçe olarak ayarlandı.',
      toast_lang_en: 'Interface language switched to English.',
      toast_copied: 'Copied to clipboard.'
    }
  };

  // Sabit Türkçe arayüz etiketlerinin çalışma anı İngilizce karşılıkları.
  const PHRASE_EN = {
    'Dosyalar': 'Files',
    'Yazılım Mağazası': 'Software Store',
    'Mağaza': 'Store',
    'Ayarlar': 'Settings',
    'Uçbirim': 'Terminal',
    'Terminal': 'Terminal',
    'Çöp Kutusu': 'Trash',
    'Not Defteri': 'Notes',
    'Belgeler': 'Documents',
    'İndirilenler': 'Downloads',
    'Masaüstü': 'Desktop',
    'Resimler': 'Pictures',
    'Müzik': 'Music',
    'Videolar': 'Videos',
    'Ev': 'Home',
    'Başlat': 'Start',
    'Ara': 'Search',
    'Kapat': 'Close',
    'İptal': 'Cancel',
    'Kaydet': 'Save',
    'Uygula': 'Apply',
    'Yenile': 'Refresh',
    'Sil': 'Delete',
    'Geri Yükle': 'Restore',
    'Çalıştır': 'Run',
    'Bağlan': 'Connect',
    'Göster': 'Show',
    'Gizle': 'Hide',
    'Tamam': 'OK',
    'Devam': 'Continue',
    'İleri': 'Next',
    'Geri': 'Back',
    'Birlikte Aç': 'Open With',
    'Bu dosyayı açmak için bir uygulama seçin:': 'Choose an app to open this file:',
    'Özel Komut İle Çalıştır:': 'Run with custom command:',
    'Wi-Fi Ağına Bağlan': 'Connect to Wi-Fi',
    'Ağ Parolası': 'Network Password',
    'Kablosuz Ağ': 'Wireless Network',
    'Sistem': 'System',
    'Görünüm': 'Appearance',
    'Güvenlik': 'Security',
    'Güncelleme': 'Updates',
    'Güncellemeler': 'Updates',
    'Hakkında': 'About',
    'Sabitlemeler': 'Pinned',
    'Tüm Uygulamalar': 'All Apps',
    'Sık Kullanılanlar': 'Favorites',
    'Kilitle': 'Lock',
    'Oturumu Kapat': 'Sign Out',
    'Yeniden Başlat': 'Restart',
    'Bilgisayarı Kapat': 'Shut Down',
    'Ankora Karşılayıcı': 'Ankora Welcome',
    'Sistemi Kur': 'Install System',
    'Aydınlık': 'Light',
    'Karanlık': 'Dark',
    'Dil': 'Language',
    'Ekran': 'Display',
    'Ses': 'Sound',
    'Ağ': 'Network',
    'Pil': 'Battery',
    'Depolama': 'Storage',
    'Klavye': 'Keyboard',
    'Fare': 'Mouse',
    'Ankora AI': 'Ankora AI',
    'Sistem Doktoru': 'System Doctor',
    'Telefon Bağlantısı': 'Phone Bridge'
  };

  let hasSavedLang = false;
  let hasTranslatedNonTr = false;

  function getSavedLang() {
    try {
      const v = (window.SafeStorage ? window.SafeStorage.getItem(STORAGE_KEY) : localStorage.getItem(STORAGE_KEY));
      if (v === 'en' || v === 'tr') {
        hasSavedLang = true;
        return v;
      }
    } catch (e) {}
    return 'tr';
  }

  let currentLang = getSavedLang();

  function t(key, fallback) {
    const dict = MESSAGES[currentLang] || MESSAGES.tr;
    return dict[key] || MESSAGES.tr[key] || fallback || key;
  }

  function applyDataI18n() {
    document.querySelectorAll('[data-i18n]').forEach((el) => {
      const key = el.getAttribute('data-i18n');
      if (key) el.textContent = t(key, el.textContent);
    });
    document.querySelectorAll('[data-i18n-placeholder]').forEach((el) => {
      const key = el.getAttribute('data-i18n-placeholder');
      if (key) el.setAttribute('placeholder', t(key, el.getAttribute('placeholder') || ''));
    });
    document.querySelectorAll('[data-i18n-title]').forEach((el) => {
      const key = el.getAttribute('data-i18n-title');
      if (key) el.setAttribute('title', t(key, el.getAttribute('title') || ''));
    });
  }

  function translateTextNodes(lang) {
    if (!document.body) return;
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT, {
      acceptNode(node) {
        const p = node.parentElement;
        if (!p) return NodeFilter.FILTER_REJECT;
        const tag = p.tagName;
        if (tag === 'SCRIPT' || tag === 'STYLE' || tag === 'CODE' || tag === 'PRE' || tag === 'TEXTAREA') {
          return NodeFilter.FILTER_REJECT;
        }
        if (p.hasAttribute('data-i18n') || p.closest('#spark-cmd-overlay')) {
          return NodeFilter.FILTER_REJECT;
        }
        const trimmed = (node.nodeValue || '').trim();
        if (!trimmed || trimmed.length > 90) return NodeFilter.FILTER_REJECT;
        return NodeFilter.FILTER_ACCEPT;
      }
    });

    let node;
    while ((node = walker.nextNode())) {
      const orig = TEXT_ORIGINAL.has(node) ? TEXT_ORIGINAL.get(node) : node.nodeValue;
      if (!TEXT_ORIGINAL.has(node)) {
        TEXT_ORIGINAL.set(node, orig);
      }
      const key = orig.trim();
      if (lang === 'en' && PHRASE_EN[key]) {
        const leading = orig.match(/^\s*/)[0];
        const trailing = orig.match(/\s*$/)[0];
        node.nodeValue = leading + PHRASE_EN[key] + trailing;
      } else if (lang === 'tr' && TEXT_ORIGINAL.has(node)) {
        node.nodeValue = orig;
      }
    }

    document.querySelectorAll('[title], [placeholder], [aria-label]').forEach((el) => {
      if (el.hasAttribute('data-i18n-title') || el.hasAttribute('data-i18n-placeholder')) return;
      ['title', 'placeholder', 'aria-label'].forEach((attr) => {
        if (!el.hasAttribute(attr)) return;
        let saved = ATTR_ORIGINAL.get(el);
        if (!saved) {
          saved = {};
          ATTR_ORIGINAL.set(el, saved);
        }
        if (!(attr in saved)) saved[attr] = el.getAttribute(attr);
        const raw = saved[attr];
        const trimmed = (raw || '').trim();
        if (lang === 'en' && PHRASE_EN[trimmed]) {
          el.setAttribute(attr, PHRASE_EN[trimmed]);
        } else if (lang === 'tr') {
          el.setAttribute(attr, raw);
        }
      });
    });
  }

  function applyLang(lang, opts) {
    const next = (lang === 'en') ? 'en' : 'tr';
    const persist = !opts || opts.persist !== false;
    currentLang = next;
    document.documentElement.setAttribute('lang', next);
    document.documentElement.dataset.lang = next;
    if (persist) {
      hasSavedLang = true;
      try {
        if (window.SafeStorage) window.SafeStorage.setItem(STORAGE_KEY, next);
        else localStorage.setItem(STORAGE_KEY, next);
      } catch (e) {}
    }

    applyDataI18n();
    if (next === 'en') {
      hasTranslatedNonTr = true;
      translateTextNodes('en');
    } else if (hasTranslatedNonTr) {
      translateTextNodes('tr');
    }

    document.querySelectorAll('[data-lang-switch]').forEach((btn) => {
      btn.setAttribute('aria-pressed', btn.getAttribute('data-lang-switch') === next ? 'true' : 'false');
    });

    if (opts && opts.syncBackend && window.TauriBridge && typeof window.TauriBridge.invoke === 'function') {
      const sysLocale = next === 'en' ? 'en_US.UTF-8' : 'tr_TR.UTF-8';
      window.TauriBridge.invoke('set_system_language', { language: sysLocale }).catch(() => {});
    }

    if (opts && opts.toast && window.ReportManager && typeof window.ReportManager.showToast === 'function') {
      window.ReportManager.showToast(next === 'en' ? t('toast_lang_en') : t('toast_lang_tr'));
    }

    window.dispatchEvent(new CustomEvent('ankora:lang-changed', { detail: { lang: next } }));
    return next;
  }

  function bootI18n() {
    applyLang(currentLang, { syncBackend: false, toast: false, persist: false });
    if (!hasSavedLang && window.TauriBridge && typeof window.TauriBridge.invoke === 'function') {
      window.TauriBridge.invoke('get_system_language', {})
        .then((sysLang) => {
          if (typeof sysLang === 'string' && sysLang.trim().toLowerCase().startsWith('en') && currentLang !== 'en') {
            applyLang('en', { syncBackend: false, toast: false, persist: false });
          }
        })
        .catch(() => {});
    }
  }

  window.AnkoraI18n = {
    getLanguage: () => currentLang,
    t,
    setLanguage: (lang, opts) => applyLang(lang, Object.assign({ syncBackend: true, toast: true, persist: true }, opts || {})),
    refresh: () => {
      applyDataI18n();
      if (currentLang === 'en') {
        hasTranslatedNonTr = true;
        translateTextNodes('en');
      }
    }
  };

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', bootI18n);
  } else {
    bootI18n();
  }
})(window);
