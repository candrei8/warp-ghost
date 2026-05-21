@echo off
REM Double-clickable launcher. Calls the PowerShell wizard, bypassing
REM execution policy for this single invocation.

powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0launcher.ps1"
