; Ciel's Windows installer, written by hand to take over version 2's place: the same uninstall
; entry, folder, shortcuts and ciel:// links, so Windows lists one Ciel and version 2's updater
; can install this over itself. Built by `cargo xtask package`, which defines VERSION,
; APP (the release folder), ICON and LICENSE. Ciel is drawn by WebView2, which Windows 11
; and an up-to-date Windows 10 already have.
; shortcut: shortcuts this makes carry no app ID (no WinShell plugin in the cached NSIS), so version 2's
; are kept and a fresh install's lack it; add WinShell when toasts must work on a fresh install.

Unicode true
!include MUI2.nsh
!include FileFunc.nsh
!include LogicLib.nsh

; electron-builder's id for app.ciel.haze, as version 2 registered it.
!define GUID "37b642f4-9340-5017-9e46-979df0ac84c7"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\${GUID}"
!define KEEP "Software\${GUID}"

Name "Ciel"
OutFile "Ciel-${VERSION}-win-x64.exe"
Icon "${ICON}"
UninstallIcon "${ICON}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Ciel"
InstallDirRegKey HKCU "${KEEP}" InstallLocation
SetCompressor /SOLID lzma

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\Ciel.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Ciel closes itself after starting its update, a moment after this starts.
!macro WaitForCiel
  StrCpy $0 0
  ${Do}
    ClearErrors
    Delete "$INSTDIR\Ciel.exe"
    ${IfNot} ${Errors}
    ${OrIf} $0 > 40
      ${Break}
    ${EndIf}
    Sleep 250
    IntOp $0 $0 + 1
  ${Loop}
!macroend

Section
  SetOutPath "$INSTDIR"
  !insertmacro WaitForCiel
  ${If} ${FileExists} "$INSTDIR\Ciel.exe"
    Abort "Ciel is still open. Close it and run this again."
  ${EndIf}
  ; version 2's Electron files, by name, since the folder may be one the person chose.
  RMDir /r "$INSTDIR\locales"
  RMDir /r "$INSTDIR\resources"
  Delete "$INSTDIR\*.pak"
  Delete "$INSTDIR\*.bin"
  Delete "$INSTDIR\icudtl.dat"
  Delete "$INSTDIR\LICENSE.electron.txt"
  Delete "$INSTDIR\LICENSES.chromium.html"
  Delete "$INSTDIR\vk_swiftshader_icd.json"
  Delete "$INSTDIR\d3dcompiler_47.dll"
  Delete "$INSTDIR\dxcompiler.dll"
  Delete "$INSTDIR\dxil.dll"
  Delete "$INSTDIR\electron_wer.dll"
  Delete "$INSTDIR\ffmpeg.dll"
  Delete "$INSTDIR\libEGL.dll"
  Delete "$INSTDIR\libGLESv2.dll"
  Delete "$INSTDIR\vk_swiftshader.dll"
  Delete "$INSTDIR\vulkan-1.dll"
  ; Ciel 3.0.0 carried it; the engine is downloaded now and doesn't need it.
  Delete "$INSTDIR\DirectML.dll"
  ; How Ciel knows it is installed (identity.rs).
  CreateDirectory "$INSTDIR\resources"

  File "/oname=Ciel.exe" "${APP}\ciel.exe"
  File "/oname=LICENSE.txt" "${LICENSE}"
  File "${APP}\NOTICES.txt"
  WriteUninstaller "$INSTDIR\Uninstall Ciel.exe"

  ; version 2's shortcuts carry Windows' app ID, which this can't write: they stay as they are.
  ${IfNot} ${FileExists} "$SMPROGRAMS\Ciel.lnk"
    CreateShortcut "$SMPROGRAMS\Ciel.lnk" "$INSTDIR\Ciel.exe"
  ${EndIf}
  ReadRegStr $1 HKCU "${KEEP}" KeepShortcuts
  ${If} $1 != "true"
  ${AndIfNot} ${FileExists} "$DESKTOP\Ciel.lnk"
    CreateShortcut "$DESKTOP\Ciel.lnk" "$INSTDIR\Ciel.exe"
  ${EndIf}

  WriteRegStr HKCU "${KEEP}" InstallLocation "$INSTDIR"
  WriteRegStr HKCU "${KEEP}" KeepShortcuts "true"
  WriteRegStr HKCU "${KEEP}" ShortcutName "Ciel"
  WriteRegStr HKCU "${UNINSTALL}" DisplayName "Ciel ${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" DisplayVersion "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" Publisher "haze"
  WriteRegStr HKCU "${UNINSTALL}" DisplayIcon "$INSTDIR\Ciel.exe,0"
  WriteRegStr HKCU "${UNINSTALL}" UninstallString '"$INSTDIR\Uninstall Ciel.exe" /currentuser'
  WriteRegStr HKCU "${UNINSTALL}" QuietUninstallString '"$INSTDIR\Uninstall Ciel.exe" /currentuser /S'
  WriteRegDWORD HKCU "${UNINSTALL}" NoModify 1
  WriteRegDWORD HKCU "${UNINSTALL}" NoRepair 1
  ${GetSize} "$INSTDIR" "/S=0K" $2 $3 $4
  WriteRegDWORD HKCU "${UNINSTALL}" EstimatedSize $2

  WriteRegStr HKCU "Software\Classes\ciel" "" "URL:Ciel links"
  WriteRegStr HKCU "Software\Classes\ciel" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\ciel\shell\open\command" "" '"$INSTDIR\Ciel.exe" "%1"'

  ; The updater's switches, as version 2's installer took them: open Ciel again when done.
  ${GetParameters} $5
  ClearErrors
  ${GetOptions} $5 "--force-run" $6
  ${IfNot} ${Errors}
    Exec '"$INSTDIR\Ciel.exe"'
  ${EndIf}
SectionEnd

; Leaves the profile and the Music folder alone: they are the person's.
Section "Uninstall"
  !insertmacro WaitForCiel
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\NOTICES.txt"
  RMDir "$INSTDIR\resources"
  Delete "$INSTDIR\Uninstall Ciel.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Ciel.lnk"
  Delete "$DESKTOP\Ciel.lnk"
  DeleteRegKey HKCU "${UNINSTALL}"
  DeleteRegKey HKCU "${KEEP}"
  DeleteRegKey HKCU "Software\Classes\ciel"
SectionEnd
