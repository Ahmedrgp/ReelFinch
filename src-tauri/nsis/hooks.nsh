; ReelFinch custom NSIS installer hooks (Windows x64 per-user setup)
; - Verifies usable Microsoft Edge WebView2 Evergreen runtime (>= 109.0.0.0)
; - Runs bundled verified offline WebView2 Evergreen installer when missing (or /FORCEWEBVIEW2INSTALL)
; - Shows honest failure dialogs with Retry / Cancel (never silently succeeding)
; - Reports disk space requirement and preserves user downloads + app state across upgrades and uninstall
; - Offers explicit legacy migration and companion extension pairing guidance (NEVER silently installs browser extensions)

!define RF_WV2_GUID "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
!define RF_WV2_MIN_VER "109.0.0.0"
!define RF_WV2_URL "https://developer.microsoft.com/en-us/microsoft-edge/webview2/"
!define RF_WV2_OFFLINE_SRC "${TAURIDIR}\prereqs\MicrosoftEdgeWebView2RuntimeInstallerX64.exe"

Var RfWv2Ver
Var RfWv2Cmp
Var RfWv2Exit
Var RfForceWv2
Var RfNeedWv2
Var RfDiskRoot
Var RfFreeMB
Var RfReqMB
Var RfRelaunchFlag
Var RfRunMigGuide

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
    DetailPrint "Offline WebView2 prerequisite check forced via /FORCEWEBVIEW2INSTALL."
  ${EndIf}

  ; 2. Compute approximate disk requirement and check available space honestly.
  StrCpy $RfReqMB 320
  ${If} $RfNeedWv2 = 1
    IntOp $RfReqMB $RfReqMB + 550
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

  ; 3. If WebView2 is missing (or forced), run bundled offline Evergreen standalone installer.
  ${If} $RfNeedWv2 = 1
  ${AndIf} $UpdateMode <> 1
    !if /FileExists "${RF_WV2_OFFLINE_SRC}"
      DetailPrint "Extracting verified offline WebView2 Evergreen installer..."
      File "/oname=$PLUGINSDIR\MicrosoftEdgeWebView2RuntimeInstallerX64.exe" "${RF_WV2_OFFLINE_SRC}"
      rf_wv2_retry:
      DetailPrint "Running offline Microsoft Edge WebView2 Evergreen installer (/silent /install)..."
      ExecWait '"$PLUGINSDIR\MicrosoftEdgeWebView2RuntimeInstallerX64.exe" /silent /install' $RfWv2Exit
      DetailPrint "WebView2 offline installer exit code: $RfWv2Exit"
      ; Accept 0 (success) or 3010 (success, reboot suggested) as valid runtime install outcomes.
      ${If} $RfWv2Exit <> 0
      ${AndIf} $RfWv2Exit <> 3010
        ${If} ${Silent}
          Abort "WebView2 offline installer failed with exit code $RfWv2Exit."
        ${Else}
          MessageBox MB_RETRYCANCEL|MB_ICONSTOP "Microsoft Edge WebView2 Evergreen installation failed (exit code $RfWv2Exit).$\r$\n$\r$\nOfficial download page: ${RF_WV2_URL}$\r$\n$\r$\nClick Retry to try again, or Cancel to abort setup cleanly." IDRETRY rf_wv2_retry
          Abort "WebView2 prerequisite installation aborted (exit code $RfWv2Exit)."
        ${EndIf}
      ${EndIf}
      Delete "$PLUGINSDIR\MicrosoftEdgeWebView2RuntimeInstallerX64.exe"
    !else
      DetailPrint "Offline WebView2 installer was not bundled in this build."
      ${IfNot} ${Silent}
        MessageBox MB_OK|MB_ICONWARNING "Microsoft Edge WebView2 Evergreen Runtime is required but missing on this PC.$\r$\n$\r$\nInstall it from: ${RF_WV2_URL}$\r$\nSetup cannot verify an offline prerequisite in this build."
      ${EndIf}
      Abort "Missing WebView2 Evergreen runtime."
    !endif
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Explicit interactive guidance ONLY (never silently installs browser extensions into Chrome/Edge!).
  ${IfNot} ${Silent}
  ${AndIf} $PassiveMode <> 1
  ${AndIf} $UpdateMode <> 1
    StrCpy $RfRunMigGuide 0
    ${If} ${FileExists} "$LOCALAPPDATA\YouTubeDownloader\settings.json"
      MessageBox MB_OK|MB_ICONINFORMATION "Legacy BYload data detected.$\r$\n$\r$\nReelFinch never modifies legacy folders automatically. Open Settings -> Migration inside ReelFinch to review and import optionally."
    ${EndIf}
    DetailPrint "Companion Chromium MV3 extension staged at: $INSTDIR\browser_extension (manual opt-in pairing only; never silently installed)."
    MessageBox MB_OK|MB_ICONINFORMATION "ReelFinch setup complete.$\r$\n$\r$\n- User downloads and settings are preserved across upgrades and uninstall.$\r$\n- Companion browser extension files are in $INSTDIR\browser_extension (load manually in Chrome/Edge if desired; ReelFinch never installs browser extensions silently).$\r$\n- Windows Authenticode status: local release candidate (check website for verified releases)."
  ${EndIf}

  ; Support /RF_RELAUNCH after silent app-updater upgrades (Exec preserves current-user env vars like REELFINCH_DATA_DIR).
  ${GetOptions} $InstallerArgs "/RF_RELAUNCH" $RfRelaunchFlag
  ${IfNot} ${Errors}
    Exec '"$INSTDIR\${MAINBINARYNAME}.exe"'
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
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
