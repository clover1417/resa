import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Rectangle {
    id: notice
    property string text
    property string tone: "info"
    property var actions: []
    readonly property color mark: tone === "error" ? win.bad : tone === "warn" ? win.warn : win.accent
    Layout.fillWidth: true
    implicitHeight: box.implicitHeight + 18
    radius: 6
    color: Qt.alpha(mark, 0.09)
    border.color: Qt.alpha(mark, 0.45)
    ColumnLayout {
        id: box
        x: 12
        y: 9
        width: parent.width - 24
        spacing: 8
        Label {
            Layout.fillWidth: true
            text: notice.text
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: win.ink
        }
        Flow {
            Layout.fillWidth: true
            spacing: 8
            Repeater {
                model: notice.actions.filter(a => a.visible !== false)
                Btn {
                    required property var modelData
                    text: modelData.text
                    onClicked: modelData.run()
                }
            }
        }
    }
}
