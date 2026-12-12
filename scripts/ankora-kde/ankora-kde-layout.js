// ==============================================================================
// Ankora Linux — KDE Plasma 6 Modern Rice Layout Script
// - Sleek full-width 38px translucent bottom bar with centered pinned apps:
//   Ankora Kickoff -> Spacer -> Centered icontasks -> Spacer -> AI bubble ->
//   Compact systray -> Single-line HH:mm clock -> Show desktop
// - Top-right transparent desktop clock + date + weather (org.ankora.desktopclock)
// - Bottom-center Dynamic-Island-style media widget (org.ankora.nowplaying)
// - Applies Ankora Zirve (Gece) mountain wallpaper to all desktops
// ==============================================================================

var enableClockWidget = (typeof ANKORA_ENABLE_CLOCK !== "undefined") ? !!ANKORA_ENABLE_CLOCK : true;
var enableMediaWidget = (typeof ANKORA_ENABLE_MEDIA !== "undefined") ? !!ANKORA_ENABLE_MEDIA : true;
var terminalDesktop = (typeof ANKORA_TERM_SVC !== "undefined" && ANKORA_TERM_SVC) ? ANKORA_TERM_SVC : "org.kde.konsole.desktop";
var wallpaperPath = "/usr/share/backgrounds/ankora/wallpaper-kde-dark.png";

function safeReload(obj) {
    if (obj && typeof obj.reloadConfig === "function") {
        obj.reloadConfig();
    }
}

function configureKickoff(w) {
    w.currentConfigGroup = ["General"];
    w.writeConfig("icon", "/usr/share/pixmaps/ankora.png");
    w.writeConfig("useCustomButtonImage", true);
    w.writeConfig("customButtonImage", "/usr/share/pixmaps/ankora.png");
    w.writeConfig("favorites", [
        "brave-browser.desktop",
        "org.kde.dolphin.desktop",
        terminalDesktop,
        "ankora-store.desktop",
        "ankora-taskmgr.desktop",
        "ankora-ai.desktop",
        "ankora-settings.desktop",
        "systemsettings.desktop"
    ]);
    w.writeConfig("favoritesPortedToKAstats", true);
    w.writeConfig("switchCategoryOnHover", true);
    w.writeConfig("favoritesDisplay", 0);
    w.writeConfig("applicationsDisplay", 1);
    w.writeConfig("alphaSort", true);
    w.writeConfig("compactMode", true);
    w.writeConfig("showActionButtonCaptions", false);
    w.writeConfig("primaryActions", 3);
    safeReload(w);
}

function configureClock(w) {
    w.currentConfigGroup = ["Appearance"];
    w.writeConfig("showDate", false);
    w.writeConfig("use24hFormat", 2);
    w.writeConfig("autoFontAndSize", true);
    safeReload(w);
}

// 1. Configure sleek 38px full-width translucent bottom taskbar with centered tasks
var allPanels = panels();
var targetPanel = null;
for (var i = 0; i < allPanels.length; i++) {
    if (allPanels[i].location === "bottom") {
        targetPanel = allPanels[i];
        break;
    }
}
if (!targetPanel && allPanels.length > 0) {
    targetPanel = allPanels[0];
}
if (!targetPanel) {
    targetPanel = new Panel();
}

targetPanel.location = "bottom";
targetPanel.alignment = "center";
targetPanel.lengthMode = "fill";
targetPanel.floating = false;
targetPanel.height = 38;
targetPanel.hiding = "none";
try {
    targetPanel.opacity = "translucent";
} catch (e) {}

var defaultPins = [
    "applications:brave-browser.desktop",
    "applications:org.kde.dolphin.desktop",
    "applications:" + terminalDesktop,
    "applications:ankora-store.desktop",
    "applications:ankora-taskmgr.desktop",
    "applications:ankora-ai.desktop",
    "applications:ankora-settings.desktop"
];

// Clear existing stock panel widgets so ordering is deterministic and no dead launchers remain
var existingWidgets = targetPanel.widgets();
for (var rw = existingWidgets.length - 1; rw >= 0; rw--) {
    existingWidgets[rw].remove();
}

var ko = targetPanel.addWidget("org.kde.plasma.kickoff");
if (ko) {
    configureKickoff(ko);
}

targetPanel.addWidget("org.kde.plasma.panelspacer");

var tk = targetPanel.addWidget("org.kde.plasma.icontasks");
if (tk) {
    tk.currentConfigGroup = ["General"];
    tk.writeConfig("launchers", defaultPins.join(","));
    tk.writeConfig("iconSpacing", 1);
    tk.writeConfig("fill", false);
    tk.writeConfig("maxStripes", 1);
    tk.writeConfig("groupedTaskVisualization", 2);
    tk.writeConfig("showOnlyCurrentScreen", true);
    safeReload(tk);
}

targetPanel.addWidget("org.kde.plasma.panelspacer");

var aiw = targetPanel.addWidget("org.kde.plasma.icon");
if (aiw) {
    aiw.currentConfigGroup = ["General"];
    aiw.writeConfig("url", "file:///usr/share/applications/ankora-ai-bubble.desktop");
    safeReload(aiw);
}

var tray = targetPanel.addWidget("org.kde.plasma.systemtray");
if (tray) {
    tray.currentConfigGroup = ["General"];
    tray.writeConfig("iconSize", 1);
    safeReload(tray);
}

var clk = targetPanel.addWidget("org.kde.plasma.digitalclock");
if (clk) {
    configureClock(clk);
}

targetPanel.addWidget("org.kde.plasma.showdesktop");

// 2. Apply Ankora Zirve (Gece) wallpaper and desktop widgets cleanly
var allDesktops = desktops();
for (var dIdx = 0; dIdx < allDesktops.length; dIdx++) {
    var desk = allDesktops[dIdx];
    desk.wallpaperPlugin = "org.kde.image";
    desk.currentConfigGroup = ["Wallpaper", "org.kde.image", "General"];
    desk.writeConfig("Image", "file://" + wallpaperPath);
    desk.writeConfig("FillMode", 2);
    safeReload(desk);

    if (dIdx === 0) {
        var geom = screenGeometry(desk.screen);
        var sw = (geom && geom.width > 0) ? geom.width : 1920;
        var sh = (geom && geom.height > 0) ? geom.height : 1080;

        var dWidgets = desk.widgets();
        var hasDesktopClock = false;
        var hasNowPlaying = false;
        for (var dw = 0; dw < dWidgets.length; dw++) {
            if (dWidgets[dw].type === "org.ankora.desktopclock") {
                hasDesktopClock = true;
            } else if (dWidgets[dw].type === "org.ankora.nowplaying") {
                hasNowPlaying = true;
            }
        }

        // Top-right transparent clock + date + weather widget (never overlaps top-left icons)
        if (enableClockWidget && !hasDesktopClock) {
            var cw = 260;
            var ch = 196;
            var cx = Math.max(240, sw - cw - 36);
            desk.addWidget("org.ankora.desktopclock", cx, 28, cw, ch);
        }

        // Bottom-center floating Dynamic-Island-style media widget right above dock
        if (enableMediaWidget && !hasNowPlaying) {
            var mw = 340;
            var mh = 68;
            var mx = Math.round((sw - mw) / 2);
            var my = Math.max(120, sh - mh - 56);
            desk.addWidget("org.ankora.nowplaying", mx, my, mw, mh);
        }
    }
}
