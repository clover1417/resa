#pragma once

#include <QQuickImageProvider>

class Skyline final : public QQuickImageProvider {
  public:
    Skyline() : QQuickImageProvider(Image) {}
    QImage requestImage(const QString &id, QSize *size, const QSize &requestedSize) override;
};
