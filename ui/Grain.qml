import QtQuick

Image {
    anchors.fill: parent
    source: "image://skyline/paper"
    fillMode: Image.Tile
    smooth: false
    opacity: win.dark ? 0.31 : 0.36
}
