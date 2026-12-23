import { collapsed } from "../../../lib/list-selection";
import type { ListPosition } from "../../../lib/list-step";

export function clearSelection({ key }: ListPosition): ListPosition {
  return { key, list: collapsed(key) };
}
