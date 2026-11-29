import { ChevronRightIcon as ChevronRight } from "@hotkey/ui/icons";
import { getRouteApi } from "@tanstack/react-router";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { useDebugBuild } from "../shell/hooks/use-debug-build";
import { ShortcutEditor } from "../shortcuts/editor";
import { AboutSettings } from "./about";
import { AccountsSettings } from "./accounts";
import { AppearanceSettings } from "./appearance";
import { GeneralSettings } from "./general";
import { IntelligenceSettings } from "./intelligence";
import { LabsSettings } from "./labs";
import { PrivacySettings } from "./privacy";
import { debugOnlySections, type Section, sections } from "./sections";

const Route = getRouteApi("/_app/settings");
export function Settings() {
  const { section: requestedSection = "general" } = Route.useSearch();
  const navigate = Route.useNavigate();
  const debugBuild = useDebugBuild();
  const { saveError } = useUiPreferences();
  const visibleSections = sections.filter(
    (item) => debugBuild || !debugOnlySections.includes(item.id),
  );
  const section = visibleSections.some((item) => item.id === requestedSection)
    ? requestedSection
    : "general";
  const currentSection = visibleSections.find((item) => item.id === section);
  const setSection = (section: Section) => {
    void navigate({ search: (previous) => ({ ...previous, section }) });
  };
  return (
    <main className="settings-page">
      <header className="page-header" data-tauri-drag-region="deep">
        <span>Workspace / Settings</span>
      </header>
      <div className="settings-layout">
        <nav aria-label="Settings sections" className="settings-nav">
          <h1>Settings</h1>
          {visibleSections.map((item) => (
            <button
              type="button"
              key={item.id}
              className={section === item.id ? "active" : ""}
              aria-current={section === item.id ? "true" : undefined}
              onClick={() => setSection(item.id)}
            >
              <item.icon size={15} />
              {item.name}
              <ChevronRight size={12} />
            </button>
          ))}
        </nav>
        <section className="settings-content" key={section}>
          <div className="settings-title">
            <h2>{currentSection?.name}</h2>
            <p>{currentSection?.description}</p>
          </div>
          {saveError && <p role="alert">{saveError}</p>}
          {section === "general" && <GeneralSettings />}
          {section === "accounts" && <AccountsSettings />}
          {section === "appearance" && <AppearanceSettings />}
          {section === "shortcuts" && <ShortcutEditor />}
          {section === "labs" && debugBuild && <LabsSettings />}
          {section === "privacy" && <PrivacySettings />}
          {section === "intelligence" && <IntelligenceSettings />}
          {section === "about" && <AboutSettings />}
        </section>
      </div>
    </main>
  );
}
