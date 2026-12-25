; The Updater's setup, run by the installer (D39, D41). A failure stops the install, so a PC
; never holds a deskhelper that cannot update itself.

!macro NSIS_HOOK_POSTINSTALL
  nsExec::ExecToLog '"$INSTDIR\dh-update-task.exe" register'
  Pop $0
  ${If} $0 != 0
    DetailPrint "dh-update-task register: $0"
    Abort "La préparation des mises à jour a échoué ($0)."
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::ExecToLog '"$INSTDIR\dh-update-task.exe" unregister'
  Pop $0
!macroend
