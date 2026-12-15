import QtQuick

QtObject {
    id: motion
    required property bool active
    property real amount: active ? 1 : 0
    readonly property real travel: win.motion ? amount : 0
    Behavior on amount {
        enabled: win.motion
        NumberAnimation {
            duration: motion.active ? 260 : 330
            easing.type: Easing.OutCubic
        }
    }
}
