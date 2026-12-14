import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ListView {
    required property var rows
    required property string identity
    Layout.fillWidth: true
    Layout.fillHeight: true
    clip: true
    spacing: 6
    ScrollBar.vertical: ScrollBar {}

    // Follow new requests at the top. While inspecting older rows, keep
    // the same item in view across snapshots and filter list toggles.
    onRowsChanged: {
        let index = atYBeginning ? -1 : indexAt(1, contentY + spacing);
        let current = index < 0 ? null : itemAtIndex(index);
        let anchor = current ? model[index][identity] : undefined;
        let offset = current ? contentY - current.y : 0;
        model = rows;
        if (anchor === undefined)
            return;
        let updated = rows.findIndex(row => row[identity] === anchor);
        if (updated >= 0) {
            forceLayout();
            positionViewAtIndex(updated, ListView.Beginning);
            contentY += offset;
            returnToBounds();
        }
    }
}
