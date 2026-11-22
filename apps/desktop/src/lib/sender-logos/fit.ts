/**
 * How to place a logo in the avatar tile.
 *
 * Logos arrive in every shape: a dark rounded square, a narrow mark with wide transparent
 * margins, a full-bleed tile. One fixed tile and padding cannot suit them all, so each
 * logo is measured and the tile is chosen to match it.
 */

/** Pixels at least this opaque count as part of the logo. */
const VISIBLE_ALPHA = 24;
/** Pixels at least this opaque count as solid, for judging the edge. */
const SOLID_ALPHA = 200;
/** A logo whose edge is at least this solid is a candidate for a full tile. */
const FILLED_EDGE_SHARE = 0.5;
/**
 * A full tile also covers most of its bounding box: a rounded square covers about 95% of
 * it, a circle 78%, and a mark like an N about half, however solid its outline.
 */
const FILLED_AREA_SHARE = 0.8;
/** A mark this light is lost on white, so it gets a dark tile. */
const LIGHT_MARK_LUMINANCE = 200;
const LIGHT_TILE = "#ffffff";
const DARK_TILE = "#1c1c1e";
/** The margin around a mark, as a share of the tile. */
const MARK_PADDING = 0.16;

export type LogoFit = {
  /** The visible part of the image, without its transparent margins. */
  crop: { x: number; y: number; width: number; height: number };
  /** The tile colour: the logo's own edge colour for a full tile, else light or dark. */
  background: string;
  /** The margin around the crop, as a share of the tile's shorter side. */
  padding: number;
};

type Bounds = { left: number; top: number; right: number; bottom: number };

function visibleBounds(rgba: ArrayLike<number>, width: number, height: number): Bounds | null {
  let left = width;
  let top = height;
  let right = -1;
  let bottom = -1;
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      if ((rgba[(y * width + x) * 4 + 3] ?? 0) >= VISIBLE_ALPHA) {
        left = Math.min(left, x);
        right = Math.max(right, x);
        top = Math.min(top, y);
        bottom = Math.max(bottom, y);
      }
    }
  }
  return right < 0 ? null : { left, top, right, bottom };
}

/** The pixels along the outline of `bounds`. */
function* edgePixels(bounds: Bounds): Generator<[number, number]> {
  const { left, top, right, bottom } = bounds;
  for (let x = left; x <= right; x++) {
    yield [x, top];
    if (bottom > top) {
      yield [x, bottom];
    }
  }
  for (let y = top + 1; y < bottom; y++) {
    yield [left, y];
    if (right > left) {
      yield [right, y];
    }
  }
}

function toHex(channel: number): string {
  return Math.round(channel).toString(16).padStart(2, "0");
}

/**
 * Measures a logo's RGBA pixels, or returns null when nothing in it is visible.
 *
 * A logo that covers most of its bounds with a solid edge is a full tile (Raycast's rounded
 * square, AWS's navy): it fills the tile and the tile takes the edge's colour, so a rounded corner shows no
 * gap. Anything else is a mark on transparency (Netflix's N): it is centred with an even
 * margin on a light tile, or a dark one when the mark itself is light.
 */
export function fitLogo(rgba: ArrayLike<number>, width: number, height: number): LogoFit | null {
  const bounds = visibleBounds(rgba, width, height);
  if (bounds === null) {
    return null;
  }
  const crop = {
    x: bounds.left,
    y: bounds.top,
    width: bounds.right - bounds.left + 1,
    height: bounds.bottom - bounds.top + 1,
  };

  let edge = 0;
  let solid = 0;
  const sum = [0, 0, 0];
  for (const [x, y] of edgePixels(bounds)) {
    edge++;
    const at = (y * width + x) * 4;
    if ((rgba[at + 3] ?? 0) >= SOLID_ALPHA) {
      solid++;
      sum[0] = (sum[0] ?? 0) + (rgba[at] ?? 0);
      sum[1] = (sum[1] ?? 0) + (rgba[at + 1] ?? 0);
      sum[2] = (sum[2] ?? 0) + (rgba[at + 2] ?? 0);
    }
  }
  let visible = 0;
  for (let y = bounds.top; y <= bounds.bottom; y++) {
    for (let x = bounds.left; x <= bounds.right; x++) {
      if ((rgba[(y * width + x) * 4 + 3] ?? 0) >= VISIBLE_ALPHA) {
        visible++;
      }
    }
  }
  const covered = visible / (crop.width * crop.height);
  if (solid / edge >= FILLED_EDGE_SHARE && covered >= FILLED_AREA_SHARE) {
    const [red = 0, green = 0, blue = 0] = sum.map((channel) => channel / solid);
    return { crop, background: `#${toHex(red)}${toHex(green)}${toHex(blue)}`, padding: 0 };
  }

  let weight = 0;
  let luminance = 0;
  for (let y = bounds.top; y <= bounds.bottom; y++) {
    for (let x = bounds.left; x <= bounds.right; x++) {
      const at = (y * width + x) * 4;
      const alpha = rgba[at + 3] ?? 0;
      luminance +=
        alpha *
        (0.2126 * (rgba[at] ?? 0) + 0.7152 * (rgba[at + 1] ?? 0) + 0.0722 * (rgba[at + 2] ?? 0));
      weight += alpha;
    }
  }
  const light = weight > 0 && luminance / weight >= LIGHT_MARK_LUMINANCE;
  return { crop, background: light ? DARK_TILE : LIGHT_TILE, padding: MARK_PADDING };
}
