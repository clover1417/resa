import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs as Dialogs
import org.kde.kirigami as K

ColumnLayout {
    id: lists
    objectName: "filters"
    spacing: 12
    property var selected: ({})
    readonly property var order: ["custom", "general", "ads", "privacy", "malware", "digitalWellbeing", "regional"]
    RowLayout {
        Layout.fillWidth: true
        K.SearchField {
            id: find
            objectName: "listSearch"
            Layout.fillWidth: true
            Layout.minimumWidth: 80
            placeholderText: win.t("qt.find")
        }
        Button {
            objectName: "newList"
            text: win.t("qt.add")
            icon.name: "list-add"
            onClicked: add.open()
        }
        ToolButton {
            icon.name: "overflow-menu"
            Accessible.name: win.t("filterLists.more")
            onClicked: files.open()
            Menu {
                id: files
                y: parent.height
                MenuItem {
                    text: win.t("importFilterList.import")
                    icon.name: "document-import"
                    onTriggered: load.open()
                }
                MenuItem {
                    text: win.t("exportFilterList.export")
                    icon.name: "document-export"
                    onTriggered: save.open()
                }
            }
        }
    }
    RecordList {
        id: view
        objectName: "lists"
        identity: "url"
        rows: (win.cfg.lists || []).filter(l => (l.name + " " + l.url).toLowerCase().includes(find.text.toLowerCase())).sort((a, b) => lists.order.indexOf(a.type) - lists.order.indexOf(b.type))
        K.PlaceholderMessage {
            anchors.centerIn: parent
            visible: !view.count
            text: win.t("qt.noLists")
            icon.name: "view-filter"
        }
        delegate: ColumnLayout {
            id: listRow
            required property int index
            required property var modelData
            width: ListView.view.width - 14
            spacing: 6
            RowLayout {
                visible: listRow.index === 0 || view.model[listRow.index - 1]?.type !== listRow.modelData.type
                Layout.topMargin: 6
                Layout.bottomMargin: 2
                Section {
                    text: win.t("filterTypes." + listRow.modelData.type)
                }
                Button {
                    visible: listRow.modelData.type === "digitalWellbeing"
                    text: win.t("filterLists.whatIsThis")
                    flat: true
                    onClicked: Qt.openUrlExternally("https://github.com/irbis-sh/filter-lists/blob/master/no-doomscroll/readme.md")
                }
            }
            Panel {
                inset: win.wide ? 9 : 7
                RowLayout {
                    Switch {
                        objectName: "toggleList"
                        Accessible.name: listRow.modelData.name
                        checked: listRow.modelData.enabled
                        onClicked: zen.call("ToggleFilterList", {
                            url: listRow.modelData.url,
                            enabled: checked
                        })
                    }
                    ColumnLayout {
                        spacing: 2
                        Note {
                            color: win.ink
                            text: listRow.modelData.name
                            font.weight: Font.Medium
                        }
                        Note {
                            text: zen.host(listRow.modelData.url) + (listRow.modelData.trusted ? "   ·   " + win.t("filterLists.trusted") : "")
                            font.pixelSize: 12
                        }
                    }
                    ToolButton {
                        icon.name: "overflow-menu"
                        Accessible.name: win.t("filterLists.more")
                        onClicked: {
                            lists.selected = listRow.modelData;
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
            icon.name: "edit-copy"
            onTriggered: {
                zen.copy(lists.selected.url);
                win.showMessage(win.t("filterLists.copied"), false);
            }
        }
        MenuItem {
            text: win.t("filterLists.goTo")
            icon.name: "document-open"
            onTriggered: Qt.openUrlExternally(lists.selected.url)
        }
        MenuItem {
            text: win.t("filterLists.delete")
            icon.name: "edit-delete"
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
        onAccepted: zen.call("RemoveFilterList", {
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
            CheckBox {
                id: trust
                text: win.t("filterLists.trusted")
            }
            Note {
                text: win.t("createFilterList.trustedListsWarning").replace(/<[^>]*>/g, "")
            }
        }
        footer: DialogButtonBox {
            Button {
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
            Button {
                text: win.t("settings.caKeyStorage.cancel")
                onClicked: add.close()
            }
        }
    }
    Dialogs.FileDialog {
        id: load
        nameFilters: ["JSON (*.json)"]
        onAccepted: zen.call("ImportCustomFilterLists", {
            path: zen.filePath(selectedFile)
        })
    }
    Dialogs.FileDialog {
        id: save
        fileMode: Dialogs.FileDialog.SaveFile
        nameFilters: ["JSON (*.json)"]
        defaultSuffix: "json"
        onAccepted: zen.call("ExportCustomFilterLists", {
            path: zen.filePath(selectedFile)
        })
    }
}
