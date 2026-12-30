#include "endpoints.h"
#include "desktop.h"
#include "statusnotifier.h"
#include <memory>
#include <cstdio>
#include <QApplication>
#include <QDeadlineTimer>
#include <QLocalServer>
#ifdef Q_OS_WIN
#include <QScopeGuard>
#include <qt_windows.h>
#else
#include <QLockFile>
#endif
#include <QQuickStyle>
#include <QThread>

int main(int argc, char **argv) {
    if (argc == 2 && QByteArrayView(argv[1]) == "--version") {
        std::puts("Resa " RESA_VERSION);
        return 0;
    }
    const bool window = argc == 3 && QByteArrayView(argv[1]) == "--window";
    const bool nativeTray = !window && hasStatusNotifierHost();
    std::unique_ptr<QCoreApplication> application;
    if (nativeTray) {
        application = std::make_unique<QCoreApplication>(argc, argv);
    } else {
        QQuickWindow::setGraphicsApi(QSGRendererInterface::Software);
        QQuickStyle::setStyle("Basic");
        application = std::make_unique<QApplication>(argc, argv);
        QGuiApplication::setDesktopFileName("resa");
    }
    auto &app = *application;
    app.setApplicationName("resa");
    app.setApplicationVersion(RESA_VERSION);
    app.setOrganizationName("clover1417");
    const auto channels = endpoints();
    const bool start = app.arguments().contains("--start") || app.arguments().contains("-start");
    const bool hidden = app.arguments().contains("--hidden") || app.arguments().contains("-hidden");
    if (window)
        return WindowProcess::run(app.arguments()[2], channels.core);
    const QString path = channels.activation;
#ifdef Q_OS_WIN
    // A PID in a stale lock file may already belong to this launch after a restart.
    const auto lock = CreateFileW(reinterpret_cast<LPCWSTR>(channels.lock.utf16()), GENERIC_WRITE, 0,
                                  nullptr, OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    const bool primary = lock != INVALID_HANDLE_VALUE;
    if (!primary && GetLastError() != ERROR_SHARING_VIOLATION)
        qFatal("Cannot open the desktop instance lock");
    const auto release = qScopeGuard([lock] {
        if (lock != INVALID_HANDLE_VALUE)
            CloseHandle(lock);
    });
#else
    QLockFile lock(channels.lock);
    lock.setStaleLockTime(0);
    const bool primary = lock.tryLock();
#endif
    if (!primary) {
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
    Bridge bridge(channels.core, executable("resa-core"));
    WindowProcess windows(bridge);
    const bool tray = nativeTray || QSystemTrayIcon::isSystemTrayAvailable();
    std::unique_ptr<Desktop> desktop;
    if (nativeTray)
        registerStatusNotifier(bridge, windows);
    else
        desktop = std::make_unique<Desktop>(bridge, QSystemTrayIcon::isSystemTrayAvailable,
                                            tray ? &windows : nullptr);
    auto show = [&] {
        if (tray)
            windows.show();
        else
            desktop->show();
    };
    QObject::connect(&instance, &QLocalServer::newConnection, &app, [&] {
        auto peer = instance.nextPendingConnection();
        QObject::connect(peer, &QLocalSocket::disconnected, peer, &QObject::deleteLater);
        auto activate = [&, peer] {
            if (!peer->canReadLine())
                return;
            if (peer->readLine() == "start\n")
                bridge.start();
            show();
            peer->write("ok\n");
            peer->disconnectFromServer();
        };
        QObject::connect(peer, &QLocalSocket::readyRead, peer, activate);
        activate();
    });
    QObject::connect(&bridge, &Bridge::finished, &app, &QCoreApplication::quit);
    if (start)
        bridge.start();
    bridge.connectCore();
    if (!hidden || !tray)
        show();
    return app.exec();
}
