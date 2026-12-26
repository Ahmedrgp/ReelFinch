import type { Language, QueueSummary, TaskStatus } from "./types";

export interface LocaleStrings {
  appName: string;
  subtitle: string;
  langToggleLabel: string;
  langArabic: string;
  langEnglish: string;
  tabQueue: string;
  tabLibrary: string;
  tabData: string;
  sectionDownload: string;
  urlLabel: string;
  urlPlaceholder: string;
  batchHint: string;
  batchGroupLabel: string;
  formatLabel: string;
  formatMp4: string;
  formatMp3: string;
  conflictLabel: string;
  conflictRename: string;
  conflictSkip: string;
  conflictOverwrite: string;
  conflictAsk: string;
  useArchiveLabel: string;
  destLabel: string;
  destPlaceholder: string;
  btnBrowse: string;
  btnStart: string;
  sectionQueue: string;
  overallProgress: string;
  queueEmpty: string;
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
  conflictPromptTitle: string;
  conflictExisting: string;
  conflictSuggested: string;
  conflictBtnRename: string;
  conflictBtnOverwrite: string;
  conflictBtnSkip: string;
  powerBlockedTitle: string;
  powerBlockedReason: string;
  powerExecutedTitle: string;
  speedLabel: string;
  etaLabel: string;
  sizeLabel: string;
  pagePrev: string;
  pageNext: string;
  pageLabel: string;
  sectionLibrary: string;
  librarySearchPlaceholder: string;
  filterAll: string;
  filterVideo: string;
  filterAudio: string;
  filterMissing: string;
  libraryEmpty: string;
  badgePresent: string;
  badgeMissing: string;
  btnOpenFile: string;
  btnOpenFolder: string;
  btnRedownload: string;
  btnRemoveRecord: string;
  btnDeleteFile: string;
  btnConfirmDelete: string;
  btnKeepFile: string;
  sectionSettings: string;
  concurrentLabel: string;
  rateLimitLabel: string;
  postQueueActionLabel: string;
  powerNone: string;
  powerExit: string;
  powerSleep: string;
  powerShutdown: string;
  allowPowerOnFailLabel: string;
  proxyLabel: string;
  proxyConfigured: string;
  proxyNotConfigured: string;
  proxyPlaceholder: string;
  btnSaveSettings: string;
  btnClearProxy: string;
  settingsSaved: string;
  sectionBackup: string;
  backupPathLabel: string;
  btnExportBackup: string;
  btnImportBackup: string;
  backupExported: string;
  backupImported: string;
  sectionArchive: string;
  archiveCountLabel: string;
  archiveEmpty: string;
  btnClearArchive: string;
  btnRemoveArchiveEntry: string;
  sectionMigration: string;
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
  sectionErrorLog: string;
  btnRefreshLog: string;
  logEmpty: string;
  sectionEngine: string;
  dataDirLabel: string;
  webview2Label: string;
  toolAvailable: string;
  toolMissing: string;
  quickjsCheckLabel: string;
  quickjsOk: string;
  quickjsFail: string;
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
  ariaStatusRegion: string;
}

const AR: LocaleStrings = {
  appName: "ReelFinch",
  subtitle: "محرك الطابور والمكتبة والترحيل الآمن",
  langToggleLabel: "اللغة",
  langArabic: "العربية",
  langEnglish: "English",
  tabQueue: "الطابور",
  tabLibrary: "المكتبة",
  tabData: "البيانات والترحيل",
  sectionDownload: "إضافة تنزيل",
  urlLabel: "رابط الوسائط (أو عدة روابط كل رابط في سطر)",
  urlPlaceholder: "http://127.0.0.1:8080/sample.mp4",
  batchHint: "إضافة أكثر من رابط تنشئ مجموعة دفعة واحدة مع حالة تجميعية دقيقة.",
  batchGroupLabel: "دفعة",
  formatLabel: "الصيغة",
  formatMp4: "فيديو (MP4)",
  formatMp3: "صوت (MP3)",
  conflictLabel: "عند وجود الملف",
  conflictRename: "إعادة تسمية",
  conflictSkip: "تخطي",
  conflictOverwrite: "استبدال",
  conflictAsk: "سؤال المستخدم",
  useArchiveLabel: "تفعيل أرشيف منع التكرار",
  destLabel: "مجلد الحفظ",
  destPlaceholder: "اختر مجلد الحفظ",
  btnBrowse: "استعراض",
  btnStart: "إضافة للطابور",
  sectionQueue: "الطابور والملخص الحقيقي",
  overallProgress: "التقدم الإجمالي",
  queueEmpty: "لا توجد مهام في الطابور حاليا.",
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
  btnRetry: "إعادة المحاولة",
  btnMoveUp: "أعلى",
  btnMoveDown: "أسفل",
  btnRemove: "إزالة",
  btnPauseAll: "إيقاف الكل",
  btnResumeAll: "استئناف الكل",
  btnCancelAll: "إلغاء الكل",
  btnRetryFailedOnly: "إعادة الفاشل فقط",
  btnClearFinished: "مسح المكتمل",
  conflictPromptTitle: "تعارض في اسم الملف",
  conflictExisting: "الملف الموجود:",
  conflictSuggested: "الاسم البديل المقترح:",
  conflictBtnRename: "حفظ بالاسم البديل",
  conflictBtnOverwrite: "استبدال الموجود",
  conflictBtnSkip: "تخطي",
  powerBlockedTitle: "تم إلغاء إجراء الطاقة بعد الطابور:",
  powerBlockedReason: "وجود عناصر فاشلة أو ملغاة",
  powerExecutedTitle: "حالة إجراء الطاقة بعد الطابور:",
  speedLabel: "السرعة",
  etaLabel: "المتبقي",
  sizeLabel: "الحجم",
  pagePrev: "السابق",
  pageNext: "التالي",
  pageLabel: "صفحة",
  sectionLibrary: "مكتبة التنزيلات",
  librarySearchPlaceholder: "بحث بالعنوان أو الرابط أو المسار",
  filterAll: "الكل",
  filterVideo: "فيديو",
  filterAudio: "صوت",
  filterMissing: "مفقود",
  libraryEmpty: "لا توجد عناصر مطابقة في المكتبة.",
  badgePresent: "موجود",
  badgeMissing: "مفقود على القرص",
  btnOpenFile: "فتح الملف",
  btnOpenFolder: "فتح المجلد",
  btnRedownload: "إعادة التنزيل",
  btnRemoveRecord: "إزالة من المكتبة",
  btnDeleteFile: "حذف الملف من القرص",
  btnConfirmDelete: "تأكيد الحذف",
  btnKeepFile: "تراجع",
  sectionSettings: "إعدادات الطابور والأمان",
  concurrentLabel: "التنزيلات المتزامنة (1 إلى 4)",
  rateLimitLabel: "حد السرعة الإجمالي (KB/s، 0 = بلا حد)",
  postQueueActionLabel: "الإجراء بعد انتهاء الطابور",
  powerNone: "لا شيء",
  powerExit: "إغلاق التطبيق",
  powerSleep: "وضع السكون",
  powerShutdown: "إيقاف التشغيل",
  allowPowerOnFailLabel: "السماح بإجراء الطاقة حتى مع وجود فشل أو إلغاء",
  proxyLabel: "رابط البروكسي (مشفر DPAPI، كتابة فقط)",
  proxyConfigured: "محفوظ ومشفر",
  proxyNotConfigured: "غير مضبوط",
  proxyPlaceholder: "http://127.0.0.1:8080",
  btnSaveSettings: "حفظ الإعدادات",
  btnClearProxy: "مسح البروكسي",
  settingsSaved: "تم حفظ الإعدادات.",
  sectionBackup: "النسخ الاحتياطي الذري والاستعادة",
  backupPathLabel: "مسار ملف النسخة الاحتياطية (ZIP)",
  btnExportBackup: "تصدير نسخة احتياطية",
  btnImportBackup: "استيراد نسخة احتياطية",
  backupExported: "تم تصدير النسخة الاحتياطية مع حذف بيانات البروكسي.",
  backupImported: "تم استيراد النسخة الاحتياطية بنجاح.",
  sectionArchive: "أرشيف منع التكرار",
  archiveCountLabel: "عدد السجلات",
  archiveEmpty: "الأرشيف فارغ.",
  btnClearArchive: "تفريغ الأرشيف",
  btnRemoveArchiveEntry: "حذف",
  sectionMigration: "الترحيل الاختياري غير التدميري من BYload",
  migrationSourceLabel: "مجلد بيانات BYload القديم",
  migrationSourcePlaceholder: "مسار مجلد بيانات BYload القديم (اختياري)",
  btnDetectLegacy: "اكتشاف",
  btnPreviewMigration: "معاينة",
  btnRunMigration: "تنفيذ الترحيل",
  btnRollbackMigration: "التراجع عن الترحيل",
  migrationNoData: "لم يتم العثور على مجلد بيانات قديم في هذا المسار.",
  migrationDetected: "تم اكتشاف بيانات BYload قديمة.",
  migrationPreviewReady: "المعاينة جاهزة.",
  migrationDone: "تم الترحيل بنجاح دون تعديل المجلد القديم.",
  migrationRolledBack: "تم التراجع واستعادة الحالة السابقة.",
  sectionErrorLog: "سجل الأخطاء المنقح",
  btnRefreshLog: "تحديث السجل",
  logEmpty: "لا توجد أخطاء مسجلة.",
  sectionEngine: "حالة المحرك والبيئة",
  dataDirLabel: "مجلد البيانات",
  webview2Label: "WebView2",
  toolAvailable: "متوفر",
  toolMissing: "غير موجود",
  quickjsCheckLabel: "ربط QuickJS مع yt-dlp",
  quickjsOk: "متوافق",
  quickjsFail: "غير متحقق",
  notifFinished: "اكتمل التنزيل وتم التحقق منه ونقله باسم نظيف.",
  notifError: "فشل التنزيل ولم تتم إضافته للمكتبة.",
  notifCancelled: "تم إلغاء المهمة وتنظيف ملفات التجهيز.",
  notifPaused: "تم إيقاف المهمة مؤقتا.",
  notifSkipped: "تم تخطي الملف لوجوده مسبقا.",
  notifSkippedArchive: "تم التخطي لأنه مسجل في أرشيف منع التكرار.",
  notifOpened: "تم فتح الملف من المكتبة.",
  notifFolderSelected: "تم فتح المجلد وتحديد الملف.",
  notifFolderOnly: "الملف مفقود: تم فتح المجلد الحاوي فقط.",
  notifQueueCompleted: "اكتمل الطابور.",
  notifQueuePartial: "انتهى الطابور بفشل جزئي.",
  notifQueueFailed: "انتهى الطابور بالفشل.",
  notifQueueCancelled: "تم إلغاء الطابور.",
  notifConflictRequired: "يوجد تعارض اسم ملف يتطلب قرارك.",
  errorPrefix: "خطأ",
  statusQueued: "بالانتظار",
  statusExtracting: "جاري الاستخراج",
  statusDownloading: "جاري التنزيل",
  statusProcessing: "جاري المعالجة",
  statusVerifying: "جاري التحقق",
  statusFinished: "مكتمل وموثق",
  statusPartialFailure: "فشل جزئي",
  statusSkipped: "متخطى",
  statusSkippedArchive: "متخطى (أرشيف)",
  statusPaused: "متوقف مؤقتا",
  statusCancelled: "ملغى",
  statusError: "فاشل",
  unitUnknown: "--",
  bytesPerSec: "/ث",
  ariaStatusRegion: "إشعارات الحالة",
};

const EN: LocaleStrings = {
  appName: "ReelFinch",
  subtitle: "Queue Engine, Library, Atomic Backup & Migration",
  langToggleLabel: "Language",
  langArabic: "العربية",
  langEnglish: "English",
  tabQueue: "Queue",
  tabLibrary: "Library",
  tabData: "Data & Migration",
  sectionDownload: "Add Download",
  urlLabel: "Media URL (or one URL per line for a batch group)",
  urlPlaceholder: "http://127.0.0.1:8080/sample.mp4",
  batchHint: "Multiple URLs create a parent/child batch group with truthful aggregate counts.",
  batchGroupLabel: "Batch",
  formatLabel: "Format",
  formatMp4: "Video (MP4)",
  formatMp3: "Audio (MP3)",
  conflictLabel: "If File Exists",
  conflictRename: "Rename",
  conflictSkip: "Skip",
  conflictOverwrite: "Overwrite",
  conflictAsk: "Ask",
  useArchiveLabel: "Use deduplication archive",
  destLabel: "Destination Folder",
  destPlaceholder: "Choose destination folder",
  btnBrowse: "Browse",
  btnStart: "Enqueue",
  sectionQueue: "Queue & Truthful Summary",
  overallProgress: "Overall Progress",
  queueEmpty: "No tasks in the queue.",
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
  btnMoveUp: "Up",
  btnMoveDown: "Down",
  btnRemove: "Remove",
  btnPauseAll: "Pause All",
  btnResumeAll: "Resume All",
  btnCancelAll: "Cancel All",
  btnRetryFailedOnly: "Retry Failed Only",
  btnClearFinished: "Clear Finished",
  conflictPromptTitle: "Filename Conflict",
  conflictExisting: "Existing file:",
  conflictSuggested: "Suggested rename:",
  conflictBtnRename: "Save Renamed",
  conflictBtnOverwrite: "Overwrite Existing",
  conflictBtnSkip: "Skip",
  powerBlockedTitle: "Post-queue power action blocked:",
  powerBlockedReason: "incomplete items (failed or cancelled)",
  powerExecutedTitle: "Post-queue power action status:",
  speedLabel: "Speed",
  etaLabel: "ETA",
  sizeLabel: "Size",
  pagePrev: "Prev",
  pageNext: "Next",
  pageLabel: "Page",
  sectionLibrary: "Downloads Library",
  librarySearchPlaceholder: "Search title, URL, or file path",
  filterAll: "All",
  filterVideo: "Video",
  filterAudio: "Audio",
  filterMissing: "Missing",
  libraryEmpty: "No matching library entries.",
  badgePresent: "Present",
  badgeMissing: "Missing on disk",
  btnOpenFile: "Open File",
  btnOpenFolder: "Open Folder",
  btnRedownload: "Re-download",
  btnRemoveRecord: "Remove from Library",
  btnDeleteFile: "Delete File",
  btnConfirmDelete: "Confirm Delete",
  btnKeepFile: "Cancel",
  sectionSettings: "Queue & Security Settings",
  concurrentLabel: "Concurrent Downloads (1 to 4)",
  rateLimitLabel: "Global Rate Limit (KB/s, 0 = unlimited)",
  postQueueActionLabel: "Post-Queue Action",
  powerNone: "None",
  powerExit: "Exit App",
  powerSleep: "Sleep",
  powerShutdown: "Shutdown",
  allowPowerOnFailLabel: "Allow power action even when items fail or cancel",
  proxyLabel: "Proxy URL (DPAPI encrypted, write-only)",
  proxyConfigured: "Configured (encrypted)",
  proxyNotConfigured: "Not configured",
  proxyPlaceholder: "http://127.0.0.1:8080",
  btnSaveSettings: "Save Settings",
  btnClearProxy: "Clear Proxy",
  settingsSaved: "Settings saved.",
  sectionBackup: "Atomic Backup & Restore",
  backupPathLabel: "Backup ZIP Path",
  btnExportBackup: "Export Backup",
  btnImportBackup: "Import Backup",
  backupExported: "Backup exported with proxy credentials stripped.",
  backupImported: "Backup imported transactionally.",
  sectionArchive: "Deduplication Archive",
  archiveCountLabel: "Entries",
  archiveEmpty: "Archive is empty.",
  btnClearArchive: "Clear Archive",
  btnRemoveArchiveEntry: "Delete",
  sectionMigration: "Optional Non-Destructive BYload Migration",
  migrationSourceLabel: "Legacy BYload Data Directory",
  migrationSourcePlaceholder: "Optional legacy BYload folder path",
  btnDetectLegacy: "Detect",
  btnPreviewMigration: "Preview",
  btnRunMigration: "Migrate",
  btnRollbackMigration: "Rollback Migration",
  migrationNoData: "No legacy data folder found at that path.",
  migrationDetected: "Legacy BYload data detected.",
  migrationPreviewReady: "Preview ready.",
  migrationDone: "Migration completed without modifying the legacy folder.",
  migrationRolledBack: "Rollback restored the prior ReelFinch state.",
  sectionErrorLog: "Sanitized Error Log",
  btnRefreshLog: "Refresh Log",
  logEmpty: "No errors logged.",
  sectionEngine: "Engine & Environment Status",
  dataDirLabel: "Data Directory",
  webview2Label: "WebView2",
  toolAvailable: "Ready",
  toolMissing: "Missing",
  quickjsCheckLabel: "QuickJS with yt-dlp",
  quickjsOk: "Recognized",
  quickjsFail: "Not verified",
  notifFinished: "Download verified and committed with clean filename.",
  notifError: "Download failed and was not added to library.",
  notifCancelled: "Task cancelled and staging files cleaned.",
  notifPaused: "Task paused.",
  notifSkipped: "File already exists and was skipped.",
  notifSkippedArchive: "Skipped because it is already recorded in archive.",
  notifOpened: "Opened file from library.",
  notifFolderSelected: "Opened folder and selected file.",
  notifFolderOnly: "File is missing: opened containing folder.",
  notifQueueCompleted: "Queue completed.",
  notifQueuePartial: "Queue finished with partial failures.",
  notifQueueFailed: "Queue finished with errors.",
  notifQueueCancelled: "Queue cancelled.",
  notifConflictRequired: "Filename conflict requires your choice.",
  errorPrefix: "Error",
  statusQueued: "Queued",
  statusExtracting: "Extracting",
  statusDownloading: "Downloading",
  statusProcessing: "Processing",
  statusVerifying: "Verifying",
  statusFinished: "Verified",
  statusPartialFailure: "Partial failure",
  statusSkipped: "Skipped",
  statusSkippedArchive: "Skipped (archive)",
  statusPaused: "Paused",
  statusCancelled: "Cancelled",
  statusError: "Failed",
  unitUnknown: "--",
  bytesPerSec: "/s",
  ariaStatusRegion: "Status notifications",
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
