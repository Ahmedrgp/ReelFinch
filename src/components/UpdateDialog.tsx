import type { RefObject } from "react";
import { FinchMark, IconAlert, IconCheck, IconClock, IconDownload, IconStop } from "./Icons";
import type { LocaleStrings } from "../i18n";
import type { AppUpdateStatus, Language } from "../types";

export type UpdateDialogViewMode =
  | "available"
  | "metered_confirm"
  | "progress"
  | "waiting_for_downloads"
  | "rolled_back"
  | "error";

interface Props {
  s: LocaleStrings;
  lang: Language;
  status: AppUpdateStatus;
  mode: UpdateDialogViewMode;
  activeDownloadsCount: number;
  sizeLabel: string;
  downloadedLabel: string;
  totalLabel: string;
  modalRef: RefObject<HTMLDivElement | null>;
  onUpdateNow: () => void;
  onConfirmMetered: () => void;
  onRemindLater: () => void;
  onContinueInBackground: () => void;
  onCancelProgress: () => void;
  onRestartNow: () => void;
  onWaitDownloads: () => void;
  onDismissNotice: () => void;
}

export function UpdateDialog({
  s,
  lang,
  status,
  mode,
  activeDownloadsCount,
  sizeLabel,
  downloadedLabel,
  totalLabel,
  modalRef,
  onUpdateNow,
  onConfirmMetered,
  onRemindLater,
  onContinueInBackground,
  onCancelProgress,
  onRestartNow,
  onWaitDownloads,
  onDismissNotice,
}: Props) {
  const targetVersion = status.latest_version ?? status.current_version;
  const restoredVersion = status.rollback_restored_version ?? status.current_version;
  const pct = Math.min(100, Math.max(0, status.progress?.percent ?? 0));
  const stage = status.update_stage ?? "downloading";
  const canCancel = stage !== "restarting" && status.status !== "applying";

  const stageLabel =
    stage === "checking_signature"
      ? s.appUpdaterStageCheckingSig
      : stage === "preparing"
      ? s.appUpdaterStagePreparing
      : stage === "restarting"
      ? s.appUpdaterStageRestarting
      : s.appUpdaterStatusDownloading;

  const localizedNotesRaw =
    lang === "ar"
      ? status.notes_ar || status.notes || status.notes_en || ""
      : status.notes_en || status.notes || status.notes_ar || "";
  const noteLines = localizedNotesRaw
    .split(/\r?\n/)
    .map((line) => line.replace(/^[-*]\s*/, "").trim())
    .filter((line) => line.length > 0)
    .slice(0, 4);

  const renderWithSizeBdi = (template: string) => {
    const parts = template.split("{size}");
    if (parts.length < 2) return template;
    return (
      <>
        {parts[0]}
        <bdi dir="ltr" className="mono num">{sizeLabel}</bdi>
        {parts.slice(1).join("")}
      </>
    );
  };

  return (
    <div
      className="modal-backdrop rf-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="rf-update-dialog-title"
      id="rf-update-dialog-backdrop"
    >
      <div className="modal-dialog rf-update-dialog" ref={modalRef} tabIndex={-1} id="rf-update-dialog">
        <div className="rf-dialog-head">
          <div className="rf-dialog-brand">
            <FinchMark size={30} />
            <h2 id="rf-update-dialog-title">
              {mode === "metered_confirm"
                ? s.appUpdaterMeteredConfirmTitle
                : mode === "rolled_back" || mode === "error"
                ? s.appUpdaterStatusError
                : s.appUpdaterDialogTitle.replace("{version}", targetVersion)}
            </h2>
          </div>
        </div>

        {mode === "available" && (
          <>
            <p id="rf-update-dialog-body">
              {renderWithSizeBdi(s.appUpdaterDialogBody)}
            </p>
            {status.fallback_reason && (
              <p className="settings-hint" id="rf-update-fallback-note" style={{ margin: 0 }}>
                {s.appUpdaterFallbackNotice}
              </p>
            )}
            {noteLines.length > 0 && (
              <ul className="rf-whats-new-list" aria-label={s.appUpdaterNotesLabel}>
                {noteLines.map((line, i) => (
                  <li key={i}>{line}</li>
                ))}
              </ul>
            )}
            <div className="rf-dialog-actions">
              <button
                type="button"
                id="btn-update-dialog-now"
                className="btn btn-cta rf-btn-touch"
                autoFocus
                onClick={onUpdateNow}
              >
                <IconDownload size={16} />
                <span>{s.appUpdaterDialogUpdateNow}</span>
              </button>
              <button
                type="button"
                id="btn-update-dialog-later"
                className="btn rf-btn-touch"
                onClick={onRemindLater}
              >
                <IconClock size={15} />
                <span>{s.appUpdaterDialogRemindLater}</span>
              </button>
            </div>
          </>
        )}

        {mode === "metered_confirm" && (
          <>
            <p id="rf-update-metered-body">
              {renderWithSizeBdi(s.appUpdaterMeteredConfirmBody)}
            </p>
            <div className="rf-dialog-actions">
              <button
                type="button"
                id="btn-update-metered-confirm"
                className="btn btn-cta rf-btn-touch"
                autoFocus
                onClick={onConfirmMetered}
              >
                <IconDownload size={16} />
                <span>{s.appUpdaterMeteredContinueBtn}</span>
              </button>
              <button
                type="button"
                id="btn-update-metered-cancel"
                className="btn rf-btn-touch"
                onClick={onRemindLater}
              >
                <span>{s.appUpdaterDialogRemindLater}</span>
              </button>
            </div>
          </>
        )}

        {mode === "progress" && (
          <>
            <div className="stack-sm" id="rf-update-dialog-progress" aria-live="polite">
              <div className="settings-row-split">
                <strong id="rf-update-stage-label" style={{ fontSize: 13 }}>
                  {stageLabel}
                </strong>
                <span className="mono num" id="rf-update-dialog-pct" style={{ fontSize: 13 }}>
                  {Math.round(pct)}%
                </span>
              </div>
              <div className="progress-track">
                <div
                  className="progress-fill rf-update-progress-fill"
                  style={{ width: `${stage === "downloading" ? pct : 100}%` }}
                />
              </div>
              <div className="settings-row-split" style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                <span className="mono num" id="rf-update-dialog-bytes">
                  {downloadedLabel} / {totalLabel}
                </span>
                <span className="mono num">v{targetVersion}</span>
              </div>
            </div>
            <div className="rf-dialog-actions">
              <button
                type="button"
                id="btn-update-dialog-bg"
                className="btn rf-btn-touch"
                disabled={!canCancel}
                onClick={onContinueInBackground}
              >
                <span>{s.appUpdaterDialogBackgroundBtn}</span>
              </button>
              <button
                type="button"
                id="btn-update-dialog-cancel"
                className="btn rf-btn-touch"
                disabled={!canCancel}
                onClick={onCancelProgress}
              >
                <IconStop size={15} />
                <span>{s.appUpdaterCancelDownloadBtn}</span>
              </button>
            </div>
          </>
        )}

        {mode === "waiting_for_downloads" && (
          <>
            <p id="rf-update-waiting-body">{s.appUpdaterDialogWaiting}</p>
            <p className="settings-hint" role="status" style={{ margin: 0 }}>
              {s.appUpdaterDialogRestartPauseNote}{" "}
              <strong className="mono num">({activeDownloadsCount})</strong>
            </p>
            <div className="rf-dialog-actions">
              <button
                type="button"
                id="btn-update-restart-now"
                className="btn btn-cta rf-btn-touch"
                autoFocus
                onClick={onRestartNow}
              >
                <IconCheck size={16} />
                <span>{s.appUpdaterDialogRestartNow}</span>
              </button>
              <button
                type="button"
                id="btn-update-wait-downloads"
                className="btn rf-btn-touch"
                onClick={onWaitDownloads}
              >
                <span>{s.appUpdaterDialogWaitBtn}</span>
              </button>
            </div>
          </>
        )}

        {(mode === "rolled_back" || mode === "error") && (
          <>
            <div className="notice err" id="rf-update-failed-banner" role="alert">
              <IconAlert size={16} />
              <span>
                {mode === "rolled_back"
                  ? s.appUpdaterDialogFailedRestored.replace("{version}", restoredVersion)
                  : status.last_message || s.appUpdaterMsgError}
              </span>
            </div>
            <div className="rf-dialog-actions">
              <button
                type="button"
                id="btn-update-failed-ok"
                className="btn btn-cta rf-btn-touch"
                autoFocus
                onClick={onDismissNotice}
              >
                <IconCheck size={16} />
                <span>{s.appUpdaterDialogOkBtn}</span>
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
