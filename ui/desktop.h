#pragma once

#include "bridge.h"
#include <QMenu>
#include <QQmlApplicationEngine>
#include <QQuickWindow>
#include <QSystemTrayIcon>
#include <functional>

class Desktop : public QObject {
    Q_OBJECT
public:
    explicit Desktop(Bridge &bridge,
                     std::function<bool()> trayAvailable = QSystemTrayIcon::isSystemTrayAvailable);
    void show();
    QQuickWindow *window() const { return scene; }
    QMenu &menu() { return trayMenu; }
    bool hasScene() const { return engine != nullptr; }

private:
    void updateTray();
    Bridge &bridge;
    std::function<bool()> trayAvailable;
    QSystemTrayIcon tray;
    QMenu trayMenu;
    QAction *showAction, *toggleAction, *quitAction;
    QQmlApplicationEngine *engine = nullptr;
    QQuickWindow *scene = nullptr;
};
