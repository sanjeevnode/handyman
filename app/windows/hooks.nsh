; Handyman's own steps in the installer Tauri makes (bundle > windows > nsis >
; installerHooks in tauri.conf.json).

; Uninstalling deletes the task icons Handyman made on the desktop and in the Start menu,
; as it deletes Handyman's own shortcuts. An update keeps them: the installer passes
; /UPDATE then, and doesn't run the uninstaller at all.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
  ${AndIf} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --remove-icons'
  ${EndIf}
!macroend
