import { MoonIcon, SunIcon } from "@hotkey/ui/icons";
import { useRouter } from "@tanstack/react-router";
import { setTheme, type Theme } from "../../theme/theme";

export function ThemeToggle({ theme }: { theme: Theme | null }) {
  const router = useRouter();
  const toggle = async () => {
    const current =
      theme ?? (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");
    await setTheme({ data: current === "dark" ? "light" : "dark" });
    await router.invalidate();
  };
  return (
    <button
      type="button"
      onClick={toggle}
      aria-label="Toggle light and dark theme"
      className="theme-toggle inline-flex size-9 items-center justify-center text-muted-foreground hover:text-foreground"
    >
      <SunIcon aria-hidden="true" className="on-dark size-5" />
      <MoonIcon aria-hidden="true" className="on-light size-5" />
    </button>
  );
}
