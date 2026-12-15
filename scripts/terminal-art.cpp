// Export the desktop layers once. A CLI-only build needs no Qt installation.
#include "skyline.h"
#include <QPainter>

int main() {
    Skyline sky;
    QSize size;
    auto layer = [&](const QString &id) { return sky.requestImage("night/" + id, &size, {}); };
    QImage horizon = layer("sky");
    QPainter p(&horizon);
    p.drawImage(316, -62, layer("sun"));
    p.drawImage(0, 0, layer("clouds"));
    p.drawImage(0, 0, layer("far"));
    p.drawImage(0, 0, layer("near"));
    p.drawImage(0, 0, layer("blossoms"));
    p.end();
    return horizon.save("core/art/dusk.png") && layer("train").save("core/art/train.png") ? 0 : 1;
}
