import { expect, test } from "bun:test";
import { IpcMeasurements, percentile } from "./index";

test("measurement is opt-in and older completions cannot contaminate a new session", () => {
  const measurements = new IpcMeasurements();
  measurements.begin("off", 0)(false, 20);
  expect(measurements.snapshot().completed).toBe(0);
  const stop = measurements.start();
  const stale = measurements.begin("old", 0);
  stop();
  measurements.start();
  stale(true, 50);
  expect(measurements.snapshot()).toEqual({ samples: [], inFlight: 0, completed: 0, failed: 0 });
});

test("tracks concurrency, failures and a bounded history without request data", () => {
  const measurements = new IpcMeasurements();
  measurements.start();
  const finish = measurements.begin("thread_messages", 10);
  expect(measurements.snapshot().inFlight).toBe(1);
  finish(true, 15);
  finish(true, 20);
  for (let i = 0; i < 130; i++) {
    measurements.begin("bridge_ping", 0)(false, i);
  }
  const snapshot = measurements.snapshot();
  expect(snapshot.inFlight).toBe(0);
  expect(snapshot.failed).toBe(1);
  expect(snapshot.completed).toBe(131);
  expect(snapshot.samples).toHaveLength(120);
  expect(
    percentile(
      snapshot.samples.map((sample) => sample.milliseconds),
      0.95,
    ),
  ).toBe(123);
});
