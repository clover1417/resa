#include "records.h"
#include <QHash>

int Records::rowCount(const QModelIndex &parent) const {
    return parent.isValid() ? 0 : rows.size();
}

QHash<int, QByteArray> Records::roleNames() const {
    return {{Qt::UserRole, "record"}};
}

QVariant Records::data(const QModelIndex &index, int role) const {
    if (!index.isValid() || index.row() >= rows.size() || role != Qt::UserRole)
        return {};
    return rows.at(index.row());
}

QVariantMap Records::get(int row) const {
    return rows.value(row);
}

void Records::refresh(const QVariantList &items, const QString &key) {
    QHash<QString, int> remaining;
    for (const auto &item : items)
        ++remaining[item.toMap().value(key).toString()];

    int end = rows.size();
    for (int i = end - 1; i >= -1; --i) {
        if (i >= 0 && --remaining[rows.at(i).value(key).toString()] < 0)
            continue;
        if (i + 1 < end) {
            beginRemoveRows({}, i + 1, end - 1);
            rows.remove(i + 1, end - i - 1);
            endRemoveRows();
        }
        end = i;
    }

    // A burst of requests should cause just one insertion and one layout pass.
    int prefix = 0;
    while (prefix < items.size()) {
        auto &count = remaining[items.at(prefix).toMap().value(key).toString()];
        if (count <= 0)
            break;
        --count;
        ++prefix;
    }
    if (prefix) {
        beginInsertRows({}, 0, prefix - 1);
        rows.insert(0, prefix, {});
        for (int i = 0; i < prefix; ++i)
            rows[i] = items.at(i).toMap();
        endInsertRows();
    }
    for (int i = prefix; i < items.size(); ++i) {
        const auto item = items[i].toMap();
        const auto id = item.value(key);
        int pos = i;
        while (pos < rows.size() && rows.at(pos).value(key) != id)
            ++pos;
        if (pos == rows.size()) {
            beginInsertRows({}, i, i);
            rows.insert(i, item);
            endInsertRows();
            continue;
        }
        if (pos != i) {
            beginMoveRows({}, pos, pos, {}, i);
            rows.move(pos, i);
            endMoveRows();
        }
        if (rows.at(i) != item) {
            rows[i] = item;
            emit dataChanged(index(i), index(i), {Qt::UserRole});
        }
    }
}
