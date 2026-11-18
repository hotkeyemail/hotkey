/**
 * Whether decorative motion may play. Follows the operating-system reduced-motion
 * setting and the in-app animation toggle, which the document root mirrors in
 * `data-motion`.
 */
export function motionAllowed(): boolean {
  const systemReducesMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  return !systemReducesMotion && document.documentElement.dataset.motion !== "off";
}
