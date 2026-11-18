import { Toggle } from "@hotkey/ui";
import {
  CheckIcon as Check,
  MonitorIcon as Monitor,
  MoonIcon as Moon,
  SunIcon as Sun,
} from "@hotkey/ui/icons";
import { useUiPreferences } from "../ui-preferences";

export function AppearanceSettings() {
  const app = useUiPreferences();
  return (
    <>
      <div className="settings-group">
        <h3>Theme</h3>
        <p className="group-description">Choose the light you work in.</p>
        <div className="theme-options">
          {(
            [
              { id: "light", label: "Light", icon: Sun },
              { id: "dark", label: "Dark", icon: Moon },
              { id: "system", label: "System", icon: Monitor },
            ] as const
          ).map((theme) => (
            <button
              type="button"
              key={theme.id}
              aria-pressed={app.theme === theme.id}
              className={`theme-option ${theme.id} ${app.theme === theme.id ? "chosen" : ""}`}
              onClick={() => app.setTheme(theme.id)}
            >
              <div className="theme-preview">
                <div />
                <section>
                  <i />
                  <i />
                  <i />
                </section>
                <article>
                  <i />
                  <i />
                </article>
              </div>
              <span>
                <theme.icon size={14} />
                {theme.label}
                {app.theme === theme.id && <Check size={14} />}
              </span>
            </button>
          ))}
        </div>
      </div>
      <div className="settings-group">
        <h3>Reading & density</h3>
        <div className="setting-row">
          <div>
            <strong>Typeface</strong>
            <p>A quiet, consistent rhythm across the app.</p>
          </div>
          <span className="value-tag">CommitMono / monospace</span>
        </div>
        <div className="setting-row">
          <div>
            <strong>Compact message list</strong>
            <p>Fit more conversations in your workspace.</p>
          </div>
          <Toggle checked={app.compact} onChange={app.setCompact} label="Compact message list" />
        </div>
        <div className="setting-row">
          <div>
            <strong>Interface animations</strong>
            <p>Turn off optional movement.</p>
          </div>
          <Toggle checked={app.motion} onChange={app.setMotion} label="Interface animations" />
        </div>
      </div>
    </>
  );
}
