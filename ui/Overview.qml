import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: overview
    objectName: "overview"
    spacing: 0
    readonly property bool small: width < 720
    Panorama {
        Layout.fillWidth: true
        Layout.preferredHeight: Math.max(172, Math.min(overview.height * 0.385, overview.width * 0.26, 298))
        Layout.minimumHeight: 147
        Lever {
            id: lever
            x: win.margin
            anchors.verticalCenter: parent.verticalCenter
            width: overview.small ? 70 : 86
            height: width * 1.8
            captionActive: action.hovered || action.down
        }
        Column {
            x: lever.x + lever.width + (overview.small ? 16 : 24)
            anchors.verticalCenter: parent.verticalCenter
            spacing: overview.small ? 7 : 10
            Row {
                opacity: win.running ? 1 : 0
                Behavior on opacity {
                    NumberAnimation {
                        duration: win.motion ? 165 : 0
                    }
                }
                height: overview.small ? 14 : 16
                spacing: 9
                Rectangle {
                    width: 8
                    height: 8
                    radius: 4
                    anchors.verticalCenter: parent.verticalCenter
                    color: win.good
                    Rectangle {
                        anchors.centerIn: parent
                        width: 16
                        height: 16
                        radius: 8
                        color: parent.color
                        opacity: 0.17
                    }
                }
                Label {
                    font.family: win.pixel
                    font.pixelSize: overview.small ? 11 : 13
                    color: win.dark ? "#e8dacd" : "#473245"
                    text: win.running ? "127.0.0.1:" + win.stateInfo.activePort : ""
                }
            }
            Label {
                width: Math.max(247, overview.width * (overview.small ? 0.52 : 0.435))
                font.family: win.pixel
                font.pixelSize: overview.small ? 27 : 44
                minimumPixelSize: 15
                fontSizeMode: Text.Fit
                font.letterSpacing: overview.small ? -1 : -1.5
                text: win.t("qt." + win.stateInfo.state)
                onTextChanged: if (win.motion)
                    rise.restart()
                transform: Translate {
                    id: shift
                }
                NumberAnimation {
                    id: rise
                    target: shift
                    property: "y"
                    from: 7
                    to: 0
                    duration: 340
                    easing.type: Easing.OutQuint
                }
                color: win.ink
            }
            AbstractButton {
                id: action
                objectName: "protectionAction"
                text: lever.text
                enabled: lever.enabled
                hoverEnabled: true
                focusPolicy: Qt.NoFocus
                implicitWidth: caption.implicitWidth + 16
                implicitHeight: overview.small ? 36 : 40
                onClicked: lever.clicked()
                HoverHandler {
                    cursorShape: Qt.PointingHandCursor
                }
                HoverMotion {
                    id: cue
                    active: lever.highlighted
                }
                readonly property Translate lift: Translate {
                    x: -4 * cue.travel
                    y: action.down && win.motion ? 2 : 0
                }
                background: Rectangle {
                    id: tag
                    transform: action.lift
                    radius: 4
                    color: win.dark ? (lever.highlighted ? "#ffdc97" : "#ffa96f") : (lever.highlighted ? "#802638" : "#a93c1c")
                    Behavior on color {
                        ColorAnimation {
                            duration: win.motion ? 150 : 0
                        }
                    }
                    Rectangle {
                        width: 14
                        height: 14
                        x: -6
                        anchors.verticalCenter: parent.verticalCenter
                        rotation: 45
                        color: tag.color
                    }
                }
                contentItem: Row {
                    id: caption
                    transform: action.lift
                    leftPadding: 16
                    spacing: 12
                    Label {
                        anchors.verticalCenter: parent.verticalCenter
                        text: action.text
                        color: win.bg
                        font.pixelSize: overview.small ? 14 : 16
                        font.weight: Font.DemiBold
                    }
                    Dashes {
                        visible: !overview.small
                        height: 20
                        anchors.verticalCenter: parent.verticalCenter
                        vertical: true
                        ink: win.bg
                        opacity: .48
                    }
                    Label {
                        visible: !overview.small
                        anchors.verticalCenter: parent.verticalCenter
                        text: "Ctrl+Space"
                        color: win.bg
                        font.pixelSize: 11
                    }
                }
            }
        }
        PictureFrame {
            anchors.right: parent.right
            anchors.rightMargin: win.margin + 4
            anchors.verticalCenter: parent.verticalCenter
            anchors.verticalCenterOffset: -parent.height * 0.09
            extent: Math.min(parent.height * 0.52, parent.width * 0.145, 158)
        }
    }

    Notice {
        visible: !!win.stateInfo.warning
        tone: "warn"
        text: {
            const message = win.stateInfo.warning || "";
            if (win.stateInfo.unknownWarning)
                return message.replace(win.stateInfo.unknownWarning, win.t("qt.unknownTrust").arg(win.stateInfo.unknownBrowsers));
            if (win.stateInfo.systemTrustWarning)
                return message.replace(win.stateInfo.httpsWarning, win.t("qt.systemTrust"));
            return message;
        }
        actions: [
            {
                text: win.t("qt.guide"),
                run: () => win.guide()
            }
        ]
    }
    Metrics {
        Layout.fillWidth: true
        Layout.preferredHeight: overview.small ? 87 : 108
    }
    Terminal {
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.minimumHeight: 0
        Layout.leftMargin: win.margin
        Layout.rightMargin: win.margin
        Layout.bottomMargin: 8
    }
}
