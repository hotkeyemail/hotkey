import { matchScore } from "../../fuzzy";
import {
  type ActionId,
  actionCatalog,
  applicable,
  type Context,
  type PaletteAction,
} from "../core";
import { actionWeights } from "./weights";

export const EMPTY_QUERY_ROWS = 6;
const EXACT_TITLE_BONUS = 500;
const ALIAS_PENALTY = 50;
const UNAVAILABLE_PENALTY = 10_000;

export type RankInput = {
  context: Context;
  query: string;
  unavailable: (id: ActionId) => string | undefined;
  titles?: Partial<Record<ActionId, string>>;
  offered?: (action: PaletteAction) => boolean;
};

export function eligibleActions(context: Context): PaletteAction[] {
  return actionCatalog.filter(
    (action) => action.id !== "commands" && !action.hideFromPalette && applicable(action, context),
  );
}

function textScore(word: string, action: PaletteAction, customTitle: string | undefined): number {
  const titles = [customTitle, action.title].filter((title) => title !== undefined);
  const best = (texts: string[], penalty: number) =>
    texts.reduce((top, text) => Math.max(top, matchScore(word, text) - penalty), -1);
  return Math.max(best(titles, 0), best(action.aliases ?? [], ALIAS_PENALTY));
}

function typedScore(
  action: PaletteAction,
  words: string[],
  search: string,
  customTitle: string | undefined,
): number | null {
  const scores = words.map((word) => textScore(word, action, customTitle));
  if (scores.some((score) => score < 0)) {
    return null;
  }
  const match = scores.reduce((sum, score) => sum + score, 0) / scores.length;
  const exact = (customTitle ?? action.title).toLowerCase() === search ? EXACT_TITLE_BONUS : 0;
  return match + exact + actionWeights[action.id];
}

export function rankActions(input: RankInput): PaletteAction[] {
  const { context, query, unavailable, titles = {}, offered = () => true } = input;
  const search = query.trim().toLowerCase();
  const candidates = eligibleActions(context).filter(offered);
  const named = (action: PaletteAction) => ({
    ...action,
    title: titles[action.id] ?? action.title,
  });
  if (search === "") {
    return candidates
      .filter((action) => actionWeights[action.id] > 0 && !unavailable(action.id))
      .sort((left, right) => actionWeights[right.id] - actionWeights[left.id])
      .slice(0, EMPTY_QUERY_ROWS)
      .map(named);
  }
  const words = search.split(/\s+/);
  return candidates
    .flatMap((action) => {
      const score = typedScore(action, words, search, titles[action.id]);
      if (score === null) {
        return [];
      }
      return [{ action, score: unavailable(action.id) ? score - UNAVAILABLE_PENALTY : score }];
    })
    .sort((left, right) => right.score - left.score)
    .map((entry) => named(entry.action));
}
