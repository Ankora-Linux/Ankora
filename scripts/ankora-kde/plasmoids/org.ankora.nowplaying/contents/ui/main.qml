import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.private.mpris as Mpris
import org.kde.kirigami as Kirigami

PlasmoidItem {
    id: root

    Plasmoid.backgroundHints: PlasmaCore.Types.NoBackground
    preferredRepresentation: fullRepresentation

    Mpris.Mpris2Model {
        id: mprisModel
    }

    readonly property var player: mprisModel.currentPlayer
    readonly property string trackTitle: (player && player.track) ? String(player.track) : ""
    readonly property string trackArtist: (player && player.artist) ? String(player.artist) : ""
    readonly property bool isPlaying: player ? (player.playbackStatus === (Mpris.PlaybackStatus ? Mpris.PlaybackStatus.Playing : 0)) : false
    readonly property bool hasMedia: trackTitle.length > 0
    readonly property bool isEditing: Boolean(Plasmoid.containment && Plasmoid.containment.corona && Plasmoid.containment.corona.editMode)

    fullRepresentation: Item {
        id: container
        implicitWidth: 360
        implicitHeight: 74

        // Visible whenever media is active, while editing desktop layout, or when hideWhenStopped is false (default)
        visible: root.hasMedia || root.isEditing || !Plasmoid.configuration.hideWhenStopped

        // Sleek compact frosted glass card both when idle and when playing
        Rectangle {
            id: pillBg
            anchors.centerIn: parent
            width: Math.min(container.width, Math.max(228, contentRow.implicitWidth + 28))
            height: Math.max(54, contentRow.implicitHeight + 18)
            radius: 16
            color: hoverHandler.hovered ? Qt.rgba(0.07, 0.11, 0.20, 0.84) : Qt.rgba(0.05, 0.08, 0.15, 0.64)
            border.color: hoverHandler.hovered ? Qt.rgba(1, 1, 1, 0.22) : Qt.rgba(1, 1, 1, 0.12)
            border.width: 1

            Behavior on color { ColorAnimation { duration: 180 } }
            Behavior on border.color { ColorAnimation { duration: 180 } }
            Behavior on width { NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }

            HoverHandler {
                id: hoverHandler
            }

            RowLayout {
                id: contentRow
                anchors.centerIn: parent
                spacing: 12

                // Compact media badge
                Rectangle {
                    Layout.preferredWidth: 34
                    Layout.preferredHeight: 34
                    radius: 10
                    color: root.isPlaying ? Qt.rgba(0.14, 0.56, 0.92, 0.34) : Qt.rgba(1, 1, 1, 0.08)
                    border.color: root.isPlaying ? Qt.rgba(0.38, 0.78, 1, 0.45) : Qt.rgba(1, 1, 1, 0.10)
                    border.width: 1

                    Text {
                        anchors.centerIn: parent
                        text: "♪"
                        font.family: "Inter"
                        font.pixelSize: 16
                        font.weight: Font.Medium
                        color: root.isPlaying ? "#7dd3fc" : "#e2e8f0"
                    }
                }

                ColumnLayout {
                    spacing: 2
                    Layout.maximumWidth: root.player !== null ? 196 : 268

                    Text {
                        Layout.fillWidth: true
                        text: root.hasMedia ? root.trackTitle : "Ankora Medya · Hazır"
                        elide: Text.ElideRight
                        font.family: "Inter"
                        font.pixelSize: 13
                        font.weight: Font.DemiBold
                        color: "#f8fafc"
                        style: Text.Raised
                        styleColor: "#70000000"
                    }

                    Text {
                        Layout.fillWidth: true
                        text: root.hasMedia
                              ? (root.trackArtist.length > 0 ? root.trackArtist : (root.isPlaying ? "Oynatılıyor" : "Duraklatıldı"))
                              : "Medya oynatıcı bekleniyor"
                        elide: Text.ElideRight
                        font.family: "Inter"
                        font.pixelSize: 11
                        font.weight: Font.Normal
                        color: "#cbd5e1"
                        opacity: 0.84
                        style: Text.Raised
                        styleColor: "#70000000"
                    }
                }

                // Playback controls whenever a media player is active
                RowLayout {
                    visible: root.player !== null
                    opacity: hoverHandler.hovered ? 1.0 : 0.86
                    spacing: 6

                    Behavior on opacity { NumberAnimation { duration: 150 } }

                    Kirigami.Icon {
                        source: "media-skip-backward"
                        Layout.preferredWidth: 18
                        Layout.preferredHeight: 18
                        opacity: prevMouse.containsMouse ? 1.0 : 0.82
                        MouseArea {
                            id: prevMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: if (root.player && typeof root.player.Previous === "function") root.player.Previous()
                        }
                    }

                    Kirigami.Icon {
                        source: root.isPlaying ? "media-playback-pause" : "media-playback-start"
                        Layout.preferredWidth: 22
                        Layout.preferredHeight: 22
                        opacity: playMouse.containsMouse ? 1.0 : 0.94
                        MouseArea {
                            id: playMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: if (root.player && typeof root.player.PlayPause === "function") root.player.PlayPause()
                        }
                    }

                    Kirigami.Icon {
                        source: "media-skip-forward"
                        Layout.preferredWidth: 18
                        Layout.preferredHeight: 18
                        opacity: nextMouse.containsMouse ? 1.0 : 0.82
                        MouseArea {
                            id: nextMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: if (root.player && typeof root.player.Next === "function") root.player.Next()
                        }
                    }
                }
            }
        }
    }
}
