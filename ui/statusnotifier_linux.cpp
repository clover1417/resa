#include "statusnotifier.h"
#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusMetaType>
#include <QDBusPendingCallWatcher>
#include <QDBusReply>
#include <QDBusServiceWatcher>
#include <QImage>
#include <QPainter>
#include <QSvgRenderer>
#include <QtEndian>

static const QString watcher = QStringLiteral("org.kde.StatusNotifierWatcher");
static const QString watcherPath = QStringLiteral("/StatusNotifierWatcher");

bool hasStatusNotifierHost() {
    auto get = QDBusMessage::createMethodCall(watcher, watcherPath, "org.freedesktop.DBus.Properties", "Get");
    get.setAutoStartService(false);
    get << watcher << QStringLiteral("IsStatusNotifierHostRegistered");
    // This probe chooses the application type. On Qt 6.8 the default bus needs
    // a live QCoreApplication to resume delivery of incoming calls.
    const auto name = QStringLiteral("resa-tray-probe");
    const auto probe = QDBusConnection::connectToBus(QDBusConnection::SessionBus, name);
    const QDBusReply<QDBusVariant> reply = probe.call(get, QDBus::Block, 1000);
    QDBusConnection::disconnectFromBus(name);
    return reply.isValid() && reply.value().variant().toBool();
}

namespace {
struct Pixmap {
    int width, height;
    QByteArray bytes;
};

using Images = QList<Pixmap>;

struct Tooltip {
    QString icon;
    Images images;
    QString title, text;
};

struct Layout {
    int id;
    QVariantMap properties;
    QVariantList children;
};

using Items = QList<std::pair<int, QVariantMap>>;

// These structures use the StatusNotifierItem and DBusMenu wire formats.
QDBusArgument &operator<<(QDBusArgument &a, const Pixmap &p) {
    a.beginStructure();
    a << p.width << p.height << p.bytes;
    a.endStructure();
    return a;
}

const QDBusArgument &operator>>(const QDBusArgument &a, Pixmap &p) {
    a.beginStructure();
    a >> p.width >> p.height >> p.bytes;
    a.endStructure();
    return a;
}

QDBusArgument &operator<<(QDBusArgument &a, const Tooltip &t) {
    a.beginStructure();
    a << t.icon << t.images << t.title << t.text;
    a.endStructure();
    return a;
}

const QDBusArgument &operator>>(const QDBusArgument &a, Tooltip &t) {
    a.beginStructure();
    a >> t.icon >> t.images >> t.title >> t.text;
    a.endStructure();
    return a;
}

QDBusArgument &operator<<(QDBusArgument &a, const Layout &m) {
    a.beginStructure();
    a << m.id << m.properties << m.children;
    a.endStructure();
    return a;
}

const QDBusArgument &operator>>(const QDBusArgument &a, Layout &m) {
    a.beginStructure();
    a >> m.id >> m.properties >> m.children;
    a.endStructure();
    return a;
}

Images renderIcon(bool on) {
    QSvgRenderer svg(on ? QStringLiteral(":/app.svg") : QStringLiteral(":/tray-off.svg"));
    Images images;
    for (int size : {16, 22, 24, 32, 48, 64}) {
        QImage image(size, size, QImage::Format_ARGB32);
        image.fill(Qt::transparent);
        QPainter painter(&image);
        svg.render(&painter);
        painter.end();
        qToBigEndian<quint32>(image.bits(), size * size, image.bits());
        images.append(Pixmap{size, size,
                             QByteArray(reinterpret_cast<const char *>(image.bits()), image.sizeInBytes())});
    }
    return images;
}

class Menu : public QObject {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "com.canonical.dbusmenu")
    Q_PROPERTY(uint Version READ version CONSTANT)
public:
    explicit Menu(Bridge &b, WindowProcess &w) : bridge(b), windows(w) {}

    uint version() const { return 3; }

    void refresh(const QString &phase) {
        const bool enabled = bridge.connected() && phase != "stopping";
        const auto label = bridge.text(phase == "off" ? "startStopButton.start" : "startStopButton.stop");
        const QList<QVariantMap> next{{{"children-display", "submenu"}},
                                      {{"label", bridge.text("qt.show")}},
                                      {{"label", label}, {"enabled", enabled}},
                                      {{"type", "separator"}},
                                      {{"label", bridge.text("qt.quit")}}};
        if (items != next) {
            items = next;
            emit LayoutUpdated(++revision, 0);
        }
    }

public slots:

    uint GetLayout(int id, int depth, const QStringList &, Layout &layout) const {
        layout = {id, items.value(id), {}};
        if (id == 0 && depth != 0)
            for (int i = 1; i < items.size(); ++i)
                layout.children << QVariant::fromValue(Layout{i, items.at(i), {}});
        return revision;
    }

    Items GetGroupProperties(const QList<int> &ids, const QStringList &) const {
        Items result;
        for (int i = 0; i < items.size(); ++i)
            if (ids.isEmpty() || ids.contains(i))
                result.emplaceBack(i, items.at(i));
        return result;
    }

    bool AboutToShow(int) const { return false; }

    void Event(int id, const QString &event, const QDBusVariant &, uint) {
        if (event != "clicked")
            return;
        if (id == 1)
            windows.show();
        if (id == 2 && items.at(2)["enabled"].toBool())
            bridge.toggle();
        if (id == 4)
            windows.quit();
    }

signals:
    void LayoutUpdated(uint revision, int parent);

private:
    Bridge &bridge;
    WindowProcess &windows;
    QList<QVariantMap> items;
    uint revision = 0;
};

class StatusNotifier : public QObject {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.kde.StatusNotifierItem")
    Q_PROPERTY(QString Category READ category CONSTANT)
    Q_PROPERTY(QString Id READ id CONSTANT)
    Q_PROPERTY(QString Title READ title CONSTANT)
    Q_PROPERTY(QString Status READ status CONSTANT)
    Q_PROPERTY(bool ItemIsMenu READ itemIsMenu CONSTANT)
    Q_PROPERTY(QDBusObjectPath Menu READ menuPath CONSTANT)
    Q_PROPERTY(QString IconName READ iconName CONSTANT)
    Q_PROPERTY(Images IconPixmap READ pixmaps)
    Q_PROPERTY(Tooltip ToolTip READ tooltip)
public:
    StatusNotifier(Bridge &b, WindowProcess &w) : QObject(&w), bridge(b), windows(w), menu(b, w) {
        qDBusRegisterMetaType<Pixmap>();
        qDBusRegisterMetaType<Images>();
        qDBusRegisterMetaType<Tooltip>();
        qDBusRegisterMetaType<Layout>();
        qRegisterMetaType<Layout>("Layout");
        qDBusRegisterMetaType<Items::value_type>();
        qDBusRegisterMetaType<Items>();
        connect(&bridge, &Bridge::statusChanged, this, &StatusNotifier::refresh);
        connect(&bridge, &Bridge::languageChanged, this, &StatusNotifier::refresh);
        connect(&bridge, &Bridge::connectionChanged, this, [this] {
            refresh();
            if (!bridge.startupError().isEmpty())
                windows.show();
        });
        connect(&bridge, &Bridge::message, this, [this](const QString &text, bool error) {
            if (!error || windows.running())
                return;
            auto msg = QDBusMessage::createMethodCall("org.freedesktop.Notifications",
                                                      "/org/freedesktop/Notifications",
                                                      "org.freedesktop.Notifications", "Notify");
            msg << title() << 0u << id() << title() << text << QStringList{} << QVariantMap{} << -1;
            QDBusConnection::sessionBus().send(msg);
        });
        refresh();
    }

    QString category() const { return "ApplicationStatus"; }

    QString id() const { return "resa"; }

    QString title() const { return "Resa"; }

    QString status() const { return "Active"; }

    bool itemIsMenu() const { return false; }

    QDBusObjectPath menuPath() const { return QDBusObjectPath("/Menu"); }

    QString iconName() const { return {}; }

    Images pixmaps() const { return icon; }

    Tooltip tooltip() const { return {{}, {}, title(), text}; }

public slots:

    void Activate(int, int) { windows.show(); }

    void ContextMenu(int, int) {}

    void SecondaryActivate(int, int) {}

    void Scroll(int, const QString &) {}

signals:
    void NewIcon();
    void NewToolTip();

private:
    void exportItem() {
        auto bus = QDBusConnection::sessionBus();
        auto flags = QDBusConnection::ExportAllSlots | QDBusConnection::ExportAllSignals |
                     QDBusConnection::ExportAllProperties;
        if (!bus.registerObject("/StatusNotifierItem", this, flags) ||
            !bus.registerObject(menuPath().path(), &menu, flags))
            qFatal("Cannot publish tray item");
        auto service = new QDBusServiceWatcher(watcher, bus, QDBusServiceWatcher::WatchForRegistration, this);
        connect(service, &QDBusServiceWatcher::serviceRegistered, this, &StatusNotifier::publish);
        publish();
    }

    void publish() {
        auto msg =
            QDBusMessage::createMethodCall(watcher, watcherPath, watcher, "RegisterStatusNotifierItem");
        msg << QStringLiteral("/StatusNotifierItem");
        auto pending = new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(msg), this);
        connect(pending, &QDBusPendingCallWatcher::finished, this, [this, pending] {
            if (pending->isError())
                windows.show();
            pending->deleteLater();
        });
    }

    void refresh() {
        // A host can read the entire menu as soon as it receives registration.
        if (!published && !bridge.connected() && bridge.startupError().isEmpty())
            return;
        const auto phase = bridge.status().value("state", "off").toString();
        menu.refresh(phase);
        bool on = bridge.connected() && phase == "on";
        if (icon.isEmpty() || on != active) {
            active = on;
            icon = renderIcon(on);
            emit NewIcon();
        }
        auto next = bridge.startupError();
        if (next.isEmpty())
            next = bridge.text(bridge.connected() ? "qt." + phase : "qt.connecting");
        if (text != next) {
            text = next;
            emit NewToolTip();
        }
        if (!published) {
            published = true;
            exportItem();
        }
    }

    Bridge &bridge;
    WindowProcess &windows;
    Menu menu;
    bool active = false, published = false;
    Images icon;
    QString text;
};
} // namespace

void registerStatusNotifier(Bridge &bridge, WindowProcess &windows) {
    new StatusNotifier(bridge, windows);
}

#include "statusnotifier_linux.moc"
