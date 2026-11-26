import { motionAllowed } from "../../lib/motion";
import { enterAppWindow } from "../../lib/window";

export async function handOffToApp(
  preloadApp: () => Promise<unknown>,
  navigateToApp: () => Promise<void>,
): Promise<void> {
  void enterAppWindow();
  if (!motionAllowed()) {
    await navigateToApp();
    return;
  }
  const root = document.documentElement;
  root.dataset.handoff = "leaving";
  try {
    const panels = document.querySelectorAll(".onboarding-content, .ascii-background");
    const transitions = [...panels].flatMap((panel) =>
      panel.getAnimations().filter((animation) => "transitionProperty" in animation),
    );
    await Promise.all([
      preloadApp().catch(() => undefined),
      Promise.allSettled(transitions.map((transition) => transition.finished)),
    ]);
    if (!motionAllowed() || typeof document.startViewTransition !== "function") {
      await navigateToApp();
      return;
    }
    root.dataset.handoff = "entering";
    const transition = document.startViewTransition(navigateToApp);
    await Promise.all([transition.updateCallbackDone, transition.finished]);
  } finally {
    delete root.dataset.handoff;
  }
}
