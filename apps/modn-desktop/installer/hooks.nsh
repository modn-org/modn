!macro NSIS_HOOK_POSTINSTALL
  nsExec::ExecToLog '"$INSTDIR\modn.exe" bucket update'
  Pop $0
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    nsExec::ExecToStack '"$INSTDIR\modn-desktop.exe" --unregister-nxm-handler --silent'
    Pop $0
    Pop $1
  ${EndIf}
!macroend
