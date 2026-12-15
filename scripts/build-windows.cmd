@echo off
setlocal
pushd "%~dp0.." || exit /b 1
set "OUT=%CD%\build\windows\app"
if not exist "%OUT%" mkdir "%OUT%" || goto failed
go build -tags prod -ldflags "-s -w -H=windowsgui -X github.com/clover1417/resa/internal/config.Version=local" -o "%OUT%\resa-core.exe" ./cmd/resa-core || goto failed
cmake -S ui -B build/windows -G Ninja -DCMAKE_BUILD_TYPE=Release "-DCMAKE_RUNTIME_OUTPUT_DIRECTORY:PATH=%OUT%" || goto failed
cmake --build build/windows --target resa || goto failed
windeployqt --release --qmldir ui "%OUT%\resa.exe" || goto failed
copy /Y LICENSE "%OUT%\" >nul || goto failed
copy /Y COPYING.md "%OUT%\" >nul || goto failed
copy /Y ui\fonts\*.txt "%OUT%\" >nul || goto failed
echo Built "%OUT%\resa.exe"
popd
exit /b 0
:failed
popd
exit /b 1
