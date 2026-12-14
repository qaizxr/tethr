@echo off
setlocal
cd /d "%~dp0"
if not exist "Tethr.exe" goto failed
echo Install Tethr for the current Windows user?
echo Destination  %LOCALAPPDATA%\Programs\Tethr
choice /C YN /N /M "Continue [Y/N]? "
if errorlevel 2 exit /b 0
if not exist "%LOCALAPPDATA%\Programs\Tethr" mkdir "%LOCALAPPDATA%\Programs\Tethr"
copy /Y "Tethr.exe" "%LOCALAPPDATA%\Programs\Tethr\Tethr.exe" >nul || goto failed
powershell.exe -NoProfile -Command "$link=(New-Object -ComObject WScript.Shell).CreateShortcut([IO.Path]::Combine([Environment]::GetFolderPath('Programs'),'Tethr.lnk')); $link.TargetPath=[IO.Path]::Combine($env:LOCALAPPDATA,'Programs','Tethr','Tethr.exe'); $link.Save()" || goto failed
echo Installed. Launch Tethr from the Start menu.
pause
exit /b 0
:failed
echo Installation failed. Close Tethr and check that the archive was fully extracted.
pause
exit /b 1
