import QtQuick
import QtQuick.Layouts

Rectangle {
    id: panel
    default property alias contents: column.data
    property int inset: win.wide ? 16 : 13
    property int gap: 10
    Layout.fillWidth: true
    implicitHeight: column.implicitHeight + 2 * inset
    color: win.surface
    Grain {}
    property bool highlightOnHover: false
    HoverHandler {
        id: hover
        enabled: panel.highlightOnHover
    }
    border.color: hover.hovered ? win.accent : win.borderColor
    Behavior on border.color {
        ColorAnimation {
            duration: win.motion ? 185 : 0
        }
    }
    radius: 6
    ColumnLayout {
        id: column
        width: parent.width - 2 * panel.inset
        x: panel.inset
        y: panel.inset
        spacing: panel.gap
    }
}
