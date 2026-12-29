import type { KeyboardEvent, ReactNode } from "react";

export type SettingsTab = "general" | "downloads" | "system" | "network";

interface OptionRowProps {
  id: string;
  /** A switch applies right away. A checkbox is part of a form that has a Save button. */
  kind?: "switch" | "checkbox";
  label: string;
  hint?: string;
  checked: boolean;
  nested?: boolean;
  trailing?: ReactNode;
  onChange: (next: boolean) => void;
}

export function OptionRow({ id, kind = "switch", label, hint, checked, nested, trailing, onChange }: OptionRowProps) {
  const hintId = hint ? `${id}-hint` : undefined;
  return (
    <div className={`option-row ${nested ? "nested" : ""}`}>
      <label className="option-hit" htmlFor={id}>
        <input
          id={id}
          type="checkbox"
          role={kind === "switch" ? "switch" : undefined}
          className={kind === "switch" ? "rf-switch-input" : "option-check"}
          checked={checked}
          aria-describedby={hintId}
          onChange={(e) => onChange(e.target.checked)}
        />
        {kind === "switch" && (
          <span className="rf-switch-track" aria-hidden="true">
            <span className="rf-switch-thumb" />
          </span>
        )}
        <span className="option-text">
          <span className="option-label">{label}</span>
          {hint && <span className="settings-hint" id={hintId}>{hint}</span>}
        </span>
      </label>
      {trailing}
    </div>
  );
}

interface SegmentedProps<T extends string> {
  idPrefix: string;
  label: string;
  rtl: boolean;
  value: T;
  options: { value: T; label: string; icon?: ReactNode }[];
  onChange: (next: T) => void;
}

export function Segmented<T extends string>({ idPrefix, label, rtl, value, options, onChange }: SegmentedProps<T>) {
  const index = Math.max(0, options.findIndex((o) => o.value === value));
  return (
    <div className="seg-control seg-wide" role="group" aria-label={label}>
      <div
        className="seg-pill"
        aria-hidden="true"
        style={{
          width: `calc((100% - 8px) / ${options.length})`,
          transform: `translateX(${(rtl ? -index : index) * 100}%)`,
        }}
      />
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          id={`${idPrefix}-${o.value}`}
          aria-pressed={o.value === value}
          className={`seg-btn ${o.value === value ? "active" : ""}`}
          onClick={() => onChange(o.value)}
        >
          {o.icon}
          <span>{o.label}</span>
        </button>
      ))}
    </div>
  );
}

interface SettingsTabsProps {
  label: string;
  rtl: boolean;
  value: SettingsTab;
  tabs: { value: SettingsTab; label: string; icon: ReactNode }[];
  onChange: (next: SettingsTab) => void;
}

export function SettingsTabs({ label, rtl, value, tabs, onChange }: SettingsTabsProps) {
  const index = tabs.findIndex((t) => t.value === value);

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const forward = rtl ? "ArrowLeft" : "ArrowRight";
    const back = rtl ? "ArrowRight" : "ArrowLeft";
    let next: number;
    if (e.key === forward) next = (index + 1) % tabs.length;
    else if (e.key === back) next = (index - 1 + tabs.length) % tabs.length;
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = tabs.length - 1;
    else return;
    e.preventDefault();
    onChange(tabs[next].value);
    document.getElementById(`settings-tab-${tabs[next].value}`)?.focus();
  };

  return (
    <div className="settings-tabs" role="tablist" aria-label={label} onKeyDown={onKeyDown}>
      <div
        className="settings-tab-indicator"
        aria-hidden="true"
        style={{ transform: `translateX(${(rtl ? -index : index) * 100}%)` }}
      />
      {tabs.map((t) => (
        <button
          key={t.value}
          type="button"
          id={`settings-tab-${t.value}`}
          role="tab"
          aria-selected={t.value === value}
          aria-controls="settings-panel"
          tabIndex={t.value === value ? 0 : -1}
          className={`settings-tab ${t.value === value ? "active" : ""}`}
          onClick={() => onChange(t.value)}
        >
          {t.icon}
          <span>{t.label}</span>
        </button>
      ))}
    </div>
  );
}
