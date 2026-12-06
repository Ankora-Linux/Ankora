import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.private.mpris as Mpris
import org.kde.kirigami as Kirigami

PlasmoidItem {
    id: root

    Plasmoid.backgroundHints: PlasmaCore.Types.NoBackground
    Plasmoid.configurableBackgroundHints: PlasmaCore.Types.NoBackground
    preferredRepresentation: fullRepresentation

    Mpris.Mpris2Model {
        id: mprisModel
    }

    readonly property var player: mprisModel.currentPlayer
    readonly property string trackTitle: (player && player.track) ? String(player.track) : ""
    readonly property string trackArtist: (player && player.artist) ? String(player.artist) : ""
    readonly property bool isPlaying: player ? (player.playbackStatus === Mpris.PlaybackStatus.Playing) : false
    readonly property bool hasMedia: trackTitle.length > 0

    fullRepresentation: Item {
        id: container
        implicitWidth: 360
        implicitHeight: 82

        // Visible whenever media is active, or while editing desktop layout
        visible: root.hasMedia || Plasmoid.containment.corona.editMode || !Plasmoid.configuration.hideWhenStopped

        // Frosted Dynamic-Island pill appears smoothly on hover; frameless transparent when idle
        Rectangle {
            id: pillBg
            anchors.centerIn: parent
            width: Math.min(container.width, contentRow.implicitWidth + 32)
            height: contentRow.implicitHeight + 18
            radius: 18
            color: hoverArea.containsMouse ? Qt.rgba(0.06, 0.09, 0.16, 0.72) : "transparent"
            border.color: hoverArea.containsMouse ? Qt.rgba(1, 1, 1, 0.16) : "transparent"
            border.width: 1

            Behavior on color { ColorAnimation { duration: 180 } }
            Behavior on border.color { ColorAnimation { duration: 180 } }

            RowLayout {
                id: contentRow
                anchors.centerIn: parent
                spacing: 12

                ColumnLayout {
                    spacing: 2
                    Layout.maximumWidth: hoverArea.containsMouse ? 220 : 320

                    Text {
                        text: "♪"
                        font.family: "Inter"
                        font.pixelSize: 16
                        font.weight: Font.Medium
                        color: "#f8fafc"
                        style: Text.Raised
                        styleColor: "#80000000"
                    }

                    Text {
                        Layout.fillWidth: true
                        text: root.hasMedia ? root.trackTitle : "Ankora Medya"
                        elide: Text.ElideRight
                        font.family: "Inter"
                        font.pixelSize: 13
                        font.weight: Font.DemiBold
                        color: "#f8fafc"
                        style: Text.Raised
                        styleColor: "#88000000"
                    }

                    Text {
                        Layout.fillWidth: true
                        visible: root.trackArtist.length > 0
                        text: root.trackArtist
                        elide: Text.ElideRight
                        font.family: "Inter"
                        font.pixelSize: 12
                        font.weight: Font.Normal
                        color: "#cbd5e1"
                        opacity: 0.85
                        style: Text.Raised
                        styleColor: "#88000000"
                    }
                }

                // Hover playback controls (Dynamic-Island reveal)
                RowLayout {
                    visible: hoverArea.containsMouse && root.player !== null
                    spacing: 6

                    Kirigami.Icon {
                        source: "media-skip-backward"
                        Layout.preferredWidth: 18
                        Layout.preferredHeight: 18
                        opacity: prevMouse.containsMouse ? 1.0 : 0.8
                        MouseArea {
                            id: prevMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: if (root.player) root.player.Previous()
                        }
                    }

                    Kirigami.Icon {
                        source: root.isPlaying ? "media-playback-pause" : "media-playback-start"
                        Layout.preferredWidth: 22
                        Layout.preferredHeight: 22
                        opacity: playMouse.containsMouse ? 1.0 : 0.92
                        MouseArea {
                            id: playMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: if (root.player) root.player.PlayPause()
                        }
                    }

                    Kirigami.Icon {
                        source: "media-skip-forward"
                        Layout.preferredWidth: 18
                        Layout.preferredHeight: 18
                        opacity: nextMouse.containsMouse ? 1.0 : 0.8
                        MouseArea {
                            id: nextMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: if (root.player) root.player.Next()
                        }
                    }
                }
            }

            MouseArea {
                id: hoverArea
                anchors.fill: parent
                hoverEnabled: true
                acceptedButtons: Qt.NoButton
            }
        }
    }
}
