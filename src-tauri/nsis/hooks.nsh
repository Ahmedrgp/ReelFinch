; ReelFinch custom NSIS installer hooks (Windows x64 per-user setup)
; - Verifies usable Microsoft Edge WebView2 Evergreen runtime (>= 109.0.0.0)
; - Runs staged WebView2 executable honestly according to RF_WV2_MODE ("online" bootstrapper vs "offline" standalone)
; - Shows honest failure dialogs with Retry / Cancel (never silently succeeding)
; - Reports disk space requirement and preserves user downloads + app state across upgrades and uninstall
; - Finishes without post-install dialogs; the browser extension path goes to the install log only (NEVER silently installs browser extensions)

!define RF_WV2_GUID "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
!define RF_WV2_MIN_VER "109.0.0.0"
!define RF_WV2_URL "https://developer.microsoft.com/en-us/microsoft-edge/webview2/"
; Staged path holds whichever WebView2 file the packager places here (online bootstrapper or offline standalone).
; RF_WV2_MODE (written to prereqs\rf_wv2_mode.nsh or passed via /DRF_WV2_MODE=...) determines which copy is compiled.
!define RF_WV2_OFFLINE_SRC "${TAURIDIR}\prereqs\MicrosoftEdgeWebView2RuntimeInstallerX64.exe"
!define RF_WV2_MODE_FILE "${TAURIDIR}\prereqs\rf_wv2_mode.nsh"

!ifndef RF_WV2_MODE
  !if /FileExists "${RF_WV2_MODE_FILE}"
    !include "${RF_WV2_MODE_FILE}"
  !endif
!endif
!ifndef RF_WV2_MODE
  !define RF_WV2_MODE "unspecified"
!endif

!if "${RF_WV2_MODE}" != "online"
  !if "${RF_WV2_MODE}" != "offline"
    !if "${RF_WV2_MODE}" != "unspecified"
      !error "Invalid RF_WV2_MODE '${RF_WV2_MODE}': expected 'online' or 'offline'."
    !endif
  !endif
!endif

Var RfWv2Ver
Var RfWv2Cmp
Var RfWv2Exit
Var RfForceWv2
Var RfNeedWv2
Var RfDiskRoot
Var RfFreeMB
Var RfReqMB
Var RfRelaunchFlag

!macro NSIS_HOOK_PREINSTALL
  StrCpy $RfForceWv2 0
  StrCpy $RfNeedWv2 0
  StrCpy $RfWv2Ver ""

  ${GetOptions} $InstallerArgs "/FORCEWEBVIEW2INSTALL" $0
  ${IfNot} ${Errors}
    StrCpy $RfForceWv2 1
  ${EndIf}

  ; 1. Detect existing usable WebView2 Evergreen runtime across HKLM/WOW6432Node/HKCU.
  ReadRegStr $RfWv2Ver HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\${RF_WV2_GUID}" "pv"
  ${If} $RfWv2Ver == ""
    ReadRegStr $RfWv2Ver HKLM "SOFTWARE\Microsoft\EdgeUpdate\Clients\${RF_WV2_GUID}" "pv"
  ${EndIf}
  ${If} $RfWv2Ver == ""
    ReadRegStr $RfWv2Ver HKCU "SOFTWARE\Microsoft\EdgeUpdate\Clients\${RF_WV2_GUID}" "pv"
  ${EndIf}

  ${If} $RfWv2Ver == ""
  ${OrIf} $RfWv2Ver == "0.0.0.0"
    StrCpy $RfNeedWv2 1
    DetailPrint "WebView2 Evergreen runtime not detected."
  ${Else}
    ${VersionCompare} "${RF_WV2_MIN_VER}" "$RfWv2Ver" $RfWv2Cmp
    ${If} $RfWv2Cmp = 1
      StrCpy $RfNeedWv2 1
      DetailPrint "WebView2 Evergreen runtime ($RfWv2Ver) is older than minimum ${RF_WV2_MIN_VER}."
    ${Else}
      DetailPrint "Usable WebView2 Evergreen runtime detected: $RfWv2Ver"
    ${EndIf}
  ${EndIf}

  ${If} $RfForceWv2 = 1
    StrCpy $RfNeedWv2 1
    !if "${RF_WV2_MODE}" == "offline"
      DetailPrint "Bundled offline WebView2 installer check forced via /FORCEWEBVIEW2INSTALL."
    !else if "${RF_WV2_MODE}" == "online"
      DetailPrint "Online WebView2 bootstrapper check forced via /FORCEWEBVIEW2INSTALL."
    !else
      DetailPrint "WebView2 prerequisite check forced via /FORCEWEBVIEW2INSTALL."
    !endif
  ${EndIf}

  ; 2. Compute approximate disk requirement and check available space honestly.
  StrCpy $RfReqMB 320
  ${If} $RfNeedWv2 = 1
    !if "${RF_WV2_MODE}" == "offline"
      ; Full offline standalone installer (~295 MB extracted) plus installed WebView2 runtime.
      IntOp $RfReqMB $RfReqMB + 650
    !else
      ; Online bootstrapper (~2 MB) downloads and installs WebView2 runtime from Microsoft.
      IntOp $RfReqMB $RfReqMB + 350
    !endif
  ${EndIf}
  StrCpy $RfDiskRoot $INSTDIR 3
  ${DriveSpace} "$RfDiskRoot" "/D=F /S=M" $RfFreeMB
  DetailPrint "Disk space check on $RfDiskRoot: available ~$RfFreeMB MB, required ~$RfReqMB MB."
  ${If} $RfFreeMB < $RfReqMB
    ${IfNot} ${Silent}
      MessageBox MB_RETRYCANCEL|MB_ICONSTOP "Insufficient disk space on $RfDiskRoot.$\r$\n$\r$\nAvailable: $RfFreeMB MB$\r$\nRequired: ~$RfReqMB MB (includes ReelFinch + bundled tools + prerequisite check).$\r$\n$\r$\nFree up space and click Retry, or click Cancel to exit." IDRETRY +2
        Abort "Insufficient disk space ($RfFreeMB MB available, $RfReqMB MB required)."
    ${Else}
      Abort "Insufficient disk space ($RfFreeMB MB available, $RfReqMB MB required)."
    ${EndIf}
  ${EndIf}

  ; 3. If WebView2 is missing (or forced), run the staged WebView2 executable with honest copy.
  ${If} $RfNeedWv2 = 1
  ${AndIf} $UpdateMode <> 1
    !if /FileExists "${RF_WV2_OFFLINE_SRC}"
      !if "${RF_WV2_MODE}" == "offline"
        DetailPrint "Extracting bundled offline WebView2 Evergreen standalone installer..."
      !else if "${RF_WV2_MODE}" == "online"
        DetailPrint "Extracting Microsoft Edge WebView2 Evergreen online bootstrapper..."
      !else
        DetailPrint "Extracting staged Microsoft Edge WebView2 Evergreen setup helper..."
      !endif
      File "/oname=$PLUGINSDIR\MicrosoftEdgeWebView2RuntimeInstallerX64.exe" "${RF_WV2_OFFLINE_SRC}"
      rf_wv2_retry:
      !if "${RF_WV2_MODE}" == "offline"
        DetailPrint "Running bundled offline Microsoft Edge WebView2 Evergreen installer (/silent /install)..."
      !else if "${RF_WV2_MODE}" == "online"
        DetailPrint "Running Microsoft Edge WebView2 online bootstrapper (/silent /install); downloads WebView2 from Microsoft if missing (internet required)..."
      !else
        DetailPrint "Running staged Microsoft Edge WebView2 setup helper (/silent /install); internet may be required if online bootstrapper is staged..."
      !endif
      ExecWait '"$PLUGINSDIR\MicrosoftEdgeWebView2RuntimeInstallerX64.exe" /silent /install' $RfWv2Exit
      !if "${RF_WV2_MODE}" == "offline"
        DetailPrint "Offline WebView2 installer exit code: $RfWv2Exit"
      !else if "${RF_WV2_MODE}" == "online"
        DetailPrint "WebView2 online bootstrapper exit code: $RfWv2Exit"
      !else
        DetailPrint "WebView2 setup helper exit code: $RfWv2Exit"
      !endif
      ; Accept 0 (success) or 3010 (success, reboot suggested) as valid runtime install outcomes.
      ${If} $RfWv2Exit <> 0
      ${AndIf} $RfWv2Exit <> 3010
        ${If} ${Silent}
          !if "${RF_WV2_MODE}" == "offline"
            Abort "Offline WebView2 installer failed with exit code $RfWv2Exit."
          !else if "${RF_WV2_MODE}" == "online"
            Abort "WebView2 online bootstrapper failed with exit code $RfWv2Exit. Internet is required when WebView2 is missing."
          !else
            Abort "WebView2 setup helper failed with exit code $RfWv2Exit."
          !endif
        ${Else}
          !if "${RF_WV2_MODE}" == "offline"
            MessageBox MB_RETRYCANCEL|MB_ICONSTOP "Microsoft Edge WebView2 Evergreen offline installation failed (exit code $RfWv2Exit).$\r$\n$\r$\nOfficial download page: ${RF_WV2_URL}$\r$\n$\r$\nClick Retry to try again, or Cancel to abort setup." IDRETRY rf_wv2_retry
            Abort "Offline WebView2 prerequisite installation aborted (exit code $RfWv2Exit)."
          !else if "${RF_WV2_MODE}" == "online"
            MessageBox MB_RETRYCANCEL|MB_ICONSTOP "Microsoft Edge WebView2 Evergreen download or installation failed (exit code $RfWv2Exit).$\r$\n$\r$\nThis online setup downloads WebView2 from Microsoft when missing and requires an internet connection. Use the offline setup if this PC has no internet, or install WebView2 from: ${RF_WV2_URL}$\r$\n$\r$\nClick Retry to try again, or Cancel to abort setup." IDRETRY rf_wv2_retry
            Abort "WebView2 online bootstrapper aborted (exit code $RfWv2Exit)."
          !else
            MessageBox MB_RETRYCANCEL|MB_ICONSTOP "Microsoft Edge WebView2 Evergreen installation failed (exit code $RfWv2Exit).$\r$\n$\r$\nIf this build contains the online bootstrapper, an internet connection is required when WebView2 is missing.$\r$\nOfficial download page: ${RF_WV2_URL}$\r$\n$\r$\nClick Retry to try again, or Cancel to abort setup." IDRETRY rf_wv2_retry
            Abort "WebView2 prerequisite installation aborted (exit code $RfWv2Exit)."
          !endif
        ${EndIf}
      ${EndIf}
      Delete "$PLUGINSDIR\MicrosoftEdgeWebView2RuntimeInstallerX64.exe"
    !else
      DetailPrint "No WebView2 installer or bootstrapper was bundled in this build."
      ${IfNot} ${Silent}
        MessageBox MB_OK|MB_ICONEXCLAMATION "Microsoft Edge WebView2 Evergreen Runtime is required but missing on this PC.$\r$\n$\r$\nThis build does not include a WebView2 installer. Install it from: ${RF_WV2_URL}"
      ${EndIf}
      Abort "Missing WebView2 Evergreen runtime."
    !endif
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Register per-user Native Messaging host manifest (never installs browser extensions silently, never overwrites working Portable registrations).
  ${If} ${FileExists} "$INSTDIR\rf_native_host.exe"
    ExecWait '"$INSTDIR\rf_native_host.exe" --register-installed'
  ${EndIf}
  ; Log note only: a normal install finishes without extra dialogs, and browser extensions are never installed silently.
  DetailPrint "Browser extension files: $INSTDIR\browser_extension (load them manually in Chrome or Edge)."

  ; Support /RF_RELAUNCH after silent app-updater upgrades (Exec preserves current-user env vars like REELFINCH_DATA_DIR).
  ${GetOptions} $InstallerArgs "/RF_RELAUNCH" $RfRelaunchFlag
  ${IfNot} ${Errors}
    Exec '"$INSTDIR\${MAINBINARYNAME}.exe"'
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Remove Native Messaging and legacy protocol registry entries ONLY if they point inside $INSTDIR.
  ${If} ${FileExists} "$INSTDIR\rf_native_host.exe"
    ExecWait '"$INSTDIR\rf_native_host.exe" --unregister-if-under "$INSTDIR"'
  ${EndIf}
  ; Remove app-owned files that may have arrived via core updates (never touches user downloads).
  Delete "$INSTDIR\rf_*.exe"
  Delete "$INSTDIR\rf_*.json"
  Delete "$INSTDIR\.rf_update_tx.json"
  Delete "$INSTDIR\.rf_update_health_ok.json"
  Delete "$INSTDIR\.rf_update_rollback_notice.json"
  RMDir /r "$INSTDIR\.rf_update_backup"
  RMDir /r "$INSTDIR\.rf_update_staging"
  RMDir /r "$INSTDIR\browser_extension"

  ; Downloads are NEVER removed. App settings in %LOCALAPPDATA%\ReelFinch are preserved by default.
  ${If} $UpdateMode <> 1
    ${IfNot} ${Silent}
    ${AndIf} ${FileExists} "$LOCALAPPDATA\ReelFinch\*.*"
      MessageBox MB_YESNO|MB_DEFBUTTON1|MB_ICONQUESTION "ReelFinch has been uninstalled.$\r$\n$\r$\nKeep your ReelFinch settings, queue, and history in %LOCALAPPDATA%\ReelFinch?$\r$\n$\r$\nClick Yes (recommended) to preserve your app data, or No to delete app settings only. Downloaded videos are never deleted." IDYES rf_keep_data
        RMDir /r "$LOCALAPPDATA\ReelFinch"
        DetailPrint "Removed %LOCALAPPDATA%\ReelFinch at user request."
      rf_keep_data:
    ${EndIf}
  ${EndIf}
!macroend
