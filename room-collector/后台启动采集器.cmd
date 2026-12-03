@echo off
where pythonw.exe >nul 2>nul
if errorlevel 1 (
    python "%~dp0collector.py" watch
    pause
    exit /b
)
start "" pythonw.exe "%~dp0collector.py" watch
