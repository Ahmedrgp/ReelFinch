import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  IconAlert,
  IconAutomation,
  IconCalendar,
  IconCheck,
  IconClock,
  IconClose,
  IconEdit,
  IconPlay,
  IconRefresh,
  IconTrash,
} from "./Icons";
import { FinchChannelsEmpty, FinchSchedulesEmpty } from "./Illustrations";
import { isRtl, type LocaleStrings } from "../i18n";
import type {
  ChannelCheckResult,
  ChannelSubscription,
  DownloadFormat,
  Language,
  MissedScheduleItem,
  ScheduleRecurrence,
  ScheduledDownload,
} from "../types";

export type AutomationTab = "channels" | "schedules";

interface Props {
  s: LocaleStrings;
  lang: Language;
  activeTab: AutomationTab;
  onTabChange: (tab: AutomationTab) => void;
  defaultDestDir: string;
  defaultQuality: string;
  subscriptions: ChannelSubscription[];
  schedules: ScheduledDownload[];
  missedSchedules: MissedScheduleItem[];
  onRefresh: () => Promise<void>;
  onToast: (kind: "ok" | "warn" | "err" | "info", text: string) => void;
}

function formatTs(ms: number | null, fallback: string, lang: Language): string {
  if (!ms || !Number.isFinite(ms)) return fallback;
  try {
    return new Date(ms).toLocaleString(lang === "ar" ? "ar-EG" : "en-US", {
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
    });
  } catch {
    return new Date(ms).toISOString();
  }
}

function defaultRunAtLocal(): string {
  const d = new Date(Date.now() + 3600_000);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function isoToLocalInput(iso: string): string {
  const dt = new Date(iso);
  if (Number.isNaN(dt.getTime())) return defaultRunAtLocal();
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${dt.getFullYear()}-${pad(dt.getMonth() + 1)}-${pad(dt.getDate())}T${pad(dt.getHours())}:${pad(dt.getMinutes())}`;
}

function extractErr(err: unknown): string {
  if (typeof err === "string") return err;
  if (err && typeof err === "object" && "message" in err) {
    return String((err as { message: string }).message);
  }
  return String(err);
}

function scheduleStatusText(s: LocaleStrings, status: string | null): string {
  switch (status) {
    case "waiting_network":
      return s.scheduleWaitingNetwork;
    case "enqueued_wake_catchup":
      return s.scheduleEnqueuedWake;
    case "enqueued":
      return s.scheduleEnqueuedOk;
    case "enqueued_from_review":
      return s.scheduleEnqueuedReview;
    case "missed_pending_review":
      return s.scheduleMissedPending;
    case "dismissed":
      return s.scheduleDismissed;
    default:
      return status ?? s.unitUnknown;
  }
}

export function AutomationView({
  s,
  lang,
  activeTab,
  onTabChange,
  defaultDestDir,
  defaultQuality,
  subscriptions,
  schedules,
  missedSchedules,
  onRefresh,
  onToast,
}: Props) {
  // Channel form state
  const [chUrl, setChUrl] = useState("");
  const [chTitle, setChTitle] = useState("");
  const [chInterval, setChInterval] = useState(60);
  const [chFormat, setChFormat] = useState<DownloadFormat>("mp4");
  const [chQuality, setChQuality] = useState(defaultQuality || "1080");
  const [chBusy, setChBusy] = useState(false);
  const [checkingId, setCheckingId] = useState<string | null>(null);

  // Schedule form state
  const [editingId, setEditingId] = useState<string | null>(null);
  const [schUrl, setSchUrl] = useState("");
  const [schTitle, setSchTitle] = useState("");
  const [schRunAt, setSchRunAt] = useState(defaultRunAtLocal);
  const [schRecurrence, setSchRecurrence] = useState<ScheduleRecurrence>("once");
  const [schFormat, setSchFormat] = useState<DownloadFormat>("mp4");
  const [schQuality, setSchQuality] = useState(defaultQuality || "1080");
  const [schBusy, setSchBusy] = useState(false);

  const tabIdx = activeTab === "channels" ? 0 : 1;

  const handleSubscribe = async () => {
    if (!chUrl.trim()) return;
    setChBusy(true);
    try {
      await invoke<ChannelSubscription>("add_subscription", {
        url: chUrl.trim(),
        title: chTitle.trim() || null,
        intervalMins: chInterval,
        quality: chFormat === "mp3" ? "mp3" : chQuality,
        format: chFormat,
        destDir: defaultDestDir,
      });
      setChUrl("");
      setChTitle("");
      await onRefresh();
      onToast("ok", s.channelSubscribedToast);
    } catch (err) {
      onToast("err", extractErr(err));
    } finally {
      setChBusy(false);
    }
  };

  const handleCheckChannel = async (id: string) => {
    setCheckingId(id);
    try {
      const res = await invoke<ChannelCheckResult>("check_subscription_now", { id });
      await onRefresh();
      if (res.error) {
        onToast("warn", res.error);
      } else {
        onToast("info", `${s.channelCheckedToast} (+${res.new_enqueued})`);
      }
    } catch (err) {
      onToast("err", extractErr(err));
    } finally {
      setCheckingId(null);
    }
  };

  const handleCheckAll = async () => {
    setChBusy(true);
    try {
      const res = await invoke<ChannelCheckResult[]>("check_all_subscriptions_now");
      await onRefresh();
      const added = res.reduce((acc, r) => acc + r.new_enqueued, 0);
      onToast("info", `${s.channelCheckedToast} (+${added})`);
    } catch (err) {
      onToast("err", extractErr(err));
    } finally {
      setChBusy(false);
    }
  };

  const handleSaveSchedule = async () => {
    if (!schUrl.trim() || !schRunAt.trim()) return;
    setSchBusy(true);
    try {
      if (editingId) {
        await invoke<ScheduledDownload>("update_schedule", {
          id: editingId,
          url: schUrl.trim(),
          title: schTitle.trim() || null,
          runAtIso: schRunAt.trim(),
          recurrence: schRecurrence,
          format: schFormat,
          quality: schFormat === "mp3" ? "mp3" : schQuality,
          destDir: defaultDestDir,
          enabled: true,
        });
        setEditingId(null);
        onToast("ok", s.scheduleUpdatedToast);
      } else {
        await invoke<ScheduledDownload>("add_schedule", {
          url: schUrl.trim(),
          title: schTitle.trim() || null,
          runAtIso: schRunAt.trim(),
          recurrence: schRecurrence,
          format: schFormat,
          quality: schFormat === "mp3" ? "mp3" : schQuality,
          destDir: defaultDestDir,
          enabled: true,
        });
        onToast("ok", s.scheduleAddedToast);
      }
      setSchUrl("");
      setSchTitle("");
      setSchRunAt(defaultRunAtLocal());
      setSchRecurrence("once");
      await onRefresh();
    } catch (err) {
      onToast("err", extractErr(err));
    } finally {
      setSchBusy(false);
    }
  };

  const handleResolveMissed = async (action: "run" | "dismiss", ids: string[]) => {
    try {
      await invoke("resolve_missed_schedules", { action, ids });
      await onRefresh();
    } catch (err) {
      onToast("err", extractErr(err));
    }
  };

  const startEditSchedule = (item: ScheduledDownload) => {
    setEditingId(item.id);
    setSchUrl(item.url);
    setSchTitle(item.title);
    setSchRunAt(isoToLocalInput(item.run_at_iso));
    setSchRecurrence(item.recurrence);
    setSchFormat(item.format);
    setSchQuality(item.quality || "1080");
  };

  return (
    <>
      <header className="view-header">
        <div>
          <h1 className="view-title">{s.automationTitle}</h1>
          <p className="view-lead">{s.automationLead}</p>
        </div>

        <div className="seg-control seg-wide seg-auto-tabs" role="tablist" aria-label={s.automationTitle}>
          <div
            className="seg-pill"
            aria-hidden="true"
            style={{
              width: "calc((100% - 8px) / 2)",
              transform: `translateX(${(isRtl(lang) ? -tabIdx : tabIdx) * 100}%)`,
            }}
          />
          <button
            type="button"
            id="tab-auto-channels"
            role="tab"
            aria-selected={activeTab === "channels"}
            className={`seg-btn ${activeTab === "channels" ? "active" : ""}`}
            onClick={() => onTabChange("channels")}
          >
            <IconAutomation size={15} />
            <span>{s.tabChannels}</span>
          </button>
          <button
            type="button"
            id="tab-auto-schedules"
            role="tab"
            aria-selected={activeTab === "schedules"}
            className={`seg-btn ${activeTab === "schedules" ? "active" : ""}`}
            onClick={() => onTabChange("schedules")}
          >
            <IconCalendar size={15} />
            <span>{s.tabSchedules}</span>
          </button>
        </div>
      </header>

      {/* Missed Schedules Review (surfaced after explicit Full Exit, never silently fired) */}
      {missedSchedules.length > 0 && (
        <section className="card missed-review-card stack" id="missed-schedules-review" aria-live="polite">
          <div className="card-header" style={{ marginBlockEnd: 0 }}>
            <div className="stack-sm">
              <h2 className="card-title">
                <IconAlert />
                <span>{s.missedBannerTitle} (<span className="num">{missedSchedules.length}</span>)</span>
              </h2>
              <p className="view-lead" style={{ margin: 0 }}>{s.missedBannerBody}</p>
            </div>
            <div className="actions-row">
              <button
                type="button"
                id="btn-missed-run-all"
                className="btn btn-cta"
                onClick={() => void handleResolveMissed("run", [])}
              >
                <IconPlay size={14} />
                <span>{s.missedRunAllBtn}</span>
              </button>
              <button
                type="button"
                id="btn-missed-dismiss-all"
                className="btn"
                onClick={() => void handleResolveMissed("dismiss", [])}
              >
                <IconClose size={14} />
                <span>{s.missedDismissAllBtn}</span>
              </button>
            </div>
          </div>

          <div className="stack-sm">
            {missedSchedules.map((m) => (
              <article key={m.slot_key} className="card-subtle missed-row" data-missed-id={m.schedule_id}>
                <div className="stack-sm" style={{ flex: 1, minWidth: 0 }}>
                  <strong style={{ fontSize: 14, wordBreak: "break-word" }}>{m.title}</strong>
                  <div className="meta-row">
                    <span className="num">
                      <IconClock size={12} style={{ verticalAlign: "-2px", marginInlineEnd: 4 }} />
                      {s.missedScheduledFor}: {formatTs(m.scheduled_for_ms, m.scheduled_for_iso, lang)}
                    </span>
                    <span className="badge">{m.format.toUpperCase()}</span>
                    <span className="mono path-line">{m.url}</span>
                  </div>
                </div>
                <div className="actions-row">
                  <button
                    type="button"
                    className="btn btn-missed-run"
                    onClick={() => void handleResolveMissed("run", [m.schedule_id])}
                  >
                    <IconPlay size={14} />
                    <span>{s.missedRunNowBtn}</span>
                  </button>
                  <button
                    type="button"
                    className="btn btn-missed-dismiss"
                    onClick={() => void handleResolveMissed("dismiss", [m.schedule_id])}
                  >
                    <IconClose size={14} />
                    <span>{s.missedDismissBtn}</span>
                  </button>
                </div>
              </article>
            ))}
          </div>
        </section>
      )}

      {/* ================= CHANNEL MONITORING PANEL ================= */}
      {activeTab === "channels" && (
        <section className="stack" id="channels-panel">
          <div className="card stack">
            <div className="form-grid">
              <div className="field">
                <label htmlFor="ch-url-input">{s.channelUrlLabel}</label>
                <input
                  id="ch-url-input"
                  type="url"
                  className="mono"
                  value={chUrl}
                  onChange={(e) => setChUrl(e.target.value)}
                  placeholder={s.channelUrlPlaceholder}
                />
              </div>
              <div className="field">
                <label htmlFor="ch-title-input">{s.channelTitleLabel}</label>
                <input
                  id="ch-title-input"
                  type="text"
                  value={chTitle}
                  onChange={(e) => setChTitle(e.target.value)}
                  placeholder={s.channelTitlePlaceholder}
                />
              </div>
            </div>

            <div className="form-grid">
              <div className="field">
                <label htmlFor="ch-interval-select">{s.channelIntervalLabel}</label>
                <select
                  id="ch-interval-select"
                  value={chInterval}
                  onChange={(e) => setChInterval(Number(e.target.value) || 60)}
                >
                  {[15, 30, 60, 180, 360, 1440].map((mins) => (
                    <option key={mins} value={mins}>
                      {mins} {s.minutesUnit}
                    </option>
                  ))}
                </select>
              </div>
              <div className="field">
                <label htmlFor="ch-format-select">{s.summaryEffectiveFormat}</label>
                <select
                  id="ch-format-select"
                  value={chFormat}
                  onChange={(e) => setChFormat(e.target.value as DownloadFormat)}
                >
                  <option value="mp4">{s.formatMp4}</option>
                  <option value="mp3">{s.formatMp3}</option>
                </select>
              </div>
              <div className="field">
                <label htmlFor="ch-quality-select">{s.defaultQualityLabel}</label>
                <select
                  id="ch-quality-select"
                  value={chQuality}
                  disabled={chFormat === "mp3"}
                  onChange={(e) => setChQuality(e.target.value)}
                >
                  <option value="best">{s.qualityBestLabel}</option>
                  <option value="2160">2160p</option>
                  <option value="1080">1080p</option>
                  <option value="720">720p</option>
                  <option value="480">480p</option>
                </select>
              </div>
            </div>

            <p className="settings-hint" style={{ margin: 0 }}>
              {s.channelBaselineHint}
            </p>

            <div className="actions-row" style={{ justifyContent: "space-between" }}>
              <button
                type="button"
                id="btn-check-all-channels"
                className="btn"
                disabled={chBusy || subscriptions.length === 0}
                onClick={() => void handleCheckAll()}
              >
                <IconRefresh />
                <span>{s.channelCheckAllBtn}</span>
              </button>
              <button
                type="button"
                id="btn-subscribe-channel"
                className="btn btn-cta"
                disabled={chBusy || !chUrl.trim()}
                onClick={() => void handleSubscribe()}
              >
                <IconAutomation size={16} />
                <span>{s.channelSubscribeBtn}</span>
              </button>
            </div>
          </div>

          {subscriptions.length === 0 ? (
            <div className="card empty-state" id="channels-empty">
              <FinchChannelsEmpty size={140} />
              <h3>{s.channelEmptyTitle}</h3>
              <p>{s.channelEmptyBody}</p>
            </div>
          ) : (
            <div className="stack" id="channels-list">
              {subscriptions.map((sub) => (
                <article key={sub.id} className="task-card" data-sub-id={sub.id}>
                  <div className="task-top">
                    <div className="task-title">{sub.title}</div>
                    <span className={`badge ${sub.enabled ? "finished" : "paused"}`}>
                      {sub.enabled ? s.channelStatusEnabled : s.channelStatusPaused}
                    </span>
                    <span className="badge num">
                      {s.channelBaselineBadge}: {sub.baseline_count}
                    </span>
                    <span className="badge queued num">
                      {s.channelNewCountBadge}: {sub.new_enqueued_total}
                    </span>
                  </div>

                  <div className="path-line mono">{sub.url}</div>

                  <div className="meta-row">
                    <span className="num">
                      <IconClock size={12} style={{ verticalAlign: "-2px", marginInlineEnd: 4 }} />
                      {s.channelLastChecked}: {formatTs(sub.last_checked_at_ms, s.channelNeverChecked, lang)}
                    </span>
                    <span className="num">
                      {s.channelNextCheck}: {formatTs(sub.next_check_at_ms, s.unitUnknown, lang)}
                    </span>
                    <span className="mono">{sub.format.toUpperCase()} / {sub.quality}</span>
                    <span className="num">{sub.interval_mins} {s.minutesUnit}</span>
                  </div>

                  {sub.last_error && (
                    <div className="notice err notice-compact">
                      <IconAlert size={14} />
                      <span>{sub.last_error}</span>
                    </div>
                  )}

                  <div className="lib-actions">
                    <label className="rf-switch-wrap">
                      <input
                        type="checkbox"
                        className="rf-switch-input"
                        checked={sub.enabled}
                        onChange={(e) => {
                          void invoke("toggle_subscription", { id: sub.id, enabled: e.target.checked })
                            .then(() => onRefresh())
                            .catch((err) => onToast("err", extractErr(err)));
                        }}
                      />
                      <span className="rf-switch-track" aria-hidden="true">
                        <span className="rf-switch-thumb" />
                      </span>
                      <span>{sub.enabled ? s.channelStatusEnabled : s.channelStatusPaused}</span>
                    </label>

                    <div className="actions-row">
                      <button
                        type="button"
                        className="btn btn-check-sub"
                        disabled={checkingId === sub.id}
                        onClick={() => void handleCheckChannel(sub.id)}
                      >
                        <IconRefresh />
                        <span>{s.channelCheckNowBtn}</span>
                      </button>
                      <button
                        type="button"
                        className="btn btn-danger btn-remove-sub"
                        onClick={() => {
                          void invoke("remove_subscription", { id: sub.id })
                            .then(() => onRefresh())
                            .catch((err) => onToast("err", extractErr(err)));
                        }}
                      >
                        <IconTrash />
                        <span>{s.channelUnsubscribeBtn}</span>
                      </button>
                    </div>
                  </div>
                </article>
              ))}
            </div>
          )}
        </section>
      )}

      {/* ================= DOWNLOAD SCHEDULER PANEL ================= */}
      {activeTab === "schedules" && (
        <section className="stack" id="schedules-panel">
          <div className="card stack">
            <div className="form-grid">
              <div className="field">
                <label htmlFor="sch-url-input">{s.scheduleUrlLabel}</label>
                <input
                  id="sch-url-input"
                  type="url"
                  className="mono"
                  value={schUrl}
                  onChange={(e) => setSchUrl(e.target.value)}
                  placeholder={s.urlPlaceholder}
                />
              </div>
              <div className="field">
                <label htmlFor="sch-title-input">{s.scheduleTitleLabel}</label>
                <input
                  id="sch-title-input"
                  type="text"
                  value={schTitle}
                  onChange={(e) => setSchTitle(e.target.value)}
                  placeholder={s.scheduleTitlePlaceholder}
                />
              </div>
            </div>

            <div className="form-grid-4">
              <div className="field">
                <label htmlFor="sch-runat-input">{s.scheduleRunAtLabel}</label>
                <input
                  id="sch-runat-input"
                  type="datetime-local"
                  className="mono num"
                  value={schRunAt}
                  onChange={(e) => setSchRunAt(e.target.value)}
                />
              </div>
              <div className="field">
                <label htmlFor="sch-recur-select">{s.scheduleRecurrenceLabel}</label>
                <select
                  id="sch-recur-select"
                  value={schRecurrence}
                  onChange={(e) => setSchRecurrence(e.target.value as ScheduleRecurrence)}
                >
                  <option value="once">{s.recurrenceOnce}</option>
                  <option value="daily">{s.recurrenceDaily}</option>
                  <option value="weekly">{s.recurrenceWeekly}</option>
                </select>
              </div>
              <div className="field">
                <label htmlFor="sch-format-select">{s.summaryEffectiveFormat}</label>
                <select
                  id="sch-format-select"
                  value={schFormat}
                  onChange={(e) => setSchFormat(e.target.value as DownloadFormat)}
                >
                  <option value="mp4">{s.formatMp4}</option>
                  <option value="mp3">{s.formatMp3}</option>
                </select>
              </div>
              <div className="field">
                <label htmlFor="sch-quality-select">{s.defaultQualityLabel}</label>
                <select
                  id="sch-quality-select"
                  value={schQuality}
                  disabled={schFormat === "mp3"}
                  onChange={(e) => setSchQuality(e.target.value)}
                >
                  <option value="best">{s.qualityBestLabel}</option>
                  <option value="1080">1080p</option>
                  <option value="720">720p</option>
                  <option value="480">480p</option>
                </select>
              </div>
            </div>

            <div className="actions-row" style={{ justifyContent: "flex-end" }}>
              {editingId && (
                <button
                  type="button"
                  id="btn-cancel-edit-schedule"
                  className="btn"
                  onClick={() => {
                    setEditingId(null);
                    setSchUrl("");
                    setSchTitle("");
                  }}
                >
                  {s.scheduleCancelEditBtn}
                </button>
              )}
              <button
                type="button"
                id="btn-add-schedule"
                className="btn btn-cta"
                disabled={schBusy || !schUrl.trim() || !schRunAt.trim()}
                onClick={() => void handleSaveSchedule()}
              >
                {editingId ? <IconCheck /> : <IconCalendar size={15} />}
                <span>{editingId ? s.scheduleSaveBtn : s.scheduleAddBtn}</span>
              </button>
            </div>
          </div>

          {schedules.length === 0 ? (
            <div className="card empty-state" id="schedules-empty">
              <FinchSchedulesEmpty size={140} />
              <h3>{s.scheduleEmptyTitle}</h3>
              <p>{s.scheduleEmptyBody}</p>
            </div>
          ) : (
            <div className="stack" id="schedules-list">
              {schedules.map((sch) => (
                <article key={sch.id} className="task-card" data-schedule-id={sch.id}>
                  <div className="task-top">
                    <div className="task-title">{sch.title}</div>
                    <span className={`badge ${sch.enabled ? "finished" : "paused"}`}>
                      {sch.enabled ? s.channelStatusEnabled : s.channelStatusPaused}
                    </span>
                    <span className="badge">
                      {sch.recurrence === "daily"
                        ? s.recurrenceDaily
                        : sch.recurrence === "weekly"
                        ? s.recurrenceWeekly
                        : s.recurrenceOnce}
                    </span>
                  </div>

                  <div className="path-line mono">{sch.url}</div>

                  <div className="meta-row">
                    <span className="num">
                      <IconClock size={12} style={{ verticalAlign: "-2px", marginInlineEnd: 4 }} />
                      {s.scheduleNextRun}: <strong>{formatTs(sch.next_run_at_ms, sch.run_at_iso, lang)}</strong>
                    </span>
                    <span className="num">
                      {s.scheduleLastRun}: {scheduleStatusText(s, sch.last_run_status)}
                      {sch.last_run_at_ms ? ` (${formatTs(sch.last_run_at_ms, "", lang)})` : ""}
                    </span>
                    <span className="mono">{sch.format.toUpperCase()} / {sch.quality}</span>
                  </div>

                  {sch.last_error && (
                    <div className="notice err notice-compact">
                      <IconAlert size={14} />
                      <span>{sch.last_error}</span>
                    </div>
                  )}

                  <div className="lib-actions">
                    <label className="rf-switch-wrap">
                      <input
                        type="checkbox"
                        className="rf-switch-input"
                        checked={sch.enabled}
                        onChange={(e) => {
                          void invoke("toggle_schedule", { id: sch.id, enabled: e.target.checked })
                            .then(() => onRefresh())
                            .catch((err) => onToast("err", extractErr(err)));
                        }}
                      />
                      <span className="rf-switch-track" aria-hidden="true">
                        <span className="rf-switch-thumb" />
                      </span>
                      <span>{sch.enabled ? s.channelStatusEnabled : s.channelStatusPaused}</span>
                    </label>

                    <div className="actions-row">
                      <button
                        type="button"
                        className="btn btn-edit-schedule"
                        onClick={() => startEditSchedule(sch)}
                      >
                        <IconEdit />
                        <span>{s.scheduleEditBtn}</span>
                      </button>
                      <button
                        type="button"
                        className="btn btn-danger btn-delete-schedule"
                        onClick={() => {
                          void invoke("delete_schedule", { id: sch.id })
                            .then(() => onRefresh())
                            .catch((err) => onToast("err", extractErr(err)));
                        }}
                      >
                        <IconTrash />
                        <span>{s.scheduleDeleteBtn}</span>
                      </button>
                    </div>
                  </div>
                </article>
              ))}
            </div>
          )}
        </section>
      )}
    </>
  );
}
