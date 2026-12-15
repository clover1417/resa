#include "endpoints.h"

#include <QCoreApplication>
#include <QDir>
#include <QStandardPaths>

#ifdef Q_OS_WIN
#include <qt_windows.h>
#include <sddl.h>

static QString userId() {
    HANDLE token;
    if (!OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token))
        qFatal("Cannot open process token");
    DWORD length = 0;
    GetTokenInformation(token, TokenUser, nullptr, 0, &length);
    QByteArray buffer(length, Qt::Uninitialized);
    if (!GetTokenInformation(token, TokenUser, buffer.data(), length, &length))
        qFatal("Cannot read the current user");
    CloseHandle(token);
    LPWSTR sid = nullptr;
    if (!ConvertSidToStringSidW(reinterpret_cast<TOKEN_USER *>(buffer.data())->User.Sid, &sid))
        qFatal("Cannot read the current SID");
    const auto result = QString::fromWCharArray(sid);
    LocalFree(sid);
    return result;
}
#endif

Endpoints endpoints() {
#ifdef Q_OS_WIN
    const auto id = userId();
    QDir dir(QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation));
    if (!dir.mkpath("."))
        qFatal("Cannot create the desktop lock directory");
    return {"resa-core-" + id, "resa-ui-" + id, dir.filePath("resa-ui.lock")};
#else
    const auto runtime = qEnvironmentVariable("XDG_RUNTIME_DIR");
    if (!QDir::isAbsolutePath(runtime))
        qFatal("XDG_RUNTIME_DIR must be set");
    return {runtime + "/resa.sock", runtime + "/resa-ui.sock", runtime + "/resa-ui.sock.lock"};
#endif
}

QString executable(const QString &name) {
    auto path = QCoreApplication::applicationDirPath() + "/" + name;
#ifdef Q_OS_WIN
    path += ".exe";
#endif
    return path;
}
