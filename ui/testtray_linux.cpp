#include "bridge.h"
#include <QDBusArgument>
#include <QDBusConnection>
#include <QDBusContext>
#include <QDBusMessage>
#include <QDeadlineTimer>
#include <QProcess>
#include <QTest>
#include <cstdlib>

class TrayHost : public QObject, protected QDBusContext {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.kde.StatusNotifierWatcher")
    Q_PROPERTY(bool IsStatusNotifierHostRegistered READ available CONSTANT)
public:
    bool available() const { return true; }

    QString peer, itemPath;
    uint revision = 0;

public slots:

    void RegisterStatusNotifierItem(const QString &path) {
        peer = message().service();
        itemPath = path;
    }

private slots:
    void layoutUpdated(uint next, int) { revision = next; }
};

static QVariantMap toggleProperties(const QVariant &layout) {
    const auto root = layout.value<QDBusArgument>();
    int id = 0;
    QVariantMap properties;
    QVariantList children;
    root.beginStructure();
    root >> id >> properties >> children;
    root.endStructure();
    for (const auto &child : children) {
        const auto entry = child.value<QDBusArgument>();
        if (entry.currentSignature() != "(ia{sv}av)")
            return {};
        QVariantList nested;
        entry.beginStructure();
        entry >> id >> properties >> nested;
        entry.endStructure();
        if (id == 2)
            return properties;
    }
    return {};
}

int testStatusNotifier() {
    const auto home = qEnvironmentVariable("HOME");
    if (!home.startsWith("/tmp/resa-test.") ||
        qEnvironmentVariable("XDG_RUNTIME_DIR") != home + "/runtime" ||
        !qEnvironmentVariable("DBUS_SESSION_BUS_ADDRESS").startsWith("unix:path=/tmp/"))
        qFatal("Run the tray test in an isolated session");
    // Leave time for diagnostics and child cleanup before the outer 25 s limit.
    QDeadlineTimer deadline(20000);
    const auto timeout = [&](int ms) { return qMin(ms, int(deadline.remainingTime())); };
    QProcess ui;
    const auto fail = [&](const QString &reason) {
        qCritical().noquote() << "FAIL: native tray:" << reason;
        if (ui.state() != QProcess::NotRunning) {
            ui.kill();
            ui.waitForFinished(1000);
        }
        std::exit(1);
    };
    TrayHost host;
    auto bus = QDBusConnection::sessionBus();
    if (!bus.registerService("org.kde.StatusNotifierWatcher"))
        fail("register watcher service: " + bus.lastError().message());
    if (!bus.registerObject("/StatusNotifierWatcher", &host,
                            QDBusConnection::ExportAllSlots | QDBusConnection::ExportAllProperties))
        fail("export watcher object: " + bus.lastError().message());
    Bridge observer(qEnvironmentVariable("XDG_RUNTIME_DIR") + "/resa.sock", "");
    observer.connectCore();
    if (!QTest::qWaitFor([&] { return observer.status()["state"] == "on"; }, timeout(5000)))
        fail("core did not report protection on before launch");

    ui.setProcessChannelMode(QProcess::ForwardedChannels);
    ui.start(QCoreApplication::applicationDirPath() + "/resa", {"--hidden"});
    if (!ui.waitForStarted(timeout(3000)))
        fail("launch: " + ui.errorString());
    const auto waitFor = [&](const QString &step, auto done) {
        if (!QTest::qWaitFor([&] { return ui.state() == QProcess::NotRunning || done(); }, timeout(5000)))
            fail("timed out waiting for " + step);
        if (ui.state() == QProcess::NotRunning)
            fail(QString("desktop exited during %1 (code %2)").arg(step).arg(ui.exitCode()));
    };
    waitFor("RegisterStatusNotifierItem", [&] { return !host.peer.isEmpty(); });
    if (host.itemPath != "/StatusNotifierItem")
        fail("unexpected item path: " + host.itemPath);

    // QDBusInterface introspects in its constructor, before setTimeout can take effect.
    const auto call = [&](const QString &path, const QString &interface, const QString &method,
                          const QVariantList &args, const QString &signature) {
        auto request = QDBusMessage::createMethodCall(host.peer, path, interface, method);
        request.setArguments(args);
        const auto reply = bus.call(request, QDBus::Block, timeout(2000));
        auto step = path + " " + method;
        if (method == "Get")
            step += " " + args.at(1).toString();
        if (method == "Event")
            step += " action " + args.first().toString();
        if (reply.type() == QDBusMessage::ErrorMessage)
            fail(step + ": " + reply.errorName() + ": " + reply.errorMessage());
        if (reply.signature() != signature)
            fail(step + ": expected signature " + signature + ", got " + reply.signature());
        return reply.arguments();
    };
    const QString item = "org.kde.StatusNotifierItem", menu = "com.canonical.dbusmenu";
    const auto introspect = [&](const QString &path, const QString &interface) {
        const auto xml = call(path, "org.freedesktop.DBus.Introspectable", "Introspect", {}, "s");
        if (!xml.first().toString().contains(interface))
            fail(path + " Introspect: missing " + interface);
    };
    introspect(host.itemPath, item);
    const auto property = [&](const QString &name) {
        return call(host.itemPath, "org.freedesktop.DBus.Properties", "Get", {item, name}, "v")
            .first().value<QDBusVariant>().variant();
    };
    const auto title = property("Title").toString();
    if (title != "Resa")
        fail("unexpected Title: " + title);
    const auto status = property("Status").toString();
    if (status != "Active")
        fail("unexpected Status: " + status);
    const auto path = property("Menu").value<QDBusObjectPath>().path();
    if (path != "/Menu")
        fail("unexpected Menu path: " + path);
    introspect(path, menu);
    const auto checkToggle = [&](const QString &action) {
        const auto layout = call(path, menu, "GetLayout", {0, -1, QStringList{}}, "u(ia{sv}av)");
        const auto toggle = toggleProperties(layout.at(1));
        const auto label = observer.text("startStopButton." + action);
        if (toggle.value("label") != label)
            fail("GetLayout: expected " + label + ", got " + toggle.value("label").toString());
        if (!toggle.value("enabled").toBool())
            fail("GetLayout: disabled " + label);
        return layout.first().toUInt();
    };
    const auto click = [&](int id) {
        call(path, menu, "Event", {id, "clicked", QVariant::fromValue(QDBusVariant(0)), 0u}, "");
    };
    const auto revision = checkToggle("stop");
    if (!bus.connect(host.peer, path, menu, "LayoutUpdated", &host, SLOT(layoutUpdated(uint,int))))
        fail("subscribe to LayoutUpdated: " + bus.lastError().message());
    click(2);
    waitFor("Stop to turn protection off", [&] { return observer.status()["state"] == "off"; });
    waitFor("LayoutUpdated after Stop", [&] { return host.revision > revision; });
    checkToggle("start");
    click(1);
    click(4);
    if (!ui.waitForFinished(timeout(8000)))
        fail("quit during window startup: " + ui.errorString());
    if (ui.exitStatus() != QProcess::NormalExit || ui.exitCode() != 0)
        fail(QString("quit during window startup: desktop exit code %1").arg(ui.exitCode()));
    qInfo() << "PASS: native tray registration, menu, stop and quit during window startup";
    return 0;
}

#include "testtray_linux.moc"
