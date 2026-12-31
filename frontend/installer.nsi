Unicode true
!include "MUI2.nsh"
!include "x64.nsh"
Name "HexOffField (${ARCH})"
OutFile "${OUT}\HexOffField-Setup-${ARCH}.exe"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\HexOffField"
SetCompressor /SOLID lzma
!define REGKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\HexOffField"
!define MUI_ICON "src-tauri\icons\icon.ico"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"

Function .onInit
!if "${ARCH}" == "x64"
  ${IfNot} ${RunningX64}
    MessageBox MB_OK "请使用 Windows 32 位安装程序。"
    Abort
  ${EndIf}
!endif
FunctionEnd

Section
  SetOutPath "$INSTDIR"
  File "/oname=HexOffField.exe" "${APP}"
  File "/oname=hex-collector.exe" "${WORKER}"
  File "${LOADER}"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\HexOffField.lnk" "$INSTDIR\HexOffField.exe"
  CreateShortcut "$SMPROGRAMS\HexOffField.lnk" "$INSTDIR\HexOffField.exe"
  WriteRegStr HKCU "${REGKEY}" "DisplayName" "HexOffField (${ARCH})"
  WriteRegStr HKCU "${REGKEY}" "DisplayIcon" "$INSTDIR\HexOffField.exe"
  WriteRegStr HKCU "${REGKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd

Section "Uninstall"
  Delete "$DESKTOP\HexOffField.lnk"
  Delete "$SMPROGRAMS\HexOffField.lnk"
  Delete "$INSTDIR\HexOffField.exe"
  Delete "$INSTDIR\hex-collector.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${REGKEY}"
SectionEnd
