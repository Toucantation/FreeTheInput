; What the setup .exe's screens say, and where their picture goes. The
; pictures are made by art.py, next to this file.
!define MUI_HEADERIMAGE_RIGHT
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "Welcome to FreeTheInput"
!define MUI_WELCOMEPAGE_TEXT "Open-source control for your mice and keyboards: profiles, DPI, buttons and macros in one place.$\r$\n$\r$\nSetup installs FreeTheInput for your Windows account only, so it doesn't need an administrator. If you're updating, your profiles and settings are kept.$\r$\n$\r$\nClick Next to continue."
!define MUI_FINISHPAGE_TITLE "FreeTheInput is ready"
!define MUI_FINISHPAGE_TEXT "FreeTheInput is installed. Your mice and keyboards show up as soon as it opens.$\r$\n$\r$\nClick Finish to close Setup."

; Windows' Installed apps would name the publisher "github" (from the app's
; identifier). Changed here only: as the bundle's publisher it's also where an
; older version's folder is looked up, and updates would lose track of it.
!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr SHCTX "${UNINSTKEY}" "Publisher" "FreeTheInput"
!macroend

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
