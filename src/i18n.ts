import type { Language, TaskStatus } from "./types";

export interface LocaleStrings {
  appName: string;
  subtitle: string;
  langToggleLabel: string;
  langArabic: string;
  langEnglish: string;
  sectionDownload: string;
  urlLabel: string;
  urlPlaceholder: string;
  formatLabel: string;
  formatMp4: string;
  formatMp3: string;
  destLabel: string;
  destPlaceholder: string;
  btnBrowse: string;
  btnStart: string;
  sectionQueue: string;
  overallProgress: string;
  queueEmpty: string;
  btnPause: string;
  btnResume: string;
  btnCancel: string;
  speedLabel: string;
  etaLabel: string;
  sizeLabel: string;
  sectionHistory: string;
  historyEmpty: string;
  btnOpenFile: string;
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
  notifOpened: string;
  errorPrefix: string;
  statusExtracting: string;
  statusDownloading: string;
  statusProcessing: string;
  statusVerifying: string;
  statusFinished: string;
  statusPaused: string;
  statusCancelled: string;
  statusError: string;
  unitUnknown: string;
  bytesPerSec: string;
  ariaStatusRegion: string;
}

const AR: LocaleStrings = {
  appName: "ReelFinch",
  subtitle: "إثبات المعمارية: Rust + Tauri 2 + React",
  langToggleLabel: "اللغة",
  langArabic: "العربية",
  langEnglish: "English",
  sectionDownload: "إضافة تنزيل",
  urlLabel: "رابط الوسائط (HTTP / HTTPS)",
  urlPlaceholder: "http://127.0.0.1:8080/sample.mp4",
  formatLabel: "الصيغة",
  formatMp4: "فيديو (MP4)",
  formatMp3: "صوت (MP3)",
  destLabel: "مجلد الحفظ",
  destPlaceholder: "اختر مجلد الحفظ",
  btnBrowse: "استعراض",
  btnStart: "بدء التنزيل",
  sectionQueue: "الطابور والحالة الحية",
  overallProgress: "التقدم الإجمالي",
  queueEmpty: "لا توجد مهام حاليا.",
  btnPause: "إيقاف مؤقت",
  btnResume: "استئناف",
  btnCancel: "إلغاء",
  speedLabel: "السرعة",
  etaLabel: "الوقت المتبقي",
  sizeLabel: "الحجم",
  sectionHistory: "السجل الموثق",
  historyEmpty: "لا توجد تنزيلات موثقة بعد.",
  btnOpenFile: "فتح الملف",
  sectionEngine: "حالة المحرك والبيئة",
  dataDirLabel: "مجلد البيانات",
  webview2Label: "WebView2",
  toolAvailable: "متوفر",
  toolMissing: "غير موجود",
  quickjsCheckLabel: "ربط QuickJS مع yt-dlp",
  quickjsOk: "متوافق",
  quickjsFail: "غير متحقق",
  notifFinished: "اكتمل التنزيل وتم التحقق من الملف على القرص.",
  notifError: "فشل التنزيل ولم تتم إضافته إلى السجل.",
  notifCancelled: "تم إلغاء المهمة وتنظيف الملفات المؤقتة.",
  notifPaused: "تم إيقاف المهمة مؤقتا مع حفظ ملف الجزء.",
  notifOpened: "تم فتح الملف من السجل.",
  errorPrefix: "خطأ",
  statusExtracting: "جاري الاستخراج",
  statusDownloading: "جاري التنزيل",
  statusProcessing: "جاري المعالجة",
  statusVerifying: "جاري التحقق",
  statusFinished: "مكتمل وموثق",
  statusPaused: "متوقف مؤقتا",
  statusCancelled: "ملغى",
  statusError: "خطأ",
  unitUnknown: "--",
  bytesPerSec: "/ث",
  ariaStatusRegion: "إشعارات الحالة",
};

const EN: LocaleStrings = {
  appName: "ReelFinch",
  subtitle: "Architecture Proof: Rust + Tauri 2 + React",
  langToggleLabel: "Language",
  langArabic: "العربية",
  langEnglish: "English",
  sectionDownload: "New Download",
  urlLabel: "Media URL (HTTP / HTTPS)",
  urlPlaceholder: "http://127.0.0.1:8080/sample.mp4",
  formatLabel: "Format",
  formatMp4: "Video (MP4)",
  formatMp3: "Audio (MP3)",
  destLabel: "Destination Folder",
  destPlaceholder: "Choose destination folder",
  btnBrowse: "Browse",
  btnStart: "Start Download",
  sectionQueue: "Queue and Live State",
  overallProgress: "Overall Progress",
  queueEmpty: "No tasks yet.",
  btnPause: "Pause",
  btnResume: "Resume",
  btnCancel: "Cancel",
  speedLabel: "Speed",
  etaLabel: "ETA",
  sizeLabel: "Size",
  sectionHistory: "Verified History",
  historyEmpty: "No verified downloads yet.",
  btnOpenFile: "Open File",
  sectionEngine: "Engine and Environment Status",
  dataDirLabel: "Data Directory",
  webview2Label: "WebView2",
  toolAvailable: "Ready",
  toolMissing: "Missing",
  quickjsCheckLabel: "QuickJS with yt-dlp",
  quickjsOk: "Recognized",
  quickjsFail: "Not verified",
  notifFinished: "Download completed and verified on disk.",
  notifError: "Download failed and was not added to history.",
  notifCancelled: "Task cancelled and temporary files cleaned.",
  notifPaused: "Task paused with partial file preserved.",
  notifOpened: "Opened verified file from history.",
  errorPrefix: "Error",
  statusExtracting: "Extracting",
  statusDownloading: "Downloading",
  statusProcessing: "Processing",
  statusVerifying: "Verifying",
  statusFinished: "Verified",
  statusPaused: "Paused",
  statusCancelled: "Cancelled",
  statusError: "Error",
  unitUnknown: "--",
  bytesPerSec: "/s",
  ariaStatusRegion: "Status notifications",
};

export const LOCALES: Record<Language, LocaleStrings> = { ar: AR, en: EN };

export function statusLabel(strings: LocaleStrings, status: TaskStatus): string {
  switch (status) {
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
    case "paused":
      return strings.statusPaused;
    case "cancelled":
      return strings.statusCancelled;
    case "error":
      return strings.statusError;
  }
}

export function isRtl(lang: Language): boolean {
  return lang === "ar";
}
