import QtQuick

Item {
    id: sky
    clip: true
    property bool welcome: false
    readonly property bool moving: win.motion && (win.running || welcome)
    readonly property bool resting: win.stopped && !welcome
    readonly property bool ambient: moving || (resting && win.motion)
    readonly property real unit: Math.max(height / 144, Math.min(width / 640, height / 126))
    readonly property real unitX: Math.max(unit, width / 640)
    readonly property real aim: moving && pointer.hovered ? 2 * pointer.point.position.x / width - 1 : 0
    property real pan: aim
    Behavior on pan {
        enabled: win.motion
        SmoothedAnimation {
            velocity: 4.5
            duration: 430
        }
    }
    readonly property string style: "image://skyline/" + (win.dark ? "night/" : "day/")
    readonly property int blocks: win.stateInfo.blocked || 0
    property bool initialized: false
    Component.onCompleted: initialized = true
    onBlocksChanged: if (initialized && moving && !welcome && blocks > 0 && !flare.running)
        flare.start()
    HoverHandler {
        id: pointer
    }
    Item {
        id: scene
        width: sky.unitX * 640
        height: sky.unit * 144
        x: Math.round((sky.width - width) * 0.744)
        y: Math.round((sky.height - height) * 0.74)
        Horizon {
            width: parent.width + 8
            height: parent.height
            x: -4 + sky.pan * 3
            palettePath: sky.style
            ambient: sky.ambient
            resting: sky.resting
        }
        Item {
            id: flock
            visible: !win.dark
            property real flight: 0
            x: (654 - flight * 430) * sky.unitX
            y: (34 + 12 * Math.sin(7 * flight)) * sky.unit
            NumberAnimation on flight {
                running: true
                paused: running && (win.dark || !sky.ambient)
                from: 0
                to: 1
                duration: 16700
                loops: Animation.Infinite
            }
            Repeater {
                model: [[0, 0], [14, -6], [24, -9], [19, 6], [34, 12]]
                Item {
                    id: bird
                    required property int index
                    required property var modelData
                    x: modelData[0] * sky.unit
                    y: Math.round(sky.unit * (modelData[1] + 2 * Math.sin(18 * flock.flight + index)))
                    readonly property int wing: Math.round(Math.sin(flock.flight * 136 + index * 1.6))
                    Repeater {
                        model: 5
                        Rectangle {
                            required property int index
                            x: Math.floor(index * sky.unit)
                            y: Math.floor(bird.wing * Math.abs(index - 2) * sky.unit)
                            width: Math.ceil(sky.unit)
                            height: width
                            color: "#465780"
                        }
                    }
                }
            }
        }
        Image {
            id: train
            objectName: "train"
            source: "image://skyline/night/train"
            width: sky.unitX * 180
            height: sky.unit * 8
            y: Math.round(sky.unit * 116)
            smooth: false
            readonly property int platform: 318
            property real distance: 0
            x: ((distance + platform + 180) % 820 - 180) * sky.unitX
            opacity: sky.resting ? 0 : 1
            Behavior on opacity {
                NumberAnimation { duration: win.motion ? 240 : 0 }
            }
            NumberAnimation on distance {
                running: !sky.resting
                paused: running && !sky.moving
                loops: Animation.Infinite
                from: 0
                to: 820
                duration: 10900
            }
        }
        Image {
            id: parked
            objectName: "parkedTrain"
            source: "image://skyline/night/train"
            smooth: false
            x: train.platform * sky.unitX
            y: train.y
            width: train.width
            height: train.height
            opacity: sky.resting ? 1 : 0
            Behavior on opacity {
                NumberAnimation { duration: win.motion ? 380 : 0 }
            }
            Rectangle {
                anchors.fill: parent
                color: "#66212345"
            }
            Rectangle {
                x: Math.round(174 * sky.unitX)
                y: Math.round(2 * sky.unit)
                width: 3 * sky.unitX
                height: 2 * sky.unit
                color: "#fff0ac"
                opacity: 0.6 + 0.4 * Math.sin(6.28 * sleepTrail.phase)
            }
        }
        Image {
            source: sky.style + "near"
            width: parent.width + 18
            height: parent.height
            smooth: false
            x: -9 - sky.pan * 8
        }
        Image {
            width: parent.width + 30
            height: parent.height
            source: sky.style + "blossoms"
            smooth: false
            x: -15 - sky.pan * 14
        }
        Repeater {
            model: 13
            Item {
                id: petal
                required property int index
                property real phase: 0
                readonly property real t: (phase + index * 0.618) % 1
                readonly property real gust: Math.sin(10 * t + index) * 18
                x: (570 + index % 4 * 18 - (180 + index % 5 * 49) * t + gust) * sky.unitX - sky.pan * (12 + index)
                y: (144 * t + 6 * Math.sin(17 * t + index)) * sky.unit
                opacity: Math.min(1, t * 8, (1 - t) * 6)
                rotation: 360 * t + gust * 3
                scale: 0.55 + index % 3 * 0.23
                Rectangle {
                    width: 8
                    height: 1.25 + 2 * Math.abs(Math.sin(14 * petal.t + petal.index))
                    radius: 1.5
                    color: petal.index % 3 ? "#ff9581" : "#ffe4bd"
                }
                NumberAnimation on phase {
                    running: true
                    paused: running && !sky.ambient
                    from: 0
                    to: 1
                    loops: Animation.Infinite
                    duration: 6300 + (index % 5) * 1090
                }
            }
        }
        Rectangle {
            x: Math.round(405 * sky.unitX + sky.pan * 3) - 1
            y: Math.round(70 * sky.unit) - 1
            width: 4
            height: 4
            radius: 2
            color: "#ff7669"
            Rectangle {
                id: ring
                visible: sky.moving
                anchors.centerIn: parent
                width: 30
                height: 30
                radius: 15
                color: "transparent"
                border.color: win.accent
                opacity: 0
                ParallelAnimation {
                    id: flare
                    paused: running && !sky.moving
                    NumberAnimation {
                        target: ring
                        property: "scale"
                        from: 0.2
                        to: 2.4
                        duration: 840
                        easing.type: Easing.OutCubic
                    }
                    NumberAnimation {
                        target: ring
                        property: "opacity"
                        from: 1
                        to: 0
                        duration: 840
                    }
                }
            }
        }
    }

    Rectangle {
        anchors.fill: parent
        color: win.dark ? "#101126" : "#e1dccf"
        opacity: win.running || welcome ? 0 : 0.42
        Behavior on opacity {
            NumberAnimation {
                duration: win.motion ? 540 : 0
            }
        }
    }
    Rectangle {
        anchors.fill: parent
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop {
                position: 0
                color: win.dark ? "#14152e" : "#fbf2dd"
            }
            GradientStop {
                position: 0.23
                color: win.dark ? "#ea15162e" : "#eafbf2dd"
            }
            GradientStop {
                position: sky.width < 720 ? 0.63 : 0.49
                color: win.dark ? "#9915162e" : "#a6fbf2dd"
            }
            GradientStop {
                position: sky.width < 720 ? 0.84 : 0.65
                color: win.dark ? "#0015162e" : "#00fbf2dd"
            }
        }
    }
    Item {
        id: sleepTrail
        objectName: "sleepTrail"
        x: Math.min(sky.width * 0.726, scene.x + parked.x + 162 * sky.unitX)
        y: scene.y + parked.y - 5
        opacity: sky.resting ? 1 : 0
        Behavior on opacity {
            NumberAnimation { duration: win.motion ? 320 : 0 }
        }
        property real phase: 0
        NumberAnimation on phase {
            from: 0
            to: 1
            duration: 3950
            loops: Animation.Infinite
            running: true
            paused: running && !(sky.resting && win.motion)
        }
        Repeater {
            model: 3
            Text {
                required property int index
                readonly property real t: (sleepTrail.phase + (index + 0.5) / 3) % 1
                x: (14 * t + Math.sin(7 * t) * 3) * sky.unit
                y: -(6 + 37 * t) * sky.unit
                opacity: Math.min(1, t * 6, (1 - t) * 4)
                text: "Z"
                font.family: win.pixel
                font.pixelSize: Math.round(13 * sky.unit)
                scale: 0.45 + t * 0.78
                color: win.dark ? "#fff0c7" : "#333256"
                style: Text.Raised
                styleColor: win.dark ? "#462845" : "#ffefcc"
            }
        }
    }
    Grain {
        opacity: 0.54
    }
}
