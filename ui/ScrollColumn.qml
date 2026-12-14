import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ScrollView {
    id: scroll
    default property alias items: column.data
    property alias columnItem: column
    implicitWidth: 340
    implicitHeight: 280
    background: null
    contentWidth: availableWidth
    contentHeight: column.implicitHeight + 8
    clip: true
    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
    ColumnLayout {
        id: column
        width: scroll.availableWidth - (scroll.contentHeight > scroll.height ? 14 : 0)
        spacing: win.wide ? 18 : 12
    }
}
