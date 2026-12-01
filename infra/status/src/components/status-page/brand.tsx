import { Link } from "@tanstack/react-router";
import logoOnDark from "../../assets/logo-glyph-dark.svg";
import logoOnLight from "../../assets/logo-glyph-light.svg";

export function Brand() {
  return (
    <Link
      to="/"
      className="inline-flex items-center gap-2 text-sm font-medium leading-none tracking-tight"
    >
      <img src={logoOnLight} alt="" className="on-light size-4 shrink-0" />
      <img src={logoOnDark} alt="" className="on-dark size-4 shrink-0" />
      Hotkey Services Status
    </Link>
  );
}
