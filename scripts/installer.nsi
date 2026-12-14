Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma
!include "MUI2.nsh"
!include "x64.nsh"
!define REGKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Clipplayer"
!define MUI_ICON "..\icons\icon.ico"
!define MUI_UNICON "..\icons\icon.ico"
Name "Clipplayer"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\Clipplayer"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Clipplayer"
VIAddVersionKey "FileDescription" "Clipplayer Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Clipplayer contributors"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\clipplayer.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"
Function .onInit
    ${IfNot} ${RunningX64}
        MessageBox MB_ICONSTOP "Clipplayer requires Windows x64." /SD IDOK
        Abort
    ${EndIf}
    !insertmacro MUI_LANGDLL_DISPLAY
FunctionEnd
Section
    SetShellVarContext current
    SetOutPath "$INSTDIR"
    File /r "${STAGE}\Clipplayer\*"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    CreateShortcut "$SMPROGRAMS\Clipplayer.lnk" "$INSTDIR\clipplayer.exe"
    WriteRegStr HKCU "${REGKEY}" "DisplayName" "Clipplayer"
    WriteRegStr HKCU "${REGKEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${REGKEY}" "DisplayIcon" "$INSTDIR\clipplayer.exe"
    WriteRegStr HKCU "${REGKEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${REGKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegDWORD HKCU "${REGKEY}" "NoModify" 1
    WriteRegDWORD HKCU "${REGKEY}" "NoRepair" 1
SectionEnd
Section "Uninstall"
    SetShellVarContext current
    !include "${STAGE}\uninstall.nsh"
    Delete "$SMPROGRAMS\Clipplayer.lnk"
    DeleteRegKey HKCU "${REGKEY}"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"
SectionEnd
