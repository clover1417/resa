#pragma once

#include <QAbstractListModel>
#include <QVariant>

class Records : public QAbstractListModel {
    Q_OBJECT
public:
    using QAbstractListModel::QAbstractListModel;
    int rowCount(const QModelIndex &parent = {}) const override;
    QHash<int, QByteArray> roleNames() const override;
    QVariant data(const QModelIndex &index, int role) const override;
    Q_INVOKABLE QVariantMap get(int row) const;
    Q_INVOKABLE void refresh(const QVariantList &items, const QString &key);

private:
    QList<QVariantMap> rows;
};
