import { Link } from "@tanstack/react-router";
import logoOnDark from "../../assets/logo-glyph-dark.svg";
import logoOnLight from "../../assets/logo-glyph-light.svg";

export function Brand() {
  return (
    <Link to="/" className="flex h-full items-center gap-3 text-sm font-medium tracking-tight">
      <img src={logoOnLight} alt="" className="on-light block size-4 shrink-0" />
      <img src={logoOnDark} alt="" className="on-dark block size-4 shrink-0" />
      <span className="leading-none">Status Page</span>
    </Link>
  );
}
