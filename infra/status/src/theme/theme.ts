import { createServerFn } from "@tanstack/react-start";
import { getCookie, setCookie } from "@tanstack/react-start/server";

export type Theme = "light" | "dark";

const THEME_COOKIE = "hotkey-theme";
const ONE_YEAR_SECONDS = 365 * 24 * 60 * 60;

export const getTheme = createServerFn({ method: "GET" }).handler((): Theme | null => {
  const value = getCookie(THEME_COOKIE);
  return value === "light" || value === "dark" ? value : null;
});

export const setTheme = createServerFn({ method: "POST" })
  .validator((theme: Theme) => (theme === "dark" ? "dark" : "light"))
  .handler(({ data }) => {
    setCookie(THEME_COOKIE, data, {
      path: "/",
      maxAge: ONE_YEAR_SECONDS,
      sameSite: "lax",
      secure: true,
    });
  });
