Unicode true
Name "HexOffField 采集器"
OutFile "${OUT}\HexOffField-Collector.exe"
RequestExecutionLevel user
SilentInstall silent
Icon "src-tauri\icons\icon.ico"
SetCompressor /SOLID lzma
Section
  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  File "/oname=HexOffField-Sync.exe" "${APP}"
  File "/oname=hex-collector.exe" "${WORKER}"
  File "${LOADER}"
  SetErrorLevel 0
  ExecWait '"$PLUGINSDIR\HexOffField-Sync.exe"' $0
  IfErrors 0 +2
  MessageBox MB_OK "采集器无法启动，请检查 WebView2 运行环境后重新打开。"
SectionEnd
