import QtQuick

Item {
    id: stamp
    required property int kind
    required property real amount
    implicitWidth: 64
    implicitHeight: 48
    component Sprite: Image {
        required property string part
        width: stamp.width
        height: stamp.height
        smooth: false
        source: "image://skyline/stamp/" + part
    }
    Loader {
        anchors.fill: parent
        sourceComponent: [crossing, carriage, dial, tickets][stamp.kind]
    }
    Component {
        id: crossing
        Item {
            Sprite {
                part: "gate"
            }
            Sprite {
                part: "bar"
                transform: Rotation {
                    origin.x: 14
                    origin.y: 31
                    angle: -42 * stamp.amount
                }
            }
        }
    }
    Component {
        id: carriage
        Item {
            Rectangle {
                x: 1
                y: 42
                width: 61
                height: 2
                color: "#646984"
            }
            Repeater {
                model: 3
                Rectangle {
                    required property int index
                    width: 10 + index * 3
                    height: 2
                    x: (1 - stamp.amount) * 18 - index * 3
                    y: 18 + index * 6
                    opacity: stamp.amount
                    color: win.good
                }
            }
            Sprite {
                part: "car"
                x: -3 + stamp.amount * 12
                y: -3 * Math.sin(stamp.amount * Math.PI)
            }
        }
    }
    Component {
        id: dial
        Item {
            Sprite {
                part: "dial"
                rotation: stamp.amount * 180
            }
        }
    }
    Component {
        id: tickets
        Item {
            Sprite {
                part: "ticket"
                rotation: 12 + 14 * stamp.amount
                x: 2 + 4 * stamp.amount
                y: -6 - 4 * stamp.amount
            }
            Sprite {
                part: "ticket"
                rotation: -8 - 9 * stamp.amount
                x: -3 - 3 * stamp.amount
                y: 3
            }
        }
    }
    Repeater {
        model: 2
        Item {
            required property int index
            x: index ? 58 : 2
            y: index ? 6 - 8 * stamp.amount : 36 + 7 * stamp.amount
            scale: (stamp.kind === 2 ? 0.6 : 0) + stamp.amount * 0.86
            rotation: stamp.amount * 90
            Rectangle {
                x: -1
                y: -5
                width: 2
                height: 10
                color: win.ink
            }
            Rectangle {
                x: -5
                y: -1
                width: 10
                height: 2
                color: win.ink
            }
        }
    }
}
