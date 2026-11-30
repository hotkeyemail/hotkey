import logo from "./assets/hotkey.png";

export function ConsoleBrand() {
  return (
    <span className="inline-flex items-center gap-2.5 font-semibold">
      <img src={logo} alt="Hotkey" width={26} height={26} className="size-6.5" />
      Console
    </span>
  );
}
