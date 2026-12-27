import { useMemo, useState } from "react";
import { IconAlert, IconDownload, IconSearch } from "./Icons";
import { formatHms } from "./MediaTools";
import type { LocaleStrings } from "../i18n";
import type { PlaylistInfo } from "../types";

interface Props {
  s: LocaleStrings;
  playlist: PlaylistInfo;
  createSubfolderDefault: boolean;
  numberFilesDefault: boolean;
  onClose: () => void;
  onConfirm: (payload: {
    selectedIndices: number[];
    createSubfolder: boolean;
    numberFiles: boolean;
  }) => void;
  modalRef: React.RefObject<HTMLDivElement | null>;
}

function parseClientRange(raw: string, maxLen: number): number[] | string {
  const trimmed = raw.trim();
  if (!trimmed) return [];
  const out = new Set<number>();
  for (const part of trimmed.split(",")) {
    const tok = part.trim();
    if (!tok) continue;
    if (tok.includes("-")) {
      const segs = tok.split("-");
      if (segs.length !== 2) return `Invalid range: ${tok}`;
      const a = Number(segs[0].trim());
      const b = Number(segs[1].trim());
      if (!Number.isInteger(a) || !Number.isInteger(b) || a < 1 || b < 1 || a > b || b > maxLen) {
        return `Invalid range: ${tok} (1..${maxLen})`;
      }
      for (let i = a; i <= b; i++) out.add(i);
    } else {
      const idx = Number(tok);
      if (!Number.isInteger(idx) || idx < 1 || idx > maxLen) {
        return `Out of range: ${tok} (1..${maxLen})`;
      }
      out.add(idx);
    }
  }
  return Array.from(out).sort((x, y) => x - y);
}

export function PlaylistPickerModal({
  s,
  playlist,
  createSubfolderDefault,
  numberFilesDefault,
  onClose,
  onConfirm,
  modalRef,
}: Props) {
  const [filterText, setFilterText] = useState("");
  const [rangeText, setRangeText] = useState("");
  const [rangeErr, setRangeErr] = useState<string | null>(null);
  const [latestN, setLatestN] = useState(5);
  const [selected, setSelected] = useState<number[]>(() => playlist.entries.map((e) => e.index));
  const [createSubfolder, setCreateSubfolder] = useState(createSubfolderDefault);
  const [numberFiles, setNumberFiles] = useState(numberFilesDefault);

  const visibleEntries = useMemo(() => {
    const q = filterText.trim().toLowerCase();
    if (!q) return playlist.entries;
    return playlist.entries.filter(
      (e) => e.title.toLowerCase().includes(q) || String(e.index).includes(q)
    );
  }, [filterText, playlist.entries]);

  const applyRange = () => {
    const parsed = parseClientRange(rangeText, playlist.entries.length);
    if (typeof parsed === "string") {
      setRangeErr(parsed);
      return;
    }
    setRangeErr(null);
    setSelected(parsed);
  };

  const applyLatest = () => {
    const n = Math.max(1, Math.min(playlist.entries.length, latestN));
    setRangeErr(null);
    setSelected(playlist.entries.slice(0, n).map((e) => e.index));
  };

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-labelledby="playlist-modal-title">
      <div className="modal-dialog modal-wide" ref={modalRef} id="playlist-modal">
        <div className="card-header" style={{ marginBlockEnd: 0 }}>
          <h2 id="playlist-modal-title">{s.playlistModalTitle}</h2>
          <span className="badge num">
            {playlist.title} ({playlist.entries.length})
          </span>
        </div>

        <div className="search-wrap">
          <span className="search-icon"><IconSearch /></span>
          <input
            id="playlist-search"
            type="text"
            aria-label={s.playlistSearchPlaceholder}
            placeholder={s.playlistSearchPlaceholder}
            value={filterText}
            onChange={(e) => setFilterText(e.target.value)}
          />
        </div>

        <div className="form-grid">
          <div className="field">
            <label htmlFor="playlist-range-input">{s.playlistRangeLabel}</label>
            <div className="input-row input-row-nowrap">
              <input
                id="playlist-range-input"
                type="text"
                className="mono"
                placeholder={s.playlistRangePlaceholder}
                value={rangeText}
                onChange={(e) => setRangeText(e.target.value)}
              />
              <button type="button" id="btn-playlist-apply-range" className="btn" onClick={applyRange}>
                {s.playlistApplyRange}
              </button>
            </div>
          </div>
          <div className="field">
            <label htmlFor="playlist-latest-input">{s.playlistLatestNLabel}</label>
            <div className="input-row input-row-nowrap">
              <input
                id="playlist-latest-input"
                type="number"
                min={1}
                max={playlist.entries.length}
                value={latestN}
                onChange={(e) => setLatestN(Number(e.target.value) || 1)}
              />
              <button type="button" id="btn-playlist-apply-latest" className="btn" onClick={applyLatest}>
                {s.playlistApplyLatest}
              </button>
            </div>
          </div>
        </div>

        {rangeErr && (
          <div className="notice err" id="playlist-range-error">
            <IconAlert />
            <span>{rangeErr}</span>
          </div>
        )}

        <div className="actions-row">
          <button
            type="button"
            className="btn"
            onClick={() => setSelected(visibleEntries.map((e) => e.index))}
          >
            {s.chaptersSelectAll}
          </button>
          <button type="button" className="btn" onClick={() => setSelected([])}>
            {s.chaptersClearAll}
          </button>
          <label className="checkbox-hit">
            <input
              id="chk-playlist-subfolder"
              type="checkbox"
              checked={createSubfolder}
              onChange={(e) => setCreateSubfolder(e.target.checked)}
            />
            <span>{s.playlistSubfolderLabel}</span>
          </label>
          <label className="checkbox-hit">
            <input
              id="chk-playlist-number"
              type="checkbox"
              checked={numberFiles}
              onChange={(e) => setNumberFiles(e.target.checked)}
            />
            <span>{s.playlistNumberFilesLabel}</span>
          </label>
        </div>

        <div className="playlist-list">
          {visibleEntries.map((entry) => {
            const isChecked = selected.includes(entry.index);
            return (
              <label key={entry.index} className="chapter-row">
                <input
                  type="checkbox"
                  checked={isChecked}
                  onChange={() =>
                    setSelected((prev) =>
                      isChecked ? prev.filter((x) => x !== entry.index) : [...prev, entry.index].sort((a, b) => a - b)
                    )
                  }
                />
                <span className="chapter-idx">{String(entry.index).padStart(2, "0")}</span>
                <span className="chapter-title">{entry.title}</span>
                <span className="chapter-time num" dir="ltr">
                  {entry.duration_secs ? formatHms(entry.duration_secs) : s.unitUnknown}
                </span>
              </label>
            );
          })}
        </div>

        <div className="cta-bar">
          <button type="button" id="btn-playlist-cancel" className="btn" onClick={onClose}>
            {s.deleteModalCancel}
          </button>
          <button
            type="button"
            id="btn-playlist-enqueue"
            className="btn btn-cta"
            disabled={selected.length === 0}
            onClick={() =>
              onConfirm({
                selectedIndices: selected,
                createSubfolder,
                numberFiles,
              })
            }
          >
            <IconDownload />
            <span>
              {s.playlistEnqueueSelected} ({selected.length})
            </span>
          </button>
        </div>
      </div>
    </div>
  );
}
