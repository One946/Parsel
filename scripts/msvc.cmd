@echo off
rem Runs a command inside the MSVC x64 developer environment, with Ninja as the
rem CMake generator. Needed on Windows to build the Motore's `cuda` feature:
rem the CUDA installer often does not register its MSBuild integration with
rem VS Build Tools ("No CUDA toolset found"), and Ninja does not need it.
rem
rem   scripts\msvc.cmd pnpm tauri dev
rem   scripts\msvc.cmd cargo test --workspace

setlocal
set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
for /f "usebackq delims=" %%i in (`"%VSWHERE%" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VSDIR=%%i"
if not defined VSDIR (
  echo msvc: Visual Studio C++ build tools not found >&2
  exit /b 1
)
call "%VSDIR%\VC\Auxiliary\Build\vcvars64.bat" >nul || exit /b 1
set "CMAKE_GENERATOR=Ninja"
%*
