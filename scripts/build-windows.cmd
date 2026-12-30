@echo off
setlocal
pushd "%~dp0.." || exit /b 1
if not defined BUILD_DIR set "BUILD_DIR=build"
if not defined CARGO_TARGET_DIR set "CARGO_TARGET_DIR=%CD%\%BUILD_DIR%\native"
set "OUT=%CD%\%BUILD_DIR%\windows\app"
if not exist "%OUT%" mkdir "%OUT%" || goto failed
cmake -S ui -B "%BUILD_DIR%\windows" -G Ninja -DCMAKE_BUILD_TYPE=Release "-DCMAKE_RUNTIME_OUTPUT_DIRECTORY:PATH=%OUT%" || goto failed
python scripts\native.py build "%OUT%" || goto failed
cmake --build "%BUILD_DIR%\windows" --target resa || goto failed
windeployqt --release --qmldir ui --no-compiler-runtime "%OUT%\resa-desktop.exe" || goto failed
if not defined VCToolsRedistDir goto failed
for /D %%d in ("%VCToolsRedistDir%%VSCMD_ARG_TGT_ARCH%\Microsoft.VC*.CRT") do copy /Y "%%d\*.dll" "%OUT%\" >nul || goto failed
if not exist "%OUT%\msvcp140.dll" goto failed
python scripts\native.py stage "%OUT%" || goto failed
echo Built "%OUT%\resa-desktop.exe"
popd
exit /b 0
:failed
popd
exit /b 1
