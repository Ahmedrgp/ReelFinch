/** Keeps the tray window as tall as its content, and reports when Windows will not allow it. */
export interface TraySizerDeps {
  /** Resolves to false when the window is already closed, and rejects when it could not be sized. */
  resize: (heightDip: number) => Promise<boolean>;
  onFailed: (failed: boolean) => void;
  wait: (ms: number) => Promise<void>;
}

const RETRY_DELAY_MS = 150;

export function createTraySizer({ resize, onFailed, wait }: TraySizerDeps) {
  // The height last asked for. Asking again is pointless whether it was applied or refused.
  let requested: number | null = null;
  // Answers that belong to an older request, or to an earlier opening of the menu, are ignored.
  let turn = 0;

  const fit = async (heightDip: number): Promise<void> => {
    if (heightDip <= 0 || heightDip === requested) return;
    requested = heightDip;
    const mine = ++turn;
    for (let attempt = 0; attempt < 2; attempt += 1) {
      if (attempt > 0) await wait(RETRY_DELAY_MS);
      if (mine !== turn) return;
      try {
        const applied = await resize(heightDip);
        if (mine !== turn) return;
        if (applied) onFailed(false);
        else requested = null;
        return;
      } catch {
        if (mine !== turn) return;
      }
    }
    onFailed(true);
  };

  return {
    fit,
    /** Measure from scratch: the menu was opened again, or the person asked to retry. */
    restart: (heightDip: number): Promise<void> => {
      requested = null;
      return fit(heightDip);
    },
    stop: (): void => {
      turn += 1;
      requested = null;
    },
  };
}
