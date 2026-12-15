import QtQuick

Item {
    id: photo
    objectName: "pictureFrame"
    required property real extent
    readonly property bool paperPrint: win.pictureFrame === 0
    readonly property bool framed: win.pictureFrame !== 2
    readonly property real edge: !framed ? 0 : paperPrint ? 0.046 : 0.028
    readonly property real side: Math.round(extent * ([0.72, 1, 1.15][win.pictureSize] || 1))
    readonly property real ratio: picture.implicitWidth / Math.max(1, picture.implicitHeight)
    readonly property int margin: Math.round(edge * side)
    readonly property int foot: paperPrint ? Math.round(side * 0.14) : 0
    readonly property real fit: side - margin * 2
    visible: picture.status === Image.Ready
    width: Math.round(fit * Math.min(1, ratio)) + margin * 2
    height: Math.round(fit / Math.max(1, ratio)) + margin * 2 + foot
    rotation: paperPrint ? 3.5 * (1 - hover.travel) : 0
    scale: 1 + 0.035 * hover.travel
    HoverHandler { id: pointer }
    HoverMotion {
        id: hover
        active: pointer.hovered
    }
    Rectangle {
        visible: photo.framed
        x: 2
        y: 4 + 3 * hover.travel
        width: parent.width
        height: parent.height
        radius: 3
        color: "#66080818"
    }
    Rectangle {
        visible: photo.framed
        anchors.fill: parent
        radius: 2
        color: photo.paperPrint ? "#fff1d4" : "#18192a"
        border.color: photo.paperPrint ? "#ffe2ae" : "#777186"
        Grain { opacity: 0.68 }
    }
    AnimatedImage {
        id: picture
        objectName: "overviewPicture"
        x: photo.margin
        y: photo.margin
        width: parent.width - 2 * photo.margin
        height: parent.height - 2 * photo.margin - photo.foot
        source: win.showPicture ? win.pictureFor(win.running) : ""
        fillMode: Image.PreserveAspectFit
        cache: false
        paused: !win.motion || !win.animatePicture
        onStatusChanged: if (status === Image.Ready && win.motion)
            reveal.restart()
    }
    NumberAnimation on opacity {
        id: reveal
        running: false
        from: 0.45
        to: 1
        duration: 310
        easing.type: Easing.OutCubic
    }
    Rectangle {
        visible: photo.paperPrint && photo.width > 50
        anchors.horizontalCenter: parent.horizontalCenter
        width: photo.width * 0.43
        height: Math.max(9, photo.side * 0.105)
        y: -height / 2
        rotation: -8
        color: "#f4ffbc62"
        Repeater {
            model: 6
            Rectangle {
                required property int index
                width: parent.width / 16
                height: parent.height
                x: (index + 0.25) * parent.width / 6
                rotation: 15
                color: "#68fff2be"
            }
        }
        Grain { opacity: 0.62 }
    }
    Row {
        visible: photo.paperPrint && photo.width > 45
        x: photo.margin
        y: photo.height - (photo.margin + photo.foot + height) / 2
        spacing: 2
        Repeater {
            model: ["#ffb05a", "#f5784a", "#cc4758"]
            Rectangle {
                required property string modelData
                width: Math.round(photo.width * 0.07)
                height: Math.max(2, Math.round(photo.foot * 0.19))
                color: modelData
            }
        }
    }
    Item {
        visible: photo.paperPrint && photo.width > 45
        width: photo.foot
        height: width
        x: photo.width - width - photo.margin
        y: photo.height - height - photo.margin / 2
        rotation: -9
        Repeater {
            model: 5
            Item {
                required property int index
                anchors.fill: parent
                rotation: index * 72
                Rectangle {
                    anchors.horizontalCenter: parent.horizontalCenter
                    width: parent.width * 0.32
                    height: parent.height * 0.44
                    radius: width / 2
                    color: "#d75252"
                }
            }
        }
    }
}
