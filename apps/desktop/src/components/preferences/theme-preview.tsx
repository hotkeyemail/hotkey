import { MonitorIcon as Monitor, MoonIcon as Moon, SunIcon as Sun } from "@hotkey/ui/icons";

export const themeOptions = [
  { id: "light", label: "Light", icon: Sun },
  { id: "dark", label: "Dark", icon: Moon },
  { id: "system", label: "System", icon: Monitor },
] as const;

export function ThemePreview() {
  return (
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
  );
}
