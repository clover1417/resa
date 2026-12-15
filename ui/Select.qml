import QtQuick
import QtQuick.Controls

ComboBox {
    id: select
    hoverEnabled: true
    implicitHeight: 36
    font.pixelSize: 13
    padding: 0
    leftPadding: 12
    rightPadding: 32
    readonly property bool expanded: popup.visible
    HoverHandler {
        cursorShape: Qt.PointingHandCursor
    }
    background: Rectangle {
        radius: 5
        color: select.hovered && !select.expanded ? win.hover : win.bg
        border.color: select.activeFocus || select.hovered || select.expanded ? win.accent : win.borderColor
        Behavior on color {
            ColorAnimation { duration: win.motion ? 140 : 0 }
        }
        Behavior on border.color {
            ColorAnimation { duration: win.motion ? 165 : 0 }
        }
    }
    indicator: Icon {
        x: select.width - width - 10
        y: (select.height - height) / 2
        name: "next"
        size: 15
        color: select.expanded ? win.accent : win.muted
        rotation: select.expanded ? -90 : 90
        Behavior on rotation {
            NumberAnimation {
                duration: win.motion ? 230 : 0
                easing.type: Easing.OutQuart
            }
        }
    }
    contentItem: Label {
        text: select.displayText
        font: select.font
        elide: Text.ElideRight
        verticalAlignment: Text.AlignVCenter
        color: select.enabled ? win.ink : win.faint
    }
    delegate: ItemDelegate {
        id: option
        required property int index
        objectName: select.objectName + "Option" + index
        readonly property bool chosen: index === select.currentIndex
        width: ListView.view.width
        height: 36
        text: select.textAt(index)
        highlighted: index === select.highlightedIndex
        hoverEnabled: true
        padding: 0
        leftPadding: 10
        rightPadding: 34
        HoverHandler {
            cursorShape: Qt.PointingHandCursor
        }
        HoverMotion {
            id: emphasis
            active: option.highlighted
        }
        contentItem: Label {
            text: option.text
            font: select.font
            verticalAlignment: Text.AlignVCenter
            elide: Text.ElideRight
            color: option.chosen ? win.accent : win.ink
            transform: Translate { x: 4 * emphasis.travel }
        }
        background: Rectangle {
            color: option.down ? Qt.alpha(win.accent, 0.1) : "transparent"
            radius: 4
            Icon {
                name: "tick"
                visible: option.chosen
                color: win.accent
                anchors.right: parent.right
                anchors.rightMargin: 11
                anchors.verticalCenter: parent.verticalCenter
                size: 17
            }
        }
    }
    popup: Popup {
        id: menu
        y: select.height + 4
        width: select.width
        padding: 5
        topMargin: 8
        bottomMargin: 8
        height: Math.min(list.contentHeight + padding * 2, select.Window.height - topMargin - bottomMargin)
        transformOrigin: Item.Center
        enter: Transition {
            NumberAnimation {
                property: "opacity"
                from: 0
                to: 1
                duration: win.motion ? 135 : 0
            }
            NumberAnimation {
                property: "scale"
                from: 0.958
                to: 1
                duration: win.motion ? 210 : 0
                easing.type: Easing.OutQuart
            }
        }
        exit: Transition {
            NumberAnimation {
                property: "opacity"
                to: 0
                duration: win.motion ? 105 : 0
            }
            NumberAnimation {
                property: "scale"
                to: 0.975
                duration: win.motion ? 105 : 0
            }
        }
        background: Item {
            Rectangle {
                anchors.fill: parent
                anchors.topMargin: 4
                anchors.bottomMargin: -5
                radius: 8
                color: win.dark ? "#58040614" : "#242b1a17"
            }
            Rectangle {
                anchors.fill: parent
                color: win.surface
                radius: 7
                border.color: Qt.alpha(win.accent, 0.48)
                Grain {}
            }
        }
        contentItem: ListView {
            id: list
            clip: true
            model: select.delegateModel
            currentIndex: select.highlightedIndex
            boundsBehavior: Flickable.StopAtBounds
            highlightMoveDuration: win.motion ? 140 : 0
            highlightMoveVelocity: -1
            highlight: Rectangle {
                color: win.hover
                radius: 4
                Rectangle {
                    width: 3
                    height: 16
                    radius: 1
                    color: win.accent
                    anchors.verticalCenter: parent.verticalCenter
                }
            }
            ScrollIndicator.vertical: ScrollIndicator {}
        }
    }
}
