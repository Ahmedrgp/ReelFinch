import type { Language, QueueSummary, TaskStatus } from "./types";

export interface LocaleStrings {
  appName: string;
  tagline: string;
  navLabel: string;
  navDownload: string;
  navSearch: string;
  navAutomation: string;
  navQueue: string;
  navLibrary: string;
  navSettings: string;
  themeLabel: string;
  themeSystem: string;
  themeDark: string;
  themeLight: string;
  langLabel: string;
  langArabic: string;
  langEnglish: string;
  downloadTitle: string;
  downloadLead: string;
  homeIdleTitle: string;
  homeIdleSub: string;
  urlLabel: string;
  urlPlaceholder: string;
  btnRefreshPreview: string;
  btnImportBatchTxt: string;
  settingsImportBatchTitle: string;
  settingsImportBatchHint: string;
  moreQualitiesLabel: string;
  fewerQualitiesLabel: string;
  fewerQualitiesShort: string;
  btnOpenPlaylistPicker: string;
  batchDetectedLabel: string;
  previewLoading: string;
  previewPlaceholderTitle: string;
  previewPlaylistChoice: string;
  previewSingleVideo: string;
  previewFullPlaylist: string;
  previewAudioFallbackPrefix: string;
  previewSubsMissingPrefix: string;
  previewLiveBadge: string;
  previewQualitiesLabel: string;
  previewUnknownDuration: string;
  previewItemsLabel: string;
  qualityBestLabel: string;
  smartPresetActiveLabel: string;
  duplicateWarningTitle: string;
  duplicateAddAnyway: string;
  duplicateCancel: string;
  toolTabNone: string;
  toolTabTrim: string;
  toolTabChapters: string;
  toolTabTracks: string;
  toolTabOptions: string;
  trimTitle: string;
  trimStartLabel: string;
  trimEndLabel: string;
  trimDurationLabel: string;
  trimLiveDisabled: string;
  trimInvalidRange: string;
  trimClear: string;
  chaptersTitle: string;
  chaptersSelectAll: string;
  chaptersClearAll: string;
  chaptersSelectedCount: string;
  chaptersNoneTitle: string;
  chaptersOpenTrimFallback: string;
  chaptersEnqueueBtn: string;
  tracksAudioLabel: string;
  tracksAudioDefault: string;
  tracksSubsModeLabel: string;
  tracksSubsOff: string;
  tracksSubsEmbed: string;
  tracksSubsSrt: string;
  tracksSubsLangsLabel: string;
  tracksSubsAutoLabel: string;
  sponsorBlockLabel: string;
  sponsorOff: string;
  sponsorMark: string;
  sponsorRemove: string;
  sponsorCategoriesLabel: string;
  embedMetadataLabel: string;
  embedChaptersLabel: string;
  embedThumbnailLabel: string;
  searchTitle: string;
  searchLead: string;
  searchPlaceholder: string;
  searchScopeVideos: string;
  searchScopeChannels: string;
  searchSubmitBtn: string;
  searchEmptyTitle: string;
  searchEmptyBody: string;
  searchErrorTitle: string;
  searchRateLimitedTitle: string;
  searchErrorBody: string;
  searchRateLimitedBody: string;
  searchRetryBtn: string;
  searchPreviewBtn: string;
  searchQuickAddBtn: string;
  searchVideosCount: string;
  playlistModalTitle: string;
  playlistSearchPlaceholder: string;
  playlistRangeLabel: string;
  playlistRangePlaceholder: string;
  playlistApplyRange: string;
  playlistLatestNLabel: string;
  playlistApplyLatest: string;
  playlistSubfolderLabel: string;
  playlistNumberFilesLabel: string;
  playlistEnqueueSelected: string;
  playlistLoading: string;
  smartDownloadLabel: string;
  prefAudioLangLabel: string;
  prefSubLangsLabel: string;
  batchImportedToast: string;
  sidecarsLabel: string;
  summaryBarTitle: string;
  summaryEffectiveFormat: string;
  summaryAudioSubs: string;
  summaryAudioSubsDefault: string;
  summaryAudioDefault: string;
  summarySubsOff: string;
  summarySubsEmbed: string;
  summarySubsSrt: string;
  summaryDestination: string;
  formatMp4: string;
  formatMp3: string;
  quickFoldersLabel: string;
  pinnedLabel: string;
  recentLabel: string;
  btnPinFolder: string;
  btnUnpinFolder: string;
  destLabel: string;
  destPlaceholder: string;
  btnBrowse: string;
  btnStartDownload: string;
  advancedOptions: string;
  conflictLabel: string;
  conflictRename: string;
  conflictSkip: string;
  conflictOverwrite: string;
  conflictAsk: string;
  useArchiveLabel: string;
  filenameTemplateLabel: string;
  postQueueActionLabel: string;
  powerNone: string;
  powerExit: string;
  powerSleep: string;
  powerShutdown: string;
  batchGroupLabel: string;
  queueTitle: string;
  overallProgress: string;
  queueEmptyTitle: string;
  queueEmptyBody: string;
  queueEmptyCta: string;
  summaryTotal: string;
  summaryActive: string;
  summaryQueued: string;
  summaryPaused: string;
  summarySucceeded: string;
  summarySkipped: string;
  summaryFailed: string;
  summaryCancelled: string;
  btnPause: string;
  btnResume: string;
  btnCancel: string;
  btnRetry: string;
  btnMoveUp: string;
  btnMoveDown: string;
  btnRemove: string;
  btnPauseAll: string;
  btnResumeAll: string;
  btnCancelAll: string;
  btnRetryFailedOnly: string;
  btnClearFinished: string;
  traySavedTitle: string;
  traySavedBatchTitle: string;
  traySavingTitle: string;
  speedLabel: string;
  etaLabel: string;
  sizeLabel: string;
  pagePrev: string;
  pageNext: string;
  pageLabel: string;
  conflictModalTitle: string;
  conflictExisting: string;
  conflictSuggested: string;
  conflictApplyAll: string;
  conflictBtnRename: string;
  conflictBtnOverwrite: string;
  conflictBtnSkip: string;
  deleteModalTitle: string;
  deleteModalBody: string;
  deleteModalConfirm: string;
  deleteModalCancel: string;
  libraryTitle: string;
  librarySearchPlaceholder: string;
  filterAll: string;
  filterVideo: string;
  filterAudio: string;
  filterMissing: string;
  libraryEmptyTitle: string;
  libraryEmptyBody: string;
  libraryNoMatchTitle: string;
  libraryNoMatchBody: string;
  badgePresent: string;
  badgeMissing: string;
  btnOpenFile: string;
  btnOpenFolder: string;
  btnRedownload: string;
  btnRemoveRecord: string;
  btnDeleteFile: string;
  settingsTitle: string;
  trueBlackLabel: string;
  pureWhiteLabel: string;
  reducedMotionLabel: string;
  defaultQualityLabel: string;
  concurrentLabel: string;
  rateLimitLabel: string;
  autoCleanLabel: string;
  allowPowerOnFailLabel: string;
  groupNetwork: string;
  proxyLabel: string;
  proxyConfigured: string;
  proxyPlaceholder: string;
  socketTimeoutLabel: string;
  retriesLabel: string;
  btnSaveSettings: string;
  btnClearProxy: string;
  settingsSaved: string;
  groupData: string;
  backupPathLabel: string;
  btnExportBackup: string;
  btnImportBackup: string;
  backupExported: string;
  backupImported: string;
  archiveTitle: string;
  archiveEmpty: string;
  btnClearArchive: string;
  btnDeleteShort: string;
  errorLogTitle: string;
  btnRefreshLog: string;
  logEmpty: string;
  engineTitle: string;
  dataDirLabel: string;
  webview2Label: string;
  toolAvailable: string;
  toolMissing: string;
  quickjsLabel: string;
  quickjsOk: string;
  quickjsFail: string;
  powerBlockedTitle: string;
  powerBlockedReason: string;
  powerExecutedTitle: string;
  notifFinished: string;
  notifError: string;
  notifCancelled: string;
  notifPaused: string;
  notifSkipped: string;
  notifSkippedArchive: string;
  notifOpened: string;
  notifFolderSelected: string;
  notifFolderOnly: string;
  notifQueueCompleted: string;
  notifQueuePartial: string;
  notifQueueFailed: string;
  notifQueueCancelled: string;
  notifConflictRequired: string;
  errorPrefix: string;
  statusQueued: string;
  statusExtracting: string;
  statusDownloading: string;
  statusProcessing: string;
  statusVerifying: string;
  statusFinished: string;
  statusPartialFailure: string;
  statusSkipped: string;
  statusSkippedArchive: string;
  statusPaused: string;
  statusCancelled: string;
  statusError: string;
  unitUnknown: string;
  bytesPerSec: string;
  closeLabel: string;
  // RF05 Automation, Channels, Scheduler, Missed Review, Tray, Windows, Bridge, Countdown & Engine Updater
  automationTitle: string;
  automationLead: string;
  tabChannels: string;
  tabSchedules: string;
  channelUrlLabel: string;
  channelUrlPlaceholder: string;
  channelTitleLabel: string;
  channelTitlePlaceholder: string;
  channelIntervalLabel: string;
  channelSubscribeBtn: string;
  channelCheckAllBtn: string;
  channelCheckNowBtn: string;
  channelUnsubscribeBtn: string;
  channelBaselineHint: string;
  channelBaselineBadge: string;
  channelNewCountBadge: string;
  channelLastChecked: string;
  channelNextCheck: string;
  channelNeverChecked: string;
  channelEmptyTitle: string;
  channelEmptyBody: string;
  channelSubscribedToast: string;
  channelCheckedToast: string;
  channelStatusEnabled: string;
  channelStatusPaused: string;
  scheduleUrlLabel: string;
  scheduleTitleLabel: string;
  scheduleTitlePlaceholder: string;
  scheduleRunAtLabel: string;
  scheduleRecurrenceLabel: string;
  recurrenceOnce: string;
  recurrenceDaily: string;
  recurrenceWeekly: string;
  scheduleAddBtn: string;
  scheduleSaveBtn: string;
  scheduleCancelEditBtn: string;
  scheduleEditBtn: string;
  scheduleDeleteBtn: string;
  scheduleNextRun: string;
  scheduleLastRun: string;
  scheduleEmptyTitle: string;
  scheduleEmptyBody: string;
  scheduleAddedToast: string;
  scheduleUpdatedToast: string;
  scheduleWaitingNetwork: string;
  scheduleEnqueuedWake: string;
  scheduleEnqueuedOk: string;
  scheduleEnqueuedReview: string;
  scheduleMissedPending: string;
  scheduleDismissed: string;
  missedBannerTitle: string;
  missedBannerBody: string;
  missedRunNowBtn: string;
  missedDismissBtn: string;
  missedRunAllBtn: string;
  missedDismissAllBtn: string;
  missedReviewJumpBtn: string;
  missedScheduledFor: string;
  groupWindowsTray: string;
  minimizeToTrayLabel: string;
  minimizeToTrayHint: string;
  startWithWindowsLabel: string;
  startWithWindowsHint: string;
  btnFullExit: string;
  fullExitHint: string;
  groupBridge: string;
  bridgeStoppedBadge: string;
  bridgeEndpointLabel: string;
  bridgeRequestsLabel: string;
  engineUpdaterTitle: string;
  engineCheckUpdateBtn: string;
  engineApplyUpdateBtn: string;
  countdownModalTitle: string;
  countdownModalBody: string;
  countdownSecondsLabel: string;
  countdownCancelBtn: string;
  countdownExecuteNowBtn: string;
  handoffReceivedToast: string;
  minutesUnit: string;
  portableModeBadge: string;
  installedModeBadge: string;
  portableModeNotice: string;
  portableDataPathLabel: string;
  portableWebview2PathLabel: string;
  appUpdaterTitle: string;
  appUpdaterPackageLabel: string;
  appUpdaterVersionLabel: string;
  appUpdaterCheckBtn: string;
  appUpdaterStatusIdle: string;
  appUpdaterStatusUnconfigured: string;
  appUpdaterStatusAvailable: string;
  appUpdaterStatusUpToDate: string;
  appUpdaterStatusStaged: string;
  appUpdaterStatusError: string;
  appUpdaterMinisignHint: string;
  appUpdaterAutoCheckLabel: string;
  appUpdaterSkipMeteredLabel: string;
  appUpdaterMeteredBadge: string;
  appUpdaterDownloadBtn: string;
  appUpdaterDeferBtn: string;
  appUpdaterCancelDownloadBtn: string;
  appUpdaterRetryBtn: string;
  appUpdaterApplyRestartBtn: string;
  appUpdaterActiveDeferral: string;
  appUpdaterNotesLabel: string;
  appUpdaterSizeLabel: string;
  appUpdaterNewVersionLabel: string;
  appUpdaterUpdatedBanner: string;
  appUpdaterStatusDownloading: string;
  appUpdaterStatusDeferred: string;
  appUpdaterStatusApplying: string;
  appUpdaterAuthenticodeNote: string;
  appUpdaterDialogTitle: string;
  appUpdaterDialogBody: string;
  appUpdaterDialogUpdateNow: string;
  appUpdaterDialogRemindLater: string;
  appUpdaterDialogBackgroundBtn: string;
  appUpdaterBgChipLabel: string;
  trayPopoverLabel: string;
  trayActiveTasksLabel: string;
  trayQuickActionsLabel: string;
  trayExtraTasksCount: string;
  trayPastePreview: string;
  trayCheckUpdates: string;
  trayPauseAll: string;
  trayResumeAll: string;
  trayOpenDownloads: string;
  trayCheckChannels: string;
  trayOpenApp: string;
  trayExitCompletely: string;
  appUpdaterDialogWaiting: string;
  appUpdaterDialogRestartNow: string;
  appUpdaterDialogRestartPauseNote: string;
  appUpdaterDialogWaitBtn: string;
  appUpdaterDialogFailedRestored: string;
  appUpdaterDialogOkBtn: string;
  appUpdaterStageCheckingSig: string;
  appUpdaterStagePreparing: string;
  appUpdaterStageRestarting: string;
  appUpdaterMeteredConfirmTitle: string;
  appUpdaterMeteredConfirmBody: string;
  appUpdaterMeteredContinueBtn: string;
  appUpdaterFallbackNotice: string;
  appUpdaterSnoozedLine: string;
  appUpdaterMeteredLine: string;
  appUpdaterSecuritySectionTitle: string;
  whatsNewTitle: string;
  whatsNewGotIt: string;
  whatsNewEmpty: string;
  rf09WinSectionTitle: string;
  rf09ClipboardToggle: string;
  rf09ClipboardHint: string;
  rf09ClipboardQuiet: string;
  rf09TaskbarOverlayToggle: string;
  rf09TaskbarOverlayHint: string;
  rf09NotifPrivacyToggle: string;
  rf09NotifPrivacyHint: string;
  rf09HotkeyToggle: string;
  rf09HotkeyChordLabel: string;
  rf09HotkeyApply: string;
  rf09HotkeyRegistered: string;
  rf09JumpListToggle: string;
  rf09JumpListHint: string;
  rf09PinTaskbar: string;
  rf09UnpinTaskbar: string;
  rf09DropOverlayTitle: string;
  rf09DropOverlayHint: string;
  rf09ClipPromptTitle: string;
  rf09ClipDownload: string;
  rf09ClipOptions: string;
  rf09ClipDismiss: string;
  rf10HotkeyConflict: string;
  rf10HotkeyChangeBtn: string;
  rf10OpenLibraryAction: string;
  rf10ShowFolderAction: string;
  rf10DismissBanner: string;
  previewCancelBtn: string;
  previewRetryBtn: string;
  previewErrorTitle: string;
  previewErrorHint: string;
  previewElapsedSuffix: string;
  previewMismatchBlocked: string;
  queueSaveErrorTitle: string;
  queueSaveRetryBtn: string;
  queueSaveRetriedOk: string;
  aboutTitle: string;
  aboutCopyrightText: string;
  aboutAttributionNote: string;
  aboutVerifiedCountLabel: string;
  aboutTelegramBtn: string;
  aboutGitHubBtn: string;
  supportPromptTitle: string;
  supportPromptBody: string;
  supportStarBtn: string;
  supportTelegramBtn: string;
  supportDismissBtn: string;
  settingsTabsLabel: string;
  settingsTabGeneral: string;
  settingsTabDownloads: string;
  settingsTabSystem: string;
  settingsTabNetwork: string;
  unsavedChanges: string;
  btnPasteUrl: string;
  pasteEmpty: string;
  pasteFailed: string;
  copyFailed: string;
  groupTheme: string;
  trueBlackHint: string;
  pureWhiteHint: string;
  reducedMotionHint: string;
  groupQuality: string;
  groupLanguages: string;
  prefAudioOriginal: string;
  smartDownloadHint: string;
  groupFiles: string;
  playlistSubfolderHint: string;
  playlistNumberFilesHint: string;
  autoCleanHint: string;
  allowPowerOnFailHint: string;
  groupUpdates: string;
  engineMsgUpToDate: string;
  engineMsgAvailable: string;
  engineMsgPending: string;
  engineMsgApplied: string;
  engineMsgRolledBack: string;
  engineMsgError: string;
  engineMsgIdle: string;
  appUpdaterMsgUpToDate: string;
  appUpdaterMsgAvailable: string;
  appUpdaterMsgStaged: string;
  appUpdaterMsgUnconfigured: string;
  appUpdaterMsgError: string;
  backupTitle: string;
  troubleshootingTitle: string;
  rf09HotkeyHint: string;
  btnOpenExtFolder: string;
  btnCopyExtUrl: string;
  extFolderFailed: string;
  tracksSubsOffHint: string;
  extAllowToggle: string;
  extAllowHint: string;
  extConnectedGeneric: string;
  extConnectedBrowser: string;
  extShowGuideAgain: string;
  extLegacyDetected: string;
  extPortableConnectTitle: string;
  extPortableConnectHint: string;
  extBtnConnectBrowsers: string;
  extBtnDisconnectBrowsers: string;
  extPortableConnectedNote: string;
  extPortableOtherInstalledNote: string;
  extGuideStep1Title: string;
  extGuideStep1Body: string;
  extGuideStep2Title: string;
  extGuideStep2Body: string;
  extGuideStep3Title: string;
  extGuideStep3Body: string;
  extPickBrowserLabel: string;
  extOpenExtensionsBtn: string;
  extOpenedBrowserHint: string;
  extOpenFallbackHint: string;
  extDevModeLabel: string;
  btnCopyExtFolder: string;
  extUrlCopied: string;
  extFolderCopied: string;
  extSetupAllReadyHint: string;
  extSetupCopiedPart: string;
  extSetupClipboardFailedPart: string;
  extSetupExplorerOkPart: string;
  extSetupExplorerFailedPart: string;
  extSetupBrowserOkPart: string;
  extSetupBrowserLaunchRequestedPart: string;
  extSetupBrowserFailedPart: string;
  trayActionFailed: string;
  trayLoadFailed: string;
  traySizeFailed: string;
  trayRetry: string;
}

const AR: LocaleStrings = {
  appName: "ReelFinch",
  tagline: "تنزيل الفيديوهات",
  navLabel: "التنقل الرئيسي",
  navDownload: "تنزيل",
  navSearch: "بحث",
  navAutomation: "الأتمتة",
  navQueue: "الطابور",
  navLibrary: "المكتبة",
  navSettings: "الإعدادات",
  themeLabel: "المظهر",
  themeSystem: "النظام",
  themeDark: "داكن",
  themeLight: "فاتح",
  langLabel: "اللغة",
  langArabic: "العربية",
  langEnglish: "English",
  downloadTitle: "تنزيل فيديو",
  downloadLead: "قم بلصق رابط فيديو أو قائمة تشغيل. للروابط المتعددة، أدخل كل رابط في سطر منفصل.",
  homeIdleTitle: "تنزيل أي فيديو",
  homeIdleSub: "قم بلصق رابط فيديو أو قائمة تشغيل",
  urlLabel: "رابط الفيديو أو القائمة",
  urlPlaceholder: "https://example.com/watch?v=...",
  btnRefreshPreview: "إعادة فحص الرابط",
  btnImportBatchTxt: "استيراد قائمة روابط (.txt)",
  settingsImportBatchTitle: "قائمة روابط (.txt)",
  settingsImportBatchHint: "افتح ملفا نصيا يحتوي على رابط واحد في كل سطر.",
  moreQualitiesLabel: "عرض باقي الجودات",
  fewerQualitiesLabel: "إخفاء باقي الجودات",
  fewerQualitiesShort: "أقل",
  btnOpenPlaylistPicker: "اختيار عناصر القائمة",
  batchDetectedLabel: "تم اكتشاف دفعة من الروابط",
  previewLoading: "جاري قراءة تفاصيل الرابط",
  previewPlaceholderTitle: "قم بلصق رابط الفيديو للبدء",
  previewPlaylistChoice: "هذا الفيديو ضمن قائمة تشغيل. ماذا تريد أن تنزل؟",
  previewSingleVideo: "هذا الفيديو فقط",
  previewFullPlaylist: "القائمة كاملة",
  previewAudioFallbackPrefix: "لغة الصوت المفضلة غير متاحة في هذا الفيديو، وسيُستخدم الصوت الافتراضي.",
  previewSubsMissingPrefix: "ترجمات غير متاحة في هذا الفيديو:",
  previewLiveBadge: "بث مباشر",
  previewQualitiesLabel: "الجودات المتاحة",
  previewUnknownDuration: "مدة غير محددة",
  previewItemsLabel: "عناصر",
  qualityBestLabel: "الأفضل",
  smartPresetActiveLabel: "التفضيلات المحفوظة مطبقة",
  duplicateWarningTitle: "توجد مهمة مطابقة بالفعل في الطابور",
  duplicateAddAnyway: "إضافة على أي حال",
  duplicateCancel: "إلغاء",
  toolTabNone: "مخفي",
  toolTabTrim: "قص مرئي",
  toolTabChapters: "الفصول",
  toolTabTracks: "الصوت والترجمة",
  toolTabOptions: "خيارات متقدمة",
  trimTitle: "قص زمني مرئي",
  trimStartLabel: "البداية",
  trimEndLabel: "النهاية",
  trimDurationLabel: "المدة المحددة",
  trimLiveDisabled: "القص الزمني غير متاح للبث المباشر.",
  trimInvalidRange: "تحقق من أن البداية أقل من النهاية وضمن مدة الفيديو.",
  trimClear: "مسح القص",
  chaptersTitle: "اختيار الفصول (ملفات مستقلة مرقمة)",
  chaptersSelectAll: "تحديد الكل",
  chaptersClearAll: "إلغاء الكل",
  chaptersSelectedCount: "الفصول المحددة",
  chaptersNoneTitle: "لا توجد فصول في هذا الفيديو.",
  chaptersOpenTrimFallback: "فتح القص اليدوي المرئي",
  chaptersEnqueueBtn: "تنزيل الفصول المحددة",
  tracksAudioLabel: "مسار الصوت",
  tracksAudioDefault: "الافتراضي",
  tracksSubsModeLabel: "الترجمة",
  tracksSubsOff: "بدون ترجمة",
  tracksSubsEmbed: "تضمين داخل الفيديو",
  tracksSubsSrt: "ملف SRT منفصل",
  tracksSubsLangsLabel: "لغات الترجمة",
  tracksSubsAutoLabel: "تضمين الترجمة التلقائية",
  sponsorBlockLabel: "SponsorBlock",
  sponsorOff: "إيقاف",
  sponsorMark: "تحديد كفصول",
  sponsorRemove: "إزالة المقاطع",
  sponsorCategoriesLabel: "فئات SponsorBlock",
  embedMetadataLabel: "تضمين البيانات الوصفية",
  embedChaptersLabel: "تضمين الفصول",
  embedThumbnailLabel: "تضمين الصورة المصغرة",
  searchTitle: "البحث في YouTube",
  searchLead: "ابحث عن الفيديوهات أو القنوات وأضفها مباشرة إلى التنزيل أو الطابور.",
  searchPlaceholder: "اكتب كلمة البحث بالعربية أو الإنجليزية",
  searchScopeVideos: "فيديوهات",
  searchScopeChannels: "قنوات",
  searchSubmitBtn: "بحث",
  searchEmptyTitle: "لا توجد نتائج مطابقة",
  searchEmptyBody: "جرب كلمات مفتاحية أخرى أو بدّل بين الفيديوهات والقنوات.",
  searchErrorTitle: "خدمة البحث غير متاحة حاليا",
  searchRateLimitedTitle: "طلبات البحث كثيرة حاليا",
  searchErrorBody: "تحقق من اتصالك بالإنترنت ثم أعد المحاولة.",
  searchRateLimitedBody: "انتظر بضع دقائق ثم أعد المحاولة.",
  searchRetryBtn: "إعادة المحاولة",
  searchPreviewBtn: "معاينة وتنزيل",
  searchQuickAddBtn: "إضافة سريعة",
  searchVideosCount: "فيديو",
  playlistModalTitle: "اختيار عناصر القائمة أو القناة",
  playlistSearchPlaceholder: "تصفية العناصر بالاسم",
  playlistRangeLabel: "نطاق الأرقام",
  playlistRangePlaceholder: "1-3, 5",
  playlistApplyRange: "تطبيق النطاق",
  playlistLatestNLabel: "أحدث",
  playlistApplyLatest: "تحديد الأحدث",
  playlistSubfolderLabel: "إنشاء مجلد مستقل لكل قائمة تشغيل",
  playlistNumberFilesLabel: "ترقيم فيديوهات القائمة بالترتيب (01، 02...)",
  playlistEnqueueSelected: "إضافة المحدد للطابور",
  playlistLoading: "جاري تحميل عناصر القائمة",
  smartDownloadLabel: "تطبيق التفضيلات المحفوظة تلقائيا",
  prefAudioLangLabel: "لغة الصوت المفضلة",
  prefSubLangsLabel: "لغات الترجمة المفضلة",
  batchImportedToast: "تم استيراد الروابط من الملف",
  sidecarsLabel: "ملفات ترجمة مرفقة",
  summaryBarTitle: "ملخص ما سيتم حفظه",
  summaryEffectiveFormat: "الصيغة والجودة",
  summaryAudioSubs: "الصوت والترجمة",
  summaryAudioSubsDefault: "افتراضي (بدون ترجمة إضافية)",
  summaryAudioDefault: "الصوت الافتراضي",
  summarySubsOff: "بدون ترجمة",
  summarySubsEmbed: "ترجمة مدمجة",
  summarySubsSrt: "ملف ترجمة SRT",
  summaryDestination: "مجلد الحفظ",
  formatMp4: "فيديو MP4",
  formatMp3: "صوت MP3",
  quickFoldersLabel: "مجلدات سريعة",
  pinnedLabel: "مثبت",
  recentLabel: "أخير",
  btnPinFolder: "تثبيت المجلد الحالي",
  btnUnpinFolder: "إلغاء تثبيت المجلد",
  destLabel: "مجلد الحفظ",
  destPlaceholder: "اختر مجلد الحفظ",
  btnBrowse: "استعراض",
  btnStartDownload: "ابدأ التنزيل",
  advancedOptions: "خيارات متقدمة",
  conflictLabel: "عند وجود الملف",
  conflictRename: "إعادة تسمية",
  conflictSkip: "تخطي",
  conflictOverwrite: "استبدال",
  conflictAsk: "اسألني",
  useArchiveLabel: "تفعيل أرشيف منع التكرار",
  filenameTemplateLabel: "قالب اسم الملف",
  postQueueActionLabel: "بعد انتهاء الطابور",
  powerNone: "لا شيء",
  powerExit: "إغلاق التطبيق",
  powerSleep: "وضع السكون",
  powerShutdown: "إيقاف التشغيل",
  batchGroupLabel: "دفعة",
  queueTitle: "الطابور",
  overallProgress: "التقدم الإجمالي",
  queueEmptyTitle: "الطابور فارغ",
  queueEmptyBody: "أضف رابطا من صفحة التنزيل لمتابعة التحميل هنا.",
  queueEmptyCta: "الانتقال إلى التنزيل",
  summaryTotal: "الإجمالي",
  summaryActive: "نشط",
  summaryQueued: "بالانتظار",
  summaryPaused: "متوقف",
  summarySucceeded: "ناجح",
  summarySkipped: "متخطى",
  summaryFailed: "فاشل",
  summaryCancelled: "ملغى",
  btnPause: "إيقاف مؤقت",
  btnResume: "استئناف",
  btnCancel: "إلغاء",
  btnRetry: "إعادة",
  btnMoveUp: "رفع للأعلى",
  btnMoveDown: "خفض للأسفل",
  btnRemove: "إزالة",
  btnPauseAll: "إيقاف الكل",
  btnResumeAll: "استئناف الكل",
  btnCancelAll: "إلغاء الكل",
  btnRetryFailedOnly: "إعادة الفاشل فقط",
  btnClearFinished: "مسح المكتمل",
  traySavedTitle: "تم الحفظ",
  traySavedBatchTitle: "اكتملت التنزيلات",
  traySavingTitle: "جاري فحص الملف وحفظه",
  speedLabel: "السرعة",
  etaLabel: "المتبقي",
  sizeLabel: "الحجم",
  pagePrev: "السابق",
  pageNext: "التالي",
  pageLabel: "صفحة",
  conflictModalTitle: "تعارض في اسم الملف",
  conflictExisting: "الملف الموجود",
  conflictSuggested: "الاسم البديل",
  conflictApplyAll: "تطبيق هذا الاختيار على باقي العناصر",
  conflictBtnRename: "حفظ بالاسم البديل",
  conflictBtnOverwrite: "استبدال الموجود",
  conflictBtnSkip: "تخطي",
  deleteModalTitle: "حذف الملف من القرص",
  deleteModalBody: "سيتم حذف الملف نهائيا من القرص مع إزالة سجله من المكتبة.",
  deleteModalConfirm: "حذف نهائيا",
  deleteModalCancel: "إلغاء",
  libraryTitle: "المكتبة",
  librarySearchPlaceholder: "ابحث بالعنوان أو الرابط أو المسار",
  filterAll: "الكل",
  filterVideo: "فيديو",
  filterAudio: "صوت",
  filterMissing: "مفقود",
  libraryEmptyTitle: "لا توجد ملفات بعد",
  libraryEmptyBody: "ستظهر هنا الملفات التي تم تنزيلها وحفظها.",
  libraryNoMatchTitle: "لا توجد ملفات مطابقة",
  libraryNoMatchBody: "جرب كلمة بحث أو تصفية أخرى.",
  badgePresent: "موجود",
  badgeMissing: "مفقود على القرص",
  btnOpenFile: "فتح الملف",
  btnOpenFolder: "فتح المجلد",
  btnRedownload: "إعادة التنزيل",
  btnRemoveRecord: "إزالة من المكتبة",
  btnDeleteFile: "حذف الملف",
  settingsTitle: "الإعدادات",
  trueBlackLabel: "أسود كامل لشاشات OLED",
  pureWhiteLabel: "أبيض ناصع",
  reducedMotionLabel: "تقليل الحركة",
  defaultQualityLabel: "الجودة الافتراضية",
  concurrentLabel: "تنزيلات متزامنة (1 إلى 4)",
  rateLimitLabel: "حد السرعة (KB/s، و0 بلا حد)",
  autoCleanLabel: "حذف الملفات المؤقتة بعد انتهاء التنزيل",
  allowPowerOnFailLabel: "تنفيذ إيقاف التشغيل حتى عند فشل بعض الملفات",
  groupNetwork: "الشبكة",
  proxyLabel: "رابط البروكسي",
  proxyConfigured: "محفوظ ومشفر",
  proxyPlaceholder: "http://127.0.0.1:8080",
  socketTimeoutLabel: "مهلة الاتصال (ثانية)",
  retriesLabel: "عدد المحاولات",
  btnSaveSettings: "حفظ الإعدادات",
  btnClearProxy: "مسح البروكسي",
  settingsSaved: "تم حفظ الإعدادات.",
  groupData: "البيانات والنسخ الاحتياطي",
  backupPathLabel: "مسار ملف النسخة (ZIP)",
  btnExportBackup: "تصدير نسخة",
  btnImportBackup: "استيراد نسخة",
  backupExported: "تم تصدير النسخة مع حذف بيانات البروكسي.",
  backupImported: "تم استيراد النسخة الاحتياطية.",
  archiveTitle: "أرشيف منع التكرار",
  archiveEmpty: "الأرشيف فارغ.",
  btnClearArchive: "تفريغ الأرشيف",
  btnDeleteShort: "حذف",
  errorLogTitle: "سجل الأخطاء",
  btnRefreshLog: "تحديث",
  logEmpty: "لا توجد أخطاء مسجلة.",
  engineTitle: "الأدوات",
  dataDirLabel: "مجلد البيانات",
  webview2Label: "WebView2",
  toolAvailable: "جاهز",
  toolMissing: "غير موجود",
  quickjsLabel: "QuickJS مع yt-dlp",
  quickjsOk: "متحقق",
  quickjsFail: "غير متحقق",
  powerBlockedTitle: "تم إلغاء إجراء الطاقة:",
  powerBlockedReason: "وجود عناصر فاشلة أو ملغاة",
  powerExecutedTitle: "حالة إجراء الطاقة:",
  notifFinished: "تم حفظ الملف.",
  notifError: "فشل التنزيل ولم يضف للمكتبة.",
  notifCancelled: "تم إلغاء المهمة وتنظيف ملفات التجهيز.",
  notifPaused: "تم إيقاف المهمة مؤقتا.",
  notifSkipped: "تم التخطي لوجود الملف مسبقا.",
  notifSkippedArchive: "تم التخطي لأنه مسجل في الأرشيف.",
  notifOpened: "تم فتح الملف من المكتبة.",
  notifFolderSelected: "تم فتح المجلد وتحديد الملف.",
  notifFolderOnly: "الملف مفقود: تم فتح المجلد الحاوي.",
  notifQueueCompleted: "اكتمل الطابور.",
  notifQueuePartial: "انتهى الطابور بفشل جزئي.",
  notifQueueFailed: "انتهى الطابور بأخطاء.",
  notifQueueCancelled: "تم إلغاء الطابور.",
  notifConflictRequired: "يلزم اختيار إجراء لتعارض اسم الملف.",
  errorPrefix: "خطأ",
  statusQueued: "بالانتظار",
  statusExtracting: "جاري الاستخراج",
  statusDownloading: "جاري التنزيل",
  statusProcessing: "جاري المعالجة",
  statusVerifying: "جاري الفحص",
  statusFinished: "تم الحفظ",
  statusPartialFailure: "فشل جزئي",
  statusSkipped: "متخطى",
  statusSkippedArchive: "متخطى (أرشيف)",
  statusPaused: "متوقف مؤقتا",
  statusCancelled: "ملغى",
  statusError: "فاشل",
  unitUnknown: "--",
  bytesPerSec: "/ث",
  closeLabel: "إغلاق",
  automationTitle: "الأتمتة والمراقبة",
  automationLead: "تابع القنوات لتنزيل الفيديوهات الجديدة، وجدول التنزيلات في الوقت المناسب.",
  tabChannels: "مراقبة القنوات",
  tabSchedules: "جدولة التنزيلات",
  channelUrlLabel: "رابط القناة",
  channelUrlPlaceholder: "https://www.youtube.com/@channel",
  channelTitleLabel: "اسم القناة (اختياري)",
  channelTitlePlaceholder: "يُجلب تلقائيا عند الاشتراك",
  channelIntervalLabel: "فترة الفحص",
  channelSubscribeBtn: "اشتراك في القناة",
  channelCheckAllBtn: "فحص كل القنوات الآن",
  channelCheckNowBtn: "فحص الآن",
  channelUnsubscribeBtn: "إلغاء الاشتراك",
  channelBaselineHint: "تُنزَّل الفيديوهات الجديدة فقط بعد الاشتراك؛ الفيديوهات القديمة لا تُنزَّل.",
  channelBaselineBadge: "خط الأساس",
  channelNewCountBadge: "جديد مضاف",
  channelLastChecked: "آخر فحص",
  channelNextCheck: "الفحص القادم",
  channelNeverChecked: "لم يُفحص بعد",
  channelEmptyTitle: "لا توجد قنوات مراقبة بعد",
  channelEmptyBody: "أضف رابط قناة أعلاه لمتابعة الفيديوهات الجديدة.",
  channelSubscribedToast: "تم الاشتراك. ستُنزل الفيديوهات الجديدة تلقائيا.",
  channelCheckedToast: "اكتمل فحص القناة.",
  channelStatusEnabled: "نشط",
  channelStatusPaused: "متوقف",
  scheduleUrlLabel: "رابط التنزيل المجدول",
  scheduleTitleLabel: "عنوان المهمة (اختياري)",
  scheduleTitlePlaceholder: "عنوان اختياري للمهمة المجدولة",
  scheduleRunAtLabel: "موعد التشغيل",
  scheduleRecurrenceLabel: "التكرار",
  recurrenceOnce: "مرة واحدة",
  recurrenceDaily: "يوميا",
  recurrenceWeekly: "أسبوعيا",
  scheduleAddBtn: "إضافة جدول",
  scheduleSaveBtn: "حفظ التعديلات",
  scheduleCancelEditBtn: "إلغاء التعديل",
  scheduleEditBtn: "تعديل",
  scheduleDeleteBtn: "حذف",
  scheduleNextRun: "التشغيل القادم",
  scheduleLastRun: "آخر نتيجة",
  scheduleEmptyTitle: "لا توجد جداول تنزيل",
  scheduleEmptyBody: "أنشئ مهمة مجدولة لمرة واحدة أو يوميا أو أسبوعيا مع استدراك آمن عند الاستيقاظ.",
  scheduleAddedToast: "تم حفظ الجدول بنجاح.",
  scheduleUpdatedToast: "تم تحديث الجدول.",
  scheduleWaitingNetwork: "بانتظار عودة الشبكة",
  scheduleEnqueuedWake: "نُفّذ تلقائيا بعد الاستيقاظ",
  scheduleEnqueuedOk: "أُضيف للطابور",
  scheduleEnqueuedReview: "نُفّذ من مراجعة الفائتة",
  scheduleMissedPending: "بانتظار المراجعة",
  scheduleDismissed: "تم تجاهله",
  missedBannerTitle: "مهام مجدولة فات موعدها أثناء الإغلاق الكامل",
  missedBannerBody: "لأنك أغلقت التطبيق بالكامل، لم ننفذ هذه المهام بصمت. اختر تشغيلها الآن أو تجاهلها.",
  missedRunNowBtn: "تشغيل الآن",
  missedDismissBtn: "تجاهل",
  missedRunAllBtn: "تشغيل الكل الآن",
  missedDismissAllBtn: "تجاهل الكل",
  missedReviewJumpBtn: "مراجعة",
  missedScheduledFor: "الموعد الأصلي",
  groupWindowsTray: "Windows",
  minimizeToTrayLabel: "إبقاء التطبيق في شريط النظام عند إغلاق النافذة",
  minimizeToTrayHint: "يبقى في الشريط دائما أثناء وجود تنزيلات أو قنوات مراقبة أو جداول.",
  startWithWindowsLabel: "تشغيل ReelFinch مع بدء Windows",
  startWithWindowsHint: "متوقف افتراضيا.",
  btnFullExit: "إغلاق ReelFinch بالكامل",
  fullExitHint: "يوقف التنزيلات ويزيل الأيقونة من شريط النظام.",
  groupBridge: "إضافة المتصفح",
  bridgeStoppedBadge: "الاتصال متوقف",
  bridgeEndpointLabel: "العنوان على هذا الجهاز",
  bridgeRequestsLabel: "الطلبات (مقبول / مرفوض)",
  engineUpdaterTitle: "محرك yt-dlp",
  engineCheckUpdateBtn: "فحص التحديثات",
  engineApplyUpdateBtn: "تنزيل وتطبيق التحديث",
  countdownModalTitle: "تنفيذ إجراء الطاقة بعد انتهاء الطابور",
  countdownModalBody: "اكتمل الطابور بنجاح. سيُنفذ الإجراء التالي تلقائيا ما لم تلغِ العد التنازلي.",
  countdownSecondsLabel: "ثانية متبقية",
  countdownCancelBtn: "إلغاء الإجراء",
  countdownExecuteNowBtn: "تنفيذ الآن",
  handoffReceivedToast: "تم استلام رابط من إضافة المتصفح أو البروتوكول.",
  minutesUnit: "دقيقة",
  portableModeBadge: "نسخة محمولة",
  installedModeBadge: "نسخة مثبتة",
  portableModeNotice: "تُحفظ كل البيانات داخل مجلد data بجانب البرنامج، ولا يُكتب شيء في AppData.",
  portableDataPathLabel: "مجلد البيانات",
  portableWebview2PathLabel: "ملفات WebView2",
  appUpdaterTitle: "تطبيق ReelFinch",
  appUpdaterPackageLabel: "نوع الحزمة",
  appUpdaterVersionLabel: "الإصدار الحالي",
  appUpdaterCheckBtn: "فحص تحديث التطبيق",
  appUpdaterStatusIdle: "لم يُفحص بعد",
  appUpdaterStatusUnconfigured: "لا يوجد رابط تحديث",
  appUpdaterStatusAvailable: "تحديث متاح",
  appUpdaterStatusUpToDate: "محدّث لأحدث إصدار",
  appUpdaterStatusStaged: "جاهز للتثبيت",
  appUpdaterStatusError: "فشل التحديث",
  appUpdaterMinisignHint: "يُفحص توقيع Minisign وبصمة SHA-256 لكل تحديث قبل تثبيته.",
  appUpdaterAutoCheckLabel: "فحص التحديثات تلقائيا",
  appUpdaterSkipMeteredLabel: "تخطي التنزيل التلقائي على الشبكات المحدودة",
  appUpdaterMeteredBadge: "اتصال محدود",
  appUpdaterDownloadBtn: "تنزيل التحديث",
  appUpdaterDeferBtn: "لاحقا",
  appUpdaterCancelDownloadBtn: "إلغاء التنزيل",
  appUpdaterRetryBtn: "إعادة المحاولة",
  appUpdaterApplyRestartBtn: "تطبيق وإعادة التشغيل",
  appUpdaterActiveDeferral: "التحديث جاهز. بانتظار اكتمال التنزيلات الجارية قبل إعادة التشغيل.",
  appUpdaterNotesLabel: "ملاحظات الإصدار",
  appUpdaterSizeLabel: "حجم الحزمة",
  appUpdaterNewVersionLabel: "الإصدار الجديد",
  appUpdaterUpdatedBanner: "تم التحديث بنجاح إلى الإصدار",
  appUpdaterStatusDownloading: "جارٍ التنزيل",
  appUpdaterStatusDeferred: "مؤجل",
  appUpdaterStatusApplying: "جارٍ التطبيق وإعادة التشغيل",
  appUpdaterAuthenticodeNote: "توقيع Windows Authenticode منفصل، وقد لا يكون موجودا في هذه النسخة.",
  appUpdaterDialogTitle: "يتوفر الإصدار {version} من ReelFinch",
  appUpdaterDialogBody: "حجم التنزيل: {size}. سيعاد تشغيل ReelFinch عند الانتهاء.",
  appUpdaterDialogUpdateNow: "تحديث الآن",
  appUpdaterDialogRemindLater: "ذكرني لاحقا",
  appUpdaterDialogBackgroundBtn: "إكمال في الخلفية",
  appUpdaterBgChipLabel: "جاري تنزيل التحديث",
  trayPopoverLabel: "قائمة ReelFinch السريعة",
  trayActiveTasksLabel: "التنزيلات الجارية",
  trayQuickActionsLabel: "الإجراءات السريعة",
  trayExtraTasksCount: "+{count} تنزيلات أخرى",
  trayPastePreview: "لصق الرابط ومعاينته",
  trayCheckUpdates: "التحقق من وجود تحديثات",
  trayPauseAll: "إيقاف الكل مؤقتًا",
  trayResumeAll: "استئناف الكل",
  trayOpenDownloads: "فتح مجلد التنزيلات",
  trayCheckChannels: "فحص القنوات الآن",
  trayOpenApp: "فتح ReelFinch",
  trayExitCompletely: "خروج كامل",
  appUpdaterDialogWaiting: "سيثبت التحديث بعد انتهاء التنزيلات الجارية.",
  appUpdaterDialogRestartNow: "إعادة التشغيل الآن",
  appUpdaterDialogRestartPauseNote: "سيتم إيقاف التنزيلات الجارية مؤقتا حتى يعاد التشغيل.",
  appUpdaterDialogWaitBtn: "انتظار",
  appUpdaterDialogFailedRestored: "لم ينجح التحديث. تمت استعادة الإصدار {version} ولم تتغير بياناتك.",
  appUpdaterDialogOkBtn: "حسنا",
  appUpdaterStageCheckingSig: "جاري التحقق من التوقيع",
  appUpdaterStagePreparing: "جاري تجهيز التحديث",
  appUpdaterStageRestarting: "جاري إعادة التشغيل",
  appUpdaterMeteredConfirmTitle: "الاتصال محدود",
  appUpdaterMeteredConfirmBody: "أنت على شبكة محدودة. هل تريد تنزيل هذا التحديث الآن ({size})؟",
  appUpdaterMeteredContinueBtn: "تنزيل الآن",
  appUpdaterFallbackNotice: "يحتاج هذا التحديث إلى الحزمة الكاملة لأن ملفات الأدوات المحلية مختلفة.",
  appUpdaterSnoozedLine: "تم تأجيل التنبيه لمدة 7 أيام.",
  appUpdaterMeteredLine: "الاتصال الحالي محدود؛ التنزيل التلقائي متوقف.",
  appUpdaterSecuritySectionTitle: "توقيع التحديثات",
  whatsNewTitle: "ما الجديد في هذا التحديث",
  whatsNewGotIt: "حسنا",
  whatsNewEmpty: "تم تحديث ReelFinch إلى الإصدار {version}.",
  rf09WinSectionTitle: "الحافظة والإشعارات والاختصارات",
  rf09ClipboardToggle: "مراقبة الحافظة لروابط YouTube",
  rf09ClipboardHint: "عند نسخ رابط YouTube يظهر سؤال لتنزيله. أي نص آخر يُتجاهل ولا يُحفظ.",
  rf09ClipboardQuiet: "إيقاف إشعارات الحافظة مؤقتا",
  rf09TaskbarOverlayToggle: "عرض نسبة التقدم على أيقونة شريط المهام",
  rf09TaskbarOverlayHint: "لا تظهر إذا كانت شارات شريط المهام متوقفة في Windows.",
  rf09NotifPrivacyToggle: "إخفاء أسماء الفيديوهات من الإشعارات",
  rf09NotifPrivacyHint: "يشمل إشعارات Windows وتلميحات شريط النظام.",
  rf09HotkeyToggle: "اختصار عام للصق الرابط",
  rf09HotkeyChordLabel: "الاختصار",
  rf09HotkeyApply: "تطبيق الاختصار",
  rf09HotkeyRegistered: "مفعل بنجاح",
  rf09JumpListToggle: "إضافة أوامر سريعة لقائمة شريط المهام",
  rf09JumpListHint: "تظهر عند الضغط بالزر الأيمن على أيقونة التطبيق.",
  rf09PinTaskbar: "تثبيت على شريط المهام",
  rf09UnpinTaskbar: "إلغاء التثبيت",
  rf09DropOverlayTitle: "أفلت الرابط أو ملف الروابط هنا",
  rf09DropOverlayHint: "روابط الفيديو أو ملف .txt يحتوي على رابط في كل سطر.",
  rf09ClipPromptTitle: "تم رصد رابط YouTube في الحافظة",
  rf09ClipDownload: "تنزيل",
  rf09ClipOptions: "خيارات",
  rf09ClipDismiss: "تجاهل",
  rf10HotkeyConflict: "الاختصار {chord} مستخدم بالفعل من تطبيق آخر. اختر اختصارا مختلفا.",
  rf10HotkeyChangeBtn: "تغيير الاختصار",
  rf10OpenLibraryAction: "فتح المكتبة",
  rf10ShowFolderAction: "فتح المجلد",
  rf10DismissBanner: "إخفاء",
  previewCancelBtn: "إلغاء المعاينة",
  previewRetryBtn: "إعادة المحاولة",
  previewErrorTitle: "بيانات المعاينة غير متاحة",
  previewErrorHint: "أعد المحاولة، أو ابدأ التنزيل بدون معاينة.",
  previewElapsedSuffix: "ث",
  previewMismatchBlocked: "تم تجاهل خيارات الفيديو السابق بعد تغيير الرابط. أعد المعاينة للرابط الحالي.",
  queueSaveErrorTitle: "تعذّر حفظ الطابور على القرص",
  queueSaveRetryBtn: "إعادة محاولة الحفظ",
  queueSaveRetriedOk: "تم حفظ الطابور بنجاح.",
  aboutTitle: "عن ReelFinch",
  aboutCopyrightText: "حقوق النشر (c) 2026 مشروع ReelFinch",
  aboutAttributionNote: "برنامج حر ومفتوح المصدر مرخص تحت GNU GPL-3.0-only. يجب الاحتفاظ بإشعارات حقوق النشر وملفي LICENSE وNOTICE وتوفير الشيفرة المصدرية الكاملة عند إعادة التوزيع أو التعديل.",
  aboutVerifiedCountLabel: "التنزيلات المكتملة",
  aboutTelegramBtn: "تليجرام",
  aboutGitHubBtn: "مستودع GitHub",
  supportPromptTitle: "هل يفيدك ReelFinch؟",
  supportPromptBody: "إذا كان البرنامج مفيدا لك، فنجمة على GitHub تساعد الآخرين في الوصول إليه، ويمكنك متابعة التحديثات على تليجرام.",
  supportStarBtn: "نجمة على GitHub",
  supportTelegramBtn: "تليجرام",
  supportDismissBtn: "لا تظهر مجددا",
  settingsTabsLabel: "أقسام الإعدادات",
  settingsTabGeneral: "عام والمظهر",
  settingsTabDownloads: "التنزيل والجودة",
  settingsTabSystem: "النظام والمتصفح",
  settingsTabNetwork: "الشبكة والتحديثات والبيانات",
  unsavedChanges: "تغييرات غير محفوظة",
  btnPasteUrl: "لصق",
  pasteEmpty: "الحافظة لا تحتوي على نص.",
  pasteFailed: "تعذرت قراءة الحافظة. اضغط Ctrl+V داخل خانة الرابط.",
  copyFailed: "تعذر النسخ إلى الحافظة.",
  groupTheme: "المظهر",
  trueBlackHint: "خلفية سوداء تماما بدلا من الرمادي الداكن.",
  pureWhiteHint: "خلفية بيضاء تماما بدلا من العاجي.",
  reducedMotionHint: "يوقف الحركات المتكررة ويختصر الانتقالات.",
  groupQuality: "الجودة والسرعة",
  groupLanguages: "لغة الصوت والترجمة",
  prefAudioOriginal: "الأصلي / الافتراضي",
  smartDownloadHint: "يستخدم الجودة واللغات المحددة هنا مع كل رابط جديد.",
  groupFiles: "الملفات وبعد انتهاء الطابور",
  playlistSubfolderHint: "يحمل المجلد اسم قائمة التشغيل.",
  playlistNumberFilesHint: "يضاف الرقم في بداية اسم كل ملف.",
  autoCleanHint: "لا يحذف الفيديوهات المكتملة.",
  allowPowerOnFailHint: "بدون هذا الخيار يُلغى الإجراء إذا فشل أو أُلغي أي ملف.",
  groupUpdates: "التحديثات",
  engineMsgUpToDate: "الإصدار {current} هو أحدث إصدار من yt-dlp.",
  engineMsgAvailable: "يتوفر الإصدار {latest}. الإصدار الحالي {current}.",
  engineMsgPending: "الإصدار {pending} جاهز، وسيعمل بعد انتهاء التنزيلات الجارية.",
  engineMsgApplied: "تم تحديث yt-dlp إلى الإصدار {current}.",
  engineMsgRolledBack: "لم يعمل الإصدار {failed}، فتم الرجوع إلى {current}. التفاصيل في سجل الأخطاء.",
  engineMsgError: "ملف التحديث لم يجتز الفحص ولم يُثبت. افحص التحديثات مرة أخرى.",
  engineMsgIdle: "الإصدار الحالي {current}.",
  appUpdaterMsgUpToDate: "الإصدار {current} هو أحدث إصدار من ReelFinch.",
  appUpdaterMsgAvailable: "يتوفر الإصدار {latest} للتنزيل.",
  appUpdaterMsgStaged: "تم تنزيل الإصدار {latest} وفحص توقيعه.",
  appUpdaterMsgUnconfigured: "هذه النسخة لا تحتوي على رابط تحديث. نزّل الإصدارات الجديدة من GitHub.",
  appUpdaterMsgError: "تعذر فحص التحديث أو تثبيته. تأكد من الاتصال وحاول مرة أخرى.",
  backupTitle: "نسخة احتياطية",
  troubleshootingTitle: "سجل الأخطاء وحالة الأدوات",
  rf09HotkeyHint: "يعمل من أي برنامج مفتوح.",
  btnOpenExtFolder: "فتح مجلد الإضافة",
  btnCopyExtUrl: "نسخ رابط صفحة الإضافات",
  extFolderFailed: "تعذر فتح مجلد الإضافة. أعد تثبيت ReelFinch ثم حاول مرة أخرى.",
  tracksSubsOffHint: "الترجمة متوقفة. اختر التضمين أو ملف SRT لتنزيل هذه اللغات.",
  extAllowToggle: "السماح لإضافة المتصفح",
  extAllowHint: "السماح لإضافة Chrome و Edge و Brave بإرسال الروابط إلى ReelFinch.",
  extConnectedGeneric: "إضافة المتصفح متصلة",
  extConnectedBrowser: "تم توصيل إضافة {browser}",
  extShowGuideAgain: "عرض خطوات التثبيت مرة أخرى",
  extLegacyDetected: "اتصلت نسخة قديمة من الإضافة. أزلها ثم أعد تحميل المجلد الجديد بالخطوات بالأسفل.",
  extPortableConnectTitle: "ربط النسخة المحمولة بالمتصفحات",
  extPortableConnectHint: "يضيف 3 مفاتيح في حساب Windows هذا لتمكين الاتصال التلقائي (Chrome و Edge و Chromium). اضغط فصل المتصفحات لإزالتها.",
  extBtnConnectBrowsers: "ربط المتصفحات",
  extBtnDisconnectBrowsers: "فصل المتصفحات",
  extPortableConnectedNote: "تم ربط هذه النسخة المحمولة بمتصفحات حساب Windows الحالي.",
  extPortableOtherInstalledNote: "توجد نسخة مثبّتة مسجلة حاليا ولن يتم استبدالها.",
  extGuideStep1Title: "اختر المتصفح",
  extGuideStep1Body: "ينسخ ReelFinch عنوان صفحة الإضافات ويطلب فتح مستكشف الملفات لمجلد الإضافة.",
  extGuideStep2Title: "افتح صفحة الإضافات",
  extGuideStep2Body: "في المتصفح، اضغط على Ctrl+L ثم Ctrl+V ثم Enter. فعّل وضع المطوّر.",
  extGuideStep3Title: "اسحب المجلد إلى الصفحة",
  extGuideStep3Body: "اسحب مجلد browser_extension من مستكشف الملفات. إذا تعذّر السحب، اختر «تحميل إضافة غير مضغوطة» (Load unpacked) وحدّد المجلد.",
  extPickBrowserLabel: "اختيار المتصفح",
  extOpenExtensionsBtn: "فتح {browser}",
  extOpenedBrowserHint: "تم فتح {browser} ونسخ {url}. اضغط على Ctrl+L ثم Ctrl+V ثم Enter.",
  extOpenFallbackHint: "انسخ {url} وافتحه في شريط العنوان داخل متصفحك.",
  extDevModeLabel: "وضع المطوّر",
  btnCopyExtFolder: "نسخ مسار المجلد",
  extUrlCopied: "تم نسخ عنوان صفحة الإضافات",
  extFolderCopied: "تم نسخ مسار المجلد",
  extSetupAllReadyHint: "تم نسخ عنوان صفحة الإضافات. في {browser}، اضغط على Ctrl+L ثم Ctrl+V ثم Enter.",
  extSetupCopiedPart: "تم نسخ العنوان. في {browser}، اضغط على Ctrl+L ثم Ctrl+V ثم Enter.",
  extSetupClipboardFailedPart: "انسخ العنوان أدناه.",
  extSetupExplorerOkPart: "تم طلب فتح مستكشف الملفات لمجلد browser_extension.",
  extSetupExplorerFailedPart: "تعذّر فتح مستكشف الملفات؛ استخدم أزرار المجلد في الخطوة 3.",
  extSetupBrowserOkPart: "تم العثور على {browser} وتفعيله.",
  extSetupBrowserLaunchRequestedPart: "تم طلب فتح {browser}.",
  extSetupBrowserFailedPart: "تعذّر فتح {browser} تلقائيا؛ افتحه يدويا.",
  trayActionFailed: "تعذر تنفيذ الإجراء. أعد المحاولة أو افتح البرنامج.",
  trayLoadFailed: "تعذر تحميل القائمة.",
  traySizeFailed: "تعذر ضبط حجم القائمة. مرر لرؤية بقية الخيارات، أو أعد المحاولة.",
  trayRetry: "إعادة المحاولة",
};

const EN: LocaleStrings = {
  appName: "ReelFinch",
  tagline: "Video downloader",
  navLabel: "Main navigation",
  navDownload: "Download",
  navSearch: "Search",
  navAutomation: "Automation",
  navQueue: "Queue",
  navLibrary: "Library",
  navSettings: "Settings",
  themeLabel: "Theme",
  themeSystem: "System",
  themeDark: "Dark",
  themeLight: "Light",
  langLabel: "Language",
  langArabic: "العربية",
  langEnglish: "English",
  downloadTitle: "Download Video",
  downloadLead: "Paste a video or playlist link. For multiple links, enter one per line.",
  homeIdleTitle: "Download any video",
  homeIdleSub: "Paste a video or playlist link",
  urlLabel: "Video or playlist link",
  urlPlaceholder: "https://example.com/watch?v=...",
  btnRefreshPreview: "Re-check link",
  btnImportBatchTxt: "Import link list (.txt)",
  settingsImportBatchTitle: "Link list (.txt)",
  settingsImportBatchHint: "Load a text file with one link per line.",
  moreQualitiesLabel: "Show all qualities",
  fewerQualitiesLabel: "Show popular qualities",
  fewerQualitiesShort: "Less",
  btnOpenPlaylistPicker: "Select playlist items",
  batchDetectedLabel: "Batch URLs detected",
  previewLoading: "Inspecting link metadata",
  previewPlaceholderTitle: "Paste a video link to start",
  previewPlaylistChoice: "This video is part of a playlist. Choose scope:",
  previewSingleVideo: "This video only",
  previewFullPlaylist: "Full playlist",
  previewAudioFallbackPrefix: "Your preferred audio language is not in this video. The default audio will be used.",
  previewSubsMissingPrefix: "Subtitles not available for this video:",
  previewLiveBadge: "Live",
  previewQualitiesLabel: "Available qualities",
  previewUnknownDuration: "Unknown duration",
  previewItemsLabel: "items",
  qualityBestLabel: "Best",
  smartPresetActiveLabel: "Saved defaults applied",
  duplicateWarningTitle: "An identical task is already in the queue",
  duplicateAddAnyway: "Add anyway",
  duplicateCancel: "Cancel",
  toolTabNone: "Hidden",
  toolTabTrim: "Trim",
  toolTabChapters: "Chapters",
  toolTabTracks: "Tracks",
  toolTabOptions: "Advanced",
  trimTitle: "Visual timeline trim",
  trimStartLabel: "Start",
  trimEndLabel: "End",
  trimDurationLabel: "Selected length",
  trimLiveDisabled: "Timeline trim is unavailable for live streams.",
  trimInvalidRange: "Start must be earlier than end and within video duration.",
  trimClear: "Clear trim",
  chaptersTitle: "Select chapters (independent numbered files)",
  chaptersSelectAll: "Select all",
  chaptersClearAll: "Clear all",
  chaptersSelectedCount: "Selected chapters",
  chaptersNoneTitle: "No chapters found for this video.",
  chaptersOpenTrimFallback: "Open manual visual trim",
  chaptersEnqueueBtn: "Download selected chapters",
  tracksAudioLabel: "Audio track",
  tracksAudioDefault: "Default",
  tracksSubsModeLabel: "Subtitles",
  tracksSubsOff: "Off",
  tracksSubsEmbed: "Embed in video",
  tracksSubsSrt: "SRT sidecar file",
  tracksSubsLangsLabel: "Subtitle languages",
  tracksSubsAutoLabel: "Include auto-generated captions",
  sponsorBlockLabel: "SponsorBlock",
  sponsorOff: "Off",
  sponsorMark: "Mark as chapters",
  sponsorRemove: "Remove segments",
  sponsorCategoriesLabel: "SponsorBlock categories",
  embedMetadataLabel: "Embed metadata",
  embedChaptersLabel: "Embed chapters",
  embedThumbnailLabel: "Embed thumbnail",
  searchTitle: "YouTube Search",
  searchLead: "Find videos or channels and send them straight to Download or Queue.",
  searchPlaceholder: "Search in Arabic or English",
  searchScopeVideos: "Videos",
  searchScopeChannels: "Channels",
  searchSubmitBtn: "Search",
  searchEmptyTitle: "No matching results",
  searchEmptyBody: "Try another query or switch between Videos and Channels.",
  searchErrorTitle: "Search is temporarily unavailable",
  searchRateLimitedTitle: "Too many searches right now",
  searchErrorBody: "Check your internet connection, then try again.",
  searchRateLimitedBody: "Wait a few minutes, then try again.",
  searchRetryBtn: "Retry search",
  searchPreviewBtn: "Preview and download",
  searchQuickAddBtn: "Quick add",
  searchVideosCount: "videos",
  playlistModalTitle: "Select playlist or channel entries",
  playlistSearchPlaceholder: "Filter entries by title",
  playlistRangeLabel: "Range",
  playlistRangePlaceholder: "1-3, 5",
  playlistApplyRange: "Apply range",
  playlistLatestNLabel: "Latest",
  playlistApplyLatest: "Select latest",
  playlistSubfolderLabel: "Create a separate folder for each playlist",
  playlistNumberFilesLabel: "Number playlist files in order (01, 02...)",
  playlistEnqueueSelected: "Enqueue selected",
  playlistLoading: "Loading playlist entries",
  smartDownloadLabel: "Apply saved defaults automatically",
  prefAudioLangLabel: "Preferred audio language",
  prefSubLangsLabel: "Preferred subtitle languages",
  batchImportedToast: "Imported URLs from batch file",
  sidecarsLabel: "Subtitle sidecars",
  summaryBarTitle: "Ready to save",
  summaryEffectiveFormat: "Format and quality",
  summaryAudioSubs: "Audio and subtitles",
  summaryAudioSubsDefault: "Default (no extra subtitles)",
  summaryAudioDefault: "Default audio",
  summarySubsOff: "no subtitles",
  summarySubsEmbed: "Embedded subtitles",
  summarySubsSrt: "SRT subtitles",
  summaryDestination: "Destination",
  formatMp4: "Video MP4",
  formatMp3: "Audio MP3",
  quickFoldersLabel: "Quick folders",
  pinnedLabel: "Pinned",
  recentLabel: "Recent",
  btnPinFolder: "Pin current folder",
  btnUnpinFolder: "Unpin folder",
  destLabel: "Destination folder",
  destPlaceholder: "Choose destination folder",
  btnBrowse: "Browse",
  btnStartDownload: "Start Download",
  advancedOptions: "Advanced options",
  conflictLabel: "If file exists",
  conflictRename: "Rename",
  conflictSkip: "Skip",
  conflictOverwrite: "Overwrite",
  conflictAsk: "Ask",
  useArchiveLabel: "Use deduplication archive",
  filenameTemplateLabel: "Filename template",
  postQueueActionLabel: "After queue completes",
  powerNone: "None",
  powerExit: "Exit app",
  powerSleep: "Sleep",
  powerShutdown: "Shutdown",
  batchGroupLabel: "Batch",
  queueTitle: "Queue",
  overallProgress: "Overall progress",
  queueEmptyTitle: "Queue is empty",
  queueEmptyBody: "Add a link from Download to see progress here.",
  queueEmptyCta: "Go to Download",
  summaryTotal: "Total",
  summaryActive: "Active",
  summaryQueued: "Queued",
  summaryPaused: "Paused",
  summarySucceeded: "Succeeded",
  summarySkipped: "Skipped",
  summaryFailed: "Failed",
  summaryCancelled: "Cancelled",
  btnPause: "Pause",
  btnResume: "Resume",
  btnCancel: "Cancel",
  btnRetry: "Retry",
  btnMoveUp: "Move up",
  btnMoveDown: "Move down",
  btnRemove: "Remove",
  btnPauseAll: "Pause all",
  btnResumeAll: "Resume all",
  btnCancelAll: "Cancel all",
  btnRetryFailedOnly: "Retry failed only",
  btnClearFinished: "Clear finished",
  traySavedTitle: "Saved",
  traySavedBatchTitle: "Downloads finished",
  traySavingTitle: "Checking and saving file",
  speedLabel: "Speed",
  etaLabel: "ETA",
  sizeLabel: "Size",
  pagePrev: "Prev",
  pageNext: "Next",
  pageLabel: "Page",
  conflictModalTitle: "Filename conflict",
  conflictExisting: "Existing file",
  conflictSuggested: "Suggested rename",
  conflictApplyAll: "Apply this choice to remaining items",
  conflictBtnRename: "Save renamed",
  conflictBtnOverwrite: "Overwrite existing",
  conflictBtnSkip: "Skip",
  deleteModalTitle: "Delete file from disk",
  deleteModalBody: "This permanently removes the file from disk and clears its library record.",
  deleteModalConfirm: "Delete permanently",
  deleteModalCancel: "Cancel",
  libraryTitle: "Library",
  librarySearchPlaceholder: "Search title, URL, or path",
  filterAll: "All",
  filterVideo: "Video",
  filterAudio: "Audio",
  filterMissing: "Missing",
  libraryEmptyTitle: "No files yet",
  libraryEmptyBody: "Downloaded files saved to your folder appear here.",
  libraryNoMatchTitle: "No matching files",
  libraryNoMatchBody: "Try another search or filter.",
  badgePresent: "Present",
  badgeMissing: "Missing on disk",
  btnOpenFile: "Open file",
  btnOpenFolder: "Open folder",
  btnRedownload: "Re-download",
  btnRemoveRecord: "Remove from library",
  btnDeleteFile: "Delete file",
  settingsTitle: "Settings",
  trueBlackLabel: "OLED true black",
  pureWhiteLabel: "Crisp pure white",
  reducedMotionLabel: "Reduce motion",
  defaultQualityLabel: "Default quality",
  concurrentLabel: "Parallel downloads (1 to 4)",
  rateLimitLabel: "Speed limit (KB/s, 0 = no limit)",
  autoCleanLabel: "Delete temporary files after download",
  allowPowerOnFailLabel: "Run shutdown action even if some downloads fail",
  groupNetwork: "Network",
  proxyLabel: "Proxy URL",
  proxyConfigured: "Saved (encrypted)",
  proxyPlaceholder: "http://127.0.0.1:8080",
  socketTimeoutLabel: "Socket timeout (seconds)",
  retriesLabel: "Retry count",
  btnSaveSettings: "Save settings",
  btnClearProxy: "Clear proxy",
  settingsSaved: "Settings saved.",
  groupData: "Data and backup",
  backupPathLabel: "Backup file path (ZIP)",
  btnExportBackup: "Export backup",
  btnImportBackup: "Import backup",
  backupExported: "Backup exported with proxy credentials stripped.",
  backupImported: "Backup imported.",
  archiveTitle: "Download archive",
  archiveEmpty: "Archive is empty.",
  btnClearArchive: "Clear archive",
  btnDeleteShort: "Delete",
  errorLogTitle: "Error log",
  btnRefreshLog: "Refresh",
  logEmpty: "No errors logged.",
  engineTitle: "Tools",
  dataDirLabel: "Data directory",
  webview2Label: "WebView2",
  toolAvailable: "Ready",
  toolMissing: "Missing",
  quickjsLabel: "QuickJS with yt-dlp",
  quickjsOk: "Verified",
  quickjsFail: "Not verified",
  powerBlockedTitle: "Power action skipped:",
  powerBlockedReason: "incomplete items (failed or cancelled)",
  powerExecutedTitle: "Power action status:",
  notifFinished: "Saved to your folder.",
  notifError: "Download failed and was not added to library.",
  notifCancelled: "Task cancelled and staging files cleaned.",
  notifPaused: "Task paused.",
  notifSkipped: "Skipped because file already exists.",
  notifSkippedArchive: "Skipped because item is in archive.",
  notifOpened: "Opened file from library.",
  notifFolderSelected: "Opened folder and selected file.",
  notifFolderOnly: "File missing: opened containing folder.",
  notifQueueCompleted: "Queue completed.",
  notifQueuePartial: "Queue finished with partial failures.",
  notifQueueFailed: "Queue finished with errors.",
  notifQueueCancelled: "Queue cancelled.",
  notifConflictRequired: "Filename conflict needs your decision.",
  errorPrefix: "Error",
  statusQueued: "Queued",
  statusExtracting: "Extracting",
  statusDownloading: "Downloading",
  statusProcessing: "Processing",
  statusVerifying: "Checking",
  statusFinished: "Saved",
  statusPartialFailure: "Partial failure",
  statusSkipped: "Skipped",
  statusSkippedArchive: "Skipped (archive)",
  statusPaused: "Paused",
  statusCancelled: "Cancelled",
  statusError: "Failed",
  unitUnknown: "--",
  bytesPerSec: "/s",
  closeLabel: "Close",
  automationTitle: "Automation",
  automationLead: "Follow channels for new uploads and schedule downloads at set times.",
  tabChannels: "Channel Monitoring",
  tabSchedules: "Download Scheduler",
  channelUrlLabel: "Channel URL",
  channelUrlPlaceholder: "https://www.youtube.com/@channel",
  channelTitleLabel: "Channel label (optional)",
  channelTitlePlaceholder: "Fetched automatically on subscribe",
  channelIntervalLabel: "Check interval",
  channelSubscribeBtn: "Subscribe to channel",
  channelCheckAllBtn: "Check all channels",
  channelCheckNowBtn: "Check now",
  channelUnsubscribeBtn: "Unsubscribe",
  channelBaselineHint: "Only new uploads after subscribing are downloaded; older videos are skipped.",
  channelBaselineBadge: "Baseline",
  channelNewCountBadge: "New queued",
  channelLastChecked: "Last checked",
  channelNextCheck: "Next check",
  channelNeverChecked: "Not checked yet",
  channelEmptyTitle: "No channel subscriptions yet",
  channelEmptyBody: "Add a channel link above to download new uploads.",
  channelSubscribedToast: "Subscribed. New uploads will be downloaded automatically.",
  channelCheckedToast: "Channel check completed.",
  channelStatusEnabled: "Active",
  channelStatusPaused: "Paused",
  scheduleUrlLabel: "Scheduled media URL",
  scheduleTitleLabel: "Job title (optional)",
  scheduleTitlePlaceholder: "Optional label for this schedule",
  scheduleRunAtLabel: "Run at",
  scheduleRecurrenceLabel: "Recurrence",
  recurrenceOnce: "Once",
  recurrenceDaily: "Daily",
  recurrenceWeekly: "Weekly",
  scheduleAddBtn: "Add schedule",
  scheduleSaveBtn: "Save changes",
  scheduleCancelEditBtn: "Cancel edit",
  scheduleEditBtn: "Edit",
  scheduleDeleteBtn: "Delete",
  scheduleNextRun: "Next run",
  scheduleLastRun: "Last result",
  scheduleEmptyTitle: "No scheduled downloads",
  scheduleEmptyBody: "Create a one-time, daily, or weekly schedule with reliable wake catch-up.",
  scheduleAddedToast: "Schedule saved.",
  scheduleUpdatedToast: "Schedule updated.",
  scheduleWaitingNetwork: "Waiting for network",
  scheduleEnqueuedWake: "Enqueued on wake catch-up",
  scheduleEnqueuedOk: "Enqueued",
  scheduleEnqueuedReview: "Enqueued from missed review",
  scheduleMissedPending: "Awaiting missed review",
  scheduleDismissed: "Dismissed",
  missedBannerTitle: "Missed Schedules Review (after Full Exit)",
  missedBannerBody: "ReelFinch was explicitly exited before these scheduled times. Choose whether to run or dismiss them.",
  missedRunNowBtn: "Run Now",
  missedDismissBtn: "Dismiss",
  missedRunAllBtn: "Run all now",
  missedDismissAllBtn: "Dismiss all",
  missedReviewJumpBtn: "Review",
  missedScheduledFor: "Scheduled for",
  groupWindowsTray: "Windows",
  minimizeToTrayLabel: "Keep running in the system tray when the window is closed",
  minimizeToTrayHint: "It always stays in the tray while downloads, channels, or schedules are active.",
  startWithWindowsLabel: "Start ReelFinch with Windows",
  startWithWindowsHint: "Off by default.",
  btnFullExit: "Exit ReelFinch completely",
  fullExitHint: "Stops downloads and removes the tray icon.",
  groupBridge: "Browser extension",
  bridgeStoppedBadge: "Connection off",
  bridgeEndpointLabel: "Address on this PC",
  bridgeRequestsLabel: "Requests (accepted / rejected)",
  engineUpdaterTitle: "yt-dlp engine",
  engineCheckUpdateBtn: "Check for update",
  engineApplyUpdateBtn: "Download and update",
  countdownModalTitle: "Post-Queue Power Action Countdown",
  countdownModalBody: "Queue finished cleanly. The selected power action will run automatically unless cancelled.",
  countdownSecondsLabel: "seconds remaining",
  countdownCancelBtn: "Cancel action",
  countdownExecuteNowBtn: "Execute now",
  handoffReceivedToast: "Received link handoff from browser extension or protocol.",
  minutesUnit: "min",
  portableModeBadge: "Portable",
  installedModeBadge: "Installed",
  portableModeNotice: "All data is kept in the data folder next to the program. Nothing is written to AppData.",
  portableDataPathLabel: "Data folder",
  portableWebview2PathLabel: "WebView2 files",
  appUpdaterTitle: "ReelFinch app",
  appUpdaterPackageLabel: "Package type",
  appUpdaterVersionLabel: "Current version",
  appUpdaterCheckBtn: "Check for app update",
  appUpdaterStatusIdle: "Not checked yet",
  appUpdaterStatusUnconfigured: "No update address",
  appUpdaterStatusAvailable: "Update available",
  appUpdaterStatusUpToDate: "Up to date",
  appUpdaterStatusStaged: "Ready to install",
  appUpdaterStatusError: "Update failed",
  appUpdaterMinisignHint: "Each update is checked against its Minisign signature and SHA-256 hash before it is installed.",
  appUpdaterAutoCheckLabel: "Check for updates automatically",
  appUpdaterSkipMeteredLabel: "Skip automatic downloads on metered connections",
  appUpdaterMeteredBadge: "Metered",
  appUpdaterDownloadBtn: "Download update",
  appUpdaterDeferBtn: "Later",
  appUpdaterCancelDownloadBtn: "Cancel download",
  appUpdaterRetryBtn: "Retry",
  appUpdaterApplyRestartBtn: "Apply & Restart",
  appUpdaterActiveDeferral: "Update ready. Waiting for active downloads to finish before restarting.",
  appUpdaterNotesLabel: "Release notes",
  appUpdaterSizeLabel: "Package size",
  appUpdaterNewVersionLabel: "New version",
  appUpdaterUpdatedBanner: "Updated successfully to",
  appUpdaterStatusDownloading: "Downloading",
  appUpdaterStatusDeferred: "Deferred",
  appUpdaterStatusApplying: "Applying & restarting",
  appUpdaterAuthenticodeNote: "Windows Authenticode signing is separate and may be missing from this build.",
  appUpdaterDialogTitle: "ReelFinch {version} is available",
  appUpdaterDialogBody: "Download size: {size}. ReelFinch will restart when it is ready.",
  appUpdaterDialogUpdateNow: "Update now",
  appUpdaterDialogRemindLater: "Remind me later",
  appUpdaterDialogBackgroundBtn: "Continue in background",
  appUpdaterBgChipLabel: "Downloading update",
  trayPopoverLabel: "ReelFinch tray menu",
  trayActiveTasksLabel: "Active downloads",
  trayQuickActionsLabel: "Quick actions",
  trayExtraTasksCount: "+{count} more",
  trayPastePreview: "Paste and preview link",
  trayCheckUpdates: "Check for updates",
  trayPauseAll: "Pause all",
  trayResumeAll: "Resume all",
  trayOpenDownloads: "Open downloads folder",
  trayCheckChannels: "Check channels now",
  trayOpenApp: "Open ReelFinch",
  trayExitCompletely: "Exit completely",
  appUpdaterDialogWaiting: "The update will install when your downloads finish.",
  appUpdaterDialogRestartNow: "Restart now",
  appUpdaterDialogRestartPauseNote: "Active downloads will be paused until ReelFinch restarts.",
  appUpdaterDialogWaitBtn: "Wait",
  appUpdaterDialogFailedRestored: "The update did not work. ReelFinch {version} was restored and your data was not changed.",
  appUpdaterDialogOkBtn: "OK",
  appUpdaterStageCheckingSig: "Checking signature",
  appUpdaterStagePreparing: "Preparing update",
  appUpdaterStageRestarting: "Restarting",
  appUpdaterMeteredConfirmTitle: "Metered connection",
  appUpdaterMeteredConfirmBody: "You are on a metered connection. Download this update now ({size})?",
  appUpdaterMeteredContinueBtn: "Download now",
  appUpdaterFallbackNotice: "This update needs the full package because local media tools differ.",
  appUpdaterSnoozedLine: "Reminders are snoozed for 7 days.",
  appUpdaterMeteredLine: "Current connection is metered; automatic downloads are paused.",
  appUpdaterSecuritySectionTitle: "Update signing",
  whatsNewTitle: "What's New in v{version}",
  whatsNewGotIt: "Got it",
  whatsNewEmpty: "ReelFinch was updated to v{version}.",
  rf09WinSectionTitle: "Clipboard, notifications, and shortcuts",
  rf09ClipboardToggle: "Monitor clipboard for YouTube links",
  rf09ClipboardHint: "Copying a YouTube link shows a download prompt. Any other text is ignored and not saved.",
  rf09ClipboardQuiet: "Pause clipboard prompts temporarily",
  rf09TaskbarOverlayToggle: "Show progress percentage on the taskbar icon",
  rf09TaskbarOverlayHint: "Hidden if taskbar badges are turned off in Windows.",
  rf09NotifPrivacyToggle: "Hide video names in notifications",
  rf09NotifPrivacyHint: "Covers Windows notifications and tray tooltips.",
  rf09HotkeyToggle: "Global paste shortcut",
  rf09HotkeyChordLabel: "Shortcut",
  rf09HotkeyApply: "Apply shortcut",
  rf09HotkeyRegistered: "Active",
  rf09JumpListToggle: "Add quick commands to the taskbar menu",
  rf09JumpListHint: "They appear when you right-click the app icon.",
  rf09PinTaskbar: "Pin to Taskbar",
  rf09UnpinTaskbar: "Unpin Taskbar",
  rf09DropOverlayTitle: "Drop a link or a links file here",
  rf09DropOverlayHint: "Video links, or a .txt file with one link per line.",
  rf09ClipPromptTitle: "YouTube link detected in clipboard",
  rf09ClipDownload: "Download",
  rf09ClipOptions: "Options",
  rf09ClipDismiss: "Dismiss",
  rf10HotkeyConflict: "Shortcut {chord} is already in use by another app. Choose a different chord.",
  rf10HotkeyChangeBtn: "Change shortcut",
  rf10OpenLibraryAction: "Open Library",
  rf10ShowFolderAction: "Show folder",
  rf10DismissBanner: "Dismiss",
  previewCancelBtn: "Cancel preview",
  previewRetryBtn: "Retry preview",
  previewErrorTitle: "Preview metadata unavailable",
  previewErrorHint: "Try again, or start the download without a preview.",
  previewElapsedSuffix: "s",
  previewMismatchBlocked: "Previous video options were discarded because the URL changed. Re-preview the current link.",
  queueSaveErrorTitle: "Could not save queue to disk",
  queueSaveRetryBtn: "Retry save",
  queueSaveRetriedOk: "Queue saved successfully.",
  aboutTitle: "About ReelFinch",
  aboutCopyrightText: "Copyright (c) 2026 ReelFinch Project",
  aboutAttributionNote: "Free and open-source software licensed under GNU GPL-3.0-only. Keep copyright notices, LICENSE, and NOTICE intact and provide Corresponding Source when conveying modified copies.",
  aboutVerifiedCountLabel: "Completed downloads",
  aboutTelegramBtn: "Telegram",
  aboutGitHubBtn: "GitHub Repository",
  supportPromptTitle: "Finding ReelFinch useful?",
  supportPromptBody: "If ReelFinch helps you, a star on GitHub helps others find it, and updates are posted on Telegram.",
  supportStarBtn: "Star on GitHub",
  supportTelegramBtn: "Telegram",
  supportDismissBtn: "Don't show again",
  settingsTabsLabel: "Settings sections",
  settingsTabGeneral: "General & Appearance",
  settingsTabDownloads: "Downloads & Defaults",
  settingsTabSystem: "System & Browser",
  settingsTabNetwork: "Network, Updates & Data",
  unsavedChanges: "Unsaved changes",
  btnPasteUrl: "Paste",
  pasteEmpty: "The clipboard has no text.",
  pasteFailed: "Could not read the clipboard. Press Ctrl+V in the URL box instead.",
  copyFailed: "Could not copy to the clipboard.",
  groupTheme: "Appearance",
  trueBlackHint: "Pure black background instead of dark graphite.",
  pureWhiteHint: "Pure white background instead of ivory.",
  reducedMotionHint: "Stops looping animation and shortens transitions.",
  groupQuality: "Quality and speed",
  groupLanguages: "Audio and subtitle languages",
  prefAudioOriginal: "Original / Default",
  smartDownloadHint: "Uses the quality and languages set here for every new link.",
  groupFiles: "Files and after the queue",
  playlistSubfolderHint: "The folder is named after the playlist.",
  playlistNumberFilesHint: "The number is added at the start of each file name.",
  autoCleanHint: "Finished videos are never deleted.",
  allowPowerOnFailHint: "When off, the action is skipped if any download fails or is cancelled.",
  groupUpdates: "Updates",
  engineMsgUpToDate: "Version {current} is the latest yt-dlp.",
  engineMsgAvailable: "Version {latest} is available. You have {current}.",
  engineMsgPending: "Version {pending} is ready and will be used once active downloads finish.",
  engineMsgApplied: "yt-dlp was updated to {current}.",
  engineMsgRolledBack: "Version {failed} did not work, so {current} was restored. See the error log for details.",
  engineMsgError: "The update file failed its check and was not installed. Check for updates again.",
  engineMsgIdle: "Current version {current}.",
  appUpdaterMsgUpToDate: "Version {current} is the latest ReelFinch.",
  appUpdaterMsgAvailable: "Version {latest} is ready to download.",
  appUpdaterMsgStaged: "Version {latest} was downloaded and its signature checked.",
  appUpdaterMsgUnconfigured: "This build has no update address. Get new versions from GitHub.",
  appUpdaterMsgError: "The update could not be checked or installed. Check your connection and try again.",
  backupTitle: "Backup",
  troubleshootingTitle: "Error log and tool status",
  rf09HotkeyHint: "Works from any open program.",
  btnOpenExtFolder: "Open extension folder",
  btnCopyExtUrl: "Copy chrome://extensions",
  extFolderFailed: "Could not open the extension folder. Reinstall ReelFinch and try again.",
  tracksSubsOffHint: "Subtitles are off. Choose embed or SRT to download these languages.",
  extAllowToggle: "Allow the browser extension",
  extAllowHint: "Let the Chrome, Edge, or Brave extension send links to ReelFinch.",
  extConnectedGeneric: "Browser extension connected",
  extConnectedBrowser: "{browser} is connected",
  extShowGuideAgain: "Show setup steps again",
  extLegacyDetected: "An older copy of the extension tried to connect. Remove it and load the updated folder below.",
  extPortableConnectTitle: "Connect Portable browsers",
  extPortableConnectHint: "Adds 3 entries to this Windows account for Chrome, Edge, and Chromium. Click Disconnect to remove them.",
  extBtnConnectBrowsers: "Connect browsers",
  extBtnDisconnectBrowsers: "Disconnect",
  extPortableConnectedNote: "This portable copy is connected to browsers in this Windows account.",
  extPortableOtherInstalledNote: "A working installed copy is already registered and will not be overwritten.",
  extGuideStep1Title: "Choose your browser",
  extGuideStep1Body: "ReelFinch copies the extensions address and requests File Explorer for the extension folder.",
  extGuideStep2Title: "Open the extensions page",
  extGuideStep2Body: "In the browser, press Ctrl+L, Ctrl+V, then Enter. Turn on Developer mode.",
  extGuideStep3Title: "Drag the folder onto the page",
  extGuideStep3Body: "Drag browser_extension from File Explorer. If dragging is unavailable, choose Load unpacked and select the folder.",
  extPickBrowserLabel: "Choose browser",
  extOpenExtensionsBtn: "Open {browser}",
  extOpenedBrowserHint: "Opened {browser} and copied {url}. Press Ctrl+L, Ctrl+V, then Enter.",
  extOpenFallbackHint: "Copy {url} and open it in your browser address bar.",
  extDevModeLabel: "Developer mode",
  btnCopyExtFolder: "Copy folder path",
  extUrlCopied: "Extensions page address copied",
  extFolderCopied: "Folder path copied",
  extSetupAllReadyHint: "Address copied. In {browser}, press Ctrl+L, Ctrl+V, then Enter.",
  extSetupCopiedPart: "Address copied. In {browser}, press Ctrl+L, Ctrl+V, then Enter.",
  extSetupClipboardFailedPart: "Copy the address below.",
  extSetupExplorerOkPart: "Requested File Explorer for browser_extension.",
  extSetupExplorerFailedPart: "Could not open File Explorer; use the folder buttons in step 3.",
  extSetupBrowserOkPart: "Brought {browser} to front.",
  extSetupBrowserLaunchRequestedPart: "Requested launching {browser}.",
  extSetupBrowserFailedPart: "Could not open {browser} automatically; open it manually.",
  trayActionFailed: "Action failed. Retry or open the app.",
  trayLoadFailed: "Could not load menu.",
  traySizeFailed: "Could not resize the menu. Scroll to see the other options, or try again.",
  trayRetry: "Retry",
};

export const LOCALES: Record<Language, LocaleStrings> = { ar: AR, en: EN };

export function statusLabel(strings: LocaleStrings, status: TaskStatus): string {
  switch (status) {
    case "queued":
      return strings.statusQueued;
    case "extracting":
      return strings.statusExtracting;
    case "downloading":
      return strings.statusDownloading;
    case "processing":
      return strings.statusProcessing;
    case "verifying":
      return strings.statusVerifying;
    case "finished":
      return strings.statusFinished;
    case "partial_failure":
      return strings.statusPartialFailure;
    case "skipped":
      return strings.statusSkipped;
    case "skipped_archive":
      return strings.statusSkippedArchive;
    case "paused":
      return strings.statusPaused;
    case "cancelled":
      return strings.statusCancelled;
    case "error":
      return strings.statusError;
  }
}

export function formatSummaryInline(s: LocaleStrings, sum: QueueSummary): string {
  return `${s.summarySucceeded}: ${sum.succeeded} · ${s.summarySkipped}: ${sum.skipped} · ${s.summaryFailed}: ${sum.failed} · ${s.summaryCancelled}: ${sum.cancelled}`;
}

export function isRtl(lang: Language): boolean {
  return lang === "ar";
}
