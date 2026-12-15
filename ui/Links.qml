import QtQuick
import QtQuick.Layouts

RowLayout {
    Layout.fillWidth: true
    Btn {
        ghost: true
        symbol: "logs"
        text: win.t("settings.about.docs")
        onClicked: win.guide()
    }
    Btn {
        ghost: true
        symbol: "rules"
        text: win.t("rules.help")
        onClicked: win.guide(true)
    }
}
