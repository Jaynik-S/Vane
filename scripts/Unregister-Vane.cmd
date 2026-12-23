@echo off
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -ExecutionPolicy Bypass -File "%~dp0Register-Vane.ps1" -Unregister
if errorlevel 1 (pause & exit /b 1)
pause
