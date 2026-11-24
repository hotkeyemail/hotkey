export type StepDirection = "forward" | "backward";

export type Arrival = { kind: "chosen" } | { kind: "stepped" | "jumped"; direction: StepDirection };

export const chosen: Arrival = { kind: "chosen" };
