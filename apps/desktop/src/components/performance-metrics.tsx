import { useEffect, useState } from "react";

/** Mounted only while the developer display is enabled. */
export function PerformanceMetrics() {
  const [sample, setSample] = useState<{ fps: number; milliseconds: number } | null>(null);
  useEffect(() => {
    let request = 0;
    let start: number | undefined;
    let frames = 0;
    const measure = (now: number) => {
      if (document.hidden) {
        start = undefined;
        frames = 0;
      } else if (start === undefined) {
        start = now;
      } else {
        frames++;
        const elapsed = now - start;
        if (elapsed >= 1000) {
          setSample({ fps: Math.round((frames * 1000) / elapsed), milliseconds: elapsed / frames });
          start = now;
          frames = 0;
        }
      }
      request = requestAnimationFrame(measure);
    };
    request = requestAnimationFrame(measure);
    return () => cancelAnimationFrame(request);
  }, []);
  return (
    <span className="performance-metrics" title="UI animation frame timing · not engine latency">
      {sample ? `${sample.fps} fps · ${sample.milliseconds.toFixed(1)} ms/frame` : "Measuring UI…"}
    </span>
  );
}
