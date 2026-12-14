import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as K

ColumnLayout {
    id: activity
    objectName: "activity"
    spacing: 12
    Component.onCompleted: zen.watchActivity(true)
    Component.onDestruction: zen.watchActivity(false)
    property var selected
    RowLayout {
        Layout.fillWidth: true
        K.SearchField {
            id: search
            objectName: "requestSearch"
            Layout.fillWidth: true
            Layout.minimumWidth: 90
            placeholderText: win.t("qt.search")
        }
        CheckBox {
            id: blocked
            objectName: "blockedOnly"
            text: win.t("qt.only")
        }
    }
    RecordList {
        id: log
        objectName: "requests"
        identity: "id"
        spacing: win.wide ? 6 : 8
        rows: {
            const query = search.text.toLowerCase();
            return zen.history.filter(r => {
                if (blocked.checked && r.kind !== "block")
                    return false;
                if (!query)
                    return true;
                const fields = [r.url, r.process?.name, r.method, r.cname, JSON.stringify(r.rules)];
                return fields.join(" ").toLowerCase().includes(query);
            });
        }
        K.PlaceholderMessage {
            anchors.centerIn: parent
            visible: !log.count
            text: win.t("qt.empty")
            icon.name: "view-list-details"
        }
        delegate: ItemDelegate {
            id: row
            objectName: "requestRow"
            required property var modelData
            readonly property var entry: modelData
            readonly property color mark: entry.kind === "block" ? win.bad : entry.kind === "allow" ? win.good : win.accent
            width: ListView.view.width - 14
            padding: 12
            Accessible.name: entry.url
            onClicked: {
                activity.selected = entry;
                details.open();
            }
            background: Rectangle {
                color: row.hovered ? Qt.tint(win.surface, Qt.alpha(win.accent, 0.07)) : win.surface
                border.color: row.visualFocus ? win.accent : win.borderColor
                radius: 10
            }
            contentItem: RowLayout {
                spacing: 12
                Rectangle {
                    color: row.mark
                    width: 4
                    radius: 2
                    Layout.fillHeight: true
                }
                ColumnLayout {
                    spacing: 4
                    Note {
                        text: zen.host(row.entry.url)
                        font.weight: Font.DemiBold
                        color: win.ink
                    }
                    Note {
                        text: [row.entry.method, row.entry.process?.name, Qt.formatTime(new Date(row.entry.time), "HH:mm:ss")].filter(Boolean).join("   ·   ")
                        font.pixelSize: 13
                    }
                }
                Label {
                    text: win.t("qt." + row.entry.kind)
                    color: row.mark
                    font.weight: Font.DemiBold
                }
                K.Icon {
                    source: "go-next"
                    implicitWidth: 16
                    implicitHeight: 16
                }
            }
        }
    }
    Dialog {
        id: details
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(620, win.width - 36)
        height: Math.min(550, win.height - 50)
        modal: true
        title: win.t("requestLog.request")
        property var entry: activity.selected || ({})
        contentItem: ScrollColumn {
            Note {
                text: [details.entry.method, details.entry.url].join(" ")
                color: win.ink
                font.bold: true
            }
            Note {
                visible: text !== ""
                text: [[win.t("requestLog.referer"), details.entry.referer], ["CNAME", details.entry.cname], [win.t("requestLog.redirectedTo"), details.entry.to], [win.t("requestLog.process"), details.entry.process?.name], ["PID", details.entry.process?.id], [win.t("requestLog.processPath"), details.entry.process?.diskPath], [win.t("requestLog.via"), details.entry.process?.via?.name]].filter(pair => !!pair[1]).map(pair => pair.join(": ")).join("\n")
            }
            Section {
                visible: (details.entry.rules || []).length > 0
                text: win.t("requestLog.rules")
            }
            Repeater {
                model: details.entry.rules || []
                Note {
                    required property var modelData
                    text: modelData.filterName + "\n" + modelData.rawRule
                }
            }
        }
        footer: DialogButtonBox {
            Button {
                text: win.t("qt.allowDomain")
                objectName: "allowDomain"
                onClicked: {
                    zen.call("AllowDomain", {
                        url: details.entry.url
                    });
                    details.close();
                }
            }
            Button {
                text: win.t("qt.close")
                onClicked: details.close()
            }
        }
    }
}
