import logoOnDark from "../../assets/logo-glyph-dark.svg";
import logoOnLight from "../../assets/logo-glyph-light.svg";

export function Brand() {
  return (
    <span className="inline-flex items-center gap-3">
      <img src={logoOnLight} alt="" width={28} height={28} className="on-light size-7" />
      <img src={logoOnDark} alt="" width={28} height={28} className="on-dark size-7" />
      Hotkey Services Status
    </span>
  );
}
