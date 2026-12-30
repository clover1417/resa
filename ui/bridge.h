#pragma once

#include <QElapsedTimer>
#include <QLocalSocket>
#include <QProcess>
#include <QTimer>
#include <QUrl>
#include <QVariantMap>

class Bridge : public QObject {
    Q_OBJECT
    Q_PROPERTY(QVariantMap config READ config NOTIFY configChanged)
    Q_PROPERTY(QVariantMap status READ status NOTIFY statusChanged)
    Q_PROPERTY(QVariantMap strings READ strings NOTIFY languageChanged)
    Q_PROPERTY(QVariantList history READ history NOTIFY historyChanged)
    Q_PROPERTY(bool connected READ connected NOTIFY connectionChanged)
    Q_PROPERTY(QString startupError READ startupError NOTIFY connectionChanged)
    Q_PROPERTY(QString locale READ locale NOTIFY languageChanged)
    Q_PROPERTY(QStringList languages READ languages CONSTANT)
    Q_PROPERTY(QStringList labels READ labels CONSTANT)

public:
    explicit Bridge(QString socketPath, QString corePath);
    ~Bridge() override;
    void connectCore();

    void setWindowClient() { windowClient = true; }

    bool isWindowClient() const { return windowClient; }

    void setOwnerError(const QString &error);
    QString drain();
    Q_INVOKABLE void retryStartup();
    QString startupError() const { return failure; }
    Q_INVOKABLE void watchActivity(bool enabled, bool overview = false);
    void start();
    Q_INVOKABLE void quit();
    QVariantMap config() const { return settings; }
    QVariantMap status() const { return state; }
    QVariantMap strings() const { return catalog; }
    QVariantList history() const { return recent; }
    QString locale() const { return language; }
    bool connected() const { return ready; }
    QStringList languages() const;
    QStringList labels() const;
    QString text(const QString &key) const;
    Q_INVOKABLE void call(const QString &method, const QVariantMap &params = {});
    Q_INVOKABLE void toggle();
    Q_INVOKABLE void copy(const QString &text);
    Q_INVOKABLE void openPictures() const;
    Q_INVOKABLE QString help(bool rules) const;
    Q_INVOKABLE bool readablePicture(const QUrl &url) const;
    Q_INVOKABLE QUrl mascot(const QString &state) const;
    Q_INVOKABLE QString host(const QString &url) const;
    Q_INVOKABLE QString filePath(const QUrl &url) const;
    Q_INVOKABLE QString ruleText() const;
    Q_INVOKABLE void editRules(const QString &rules);
    Q_INVOKABLE void flushRules();

signals:
    void statusChanged();
    void configChanged();
    void languageChanged();
    void historyChanged();
    void connectionChanged();
    void message(const QString &text, bool error);
    void finished();
    void retryRequested();
    void quitRequested();

private:
    void receive();
    void lostConnection();
    void failStartup(const QString &reason);
    void loadConfig(const QVariantMap &data);
    bool rulesManaged() const;
    void setLanguage(QString locale);
    void refresh();
    QString socketPath, corePath, language, failure, historyMethod;
    QProcess core;
    bool launching = false, windowClient = false;
    QLocalSocket socket;
    QTimer retry, refreshTimer, saveTimer;
    QElapsedTimer resumed;
    QHash<int, QString> pending;
    int serial = 0;
    QVariantMap settings, state, catalog;
    QVariantList recent;
    bool online = false, ready = false, startPending = false, quitting = false, watching = false;
    bool needStatus = false, needHistory = false, dirty = false;
    QString draft;
    int saving = 0;
};
