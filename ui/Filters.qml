import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs as Dialogs

ColumnLayout {
    id: lists
    objectName: "filters"
    spacing: 12
    property var selected: ({})
    function openAdd() {
        add.open();
    }
    readonly property var order: ["custom", "general", "ads", "privacy", "malware", "digitalWellbeing", "regional"]
    RowLayout {
        Layout.fillWidth: true
        Field {
            id: find
            objectName: "listSearch"
            Layout.fillWidth: true
            Layout.minimumWidth: 80
            placeholderText: win.t("qt.find")
        }
        Btn {
            objectName: "newList"
            text: win.t("qt.add")
            symbol: "plus"
            onClicked: add.open()
        }
        Btn {
            symbol: "more"
            Accessible.name: win.t("filterLists.more")
            onClicked: files.open()
            Menu {
                id: files
                y: parent.height
                MenuItem {
                    text: win.t("importFilterList.import")
                    onTriggered: load.open()
                }
                MenuItem {
                    text: win.t("exportFilterList.export")
                    onTriggered: save.open()
                }
            }
        }
    }
    RecordList {
        id: view
        spacing: 7
        objectName: "lists"
        identity: "url"
        Layout.bottomMargin: win.wide ? 14 : 0
        rows: (win.cfg.lists || []).filter(l => (l.name + " " + l.url).toLowerCase().includes(find.text.toLowerCase())).sort((a, b) => lists.order.indexOf(a.type) - lists.order.indexOf(b.type))
        Note {
            anchors.centerIn: parent
            width: parent.width - 32
            horizontalAlignment: Text.AlignHCenter
            visible: !view.count
            text: win.t("qt.noLists")
        }
        delegate: ColumnLayout {
            id: listRow
            required property int index
            required property var record
            width: ListView.view.width - 14
            spacing: 6
            RowLayout {
                visible: listRow.index === 0 || view.rows[listRow.index - 1]?.type !== listRow.record.type
                Layout.topMargin: 6
                Layout.bottomMargin: 2
                Section {
                    text: win.t("filterTypes." + listRow.record.type)
                }
                Btn {
                    visible: listRow.record.type === "digitalWellbeing"
                    text: win.t("filterLists.whatIsThis")
                    ghost: true
                    onClicked: Qt.openUrlExternally("https://github.com/irbis-sh/filter-lists/blob/master/no-doomscroll/readme.md")
                }
            }
            Panel {
                inset: win.wide ? 9 : 7
                highlightOnHover: true
                RowLayout {
                    Toggle {
                        objectName: "toggleList"
                        Accessible.name: listRow.record.name
                        checked: listRow.record.enabled
                        onClicked: core.call("ToggleFilterList", {
                            url: listRow.record.url,
                            enabled: checked
                        })
                    }
                    ColumnLayout {
                        spacing: 2
                        Note {
                            color: win.ink
                            text: listRow.record.name
                            font.weight: Font.Medium
                        }
                        Note {
                            text: core.host(listRow.record.url) + (listRow.record.trusted ? "   ·   " + win.t("filterLists.trusted") : "")
                            font.pixelSize: 12
                        }
                    }
                    Btn {
                        ghost: true
                        symbol: "more"
                        Accessible.name: win.t("filterLists.more")
                        onClicked: {
                            lists.selected = listRow.record;
                            actions.popup(this, 0, height);
                        }
                    }
                }
            }
        }
    }
    Menu {
        id: actions
        MenuItem {
            text: win.t("filterLists.copy")
            onTriggered: {
                core.copy(lists.selected.url);
                win.showMessage(win.t("filterLists.copied"), false);
            }
        }
        MenuItem {
            text: win.t("filterLists.goTo")
            onTriggered: Qt.openUrlExternally(lists.selected.url)
        }
        MenuItem {
            text: win.t("filterLists.delete")
            onTriggered: remove.open()
        }
    }
    Dialog {
        id: remove
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(420, win.width - 40)
        modal: true
        title: win.t("qt.confirmDelete")
        contentItem: Note {
            text: lists.selected.name || ""
        }
        standardButtons: Dialog.Yes | Dialog.No
        onAccepted: core.call("RemoveFilterList", {
            url: lists.selected.url
        })
    }
    Dialog {
        id: add
        objectName: "addDialog"
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(510, win.width - 40)
        modal: true
        title: win.t("createFilterList.addList")
        onOpened: urlInput.forceActiveFocus()
        contentItem: ColumnLayout {
            spacing: 10
            TextField {
                id: urlInput
                objectName: "listUrl"
                Layout.fillWidth: true
                placeholderText: "https://example.org/list.txt"
                Accessible.name: "URL"
            }
            TextField {
                id: name
                Layout.fillWidth: true
                placeholderText: win.t("qt.name")
            }
            Check {
                id: trust
                text: win.t("filterLists.trusted")
            }
            Note {
                text: win.t("createFilterList.trustedListsWarning").replace(/<[^>]*>/g, "")
            }
        }
        footer: DialogButtonBox {
            Btn {
                primary: true
                objectName: "submitList"
                enabled: /^https?:\/\/[^\s/]+/i.test(urlInput.text)
                text: win.t("qt.add")
                onClicked: {
                    win.set("AddFilterList", {
                        name: name.text.trim(),
                        url: urlInput.text.trim(),
                        trusted: trust.checked
                    });
                    urlInput.clear();
                    name.clear();
                    trust.checked = false;
                    add.close();
                }
            }
            Btn {
                text: win.t("settings.caKeyStorage.cancel")
                onClicked: add.close()
            }
        }
    }
    Dialogs.FileDialog {
        id: load
        nameFilters: ["JSON (*.json)"]
        onAccepted: core.call("ImportCustomFilterLists", {
            path: core.filePath(selectedFile)
        })
    }
    Dialogs.FileDialog {
        id: save
        fileMode: Dialogs.FileDialog.SaveFile
        nameFilters: ["JSON (*.json)"]
        defaultSuffix: "json"
        onAccepted: core.call("ExportCustomFilterLists", {
            path: core.filePath(selectedFile)
        })
    }
}
