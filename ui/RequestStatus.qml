import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

RowLayout {
    id: status
    required property string kind
    readonly property color mark: kind === "block" ? win.bad : kind === "allow" ? win.good : kind === "redirect" ? win.warn : win.lilac
    spacing: 8
    Icon {
        name: status.kind === "block" ? "ban" : status.kind === "allow" ? "check" : status.kind === "redirect" ? "redirect" : "arrow"
        color: status.mark
        size: 14
    }
    Label {
        objectName: "requestResult"
        Layout.fillWidth: true
        color: status.mark
        text: win.t("qt." + status.kind)
        font.pixelSize: 12
        minimumPixelSize: 10
        fontSizeMode: Text.Fit
        font.weight: Font.DemiBold
    }
}
