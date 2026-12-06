@echo off
setlocal enabledelayedexpansion
rem Lili BIM: build the desktop app and the command line on Windows.
rem
rem Two paths, and the script says which one it took:
rem   1. the normal release build;
rem   2. if rustc dies for want of memory, the same build with the heaviest crate
rem      (bimcraft-core) at opt-level 0, no debug info and no incremental cache.
rem
rem Every cargo command it runs is printed, so a failure is diagnosable from the
rem terminal it failed in.

cd /d "%~dp0"

echo === Lili BIM build ===
echo.

rem ---- the toolchain -------------------------------------------------------
where cargo >nul 2>nul
if errorlevel 1 (
  echo cargo is not on PATH: installing Rust with rustup, once, from https://win.rustup.rs
  echo This needs a network connection and takes a few minutes.
  if not exist "%TEMP%\rustup-init.exe" (
    powershell -NoProfile -ExecutionPolicy Bypass -Command "Invoke-WebRequest -UseBasicParsing -Uri https://win.rustup.rs/x86_64 -OutFile '%TEMP%\rustup-init.exe'"
  )
  if not exist "%TEMP%\rustup-init.exe" (
    echo ERROR: rustup-init.exe could not be downloaded. Get it from https://rustup.rs and run it, then start this again.
    exit /b 1
  )
  "%TEMP%\rustup-init.exe" -y --default-toolchain stable --profile minimal
  if errorlevel 1 (
    echo ERROR: rustup could not install Rust. Run %TEMP%\rustup-init.exe by hand and read its message.
    exit /b 1
  )
  set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
)
where cargo >nul 2>nul
if errorlevel 1 (
  echo ERROR: cargo is still not on PATH after the install. Open a new terminal and run this again.
  exit /b 1
)
for /f "delims=" %%v in ('cargo --version 2^>nul') do set "CARGO_VERSION=%%v"
for /f "delims=" %%v in ('rustc --version 2^>nul') do set "RUSTC_VERSION=%%v"
echo %CARGO_VERSION%
echo %RUSTC_VERSION%

rem The workspace needs Rust 1.95 or newer (edition 2024, egui 0.36).
for /f "tokens=2 delims= " %%v in ("%RUSTC_VERSION%") do set "RUSTC_NUM=%%v"
for /f "tokens=1,2 delims=." %%a in ("%RUSTC_NUM%") do (
  set "RUST_MAJOR=%%a"
  set "RUST_MINOR=%%b"
)
if %RUST_MAJOR% LSS 1 (
  echo ERROR: Rust %RUSTC_NUM% is too old; this needs 1.95 or newer. Run: rustup update stable
  exit /b 1
)
if %RUST_MAJOR% EQU 1 if %RUST_MINOR% LSS 95 (
  echo ERROR: Rust %RUSTC_NUM% is too old; this needs 1.95 or newer. Run: rustup update stable
  exit /b 1
)

rem ---- the vendored crates ------------------------------------------------
rem A vendored copy has to be the release it claims to be. Its digest covers
rem Cargo.lock, so running cargo inside one rewrites the lock and the copy
rem silently stops matching; the check below is what notices. It needs no git
rem and no checkout: tools\verify-tree.mjs reads the files and hashes them.
if /i "%~1"=="/novendorcheck" (
  echo.
  echo WARNING: the vendored-crate check is SKIPPED because /novendorcheck was given.
  echo          Nothing has verified that crates\lili-interop is the release it claims to be.
  echo          Run this script without that argument to check it.
  echo.
  goto vendorschecked
)
where node >nul 2>nul
if errorlevel 1 (
  echo.
  echo WARNING: the vendored-crate check is SKIPPED: node is not on PATH.
  echo          Nothing has verified that crates\lili-interop is the release it claims to be.
  echo          Install Node LTS and run this again to have it checked.
  echo          The build below is unaffected; only the check is missing.
  echo.
  goto vendorschecked
)
for %%c in ("crates\lili-interop") do (
  set "WANT="
  for /f "tokens=2 delims==" %%h in ('findstr /b /c:"tree_sha256" "%%~c\VENDORED.toml"') do set "WANT=%%h"
  set "WANT=!WANT: =!"
  set "WANT=!WANT:"=!"
  if "!WANT!"=="" (
    echo ERROR: %%~c has no tree_sha256 in its VENDORED.toml, so it cannot be checked.
    exit /b 1
  )
  node tools\verify-tree.mjs "%%~c" "!WANT!" >nul 2>nul
  if errorlevel 1 (
    echo ERROR: %%~c is not the vendored copy it claims to be.
    echo   node tools\verify-tree.mjs "%%~c" "!WANT!"
    echo   names the files that differ. Restore the copy; do not edit the digest to match.
    exit /b 1
  )
  echo vendored %%~c: OK
)
:vendorschecked
echo.

rem ---- the machine ---------------------------------------------------------
rem bimcraft-core is a single large crate: rustc wants roughly 2.5 GB to compile it
rem at the release optimisation level. Below that, take the low-memory path first
rem rather than fail once and start over.
set "RAM_MB=0"
for /f "skip=1 tokens=1" %%m in ('wmic ComputerSystem get TotalPhysicalMemory 2^>nul') do (
  if not "%%m"=="" if "!RAM_MB!"=="0" set /a RAM_MB=%%m/1048576
)
if "%RAM_MB%"=="0" (
  for /f "delims=" %%m in ('powershell -NoProfile -Command "[int]((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory/1MB)" 2^>nul') do set "RAM_MB=%%m"
)
set "CORES=%NUMBER_OF_PROCESSORS%"
echo RAM: %RAM_MB% MB, cores: %CORES%
echo.

set "LOW_MEMORY=0"
if not "%RAM_MB%"=="0" if %RAM_MB% LSS 6000 (
  echo This machine has less than 6 GB, so the low-memory path is used from the start.
  set "LOW_MEMORY=1"
)

rem ---- build ---------------------------------------------------------------
set "LOW_MEMORY_FLAGS=--config profile.release.package.bimcraft-core.opt-level=0"
set "CARGO_PROFILE_RELEASE_DEBUG=0"
set "CARGO_INCREMENTAL=0"

if "%LOW_MEMORY%"=="1" goto lowmemory

echo Path 1 of 2: normal release build
echo cargo build --release --bin bimcraft --bin bimcraft-cli
echo.
cargo build --release --bin bimcraft --bin bimcraft-cli
if not errorlevel 1 goto built

echo.
echo The normal build failed. If it failed for want of memory, the low-memory path may still
echo produce the executables; if it failed on a code error, it will fail there too and print
echo the same line.

:lowmemory
echo.
echo Path 2 of 2: low-memory build (bimcraft-core at opt-level 0, no debug info, no incremental)
echo set CARGO_PROFILE_RELEASE_DEBUG=0 ^&^& set CARGO_INCREMENTAL=0
echo cargo build --release --bin bimcraft --bin bimcraft-cli %LOW_MEMORY_FLAGS%
echo.
cargo build --release --bin bimcraft --bin bimcraft-cli %LOW_MEMORY_FLAGS%
if errorlevel 1 (
  echo.
  echo ERROR: both build paths failed. The lines above name the crate and the reason.
  echo If the reason is a rustc error, it is a code problem, not this machine.
  exit /b 1
)

:built
rem The two executables go beside this script too, so the package that holds it
rem carries a runnable copy next to the source.
if not exist "dist" mkdir "dist"
copy /y "target\release\bimcraft.exe" "dist\bimcraft.exe" >nul
if errorlevel 1 (
  echo ERROR: target\release\bimcraft.exe was not built, so there is nothing to copy.
  exit /b 1
)
copy /y "target\release\bimcraft-cli.exe" "dist\bimcraft-cli.exe" >nul
echo.
echo Built:
echo   target\release\bimcraft.exe       the desktop app
echo   target\release\bimcraft-cli.exe   the command line
echo   dist\bimcraft.exe                  a copy beside this script
echo   dist\bimcraft-cli.exe              a copy beside this script
echo.
echo Try the sample house:
echo   target\release\bimcraft.exe --sample
echo.
endlocal
exit /b 0
