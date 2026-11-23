import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue, Toggle } from "@hotkey/ui";
import {
  CheckIcon as Check,
  MonitorIcon as Monitor,
  MoonIcon as Moon,
  PaletteIcon as Palette,
  SettingsIcon as Settings,
  SideBarIcon as SideBar,
  SunIcon as Sun,
} from "@hotkey/ui/icons";
import { sidebarLayoutOptions } from "../../lib/sidebar";
import { useUiPreferences } from "../ui-preferences";

export function AppearanceSettings() {
  const app = useUiPreferences();
  return (
    <>
      <div className="settings-group">
        <h3>
          <Palette size={14} aria-hidden="true" />
          Theme
        </h3>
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
        <h3>
          <SideBar size={14} aria-hidden="true" />
          Sidebar
        </h3>
        <div className="setting-row">
          <div>
            <strong>Sidebar layout</strong>
            <p>
              {sidebarLayoutOptions.find((option) => option.value === app.sidebarLayout)
                ?.description ?? ""}
            </p>
          </div>
          <Select
            items={sidebarLayoutOptions}
            value={app.sidebarLayout}
            onValueChange={(sidebarLayout) => {
              if (sidebarLayout !== null) {
                app.setSidebarLayout(sidebarLayout);
              }
            }}
          >
            <SelectTrigger aria-label="Sidebar layout">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {sidebarLayoutOptions.map((option) => (
                <SelectItem key={option.value} value={option.value}>
                  {option.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
      </div>
      <div className="settings-group">
        <h3>
          <Settings size={14} aria-hidden="true" />
          Density and motion
        </h3>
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
            <p>Subtle transitions. The system's reduced motion setting always applies.</p>
          </div>
          <Toggle checked={app.motion} onChange={app.setMotion} label="Interface animations" />
        </div>
      </div>
    </>
  );
}
