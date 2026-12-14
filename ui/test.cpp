#include "desktop.h"
#include <KIconTheme>
#include <QQuickStyle>

#include <QApplication>
#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocalServer>
#include <QQuickItem>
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
                    else if (method == "GetActivity")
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
            {"version", "0.31.2-qt"},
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
            rows << QVariantMap{
                {"id", 12 - i},
                {"kind", kinds[i]},
                {"url", "https://" + hosts[i] + "/articles/updates"},
                {"method", i == 3 ? "POST" : "GET"},
                {"time", QDateTime(QDate(2026, 1, 1), QTime(10, 32, 51 - i)).toMSecsSinceEpoch()},
                {"process", QVariantMap{{"id", 235},
                                        {"name", i % 3 ? "Firefox" : "Chromium"},
                                        {"diskPath", "/usr/bin/browser"}}},
                {"rules",
                 QVariantList{QVariantMap{{"filterName", "EasyList"}, {"rawRule", "||ads.example.org^"}}}}};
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

static void verifyLayout(QQuickItem *item, QRectF viewport, Labels &labels) {
    if (!item->isVisible() || item->opacity() == 0 || viewport.isEmpty())
        return;
    const auto bounds = item->mapRectToScene(item->boundingRect());
    if (item->clip())
        viewport = viewport.intersected(bounds);
    const auto label = item->property("text").toString();
    if (!label.isEmpty() && item->property("contentWidth").isValid() &&
        (item->inherits("QQuickText") || item->inherits("QQuickTextInput") ||
         item->inherits("QQuickTextEdit"))) {
        const qreal height = item->property("contentHeight").toReal();
        const qreal width = item->property("contentWidth").toReal();
        const QRectF ink(bounds.x(), bounds.y() + (bounds.height() - height) / 2, width, height);
        const auto visible = viewport.intersected(ink);
        if (visible.height() > 1 && visible.width() > 1) {
            if (visible.height() + 1 < height || visible.width() + 1 < width)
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
        verifyLayout(child, viewport, labels);
}

static int testRunningCore() {
    const auto home = qEnvironmentVariable("HOME");
    const auto runtime = qEnvironmentVariable("XDG_RUNTIME_DIR");
    check(home.startsWith("/tmp/zen-qt-test.") && runtime == home + "/runtime", "isolated runtime");
    Bridge bridge(runtime + "/zen-qt.sock", "");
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
    click(win, "nav3");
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
    const auto config = home + "/.config/zen";
    check(home.startsWith("/tmp/zen-qt-test.") && runtime == home + "/runtime" &&
              qEnvironmentVariable("XDG_CONFIG_HOME") == home + "/.config",
          "isolated runtime");
    check(QDir().mkpath(config), "test config directory");
    QFile broken(config + "/config.json");
    check(broken.open(QIODevice::WriteOnly | QIODevice::NewOnly), "fresh config");
    broken.write("{bad json");
    broken.close();
    Bridge bridge(runtime + "/zen-qt.sock", QApplication::applicationDirPath() + "/zen-core");
    Desktop desktop(bridge);
    bridge.connectCore();
    QTest::qWait(3200);
    check(desktop.window() && desktop.window()->isVisible(), "startup failure opens the hidden window");
    desktop.window()->resize(480, 600);
    QTest::qWait(150);
    QFile log(home + "/.local/share/zen/logs/application.log");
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
    check(QTest::qWaitFor([&] { return ended; }) && !QFile::exists(runtime + "/zen-qt.sock"),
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

int main(int argc, char **argv) {
    KIconTheme::initTheme();
    QQuickStyle::setStyle("org.kde.desktop");
    QApplication app(argc, argv);
    check(app.platformName() == "offscreen", "use scripts/isolated");
    qInstallMessageHandler(collect);
    if (app.arguments().contains("--no-tray"))
        return testNoTrayClose();
    if (app.arguments().contains("--bad-config"))
        return testStartupFailure();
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
    const QStringList pages{"overview", "activity", "filters",  "rules",
                            "settings", "intro",    "regional", "connect"};
    for (const auto &locale : {"en-US", "vi-VN"}) {
        fake.config["locale"] = locale;
        fake.notify("config");
        check(QTest::qWaitFor([&] { return bridge.locale() == locale; }), "switch language");
        for (auto size : {QSize(480, 600), QSize(1280, 800)}) {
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
                QTest::qWait(120);
                auto page = item(win, i >= 5 ? "intro" : pages[i]);
                if (i >= 5)
                    check(page->property("step").toInt() == i - 5, "intro step");
                check(page->width() <= size.width() && page->height() <= size.height(), "page size");
                verifyText(win->contentItem());
                Labels labels;
                verifyLayout(win->contentItem(), QRectF(QPointF(), size), labels);
                check(labels.size() >= 3, "visible text geometry");
                if (!shots.isEmpty()) {
                    auto img = win->grabWindow();
                    auto file = QString("%1/%2-%3-%4x%5.png")
                                    .arg(shots, pages[i], locale)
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
    qInfo() << "Rendered 32 page, size and language combinations";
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
    auto extra = fake.rows.last().toMap();
    extra["id"] = 13;
    fake.rows.prepend(extra);
    fake.notify("activity");
    check(QTest::qWaitFor([&] { return item(win, "requests")->property("count").toInt() == 11; }),
          "live updates");
    check(requests->property("contentY").toDouble() > 120, "keep scrolled request after insertion");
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
    check(!item(win, "server")->isEnabled(), "DNS locked during filtering");
    bridge.toggle();
    check(QTest::qWaitFor([&] { return item(win, "server")->isEnabled(); }), "DNS editable when stopped");
    click(win, "autostart");
    check(fake.calls.contains("SetAutostart"), "toggle autostart");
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
    bool ended = false;
    QObject::connect(&bridge, &Bridge::finished, [&] { ended = true; });
    desktop.menu().actions().last()->trigger();
    check(QTest::qWaitFor([&] { return ended && fake.calls.contains("Quit"); }), "quit via tray");
    check(!warnings, "unexpected Qt warnings");
    qInfo() << "PASS: shortcuts, activity, filters, autosave, DNS, reconnect, scene destruction and tray";
}
