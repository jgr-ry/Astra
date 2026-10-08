; ASTRA's own steps inside Tauri's NSIS installer (bundle/windows.json:
; nsis.installerHooks). ADR 0016.
;
; "Delete the application data" ticked when uninstalling (and not an update):
; ASTRA's keys, settings, state, logs and backups go too. Tauri's own step only
; removes WebView2's folder (%LOCALAPPDATA%\<identifier>). The cleanup is done
; by ASTRA itself (astra.exe --uninstall-data), from a copy taken before the
; uninstaller deletes the program and after it has closed ASTRA.

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    InitPluginsDir
    CopyFiles /SILENT "$INSTDIR\${MAINBINARYNAME}.exe" "$PLUGINSDIR\astra-cleanup.exe"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
  ${AndIf} ${FileExists} "$PLUGINSDIR\astra-cleanup.exe"
    ExecWait '"$PLUGINSDIR\astra-cleanup.exe" --uninstall-data'
    Delete "$PLUGINSDIR\astra-cleanup.exe"
  ${EndIf}
!macroend
