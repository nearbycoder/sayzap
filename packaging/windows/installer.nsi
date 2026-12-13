; Sayzap per-user installer (no administrator rights needed).
;   makensis /DVERSION=1.0.0-beta.1 /DVERSION_NUM=1.0.0.0 /DSRCDIR=<staged dir> /DOUTFILE=<setup.exe> /DROOT=<repo root> installer.nsi
Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!include "MUI2.nsh"
!include "FileFunc.nsh"

!define APPNAME "Sayzap"
!define APPEXE "sayzap.exe"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sayzap"

Name "${APPNAME}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\Sayzap"
InstallDirRegKey HKCU "Software\Sayzap" "InstallDir"
BrandingText "Sayzap ${VERSION}"
VIProductVersion "${VERSION_NUM}"
VIAddVersionKey "ProductName" "Sayzap"
VIAddVersionKey "FileDescription" "Sayzap installer"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "(c) 2026 nearbycoder and contributors (MIT)"

!define MUI_ICON "${ROOT}\assets\icons\sayzap.ico"
!define MUI_UNICON "${ROOT}\assets\icons\sayzap.ico"
!define MUI_WELCOMEPAGE_TITLE "Install Sayzap"
!define MUI_WELCOMEPAGE_TEXT "Hold a key, say it, and it's typed - in any app, on this PC, with nothing sent anywhere.$\r$\n$\r$\nSayzap is free and open source (MIT). It installs just for you and doesn't need administrator rights."
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APPEXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Open Sayzap"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${ROOT}\LICENSE"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "Sayzap" SecMain
  ; Close a running copy so its files can be replaced.
  nsExec::Exec 'taskkill /IM sayzap.exe /F'
  nsExec::Exec 'taskkill /IM sayzap-engine.exe /F'
  Sleep 400
  SetOutPath "$INSTDIR"
  ; Remove stale backend DLLs and resource/license trees from older versions on upgrade.
  Delete "$INSTDIR\ggml-*.dll"
  Delete "$INSTDIR\llama*.dll"
  RMDir /r "$INSTDIR\resources"
  RMDir /r "$INSTDIR\licenses"
  File /r "${SRCDIR}\*.*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "Software\Sayzap" "InstallDir" "$INSTDIR"

  CreateShortcut "$SMPROGRAMS\Sayzap.lnk" "$INSTDIR\${APPEXE}" "" "$INSTDIR\${APPEXE}" 0

  ; Remove any legacy beta sayzap:// protocol handler on upgrade.
  DeleteRegKey HKCU "Software\Classes\sayzap"

  ; Apps & features
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayName" "Sayzap"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTKEY}" "Publisher" "Sayzap"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\${APPEXE},0"
  WriteRegStr HKCU "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINSTKEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegStr HKCU "${UNINSTKEY}" "URLInfoAbout" "https://nearbycoder.github.io/sayzap-site/"
  WriteRegDWORD HKCU "${UNINSTKEY}" "EstimatedSize" "$0"
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /IM sayzap.exe /F'
  nsExec::Exec 'taskkill /IM sayzap-engine.exe /F'
  Sleep 400
  Delete "$SMPROGRAMS\Sayzap.lnk"
  Delete "$INSTDIR\sayzap.exe"
  Delete "$INSTDIR\sayzap-engine.exe"
  Delete "$INSTDIR\Uninstall.exe"
  Delete "$INSTDIR\*.dll"
  RMDir /r "$INSTDIR\resources"
  RMDir /r "$INSTDIR\licenses"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Classes\sayzap"
  DeleteRegKey HKCU "${UNINSTKEY}"
  DeleteRegKey HKCU "Software\Sayzap"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Sayzap"
  ; Settings, history and downloaded models stay in %APPDATA%\Sayzap and %LOCALAPPDATA%\Sayzap
  ; so a reinstall keeps them; the user can delete those folders to remove everything.
SectionEnd
