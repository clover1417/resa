#include "desktop.h"
#include <KIconTheme>
#include <QApplication>
#include <QDeadlineTimer>
#include <QLocalServer>
#include <QLockFile>
#include <QQuickStyle>
#include <QThread>

int main(int argc, char **argv) {
    KIconTheme::initTheme();
    QQuickStyle::setStyle("org.kde.desktop");
    QApplication app(argc, argv);
    app.setApplicationName("zen-qt");
    app.setDesktopFileName("zen-qt");
    const QString runtime = qEnvironmentVariable("XDG_RUNTIME_DIR");
    if (!runtime.startsWith('/'))
        qFatal("XDG_RUNTIME_DIR must be set");
    const bool start = app.arguments().contains("--start") || app.arguments().contains("-start");
    const bool hidden = app.arguments().contains("--hidden") || app.arguments().contains("-hidden");
    const QString path = runtime + "/zen-qt-ui.sock";
    QLockFile lock(path + ".lock");
    lock.setStaleLockTime(0);
    if (!lock.tryLock()) {
        QLocalSocket peer;
        // The first instance takes the lock just before it starts listening.
        QDeadlineTimer deadline(2000);
        while (true) {
            peer.connectToServer(path);
            if (peer.waitForConnected(deadline.remainingTime()))
                break;
            if (deadline.hasExpired())
                return 1;
            QThread::msleep(20);
        }
        peer.write(start ? "start\n" : "show\n");
        peer.flush();
        return peer.waitForReadyRead(3000) ? 0 : 1;
    }
    QLocalServer instance;
    instance.setSocketOptions(QLocalServer::UserAccessOption);
    QLocalServer::removeServer(path);
    if (!instance.listen(path))
        qFatal("Cannot listen for another launch");
    Bridge bridge(runtime + "/zen-qt.sock", app.applicationDirPath() + "/zen-core");
    Desktop desktop(bridge);
    QObject::connect(&instance, &QLocalServer::newConnection, &app, [&] {
        auto peer = instance.nextPendingConnection();
        QObject::connect(peer, &QLocalSocket::disconnected, peer, &QObject::deleteLater);
        auto activate = [&, peer] {
            if (!peer->canReadLine())
                return;
            if (peer->readLine() == "start\n")
                bridge.start();
            desktop.show();
            peer->write("ok\n");
            peer->disconnectFromServer();
        };
        QObject::connect(peer, &QLocalSocket::readyRead, peer, activate);
        activate();
    });
    QObject::connect(&bridge, &Bridge::finished, &app, &QApplication::quit);
    if (start)
        bridge.start();
    bridge.connectCore();
    if (!hidden || !QSystemTrayIcon::isSystemTrayAvailable())
        desktop.show();
    return app.exec();
}
