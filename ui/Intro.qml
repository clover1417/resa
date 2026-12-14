import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as K

ColumnLayout {
    id: setup
    objectName: "intro"
    property int step: 0
    spacing: 16
    RowLayout {
        K.Icon {
            width: 36
            height: 36
            source: "qrc:/logo.svg"
            isMask: true
            color: win.accent
        }
        Section {
            text: win.t(["intro.welcome.title", "intro.filterLists.title", "intro.connect.title"][setup.step])
        }
        Label {
            text: (setup.step + 1) + " / 3"
            color: win.muted
        }
    }
    ProgressBar {
        Layout.fillWidth: true
        from: 0
        to: 3
        value: setup.step + 1
    }
    ScrollColumn {
        Layout.fillWidth: true
        Layout.fillHeight: true
        Note {
            visible: setup.step === 0
            text: win.t("qt.setupHint")
        }
        Preferences {
            visible: setup.step === 0
        }
        Note {
            visible: setup.step === 1
            text: win.t("intro.filterLists.description").replace(/<[^>]*>/g, "")
        }
        Note {
            visible: setup.step === 1 && (win.cfg.regional || []).length > 0
            text: win.t("intro.filterLists.recommendation")
        }
        Repeater {
            model: setup.step === 1 ? (win.cfg.regional || []) : []
            Panel {
                required property var modelData
                RowLayout {
                    Note {
                        text: modelData.name
                        color: win.ink
                    }
                    Switch {
                        Accessible.name: modelData.name
                        checked: modelData.enabled
                        onClicked: zen.call("ToggleFilterList", {
                            url: modelData.url,
                            enabled: checked
                        })
                    }
                }
            }
        }
        Panel {
            visible: setup.step === 1
            Section {
                text: win.t("qt.lists")
            }
            Note {
                text: (win.cfg.lists || []).filter(l => l.enabled).map(l => l.name).join(", ")
            }
        }
        Panel {
            visible: setup.step === 2
            Section {
                text: win.t("qt.certificate")
            }
            Note {
                text: win.t("qt.ca")
            }
            Links {}
        }
    }
    RowLayout {
        Button {
            text: setup.step === 0 ? win.t("intro.buttons.skip") : win.t("qt.back")
            flat: true
            onClicked: if (setup.step > 0)
                setup.step--
            else
                zen.call("FinishIntro")
        }
        Item {
            Layout.fillWidth: true
        }
        Button {
            visible: setup.step === 2
            text: win.t("qt.ready")
            onClicked: zen.call("FinishIntro")
        }
        Button {
            objectName: "next"
            text: setup.step === 2 ? win.t("startStopButton.start") : win.t("intro.buttons.next")
            highlighted: true
            onClicked: {
                if (setup.step < 2)
                    setup.step++;
                else {
                    zen.call("FinishIntro");
                    zen.call("StartProxy");
                }
            }
        }
    }
}
