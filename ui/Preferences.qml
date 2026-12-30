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
        Select {
            objectName: "language"
            Accessible.name: win.t("settings.language.label")
            Layout.fillWidth: true
            Layout.maximumWidth: 360
            model: core.labels
            currentIndex: core.languages.indexOf(core.locale)
            onActivated: index => win.set("SetLocale", core.languages[index])
        }
        Label {
            text: win.t("settings.theme.chooseTheme")
        }
        Select {
            objectName: "theme"
            Accessible.name: win.t("settings.theme.chooseTheme")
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
        Toggle {
            objectName: "autostart"
            Accessible.name: win.t("autoStartSwitch.label")
            checked: !!win.cfg.autostart
            onClicked: win.set("SetAutostart", checked)
        }
    }
    RowLayout {
        Note {
            text: win.t("qt.reduce")
            color: win.ink
            font.weight: Font.DemiBold
        }
        Toggle {
            objectName: "reduceMotion"
            Accessible.name: win.t("qt.reduce")
            checked: win.reduceMotion
            onClicked: win.reduceMotion = checked
        }
    }
}
