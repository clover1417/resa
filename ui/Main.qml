import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as K

ApplicationWindow {
    id: win
    title: "Zen Qt"
    width: 900
    height: 690
    minimumWidth: 480
    minimumHeight: 600
    property int page: 0
    readonly property bool wide: width >= 810
    readonly property var cfg: zen.config
    readonly property var stateInfo: zen.status
    readonly property bool ready: cfg.version !== undefined && stateInfo.state !== undefined
    readonly property bool intro: ready && !!cfg.firstLaunch
    readonly property bool running: stateInfo.state === "on"
    readonly property bool stopped: stateInfo.state === "off"
    readonly property string dns: stateInfo.dnsStatus?.mode || ""
    readonly property var names: [t("qt.overview"), t("qt.activity"), t("qt.filters"), t("app.tabs.rules"), t("app.tabs.settings")]
    readonly property var symbols: ["view-statistics", "view-list-details", "view-filter", "code-context", "configure"]
    readonly property var files: ["Overview.qml", "Activity.qml", "Filters.qml", "Rules.qml", "Settings.qml"]
    readonly property int margin: wide ? 32 : 18
    readonly property bool dark: palette.window.hslLightness < 0.5
    readonly property color accent: dark ? "#8abaff" : "#2256a0"
    readonly property color good: dark ? "#62dbb0" : "#087456"
    readonly property color bad: dark ? "#ff9b93" : "#b43437"
    readonly property color ink: palette.windowText
    readonly property color muted: Qt.alpha(ink, 0.73)
    readonly property color borderColor: Qt.alpha(ink, 0.14)
    readonly property color surface: palette.base
    property string notice
    property bool isError
    property bool dismissed: false
    property bool goDNS: false
    function t(key) {
        return zen.strings[key] || key;
    }
    function set(method, value) {
        zen.call(method, {
            value: value
        });
    }
    function navigate(index) {
        if (intro)
            return;
        win.page = index;
        body.forceActiveFocus();
    }
    function dnsSettings() {
        goDNS = true;
        navigate(4);
        if (page === 4 && body.item)
            body.item.openDNS();
    }
    function dnsText() {
        switch (dns) {
        case "active":
            return t("qt.active");
        case "vpn":
            return t("dnsSettings.statusVPN");
        case "noIPv4":
            return t("dnsSettings.statusNoIPv4");
        case "failing":
            return t("dnsSettings.statusFailing");
        default:
            return t("qt.system");
        }
    }
    function showMessage(msg, error) {
        isError = error;
        notice = msg;
        if (!error)
            expiry.restart();
        else
            expiry.stop();
    }
    onDnsChanged: dismissed = false
    Timer {
        id: expiry
        interval: 3500
        onTriggered: win.notice = ""
    }
    Connections {
        target: zen
        function onMessage(msg, error) {
            win.showMessage(msg, error);
        }
        function onStatusChanged() {
            if (zen.status.error)
                win.showMessage(zen.status.error, true);
        }
    }
    Shortcut {
        sequence: "Ctrl+Q"
        onActivated: zen.quit()
    }
    Shortcut {
        sequence: "Ctrl+Space"
        enabled: win.ready && !win.intro
        onActivated: zen.toggle()
    }
    Shortcut {
        sequence: "Ctrl+1"
        onActivated: win.navigate(0)
    }
    Shortcut {
        sequence: "Ctrl+2"
        onActivated: win.navigate(1)
    }
    Shortcut {
        sequence: "Ctrl+3"
        onActivated: win.navigate(2)
    }
    Shortcut {
        sequence: "Ctrl+4"
        onActivated: win.navigate(3)
    }
    Shortcut {
        sequence: "Ctrl+5"
        onActivated: win.navigate(4)
    }

    Rectangle {
        id: rail
        visible: win.ready && !win.intro
        width: win.wide ? 202 : parent.width
        height: win.wide ? parent.height : 68
        anchors.bottom: parent.bottom
        color: win.surface
        Row {
            visible: win.wide
            x: 22
            y: 29
            spacing: 10
            K.Icon {
                source: "qrc:/logo.svg"
                isMask: true
                color: win.accent
                width: 32
                height: 32
            }
            Label {
                text: "Zen Qt"
                font.pixelSize: 23
                font.bold: true
                anchors.verticalCenter: parent.verticalCenter
            }
        }
        GridLayout {
            x: win.wide ? 12 : 4
            y: win.wide ? 96 : 4
            width: parent.width - x * 2
            columns: win.wide ? 1 : 5
            rowSpacing: 6
            columnSpacing: 2
            Repeater {
                model: 5
                delegate: AbstractButton {
                    id: nav
                    required property int index
                    objectName: "nav" + index
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    Layout.preferredHeight: win.wide ? 46 : 60
                    text: win.names[index]
                    checked: win.page === index
                    onClicked: win.navigate(index)
                    background: Rectangle {
                        radius: 9
                        color: nav.checked ? Qt.alpha(win.accent, 0.13) : nav.hovered ? Qt.alpha(win.ink, 0.07) : "transparent"
                        border.color: nav.visualFocus ? win.accent : "transparent"
                    }
                    contentItem: Item {
                        K.Icon {
                            id: icon
                            source: win.symbols[nav.index]
                            isMask: true
                            color: nav.checked ? win.accent : win.muted
                            width: 21
                            height: 21
                            x: win.wide ? 14 : (parent.width - width) / 2
                            y: win.wide ? (parent.height - height) / 2 : 7
                        }
                        Label {
                            text: nav.text
                            x: win.wide ? 48 : 0
                            y: win.wide ? 0 : 29
                            width: parent.width - x
                            height: parent.height - y
                            horizontalAlignment: win.wide ? Text.AlignLeft : Text.AlignHCenter
                            verticalAlignment: Text.AlignVCenter
                            font.pixelSize: win.wide ? 15 : 12
                            font.weight: nav.checked ? Font.DemiBold : Font.Normal
                            color: nav.checked ? win.accent : win.ink
                            wrapMode: Text.Wrap
                        }
                    }
                }
            }
        }
        Button {
            visible: win.wide
            anchors {
                bottom: parent.bottom
                left: parent.left
                margins: 16
            }
            icon.name: "application-exit"
            flat: true
            text: win.t("qt.quit")
            onClicked: zen.quit()
        }
        Rectangle {
            color: win.borderColor
            anchors.right: parent.right
            width: win.wide ? 1 : parent.width
            height: win.wide ? parent.height : 1
        }
    }

    Item {
        id: area
        anchors.fill: parent
        anchors.leftMargin: rail.visible && win.wide ? rail.width : 0
        anchors.bottomMargin: rail.visible && !win.wide ? rail.height : 0
        ColumnLayout {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            anchors.topMargin: win.wide ? 28 : 16
            anchors.bottomMargin: 14
            width: Math.max(444, Math.min(parent.width - 2 * win.margin, 884))
            spacing: win.wide ? 18 : 12
            RowLayout {
                visible: !win.intro && win.ready
                Layout.fillWidth: true
                K.Heading {
                    level: 1
                    Layout.fillWidth: true
                    color: win.ink
                    font.pointSize: win.wide ? 21 : 17
                    text: win.names[win.page]
                }
                Label {
                    visible: win.page !== 0
                    text: win.t(zen.connected ? "qt." + (win.stateInfo.state || "off") : "qt.connecting")
                    color: win.running ? win.good : win.muted
                }
                ToolButton {
                    visible: !win.wide
                    icon.name: "overflow-menu"
                    Accessible.name: win.t("filterLists.more")
                    onClicked: options.open()
                    Menu {
                        id: options
                        y: parent.height
                        MenuItem {
                            text: win.t("qt.quit")
                            onTriggered: zen.quit()
                        }
                    }
                }
            }
            K.InlineMessage {
                Layout.fillWidth: true
                objectName: "connectionNotice"
                readonly property bool failed: zen.startupError !== ""
                visible: win.notice !== "" || !zen.connected
                type: failed || win.isError ? K.MessageType.Error : K.MessageType.Information
                text: failed ? zen.startupError : zen.connected ? win.notice : win.t("qt.connecting")
                actions: K.Action {
                    icon.name: zen.connected ? "dialog-close" : "view-refresh"
                    text: win.t(zen.connected ? "qt.close" : "qt.retry")
                    visible: zen.connected || zen.startupError !== ""
                    onTriggered: {
                        if (zen.connected)
                            win.notice = "";
                        else
                            zen.retryStartup();
                    }
                }
            }
            K.InlineMessage {
                Layout.fillWidth: true
                objectName: "dnsWarning"
                visible: win.dns === "failing" && !win.dismissed && win.page !== 4
                type: K.MessageType.Warning
                text: win.t("dnsStatusBar.failing")
                actions: [
                    K.Action {
                        icon.name: "configure"
                        text: win.t("dnsStatusBar.open")
                        onTriggered: win.dnsSettings()
                    },
                    K.Action {
                        icon.name: "dialog-close"
                        text: win.t("dnsStatusBar.close")
                        onTriggered: win.dismissed = true
                    }
                ]
            }
            Loader {
                id: body
                objectName: "body"
                Layout.fillHeight: true
                Layout.fillWidth: true
                Layout.minimumHeight: 0
                Layout.minimumWidth: 400
                enabled: zen.connected
                active: win.ready
                source: win.intro ? "Intro.qml" : win.files[win.page]
                focus: true
                Keys.onSpacePressed: event => {
                    if (!win.intro && !event.isAutoRepeat)
                        zen.toggle();
                }
                onLoaded: {
                    if (win.goDNS && win.page === 4)
                        item.openDNS();
                    if (win.stateInfo.error)
                        win.showMessage(win.stateInfo.error, true);
                }
            }
        }
    }
}
