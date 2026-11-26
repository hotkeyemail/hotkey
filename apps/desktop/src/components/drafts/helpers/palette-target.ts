export function draftPaletteTarget<Draft extends { id: string }>(
  drafts: readonly Draft[],
  focusedId: string | null,
  openId: string | null,
): Draft | undefined {
  return (
    drafts.find(({ id }) => id === focusedId) ?? drafts.find(({ id }) => id === openId) ?? drafts[0]
  );
}
