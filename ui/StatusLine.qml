import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Rectangle {
    implicitHeight: 36
    color: win.chrome
    Grain {}
    Rectangle {
        width: parent.width
        height: 1
        color: win.borderColor
    }
    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: win.margin
        anchors.rightMargin: win.margin - 8
        spacing: 10
        Rectangle {
            width: 7
            height: 7
            radius: 4
            color: win.running ? win.good : win.stopped ? win.bad : win.warn
        }
        Label {
            text: win.page === 0 ? "resa-core" : win.t(core.connected ? "qt." + (win.stateInfo.state || "off") : "qt.connecting")
            font.family: win.page === 0 ? win.pixel : win.mono
            font.pixelSize: 11
            color: win.muted
        }
        Label {
            visible: win.wide
            text: win.cfg.version || ""
            font.family: win.pixel
            font.pixelSize: 11
            color: win.faint
        }
        Item {
            Layout.fillWidth: true
        }
        Btn {
            visible: win.width >= 690 || win.page === 0
            ghost: true
            symbol: "globe"
            text: win.dns === "active" ? "DNS  /  " + (win.cfg.dns?.server || "").toUpperCase() : win.t("dnsSettings.label")
            ToolTip.visible: hovered
            ToolTip.text: win.dnsText()
            onClicked: win.dnsSettings()
        }
        Btn {
            ghost: true
            symbol: "quit"
            text: win.t("qt.quit")
            onClicked: core.quit()
        }
    }
}
