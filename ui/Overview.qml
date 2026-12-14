import QtQuick
import QtQuick.Layouts
import QtQuick.Controls
import org.kde.kirigami as K

ScrollColumn {
    objectName: "overview"
    Panel {
        inset: win.wide ? 32 : 20
        gap: win.wide ? 20 : 12
        color: Qt.tint(win.surface, Qt.alpha(win.running ? win.good : win.accent, 0.065))
        RowLayout {
            Layout.fillWidth: true
            spacing: win.wide ? 22 : 14
            Rectangle {
                implicitWidth: win.wide ? 88 : 60
                implicitHeight: implicitWidth
                radius: width / 2
                color: Qt.alpha(win.running ? win.good : win.accent, 0.12)
                K.Icon {
                    anchors.centerIn: parent
                    width: parent.width * 0.58
                    height: width
                    isMask: true
                    source: "qrc:/logo.svg"
                    color: win.running ? win.good : win.accent
                }
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 5
                Note {
                    color: win.running ? win.good : win.ink
                    text: win.t("qt." + win.stateInfo.state)
                    font.pixelSize: win.wide ? 26 : 20
                    font.weight: Font.DemiBold
                }
                Note {
                    text: win.running ? "127.0.0.1:" + win.stateInfo.activePort : win.t("qt.toggle") + "  ·  Ctrl+Space"
                }
            }
            Switch {
                id: power
                objectName: "protection"
                Accessible.name: win.t("qt.toggle")
                checked: win.running || win.stateInfo.state === "starting"
                enabled: win.stateInfo.state !== "stopping"
                onClicked: zen.toggle()
                implicitWidth: indicator.implicitWidth + 8
                implicitHeight: indicator.implicitHeight + 8
                padding: 4
                indicator: Rectangle {
                    x: 4
                    y: 4
                    implicitWidth: win.wide ? 90 : 70
                    implicitHeight: win.wide ? 46 : 38
                    radius: height / 2
                    color: power.checked ? win.good : win.muted
                    border.width: power.visualFocus ? 3 : 0
                    border.color: win.accent
                    Rectangle {
                        height: parent.height - 10
                        width: height
                        radius: width / 2
                        y: 5
                        x: power.checked ? parent.width - width - 5 : 5
                        color: win.surface
                        Behavior on x {
                            NumberAnimation {
                                duration: 125
                            }
                        }
                    }
                }
                contentItem: Item {}
            }
        }
        Note {
            visible: !!win.stateInfo.warning
            text: win.stateInfo.warning || ""
        }
        Button {
            visible: !!win.stateInfo.warning
            text: win.t("qt.guide")
            onClicked: Qt.openUrlExternally("https://docs.irbis.sh/docs/zen/how-to/" + (win.stateInfo.warning.includes("NSS") ? "ca-trust-linux/" : "proxy-linux/"))
        }
    }
    RowLayout {
        Section {
            text: win.t("qt.session")
        }
        Button {
            text: win.t("qt.open")
            flat: true
            icon.name: "go-next"
            onClicked: win.navigate(1)
        }
    }
    RowLayout {
        Layout.fillWidth: true
        spacing: win.wide ? 18 : 12
        Repeater {
            model: 2
            Panel {
                required property int index
                Layout.preferredWidth: 1
                gap: 5
                Note {
                    text: win.t(index === 0 ? "qt.requests" : "qt.blocked")
                }
                Note {
                    text: Number((index === 0 ? win.stateInfo.seen : win.stateInfo.blocked) || 0).toLocaleString(Qt.locale(zen.locale), "f", 0)
                    color: index === 0 ? win.ink : win.accent
                    font.pixelSize: win.wide ? 39 : 30
                    font.weight: Font.DemiBold
                }
            }
        }
    }
    Panel {
        gap: 9
        RowLayout {
            K.Icon {
                source: "network-wired"
                implicitWidth: 22
                implicitHeight: 22
            }
            Note {
                text: win.dnsText()
                color: win.ink
            }
            ToolButton {
                icon.name: "configure"
                Accessible.name: win.t("dnsStatusBar.open")
                onClicked: win.dnsSettings()
            }
        }
        K.Separator {
            Layout.fillWidth: true
        }
        RowLayout {
            K.Icon {
                source: "view-filter"
                implicitWidth: 22
                implicitHeight: 22
            }
            Note {
                text: win.t("qt.lists") + ":  " + (win.cfg.lists || []).filter(l => l.enabled).length
                color: win.ink
            }
            ToolButton {
                icon.name: "go-next"
                Accessible.name: win.t("qt.review")
                onClicked: win.navigate(2)
            }
        }
    }
}
