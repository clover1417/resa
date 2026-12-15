import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Rectangle {
    id: bar
    signal commandsRequested
    implicitHeight: win.wide ? 62 : 54
    color: win.chrome
    Grain {}
    readonly property bool compact: width < 890
    Image {
        id: brand
        HoverHandler {
            id: markHover
            cursorShape: Qt.PointingHandCursor
        }
        TapHandler {
            onTapped: win.navigate(0)
        }
        HoverMotion {
            id: launch
            active: markHover.hovered
        }
        transform: Translate {
            x: 5 * launch.travel
        }
        anchors.left: parent.left
        anchors.leftMargin: win.margin
        anchors.verticalCenter: parent.verticalCenter
        width: bar.compact ? 65 : 78
        height: bar.compact ? 20 : 24
        smooth: false
        sourceSize: Qt.size(width * 2, height * 2)
        source: win.dark ? "qrc:/word-dark.svg" : "qrc:/word-light.svg"
        Accessible.name: "Resa"
    }
    Rectangle {
        width: 1
        height: 24
        anchors.verticalCenter: parent.verticalCenter
        x: brand.x + brand.width + (bar.compact ? 15 : 24)
        color: win.borderColor
    }
    Rectangle {
        width: parent.width
        anchors.bottom: parent.bottom
        height: 1
        color: win.borderColor
    }

    Row {
        id: tabs
        x: brand.x + brand.width + (bar.compact ? 26 : 42)
        height: parent.height
        readonly property real available: paletteButton.x - x - 8
        spacing: Math.max(0, Math.min(18, (available - 555) / 5))
        Repeater {
            id: tabItems
            model: win.names
            delegate: AbstractButton {
                id: tab
                required property int index
                required property string modelData
                objectName: "nav" + index
                width: bar.compact ? tabs.available / 5 : Math.min((tabs.available - 4 * tabs.spacing) / 5, Math.max(92, label.implicitWidth + 58))
                height: tabs.height
                text: modelData
                hoverEnabled: true
                checked: win.page === index
                property Component prepared
                onHoveredChanged: {
                    if (hovered && !checked && !prepared)
                        prepared = Qt.createComponent(win.files[index], Component.Asynchronous, tab);
                }
                onClicked: win.navigate(index)
                ToolTip.visible: hovered && bar.compact
                ToolTip.text: text + "   Ctrl+" + (index + 1)
                HoverHandler {
                    cursorShape: Qt.PointingHandCursor
                }
                HoverMotion {
                    id: rollover
                    active: tab.hovered || tab.visualFocus
                }
                background: Item {
                    Rectangle {
                        anchors.centerIn: parent
                        width: parent.width - 6
                        height: parent.height - 19
                        radius: 5
                        color: Qt.alpha(win.accent, 0.12)
                        opacity: rollover.amount
                    }
                }
                contentItem: Item {
                    RowLayout {
                        id: contents
                        transform: Translate {
                            y: tab.down ? 1 : -2 * rollover.travel
                        }
                        anchors.centerIn: parent
                        width: parent.width - 6
                        spacing: 7
                        Item {
                            Layout.fillWidth: true
                        }
                        Item {
                            id: glyph
                            visible: bar.compact || bar.width >= 816
                            implicitWidth: bar.compact ? 20 : 17
                            implicitHeight: implicitWidth
                            property real lit: tab.checked || rollover.active ? 1 : 0
                            rotation: [90, 0, 180, -10, 70][tab.index] * rollover.travel
                            scale: tab.down ? 0.85 : 1 + Math.sin(Math.PI * rollover.travel) * .2
                            Behavior on lit {
                                NumberAnimation {
                                    duration: win.motion ? 160 : 0
                                }
                            }
                            Icon {
                                size: glyph.width
                                name: win.symbols[tab.index]
                                opacity: 1 - glyph.lit
                            }
                            Icon {
                                size: glyph.width
                                name: win.symbols[tab.index]
                                color: win.accent
                                opacity: glyph.lit
                            }
                        }
                        Label {
                            id: label
                            visible: !bar.compact
                            text: tab.text
                            font.pixelSize: 13
                            font.weight: Font.Normal
                            color: tab.checked ? win.ink : tab.hovered ? win.accent : win.muted
                            Behavior on color {
                                ColorAnimation {
                                    duration: win.motion ? 170 : 0
                                }
                            }
                            wrapMode: Text.Wrap
                        }
                        Item {
                            Layout.fillWidth: true
                        }
                    }
                }
            }
        }
    }
    Item {
        id: marker
        readonly property Item current: tabItems.count ? tabItems.itemAt(win.page) : null
        readonly property real destination: tabs.x + (current ? current.x + current.width / 2 : 0)
        property real front: destination
        property real tail: destination
        readonly property real span: Math.abs(front - tail)
        x: Math.min(front, tail) - 20
        width: 40 + span
        height: 4
        y: bar.height - height
        Behavior on front {
            enabled: win.motion
            NumberAnimation {
                duration: 290
                easing.type: Easing.InOutCubic
            }
        }
        Behavior on tail {
            enabled: win.motion
            NumberAnimation {
                duration: 420
                easing.type: Easing.InOutCubic
            }
        }
        Rectangle {
            anchors.fill: parent
            color: win.accent
            radius: 2
        }
        Rectangle {
            anchors.centerIn: parent
            width: 4
            height: 4
            radius: 2
            color: win.chrome
            border.width: 1
            border.color: win.accent
        }
    }
    Btn {
        id: paletteButton
        objectName: "openCommands"
        anchors.right: parent.right
        anchors.rightMargin: win.margin
        anchors.verticalCenter: parent.verticalCenter
        symbol: "command"
        keys: bar.compact ? "" : "Ctrl+K"
        Accessible.name: win.t("qt.commands")
        onClicked: bar.commandsRequested()
    }
}
