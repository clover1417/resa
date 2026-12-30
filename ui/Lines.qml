import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ScrollView {
    id: box
    required property var lines
    readonly property string savedText: (lines || []).join("\n")
    required property string command
    required property string label
    Layout.fillWidth: true
    Layout.preferredHeight: 104
    TextArea {
        id: input
        objectName: box.command
        Accessible.name: box.label
        placeholderText: box.label
        textFormat: TextEdit.PlainText
        wrapMode: TextEdit.Wrap
        color: win.ink
        font.family: win.mono
        font.pixelSize: 12
        background: Rectangle {
            radius: 5
            color: win.bg
            border.color: input.activeFocus ? win.accent : win.borderColor
        }
        text: box.savedText
        property bool dirty: false
        onTextChanged: if (activeFocus)
            dirty = text !== box.savedText
        function save() {
            if (!dirty || !enabled)
                return;
            dirty = false;
            win.set(box.command, text.split("\n").map(s => s.trim()).filter(Boolean));
        }
        onActiveFocusChanged: if (!activeFocus)
            save()
        Component.onDestruction: save()
    }
}
