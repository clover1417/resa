#pragma once

#include <QString>

struct Endpoints {
    QString core;
    QString activation;
    QString lock;
};

Endpoints endpoints();
QString executable(const QString &name);
