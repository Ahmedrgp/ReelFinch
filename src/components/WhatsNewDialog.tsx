import type { RefObject } from "react";
import { FinchMark, IconCheck } from "./Icons";
import type { LocaleStrings } from "../i18n";
import type { Language, WhatsNewPayload } from "../types";

interface Props {
  s: LocaleStrings;
  lang: Language;
  payload: WhatsNewPayload;
  modalRef: RefObject<HTMLDivElement | null>;
  onClose: () => void;
}

export function WhatsNewDialog({ s, lang, payload, modalRef, onClose }: Props) {
  const bullets = lang === "ar" ? payload.notes_ar : payload.notes_en;

  return (
    <div
      className="modal-backdrop rf-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="rf-whats-new-title"
      id="rf-whats-new-backdrop"
    >
      <div className="modal-dialog rf-whats-new-dialog" ref={modalRef} id="rf-whats-new-dialog">
        <div className="rf-dialog-head">
          <div className="rf-dialog-brand">
            <FinchMark size={30} />
            <h2 id="rf-whats-new-title">
              {s.whatsNewTitle.replace("{version}", payload.version)}
            </h2>
          </div>
          <span className="mono num rf-version-chip">v{payload.version}</span>
        </div>

        {bullets.length > 0 ? (
          <ul className="rf-whats-new-list" id="rf-whats-new-list">
            {bullets.map((line, i) => (
              <li key={i}>{line}</li>
            ))}
          </ul>
        ) : (
          <p>{s.whatsNewEmpty.replace("{version}", payload.version)}</p>
        )}

        <div className="rf-dialog-actions">
          <button
            type="button"
            id="btn-whats-new-got-it"
            className="btn btn-cta rf-btn-touch"
            autoFocus
            onClick={onClose}
          >
            <IconCheck size={16} />
            <span>{s.whatsNewGotIt}</span>
          </button>
        </div>
      </div>
    </div>
  );
}
