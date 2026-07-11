@echo off
REM ============================================================================
REM setup-feed.bat — Windows wrapper around setup-feed.sh (via WSL, git-bash, or PowerShell).
REM
REM Recommended: install Git for Windows and run through git-bash instead.
REM   bash scripts/setup-feed.sh path\to\feed.yaml
REM
REM Alternatively, if you have WSL:
REM   wsl bash scripts/setup-feed.sh path/to/feed.yaml
REM
REM This .bat delegates to WSL when present, falling back to git-bash if you
REM have one on PATH.
REM ============================================================================

setlocal ENABLEDELAYEDEXPANSION

REM Convert Windows path arg to unix-style for the shell script
set INPUT=%~1
set INPUT_UNIX=%INPUT:\=/%

where wsl >nul 2>nul
if %ERRORLEVEL% EQU 0 (
  wsl bash "%~dp0setup-feed.sh" "%INPUT_UNIX%"
  exit /b %ERRORLEVEL%
)

where bash >nul 2>nul
if %ERRORLEVEL% EQU 0 (
  bash "%~dp0setup-feed.sh" "%INPUT_UNIX%"
  exit /b %ERRORLEVEL%
)

echo Error: neither WSL nor bash found on PATH.
echo Install one of:
echo   - Git for Windows (provides git-bash) — https://git-scm.com/download/win
echo   - Windows Subsystem for Linux (WSL) — `wsl --install` in an admin PowerShell
exit /b 1
