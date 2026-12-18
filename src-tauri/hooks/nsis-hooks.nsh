; Keep application data separate from program files. The explicit optional
; deletion is handled once, after a successful interactive uninstall.
!macro NSIS_HOOK_PREINSTALL
  CreateDirectory "$LOCALAPPDATA\Voconly\User Data"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  RMDir "$LOCALAPPDATA\Voconly"
!macroend
