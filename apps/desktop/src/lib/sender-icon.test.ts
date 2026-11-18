import { cachedIcon, clearIconCache, preloadIcons, resolveIcon, senderDomain } from "./sender-icon";

describe("senderDomain extraction", () => {
  test("extracts domain from structured address with display name", () => {
    expect(senderDomain("Ana Silva · ana@example.test")).toBe("example.test");
    expect(senderDomain("Vercel · notifications@vercel.com")).toBe("vercel.com");
    expect(senderDomain("Google Security · no-reply@accounts.google.com")).toBe(
      "accounts.google.com",
    );
  });

  test("extracts domain from raw email address", () => {
    expect(senderDomain("ben@example.test")).toBe("example.test");
    expect(senderDomain("support@github.com")).toBe("github.com");
  });

  test("falls back to brand domain for single brand name", () => {
    expect(senderDomain("Vercel")).toBe("vercel.com");
    expect(senderDomain("Anthropic Ireland, Limited")).toBe("anthropic.com");
    expect(senderDomain("Google")).toBe("google.com");
    expect(senderDomain("Apple")).toBe("apple.com");
  });

  test("returns null for empty or invalid senders", () => {
    expect(senderDomain("")).toBeNull();
    expect(senderDomain("   ")).toBeNull();
    expect(senderDomain("ab")).toBeNull();
  });
});

/** Loads successfully only for URLs naming one of the given domains, and records every request. */
function fakeLoader(domainsWithIcons: string[]) {
  const requests: string[] = [];
  const loadImage = async (url: string) => {
    requests.push(url);
    const requested = new URL(url).searchParams.get("url") ?? "";
    return domainsWithIcons.some((domain) => requested === `http://${domain}`);
  };
  return { requests, loadImage };
}

describe("icon resolution", () => {
  test("resolves a domain through the icon service and remembers it", async () => {
    clearIconCache();
    const { requests, loadImage } = fakeLoader(["example.com"]);

    expect(cachedIcon("example.com")).toBeUndefined();
    const url = await resolveIcon("example.com", loadImage);
    expect(url).toContain("t1.gstatic.com/faviconV2");
    expect(cachedIcon("example.com")).toBe(url);

    await resolveIcon("example.com", loadImage);
    expect(requests).toHaveLength(1);
  });

  test("falls back to the parent domain for a subdomain", async () => {
    clearIconCache();
    const { requests, loadImage } = fakeLoader(["vercel.com"]);

    const url = await resolveIcon("notifications.vercel.com", loadImage);
    expect(url).toContain("url=http%3A%2F%2Fvercel.com");
    expect(requests).toHaveLength(2);
  });

  test("remembers domains without an icon", async () => {
    clearIconCache();
    const { requests, loadImage } = fakeLoader([]);

    expect(await resolveIcon("example.com", loadImage)).toBeNull();
    expect(cachedIcon("example.com")).toBeNull();
    await resolveIcon("example.com", loadImage);
    expect(requests).toHaveLength(1);
  });

  test("shares one load between concurrent requests", async () => {
    clearIconCache();
    const { requests, loadImage } = fakeLoader(["example.com"]);

    await Promise.all([
      resolveIcon("example.com", loadImage),
      resolveIcon("example.com", loadImage),
    ]);
    expect(requests).toHaveLength(1);
  });

  test("cannot inject query parameters through a hostile domain", async () => {
    clearIconCache();
    const { requests, loadImage } = fakeLoader([]);

    await resolveIcon("evil.test&size=1", loadImage);
    expect(new URL(requests[0]).searchParams.get("size")).toBe("64");
  });
});

describe("icon preloading", () => {
  test("loads each distinct sender domain once", async () => {
    clearIconCache();
    const { requests, loadImage } = fakeLoader(["vercel.com", "github.com"]);

    await preloadIcons(
      ["Vercel · a@vercel.com", "Vercel · b@vercel.com", "GitHub · noreply@github.com"],
      new AbortController().signal,
      loadImage,
    );
    expect(requests).toHaveLength(2);
    expect(cachedIcon("vercel.com")).not.toBeNull();
    expect(cachedIcon("github.com")).not.toBeNull();
  });

  test("skips domains that are already resolved", async () => {
    clearIconCache();
    const { requests, loadImage } = fakeLoader(["vercel.com"]);
    await resolveIcon("vercel.com", loadImage);

    await preloadIcons(["Vercel · a@vercel.com"], new AbortController().signal, loadImage);
    expect(requests).toHaveLength(1);
  });

  test("stops starting loads once aborted", async () => {
    clearIconCache();
    const { requests, loadImage } = fakeLoader([]);
    const controller = new AbortController();
    controller.abort();

    await preloadIcons(["A · a@one.test", "B · b@two.test"], controller.signal, loadImage);
    expect(requests).toHaveLength(0);
  });

  test("never runs more than the concurrency limit at once", async () => {
    clearIconCache();
    let active = 0;
    let peak = 0;
    const loadImage = async () => {
      active += 1;
      peak = Math.max(peak, active);
      await new Promise((resolve) => setTimeout(resolve, 1));
      active -= 1;
      return false;
    };
    const senders = Array.from({ length: 12 }, (_, index) => `S · s@site${index}.test`);

    await preloadIcons(senders, new AbortController().signal, loadImage);
    expect(peak).toBeLessThanOrEqual(4);
  });
});
