import QtQuick
import QtQuick.Controls

SpinBox {
    id: spin
    implicitHeight: 36
    implicitWidth: 140
    leftPadding: 30
    rightPadding: 30
    background: Rectangle {
        radius: 5
        color: win.bg
        border.color: spin.activeFocus ? win.accent : win.borderColor
    }
    down.indicator: Rectangle {
        x: 2
        y: 2
        width: 26
        height: spin.height - 4
        radius: 4
        Behavior on color {
            ColorAnimation {
                duration: win.motion ? 145 : 0
            }
        }
        color: spin.down.hovered ? win.hover : "transparent"
        Label {
            anchors.centerIn: parent
            text: "−"
            color: spin.enabled ? win.ink : win.faint
        }
    }
    up.indicator: Rectangle {
        x: spin.width - width - 2
        y: 2
        width: 26
        height: spin.height - 4
        radius: 4
        Behavior on color {
            ColorAnimation {
                duration: win.motion ? 145 : 0
            }
        }
        color: spin.up.hovered ? win.hover : "transparent"
        Label {
            anchors.centerIn: parent
            text: "+"
            color: spin.enabled ? win.ink : win.faint
        }
    }
    contentItem: TextInput {
        text: spin.displayText
        font: spin.font
        color: spin.enabled ? win.ink : win.faint
        readOnly: !spin.editable
        validator: spin.validator
        inputMethodHints: Qt.ImhDigitsOnly
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        selectByMouse: true
        selectionColor: win.accent
    }
}
