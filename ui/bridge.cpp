#include "bridge.h"
#include <KColorSchemeManager>
#include <QApplication>
#include <QClipboard>
#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocale>
#include <QProcess>
#include <QUrl>

Bridge::Bridge(QString path, QString binary) : socketPath(std::move(path)), corePath(std::move(binary)) {
    setLanguage(QLocale::system().bcp47Name());
    retry.setSingleShot(true);
    refreshTimer.setSingleShot(true);
    saveTimer.setSingleShot(true);
    connect(&retry, &QTimer::timeout, this, &Bridge::connectCore);
    connect(&refreshTimer, &QTimer::timeout, this, &Bridge::refresh);
    connect(&saveTimer, &QTimer::timeout, this, &Bridge::flushRules);
    connect(&socket, &QLocalSocket::connected, this, [this] {
        retry.stop();
        launching = false;
        online = true;
        emit connectionChanged();
        if (quitting) {
            quitting = false;
            quit();
            return;
        }
        call("GetConfig");
        call("Status");
        if (watching)
            call("GetActivity");
        if (startPending)
            start();
        flushRules();
    });
    connect(&socket, &QLocalSocket::readyRead, this, &Bridge::receive);
    connect(&socket, &QLocalSocket::disconnected, this, &Bridge::lostConnection);
    core.setStandardOutputFile(QProcess::nullDevice());
    connect(&core, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart)
            failStartup(core.errorString());
    });
    connect(&core, &QProcess::finished, this, [this](int code, QProcess::ExitStatus) {
        const auto reason = QString::fromLocal8Bit(core.readAllStandardError()).trimmed();
        if (launching) {
            failStartup(reason.isEmpty() ? QString("exit code %1").arg(code) : reason);
        } else if (quitting && !online) {
            emit finished();
        }
    });
    connect(&socket, &QLocalSocket::errorOccurred, this, [this](QLocalSocket::LocalSocketError) {
        if (online || retry.isActive() || !failure.isEmpty() || (quitting && !launching))
            return;
        if (!launching && core.state() == QProcess::NotRunning && !corePath.isEmpty()) {
            launching = true;
            core.start(corePath, QStringList());
        }
        if (failure.isEmpty())
            retry.start(100);
    });
}

Bridge::~Bridge() {
    // The socket and process report their own teardown, by which time the other
    // members are gone. QProcess would also kill a core that is still running
    // before it could clear the system proxy.
    socket.disconnect(this);
    core.disconnect(this);
    if (core.state() != QProcess::NotRunning) {
        core.terminate();
        core.waitForFinished(5000);
    }
}

void Bridge::failStartup(const QString &reason) {
    launching = false;
    retry.stop();
    if (quitting) {
        emit finished();
        return;
    }
    failure = "zen-core: " + reason;
    emit connectionChanged();
}

void Bridge::retryStartup() {
    if (failure.isEmpty())
        return;
    failure.clear();
    emit connectionChanged();
    connectCore();
}

void Bridge::connectCore() {
    if ((!quitting || launching) && failure.isEmpty() && socket.state() == QLocalSocket::UnconnectedState)
        socket.connectToServer(socketPath);
}

void Bridge::lostConnection() {
    pending.clear();
    if (saving)
        dirty = true;
    saving = 0;
    online = false;
    emit connectionChanged();
    if (quitting) {
        if (core.state() == QProcess::NotRunning)
            emit finished();
        return;
    }
    // Only Stop and Quit turn protection off, so a core that goes away while it
    // is on gets it back. Once a minute, in case protecting is what kills it.
    const auto phase = state.value("state").toString();
    if (phase == "on" || phase == "starting") {
        if (!resumed.isValid() || resumed.hasExpired(60000)) {
            startPending = true;
            resumed.start();
        } else {
            emit message(text("qt.coreStopped"), true);
        }
    }
    retry.start(100);
}

void Bridge::call(const QString &method, const QVariantMap &params) {
    if (!online || quitting)
        return;
    QVariantMap args = params;
    if (method == "GetConfig")
        args["languages"] = QLocale::system().uiLanguages();
    pending.insert(++serial, method);
    QJsonObject req{{"jsonrpc", "2.0"},
                    {"method", method},
                    {"params", QJsonObject::fromVariantMap(args)},
                    {"id", serial}};
    socket.write(QJsonDocument(req).toJson(QJsonDocument::Compact) + '\n');
}

void Bridge::receive() {
    while (socket.canReadLine()) {
        const auto obj = QJsonDocument::fromJson(socket.readLine()).object();
        if (obj["method"] == "changed") {
            const QString topic = obj["params"].toObject()["topic"].toString();
            if (topic == "config")
                call("GetConfig");
            else if (topic == "status")
                call("Status");
            else if (topic == "activity" && watching) {
                needStatus = needHistory = true;
                if (!refreshTimer.isActive())
                    refreshTimer.start(120);
            } else if (topic == "activity" && !refreshTimer.isActive()) {
                needStatus = true;
                refreshTimer.start(400);
            }
            continue;
        }
        const int id = obj["id"].toInt();
        const QString method = pending.take(id);
        if (obj.contains("error")) {
            emit message(obj["error"].toObject()["message"].toString(), true);
            if (method == "SetRules" && saving == id) {
                saving = 0;
                dirty = true;
            }
            if (method != "GetConfig" && method != "Status")
                call("GetConfig");
            continue;
        }
        const auto result = obj["result"].toVariant();
        if (method == "GetConfig")
            loadConfig(result.toMap());
        else if (method == "Status") {
            if (state != result.toMap()) {
                state = result.toMap();
                emit statusChanged();
            }
        } else if (method == "GetActivity" && watching) {
            recent = result.toList();
            emit historyChanged();
        } else if (method == "ExportDebugData") {
            copy(result.toString());
            emit message(text("exportDebugDataButton.success"), false);
        } else if (method == "SetRules" && id == saving) {
            saving = 0;
            if (!dirty)
                draft = QString();
        } else if (method == "ImportCustomFilterLists")
            emit message(text("importFilterList.successMessage"), false);
        else if (method == "ExportCustomFilterLists")
            emit message(text("exportFilterList.successMessage"), false);
        else if (method == "UninstallCA")
            emit message(text("settings.ca.successMessage"), false);
    }
}

void Bridge::refresh() {
    if (needStatus)
        call("Status");
    if (watching && needHistory)
        call("GetActivity");
    needStatus = needHistory = false;
}

void Bridge::watchActivity(bool enabled) {
    watching = enabled;
    if (enabled)
        call("GetActivity");
    else {
        recent.clear();
        emit historyChanged();
    }
}

void Bridge::start() {
    startPending = !online;
    if (online)
        call("StartProxy");
}

void Bridge::toggle() {
    const auto phase = state.value("state").toString();
    if (phase == "on" || phase == "starting")
        call("StopProxy");
    else if (phase == "off")
        start();
}

void Bridge::quit() {
    if (quitting)
        return;
    if (!online) {
        quitting = true;
        if (!launching)
            emit finished();
        return;
    }
    flushRules();
    call("Quit");
    quitting = true;
}

void Bridge::editRules(const QString &rules) {
    draft = rules.isNull() ? QStringLiteral("") : rules;
    dirty = true;
    saveTimer.start(250);
}

void Bridge::flushRules() {
    if (!dirty || !online || quitting)
        return;
    dirty = false;
    saveTimer.stop();
    call("SetRules", {{"value", draft.split('\n')}});
    saving = serial;
}

void Bridge::copy(const QString &text) {
    QApplication::clipboard()->setText(text);
}
QString Bridge::host(const QString &url) const {
    return QUrl(url).host();
}
QString Bridge::filePath(const QUrl &url) const {
    return url.toLocalFile();
}

void Bridge::loadConfig(const QVariantMap &data) {
    auto next = data;
    if (!draft.isNull())
        next["rules"] = draft.split('\n');
    if (settings == next)
        return;
    const auto oldTheme = settings.value("theme");
    settings = next;
    const auto theme = settings.value("theme");
    if (oldTheme != theme) {
        auto manager = KColorSchemeManager::instance();
        manager->setAutosaveChanges(false);
        manager->activateSchemeId(theme == "dark" ? "BreezeDark" : theme == "light" ? "BreezeLight" : "");
    }
    const QString stored = settings.value("locale").toString();
    if (stored.isEmpty())
        call("SetLocale", {{"value", language}});
    else
        setLanguage(stored);
    emit configChanged();
}

QStringList Bridge::languages() const {
    QStringList result;
    const auto names = QDir(":/locales").entryList({"*.json"}, QDir::Files);
    for (const QString &file : names)
        result << file.chopped(5);
    return result;
}
QStringList Bridge::labels() const {
    QStringList result;
    const auto codes = languages();
    for (const auto &code : codes) {
        QLocale l(code);
        QString label = l.nativeLanguageName();
        if (code.startsWith("zh"))
            label += " (" + l.nativeTerritoryName() + ")";
        result << label;
    }
    return result;
}

static void flatten(QVariantMap &target, const QJsonObject &obj, const QString &prefix = {}) {
    for (auto it = obj.begin(); it != obj.end(); ++it) {
        if (it.value().isObject())
            flatten(target, it.value().toObject(), prefix + it.key() + '.');
        else if (!it.value().toString().isEmpty())
            target.insert(prefix + it.key(), it.value().toString());
    }
}

void Bridge::setLanguage(QString tag) {
    auto codes = languages();
    if (!codes.contains(tag)) {
        tag = QLocale(tag).name().replace('_', '-');
        if (!codes.contains(tag)) {
            const auto matches = codes.filter(tag.left(2) + "-");
            tag = matches.isEmpty() ? QStringLiteral("en-US") : matches.first();
        }
    }
    if (language == tag)
        return;
    language = tag;
    catalog.clear();
    for (const auto &code : {QStringLiteral("en-US"), language}) {
        QFile f(":/locales/" + code + ".json");
        if (f.open(QIODevice::ReadOnly))
            flatten(catalog, QJsonDocument::fromJson(f.readAll()).object());
    }
    emit languageChanged();
}

QString Bridge::text(const QString &key) const {
    return catalog.value(key, key).toString();
}
