import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Rectangle {
    id: strip
    color: win.chrome
    Grain {}
    readonly property double requests: win.stateInfo.seen || 0
    readonly property double blocked: win.stateInfo.blocked || 0
    readonly property double ratio: requests > 0 ? 100 * blocked / requests : 0
    readonly property bool narrow: width < 720
    readonly property var metrics: ["blocked", "requests", "rate", "lists"]

    Row {
        x: win.margin
        width: parent.width - x * 2
        height: parent.height
        Repeater {
            model: strip.metrics
            delegate: AbstractButton {
                id: stat
                objectName: "metric-" + modelData
                required property int index
                required property string modelData
                readonly property double value: [strip.blocked, strip.requests, strip.ratio, win.enabledLists.length][index]
                readonly property color tint: [win.bad, win.good, win.lilac, win.warn][index]
                width: parent.width / 4
                height: parent.height
                text: win.t("qt." + modelData)
                hoverEnabled: true
                onClicked: {
                    if (index === 3) {
                        win.navigate(2);
                    } else {
                        win.openActivity(index !== 1);
                    }
                }
                readonly property bool illustrated: strip.width >= 865 && figure.text.length <= 7
                readonly property int inset: index === 0 ? 0 : strip.narrow ? 10 : 20
                HoverMotion {
                    id: highlight
                    active: stat.hovered || stat.visualFocus
                }
                HoverHandler {
                    cursorShape: Qt.PointingHandCursor
                }
                background: Item {
                    Rectangle {
                        anchors.fill: parent
                        color: stat.tint
                        opacity: highlight.amount * (win.dark ? 0.095 : 0.13)
                    }
                    Rectangle {
                        anchors.bottom: parent.bottom
                        width: parent.width * highlight.amount
                        height: 3
                        color: stat.tint
                    }
                    Dashes {
                        vertical: true
                        visible: stat.index !== 0
                        anchors.verticalCenter: parent.verticalCenter
                        height: parent.height * 0.56
                    }
                    Stamp {
                        objectName: "stamp-" + stat.modelData
                        kind: stat.index
                        amount: highlight.travel
                        visible: stat.illustrated
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.right: parent.right
                        anchors.rightMargin: 10
                    }
                }
                contentItem: Column {
                    leftPadding: stat.inset + 4 * highlight.travel
                    topPadding: (height - caption.height - figure.height - spacing) / 2 - 2 * highlight.travel
                    spacing: strip.narrow ? 5 : 6
                    Label {
                        id: caption
                        text: stat.text
                        font.pixelSize: strip.narrow ? 11 : 13
                        color: stat.hovered ? stat.tint : win.muted
                        Behavior on color {
                            ColorAnimation {
                                duration: win.motion ? 170 : 0
                            }
                        }
                    }
                    Label {
                        id: figure
                        width: stat.width - stat.inset - (stat.illustrated ? 89 : strip.narrow ? 6 : 12)
                        color: win.ink
                        font.family: win.pixel
                        font.pixelSize: strip.narrow ? 22 : 33
                        minimumPixelSize: 10
                        fontSizeMode: Text.Fit
                        property double current: stat.value
                        Behavior on current {
                            enabled: win.motion
                            NumberAnimation {
                                duration: 260
                                easing.type: Easing.OutCubic
                            }
                        }
                        text: current.toLocaleString(Qt.locale(core.locale), "f", stat.index === 2 ? 1 : 0) + (stat.index === 2 ? "%" : "")
                    }
                }
            }
        }
    }
    Dashes {
        anchors.bottom: parent.bottom
        width: parent.width
        height: 1
    }
}
