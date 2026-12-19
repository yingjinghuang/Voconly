Unicode true
ManifestDPIAware true
ManifestDPIAwareness PerMonitorV2
RequestExecutionLevel user
!include MUI2.nsh
!include FileFunc.nsh
!addplugindir /x86-unicode "$%VOCONLY_NSIS_UI%"
Name "Voconly"
OutFile "Preview.exe"
Var Mode
Var Lang
Var Old
Var Ui
!define MUI_ICON "setup.ico"
Page custom First Leave
!define MUI_PAGE_CUSTOMFUNCTION_SHOW Progress
!insertmacro MUI_PAGE_INSTFILES
Page custom Finish Finalize
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"
Function .onInit
  ${GetOptions} $CMDLINE "/mode=" $Mode
  ${GetOptions} $CMDLINE "/lang=" $Lang
  StrCpy $INSTDIR "$LOCALAPPDATA\Voconly"
  StrCpy $Old ""
  StrCmp $Mode "upgrade" 0 +2
    StrCpy $Old "0.8.0"
  StrCmp $Mode "repair" 0 +2
    StrCpy $Old "0.8.1"
FunctionEnd
Function First
  nsDialogs::Create 1018
  Pop $0
  VoconlyUI::Page /NOUNLOAD "$Mode" "$Lang" "0.8.1" "$Old" "$INSTDIR"
  Pop $Ui
  nsDialogs::Show
FunctionEnd
Function Leave
  VoconlyUI::Read /NOUNLOAD
  Pop $INSTDIR
  Pop $0
  Pop $1
FunctionEnd
Function Progress
  VoconlyUI::Page /NOUNLOAD "progress" "$Lang" "0.8.1" "$Old" "$INSTDIR"
  Pop $Ui
FunctionEnd
Section Install
  SetAutoClose true
  Sleep 1400
SectionEnd
Function Finish
  nsDialogs::Create 1018
  Pop $0
  VoconlyUI::Page /NOUNLOAD "finish" "$Lang" "0.8.1" "$Old" "$INSTDIR"
  Pop $Ui
  nsDialogs::Show
FunctionEnd
Function Finalize
  VoconlyUI::Read /NOUNLOAD
  Pop $0
  Pop $1
  Pop $2
FunctionEnd
