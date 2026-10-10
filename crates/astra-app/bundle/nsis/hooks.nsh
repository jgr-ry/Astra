; ASTRA's own steps inside Tauri's NSIS installer (bundle/windows.json:
; nsis.installerHooks). ADR 0016, 0017.
;
; Tauri's uninstall section runs PREUNINSTALL *before* it closes a running
; ASTRA and POSTUNINSTALL after the program files are gone. So every step that
; needs ASTRA closed (putting Windows' notification banners back, deleting the
; application data) runs in POSTUNINSTALL, from a copy of astra.exe taken in
; PREUNINSTALL (a running program can be copied), and never during an update
; ($UpdateMode = 1: the new ASTRA takes over and keeps its data).
;
; - Banners: "hide Windows' banners" switched them off per app; ASTRA puts
;   them back when it quits, but the uninstaller may have killed it.
; - "Delete the application data" ticked: ASTRA's keys, settings, state, logs
;   and backups go too (Tauri's own step only removes WebView2's folder,
;   %LOCALAPPDATA%\<identifier>).

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
  ${AndIf} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    InitPluginsDir
    CopyFiles /SILENT "$INSTDIR\${MAINBINARYNAME}.exe" "$PLUGINSDIR\astra-cleanup.exe"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
  ${AndIf} ${FileExists} "$PLUGINSDIR\astra-cleanup.exe"
    ExecWait '"$PLUGINSDIR\astra-cleanup.exe" --restore-banners'
    ${If} $DeleteAppDataCheckboxState = 1
      ExecWait '"$PLUGINSDIR\astra-cleanup.exe" --uninstall-data'
    ${EndIf}
    Delete "$PLUGINSDIR\astra-cleanup.exe"
  ${EndIf}
!macroend
