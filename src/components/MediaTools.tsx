import { useMemo } from "react";
import {
  IconAlert,
  IconChapters,
  IconDownload,
  IconScissors,
  IconSliders,
  IconSubtitles,
} from "./Icons";
import type { LocaleStrings } from "../i18n";
import type {
  ChapterInfo,
  ConflictPolicy,
  MediaPreview,
  PostQueueAction,
  SponsorBlockMode,
  SubsMode,
} from "../types";

export type MediaToolTab = "none" | "trim" | "chapters" | "tracks" | "options";

const SB_CATEGORIES = ["sponsor", "intro", "outro", "selfpromo", "interaction"] as const;

export function formatHms(secs: number): string {
  const safe = Math.max(0, Math.round(secs));
  const h = Math.floor(safe / 3600);
  const m = Math.floor((safe % 3600) / 60);
  const s = safe % 60;
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

export function parseHms(raw: string): number | null {
  const t = raw.trim();
  if (!t || t.startsWith("-")) return null;
  const parts = t.split(":");
  if (parts.length === 1) {
    const v = Number(parts[0]);
    return Number.isFinite(v) && v >= 0 ? v : null;
  }
  if (parts.length === 2) {
    const m = Number(parts[0]);
    const sec = Number(parts[1]);
    if (!Number.isInteger(m) || m < 0 || !Number.isFinite(sec) || sec < 0 || sec >= 60) return null;
    return m * 60 + sec;
  }
  if (parts.length === 3) {
    const h = Number(parts[0]);
    const m = Number(parts[1]);
    const sec = Number(parts[2]);
    if (!Number.isInteger(h) || h < 0 || !Number.isInteger(m) || m < 0 || m >= 60 || !Number.isFinite(sec) || sec < 0 || sec >= 60) return null;
    return h * 3600 + m * 60 + sec;
  }
  return null;
}

interface Props {
  s: LocaleStrings;
  preview: MediaPreview | null;
  activeTab: MediaToolTab;
  onTabChange: (tab: MediaToolTab) => void;
  // Trim
  trimEnabled: boolean;
  trimStartText: string;
  trimEndText: string;
  onTrimStartChange: (v: string) => void;
  onTrimEndChange: (v: string) => void;
  onClearTrim: () => void;
  // Chapters
  selectedChapterIds: number[];
  onToggleChapter: (idx: number) => void;
  onSelectAllChapters: () => void;
  onClearChapters: () => void;
  onEnqueueChapters: (chapters: ChapterInfo[]) => void;
  // Tracks
  audioFormatId: string;
  onAudioFormatIdChange: (v: string) => void;
  subsMode: SubsMode;
  onSubsModeChange: (v: SubsMode) => void;
  subsLangsText: string;
  onSubsLangsTextChange: (v: string) => void;
  subsAuto: boolean;
  onSubsAutoChange: (v: boolean) => void;
  // Options
  conflictPolicy: ConflictPolicy;
  onConflictPolicyChange: (v: ConflictPolicy) => void;
  filenameTemplate: string;
  onFilenameTemplateChange: (v: string) => void;
  postQueueAction: PostQueueAction;
  onPostQueueActionChange: (v: PostQueueAction) => void;
  useArchive: boolean;
  onUseArchiveChange: (v: boolean) => void;
  sponsorMode: SponsorBlockMode;
  onSponsorModeChange: (v: SponsorBlockMode) => void;
  sponsorCats: string[];
  onToggleSponsorCat: (cat: string) => void;
  embedMetadata: boolean;
  onEmbedMetadataChange: (v: boolean) => void;
  embedChapters: boolean;
  onEmbedChaptersChange: (v: boolean) => void;
  embedThumbnail: boolean;
  onEmbedThumbnailChange: (v: boolean) => void;
}

export function MediaTools({
  s,
  preview,
  activeTab,
  onTabChange,
  trimStartText,
  trimEndText,
  onTrimStartChange,
  onTrimEndChange,
  onClearTrim,
  selectedChapterIds,
  onToggleChapter,
  onSelectAllChapters,
  onClearChapters,
  onEnqueueChapters,
  audioFormatId,
  onAudioFormatIdChange,
  subsMode,
  onSubsModeChange,
  subsLangsText,
  onSubsLangsTextChange,
  subsAuto,
  onSubsAutoChange,
  conflictPolicy,
  onConflictPolicyChange,
  filenameTemplate,
  onFilenameTemplateChange,
  postQueueAction,
  onPostQueueActionChange,
  useArchive,
  onUseArchiveChange,
  sponsorMode,
  onSponsorModeChange,
  sponsorCats,
  onToggleSponsorCat,
  embedMetadata,
  onEmbedMetadataChange,
  embedChapters,
  onEmbedChaptersChange,
  embedThumbnail,
  onEmbedThumbnailChange,
}: Props) {
  const maxDur = preview?.duration_secs && preview.duration_secs > 0 ? preview.duration_secs : 600;
  const startVal = parseHms(trimStartText) ?? 0;
  const endVal = parseHms(trimEndText) ?? maxDur;
  const trimInvalid = useMemo(() => {
    if (!trimStartText.trim() && !trimEndText.trim()) return false;
    const st = parseHms(trimStartText);
    const en = parseHms(trimEndText);
    if (st === null || en === null) return true;
    if (st < 0 || st >= en) return true;
    if (preview?.duration_secs && en > preview.duration_secs + 0.5) return true;
    return false;
  }, [preview?.duration_secs, trimEndText, trimStartText]);

  const clampedStartPct = Math.min(100, Math.max(0, (startVal / maxDur) * 100));
  const clampedEndPct = Math.min(100, Math.max(clampedStartPct, (endVal / maxDur) * 100));
  const chapters = preview?.chapters ?? [];
  const chosenChapters = chapters.filter((c) => selectedChapterIds.includes(c.index));

  const toggleTab = (tab: MediaToolTab) => onTabChange(activeTab === tab ? "none" : tab);

  return (
    <div className="stack-sm">
      <div className="tool-tabs" role="tablist" aria-label={s.toolTabOptions}>
        {(
          [
            ["trim", s.toolTabTrim, <IconScissors key="sc" />],
            ["chapters", chapters.length > 0 ? `${s.toolTabChapters} (${chapters.length})` : s.toolTabChapters, <IconChapters key="ch" />],
            ["tracks", s.toolTabTracks, <IconSubtitles key="sb" />],
            ["options", s.toolTabOptions, <IconSliders key="op" />],
          ] as [MediaToolTab, string, React.ReactNode][]
        ).map(([key, label, icon]) => (
          <button
            key={key}
            type="button"
            id={`tool-tab-${key}`}
            role="tab"
            aria-selected={activeTab === key}
            className={`chip-btn ${activeTab === key ? "active" : ""}`}
            onClick={() => toggleTab(key)}
          >
            {icon}
            <span>{label}</span>
          </button>
        ))}
      </div>

      {/* Visual Timeline Trim */}
      {activeTab === "trim" && (
        <div className="tool-panel" id="panel-trim" role="tabpanel">
          <div className="card-header" style={{ marginBlockEnd: 0 }}>
            <strong style={{ fontSize: 13 }}>{s.trimTitle}</strong>
            <button type="button" id="btn-trim-clear" className="btn" onClick={onClearTrim}>
              {s.trimClear}
            </button>
          </div>
          {preview?.is_live ? (
            <div className="notice warn">
              <IconAlert />
              <span>{s.trimLiveDisabled}</span>
            </div>
          ) : (
            <>
              <div className="timeline-wrap" dir="ltr">
                <div className="timeline-track">
                  <div
                    className="timeline-range"
                    style={{ left: `${clampedStartPct}%`, width: `${Math.max(0, clampedEndPct - clampedStartPct)}%` }}
                  />
                </div>
                <input
                  id="trim-slider-start"
                  type="range"
                  className="timeline-input"
                  min={0}
                  max={Math.floor(maxDur)}
                  step={1}
                  value={Math.min(Math.floor(maxDur), Math.max(0, Math.round(startVal)))}
                  aria-label={s.trimStartLabel}
                  aria-valuemin={0}
                  aria-valuemax={Math.floor(maxDur)}
                  aria-valuenow={Math.round(startVal)}
                  onChange={(e) => {
                    const v = Number(e.target.value);
                    if (v < endVal) onTrimStartChange(formatHms(v));
                  }}
                />
                <input
                  id="trim-slider-end"
                  type="range"
                  className="timeline-input"
                  min={0}
                  max={Math.floor(maxDur)}
                  step={1}
                  value={Math.min(Math.floor(maxDur), Math.max(0, Math.round(endVal)))}
                  aria-label={s.trimEndLabel}
                  aria-valuemin={0}
                  aria-valuemax={Math.floor(maxDur)}
                  aria-valuenow={Math.round(endVal)}
                  onChange={(e) => {
                    const v = Number(e.target.value);
                    if (v > startVal) onTrimEndChange(formatHms(v));
                  }}
                />
              </div>
              <div className="timeline-ticks" dir="ltr">
                <span>00:00:00</span>
                <span>{formatHms(maxDur / 2)}</span>
                <span>{formatHms(maxDur)}</span>
              </div>
              <div className="form-grid">
                <div className="field">
                  <label htmlFor="trim-start-input">{s.trimStartLabel}</label>
                  <input
                    id="trim-start-input"
                    type="text"
                    className="mono num"
                    placeholder="00:00:00"
                    value={trimStartText}
                    onChange={(e) => onTrimStartChange(e.target.value)}
                  />
                </div>
                <div className="field">
                  <label htmlFor="trim-end-input">{s.trimEndLabel}</label>
                  <input
                    id="trim-end-input"
                    type="text"
                    className="mono num"
                    placeholder={formatHms(maxDur)}
                    value={trimEndText}
                    onChange={(e) => onTrimEndChange(e.target.value)}
                  />
                </div>
                <div className="field">
                  <label>{s.trimDurationLabel}</label>
                  <div className="card-subtle mono num" style={{ padding: "10px 12px", fontSize: 13 }}>
                    {!trimInvalid && endVal > startVal ? formatHms(endVal - startVal) : s.unitUnknown}
                  </div>
                </div>
              </div>
              {trimInvalid && (
                <div className="notice err" id="trim-error">
                  <IconAlert />
                  <span>{s.trimInvalidRange}</span>
                </div>
              )}
            </>
          )}
        </div>
      )}

      {/* Non-Contiguous Chapters Picker */}
      {activeTab === "chapters" && (
        <div className="tool-panel" id="panel-chapters" role="tabpanel">
          <div className="card-header" style={{ marginBlockEnd: 0 }}>
            <strong style={{ fontSize: 13 }}>{s.chaptersTitle}</strong>
            {chapters.length > 0 && (
              <div className="actions-row">
                <button type="button" id="btn-ch-all" className="btn" onClick={onSelectAllChapters}>
                  {s.chaptersSelectAll}
                </button>
                <button type="button" id="btn-ch-clear" className="btn" onClick={onClearChapters}>
                  {s.chaptersClearAll}
                </button>
              </div>
            )}
          </div>
          {chapters.length === 0 ? (
            <div className="notice warn" id="chapters-empty">
              <IconAlert />
              <span style={{ flex: 1 }}>{s.chaptersNoneTitle}</span>
              <button
                type="button"
                id="btn-ch-open-trim"
                className="btn"
                onClick={() => onTabChange("trim")}
              >
                <IconScissors />
                <span>{s.chaptersOpenTrimFallback}</span>
              </button>
            </div>
          ) : (
            <>
              <div className="chapter-list">
                {chapters.map((ch) => {
                  const checked = selectedChapterIds.includes(ch.index);
                  return (
                    <label key={ch.index} className="chapter-row">
                      <input
                        type="checkbox"
                        data-chapter-index={ch.index}
                        checked={checked}
                        onChange={() => onToggleChapter(ch.index)}
                      />
                      <span className="chapter-idx">{String(ch.index).padStart(2, "0")}</span>
                      <span className="chapter-title">{ch.title}</span>
                      <span className="chapter-time num" dir="ltr">
                        {formatHms(ch.start_time)} - {formatHms(ch.end_time)}
                      </span>
                    </label>
                  );
                })}
              </div>
              <div className="cta-bar">
                <span className="meta-row num">
                  {s.chaptersSelectedCount}: <strong>{chosenChapters.length}</strong> / {chapters.length}
                </span>
                <button
                  type="button"
                  id="btn-enqueue-chapters"
                  className="btn btn-cta"
                  disabled={chosenChapters.length === 0}
                  onClick={() => onEnqueueChapters(chosenChapters)}
                >
                  <IconDownload />
                  <span>
                    {s.chaptersEnqueueBtn} ({chosenChapters.length})
                  </span>
                </button>
              </div>
            </>
          )}
        </div>
      )}

      {/* Audio & Subtitle Tracks */}
      {activeTab === "tracks" && (
        <div className="tool-panel" id="panel-tracks" role="tabpanel">
          <div className="form-grid">
            <div className="field">
              <label htmlFor="audio-track-select">{s.tracksAudioLabel}</label>
              <select
                id="audio-track-select"
                value={audioFormatId}
                onChange={(e) => onAudioFormatIdChange(e.target.value)}
              >
                <option value="">{s.tracksAudioDefault}</option>
                {(preview?.audio_tracks ?? []).map((t) => (
                  <option key={t.format_id} value={t.format_id}>
                    {t.label} [{t.language}]
                  </option>
                ))}
              </select>
            </div>
            <div className="field">
              <label htmlFor="subs-mode-select">{s.tracksSubsModeLabel}</label>
              <select
                id="subs-mode-select"
                value={subsMode}
                onChange={(e) => onSubsModeChange(e.target.value as SubsMode)}
              >
                <option value="off">{s.tracksSubsOff}</option>
                <option value="embed">{s.tracksSubsEmbed}</option>
                <option value="srt">{s.tracksSubsSrt}</option>
              </select>
            </div>
            <div className="field">
              <label htmlFor="subs-langs-input">{s.tracksSubsLangsLabel}</label>
              <input
                id="subs-langs-input"
                type="text"
                className="mono"
                placeholder="ar,en"
                value={subsLangsText}
                onChange={(e) => onSubsLangsTextChange(e.target.value)}
              />
            </div>
          </div>
          {preview && preview.subtitle_tracks.length > 0 && (
            <div className="folder-chips">
              {preview.subtitle_tracks.slice(0, 12).map((sub) => {
                const active = subsLangsText
                  .split(",")
                  .map((x) => x.trim().toLowerCase())
                  .includes(sub.language.toLowerCase());
                return (
                  <button
                    key={`${sub.language}-${sub.is_auto}`}
                    type="button"
                    className={`chip-btn ${active ? "active" : ""}`}
                    onClick={() => {
                      const list = subsLangsText
                        .split(",")
                        .map((x) => x.trim().toLowerCase())
                        .filter(Boolean);
                      const next = active
                        ? list.filter((x) => x !== sub.language.toLowerCase())
                        : [...list, sub.language.toLowerCase()];
                      onSubsLangsTextChange(next.join(","));
                    }}
                  >
                    <span>{sub.label}</span>
                  </button>
                );
              })}
            </div>
          )}
          <label className="checkbox-hit">
            <input
              id="chk-subs-auto"
              type="checkbox"
              checked={subsAuto}
              onChange={(e) => onSubsAutoChange(e.target.checked)}
            />
            <span>{s.tracksSubsAutoLabel}</span>
          </label>
          {preview && !preview.preferred_audio_available && preview.preferred_audio_fallback_notice && (
            <div className="notice warn notice-compact" id="audio-fallback-notice">
              <IconAlert size={14} />
              <span>{s.previewAudioFallbackPrefix}</span>
            </div>
          )}
          {preview && preview.preferred_subs_missing.length > 0 && (
            <div className="notice warn" id="subs-missing-notice">
              <IconAlert />
              <span>
                {s.previewSubsMissingPrefix} <strong className="mono">{preview.preferred_subs_missing.join(", ")}</strong>
              </span>
            </div>
          )}
        </div>
      )}

      {/* Advanced Options + SponsorBlock + Metadata/Chapters/Thumbnail */}
      {activeTab === "options" && (
        <div className="tool-panel" id="panel-options" role="tabpanel">
          <div className="form-grid">
            <div className="field">
              <label htmlFor="conflict-select">{s.conflictLabel}</label>
              <select
                id="conflict-select"
                value={conflictPolicy}
                onChange={(e) => onConflictPolicyChange(e.target.value as ConflictPolicy)}
              >
                <option value="rename">{s.conflictRename}</option>
                <option value="skip">{s.conflictSkip}</option>
                <option value="overwrite">{s.conflictOverwrite}</option>
                <option value="ask">{s.conflictAsk}</option>
              </select>
            </div>
            <div className="field">
              <label htmlFor="template-input">{s.filenameTemplateLabel}</label>
              <input
                id="template-input"
                type="text"
                className="mono"
                value={filenameTemplate}
                onChange={(e) => onFilenameTemplateChange(e.target.value)}
              />
            </div>
            <div className="field">
              <label htmlFor="adv-power-select">{s.postQueueActionLabel}</label>
              <select
                id="adv-power-select"
                value={postQueueAction}
                onChange={(e) => onPostQueueActionChange(e.target.value as PostQueueAction)}
              >
                <option value="none">{s.powerNone}</option>
                <option value="exit">{s.powerExit}</option>
                <option value="sleep">{s.powerSleep}</option>
                <option value="shutdown">{s.powerShutdown}</option>
              </select>
            </div>
            <div className="field">
              <label htmlFor="sb-mode-select">{s.sponsorBlockLabel}</label>
              <select
                id="sb-mode-select"
                value={sponsorMode}
                onChange={(e) => onSponsorModeChange(e.target.value as SponsorBlockMode)}
              >
                <option value="off">{s.sponsorOff}</option>
                <option value="mark">{s.sponsorMark}</option>
                <option value="remove">{s.sponsorRemove}</option>
              </select>
            </div>
          </div>
          {sponsorMode !== "off" && (
            <div className="actions-row" role="group" aria-label={s.sponsorCategoriesLabel}>
              {SB_CATEGORIES.map((cat) => {
                const active = sponsorCats.includes(cat);
                return (
                  <button
                    key={cat}
                    type="button"
                    className={`chip-btn ${active ? "active" : ""}`}
                    aria-pressed={active}
                    onClick={() => onToggleSponsorCat(cat)}
                  >
                    <span>{cat}</span>
                  </button>
                );
              })}
            </div>
          )}
          <div className="actions-row">
            <label className="checkbox-hit">
              <input
                id="use-archive-chk"
                type="checkbox"
                checked={useArchive}
                onChange={(e) => onUseArchiveChange(e.target.checked)}
              />
              <span>{s.useArchiveLabel}</span>
            </label>
            <label className="checkbox-hit">
              <input
                id="chk-embed-metadata"
                type="checkbox"
                checked={embedMetadata}
                onChange={(e) => onEmbedMetadataChange(e.target.checked)}
              />
              <span>{s.embedMetadataLabel}</span>
            </label>
            <label className="checkbox-hit">
              <input
                id="chk-embed-chapters"
                type="checkbox"
                checked={embedChapters}
                onChange={(e) => onEmbedChaptersChange(e.target.checked)}
              />
              <span>{s.embedChaptersLabel}</span>
            </label>
            <label className="checkbox-hit">
              <input
                id="chk-embed-thumbnail"
                type="checkbox"
                checked={embedThumbnail}
                onChange={(e) => onEmbedThumbnailChange(e.target.checked)}
              />
              <span>{s.embedThumbnailLabel}</span>
            </label>
          </div>
        </div>
      )}
    </div>
  );
}
