import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    objectName: "rules"
    spacing: 12
    RowLayout {
        Note {
            text: win.t("qt.saved")
        }
        Button {
            icon.name: "help-contents"
            text: win.t("rules.help")
            flat: true
            onClicked: Qt.openUrlExternally("https://docs.irbis.sh/docs/zen/reference/filter-list-synax/")
        }
    }
    ScrollView {
        Layout.fillWidth: true
        Layout.fillHeight: true
        TextArea {
            id: editor
            objectName: "editor"
            font.family: "monospace"
            font.pixelSize: 15
            wrapMode: TextEdit.Wrap
            textFormat: TextEdit.PlainText
            padding: 16
            selectByMouse: true
            placeholderText: win.t("rules.placeholder")
            property bool loading: true
            Component.onCompleted: {
                text = (win.cfg.rules || []).join("\n");
                loading = false;
            }
            onTextChanged: if (!loading)
                zen.editRules(text)
            Component.onDestruction: zen.flushRules()
            background: Rectangle {
                color: win.surface
                radius: 10
                border.color: editor.activeFocus ? win.accent : win.borderColor
            }
        }
    }
}
