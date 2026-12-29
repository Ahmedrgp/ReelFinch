; PINNED_TAURI_CLI_VERSION=2.13.1
; ReelFinch custom dark bilingual NSIS template pinned to @tauri-apps/cli 2.13.1.
; Checked by scripts/check_release.ps1 so CLI upgrades trigger an explicit template review.

Target {{installer_target}}
Unicode {{unicode}}
ManifestDPIAware true
ManifestDPIAwareness PerMonitorV2

!if "{{compression}}" == "none"
  SetCompress off
!else
  SetCompressor /SOLID "{{compression}}"
!endif

{{#if signed_plugins_path}}
!addplugindir "{{signed_plugins_path}}"
{{else}}
{{#each additional_plugins_paths}}
!addplugindir "{{this}}"
{{/each}}
{{/if}}

!include MUI2.nsh
!include FileFunc.nsh
!include x64.nsh
!include WordFunc.nsh
!include "FileAssociation.nsh"
!include "Win\COM.nsh"
!include "Win\Propkey.nsh"
!include "Win\RestartManager.nsh"
!include "StrFunc.nsh"
${StrCase}
${StrLoc}

{{#if tauri_dir}}
!define TAURIDIR "{{tauri_dir}}"
{{/if}}

{{#if installer_hooks}}
!include "{{installer_hooks}}"
{{/if}}

!define MANUFACTURER "{{manufacturer}}"
!define PRODUCTNAME "{{product_name}}"
!define VERSION "{{version}}"
!define VERSIONWITHBUILD "{{version_with_build}}"
!define HOMEPAGE "{{homepage}}"
!define INSTALLMODE "{{install_mode}}"
!define LICENSE "{{license}}"
!define INSTALLERICON "{{installer_icon}}"
!define SIDEBARIMAGE "{{sidebar_image}}"
!define HEADERIMAGE "{{header_image}}"
!define UNINSTALLERICON "{{uninstaller_icon}}"
!define UNINSTALLERHEADERIMAGE "{{uninstaller_header_image}}"
!define MAINBINARYNAME "{{main_binary_name}}"
!define MAINBINARYSRCPATH "{{main_binary_path}}"
!define BUNDLEID "{{bundle_id}}"
!define COPYRIGHT "{{copyright}}"
!define OUTFILE "{{out_file}}"
!define ARCH "{{arch}}"
!define ALLOWDOWNGRADES "{{allow_downgrades}}"
!define DISPLAYLANGUAGESELECTOR "{{display_language_selector}}"
!define INSTALLWEBVIEW2MODE "{{install_webview2_mode}}"
!define WEBVIEW2INSTALLERARGS "{{webview2_installer_args}}"
!define WEBVIEW2BOOTSTRAPPERPATH "{{webview2_bootstrapper_path}}"
!define WEBVIEW2INSTALLERPATH "{{webview2_installer_path}}"
!define MINIMUMWEBVIEW2VERSION "{{minimum_webview2_version}}"
!define WINDOWSUNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall"
!define UNINSTKEY "${WINDOWSUNINSTKEY}\${PRODUCTNAME}"
!define MANUKEY "Software\${MANUFACTURER}"
!define MANUPRODUCTKEY "${MANUKEY}\${PRODUCTNAME}"
!define UNINSTALLERSIGNCOMMAND "{{uninstaller_sign_cmd}}"
!define ESTIMATEDSIZE "{{estimated_size}}"
!define STARTMENUFOLDER "{{start_menu_folder}}"

!addplugindir "${ADDITIONALPLUGINSPATH}"

; Dark Glass theme constants (hex strings for SetCtlColors; 0x00BBGGRR for DWM)
!define RF_HEX_BG "151515"
!define RF_HEX_SURFACE "1F1F1F"
!define RF_HEX_INK "FFF6EB"
!define RF_HEX_MUTED "C8BCB0"
!define RF_HEX_SUBTLE "8E857D"
!define RF_DWM_DARK 1
!define RF_DWM_CAPTION_BGR 0x00151515
!define RF_DWM_TEXT_BGR 0x00EBF6FF
!define RF_DWM_BORDER_BGR 0x002B2B2B
!define RF_ACCENT_BGR 0x002D81FF
!define RF_PROG_BG_BGR 0x00262626
!ifndef PBM_SETBARCOLOR
!define PBM_SETBARCOLOR 0x0409
!endif
!ifndef PBM_SETBKCOLOR
!define PBM_SETBKCOLOR 0x2001
!endif
!ifndef SPI_GETHIGHCONTRAST
!define SPI_GETHIGHCONTRAST 0x0042
!endif

Var InstallerArgs
Var PassiveMode
Var UpdateMode
Var NoShortcutMode
Var AppStartMenuFolder
Var WixUninstallKey
Var PreviousInstallDir
Var OldMainBinaryName
Var CmdLineInstallDir
Var ExistingVersion
Var VersionCompareResult
Var RfHighContrast
Var RfForcedLang
Var RfTmpWnd
Var RfTmpHwnd
Var RfTmpUILang
Var un.RfHighContrast
Var un.RfTmpWnd
Var un.RfTmpHwnd
Var un.RfForcedLang
Var un.RfTmpUILang

!include "console.nsh"
!include "context.nsh"
!include "dpi.nsh"
!include "process.nsh"
!include "shell.nsh"
!include "shortcuts.nsh"

Name "${PRODUCTNAME}"
BrandingText "${COPYRIGHT}"
OutFile "${OUTFILE}"

!define PLACEHOLDER_INSTALL_DIR "placeholder\${PRODUCTNAME}"
InstallDir "${PLACEHOLDER_INSTALL_DIR}"

VIProductVersion "${VERSIONWITHBUILD}"
VIAddVersionKey "ProductName" "${PRODUCTNAME}"
VIAddVersionKey "FileDescription" "${PRODUCTNAME}"
VIAddVersionKey "LegalCopyright" "${COPYRIGHT}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

!if "${UNINSTALLERSIGNCOMMAND}" != ""
  !uninstfinalize '${UNINSTALLERSIGNCOMMAND}'
!endif

!if "${INSTALLMODE}" == "perMachine"
  RequestExecutionLevel admin
!endif
!if "${INSTALLMODE}" == "currentUser"
  RequestExecutionLevel user
!endif
!if "${INSTALLMODE}" == "both"
  !define MULTIUSER_MUI
  !define MULTIUSER_INSTALLMODE_INSTDIR "${PRODUCTNAME}"
  !define MULTIUSER_INSTALLMODE_COMMANDLINE
  !if "${ARCH}" == "x64"
    !define MULTIUSER_USE_PROGRAMFILES64
  !else if "${ARCH}" == "arm64"
    !define MULTIUSER_USE_PROGRAMFILES64
  !endif
  !define MULTIUSER_INSTALLMODE_DEFAULT_REGISTRY_KEY "${UNINSTKEY}"
  !define MULTIUSER_INSTALLMODE_DEFAULT_REGISTRY_VALUENAME "CurrentUser"
  !define MULTIUSER_INSTALLMODEPAGE_SHOWUSERNAME
  !define MULTIUSER_INSTALLMODE_FUNCTION SetMultiUserInstallLocation
  !define MULTIUSER_EXECUTIONLEVEL Highest
  !include MultiUser.nsh
!endif

!if "${INSTALLERICON}" != ""
  !ifndef MUI_ICON
    !define MUI_ICON "${INSTALLERICON}"
  !endif
!endif

!if "${SIDEBARIMAGE}" != ""
  !define MUI_WELCOMEFINISHPAGE_BITMAP "${SIDEBARIMAGE}"
  !define MUI_WELCOMEFINISHPAGE_BITMAP_NOSTRETCH
!endif

!if "${HEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE
!else if "${UNINSTALLERHEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE
!endif

!if "${HEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE_BITMAP "${HEADERIMAGE}"
  !define MUI_HEADERIMAGE_BITMAP_NOSTRETCH
!endif

!if "${UNINSTALLERHEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE_UNBITMAP "${UNINSTALLERHEADERIMAGE}"
!endif

!if "${UNINSTALLERICON}" != ""
  !ifndef MUI_UNICON
    !define MUI_UNICON "${UNINSTALLERICON}"
  !endif
!endif

!define MUI_CUSTOMFUNCTION_GUIINIT RfGuiInit
!define MUI_CUSTOMFUNCTION_UNGUIINIT un.RfGuiInit

!define MUI_LANGDLL_REGISTRY_ROOT "HKCU"
!define MUI_LANGDLL_REGISTRY_KEY "${MANUPRODUCTKEY}"
!define MUI_LANGDLL_REGISTRY_VALUENAME "Installer Language"

; Streamlined 2-screen flow:
;   Screen 1: Destination folder (Welcome + Folder + Install button)
;   Screen 2: Install progress -> Finish state (Launch ReelFinch + Desktop shortcut)
; Reinstall/upgrade options page shows ONLY when a previous installation already exists.
!include "pages\reinstall.nsh"
Page custom PageReinstall PageLeaveReinstall

!define MUI_DIRECTORYPAGE_TEXT_TOP "$(RF_DIR_SUBTITLE)"
!define MUI_PAGE_HEADER_TEXT "$(RF_DIR_HEADER)"
!define MUI_PAGE_HEADER_SUBTEXT "${PRODUCTNAME} v${VERSION}"
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!define MUI_PAGE_CUSTOMFUNCTION_SHOW RfStyleDirPage
!insertmacro MUI_PAGE_DIRECTORY

!if "${STARTMENUFOLDER}" != ""
  !define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
  !define MUI_STARTMENUPAGE_DEFAULTFOLDER "${STARTMENUFOLDER}"
!else
  !define MUI_PAGE_CUSTOMFUNCTION_PRE Skip
!endif
!insertmacro MUI_PAGE_STARTMENU Application $AppStartMenuFolder

!define MUI_PAGE_CUSTOMFUNCTION_SHOW RfStyleInstPage
!insertmacro MUI_PAGE_INSTFILES

!define MUI_FINISHPAGE_NOAUTOCLOSE
!define MUI_FINISHPAGE_TITLE "$(RF_FINISH_TITLE)"
!define MUI_FINISHPAGE_TEXT "$(RF_FINISH_SUB)"
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "$(createDesktop)"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION CreateOrUpdateDesktopShortcut
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION RunMainBinary
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!define MUI_PAGE_CUSTOMFUNCTION_SHOW RfStyleFinishPage
!ifmacrodef NSIS_HOOK_PREFINISHPAGE
  !insertmacro NSIS_HOOK_PREFINISHPAGE
!endif
!insertmacro MUI_PAGE_FINISH

Function RunMainBinary
  nsis_tauri_utils::RunAsUser "$INSTDIR\${MAINBINARYNAME}.exe" ""
FunctionEnd

; Uninstaller Pages (matching dark branded styling + High Contrast fallback)
!include "pages\uninstall-confirm.nsh"
!define MUI_PAGE_CUSTOMFUNCTION_SHOW un.RfConfirmAndStyle
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE un.ConfirmLeave
!define MUI_PAGE_CUSTOMFUNCTION_PRE un.SkipIfPassive
!insertmacro MUI_UNPAGE_CONFIRM

!define MUI_PAGE_CUSTOMFUNCTION_SHOW un.RfStyleInstPage
!insertmacro MUI_UNPAGE_INSTFILES

; Languages
{{#each languages}}
!insertmacro MUI_LANGUAGE "{{this}}"
LangString choowHowToInstall 0 ""
{{/each}}
!insertmacro MUI_RESERVEFILE_LANGDLL
{{#each language_files}}
  !include "{{this}}"
{{/each}}

!ifmacrodef RF_DEFINE_LANGSTRINGS
  !insertmacro RF_DEFINE_LANGSTRINGS
!endif

; ---------- High Contrast detection & DWM Dark Glass styling ----------
!macro RF_DETECT_HIGH_CONTRAST OUT_VAR
  StrCpy ${OUT_VAR} 0
  System::Call '*(&i4 16, &i4 0, p 0) p .R0'
  ${If} $R0 != 0
    System::Call 'user32::SystemParametersInfoW(i ${SPI_GETHIGHCONTRAST}, i 16, p R0, i 0) i .R1'
    ${If} $R1 <> 0
      System::Call '*$R0(&i4, &i4 .R2)'
      IntOp $R2 $R2 & 1
      ${If} $R2 <> 0
        StrCpy ${OUT_VAR} 1
      ${EndIf}
    ${EndIf}
    System::Free $R0
  ${EndIf}
!macroend

!macro RF_APPLY_DWM_DARK HWND_VAR
  System::Call 'dwmapi::DwmSetWindowAttribute(p ${HWND_VAR}, i 20, *i ${RF_DWM_DARK}, i 4)'
  System::Call 'dwmapi::DwmSetWindowAttribute(p ${HWND_VAR}, i 19, *i ${RF_DWM_DARK}, i 4)'
  System::Call 'dwmapi::DwmSetWindowAttribute(p ${HWND_VAR}, i 35, *i ${RF_DWM_CAPTION_BGR}, i 4)'
  System::Call 'dwmapi::DwmSetWindowAttribute(p ${HWND_VAR}, i 36, *i ${RF_DWM_TEXT_BGR}, i 4)'
  System::Call 'dwmapi::DwmSetWindowAttribute(p ${HWND_VAR}, i 34, *i ${RF_DWM_BORDER_BGR}, i 4)'
!macroend

!macro RF_APPLY_DARK_BUTTON HWND_VAR
  ${If} ${HWND_VAR} <> 0
    System::Call 'uxtheme::SetWindowTheme(p ${HWND_VAR}, w "DarkMode_Explorer", p 0)'
  ${EndIf}
!macroend

!macro RF_STRIP_THEME HWND_VAR
  ${If} ${HWND_VAR} <> 0
    System::Call 'uxtheme::SetWindowTheme(p ${HWND_VAR}, w "", w "")'
  ${EndIf}
!macroend

!macro RF_STYLE_CHROME HC_VAR TMP_VAR
  ${If} ${HC_VAR} = 0
    !insertmacro RF_APPLY_DWM_DARK $HWNDPARENT
    SetCtlColors $HWNDPARENT "${RF_HEX_INK}" "${RF_HEX_BG}"
    ; Header background, title, subtitle
    GetDlgItem ${TMP_VAR} $HWNDPARENT 1034
    SetCtlColors ${TMP_VAR} "${RF_HEX_INK}" "${RF_HEX_BG}"
    GetDlgItem ${TMP_VAR} $HWNDPARENT 1037
    SetCtlColors ${TMP_VAR} "${RF_HEX_INK}" "${RF_HEX_BG}"
    GetDlgItem ${TMP_VAR} $HWNDPARENT 1038
    SetCtlColors ${TMP_VAR} "${RF_HEX_MUTED}" "${RF_HEX_BG}"
    ; Hide bright etched white horizontal dividers (header 1036, legacy 1035/1045)
    GetDlgItem ${TMP_VAR} $HWNDPARENT 1036
    ${If} ${TMP_VAR} <> 0
      ShowWindow ${TMP_VAR} 0
    ${EndIf}
    GetDlgItem ${TMP_VAR} $HWNDPARENT 1035
    ${If} ${TMP_VAR} <> 0
      ShowWindow ${TMP_VAR} 0
    ${EndIf}
    GetDlgItem ${TMP_VAR} $HWNDPARENT 1045
    ${If} ${TMP_VAR} <> 0
      ShowWindow ${TMP_VAR} 0
    ${EndIf}
    ; BrandingText: enable 1028 so GDI stops drawing disabled embossed shadow; keep 1256 hidden
    GetDlgItem ${TMP_VAR} $HWNDPARENT 1256
    ${If} ${TMP_VAR} <> 0
      ShowWindow ${TMP_VAR} 0
    ${EndIf}
    GetDlgItem ${TMP_VAR} $HWNDPARENT 1028
    ${If} ${TMP_VAR} <> 0
      EnableWindow ${TMP_VAR} 1
      SetCtlColors ${TMP_VAR} "${RF_HEX_SUBTLE}" "${RF_HEX_BG}"
    ${EndIf}
    ; Native dark-mode chrome buttons (Next/Install/Finish, Cancel, Back)
    GetDlgItem ${TMP_VAR} $HWNDPARENT 1
    !insertmacro RF_APPLY_DARK_BUTTON ${TMP_VAR}
    GetDlgItem ${TMP_VAR} $HWNDPARENT 2
    !insertmacro RF_APPLY_DARK_BUTTON ${TMP_VAR}
    GetDlgItem ${TMP_VAR} $HWNDPARENT 3
    !insertmacro RF_APPLY_DARK_BUTTON ${TMP_VAR}
  ${EndIf}
!macroend

Function RfGuiInit
  !insertmacro RF_DETECT_HIGH_CONTRAST $RfHighContrast
  !insertmacro RF_STYLE_CHROME $RfHighContrast $RfTmpWnd
FunctionEnd

Function un.RfGuiInit
  !insertmacro RF_DETECT_HIGH_CONTRAST $un.RfHighContrast
  !insertmacro RF_STYLE_CHROME $un.RfHighContrast $un.RfTmpWnd
FunctionEnd

Function RfStyleDirPage
  ${If} $RfHighContrast = 0
    !insertmacro RF_STYLE_CHROME $RfHighContrast $RfTmpWnd
    FindWindow $RfTmpHwnd "#32770" "" $HWNDPARENT
    SetCtlColors $RfTmpHwnd "${RF_HEX_INK}" "${RF_HEX_BG}"
    ; Directory top text, group box (strip uxtheme so caption respects light text), edit box, browse button, space labels
    GetDlgItem $RfTmpWnd $RfTmpHwnd 1006
    SetCtlColors $RfTmpWnd "${RF_HEX_INK}" "${RF_HEX_BG}"
    GetDlgItem $RfTmpWnd $RfTmpHwnd 1020
    !insertmacro RF_STRIP_THEME $RfTmpWnd
    SetCtlColors $RfTmpWnd "${RF_HEX_MUTED}" "${RF_HEX_BG}"
    GetDlgItem $RfTmpWnd $RfTmpHwnd 1019
    SetCtlColors $RfTmpWnd "${RF_HEX_INK}" "${RF_HEX_SURFACE}"
    GetDlgItem $RfTmpWnd $RfTmpHwnd 1001
    !insertmacro RF_APPLY_DARK_BUTTON $RfTmpWnd
    GetDlgItem $RfTmpWnd $RfTmpHwnd 1023
    SetCtlColors $RfTmpWnd "${RF_HEX_MUTED}" "${RF_HEX_BG}"
    GetDlgItem $RfTmpWnd $RfTmpHwnd 1024
    SetCtlColors $RfTmpWnd "${RF_HEX_MUTED}" "${RF_HEX_BG}"
  ${EndIf}
  GetDlgItem $RfTmpWnd $HWNDPARENT 1
  SendMessage $RfTmpWnd ${WM_SETTEXT} 0 "STR:$(RF_INSTALL_BTN)"
FunctionEnd

Function RfStyleInstPage
  ${If} $RfHighContrast = 0
    !insertmacro RF_STYLE_CHROME $RfHighContrast $RfTmpWnd
    FindWindow $RfTmpHwnd "#32770" "" $HWNDPARENT
    SetCtlColors $RfTmpHwnd "${RF_HEX_INK}" "${RF_HEX_BG}"
    GetDlgItem $RfTmpWnd $RfTmpHwnd 1006
    SetCtlColors $RfTmpWnd "${RF_HEX_INK}" "${RF_HEX_BG}"
    ; Tangerine progress bar on dark track (strip uxtheme so colors apply)
    GetDlgItem $RfTmpWnd $RfTmpHwnd 1004
    !insertmacro RF_STRIP_THEME $RfTmpWnd
    SendMessage $RfTmpWnd ${PBM_SETBARCOLOR} 0 ${RF_ACCENT_BGR}
    SendMessage $RfTmpWnd ${PBM_SETBKCOLOR} 0 ${RF_PROG_BG_BGR}
    ; Dark-mode Show details button
    GetDlgItem $RfTmpWnd $RfTmpHwnd 1027
    !insertmacro RF_APPLY_DARK_BUTTON $RfTmpWnd
    ; Details list box
    GetDlgItem $RfTmpWnd $RfTmpHwnd 1016
    SetCtlColors $RfTmpWnd "${RF_HEX_INK}" "${RF_HEX_SURFACE}"
  ${EndIf}
FunctionEnd

Function RfStyleFinishPage
  ${If} $RfHighContrast = 0
    !insertmacro RF_STYLE_CHROME $RfHighContrast $RfTmpWnd
    SetCtlColors $mui.FinishPage "${RF_HEX_INK}" "${RF_HEX_BG}"
    SetCtlColors $mui.FinishPage.Title "${RF_HEX_INK}" "${RF_HEX_BG}"
    SetCtlColors $mui.FinishPage.Text "${RF_HEX_MUTED}" "${RF_HEX_BG}"
    !insertmacro RF_STRIP_THEME $mui.FinishPage.Run
    SetCtlColors $mui.FinishPage.Run "${RF_HEX_INK}" "${RF_HEX_BG}"
    !insertmacro RF_STRIP_THEME $mui.FinishPage.ShowReadme
    SetCtlColors $mui.FinishPage.ShowReadme "${RF_HEX_INK}" "${RF_HEX_BG}"
  ${EndIf}
FunctionEnd

Function un.RfConfirmAndStyle
  Call un.ConfirmShow
  ${If} $un.RfHighContrast = 0
    !insertmacro RF_STYLE_CHROME $un.RfHighContrast $un.RfTmpWnd
    FindWindow $un.RfTmpHwnd "#32770" "" $HWNDPARENT
    SetCtlColors $un.RfTmpHwnd "${RF_HEX_INK}" "${RF_HEX_BG}"
    GetDlgItem $un.RfTmpWnd $un.RfTmpHwnd 1006
    SetCtlColors $un.RfTmpWnd "${RF_HEX_INK}" "${RF_HEX_BG}"
    GetDlgItem $un.RfTmpWnd $un.RfTmpHwnd 1029
    SetCtlColors $un.RfTmpWnd "${RF_HEX_MUTED}" "${RF_HEX_BG}"
    GetDlgItem $un.RfTmpWnd $un.RfTmpHwnd 1000
    SetCtlColors $un.RfTmpWnd "${RF_HEX_INK}" "${RF_HEX_SURFACE}"
    !insertmacro RF_STRIP_THEME $DeleteAppDataCheckbox
    SetCtlColors $DeleteAppDataCheckbox "${RF_HEX_INK}" "${RF_HEX_BG}"
  ${EndIf}
FunctionEnd

Function un.RfStyleInstPage
  ${If} $un.RfHighContrast = 0
    !insertmacro RF_STYLE_CHROME $un.RfHighContrast $un.RfTmpWnd
    FindWindow $un.RfTmpHwnd "#32770" "" $HWNDPARENT
    SetCtlColors $un.RfTmpHwnd "${RF_HEX_INK}" "${RF_HEX_BG}"
    GetDlgItem $un.RfTmpWnd $un.RfTmpHwnd 1006
    SetCtlColors $un.RfTmpWnd "${RF_HEX_INK}" "${RF_HEX_BG}"
    GetDlgItem $un.RfTmpWnd $un.RfTmpHwnd 1004
    !insertmacro RF_STRIP_THEME $un.RfTmpWnd
    SendMessage $un.RfTmpWnd ${PBM_SETBARCOLOR} 0 ${RF_ACCENT_BGR}
    SendMessage $un.RfTmpWnd ${PBM_SETBKCOLOR} 0 ${RF_PROG_BG_BGR}
    GetDlgItem $un.RfTmpWnd $un.RfTmpHwnd 1027
    !insertmacro RF_APPLY_DARK_BUTTON $un.RfTmpWnd
    GetDlgItem $un.RfTmpWnd $un.RfTmpHwnd 1016
    SetCtlColors $un.RfTmpWnd "${RF_HEX_INK}" "${RF_HEX_SURFACE}"
  ${EndIf}
FunctionEnd

Function .onInit
  ${GetParameters} $InstallerArgs
  ${GetOptions} $InstallerArgs "/P" $PassiveMode
  ${IfNot} ${Errors}
    StrCpy $PassiveMode 1
  ${EndIf}

  ${GetOptions} $InstallerArgs "/NS" $NoShortcutMode
  ${IfNot} ${Errors}
    StrCpy $NoShortcutMode 1
  ${EndIf}

  ${GetOptions} $InstallerArgs "/UPDATE" $UpdateMode
  ${IfNot} ${Errors}
    StrCpy $UpdateMode 1
  ${EndIf}

  ; Match Windows UI language automatically (supports optional /RF_LANG=ar|en override).
  StrCpy $RfForcedLang ""
  ${GetOptions} $InstallerArgs "/RF_LANG=" $RfForcedLang
  ${If} $RfForcedLang == "ar"
    StrCpy $LANGUAGE ${LANG_ARABIC}
  ${ElseIf} $RfForcedLang == "en"
    StrCpy $LANGUAGE ${LANG_ENGLISH}
  ${Else}
    System::Call 'kernel32::GetUserDefaultUILanguage() i .r0'
    IntOp $RfTmpUILang $0 & 0x03FF
    ${If} $RfTmpUILang = 1
      StrCpy $LANGUAGE ${LANG_ARABIC}
    ${Else}
      StrCpy $LANGUAGE ${LANG_ENGLISH}
    ${EndIf}
  ${EndIf}

  !if "${DISPLAYLANGUAGESELECTOR}" == "true"
    !insertmacro MUI_LANGDLL_DISPLAY
  !endif

  !insertmacro SetContext

  ${If} $INSTDIR != "${PLACEHOLDER_INSTALL_DIR}"
    StrCpy $CmdLineInstallDir $INSTDIR
  ${Else}
    !if "${INSTALLMODE}" == "perMachine"
      ${If} ${RunningX64}
        !if "${ARCH}" == "x64"
          StrCpy $INSTDIR "$PROGRAMFILES64\${PRODUCTNAME}"
        !else if "${ARCH}" == "arm64"
          StrCpy $INSTDIR "$PROGRAMFILES64\${PRODUCTNAME}"
        !else
          StrCpy $INSTDIR "$PROGRAMFILES32\${PRODUCTNAME}"
        !endif
      ${Else}
        StrCpy $INSTDIR "$PROGRAMFILES\${PRODUCTNAME}"
      ${EndIf}
    !else if "${INSTALLMODE}" == "currentUser"
      StrCpy $INSTDIR "$LOCALAPPDATA\${PRODUCTNAME}"
    !endif
    Call RestorePreviousInstallLocation
  ${EndIf}

  !if "${INSTALLMODE}" == "both"
    !insertmacro MULTIUSER_INIT
  !endif

  !if "${ALLOWDOWNGRADES}" == "false"
  ${If} ${Silent}
  ${OrIf} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
    Call FindWixInstall
    ${If} $WixSearchResult != ""
      ReadRegStr $ExistingVersion HKLM "$WixSearchResult" "DisplayVersion"
    ${Else}
      ReadRegStr $ExistingVersion SHCTX "${UNINSTKEY}" "DisplayVersion"
    ${EndIf}
    nsis_tauri_utils::SemverCompare "${VERSION}" $ExistingVersion
    Pop $VersionCompareResult
    ${If} $VersionCompareResult = -1
      ${If} ${Silent}
        !insertmacro WriteErrorToConsole "$(silentDowngrades)"
      ${Else}
        MessageBox MB_ICONSTOP "$(silentDowngrades)"
      ${EndIf}
      Abort
    ${EndIf}
  ${EndIf}
  !endif
FunctionEnd

!include "webview2.nsh"

Var InstalledSize
Var InstalledFileCount
Var InstalledDirCount

Section Install
  SetOutPath $INSTDIR

  !ifmacrodef NSIS_HOOK_PREINSTALL
    !insertmacro NSIS_HOOK_PREINSTALL
  !endif

  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"

  File "${MAINBINARYSRCPATH}"

  {{#each resources_dirs}}
    CreateDirectory "$INSTDIR\\{{this}}"
  {{/each}}
  {{#each resources}}
    File /a "/oname={{this.[1]}}" "{{no-escape @key}}"
  {{/each}}

  {{#each binaries}}
    File /a "/oname={{this}}" "{{no-escape @key}}"
  {{/each}}

  {{#each file_associations as |association| ~}}
    {{#each association.ext as |ext| ~}}
      {{#with (association-description association.description ext) as |description| ~}}
         !insertmacro APP_ASSOCIATE "{{ext}}" "{{or association.name ext}}" "{{description}}" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\",0" "Open with ${PRODUCTNAME}" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""
      {{/with}}
    {{/each}}
  {{/each}}

  {{#each deep_link_protocols as |protocol| ~}}
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}" "URL Protocol" ""
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}" "" "URL:${BUNDLEID} protocol"
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}\DefaultIcon" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\",0"
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}\shell\open\command" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""
  {{/each}}

  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr SHCTX "${MANUPRODUCTKEY}" "" $INSTDIR

  !if "${INSTALLMODE}" == "both"
    WriteRegStr SHCTX "${UNINSTKEY}" $MultiUser.InstallMode 1
  !endif

  ReadRegStr $OldMainBinaryName SHCTX "${UNINSTKEY}" "MainBinaryName"
  ${If} $OldMainBinaryName != ""
  ${AndIf} $OldMainBinaryName != "${MAINBINARYNAME}.exe"
    Delete "$INSTDIR\$OldMainBinaryName"
  ${EndIf}

  WriteRegStr SHCTX "${UNINSTKEY}" "MainBinaryName" "${MAINBINARYNAME}.exe"
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayName" "${PRODUCTNAME}"
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayIcon" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\""
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr SHCTX "${UNINSTKEY}" "Publisher" "${MANUFACTURER}"
  WriteRegStr SHCTX "${UNINSTKEY}" "InstallLocation" "$\"$INSTDIR$\""
  WriteRegStr SHCTX "${UNINSTKEY}" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
  WriteRegDWORD SHCTX "${UNINSTKEY}" "NoModify" "1"
  WriteRegDWORD SHCTX "${UNINSTKEY}" "NoRepair" "1"

  ${GetSize} "$INSTDIR" "/M=uninstall.exe /S=0K /G=0" $InstalledSize $InstalledFileCount $InstalledDirCount
  IntOp $InstalledSize $InstalledSize + ${ESTIMATEDSIZE}
  IntFmt $InstalledSize "0x%08X" $InstalledSize
  WriteRegDWORD SHCTX "${UNINSTKEY}" "EstimatedSize" "$InstalledSize"

  !if "${HOMEPAGE}" != ""
    WriteRegStr SHCTX "${UNINSTKEY}" "URLInfoAbout" "${HOMEPAGE}"
    WriteRegStr SHCTX "${UNINSTKEY}" "URLUpdateInfo" "${HOMEPAGE}"
    WriteRegStr SHCTX "${UNINSTKEY}" "HelpLink" "${HOMEPAGE}"
  !endif

  !insertmacro MUI_STARTMENU_WRITE_BEGIN Application
    Call CreateOrUpdateStartMenuShortcut
  !insertmacro MUI_STARTMENU_WRITE_END

  ${If} $PassiveMode = 1
  ${OrIf} ${Silent}
    Call CreateOrUpdateDesktopShortcut
  ${EndIf}

  !ifmacrodef NSIS_HOOK_POSTINSTALL
    !insertmacro NSIS_HOOK_POSTINSTALL
  !endif

  ${If} $PassiveMode = 1
    SetAutoClose true
  ${EndIf}
SectionEnd

Var LaunchArgs

Function .onInstSuccess
  ${If} $PassiveMode = 1
  ${OrIf} ${Silent}
    ${GetParameters} $InstallerArgs
    ${GetOptions} $InstallerArgs "/R" $LaunchArgs
    ${IfNot} ${Errors}
      ${GetOptions} $InstallerArgs "/ARGS" $LaunchArgs
      nsis_tauri_utils::RunAsUser "$INSTDIR\${MAINBINARYNAME}.exe" "$LaunchArgs"
    ${EndIf}
  ${EndIf}
FunctionEnd

Function un.onInit
  !insertmacro SetContext

  !if "${INSTALLMODE}" == "both"
    !insertmacro MULTIUSER_UNINIT
  !endif

  ${un.GetParameters} $InstallerArgs
  ${GetOptions} $InstallerArgs "/P" $PassiveMode
  ${IfNot} ${Errors}
    StrCpy $PassiveMode 1
  ${EndIf}

  ${GetOptions} $InstallerArgs "/UPDATE" $UpdateMode
  ${IfNot} ${Errors}
    StrCpy $UpdateMode 1
  ${EndIf}

  ${GetOptions} $InstallerArgs "/DELETEAPPDATA" $DeleteAppDataCheckboxState
  ${IfNot} ${Errors}
    StrCpy $DeleteAppDataCheckboxState 1
  ${EndIf}

  StrCpy $un.RfForcedLang ""
  ${GetOptions} $InstallerArgs "/RF_LANG=" $un.RfForcedLang
  ${If} $un.RfForcedLang == "ar"
    StrCpy $LANGUAGE ${LANG_ARABIC}
  ${ElseIf} $un.RfForcedLang == "en"
    StrCpy $LANGUAGE ${LANG_ENGLISH}
  ${Else}
    System::Call 'kernel32::GetUserDefaultUILanguage() i .r0'
    IntOp $un.RfTmpUILang $0 & 0x03FF
    ${If} $un.RfTmpUILang = 1
      StrCpy $LANGUAGE ${LANG_ARABIC}
    ${Else}
      StrCpy $LANGUAGE ${LANG_ENGLISH}
    ${EndIf}
  ${EndIf}
FunctionEnd

{{#if deep_link_protocols}}
Var DeepLinkCommand
{{/if}}

Section Uninstall
  !ifmacrodef NSIS_HOOK_PREUNINSTALL
    !insertmacro NSIS_HOOK_PREUNINSTALL
  !endif

  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"

  Delete "$INSTDIR\${MAINBINARYNAME}.exe"

  {{#each resources}}
    Delete "$INSTDIR\\{{this.[1]}}"
  {{/each}}

  {{#each binaries}}
    Delete "$INSTDIR\\{{this}}"
  {{/each}}

  {{#each file_associations as |association| ~}}
    {{#each association.ext as |ext| ~}}
      !insertmacro APP_UNASSOCIATE "{{ext}}" "{{or association.name ext}}"
    {{/each}}
  {{/each}}

  {{#each deep_link_protocols as |protocol| ~}}
    ReadRegStr $DeepLinkCommand SHCTX "Software\Classes\\{{protocol}}\shell\open\command" ""
    ${If} $DeepLinkCommand == "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""
      DeleteRegKey SHCTX "Software\Classes\\{{protocol}}"
    ${EndIf}
  {{/each}}

  Delete "$INSTDIR\uninstall.exe"

  {{#each resources_ancestors}}
  RMDir /REBOOTOK "$INSTDIR\\{{this}}"
  {{/each}}
  RMDir "$INSTDIR"

  ${If} $UpdateMode <> 1
    !insertmacro DeleteAppUserModelId
    !insertmacro MUI_STARTMENU_GETFOLDER Application $AppStartMenuFolder
    !insertmacro IsShortcutTarget "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Pop $ShortcutTargetMatches
    ${If} $ShortcutTargetMatches = 1
      !insertmacro UnpinShortcut "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
      Delete "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
      RMDir "$SMPROGRAMS\$AppStartMenuFolder"
    ${EndIf}
    !insertmacro IsShortcutTarget "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Pop $ShortcutTargetMatches
    ${If} $ShortcutTargetMatches = 1
      !insertmacro UnpinShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk"
      Delete "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    ${EndIf}

    !insertmacro IsShortcutTarget "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Pop $ShortcutTargetMatches
    ${If} $ShortcutTargetMatches = 1
      !insertmacro UnpinShortcut "$DESKTOP\${PRODUCTNAME}.lnk"
      Delete "$DESKTOP\${PRODUCTNAME}.lnk"
    ${EndIf}
  ${EndIf}

  !if "${INSTALLMODE}" == "both"
    DeleteRegKey SHCTX "${UNINSTKEY}"
  !else if "${INSTALLMODE}" == "perMachine"
    DeleteRegKey HKLM "${UNINSTKEY}"
  !else
    DeleteRegKey HKCU "${UNINSTKEY}"
  !endif

  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}"
  ${EndIf}

  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    DeleteRegKey SHCTX "${MANUPRODUCTKEY}"
    DeleteRegKey /ifempty SHCTX "${MANUKEY}"
    DeleteRegValue HKCU "${MANUPRODUCTKEY}" "Installer Language"
    DeleteRegKey /ifempty HKCU "${MANUPRODUCTKEY}"
    DeleteRegKey /ifempty HKCU "${MANUKEY}"
    SetShellVarContext current
    RmDir /r "$APPDATA\${BUNDLEID}"
    RmDir /r "$LOCALAPPDATA\${BUNDLEID}"
  ${EndIf}

  !ifmacrodef NSIS_HOOK_POSTUNINSTALL
    !insertmacro NSIS_HOOK_POSTUNINSTALL
  !endif

  ${If} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
    SetAutoClose true
  ${EndIf}
SectionEnd

!if "${INSTALLMODE}" == "both"
Function SetMultiUserInstallLocation
  !if "${ARCH}" == "x86"
    ${If} $MultiUser.InstallMode == "AllUsers"
      StrCpy $INSTDIR "$PROGRAMFILES32\${PRODUCTNAME}"
    ${EndIf}
  !endif
  Call RestorePreviousInstallLocation
FunctionEnd
!endif

Function RestorePreviousInstallLocation
  ${If} $CmdLineInstallDir != ""
    StrCpy $INSTDIR $CmdLineInstallDir
    Return
  ${EndIf}
  Call GetPreviousInstallLocation
  StrCmp $PreviousInstallDir "" +2 0
    StrCpy $INSTDIR $PreviousInstallDir
FunctionEnd

Function GetPreviousInstallLocation
  ReadRegStr $PreviousInstallDir SHCTX "${UNINSTKEY}" "UninstallString"
  StrCpy $PreviousInstallDir $PreviousInstallDir -1 1
  ${GetParent} $PreviousInstallDir $PreviousInstallDir
FunctionEnd

Function Skip
  Abort
FunctionEnd

Function SkipIfPassive
  ${IfThen} $PassiveMode = 1 ${|} Abort ${|}
FunctionEnd

Function un.SkipIfPassive
  ${IfThen} $PassiveMode = 1 ${|} Abort ${|}
FunctionEnd
