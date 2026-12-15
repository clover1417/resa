import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: terminal
    Layout.minimumWidth: 0
    spacing: 0
    readonly property var kinds: ["anyResult", "block", "allow", "modify", "redirect"]
    readonly property var labels: kinds.map(kind => win.t("qt." + kind))
    readonly property var tones: [win.accent, win.bad, win.good, win.lilac, win.warn]
    property var events: []
    property int selected: 0
    readonly property var totals: kinds.map((kind, i) => i ? events.filter(r => r.kind === kind).length : events.length)
    Binding on events {
        when: win.visible && win.page === 0 && !win.intro
        value: core.history.slice(0, 30)
        restoreMode: Binding.RestoreNone
    }
    function filterBy(index) {
        selected = index;
        log.positionViewAtBeginning();
    }
    RowLayout {
        id: header
        Layout.minimumWidth: 0
        Layout.fillWidth: true
        Layout.preferredHeight: win.wide ? 54 : 48
        Layout.fillHeight: false
        spacing: terminal.width >= 580 ? 12 : 6
        Icon {
            id: prompt
            visible: terminal.width >= 520
            name: "rules"
            size: 18
            color: win.accent
        }
        Label {
            id: heading
            font.pixelSize: terminal.width >= 580 ? 16 : 14
            text: win.t("qt.recent")
            color: win.ink
        }
        Item {
            Layout.fillWidth: true
        }
        Row {
            id: filters
            readonly property real available: terminal.width - prompt.size - heading.implicitWidth - viewAll.implicitWidth - 5 * header.spacing
            visible: implicitWidth <= available && (terminal.events.length > 0 || terminal.selected !== 0)
            spacing: 5
            Repeater {
                model: terminal.kinds
                AbstractButton {
                    id: filter
                    required property int index
                    required property string modelData
                    objectName: "outcome-" + modelData
                    implicitHeight: 34
                    implicitWidth: title.implicitWidth + 6
                    hoverEnabled: true
                    checked: terminal.selected === index
                    text: terminal.labels[index]
                    Accessible.checkable: true
                    Accessible.name: text + ": " + count.text
                    onClicked: terminal.filterBy(checked ? 0 : index)
                    HoverHandler {
                        cursorShape: Qt.PointingHandCursor
                    }
                    HoverMotion {
                        id: mark
                        active: filter.hovered || filter.visualFocus || filter.checked
                    }
                    background: Rectangle {
                        radius: 3
                        color: Qt.alpha(terminal.tones[filter.index], .1 * mark.amount)
                        border.color: filter.visualFocus ? win.ink : "transparent"
                        Rectangle {
                            anchors.bottom: parent.bottom
                            anchors.horizontalCenter: parent.horizontalCenter
                            color: terminal.tones[filter.index]
                            height: 2
                            width: parent.width * mark.amount
                            opacity: filter.checked ? 1 : 0.45
                        }
                    }
                    contentItem: Row {
                        id: title
                        leftPadding: 7
                        spacing: 5
                        Label {
                            text: filter.text
                            anchors.verticalCenter: parent.verticalCenter
                            color: filter.checked || filter.hovered ? win.ink : win.muted
                            font.pixelSize: 13
                        }
                        Label {
                            id: count
                            width: 17
                            anchors.verticalCenter: parent.verticalCenter
                            text: terminal.totals[filter.index] || 0
                            color: terminal.tones[filter.index]
                            font.pixelSize: 13
                        }
                    }
                }
            }
        }
        Select {
            objectName: "recentFilter"
            visible: !filters.visible && (terminal.events.length > 0 || terminal.selected !== 0)
            Layout.preferredWidth: 178
            Layout.preferredHeight: 32
            font.pixelSize: 12
            model: terminal.labels
            currentIndex: terminal.selected
            displayText: currentText + " (" + (terminal.totals[terminal.selected] || 0) + ")"
            onActivated: index => terminal.filterBy(index)
        }
        Item {
            visible: filters.visible
            Layout.fillWidth: true
        }
        Btn {
            id: viewAll
            ghost: true
            symbol: "arrow"
            text: win.t("qt.all")
            onClicked: win.openActivity(false)
        }
    }
    RecordList {
        id: log
        objectName: "recent"
        identity: "id"
        rows: terminal.selected ? terminal.events.filter(r => r.kind === terminal.kinds[terminal.selected]) : terminal.events
        Note {
            anchors.centerIn: parent
            width: parent.width - 32
            horizontalAlignment: Text.AlignHCenter
            visible: !log.count
            text: terminal.selected ? win.t("qt.empty") : win.stopped ? win.t("qt.noRecent") : win.t("requestLog.emptyState")
        }
        delegate: RequestRow {
            required property int index
            objectName: "recentRow-" + index
            width: log.width
            height: Math.max(40, Math.floor(log.height / Math.max(1, Math.floor(log.height / 40))))
            onClicked: win.openActivity(false, record)
        }
    }
}
