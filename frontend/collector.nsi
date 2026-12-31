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
  File "/oname=HexOffField.exe" "${APP}"
  File "/oname=hex-collector.exe" "${WORKER}"
  File "${LOADER}"
  ExecWait '"$PLUGINSDIR\HexOffField.exe" --collector'
SectionEnd
