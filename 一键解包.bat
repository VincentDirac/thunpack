@echo off
setlocal
chcp 65001 >nul

rem Drag a game folder onto this file to unpack it.
rem Double-click to open the GUI.

set "EXE=%~dp0thwiki-extract.exe"
if not exist "%EXE%" set "EXE=%~dp0dist\thwiki-extract.exe"
if not exist "%EXE%" set "EXE=%~dp0target\release\thwiki-extract.exe"
if exist "%EXE%" goto :have_exe
echo 未找到 thwiki-extract.exe。
echo 请先构建并把它放在本脚本同目录，或项目的 dist 目录下。
echo.
pause
exit /b 1

:have_exe
if not "%~1"=="" goto :unpack
echo 未指定游戏目录，启动图形界面……
"%EXE%"
exit /b %ERRORLEVEL%

:unpack
"%EXE%" unpack "%~1"
set "CODE=%ERRORLEVEL%"
echo.
if "%CODE%"=="0" goto :ok
echo 解包未成功，退出码 %CODE%。
goto :done
:ok
echo 解包完成。
:done
echo.
if not defined THWIKI_NO_PAUSE pause
exit /b %CODE%
