@echo off
setlocal
REM Builds BIMCraft on Windows, wall types included, and checks the parts that could be checked on the machine they were
REM written on before it does.
REM
REM   build.cmd        builds the desktop app in release
REM   build.cmd test   runs the wall-types crate's tests and the review card's harness first, then builds
REM
REM Needs Rust 1.95 or later (https://rustup.rs) and the MSVC linker, which comes with the Visual Studio Build Tools'
REM "Desktop development with C++". No other setup. The build is long the first time: it compiles the whole app.

where cargo >nul 2>nul
if errorlevel 1 (
  echo cargo is not on PATH. Install Rust from https://rustup.rs and open a new Command Prompt.
  exit /b 1
)

if /i "%~1"=="test" (
  echo == bimcraft-walltypes tests
  cargo test -p bimcraft-walltypes -j 1
  if errorlevel 1 exit /b 1
  echo == the review card's harness
  pushd crates\walltypes\harness
  cargo test -j 1
  if errorlevel 1 (
    popd
    exit /b 1
  )
  popd
)

echo == building the desktop app
cargo build --release -p bimcraft
if errorlevel 1 exit /b 1

echo.
echo Built: target\release\bimcraft.exe
echo Open it, then: Manage tab ^> Wall Types.
endlocal
