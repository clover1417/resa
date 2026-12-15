import QtQuick
import QtQuick.Controls

CheckBox {
    id: check
    hoverEnabled: true
    HoverMotion {
        id: hover
        active: check.hovered || check.visualFocus
    }
    HoverHandler {
        cursorShape: Qt.PointingHandCursor
    }
    spacing: 8
    padding: 4
    indicator: Rectangle {
        x: check.leftPadding
        y: (check.height - height) / 2
        implicitWidth: 16
        implicitHeight: 16
        radius: 4
        color: check.checked ? win.accent : "transparent"
        border.color: check.checked || hover.active ? win.accent : win.faint
        rotation: 8 * hover.travel
        Behavior on color {
            ColorAnimation {
                duration: win.motion ? 160 : 0
            }
        }
        opacity: check.enabled ? 1 : 0.45
        Icon {
            anchors.centerIn: parent
            name: "tick"
            size: 14
            scale: check.checked ? 1 : 0
            color: win.bg
            Behavior on scale {
                NumberAnimation {
                    duration: win.motion ? 230 : 0
                    easing.type: Easing.OutBack
                }
            }
        }
    }
    contentItem: Label {
        leftPadding: check.indicator.width + check.spacing
        text: check.text
        verticalAlignment: Text.AlignVCenter
        wrapMode: Text.Wrap
        color: win.ink
        font.pixelSize: 13
    }
}
