import { motionAllowed } from "../../lib/motion";
import { enterAppWindow } from "../../lib/window";

/** The setup panel leaves and the backdrop flares before the app is revealed. */
const LEAVE_BEAT_MS = 280;
/** Long enough for the reveal to finish before the document marker is removed. */
const REVEAL_MS = 1500;

/**
 * Plays the setup-to-app handoff around `navigateToApp`. `preloadApp` runs during
 * the leaving beat so the mail data is ready when the reveal starts, instead of
 * the reveal waiting on it. The document root's
 * `data-handoff` marker drives the styling: `leaving` fades the panel and flares
 * the backdrop, then `entering` selects the iris reveal that `navigateToApp`
 * triggers through a view transition. Without motion it just navigates.
 */
export async function handOffToApp(
  preloadApp: () => Promise<unknown>,
  navigateToApp: (options: { viewTransition: boolean }) => Promise<void>,
): Promise<void> {
  // Restore the native material and buttons first so they are in place for the reveal.
  void enterAppWindow();
  if (!motionAllowed()) {
    await navigateToApp({ viewTransition: false });
    return;
  }
  const root = document.documentElement;
  root.dataset.handoff = "leaving";
  const leaveBeat = new Promise((resolve) => window.setTimeout(resolve, LEAVE_BEAT_MS));
  // A failed preload is not fatal: navigating loads the data again and reports errors.
  const preload = preloadApp().catch(() => undefined);
  await Promise.all([leaveBeat, preload]);
  root.dataset.handoff = "entering";
  await navigateToApp({ viewTransition: true });
  window.setTimeout(() => {
    delete root.dataset.handoff;
  }, REVEAL_MS);
}
