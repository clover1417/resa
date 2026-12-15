#pragma once

#include "windowprocess.h"

// Desktops with a StatusNotifier host can own the tray without a GUI connection.
#ifdef Q_OS_LINUX
bool hasStatusNotifierHost();
void registerStatusNotifier(Bridge &bridge, WindowProcess &windows);
#else
inline bool hasStatusNotifierHost() {
    return false;
}

inline void registerStatusNotifier(Bridge &, WindowProcess &) {
}
#endif
