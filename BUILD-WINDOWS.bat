@echo off
setlocal
cd /d "%~dp0"
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
where cargo >nul 2>&1 || (echo Install Rust from https://rustup.rs/ first. & pause & exit /b 1)
rustup target add x86_64-pc-windows-msvc || goto fail
rem Use the original OpenMTM2 icon art, as the upstream release script does.
set "OMC_WIN_ICON=%CD%\openmetalcrush.ico"
if not exist "%OMC_WIN_ICON%" (
    powershell -NoProfile -ExecutionPolicy Bypass -File "%CD%\tools\release\prepare-icon.ps1" || goto fail
)
cargo build --release --locked --target x86_64-pc-windows-msvc -p openmetalcrush || goto fail
echo EXE: %CD%\target\x86_64-pc-windows-msvc\release\openmetalcrush.exe
pause
exit /b 0
:fail
echo Build failed. Check the errors above.
pause
exit /b 1
