import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtCore as Core

ApplicationWindow {
    id: win
    title: "Resa"
    width: 1024
    height: 720
    minimumWidth: 480
    minimumHeight: 600
    property int page: 0
    readonly property bool wide: width >= 810
    readonly property var cfg: core.config
    readonly property var stateInfo: core.status
    readonly property bool ready: cfg.version !== undefined && stateInfo.state !== undefined
    readonly property bool intro: ready && !!cfg.firstLaunch
    readonly property bool running: stateInfo.state === "on"
    readonly property bool stopped: stateInfo.state === "off"
    readonly property string dns: stateInfo.dnsStatus?.mode || ""
    readonly property var names: [t("qt.overview"), t("qt.activity"), t("qt.filters"), t("app.tabs.rules"), t("app.tabs.settings")]
    readonly property var symbols: ["overview", "activity", "filters", "rules", "settings"]
    readonly property var files: ["Overview.qml", "Activity.qml", "Filters.qml", "Rules.qml", "Settings.qml"]
    readonly property var enabledLists: (cfg.lists || []).filter(l => l.enabled)
    readonly property int margin: wide ? 32 : 18

    readonly property bool dark: cfg.theme === "dark" || (cfg.theme !== "light" && Qt.styleHints.colorScheme !== Qt.Light)
    readonly property color bg: dark ? "#101222" : "#f6f1e5"
    readonly property color chrome: dark ? "#151728" : "#f9f5ed"
    readonly property color surface: dark ? "#1c1e32" : "#f9f5ed"
    readonly property color hover: dark ? "#282b44" : "#ece1ce"
    readonly property color borderColor: dark ? "#333549" : "#dcd3bf"
    readonly property color ink: dark ? "#fff5e3" : "#202139"
    readonly property color muted: dark ? "#bbbbd1" : "#505268"
    readonly property color faint: dark ? "#999cb9" : "#676476"
    readonly property color accent: dark ? "#ffa66e" : "#ac3f1b"
    readonly property color lilac: dark ? "#c3adff" : "#6846a0"
    readonly property color good: dark ? "#77e2c4" : "#006956"
    readonly property color bad: dark ? "#ff8689" : "#b52641"
    readonly property color warn: dark ? "#ffd887" : "#8f5100"

    Core.Settings {
        id: prefs
        category: "Appearance"
        property bool reduceMotion: false
        property bool showPicture: true
        property string pictureOn
        property string pictureOff
        property int pictureSize: 1
        property int pictureFrame: 0
        property bool animatePicture: true
    }
    property alias reduceMotion: prefs.reduceMotion
    property alias showPicture: prefs.showPicture
    property alias pictureOn: prefs.pictureOn
    property alias pictureOff: prefs.pictureOff
    property alias pictureSize: prefs.pictureSize
    property alias pictureFrame: prefs.pictureFrame
    property alias animatePicture: prefs.animatePicture
    function pictureFor(on) {
        const chosen = on ? pictureOn : pictureOff;
        return chosen && core.readablePicture(chosen) ? chosen : core.mascot(on ? "on" : "off");
    }
    readonly property bool motion: active && visible && visibility !== Window.Minimized && !reduceMotion
    FontLoader {
        id: codeFace
        source: "fonts/JetBrainsMono.ttf"
    }
    FontLoader {
        id: interfaceFace
        source: "fonts/Geist.ttf"
    }
    FontLoader {
        id: pixelFace
        source: "fonts/DepartureMonoViet-Regular.otf"
    }
    readonly property string mono: pixel
    readonly property string codeFont: codeFace.name
    readonly property string pixel: pixelFace.name
    readonly property string bodyFont: interfaceFace.name
    font.family: pixel
    font.pixelSize: 14
    color: bg
    background: Item {
        Grain {}
    }
    palette {
        window: win.surface
        windowText: win.ink
        base: win.bg
        alternateBase: win.chrome
        text: win.ink
        button: win.chrome
        buttonText: win.ink
        highlight: win.accent
        highlightedText: win.bg
        placeholderText: win.faint
        mid: win.borderColor
        midlight: win.hover
        light: win.hover
        dark: win.borderColor
        toolTipBase: win.surface
        toolTipText: win.ink
    }

    Core.Settings {
        id: listNotices
        category: "HttpListNotices"
    }
    readonly property var httpLists: enabledLists.filter(l => l.trusted === true && /^http:\/\//i.test(l.url))
    readonly property bool canShowListNotice: visible && visibility !== Window.Minimized && ready && !intro && core.connected && !notice
    property string httpListUrl
    function nextHttpList() {
        if (!canShowListNotice || httpLists.some(l => l.url === httpListUrl))
            return;
        const list = httpLists.find(l => !listNotices.value(Qt.md5(l.url), false));
        httpListUrl = list?.url || "";
        if (list) {
            listNotices.setValue(Qt.md5(list.url), true);
            listNotices.sync();
        }
    }
    function httpListName() {
        const list = httpLists.find(l => l.url === httpListUrl);
        if (!list)
            return "";
        const name = typeof list.name === "string" ? list.name.trim() : "";
        const address = list.url.split(/[?#]/)[0].replace(/^http:\/\/[^/]*@/i, "http://");
        const label = (name && name !== list.url ? name : address).replace(/\s+/g, " ");
        return label.length > 80 ? label.slice(0, 58) + "…" + label.slice(-20) : label;
    }
    onCanShowListNoticeChanged: Qt.callLater(nextHttpList)
    onHttpListsChanged: Qt.callLater(nextHttpList)

    property string notice
    property bool isError
    property bool dismissed: false

    function watch() {
        core.watchActivity(ready && !intro && page <= 1, page === 0);
    }
    onPageChanged: watch()
    onReadyChanged: watch()
    onIntroChanged: watch()
    readonly property string protectionAction: t(stopped ? "qt.enable" : running ? "qt.disable"
                                                      : stateInfo.state === "starting" ? "qt.cancelStart" : "qt.stopping")
    readonly property var commands: [
        {
            symbol: "power",
            text: protectionAction,
            keys: "Ctrl+Space",
            run: () => core.toggle()
        }
    ].concat(names.map((name, index) => ({
                symbol: symbols[index],
                text: name,
                keys: "Ctrl+" + (index + 1),
                run: () => navigate(index)
            }))).concat([
        {
            symbol: "plus",
            enabled: !managed("lists"),
            text: t("createFilterList.addList"),
            run: () => {
                navigate(2);
                body.item?.openAdd();
            }
        },
        {
            symbol: "logs",
            text: t("exportLogsButton.tooltip"),
            run: () => core.call("OpenLogsDirectory")
        },
        {
            symbol: "quit",
            text: t("qt.quit"),
            keys: "Ctrl+Q",
            run: () => win.quit()
        }
    ]).filter(action => action.enabled !== false)
    function t(key) {
        return core.strings[key] || key;
    }
    function managed(key) {
        return (cfg.managed || []).includes(key);
    }
    function managedHint(keys) {
        const locked = keys.filter(key => managed(key));
        return locked.length ? t("qt.managed").arg(locked.join(", ")) : "";
    }
    function set(method, value) {
        core.call(method, {
            value: value
        });
    }
    function finishEditing() {
        if (activeFocusItem)
            activeFocusItem.focus = false;
        core.flushRules();
    }
    function quit() {
        finishEditing();
        core.quit();
    }
    onClosing: finishEditing()
    function navigate(index) {
        if (intro)
            return;
        win.page = index;
        body.forceActiveFocus();
    }
    function openActivity(blockedOnly, entry) {
        navigate(1);
        body.item.filterBlocked(blockedOnly);
        if (entry)
            body.item.showRequest(entry);
    }
    function dnsSettings() {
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
        target: core
        function onMessage(msg, error) {
            win.showMessage(msg, error);
        }
        function onStatusChanged() {
            if (core.status.error)
                win.showMessage(core.status.error, true);
        }
    }
    Shortcut {
        sequence: "Ctrl+Q"
        onActivated: win.quit()
    }
    Shortcut {
        sequence: "Ctrl+Space"
        autoRepeat: false
        enabled: win.ready && !win.intro
        onActivated: {
            if (win.page === 4)
                win.finishEditing();
            core.toggle();
        }
    }
    readonly property bool cyclePages: ready && !intro && !commandPalette.visible && !docs.visible
    Shortcut {
        sequence: "Tab"
        enabled: win.cyclePages
        onActivated: win.navigate((win.page + 1) % win.files.length)
    }
    Shortcut {
        sequence: "Shift+Tab"
        enabled: win.cyclePages
        onActivated: win.navigate((win.page + win.files.length - 1) % win.files.length)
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

    Shortcut {
        sequence: "Ctrl+K"
        enabled: win.ready && !win.intro
        onActivated: commandPalette.visible ? commandPalette.close() : commandPalette.open()
    }
    Commands {
        id: commandPalette
        actions: win.commands
        onClosed: body.forceActiveFocus()
    }

    function guide(rules = false) {
        docs.rules = rules;
        docs.open();
    }
    Dialog {
        id: docs
        property bool rules: false
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(660, win.width - 36)
        height: Math.min(570, win.height - 50)
        modal: true
        title: win.t(rules ? "rules.help" : "settings.about.docs")
        standardButtons: Dialog.Close
        contentItem: ScrollColumn {
            Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                color: win.ink
                linkColor: win.accent
                textFormat: Text.MarkdownText
                text: docs.visible && core.locale ? core.help(docs.rules) : ""
                onLinkActivated: link => Qt.openUrlExternally(link)
            }
        }
    }

    Navigation {
        id: nav
        width: parent.width
        visible: win.ready && !win.intro
        height: visible ? implicitHeight : 0
        onCommandsRequested: commandPalette.open()
    }
    StatusLine {
        id: statusBar
        anchors.bottom: parent.bottom
        width: parent.width
        visible: nav.visible
        height: visible ? implicitHeight : 0
    }
    PageStage {
        id: body
        objectName: "body"
        anchors.top: nav.bottom
        anchors.bottom: statusBar.top
        width: parent.width
        route: !win.ready ? -2 : win.intro ? -1 : win.page
        frame: pageFrame
        Keys.onSpacePressed: event => {
            if (!win.intro && !event.isAutoRepeat)
                core.toggle();
        }
    }
    Component {
        id: pageFrame
        FocusScope {
            id: screen
            required property int number
            readonly property alias pageItem: content.item
            readonly property bool retiring: body.outgoing === screen
            width: retiring ? body.width - body.cut : body.width
            height: body.height
            enabled: !retiring
            clip: retiring
            z: retiring ? 1 : 0
            x: retiring && body.direction < 0 ? body.cut : 0
            Rectangle {
                visible: screen.retiring
                anchors.fill: parent
                color: win.bg
                Grain {}
            }
            ColumnLayout {
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                readonly property bool full: screen.number === 0
                width: full ? body.width : Math.min(body.width - 2 * win.margin, screen.number === -1 ? 720 : 1080)
                readonly property real drift: screen.retiring ? -18 * body.progress : 26 * Math.pow(1 - body.progress, 3)
                x: Math.round((body.width - width) / 2 + body.direction * drift) - screen.x
                anchors.topMargin: full ? 0 : win.wide ? 24 : 14
                anchors.bottomMargin: full ? 0 : 14
                spacing: 12
                Station {
                    number: screen.number
                }
                Notice {
                    objectName: "connectionNotice"
                    readonly property bool failed: core.startupError !== ""
                    visible: win.notice !== "" || !core.connected
                    tone: failed || win.isError ? "error" : "info"
                    text: failed ? core.startupError : core.connected ? win.notice : win.t("qt.connecting")
                    actions: [
                        {
                            text: win.t(core.connected ? "qt.close" : "qt.retry"),
                            visible: core.connected || core.startupError !== "",
                            run: () => {
                                if (core.connected)
                                    win.notice = "";
                                else
                                    core.retryStartup();
                            }
                        }
                    ]
                }
                Notice {
                    objectName: "httpListNotice"
                    visible: win.canShowListNotice && !!win.httpListUrl
                    tone: "warn"
                    text: win.t("filterLists.httpNotice").arg(win.httpListName())
                    actions: [
                        {
                            text: win.t("qt.close"),
                            run: () => {
                                win.httpListUrl = "";
                                win.nextHttpList();
                            }
                        }
                    ]
                }
                Notice {
                    objectName: "dnsWarning"
                    visible: win.dns === "failing" && !win.dismissed && screen.number !== 4
                    tone: "warn"
                    text: win.t("dnsStatusBar.failing")
                    actions: [
                        {
                            text: win.t("dnsStatusBar.open"),
                            run: () => win.dnsSettings()
                        },
                        {
                            text: win.t("dnsStatusBar.close"),
                            run: () => win.dismissed = true
                        }
                    ]
                }
                Loader {
                    id: content
                    Layout.fillHeight: true
                    Layout.fillWidth: true
                    Layout.minimumHeight: 0
                    Layout.minimumWidth: 400
                    enabled: core.connected
                    active: screen.number >= -1
                    source: screen.number === -1 ? "Intro.qml" : win.files[screen.number] || ""
                    focus: true
                    onLoaded: if (win.stateInfo.error)
                        win.showMessage(win.stateInfo.error, true)
                }
            }
            Rectangle {
                visible: screen.retiring
                x: body.direction > 0 ? parent.width - width : 0
                width: 2
                height: parent.height
                color: win.accent
                opacity: 0.65 * Math.sin(body.progress * Math.PI)
            }
        }
    }
}
