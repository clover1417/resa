#pragma once
#include "bridge.h"
#include <QLocalServer>
#include <QPointer>

// The tray owns core recovery. Each window is an independent RPC client,
// exiting on close so Qt Quick, font caches and image decoders go with it.
class WindowProcess : public QObject {
    Q_OBJECT
public:
    explicit WindowProcess(Bridge &bridge);
    void show();
    void close();
    void quit();

    bool running() const { return child.state() != QProcess::NotRunning; }

    bool isReady() const { return ready; }

    static int run(const QString &server, const QString &corePath);

private:
    void sendState();
    Bridge &bridge;
    QLocalServer control;
    QPointer<QLocalSocket> peer;
    QProcess child;
    bool ready = false, quitting = false, closing = false, reopen = false;
};
