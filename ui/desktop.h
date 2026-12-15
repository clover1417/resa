#pragma once

#include "bridge.h"
#include "windowprocess.h"
#include <QMenu>
#include <QQmlApplicationEngine>
#include <QQuickWindow>
#include <QSystemTrayIcon>
#include <functional>

class Desktop : public QObject {
    Q_OBJECT
public:
    explicit Desktop(Bridge &bridge,
                     std::function<bool()> trayAvailable = QSystemTrayIcon::isSystemTrayAvailable,
                     WindowProcess *process = nullptr);
    void show();
    QQuickWindow *window() const { return scene; }
    QMenu &menu() { return trayMenu; }
    bool hasScene() const { return engine != nullptr; }

signals:
    void closed();

private:
    void updateTray();
    WindowProcess *process;
    QString trayState;
    Bridge &bridge;
    std::function<bool()> trayAvailable;
    QSystemTrayIcon tray;
    QMenu trayMenu;
    QAction *showAction, *toggleAction, *quitAction;
    QQmlApplicationEngine *engine = nullptr;
    QQuickWindow *scene = nullptr;
};
