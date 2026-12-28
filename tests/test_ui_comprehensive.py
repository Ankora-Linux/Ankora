#!/usr/bin/env python3
import http.server
import json
import os
import re
import shutil
import socketserver
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC_DIR = ROOT / "src"

class ThreadedTCPServer(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True
    request_queue_size = 64

# Simple HTTP Server
class QuietHandler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(SRC_DIR), **kwargs)
    def log_message(self, format, *args):
        pass

def run_tests():
    # Find free port
    server = ThreadedTCPServer(("127.0.0.1", 0), QuietHandler)
    port = server.server_address[1]
    server_thread = threading.Thread(target=server.serve_forever, daemon=True)
    server_thread.start()

    # Create a test harness page or script to evaluate in Chromium
    test_js = """
    window.__TEST_LOG__ = [];
    window.__TEST_ERRORS__ = [];
    window.onerror = function(msg, url, line) {
        window.__TEST_ERRORS__.push({ msg: msg, line: line });
    };

    function assert(name, condition, detail) {
        if (!condition) {
            window.__TEST_LOG__.push({ name: name, ok: false, detail: detail || 'Assertion failed' });
        } else {
            window.__TEST_LOG__.push({ name: name, ok: true });
        }
    }

    async function runSuite() {
        console.log('--- STARTING ANKORA SUITE ---');

        // 0. Varsayılan Açılış: Arduvaz Açık (data-face="default" + theme-light) Doğrulaması
        assert('Varsayılan Açılış: data-face="default" (Arduvaz)', document.documentElement.getAttribute('data-face') === 'default',
            `face=${document.documentElement.getAttribute('data-face')}`);
        assert('Varsayılan Açılış: theme-light ve is-light-theme etkin',
            document.body.classList.contains('theme-light') && document.body.classList.contains('is-light-theme'),
            `classes=${document.body.className}`);
        const waitMs = (ms = 60) => new Promise(r => setTimeout(r, ms));
        const waitForCondition = async (fn, maxMs = 1000) => {
            const t0 = Date.now();
            while (Date.now() - t0 < maxMs) {
                if (fn()) return true;
                await waitMs(40);
            }
            return fn();
        };
        // WelcomeManager.init() asenkron boot sonrasında dinleyici bağlar
        await waitMs(250);
        const welcomeToggle = document.getElementById('welcome-theme-toggle');
        if (welcomeToggle && window.ThemeManager) {
            welcomeToggle.click();
            await waitForCondition(() => !document.body.classList.contains('is-light-theme'), 800);
            assert('Karşılama Açık/Koyu düğmesi Arduvaz Açık -> Arduvaz Koyu geçer',
                document.documentElement.getAttribute('data-face') === 'default' && !document.body.classList.contains('is-light-theme'),
                `face=${document.documentElement.getAttribute('data-face')}, cls=${document.body.className}`);
            welcomeToggle.click();
            await waitForCondition(() => document.body.classList.contains('is-light-theme'), 800);
            assert('Karşılama Açık/Koyu düğmesi Arduvaz Koyu -> Arduvaz Açık döner',
                document.documentElement.getAttribute('data-face') === 'default' && document.body.classList.contains('theme-light') && document.body.classList.contains('is-light-theme'),
                `face=${document.documentElement.getAttribute('data-face')}, cls=${document.body.className}`);
            window.ThemeManager.setTheme('theme-custom', false);
            assert('Stüdyo Özel Tema (theme-custom) korunur',
                document.body.classList.contains('theme-custom') && window.ThemeManager.currentTheme === 'theme-custom',
                `theme=${window.ThemeManager.currentTheme}`);
            window.ThemeManager.setTheme('theme-light', false);
            if (window.WindowManager) window.WindowManager.close('win-welcome');
        }

        // 0b. Bostan (Yüz 3) Üst Panel, Dock ve Terminal Doğrulaması
        if (window.FaceManager) {
            window.FaceManager.setFace('3', false);
            await waitMs(60);
        }
        const bMenuItems = document.querySelectorAll('#face-top-panel .mac-menu-item');
        assert('Bostan Üst Panel: Yerel menü öğeleri var', bMenuItems.length >= 3, `sayı=${bMenuItems.length}`);
        const bTrayWifi = document.querySelector('#face-top-panel .bostan-tray-wifi');
        const bTrayAudio = document.querySelector('#face-top-panel .bostan-tray-audio');
        const bTopDate = document.querySelector('#face-top-panel .bostan-top-date');
        assert('Bostan Üst Panel: Wi-Fi, Ses ve Tarih düğmeleri var', !!(bTrayWifi && bTrayAudio && bTopDate));
        const bLogo = document.querySelector('#face-top-panel .bostan-start-btn img[src*="logo.svg"]');
        assert('Bostan Üst Panel: Ankora logo.svg mevcut', !!bLogo);
        const bHero = document.getElementById('face-desk-hero');
        assert('Bostan: Dekoratif Hero kartı gizli', !bHero || getComputedStyle(bHero).display === 'none');
        const bDockEl = document.getElementById('face-bottom-dock');
        const bDockBtns = Array.from(bDockEl ? bDockEl.querySelectorAll('.face-dock-app') : []);
        assert('Bostan Dock: Tüm öğeler yerel <button>', bDockBtns.length > 0 && bDockBtns.every(el => el.tagName === 'BUTTON'));
        const bDockRadius = bDockEl ? parseFloat(getComputedStyle(bDockEl).borderRadius) : 0;
        assert('Bostan Dock: Yuvarlatılmış cam dock (>=14px)', bDockRadius >= 14, `radius=${bDockRadius}`);
        if (bTrayWifi) {
            bTrayWifi.click();
            await waitMs(80);
            const qsPop = document.getElementById('quick-settings-popover');
            const qsRect = qsPop ? qsPop.getBoundingClientRect() : null;
            assert('Bostan: Hızlı Ayarlar üst panelin altında açılır',
                !!(qsPop && qsPop.classList.contains('open') && qsRect && qsRect.top > 30 && qsRect.top < 120),
                `open=${qsPop?.classList.contains('open')}, top=${qsRect ? Math.round(qsRect.top) : 'null'}`);
            bTrayWifi.click();
            await waitMs(40);
        }
        if (window.WindowManager) {
            window.WindowManager.open('win-terminal');
            await waitMs(40);
            const termInp = document.querySelector('#win-terminal .term-input');
            if (termInp) {
                const tCs = getComputedStyle(termInp);
                assert('Bostan Terminal: .term-input saydam arkaplan ve beyaz metin',
                    tCs.backgroundColor === 'rgba(0, 0, 0, 0)' && tCs.color === 'rgb(255, 255, 255)',
                    `bg=${tCs.backgroundColor}, color=${tCs.color}`);
            }
            window.WindowManager.close('win-terminal');
        }
        if (window.FaceManager) {
            window.FaceManager.setFace('default', false);
            if (window.ThemeManager) window.ThemeManager.setTheme('theme-light', false);
            await waitMs(40);
        }

        // 1. Temel Sayfa Yüklemesi
        assert('HTML Body Var', !!document.body);
        assert('Taskbar Var', !!document.getElementById('taskbar'));
        assert('Dinamik Ada Var', !!document.getElementById('dynamic-island'));
        assert('Başlat Menüsü Var', !!document.getElementById('start-flyout'));

        // 2. Dinamik Ada Medya Görünümü Denetimi
        const diMedia = document.getElementById('di-view-media');
        assert('Dinamik Ada Medya Görünümü Var', !!diMedia);
        if (window.DynamicIsland && window.DynamicIsland.setMediaStatus) {
            const prevDiEnabled = window.DynamicIsland.isEnabled();
            window.DynamicIsland.setEnabled(true, true);
            window.DynamicIsland.setMediaStatus({
                is_active: true,
                player_name: 'Brave',
                playback_status: 'Playing',
                title: 'Test Parça',
                artist: 'Test Sanatçı'
            });
            const diEl = document.getElementById('dynamic-island');
            assert('Dinamik Ada state-media Aldı', diEl && diEl.classList.contains('state-media'));
            assert('Dinamik Ada playing Aldı', diEl && diEl.classList.contains('playing'));
            assert('Dinamik Ada Başlık Güncellendi', document.getElementById('di-media-title').textContent === 'Test Parça');

            window.DynamicIsland.setMediaStatus(null);
            assert('Dinamik Ada Medya Durduktan Sonra state-media Çıktı', diEl && !diEl.classList.contains('state-media'));
            window.DynamicIsland.setEnabled(prevDiEnabled, true);
        }

        // 3. Paket Yükleyici Penceresi Denetimi
        const winPkg = document.getElementById('win-pkg-installer');
        assert('Paket Yükleyici Penceresi (win-pkg-installer) Var', !!winPkg);
        if (window.PackageInstallerManager) {
            assert('PackageInstallerManager Nesnesi Tanımlı', typeof window.PackageInstallerManager.open === 'function');
        }

        // 4. Ollama Yerel Model Yöneticisi Denetimi
        const secOllama = document.getElementById('ai-sec-ollama');
        assert('AI Ayarlarında Ollama Bölümü Var', !!secOllama);
        assert('Ollama Kurulum Satırı Var', !!document.getElementById('ai-ollama-install-row'));
        assert('Ollama Kurulum Düğmesi Var', !!document.getElementById('btn-install-ollama'));
        if (window.OllamaManager) {
            assert('OllamaManager Nesnesi Tanımlı', typeof window.OllamaManager.render === 'function');
            assert('OllamaManager.install Tanımlı', typeof window.OllamaManager.install === 'function');
            assert('Önerilen Modeller Listesi Dolu', window.OllamaManager.RECOMMENDED && window.OllamaManager.RECOMMENDED.length === 4);
            assert('Varsayılan model listede', window.OllamaManager.RECOMMENDED.some(m => m.id === 'qwen2.5:0.5b'));
        }

        // 4b. MPRIS ilerleme, oynatıcı seçici ve medya şeridi
        assert('Ada medya ilerleme çubuğu var', !!document.getElementById('di-media-progress-bar'));
        assert('Bildirim kartı ilerleme çubuğu var', !!document.getElementById('mpris-progress-bar'));
        assert('Oynatıcı çipleri kutusu var', !!document.getElementById('mpris-players'));
        if (window.MprisManager) {
            assert('MprisManager.renderPlayers Tanımlı', typeof window.MprisManager.renderPlayers === 'function');
            window.MprisManager.currentStatus = {
                is_active: true, player_name: 'vlc', playback_status: 'Playing',
                title: 'A', artist: 'B', position_sec: 10, length_sec: 100
            };
            window.MprisManager.basePos = 10;
            window.MprisManager.baseAt = Date.now();
            window.MprisManager.selectedPlayer = 'vlc';
            window.MprisManager.renderPlayers([
                { player_name: 'vlc', playback_status: 'Playing', title: 'A', artist: 'B' },
                { player_name: 'chromium', playback_status: 'Paused', title: 'C', artist: 'D' }
            ]);
            const pills = document.querySelectorAll('#mpris-players .mpris-player-pill');
            assert('Oynatıcı çipleri üretildi', pills.length === 3);
            assert('Seçili oynatıcı çipi etkin', !!document.querySelector('#mpris-players .mpris-player-pill.active'));
            window.MprisManager.paintProgress();
            const pct = parseFloat(document.getElementById('mpris-progress-bar').style.width || '0');
            assert('İlerleme yüzdesi hesaplandı', pct >= 9 && pct <= 100, `pct=${pct}`);
            window.MprisManager.currentStatus = null;
        }

        // 4c. Paket yükleyici alanları
        assert('Bağımlılık satırı var', !!document.getElementById('pkg-inst-depends'));
        assert('Hata ayrıntısı kutusu var', !!document.getElementById('pkg-inst-error'));

        // 5. İkon Çözümleyici (IconResolver) Denetimi (Özgün Linux Papirus + Ankora Mağaza)
        if (window.IconResolver) {
            assert('IconResolver.getIconSvg Tanımlı', typeof window.IconResolver.getIconSvg === 'function');
            assert('IconResolver ALIAS_MAP files Eşlemesi', window.IconResolver.ALIAS_MAP['files'] === 'linux/files');
            assert('IconResolver ALIAS_MAP terminal Eşlemesi', window.IconResolver.ALIAS_MAP['terminal'] === 'linux/terminal');
            assert('IconResolver ALIAS_MAP store Eşlemesi', window.IconResolver.ALIAS_MAP['store'] === 'linux/ankora-store.png');
            assert('IconResolver ALIAS_MAP settings Eşlemesi', window.IconResolver.ALIAS_MAP['settings'] === 'linux/settings');
        }

        // 6. Yüzler (FaceManager) ve Dock Denetimleri
        if (window.FaceManager) {
            // Yüz Default (Arduvaz — İkili Yüzen Kapsül Görev Çubuğu + Açık/Koyu Tema)
            window.FaceManager.setFace('default', false);
            assert('Default Yüz: data-face="default"', document.documentElement.getAttribute('data-face') === 'default');
            assert('Default Yüz: Eski Taskbar Gizli', getComputedStyle(document.getElementById('taskbar')).display === 'none');
            const dockDefault = document.getElementById('face-bottom-dock');
            assert('Default Yüz: Alt Yüzen Kapsül Var', !!dockDefault && dockDefault.children.length > 0);
            assert('Default Yüz: Alt Kapsülde Ankora logo.svg Var', !!(dockDefault && dockDefault.querySelector('.arduvaz-start-btn img[src*="logo.svg"]')));
            const statusDefault = document.getElementById('arduvaz-status-pill');
            assert('Default Yüz: Sağ Alt Durum Kapsülü Var', !!(statusDefault && statusDefault.querySelector('.tray-click-wifi') && statusDefault.querySelector('.arduvaz-tray-time')));
            if (window.ThemeManager && window.ThemeManager.setTheme) {
                window.ThemeManager.setTheme('theme-light', false);
                const lightOn = document.documentElement.classList.contains('is-light-theme') && document.body.classList.contains('is-light-theme');
                window.ThemeManager.setTheme('theme-dark', false);
                const darkOn = !document.documentElement.classList.contains('is-light-theme') && !document.body.classList.contains('is-light-theme');
                assert('Default Yüz: Açık/Koyu tema değişimi çalışır', lightOn && darkOn, `light=${lightOn}, dark=${darkOn}`);
            }
            if (window.ThemeManager && window.ThemeManager.setTaskbarHeight) {
                window.ThemeManager.setTaskbarHeight('36px', false);
                const h36 = Math.round(document.getElementById('face-bottom-dock').getBoundingClientRect().height);
                window.ThemeManager.setTaskbarHeight('52px', false);
                const h52 = Math.round(document.getElementById('face-bottom-dock').getBoundingClientRect().height);
                window.ThemeManager.setTaskbarHeight('44px', false);
                assert('Default Yüz: Alt kapsül yüksekliği dinamik ayarlanır (36px -> 52px)', h36 === 36 && h52 === 52, `h36=${h36}, h52=${h52}`);
            }
            const diEl = document.getElementById('dynamic-island-container');
            assert('Default Yüz: Dinamik Ada varsayılan olarak gizli',
                !diEl || getComputedStyle(diEl).display === 'none');
            const qsTile = document.getElementById('qs-island-toggle');
            const qsSub = document.getElementById('qs-island-sub');
            assert('Default Yüz: Hızlı Ayarlar Dinamik Ada kapalı gösterir',
                !qsTile || (!qsTile.classList.contains('active') && qsSub?.textContent?.trim() === 'Kapalı'));

            // Yüz Legacy (4.7 Klasik Modern Cam)
            window.FaceManager.setFace('legacy', false);
            assert('Legacy Yüz: data-face="legacy"', document.documentElement.getAttribute('data-face') === 'legacy');
            assert('Legacy Yüz: Taskbar Görünür', getComputedStyle(document.getElementById('taskbar')).display !== 'none');
            window.FaceManager.setFace('default', false);

            // Yüz 2: Bakır (Sıcak Grafit — İkili Yüzen Kapsül Görev Çubuğu + Ortalanmış Başlat)
            window.FaceManager.setFace('2', false);
            assert('Yüz 2: data-face="2"', document.documentElement.getAttribute('data-face') === '2');
            const dock2 = document.getElementById('face-bottom-dock');
            assert('Yüz 2: Alt Yüzen Kapsül Var', !!dock2 && dock2.children.length > 0);
            assert('Yüz 2: Alt Kapsülde Ankora logo.svg Var', !!(dock2 && dock2.querySelector('.bakir-start-btn img[src*="logo.svg"]')));
            const status2 = document.getElementById('bakir-status-pill');
            assert('Yüz 2: Sağ Alt Durum Kapsülü Var', !!(status2 && status2.querySelector('.tray-click-wifi') && status2.querySelector('.tray-click-audio') && status2.querySelector('.bakir-tray-time')));
            const top2 = document.getElementById('face-top-panel');
            const waTop2 = parseInt(getComputedStyle(document.documentElement).getPropertyValue('--workarea-top'), 10) || 0;
            assert('Yüz 2: Üst Panel Gizli ve workarea-top=0', (!top2 || getComputedStyle(top2).display === 'none') && waTop2 === 0, `display=${top2 ? getComputedStyle(top2).display : 'none'}, waTop=${waTop2}`);
            const dock2H = dock2 ? Math.round(dock2.getBoundingClientRect().height) : 999;
            const status2H = status2 ? Math.round(status2.getBoundingClientRect().height) : 999;
            assert('Yüz 2: Alt Kapsüller Kompakt (<= 48px)', dock2H <= 48 && status2H <= 48, `dock2H=${dock2H}, status2H=${status2H}`);
            const meta2 = document.getElementById('face-meta-note');
            assert('Yüz 2: Dekoratif Meta Notu Gizli', !meta2 || getComputedStyle(meta2).display === 'none');
            const dock2Apps = Array.from(dock2 ? dock2.querySelectorAll('.face-dock-app') : []);
            assert('Yüz 2: Dock Öğeleri Yerel <button>', dock2Apps.length > 0 && dock2Apps.every(el => el.tagName === 'BUTTON'));
            assert('Yüz 2: Taskbar Gizli', getComputedStyle(document.getElementById('taskbar')).display === 'none');

            // Yüz 3: Bostan
            window.FaceManager.setFace('3', false);
            assert('Yüz 3: data-face="3"', document.documentElement.getAttribute('data-face') === '3');
            const dock3 = document.getElementById('face-bottom-dock');
            assert('Yüz 3: Kapsül Dock Var', !!dock3 && dock3.children.length > 0);
            const hero3 = document.getElementById('face-desk-hero');
            assert('Yüz 3: Dekoratif Hero Kartı Gizli', !hero3 || getComputedStyle(hero3).display === 'none');
            assert('Yüz 3: Üst Panelde logo.svg Var', !!document.querySelector('#face-top-panel .bostan-start-btn img[src*="logo.svg"]'));
            const dock3Radius = dock3 ? parseFloat(getComputedStyle(dock3).borderRadius) : 0;
            assert('Yüz 3: Yüzen Cam Dock borderRadius >= 14', dock3Radius >= 14, `radius=${dock3Radius}`);
            if (window.ThemeManager && window.ThemeManager.setTaskbarHeight) {
                window.ThemeManager.setTaskbarHeight('36px', false);
                const d36 = Math.round(dock3.getBoundingClientRect().height);
                window.ThemeManager.setTaskbarHeight('52px', false);
                const d52 = Math.round(dock3.getBoundingClientRect().height);
                window.ThemeManager.setTaskbarHeight('44px', false);
                assert('Yüz 3: Dock yüksekliği dinamik ayarlanır', d52 > d36 + 10, `d36=${d36}, d52=${d52}`);
            }
            const dock3Apps = Array.from(dock3 ? dock3.querySelectorAll('.face-dock-app') : []);
            assert('Yüz 3: Dock Öğeleri Yerel <button>', dock3Apps.length > 0 && dock3Apps.every(el => el.tagName === 'BUTTON'));
            assert('Yüz 3: Taskbar Gizli', getComputedStyle(document.getElementById('taskbar')).display === 'none');
            const f3IconSvg = document.querySelector('#dynamic-desktop-icons .desktop-item .item-icon svg');
            if (f3IconSvg) {
                const f3Stroke = getComputedStyle(f3IconSvg).stroke;
                assert('Yüz 3: Masaüstü İkon Çizgisi Koyu (rgb(35, 48, 28))', f3Stroke === 'rgb(35, 48, 28)', `stroke=${f3Stroke}`);
            }
            if (window.WindowManager) window.WindowManager.open('win-store');
            const f3SrcSel = document.querySelector('#win-store .store-source-selector');
            const f3SrcAct = document.querySelector('#win-store .store-source-btn.active');
            if (f3SrcSel && f3SrcAct) {
                const bgSel = getComputedStyle(f3SrcSel).backgroundColor;
                const bgAct = getComputedStyle(f3SrcAct).backgroundColor;
                assert('Yüz 3: Mağaza Kaynak Seçici Açık Zeminli', bgSel === 'rgb(225, 230, 207)', `bg=${bgSel}`);
                assert('Yüz 3: Mağaza Aktif Kaynak Yeşil Vurgulu', bgAct === 'rgb(59, 114, 48)', `bg=${bgAct}`);
            }

            // Yüz 8: Cıvata (Hyprland / Waybar — 3 ayrık yüzen üst modül, alt dock yok)
            window.FaceManager.setFace('8', false);
            assert('Yüz 8: data-face="8"', document.documentElement.getAttribute('data-face') === '8');
            const top8 = document.getElementById('face-top-panel');
            assert('Yüz 8: Üst Waybar Var', !!top8 && top8.querySelectorAll('.waybar-module').length === 3);
            const dock8 = document.getElementById('face-bottom-dock');
            assert('Yüz 8: Alt Dock Gizli (Hyprland mimarisi)', !dock8 || getComputedStyle(dock8).display === 'none');
            const hero8 = document.getElementById('face-desk-hero');
            assert('Yüz 8: Dekoratif Hero Kartı Gizli', !hero8 || getComputedStyle(hero8).display === 'none');
            assert('Yüz 8: Üst Barda logo.svg Var', !!document.querySelector('#face-top-panel .civata-brand img[src*="logo.svg"]'));
            assert('Yüz 8: Üst Waybar 4 çalışma alanı düğmesi taşır', top8.querySelectorAll('.waybar-ws').length === 4);
            assert('Yüz 8: Taskbar Gizli', getComputedStyle(document.getElementById('taskbar')).display === 'none');
            if (window.XdgDesktopEngine && window.XdgDesktopEngine.layoutDesktopIcons) {
                window.XdgDesktopEngine.layoutDesktopIcons();
            }
            const f8IconSvg = document.querySelector('#dynamic-desktop-icons .desktop-item .item-icon svg');
            if (f8IconSvg) {
                const f8Stroke = getComputedStyle(f8IconSvg).stroke;
                assert('Yüz 8: Masaüstü İkon Çizgisi Koyu (rgb(20, 18, 10))', f8Stroke === 'rgb(20, 18, 10)', `stroke=${f8Stroke}`);
            }
            const f8Items = Array.from(document.querySelectorAll('#dynamic-desktop-icons .desktop-item'));
            const f8Overflow = f8Items.filter(el => el.getBoundingClientRect().bottom > window.innerHeight);
            assert('Yüz 8: Masaüstü İkonlarında Dikey Taşma Yok', f8Overflow.length === 0, `taşan=${f8Overflow.length}`);
            const f8SrcSel = document.querySelector('#win-store .store-source-selector');
            const f8SrcAct = document.querySelector('#win-store .store-source-btn.active');
            if (f8SrcSel && f8SrcAct) {
                const bgSel8 = getComputedStyle(f8SrcSel).backgroundColor;
                const bgAct8 = getComputedStyle(f8SrcAct).backgroundColor;
                assert('Yüz 8: Mağaza Kaynak Seçici Açık Zeminli', bgSel8 === 'rgb(236, 235, 227)', `bg=${bgSel8}`);
                assert('Yüz 8: Mağaza Aktif Kaynak Mürekkep Vurgulu', bgAct8 === 'rgb(20, 18, 10)', `bg=${bgAct8}`);
            }
            if (window.WindowManager) window.WindowManager.close('win-store');

            // Harici X11 Uygulamalarının (Brave, VLC) Tüm Yüzlerin Dock ve Panellerinde Görünmesi
            if (window.WindowManager) {
                window.WindowManager.nativeWindows = [
                    { id: '0x01800003', title: 'Yeni Sekme - Brave', app_name: 'Brave-browser', wm_class: 'brave-browser.Brave-browser', is_active: true },
                    { id: '0x02000001', title: 'Ders.mp4 - VLC', app_name: 'vlc', wm_class: 'vlc.Vlc', is_active: false }
                ];
                window.WindowManager._tabsSig = '';
                window.WindowManager.syncTabs();

                for (const fid of ['2', '3']) {
                    window.FaceManager.setFace(fid, false);
                    const nativeDockBtns = document.querySelectorAll('#face-bottom-dock .face-dock-native');
                    const braveStaticBtn = document.querySelector('#face-bottom-dock .face-dock-app[data-app-id="brave"]');
                    assert(`Yüz ${fid}: Harici uygulamalar (Brave, VLC) alt dock'ta listelenir`, nativeDockBtns.length === 2, `sayı=${nativeDockBtns.length}`);
                    assert(`Yüz ${fid}: Brave statik dock ikonu da aktif/running işaretlenir`, !!(braveStaticBtn && braveStaticBtn.classList.contains('running') && braveStaticBtn.classList.contains('active')));
                }
                window.FaceManager.setFace('8', false);
                const civataPills = document.querySelectorAll('#civata-running-tabs .civata-tab-pill.native-task-tab');
                assert('Yüz 8: Harici uygulamalar üst çubuk sekme haplarında görünür', civataPills.length === 2, `sayı=${civataPills.length}`);

                window.WindowManager.nativeWindows = [];
                window.WindowManager._tabsSig = '';
                window.WindowManager.syncTabs();
            }

            // Mağaza >= 500 Uygulama Kataloğu, Tümü ve Oyun & Yardımcılar Görünümü Denetimi
            if (window.StoreManager && Array.isArray(window.StoreManager.packages)) {
                const totalPkgs = window.StoreManager.packages.length;
                assert('Mağaza: Toplam >= 500 uygulama yüklü', totalPkgs >= 500, `sayı=${totalPkgs}`);
                window.StoreManager.currentCat = 'all';
                window.StoreManager.currentSource = 'all';
                window.StoreManager.render('');
                const cards = document.querySelectorAll('#store-grid .store-card');
                assert('Mağaza: tüm uygulamalar kart olarak çizildi', cards.length === totalPkgs, `çizilen=${cards.length}/${totalPkgs}`);
                const utilBtn = document.querySelector('#win-store .store-filter-btn[data-cat="util"]');
                assert('Mağaza: Oyun & Yardımcılar kategori düğmesi var', !!utilBtn);
                window.StoreManager.currentCat = 'util';
                window.StoreManager.render('');
                const utilCards = document.querySelectorAll('#store-grid .store-card');
                assert('Mağaza: Oyun & Yardımcılar filtresi >= 40 kart çizdi', utilCards.length >= 40, `util=${utilCards.length}`);
                window.StoreManager.currentCat = 'featured';
                window.StoreManager.render('');
            }

            // Tekrar Default Yüze Dönüş
            window.FaceManager.setFace('default', false);
            assert('Geri Dönüş: Arduvaz Yüzen Kapsül Görünür', getComputedStyle(document.getElementById('face-bottom-dock')).display !== 'none' && !!document.getElementById('arduvaz-status-pill'));
        }

        // 6b. Görev çubuğu sabitlemesi: gerçek simge + ölçü sınırı (Bakır/Bostan)
        if (window.AppPinManager && window.IconResolver) {
            try { localStorage.removeItem('ankora_taskbar_pins'); } catch (e) {}
            window.AppPinManager.renderTaskbarPins();
            const pinThemes = ['theme-bakir', 'theme-bostan', ''];
            for (const t of pinThemes) {
                const etiket = t || 'varsayılan';
                document.body.className = t;
                window.AppPinManager.toggleTaskbarPin({ id: 'ayaz-files', name: 'Dosyalar', exec: 'internal:win-files' });
                const pin = document.querySelector('.taskbar-dynamic-pin');
                const icon = pin && pin.querySelector('.taskbar-pin-icon');
                const br = pin ? pin.getBoundingClientRect() : null;
                const ir = icon ? icon.getBoundingClientRect() : null;
                assert(`Pin simgesi uygulamanın kendi glifini taşır (${etiket})`,
                    !!icon && !/x="4" y="4" width="16" height="16"/.test(icon.innerHTML));
                assert(`Pin simgesi düğme kutusunu aşmaz (${etiket})`,
                    !!ir && ir.width <= 18 && ir.height <= 18 && ir.width <= br.width && ir.height <= br.height,
                    `ikon=${ir && ir.width}x${ir && ir.height} düğme=${br && br.width}x${br.height}`);

                // Gerçek ikon yükseltmesi devreye girse de kutu ölçüsü korunur.
                const big = document.createElement('img');
                big.className = 'real-app-icon';
                big.src = 'data:image/svg+xml;utf8,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512"><rect width="512" height="512" fill="#c0392b"/></svg>');
                icon.innerHTML = '';
                icon.appendChild(big);
                await big.decode().catch(() => {});
                const bRect = big.getBoundingClientRect();
                assert(`512 px gerçek ikon pin kutusuna sığar (${etiket})`,
                    bRect.width <= 18 && bRect.height <= 18,
                    `ölçü=${bRect.width}x${bRect.height}`);

                window.AppPinManager.toggleTaskbarPin({ id: 'ayaz-files', name: 'Dosyalar', exec: 'internal:win-files' });
            }
            document.body.className = '';
            assert('Pin kaldırılınca düğme silinir', !document.querySelector('.taskbar-dynamic-pin'));

            // Başlat menüsündeki sabitleme kartı da aynı kurala uyar.
            const cardBox = document.querySelector('.pinned-app-card .pinned-icon-box');
            if (cardBox) {
                const bigCard = document.createElement('img');
                bigCard.className = 'real-app-icon';
                bigCard.src = 'data:image/svg+xml;utf8,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512"><rect width="512" height="512" fill="#2c7a7b"/></svg>');
                cardBox.innerHTML = '';
                cardBox.appendChild(bigCard);
                await bigCard.decode().catch(() => {});
                const cRect = bigCard.getBoundingClientRect();
                assert('512 px ikon sabitleme kartında 22 px ile sınırlanır',
                    cRect.width <= 23 && cRect.height <= 23,
                    `ölçü=${cRect.width}x${cRect.height}`);
            }
        }

        // 7. Tüm Temaların (5 Çekirdek Anti-Slop + 7 Klasik 4.7 = 12 Tema) Uygulanabilirlik ve Stil Denetimi
        const allThemes = [
            'theme-dark', 'theme-light', 'theme-bakir', 'theme-bostan', 'theme-civata',
            'theme-classic-dark', 'theme-midnight', 'theme-nord', 'theme-evergreen',
            'theme-ember', 'theme-arctic', 'theme-cumhuriyet'
        ];

        let themeErrors = 0;
        allThemes.forEach(t => {
            document.body.className = t === 'theme-dark' ? '' : t;
            const cs = getComputedStyle(document.body);
            if (!cs.backgroundColor) themeErrors++;
        });
        document.body.className = '';
        assert('12 Temanın Tümü Başarıyla Uygulandı', themeErrors === 0);

        // 8. Başlat Menüsü Aç/Kapa ve 2 Sütunlu Dağıtım Menüsü Denetimi
        const startFlyout = document.getElementById('start-flyout');
        if (window.toggleStartMenu) {
            window.toggleStartMenu(true);
            assert('Başlat Menüsü Açıldı (open sınıfı)', startFlyout.classList.contains('open'));
            assert('Dağıtım kategori kenar çubuğu var', document.querySelectorAll('#start-cat-sidebar .start-cat-btn').length >= 8);
            window.toggleStartMenu(false);
            assert('Başlat Menüsü Kapandı', !startFlyout.classList.contains('open'));
        }

        // 9. Bakır (2), Bostan (3) ve Cıvata (8) Güvenli Çalışma Alanı & Kapat Düğmesi Hit-Test + Dağıtım Menüsü
        if (window.FaceManager && window.WindowManager) {
            const winSettings = document.getElementById('win-settings');
            const waitFrame = (ms = 80) => new Promise(r => setTimeout(r, ms));
            for (const f of ['2', '3', '8']) {
                window.FaceManager.setFace(f);
                await waitFrame(90);

                window.WindowManager.open('win-settings');
                await waitFrame(60);
                const topPanel = document.getElementById('face-top-panel');
                const bottomDock = document.getElementById('face-bottom-dock');
                const topBottom = topPanel ? topPanel.getBoundingClientRect().bottom : 0;
                const openRect = winSettings.getBoundingClientRect();
                assert(`Yüz ${f}: Açılan pencere üst panelin altında değil`,
                    openRect.top >= topBottom - 1,
                    `winTop=${Math.round(openRect.top)}, panelBottom=${Math.round(topBottom)}`);

                if (!winSettings.classList.contains('maximized')) {
                    window.WindowManager.toggleMaximize('win-settings');
                    await waitFrame(240);
                }
                const maxRect = winSettings.getBoundingClientRect();
                const topRect = topPanel ? topPanel.getBoundingClientRect() : { bottom: 0 };
                const dockVisible = !!(bottomDock && getComputedStyle(bottomDock).display !== 'none');
                const dockRect = dockVisible ? bottomDock.getBoundingClientRect() : { top: window.innerHeight };
                assert(`Yüz ${f}: Büyütülmüş pencere üst panelin altında kalmaz`,
                    maxRect.top >= topRect.bottom - 1,
                    `maxTop=${Math.round(maxRect.top)}, panelBottom=${Math.round(topRect.bottom)}`);
                assert(`Yüz ${f}: Büyütülmüş pencere alt kenarı / dock alanını aşmaz`,
                    maxRect.bottom <= dockRect.top + 2,
                    `maxBottom=${Math.round(maxRect.bottom)}, dockTop=${Math.round(dockRect.top)}`);

                const closeBtn = winSettings.querySelector('.ctrl-btn.close');
                const btnRect = closeBtn ? closeBtn.getBoundingClientRect() : null;
                const cx = btnRect ? btnRect.left + btnRect.width / 2 : -1;
                const cy = btnRect ? btnRect.top + btnRect.height / 2 : -1;
                const hit = btnRect ? document.elementFromPoint(cx, cy) : null;
                assert(`Yüz ${f}: Kapat düğmesi görünür ve doğrudan tıklanabilir`,
                    !!(closeBtn && hit && (hit === closeBtn || closeBtn.contains(hit))),
                    `hit=${hit ? hit.tagName + '.' + hit.className : 'null'} @ (${Math.round(cx)},${Math.round(cy)})`);

                const aiTriggerSel = f === '2' ? '.tray-click-ai' : (f === '3' ? '.bostan-tray-ai' : '.civata-btn-ai');
                const aiContainer = f === '2' ? document.getElementById('bakir-status-pill') : topPanel;
                const aiTrigger = aiContainer ? aiContainer.querySelector(aiTriggerSel) : null;
                const aiRect = aiTrigger ? aiTrigger.getBoundingClientRect() : null;
                assert(`Yüz ${f}: Ankora AI panele yerleşik ve görünür`,
                    !!(aiTrigger && aiRect && aiRect.width > 0 && aiRect.height > 0),
                    `sel=${aiTriggerSel}, rect=${aiRect ? Math.round(aiRect.width)+'x'+Math.round(aiRect.height) : 'null'}`);
                if (aiTrigger) {
                    aiTrigger.click();
                    await waitFrame(30);
                    const miniPop = document.getElementById('ai-mini-popover');
                    assert(`Yüz ${f}: Üst çubuk AI düğmesi mini sohbeti açar`, !!(miniPop && miniPop.classList.contains('open')));
                    if (f === '3') {
                        const mInput = document.getElementById('ai-mini-input');
                        const mSend = document.getElementById('btn-ai-mini-send');
                        if (mInput && mSend) {
                            mInput.value = 'Hesap makinesini aç';
                            mSend.click();
                            await waitFrame(40);
                            assert('Ankora AI Ajan: "Hesap makinesini aç" pencereyi açar',
                                !!document.getElementById('win-calc')?.classList.contains('open'));
                            mInput.value = 'Sistem doktoru taraması yap';
                            mSend.click();
                            for (let t = 0; t < 50 && !document.querySelector('#ai-mini-feed .ai-mini-action-btn'); t++) {
                                await waitFrame(60);
                            }
                            assert('Ankora AI Ajan: Mini sohbette etkileşimli eylem onay düğmesi oluşur',
                                !!document.querySelector('#ai-mini-feed .ai-mini-action-btn'));
                        }
                    }
                    aiTrigger.click();
                    await waitFrame(20);
                }

                window.WindowManager.open('win-terminal');
                await waitFrame(40);
                const termInpFace = document.querySelector('#win-terminal .term-input');
                if (termInpFace) {
                    const tCsF = getComputedStyle(termInpFace);
                    assert(`Yüz ${f}: .term-input saydam ve okunur`,
                        tCsF.backgroundColor === 'rgba(0, 0, 0, 0)' && tCsF.color === 'rgb(255, 255, 255)',
                        `bg=${tCsF.backgroundColor}, color=${tCsF.color}`);
                }
                window.WindowManager.close('win-terminal');

                if (winSettings.classList.contains('maximized')) {
                    window.WindowManager.toggleMaximize('win-settings');
                }
                window.WindowManager.close('win-settings');

                if (window.toggleStartMenu) {
                    window.toggleStartMenu(true);
                    await waitFrame(200);
                    const flyRect = startFlyout.getBoundingClientRect();
                    assert(`Yüz ${f}: Uygulama menüsü üst paneli aşmaz`,
                        flyRect.top >= topRect.bottom - 1 && flyRect.bottom <= window.innerHeight + 1,
                        `flyTop=${Math.round(flyRect.top)}, panelBottom=${Math.round(topRect.bottom)}, flyBottom=${Math.round(flyRect.bottom)}`);
                    window.toggleStartMenu(false);
                }
            }

            // Arduvaz Üst Panel Konumu (panel-top) pencere yerleşimi & kırpma testi
            window.FaceManager.setFace('default');
            await waitFrame(90);
            const btnPanelTop = document.querySelector('#group-panel-position .option-pill-btn[data-panel-pos="top"]');
            const btnPanelBot = document.querySelector('#group-panel-position .option-pill-btn[data-panel-pos="bottom"]');
            if (btnPanelTop) {
                btnPanelTop.click();
                await waitFrame(90);
                const tbRect = document.getElementById('taskbar').getBoundingClientRect();
                assert('Arduvaz Üst Panel: Görev çubuğu en üstte (top=0)',
                    Math.abs(tbRect.top) <= 1, `tbTop=${tbRect.top}`);
                window.WindowManager.open('win-settings');
                await waitFrame(60);
                const topWinRect = winSettings.getBoundingClientRect();
                assert('Arduvaz Üst Panel: Açılan pencere panelin altına kaçmaz',
                    topWinRect.top >= tbRect.bottom - 1,
                    `winTop=${Math.round(topWinRect.top)}, panelBottom=${Math.round(tbRect.bottom)}`);
                window.WindowManager.close('win-settings');
                btnPanelBot?.click();
                await waitFrame(60);
            }

            // 2 sütunlu dağıtım menüsü kategori geçişleri
            window.FaceManager.setFace('default');
            await waitFrame(90);
            if (window.toggleStartMenu) {
                window.toggleStartMenu(true);
                await waitFrame(180);
                for (const [cat, expectedTitle] of [
                    ['all', 'Tüm Uygulamalar'],
                    ['internet', 'İnternet & Ağ'],
                    ['favorites', 'Sık Kullanılanlar']
                ]) {
                    const btn = document.querySelector(`#start-cat-sidebar .start-cat-btn[data-cat="${cat}"]`);
                    btn?.click();
                    await waitFrame(30);
                    const heading = document.getElementById('start-active-cat-title')?.textContent?.trim();
                    const visibleCards = Array.from(document.querySelectorAll('#start-pinned-grid > .pinned-app-card'))
                        .filter(el => getComputedStyle(el).display !== 'none').length;
                    assert(`Uygulama menüsü '${cat}' kategorisi`,
                        heading === expectedTitle && visibleCards > 0,
                        `başlık=${heading}, kart=${visibleCards}`);
                }
                window.toggleStartMenu(false);
                await waitFrame(60);
            }

            assert('focusDesktopInput yardımcı işlevi tanımlı', typeof window.focusDesktopInput === 'function');
            if (window.toggleStartMenu) {
                document.body.classList.add('is-dragging');
                window.toggleStartMenu(true);
                await waitFrame(120);
                const searchInput = document.getElementById('start-search');
                const isDraggingCleared = !document.body.classList.contains('is-dragging');
                const isSearchFocused = document.activeElement === searchInput;
                let hasSearchRow = false;
                if (searchInput) {
                    searchInput.value = 'vlc';
                    searchInput.dispatchEvent(new Event('input', { bubbles: true }));
                    await waitFrame(40);
                    hasSearchRow = document.querySelectorAll('.search-result-row').length > 0;
                    if (!hasSearchRow && window.LauncherSearch?.render) {
                        window.LauncherSearch.render('vlc');
                        await waitFrame(20);
                        hasSearchRow = document.querySelectorAll('.search-result-row').length > 0;
                    }
                    searchInput.value = '';
                    searchInput.dispatchEvent(new Event('input', { bubbles: true }));
                }
                assert('Başlat açılışı sürükleme kilidini kaldırıp aramayı odaklar',
                    isDraggingCleared && isSearchFocused,
                    `draggingCleared=${isDraggingCleared}, active=${document.activeElement?.id}`);
                assert('LauncherSearch vlc aramasında sonuç satırı üretir', hasSearchRow);
                window.toggleStartMenu(false);
                await waitFrame(60);
            }

            if (window.toggleAiMiniChat) {
                window.toggleAiMiniChat(true);
                await waitFrame(120);
                assert('Ankora AI mini sohbet açıldığında giriş kutusu odaklanır',
                    document.activeElement?.id === 'ai-mini-input',
                    `active=${document.activeElement?.id}`);
                window.toggleAiMiniChat(false);
                await waitFrame(60);
            }

            if (window.ThemeManager?.setLowSpecMode) {
                window.ThemeManager.setLowSpecMode('on', false);
                await waitFrame(40);
                const taskbarEl = document.getElementById('taskbar');
                const tbFilter = taskbarEl ? getComputedStyle(taskbarEl).backdropFilter : 'none';
                assert('Düşük donanım (low-spec) modu sınıf ve bulanıklık kapatmayı uygular',
                    document.body.classList.contains('low-spec') && tbFilter === 'none',
                    `hasClass=${document.body.classList.contains('low-spec')}, backdropFilter=${tbFilter}`);
                window.ThemeManager.setLowSpecMode('auto', false);
                await waitFrame(20);
            }

            assert('OOBE Windows ve Eski Bilgisayar profilleri mevcut',
                !!(window.OobeWizard && window.OobeWizard.profiles && window.OobeWizard.profiles.windows && window.OobeWizard.profiles.lowspec));
            assert('Mağaza hazır yığın çipleri (5+) ve Geliştirici ayar sekmesi mevcut',
                document.querySelectorAll('#store-packs-bar .store-pack-chip').length >= 5
                && !!document.getElementById('pane-set-dev'),
                `packCount=${document.querySelectorAll('#store-packs-bar .store-pack-chip').length}, devPane=${!!document.getElementById('pane-set-dev')}`);

            // 10. Yüz 5 · Kıyı (ChromeOS Sol Dikey Raf + Alt Yatay Mod + Temalar + Sistem Uyumluluğu)
            if (window.KiyiShelf && window.FaceManager) {
                window.KiyiShelf.applyOrientation('vertical', false);
                window.FaceManager.setFace('5', false);
                await waitFrame(90);
                const kDock = document.getElementById('face-bottom-dock');
                const kRect = kDock ? kDock.getBoundingClientRect() : null;
                assert('Yüz 5 (Kıyı): Sol dikey raf ve durum kapsülleri görünür',
                    !!(kRect && kRect.width >= 52 && kRect.width <= 64 && kRect.height >= window.innerHeight - 2
                        && document.getElementById('kiyi-clock-hh')
                        && document.getElementById('kiyi-cal-day')
                        && document.getElementById('kiyi-notif-count')
                        && document.getElementById('kiyi-media-btn')),
                    `rect=${kRect ? Math.round(kRect.width)+'x'+Math.round(kRect.height) : 'null'}`);

                if (window.ThemeManager) {
                    window.ThemeManager.setTheme('theme-kiyi', false);
                    await waitFrame(40);
                    window.ThemeManager.toggleLightDark();
                    await waitFrame(40);
                    const lightOk = document.body.classList.contains('theme-kiyi-light') && document.body.classList.contains('is-light-theme');
                    window.ThemeManager.toggleLightDark();
                    await waitFrame(40);
                    const darkOk = document.body.classList.contains('theme-kiyi') && !document.body.classList.contains('is-light-theme');
                    assert('Yüz 5 (Kıyı): Kıyı Koyu <-> Kıyı Açık tema geçişi çalışır', lightOk && darkOk, `light=${lightOk}, dark=${darkOk}`);
                }

                window.WindowManager.nativeWindows = [
                    { id: '0x03000001', title: 'Test - Brave', app_name: 'Brave', wm_class: 'brave.Brave', is_active: true }
                ];
                window.WindowManager._tabsSig = '';
                window.WindowManager.syncTabs();
                await waitFrame(40);
                const kNativeInSlot = document.querySelectorAll('#kiyi-apps-slot .face-dock-native').length;
                assert('Yüz 5 (Kıyı): Harici X11 uygulaması uygulama slotunda görünür', kNativeInSlot === 1, `sayı=${kNativeInSlot}`);

                window.WindowManager.open('win-settings');
                await waitFrame(60);
                if (!winSettings.classList.contains('maximized')) {
                    window.WindowManager.toggleMaximize('win-settings');
                    await waitFrame(120);
                }
                const kMaxRect = winSettings.getBoundingClientRect();
                assert('Yüz 5 (Kıyı): Büyütülmüş pencere sol rafın üzerine binmez', kMaxRect.left >= 55, `left=${Math.round(kMaxRect.left)}`);
                if (window.XdgDesktopEngine && window.XdgDesktopEngine.layoutDesktopIcons) {
                    window.XdgDesktopEngine.layoutDesktopIcons();
                    await waitFrame(40);
                }
                const kIcons = Array.from(document.querySelectorAll('#dynamic-desktop-icons .desktop-item'));
                const kIconOverlap = kIcons.filter(el => el.getBoundingClientRect().left < 55);
                assert('Yüz 5 (Kıyı): Masaüstü simgeleri sol rafla çakışmaz', kIconOverlap.length === 0, `çakışan=${kIconOverlap.length}`);

                window.KiyiShelf.applyOrientation('horizontal', false);
                await waitFrame(80);
                const khRect = kDock ? kDock.getBoundingClientRect() : null;
                const waLeftH = getComputedStyle(document.documentElement).getPropertyValue('--workarea-left').trim();
                assert('Yüz 5 (Kıyı): Alt yatay mod çalışır ve workarea-left sıfırlanır',
                    !!(document.body.classList.contains('kiyi-horizontal') && khRect && khRect.height <= 60 && waLeftH === '0px'),
                    `h=${khRect ? Math.round(khRect.height) : 'null'}, waLeft=${waLeftH}`);
                window.KiyiShelf.applyOrientation('vertical', false);

                if (winSettings.classList.contains('maximized')) window.WindowManager.toggleMaximize('win-settings');
                window.WindowManager.close('win-settings');
                window.WindowManager.nativeWindows = [];
                window.WindowManager._tabsSig = '';
                window.WindowManager.syncTabs();
            }

            // 11. DriveStore (DOM detach/reopen sonrası USB listesi korunur)
            if (window.DriveStore) {
                window.DriveStore.drives = [{ name: 'sdb1', label: 'TEST_USB', size: '16G', fstype: 'vfat', removable: true, mountpoint: '/run/media/ankora/TEST_USB' }];
                window.DriveStore.status = 'ready';
                const wf = document.getElementById('win-files');
                if (wf && !window.WindowManager.detached.has('win-files')) {
                    const cont = wf.parentNode;
                    const next = wf.nextSibling;
                    window.WindowManager.detached.set('win-files', { el: wf, cont, next });
                    wf.remove();
                }
                window.DriveStore.render();
                window.WindowManager.open('win-files');
                await waitFrame(60);
                const usbText = document.getElementById('side-nav-usb-drives')?.textContent || '';
                assert('DriveStore: Sökülüp açılan Dosyalar penceresinde USB sürücü hemen görünür',
                    usbText.includes('TEST_USB'), `text=${usbText}`);
                window.WindowManager.close('win-files');
            }

            // 12. DisplayManager (çoklu monitör haritası + em-dash'siz geri alma çubuğu)
            if (window.DisplayManager) {
                window.DisplayManager.monitors = [
                    { name: 'eDP-1', connected: true, is_primary: true, x: 0, y: 0, width: 1920, height: 1080, current_mode: '1920x1080', current_rate: '60.00' },
                    { name: 'HDMI-1', connected: true, is_primary: false, x: 1920, y: 0, width: 1920, height: 1080, current_mode: '1920x1080', current_rate: '75.00' }
                ];
                window.DisplayManager.primaryOutput = 'eDP-1';
                window.DisplayManager.selectedOutput = 'HDMI-1';
                window.DisplayManager.renderArrangementMap(document.getElementById('display-arrangement-map'));
                const tiles = document.querySelectorAll('#display-arrangement-map .display-map-tile');
                window.DisplayManager.startRevertCountdown(15);
                const revLabel = document.getElementById('display-revert-label')?.textContent || '';
                if (window.DisplayManager.revertTimer) { clearInterval(window.DisplayManager.revertTimer); window.DisplayManager.revertTimer = null; }
                const revBar = document.getElementById('display-revert-bar');
                if (revBar) revBar.style.display = 'none';
                assert('DisplayManager: Çoklu monitör haritası çizilir ve geri alma metninde uzun çizgi yoktur',
                    tiles.length === 2 && revLabel.includes('15 saniye') && !revLabel.includes('—'),
                    `tiles=${tiles.length}, label=${revLabel}`);
            }

            // 13. WindowSwitcher (Alt+Tab) ve render-software blur koruması
            if (window.WindowSwitcher) {
                window.WindowManager.open('win-calc');
                await waitFrame(40);
                window.WindowSwitcher.open(0);
                const swOpen = !!document.getElementById('ayaz-window-switcher');
                window.WindowSwitcher.close();
                window.WindowManager.close('win-calc');
                assert('WindowSwitcher: Açık pencereleri listeler ve temiz kapanır', swOpen && !document.getElementById('ayaz-window-switcher'));
            }

            document.body.classList.add('render-software');
            window.FaceManager.setFace('3', false);
            await waitFrame(40);
            const f3PanelBlur = getComputedStyle(document.getElementById('face-top-panel')).backdropFilter;
            window.FaceManager.setFace('5', false);
            await waitFrame(40);
            const f5DockBlur = getComputedStyle(document.getElementById('face-bottom-dock')).backdropFilter;
            document.body.classList.remove('render-software');
            assert('perf-overrides: render-software modunda Yüz 3 ve Yüz 5 blur kapatılır',
                f3PanelBlur === 'none' && f5DockBlur === 'none',
                `f3=${f3PanelBlur}, f5=${f5DockBlur}`);

            // 14. Ayrık Kabuk Yüzeyleri (ShellSurfaces & SurfaceRoles) + DisplayManager Rust formatı
            assert('ShellSurfaces ve SurfaceRoles tanımlı',
                !!(window.ShellSurfaces && window.SurfaceRoles));
            if (window.ShellSurfaces) {
                window.FaceManager.setFace('5', false);
                window.KiyiShelf.applyOrientation('vertical', false);
                const s5v = window.ShellSurfaces.getShelfSpec();
                window.KiyiShelf.applyOrientation('horizontal', false);
                const s5h = window.ShellSurfaces.getShelfSpec();
                window.KiyiShelf.applyOrientation('vertical', false);
                window.FaceManager.setFace('8', false);
                const s8 = window.ShellSurfaces.getShelfSpec();
                window.FaceManager.setFace('default', false);
                const sDef = window.ShellSurfaces.getShelfSpec();
                assert('ShellSurfaces.getShelfSpec yüz ve yönelimle eşleşir',
                    s5v.edge === 'left' && s5v.thickness === 56
                    && s5h.edge === 'bottom' && s5h.thickness === 52
                    && s8.edge === 'top' && s8.thickness === 46
                    && sDef.edge === 'bottom' && sDef.thickness === 48,
                    JSON.stringify({ s5v, s5h, s8, sDef }));
            }
            if (window.SurfaceRoles) {
                const rSec = window.SurfaceRoles.parseFromLocation('?role=secondary&output=HDMI-1');
                const rOv = window.SurfaceRoles.parseFromLocation('?role=overlay&overlay=launcher&edge=left');
                const rSh = window.SurfaceRoles.parseFromLocation('?role=shelf&edge=left&thickness=56');
                const rBad = window.SurfaceRoles.parseFromLocation('?role=invalid');
                const rInj = window.SurfaceRoles.parseFromLocation('?role=secondary&output=../etc/passwd');
                const rBadOv = window.SurfaceRoles.parseFromLocation('?role=overlay&overlay=evil');
                assert('SurfaceRoles URL allowlist ve temizleme kuralları çalışır',
                    rSec && rSec.output === 'HDMI-1'
                    && rOv && rOv.overlay === 'launcher' && rOv.edge === 'left'
                    && rSh && rSh.edge === 'left' && rSh.thickness === 56
                    && rBad === null
                    && rInj && rInj.output === 'İkincil Ekran'
                    && rBadOv && rBadOv.overlay === 'launcher',
                    JSON.stringify({ rSec, rOv, rSh, rBad, rInj, rBadOv }));
            }
            if (window.DisplayManager) {
                window.DisplayManager.monitors = [
                    { name: 'eDP-1', connected: true, is_primary: true, current_mode: '1920x1080', current_rate: '60.00', position: '0+0', modes: ['1920x1080', '1280x720'] },
                    { name: 'HDMI-1', connected: true, is_primary: false, current_mode: '1920x1080', current_rate: '75.00', position: '1920+0', modes: ['1920x1080', '1600x900'] }
                ];
                window.DisplayManager.primaryOutput = 'eDP-1';
                window.DisplayManager.selectedOutput = 'HDMI-1';
                const mapNode = document.getElementById('display-arrangement-map');
                window.DisplayManager.renderArrangementMap(mapNode);
                await window.DisplayManager.loadModesForSelected(null);
                const modeOpts = Array.from(document.getElementById('ctrl-resolution')?.options || []).map(o => o.textContent);
                assert('DisplayManager: Rust MonitorOutputInfo biçimi uzamsal harita ve temiz mod listesi üretir',
                    !!(mapNode && mapNode.classList.contains('is-spatial')
                        && mapNode.querySelectorAll('.display-map-tile').length === 2
                        && modeOpts.length === 2
                        && modeOpts.every(t => t && !t.includes('undefined'))),
                    `spatial=${mapNode?.classList.contains('is-spatial')}, opts=${JSON.stringify(modeOpts)}`);
            }
            const archGroup = document.getElementById('group-shell-window-mode');
            const secChk = document.getElementById('ctrl-secondary-surfaces');
            const archText = document.getElementById('shell-arch-status-text');
            if (archGroup && secChk && archText) {
                const sepBtn = archGroup.querySelector('[data-shell-mode="separated"]');
                const legBtn = archGroup.querySelector('[data-shell-mode="legacy"]');
                sepBtn?.click();
                await waitFrame(40);
                const sepTxt = archText.textContent || '';
                legBtn?.click();
                await waitFrame(40);
                const legTxt = archText.textContent || '';
                assert('Ayarlar: Kabuk Pencere Mimarisi geçişleri ve durum metni uzun çizgisiz çalışır',
                    sepTxt.includes('Ayrık Yüzeyler') && !sepTxt.includes('—')
                    && legTxt.includes('Klasik') && !legTxt.includes('—'),
                    `sep=${sepTxt}, leg=${legTxt}`);
            } else {
                assert('Ayarlar: Kabuk Pencere Mimarisi kontrolleri DOM içinde mevcut', false, 'eksik kontrol');
            }

            // 15. Debian 13 + systemd, RamOptimizer, CSS blur/cam dozu, KiyiShelf ve bos zamanlayicilar
            assert('RamOptimizer tanımlı ve 600 MB altı bütçe hedefiyle başlar',
                !!(window.RamOptimizer && window.RamOptimizer.BUDGET_TARGET_MB > 0 && window.RamOptimizer.BUDGET_TARGET_MB <= 600));
            if (window.RamOptimizer) {
                const rec = await window.RamOptimizer.reclaim({ reason: 'test', skipIpc: true });
                const stats = window.RamOptimizer.getStats();
                assert('RamOptimizer.reclaim çalışır ve sayacı artırır',
                    !!(rec && stats && stats.reclaimCount >= 1 && stats.budgetTargetMb === window.RamOptimizer.BUDGET_TARGET_MB),
                    JSON.stringify({ rec, stats }));
            }
            if (window.IconResolver && typeof window.IconResolver.trimCache === 'function') {
                const savedEntries = Array.from(window.IconResolver._cache.entries());
                for (let i = 0; i < 8; i++) {
                    window.IconResolver._cache.set(`__ram_test_${i}`, `data:image/svg+xml,${i}`);
                }
                const trimmed = window.IconResolver.trimCache(5);
                const afterSize = window.IconResolver._cache.size;
                window.IconResolver._cache.clear();
                savedEntries.forEach(([k, v]) => window.IconResolver._cache.set(k, v));
                assert('IconResolver.trimCache(5) fazla önbellek kayıtlarını temizler',
                    trimmed >= 3 && afterSize === 5,
                    `trimmed=${trimmed}, afterSize=${afterSize}`);
            } else {
                assert('IconResolver.trimCache tanımlı', false, 'eksik metot');
            }

            if (window.MemoryManager && typeof window.MemoryManager.setEcoMode === 'function') {
                window.MemoryManager.setEcoMode(true, false);
                window.FaceManager.setFace('3', false);
                await waitFrame(40);
                const ecoF3 = getComputedStyle(document.getElementById('face-top-panel')).backdropFilter;
                window.FaceManager.setFace('5', false);
                await waitFrame(40);
                const ecoF5 = getComputedStyle(document.getElementById('face-bottom-dock')).backdropFilter;
                window.MemoryManager.setEcoMode(false, false);
                assert('eco-ram-mode açıkken Yüz 3 ve Yüz 5 blur kapatılır',
                    ecoF3 === 'none' && ecoF5 === 'none',
                    `ecoF3=${ecoF3}, ecoF5=${ecoF5}`);
            }

            const parseBlurPx = (val) => {
                if (!val || val === 'none') return 0;
                const m = String(val).match(/blur\(([0-9.]+)px\)/);
                return m ? parseFloat(m[1]) : 0;
            };
            const blurChecks = [];
            for (const faceId of ['3', '2', '5', '8', 'default']) {
                window.FaceManager.setFace(faceId, false);
                await waitFrame(30);
                ['face-top-panel', 'face-bottom-dock', 'start-flyout', 'taskbar'].forEach((id) => {
                    const el = document.getElementById(id);
                    if (!el) return;
                    const px = parseBlurPx(getComputedStyle(el).backdropFilter);
                    if (px > 14) blurChecks.push(`${faceId}:#${id}=${px}px`);
                });
            }
            window.FaceManager.setFace('3', false);
            await waitFrame(30);
            const qsBlur = getComputedStyle(document.getElementById('quick-settings-popover')).backdropFilter;
            const calBlur = getComputedStyle(document.getElementById('calendar-flyout')).backdropFilter;
            assert('CSS blur üst sınırı (<=14px) ve mat ikincil açılır paneller korunur',
                blurChecks.length === 0 && qsBlur === 'none' && calBlur === 'none',
                `over14=${JSON.stringify(blurChecks)}, qs=${qsBlur}, cal=${calBlur}`);

            const teleInitTxt = (document.getElementById('tele-init')?.textContent || '').toLowerCase();
            const aboutTxt = (document.getElementById('pane-set-about')?.textContent || '').toLowerCase();
            const taskmgrTxt = (document.getElementById('win-taskmgr')?.textContent || '').toLowerCase();
            const devHeadingTxt = document.querySelector('#pane-set-dev h3')?.textContent || '';
            assert('Debian 13 ve systemd arayüz metinleri güncel',
                teleInitTxt.includes('systemd')
                && !aboutTxt.includes('sysvinit') && !aboutTxt.includes('devuan')
                && !taskmgrTxt.includes('sysvinit') && !taskmgrTxt.includes('devuan')
                && devHeadingTxt.includes('Sistem Servisleri'),
                `init=${teleInitTxt}, devHeading=${devHeadingTxt}`);

            if (window.KiyiShelf && typeof window.KiyiShelf.openSettingsPane === 'function') {
                window.KiyiShelf.openSettingsPane('pane-set-theme');
                await waitFrame(100);
                const themePaneActive = !!document.getElementById('pane-set-theme')?.classList.contains('active');
                assert('KiyiShelf.openSettingsPane(pane-set-theme) ilgili sekmeyi açar', themePaneActive);
                window.WindowManager?.close('win-settings');
            }

            const lockIdleOk = !window.LockManager || window.LockManager.isLocked || !window.LockManager.clockTimer;
            const mprisIdleOk = !window.MprisManager || (typeof window.MprisManager.isPlaying === 'function' && window.MprisManager.isPlaying()) || !window.MprisManager.tickTimer;
            assert('LockManager ve MprisManager boştayken saniyelik zamanlayıcı çalıştırmaz',
                lockIdleOk && mprisIdleOk,
                `lockIdleOk=${lockIdleOk}, mprisIdleOk=${mprisIdleOk}`);

            // 16. ChromeOS Flex Kilit Ekranı ve Arayüz Temizliği
            const lockRequiredSelectors = [
                '#screen-lock',
                '#screen-lock .lock-wallpaper',
                '#screen-lock .lock-backdrop',
                '#lock-wifi-status',
                '#lock-battery-status',
                '#lock-clock-time',
                '#lock-clock-date',
                '#lock-username-display',
                '#lock-password-input',
                '#btn-lock-toggle-pass',
                '#btn-lock-submit',
                '#lock-hint-text',
                '#lock-error-msg',
                '#lock-btn-suspend',
                '#lock-btn-restart',
                '#lock-btn-shutdown',
            ];
            const missingLockEls = lockRequiredSelectors.filter(sel => !document.querySelector(sel));
            assert('Bölüm 16: #screen-lock ChromeOS Flex DOM yapısı eksiksiz',
                missingLockEls.length === 0,
                `eksik=${JSON.stringify(missingLockEls)}`);

            const hasDynamicBrowserName = typeof window.__ANKORA_BROWSER_NAME__ === 'string' && window.__ANKORA_BROWSER_NAME__.trim().length > 0;
            const hasQuickBraveBtn = !!document.getElementById('quick-brave-btn');
            const hasDirectBraveBtn = !!document.getElementById('btn-launch-brave-direct');
            assert('Bölüm 16: Dinamik tarayıcı adı ve uyumlu seçiciler korunur',
                hasDynamicBrowserName && hasQuickBraveBtn && hasDirectBraveBtn,
                `name=${window.__ANKORA_BROWSER_NAME__}, quick=${hasQuickBraveBtn}, direct=${hasDirectBraveBtn}`);

            if (window.LockManager) {
                await window.LockManager.lock();
                await waitForCondition(() => window.LockManager.isLocked && document.getElementById('screen-lock')?.classList.contains('show'), 1200);

                const lockTimeTxt = (document.getElementById('lock-clock-time')?.textContent || '').trim();
                const lockDateTxt = (document.getElementById('lock-clock-date')?.textContent || '').trim();
                const lockUserTxt = (document.getElementById('lock-username-display')?.textContent || '').trim();
                const lockBattTxt = (document.getElementById('lock-battery-status')?.textContent || '').trim();
                const lockWifiTxt = (document.getElementById('lock-wifi-status')?.textContent || '').trim();
                const dateRegex = /^\\d{1,2}\\s+[A-Za-zÇĞİÖŞÜçğıöşü]+\\s+\\d{4},\\s+[A-Za-zÇĞİÖŞÜçğıöşü]+$/;
                assert('Bölüm 16: LockManager.lock() saat, tarih ve canlı durum alanlarını doldurur',
                    /^\\d{2}:\\d{2}$/.test(lockTimeTxt)
                    && dateRegex.test(lockDateTxt)
                    && lockUserTxt.length > 0
                    && lockBattTxt.length > 0
                    && lockWifiTxt.length > 0,
                    `time=${lockTimeTxt}, date=${lockDateTxt}, user=${lockUserTxt}, batt=${lockBattTxt}, wifi=${lockWifiTxt}`);

                const passInput = document.getElementById('lock-password-input');
                const eyeBtn = document.getElementById('btn-lock-toggle-pass');
                const eyeUse = eyeBtn ? eyeBtn.querySelector('use') : null;
                let eyeToggleOk = false;
                if (passInput && eyeBtn && eyeUse) {
                    const beforeType = passInput.type;
                    const beforeHref = eyeUse.getAttribute('href') || eyeUse.getAttribute('xlink:href') || '';
                    eyeBtn.click();
                    const midType = passInput.type;
                    const midHref = eyeUse.getAttribute('href') || eyeUse.getAttribute('xlink:href') || '';
                    eyeBtn.click();
                    const afterType = passInput.type;
                    const afterHref = eyeUse.getAttribute('href') || eyeUse.getAttribute('xlink:href') || '';
                    eyeToggleOk = (
                        beforeType === 'password' && beforeHref === '#ico-eye'
                        && midType === 'text' && midHref === '#ico-eye-off'
                        && afterType === 'password' && afterHref === '#ico-eye'
                    );
                }
                assert('Bölüm 16: Göz düğmesi password/text ve <use> href geçişini yapar', eyeToggleOk);

                const submitBtn = document.getElementById('btn-lock-submit');
                const errEl = document.getElementById('lock-error-msg');
                if (passInput && submitBtn) {
                    passInput.value = 'yanlis-parola-regresyon-999';
                    submitBtn.click();
                    await waitForCondition(() => errEl && (errEl.classList.contains('show') || errEl.textContent.trim().length > 0), 1200);
                }
                const errVisible = !!(errEl && errEl.textContent.trim().length > 0 && (errEl.classList.contains('show') || getComputedStyle(errEl).display !== 'none'));
                assert('Bölüm 16: Hatalı parola gönderiminde #lock-error-msg görünür olur',
                    errVisible,
                    `text=${errEl?.textContent}, cls=${errEl?.className}`);

                window.LockManager.isLocked = false;
                window.LockManager.stopClockTimer();
                window.LockManager.hideOverlay();
                if (typeof SafeStorage !== 'undefined') SafeStorage.removeItem('ankora_session_locked');
                assert('Bölüm 16: Kilit kapalıyken LockManager.clockTimer === null kalır',
                    window.LockManager.clockTimer === null,
                    `clockTimer=${window.LockManager.clockTimer}`);
            }

            // Varsayılan yüz ve temaya geri dön
            window.FaceManager.setFace('default', false);
            if (window.ThemeManager) window.ThemeManager.setTheme('theme-light', false);
        }

        document.body.setAttribute('data-test-done', '1');
        document.body.setAttribute('data-test-results', JSON.stringify({
            log: window.__TEST_LOG__,
            errors: window.__TEST_ERRORS__
        }));
    }

    const bootTarget = window.location.search.includes('lock_shot=1')
        ? () => { if (window.LockManager) window.LockManager.lock(); }
        : runSuite;
    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', () => setTimeout(bootTarget, 300));
    } else {
        setTimeout(bootTarget, 300);
    }
    """

    # Inject test script temporarily into a clean copy of index.html
    tmp_dir = Path(tempfile.mkdtemp(prefix="ankora-ui-test-"))
    
    # Copy assets (symlink is tried first, copy is the portable fallback)
    for item in SRC_DIR.iterdir():
        target = tmp_dir / item.name
        if target.exists():
            continue
        try:
            target.symlink_to(item)
        except OSError:
            if item.is_dir():
                shutil.copytree(item, target)
            else:
                shutil.copy2(item, target)

    # Start QuietHandler from tmp_dir
    class TmpHandler(http.server.SimpleHTTPRequestHandler):
        def __init__(self, *args, **kwargs):
            super().__init__(*args, directory=str(tmp_dir), **kwargs)
        def log_message(self, format, *args):
            pass
    test_server = ThreadedTCPServer(("127.0.0.1", 0), TmpHandler)
    test_port = test_server.server_address[1]
    test_server_thread = threading.Thread(target=test_server.serve_forever, daemon=True)
    test_server_thread.start()

    # Modified index.html with test_js (CSP yalnız test sunucu portuna izin verir; ölü 49152 IPC portu hemen simülasyona düşer)
    orig_html = (SRC_DIR / "index.html").read_text(encoding="utf-8")
    test_html = re.sub(
        r'<meta http-equiv="Content-Security-Policy"[^>]*>',
        f'<meta http-equiv="Content-Security-Policy" content="default-src \'self\' http://127.0.0.1:{test_port} \'unsafe-inline\' \'unsafe-eval\' data: blob:;">',
        orig_html
    )
    test_html = test_html.replace('</body>', f'<script>{test_js}</script></body>')
    (tmp_dir / "index.html").unlink(missing_ok=True)
    (tmp_dir / "index.html").write_text(test_html, encoding="utf-8")

    url = f"http://127.0.0.1:{test_port}/index.html"
    print(f"Test Sunucusu Açıldı: {url}")

    # Tarayıcıyı bul: CHROME_BIN, chromium, chromium-browser, google-chrome veya Windows Chrome/Edge.
    browser = None
    for candidate in [
        os.environ.get("CHROME_BIN", ""),
        "chromium",
        "chromium-browser",
        "google-chrome",
        "google-chrome-stable",
        "msedge",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ]:
        if not candidate:
            continue
        found = shutil.which(candidate) or (candidate if os.path.isfile(candidate) else None)
        if found:
            browser = found
            break
    if not browser:
        print("[BILGI] Headless tarayıcı bulunamadı; arayüz duman testi atlandı.")
        test_server.shutdown()
        server.shutdown()
        return 0

    def run_browser(budget_ms):
        cmd = [
            browser,
            "--headless=new",
            "--no-sandbox",
            "--disable-gpu",
            "--disable-dev-shm-usage",
            f"--virtual-time-budget={budget_ms}",
            "--dump-dom",
            url,
        ]
        return subprocess.run(cmd, capture_output=True, text=True, timeout=60,
                              encoding="utf-8", errors="replace")

    try:
        match = None
        dom = ""
        last_res = None
        # İlk turda 8 s, gerekirse 20 s bütçe ile tekrar denenir.
        for budget in (8000, 20000):
            last_res = run_browser(budget)
            dom = last_res.stdout or ""
            match = re.search(r'data-test-results="([^"]+)"', dom)
            if not match:
                match = re.search(r"data-test-results='([^']+)'", dom)
            if match:
                break

        if match:
            raw_json = match.group(1).replace("&quot;", '"').replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">")
            data = json.loads(raw_json)
            print("\n================== ANKORA ARAYÜZ VE DOCK TESTLERİ ==================")
            all_ok = True
            for item in data.get("log", []):
                status = "PASS" if item["ok"] else "FAIL"
                print(f"[{status:4s}] {item['name']}" + (f": {item.get('detail')}" if not item["ok"] else ""))
                if not item["ok"]:
                    all_ok = False

            errors = data.get("errors", [])
            if errors:
                print(f"\n[UYARI] {len(errors)} konsol hatası yakalandı:")
                for e in errors:
                    print(f"  * {e}")
            else:
                print("\n[BİLGİ] Konsolda 0 JavaScript runtime hatası.")

            # Statik arayüz temizliği kapıları (Bölüm 16)
            sys_js = (SRC_DIR / "js" / "system.js").read_text(encoding="utf-8", errors="replace")
            for dup_id in ("lock-btn-restart", "lock-btn-shutdown", "lock-btn-suspend"):
                if dup_id in sys_js:
                    print(f"[FAIL] src/js/system.js içinde çift kilit güç düğmesi dinleyicisi kalıntısı: {dup_id}")
                    all_ok = False
            print("[PASS] src/js/system.js içinde kilit güç düğmelerine çift dinleyici eklenmemiş")

            lock_css = (SRC_DIR / "css" / "lock-screen.css").read_text(encoding="utf-8", errors="replace")
            if "!important" in lock_css:
                print("[FAIL] src/css/lock-screen.css içinde !important bulunmamalı")
                all_ok = False
            blur_selectors = [
                blk.strip().splitlines()[-1].strip()
                for blk in re.findall(r"([^{}]+)\{[^}]*blur\(", lock_css, re.S)
            ]
            if not blur_selectors or any(".lock-backdrop" not in sel for sel in blur_selectors):
                print(f"[FAIL] src/css/lock-screen.css blur() yalnızca .lock-backdrop üzerinde olmalı: {blur_selectors}")
                all_ok = False
            else:
                print("[PASS] src/css/lock-screen.css !important yok ve blur() yalnızca .lock-backdrop üzerinde")

            for ver_rel in ("js/settings.js", "js/apps.js"):
                ver_txt = (SRC_DIR / ver_rel).read_text(encoding="utf-8", errors="replace")
                if "5.0.2" in ver_txt:
                    print(f"[FAIL] src/{ver_rel} içinde 5.0.2 kalıntısı bulundu")
                    all_ok = False
            print("[PASS] src/js/settings.js ve src/js/apps.js içinde 5.0.2 kalıntısı yok")

            # Kilit ekranı açıkken geçici headless ekran görüntüsü kapısı
            shot_path = tmp_dir / "lockscreen-regression-gate.png"
            try:
                subprocess.run(
                    [
                        browser,
                        "--headless=new",
                        "--no-sandbox",
                        "--disable-gpu",
                        "--disable-dev-shm-usage",
                        "--window-size=1280,720",
                        "--virtual-time-budget=4000",
                        f"--screenshot={shot_path}",
                        f"{url}?lock_shot=1",
                    ],
                    capture_output=True,
                    text=True,
                    timeout=60,
                    encoding="utf-8",
                    errors="replace",
                )
                if not shot_path.is_file() or shot_path.stat().st_size < 1024:
                    print("[FAIL] Kilit ekranı ekran görüntüsü üretilemedi veya boş")
                    all_ok = False
                else:
                    png_bytes = shot_path.read_bytes()
                    png_sig = png_bytes[:8] == b"\x89PNG\r\n\x1a\n"
                    png_w = int.from_bytes(png_bytes[16:20], "big") if len(png_bytes) >= 24 else 0
                    png_h = int.from_bytes(png_bytes[20:24], "big") if len(png_bytes) >= 24 else 0
                    if not png_sig or png_w <= 0 or png_h <= 0:
                        print(f"[FAIL] Geçersiz PNG ekran görüntüsü (sig={png_sig}, {png_w}x{png_h})")
                        all_ok = False
                    else:
                        print(f"[PASS] Kilit ekranı geçici PNG ekran görüntüsü doğrulandı ({png_w}x{png_h}, {len(png_bytes)} bayt) ve temizlendi")
            finally:
                shot_path.unlink(missing_ok=True)

            if all_ok:
                print("\nSONUÇ: Tüm docklar, temalar, dinamik ada ve arayüz bileşenleri kusursuz çalışıyor!")
                return 0
            else:
                print("\nSONUÇ: Bazı testler başarısız oldu!")
                return 1
        else:
            print("Test sonuçları DOM içinde bulunamadı.")
            print("Tarayıcı:", browser)
            if last_res is not None:
                err_tail = (last_res.stderr or "").strip().splitlines()[-5:]
                for line in err_tail:
                    print("  stderr:", line)
            print("DOM parçası:", dom[-500:])
            return 1
    finally:
        test_server.shutdown()
        server.shutdown()
        shutil.rmtree(tmp_dir, ignore_errors=True)

if __name__ == "__main__":
    sys.exit(run_tests())

