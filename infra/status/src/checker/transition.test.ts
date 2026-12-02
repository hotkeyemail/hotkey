import { describe, expect, test } from "bun:test";
import { type MonitorState, nextState } from "./transition";
import type { Outcome } from "./types";

function replay(outcomes: readonly Outcome[]): MonitorState[] {
  const states: MonitorState[] = [];
  let previous: MonitorState | null = null;
  outcomes.forEach((outcome, index) => {
    previous = nextState(previous, outcome, index).state;
    states.push(previous);
  });
  return states;
}

describe("nextState", () => {
  test("a first successful check starts up without a change", () => {
    const { state, change } = nextState(null, "up", 10);
    expect(state.state).toBe("up");
    expect(change).toBeNull();
  });

  test("one failure is degraded and three consecutive failures are down", () => {
    const states = replay(["up", "down", "down", "down"]).map((state) => state.state);
    expect(states).toEqual(["up", "degraded", "degraded", "down"]);
  });

  test("the third failure opens an incident", () => {
    let previous = nextState(null, "up", 0).state;
    previous = nextState(previous, "down", 1).state;
    previous = nextState(previous, "down", 2).state;
    const { change } = nextState(previous, "down", 3);
    expect(change).toEqual({
      from: "degraded",
      to: "down",
      at: 3,
      opensIncident: true,
      closesIncident: false,
    });
  });

  test("a failure between failures does not reset to up", () => {
    const states = replay(["down", "up", "down"]).map((state) => state.state);
    expect(states).toEqual(["degraded", "up", "degraded"]);
  });

  test("down needs two consecutive successes to recover and then closes the incident", () => {
    const down = replay(["down", "down", "down"]).at(-1) as MonitorState;
    const first = nextState(down, "up", 10);
    expect(first.state.state).toBe("down");
    expect(first.change).toBeNull();
    const second = nextState(first.state, "up", 11);
    expect(second.state.state).toBe("up");
    expect(second.change).toMatchObject({ from: "down", to: "up", closesIncident: true });
  });

  test("a failure while recovering restarts the success count", () => {
    const down = replay(["down", "down", "down"]).at(-1) as MonitorState;
    const recovering = nextState(down, "up", 10).state;
    const failed = nextState(recovering, "down", 11).state;
    expect(failed.state).toBe("down");
    expect(nextState(failed, "up", 12).state.state).toBe("down");
  });

  test("a slow check degrades without counting as a failure", () => {
    const { state } = nextState(nextState(null, "up", 0).state, "degraded", 1);
    expect(state).toMatchObject({ state: "degraded", consecutiveFailures: 0 });
  });

  test("changedAt moves only when the state changes", () => {
    const first = nextState(null, "up", 5).state;
    expect(nextState(first, "up", 9).state.changedAt).toBe(5);
    expect(nextState(first, "down", 9).state.changedAt).toBe(9);
  });
});
