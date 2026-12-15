import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ScrollView {
    id: box
    required property var lines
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
        text: (box.lines || []).join("\n")
        property bool dirty: false
        onTextChanged: if (activeFocus)
            dirty = true
        function save() {
            if (!dirty)
                return;
            dirty = false;
            win.set(box.command, text.split("\n").map(s => s.trim()).filter(Boolean));
        }
        onActiveFocusChanged: if (!activeFocus)
            save()
        Component.onDestruction: save()
    }
}
