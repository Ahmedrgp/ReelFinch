import { useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { IconAlert, IconClock, IconDownload, IconSearch, IconVideo } from "./Icons";
import { FinchError, FinchIdle, FinchPreview } from "./Illustrations";
import { formatHms } from "./MediaTools";
import { isRtl, type LocaleStrings } from "../i18n";
import type { Language, SearchResponse, SearchResultItem } from "../types";

interface Props {
  s: LocaleStrings;
  lang: Language;
  onPreviewResult: (url: string) => void;
  onQuickAdd: (url: string) => void;
}

export function SearchView({ s, lang, onPreviewResult, onQuickAdd }: Props) {
  const [query, setQuery] = useState("");
  const [scope, setScope] = useState<"videos" | "channels">("videos");
  const [loading, setLoading] = useState(false);
  const [results, setResults] = useState<SearchResultItem[] | null>(null);
  const [errState, setErrState] = useState<{ code: string; message: string } | null>(null);
  const reqSeq = useRef(0);

  const runSearch = async (overrideScope?: "videos" | "channels") => {
    const q = query.trim();
    if (!q) return;
    const sc = overrideScope ?? scope;
    const mySeq = ++reqSeq.current;
    setLoading(true);
    setErrState(null);
    try {
      const resp = await invoke<SearchResponse>("search_youtube", {
        query: q,
        scope: sc,
        limit: 12,
      });
      if (reqSeq.current !== mySeq) return;
      setResults(resp.items);
    } catch (err) {
      if (reqSeq.current !== mySeq) return;
      const obj = err && typeof err === "object" ? (err as { code?: string; message?: string }) : {};
      const code = obj.code ?? "search_unavailable";
      const message = obj.message ?? String(err);
      if (code === "search_cancelled") return;
      setErrState({ code, message });
      setResults(null);
    } finally {
      if (reqSeq.current === mySeq) setLoading(false);
    }
  };

  const scopeIdx = scope === "videos" ? 0 : 1;

  return (
    <>
      <header className="view-header">
        <div>
          <h1 className="view-title">{s.searchTitle}</h1>
          <p className="view-lead">{s.searchLead}</p>
        </div>
      </header>

      <section className="card stack">
        <form
          className="input-row"
          onSubmit={(e) => {
            e.preventDefault();
            void runSearch();
          }}
        >
          <div className="search-wrap">
            <span className="search-icon"><IconSearch /></span>
            <input
              id="search-query-input"
              type="text"
              aria-label={s.searchPlaceholder}
              placeholder={s.searchPlaceholder}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
          </div>
          <div className="seg-control" style={{ minWidth: 180 }} role="group" aria-label={s.searchTitle}>
            <div
              className="seg-pill"
              aria-hidden="true"
              style={{
                width: "calc((100% - 8px) / 2)",
                transform: `translateX(${(isRtl(lang) ? -scopeIdx : scopeIdx) * 100}%)`,
              }}
            />
            <button
              type="button"
              id="search-scope-videos"
              aria-pressed={scope === "videos"}
              className={`seg-btn ${scope === "videos" ? "active" : ""}`}
              onClick={() => {
                setScope("videos");
                if (query.trim()) void runSearch("videos");
              }}
            >
              {s.searchScopeVideos}
            </button>
            <button
              type="button"
              id="search-scope-channels"
              aria-pressed={scope === "channels"}
              className={`seg-btn ${scope === "channels" ? "active" : ""}`}
              onClick={() => {
                setScope("channels");
                if (query.trim()) void runSearch("channels");
              }}
            >
              {s.searchScopeChannels}
            </button>
          </div>
          <button type="submit" id="btn-search-submit" className="btn btn-cta" disabled={!query.trim()}>
            <IconSearch />
            <span>{s.searchSubmitBtn}</span>
          </button>
        </form>

        {loading && (
          <div className="search-grid" id="search-skeleton" aria-busy="true">
            {[1, 2, 3].map((k) => (
              <div key={k} className="search-card">
                <div className="search-thumb skeleton-block" />
                <div className="skeleton-block" style={{ height: 18, width: "80%" }} />
                <div className="skeleton-block" style={{ height: 14, width: "55%" }} />
              </div>
            ))}
          </div>
        )}

        {!loading && errState && (
          <div className="card-subtle empty-state" id="search-error-card">
            <FinchError size={120} />
            <h3>
              {errState.code === "search_rate_limited"
                ? s.searchRateLimitedTitle
                : s.searchErrorTitle}
            </h3>
            <p>{errState.message}</p>
            <div className="notice info">
              <IconAlert />
              <span>{s.searchOutageNote}</span>
            </div>
            <button type="button" id="btn-search-retry" className="btn" onClick={() => void runSearch()}>
              {s.searchRetryBtn}
            </button>
          </div>
        )}

        {!loading && !errState && results === null && (
          <div className="empty-state">
            <FinchIdle size={140} />
            <p>{s.searchLead}</p>
          </div>
        )}

        {!loading && !errState && results !== null && results.length === 0 && (
          <div className="empty-state" id="search-empty-card">
            <FinchIdle size={140} />
            <h3>{s.searchEmptyTitle}</h3>
            <p>{s.searchEmptyBody}</p>
          </div>
        )}

        {!loading && !errState && results !== null && results.length > 0 && (
          <div className="search-grid" id="search-results">
            {results.map((item) => (
              <article key={item.id} className="search-card" data-result-id={item.id}>
                <div className="search-thumb">
                  {item.thumbnail_url ? (
                    <img src={item.thumbnail_url} alt={item.title} />
                  ) : (
                    <FinchPreview size={112} />
                  )}
                </div>
                <div className="stack-sm" style={{ flex: 1 }}>
                  <strong style={{ fontSize: 14, wordBreak: "break-word" }}>{item.title}</strong>
                  <div className="meta-row">
                    {item.channel && <span>{item.channel}</span>}
                    {item.duration_secs ? (
                      <span className="num">
                        <IconClock size={12} style={{ verticalAlign: "-2px", marginInlineEnd: 4 }} />
                        {formatHms(item.duration_secs)}
                      </span>
                    ) : null}
                    {item.video_count !== null && item.video_count !== undefined && (
                      <span className="badge queued num">
                        {item.video_count} {s.searchVideosCount}
                      </span>
                    )}
                  </div>
                </div>
                <div className="actions-row">
                  <button
                    type="button"
                    className="btn btn-preview-result"
                    onClick={() => onPreviewResult(item.url)}
                  >
                    <IconVideo />
                    <span>{s.searchPreviewBtn}</span>
                  </button>
                  <button
                    type="button"
                    className="btn btn-quick-add"
                    onClick={() => onQuickAdd(item.url)}
                  >
                    <IconDownload />
                    <span>{s.searchQuickAddBtn}</span>
                  </button>
                </div>
              </article>
            ))}
          </div>
        )}
      </section>
    </>
  );
}
