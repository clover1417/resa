import QtQuick

FocusScope {
    id: stage
    required property Component frame
    required property int route
    property Item current
    property Item outgoing
    readonly property Item item: current?.pageItem ?? null
    readonly property bool busy: transition.running
    property int direction: 1
    property real progress: 1
    readonly property real cut: Math.round(width * progress * progress * (3 - 2 * progress))
    clip: true
    focus: true

    function releasePrevious() {
        if (outgoing) {
            outgoing.visible = false;
            outgoing.destroy();
            outgoing = null;
        }
    }

    function display() {
        if (current && current.number === route)
            return;
        transition.stop();
        releasePrevious();
        outgoing = current;
        const animate = win.motion && outgoing && outgoing.number >= 0 && route >= 0;
        if (animate)
            direction = route > outgoing.number ? 1 : -1;
        progress = animate ? 0 : 1;
        current = frame.createObject(stage, {
            number: route
        });
        if (animate)
            transition.start();
        else
            releasePrevious();
    }
    onRouteChanged: if (current)
        display()
    Component.onCompleted: display()
    NumberAnimation {
        id: transition
        target: stage
        property: "progress"
        to: 1
        duration: 320
        onFinished: stage.releasePrevious()
    }
    Connections {
        target: win
        function onMotionChanged() {
            if (!win.motion && transition.running) {
                transition.complete();
                stage.releasePrevious();
            }
        }
    }
}
