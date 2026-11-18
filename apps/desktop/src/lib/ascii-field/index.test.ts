import { expect, test } from "bun:test";
import { ASCII_RAMP, rampIndex, sampleField } from "./index";

test("field values stay within [0, 1] across space and time", () => {
  for (let x = 0; x < 1600; x += 97) {
    for (let y = 0; y < 900; y += 83) {
      for (const seconds of [0, 1.5, 60, 3600]) {
        const value = sampleField(x, y, seconds);
        expect(value).toBeGreaterThanOrEqual(0);
        expect(value).toBeLessThanOrEqual(1);
      }
    }
  }
});

test("the field is deterministic and drifts over time", () => {
  expect(sampleField(300, 200, 4)).toBe(sampleField(300, 200, 4));
  expect(sampleField(300, 200, 4)).not.toBe(sampleField(300, 200, 9));
});

test("ramp index clamps to the glyph range", () => {
  expect(rampIndex(-1, ASCII_RAMP.length)).toBe(0);
  expect(rampIndex(0, ASCII_RAMP.length)).toBe(0);
  expect(rampIndex(1, ASCII_RAMP.length)).toBe(ASCII_RAMP.length - 1);
  expect(rampIndex(7, ASCII_RAMP.length)).toBe(ASCII_RAMP.length - 1);
});
