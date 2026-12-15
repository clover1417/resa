#include "rulecolors.h"
#include "records.h"
#include "skyline.h"
#include "desktop.h"
#include <QApplication>
#include <QQmlContext>

Desktop::Desktop(Bridge &b, std::function<bool()> available, WindowProcess *host)
    : process(host), bridge(b), trayAvailable(std::move(available)) {
    QApplication::setWindowIcon(QIcon(":/app.svg"));
    QApplication::setQuitOnLastWindowClosed(false);
    if (bridge.isWindowClient())
        return;
    showAction = trayMenu.addAction("", this, &Desktop::show);
    toggleAction = trayMenu.addAction("", &bridge, &Bridge::toggle);
    trayMenu.addSeparator();
    quitAction = trayMenu.addAction("", this, [this] {
        if (process)
            process->quit();
        else
            bridge.quit();
    });
    tray.setContextMenu(&trayMenu);
    connect(&tray, &QSystemTrayIcon::activated, this, [this](auto reason) {
        if (reason == QSystemTrayIcon::Trigger || reason == QSystemTrayIcon::DoubleClick)
            show();
    });
    connect(&bridge, &Bridge::languageChanged, this, &Desktop::updateTray);
    connect(&bridge, &Bridge::connectionChanged, this, [this] {
        updateTray();
        if (!bridge.startupError().isEmpty() && !scene)
            show();
    });
    connect(&bridge, &Bridge::statusChanged, this, &Desktop::updateTray);
    connect(&bridge, &Bridge::message, this, [this](const QString &msg, bool error) {
        if (!scene && (!process || !process->running()) && error && tray.isVisible())
            tray.showMessage("Resa", msg, QSystemTrayIcon::Warning);
    });
    updateTray();
    if (QGuiApplication::platformName() != "offscreen")
        tray.show();
}

void Desktop::updateTray() {
    const QString phase = bridge.status().value("state", "off").toString();
    auto iconState = phase == "on" && bridge.connected() ? QStringLiteral("on") : QStringLiteral("off");
    if (trayState != iconState) {
        trayState = iconState;
        tray.setIcon(QIcon(trayState == "on" ? ":/app.svg" : ":/tray-off.svg"));
    }
    showAction->setText(bridge.text("qt.show"));
    toggleAction->setText(bridge.text(phase == "off" ? "startStopButton.start" : "startStopButton.stop"));
    toggleAction->setEnabled(bridge.connected() && phase != "stopping");
    const auto status = bridge.connected() ? "qt." + phase : "qt.connecting";
    tray.setToolTip(bridge.startupError().isEmpty() ? "Resa: " + bridge.text(status)
                                                    : bridge.startupError());
    quitAction->setText(bridge.text("qt.quit"));
}

void Desktop::show() {
    if (process) {
        process->show();
        return;
    }
    if (!engine) {
        static const auto recordsType = qmlRegisterType<Records>("Resa", 1, 0, "Records");
        Q_UNUSED(recordsType)
        static const auto colors = qmlRegisterType<RuleColors>("Resa", 1, 0, "RuleColors");
        Q_UNUSED(colors)
        engine = new QQmlApplicationEngine(this);
        engine->addImageProvider("skyline", new Skyline);
        engine->rootContext()->setContextProperty("core", &bridge);
        engine->load(QUrl("qrc:/Main.qml"));
        if (engine->rootObjects().isEmpty())
            qFatal("Cannot load Main.qml");
        scene = qobject_cast<QQuickWindow *>(engine->rootObjects().first());
        connect(scene, &QWindow::visibleChanged, this, [this](bool visible) {
            if (visible)
                return;
            bridge.flushRules();
            bridge.watchActivity(false);
            engine->deleteLater();
            engine = nullptr;
            scene = nullptr;
            emit closed();
            if (!trayAvailable())
                bridge.quit();
        });
    }
    scene->showNormal();
    if (QGuiApplication::platformName() != "offscreen") {
        scene->raise();
        scene->requestActivate();
    }
}
