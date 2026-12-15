import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs as Dialogs

Panel {
    id: pictures
    objectName: "pictureSettings"
    property bool pickingOn
    property bool invalid: false
    function choose(file) {
        invalid = !core.readablePicture(file);
        if (invalid)
            return;
        if (pickingOn)
            win.pictureOn = file.toString();
        else
            win.pictureOff = file.toString();
    }
    Dialogs.FileDialog {
        id: picker
        title: win.t(pictures.pickingOn ? "qt.whenOn" : "qt.whenOff")
        nameFilters: ["WebP, GIF, PNG (*.webp *.gif *.png *.WEBP *.GIF *.PNG)"]
        onAccepted: pictures.choose(selectedFile)
    }
    RowLayout {
        Section { text: win.t("qt.picture") }
        Toggle {
            objectName: "showPicture"
            Accessible.name: win.t("qt.picture")
            checked: win.showPicture
            onClicked: win.showPicture = checked
        }
    }
    Note {
        visible: win.showPicture
        text: win.t("qt.pictureHint")
    }
    GridLayout {
        visible: win.showPicture
        Layout.fillWidth: true
        columns: width < 470 ? 1 : 2
        columnSpacing: 14
        rowSpacing: 8
        Repeater {
            model: 2
            Rectangle {
                id: slot
                required property int index
                readonly property bool forOn: index === 0
                readonly property string label: win.t(forOn ? "qt.whenOn" : "qt.whenOff")
                readonly property string chosen: forOn ? win.pictureOn : win.pictureOff
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                implicitHeight: 72
                color: win.bg
                radius: 5
                border.color: win.borderColor
                AbstractButton {
                    id: browse
                    objectName: slot.forOn ? "chooseOn" : "chooseOff"
                    anchors.fill: parent
                    anchors.rightMargin: reset.visible ? reset.width + 8 : 0
                    text: slot.label + ": " + action.text
                    hoverEnabled: true
                    onClicked: {
                        pictures.pickingOn = slot.forOn;
                        picker.open();
                    }
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                    HoverMotion {
                        id: hoverCue
                        active: browse.hovered || browse.visualFocus
                    }
                    background: Rectangle {
                        radius: 5
                        color: win.hover
                        opacity: hoverCue.amount
                        border.color: win.accent
                    }
                    contentItem: RowLayout {
                        spacing: 13
                        Rectangle {
                            Layout.leftMargin: 10
                            implicitWidth: 50
                            implicitHeight: 50
                            color: win.surface
                            radius: 3
                            Image {
                                id: preview
                                anchors.fill: parent
                                source: win.pictureFor(slot.forOn)
                                fillMode: Image.PreserveAspectFit
                                cache: false
                            }
                            Icon {
                                visible: preview.status !== Image.Ready
                                anchors.centerIn: parent
                                name: "plus"
                                size: 21
                                rotation: 90 * hoverCue.travel
                            }
                        }
                        ColumnLayout {
                            spacing: 4
                            Label {
                                text: slot.label
                                color: win.ink
                            }
                            Label {
                                id: action
                                text: win.t(preview.status === Image.Ready ? "qt.changePicture" : "qt.choosePicture")
                                color: win.accent
                                font.pixelSize: 12
                                transform: Translate { x: 3 * hoverCue.travel }
                            }
                        }
                        Item { Layout.fillWidth: true }
                    }
                }
                Btn {
                    id: reset
                    visible: !!slot.chosen
                    symbol: "refresh"
                    ghost: true
                    anchors.right: parent.right
                    anchors.rightMargin: 6
                    anchors.verticalCenter: parent.verticalCenter
                    Accessible.name: win.t("qt.useFolder") + ": " + slot.label
                    ToolTip.visible: hovered || visualFocus
                    ToolTip.text: win.t("qt.useFolder")
                    onClicked: {
                        pictures.invalid = false;
                        if (slot.forOn)
                            win.pictureOn = "";
                        else
                            win.pictureOff = "";
                    }
                }
            }
        }
    }
    Note {
        visible: pictures.invalid && win.showPicture
        text: win.t("qt.invalidPicture")
        color: win.bad
    }
    GridLayout {
        visible: win.showPicture
        Layout.fillWidth: true
        columns: width < 520 ? 2 : 4
        columnSpacing: 14
        rowSpacing: 8
        Label { text: win.t("qt.pictureSize") }
        Select {
            objectName: "pictureSize"
            Layout.fillWidth: true
            Accessible.name: win.t("qt.pictureSize")
            model: ["small", "medium", "large"].map(v => win.t("qt." + v))
            currentIndex: win.pictureSize
            onActivated: index => win.pictureSize = index
        }
        Label { text: win.t("qt.pictureFrame") }
        Select {
            objectName: "frameStyle"
            Layout.fillWidth: true
            Accessible.name: win.t("qt.pictureFrame")
            model: ["printFrame", "darkFrame", "noFrame"].map(v => win.t("qt." + v))
            currentIndex: win.pictureFrame
            onActivated: index => win.pictureFrame = index
        }
    }
    RowLayout {
        visible: win.showPicture
        Layout.fillWidth: true
        Btn {
            text: win.t("qt.folder")
            symbol: "link"
            onClicked: core.openPictures()
        }
        Item { Layout.fillWidth: true }
        Note {
            text: win.t("qt.animatePicture")
            color: win.ink
            horizontalAlignment: Text.AlignRight
        }
        Toggle {
            objectName: "animatePicture"
            Accessible.name: win.t("qt.animatePicture")
            checked: win.animatePicture
            onClicked: win.animatePicture = checked
        }
    }
}
