#include "desktop.h"
#include <QQuickStyle>

#include <QApplication>
#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocalServer>
#include <QQuickItem>
#include <QTemporaryDir>
#include <QTest>
#include <utility>

static void check(bool ok, const QString &label) {
    if (!ok) {
        qCritical() << "FAIL:" << label;
        std::exit(1);
    }
}

static int warnings;
static void collect(QtMsgType level, const QMessageLogContext &, const QString &s) {
    fprintf(stderr, "%s\n", qPrintable(s));
    if (level == QtWarningMsg || level == QtCriticalMsg)
        ++warnings;
}

struct FakeCore : QObject {
    QLocalServer server;
    QLocalSocket *peer = nullptr;
    QStringList calls;
    QVariantMap config, status;
    QVariantList rows;
    FakeCore() {
        const auto path = qEnvironmentVariable("XDG_RUNTIME_DIR") + "/fake-core.sock";
        check(server.listen(path), server.errorString());
        connect(&server, &QLocalServer::newConnection, this, [this] {
            auto *client = server.nextPendingConnection();
            peer = client;
            connect(client, &QLocalSocket::readyRead, this, [this, client] {
                while (client->canReadLine()) {
                    auto req = QJsonDocument::fromJson(client->readLine()).object();
                    const QString method = req["method"].toString();
                    calls << method;
                    const auto params = req["params"].toObject();
                    QVariant result;
                    if (method == "GetConfig") {
                        check(params["languages"].toVariant().toStringList() ==
                                  QLocale::system().uiLanguages(),
                              "system UI languages");
                        result = config;
                    } else if (method == "Status")
                        result = status;
                    else if (method == "GetActivity" || method == "GetRecentActivity")
                        result = rows;
                    else if (method == "StartProxy" || method == "StopProxy") {
                        status["state"] = method == "StartProxy" ? "on" : "off";
                        notify("status");
                    } else if (method == "SetRules") {
                        config["rules"] = params["value"].toVariant();
                        notify("config");
                    } else if (method == "FinishIntro") {
                        config["firstLaunch"] = false;
                        notify("config");
                    }
                    send(
                        {{"jsonrpc", "2.0"}, {"id", req["id"]}, {"result", QJsonValue::fromVariant(result)}});
                    if (method == "Quit")
                        client->disconnectFromServer();
                }
            });
        });
        QVariantList lists;
        auto list = [&](QString name, QString type, bool enabled, QString host, bool trusted = false) {
            lists << QVariantMap{{"name", name},
                                 {"url", "https://" + host + "/filters.txt"},
                                 {"type", type},
                                 {"trusted", trusted},
                                 {"enabled", enabled}};
        };
        list("Peter Lowe’s Ad and tracking server list", "general", true, "pgl.yoyo.org");
        list("EasyList", "ads", true, "easylist.to");
        list("AdGuard Base filter", "ads", true, "filters.adtidy.org", true);
        list("EasyPrivacy", "privacy", true, "easylist.to");
        list("AdGuard Spyware filter", "privacy", false, "filters.adtidy.org", true);
        list("No Doomscroll", "digitalWellbeing", false, "github.com");
        list("ABPVN List", "regional", true, "raw.githubusercontent.com");
        config = {
            {"locale", "en-US"},
            {"theme", "system"},
            {"firstLaunch", false},
            {"version", "dev"},
            {"lists", lists},
            {"regional", QVariantList{lists.last()}},
            {"autostart", true},
            {"rules", QStringList{"! Personal filters", "||ads.example.org^", "||analytics.example.org^", "",
                                  "! Exceptions", "@@||news.example.org^"}},
            {"port", 0},
            {"pacPort", 0},
            {"ignoredHosts", QStringList{"localhost", "intranet.test"}},
            {"routing", QVariantMap{{"mode", "blocklist"}, {"appPaths", QStringList{"/usr/bin/konsole"}}}},
            {"dns", QVariantMap{{"server", "quad9"}, {"systemDomains", QStringList{"office.test"}}}},
            {"caInstalled", true},
            {"hardwareUnavailable", "unsupported"},
            {"keyStorage", "disk"}};
        status = {{"state", "on"},
                  {"activePort", 41921},
                  {"seen", 12846},
                  {"blocked", 2319},
                  {"dnsStatus", QVariantMap{{"mode", "active"}}}};
        const QStringList hosts{"ads.example.org",       "news.example.org",  "images.example.net",
                                "analytics.example.org", "cdn.example.com",   "media.example.net",
                                "api.example.org",       "fonts.example.com", "store.example.net",
                                "sync.example.org"};
        const QStringList kinds{"block", "allow",    "allow", "block", "modify",
                                "allow", "redirect", "allow", "allow", "allow"};
        for (int i = 0; i < hosts.size(); ++i) {
            QVariantList matches;
            if (kinds[i] != "allow") {
                const auto list = i == 3 ? "EasyPrivacy" : "EasyList";
                matches << QVariantMap{{"filterName", list}, {"rawRule", "||" + hosts[i] + "^"}};
            }
            rows << QVariantMap{
                {"id", 12 - i},
                {"kind", kinds[i]},
                {"url", "https://" + hosts[i] + "/articles/updates"},
                {"method", i == 3 ? "POST" : "GET"},
                {"time", QDateTime(QDate(2026, 1, 1), QTime(10, 32, 51 - i)).toMSecsSinceEpoch()},
                {"process", QVariantMap{{"id", 235},
                                        {"name", i % 3 ? "Firefox" : "Chromium"},
                                        {"diskPath", "/usr/bin/browser"}}},
                {"rules", matches}};
        }
    }
    void notify(const QString &topic) {
        send({{"jsonrpc", "2.0"}, {"method", "changed"}, {"params", QJsonObject{{"topic", topic}}}});
    }
    void send(const QJsonObject &obj) {
        peer->write(QJsonDocument(obj).toJson(QJsonDocument::Compact) + '\n');
    }
};

static QQuickItem *findItem(QQuickItem *parent, const QString &name) {
    if (!parent->isVisible())
        return nullptr;
    if (parent->objectName() == name)
        return parent;
    for (auto child : parent->childItems()) {
        if (auto hit = findItem(child, name))
            return hit;
    }
    return nullptr;
}

static QQuickItem *item(QQuickWindow *window, const QString &name) {
    auto obj = findItem(window->contentItem(), name);
    check(obj && obj->isVisible(), "visible: " + name);
    return obj;
}

static void click(QQuickWindow *window, const QString &name) {
    auto obj = item(window, name);
    QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier,
                      obj->mapToScene(obj->boundingRect().center()).toPoint());
    QTest::qWait(70);
}

static void verifyText(QQuickItem *parent) {
    if (!parent->isVisible() || parent->opacity() == 0)
        return;
    const auto label = parent->property("text").toString();
    if (!label.isEmpty() && (parent->property("truncated").toBool() ||
                             parent->property("paintedWidth").toDouble() > parent->width() + 1 ||
                             parent->property("paintedHeight").toDouble() > parent->height() + 1)) {
        qWarning() << "Truncated text:" << label << parent->size();
    }
    for (auto child : parent->childItems())
        verifyText(child);
}

using Labels = QList<QPair<QRectF, QString>>;

static void verifyLayout(QQuickItem *item, QRectF viewport, Labels &labels, bool scrolls = false) {
    if (!item->isVisible() || item->opacity() == 0 || viewport.isEmpty())
        return;
    const auto bounds = item->mapRectToScene(item->boundingRect());
    if (item->clip())
        viewport = viewport.intersected(bounds);
    scrolls = scrolls || item->inherits("QQuickFlickable");
    const auto label = item->property("text").toString();
    if (!label.isEmpty() && item->property("contentWidth").isValid() &&
        (item->inherits("QQuickText") || item->inherits("QQuickTextInput") ||
         item->inherits("QQuickTextEdit"))) {
        const qreal height = item->property("contentHeight").toReal();
        const qreal width = item->property("contentWidth").toReal();
        const QRectF ink(bounds.x(), bounds.y() + (bounds.height() - height) / 2, width, height);
        const auto visible = viewport.intersected(ink);
        if (visible.height() > 1 && visible.width() > 1) {
            if ((visible.height() + 1 < height && !scrolls) || visible.width() + 1 < width)
                qWarning() << "Clipped label" << label << ink << viewport;
            for (const auto &[previous, name] : std::as_const(labels)) {
                auto overlap = previous.intersected(visible);
                if (overlap.height() > 1 && overlap.width() > 1)
                    qWarning() << "Overlapping labels" << label << name << overlap;
            }
            labels.append({visible, label});
        }
    }
    for (auto *child : item->childItems())
        verifyLayout(child, viewport, labels, scrolls);
}

static int testRunningCore() {
    const auto home = qEnvironmentVariable("HOME");
    const auto runtime = qEnvironmentVariable("XDG_RUNTIME_DIR");
    check(home.startsWith("/tmp/resa-test.") && runtime == home + "/runtime", "isolated runtime");
    Bridge bridge(runtime + "/resa.sock", "");
    Desktop desktop(bridge, [] { return true; });
    bridge.connectCore();
    check(QTest::qWaitFor([&] { return bridge.status()["state"] == "on" && !bridge.config().isEmpty(); }),
          "attach to running core");
    check(!desktop.hasScene(), "tray starts without QML");
    desktop.menu().actions().first()->trigger();
    QTest::qWait(150);
    auto win = desktop.window();
    click(win, "nav1");
    check(QTest::qWaitFor([&] { return bridge.history().size() == 200; }), "backfill activity");
    check(bridge.history().first().toMap()["id"].toInt() == 205 &&
              bridge.history().last().toMap()["id"].toInt() == 6,
          "newest first");
    QPointer<QQuickItem> history = item(win, "requests");
    click(win, "nav3");
    check(!history || history->property("count").toInt() == 200, "preserve activity until the transition ends");
    item(win, "editor")->setProperty("text", "||onclose.test^");
    QPointer<QQuickWindow> old = win;
    win->close();
    check(QTest::qWaitFor(
              [&] { return !old && bridge.config()["rules"].toStringList().contains("||onclose.test^"); }),
          "save on close");
    check(!desktop.hasScene() && bridge.status()["state"] == "on", "protection without a window");
    bool ended = false;
    QObject::connect(&bridge, &Bridge::finished, [&] { ended = true; });
    desktop.menu().actions().last()->trigger();
    check(QTest::qWaitFor([&] { return ended; }), "quit running core from tray");
    check(!warnings, "unexpected Qt warnings");
    qInfo() << "PASS: late UI gets last 200 of 205 requests, saves on close, quits running core via tray";
    return 0;
}

static int testNoTrayClose() {
    check(!QSystemTrayIcon::isSystemTrayAvailable(), "offscreen has no tray");
    FakeCore fake;
    Bridge bridge(fake.server.fullServerName(), "");
    Desktop desktop(bridge);
    bool ended = false;
    QObject::connect(&bridge, &Bridge::finished, [&] { ended = true; });
    bridge.connectCore();
    desktop.show();
    check(QTest::qWaitFor([&] { return !bridge.config().isEmpty(); }), "connected");
    desktop.window()->close();
    check(QTest::qWaitFor([&] { return ended && fake.calls.contains("Quit"); }, 1500),
          "no tray: close stops core and exits");
    check(!warnings, "unexpected Qt warnings");
    qInfo() << "PASS: testNoTrayClose";
    return 0;
}

static QQuickItem *findButton(QQuickItem *parent, const QString &label) {
    if (!parent->isVisible())
        return nullptr;
    if (parent->inherits("QQuickAbstractButton") && parent->property("text").toString() == label)
        return parent;
    for (auto *child : parent->childItems()) {
        if (auto *button = findButton(child, label))
            return button;
    }
    return nullptr;
}

static int testStartupFailure() {
    const auto home = qEnvironmentVariable("HOME");
    const auto runtime = qEnvironmentVariable("XDG_RUNTIME_DIR");
    const auto config = home + "/.config/resa";
    check(home.startsWith("/tmp/resa-test.") && runtime == home + "/runtime" &&
              qEnvironmentVariable("XDG_CONFIG_HOME") == home + "/.config",
          "isolated runtime");
    check(QDir().mkpath(config), "test config directory");
    QFile broken(config + "/config.json");
    check(broken.open(QIODevice::WriteOnly | QIODevice::NewOnly), "fresh config");
    broken.write("{bad json");
    broken.close();
    Bridge bridge(runtime + "/resa.sock", QApplication::applicationDirPath() + "/resa-core");
    Desktop desktop(bridge);
    bridge.connectCore();
    QTest::qWait(3200);
    check(desktop.window() && desktop.window()->isVisible(), "startup failure opens the hidden window");
    desktop.window()->resize(480, 600);
    QTest::qWait(150);
    QFile log(home + "/.local/share/resa/logs/application.log");
    check(log.open(QIODevice::ReadOnly), "startup log");
    auto attempts = log.readAll().count("invalid character");
    qInfo() << "Malformed config startup attempts:" << attempts;
    auto *notice = findItem(desktop.window()->contentItem(), "connectionNotice");
    const auto text = notice ? notice->property("text").toString() : QString();
    check(notice && notice->isVisible() && text.contains("config.json") && text.contains("invalid character"),
          "startup reason visible");
    check(attempts == 1, "no automatic retry on invalid config");
    check(broken.remove(), "repair config");
    verifyText(notice);
    auto *retry = findButton(notice, bridge.text("qt.retry"));
    check(retry, "visible reconnect button");
    QTest::mouseClick(desktop.window(), Qt::LeftButton, Qt::NoModifier,
                      retry->mapToScene(retry->boundingRect().center()).toPoint());
    check(QTest::qWaitFor([&] { return !bridge.config().isEmpty(); }), "recovered after repair");
    bool ended = false;
    QObject::connect(&bridge, &Bridge::finished, [&] { ended = true; });
    desktop.window()->close();
    check(QTest::qWaitFor([&] { return ended; }) && !QFile::exists(runtime + "/resa.sock"),
          "close without tray stops the recovered core");
    check(!warnings, "unexpected Qt warnings");
    qInfo() << "PASS: testStartupFailure";
    return 0;
}

static void testCoreLoss() {
    FakeCore fake;
    Bridge bridge(fake.server.fullServerName(), "");
    bridge.connectCore();
    check(QTest::qWaitFor([&] { return bridge.status()["state"] == "on"; }), "protected");
    QStringList messages;
    QObject::connect(&bridge, &Bridge::message, [&](const QString &m, bool) { messages << m; });
    const auto loseCore = [&] {
        // A new core starts with protection off.
        fake.status["state"] = "off";
        fake.calls.clear();
        fake.peer->abort();
    };
    loseCore();
    check(QTest::qWaitFor(
              [&] { return fake.calls.contains("StartProxy") && bridge.status()["state"] == "on"; }, 2000),
          "protection resumes after the core is lost");
    loseCore();
    check(QTest::qWaitFor([&] { return bridge.status()["state"] == "off"; }, 2000) &&
              !fake.calls.contains("StartProxy") && messages.contains(bridge.text("qt.coreStopped")),
          "a second loss within a minute is reported instead of looping");
    qInfo() << "PASS: testCoreLoss";
}

static int testWindowProcess() {
    const auto home = qEnvironmentVariable("HOME"), runtime = qEnvironmentVariable("XDG_RUNTIME_DIR");
    check(home.startsWith("/tmp/resa-test.") && runtime == home + "/runtime", "isolated runtime");
    Bridge bridge(runtime + "/resa.sock", "");
    WindowProcess process(bridge);
    Desktop tray(bridge, [] { return true; }, &process);
    bridge.connectCore();
    check(QTest::qWaitFor([&] { return bridge.status()["state"] == "on"; }), "running proxy");
    for (int i = 0; i < 5; ++i) {
        tray.menu().actions().first()->trigger();
        check(QTest::qWaitFor([&] { return process.isReady(); }), "launch window process");
        check(process.running(), "window alive");
        process.close();
        check(QTest::qWaitFor([&] { return !process.running(); }), "window process released");
        check(bridge.status()["state"] == "on", "tray keeps protection");
    }
    check(!warnings, "unexpected warnings");
    qInfo() << "PASS: five window processes closed, same tray and core";
    return 0;
}

int main(int argc, char **argv) {
    QQuickWindow::setGraphicsApi(QSGRendererInterface::Software);
    QQuickStyle::setStyle("Basic");
    QApplication app(argc, argv);
    app.setOrganizationName("clover1417");
    app.setApplicationName("resa");
    check(app.platformName() == "offscreen", "use scripts/isolated");
    qInstallMessageHandler(collect);
    if (app.arguments().contains("--no-tray"))
        return testNoTrayClose();
    if (app.arguments().contains("--bad-config"))
        return testStartupFailure();
#ifdef Q_OS_LINUX
    if (app.arguments().contains("--status-notifier")) {
        extern int testStatusNotifier();
        return testStatusNotifier();
    }
#endif
    if (app.arguments().contains("--cycles"))
        return testWindowProcess();
    if (app.arguments().contains("--live"))
        return testRunningCore();
    const QString shots = argc == 3 && app.arguments()[1] == "--shots" ? app.arguments()[2] : QString();
    if (!shots.isEmpty())
        check(QDir().mkpath(shots), "create screenshot directory");
    else
        testCoreLoss();
    FakeCore fake;
    Bridge bridge(fake.server.fullServerName(), "");
    Desktop desktop(bridge, [] { return true; });
    bridge.start();
    bridge.connectCore();
    desktop.show();
    auto win = desktop.window();
    check(QTest::qWaitFor([&] { return !bridge.config().isEmpty() && fake.calls.contains("StartProxy"); }),
          "start on connect");
    QTest::qWait(100);
    check(QTest::qWaitFor([&] { return fake.calls.contains("GetRecentActivity"); }),
          "overview requests bounded history");
    auto train = item(win, "train");
    auto sun = item(win, "sun");
    auto rays = item(win, "sunlight");
    auto clouds = item(win, "clouds");
    check(QTest::qWaitFor([&] { return sun->property("sunset").toReal() == 0; }, 2200), "sun rises on start");
    const auto morning = sun->y();
    const auto angle = rays->rotation();
    const auto drift = clouds->x();
    check(QTest::qWaitFor([&] { return rays->rotation() != angle && clouds->x() != drift; }, 800),
          "rays and clouds move independently of the train");
    auto initial = train->x();
    check(QTest::qWaitFor([&] { return train->x() != initial; }, 800), "train moves during protection");
    auto stamp = item(win, "stamp-blocked");
    auto hover = [win](QQuickItem *target) {
        QTest::mouseMove(win, target->mapToScene(target->boundingRect().center()).toPoint());
    };
    QTest::mouseMove(win, QPoint(2, 2));
    QTest::qWait(350);
    hover(stamp);
    auto lift = [stamp] { return stamp->property("amount").toReal(); };
    check(QTest::qWaitFor([&] { return lift() > 0 && lift() < 1; }), "gate moves on hover");
    check(QTest::qWaitFor([&] { return lift() == 1; }), "gate opens");
    QTest::mouseMove(win, QPoint(2, 2));
    check(QTest::qWaitFor([&] { return lift() == 0; }), "gate closes on exit");
    win->setProperty("reduceMotion", true);
    hover(stamp);
    QTest::qWait(40);
    auto paused = train->x();
    const auto stillRays = rays->rotation();
    const auto stillClouds = clouds->x();
    QTest::qWait(120);
    check(stillRays == rays->rotation() && stillClouds == clouds->x(), "reduce motion pauses the sky");
    check(train->x() == paused && lift() == 0, "reduce motion freezes the skyline and hover");
    QTest::mouseMove(win, QPoint(2, 2));
    win->setProperty("reduceMotion", false);
    check(QTest::qWaitFor([&] { return train->x() != paused; }, 800), "motion resumes");
    auto recent = item(win, "recent");
    auto row = item(win, "recentRow-0");
    check(findItem(row, "requestResult")->property("text") == "Blocked" &&
              findItem(row, "requestHost")->property("text") == "ads.example.org" &&
              findItem(row, "matchedList")->property("text") == "Filter: EasyList",
          "read the outcome, domain and filter together before hovering");
    auto allowed = item(win, "recentRow-1");
    check(findItem(allowed, "requestResult")->property("text") == "Allowed" &&
              findItem(allowed, "matchedList")->property("text").toString().isEmpty(),
          "allowed row without a filter match");
    hover(allowed);
    check(QTest::qWaitFor([&] { return allowed->property("hovered").toBool(); }), "hover recent row");
    click(win, "outcome-block");
    check(recent->property("count").toInt() == 2 && bridge.history().size() == 10,
          "isolate recent blocks without losing history");
    click(win, "outcome-block");
    check(recent->property("count").toInt() == 10, "show all recent requests again");
    QTest::mouseMove(win, QPoint(2, 2));
    win->resize(480, 600);
    QTest::qWait(250);
    auto selector = item(win, "recentFilter");
    check(recent->width() <= win->width(), "request rows shrink with the window");
    selector->forceActiveFocus();
    QTest::keyClick(win, Qt::Key_Down);
    check(QTest::qWaitFor([&] { return recent->property("count").toInt() == 2; }),
          "keyboard filter in compact mode");
    QTest::keyClick(win, Qt::Key_Up);
    check(QTest::qWaitFor([&] { return recent->property("count").toInt() == 10; }),
          "restore all requests in compact mode");
    win->resize(1024, 720);
    QTest::qWait(350);
    auto handle = item(win, "protection");
    check(item(win, "onLabel")->property("text") == "On" && item(win, "offLabel")->property("text") == "Off",
          "both switch positions are labeled");
    check(item(win, "protectionAction")->property("text") == "Turn off protection", "show switch action");
    auto pull = [&](int from, int to, bool finalMove = true) {
        auto center = handle->mapToScene(handle->boundingRect().center()).toPoint();
        QTest::mousePress(win, Qt::LeftButton, Qt::NoModifier, center + QPoint(0, from));
        QTest::mouseMove(win, center + QPoint(0, (from + to) / 2));
        if (finalMove)
            QTest::mouseMove(win, center + QPoint(0, to));
        QTest::mouseRelease(win, Qt::LeftButton, Qt::NoModifier, center + QPoint(0, to));
    };
    const auto stops = fake.calls.count("StopProxy");
    pull(-36, -18);
    QTest::qWait(350);
    check(fake.calls.count("StopProxy") == stops, "a short pull does not toggle protection");
    pull(-36, 34);
    check(handle->property("throwPosition").toReal() < .1, "lever stays down on release");
    check(QTest::qWaitFor([&] { return bridge.status()["state"] == "off"; }), "pull down to pause");
    check(item(win, "protectionAction")->property("text") == "Turn on protection", "explain how to turn on");
    auto *parked = item(win, "parkedTrain");
    auto *trail = item(win, "sleepTrail");
    auto phase = [trail] { return trail->property("phase").toReal(); };
    const auto spot = parked->x();
    const auto start = phase();
    check(QTest::qWaitFor([&] { return phase() != start && parked->opacity() == 1; }, 950) &&
              parked->x() == spot && train->opacity() == 0,
          "sleeping train stays at the platform while the sky moves");
    win->setProperty("reduceMotion", true);
    const auto still = phase();
    const auto sunset = sun->y();
    check(sunset > morning, "sun sinks when protection is off");
    QTest::qWait(100);
    check(phase() == still && sun->y() == sunset, "reduce motion pauses the sleep trail and sunset");
    win->setProperty("reduceMotion", false);
    click(win, "offLabel");
    check(bridge.status()["state"] == "off", "clicking Off while off keeps protection off");
    click(win, "protectionAction");
    check(QTest::qWaitFor([&] { return bridge.status()["state"] == "on"; }), "click the text to resume");
    click(win, "offLabel");
    check(QTest::qWaitFor([&] { return bridge.status()["state"] == "off"; }), "choose Off");
    click(win, "onLabel");
    check(QTest::qWaitFor([&] { return bridge.status()["state"] == "on"; }), "choose On");
    check(QTest::qWaitFor([&] { return sun->y() <= morning; }, 2200), "sun returns when protection resumes");
    win->setProperty("reduceMotion", true);
    pull(-36, 34, false);
    check(handle->property("throwPosition").toReal() == 0, "fast pull ends at release even without a final mouse move");
    check(QTest::qWaitFor([&] { return bridge.status()["state"] == "off"; }), "fast pull stops protection");
    pull(34, -36, false);
    check(handle->property("throwPosition").toReal() == 1, "fast upward pull holds until the core replies");
    check(QTest::qWaitFor([&] { return bridge.status()["state"] == "on"; }), "fast pull starts protection");
    win->setProperty("reduceMotion", false);
    qInfo() << "PASS: inline request results, filtering, labeled switch, drag and direct activation";
    click(win, "metric-blocked");
    check(QTest::qWaitFor([&] { return item(win, "requests")->property("count").toInt() == 2; }),
          "blocked metric opens filtered history");
    auto stage = item(win, "body");
    const auto busy = [stage] { return stage->property("busy").toBool(); };
    check(busy() && stage->property("outgoing").value<QObject *>(), "page animates both screens");
    click(win, "nav0");
    check(QTest::qWaitFor([&] { return !busy(); }), "reverse before the page settles");
    check(!stage->property("outgoing").value<QObject *>(), "release outgoing page");
    win->setProperty("reduceMotion", true);
    click(win, "nav2");
    check(!busy() && item(win, "filters"), "instant navigation with reduced motion");
    click(win, "nav0");
    win->setProperty("reduceMotion", false);
    QTest::mouseMove(win, QPoint(2, 2));
    qInfo() << "PASS: hover travel, interrupted navigation, instant navigation and retired pages";
    qInfo() << "PASS: animated skyline, reduced motion, bounded overview and filtered history";
    const QStringList pages{"overview", "activity", "filters",  "rules",
                            "settings", "intro",    "regional", "connect"};
    QList<QSize> sizes{QSize(480, 600), QSize(900, 700)};
    if (shots.isEmpty())
        sizes.append(QSize(1280, 800));
    int rendered = 0;
    for (const auto &locale : {"en-US", "vi-VN"}) {
        fake.config["locale"] = locale;
        fake.notify("config");
        check(QTest::qWaitFor([&] { return bridge.locale() == locale; }), "switch language");
        const bool vi = bridge.locale() == "vi-VN";
        check(bridge.help(false).contains(vi ? "Bật bảo vệ" : "Turn on protection"), "local usage guide");
        check(bridge.help(true).contains(vi ? "Mỗi dòng" : "one rule"), "local rules guide");
        for (bool rules : {false, true}) {
            const QString guide = bridge.help(rules);
            const QString clip = QString(rules ? "rule-demo" : "resa-demo") + (vi ? ".vi-VN.gif" : ".gif");
            check(!guide.contains("![") && guide.contains("https://github.com/clover1417/resa/blob/qt-ui/docs/" + clip),
                  "local guide links to the recording in the selected language");
        }
        for (const auto &theme : {"dark", "light"}) {
            fake.config["theme"] = theme;
            fake.notify("config");
            check(
                QTest::qWaitFor([&] { return win->property("dark").toBool() == (QString(theme) == "dark"); }),
                "theme");
            for (auto size : sizes) {
                win->resize(size);
                QTest::qWait(50);
                for (int i = 0; i < pages.size(); ++i) {
                    if (i == 5) {
                        fake.config["firstLaunch"] = true;
                        fake.notify("config");
                    } else if (i > 5)
                        click(win, "next");
                    else
                        win->setProperty("page", i);
                    QTest::qWait(255);
                    check(QTest::qWaitFor([&] { return !item(win, "body")->property("busy").toBool(); }, 500),
                          "page transition settles");
                    auto page = item(win, i >= 5 ? "intro" : pages[i]);
                    if (i >= 5)
                        check(page->property("step").toInt() == i - 5, "intro step");
                    check(page->width() <= size.width() && page->height() <= size.height(), "page size");
                    if (i == 0 || i == 1)
                        check(item(win, "requestHost")->width() >= 100, "request host is readable");
                    ++rendered;
                    verifyText(win->contentItem());
                    Labels labels;
                    verifyLayout(win->contentItem(), QRectF(QPointF(), size), labels);
                    check(labels.size() >= 3, "visible text geometry");
                    if (!shots.isEmpty()) {
                        auto img = win->grabWindow();
                        auto file = QString("%1/%2-%3-%4-%5x%6.png")
                                        .arg(shots, pages[i], locale, theme)
                                        .arg(size.width())
                                        .arg(size.height());
                        check(img.size() == size && img.save(file), file);
                    }
                }
                click(win, "next");
                check(!fake.config["firstLaunch"].toBool(), "complete intro");
                QTest::qWait(60);
            }
        }
    }
    qInfo() << "Rendered" << rendered << "page, size, theme and language combinations";
    fake.config["locale"] = "en-US";
    fake.config["theme"] = "dark";
    fake.notify("config");
    check(QTest::qWaitFor([&] { return bridge.locale() == "en-US" && win->property("dark").toBool(); }),
          "back to English");
    win->resize(900, 700);
    win->setProperty("page", 0);
    QTest::keyClick(win, Qt::Key_K, Qt::ControlModifier);
    QTest::qWait(300);
    verifyText(win->contentItem());
    if (!shots.isEmpty())
        check(win->grabWindow().save(shots + "/commands.png"), "command palette screenshot");
    QTest::mouseMove(win, QPoint(430, 213));
    QTest::qWait(60);
    QTest::keyClick(win, Qt::Key_Down);
    QTest::qWait(60);
    QTest::keyClick(win, Qt::Key_Return);
    check(QTest::qWaitFor([&] { return win->property("page").toInt() == 2; }),
          "keyboard navigation overrides a stationary pointer");
    QTest::qWait(180);
    QTest::keyClick(win, Qt::Key_K, Qt::ControlModifier);
    QTest::qWait(260);
    for (const char letter : QByteArray("rul"))
        QTest::keyClick(win, letter);
    QTest::keyClick(win, Qt::Key_Return);
    check(QTest::qWaitFor([&] { return win->property("page").toInt() == 3; }),
          "command palette opens a page");
    QTest::qWait(250);
    fake.calls.clear();
    click(win, "nav0");
    click(win, "protection");
    check(fake.calls.contains("StopProxy"), "protection");
    QTest::keyClick(win, Qt::Key_Space, Qt::ControlModifier);
    QTest::qWait(100);
    check(fake.calls.count("StartProxy") == 1, "hotkey");
    click(win, "nav0");
    QTest::keyClick(win, Qt::Key_Space);
    check(QTest::qWaitFor(
              [&] { return fake.calls.count("StopProxy") == 2 && bridge.status()["state"] == "off"; }),
          "space toggles from page");
    desktop.menu().actions().at(1)->trigger();
    check(QTest::qWaitFor([&] { return fake.calls.count("StartProxy") == 2; }), "tray toggles");
    win->resize(480, 600);
    QTest::qWait(80);
    click(win, "nav1");
    auto *requests = item(win, "requests");
    requests->setProperty("contentY", 120);
    QTest::qWait(80);
    const auto scrollOffset = [requests] {
        return requests->property("contentY").toDouble() - requests->property("originY").toDouble();
    };
    const auto previousOffset = scrollOffset();
    const auto rowHeight = item(win, "requestRow")->height();
    auto extra = fake.rows.last().toMap();
    extra["id"] = 13;
    fake.rows.prepend(extra);
    fake.notify("activity");
    check(QTest::qWaitFor([&] { return item(win, "requests")->property("count").toInt() == 11; }),
          "live updates");
    check(qAbs(scrollOffset() - previousOffset - rowHeight) < 1.0, "keep scrolled request after insertion");
    click(win, "blockedOnly");
    check(item(win, "requests")->property("count").toInt() == 2, "blocked only");
    item(win, "requestSearch")->setProperty("text", "analytics");
    QTest::qWait(50);
    check(item(win, "requests")->property("count").toInt() == 1, "activity search");
    click(win, "requestRow");
    QTest::qWait(180);
    verifyText(win->contentItem());
    click(win, "allowDomain");
    check(fake.calls.contains("AllowDomain"), "allow request domain");
    QTest::qWait(180);
    click(win, "nav2");
    item(win, "listSearch")->setProperty("text", "EasyPrivacy");
    QTest::qWait(50);
    check(item(win, "lists")->property("count").toInt() == 1, "remove duplicate list identities");
    item(win, "listSearch")->setProperty("text", "ABPVN");
    QTest::qWait(50);
    check(item(win, "lists")->property("count").toInt() == 1, "list search");
    click(win, "toggleList");
    check(fake.calls.contains("ToggleFilterList"), "toggle list");
    click(win, "newList");
    QTest::qWait(180);
    item(win, "listUrl")->setProperty("text", "https://local.test/list");
    verifyText(win->contentItem());
    click(win, "submitList");
    check(fake.calls.contains("AddFilterList"), "add filter list");
    QTest::qWait(180);
    click(win, "nav3");
    auto editor = item(win, "editor");
    editor->forceActiveFocus();
    editor->setProperty("text", "||tracker.test^");
    QTest::keyClick(win, Qt::Key_Space);
    QTest::qWait(340);
    check(fake.calls.contains("SetRules") && fake.calls.count("StopProxy") == 2, "save while typing");
    fake.status["dnsStatus"] = QVariantMap{{"mode", "failing"}, {"error", "offline"}};
    fake.notify("status");
    QTest::qWait(220);
    item(win, "dnsWarning");
    verifyText(win->contentItem());
    click(win, "nav4");
    check(item(win, "server")->isEnabled() && item(win, "routing")->isEnabled() &&
              bridge.status()["state"] == "on",
          "DNS and routing menus are enabled while filtering");
    click(win, "autostart");
    check(fake.calls.contains("SetAutostart"), "toggle autostart");
    auto *pictures = item(win, "pictureSettings");
    QTemporaryDir directory;
    check(directory.isValid(), "temporary picture directory");
    const auto sample = QUrl::fromLocalFile(directory.filePath("test picture.png"));
    QImage fixture(96, 64, QImage::Format_RGB32);
    fixture.fill(Qt::blue);
    check(fixture.save(sample.toLocalFile()) && bridge.readablePicture(sample), "read local PNG");
    check(!bridge.readablePicture(QUrl("https://example.org/image.png")), "only local files");
    pictures->setProperty("pickingOn", false);
    check(QMetaObject::invokeMethod(pictures, "choose", Q_ARG(QVariant, sample)) &&
              win->property("pictureOff").toUrl() == sample && win->property("pictureOn").toString().isEmpty(),
          "pick a picture for the off state only");
    check(QMetaObject::invokeMethod(item(win, "settings"), "openDNS"), "scroll to DNS settings");
    QTest::qWait(160);
    click(win, "server");
    auto *server = item(win, "server");
    auto *option = item(win, "serverOption3");
    check(option->property("text") == "Cloudflare" && !option->property("chosen").toBool(),
          "DNS menu renders readable labels separately from the selection");
    QTest::qWait(210);
    hover(option);
    check(QTest::qWaitFor([&] { return option->property("highlighted").toBool(); }) &&
              item(win, "serverOption1")->property("chosen").toBool(),
          "hover leaves the selected server checked");
    click(win, "serverOption3");
    check(QTest::qWaitFor([&] { return !server->property("expanded").toBool(); }) &&
              fake.calls.contains("SetDNSServer"), "selection sends DNS change and closes");
    click(win, "server");
    QTest::keyClick(win, Qt::Key_Escape);
    check(QTest::qWaitFor([&] { return !server->property("expanded").toBool(); }), "dismiss with Escape");
    check(bridge.status()["state"] == "on" && fake.calls.count("StopProxy") == 2,
          "changing DNS leaves protection on");
    bridge.toggle();
    check(QTest::qWaitFor([&] { return bridge.status()["state"] == "off"; }), "stop for picture check");
    QTest::keyClick(win, Qt::Key_Tab);
    check(win->property("page").toInt() == 0, "Tab wraps from settings to overview");
    QTest::keyClick(win, Qt::Key_Tab, Qt::ShiftModifier);
    check(win->property("page").toInt() == 4, "Shift+Tab wraps back to settings");
    QTest::keyClick(win, Qt::Key_2, Qt::ControlModifier);
    check(win->property("page").toInt() == 1, "Ctrl+2 switches to activity");
    QTest::keyClick(win, Qt::Key_1, Qt::ControlModifier);
    QTest::qWait(450);
    auto *picture = item(win, "overviewPicture");
    check(picture->property("source").toUrl() == sample &&
              qAbs(picture->width() / picture->height() - 1.5) < .04,
          "selected image keeps its aspect ratio");
    win->setProperty("animatePicture", false);
    check(picture->property("paused").toBool(), "pause the picture independently");
    win->setProperty("animatePicture", true);
    qInfo() << "PASS: parked train, custom pictures, DNS menu selection and keyboard dismissal";
    for (const auto &theme : {"dark", "light"}) {
        fake.config["theme"] = theme;
        fake.notify("config");
        check(QTest::qWaitFor([&] { return win->property("dark").toBool() == (QString(theme) == "dark"); },
                              1500),
              "change palette");
    }
    fake.peer->abort();
    const auto connections = fake.calls.count("GetConfig");
    check(QTest::qWaitFor([&] { return fake.calls.count("GetConfig") > connections; }), "reconnect");
    QPointer<QQuickWindow> old = win;
    win->close();
    check(QTest::qWaitFor([&] { return !desktop.hasScene() && !old; }), "release engine");
    desktop.menu().actions().first()->trigger();
    check(desktop.window() && desktop.window()->isVisible(), "show from tray");
    check(desktop.window()->property("pictureOff").toUrl() == sample, "picture persists after reopening");
    bool ended = false;
    QObject::connect(&bridge, &Bridge::finished, [&] { ended = true; });
    desktop.menu().actions().last()->trigger();
    check(QTest::qWaitFor([&] { return ended && fake.calls.contains("Quit"); }), "quit via tray");
    check(!warnings, "unexpected Qt warnings");
    qInfo() << "PASS: shortcuts, activity, filters, autosave, DNS, reconnect, scene destruction and tray";
    return 0;
}
