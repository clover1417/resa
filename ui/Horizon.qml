import QtQuick

Item {
    id: horizon
    objectName: "horizon"
    required property string palettePath
    required property bool ambient
    required property bool resting
    property real seconds: 0
    NumberAnimation on seconds {
        from: 0
        to: 48
        duration: 48000
        loops: Animation.Infinite
        running: true
        paused: running && !horizon.ambient
    }

    // The sky sprites share the mountain's pixel grid, including at fractional DPI.
    Item {
        width: 640
        height: 144
        transform: Scale {
            xScale: horizon.width / 640
            yScale: horizon.height / 144
        }
        Image {
            source: horizon.palettePath + "sky"
            smooth: false
        }
        Repeater {
            model: win.dark ? [[256, 15], [278, 36], [294, 23], [311, 42], [314, 9],
                               [328, 24], [343, 16], [356, 35], [370, 21], [389, 12],
                               [396, 34], [416, 16], [448, 10], [478, 18], [498, 35],
                               [504, 12], [519, 44], [543, 34], [455, 28], [433, 23]] : []
            Image {
                required property var modelData
                required property int index
                readonly property real wave: Math.cos(2 * Math.PI * horizon.seconds * (11 + index % 9) / 48 + index * 2.4)
                readonly property real flash: Math.pow(0.5 + 0.5 * wave, 5)
                source: "image://skyline/sparkle"
                smooth: false
                x: modelData[0] - 8
                y: modelData[1] - 8
                scale: (index % 3 === 0 ? 0.92 : 0.62) * (0.32 + 0.68 * flash)
                opacity: 0.18 + 0.82 * flash
            }
        }
        Repeater {
            model: win.dark ? [[0.7, 433, 4, 1], [4.9, 541, 9, 0.73], [9.1, 403, 8, 0.88],
                               [9.44, 420, 1, 0.48], [14.2, 487, 3, 1]] : []
            Image {
                required property var modelData
                readonly property real t: (horizon.seconds % 16 - modelData[0]) / 1.2
                visible: t > 0 && t < 1
                source: "image://skyline/meteor"
                smooth: false
                transformOrigin: Item.BottomLeft
                scale: modelData[3]
                opacity: Math.min(1, t * 5, (1 - t) * 2.3)
                x: modelData[1] - 8 - t * 132
                y: modelData[2] - 25 + t * 44
            }
        }
        Item {
            id: sun
            objectName: "sun"
            readonly property real destination: horizon.resting ? 1 : 0
            property real sunset: 0
            Component.onCompleted: sunset = destination
            onDestinationChanged: {
                travel.stop()
                travel.to = destination
                if (win.motion && sunset !== destination)
                    travel.start()
                else
                    sunset = destination
            }
            NumberAnimation {
                id: travel
                target: sun
                property: "sunset"
                paused: running && !win.motion
                duration: 1700
                easing.type: Easing.InOutSine
            }
            x: 440 + 7 * sunset
            y: 60 + 23 * sunset
            Image {
                anchors.centerIn: parent
                source: horizon.palettePath + "sun"
                smooth: false
            }
            Image {
                id: rays
                objectName: "sunlight"
                anchors.centerIn: parent
                source: "image://skyline/sunlight"
                rotation: horizon.seconds * 7.5
                opacity: (0.61 + 0.26 * Math.sin(horizon.seconds * Math.PI / 2)) * (1 - 0.52 * sun.sunset)
            }
            Image {
                readonly property real t: horizon.seconds % 6 / 6
                readonly property real angle: Math.PI * (1.09 + 0.82 * t)
                x: 46 * Math.cos(angle) - 8
                y: 46 * Math.sin(angle) - 8
                source: "image://skyline/glint"
                smooth: false
                scale: 1.1 + 0.25 * Math.sin(t * 10 * Math.PI)
                opacity: 0.95 * Math.sin(t * Math.PI)
            }
        }
        Image {
            objectName: "clouds"
            source: horizon.palettePath + "clouds"
            smooth: false
            x: 28 * Math.sin(horizon.seconds * Math.PI / 24)
        }
        Image {
            source: horizon.palettePath + "far"
            smooth: false
        }
    }
}
