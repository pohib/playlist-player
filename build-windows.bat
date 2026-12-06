@echo off
chcp 65001 >nul
echo === Playlist Player: сборка exe для Windows ===
where node >nul 2>nul || (echo Установите Node.js 18+ с https://nodejs.org и запустите файл снова. & pause & exit /b 1)
call npm install || (echo Ошибка npm install & pause & exit /b 1)
call npm run dist:win || (echo Ошибка сборки & pause & exit /b 1)
echo.
echo Готово! Файлы лежат в папке dist\
echo   Playlist Player Setup *.exe  - установщик
echo   Playlist Player *.exe        - портативная версия (без установки)
start "" dist
pause
