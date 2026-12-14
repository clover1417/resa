import QtQuick
import QtQuick.Layouts

Rectangle {
    id: panel
    default property alias contents: column.data
    property int inset: win.wide ? 22 : 15
    property int gap: 10
    Layout.fillWidth: true
    implicitHeight: column.implicitHeight + 2 * inset
    color: win.surface
    border.color: win.borderColor
    radius: 14
    ColumnLayout {
        id: column
        width: parent.width - 2 * panel.inset
        x: panel.inset
        y: panel.inset
        spacing: panel.gap
    }
}
