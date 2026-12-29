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
  urlLabel: string;
  urlPlaceholder: string;
  btnInspect: string;
  btnImportBatch: string;
  btnOpenPlaylistPicker: string;
  batchDetectedLabel: string;
  previewLoading: string;
  previewPlaceholderTitle: string;
  previewPlaylistChoice: string;
  previewSingleVideo: string;
  previewFullPlaylist: string;
  previewFallbackPrefix: string;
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
  searchOutageNote: string;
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
  badgePresent: string;
  badgeMissing: string;
  btnOpenFile: string;
  btnOpenFolder: string;
  btnRedownload: string;
  btnRemoveRecord: string;
  btnDeleteFile: string;
  settingsTitle: string;
  groupAppearance: string;
  trueBlackLabel: string;
  pureWhiteLabel: string;
  reducedMotionLabel: string;
  groupDownloads: string;
  defaultQualityLabel: string;
  concurrentLabel: string;
  rateLimitLabel: string;
  autoCleanLabel: string;
  allowPowerOnFailLabel: string;
  groupNetwork: string;
  proxyLabel: string;
  proxyConfigured: string;
  proxyNotConfigured: string;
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
  migrationTitle: string;
  migrationSourceLabel: string;
  migrationSourcePlaceholder: string;
  btnDetectLegacy: string;
  btnPreviewMigration: string;
  btnRunMigration: string;
  btnRollbackMigration: string;
  migrationNoData: string;
  migrationDetected: string;
  migrationPreviewReady: string;
  migrationDone: string;
  migrationRolledBack: string;
  migrationQueueCount: string;
  migrationHistoryCount: string;
  migrationArchiveCount: string;
  migrationProxyEncrypted: string;
  migrationPausedReset: string;
  migrationOrphansCleared: string;
  yesLabel: string;
  noLabel: string;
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
  startupRegisteredBadge: string;
  startupNotRegisteredBadge: string;
  protocolsLabel: string;
  protocolsRegisteredBadge: string;
  protocolsNotRegisteredBadge: string;
  btnRegisterProtocols: string;
  btnUnregisterProtocols: string;
  btnFullExit: string;
  fullExitHint: string;
  groupBridge: string;
  bridgeRunningBadge: string;
  bridgeStoppedBadge: string;
  bridgeEndpointLabel: string;
  bridgeTokenLabel: string;
  bridgeCopyTokenBtn: string;
  bridgeTokenCopied: string;
  bridgeRequestsLabel: string;
  bridgeExtensionNote: string;
  engineUpdaterTitle: string;
  engineCheckUpdateBtn: string;
  engineApplyUpdateBtn: string;
  engineStatusIdle: string;
  engineStatusUpToDate: string;
  engineStatusAvailable: string;
  engineStatusPendingApply: string;
  engineStatusApplied: string;
  engineStatusRolledBack: string;
  engineStatusError: string;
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
  rf09PairingTitle: string;
  rf09PairingHint: string;
  rf09ApprovePair: string;
  rf09DenyPair: string;
  rf09RevokeClient: string;
  rf09RevokeAll: string;
  rf09NoPairedClients: string;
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
  aboutLicenseLabel: string;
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
}

const AR: LocaleStrings = {
  appName: "ReelFinch",
  tagline: "أداة تنزيل وسائط لسطح المكتب",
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
  downloadTitle: "تنزيل وسائط",
  downloadLead: "ألصق رابط فيديو أو قائمة أو عدة روابط كل رابط في سطر.",
  urlLabel: "رابط الوسائط",
  urlPlaceholder: "https://example.com/watch?v=... أو رابط مباشر",
  btnInspect: "معاينة",
  btnImportBatch: "استيراد ملف روابط",
  btnOpenPlaylistPicker: "اختيار عناصر القائمة",
  batchDetectedLabel: "تم اكتشاف دفعة من الروابط",
  previewLoading: "جاري قراءة تفاصيل الرابط",
  previewPlaceholderTitle: "معاينة جاهزة قبل البدء",
  previewPlaylistChoice: "هذا الفيديو ضمن قائمة تشغيل. ماذا تريد أن تنزل؟",
  previewSingleVideo: "هذا الفيديو فقط",
  previewFullPlaylist: "القائمة كاملة",
  previewFallbackPrefix: "الجودة المطلوبة غير متاحة، تم اختيار",
  previewAudioFallbackPrefix: "لغة الصوت المفضلة غير متاحة؛ تم اختيار المسار الافتراضي.",
  previewSubsMissingPrefix: "الترجمة المطلوبة غير متاحة لهذا الفيديو:",
  previewLiveBadge: "بث مباشر",
  previewQualitiesLabel: "الجودات المتاحة",
  previewUnknownDuration: "مدة غير محددة",
  previewItemsLabel: "عناصر",
  qualityBestLabel: "الأفضل",
  smartPresetActiveLabel: "التنزيل الذكي مفعل",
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
  tracksSubsLangsLabel: "لغات الترجمة (مفصولة بفاصلة)",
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
  searchRateLimitedTitle: "تم بلوغ حد طلبات البحث (HTTP 429)",
  searchOutageNote: "المكتبة والطابور والتنزيلات المحلية تعمل بشكل طبيعي تماما.",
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
  playlistSubfolderLabel: "إنشاء مجلد فرعي للقائمة",
  playlistNumberFilesLabel: "ترقيم الملفات (01 - ...)",
  playlistEnqueueSelected: "إضافة المحدد للطابور",
  playlistLoading: "جاري تحميل عناصر القائمة",
  smartDownloadLabel: "تفعيل التنزيل الذكي",
  prefAudioLangLabel: "لغة الصوت المفضلة (مثل ar أو en)",
  prefSubLangsLabel: "لغات الترجمة المفضلة (مثل ar,en)",
  batchImportedToast: "تم استيراد الروابط من الملف",
  sidecarsLabel: "ملفات ترجمة مرفقة",
  summaryBarTitle: "ملخص ما سيتم حفظه",
  summaryEffectiveFormat: "الصيغة والجودة",
  summaryAudioSubs: "الصوت والترجمة",
  summaryAudioSubsDefault: "افتراضي (بدون ترجمة إضافية)",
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
  queueEmptyBody: "أضف رابطا من تبويب التنزيل ليظهر هنا مع تقدم حقيقي موثق.",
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
  traySavedTitle: "تم التحقق والحفظ على القرص",
  traySavedBatchTitle: "اكتملت الدفعة وتم التحقق من الملفات",
  traySavingTitle: "جاري التحقق والنقل الآمن",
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
  libraryEmptyTitle: "لا توجد ملفات مطابقة",
  libraryEmptyBody: "ستظهر هنا فقط الملفات التي اجتازت التحقق على القرص.",
  badgePresent: "موجود",
  badgeMissing: "مفقود على القرص",
  btnOpenFile: "فتح الملف",
  btnOpenFolder: "فتح المجلد",
  btnRedownload: "إعادة التنزيل",
  btnRemoveRecord: "إزالة من المكتبة",
  btnDeleteFile: "حذف الملف",
  settingsTitle: "الإعدادات",
  groupAppearance: "المظهر والحركة",
  trueBlackLabel: "أسود حقيقي في الوضع الداكن (#000000)",
  pureWhiteLabel: "أبيض نقي في الوضع الفاتح (#FFFFFF)",
  reducedMotionLabel: "تقليل الحركة",
  groupDownloads: "التنزيلات والمسارات",
  defaultQualityLabel: "الجودة الافتراضية",
  concurrentLabel: "التنزيلات المتزامنة (1 إلى 4)",
  rateLimitLabel: "حد السرعة الإجمالي (KB/s، 0 = بلا حد)",
  autoCleanLabel: "تنظيف ملفات التجهيز تلقائيا",
  allowPowerOnFailLabel: "السماح بإجراء الطاقة رغم الفشل أو الإلغاء",
  groupNetwork: "الشبكة والأمان",
  proxyLabel: "رابط البروكسي (DPAPI، كتابة فقط)",
  proxyConfigured: "محفوظ ومشفر",
  proxyNotConfigured: "غير مضبوط",
  proxyPlaceholder: "http://127.0.0.1:8080",
  socketTimeoutLabel: "مهلة الاتصال (ثانية)",
  retriesLabel: "عدد المحاولات",
  btnSaveSettings: "حفظ الإعدادات",
  btnClearProxy: "مسح البروكسي",
  settingsSaved: "تم حفظ الإعدادات.",
  groupData: "البيانات والنسخ الاحتياطي والترحيل",
  backupPathLabel: "مسار النسخة الاحتياطية (ZIP)",
  btnExportBackup: "تصدير نسخة",
  btnImportBackup: "استيراد نسخة",
  backupExported: "تم تصدير النسخة مع حذف بيانات البروكسي.",
  backupImported: "تم استيراد النسخة الاحتياطية.",
  archiveTitle: "أرشيف منع التكرار",
  archiveEmpty: "الأرشيف فارغ.",
  btnClearArchive: "تفريغ الأرشيف",
  btnDeleteShort: "حذف",
  migrationTitle: "ترحيل اختياري من BYload",
  migrationSourceLabel: "مجلد بيانات BYload القديم",
  migrationSourcePlaceholder: "مسار مجلد BYload القديم",
  btnDetectLegacy: "اكتشاف",
  btnPreviewMigration: "معاينة",
  btnRunMigration: "ترحيل",
  btnRollbackMigration: "تراجع",
  migrationNoData: "لم يتم العثور على مجلد بيانات قديم.",
  migrationDetected: "تم اكتشاف بيانات BYload.",
  migrationPreviewReady: "المعاينة جاهزة.",
  migrationDone: "تم الترحيل دون تعديل المجلد القديم.",
  migrationRolledBack: "تم التراجع واستعادة الحالة السابقة.",
  migrationQueueCount: "الطابور",
  migrationHistoryCount: "المكتبة",
  migrationArchiveCount: "الأرشيف",
  migrationProxyEncrypted: "بروكسي DPAPI (موجود / قابل للفك)",
  migrationPausedReset: "عناصر حولت لمتوقف مؤقت",
  migrationOrphansCleared: "آباء يتامى منظفون",
  yesLabel: "نعم",
  noLabel: "لا",
  errorLogTitle: "سجل الأخطاء المنقح",
  btnRefreshLog: "تحديث",
  logEmpty: "لا توجد أخطاء مسجلة.",
  engineTitle: "المحرك والبيئة",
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
  notifFinished: "تم التحقق والحفظ بنجاح.",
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
  statusVerifying: "جاري التحقق",
  statusFinished: "محفوظ وموثق",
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
  automationLead: "راقب القنوات دون تنزيل الأرشيف القديم وجدول التنزيلات مع استدراك ذكي بعد الاستيقاظ.",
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
  channelBaselineHint: "عند الاشتراك تُسجل الفيديوهات الحالية كخط أساس دون تنزيل الأرشيف القديم، وتُضاف المقاطع الجديدة فقط لاحقا.",
  channelBaselineBadge: "خط الأساس",
  channelNewCountBadge: "جديد مضاف",
  channelLastChecked: "آخر فحص",
  channelNextCheck: "الفحص القادم",
  channelNeverChecked: "لم يُفحص بعد",
  channelEmptyTitle: "لا توجد قنوات مراقبة بعد",
  channelEmptyBody: "أضف رابط قناة أعلاه لتسجيل خط الأساس ومتابعة الرفوعات الجديدة تلقائيا.",
  channelSubscribedToast: "تم الاشتراك وتسجيل خط الأساس دون تنزيل المقاطع القديمة.",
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
  missedReviewJumpBtn: "مراجعة الجداول الفائتة",
  missedScheduledFor: "الموعد الأصلي",
  groupWindowsTray: "تكامل Windows وشريط النظام",
  minimizeToTrayLabel: "التصغير إلى شريط النظام عند إغلاق النافذة دائما",
  minimizeToTrayHint: "عند وجود تنزيلات نشطة أو قنوات أو جداول مفعلة يبقى التطبيق تلقائيا في شريط النظام عند إغلاق النافذة.",
  startWithWindowsLabel: "تشغيل ReelFinch تلقائيا مع Windows (اختياري)",
  startWithWindowsHint: "مُعطّل افتراضيا. لا يُكتب أي مفتاح في سجل Windows إلا عند تفعيل هذا الخيار يدويا.",
  startupRegisteredBadge: "مفعل في بدء التشغيل",
  startupNotRegisteredBadge: "غير مفعل",
  protocolsLabel: "روابط البروتوكول",
  protocolsRegisteredBadge: "مسجل في HKCU",
  protocolsNotRegisteredBadge: "غير مسجل",
  btnRegisterProtocols: "تسجيل البروتوكولات",
  btnUnregisterProtocols: "إلغاء التسجيل",
  btnFullExit: "خروج كامل من ReelFinch",
  fullExitHint: "يوقف كل العمليات الخلفية وأيقونة شريط النظام فورا دون أي عمليات عالقة.",
  groupBridge: "جسر إضافة المتصفح المحلي",
  bridgeRunningBadge: "يعمل محليا",
  bridgeStoppedBadge: "متوقف",
  bridgeEndpointLabel: "العنوان المحلي",
  bridgeTokenLabel: "رمز المصادقة (X-REELFINCH-Token)",
  bridgeCopyTokenBtn: "نسخ الرمز",
  bridgeTokenCopied: "تم النسخ",
  bridgeRequestsLabel: "الطلبات (مقبول / مرفوض)",
  bridgeExtensionNote: "حمّل مجلد browser_extension في متصفح Chromium أو Edge وأدخل الرمز للاتصال المباشر المؤكد.",
  engineUpdaterTitle: "تحديث محرك yt-dlp بأمان",
  engineCheckUpdateBtn: "فحص التحديثات",
  engineApplyUpdateBtn: "تنزيل وتطبيق التحديث",
  engineStatusIdle: "جاهز",
  engineStatusUpToDate: "محدث لأحدث إصدار",
  engineStatusAvailable: "تحديث متاح",
  engineStatusPendingApply: "مؤجل حتى انتهاء الطابور النشط",
  engineStatusApplied: "تم التحديث والتحقق",
  engineStatusRolledBack: "تم التراجع تلقائيا لنسخة مستقرة",
  engineStatusError: "تعذر التحقق من التحديث",
  countdownModalTitle: "تنفيذ إجراء الطاقة بعد انتهاء الطابور",
  countdownModalBody: "اكتمل الطابور بنجاح. سيُنفذ الإجراء التالي تلقائيا ما لم تلغِ العد التنازلي.",
  countdownSecondsLabel: "ثانية متبقية",
  countdownCancelBtn: "إلغاء الإجراء",
  countdownExecuteNowBtn: "تنفيذ الآن",
  handoffReceivedToast: "تم استلام رابط من إضافة المتصفح أو البروتوكول.",
  minutesUnit: "دقيقة",
  portableModeBadge: "Portable Lite",
  installedModeBadge: "مثبّت (Installer)",
  portableModeNotice: "تعمل النسخة المحمولة بعزل كامل: تُحفظ كل البيانات وملف WebView2 داخل مجلد data بجانب البرنامج ولا يُكتب أي ملف في AppData.",
  portableDataPathLabel: "مجلد البيانات المعزول",
  portableWebview2PathLabel: "ملف WebView2 المعزول",
  appUpdaterTitle: "تحديثات تطبيق ReelFinch الموقّعة",
  appUpdaterPackageLabel: "نوع الحزمة",
  appUpdaterVersionLabel: "الإصدار الحالي",
  appUpdaterCheckBtn: "فحص تحديث التطبيق",
  appUpdaterStatusIdle: "جاهز",
  appUpdaterStatusUnconfigured: "بانتظار رابط التحديث العام",
  appUpdaterStatusAvailable: "تحديث متاح",
  appUpdaterStatusUpToDate: "محدّث لأحدث إصدار",
  appUpdaterStatusStaged: "تم التحقق من توقيع Minisign وتجهيز الحزمة",
  appUpdaterStatusError: "رُفض التحديث",
  appUpdaterMinisignHint: "يتحقق التحديث من توقيع Minisign وSHA-256 ونوع الحزمة والمعمارية بصرامة (ترفض النسخة المحمولة حزم المثبت والعكس).",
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
  appUpdaterAuthenticodeNote: "توقيع Windows Authenticode منفصل عن Minisign (NotSigned في مرشحات الإصدار المحلية).",
  rf09PairingTitle: "إدارة اقتران إضافات المتصفح",
  rf09PairingHint: "اقتران صريح برمز مؤقت من 6 أرقام دون الحاجة لنسخ رموز المصادقة يدويا. يمكنك الإلغاء فورا.",
  rf09ApprovePair: "الموافقة على الاقتران",
  rf09DenyPair: "رفض",
  rf09RevokeClient: "إلغاء الوصول",
  rf09RevokeAll: "إلغاء جميع الأجهزة",
  rf09NoPairedClients: "لا توجد إضافات مقترنة حاليا.",
  rf09WinSectionTitle: "تكامل Windows المتقدم",
  rf09ClipboardToggle: "مراقبة الحافظة لروابط YouTube (اختياري، متوقف افتراضيا)",
  rf09ClipboardHint: "فحص محلي فوري فقط: يتجاهل أي نص غير YouTube دون تخزين أو تسجيل، ولا يجلب بيانات عبر الشبكة قبل النقر.",
  rf09ClipboardQuiet: "وضع عدم الإزعاج (إيقاف تنبيهات الحافظة مؤقتا)",
  rf09TaskbarOverlayToggle: "شارة النسبة الرقمية على أيقونة شريط المهام",
  rf09TaskbarOverlayHint: "ملاحظة: قد يخفي Windows الشارة الرقمية عند تفعيل الأزرار الصغيرة أو إيقاف الشارات؛ يبقى عنوان النافذة وشريط التقدم متاحين دائما.",
  rf09NotifPrivacyToggle: "وضع الخصوصية في الإشعارات وشريط النظام",
  rf09NotifPrivacyHint: "يخفي عناوين الفيديو وأسماء الملفات من إشعارات Windows وتلميحات شريط النظام.",
  rf09HotkeyToggle: "اختصار عام للصق الرابط",
  rf09HotkeyChordLabel: "الاختصار",
  rf09HotkeyApply: "تطبيق الاختصار",
  rf09HotkeyRegistered: "مفعل بنجاح",
  rf09JumpListToggle: "تفعيل مهام Jump List الثابتة في Windows",
  rf09JumpListHint: "مهام ثابتة فقط (تنزيل جديد، الطابور، المكتبة، إيقاف/استئناف) دون أي روابط أو عناوين حديثة.",
  rf09PinTaskbar: "تثبيت على شريط المهام",
  rf09UnpinTaskbar: "إلغاء التثبيت",
  rf09DropOverlayTitle: "أفلت الرابط أو ملف القوائم هنا",
  rf09DropOverlayHint: "يدعم روابط الفيديو وملفات .byload و.ytdn و.txt عبر نفس مسار التحقق الموحد.",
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
  previewErrorHint: "يمكنك إعادة المحاولة أو التنزيل مباشرة دون معاينة.",
  previewElapsedSuffix: "ث",
  previewMismatchBlocked: "تم تجاهل خيارات الفيديو السابق بعد تغيير الرابط. أعد المعاينة للرابط الحالي.",
  queueSaveErrorTitle: "تعذّر حفظ الطابور على القرص",
  queueSaveRetryBtn: "إعادة محاولة الحفظ",
  queueSaveRetriedOk: "تم حفظ الطابور بنجاح.",
  aboutTitle: "عن ReelFinch",
  aboutLicenseLabel: "الترخيص",
  aboutCopyrightText: "حقوق النشر (c) 2026 مشروع ReelFinch",
  aboutAttributionNote: "برنامج حر ومفتوح المصدر مرخص تحت GNU GPL-3.0-only. يجب الاحتفاظ بإشعارات حقوق النشر وملفي LICENSE وNOTICE وتوفير الشيفرة المصدرية الكاملة عند إعادة التوزيع أو التعديل.",
  aboutVerifiedCountLabel: "التنزيلات الموثقة محليا",
  aboutTelegramBtn: "قناة تيليجرام (ApkBlitz)",
  aboutGitHubBtn: "مستودع GitHub",
  supportPromptTitle: "هل أعجبك ReelFinch؟",
  supportPromptBody: "بعد إتمام تنزيلاتك الموثقة بنجاح، يمكنك دعم المشروع بنجمة على GitHub أو الانضمام إلى قناة المجتمع الرسمية ApkBlitz.",
  supportStarBtn: "نجمة على GitHub",
  supportTelegramBtn: "انضم إلى تيليجرام (ApkBlitz)",
  supportDismissBtn: "لا تظهر مجددا",
};

const EN: LocaleStrings = {
  appName: "ReelFinch",
  tagline: "Desktop media downloader",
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
  downloadTitle: "Download Media",
  downloadLead: "Paste a video URL, playlist, or multiple URLs (one per line).",
  urlLabel: "Media URL",
  urlPlaceholder: "https://example.com/watch?v=... or direct media link",
  btnInspect: "Preview",
  btnImportBatch: "Import links file",
  btnOpenPlaylistPicker: "Select playlist items",
  batchDetectedLabel: "Batch URLs detected",
  previewLoading: "Inspecting link metadata",
  previewPlaceholderTitle: "Live preview before you start",
  previewPlaylistChoice: "This video is part of a playlist. Choose scope:",
  previewSingleVideo: "This video only",
  previewFullPlaylist: "Full playlist",
  previewFallbackPrefix: "Requested quality unavailable; selected",
  previewAudioFallbackPrefix: "Preferred audio language unavailable; using default audio.",
  previewSubsMissingPrefix: "Requested subtitles unavailable:",
  previewLiveBadge: "Live",
  previewQualitiesLabel: "Available qualities",
  previewUnknownDuration: "Unknown duration",
  previewItemsLabel: "items",
  qualityBestLabel: "Best",
  smartPresetActiveLabel: "Smart Download active",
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
  tracksSubsLangsLabel: "Subtitle languages (comma-separated)",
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
  searchRateLimitedTitle: "Search rate limit reached (HTTP 429)",
  searchOutageNote: "Library, Queue, and local downloads remain 100% operational.",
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
  playlistSubfolderLabel: "Create playlist subfolder",
  playlistNumberFilesLabel: "Number files (01 - ...)",
  playlistEnqueueSelected: "Enqueue selected",
  playlistLoading: "Loading playlist entries",
  smartDownloadLabel: "Enable Smart Download preset",
  prefAudioLangLabel: "Preferred audio language (e.g. ar or en)",
  prefSubLangsLabel: "Preferred subtitle languages (e.g. ar,en)",
  batchImportedToast: "Imported URLs from batch file",
  sidecarsLabel: "Subtitle sidecars",
  summaryBarTitle: "Ready to save",
  summaryEffectiveFormat: "Format and quality",
  summaryAudioSubs: "Audio and subtitles",
  summaryAudioSubsDefault: "Default (no extra subtitles)",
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
  queueEmptyTitle: "Queue is quiet",
  queueEmptyBody: "Add a link from Download to track live verified progress here.",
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
  traySavedTitle: "Verified and saved to disk",
  traySavedBatchTitle: "Batch finished and verified",
  traySavingTitle: "Verifying and committing file",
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
  libraryEmptyTitle: "No matching files",
  libraryEmptyBody: "Only downloads that pass disk and media verification appear here.",
  badgePresent: "Present",
  badgeMissing: "Missing on disk",
  btnOpenFile: "Open file",
  btnOpenFolder: "Open folder",
  btnRedownload: "Re-download",
  btnRemoveRecord: "Remove from library",
  btnDeleteFile: "Delete file",
  settingsTitle: "Settings",
  groupAppearance: "Appearance and motion",
  trueBlackLabel: "True black canvas in dark mode (#000000)",
  pureWhiteLabel: "Pure white canvas in light mode (#FFFFFF)",
  reducedMotionLabel: "Reduce motion",
  groupDownloads: "Downloads and paths",
  defaultQualityLabel: "Default quality",
  concurrentLabel: "Concurrent downloads (1 to 4)",
  rateLimitLabel: "Global rate limit (KB/s, 0 = unlimited)",
  autoCleanLabel: "Auto-clean staging files",
  allowPowerOnFailLabel: "Allow power action even on failure or cancel",
  groupNetwork: "Network and security",
  proxyLabel: "Proxy URL (DPAPI encrypted, write-only)",
  proxyConfigured: "Saved (encrypted)",
  proxyNotConfigured: "Not configured",
  proxyPlaceholder: "http://127.0.0.1:8080",
  socketTimeoutLabel: "Socket timeout (seconds)",
  retriesLabel: "Retry count",
  btnSaveSettings: "Save settings",
  btnClearProxy: "Clear proxy",
  settingsSaved: "Settings saved.",
  groupData: "Data, backup, and migration",
  backupPathLabel: "Backup ZIP path",
  btnExportBackup: "Export backup",
  btnImportBackup: "Import backup",
  backupExported: "Backup exported with proxy credentials stripped.",
  backupImported: "Backup imported transactionally.",
  archiveTitle: "Deduplication archive",
  archiveEmpty: "Archive is empty.",
  btnClearArchive: "Clear archive",
  btnDeleteShort: "Delete",
  migrationTitle: "Optional BYload migration",
  migrationSourceLabel: "Legacy BYload folder",
  migrationSourcePlaceholder: "Optional legacy BYload folder path",
  btnDetectLegacy: "Detect",
  btnPreviewMigration: "Preview",
  btnRunMigration: "Migrate",
  btnRollbackMigration: "Rollback",
  migrationNoData: "No legacy data folder found.",
  migrationDetected: "Legacy BYload data detected.",
  migrationPreviewReady: "Preview ready.",
  migrationDone: "Migrated without modifying legacy folder.",
  migrationRolledBack: "Rolled back to prior state.",
  migrationQueueCount: "Queue",
  migrationHistoryCount: "History",
  migrationArchiveCount: "Archive",
  migrationProxyEncrypted: "DPAPI proxy (present / decryptable)",
  migrationPausedReset: "Active reset to paused",
  migrationOrphansCleared: "Orphan parents cleared",
  yesLabel: "Yes",
  noLabel: "No",
  errorLogTitle: "Sanitized error log",
  btnRefreshLog: "Refresh",
  logEmpty: "No errors logged.",
  engineTitle: "Engine and environment",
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
  notifFinished: "Verified and saved to disk.",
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
  statusVerifying: "Verifying",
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
  automationLead: "Monitor channels without downloading old archives and schedule jobs with single-fire wake catch-up.",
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
  channelBaselineHint: "Subscribing records current uploads as a baseline without downloading old archive videos. Only future uploads are enqueued.",
  channelBaselineBadge: "Baseline",
  channelNewCountBadge: "New queued",
  channelLastChecked: "Last checked",
  channelNextCheck: "Next check",
  channelNeverChecked: "Not checked yet",
  channelEmptyTitle: "No channel subscriptions yet",
  channelEmptyBody: "Subscribe to a channel URL above to capture its baseline and auto-queue new uploads.",
  channelSubscribedToast: "Subscribed and baseline recorded with 0 old videos queued.",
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
  missedReviewJumpBtn: "Review missed schedules",
  missedScheduledFor: "Scheduled for",
  groupWindowsTray: "Windows Integration and System Tray",
  minimizeToTrayLabel: "Always minimize to System Tray on window close",
  minimizeToTrayHint: "When downloads, channels, or schedules are active, closing the window automatically keeps ReelFinch in the System Tray.",
  startWithWindowsLabel: "Start ReelFinch with Windows (opt-in)",
  startWithWindowsHint: "Off by default. Zero Windows Startup registry keys are written unless you explicitly enable this toggle.",
  startupRegisteredBadge: "Startup enabled",
  startupNotRegisteredBadge: "Off (not registered)",
  protocolsLabel: "Protocol handlers",
  protocolsRegisteredBadge: "Registered (HKCU)",
  protocolsNotRegisteredBadge: "Not registered",
  btnRegisterProtocols: "Register protocols",
  btnUnregisterProtocols: "Unregister",
  btnFullExit: "Full Exit ReelFinch",
  fullExitHint: "Stops all background workers, tray icon, and local bridge with 0 lingering processes.",
  groupBridge: "Browser Extension Local Bridge",
  bridgeRunningBadge: "Listening locally",
  bridgeStoppedBadge: "Stopped",
  bridgeEndpointLabel: "Loopback endpoint",
  bridgeTokenLabel: "Auth token (X-REELFINCH-Token)",
  bridgeCopyTokenBtn: "Copy token",
  bridgeTokenCopied: "Copied",
  bridgeRequestsLabel: "Requests (accepted / rejected)",
  bridgeExtensionNote: "Load browser_extension/ in Chrome or Edge and paste this token for confirmed local handoffs.",
  engineUpdaterTitle: "Safe yt-dlp Engine Updater",
  engineCheckUpdateBtn: "Check for update",
  engineApplyUpdateBtn: "Download and update",
  engineStatusIdle: "Ready",
  engineStatusUpToDate: "Up to date",
  engineStatusAvailable: "Update available",
  engineStatusPendingApply: "Deferred until active queue is idle",
  engineStatusApplied: "Updated and verified",
  engineStatusRolledBack: "Auto-rolled back to working engine",
  engineStatusError: "Update verification error",
  countdownModalTitle: "Post-Queue Power Action Countdown",
  countdownModalBody: "Queue finished cleanly. The selected power action will run automatically unless cancelled.",
  countdownSecondsLabel: "seconds remaining",
  countdownCancelBtn: "Cancel action",
  countdownExecuteNowBtn: "Execute now",
  handoffReceivedToast: "Received link handoff from browser extension or protocol.",
  minutesUnit: "min",
  portableModeBadge: "Portable Lite",
  installedModeBadge: "Installed",
  portableModeNotice: "Portable Lite runs strictly isolated: all data and the WebView2 profile live inside data\\ beside the executable with zero AppData writes.",
  portableDataPathLabel: "Isolated data folder",
  portableWebview2PathLabel: "Isolated WebView2 profile",
  appUpdaterTitle: "Signed ReelFinch App Updates",
  appUpdaterPackageLabel: "Package type",
  appUpdaterVersionLabel: "Current version",
  appUpdaterCheckBtn: "Check for app update",
  appUpdaterStatusIdle: "Ready",
  appUpdaterStatusUnconfigured: "Release endpoint not configured",
  appUpdaterStatusAvailable: "Update available",
  appUpdaterStatusUpToDate: "Up to date",
  appUpdaterStatusStaged: "Minisign verified and staged",
  appUpdaterStatusError: "Update rejected",
  appUpdaterMinisignHint: "Strict Minisign, SHA-256, architecture, and channel verification (Portable rejects Installer updates and vice versa).",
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
  appUpdaterAuthenticodeNote: "Windows Authenticode signing is separate from Minisign (NotSigned on local release candidates).",
  rf09PairingTitle: "Paired Browser Extensions",
  rf09PairingHint: "Explicit 6-digit pairing with no raw token copy needed. Revoking blocks access immediately.",
  rf09ApprovePair: "Approve Pairing",
  rf09DenyPair: "Deny",
  rf09RevokeClient: "Revoke",
  rf09RevokeAll: "Revoke All",
  rf09NoPairedClients: "No browser extensions are currently paired.",
  rf09WinSectionTitle: "Extended Windows Integration",
  rf09ClipboardToggle: "Watch clipboard for YouTube links (opt-in, off by default)",
  rf09ClipboardHint: "Strict local filter only: non-YouTube text is discarded without storage or logging, and no network probe runs before you click.",
  rf09ClipboardQuiet: "Quiet mode (temporarily suppress clipboard prompts)",
  rf09TaskbarOverlayToggle: "Show numeric progress overlay badge on taskbar icon",
  rf09TaskbarOverlayHint: "Note: Windows hides overlay icons when small taskbar buttons or badges are disabled; window title and progress bar remain visible.",
  rf09NotifPrivacyToggle: "Privacy mode for notifications and system tray",
  rf09NotifPrivacyHint: "Hides video titles and filenames from Windows notifications and tray tooltips.",
  rf09HotkeyToggle: "Enable global paste shortcut",
  rf09HotkeyChordLabel: "Shortcut",
  rf09HotkeyApply: "Apply shortcut",
  rf09HotkeyRegistered: "Active",
  rf09JumpListToggle: "Enable static Windows Jump List tasks",
  rf09JumpListHint: "Static actions only (New Download, Queue, Library, Pause/Resume) with zero recent URLs or titles.",
  rf09PinTaskbar: "Pin to Taskbar",
  rf09UnpinTaskbar: "Unpin Taskbar",
  rf09DropOverlayTitle: "Drop a URL or batch file here",
  rf09DropOverlayHint: "Supports media links and .byload, .ytdn, or .txt files through unified validated intake.",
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
  previewErrorHint: "You can retry or download directly without preview metadata.",
  previewElapsedSuffix: "s",
  previewMismatchBlocked: "Previous video options were discarded because the URL changed. Re-preview the current link.",
  queueSaveErrorTitle: "Could not save queue to disk",
  queueSaveRetryBtn: "Retry save",
  queueSaveRetriedOk: "Queue saved successfully.",
  aboutTitle: "About ReelFinch",
  aboutLicenseLabel: "License",
  aboutCopyrightText: "Copyright (c) 2026 ReelFinch Project",
  aboutAttributionNote: "Free and open-source software licensed under GNU GPL-3.0-only. Keep copyright notices, LICENSE, and NOTICE intact and provide Corresponding Source when conveying modified copies.",
  aboutVerifiedCountLabel: "Verified local downloads",
  aboutTelegramBtn: "Telegram (ApkBlitz)",
  aboutGitHubBtn: "GitHub Repository",
  supportPromptTitle: "Enjoying ReelFinch?",
  supportPromptBody: "If ReelFinch helps your workflow, consider starring the repository or joining the official ApkBlitz Telegram channel.",
  supportStarBtn: "Star on GitHub",
  supportTelegramBtn: "Join Telegram (ApkBlitz)",
  supportDismissBtn: "Don't show again",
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
