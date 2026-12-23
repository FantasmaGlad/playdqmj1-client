Unicode true
ManifestDPIAware true
ManifestSupportedOS Win10
RequestExecutionLevel user
CRCCheck force
AllowSkipFiles off
SetCompressor /SOLID lzma
SetDateSave off
SetOverwrite try

!include LogicLib.nsh
!include WinVer.nsh
!include x64.nsh

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\PlayDQMJ1"
!define REFUSED 2
!define DELETE_ATTEMPTS 40
!define DELETE_PAUSE_MS 250
!if "${ARCH}" == "aarch64"
  !define MACHINE 43620
!else
  !define MACHINE 34404
!endif

Name "PlayDQMJ1"
BrandingText "PlayDQMJ1 ${VERSION}, ${ARCH}"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\PlayDQMJ1"
ShowInstDetails show
ShowUninstDetails show

VIProductVersion "${VERSION}.0"
VIFileVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "PlayDQMJ1"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "PlayDQMJ1 installer for ${ARCH}"
VIAddVersionKey "LegalCopyright" "FantasmaGlad, MIT license"

!macro RefuseWhileRunning
  ${Do}
    ClearErrors
    ${IfNot} ${FileExists} "$INSTDIR\playdqmj1.exe"
      ${Break}
    ${EndIf}
    FileOpen $0 "$INSTDIR\playdqmj1.exe" a
    ${IfNot} ${Errors}
      FileClose $0
      ${Break}
    ${EndIf}
    ${If} ${Cmd} `MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "PlayDQMJ1 is running. Close it, then choose Retry." /SD IDCANCEL IDCANCEL`
      SetErrorLevel ${REFUSED}
      Quit
    ${EndIf}
  ${Loop}
!macroend

!macro FailOnErrors TASK
  ${If} ${Errors}
    SetErrorLevel ${REFUSED}
    Abort "${TASK} failed. Check the free space and the permissions of $INSTDIR."
  ${EndIf}
!macroend

!macro DeleteWhenReleased FILE
  StrCpy $1 0
  ${Do}
    ClearErrors
    Delete "${FILE}"
    IntOp $1 $1 + 1
    ${IfNot} ${FileExists} "${FILE}"
    ${OrIf} $1 >= ${DELETE_ATTEMPTS}
      ${Break}
    ${EndIf}
    Sleep ${DELETE_PAUSE_MS}
  ${Loop}
  ${If} ${FileExists} "${FILE}"
    SetErrorLevel ${REFUSED}
    Abort "The removal stopped: ${FILE} cannot be deleted. Close the program that uses it, then remove PlayDQMJ1 again."
  ${EndIf}
!macroend

!ifdef UNINSTALLER
  SilentInstall silent
  UninstPage uninstConfirm
  UninstPage instfiles

  Function .onInit
    WriteUninstaller "$EXEDIR\uninstall.exe"
    SetErrorLevel 0
    Quit
  FunctionEnd

  Function un.onInit
    !insertmacro RefuseWhileRunning
  FunctionEnd

  Section
  SectionEnd

  Section "Uninstall"
    !insertmacro DeleteWhenReleased "$INSTDIR\playdqmj1.exe"
    !insertmacro DeleteWhenReleased "$INSTDIR\LICENSE.txt"
    !insertmacro DeleteWhenReleased "$INSTDIR\rust-standard-library.html"
    !insertmacro DeleteWhenReleased "$SMPROGRAMS\PlayDQMJ1.lnk"
    !insertmacro DeleteWhenReleased "$INSTDIR\uninstall.exe"
    DeleteRegKey HKCU "${UNINSTALL_KEY}"
    ReadRegStr $0 HKCU "${UNINSTALL_KEY}" "UninstallString"
    ClearErrors
    ${If} $0 != ""
      SetErrors
    ${EndIf}
    !insertmacro FailOnErrors "The removal"
    RMDir "$INSTDIR"
    ClearErrors
    DetailPrint "The settings are kept in $APPDATA\PlayDQMJ1."
  SectionEnd
!else
  LicenseText "PlayDQMJ1 is installed for the current user, in $INSTDIR." "Install"
  LicenseData "${STAGE}\MIT.txt"
  Page license
  Page instfiles

  !macro Refuse REASON
    MessageBox MB_OK|MB_ICONSTOP "${REASON}" /SD IDOK
    SetErrorLevel ${REFUSED}
    Quit
  !macroend

  Function .onInit
    ${IfNot} ${IsNativeMachineArchitecture} ${MACHINE}
      !insertmacro Refuse "This file is for ${ARCH} Windows only. Download the file made for this computer."
    ${EndIf}
    ${IfNot} ${AtLeastWin10}
      !insertmacro Refuse "PlayDQMJ1 needs Windows 10 or later."
    ${EndIf}
    !insertmacro RefuseWhileRunning
  FunctionEnd

  Section
    ClearErrors
    SetOutPath "$INSTDIR"
    File "${STAGE}\playdqmj1.exe"
    File "${STAGE}\LICENSE.txt"
    File "${STAGE}\rust-standard-library.html"
    File "${STAGE}\uninstall.exe"
    !insertmacro FailOnErrors "The copy of the files"
    CreateShortcut "$SMPROGRAMS\PlayDQMJ1.lnk" "$INSTDIR\playdqmj1.exe"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "PlayDQMJ1"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "FantasmaGlad"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "https://play.dqmj1.wiki"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" ${INSTALLED_KIB}
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
    !insertmacro FailOnErrors "The registration of the application"
  SectionEnd
!endif
