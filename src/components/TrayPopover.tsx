import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  FinchMarkSmall,
  IconBroadcast,
  IconClipboardSimple,
  IconFilm,
  IconFolder,
  IconPause,
  IconPauseCircle,
  IconPlay,
  IconPlayCircle,
  IconPower,
  IconRefresh,
  IconWindow,
} from "./Icons";
import { isRtl, LOCALES } from "../i18n";
import { createTraySizer } from "../traySizer";
import type { Language, TrayPopoverAction, TrayPopoverSnapshot, TrayPopoverTask } from "../types";

const POPOVER_WIDTH_DIP = 344;

/**
 * The height that shows everything without scrolling. The sizing notice is left out: it appears
 * because the window cannot be sized, so counting it would only ask for another refused size.
 */
function measureContent(root: HTMLElement | null): number {
  const scroller = root?.querySelector<HTMLElement>(".rf-tray-scroll");
  if (!root || !scroller) return 0;
  const notice = scroller.querySelector<HTMLElement>("#rf-tray-size-error");
  const noticeHeight = notice
    ? notice.offsetHeight + (parseFloat(getComputedStyle(scroller).rowGap) || 0)
    : 0;
  const clipped = scroller.scrollHeight - scroller.clientHeight;
  return Math.ceil(root.getBoundingClientRect().height + clipped - noticeHeight);
}

function taskStateLabel(task: TrayPopoverTask, lang: Language): string {
  const s = LOCALES[lang];
  switch (task.status) {
    case "queued":
      return s.statusQueued;
    case "extracting":
      return s.statusExtracting;
    case "merging":
      return s.statusProcessing;
    case "paused":
      return s.statusPaused;
    default:
      return s.statusDownloading;
  }
}

export function TrayPopover() {
  const [snap, setSnap] = useState<TrayPopoverSnapshot | null>(null);
  const [dispatching, setDispatching] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [loadError, setLoadError] = useState(false);
  const [sizeFailed, setSizeFailed] = useState(false);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const sizerRef = useRef<ReturnType<typeof createTraySizer> | null>(null);
  const langRef = useRef<Language>("ar");

  const applyThemeAndLocale = useCallback((next: TrayPopoverSnapshot) => {
    const themeAttr = next.resolved_dark ? "dark" : "light";
    const variantAttr = next.pure_variant ? "pure" : "glass";
    const root = document.documentElement;
    langRef.current = next.language;
    root.lang = next.language;
    root.dir = isRtl(next.language) ? "rtl" : "ltr";
    root.dataset.theme = themeAttr;
    root.dataset.variant = variantAttr;
    root.dataset.reducedMotion = next.reduced_motion ? "true" : "false";
    root.style.removeProperty("background-color");
    root.style.removeProperty("color-scheme");
    document.getElementById("rf-boot-bg")?.remove();
  }, []);

  const loadSnapshotWithRetry = useCallback(async () => {
    setLoadError(false);
    for (let attempt = 0; attempt < 2; attempt += 1) {
      try {
        const res = await invoke<TrayPopoverSnapshot>("get_tray_popover_snapshot");
        applyThemeAndLocale(res);
        setSnap(res);
        setLoadError(false);
        return;
      } catch {
        if (attempt === 0) {
          await new Promise((r) => window.setTimeout(r, 120));
        }
      }
    }
    setLoadError(true);
  }, [applyThemeAndLocale]);

  useEffect(() => {
    let active = true;

    const loadInitial = async () => {
      for (let attempt = 0; attempt < 2; attempt += 1) {
        try {
          const res = await invoke<TrayPopoverSnapshot>("get_tray_popover_snapshot");
          if (!active) return;
          applyThemeAndLocale(res);
          setSnap(res);
          setLoadError(false);
          return;
        } catch {
          if (attempt === 0) {
            await new Promise((r) => window.setTimeout(r, 120));
          }
        }
      }
      if (active) setLoadError(true);
    };

    void loadInitial();

    const unlistenPromise = listen<TrayPopoverSnapshot>("rf-tray-popover-snapshot", (evt) => {
      if (!active || !evt.payload) return;
      applyThemeAndLocale(evt.payload);
      setSnap(evt.payload);
      setLoadError(false);
      setActionError(null);
      setDispatching(false);
    });

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        void invoke("tray_popover_hide").catch(() => {
          if (active) setActionError(LOCALES[langRef.current].trayActionFailed);
        });
        return;
      }
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        const container = rootRef.current;
        if (!container) return;
        const focusables = Array.from(
          container.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")
        );
        if (focusables.length === 0) return;
        const idx = focusables.indexOf(document.activeElement as HTMLButtonElement);
        e.preventDefault();
        const delta = e.key === "ArrowDown" ? 1 : -1;
        const nextIdx =
          idx < 0
            ? delta > 0
              ? 0
              : focusables.length - 1
            : (idx + delta + focusables.length) % focusables.length;
        focusables[nextIdx]?.focus();
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => {
      active = false;
      window.removeEventListener("keydown", onKeyDown);
      void unlistenPromise.then((fn) => fn());
    };
  }, [applyThemeAndLocale]);

  const fitWindow = useCallback((restart: boolean) => {
    const height = measureContent(rootRef.current);
    const sizer = sizerRef.current;
    void (restart ? sizer?.restart(height) : sizer?.fit(height));
  }, []);

  useEffect(() => {
    const sizer = createTraySizer({
      resize: (heightDip) =>
        invoke<boolean>("tray_popover_resize", { widthDip: POPOVER_WIDTH_DIP, heightDip }),
      onFailed: setSizeFailed,
      wait: (ms) => new Promise((r) => window.setTimeout(r, ms)),
    });
    sizerRef.current = sizer;
    // Every opening focuses the window, possibly on a monitor with another scale.
    const onFocus = () => fitWindow(true);
    window.addEventListener("focus", onFocus);
    return () => {
      window.removeEventListener("focus", onFocus);
      sizer.stop();
      sizerRef.current = null;
    };
  }, [fitWindow]);

  useEffect(() => {
    const el = rootRef.current;
    if (!el) return;
    let rafId = 0;
    const schedule = () => {
      window.cancelAnimationFrame(rafId);
      rafId = window.requestAnimationFrame(() => fitWindow(false));
    };
    schedule();
    const ro = new ResizeObserver(schedule);
    ro.observe(el);
    return () => {
      window.cancelAnimationFrame(rafId);
      ro.disconnect();
    };
  }, [snap, loadError, actionError, sizeFailed, fitWindow]);

  const dispatchAction = useCallback(
    (action: TrayPopoverAction) => {
      if (dispatching) return;
      setDispatching(true);
      setActionError(null);
      void invoke("tray_popover_action", { action })
        .catch((err) => {
          const msg =
            err && typeof err === "object" && "message" in err && typeof err.message === "string"
              ? err.message
              : LOCALES[snap?.language ?? "ar"].trayActionFailed;
          setActionError(msg);
        })
        .finally(() => {
          setDispatching(false);
        });
    },
    [dispatching, snap?.language]
  );

  const lang: Language = snap?.language ?? "ar";
  const s = LOCALES[lang];
  const tasks = snap?.tasks ?? [];
  const extraCount = snap?.extra_tasks_count ?? 0;
  const pauseOrResumeMode: "pause" | "resume" | "disabled" = snap?.can_pause_all
    ? "pause"
    : snap?.can_resume_all
    ? "resume"
    : "disabled";
  const channelsDisabled = !snap?.has_enabled_channels || Boolean(snap?.channels_checking);

  return (
    <div
      ref={rootRef}
      id="rf-tray-popover"
      className="rf-tray-popover"
      dir={isRtl(lang) ? "rtl" : "ltr"}
      role="dialog"
      aria-label={s.trayPopoverLabel}
    >
      <header className="rf-tray-header">
        <div className="rf-tray-brand">
          <FinchMarkSmall size={32} className="rf-tray-mark" />
          <span className="rf-tray-brand-name">ReelFinch</span>
        </div>
        <span className="rf-tray-version mono num" dir="ltr">
          v{snap?.version ?? ""}
        </span>
      </header>

      <div className="rf-tray-sep" role="separator" />

      <div className="rf-tray-scroll">
        {sizeFailed && (
          <div className="rf-tray-error" id="rf-tray-size-error" role="alert">
            <p>{s.traySizeFailed}</p>
            <button
              type="button"
              className="btn"
              id="tray-btn-retry-size"
              onClick={() => fitWindow(true)}
            >
              {s.trayRetry}
            </button>
          </div>
        )}
        {(loadError || actionError) && (
          <div className="rf-tray-error" role="alert">
            <p>{actionError || s.trayLoadFailed}</p>
            {loadError && (
              <button
                type="button"
                className="btn"
                onClick={() => void loadSnapshotWithRetry()}
              >
                {s.trayRetry}
              </button>
            )}
          </div>
        )}
        {tasks.length > 0 && (
          <section className="rf-tray-tasks" id="rf-tray-tasks" aria-label={s.trayActiveTasksLabel}>
            {tasks.map((task) => {
              const isPaused = task.status === "paused";
              const canToggle = isPaused ? task.can_resume : task.can_pause;
              const pct = task.percent;
              const toggleLabel = isPaused
                ? `${s.btnResume}: ${task.display_title}`
                : `${s.btnPause}: ${task.display_title}`;
              return (
                <div key={task.task_id} className="rf-tray-task-row" data-task-id={task.task_id}>
                  <span className="rf-tray-task-glyph" aria-hidden="true">
                    <IconFilm size={19} />
                  </span>
                  <div className="rf-tray-task-body">
                    <div className="rf-tray-task-title">{task.display_title}</div>
                    <div className="rf-tray-task-prog">
                      <div className="rf-tray-track" aria-hidden="true">
                        <div
                          className="rf-tray-fill"
                          style={{ width: `${pct !== null ? Math.max(0, Math.min(100, pct)) : 0}%` }}
                        />
                      </div>
                      <span className="rf-tray-pct mono num">
                        {pct !== null ? `${pct}%` : taskStateLabel(task, lang)}
                      </span>
                    </div>
                  </div>
                  <button
                    type="button"
                    className="rf-tray-task-toggle"
                    aria-label={toggleLabel}
                    disabled={!canToggle || dispatching}
                    onClick={() =>
                      dispatchAction(
                        isPaused
                          ? { kind: "resume_task", task_id: task.task_id }
                          : { kind: "pause_task", task_id: task.task_id }
                      )
                    }
                  >
                    {isPaused ? <IconPlayCircle size={22} /> : <IconPauseCircle size={22} />}
                  </button>
                </div>
              );
            })}
            {extraCount > 0 && (
              <p className="rf-tray-extra-count num" id="rf-tray-extra-count">
                <bdi dir="ltr">+{extraCount}</bdi>{" "}
                {s.trayExtraTasksCount.replace("+{count}", "").replace("{count}", "").trim()}
              </p>
            )}
          </section>
        )}

        <button
          type="button"
          id="tray-btn-paste-preview"
          className="btn btn-cta rf-tray-cta"
          disabled={dispatching}
          onClick={() => dispatchAction({ kind: "paste_and_preview" })}
        >
          <IconClipboardSimple size={19} />
          <span>{s.trayPastePreview}</span>
        </button>

        <div className="rf-tray-group" role="group" aria-label={s.trayQuickActionsLabel}>
          <button
            type="button"
            id="tray-btn-check-updates"
            className="rf-tray-item"
            disabled={dispatching}
            onClick={() => dispatchAction({ kind: "check_for_updates" })}
          >
            <span className="rf-tray-item-ico" aria-hidden="true">
              <IconRefresh size={19} />
            </span>
            <span className="rf-tray-item-lbl">{s.trayCheckUpdates}</span>
          </button>

          <button
            type="button"
            id="tray-btn-pause-resume-all"
            className="rf-tray-item"
            disabled={pauseOrResumeMode === "disabled" || dispatching}
            onClick={() =>
              dispatchAction({
                kind: pauseOrResumeMode === "resume" ? "resume_all" : "pause_all",
              })
            }
          >
            <span className="rf-tray-item-ico" aria-hidden="true">
              {pauseOrResumeMode === "resume" ? <IconPlay size={19} /> : <IconPause size={19} />}
            </span>
            <span className="rf-tray-item-lbl">
              {pauseOrResumeMode === "resume" ? s.trayResumeAll : s.trayPauseAll}
            </span>
          </button>

          <button
            type="button"
            id="tray-btn-open-downloads"
            className="rf-tray-item"
            disabled={dispatching}
            onClick={() => dispatchAction({ kind: "open_downloads_folder" })}
          >
            <span className="rf-tray-item-ico" aria-hidden="true">
              <IconFolder size={19} />
            </span>
            <span className="rf-tray-item-lbl">{s.trayOpenDownloads}</span>
          </button>

          <button
            type="button"
            id="tray-btn-check-channels"
            className="rf-tray-item"
            disabled={channelsDisabled || dispatching}
            onClick={() => dispatchAction({ kind: "check_channels_now" })}
          >
            <span className="rf-tray-item-ico" aria-hidden="true">
              <IconBroadcast size={19} />
            </span>
            <span className="rf-tray-item-lbl">{s.trayCheckChannels}</span>
          </button>
        </div>
      </div>

      <div className="rf-tray-sep" role="separator" />

      <footer className="rf-tray-footer">
        <button
          type="button"
          id="tray-btn-open-app"
          className="rf-tray-item"
          disabled={dispatching}
          onClick={() => dispatchAction({ kind: "open_app" })}
        >
          <span className="rf-tray-item-ico" aria-hidden="true">
            <IconWindow size={19} />
          </span>
          <span className="rf-tray-item-lbl">{s.trayOpenApp}</span>
        </button>

        <button
          type="button"
          id="tray-btn-full-exit"
          className="rf-tray-item rf-tray-item-exit"
          disabled={dispatching}
          onClick={() => dispatchAction({ kind: "full_exit" })}
        >
          <span className="rf-tray-item-ico" aria-hidden="true">
            <IconPower size={19} />
          </span>
          <span className="rf-tray-item-lbl">{s.trayExitCompletely}</span>
        </button>
      </footer>
    </div>
  );
}
