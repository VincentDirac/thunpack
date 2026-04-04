@echo off
setlocal EnableDelayedExpansion
set "TOOLSDIR=%~dp0"
set "THDIR=%~1"
set "WORKSPACE=%TOOLSDIR%data"
set "LOGFILE=%TOOLSDIR%unpack.log"
set "IS_INTERACTIVE=1"
set "THTK_ANM=%TOOLSDIR%thtk\thanm"
set "THTK_DAT=%TOOLSDIR%thtk\thdat"
set "THTK_MSG=%TOOLSDIR%thtk\thmsg"
set "THTK_ECL=%TOOLSDIR%thtk\thecl"

:: 自动识别thXX.exe、thXXX.exe、thXXtr.exe、thXXXtr.exe

if "%THDIR%"=="" (
    echo [ERROR] Game directory needs to be specified：unpack.bat "C:\Game\TH17"
    pause
    goto :eof
)

REM 支持 -y 跳过交互
for %%A in (%*) do (
    if /i "%%A"=="-y" set "IS_INTERACTIVE=0"
)

REM 初始化日志
echo [%DATE% %TIME%] Starting unpack process > "%LOGFILE%"

if not exist "%WORKSPACE%" (
    mkdir "%WORKSPACE%"
    echo [%DATE% %TIME%] Created workspace: %WORKSPACE% >> "%LOGFILE%"
)

REM 检查工具
call :check_tools

REM 版本识别
call :detect_version
if "%THVER%"=="" (
    echo [ERROR] No valid TH version detected in %THDIR%. >> "%LOGFILE%"
    echo [ERROR] No valid TH version detected. Please check the game directory.
    pause
    goto :eof
)

REM 设置文件路径
if "%IS_TRIAL%"=="1" (
    set "DAT=th%THVER%tr.dat"
    set "BGMDAT=thbgm_tr.dat"
    set "BGMFMT=thbgm_tr.fmt"
    set "MUSICCMT=musiccmt_tr.txt"
) else (
    set "DAT=th%THVER%.dat"
    set "BGMDAT=thbgm.dat"
    set "BGMFMT=thbgm.fmt"
    set "MUSICCMT=musiccmt.txt"
)

echo [INFO] Detected TH%THVER% (%IS_TRIAL% version) in %THDIR% >> "%LOGFILE%"
echo [INFO] Detected TH%THVER% (%IS_TRIAL% version) in %THDIR%

REM 步骤执行
call :ask_and_execute "Unpack DAT file?" :unpack_dat
call :ask_and_execute "Unpack ANM files?" :unpack_anm
call :ask_and_execute "Unpack MSG files?" :unpack_msg
call :ask_and_execute "Unpack ECL files?" :unpack_ecl
call :ask_and_execute "Convert encoding to UTF-8?" :convert_encoding
call :ask_and_execute "Unpack BGM files and generate BgmForAll?" :unpack_bgm
call :ask_and_execute "Convert BGM to MP3?" :convert_mp3
call :ask_and_execute "Generate dialogue wikitext?" :generate_dialogue

echo [INFO] All done. Check %LOGFILE% for details. >> "%LOGFILE%"
echo All done. Check %LOGFILE% for details.
pause
goto :eof

:check_tools
if not exist "%TOOLSDIR%thtk\thanm.exe" (
    echo [ERROR] thtk tools not found in %TOOLSDIR%thtk\. >> "%LOGFILE%"
    echo [ERROR] thtk tools not found. Please ensure thtk is installed.
    pause
    goto :eof
)
where pixi >nul 2>&1 || (
    echo [WARN] pixi not found. Using system Python. >> "%LOGFILE%"
    echo [WARN] pixi not found. Using system Python.
)
where ffmpeg >nul 2>&1 || (
    echo [WARN] ffmpeg not found. MP3 conversion will fail. >> "%LOGFILE%"
    echo [WARN] ffmpeg not found. MP3 conversion will fail.
)
goto :eof

:detect_version
set "THVER="
set "IS_TRIAL=0"
set "candidates="
for %%F in ("%THDIR%\th*.exe") do (
    set "fn=%%~nF"
    REM 检查文件名格式 th\d+(tr)?
    set "temp=!fn!"
    if /i "!temp:~0,2!"=="th" (
        set "verpart=!temp:~2!"
        REM 移除tr如果存在
        if /i "!verpart:~-2!"=="tr" (
            set "verpart=!verpart:~0,-2!"
            set "trial=1"
        ) else (
            set "trial=0"
        )
        REM 检查verpart是纯数字
        set "isnum=1"
        for /f "delims=0123456789" %%C in ("!verpart!") do set "isnum=0"
        if "!isnum!"=="1" (
            set "candidates=!candidates! !verpart!:!trial!"
        )
    )
)
REM 如果多个候选，提示选择
for /f "tokens=1,* delims= " %%A in ("!candidates!") do (
    if "%%B"=="" (
        for /f "tokens=1,2 delims=:" %%V in ("%%A") do (
            set "THVER=%%V"
            set "IS_TRIAL=%%W"
        )
    ) else (
        echo Multiple versions found: !candidates!
        set /p "choice=Choose version (e.g., 17:0 for TH17 formal): "
        for /f "tokens=1,2 delims=:" %%V in ("!choice!") do (
            set "THVER=%%V"
            set "IS_TRIAL=%%W"
        )
    )
)
goto :eof

:ask_and_execute
if "%IS_INTERACTIVE%"=="0" (
    call %2
) else (
    call :ask_yesno "%~1" "y"
    if "!ANSWER!"=="y" call %2
)
goto :eof

:ask_yesno
set "QUESTION=%~1"
set "DEFAULT=%~2"
set "ANSWER="
:ask_loop
set /p "ANSWER=%QUESTION% [%DEFAULT%]: "
if "%ANSWER%"=="" set "ANSWER=%DEFAULT%"
if /i "%ANSWER%"=="y" goto :eof
if /i "%ANSWER%"=="n" (
    set "ANSWER=n"
    goto :eof
)
echo Please enter y or n.
goto ask_loop

:unpack_dat
echo [INFO] Unpacking DAT... >> "%LOGFILE%"
"%THTK_DAT%" -x %THVER% "%THDIR%\%DAT%" -C "%WORKSPACE%"
goto :eof

:unpack_anm
if not exist "%TOOLSDIR%anm" mkdir "%TOOLSDIR%anm"
cd /d "%TOOLSDIR%anm"
for /r "%WORKSPACE%" %%c in (*.anm) do "%THTK_ANM%" -x %THVER% "%%c" -ouuv
for /r "%WORKSPACE%" %%c in (*.anm) do "%THTK_ANM%" -l %THVER% -ouv -m anmmap "%%c" >> anm.txt
cd /d "%TOOLSDIR%"
goto :eof

:unpack_msg
if not exist "%TOOLSDIR%msg" mkdir "%TOOLSDIR%msg"
for /r "%WORKSPACE%" %%c in (pl*.msg st*.msg msg*.msg msg*.dat) do "%THTK_MSG%" -d %THVER% "%%c" "%TOOLSDIR%msg\%%~nc.txt"
for /r "%WORKSPACE%" %%c in (e*.msg) do "%THTK_MSG%" -e -d %THVER% "%%c" "%TOOLSDIR%msg\%%~nc.txt"
goto :eof

:unpack_ecl
if not exist "%TOOLSDIR%ecl" mkdir "%TOOLSDIR%ecl"
for /r "%WORKSPACE%" %%c in (*.ecl) do "%THTK_ECL%" -d %THVER% "%%c" -rxj "%TOOLSDIR%ecl\%%~nc.txt"
goto :eof

:convert_encoding
echo [INFO] Converting encoding... >> "%LOGFILE%"
pixi run python "%TOOLSDIR%shift_jis_to_utf-8.py" 2>> "%LOGFILE%" || python "%TOOLSDIR%shift_jis_to_utf-8.py" 2>> "%LOGFILE%"
goto :eof

:unpack_bgm
if not exist "%TOOLSDIR%bgm" mkdir "%TOOLSDIR%bgm"
cd /d "%TOOLSDIR%bgm"
pixi run python "%TOOLSDIR%thbgm.py" -f "%WORKSPACE%\%BGMFMT%" -d "%THDIR%\%BGMDAT%" -lWI -L 2 2>> "%LOGFILE%" || python "%TOOLSDIR%thbgm.py" -f "%WORKSPACE%\%BGMFMT%" -d "%THDIR%\%BGMDAT%" -lWI -L 2 2>> "%LOGFILE%"
cd /d "%TOOLSDIR%"
pixi run python "%TOOLSDIR%transBFA.py" -c "%WORKSPACE%\%MUSICCMT%" -d "%TOOLSDIR%bgm/" 2>> "%LOGFILE%" || python "%TOOLSDIR%transBFA.py" -c "%WORKSPACE%\%MUSICCMT%" -d "%TOOLSDIR%bgm/" 2>> "%LOGFILE%"
goto :eof

:convert_mp3
cd /d "%TOOLSDIR%bgm"
if not exist mp3 mkdir mp3
for %%F in (*.wav) do (
    pixi run ffmpeg -i "%%F" -c:a libmp3lame -b:a 320k "mp3/%%~nF.mp3" 2>> "%LOGFILE%" || ffmpeg -i "%%F" -c:a libmp3lame -b:a 320k "mp3/%%~nF.mp3" 2>> "%LOGFILE%"
)
cd /d "%TOOLSDIR%"
goto :eof

:generate_dialogue
pixi run python "%TOOLSDIR%transDialogue.py" --thver %THVER% 2>> "%LOGFILE%" || python "%TOOLSDIR%transDialogue.py" --thver %THVER% 2>> "%LOGFILE%"
goto :eof
