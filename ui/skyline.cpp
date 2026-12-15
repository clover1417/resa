#include "skyline.h"
#include "stamps.h"

#include <QPainter>
#include <QRandomGenerator>
#include <algorithm>
#include <cmath>

namespace {
constexpr int width = 640, height = 144;
constexpr int rail = 124;

// The tile is sampled at display resolution, independently of the pixel art.
QImage paper() {
    QImage tile(257, 257, QImage::Format_ARGB32_Premultiplied);
    QRandomGenerator noise(217);
    for (int y = 0; y < tile.height(); ++y) {
        auto *row = reinterpret_cast<QRgb *>(tile.scanLine(y));
        for (int x = 0; x < tile.width(); ++x) {
            int n = noise.bounded(36) - noise.bounded(36);
            row[x] = n > 0 ? qRgba(n, n, n, n) : qRgba(0, 0, 0, -n);
        }
    }
    return tile;
}

QImage station(int stop) {
    QImage strip(168, 24, QImage::Format_ARGB32_Premultiplied);
    strip.fill(Qt::transparent);
    const QColor colors[] = {"#67d6bd", "#ffcb6e", "#cba4fe", "#ff9473"};
    const QColor tint = colors[std::clamp(stop, 1, 4) - 1];
    QRandomGenerator random(751 + stop);
    QPainter p(&strip);
    const int sun = 72 + stop * 16;
    p.setPen(Qt::NoPen);
    p.setBrush(tint);
    p.drawEllipse(QPoint(sun, 11), 9, 9);
    for (int i = 0; i < 3; ++i)
        p.fillRect(sun - 24 + i * 11, 7 + i * 3, 17, 1, QColor(255, 246, 211, 155));
    for (int x = 0; x < strip.width(); ++x) {
        const int y = 13 + int(3 * std::sin((x + stop * 16) * .088) + 2 * std::sin(x * .22));
        p.fillRect(x, y, 1, 22 - y, QColor("#575782"));
    }
    for (int x = 0; x < strip.width();) {
        const int h = random.bounded(3, 11);
        const int w = random.bounded(3, 10);
        p.fillRect(x, 22 - h, w, h, QColor("#302f52"));
        p.fillRect(x + 1, 21 - h, w / 2, 1, QColor("#302f52"));
        for (int v = 23 - h; v < 20; v += 2)
            p.fillRect(x + random.bounded(w - 1), v, 2, 1, tint);
        x += w + 1;
    }
    p.setPen(QColor("#514666"));
    for (int x : {45, 155}) {
        p.drawLine(x, 3, x, 22);
        p.drawLine(x - 5, 6, x + 5, 6);
        p.drawLine(x - 3, 9, x + 3, 9);
    }
    for (int x = 0; x < strip.width(); ++x) {
        int y = 6 + qRound(5 * std::abs(std::sin((x - 45) * 3.14159 / 110)));
        p.drawPoint(x, y);
    }
    p.fillRect(0, 22, 168, 2, QColor("#43405c"));
    QLinearGradient fade(0, 0, 72, 0);
    fade.setColorAt(0, Qt::transparent);
    fade.setColorAt(1, Qt::black);
    p.setCompositionMode(QPainter::CompositionMode_DestinationIn);
    p.fillRect(strip.rect(), fade);
    return strip;
}

// A fixed pixel grid keeps the scenery, light sprites and train on the same track.
class City {
public:
    explicit City(bool day) : day(day) {}

    struct Horizon {
        QImage sky, clouds, landscape;
    };

    Horizon horizon() {
        // Keep the seeded drawing order independent of which layer Qt requests first.
        auto paint = [this](auto draw) {
            image.fill(Qt::transparent);
            painter.begin(&image);
            (this->*draw)();
            painter.end();
            return image;
        };
        return {paint(&City::sky), paint(&City::clouds), paint(&City::landscape)};
    }

    QImage render(const QString &layer) {
        if (layer == "sun")
            image = QImage(248, 248, QImage::Format_ARGB32_Premultiplied);
        image.fill(Qt::transparent);
        painter.begin(&image);
        if (layer == "train") {
            train();
        } else if (layer == "blossoms") {
            blossoms();
        } else if (layer == "near") {
            bridge();
            pole(562, 40);
            pole(612, 72);
            pole(352, 88);
            foreground();
        } else if (layer == "sun") {
            solarDisk();
        }
        painter.end();
        return image;
    }

private:
    void landscape() {
        mountain();
        hills();
        buildings();
        tower(405, 70);
        tower(524, 87);
    }

    void sky() {
        QLinearGradient sky(0, 0, 0, 108);
        sky.setColorAt(0, day ? "#60afc6" : "#121735");
        sky.setColorAt(.32, day ? "#97d4dc" : "#41478c");
        sky.setColorAt(.59, day ? "#ffe4b5" : "#b26998");
        sky.setColorAt(.81, day ? "#ffd796" : "#fc9376");
        sky.setColorAt(1, day ? "#ffc690" : "#ffd29a");
        painter.fillRect(image.rect(), sky);
        if (!day) {
            for (int i = 0; i < 340; ++i) {
                int x = rng.bounded(width), y = rng.bounded(81);
                painter.fillRect(x, y, 1, 1, QColor(251, 238, 221, rng.bounded(50, 224)));
            }
        }
    }

    void solarDisk() {
        const QPoint sun(124, 124);
        QRadialGradient halo(sun, 124);
        halo.setColorAt(0, day ? "#efffe3a1" : "#ecff9e68");
        halo.setColorAt(1, "#00ff9060");
        painter.fillRect(image.rect(), halo);
        painter.setPen(QColor(255, 235, 189, 64));
        painter.drawEllipse(sun, 58, 58);
        for (int i = 0; i < 104; ++i) {
            double angle = i * 6.2831853 / 104;
            int length = i % 13 == 0 ? 7 : i % 2 ? 1 : 3;
            auto point = [&](int r) {
                return sun + QPoint(qRound(std::cos(angle) * r), qRound(std::sin(angle) * r));
            };
            painter.drawLine(point(52), point(52 + length));
        }
        QLinearGradient disk(0, sun.y() - 46, 0, sun.y() + 28);
        disk.setColorAt(0, day ? "#fffde5" : "#fff2bb");
        disk.setColorAt(.5, day ? "#fffacf" : "#ffbd75");
        disk.setColorAt(1, day ? "#ffd578" : "#ff664c");
        painter.setPen(Qt::NoPen);
        painter.setBrush(disk);
        painter.drawEllipse(sun, 46, 46);
        for (int y : {-3, 4, 12, 21})
            painter.fillRect(sun.x() - 47, sun.y() + y, 94, y < 8 ? 1 : 2,
                             day ? QColor("#60ffb45b") : QColor("#a6ed7766"));
    }

    void clouds() {
        for (int i = 0; i < 24; i++) {
            int cx = rng.bounded(width), cy = rng.bounded(20, 88);
            if (cx > 390 && cx < 491 && cy < 50)
                continue;
            for (int j = 0; j < 11; ++j) {
                int offset = rng.bounded(-40, 40);
                int y = cy + rng.bounded(0, 5) - offset / 20;
                painter.fillRect(cx + offset, y, rng.bounded(6, 55), rng.bounded(1, 3),
                                 day ? QColor(255, 255, 238, 112) : QColor(253, 166, 157, 104));
            }
        }
    }

    void mountain() {
        const auto shade = day ? QColor("#507b9a") : QColor("#403566");
        const auto light = day ? QColor("#78a9b5") : QColor("#966098");
        const auto snow = day ? QColor("#fff5d5") : QColor("#ffc296");
        const auto ice = day ? QColor("#b4d8d4") : QColor("#c4839a");
        int offset = 0;
        for (int x = 210; x < 610; ++x) {
            int d = qAbs(x - 386);
            offset = std::clamp(offset + rng.bounded(-1, 2), -2, 2);
            int y = 43 + int(63 * (1 - std::exp(-std::max(0, d - 6) * .012))) + offset / 2;
            int cap = 58 + int(4 * std::sin(x * .29)) + rng.bounded(5);
            for (int v = y; v < 107; ++v) {
                double slope = (x - 386.) / (v - 31);
                bool ridge = std::sin(slope * 24) + std::cos(slope * 11) + rng.generateDouble() * .55 >
                             (x > 388 ? .28 : 1.93);
                bool frozen = v < cap || (ridge && v < cap + 8);
                QColor c = frozen ? (ridge || x > 388 ? snow : ice) : (ridge ? light : shade);
                painter.fillRect(x, v, 1, 1, c);
            }
        }
        for (int y = 60; y < 92; ++y) {
            if (y % 4 == 0)
                painter.fillRect(rng.bounded(300, 390), y, rng.bounded(14, 62), 1, QColor(255, 213, 187, 95));
        }
    }

    void blossoms() {
        QColor bark = day ? QColor("#29344c") : QColor("#12132d");
        for (int x = 511; x < width; ++x) {
            int y = int(0.20 * (width - x) + 4 * std::sin(x * .08));
            painter.fillRect(x, y, 1, 1 + (x - 511) / 14, bark);
            if (x % 9)
                continue;
            int u = x - rng.bounded(8, 40), v = y + rng.bounded(-31, 26);
            line(x, y + 3, u, v, bark);
            line(u + 9, v, u - 18, v - 4, bark);
            for (int i = 0; i < 82; ++i) {
                int px = u + rng.bounded(-19, 21), py = v + rng.bounded(-10, 9);
                if (px < 502)
                    continue;
                const QColor petals[] = {bark, day ? QColor("#a14f62") : QColor("#5a2447"),
                                         day ? QColor("#f5888e") : QColor("#c54168"),
                                         day ? QColor("#ffc5b2") : QColor("#fa766e"), QColor("#ffd8af")};
                painter.fillRect(px, py, rng.bounded(1, 6), rng.bounded(1, 4), petals[rng.bounded(4)]);
                if (rng.bounded(3) == 0)
                    painter.fillRect(px + 1, py - 1, 2, 1, petals[4]);
            }
        }
    }

    void hills() {
        for (int i = 0; i < 3; ++i) {
            int drift = 0;
            for (int x = 0; x < width; ++x) {
                drift = std::clamp(drift + rng.bounded(-1, 2), -4, 4);
                int y = 89 + 8 * i +
                        int(6 * std::sin(x * .044 + i * 1.5) + 4 * std::sin(x * .09 - i) +
                            9 * std::cos((x - 466) * .023)) +
                        drift;
                QColor c = day ? QColor(101 - i * 17, 138 - i * 17, 183 - i * 15)
                               : QColor(84 - i * 21, 67 - i * 12, 125 - i * 13);
                painter.fillRect(x, y, 1, height - y, c);
                if (i > 0 && rng.bounded(6) == 0)
                    painter.fillRect(x, y - 1, 1, 1, QColor(255, 210, 158, 175));
            }
        }
    }

    void buildings() {
        for (int z = 0; z < 3; ++z) {
            for (int x = 0; x < width;) {
                int w = rng.bounded(4 + z, 12 + z * 5);
                int h = rng.bounded(6, 26 - z * 3) + (rng.bounded(10) == 0 ? 12 : 0);
                int y = 112 + z * 9 - h;
                QColor wall = day ? QColor(78 - z * 20, 100 - z * 20, 145 - z * 22)
                                  : QColor(46 - z * 15, 44 - z * 10, 89 - z * 21);
                painter.fillRect(x, y, w, height - y, wall);
                painter.fillRect(x, y, w, 1, QColor(242, 168, 164, 100));
                painter.fillRect(x + 1, y - 2, w / 2, 2, wall);
                if (rng.bounded(5) == 0) {
                    painter.fillRect(x + 3, y - 8, 1, 8, wall);
                    painter.fillRect(x + 3, y - 8, 1, 1, QColor("#ff867d"));
                }
                painter.fillRect(x, y, w / 3, h, QColor(4, 7, 28, 56));
                for (int u = x + 1; u < x + w - 1; u += 3)
                    for (int v = y + 2; v < y + h; v += 3) {
                        if (rng.bounded(4) != 0)
                            continue;
                        auto light = rng.bounded(3) == 0 ? QColor("#77e5ef") : QColor("#ffd99f");
                        light.setAlpha(day ? 85 : rng.bounded(72, 246));
                        painter.fillRect(u, v, rng.bounded(1, 3), 1, light);
                    }
                x += w + rng.bounded(3);
            }
        }
    }

    void line(int x, int y, int u, int v, QColor c) {
        painter.setPen(c);
        painter.drawLine(x, y, u, v);
    }
    void tower(int x, int tip) {
        const auto c = day ? QColor("#434e77") : QColor("#232144");
        line(x, tip, x, tip + 19, c);
        for (int sign : {-1, 1}) {
            line(x, tip + 8, x + sign * 6, 118, c);
            line(x, tip + 18, x + sign * 7, tip + 18, c);
            line(x, tip + 12, x + sign * 4, tip + 12, c);
        }
        for (int y = tip + 12; y < 113; y += 6) {
            int r = (y - tip) / 8;
            line(x - r, y, x + r, y + 6, c);
            line(x + r, y, x - r, y + 6, c);
        }
        painter.fillRect(x, tip, 1, 2, QColor("#ff675e"));
    }

    void bridge() {
        const QColor steel("#111527");
        painter.fillRect(0, rail, width, 4, steel);
        painter.fillRect(0, rail, width, 1, QColor("#5f607d"));
        for (int x = 0; x < width; x += 38) {
            painter.fillRect(x, rail + 4, 4, 18, steel);
            line(x, rail + 13, x + 14, rail, steel);
            line(x, rail + 13, x - 14, rail, steel);
        }
        for (int x = 0; x < width; x += 40) {
            painter.fillRect(x, rail - 15, 1, 15, steel);
            line(x - 4, rail - 15, x + 4, rail - 15, steel);
        }
        line(0, rail - 14, width, rail - 14, steel);
    }

    void pole(int x, int y) {
        const QColor dark("#101326");
        painter.fillRect(x, y, 3, height - y, dark);
        for (int h : {4, 11, 21}) {
            int arm = h == 11 ? 13 : 9;
            painter.fillRect(x - arm, y + h, 2 * arm + 3, 2, dark);
            for (int d : {-arm + 1, -4, 5, arm})
                painter.fillRect(x + d, y + h - 3, 2, 4, dark);
            line(x - arm + 1, y + h + 1, x, y + h + 8, dark);
        }
        painter.fillRect(x - 5, y + 28, 6, 11, dark);
        painter.fillRect(x + 4, y + 24, 4, 8, dark);
        auto wire = [&](int endX, int endY, int dy, int sag) {
            int px = x, py = y + dy;
            for (int n = 1; n <= 64; n++) {
                double t = n / 64.;
                int u = x + qRound((endX - x) * t),
                    v = y + dy + qRound((endY - y) * t + 4 * t * (1 - t) * sag);
                line(px, py, u, v, dark);
                px = u;
                py = v;
            }
        };
        if (x == 562) {
            wire(352, 88, 4, 33);
            wire(352, 88, 11, 29);
            wire(352, 88, 21, 27);
            wire(612, 72, 4, 5);
            wire(612, 72, 11, 7);
            wire(612, 72, 21, 6);
            wire(645, 9, 4, 10);
            wire(645, 9, 11, 12);
            wire(645, 12, 21, 11);
        } else {
            for (int h : {4, 11, 21})
                wire(x == 352 ? 196 : 660, 100, h, 12);
        }
    }
    void foreground() {
        for (int x = 0; x < width; x++) {
            int y = 136 + int(4 * std::sin(x * .04)) - rng.bounded(4) - std::max(0, x - 551) / 3;
            painter.fillRect(x, y, 1, height - y, QColor("#0c1020"));
            if (rng.bounded(4) == 0)
                painter.fillRect(x, y - rng.bounded(1, 5), 1, 6, QColor("#0c1020"));
        }
    }

    void train() {
        for (int i = 0; i < 5; i++) {
            int x = i * 36;
            painter.fillRect(x, 0, 35, 8, QColor("#282f50"));
            painter.fillRect(x, 0, 35, 1, QColor("#fff5d0"));
            painter.fillRect(x, 5, 35, 2, QColor("#fa553b"));
            for (int j = 2; j <= 30; j += 4)
                painter.fillRect(x + j, 2, 3, 2, QColor("#ffe6ab"));
        }
        painter.fillRect(0, 5, 2, 1, QColor("#ff3454"));
        painter.fillRect(178, 4, 2, 2, QColor("#ffffff"));
    }
    bool day;
    QImage image{width, height, QImage::Format_ARGB32_Premultiplied};
    QPainter painter;
    QRandomGenerator rng{812};
};

QImage sunlight() {
    QImage rays(196, 196, QImage::Format_ARGB32_Premultiplied);
    rays.fill(Qt::transparent);
    QPainter p(&rays);
    p.translate(98, 98);
    p.setPen(Qt::NoPen);
    QRadialGradient light(0, 0, 98);
    light.setColorAt(0, QColor(255, 255, 213, 0));
    light.setColorAt(.42, QColor(255, 255, 213, 12));
    light.setColorAt(.47, QColor(255, 249, 197, 195));
    light.setColorAt(.53, QColor(255, 223, 154, 86));
    light.setColorAt(1, QColor(255, 190, 128, 0));
    p.fillRect(-98, -98, 196, 196, light);
    p.setBrush(light);
    for (int i = 0; i < 12; i++) {
        p.drawPolygon(QPolygon{{-2, -44}, {2, -44}, {10, -98}, {-8, -98}});
        p.drawPolygon(QPolygon{{4, -44}, {5, -44}, {14, -98}, {11, -98}});
        p.rotate(30);
    }
    return rays;
}

QImage sparkle(bool warm = false) {
    QImage star(17, 17, QImage::Format_ARGB32_Premultiplied);
    star.fill(Qt::transparent);
    QPainter p(&star);
    QRadialGradient glow(8.5, 8.5, 8.5);
    glow.setColorAt(0, warm ? QColor(255, 203, 94, 235) : QColor(200, 240, 255, 210));
    glow.setColorAt(1, warm ? QColor(255, 120, 58, 0) : QColor(102, 164, 255, 0));
    p.fillRect(star.rect(), glow);
    const auto beam = warm ? QColor("#fff3b3") : QColor("#e6fcff");
    p.fillRect(8, 3, 1, 11, beam);
    p.fillRect(5, 8, 7, 1, beam);
    p.fillRect(7, 7, 3, 3, QColor("#fff9de"));
    return star;
}

QImage meteor() {
    QImage trail(76, 34, QImage::Format_ARGB32_Premultiplied);
    trail.fill(Qt::transparent);
    QPainter p(&trail);
    for (int i = 0; i < 66; ++i) {
        int y = 25 - i / 3;
        int alpha = (66 - i) * 255 / 66;
        p.fillRect(8 + i, y - 1, 1, 3, QColor(124, 195, 255, alpha / 3));
        p.fillRect(8 + i, y, 1, 1, QColor(253, 252, 230, alpha));
        if (i % 11 == 4)
            p.fillRect(10 + i, y + 2 + i % 4, 1, 1, QColor(255, 231, 185, alpha));
    }
    p.drawImage(0, 17, sparkle());
    return trail;
}
} // namespace

QImage Skyline::requestImage(const QString &id, QSize *size, const QSize &) {
    if (id.startsWith("station/")) {
        const auto result = station(id.section('/', -1).toInt());
        *size = result.size();
        return result;
    }
    if (id == "paper" || id.startsWith("stamp/")) {
        const auto result = id == "paper" ? paper() : stamp(id.section('/', -1));
        *size = result.size();
        return result;
    }
    const auto layer = id.section('/', -1);
    const bool day = id.startsWith("day/");
    QImage result;
    if (layer == "sky" || layer == "far" || layer == "clouds") {
        static const auto night = City(false).horizon();
        static const auto morning = City(true).horizon();
        const auto &scene = day ? morning : night;
        result = layer == "sky" ? scene.sky : layer == "clouds" ? scene.clouds : scene.landscape;
    } else if (layer == "sunlight") {
        result = sunlight();
    } else if (layer == "sparkle" || layer == "glint") {
        result = sparkle(layer == "glint");
    } else if (layer == "meteor") {
        result = meteor();
    } else {
        result = City(day).render(layer);
    }
    if (id.endsWith("/train"))
        result = result.copy(0, 0, 180, 8);
    *size = result.size();
    return result;
}
