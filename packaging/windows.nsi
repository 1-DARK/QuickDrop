Unicode true
Name "QuickDrop"
OutFile "../dist/QuickDrop-Setup-x64.exe"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\QuickDrop"
SetCompressor /SOLID zlib
VIProductVersion "0.1.10.0"
VIAddVersionKey "ProductName" "QuickDrop"
VIAddVersionKey "FileDescription" "QuickDrop Setup (x64)"
VIAddVersionKey "FileVersion" "0.1.10"
VIAddVersionKey "LegalCopyright" "QuickDrop"
!include "x64.nsh"
!include "MUI2.nsh"
!define MUI_WELCOMEPAGE_TEXT "Install QuickDrop for your Windows account. Close any running copy before continuing.$\r$\n$\r$\nQuickDrop uses Microsoft Edge WebView2 Runtime. Offline QR needs no network. Wi-Fi sharing requires a trusted private network."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\QuickDrop.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "QuickDrop requires 64-bit Windows."
    Abort
  ${EndIf}
FunctionEnd

Section
  SetOutPath "$INSTDIR"
!ifdef PUBLISHER_SIGNED
  File /oname=QuickDrop.exe "../src-tauri/target/signed-quickdrop.exe"
!else
  File /oname=QuickDrop.exe "../src-tauri/target/x86_64-pc-windows-gnu/release/quickdrop.exe"
!endif
  File "../src-tauri/target/x86_64-pc-windows-gnu/release/WebView2Loader.dll"
  File "../src-tauri/target/tunnel/cloudflared.exe"
  File /oname=cloudflared-LICENSE.txt "../src-tauri/target/tunnel/LICENSE"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\QuickDrop.lnk" "$INSTDIR\QuickDrop.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\QuickDrop" "DisplayName" "QuickDrop"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\QuickDrop" "DisplayVersion" "0.1.10"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\QuickDrop" "DisplayIcon" "$INSTDIR\QuickDrop.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\QuickDrop" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\QuickDrop.lnk"
  Delete "$INSTDIR\QuickDrop.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\cloudflared.exe"
  Delete "$INSTDIR\cloudflared-LICENSE.txt"
  Delete "$INSTDIR\Uninstall.exe"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\QuickDrop"
  RMDir "$INSTDIR"
SectionEnd
