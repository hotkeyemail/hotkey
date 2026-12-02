import { describe, expect, test } from "bun:test";
import { createProbe, type ProbeDependencies, type TcpSocket } from "./probe";
import type { HttpMonitor, TcpMonitor } from "./types";

const http: HttpMonitor = {
  kind: "http",
  icon: "globe",
  id: "a",
  name: "A",
  group: "G",
  url: "https://a.test",
};
const tcp: TcpMonitor = {
  kind: "tcp",
  icon: "globe",
  id: "b",
  name: "B",
  group: "G",
  host: "b.test",
  port: 5432,
};

function dependencies(overrides: Partial<ProbeDependencies>): ProbeDependencies {
  let tick = 0;
  return {
    fetch: async () => new Response("ok", { status: 200 }),
    connect: () => ({ opened: Promise.resolve(), close: async () => undefined }),
    now: () => {
      tick += 100;
      return tick;
    },
    ...overrides,
  };
}

describe("http probe", () => {
  test("a 2xx answer is up with its latency", async () => {
    expect(await createProbe(dependencies({}))(http)).toEqual({ outcome: "up", latencyMs: 100 });
  });

  test("an unexpected status is down", async () => {
    const probe = createProbe(
      dependencies({ fetch: async () => new Response("", { status: 503 }) }),
    );
    expect(await probe(http)).toEqual({ outcome: "down", latencyMs: null });
  });

  test("a specific expected status must match exactly", async () => {
    const probe = createProbe(
      dependencies({ fetch: async () => new Response("", { status: 204 }) }),
    );
    expect((await probe({ ...http, expectedStatus: 204 })).outcome).toBe("up");
    expect((await probe({ ...http, expectedStatus: 200 })).outcome).toBe("down");
  });

  test("a missing body substring is down", async () => {
    const probe = createProbe(dependencies({}));
    expect((await probe({ ...http, bodyIncludes: "ok" })).outcome).toBe("up");
    expect((await probe({ ...http, bodyIncludes: "missing" })).outcome).toBe("down");
  });

  test("a slow answer is degraded", async () => {
    const probe = createProbe(dependencies({}));
    expect(await probe({ ...http, degradedAboveMs: 50 })).toEqual({
      outcome: "degraded",
      latencyMs: 100,
    });
  });

  test("a network error is down", async () => {
    const probe = createProbe(
      dependencies({
        fetch: async () => {
          throw new TypeError("network");
        },
      }),
    );
    expect((await probe(http)).outcome).toBe("down");
  });

  test("a request that outlives its timeout is down", async () => {
    const probe = createProbe(
      dependencies({
        fetch: (_, init) =>
          new Promise((_resolve, reject) => {
            init.signal.addEventListener("abort", () => reject(init.signal.reason));
          }),
      }),
    );
    expect((await probe({ ...http, timeoutMs: 5 })).outcome).toBe("down");
  });
});

describe("tcp probe", () => {
  test("an opened socket is up and is closed", async () => {
    let closed = false;
    const socket: TcpSocket = {
      opened: Promise.resolve(),
      close: async () => {
        closed = true;
      },
    };
    const probe = createProbe(dependencies({ connect: () => socket }));
    expect((await probe(tcp)).outcome).toBe("up");
    expect(closed).toBe(true);
  });

  test("a refused connection is down", async () => {
    const probe = createProbe(
      dependencies({
        connect: () => ({
          opened: Promise.reject(new Error("refused")),
          close: async () => undefined,
        }),
      }),
    );
    expect((await probe(tcp)).outcome).toBe("down");
  });

  test("a socket that never opens is down at the timeout", async () => {
    const probe = createProbe(
      dependencies({
        connect: () => ({ opened: new Promise(() => undefined), close: async () => undefined }),
      }),
    );
    expect((await probe({ ...tcp, timeoutMs: 5 })).outcome).toBe("down");
  });

  test("a pending close cannot hold the timeout result", async () => {
    const probe = createProbe(
      dependencies({
        connect: () => ({
          opened: new Promise(() => undefined),
          close: () => new Promise(() => undefined),
        }),
      }),
    );
    expect((await probe({ ...tcp, timeoutMs: 5 })).outcome).toBe("down");
  });
});
