import QtQuick

Item {
    id: line
    property bool vertical: false
    property color ink: win.borderColor
    implicitWidth: 1
    implicitHeight: 1
    Image {
        anchors.fill: parent
        fillMode: Image.Tile
        smooth: false
        source: "data:image/svg+xml," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="' + (line.vertical ? 1 : 7) + '" height="' + (line.vertical ? 7 : 1) + '"><rect width="3" height="3" fill="' + line.ink + '"/></svg>')
    }
}
