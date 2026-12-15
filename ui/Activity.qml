import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: activity
    objectName: "activity"
    spacing: 12
    function showRequest(entry) {
        details.entry = entry;
        details.open();
    }
    function filterBlocked(enabled) {
        blocked.checked = enabled;
    }
    RowLayout {
        id: controls
        Layout.fillWidth: true
        spacing: 12
        Field {
            id: search
            objectName: "requestSearch"
            Layout.fillWidth: true
            Layout.minimumWidth: 90
            placeholderText: win.t("qt.search")
        }
        Check {
            id: blocked
            objectName: "blockedOnly"
            text: win.t("qt.only")
        }
    }
    Rectangle {
        Layout.fillWidth: true
        Layout.fillHeight: true
        color: win.surface
        border.color: win.borderColor
        radius: 6
        Grain {}
        RecordList {
            id: log
            objectName: "requests"
            identity: "id"
            anchors.fill: parent
            anchors.margins: 1
            spacing: 0
            rows: {
                if (!win.visible || win.page !== 1 || win.intro)
                    return null;
                const query = search.text.toLowerCase();
                return core.history.filter(r => {
                    if (blocked.checked && r.kind !== "block")
                        return false;
                    if (!query)
                        return true;
                    const fields = [r.url, r.process?.name, r.method, r.cname, JSON.stringify(r.rules)];
                    return fields.join(" ").toLowerCase().includes(query);
                });
            }
            Note {
                anchors.centerIn: parent
                width: parent.width - 32
                horizontalAlignment: Text.AlignHCenter
                visible: !log.count
                text: win.t("qt.empty")
            }
            delegate: RequestRow {
                objectName: "requestRow"
                detailed: true
                width: ListView.view.width
                onClicked: activity.showRequest(record)
            }
        }
    }
    RequestDetails {
        id: details
    }
}
