import { getCurrentWindow } from "@tauri-apps/api/window";
import { commands } from "../tauri/generated/bindings";

/**
 * Native window styling is cosmetic. Rust applies the setup look itself at startup,
 * so a failure here, or running outside the desktop shell, must never block the app
 * and has nothing useful to show: the window stays usable either way.
 */
async function requestChrome(chrome: "app"): Promise<boolean> {
  try {
    const result = await commands.setWindowChrome(chrome);
    return result.status === "ok";
  } catch {
    // Not running in the desktop shell, or the transport failed; keep going.
    return false;
  }
}

/**
 * Tells Rust the first screen has rendered so it can show the window, which stays
 * hidden until then so it never opens as an empty pane. This cannot wait for a
 * paint: a hidden window does not run animation frames, so it would never arrive.
 * Rust shows the window on its own after a few seconds if this never arrives, and
 * outside the desktop shell there is nothing to show, so a failure is ignored.
 */
export async function announceWindowReady(): Promise<void> {
  try {
    await commands.windowReady();
  } catch {
    // Not running in the desktop shell, or the transport failed; keep going.
  }
}

let pendingAppChrome: Promise<boolean> | null = null;

/**
 * Hands the native window over from first-run setup to the mail app: sidebar
 * material and the standard window buttons.
 *
 * Both the setup handoff and the mail layout ask for this. Applying the material
 * twice rebuilds it and flashes the window, so concurrent and repeated calls share
 * one request. A failed request is forgotten so a later call can retry.
 */
export async function enterAppWindow(): Promise<void> {
  pendingAppChrome ??= requestChrome("app").then((applied) => {
    if (!applied) {
      pendingAppChrome = null;
    }
    return applied;
  });
  await pendingAppChrome;
}

/**
 * Makes the native window material follow the app theme. The frosted glass behind
 * the page is drawn by macOS in the system appearance, so choosing Dark on a light
 * system would otherwise leave a light panel behind dark content. "system" hands
 * control back to the operating system. Cosmetic, so failures are ignored.
 */
export async function syncWindowTheme(theme: "system" | "light" | "dark"): Promise<void> {
  try {
    await getCurrentWindow().setTheme(theme === "system" ? null : theme);
  } catch {
    // Not running in the desktop shell, or the transport failed; keep going.
  }
}
