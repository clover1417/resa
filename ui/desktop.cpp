#include "desktop.h"
#include <QApplication>
#include <QQmlContext>

Desktop::Desktop(Bridge &b, std::function<bool()> available)
    : bridge(b), trayAvailable(std::move(available)) {
    QApplication::setWindowIcon(QIcon(":/logo.svg"));
    QApplication::setQuitOnLastWindowClosed(false);
    tray.setIcon(QApplication::windowIcon());
    showAction = trayMenu.addAction("", this, &Desktop::show);
    toggleAction = trayMenu.addAction("", &bridge, &Bridge::toggle);
    trayMenu.addSeparator();
    quitAction = trayMenu.addAction("", &bridge, &Bridge::quit);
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
        if (!scene && error && tray.isVisible())
            tray.showMessage("Zen Qt", msg, QSystemTrayIcon::Warning);
    });
    updateTray();
    if (QGuiApplication::platformName() != "offscreen")
        tray.show();
}

void Desktop::updateTray() {
    const QString phase = bridge.status().value("state", "off").toString();
    showAction->setText(bridge.text("qt.show"));
    toggleAction->setText(bridge.text(phase == "off" ? "startStopButton.start" : "startStopButton.stop"));
    toggleAction->setEnabled(bridge.connected() && phase != "stopping");
    const auto status = bridge.connected() ? "qt." + phase : "qt.connecting";
    tray.setToolTip(bridge.startupError().isEmpty() ? "Zen Qt: " + bridge.text(status)
                                                    : bridge.startupError());
    quitAction->setText(bridge.text("qt.quit"));
}

void Desktop::show() {
    if (!engine) {
        engine = new QQmlApplicationEngine(this);
        engine->rootContext()->setContextProperty("zen", &bridge);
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
