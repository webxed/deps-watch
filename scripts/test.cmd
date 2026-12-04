@echo off
rem Windows entry point for the check runner.
rem Prefers PowerShell 7 (pwsh) and falls back to Windows PowerShell.
rem
rem Usage:
rem   scripts\test.cmd
rem   scripts\test.cmd -Release
setlocal
set "PS_FILE=%~dp0test.ps1"
where pwsh >nul 2>nul
if %ERRORLEVEL% EQU 0 (
    pwsh -NoProfile -ExecutionPolicy Bypass -File "%PS_FILE%" %*
) else (
    powershell -NoProfile -ExecutionPolicy Bypass -File "%PS_FILE%" %*
)
exit /b %ERRORLEVEL%
