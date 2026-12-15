import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

AbstractButton {
    id: row
    required property var record
    property bool detailed: false
    readonly property string host: core.host(record.url)
    readonly property bool compact: !detailed && width < 680
    readonly property string timestamp: Qt.formatTime(new Date(record.time), "HH:mm:ss")
    readonly property string appName: record.process?.name || ""
    readonly property string sourceList: record.rules?.[record.rules.length - 1]?.filterName || ""
    implicitHeight: detailed ? 58 : 40
    hoverEnabled: true
    Accessible.name: win.t("qt." + record.kind) + ", " + record.url + ", " + timestamp
    ToolTip.visible: hovered && hostLabel.truncated
    ToolTip.text: host
    HoverMotion {
        id: sweep
        active: row.hovered || row.visualFocus
    }
    HoverHandler {
        cursorShape: Qt.PointingHandCursor
    }
    background: Item {
        Rectangle {
            width: parent.width * (0.34 + 0.66 * sweep.amount)
            height: parent.height
            opacity: sweep.amount
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop {
                    position: 0
                    color: Qt.alpha(verdict.mark, 0.16)
                }
                GradientStop {
                    position: 1
                    color: Qt.alpha(verdict.mark, 0.035)
                }
            }
        }
        Rectangle {
            width: 3
            anchors.verticalCenter: parent.verticalCenter
            height: (parent.height - 4) * sweep.amount
            color: verdict.mark
        }
        Rectangle {
            width: parent.width
            height: 1
            color: Qt.alpha(win.borderColor, 0.64)
        }
    }
    contentItem: RowLayout {
        spacing: row.width >= 700 ? 18 : 10
        Label {
            visible: row.detailed
            Layout.leftMargin: 12
            Layout.preferredWidth: 68
            text: row.timestamp
            font.family: win.mono
            font.pixelSize: 12
            color: win.faint
        }
        RequestStatus {
            id: verdict
            kind: row.record.kind
            Layout.leftMargin: row.detailed ? 0 : 9
            Layout.fillWidth: false
            Layout.preferredWidth: row.width > 680 ? 144 : 131
            spacing: row.detailed ? parent.spacing : 9
        }
        Label {
            visible: row.detailed && row.width >= 680
            Layout.preferredWidth: 56
            color: win.faint
            text: row.record.method
            font.family: win.mono
            font.pixelSize: 11
        }
        ColumnLayout {
            Layout.fillWidth: true
            Layout.preferredWidth: 1
            spacing: 2
            Label {
                id: hostLabel
                transform: Translate {
                    x: 5 * sweep.travel
                }
                objectName: "requestHost"
                Layout.fillWidth: true
                text: row.host
                textFormat: Text.PlainText
                font.family: win.mono
                font.pixelSize: row.width < 570 ? 12 : 13
                color: win.ink
                elide: Text.ElideMiddle
            }
            Label {
                visible: row.detailed || row.compact
                Layout.fillWidth: true
                font.family: win.mono
                font.pixelSize: 11
                color: win.faint
                text: row.detailed ? row.record.url.slice(row.record.url.indexOf(row.host) + row.host.length)
                                   : [row.record.method, row.appName].filter(Boolean).join("   ")
                textFormat: Text.PlainText
                elide: Text.ElideRight
            }
        }
        Label {
            objectName: "matchedList"
            visible: !row.detailed && row.width >= 815
            Layout.preferredWidth: Math.min(210, row.width * 0.19)
            color: win.muted
            font.pixelSize: 12
            textFormat: Text.PlainText
            text: row.sourceList ? win.t("qt.listSource").arg(row.sourceList) : ""
            elide: Text.ElideRight
        }
        Label {
            visible: !row.detailed && !row.compact
            Layout.preferredWidth: 50
            text: row.record.method
            color: win.faint
            font.pixelSize: 12
            elide: Text.ElideRight
        }
        Label {
            visible: row.detailed ? row.width >= 600 : !row.compact
            Layout.preferredWidth: row.detailed ? implicitWidth : 100
            Layout.maximumWidth: 150
            color: win.muted
            font.pixelSize: 12
            text: row.appName
            textFormat: Text.PlainText
            elide: Text.ElideMiddle
        }
        Label {
            visible: !row.detailed
            text: row.timestamp
            font.pixelSize: 12
            color: win.faint
        }
        Item {
            Layout.rightMargin: 9
            implicitWidth: 20
            implicitHeight: 16
            Repeater {
                model: 3
                Icon {
                    required property int index
                    name: "next"
                    color: row.hovered ? verdict.mark : win.faint
                    size: 14
                    x: 6 + 5 * sweep.travel - index * 6
                    opacity: index === 0 ? 1 : sweep.travel / (index + 0.7)
                }
            }
        }
    }
}
