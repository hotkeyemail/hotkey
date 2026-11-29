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
const SUGGESTION_BASE_WEIGHT = 60;

export type RankedAction = PaletteAction & { matchedAlias?: string };

export type RankInput = {
  context: Context;
  query: string;
  unavailable: (id: ActionId) => string | undefined;
  titles?: Partial<Record<ActionId, string>>;
  offered?: (action: PaletteAction) => boolean;
  actionBoosts?: ActionBoosts;
};

export type ActionBoosts = Partial<Record<ActionId, number>>;

function weightOf(id: ActionId, boosts: ActionBoosts | undefined): number {
  return actionWeights[id] + (boosts?.[id] ?? 0);
}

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
  boosts: ActionBoosts | undefined,
): TypedMatch | null {
  const matches = words.map((word) => wordMatch(word, action, customTitle));
  if (matches.some((match) => match.score < 0)) {
    return null;
  }
  const total = matches.reduce((sum, match) => sum + match.score, 0) / matches.length;
  const exact = (customTitle ?? action.title).toLowerCase() === search ? EXACT_TITLE_BONUS : 0;
  return {
    score: total + exact + weightOf(action.id, boosts),
    matchedAlias: matches.find((match) => match.alias !== undefined)?.alias,
  };
}

type ScoredAction = { action: RankedAction; score: number };

function scoreActions(input: RankInput): ScoredAction[] {
  const { context, query, unavailable, titles = {}, offered = () => true, actionBoosts } = input;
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
      .map((action) => ({ action: named(action), score: weightOf(action.id, actionBoosts) }));
  }
  const words = search.split(/\s+/);
  return candidates.flatMap((action) => {
    const match = typedMatch(action, words, search, titles[action.id], actionBoosts);
    if (match === null) {
      return [];
    }
    const score = unavailable(action.id) ? match.score - UNAVAILABLE_PENALTY : match.score;
    return [{ action: named(action, match.matchedAlias), score }];
  });
}

function byScore<Entry extends { score: number }>(left: Entry, right: Entry): number {
  return right.score - left.score;
}

export function rankActions(input: RankInput): RankedAction[] {
  const ranked = scoreActions(input).sort(byScore);
  const shown = input.query.trim() === "" ? ranked.slice(0, EMPTY_QUERY_ROWS) : ranked;
  return shown.map((entry) => entry.action);
}

export type PaletteSuggestion = {
  id: string;
  title: string;
  evidence: string;
  icon?:
    | "draft"
    | "send"
    | "discard"
    | "unsubscribe"
    | "calendar"
    | "search"
    | "meeting"
    | "reminder"
    | "attachment"
    | "link";
  confidence: number;
  /** Added to the score when the on-device model chose this row's intent. */
  boost?: number;
  /** A row that exists only because the model suggested it. */
  fromModel?: boolean;
  keywords: readonly string[];
};

export type PaletteItem =
  | { kind: "action"; action: RankedAction }
  | { kind: "suggestion"; suggestion: PaletteSuggestion };

function suggestionScore(
  suggestion: PaletteSuggestion,
  words: string[],
  search: string,
): number | null {
  const scores = words.map((word) =>
    Math.max(
      matchScore(word, suggestion.title),
      ...suggestion.keywords.map((keyword) => matchScore(word, keyword) - ALIAS_PENALTY),
    ),
  );
  if (scores.some((score) => score < 0)) {
    return null;
  }
  const total = scores.reduce((sum, score) => sum + score, 0) / scores.length;
  const exact = suggestion.title.toLowerCase() === search ? EXACT_TITLE_BONUS : 0;
  return total + exact + suggestion.confidence + (suggestion.boost ?? 0);
}

export function rankItems(
  input: RankInput & { suggestions: readonly PaletteSuggestion[] },
): PaletteItem[] {
  const search = input.query.trim().toLowerCase();
  const words = search.split(/\s+/);
  const suggested = input.suggestions.flatMap((suggestion) => {
    const score =
      search === ""
        ? SUGGESTION_BASE_WEIGHT + suggestion.confidence + (suggestion.boost ?? 0)
        : suggestionScore(suggestion, words, search);
    return score === null
      ? []
      : [{ item: { kind: "suggestion", suggestion } satisfies PaletteItem, score }];
  });
  const ranked = [
    ...scoreActions(input).map((entry) => ({
      item: { kind: "action", action: entry.action } satisfies PaletteItem,
      score: entry.score,
    })),
    ...suggested,
  ].sort(byScore);
  const shown = search === "" ? ranked.slice(0, EMPTY_QUERY_ROWS) : ranked;
  return shown.map((entry) => entry.item);
}

/**
 * The model's choices are fixed when the palette opens, so a result that arrives while it
 * is open never moves a row; it applies the next time the palette opens.
 */
export function settleModelRows(
  live: readonly PaletteSuggestion[],
  opened: readonly PaletteSuggestion[],
): PaletteSuggestion[] {
  const known = new Map(opened.map((suggestion) => [suggestion.id, suggestion]));
  return live.flatMap((suggestion) => {
    if (suggestion.fromModel) {
      return known.has(suggestion.id) ? [suggestion] : [];
    }
    const boost = known.get(suggestion.id)?.boost;
    return [{ ...suggestion, boost }];
  });
}
