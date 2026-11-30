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
    <div className="console-ascii" aria-hidden="true">
      <pre>{artwork}</pre>
    </div>
  );
}
