Unicode true
!include "MUI2.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
Var DataDir
Var ActiveDataDir
Var Updating
!define USERKEY "Software\HexOffField\Desktop"
Name "HexOffField (${ARCH})"
OutFile "${OUT}\HexOffField-Setup-${ARCH}.exe"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\HexOffField"
SetCompressor /SOLID lzma
!define REGKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\HexOffField"
!define MUI_ICON "src-tauri\icons\icon.ico"
InstallDirRegKey HKCU "${REGKEY}" "InstallLocation"
!define MUI_DIRECTORYPAGE_TEXT_TOP "选择客户端安装位置。下一步可单独设置本机数据与缓存位置。"
!insertmacro MUI_PAGE_DIRECTORY
!define MUI_DIRECTORYPAGE_VARIABLE $DataDir
!define MUI_DIRECTORYPAGE_TEXT_TOP "主题、壁纸、偏好和缓存会保存在这里。更改位置后，首次启动会复制偏好和壁纸，并重建缓存。"
!define MUI_DIRECTORYPAGE_TEXT_DESTINATION "本机数据与缓存"
!define MUI_PAGE_HEADER_TEXT "数据存放位置"
!define MUI_PAGE_HEADER_SUBTEXT "请选择空文件夹或保留当前位置。"
!define MUI_DIRECTORYPAGE_TEXT_BROWSE "浏览…"
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE ValidateDataDir
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"

Function ValidateDataDir
  StrCmp $DataDir $ActiveDataDir done
  StrCmp $DataDir $INSTDIR invalid
  IfFileExists "$DataDir\*.*" 0 done
  FindFirst $0 $1 "$DataDir\*.*"
  check:
    StrCmp $1 "" ok
    StrCmp $1 "." skip
    StrCmp $1 ".." skip
    FindClose $0
    Goto invalid
  skip:
    FindNext $0 $1
    Goto check
  ok:
    FindClose $0
    Goto done
  invalid:
    MessageBox MB_OK "请单独选择一个空文件夹，避免覆盖已有数据。"
    Abort
  done:
FunctionEnd

Function .onInit
  ReadRegStr $ActiveDataDir HKCU "${USERKEY}" "ActiveData"
  StrCmp $ActiveDataDir "" 0 +2
  StrCpy $ActiveDataDir "$LOCALAPPDATA\com.hexofffield.desktop"
  StrCpy $DataDir $ActiveDataDir
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $1
  IfErrors +3
  StrCpy $Updating "yes"
  SetSilent silent
  ClearErrors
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
  WriteRegStr HKCU "${REGKEY}" "InstallLocation" "$INSTDIR"
  StrCmp $Updating "yes" unchanged
  StrCmp $DataDir $ActiveDataDir unchanged
  WriteRegStr HKCU "${USERKEY}" "NextData" "$DataDir"
  unchanged:
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\HexOffField.lnk" "$INSTDIR\HexOffField.exe"
  CreateShortcut "$SMPROGRAMS\HexOffField.lnk" "$INSTDIR\HexOffField.exe"
  WriteRegStr HKCU "${REGKEY}" "DisplayName" "HexOffField (${ARCH})"
  WriteRegStr HKCU "${REGKEY}" "DisplayIcon" "$INSTDIR\HexOffField.exe"
  WriteRegStr HKCU "${REGKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  StrCmp $Updating "yes" 0 +2
  Exec '"$INSTDIR\HexOffField.exe"'
SectionEnd

Section "Uninstall"
  ReadRegStr $0 HKCU "${REGKEY}" "InstallLocation"
  StrCmp $0 "$INSTDIR" 0 files
  Delete "$DESKTOP\HexOffField.lnk"
  Delete "$SMPROGRAMS\HexOffField.lnk"
  DeleteRegKey HKCU "${REGKEY}"
  files:
  Delete "$INSTDIR\HexOffField.exe"
  Delete "$INSTDIR\hex-collector.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
