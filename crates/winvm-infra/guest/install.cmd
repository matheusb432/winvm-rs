@echo off
setlocal
set "WINVM_COMPILER=%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
if not exist "%WINVM_COMPILER%" exit /b 1
"%WINVM_COMPILER%" /nologo /target:winexe /out:"%~dp0Agent.exe" /r:System.Web.Extensions.dll /r:System.Drawing.dll /r:System.Windows.Forms.dll /r:"%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\WPF\UIAutomationClient.dll" /r:"%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\WPF\UIAutomationTypes.dll" /r:"%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\WPF\WindowsBase.dll" "%~dp0Agent.cs"
if errorlevel 1 exit /b 1
"%~dp0Agent.exe" install "%~dp0key"
if errorlevel 1 exit /b 1
shutdown /r /t 10
