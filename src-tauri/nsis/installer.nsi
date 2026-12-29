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
!define RF_HEX_BORDER "2B2B2B"
!define RF_HEX_DIVIDER "262626"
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
!ifndef GWL_STYLE
!define GWL_STYLE -16
!endif
!ifndef GWL_EXSTYLE
!define GWL_EXSTYLE -20
!endif
!ifndef WS_EX_CLIENTEDGE
!define WS_EX_CLIENTEDGE 0x00000200
!endif
!ifndef WS_BORDER
!define WS_BORDER 0x00800000
!endif
!ifndef WS_CHILD
!define WS_CHILD 0x40000000
!endif
!ifndef WS_VISIBLE
!define WS_VISIBLE 0x10000000
!endif
!ifndef SS_ETCHEDHORZ
!define SS_ETCHEDHORZ 0x00000010
!endif
!ifndef SS_LEFT
!define SS_LEFT 0x00000000
!endif
!ifndef SS_RIGHT
!define SS_RIGHT 0x00000002
!endif
!ifndef EM_SETSEL
!define EM_SETSEL 0x00B1
!endif
!ifndef EM_SETMARGINS
!define EM_SETMARGINS 0x00D3
!endif
!ifndef WM_NEXTDLGCTL
!define WM_NEXTDLGCTL 0x0028
!endif
!ifndef WM_GETTEXT
!define WM_GETTEXT 0x000D
!endif
!ifndef WM_GETFONT
!define WM_GETFONT 0x0031
!endif
!ifndef WM_SETFONT
!define WM_SETFONT 0x0030
!endif
!ifndef SWP_NOZORDER
!define SWP_NOZORDER 0x0004
!endif
!ifndef SWP_NOACTIVATE
!define SWP_NOACTIVATE 0x0010
!endif
!ifndef SWP_FRAMECHANGED
!define SWP_FRAMECHANGED 0x0020
!endif
!ifndef SWP_NOMOVE
!define SWP_NOMOVE 0x0002
!endif
!ifndef SWP_NOSIZE
!define SWP_NOSIZE 0x0001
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
Var RfDirLabel
Var RfDirBorderT
Var RfDirBorderB
Var RfDirBorderL
Var RfDirBorderR
Var RfDirText
Var RfDirFont
Var RfHeaderDivider
Var RfRectBuf
Var RfTmpLeft
Var RfTmpTop
Var RfTmpRight
Var RfTmpBottom
Var RfTmpW
Var RfTmpH
Var RfShiftY
Var RfParentW
Var un.RfHighContrast
Var un.RfTmpWnd
Var un.RfTmpHwnd
Var un.RfForcedLang
Var un.RfTmpUILang
Var un.RfHeaderDivider
Var un.RfRectBuf
Var un.RfParentW
Var un.RfEditBorderT
Var un.RfEditBorderB
Var un.RfEditBorderL
Var un.RfEditBorderR
Var un.RfTmpLeft
Var un.RfTmpTop
Var un.RfTmpRight
Var un.RfTmpBottom
Var un.RfTmpW
Var un.RfTmpH

; Inlined reinstall page state (replaces pages\reinstall.nsh to apply dark theme styling)
Var ReinstallPageCheck
Var ReinstallMessage
Var ReinstallFirstOptionText
Var ReinstallSecondOptionText
Var ChooseHowToInstallText
Var ReinstallDialog
Var ReinstallLabel
Var ReinstallFirstOption
Var ReinstallSecondOption
Var ReinstallSelection
Var WixSearchIndex
Var WixSearchKey
Var WixDisplayName
Var WixPublisher
Var WixUninstallString
Var WixMsiexecOffset
Var WixSearchResult
Var ExistingUninstallKeyValue
Var ExistingUninstallString
Var ExistingVersionKind
Var UninstallCommand
Var UninstallExitCode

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
; Inlined below (instead of !include "pages\reinstall.nsh") so dark styling covers every control.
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

!macro RF_ENABLE_DARK_APP
  ; Enable real Windows 10 1903+ / Windows 11 dark mode BEFORE applying DarkMode_Explorer to controls.
  System::Call 'uxtheme::#135(i 2)'
  System::Call 'uxtheme::#136()'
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
    SetCtlColors ${HWND_VAR} "${RF_HEX_INK}" "${RF_HEX_BG}"
    System::Call 'uxtheme::#133(p ${HWND_VAR}, i 1)'
    System::Call 'uxtheme::SetWindowTheme(p ${HWND_VAR}, w "DarkMode_Explorer", p 0)'
    ; Strip BS_DEFPUSHBUTTON thick white ring and clip outer light-theme frame via rounded region.
    System::Call 'user32::GetWindowLongW(p ${HWND_VAR}, i ${GWL_STYLE}) i .R0'
    IntOp $R0 $R0 & 0xFFFFFFFE
    System::Call 'user32::SetWindowLongW(p ${HWND_VAR}, i ${GWL_STYLE}, i R0)'
    System::Alloc 16
    Pop $R1
    ${If} $R1 <> 0
      System::Call 'user32::GetClientRect(p ${HWND_VAR}, p $R1)'
      System::Call '*$R1(i, i, i .R2, i .R3)'
      System::Free $R1
      System::Call 'user32::GetDpiForWindow(p ${HWND_VAR}) i .R4'
      IntOp $R4 $R4 + 36
      IntOp $R4 $R4 / 48
      ${If} $R4 < 2
        StrCpy $R4 2
      ${EndIf}
      IntOp $R2 $R2 - $R4
      IntOp $R3 $R3 - $R4
      System::Call 'gdi32::CreateRoundRectRgn(i $R4, i $R4, i $R2, i $R3, i 6, i 6) p .R5'
      ${If} $R5 <> 0
        System::Call 'user32::SetWindowRgn(p ${HWND_VAR}, p $R5, i 1)'
      ${EndIf}
    ${EndIf}
    System::Call 'user32::InvalidateRect(p ${HWND_VAR}, p 0, i 1)'
  ${EndIf}
!macroend

!macro RF_STRIP_THEME HWND_VAR
  ${If} ${HWND_VAR} <> 0
    System::Call 'uxtheme::SetWindowTheme(p ${HWND_VAR}, w "", w "")'
  ${EndIf}
!macroend

!macro RF_APPLY_DARK_CHECKBOX HWND_VAR
  ${If} ${HWND_VAR} <> 0
    SetCtlColors ${HWND_VAR} "${RF_HEX_INK}" "${RF_HEX_BG}"
    System::Call 'uxtheme::#133(p ${HWND_VAR}, i 1)'
    System::Call 'uxtheme::SetWindowTheme(p ${HWND_VAR}, w "DarkMode_Explorer", p 0)'
    System::Call 'user32::InvalidateRect(p ${HWND_VAR}, p 0, i 1)'
  ${EndIf}
!macroend

!macro RF_GET_CHILD_RECT PARENT_HWND CHILD_HWND OUT_L OUT_T OUT_R OUT_B BUF_VAR
  System::Alloc 16
  Pop ${BUF_VAR}
  ${If} ${BUF_VAR} <> 0
    System::Call 'user32::GetWindowRect(p ${CHILD_HWND}, p ${BUF_VAR})'
    System::Call 'user32::MapWindowPoints(p 0, p ${PARENT_HWND}, p ${BUF_VAR}, i 2)'
    System::Call '*${BUF_VAR}(i .r0, i .r1, i .r2, i .r3)'
    StrCpy ${OUT_L} $0
    StrCpy ${OUT_T} $1
    StrCpy ${OUT_R} $2
    StrCpy ${OUT_B} $3
    System::Free ${BUF_VAR}
  ${EndIf}
!macroend

!macro RF_STYLE_FLAT_EDIT EDIT_HWND
  ${If} ${EDIT_HWND} <> 0
    ; Strip WS_EX_CLIENTEDGE (3D white bevel) and WS_BORDER, apply dark surface + inner margin.
    System::Call 'user32::GetWindowLongW(p ${EDIT_HWND}, i ${GWL_EXSTYLE}) i .R0'
    IntOp $R0 $R0 & 0xFFFFFDFF
    System::Call 'user32::SetWindowLongW(p ${EDIT_HWND}, i ${GWL_EXSTYLE}, i R0)'
    System::Call 'user32::GetWindowLongW(p ${EDIT_HWND}, i ${GWL_STYLE}) i .R0'
    IntOp $R0 $R0 & 0xFF7FFFFF
    System::Call 'user32::SetWindowLongW(p ${EDIT_HWND}, i ${GWL_STYLE}, i R0)'
    System::Call 'user32::SetWindowPos(p ${EDIT_HWND}, p 0, i 0, i 0, i 0, i 0, i 0x0037)'
    System::Call 'uxtheme::#133(p ${EDIT_HWND}, i 1)'
    System::Call 'uxtheme::SetWindowTheme(p ${EDIT_HWND}, w "DarkMode_CFD", p 0)'
    SetCtlColors ${EDIT_HWND} "${RF_HEX_INK}" "${RF_HEX_SURFACE}"
    SendMessage ${EDIT_HWND} ${EM_SETMARGINS} 3 0x00080008
    SendMessage ${EDIT_HWND} ${EM_SETSEL} -1 0
  ${EndIf}
!macroend

!macro RF_DRAW_EDIT_BORDER PARENT_HWND L_VAR T_VAR W_VAR H_VAR HT HB HL HR
  ; Draw 4 thin 1px border strips around the Edit box (never behind/over the Edit area).
  IntOp $R8 ${L_VAR} - 1
  IntOp $R9 ${T_VAR} - 1
  IntOp $R0 ${W_VAR} + 2
  IntOp $R1 ${H_VAR} + 2
  IntOp $R2 ${T_VAR} + ${H_VAR}
  IntOp $R3 ${L_VAR} + ${W_VAR}
  ${If} ${HT} = 0
    System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "", i 0x50000000, i $R8, i $R9, i $R0, i 1, p ${PARENT_HWND}, p 0, p 0, p 0) p .r0'
    StrCpy ${HT} $0
  ${EndIf}
  ${If} ${HB} = 0
    System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "", i 0x50000000, i $R8, i $R2, i $R0, i 1, p ${PARENT_HWND}, p 0, p 0, p 0) p .r0'
    StrCpy ${HB} $0
  ${EndIf}
  ${If} ${HL} = 0
    System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "", i 0x50000000, i $R8, i $R9, i 1, i $R1, p ${PARENT_HWND}, p 0, p 0, p 0) p .r0'
    StrCpy ${HL} $0
  ${EndIf}
  ${If} ${HR} = 0
    System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "", i 0x50000000, i $R3, i $R9, i 1, i $R1, p ${PARENT_HWND}, p 0, p 0, p 0) p .r0'
    StrCpy ${HR} $0
  ${EndIf}
  ${If} ${HT} <> 0
    SetCtlColors ${HT} "${RF_HEX_BORDER}" "${RF_HEX_BORDER}"
    System::Call 'user32::SetWindowPos(p ${HT}, p 0, i $R8, i $R9, i $R0, i 1, i 0x0010)'
  ${EndIf}
  ${If} ${HB} <> 0
    SetCtlColors ${HB} "${RF_HEX_BORDER}" "${RF_HEX_BORDER}"
    System::Call 'user32::SetWindowPos(p ${HB}, p 0, i $R8, i $R2, i $R0, i 1, i 0x0010)'
  ${EndIf}
  ${If} ${HL} <> 0
    SetCtlColors ${HL} "${RF_HEX_BORDER}" "${RF_HEX_BORDER}"
    System::Call 'user32::SetWindowPos(p ${HL}, p 0, i $R8, i $R9, i 1, i $R1, i 0x0010)'
  ${EndIf}
  ${If} ${HR} <> 0
    SetCtlColors ${HR} "${RF_HEX_BORDER}" "${RF_HEX_BORDER}"
    System::Call 'user32::SetWindowPos(p ${HR}, p 0, i $R3, i $R9, i 1, i $R1, i 0x0010)'
  ${EndIf}
!macroend

!macro RF_STYLE_CHROME HC_VAR TMP_VAR DIV_VAR RECT_VAR PW_VAR L_VAR T_VAR R_VAR B_VAR
  ${If} ${HC_VAR} = 0
    !insertmacro RF_APPLY_DWM_DARK $HWNDPARENT
    System::Call 'uxtheme::#133(p $HWNDPARENT, i 1)'
    SetCtlColors $HWNDPARENT "${RF_HEX_INK}" "${RF_HEX_BG}"
    ; Header background, title, subtitle
    GetDlgItem ${TMP_VAR} $HWNDPARENT 1034
    SetCtlColors ${TMP_VAR} "${RF_HEX_INK}" "${RF_HEX_BG}"
    GetDlgItem ${TMP_VAR} $HWNDPARENT 1037
    SetCtlColors ${TMP_VAR} "${RF_HEX_INK}" "${RF_HEX_BG}"
    GetDlgItem ${TMP_VAR} $HWNDPARENT 1038
    SetCtlColors ${TMP_VAR} "${RF_HEX_MUTED}" "${RF_HEX_BG}"
    ; Align header title/subtitle neatly beside the finch mark (LTR left, RTL right).
    System::Alloc 16
    Pop ${RECT_VAR}
    ${If} ${RECT_VAR} <> 0
      System::Call 'user32::GetClientRect(p $HWNDPARENT, p ${RECT_VAR})'
      System::Call '*${RECT_VAR}(i, i, i .r0, i)'
      StrCpy ${PW_VAR} $0
      System::Free ${RECT_VAR}
    ${EndIf}
    GetDlgItem ${TMP_VAR} $HWNDPARENT 1046
    ${If} ${TMP_VAR} <> 0
      ; Header bitmap (64x57) sits cleanly on the start edge; keep 1037/1038 strictly beside it without overlap.
      !insertmacro RF_GET_CHILD_RECT $HWNDPARENT ${TMP_VAR} ${L_VAR} ${T_VAR} ${R_VAR} ${B_VAR} ${RECT_VAR}
      IntOp $R5 ${B_VAR} - ${T_VAR}
      IntOp $R6 $R5 * 64
      IntOp $R6 $R6 / 57
      ${If} $R6 < 60
        StrCpy $R6 64
      ${EndIf}
      ; Place 1046 flush at start edge (x=0 in LTR; x=PW-width in RTL) without changing Z-order over 1037/1038.
      ${If} $(^RTL) = 1
        IntOp $R4 ${PW_VAR} - $R6
        System::Call 'user32::SetWindowPos(p ${TMP_VAR}, p 0, i $R4, i ${T_VAR}, i $R6, i $R5, i 0x0014)'
      ${Else}
        System::Call 'user32::SetWindowPos(p ${TMP_VAR}, p 0, i 0, i ${T_VAR}, i $R6, i $R5, i 0x0014)'
      ${EndIf}
      IntOp $R6 $R6 + 6
      IntOp $R7 ${PW_VAR} - $R6
      IntOp $R7 $R7 - 16
      GetDlgItem $R8 $HWNDPARENT 1037
      ${If} $R8 <> 0
        !insertmacro RF_GET_CHILD_RECT $HWNDPARENT $R8 ${L_VAR} ${T_VAR} ${R_VAR} ${B_VAR} ${RECT_VAR}
        IntOp $R9 ${B_VAR} - ${T_VAR}
        ${If} $(^RTL) = 1
          System::Call 'user32::SetWindowPos(p $R8, p 0, i 16, i ${T_VAR}, i $R7, i $R9, i 0x0014)'
        ${Else}
          System::Call 'user32::SetWindowPos(p $R8, p 0, i $R6, i ${T_VAR}, i $R7, i $R9, i 0x0014)'
        ${EndIf}
        System::Call 'user32::InvalidateRect(p $R8, p 0, i 1)'
      ${EndIf}
      GetDlgItem $R8 $HWNDPARENT 1038
      ${If} $R8 <> 0
        !insertmacro RF_GET_CHILD_RECT $HWNDPARENT $R8 ${L_VAR} ${T_VAR} ${R_VAR} ${B_VAR} ${RECT_VAR}
        IntOp $R9 ${B_VAR} - ${T_VAR}
        ${If} $(^RTL) = 1
          System::Call 'user32::SetWindowPos(p $R8, p 0, i 16, i ${T_VAR}, i $R7, i $R9, i 0x0014)'
        ${Else}
          System::Call 'user32::SetWindowPos(p $R8, p 0, i $R6, i ${T_VAR}, i $R7, i $R9, i 0x0014)'
        ${EndIf}
        System::Call 'user32::InvalidateRect(p $R8, p 0, i 1)'
      ${EndIf}
    ${EndIf}
    ; Hide bright etched white horizontal dividers (header 1036, legacy 1035/1045)
    GetDlgItem ${TMP_VAR} $HWNDPARENT 1036
    ${If} ${TMP_VAR} <> 0
      !insertmacro RF_GET_CHILD_RECT $HWNDPARENT ${TMP_VAR} ${L_VAR} ${T_VAR} ${R_VAR} ${B_VAR} ${RECT_VAR}
      ShowWindow ${TMP_VAR} 0
      ${If} ${DIV_VAR} = 0
        System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "", i 0x50000000, i 0, i ${T_VAR}, i ${PW_VAR}, i 1, p $HWNDPARENT, p 0, p 0, p 0) p .r0'
        StrCpy ${DIV_VAR} $0
      ${EndIf}
      ${If} ${DIV_VAR} <> 0
        SetCtlColors ${DIV_VAR} "${RF_HEX_DIVIDER}" "${RF_HEX_DIVIDER}"
        System::Call 'user32::SetWindowPos(p ${DIV_VAR}, p 0, i 0, i ${T_VAR}, i ${PW_VAR}, i 1, i 0x0010)'
      ${EndIf}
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

Function FindWixInstall
  StrCpy $WixSearchResult ""
  StrCpy $WixSearchIndex 0
  wix_loop:
    EnumRegKey $WixSearchKey HKLM "${WINDOWSUNINSTKEY}" $WixSearchIndex
    StrCmp $WixSearchKey "" wix_loop_done
    IntOp $WixSearchIndex $WixSearchIndex + 1
    ReadRegStr $WixDisplayName HKLM "${WINDOWSUNINSTKEY}\$WixSearchKey" "DisplayName"
    ReadRegStr $WixPublisher HKLM "${WINDOWSUNINSTKEY}\$WixSearchKey" "Publisher"
    StrCmp "$WixDisplayName$WixPublisher" "${PRODUCTNAME}${MANUFACTURER}" 0 wix_loop
    ReadRegStr $WixUninstallString HKLM "${WINDOWSUNINSTKEY}\$WixSearchKey" "UninstallString"
    ${StrCase} $WixUninstallString $WixUninstallString "L"
    ${StrLoc} $WixMsiexecOffset $WixUninstallString "msiexec" ">"
    StrCmp $WixMsiexecOffset 0 0 wix_loop_done
    StrCpy $WixSearchResult "${WINDOWSUNINSTKEY}\$WixSearchKey"
  wix_loop_done:
FunctionEnd

Function PageReinstall
  Call FindWixInstall
  ${If} $WixSearchResult != ""
    StrCpy $WixUninstallKey "$WixSearchResult"
    Goto compare_version
  ${EndIf}

  ReadRegStr $ExistingUninstallKeyValue SHCTX "${UNINSTKEY}" ""
  ReadRegStr $ExistingUninstallString SHCTX "${UNINSTKEY}" "UninstallString"
  ${IfThen} "$ExistingUninstallKeyValue$ExistingUninstallString" == "" ${|} Abort ${|}

  compare_version:
  StrCpy $ExistingVersionKind "$(older)"
  ${If} $WixUninstallKey != ""
    ReadRegStr $ExistingVersion HKLM "$WixUninstallKey" "DisplayVersion"
  ${Else}
    ReadRegStr $ExistingVersion SHCTX "${UNINSTKEY}" "DisplayVersion"
  ${EndIf}
  ${IfThen} $ExistingVersion == "" ${|} StrCpy $ExistingVersionKind "$(unknown)" ${|}
  StrCpy $R4 "$ExistingVersionKind"

  nsis_tauri_utils::SemverCompare "${VERSION}" $ExistingVersion
  Pop $VersionCompareResult

  StrCpy $ChooseHowToInstallText "$(chooseHowToInstall)"
  ${IfThen} $ChooseHowToInstallText == "" ${|} StrCpy $ChooseHowToInstallText "$(choowHowToInstall)" ${|}

  ${If} $VersionCompareResult = 0
    StrCpy $ReinstallMessage "$(alreadyInstalledLong)"
    StrCpy $ReinstallFirstOptionText "$(addOrReinstall)"
    StrCpy $ReinstallSecondOptionText "$(uninstallApp)"
    !insertmacro MUI_HEADER_TEXT "$(alreadyInstalled)" "$(chooseMaintenanceOption)"
  ${ElseIf} $VersionCompareResult = 1
    StrCpy $ReinstallMessage "$(olderOrUnknownVersionInstalled)"
    StrCpy $ReinstallFirstOptionText "$(uninstallBeforeInstalling)"
    StrCpy $ReinstallSecondOptionText "$(dontUninstall)"
    !insertmacro MUI_HEADER_TEXT "$(alreadyInstalled)" "$ChooseHowToInstallText"
  ${ElseIf} $VersionCompareResult = -1
    StrCpy $ReinstallMessage "$(newerVersionInstalled)"
    StrCpy $ReinstallFirstOptionText "$(uninstallBeforeInstalling)"
    !if "${ALLOWDOWNGRADES}" == "true"
      StrCpy $ReinstallSecondOptionText "$(dontUninstall)"
    !else
      StrCpy $ReinstallSecondOptionText "$(dontUninstallDowngrade)"
    !endif
    !insertmacro MUI_HEADER_TEXT "$(alreadyInstalled)" "$ChooseHowToInstallText"
  ${Else}
    Abort
  ${EndIf}

  ${If} $PassiveMode = 1
    Call PageLeaveReinstall
  ${Else}
    nsDialogs::Create 1018
    Pop $ReinstallDialog
    ${IfThen} $(^RTL) = 1 ${|} nsDialogs::SetRTL $(^RTL) ${|}

    ${NSD_CreateLabel} 0 4u 100% 28u $ReinstallMessage
    Pop $ReinstallLabel

    ${NSD_CreateRadioButton} 18u 44u -18u 14u $ReinstallFirstOptionText
    Pop $ReinstallFirstOption
    ${NSD_OnClick} $ReinstallFirstOption PageReinstallUpdateSelection

    ${NSD_CreateRadioButton} 18u 64u -18u 14u $ReinstallSecondOptionText
    Pop $ReinstallSecondOption
    !if "${ALLOWDOWNGRADES}" == "false"
      ${IfThen} $VersionCompareResult = -1 ${|} EnableWindow $ReinstallSecondOption 0 ${|}
    !endif
    ${NSD_OnClick} $ReinstallSecondOption PageReinstallUpdateSelection

    ${If} $ReinstallPageCheck <> 2
      SendMessage $ReinstallFirstOption ${BM_SETCHECK} ${BST_CHECKED} 0
    ${Else}
      SendMessage $ReinstallSecondOption ${BM_SETCHECK} ${BST_CHECKED} 0
    ${EndIf}

    ${If} $RfHighContrast = 0
      !insertmacro RF_STYLE_CHROME $RfHighContrast $RfTmpWnd $RfHeaderDivider $RfRectBuf $RfParentW $RfTmpLeft $RfTmpTop $RfTmpRight $RfTmpBottom
      SetCtlColors $ReinstallDialog "${RF_HEX_INK}" "${RF_HEX_BG}"
      SetCtlColors $ReinstallLabel "${RF_HEX_INK}" "${RF_HEX_BG}"
      !insertmacro RF_STRIP_THEME $ReinstallFirstOption
      SetCtlColors $ReinstallFirstOption "${RF_HEX_INK}" "${RF_HEX_BG}"
      !insertmacro RF_STRIP_THEME $ReinstallSecondOption
      SetCtlColors $ReinstallSecondOption "${RF_HEX_INK}" "${RF_HEX_BG}"
    ${EndIf}

    ${NSD_SetFocus} $ReinstallFirstOption
    nsDialogs::Show
  ${EndIf}
FunctionEnd

Function PageReinstallUpdateSelection
  ${NSD_GetState} $ReinstallFirstOption $ReinstallSelection
  ${If} $ReinstallSelection == ${BST_CHECKED}
    StrCpy $ReinstallPageCheck 1
  ${Else}
    StrCpy $ReinstallPageCheck 2
  ${EndIf}
FunctionEnd

Function PageLeaveReinstall
  ${NSD_GetState} $ReinstallFirstOption $ReinstallSelection

  ${If} $WixUninstallKey != ""
    Goto reinst_uninstall
  ${EndIf}

  ${If} $UpdateMode = 1
    Goto reinst_done
  ${EndIf}

  ${If} $VersionCompareResult = 0
    ${If} $ReinstallSelection = 1
      Goto reinst_done
    ${Else}
      Goto reinst_uninstall
    ${EndIf}
  ${ElseIf} $VersionCompareResult = 1
    ${If} $ReinstallSelection = 1
      Goto reinst_uninstall
    ${Else}
      Goto reinst_done
    ${EndIf}
  ${ElseIf} $VersionCompareResult = -1
    ${If} $ReinstallSelection = 1
      Goto reinst_uninstall
    ${Else}
      Goto reinst_done
    ${EndIf}
  ${EndIf}

  reinst_uninstall:
    HideWindow
    ClearErrors

    ${If} $WixUninstallKey != ""
      ReadRegStr $UninstallCommand HKLM "$WixUninstallKey" "UninstallString"
      ExecWait '$UninstallCommand' $UninstallExitCode
    ${Else}
      Call GetPreviousInstallLocation
      ReadRegStr $UninstallCommand SHCTX "${UNINSTKEY}" "UninstallString"
      ${IfThen} $UpdateMode = 1 ${|} StrCpy $UninstallCommand "$UninstallCommand /UPDATE" ${|}
      ${IfThen} $PassiveMode = 1 ${|} StrCpy $UninstallCommand "$UninstallCommand /P" ${|}
      StrCpy $UninstallCommand "$UninstallCommand _?=$PreviousInstallDir"
      ExecWait '$UninstallCommand' $UninstallExitCode
    ${EndIf}

    BringToFront

    ${IfThen} ${Errors} ${|} StrCpy $UninstallExitCode 2 ${|}

    ${If} $UninstallExitCode <> 0
    ${OrIf} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
      ${If} $WixUninstallKey != ""
      ${AndIf} $UninstallExitCode = 1602
        Abort
      ${EndIf}
      ${If} $UninstallExitCode = 1
        Abort
      ${EndIf}
      MessageBox MB_ICONEXCLAMATION "$(unableToUninstall)"
      Abort
    ${EndIf}

    ${If} $WixUninstallKey == ""
    ${AndIf} $PreviousInstallDir != ""
      Delete "$PreviousInstallDir\uninstall.exe"
      RMDir "$PreviousInstallDir"
    ${EndIf}
  reinst_done:
FunctionEnd

Function RfGuiInit
  !insertmacro RF_DETECT_HIGH_CONTRAST $RfHighContrast
  ${If} $RfHighContrast = 0
    !insertmacro RF_ENABLE_DARK_APP
  ${EndIf}
  !insertmacro RF_STYLE_CHROME $RfHighContrast $RfTmpWnd $RfHeaderDivider $RfRectBuf $RfParentW $RfTmpLeft $RfTmpTop $RfTmpRight $RfTmpBottom
FunctionEnd

Function un.RfGuiInit
  !insertmacro RF_DETECT_HIGH_CONTRAST $un.RfHighContrast
  ${If} $un.RfHighContrast = 0
    !insertmacro RF_ENABLE_DARK_APP
  ${EndIf}
  !insertmacro RF_STYLE_CHROME $un.RfHighContrast $un.RfTmpWnd $un.RfHeaderDivider $un.RfRectBuf $un.RfParentW $un.RfTmpLeft $un.RfTmpTop $un.RfTmpRight $un.RfTmpBottom
FunctionEnd

Function RfStyleDirPage
  ${If} $RfHighContrast = 0
    !insertmacro RF_STYLE_CHROME $RfHighContrast $RfTmpWnd $RfHeaderDivider $RfRectBuf $RfParentW $RfTmpLeft $RfTmpTop $RfTmpRight $RfTmpBottom
    FindWindow $RfTmpHwnd "#32770" "" $HWNDPARENT
    System::Call 'uxtheme::#133(p $RfTmpHwnd, i 1)'
    SetCtlColors $RfTmpHwnd "${RF_HEX_INK}" "${RF_HEX_BG}"

    ; Subtitle at top (1006)
    GetDlgItem $RfTmpWnd $RfTmpHwnd 1006
    SetCtlColors $RfTmpWnd "${RF_HEX_INK}" "${RF_HEX_BG}"
    !insertmacro RF_GET_CHILD_RECT $RfTmpHwnd $RfTmpWnd $RfTmpLeft $RfTmpTop $RfTmpRight $RfTmpBottom $RfRectBuf
    StrCpy $R5 $RfTmpBottom

    ; Hide the dated white wireframe GroupBox (1020) and capture its caption text
    GetDlgItem $RfTmpWnd $RfTmpHwnd 1020
    StrCpy $RfDirText ""
    ${If} $RfTmpWnd <> 0
      System::Call 'user32::GetWindowTextW(p $RfTmpWnd, w .r0, i 256)'
      StrCpy $RfDirText $0
      ShowWindow $RfTmpWnd 0
    ${EndIf}

    ; Measure edit box (1019) to compute balanced upward shift removing the dead middle void
    GetDlgItem $RfTmpWnd $RfTmpHwnd 1019
    !insertmacro RF_GET_CHILD_RECT $RfTmpHwnd $RfTmpWnd $RfTmpLeft $RfTmpTop $RfTmpRight $RfTmpBottom $RfRectBuf
    IntOp $RfTmpW $RfTmpRight - $RfTmpLeft
    IntOp $RfTmpH $RfTmpBottom - $RfTmpTop
    ; Target top for label: subtitle bottom + 14; edit sits cleanly 22px below label
    IntOp $R6 $R5 + 34
    IntOp $RfShiftY $RfTmpTop - $R6
    ${If} $RfShiftY < 0
      StrCpy $RfShiftY 0
    ${EndIf}
    IntOp $RfTmpTop $RfTmpTop - $RfShiftY

    ; Clean borderless muted caption label above path edit box
    ${If} $RfDirLabel = 0
      IntOp $R7 $RfTmpTop - 22
      System::Call 'user32::GetWindowLongW(p $RfTmpHwnd, i ${GWL_EXSTYLE}) i .R0'
      IntOp $R0 $R0 & 0x00400000
      ${If} $R0 <> 0
        System::Call 'user32::CreateWindowExW(i 0x00400000, w "STATIC", w "$RfDirText", i 0x50000002, i $RfTmpLeft, i $R7, i $RfTmpW, i 18, p $RfTmpHwnd, p 0, p 0, p 0) p .r0'
      ${Else}
        System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "$RfDirText", i 0x50000000, i $RfTmpLeft, i $R7, i $RfTmpW, i 18, p $RfTmpHwnd, p 0, p 0, p 0) p .r0'
      ${EndIf}
      StrCpy $RfDirLabel $0
    ${EndIf}
    ${If} $RfDirLabel <> 0
      SendMessage $RfTmpHwnd ${WM_GETFONT} 0 0 $RfDirFont
      SendMessage $RfDirLabel ${WM_SETFONT} $RfDirFont 1
      SetCtlColors $RfDirLabel "${RF_HEX_MUTED}" "${RF_HEX_BG}"
      IntOp $R7 $RfTmpTop - 22
      System::Call 'user32::SetWindowPos(p $RfDirLabel, p 0, i $RfTmpLeft, i $R7, i $RfTmpW, i 18, i 0x0014)'
    ${EndIf}

    ; Reposition and restyle flat dark path edit box (1019) with 4 thin 1px border strips
    System::Call 'user32::SetWindowPos(p $RfTmpWnd, p 0, i $RfTmpLeft, i $RfTmpTop, i $RfTmpW, i $RfTmpH, i 0x0010)'
    !insertmacro RF_STYLE_FLAT_EDIT $RfTmpWnd
    !insertmacro RF_DRAW_EDIT_BORDER $RfTmpHwnd $RfTmpLeft $RfTmpTop $RfTmpW $RfTmpH $RfDirBorderT $RfDirBorderB $RfDirBorderL $RfDirBorderR

    ; Shift Browse button (1001) to align vertically with the edit box
    GetDlgItem $RfTmpWnd $RfTmpHwnd 1001
    ${If} $RfTmpWnd <> 0
      !insertmacro RF_GET_CHILD_RECT $RfTmpHwnd $RfTmpWnd $RfTmpLeft $RfTmpTop $RfTmpRight $RfTmpBottom $RfRectBuf
      IntOp $RfTmpW $RfTmpRight - $RfTmpLeft
      IntOp $RfTmpH $RfTmpBottom - $RfTmpTop
      IntOp $RfTmpTop $RfTmpTop - $RfShiftY
      System::Call 'user32::SetWindowPos(p $RfTmpWnd, p 0, i $RfTmpLeft, i $RfTmpTop, i $RfTmpW, i $RfTmpH, i 0x0014)'
      !insertmacro RF_APPLY_DARK_BUTTON $RfTmpWnd
    ${EndIf}

    ; Shift space required / available labels (1023, 1024) right underneath input
    GetDlgItem $RfTmpWnd $RfTmpHwnd 1023
    ${If} $RfTmpWnd <> 0
      !insertmacro RF_GET_CHILD_RECT $RfTmpHwnd $RfTmpWnd $RfTmpLeft $RfTmpTop $RfTmpRight $RfTmpBottom $RfRectBuf
      IntOp $RfTmpW $RfTmpRight - $RfTmpLeft
      IntOp $RfTmpH $RfTmpBottom - $RfTmpTop
      IntOp $RfTmpTop $RfTmpTop - $RfShiftY
      System::Call 'user32::SetWindowPos(p $RfTmpWnd, p 0, i $RfTmpLeft, i $RfTmpTop, i $RfTmpW, i $RfTmpH, i 0x0014)'
      SetCtlColors $RfTmpWnd "${RF_HEX_MUTED}" "${RF_HEX_BG}"
    ${EndIf}
    GetDlgItem $RfTmpWnd $RfTmpHwnd 1024
    ${If} $RfTmpWnd <> 0
      !insertmacro RF_GET_CHILD_RECT $RfTmpHwnd $RfTmpWnd $RfTmpLeft $RfTmpTop $RfTmpRight $RfTmpBottom $RfRectBuf
      IntOp $RfTmpW $RfTmpRight - $RfTmpLeft
      IntOp $RfTmpH $RfTmpBottom - $RfTmpTop
      IntOp $RfTmpTop $RfTmpTop - $RfShiftY
      System::Call 'user32::SetWindowPos(p $RfTmpWnd, p 0, i $RfTmpLeft, i $RfTmpTop, i $RfTmpW, i $RfTmpH, i 0x0014)'
      SetCtlColors $RfTmpWnd "${RF_HEX_MUTED}" "${RF_HEX_BG}"
    ${EndIf}
  ${EndIf}
  GetDlgItem $RfTmpWnd $HWNDPARENT 1
  SendMessage $RfTmpWnd ${WM_SETTEXT} 0 "STR:$(RF_INSTALL_BTN)"
  ; Focus Install button and clear harsh blue text selection in path edit box.
  SendMessage $HWNDPARENT ${WM_NEXTDLGCTL} $RfTmpWnd 1
  FindWindow $RfTmpHwnd "#32770" "" $HWNDPARENT
  GetDlgItem $RfTmpWnd $RfTmpHwnd 1019
  SendMessage $RfTmpWnd ${EM_SETSEL} -1 0
FunctionEnd

Function RfStyleInstPage
  ${If} $RfHighContrast = 0
    !insertmacro RF_STYLE_CHROME $RfHighContrast $RfTmpWnd $RfHeaderDivider $RfRectBuf $RfParentW $RfTmpLeft $RfTmpTop $RfTmpRight $RfTmpBottom
    FindWindow $RfTmpHwnd "#32770" "" $HWNDPARENT
    System::Call 'uxtheme::#133(p $RfTmpHwnd, i 1)'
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
    System::Call 'uxtheme::#133(p $RfTmpWnd, i 1)'
    SetCtlColors $RfTmpWnd "${RF_HEX_INK}" "${RF_HEX_SURFACE}"
  ${EndIf}
FunctionEnd

Function RfStyleFinishPage
  ${If} $RfHighContrast = 0
    !insertmacro RF_STYLE_CHROME $RfHighContrast $RfTmpWnd $RfHeaderDivider $RfRectBuf $RfParentW $RfTmpLeft $RfTmpTop $RfTmpRight $RfTmpBottom
    SetCtlColors $mui.FinishPage "${RF_HEX_INK}" "${RF_HEX_BG}"
    SetCtlColors $mui.FinishPage.Title "${RF_HEX_INK}" "${RF_HEX_BG}"
    SetCtlColors $mui.FinishPage.Text "${RF_HEX_MUTED}" "${RF_HEX_BG}"
    !insertmacro RF_APPLY_DARK_CHECKBOX $mui.FinishPage.Run
    !insertmacro RF_APPLY_DARK_CHECKBOX $mui.FinishPage.ShowReadme
  ${EndIf}
FunctionEnd

Function un.RfConfirmAndStyle
  Call un.ConfirmShow
  ${If} $un.RfHighContrast = 0
    !insertmacro RF_STYLE_CHROME $un.RfHighContrast $un.RfTmpWnd $un.RfHeaderDivider $un.RfRectBuf $un.RfParentW $un.RfTmpLeft $un.RfTmpTop $un.RfTmpRight $un.RfTmpBottom
    FindWindow $un.RfTmpHwnd "#32770" "" $HWNDPARENT
    System::Call 'uxtheme::#133(p $un.RfTmpHwnd, i 1)'
    SetCtlColors $un.RfTmpHwnd "${RF_HEX_INK}" "${RF_HEX_BG}"
    GetDlgItem $un.RfTmpWnd $un.RfTmpHwnd 1006
    SetCtlColors $un.RfTmpWnd "${RF_HEX_INK}" "${RF_HEX_BG}"
    GetDlgItem $un.RfTmpWnd $un.RfTmpHwnd 1029
    SetCtlColors $un.RfTmpWnd "${RF_HEX_MUTED}" "${RF_HEX_BG}"
    GetDlgItem $un.RfTmpWnd $un.RfTmpHwnd 1000
    ${If} $un.RfTmpWnd <> 0
      !insertmacro RF_GET_CHILD_RECT $un.RfTmpHwnd $un.RfTmpWnd $un.RfTmpLeft $un.RfTmpTop $un.RfTmpRight $un.RfTmpBottom $un.RfRectBuf
      IntOp $un.RfTmpW $un.RfTmpRight - $un.RfTmpLeft
      IntOp $un.RfTmpH $un.RfTmpBottom - $un.RfTmpTop
      !insertmacro RF_STYLE_FLAT_EDIT $un.RfTmpWnd
      !insertmacro RF_DRAW_EDIT_BORDER $un.RfTmpHwnd $un.RfTmpLeft $un.RfTmpTop $un.RfTmpW $un.RfTmpH $un.RfEditBorderT $un.RfEditBorderB $un.RfEditBorderL $un.RfEditBorderR
    ${EndIf}
    !insertmacro RF_APPLY_DARK_CHECKBOX $DeleteAppDataCheckbox
  ${EndIf}
FunctionEnd

Function un.RfStyleInstPage
  ${If} $un.RfHighContrast = 0
    !insertmacro RF_STYLE_CHROME $un.RfHighContrast $un.RfTmpWnd $un.RfHeaderDivider $un.RfRectBuf $un.RfParentW $un.RfTmpLeft $un.RfTmpTop $un.RfTmpRight $un.RfTmpBottom
    FindWindow $un.RfTmpHwnd "#32770" "" $HWNDPARENT
    System::Call 'uxtheme::#133(p $un.RfTmpHwnd, i 1)'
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
    System::Call 'uxtheme::#133(p $un.RfTmpWnd, i 1)'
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
