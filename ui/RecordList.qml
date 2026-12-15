import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Resa 1.0

ListView {
    id: view
    required property var rows
    required property string identity
    Layout.fillWidth: true
    Layout.fillHeight: true
    clip: true
    spacing: 0
    currentIndex: -1
    model: Records {}
    ScrollBar.vertical: ScrollBar {}
    add: Transition {
        enabled: win.motion && view.atYBeginning
        NumberAnimation {
            property: "opacity"
            from: 0
            to: 1
            easing.type: Easing.OutSine
            duration: 215
        }
        NumberAnimation {
            property: "x"
            from: -15
            to: 0
            duration: 245
            easing.type: Easing.OutCubic
        }
    }
    displaced: Transition {
        enabled: win.motion && view.atYBeginning
        NumberAnimation {
            property: "y"
            duration: 225
            easing.type: Easing.OutCubic
        }
    }

    function reconcile() {
        if (!identity || !rows)
            return;
        const first = atYBeginning ? -1 : indexAt(1, contentY + spacing);
        const anchor = first < 0 ? null : itemAtIndex(first);
        const key = anchor ? model.get(first)[identity] : undefined;
        const offset = anchor ? contentY - anchor.y : 0;
        model.refresh(rows, identity);
        forceLayout();
        if (first < 0) {
            positionViewAtBeginning();
        } else if (anchor) {
            const next = rows.findIndex(row => row[identity] === key);
            if (next >= 0) {
                positionViewAtIndex(next, ListView.Beginning);
                contentY += offset;
                returnToBounds();
            }
        }
    }
    onRowsChanged: reconcile()
    onIdentityChanged: reconcile()
}
