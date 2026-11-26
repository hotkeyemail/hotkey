import { type ReactNode, useId } from "react";

type RouteStateProps = {
  label: string;
  title: string;
  description: string;
  icon: ReactNode;
  role?: "alert" | "status";
  children?: ReactNode;
};

/** Fits both a root fallback and the remaining workspace beside the sidebar. */
export function RouteState({ label, title, description, icon, role, children }: RouteStateProps) {
  const titleId = useId();
  return (
    <section className="route-state" aria-labelledby={titleId}>
      <div className="route-state-drag-region" data-tauri-drag-region aria-hidden="true" />
      <div className="route-state-content">
        <div role={role} aria-atomic="true">
          <div className="route-state-symbol" aria-hidden="true">
            {icon}
          </div>
          <p className="route-state-label">{label}</p>
          <h1 id={titleId}>{title}</h1>
          <p className="route-state-description" data-selectable>
            {description}
          </p>
        </div>
        {children && <div className="route-state-actions">{children}</div>}
      </div>
    </section>
  );
}
