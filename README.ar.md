<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/hero-banner-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/hero-banner-light.svg" />
    <img src="docs/assets/hero-banner-dark.svg" alt="ReelFinch 1.1.1: برنامج تنزيل من YouTube ومواقع الفيديو على Windows 10/11" width="100%" />
  </picture>
</p>

<p align="center">
  <a href="README.md">English</a> &nbsp;|&nbsp; <strong>العربية</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%2F11%20x64-FF812D?style=flat-square&amp;labelColor=151515" alt="Windows 10/11 x64" />
  <img src="https://img.shields.io/badge/version-1.1.1-FF812D?style=flat-square&amp;labelColor=151515" alt="الإصدار 1.1.1" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--only-FF812D?style=flat-square&amp;labelColor=151515" alt="رخصة GPL-3.0-only" /></a>
  <img src="https://img.shields.io/badge/telemetry-zero-FF812D?style=flat-square&amp;labelColor=151515" alt="بدون تتبع" />
  <a href="https://t.me/ApkBlitz"><img src="https://img.shields.io/badge/Telegram-Updates-FF812D?style=flat-square&amp;labelColor=151515" alt="تليجرام" /></a>
</p>

<p align="center" dir="rtl">
  <a href="#download">التنزيل</a> ·
  <a href="#screenshots">الصور</a> ·
  <a href="#how-it-works">كيف يعمل</a> ·
  <a href="#browser-extension">إضافة المتصفح</a> ·
  <a href="#build-from-source">البناء من المصدر</a>
</p>

<div dir="rtl">

برنامج ReelFinch مجاني لنظام Windows، وينزّل الفيديوهات والصوتيات وقوائم التشغيل والقنوات من YouTube والمواقع الأخرى التي يدعمها [yt-dlp](https://github.com/yt-dlp/yt-dlp). بعد كل تنزيل يفحص الملف بأداة `ffprobe` ثم ينقله إلى مجلدك، فلا يظهر لك ملف تالف على أنه مكتمل.

</div>

<p align="center">
  <img src="docs/assets/home-idle-ar-dark.png" alt="الشاشة الرئيسية في ReelFinch بالعربية متمركزة حول خانة لصق الرابط" width="100%" />
</p>

<div dir="rtl">

<a id="screenshots"></a>

## الصور

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/assets/download-ar-dark.png" alt="شاشة التنزيل في ReelFinch بالعربية: معاينة الفيديو والجودات الشائعة مع الحجم التقريبي ومجلد الحفظ" width="100%" /><br />
      <strong>معاينة الفيديو والأحجام التقريبية</strong><br />
      <sub>تظهر الجودات الشائعة (1080p و 720p و 480p و MP3) أولا مع الحجم التقريبي، وزر <code>...</code> يعرض الباقي.</sub>
    </td>
    <td width="50%" valign="top">
      <img src="docs/assets/queue-en-dark.png" alt="طابور التنزيل وفيه فيديو محفوظ وتنزيلان يظهر لكل منهما النسبة والسرعة والوقت المتبقي" width="100%" /><br />
      <strong>الطابور</strong><br />
      <sub>النسبة والسرعة والوقت المتبقي لكل تنزيل. ولا تظهر علامة الحفظ على الملف إلا بعد أن يقرأه <code>ffprobe</code>.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/assets/hero-download-en-dark.png" alt="شاشة التنزيل بالإنجليزية على المظهر الداكن" width="100%" /><br />
      <strong>عربي وإنجليزي</strong><br />
      <sub>عند تغيير اللغة ينعكس اتجاه النافذة كلها، لا النص فقط.</sub>
    </td>
    <td width="50%" valign="top">
      <img src="docs/assets/hero-download-en-light.png" alt="شاشة التنزيل بالإنجليزية على المظهر الفاتح" width="100%" /><br />
      <strong>4 مظاهر</strong><br />
      <sub>رمادي داكن، وأسود كامل، وعاجي، وأبيض. وشريط العنوان في Windows 11 يأخذ لون المظهر نفسه.</sub>
    </td>
  </tr>
</table>

</div>

<p align="center" dir="rtl">
  <img src="docs/assets/update-dialog-dark.png" alt="نافذة تحديث ReelFinch وفيها حجم التنزيل والتغييرات" width="100%" /><br />
  <sub>تحديثات بحجم 7 ميجابايت تقريبا. ترى الحجم والتغييرات قبل التنزيل، ويمكنك تأجيل الرسالة 7 أيام.</sub>
</p>

<p align="center" dir="rtl">
  <img src="docs/assets/settings-ar-oled.png" alt="إعدادات ReelFinch بالعربية على خلفية سوداء كاملة: الأقسام الأربعة وخطوات إضافة المتصفح الثلاث" width="100%" /><br />
  <sub>الإعدادات في 4 أقسام، والمفاتيح تُحفظ فور تغييرها. وعلى اليسار خطوات تركيب إضافة المتصفح.</sub>
</p>

<p align="center" dir="rtl">
  <img src="docs/assets/installer-dark-bilingual.png" alt="نافذة تثبيت ReelFinch بالإنجليزية والعربية" width="100%" /><br />
  <sub>نافذة التثبيت بالعربية والإنجليزية، وتختار لغة Windows عندك من نفسها.</sub>
</p>

<div dir="rtl">

<a id="download"></a>

## التنزيل

الملفات في صفحة [آخر إصدار](../../releases/latest).

| الملف | الحجم | لمن | WebView2 |
| --- | --- | --- | --- |
| **`ReelFinch_1.1.1_x64-setup.exe`** | <span dir="ltr">~86&nbsp;MB</span> | لمعظم الناس. ابدأ به. | يُنزَّل من Microsoft فقط إذا لم يكن على جهازك |
| `ReelFinch_1.1.1_x64-offline-setup.exe` | <span dir="ltr">~370&nbsp;MB</span> | للأجهزة التي بلا إنترنت | موجود داخل الملف |
| `ReelFinch_1.1.1_x64-portable.zip` | <span dir="ltr">~107&nbsp;MB</span> | للفلاشة أو لمجلد تنقله معك | يستخدم الموجود على الجهاز، وينبهك إذا كان ناقصا |

- **التحديثات:** بعد أول تثبيت ينزّل البرنامج ملفا واحدا اسمه `core.zip` بحجم 7 ميجابايت تقريبا. يُفحص توقيع Minisign وبصمة SHA-256 قبل استبدال أي ملف.
- **النسخة المحمولة:** الإعدادات والطابور والسجلات في مجلد `data` بجوار البرنامج، والتنزيلات في مجلد `downloads`، ولا تكتب شيئا في AppData.
- **تحذير SmartScreen:** الملفات ليس عليها توقيع ناشر من Windows (Authenticode) حتى الآن، لذلك قد يظهر تحذير "ناشر غير معروف". قارن الملف مع `SHA256SUMS.txt` من صفحة الإصدار.

## ماذا يفعل البرنامج

| القسم | التفاصيل |
| --- | --- |
| **المعاينة** | ألصق رابط YouTube أو اكتبه وتظهر التفاصيل تلقائيا خلال 4 إلى 5 ثوان تقريبا على اتصال الاختبار لدينا بدون زر معاينة. تظهر الجودات الشائعة (`1080p` و `720p` و `480p` و `MP3`) أولا مع الحجم التقريبي، واضغط `...` لعرض الباقي. والحفظ بصيغة MP4 أو MP3. |
| **الطابور** | ينزل الملف في مجلد مؤقت، ثم يُفحص، ثم يُنقل إلى مكانه. ويبقى الطابور محفوظا لو أُغلق البرنامج فجأة. |
| **القص والاختيار** | قص بالوقت، واختيار فصول محددة، واختيار مسار الصوت، وحفظ الترجمة داخل الفيديو أو في ملف <code dir="ltr">.srt</code>. ويمكن لـ SponsorBlock تعليم المقاطع الإعلانية أو حذفها. |
| **القنوات** | تابع قناة لينزل الجديد منها فقط. الفيديوهات القديمة تُسجل كأنك رأيتها ولا تُنزَّل. |
| **الجدولة** | مرة واحدة أو يوميا أو أسبوعيا. وإذا كان الجهاز في وضع السكون يعمل الموعد مرة واحدة بعد تشغيله. |
| **Windows** | تقدم التنزيل على شريط المهام، وقائمة بجوار الساعة، وإشعارات مجمعة، واختصار لوحة مفاتيح للصق الروابط، ودعم سحب وإفلات ملفات <code dir="ltr">.txt</code> مع استيراد قائمة الروابط من الإعدادات ثم الشبكة والتحديثات والبيانات. |
| **الخصوصية** | بدون حساب وبدون تتبع. إعدادات البروكسي مشفرة عبر Windows DPAPI ولا تظهر في السجلات. |

<a id="how-it-works"></a>

## كيف يعمل

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/architecture-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/architecture-light.svg" />
    <img src="docs/assets/architecture-dark.svg" alt="مسار التنزيل: إضافة المتصفح ثم rf_native_host.exe ثم ReelFinch ثم yt-dlp مع QuickJS ثم فحص ffprobe ثم مجلدك. مسار التحديث: core.zip ثم التحقق ثم rf_updater.exe ثم مراقبة أول 60 ثانية ثم الإبقاء أو الرجوع." width="100%" />
  </picture>
</p>

<div dir="rtl">

- تعمل `yt-dlp` و `ffmpeg` و `qjs` داخل Windows Job Object، فإلغاء التنزيل يغلق كل عملية بدأت معه.
- لا يرد `rf_native_host.exe` إلا على إضافة ReelFinch نفسها. والإضافة لا ترى أي مفتاح أو منفذ أو مسار مجلد كامل.
- يحتفظ المحدّث بالملفات القديمة حتى يؤكد الإصدار الجديد أنه اشتغل. وإذا تعطل خلال أول 60 ثانية ترجع الملفات القديمة.

<a id="browser-extension"></a>

## إضافة المتصفح

</div>

<table>
  <tr>
    <td width="64%" valign="middle" align="center">
      <img src="docs/assets/extension-youtube-dark.png" alt="صفحة فيديو على YouTube فيها زر ReelFinch ولوحته الجديدة: عنوان الفيديو وأزرار MP4 و MP3 وخيارات الجودة وزر اختيار المجلد" width="100%" /><br />
      <sub>لوحة YouTube الجديدة بعنوان الفيديو وأزرار الجودة ونطاق القائمة وزر اختيار المجلد.</sub>
    </td>
    <td width="36%" valign="middle" align="center">
      <img src="docs/assets/extension-popup-dark.png" alt="نافذة إضافة ReelFinch وفيها معاينة الفيديو وأزرار الصيغة والجودة والمجلد والتنزيلات الجارية" width="100%" /><br />
      <sub>نافذة الإضافة بمعاينة الفيديو ومتابعة التنزيلات الجارية وزر فتح ReelFinch.</sub>
    </td>
  </tr>
</table>

<div dir="rtl">

تضيف الإضافة زر ReelFinch تحت فيديوهات YouTube ونافذة في شريط المتصفح تطابق مظهر البرنامج ولغته. اختر MP4 أو MP3، وحدد الجودة والمجلد، ثم اضغط **تنزيل**. تظهر التنزيلات الجارية داخل النافذة مع زر لفتح الطابور مباشرة. وتعمل على Chrome و Edge و Brave.

الإضافة ليست على Chrome Web Store، والمثبت لا يركبها من نفسه. لتركيبها:

1. افتح صفحة الإضافات في متصفحك (`chrome://extensions` أو `edge://extensions` أو `brave://extensions`).
2. فعّل **وضع المطور** (Developer mode).
3. اضغط **Load unpacked** واختر مجلد `browser_extension` من مجلد ReelFinch.

الخطوات نفسها داخل البرنامج في **الإعدادات** ثم **النظام والمتصفح**، مع أزرار تفتح الصفحة وتنسخ مسار المجلد. لا يوجد رمز ربط. والنسخة المحمولة تسألك قبل أن تتصل بمتصفحاتك.

<a id="build-from-source"></a>

## البناء من المصدر

تحتاج إلى Rust (MSVC) و Node.js 22 أو أحدث و pnpm 10 وأدوات بناء <span dir="ltr">C++</span> من Visual Studio.

</div>

```powershell
pnpm install --frozen-lockfile
powershell -ExecutionPolicy Bypass -File .\scripts\fetch_tools.ps1
pnpm build
cargo test --manifest-path .\src-tauri\Cargo.toml
```

<div dir="rtl">

ينزّل `fetch_tools.ps1` أدوات `yt-dlp` و `ffmpeg` و `ffprobe` و `qjs` ويفحص بصمة SHA-256 لكل منها. خطوات التحزيم والتوقيع في [BUILD_FROM_SOURCE.md](BUILD_FROM_SOURCE.md)، ورخص الأدوات المرفقة في [LICENSE_AND_PACKAGE_AUDIT.md](docs/LICENSE_AND_PACKAGE_AUDIT.md).

## الرخصة والتواصل

البرنامج برخصة [GPL-3.0-only](LICENSE). إذا نشرت نسخة معدلة فاترك ملف [NOTICE](NOTICE) وسطور حقوق النشر كما هي، واذكر أنك عدلتها، وانشر الكود المصدري المطابق لها. رخص المكونات الأخرى في [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

أخبار الإصدارات والأسئلة على [تليجرام](https://t.me/ApkBlitz). وإذا أفادك البرنامج فنجمة على GitHub تساعد غيرك في الوصول إليه.

</div>

Copyright (c) 2026 ReelFinch Project
