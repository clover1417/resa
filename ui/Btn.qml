import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

AbstractButton {
    id: btn
    property string symbol
    property string keys
    property bool primary
    property bool ghost
    property bool danger
    readonly property color fg: primary ? win.bg : danger ? win.bad : ghost && !hovered ? win.muted : win.ink
    implicitHeight: 34
    implicitWidth: row.implicitWidth + (ghost ? 16 : 24)
    hoverEnabled: true
    opacity: enabled ? 1 : 0.45
    HoverMotion {
        id: hover
        active: btn.hovered || btn.visualFocus
    }
    HoverHandler {
        cursorShape: Qt.PointingHandCursor
    }
    property real pressure: down && win.motion ? 1 : 0
    readonly property real lift: -hover.travel + pressure * 2
    Behavior on pressure {
        NumberAnimation {
            duration: btn.down ? 65 : 160
            easing.type: Easing.OutCubic
        }
    }
    background: Item {
        transform: Translate {
            y: btn.lift
        }
        Rectangle {
            anchors.fill: parent
            radius: 5
            color: btn.primary ? win.accent : btn.ghost ? "transparent" : win.surface
            border.color: btn.visualFocus ? win.ink : btn.primary || btn.ghost ? "transparent" : win.borderColor
            Rectangle {
                anchors.fill: parent
                radius: parent.radius
                color: btn.primary ? (win.dark ? "#ffda98" : "#772534") : win.hover
                opacity: hover.amount
            }
            Item {
                anchors.fill: parent
                anchors.margins: 1
                visible: hover.travel > 0 && hover.travel < 1
                clip: true
                Row {
                    rotation: 22
                    x: -36 + (parent.width + 72) * hover.travel
                    y: -15
                    spacing: 4
                    Repeater {
                        model: 2
                        Rectangle {
                            required property int index
                            width: index ? 3 : 13
                            height: btn.height + 32
                            color: btn.primary ? "#65fffbdf" : Qt.alpha(win.accent, 0.19)
                        }
                    }
                }
            }
        }
    }
    contentItem: Item {
        transform: Translate {
            y: btn.lift
        }
        RowLayout {
            id: row
            anchors.centerIn: parent
            spacing: 8
            Icon {
                visible: btn.symbol !== ""
                name: btn.symbol
                size: 16
                color: btn.fg
                rotation: btn.symbol === "command" ? hover.travel * 90 : btn.symbol === "plus" ? hover.travel * 180 : 0
                transform: Translate {
                    x: btn.symbol === "arrow" || btn.symbol === "quit" ? 4 * hover.travel : 0
                }
            }
            Label {
                visible: btn.text !== ""
                text: btn.text
                color: btn.fg
                font.pixelSize: 13
                font.weight: Font.DemiBold
            }
            Label {
                id: shortcut
                visible: btn.keys !== ""
                text: btn.keys
                color: btn.fg
                font.family: win.mono
                font.pixelSize: 11
                opacity: 0.8
            }
        }
    }
}
