; Handyman's own steps in the installer Tauri makes (bundle > windows > nsis >
; installerHooks in tauri.conf.json).
;
; Uninstalling deletes the task icons Handyman made on the desktop and in the Start menu,
; as Tauri's part deletes Handyman's own shortcuts. It takes two halves:
;
; - Before anything is deleted, a copy of Handyman's .exe writes the list of icons to a
;   file. By the end the database may be gone ("Delete the application data").
; - At the end, that copy deletes the listed icons. Until then the uninstall can still
;   stop, as when the user cancels at "Handyman is running", and Handyman stays installed
;   with its icons. Handyman's own .exe is gone by then, so the copy is used.
;
; An upgrade keeps the icons. Tauri's installer passes /UPDATE for an update, and when it
; uninstalls the old version first, it runs that uninstaller in place, from Handyman's
; folder ($EXEDIR is $INSTDIR). A real uninstall, from Windows Settings or the
; uninstaller itself, runs from a copy in the Temp folder. Run in place, the icons go
; only with the application data: the database is the only record of them, and an icon
; left without one would never be deleted.

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
  ${AndIf} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    ${If} $EXEDIR != $INSTDIR
    ${OrIf} $DeleteAppDataCheckboxState = 1
      InitPluginsDir
      CopyFiles /SILENT "$INSTDIR\${MAINBINARYNAME}.exe" "$PLUGINSDIR\handyman-icons.exe"
      ExecWait '"$PLUGINSDIR\handyman-icons.exe" --list-icons "$PLUGINSDIR\handyman-icons.json"'
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $PLUGINSDIR != ""
  ${AndIf} ${FileExists} "$PLUGINSDIR\handyman-icons.json"
  ${AndIf} ${FileExists} "$PLUGINSDIR\handyman-icons.exe"
    ExecWait '"$PLUGINSDIR\handyman-icons.exe" --remove-icons "$PLUGINSDIR\handyman-icons.json"'
  ${EndIf}
!macroend
