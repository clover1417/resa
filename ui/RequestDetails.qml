import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Popup {
    id: details
    property var entry: ({})
    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(596, win.width - 36)
    height: Math.min(win.height - 50, column.implicitHeight + topPadding + bottomPadding)
    modal: true
    focus: true
    padding: 22
    onAboutToShow: info.contentItem.contentY = 0
    enter: Transition {
        NumberAnimation {
            property: "opacity"
            from: 0.82
            to: 1
            duration: win.motion ? 110 : 0
        }
        NumberAnimation {
            property: "scale"
            from: 0.957
            to: 1
            duration: win.motion ? 250 : 0
            easing.type: Easing.OutCubic
        }
    }
    exit: Transition {
        NumberAnimation {
            property: "opacity"
            to: 0
            duration: win.motion ? 90 : 0
        }
    }
    Overlay.modal: Rectangle {
        color: "#ab060a15"
    }
    background: Rectangle {
        radius: 10
        Grain {}
        color: win.surface
        border.color: win.borderColor
    }
    contentItem: ColumnLayout {
        id: column
        spacing: 15
        RowLayout {
            RequestStatus {
                id: result
                kind: details.entry.kind || "allow"
            }
            Item {
                Layout.fillWidth: true
            }
            Label {
                text: details.entry.time ? Qt.formatTime(new Date(details.entry.time), "HH:mm:ss") : ""
                font.family: win.mono
                font.pixelSize: 12
                color: win.muted
            }
        }
        Note {
            text: core.host(details.entry.url || "")
            font.pixelSize: 21
            font.weight: Font.DemiBold
            color: win.ink
        }
        ScrollColumn {
            id: info
            implicitHeight: Math.min(contentHeight, win.height * 0.5)
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: 60
            columnItem.spacing: 10
            RowLayout {
                spacing: 10
                Label {
                    font.family: win.mono
                    font.pixelSize: 12
                    text: details.entry.method || ""
                    color: win.accent
                }
                Note {
                    font.family: win.mono
                    font.pixelSize: 12
                    text: details.entry.url || ""
                }
                Btn {
                    Layout.alignment: Qt.AlignTop
                    symbol: "copy"
                    ghost: true
                    Accessible.name: win.t("filterLists.copy")
                    onClicked: {
                        core.copy(details.entry.url);
                        win.showMessage(win.t("filterLists.copied"), false);
                    }
                }
            }
            Rectangle {
                Layout.fillWidth: true
                height: 1
                color: win.borderColor
            }
            Repeater {
                model: [[win.t("requestLog.referer"), details.entry.referer], ["CNAME", details.entry.cname], [win.t("requestLog.redirectedTo"), details.entry.to], [win.t("requestLog.process"), details.entry.process?.name], ["PID", details.entry.process?.id], [win.t("requestLog.processPath"), details.entry.process?.diskPath], [win.t("requestLog.via"), details.entry.process?.via?.name]].filter(pair => !!pair[1])
                RowLayout {
                    id: field
                    required property var modelData
                    spacing: 12
                    Note {
                        Layout.alignment: Qt.AlignTop
                        Layout.fillWidth: false
                        Layout.preferredWidth: 116
                        font.pixelSize: 13
                        text: field.modelData[0]
                    }
                    Note {
                        font.family: win.mono
                        font.pixelSize: 12
                        text: field.modelData[1]
                        color: win.ink
                    }
                }
            }
            Repeater {
                model: details.entry.rules || []
                Rectangle {
                    id: rule
                    required property var modelData
                    Layout.fillWidth: true
                    Layout.topMargin: 6
                    color: win.bg
                    radius: 5
                    implicitHeight: ruleText.implicitHeight + 24
                    ColumnLayout {
                        id: ruleText
                        x: 14
                        y: 12
                        width: parent.width - 28
                        spacing: 6
                        Note {
                            font.pixelSize: 12
                            text: win.t("requestLog.rule") + "   /   " + rule.modelData.filterName
                        }
                        Note {
                            text: rule.modelData.rawRule
                            font.family: win.mono
                            font.pixelSize: 13
                            color: result.mark
                        }
                    }
                }
            }
        }
        Note {
            visible: text !== ""
            text: win.managedHint(["rules"])
        }
        RowLayout {
            spacing: 10
            Item {
                Layout.fillWidth: true
            }
            Btn {
                text: win.t("qt.close")
                onClicked: details.close()
            }
            Btn {
                primary: true
                text: win.t("qt.allowDomain")
                objectName: "allowDomain"
                enabled: !win.managed("rules")
                onClicked: {
                    core.call("AllowDomain", {
                        url: details.entry.url
                    });
                    details.close();
                }
            }
        }
    }
}
