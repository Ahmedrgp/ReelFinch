import type { RefObject } from "react";
import { IconClose, IconPower, IconShield } from "./Icons";
import { formatSummaryInline, type LocaleStrings } from "../i18n";
import type { PostQueueAction, PowerCountdownState } from "../types";

interface Props {
  s: LocaleStrings;
  countdown: PowerCountdownState;
  modalRef: RefObject<HTMLDivElement | null>;
  onCancel: () => void;
  onExecuteNow: () => void;
}

function powerActionLabel(s: LocaleStrings, action: PostQueueAction): string {
  switch (action) {
    case "exit":
      return s.powerExit;
    case "sleep":
      return s.powerSleep;
    case "shutdown":
      return s.powerShutdown;
    default:
      return s.powerNone;
  }
}

export function PowerCountdownModal({
  s,
  countdown,
  modalRef,
  onCancel,
  onExecuteNow,
}: Props) {
  const pct =
    countdown.total_seconds > 0
      ? Math.max(0, Math.min(100, (countdown.seconds_remaining / countdown.total_seconds) * 100))
      : 0;

  return (
    <div
      className="modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="power-countdown-title"
    >
      <div className="modal-dialog" ref={modalRef} id="power-countdown-modal">
        <div className="card-header" style={{ marginBlockEnd: 0 }}>
          <h2 id="power-countdown-title" style={{ display: "inline-flex", alignItems: "center", gap: 8 }}>
            <IconPower />
            <span>{s.countdownModalTitle}</span>
          </h2>
          <span className="badge paused">{powerActionLabel(s, countdown.action)}</span>
        </div>

        <p>{s.countdownModalBody}</p>

        <div className="countdown-readout" aria-live="polite">
          <div className="countdown-digits num" id="power-countdown-seconds">
            {countdown.seconds_remaining}s
          </div>
          <span className="countdown-caption">{s.countdownSecondsLabel}</span>
          <div className="progress-track" style={{ width: "100%" }}>
            <div className="progress-fill paused" style={{ width: `${pct}%` }} />
          </div>
        </div>

        <div className="card-subtle meta-row">
          <IconShield size={14} />
          <span>{formatSummaryInline(s, countdown.summary)}</span>
        </div>

        <div className="actions-row" style={{ justifyContent: "flex-end" }}>
          <button
            type="button"
            id="btn-power-cancel"
            className="btn btn-cta"
            autoFocus
            onClick={onCancel}
          >
            <IconClose size={15} />
            <span>{s.countdownCancelBtn}</span>
          </button>
          <button
            type="button"
            id="btn-power-execute-now"
            className="btn btn-warning"
            onClick={onExecuteNow}
          >
            <IconPower size={15} />
            <span>{s.countdownExecuteNowBtn}</span>
          </button>
        </div>
      </div>
    </div>
  );
}
