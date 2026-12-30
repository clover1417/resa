import Resa 1.0
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    objectName: "rules"
    spacing: 10
    RowLayout {
        Layout.fillWidth: true
        Note {
            objectName: "ruleHint"
            text: win.managedHint(["rules"]) || win.t("qt.saved")
            font.pixelSize: 12
        }
        Btn {
            symbol: "logs"
            ghost: true
            text: win.t("rules.help")
            onClicked: win.guide(true)
        }
    }
    Rectangle {
        Layout.fillWidth: true
        Layout.fillHeight: true
        color: win.surface
        radius: 6
        Grain {}
        Rectangle {
            x: 44
            width: 1
            height: parent.height
            color: win.borderColor
        }
        border.color: rulesInput.activeFocus ? win.accent : win.borderColor
        Behavior on border.color {
            ColorAnimation {
                duration: win.motion ? 170 : 0
            }
        }
        Item {
            id: gutter
            x: 1
            y: 1
            width: 40
            height: parent.height - 2
            clip: true
            Repeater {
                model: rulesInput.starts
                Label {
                    required property int modelData
                    required property int index
                    width: 32
                    horizontalAlignment: Text.AlignRight
                    // an older line start can outlive the text for one update
                    y: (rulesInput.width, rulesInput.contentHeight, modelData <= rulesInput.length ? rulesInput.positionToRectangle(modelData).y : -100) - scroller.contentItem.contentY
                    visible: y >= 0 && y + height <= gutter.height
                    text: index + 1
                    font.family: win.codeFont
                    font.pixelSize: 11
                    color: (modelData <= rulesInput.cursorPosition && (rulesInput.starts[index + 1] ?? Infinity) > rulesInput.cursorPosition) ? win.accent : win.faint
                }
            }
        }
        ScrollView {
            id: scroller
            anchors.fill: parent
            anchors.margins: 1
            anchors.leftMargin: 44
            clip: true
            TextArea {
                id: rulesInput
                objectName: "editor"
                Accessible.name: win.t("qt.newRule")
                readOnly: win.managed("rules")
                RuleColors {
                    editor: rulesInput.textDocument
                    dark: win.dark
                }
                font.family: win.codeFont
                font.pixelSize: 13
                color: win.ink
                wrapMode: TextEdit.Wrap
                textFormat: TextEdit.PlainText
                leftPadding: 8
                topPadding: 12
                selectByMouse: true
                placeholderText: win.t("rules.placeholder")
                placeholderTextColor: win.faint
                readonly property var starts: {
                    const out = [0];
                    for (let i = text.indexOf("\n"); i >= 0; i = text.indexOf("\n", i + 1))
                        out.push(i + 1);
                    return out;
                }
                property bool loading: true
                function refresh() {
                    const next = core.ruleText();
                    loading = true;
                    if (text !== next)
                        text = next;
                    loading = false;
                }
                Component.onCompleted: refresh()
                Connections {
                    target: core
                    function onConfigChanged() {
                        rulesInput.refresh();
                    }
                }
                onTextChanged: if (!loading)
                    core.editRules(text)
                Component.onDestruction: core.flushRules()
                background: null
            }
        }
    }
}
