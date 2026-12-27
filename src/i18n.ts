import type { Language, QueueSummary, TaskStatus } from "./types";

export interface LocaleStrings {
  appName: string;
  tagline: string;
  navLabel: string;
  navDownload: string;
  navSearch: string;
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
}

const AR: LocaleStrings = {
  appName: "ReelFinch",
  tagline: "أداة تنزيل وسائط هادئة",
  navLabel: "التنقل الرئيسي",
  navDownload: "تنزيل",
  navSearch: "بحث",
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
};

const EN: LocaleStrings = {
  appName: "ReelFinch",
  tagline: "Calm media utility",
  navLabel: "Main navigation",
  navDownload: "Download",
  navSearch: "Search",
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
