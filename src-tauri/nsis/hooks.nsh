; ReelFinch custom NSIS installer hooks (Windows x64 per-user setup)
; - Verifies usable Microsoft Edge WebView2 Evergreen runtime (>= 109.0.0.0)
; - Runs staged WebView2 executable honestly according to RF_WV2_MODE ("online" bootstrapper vs "offline" standalone)
; - Bilingual English LTR & Arabic RTL LangString dialogs (plain human copy, zero em/en dashes)
; - Fixes disk-space Retry loop (rf_disk_space_check:) so Retry genuinely re-measures free space
; - Registers per-user Native Messaging host without silently installing any browser extension

!define RF_WV2_GUID "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
!define RF_WV2_MIN_VER "109.0.0.0"
!define RF_WV2_URL "https://developer.microsoft.com/en-us/microsoft-edge/webview2/"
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

!macro RF_DEFINE_LANGSTRINGS
  ; English strings (1033)
  LangString RF_DIR_SUBTITLE ${LANG_ENGLISH} "Choose where to install ReelFinch on this PC."
  LangString RF_DIR_HEADER ${LANG_ENGLISH} "Install ReelFinch"
  LangString RF_INSTALL_BTN ${LANG_ENGLISH} "Install"
  LangString RF_FINISH_TITLE ${LANG_ENGLISH} "ReelFinch is ready"
  LangString RF_FINISH_SUB ${LANG_ENGLISH} "ReelFinch was installed. You can open it now or close setup."
  LangString RF_DISK_SPACE_MSG ${LANG_ENGLISH} "Insufficient disk space on $RfDiskRoot.$\r$\n$\r$\nAvailable: $RfFreeMB MB$\r$\nRequired: ~$RfReqMB MB (includes ReelFinch, bundled tools, and prerequisite check).$\r$\n$\r$\nFree up space and click Retry, or click Cancel to exit."
  LangString RF_WV2_OFFLINE_FAIL ${LANG_ENGLISH} "Microsoft Edge WebView2 Evergreen offline installation failed (exit code $RfWv2Exit).$\r$\n$\r$\nOfficial download page: ${RF_WV2_URL}$\r$\n$\r$\nClick Retry to try again, or Cancel to abort setup."
  LangString RF_WV2_ONLINE_FAIL ${LANG_ENGLISH} "Microsoft Edge WebView2 Evergreen download or installation failed (exit code $RfWv2Exit).$\r$\n$\r$\nThis online setup downloads WebView2 from Microsoft when missing and requires an internet connection. Use the offline setup if this PC has no internet, or install WebView2 from: ${RF_WV2_URL}$\r$\n$\r$\nClick Retry to try again, or Cancel to abort setup."
  LangString RF_WV2_UNSPEC_FAIL ${LANG_ENGLISH} "Microsoft Edge WebView2 Evergreen installation failed (exit code $RfWv2Exit).$\r$\n$\r$\nIf this build contains the online bootstrapper, an internet connection is required when WebView2 is missing.$\r$\nOfficial download page: ${RF_WV2_URL}$\r$\n$\r$\nClick Retry to try again, or Cancel to abort setup."
  LangString RF_WV2_MISSING_MSG ${LANG_ENGLISH} "Microsoft Edge WebView2 Evergreen Runtime is required but missing on this PC.$\r$\n$\r$\nThis build does not include a WebView2 installer. Install it from: ${RF_WV2_URL}"
  LangString RF_UNINST_KEEP_DATA ${LANG_ENGLISH} "ReelFinch has been uninstalled.$\r$\n$\r$\nKeep your ReelFinch settings, queue, and history in %LOCALAPPDATA%\ReelFinch?$\r$\n$\r$\nClick Yes (recommended) to preserve your app data, or No to delete app settings only. Downloaded videos are never deleted."
  LangString RF_LOG_EXT_PATH ${LANG_ENGLISH} "Browser extension files: $INSTDIR\browser_extension (load them manually in Chrome or Edge)."

  ; Arabic strings (1025)
  LangString RF_DIR_SUBTITLE ${LANG_ARABIC} "اختر مكان تثبيت ReelFinch على هذا الجهاز."
  LangString RF_DIR_HEADER ${LANG_ARABIC} "تثبيت ReelFinch"
  LangString RF_INSTALL_BTN ${LANG_ARABIC} "تثبيت"
  LangString RF_FINISH_TITLE ${LANG_ARABIC} "اكتمل تثبيت ReelFinch"
  LangString RF_FINISH_SUB ${LANG_ARABIC} "تم تثبيت ReelFinch بنجاح. يمكنك فتحه الآن أو إغلاق المثبت."
  LangString RF_DISK_SPACE_MSG ${LANG_ARABIC} "المساحة المتوفرة غير كافية على القرص $RfDiskRoot.$\r$\n$\r$\nالمتاح: $RfFreeMB MB$\r$\nالمطلوب تقريبا: $RfReqMB MB (يشمل ReelFinch والأدوات المرفقة وفحص المتطلبات).$\r$\n$\r$\nوفر مساحة ثم اضغط إعادة المحاولة، أو اضغط إلغاء للخروج."
  LangString RF_WV2_OFFLINE_FAIL ${LANG_ARABIC} "فشل تثبيت حزمة Microsoft Edge WebView2 المدمجة (رمز الخروج $RfWv2Exit).$\r$\n$\r$\nصفحة التنزيل الرسمية: ${RF_WV2_URL}$\r$\n$\r$\nاضغط إعادة المحاولة أو إلغاء لإنهاء التثبيت."
  LangString RF_WV2_ONLINE_FAIL ${LANG_ARABIC} "فشل تنزيل أو تثبيت Microsoft Edge WebView2 (رمز الخروج $RfWv2Exit).$\r$\n$\r$\nهذا المثبت ينزل WebView2 من Microsoft عند عدم وجوده ويحتاج إنترنت. استخدم المثبت الكامل دون إنترنت إذا كان الجهاز غير متصل، أو ثبته من: ${RF_WV2_URL}$\r$\n$\r$\nاضغط إعادة المحاولة أو إلغاء لإنهاء التثبيت."
  LangString RF_WV2_UNSPEC_FAIL ${LANG_ARABIC} "فشل تثبيت Microsoft Edge WebView2 (رمز الخروج $RfWv2Exit).$\r$\n$\r$\nإذا كانت هذه النسخة تحتوي على المثبت المتصل بالإنترنت فيلزم اتصال بالإنترنت عند غياب WebView2.$\r$\nصفحة التنزيل الرسمية: ${RF_WV2_URL}$\r$\n$\r$\nاضغط إعادة المحاولة أو إلغاء لإنهاء التثبيت."
  LangString RF_WV2_MISSING_MSG ${LANG_ARABIC} "يلزم وجود Microsoft Edge WebView2 Evergreen Runtime على هذا الجهاز.$\r$\n$\r$\nهذه النسخة لا تضم مثبت WebView2. نزّله من: ${RF_WV2_URL}"
  LangString RF_UNINST_KEEP_DATA ${LANG_ARABIC} "تمت إزالة ReelFinch.$\r$\n$\r$\nهل تريد الاحتفاظ بإعداداتك والطابور والسجل داخل %LOCALAPPDATA%\ReelFinch؟$\r$\n$\r$\nاضغط نعم (موصى به) للاحتفاظ بالبيانات، أو لا لحذف إعدادات التطبيق فقط. الفيديوهات التي نزلتها لا تحذف أبدا."
  LangString RF_LOG_EXT_PATH ${LANG_ARABIC} "ملفات إضافة المتصفح: $INSTDIR\browser_extension (حمّلها يدويا من Chrome أو Edge)."

  ; Arabic translations for Tauri default installer strings
  LangString addOrReinstall ${LANG_ARABIC} "إعادة التثبيت أو تحديث المكونات"
  LangString alreadyInstalled ${LANG_ARABIC} "مثبت بالفعل"
  LangString alreadyInstalledLong ${LANG_ARABIC} "الإصدار ${VERSION} من ${PRODUCTNAME} مثبت بالفعل. اختر الإجراء المطلوب ثم اضغط التالي."
  LangString appRunning ${LANG_ARABIC} "برنامج ${PRODUCTNAME} يعمل حاليا. أغلقه أولا ثم حاول مرة أخرى."
  LangString noPermissionToCloseApp ${LANG_ARABIC} "لا توجد صلاحية كافية لإغلاق ${PRODUCTNAME}. أغلقه يدويا ثم حاول مرة أخرى."
  LangString appRunningOkKill ${LANG_ARABIC} "برنامج ${PRODUCTNAME} يعمل حاليا.$\nاضغط موافق لإغلاقه والمتابعة."
  LangString chooseMaintenanceOption ${LANG_ARABIC} "اختر إجراء الصيانة المطلوب."
  LangString chooseHowToInstall ${LANG_ARABIC} "اختر طريقة تثبيت ${PRODUCTNAME}."
  LangString createDesktop ${LANG_ARABIC} "إنشاء اختصار على سطح المكتب"
  LangString dontUninstall ${LANG_ARABIC} "عدم الإزالة"
  LangString dontUninstallDowngrade ${LANG_ARABIC} "عدم الإزالة (الرجوع لإصدار أقدم غير مفعل هنا)"
  LangString failedToKillApp ${LANG_ARABIC} "تعذر إغلاق ${PRODUCTNAME}. أغلقه يدويا ثم حاول مرة أخرى."
  LangString installingWebview2 ${LANG_ARABIC} "جاري تثبيت WebView2..."
  LangString newerVersionInstalled ${LANG_ARABIC} "يوجد إصدار أحدث من ${PRODUCTNAME} مثبت حاليا. يفضل إزالته قبل تثبيت إصدار أقدم."
  LangString older ${LANG_ARABIC} "أقدم"
  LangString olderOrUnknownVersionInstalled ${LANG_ARABIC} "يوجد إصدار $ExistingVersionKind من ${PRODUCTNAME} مثبت حاليا. اختر الإجراء المطلوب ثم اضغط التالي."
  LangString silentDowngrades ${LANG_ARABIC} "الرجوع لإصدار أقدم غير متاح في التثبيت الصامت."
  LangString unableToUninstall ${LANG_ARABIC} "تعذر إزالة الإصدار الحالي."
  LangString uninstallApp ${LANG_ARABIC} "إزالة ${PRODUCTNAME}"
  LangString uninstallBeforeInstalling ${LANG_ARABIC} "إزالة الإصدار الحالي قبل التثبيت"
  LangString unknown ${LANG_ARABIC} "غير معروف"
  LangString webview2AbortError ${LANG_ARABIC} "فشل تثبيت WebView2. لا يمكن تشغيل التطبيق بدونه."
  LangString webview2DownloadError ${LANG_ARABIC} "فشل تنزيل WebView2: $Webview2DownloadResult"
  LangString webview2DownloadSuccess ${LANG_ARABIC} "تم تنزيل مثبت WebView2 بنجاح."
  LangString webview2Downloading ${LANG_ARABIC} "جاري تنزيل مثبت WebView2..."
  LangString webview2InstallError ${LANG_ARABIC} "فشل تثبيت WebView2 برمز الخروج $Webview2InstallExitCode"
  LangString webview2InstallSuccess ${LANG_ARABIC} "تم تثبيت WebView2 بنجاح."
  LangString deleteAppData ${LANG_ARABIC} "حذف بيانات التطبيق"
!macroend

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

  ; 2. Compute approximate disk requirement and loop cleanly on Retry (fixes F17).
  StrCpy $RfReqMB 320
  ${If} $RfNeedWv2 = 1
    !if "${RF_WV2_MODE}" == "offline"
      IntOp $RfReqMB $RfReqMB + 650
    !else
      IntOp $RfReqMB $RfReqMB + 350
    !endif
  ${EndIf}
  StrCpy $RfDiskRoot $INSTDIR 3
  rf_disk_space_check:
  ${DriveSpace} "$RfDiskRoot" "/D=F /S=M" $RfFreeMB
  DetailPrint "Disk space check on $RfDiskRoot: available ~$RfFreeMB MB, required ~$RfReqMB MB."
  ${If} $RfFreeMB < $RfReqMB
    ${IfNot} ${Silent}
      MessageBox MB_RETRYCANCEL|MB_ICONSTOP "$(RF_DISK_SPACE_MSG)" IDRETRY rf_disk_space_check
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
            MessageBox MB_RETRYCANCEL|MB_ICONSTOP "$(RF_WV2_OFFLINE_FAIL)" IDRETRY rf_wv2_retry
            Abort "Offline WebView2 prerequisite installation aborted (exit code $RfWv2Exit)."
          !else if "${RF_WV2_MODE}" == "online"
            MessageBox MB_RETRYCANCEL|MB_ICONSTOP "$(RF_WV2_ONLINE_FAIL)" IDRETRY rf_wv2_retry
            Abort "WebView2 online bootstrapper aborted (exit code $RfWv2Exit)."
          !else
            MessageBox MB_RETRYCANCEL|MB_ICONSTOP "$(RF_WV2_UNSPEC_FAIL)" IDRETRY rf_wv2_retry
            Abort "WebView2 prerequisite installation aborted (exit code $RfWv2Exit)."
          !endif
        ${EndIf}
      ${EndIf}
      Delete "$PLUGINSDIR\MicrosoftEdgeWebView2RuntimeInstallerX64.exe"
    !else
      DetailPrint "No WebView2 installer or bootstrapper was bundled in this build."
      ${IfNot} ${Silent}
        MessageBox MB_OK|MB_ICONEXCLAMATION "$(RF_WV2_MISSING_MSG)"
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
  DetailPrint "$(RF_LOG_EXT_PATH)"

  ; Support /RF_RELAUNCH after silent app-updater upgrades (Exec preserves current-user env vars like REELFINCH_DATA_DIR).
  ${GetOptions} $InstallerArgs "/RF_RELAUNCH" $RfRelaunchFlag
  ${IfNot} ${Errors}
    Exec '"$INSTDIR\${MAINBINARYNAME}.exe"'
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Remove Native Messaging and legacy protocol registry entries BEFORE rf_native_host.exe is deleted.
  ${If} ${FileExists} "$INSTDIR\rf_native_host.exe"
    ExecWait '"$INSTDIR\rf_native_host.exe" --unregister-if-under "$INSTDIR"'
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Remove app-owned files that may have arrived via core updates (never touches user downloads).
  Delete "$INSTDIR\rf_*.exe"
  Delete "$INSTDIR\rf_*.json"
  Delete "$INSTDIR\.rf_update_tx.json"
  Delete "$INSTDIR\.rf_update_health_ok.json"
  Delete "$INSTDIR\.rf_update_rollback_notice.json"
  RMDir /r "$INSTDIR\.rf_update_backup"
  RMDir /r "$INSTDIR\.rf_update_staging"
  RMDir /r "$INSTDIR\browser_extension"
  ; Remove install directory only if now empty (never deletes user files).
  RMDir "$INSTDIR"

  ; Downloaded videos are never deleted. App settings in %LOCALAPPDATA%\ReelFinch are preserved by default.
  ${If} $UpdateMode <> 1
    ${IfNot} ${Silent}
    ${AndIf} ${FileExists} "$LOCALAPPDATA\ReelFinch\*.*"
      MessageBox MB_YESNO|MB_DEFBUTTON1|MB_ICONQUESTION "$(RF_UNINST_KEEP_DATA)" IDYES rf_keep_data
        RMDir /r "$LOCALAPPDATA\ReelFinch"
        DetailPrint "Removed %LOCALAPPDATA%\ReelFinch at user request."
      rf_keep_data:
    ${EndIf}
  ${EndIf}
!macroend
