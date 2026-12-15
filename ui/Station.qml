import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

RowLayout {
    id: station
    required property int number
    visible: number > 0
    spacing: 13
    Label {
        text: win.names[station.number] || ""
        color: win.ink
        font.pixelSize: 25
        font.weight: Font.Normal
    }
    Item {
        id: track
        Layout.leftMargin: 6
        Layout.fillWidth: true
        implicitHeight: 36
        clip: true
        Dashes {
            width: parent.width
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 2
        }
        Image {
            visible: track.width >= 158
            width: 252
            height: 36
            anchors.right: parent.right
            smooth: false
            source: station.visible ? "image://skyline/station/" + station.number : ""
        }
        HoverHandler {
            id: pointer
        }
        HoverMotion {
            id: depart
            active: pointer.hovered
        }
        Image {
            id: express
            objectName: "express"
            visible: track.width >= 158
            width: 100
            height: 6
            y: 27
            smooth: false
            source: station.visible ? "image://skyline/night/train" : ""
            property real position: 1
            x: Math.round((track.width - 42) * position - width + 34 * depart.travel)
            NumberAnimation on position {
                id: arrival
                running: false
                from: 0
                to: 1
                duration: 1020
                easing.type: Easing.OutCubic
            }
            Component.onCompleted: if (station.visible && win.motion)
                arrival.start()
            Connections {
                target: win
                function onMotionChanged() {
                    if (!win.motion && arrival.running)
                        arrival.complete();
                }
            }
        }
    }
}
