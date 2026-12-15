#pragma once

#include <QImage>
#include <QPainter>

namespace {
QImage stamp(const QString &part) {
    QImage art(32, 24, QImage::Format_ARGB32_Premultiplied);
    art.fill(Qt::transparent);
    QPainter p(&art);
    const QColor ink("#121427"), steel("#555879"), chalk("#fff1c9"), red("#ff7061"), gold("#ffc066"),
        jade("#68d9ba"), pine("#207271"), violet("#bca0ff"), plum("#614095");
    auto box = [&](int x, int y, int w, int h, QColor c) { p.fillRect(x, y, w, h, c); };
    auto line = [&](int x, int y, int u, int v, QColor c) {
        p.setPen(c);
        p.drawLine(x, y, u, v);
    };
    if (part == "gate") {
        box(2, 21, 28, 1, steel);
        box(5, 4, 4, 17, ink);
        box(6, 5, 2, 15, gold);
        for (int y = 8; y < 20; y += 5)
            box(6, y, 2, 2, ink);
        for (int i = -1; i <= 1; ++i) {
            line(3, 2 + i, 10, 7 + i, chalk);
            line(3, 7 + i, 10, 2 + i, chalk);
        }
        box(5, 4, 4, 2, red);
        for (int x : {1, 8}) {
            box(x, 8, 6, 5, ink);
            box(x + 1, 9, 4, 3, red);
            box(x + 2, 9, 2, 1, chalk);
        }
        box(4, 19, 6, 2, steel);
        box(25, 16, 2, 5, steel);
        box(24, 16, 4, 1, chalk);
    } else if (part == "bar") {
        box(5, 13, 25, 5, ink);
        box(6, 14, 23, 3, chalk);
        for (int x = 9; x < 28; x += 5)
            for (int y = 0; y < 3; ++y)
                box(x - y, 14 + y, 3, 1, red);
        box(6, 14, 2, 3, steel);
    } else if (part == "car") {
        box(3, 7, 22, 12, ink);
        box(4, 6, 20, 2, chalk);
        box(3, 8, 23, 10, jade);
        box(4, 9, 22, 5, pine);
        for (int x = 4; x < 19; x += 5) {
            box(x, 9, 4, 4, ink);
            box(x + 1, 10, 3, 3, QColor("#7f9eba"));
            box(x + 1, 10, 1, 2, chalk);
        }
        for (int y = 0; y < 6; ++y) {
            box(21, 8 + y, 4 + y, 1, ink);
            box(25 + y, 8 + y, 1, 1, chalk);
        }
        box(26, 14, 5, 3, jade);
        box(3, 15, 27, 1, chalk);
        box(28, 14, 3, 2, gold);
        box(3, 17, 27, 2, pine);
        for (int x : {6, 23})
            box(x, 19, 4, 1, steel);
        line(9, 5, 13, 2, steel);
        line(13, 2, 17, 5, chalk);
        box(10, 1, 7, 1, steel);
    } else if (part == "dial") {
        p.setPen(ink);
        p.setBrush(plum);
        p.drawEllipse(QRect(5, 2, 21, 21));
        p.setPen(violet);
        p.setBrush(ink);
        p.drawEllipse(QRect(6, 1, 19, 19));
        p.setPen(plum);
        p.drawEllipse(QRect(8, 3, 15, 15));
        for (int x : {11, 17}) {
            int y = x - 5;
            box(x, y, 3, 3, violet);
            box(x + 1, y + 1, 1, 1, ink);
        }
        for (int d = 0; d < 3; ++d)
            line(11 + d, 15, 18 + d, 6, chalk);
    } else if (part == "ticket") {
        box(4, 6, 24, 13, ink);
        box(5, 5, 22, 15, ink);
        for (int y = 6; y < 19; ++y) {
            int cut = qAbs(y - 12) < 2 ? 2 : 0;
            box(5 + cut, y, 22 - cut * 2, 1, gold);
        }
        box(7, 8, 10, 2, ink);
        box(7, 11, 6, 1, ink);
        box(7, 15, 11, 2, red);
        for (int y = 6; y <= 18; y += 2)
            box(20, y, 1, 1, ink);
        for (int y = 8; y <= 16; y += 3)
            box(22, y, 2, 2, ink);
    }
    return art;
}
} // namespace
