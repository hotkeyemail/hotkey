import { collapsed } from "../../../lib/list-selection";
import type { ListPosition } from "../../list-navigation/hooks/use-list-navigation";

export function clearSelection({ key }: ListPosition): ListPosition {
  return { key, list: collapsed(key) };
}
