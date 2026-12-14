import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Flow {
    Layout.fillWidth: true
    spacing: 4
    Repeater {
        model: [[win.t("settings.about.docs"), "https://docs.irbis.sh/docs/zen/"], [win.t("settings.about.changelog"), "https://github.com/irbis-sh/zen-desktop/blob/master/CHANGELOG.md"], ["GitHub", "https://github.com/irbis-sh/zen-desktop"], ["Bluesky", "https://bsky.app/profile/irbis.sh"], ["Reddit", "https://www.reddit.com/r/IrbisZen/"], ["Discord", "https://discord.gg/zGeQVatAUm"], [win.t("donate"), "https://opencollective.com/irbis-sh"]]
        Button {
            required property var modelData
            flat: true
            text: modelData[0]
            onClicked: Qt.openUrlExternally(modelData[1])
        }
    }
}
