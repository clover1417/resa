import QtQuick
import QtQuick.Controls

Switch {
    id: toggle
    hoverEnabled: true
    HoverMotion {
        id: hover
        active: toggle.hovered || toggle.visualFocus
    }
    HoverHandler {
        cursorShape: Qt.PointingHandCursor
    }
    implicitWidth: 56
    implicitHeight: 30
    padding: 0
    indicator: Rectangle {
        id: track
        implicitWidth: 54
        implicitHeight: 25
        x: (toggle.width - width) / 2
        y: (toggle.height - height) / 2
        radius: 4
        color: "#0a0d1c"
        border.color: toggle.visualFocus ? win.accent : win.dark ? "#545570" : "#272238"
        border.width: toggle.visualFocus ? 2 : 1
        opacity: toggle.enabled ? 1 : 0.52
        Rectangle {
            x: 3
            y: 3
            width: parent.width - 6
            height: parent.height - 6
            radius: 2
            color: toggle.checked ? "#14554e" : "#303248"
            Behavior on color {
                ColorAnimation {
                    duration: win.motion ? 175 : 0
                }
            }
        }
        Rectangle {
            x: 11
            y: 7
            width: 3
            height: 11
            color: "#86ffdd"
        }
        Rectangle {
            x: 36
            y: 7
            width: 11
            height: 11
            radius: 6
            color: "transparent"
            border.width: 2
            border.color: "#bcbed5"
        }
        Rectangle {
            id: cap
            objectName: "switchCap"
            width: 28
            height: 22
            radius: 3
            property real travel: toggle.visualPosition
            x: 2 + (parent.width - width - 4) * travel
            y: 1 - hover.travel * 2 + (toggle.down ? 2 : 0)
            border.color: "#161628"
            Behavior on travel {
                enabled: win.motion && !toggle.down
                NumberAnimation {
                    duration: 300
                    easing.type: Easing.OutBack
                    easing.overshoot: 1.32
                }
            }
            gradient: Gradient {
                GradientStop {
                    position: 0
                    color: "#fff9e9"
                }
                GradientStop {
                    position: 0.16
                    color: toggle.checked ? "#ffbb73" : "#cac8d1"
                }
                GradientStop {
                    position: 0.75
                    color: toggle.checked ? "#f28743" : "#a2a5ba"
                }
                GradientStop {
                    position: 0.79
                    color: toggle.checked ? "#af4828" : "#60607e"
                }
                GradientStop {
                    position: 1
                    color: toggle.checked ? "#7c3026" : "#484959"
                }
            }
            Row {
                anchors.horizontalCenter: parent.horizontalCenter
                y: 5
                spacing: 2
                Repeater {
                    model: 3
                    Rectangle {
                        width: 3
                        height: 10
                        radius: 1
                        color: "#6525203a"
                        Rectangle {
                            width: 1
                            height: 9
                            x: 2
                            color: "#85fff4d7"
                        }
                    }
                }
            }
        }
    }
    contentItem: Item {}
}
