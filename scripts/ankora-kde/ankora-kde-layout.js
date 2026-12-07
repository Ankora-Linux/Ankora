// ==============================================================================
// Ankora Linux — KDE Plasma 6 Modern Rice Layout Script
// - Sleek compact 36px docked bottom taskbar (Ankora Kickoff with curated
//   favorites, FairyWren_Dark icontasks, Ankora AI bubble, systray, single-row
//   clock, showdesktop)
// - Optional top-left transparent desktop clock + date + weather widget
//   (org.ankora.desktopclock)
// - Optional floating Dynamic-Island-style now-playing widget right above dock
//   (org.ankora.nowplaying)
// - Applies Ankora mountain wallpaper to all desktops
// ==============================================================================

var enableClockWidget = (typeof ANKORA_ENABLE_CLOCK !== "undefined") ? !!ANKORA_ENABLE_CLOCK : true;
var enableMediaWidget = (typeof ANKORA_ENABLE_MEDIA !== "undefined") ? !!ANKORA_ENABLE_MEDIA : true;
var terminalDesktop = (typeof ANKORA_TERM_SVC !== "undefined" && ANKORA_TERM_SVC) ? ANKORA_TERM_SVC : "org.kde.konsole.desktop";
var wallpaperPath = "/usr/share/backgrounds/ankora/wallpaper-mountain.jpg";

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
    w.writeConfig("showDate", true);
    w.writeConfig("dateFormat", "custom");
    w.writeConfig("customDateFormat", "dd.MM.yyyy");
    w.writeConfig("use24hFormat", 2);
    w.writeConfig("dateDisplayFormat", "BesideTime");
    safeReload(w);
}

// 1. Configure sleek compact 36px docked bottom taskbar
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
targetPanel.lengthMode = "fit";
targetPanel.floating = false;
targetPanel.height = 36;
targetPanel.hiding = "none";

var pWidgets = targetPanel.widgets();
var hasKickoff = false;
var hasTasks = false;
var hasBubble = false;
var hasTray = false;
var hasClock = false;
var hasShowDesktop = false;

var defaultPins = [
    "applications:brave-browser.desktop",
    "applications:org.kde.dolphin.desktop",
    "applications:" + terminalDesktop,
    "applications:ankora-store.desktop",
    "applications:ankora-ai.desktop",
    "applications:ankora-settings.desktop"
];

for (var j = 0; j < pWidgets.length; j++) {
    var w = pWidgets[j];
    if (w.type === "org.kde.plasma.kickoff" || w.type === "org.kde.plasma.kicker") {
        hasKickoff = true;
        configureKickoff(w);
    } else if (w.type === "org.kde.plasma.icontasks" || w.type === "org.kde.plasma.taskmanager") {
        hasTasks = true;
        w.currentConfigGroup = ["General"];
        var cur = String(w.readConfig("launchers", "") || "");
        var items = cur ? cur.split(",").filter(Boolean) : [];
        for (var k = 0; k < defaultPins.length; k++) {
            if (items.indexOf(defaultPins[k]) === -1) {
                items.push(defaultPins[k]);
            }
        }
        w.writeConfig("launchers", items.join(","));
        w.writeConfig("groupedTaskVisualization", 2);
        safeReload(w);
    } else if (w.type === "org.kde.plasma.icon") {
        w.currentConfigGroup = ["General"];
        if (String(w.readConfig("url", "")).indexOf("ankora-ai-bubble") !== -1) {
            hasBubble = true;
        }
    } else if (w.type === "org.kde.plasma.systemtray") {
        hasTray = true;
    } else if (w.type === "org.kde.plasma.digitalclock") {
        hasClock = true;
        configureClock(w);
    } else if (w.type === "org.kde.plasma.showdesktop" || w.type === "org.kde.plasma.minimizeall") {
        hasShowDesktop = true;
    } else if (w.type === "org.kde.plasma.marginsseparator" || w.type === "org.kde.plasma.panelspacer") {
        // Keep dock compact and fit-content
        w.remove();
    }
}

if (!hasKickoff) {
    var ko = targetPanel.addWidget("org.kde.plasma.kickoff");
    if (ko) {
        configureKickoff(ko);
    }
}
if (!hasTasks) {
    var tk = targetPanel.addWidget("org.kde.plasma.icontasks");
    if (tk) {
        tk.currentConfigGroup = ["General"];
        tk.writeConfig("launchers", defaultPins.join(","));
        tk.writeConfig("groupedTaskVisualization", 2);
        safeReload(tk);
    }
}
if (!hasBubble) {
    var aiw = targetPanel.addWidget("org.kde.plasma.icon");
    if (aiw) {
        aiw.currentConfigGroup = ["General"];
        aiw.writeConfig("url", "file:///usr/share/applications/ankora-ai-bubble.desktop");
        safeReload(aiw);
    }
}
if (!hasTray) {
    targetPanel.addWidget("org.kde.plasma.systemtray");
}
if (!hasClock) {
    var clk = targetPanel.addWidget("org.kde.plasma.digitalclock");
    if (clk) {
        configureClock(clk);
    }
}
if (!hasShowDesktop) {
    targetPanel.addWidget("org.kde.plasma.showdesktop");
}

// 2. Apply Ankora wallpaper and optional floating desktop widgets on primary desktop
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

        // Top-left transparent clock + date + weather widget
        if (enableClockWidget && !hasDesktopClock) {
            desk.addWidget("org.ankora.desktopclock", 36, 28, 280, 210);
        }

        // Bottom-center floating Dynamic-Island-style media widget right above dock
        if (enableMediaWidget && !hasNowPlaying) {
            var mw = 360;
            var mh = 76;
            var mx = Math.round((sw - mw) / 2);
            var my = Math.max(120, sh - mh - 52);
            desk.addWidget("org.ankora.nowplaying", mx, my, mw, mh);
        }
    }
}
