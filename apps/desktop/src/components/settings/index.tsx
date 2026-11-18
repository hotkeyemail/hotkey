import { ChevronRightIcon as ChevronRight } from "@hotkey/ui/icons";
import { getRouteApi } from "@tanstack/react-router";
import { ShortcutEditor } from "../shortcuts/editor";
import { AboutSettings } from "./about";
import { AccountsSettings } from "./accounts";
import { AppearanceSettings } from "./appearance";
import { GeneralSettings } from "./general";
import { LabsSettings } from "./labs";
import { PrivacySettings } from "./privacy";
import { type Section, sections } from "./sections";

const Route = getRouteApi("/_app/settings");
export function Settings() {
  const { section = "general" } = Route.useSearch();
  const navigate = Route.useNavigate();
  const currentSection = sections.find((item) => item.id === section);
  const setSection = (section: Section) => {
    void navigate({ search: (previous) => ({ ...previous, section }) });
  };
  return (
    <main className="settings-page">
      <header className="page-header" data-tauri-drag-region="deep">
        <span>Workspace / Settings</span>
        <span className="demo-pill">Local preferences</span>
      </header>
      <div className="settings-layout">
        <nav aria-label="Settings sections" className="settings-nav">
          <h1>Settings</h1>
          <p>Make yourself at home.</p>
          {sections.map((item) => (
            <button
              type="button"
              key={item.id}
              className={section === item.id ? "active" : ""}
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
          {section === "general" && <GeneralSettings />}
          {section === "accounts" && <AccountsSettings />}
          {section === "appearance" && <AppearanceSettings />}
          {section === "shortcuts" && <ShortcutEditor />}
          {section === "labs" && <LabsSettings />}
          {section === "privacy" && <PrivacySettings />}
          {section === "about" && <AboutSettings />}
        </section>
      </div>
    </main>
  );
}
