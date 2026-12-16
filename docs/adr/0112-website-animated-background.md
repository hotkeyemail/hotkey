# Website animated background

Date: 2026-12-02

The marketing website's ASCII background animates like the desktop onboarding one.

- **Exception.** The user approved a `useEffect` with `requestAnimationFrame` in
  `apps/www/src/components/ascii-background.tsx` as an exception to the no-new-effects and
  no-imperative-timers rules. A canvas needs imperative drawing, and CSS cannot produce the field.
- **Scope.** The exception covers that one component. It stops the loop under reduced motion and
  has no resize or settle timers; `ResizeObserver` redraws directly.
- **Rejected.** Precomputed CSS frames: about 24 times the markup for the same picture.
