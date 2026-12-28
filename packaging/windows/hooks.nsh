; Extra uninstall steps for the setup .exe (tauri.conf.json, installerHooks).
; The installer's own steps already remove the app, its shortcuts and the
; "Start with my computer" entry, and with "Delete the application data"
; ticked, the folders named after the identifier (used up to 0.1.2).
;
; Nothing here runs for an update: that must keep everything.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    ; The name and icon notifications are shown with (notify.rs). A portable
    ; copy puts it back when it starts.
    DeleteRegKey HKCU "Software\Classes\AppUserModelId\${BUNDLEID}"

    ${If} $DeleteAppDataCheckboxState = 1
      ; The settings and the web cache (datadir.rs).
      SetShellVarContext current
      RmDir /r "$LOCALAPPDATA\FreeTheInput\Data"
    ${EndIf}

    ; The app's folder, now that Data may be gone (only if it's empty).
    RmDir "$LOCALAPPDATA\FreeTheInput"
  ${EndIf}
!macroend
