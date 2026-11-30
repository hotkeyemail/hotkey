const artwork = Array.from({ length: 42 }, (_, row) =>
  Array.from({ length: 84 }, (_, column) => {
    const x = (column - 42) / 2;
    const y = row - 21;
    const distance = Math.hypot(x, y);
    const wave = Math.sin(distance * 1.48 + Math.atan2(y, x) * 4);
    if (distance > 20 || distance < 3 || wave < -0.5) {
      return " ";
    }
    return ".:+*#"[Math.min(4, Math.floor((wave + 0.5) * 3.3))];
  }).join(""),
).join("\n");

export function AsciiBackground() {
  return (
    <div
      className="grid h-40 place-items-center overflow-hidden bg-primary text-primary-foreground md:h-auto"
      aria-hidden="true"
    >
      <pre className="m-0 text-[7px] leading-[1.2] md:text-[clamp(5px,0.87vw,14px)] motion-safe:animate-[console-ascii-reveal_850ms_ease-out_both]">
        {artwork}
      </pre>
    </div>
  );
}
