import type { LocaleStrings } from "../i18n";
import type { SubtitleTrackOption } from "../types";

/** [code, native name, name shown in Arabic UI, name shown in English UI] */
const LANGUAGES: [string, string, string, string][] = [
  ["ar", "العربية", "Arabic", "Arabic"],
  ["en", "English", "الإنجليزية", ""],
  ["fr", "Français", "الفرنسية", "French"],
  ["de", "Deutsch", "الألمانية", "German"],
  ["es", "Español", "الإسبانية", "Spanish"],
  ["tr", "Türkçe", "التركية", "Turkish"],
  ["ru", "Русский", "الروسية", "Russian"],
  ["ja", "日本語", "اليابانية", "Japanese"],
  ["ko", "한국어", "الكورية", "Korean"],
  ["zh", "中文", "الصينية", "Chinese"],
  ["hi", "हिन्दी", "الهندية", "Hindi"],
];

const SUBTITLE_CODES = ["ar", "en", "fr", "de", "es", "tr", "ru", "ja", "ko", "zh"];
const MAX_TRACK_CHIPS = 12;

export function parseLangList(raw: string): string[] {
  const codes = raw
    .split(",")
    .map((x) => x.trim().toLowerCase())
    .filter(Boolean);
  return [...new Set(codes)];
}

function nativeName(code: string): string {
  const known = LANGUAGES.find(([c]) => c === code);
  if (known) return known[1];
  const base = LANGUAGES.find(([c]) => code.startsWith(`${c}-`));
  return base ? `${base[1]} (${code})` : code;
}

interface AudioLangSelectProps {
  s: LocaleStrings;
  inArabic: boolean;
  value: string;
  onChange: (code: string) => void;
}

export function AudioLangSelect({ s, inArabic, value, onChange }: AudioLangSelectProps) {
  const isCustom = value !== "" && !LANGUAGES.some(([code]) => code === value);
  return (
    <select id="pref-audio-select" value={value} onChange={(e) => onChange(e.target.value)}>
      <option value="">{s.prefAudioOriginal}</option>
      {isCustom && <option value={value}>{value}</option>}
      {LANGUAGES.map(([code, native, inAr, inEn]) => {
        const translated = inArabic ? inAr : inEn;
        return (
          <option key={code} value={code}>
            {translated ? `${native} (${translated})` : native}
          </option>
        );
      })}
    </select>
  );
}

/** The video's own tracks first (manual before automatic), or the common languages without a preview. */
export function subtitleChoices(tracks: SubtitleTrackOption[]): string[] {
  if (tracks.length === 0) return SUBTITLE_CODES;
  const unique = (list: SubtitleTrackOption[]) => [...new Set(list.map((t) => t.language.toLowerCase()))];
  const manual = unique(tracks.filter((t) => !t.is_auto));
  const auto = unique(tracks.filter((t) => t.is_auto)).filter((code) => !manual.includes(code));
  const isCommon = (code: string) => SUBTITLE_CODES.includes(code.split("-")[0]);
  return [...manual, ...auto.filter(isCommon), ...auto.filter((c) => !isCommon(c))].slice(0, MAX_TRACK_CHIPS);
}

interface SubtitleLangChipsProps {
  id: string;
  label: string;
  value: string;
  choices?: string[];
  onChange: (next: string) => void;
}

export function SubtitleLangChips({ id, label, value, choices = SUBTITLE_CODES, onChange }: SubtitleLangChipsProps) {
  const selected = parseLangList(value);
  // Codes saved earlier stay visible, so they can always be seen and turned off.
  const codes = [...choices, ...selected.filter((code) => !choices.includes(code))];
  return (
    <div className="folder-chips" id={id} role="group" aria-label={label}>
      {codes.map((code) => {
        const active = selected.includes(code);
        return (
          <button
            key={code}
            type="button"
            data-lang={code}
            aria-pressed={active}
            className={`chip-btn ${active ? "active" : ""}`}
            onClick={() =>
              onChange((active ? selected.filter((x) => x !== code) : [...selected, code]).join(","))
            }
          >
            <bdi>{nativeName(code)}</bdi>
          </button>
        );
      })}
    </div>
  );
}
