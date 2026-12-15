#include "bridge.h"
#include <QDBusConnection>
#include <QDBusContext>
#include <QDBusInterface>
#include <QDBusReply>
#include <QProcess>
#include <QTest>

class TrayHost : public QObject, protected QDBusContext {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.kde.StatusNotifierWatcher")
    Q_PROPERTY(bool IsStatusNotifierHostRegistered READ available CONSTANT)
public:
    bool available() const { return true; }

    QString peer;

public slots:

    void RegisterStatusNotifierItem(const QString &path) {
        if (path == "/StatusNotifierItem")
            peer = message().service();
    }
};

int testStatusNotifier() {
    const auto home = qEnvironmentVariable("HOME");
    if (!home.startsWith("/tmp/resa-test.") ||
        qEnvironmentVariable("XDG_RUNTIME_DIR") != home + "/runtime" ||
        !qEnvironmentVariable("DBUS_SESSION_BUS_ADDRESS").startsWith("unix:path=/tmp/"))
        qFatal("Run the tray test in an isolated session");
    TrayHost host;
    auto bus = QDBusConnection::sessionBus();
    if (!bus.registerService("org.kde.StatusNotifierWatcher") ||
        !bus.registerObject("/StatusNotifierWatcher", &host,
                            QDBusConnection::ExportAllSlots | QDBusConnection::ExportAllProperties))
        qFatal("Cannot start test tray");

    QProcess ui;
    ui.setProcessChannelMode(QProcess::ForwardedChannels);
    ui.start(QCoreApplication::applicationDirPath() + "/resa", {"--hidden"});
    if (!QTest::qWaitFor([&] { return !host.peer.isEmpty(); }))
        qFatal("Missing tray item");
    QDBusInterface item(host.peer, "/StatusNotifierItem", "org.kde.StatusNotifierItem", bus);
    if (item.property("Title").toString() != "Resa")
        qFatal("Unexpected tray title");
    auto path = item.property("Menu").value<QDBusObjectPath>();
    QDBusInterface menu(host.peer, path.path(), "com.canonical.dbusmenu", bus);
    const auto layout = menu.call("GetLayout", 0, -1, QStringList{});
    if (layout.signature() != "u(ia{sv}av)")
        qFatal("Cannot read DBusMenu layout");
    const auto click = [&](int id) {
        QDBusReply<void> reply = menu.call("Event", id, "clicked", QVariant::fromValue(QDBusVariant(0)), 0u);
        if (!reply.isValid())
            qFatal("Cannot click tray action");
    };
    Bridge observer(qEnvironmentVariable("XDG_RUNTIME_DIR") + "/resa.sock", "");
    observer.connectCore();
    if (!QTest::qWaitFor([&] { return observer.status()["state"] == "on"; }))
        qFatal("Proxy not running");
    click(2);
    if (!QTest::qWaitFor([&] { return observer.status()["state"] == "off"; }))
        qFatal("Tray stop failed");
    click(1);
    click(4);
    if (!ui.waitForFinished(8000) || ui.exitStatus() != QProcess::NormalExit || ui.exitCode() != 0)
        qFatal("Tray quit failed");
    qInfo() << "PASS: native tray registration, menu, stop and quit during window startup";
    return 0;
}

#include "testtray_linux.moc"
