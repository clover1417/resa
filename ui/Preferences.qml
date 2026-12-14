import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Panel {
    Section {
        text: win.t("settings.sections.app")
    }
    GridLayout {
        Layout.fillWidth: true
        columns: 2
        columnSpacing: 14
        rowSpacing: 10
        Label {
            text: win.t("settings.language.label")
        }
        ComboBox {
            objectName: "language"
            Layout.fillWidth: true
            Layout.maximumWidth: 360
            model: zen.labels
            currentIndex: zen.languages.indexOf(zen.locale)
            onActivated: index => win.set("SetLocale", zen.languages[index])
        }
        Label {
            text: win.t("settings.theme.chooseTheme")
        }
        ComboBox {
            objectName: "theme"
            Layout.fillWidth: true
            Layout.maximumWidth: 360
            property var values: ["system", "light", "dark"]
            model: values.map(v => win.t("settings.theme." + v))
            currentIndex: Math.max(0, values.indexOf(win.cfg.theme))
            onActivated: index => win.set("SetTheme", values[index])
        }
    }
    RowLayout {
        ColumnLayout {
            spacing: 3
            Note {
                text: win.t("autoStartSwitch.label")
                color: win.ink
                font.weight: Font.DemiBold
            }
            Note {
                text: win.t("autoStartSwitch.description")
            }
        }
        Switch {
            objectName: "autostart"
            Accessible.name: win.t("autoStartSwitch.label")
            checked: !!win.cfg.autostart
            onClicked: win.set("SetAutostart", checked)
        }
    }
}
