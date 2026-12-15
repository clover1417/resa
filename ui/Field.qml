import QtQuick
import QtQuick.Controls

TextField {
    id: field
    implicitHeight: 36
    leftPadding: 30
    font.pixelSize: 13
    color: win.ink
    placeholderTextColor: win.faint
    hoverEnabled: true
    HoverMotion {
        id: reveal
        active: field.activeFocus || field.hovered
    }
    selectByMouse: true
    Accessible.name: placeholderText
    background: Rectangle {
        radius: 5
        color: win.surface
        border.color: field.activeFocus ? win.accent : win.borderColor
        Rectangle {
            anchors.bottom: parent.bottom
            anchors.horizontalCenter: parent.horizontalCenter
            height: 2
            radius: 1
            width: (parent.width - 8) * reveal.amount
            opacity: field.activeFocus ? 1 : 0.54
            color: win.accent
        }
        Icon {
            x: 9
            anchors.verticalCenter: parent.verticalCenter
            name: "search"
            size: 13
            rotation: -16 * reveal.travel
            color: reveal.active ? win.accent : win.faint
        }
    }
}
