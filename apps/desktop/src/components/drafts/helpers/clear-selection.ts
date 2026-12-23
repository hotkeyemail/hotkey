import { collapsed } from "../../../lib/list-selection";
import type { ListPosition } from "../../list-navigation/helpers/list-step";

export function clearSelection({ key }: ListPosition): ListPosition {
  return { key, list: collapsed(key) };
}
