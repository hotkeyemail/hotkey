/**
 * Sender brand icon resolution.
 *
 * Priority: BIMI logo (future) → Google favicon service → null (show initials).
 *
 * The service answers 404 for domains without an icon, so a failed load means
 * "show initials". Subdomains such as notifications.example.com usually have no
 * icon of their own, so the parent domain is tried second. Results are
 * remembered for the session, and concurrent requests for a domain share one
 * load. Privacy cost: Google learns which sender domains the user reads; see
 * the roadmap item to route this through a Hotkey relay.
 */
/** Extract the RFC-5321 domain or brand name from a sender string. */
export function senderDomain(sender: string): string | null {
  if (!sender || sender.trim().length === 0) {
    return null;
  }

  // 1. Structured address: "Name · user@example.com" or plain "user@example.com"
  const address = sender.includes(" · ") ? sender.split(" · ")[1] : sender;
  const at = address?.lastIndexOf("@") ?? -1;
  if (at >= 0) {
    const domain = address
      .slice(at + 1)
      .trim()
      .toLowerCase();
    return domain.length > 0 ? domain : null;
  }

  // 2. Direct domain name: "example.com"
  const trimmed = sender.trim().toLowerCase();
  if (trimmed.includes(".") && !trimmed.includes(" ")) {
    return trimmed;
  }

  // 3. Fallback for legacy already-synced messages without address (e.g. "Vercel", "Anthropic Ireland, Limited")
  const brand = trimmed.split(/[\s,]+/)[0].replace(/[^a-z0-9]/g, "");
  if (brand.length >= 3 && brand.length <= 30) {
    return `${brand}.com`;
  }

  return null;
}

/** Loads an image and reports whether it loaded. Injected so tests need no DOM. */
export type ImageLoader = (url: string) => Promise<boolean>;

const MAX_CONCURRENT_PRELOADS = 4;
const ICON_SIZE_PX = 64;

/** Resolved icon URLs by domain; null means no icon exists. */
const resolvedIcons = new Map<string, string | null>();
const pendingResolutions = new Map<string, Promise<string | null>>();

function iconServiceUrl(domain: string): string {
  const query = new URLSearchParams({
    client: "SOCIAL",
    type: "FAVICON",
    fallback_opts: "TYPE,SIZE,URL",
    size: String(ICON_SIZE_PX),
    url: `http://${domain}`,
  });
  return `https://t1.gstatic.com/faviconV2?${query}`;
}

/** The domain itself, then its parent when it is a subdomain (a.b.com → b.com). */
function candidateDomains(domain: string): string[] {
  const labels = domain.split(".");
  if (labels.length <= 2) {
    return [domain];
  }
  return [domain, labels.slice(1).join(".")];
}

function loadImageInBrowser(url: string): Promise<boolean> {
  return new Promise((resolve) => {
    const image = new Image();
    image.referrerPolicy = "no-referrer";
    image.onload = () => resolve(true);
    image.onerror = () => resolve(false);
    image.src = url;
  });
}

async function findIcon(domain: string, loadImage: ImageLoader): Promise<string | null> {
  for (const candidate of candidateDomains(domain)) {
    const url = iconServiceUrl(candidate);
    if (await loadImage(url)) {
      return url;
    }
  }
  return null;
}

/**
 * The icon URL if this domain was already resolved: a string or null for
 * "none", and undefined when it has not been resolved yet.
 */
export function cachedIcon(domain: string): string | null | undefined {
  return resolvedIcons.get(domain);
}

/** Resolves a domain's icon URL, loading it once so the webview has it cached. */
export function resolveIcon(
  domain: string,
  loadImage: ImageLoader = loadImageInBrowser,
): Promise<string | null> {
  const known = resolvedIcons.get(domain);
  if (known !== undefined) {
    return Promise.resolve(known);
  }

  const pending = pendingResolutions.get(domain);
  if (pending) {
    return pending;
  }

  const resolution = findIcon(domain, loadImage).then((url) => {
    resolvedIcons.set(domain, url);
    pendingResolutions.delete(domain);
    return url;
  });
  pendingResolutions.set(domain, resolution);
  return resolution;
}

/**
 * Warms the icon cache for the given senders so the reader can show icons
 * without waiting. Concurrency is bounded and stops once the signal aborts.
 */
export async function preloadIcons(
  senders: string[],
  signal: AbortSignal,
  loadImage: ImageLoader = loadImageInBrowser,
): Promise<void> {
  const domainsToLoad = new Set<string>();
  for (const sender of senders) {
    const domain = senderDomain(sender);
    if (domain && !resolvedIcons.has(domain)) {
      domainsToLoad.add(domain);
    }
  }

  const queue = [...domainsToLoad];
  async function work(): Promise<void> {
    for (let domain = queue.shift(); domain !== undefined; domain = queue.shift()) {
      if (signal.aborted) {
        return;
      }
      await resolveIcon(domain, loadImage);
    }
  }

  const workerCount = Math.min(MAX_CONCURRENT_PRELOADS, queue.length);
  await Promise.all(Array.from({ length: workerCount }, work));
}

/** Clear the in-memory icon state. */
export function clearIconCache(): void {
  resolvedIcons.clear();
  pendingResolutions.clear();
}
