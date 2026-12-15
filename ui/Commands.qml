import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Popup {
    id: sheet
    objectName: "commands"
    property var actions: []
    readonly property var matches: actions.filter(a => a.text.toLowerCase().includes(query.text.toLowerCase()))
    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: 72
    width: Math.min(520, parent.width - 40)
    padding: 6
    modal: true
    focus: true
    onOpened: {
        query.clear();
        list.currentIndex = 0;
        query.forceActiveFocus();
    }
    function run(index) {
        const action = matches[index];
        if (!action)
            return;
        close();
        action.run();
    }
    enter: Transition {
        NumberAnimation {
            property: "opacity"
            from: 0
            to: 1
            duration: win.motion ? 110 : 0
        }
        NumberAnimation {
            property: "y"
            from: 54
            to: 72
            duration: win.motion ? 210 : 0
            easing.type: Easing.OutCubic
        }
    }
    exit: Transition {
        NumberAnimation {
            property: "opacity"
            to: 0
            duration: win.motion ? 80 : 0
        }
    }
    Overlay.modal: Rectangle {
        color: "#73000000"
    }
    background: Rectangle {
        radius: 8
        Grain {}
        color: win.surface
        border.color: win.borderColor
    }
    contentItem: ColumnLayout {
        spacing: 4
        TextField {
            id: query
            objectName: "commandSearch"
            Layout.fillWidth: true
            placeholderText: win.t("qt.commands")
            font.pixelSize: 14
            color: win.ink
            background: null
            Keys.onDownPressed: list.incrementCurrentIndex()
            Keys.onUpPressed: list.decrementCurrentIndex()
            onAccepted: sheet.run(list.currentIndex)
            onTextChanged: list.currentIndex = 0
        }
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 1
            color: win.borderColor
        }
        ListView {
            id: list
            Layout.fillWidth: true
            implicitHeight: Math.min(contentHeight, 392)
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            highlight: Rectangle {
                radius: 4
                color: win.hover
                Rectangle {
                    anchors.verticalCenter: parent.verticalCenter
                    width: 3
                    height: parent.height - 10
                    color: win.accent
                }
            }
            highlightMoveDuration: win.motion ? 165 : 0
            highlightMoveVelocity: -1
            model: sheet.matches
            delegate: AbstractButton {
                id: entry
                required property var modelData
                required property int index
                width: ListView.view.width
                implicitHeight: 38
                hoverEnabled: true
                onHoveredChanged: if (hovered && sheet.opened)
                    list.currentIndex = index
                text: modelData.text
                onClicked: sheet.run(index)
                background: null
                HoverHandler {
                    cursorShape: Qt.PointingHandCursor
                }
                contentItem: RowLayout {
                    spacing: 10
                    Icon {
                        Layout.leftMargin: 10
                        name: entry.modelData.symbol
                        color: entry.ListView.isCurrentItem ? win.accent : win.muted
                        size: 14
                    }
                    Label {
                        Layout.fillWidth: true
                        text: entry.text
                        color: win.ink
                    }
                    Label {
                        Layout.rightMargin: 10
                        text: entry.modelData.keys || ""
                        font.pixelSize: 10
                        color: win.faint
                    }
                }
            }
        }
    }
}
