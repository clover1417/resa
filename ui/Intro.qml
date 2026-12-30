import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: setup
    objectName: "intro"
    property int step: 0
    spacing: 16
    Panorama {
        welcome: true
        Layout.fillWidth: true
        Layout.preferredHeight: setup.height < 610 ? 114 : 164
        Column {
            x: 20
            anchors.verticalCenter: parent.verticalCenter
            spacing: 10
            Image {
                width: 78
                height: 24
                smooth: false
                sourceSize: Qt.size(width * 2, height * 2)
                source: win.dark ? "qrc:/word-dark.svg" : "qrc:/word-light.svg"
            }
            Label {
                width: setup.width * 0.54
                text: win.t(["intro.welcome.title", "intro.filterLists.title", "intro.connect.title"][setup.step])
                color: win.ink
                font.pixelSize: win.wide ? 25 : 21
                font.weight: Font.DemiBold
                wrapMode: Text.Wrap
            }
        }
        Rectangle {
            anchors.bottom: parent.bottom
            height: 3
            width: parent.width * (setup.step + 1) / 3
            color: win.accent
            Behavior on width {
                NumberAnimation {
                    duration: win.motion ? 270 : 0
                    easing.type: Easing.OutCubic
                }
            }
        }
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
            visible: setup.step === 1 && win.managed("lists")
            text: win.managedHint(["lists"])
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
                    Toggle {
                        Accessible.name: modelData.name
                        enabled: !win.managed("lists")
                        checked: modelData.enabled
                        onClicked: core.call("ToggleFilterList", {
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
        Btn {
            text: setup.step === 0 ? win.t("intro.buttons.skip") : win.t("qt.back")
            ghost: true
            onClicked: if (setup.step > 0)
                setup.step--
            else
                core.call("FinishIntro")
        }
        Item {
            Layout.fillWidth: true
        }
        Btn {
            visible: setup.step === 2
            text: win.t("qt.ready")
            onClicked: core.call("FinishIntro")
        }
        Btn {
            objectName: "next"
            text: setup.step === 2 ? win.t("qt.enable") : win.t("intro.buttons.next")
            primary: true
            onClicked: {
                if (setup.step < 2)
                    setup.step++;
                else {
                    core.call("FinishIntro");
                    core.call("StartProxy");
                }
            }
        }
    }
}
