import QtQuick
import QtQuick.Controls

AbstractButton {
    id: lever
    objectName: "protection"
    implicitWidth: 80
    implicitHeight: 144
    hoverEnabled: true
    enabled: win.stateInfo.state !== "stopping"
    readonly property bool engaged: win.running || win.stateInfo.state === "starting"
    property bool captionActive
    readonly property bool highlighted: hovered || visualFocus || grip.containsMouse || captionActive
    property real throwPosition
    Component.onCompleted: throwPosition = engaged ? 1 : 0
    onEngagedChanged: settle()
    Connections {
        target: core
        function onMessage(text, error) {
            if (error)
                lever.settle();
        }
    }
    function settle(active = engaged) {
        if (grip.dragging)
            return;
        snap.stop();
        const target = active ? 1 : 0;
        if (!win.motion || throwPosition === target) {
            throwPosition = target;
        } else {
            snap.to = target;
            snap.start();
        }
    }
    readonly property bool held: grip.pressed || down
    text: win.protectionAction
    Accessible.name: win.t("qt.protection")
    Accessible.description: text
    Accessible.role: Accessible.CheckBox
    Accessible.checkable: true
    Accessible.checked: engaged
    onClicked: core.toggle()
    NumberAnimation {
        id: snap
        target: lever
        property: "throwPosition"
        duration: 195
        easing.type: Easing.OutCubic
    }
    HoverMotion {
        id: focus
        active: lever.highlighted
    }
    background: Rectangle {
        anchors.fill: parent
        anchors.margins: -3
        radius: 9
        color: "transparent"
        border.width: 2
        border.color: lever.visualFocus ? win.ink : Qt.alpha(win.accent, 0.82 * focus.amount)
    }
    contentItem: Item {
        Item {
            width: 80
            height: 144
            anchors.centerIn: parent
            scale: lever.width / width
            Image {
                source: "qrc:/lever.svg"
                anchors.fill: parent
                sourceSize: Qt.size(240, 432)
                Grain {}
            }
            Repeater {
                model: 2
                Rectangle {
                    required property int index
                    readonly property bool lit: index ? !lever.engaged : lever.engaged
                    width: 40
                    height: 17
                    x: 20
                    y: index ? 119 : 5
                    radius: 2
                    color: lit ? (index ? "#ff916c" : "#75f5cd") : "#0d1021"
                    border.color: "#060c21"
                    Label {
                        objectName: index ? "offLabel" : "onLabel"
                        anchors.centerIn: parent
                        font.pixelSize: 13
                        font.capitalization: Font.AllUppercase
                        color: parent.lit ? "#0c1221" : "#deddec"
                        text: win.t(index ? "qt.switchOff" : "qt.switchOn")
                    }
                    Behavior on color {
                        ColorAnimation {
                            duration: win.motion ? 180 : 0
                        }
                    }
                }
            }
            Image {
                x: 30
                y: handle.pivot - handle.reach
                width: 20
                height: 39
                source: "qrc:/shaft.svg"
                sourceSize: Qt.size(80, 156)
                transform: Scale {
                    origin.y: handle.reach
                    yScale: (handle.pivot - handle.center) / handle.reach
                }
            }
            Item {
                id: handle
                readonly property real pivot: 70
                readonly property real reach: 31
                readonly property real center: pivot + (1 - 2 * lever.throwPosition) * (reach - 2 * focus.travel)
                width: 76
                height: 30
                x: 2
                y: center - 15
                property real compression: lever.held && win.motion ? 1 : 0
                Behavior on compression {
                    NumberAnimation {
                        duration: 95
                    }
                }
                scale: 1 + focus.travel * 0.04 + Math.sin(lever.throwPosition * Math.PI) * 0.09 - compression * 0.06
                Rectangle {
                    anchors.fill: parent
                    radius: 5
                    color: "#55060213"
                    transform: Translate {
                        y: 5 - 3 * handle.compression
                    }
                }
                Image {
                    anchors.fill: parent
                    sourceSize: Qt.size(228, 90)
                    source: "qrc:/grip.svg"
                }
            }
            MouseArea {
                id: grip
                anchors.fill: parent
                hoverEnabled: true
                preventStealing: true
                cursorShape: pressed ? Qt.ClosedHandCursor : Qt.PointingHandCursor
                property real startY
                property real start
                property bool dragging: false
                onPressed: mouse => {
                    startY = mouse.y;
                    start = lever.engaged ? 1 : 0;
                }
                function dragTo(y) {
                    if (!dragging && Math.abs(y - startY) <= 6)
                        return;
                    dragging = true;
                    snap.stop();
                    lever.throwPosition = Math.max(0, Math.min(1, start + (startY - y) / 62));
                }
                onPositionChanged: mouse => {
                    if (pressed)
                        dragTo(mouse.y);
                }
                onCanceled: {
                    dragging = false;
                    lever.settle();
                }
                onReleased: mouse => {
                    dragTo(mouse.y);
                    const change = dragging ? (lever.throwPosition > 0.5) !== lever.engaged
                                            : containsMouse && (mouse.y <= 22 ? !lever.engaged : mouse.y >= 119 ? lever.engaged : true);
                    dragging = false;
                    const activate = change && mouse.x > -12 && mouse.x < width + 12;
                    lever.settle(activate ? !lever.engaged : lever.engaged);
                    if (activate)
                        lever.clicked();
                }
            }
        }
    }
}
