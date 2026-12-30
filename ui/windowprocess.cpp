#include "endpoints.h"
#include "windowprocess.h"
#include "desktop.h"
#include <QApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QUuid>
#include <QStandardPaths>
#include <QDir>
#include <QFileInfo>

WindowProcess::WindowProcess(Bridge &b) : bridge(b) {
    control.setSocketOptions(QLocalServer::UserAccessOption);
    const auto name = "resa-" + QUuid::createUuid().toString(QUuid::Id128);
#ifdef Q_OS_MACOS
    const auto address = QFileInfo(endpoints().core).dir().filePath(name.left(23));
#elif defined(Q_OS_UNIX)
    const auto address =
        QDir(QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation)).filePath(name);
#else
    const auto address = name;
#endif
    if (!control.listen(address))
        qFatal("Cannot create window channel");
    connect(&control, &QLocalServer::newConnection, this, [this] {
        auto client = control.nextPendingConnection();
        if (peer && peer->state() == QLocalSocket::ConnectedState) {
            client->deleteLater();
            return;
        }
        peer = client;
        connect(client, &QLocalSocket::disconnected, client, &QObject::deleteLater);
        auto read = [this, client] {
            while (client->canReadLine()) {
                const auto line = client->readLine().trimmed();
                if (line == "ready")
                    ready = true;
                else if (line == "retry")
                    bridge.retryStartup();
                else if (line == "quit")
                    quitting = true;
                else if (line.startsWith('{')) {
                    const auto msg = QJsonDocument::fromJson(line).object();
                    if (msg.contains("draft")) {
                        bridge.editRules(msg.value("draft").toString());
                        bridge.flushRules();
                    }
                } else if (line == "closing") {
                    closing = true;
                    client->disconnectFromServer();
                }
            }
        };
        connect(client, &QLocalSocket::readyRead, client, read);
        read();
        sendState();
    });
    connect(&bridge, &Bridge::connectionChanged, this, &WindowProcess::sendState);
    connect(&bridge, &Bridge::message, this, [this](const QString &text, bool error) {
        if (peer && peer->state() == QLocalSocket::ConnectedState && !closing) {
            QJsonObject message{{"message", text}, {"error", error}};
            peer->write(QJsonDocument(message).toJson(QJsonDocument::Compact) + '\n');
        }
    });
    child.setProcessChannelMode(QProcess::ForwardedChannels);
    connect(&child, &QProcess::finished, this, [this] {
        ready = closing = false;
        if (quitting)
            bridge.quit();
        else if (reopen)
            show();
    });
    connect(&child, &QProcess::errorOccurred, this, [this](auto error) {
        if (error == QProcess::FailedToStart) {
            closing = false;
            if (quitting)
                bridge.quit();
            else
                emit bridge.message(child.errorString(), true);
        }
    });
}

void WindowProcess::show() {
    if (quitting)
        return;
    if (closing) {
        reopen = true;
        return;
    }
    reopen = false;
    if (running()) {
        if (peer && peer->state() == QLocalSocket::ConnectedState)
            peer->write("show\n");
    } else {
#ifdef Q_OS_LINUX
        const auto program = executable("resa");
#else
        const auto program = QCoreApplication::applicationFilePath();
#endif
        child.start(program, {"--window", control.fullServerName()});
    }
}

void WindowProcess::sendState() {
    if (!peer || peer->state() != QLocalSocket::ConnectedState)
        return;
    if (closing) {
        peer->write("close\n");
        return;
    }
    QJsonObject status{{"error", bridge.startupError()}};
    peer->write(QJsonDocument(status).toJson(QJsonDocument::Compact) + '\n');
}

void WindowProcess::close() {
    if (!running())
        return;
    closing = true;
    sendState();
}

void WindowProcess::quit() {
    quitting = true;
    if (running())
        close();
    else
        bridge.quit();
}

int WindowProcess::run(const QString &server, const QString &corePath) {
    QLocalSocket owner;
    owner.connectToServer(server);
    if (!owner.waitForConnected(3000))
        return 1;
    Bridge bridge(corePath, "");
    bridge.setWindowClient();
    Desktop desktop(bridge, [] { return true; });
    auto receive = [&] {
        while (owner.canReadLine()) {
            auto line = owner.readLine().trimmed();
            if (line == "show")
                desktop.show();
            else if (line == "close") {
                if (auto window = desktop.window())
                    window->close();
            } else {
                const auto msg = QJsonDocument::fromJson(line).object();
                if (msg.contains("message"))
                    emit bridge.message(msg["message"].toString(), msg["error"].toBool());
                else
                    bridge.setOwnerError(msg["error"].toString());
            }
        }
    };
    connect(&owner, &QLocalSocket::readyRead, &desktop, receive);
    connect(&owner, &QLocalSocket::disconnected, qApp, &QApplication::quit);
    connect(&bridge, &Bridge::retryRequested, &owner, [&] { owner.write("retry\n"); });
    connect(&bridge, &Bridge::quitRequested, &owner, [&] {
        owner.write("quit\n");
        desktop.window()->close();
    });
    connect(
        &desktop, &Desktop::closed, &owner,
        [&] {
            // If the core is restarting, let the tray finish saving on reconnect.
            const QString draft = bridge.drain();
            if (!draft.isNull()) {
                QJsonObject deferred{{"draft", draft}};
                owner.write(QJsonDocument(deferred).toJson(QJsonDocument::Compact) + '\n');
            }
            owner.write("closing\n");
            // Wait for the owner to consume any pending quit before exiting.
            QTimer::singleShot(3000, qApp, &QApplication::quit);
        },
        Qt::QueuedConnection);
    desktop.show();
    owner.write("ready\n");
    bridge.connectCore();
    QTimer::singleShot(0, &desktop, receive);
    return QApplication::exec();
}
