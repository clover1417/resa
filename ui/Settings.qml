import QtQuick
import QtQuick.Layouts
import QtQuick.Controls
import QtQuick.Dialogs as Dialogs
import org.kde.kirigami as K

ScrollColumn {
    id: settings
    objectName: "settings"
    property var routing: win.cfg.routing || ({})
    property var paths: routing.appPaths || []
    property var dnsConfig: win.cfg.dns || ({})
    property bool regenerate
    function openDNS() {
        win.goDNS = false;
        Qt.callLater(function () {
            settings.contentItem.contentY = dnsPanel.y;
            servers.forceActiveFocus();
        });
    }
    function setRouting(list) {
        win.set("SetRouting", {
            mode: routing.mode || "blocklist",
            appPaths: list
        });
    }
    Preferences {}
    Note {
        visible: !win.stopped
        text: win.t("common.stopProxyToModify")
    }
    Panel {
        id: dnsPanel
        gap: win.wide ? 16 : 10
        Section {
            text: win.t("dnsSettings.label")
        }
        Note {
            text: win.t("dnsSettings.description")
        }
        Note {
            visible: win.running
            color: win.dns === "active" ? win.good : win.muted
            text: win.dnsText()
        }
        Note {
            visible: text !== ""
            text: win.stateInfo.dnsStatus?.error || ""
            color: win.bad
        }
        ComboBox {
            id: servers
            objectName: "server"
            Layout.fillWidth: true
            Layout.maximumWidth: 400
            enabled: win.stopped
            property var values: ["system", "quad9", "quad9ecs", "cloudflare", "google", "opendns", "custom"]
            model: [win.t("qt.system"), "Quad9", "Quad9 ECS", "Cloudflare", "Google", "OpenDNS", win.t("dnsSettings.custom")]
            currentIndex: Math.max(0, values.indexOf(settings.dnsConfig.server))
            onActivated: index => win.set("SetDNSServer", values[index])
        }
        TextField {
            id: custom
            Layout.fillWidth: true
            visible: servers.currentIndex === 6
            enabled: win.stopped
            Accessible.name: win.t("dnsSettings.customURLLabel")
            placeholderText: "https://dns.example.org/dns-query"
            text: settings.dnsConfig.customURL || ""
            onEditingFinished: win.set("SetDNSCustomURL", text)
        }
        Note {
            visible: custom.visible && !/^https:\/\/[^\s/]+/.test(custom.text)
            color: win.bad
            text: win.t("dnsSettings.customURLInvalid")
        }
        Note {
            text: win.t("dnsSettings.systemDomainsLabel")
            color: win.ink
            font.weight: Font.DemiBold
        }
        Note {
            Layout.maximumWidth: 640
            text: win.t("dnsSettings.systemDomainsDescription")
        }
        Lines {
            enabled: win.stopped
            Layout.topMargin: win.wide ? 0 : 14
            lines: settings.dnsConfig.systemDomains
            command: "SetDNSSystemDomains"
            label: win.t("dnsSettings.systemDomainsHelper")
        }
    }
    Panel {
        Section {
            text: win.t("qt.network")
        }
        Repeater {
            model: ["port", "pacPort"]
            RowLayout {
                required property string modelData
                ColumnLayout {
                    Note {
                        text: win.t(modelData + "Input.label")
                        color: win.ink
                        font.weight: Font.DemiBold
                    }
                    Note {
                        text: win.t(modelData + "Input.description")
                    }
                }
                SpinBox {
                    objectName: modelData
                    Accessible.name: win.t(modelData + "Input.label")
                    enabled: win.stopped
                    from: 0
                    to: 65535
                    editable: true
                    value: win.cfg[modelData] || 0
                    textFromValue: n => String(n)
                    onValueModified: win.set(modelData === "port" ? "SetPort" : "SetPACPort", value)
                }
            }
        }
        Note {
            text: win.t("portInput.helper")
        }
        K.Separator {
            Layout.fillWidth: true
        }
        Note {
            text: win.t("ignoredHostsInput.label")
            color: win.ink
            font.weight: Font.DemiBold
        }
        Note {
            text: win.t("ignoredHostsInput.description")
        }
        Lines {
            enabled: win.stopped
            lines: win.cfg.ignoredHosts
            command: "SetIgnoredHosts"
            label: win.t("ignoredHostsInput.helper")
        }
    }
    Panel {
        Section {
            text: win.t("appRoutingSettings.label")
        }
        Note {
            text: win.t("appRoutingSettings.description")
        }
        ComboBox {
            objectName: "routing"
            enabled: win.stopped
            Layout.fillWidth: true
            Layout.maximumWidth: 480
            model: [win.t("appRoutingSettings.blocklistMode"), win.t("appRoutingSettings.allowlistMode")]
            currentIndex: settings.routing.mode === "allowlist" ? 1 : 0
            onActivated: index => win.set("SetRouting", {
                    mode: index ? "allowlist" : "blocklist",
                    appPaths: settings.paths
                })
        }
        Note {
            visible: settings.routing.mode === "allowlist" && !settings.paths.length
            text: win.t("appRoutingSettings.emptyAllowlistWarning")
            color: win.bad
        }
        Repeater {
            model: settings.paths
            RowLayout {
                required property string modelData
                Note {
                    text: modelData
                }
                ToolButton {
                    enabled: win.stopped
                    icon.name: "edit-delete"
                    Accessible.name: win.t("appRoutingSettings.removeApp")
                    onClicked: settings.setRouting(settings.paths.filter(s => s !== modelData))
                }
            }
        }
        Button {
            enabled: win.stopped
            text: win.t("appRoutingSettings.addApp")
            icon.name: "list-add"
            onClicked: browse.open()
        }
    }
    Panel {
        Section {
            text: win.t("qt.certificate")
        }
        Note {
            text: win.t("qt.ca")
        }
        RowLayout {
            Note {
                text: win.t("settings.caKeyStorage.label")
                color: win.ink
            }
            CheckBox {
                enabled: win.stopped && (!win.cfg.hardwareUnavailable || checked)
                checked: win.cfg.keyStorage === "hardware"
                nextCheckState: () => checkState
                Accessible.name: win.t("settings.caKeyStorage.label")
                onClicked: {
                    settings.regenerate = true;
                    confirm.open();
                }
            }
        }
        Note {
            visible: !!win.cfg.hardwareUnavailable
            text: win.t("qt.disk")
        }
        Flow {
            Layout.fillWidth: true
            spacing: 8
            Button {
                text: win.t("settings.ca.uninstallButton")
                enabled: win.stopped && !!win.cfg.caInstalled
                onClicked: {
                    settings.regenerate = false;
                    confirm.open();
                }
            }
            Button {
                flat: true
                text: win.t("settings.caKeyStorage.learnMore")
                onClicked: Qt.openUrlExternally("https://docs.irbis.sh/docs/zen/explanation/hardware-ca-key/")
            }
        }
    }
    Panel {
        Section {
            text: win.t("qt.about") + "   ·   " + win.cfg.version
        }
        Flow {
            Layout.fillWidth: true
            spacing: 8
            Button {
                text: win.t("exportLogsButton.label")
                onClicked: zen.call("OpenLogsDirectory")
            }
            Button {
                text: win.t("exportDebugDataButton.label")
                onClicked: zen.call("ExportDebugData")
            }
        }
        Links {}
    }
    Dialogs.FileDialog {
        id: browse
        title: win.t("appRoutingSettings.addApp")
        onAccepted: settings.setRouting(settings.paths.concat([zen.filePath(selectedFile)]))
    }
    Dialog {
        id: confirm
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(500, win.width - 40)
        modal: true
        contentItem: ColumnLayout {
            Section {
                text: win.t(settings.regenerate ? "settings.caKeyStorage.confirmTitle" : "settings.ca.confirmTitle")
            }
            Note {
                text: win.t(settings.regenerate ? "settings.caKeyStorage.confirmBody" : "settings.ca.reinstallInfo")
            }
        }
        standardButtons: Dialog.Yes | Dialog.No
        onAccepted: {
            if (settings.regenerate)
                win.set("SetCAKeyStorage", win.cfg.keyStorage === "hardware" ? "disk" : "hardware");
            else
                zen.call("UninstallCA");
        }
    }
}
