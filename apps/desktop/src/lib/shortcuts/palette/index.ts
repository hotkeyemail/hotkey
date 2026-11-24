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

export type RankedAction = PaletteAction & { matchedAlias?: string };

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

type WordMatch = { score: number; alias?: string };

function wordMatch(
  word: string,
  action: PaletteAction,
  customTitle: string | undefined,
): WordMatch {
  const titles = [customTitle, action.title].filter((title) => title !== undefined);
  const titleScore = titles.reduce((top, text) => Math.max(top, matchScore(word, text)), -1);
  let best: WordMatch = { score: titleScore };
  for (const alias of action.aliases ?? []) {
    const score = matchScore(word, alias) - ALIAS_PENALTY;
    if (score > best.score) {
      best = { score, alias };
    }
  }
  return best;
}

type TypedMatch = { score: number; matchedAlias?: string };

function typedMatch(
  action: PaletteAction,
  words: string[],
  search: string,
  customTitle: string | undefined,
): TypedMatch | null {
  const matches = words.map((word) => wordMatch(word, action, customTitle));
  if (matches.some((match) => match.score < 0)) {
    return null;
  }
  const total = matches.reduce((sum, match) => sum + match.score, 0) / matches.length;
  const exact = (customTitle ?? action.title).toLowerCase() === search ? EXACT_TITLE_BONUS : 0;
  return {
    score: total + exact + actionWeights[action.id],
    matchedAlias: matches.find((match) => match.alias !== undefined)?.alias,
  };
}

export function rankActions(input: RankInput): RankedAction[] {
  const { context, query, unavailable, titles = {}, offered = () => true } = input;
  const search = query.trim().toLowerCase();
  const candidates = eligibleActions(context).filter(offered);
  const named = (action: PaletteAction, matchedAlias?: string): RankedAction => ({
    ...action,
    title: titles[action.id] ?? action.title,
    matchedAlias,
  });
  if (search === "") {
    return candidates
      .filter((action) => actionWeights[action.id] > 0 && !unavailable(action.id))
      .sort((left, right) => actionWeights[right.id] - actionWeights[left.id])
      .slice(0, EMPTY_QUERY_ROWS)
      .map((action) => named(action));
  }
  const words = search.split(/\s+/);
  return candidates
    .flatMap((action) => {
      const match = typedMatch(action, words, search, titles[action.id]);
      if (match === null) {
        return [];
      }
      const score = unavailable(action.id) ? match.score - UNAVAILABLE_PENALTY : match.score;
      return [{ action, score, matchedAlias: match.matchedAlias }];
    })
    .sort((left, right) => right.score - left.score)
    .map((entry) => named(entry.action, entry.matchedAlias));
}
