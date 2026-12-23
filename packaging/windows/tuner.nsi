; Setup wizard for Windows. Build it with:
;   makensis -DVERSION=1.3.0 -DEXE=path\to\tuner.exe -DOUTFILE=setup.exe tuner.nsi
;
; Installs for the current user only, so Windows does not ask for administrator rights.
; The in-app updater runs it with "/S /RELAUNCH".

Unicode true
; Setups with a custom icon built by NSIS 3.08 (Ubuntu 22.04) crash on start.
!if ${NSIS_PACKEDVERSION} < 0x0300B000
    !error "NSIS 3.11 or newer is needed"
!endif
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"

!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Tuner"
!define WEBVIEW2_ID "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
!define WEBVIEW2_URL "https://developer.microsoft.com/microsoft-edge/webview2/"

Name "Tuner"
OutFile "${OUTFILE}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Tuner"
InstallDirRegKey HKCU "${UNINST_KEY}" "InstallLocation"
SetCompressor /SOLID lzma
BrandingText "Tuner ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Tuner"
VIAddVersionKey "CompanyName" "Tuner contributors"
VIAddVersionKey "FileDescription" "Tuner Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "GPL-3.0-or-later"

!define MUI_ICON "tuner.ico"
!define MUI_UNICON "tuner.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "sidebar.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "sidebar.bmp"
!define MUI_ABORTWARNING

!define MUI_WELCOMEPAGE_TITLE "Welcome to Tuner"
!define MUI_WELCOMEPAGE_TEXT "This will install Tuner ${VERSION}, a desktop player for YouTube Music.$\r$\n$\r$\nTuner is installed for your user account only and can be removed at any time from Windows Settings > Apps.$\r$\n$\r$\nClick Next to continue."
!insertmacro MUI_PAGE_WELCOME
!define MUI_COMPONENTSPAGE_NODESC
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "Tuner is installed"
!define MUI_FINISHPAGE_TEXT "You can start Tuner from the Start menu."
!define MUI_FINISHPAGE_RUN "$INSTDIR\tuner.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Start Tuner now"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_COMPONENTS
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Waits up to 20 seconds for a running Tuner to release its program file, then asks
; the user to close it (or gives up when silent).
!macro WAIT_UNTIL_CLOSED
    StrCpy $1 0
    ${DoWhile} ${FileExists} "$INSTDIR\tuner.exe"
        ClearErrors
        FileOpen $0 "$INSTDIR\tuner.exe" a
        ${IfNot} ${Errors}
            FileClose $0
            ${ExitDo}
        ${EndIf}
        IntOp $1 $1 + 1
        ${If} $1 >= 40
            StrCpy $1 0
            MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Tuner is still running, maybe in the background. Quit it from its icon next to the clock, then click Retry." /SD IDCANCEL IDRETRY +3
            SetErrorLevel 1
            Abort "Tuner is still running."
        ${EndIf}
        Sleep 500
    ${Loop}
!macroend

Section "Tuner (required)" SecMain
    SectionIn RO
    !insertmacro WAIT_UNTIL_CLOSED
    SetOutPath "$INSTDIR"
    File "/oname=tuner.exe" "${EXE}"
    WriteUninstaller "$INSTDIR\uninstall.exe"
    CreateShortcut "$SMPROGRAMS\Tuner.lnk" "$INSTDIR\tuner.exe"

    WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "Tuner"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\tuner.exe"
    WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "Tuner contributors"
    WriteRegStr HKCU "${UNINST_KEY}" "URLInfoAbout" "https://github.com/spuntik1205/tuner-desktop"
    WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
    WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    IntFmt $0 "0x%08X" $0
    WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" "$0"
SectionEnd

Section "Desktop shortcut" SecDesktop
    ; An update must not bring back a shortcut the user deleted.
    ${IfNot} ${Silent}
        CreateShortcut "$DESKTOP\Tuner.lnk" "$INSTDIR\tuner.exe"
    ${EndIf}
SectionEnd

Function .onInstSuccess
    ${GetParameters} $0
    ClearErrors
    ${GetOptions} $0 "/RELAUNCH" $1
    ${IfNot} ${Errors}
        Exec '"$INSTDIR\tuner.exe"'
    ${EndIf}

    ; The sign-in window needs WebView2, which only outdated Windows 10 systems lack.
    ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_ID}" "pv"
    ${If} $0 == ""
        ReadRegStr $0 HKCU "Software\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_ID}" "pv"
    ${EndIf}
    ${If} $0 == ""
    ${AndIfNot} ${Silent}
        MessageBox MB_YESNO|MB_ICONINFORMATION "Signing in to YouTube Music needs Microsoft Edge WebView2, which is missing on this computer.$\r$\n$\r$\nOpen Microsoft's download page?" /SD IDNO IDNO +2
        ExecShell "open" "${WEBVIEW2_URL}"
    ${EndIf}
FunctionEnd

Section "un.Tuner (required)" UnMain
    SectionIn RO
    !insertmacro WAIT_UNTIL_CLOSED
    Delete "$INSTDIR\tuner.exe"
    Delete "$INSTDIR\logo.png" ; from install.ps1
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"
    Delete "$SMPROGRAMS\Tuner.lnk"
    Delete "$DESKTOP\Tuner.lnk"
    DeleteRegKey HKCU "${UNINST_KEY}"
    ; Written by Tuner itself: starting with Windows, and its name in notifications
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Tuner"
    DeleteRegKey HKCU "Software\Classes\AppUserModelId\Tuner.Player"
SectionEnd

Section /o "un.Delete my settings, playlists and sign-in" UnData
    RMDir /r "$APPDATA\tuner"
    RMDir /r "$LOCALAPPDATA\tuner"
SectionEnd
