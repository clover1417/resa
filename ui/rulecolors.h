#pragma once
#include <QQuickTextDocument>
#include <QSyntaxHighlighter>

class RuleColors : public QSyntaxHighlighter {
    Q_OBJECT
    Q_PROPERTY(QQuickTextDocument *editor READ editor WRITE setEditor)
    Q_PROPERTY(bool dark READ dark WRITE setDark)
public:
    RuleColors() : QSyntaxHighlighter(static_cast<QObject *>(nullptr)) {}
    QQuickTextDocument *editor() const { return source; }
    void setEditor(QQuickTextDocument *document) {
        source = document;
        setDocument(document ? document->textDocument() : nullptr);
    }
    bool dark() const { return night; }
    void setDark(bool value) {
        night = value;
        rehighlight();
    }

protected:
    void highlightBlock(const QString &line) override {
        if (line.startsWith('!') || line.startsWith('[')) {
            setFormat(0, line.size(), QColor(night ? "#98a3bd" : "#5a6884"));
            return;
        }
        const bool exception = line.startsWith("@@");
        const auto start = exception ? 2 : 0;
        const QColor marker = exception ? QColor(night ? "#79f6d3" : "#006955")
                                        : QColor(night ? "#ff929c" : "#be3249");
        if (exception || line.mid(start, 2) == "||")
            setFormat(0, start + (line.mid(start, 2) == "||" ? 2 : 0), marker);
        const auto delimiter = line.indexOf('$');
        if (delimiter >= 0)
            setFormat(delimiter, line.size() - delimiter, QColor(night ? "#b69eff" : "#6851be"));
    }
private:
    bool night = true;
    QQuickTextDocument *source = nullptr;
};
