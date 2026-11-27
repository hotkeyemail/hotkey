export type Swatch = { label: string; value: string };

export const textColors: readonly Swatch[] = [
  { label: "Gray", value: "#6b7280" },
  { label: "Brown", value: "#92400e" },
  { label: "Red", value: "#dc2626" },
  { label: "Orange", value: "#ea580c" },
  { label: "Green", value: "#15803d" },
  { label: "Blue", value: "#2563eb" },
  { label: "Purple", value: "#7c3aed" },
  { label: "Pink", value: "#db2777" },
];

export const backgroundColors: readonly Swatch[] = [
  { label: "Gray", value: "#e5e7eb" },
  { label: "Brown", value: "#eaddd0" },
  { label: "Red", value: "#fee2e2" },
  { label: "Orange", value: "#ffedd5" },
  { label: "Yellow", value: "#fef08a" },
  { label: "Green", value: "#dcfce7" },
  { label: "Blue", value: "#dbeafe" },
  { label: "Purple", value: "#f3e8ff" },
];

export function matchesColor(current: unknown, swatch: Swatch): boolean {
  if (typeof current !== "string") {
    return false;
  }
  const [, red, green, blue] = /^#(..)(..)(..)$/.exec(swatch.value) ?? [];
  const rgb = [red, green, blue].map((channel) => Number.parseInt(channel ?? "", 16)).join(", ");
  return current.toLowerCase() === swatch.value || current === `rgb(${rgb})`;
}
