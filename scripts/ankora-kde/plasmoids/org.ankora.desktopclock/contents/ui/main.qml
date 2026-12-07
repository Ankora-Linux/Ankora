import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.kirigami as Kirigami

PlasmoidItem {
    id: root

    Plasmoid.backgroundHints: PlasmaCore.Types.NoBackground
    preferredRepresentation: fullRepresentation

    property date now: new Date()
    property string tempText: ""
    property string weatherIcon: "weather-few-clouds"
    property bool weatherReady: false

    readonly property var trDays: ["Paz", "Pzt", "Sal", "Çar", "Per", "Cum", "Cmt"]

    function pad2(n) {
        return n < 10 ? ("0" + n) : String(n);
    }

    function iconForWwoCode(code) {
        var c = parseInt(code, 10);
        if (c === 113) return "weather-clear";
        if (c === 116) return "weather-few-clouds";
        if (c === 119 || c === 122) return "weather-clouds";
        if (c === 143 || c === 248 || c === 260) return "weather-fog";
        if (c >= 176 && c <= 200) return "weather-showers-scattered";
        if (c >= 263 && c <= 314) return "weather-showers";
        if (c >= 317 && c <= 377) return "weather-snow";
        if (c >= 386) return "weather-storm";
        return "weather-few-clouds";
    }

    function fetchWeather() {
        if (!Plasmoid.configuration.showWeather) {
            weatherReady = false;
            return;
        }
        var city = String(Plasmoid.configuration.city || "").trim();
        var url = "https://wttr.in/" + encodeURIComponent(city) + "?format=j1";
        var xhr = new XMLHttpRequest();
        xhr.timeout = 8000;
        xhr.onreadystatechange = function() {
            if (xhr.readyState === XMLHttpRequest.DONE && xhr.status === 200) {
                try {
                    var data = JSON.parse(xhr.responseText);
                    if (data && data.current_condition && data.current_condition.length > 0) {
                        var cur = data.current_condition[0];
                        root.tempText = String(cur.temp_C) + "°";
                        root.weatherIcon = root.iconForWwoCode(cur.weatherCode);
                        root.weatherReady = true;
                    }
                } catch (e) {
                    // Offline or malformed response — keep silent
                }
            }
        };
        try {
            xhr.open("GET", url, true);
            xhr.send();
        } catch (e) {
            // Network unavailable
        }
    }

    Timer {
        interval: 1000
        running: true
        repeat: true
        onTriggered: root.now = new Date()
    }

    Timer {
        interval: 1800000
        running: true
        repeat: true
        onTriggered: root.fetchWeather()
    }

    Component.onCompleted: fetchWeather()

    fullRepresentation: Item {
        implicitWidth: 260
        implicitHeight: 196

        ColumnLayout {
            anchors.right: parent.right
            anchors.top: parent.top
            spacing: 4

            // Line 1: Thin large clock (e.g. 0:52)
            Text {
                Layout.alignment: Qt.AlignRight
                text: root.now.getHours() + ":" + root.pad2(root.now.getMinutes())
                font.family: "Inter"
                font.pixelSize: 52
                font.weight: Font.Light
                color: "#f8fafc"
                style: Text.Raised
                styleColor: "#66000000"
                renderType: Text.QtRendering
            }

            // Line 2: Thin date (dd/MM) + muted Turkish weekday
            RowLayout {
                Layout.alignment: Qt.AlignRight
                spacing: 8

                Text {
                    text: root.pad2(root.now.getDate()) + "/" + root.pad2(root.now.getMonth() + 1)
                    font.family: "Inter"
                    font.pixelSize: 38
                    font.weight: Font.Light
                    color: "#f1f5f9"
                    style: Text.Raised
                    styleColor: "#66000000"
                    renderType: Text.QtRendering
                }

                Text {
                    Layout.alignment: Qt.AlignTop
                    Layout.topMargin: 6
                    text: root.trDays[root.now.getDay()]
                    font.family: "Inter"
                    font.pixelSize: 15
                    font.weight: Font.Normal
                    color: "#cbd5e1"
                    opacity: 0.78
                    style: Text.Raised
                    styleColor: "#66000000"
                }
            }

            // Line 3: Temperature + clean weather icon
            RowLayout {
                Layout.alignment: Qt.AlignRight
                visible: Plasmoid.configuration.showWeather && root.weatherReady
                spacing: 10
                Layout.topMargin: 2

                Text {
                    text: root.tempText
                    font.family: "Inter"
                    font.pixelSize: 34
                    font.weight: Font.Light
                    color: "#f8fafc"
                    style: Text.Raised
                    styleColor: "#66000000"
                    renderType: Text.QtRendering
                }

                Kirigami.Icon {
                    source: root.weatherIcon
                    Layout.preferredWidth: 24
                    Layout.preferredHeight: 24
                    Layout.alignment: Qt.AlignVCenter
                }
            }
        }
    }
}
