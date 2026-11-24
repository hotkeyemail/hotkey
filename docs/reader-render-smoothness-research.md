# Reader render smoothness: switching between messages

Research date: 2026-11-24. The sections below are the research as written. What shipped
differs in places, and the [outcome](#outcome) records where and why.
Branch context: `fix/reader-scrollbar-gutter` already has `scrollbar-gutter: stable`
(`style.css:707-713`), row prefetch (`use-prefetch-visible-threads.ts`) and a frame that is
`visibility:hidden` until its first height report (`email-html.tsx:194-198`).

## Recommendation

**Do not pool or pre-render frames. Make the switch atomic instead, in three small steps:**

1. **Settle before building.** Debounce the reader's thread (about 120 ms) so held J/K
   builds nothing for rows passed in transit. The mark-read hook already does this with a
   1 s delay (`use-mark-read-on-open.ts:3-9`).
2. **Double-buffer.** Keep the previous conversation on screen. Mount the incoming one
   hidden in the same scroll container at the same width. Swap when its data is loaded and
   its open HTML frames have reported a height, or after a cap (about 250 ms). Reset
   scrollTop on swap.
3. **Height cache** as a cheap add-on. Remember the last settled height per message, so a
   revisited message reserves the right size and a first report that differs by a few
   pixels does not move the page.

Why this over pre-rendering: the visible symptom is the build-up, not the work. Double
buffering removes the build-up for every message, not only pre-warmed ones. Pre-rendering
is the only option that conflicts with a product rule (it would fire remote requests for
mail the person never opened; see option 2). Rust-side pre-computation (option 7) is
rejected for the reasons given there.

Nothing here has been measured. Section "Verification plan" says what to time first;
**run the baseline before step 2**, since steps 1 and 3 are cheap enough to ship without it.

## Where the jank comes from (repo facts)

| Stage | Evidence | Visible effect |
|---|---|---|
| Reader scroll area remounts per conversation | `reader.tsx:188-195` (`key={threadKey}`) | Every switch destroys and recreates all frames, so revisits re-parse too. |
| Thread data arrives after selection | `thread.tsx:37,59-66` (`thread-placeholder`, 68 px) | Placeholder, then content. Prefetch (`use-prefetch-visible-threads.ts:44`) shrinks this for rows that dwelled 150 ms. |
| Frame starts at a guessed 240 px | `email-html.tsx:168,197` | Hidden until first report, so a 240 px blank gap; content below it jumps. |
| Height reports repeat | `email-html.tsx:95-97` (`fit` on script end, `load`, `ResizeObserver`) | The first report can come before images load; later reports grow the frame while it is visible. |
| Entry animations | `expand-in` applies only to a message the person opens later (`thread.tsx:105-107,130`; `style.css:229-238`). `content-in` is used only by `.settings-content` (`style.css:968`). | **Neither animates a thread switch.** Option 4's "shorten the animations" has nothing to remove on this path. |

## Comparison

| # | Option | Benefit | Cost / risk | Repo fit | Verdict |
|---|---|---|---|---|---|
| 1 | Per-message height cache | Fixes revisit and small first-report drift. Does nothing for a first view | Small. Wrong key gives a wrong reserved height | Fits: React-owned UI state, numbers only | **Do, as an add-on** |
| 2 | Pre-rendered or pooled hidden frames | Removes the wait for neighbours | Memory/CPU per frame; **fires remote requests for unopened mail** | **Conflicts** with the privacy rationale (tracking requests) and needs a decision | **Reject** |
| 3 | Double-buffered swap | Removes the visible build for every message; supersedes held J/K naturally | Medium: two layers, scroll reset, focus, a11y, timeout | Fits: UI state only; no security change | **Do (core)** |
| 4 | CSS containment, `content-visibility`, shorter animations | Little for a switch; some for long threads | Low. Unverified inside iframes | Fits | **Skip now; revisit for long threads** |
| 5 | `blob:` URL instead of `srcDoc` | Unproven | Needs `frame-src blob:` in the app CSP, weakening a hardened policy | Poor fit | **Reject** |
| 6 | Prefetch: neighbours and bodies | Neighbours cover keyboard use, which row-visibility prefetch does not | Concurrency and quota; bodies are already in `threadMessages` | Fits if bounded | **Do a bounded neighbour prefetch of data only** |
| 7 | Compute height/recolor/sizing in Rust | Cannot know layout height without layout | New engine contract, hash/CSP churn, no layout engine | Poor fit | **Reject** |
| – | Debounce reader on held J/K | Cuts work and remote requests during rapid movement | Adds a small delay to the settled case | Fits; precedent exists | **Do (first)** |

## Findings per option

### 1. Per-message height cache

- **What to key on.** Document height depends on the column width (reflow and the zoom-to-fit
  loop, `email-html.tsx:22-28`), on the remote images/styles settings (resources change
  layout; the frame already remounts on change, `email-html.tsx:198`), and on the message
  content. It does not depend on dark mode: that script only recolors (`:30-74`).
  Key: `accountId:messageId:remoteImages:remoteStyles:widthBucket`, with width rounded to
  a coarse step (for example 16 px), so a window resize does not reuse a stale height.
- **Content identity.** `MessageDetail.html` is derived at read time and never stored
  (`docs/html-sanitization-dependencies.md:99`). If the sanitizer changes between app
  versions the cache is gone anyway, because it lives in memory only. Do not persist it.
- **Bounding.** A module-level LRU of a few hundred numbers is enough. No mail content, so
  no AGENTS.md diagnostics concern.
- **Use.** Initial `height` from the cache; keep `visibility:hidden` until the first real
  report, so a mismatched guess never shows a half-built message. The report always wins
  (`email-html.tsx:176-179`).
- **Limit.** Zero benefit on the first view of a message. Do not oversell it.
- **Platform basis.** Same idea as `contain-intrinsic-size: auto <length>`, which remembers
  an element's last rendered size ([MDN](https://developer.mozilla.org/en-US/docs/Web/CSS/Reference/Properties/contain-intrinsic-size)).
  This is an analogy only; that property is not applied to the iframe's inner document.

### 2. Pre-rendered or pooled hidden frames

- **Rule check.** The older AGENTS.md line "block remote images by default" is superseded:
  the 2026-11-19 decision makes remote images and styles load by default, with separate
  controls (`docs/decisions.md:1840-1857`; `docs/project-spec.md:74-78`). The remaining
  constraints are scripts disabled, isolation from app commands, and honest explanation
  that remote content can make tracking requests. **Pre-rendering is not forbidden by the
  letter of those rules, but it is a different privacy exposure:** a tracking pixel would
  fire for a message the person never opened. The privacy copy promises exposure on view,
  so this is a product decision, not an engineering detail. It would also fire requests
  for mail in Spam. Not recommended without an explicit decision.
- **If remote images were off for the pre-render** (a pool frame built with
  `remoteImages=false`), the frame would have to be rebuilt when opened, because the CSP is
  fixed at creation (`email-html.tsx:160-161`; the frame is keyed on the policy). That
  loses the benefit.
- **Resource cost.** One frame is a full document, script and style engine. A pool for the
  visible list (dozens of rows) is unbounded in practice; a pool of N neighbours still needs
  eviction and cancellation rules (AGENTS.md "bound queues and concurrency"). I could not
  verify WKWebView's per-iframe memory from a primary source; measure it (plan below).
- **Sandbox/CSP.** Unchanged if the same `EmailHtml` is used, but a pool means long-lived
  frames and long-lived `message` listeners. Each `EmailHtml` registers a window listener
  (`email-html.tsx:171-192`) and filters by `event.source`.

### 3. Double-buffered frame swap

- **Shape.** In `reader.tsx`, hold `committedKey` and `incomingKey`. Render the committed
  conversation as today. Render the incoming one in the same `.reader-scroll`, absolutely
  positioned (`inset:0`), `visibility:hidden`, `inert`, `aria-hidden`. Use a Map or counter
  in a small `lib/` hook for readiness, fed by the data (`thread.isSuccess`) and by each
  open `EmailHtml` calling an `onFirstHeight` prop.
- **Why `visibility:hidden` and not `display:none`.** `display:none` removes layout, so the
  frame would have no width and `fit` (`email-html.tsx:22-28`) would measure the wrong
  thing. Hidden elements still take layout space. (This is standard CSS behaviour; I did
  not find a WKWebView-specific caveat to cite.)
- **Swap rule.** Ready when data is loaded, and every expanded HTML message has reported
  once, or when the cap fires. Reset `scrollTop` to 0 on swap (today achieved by remount,
  `reader.tsx:188`). Move focus rules and `useSubjectScrolledAway` (`reader.tsx:249-275`) to
  the committed layer only.
- **Keyboard.** With held J/K the incoming key changes before the previous incoming
  finishes; discard it. Only the last one ever swaps. Combined with the debounce this builds
  almost nothing in transit.
- **React primitives.** `useDeferredValue` renders the old value first and then the new one
  in the background, interruptibly ([React docs](https://react.dev/reference/react/useDeferredValue)).
  That defers React rendering, but an iframe load is not something React can wait on, so
  it cannot replace the readiness handshake. `<Activity>` and View Transitions appear in
  [React Labs](https://react.dev/blog/2025/04/23/react-labs-view-transitions-activity-and-more).
  I did not read that page in detail, so I do not recommend building on them without a
  spike.
- **TanStack Query.** `placeholderData: keepPreviousData` keeps the last data visible while a
  new key loads and exposes `isPlaceholderData`
  ([migration guide](https://tanstack.com/query/latest/docs/framework/react/guides/migrating-to-v5)).
  It would work for the data half. It cannot be used as-is, because the old thread would then
  show under the new subject and actions; the committed layer must own its own data.
  Render the committed layer from its own `threadQuery`, as now.
- **Risk.** Selection and the toolbar (`message` prop) already change immediately. The
  header, subject and actions should keep following selection, with only the body region
  trailing by under the cap. A product call is needed on whether the subject in the
  scroll area trails or switches at once (see open decisions).

### 4. CSS containment, `content-visibility`, animations

- `content-visibility: auto` lets the browser skip layout and paint of offscreen content;
  paired with `contain-intrinsic-size: auto <len>` it remembers the last real size
  ([MDN content-visibility](https://developer.mozilla.org/en-US/docs/Web/CSS/Reference/Properties/content-visibility),
  [MDN contain-intrinsic-size](https://developer.mozilla.org/en-US/docs/Web/CSS/Reference/Properties/contain-intrinsic-size)).
  WebKit shipped it in Safari 18.0
  ([WebKit](https://webkit.org/blog/15865/webkit-features-in-safari-18-0/)).
  Whether WKWebView in this app's minimum macOS has it, and whether it stops script and
  layout inside a skipped iframe's document, **I could not verify from a primary source**.
- It could help long threads, where many expanded messages each hold a live frame. It does
  nothing for the single-message switch.
- `scrollbar-gutter: stable` only reserves space with classic scrollbars, and has no effect
  with overlay scrollbars ([MDN](https://developer.mozilla.org/en-US/docs/Web/CSS/Reference/Properties/scrollbar-gutter)).
  `.reader-scroll` sets `scrollbar-width: thin`; check on a real Mac with both scrollbar
  settings whether the gutter matters. Not an iframe problem.
- Animations: see "Where the jank comes from". Nothing on the thread-switch path animates.
  `data-motion` and `prefers-reduced-motion` already gate the others.

### 5. `srcDoc` vs `blob:` vs other

- `srcdoc` overrides `src`, needs `&` and `"` escaped (React does this) and, without
  `sandbox`, shares the parent's origin
  ([MDN iframe](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/iframe)).
  This app sandboxes with `allow-scripts` only (`email-html.tsx:200`), so the frame is
  opaque-origin.
- CSP3 says documents from local schemes (srcdoc, `blob:`, `data:`, `about:blank`)
  inherit a copy of the creator's policies
  ([CSP3](https://www.w3.org/TR/CSP3/)). That is why the app CSP also lists the frame script's
  hash (`tauri.conf.json:32`; `decisions.md:1895-1896`).
- A `blob:` iframe is a navigation, unlike `srcdoc`. The app CSP sets `frame-src 'none'`
  (`tauri.conf.json:32`), and the decision record notes it would block frame navigation
  (`decisions.md:1901-1902`). A `blob:` frame would need `frame-src blob:`; I expect that
  from CSP3 but did not run it. It widens the app policy to every blob an injected script
  could create.
- No evidence in sources I could reach that `blob:` parses faster than `srcdoc`. Both are
  in-process. I did not find a WebKit primary source on this either way. Measure before any
  change (plan below). The expected win is not worth a CSP change.
- `loading="lazy"` on iframes defers load until near the viewport and only when JavaScript is
  enabled ([MDN](https://developer.mozilla.org/en-US/docs/Web/API/HTMLIFrameElement/loading)).
  Useful only for long threads, and it is a hint.

### 6. Prefetch strategy

- The existing row-visibility prefetch (`use-prefetch-visible-threads.ts:5-8,40-47`) uses
  150 ms dwell and a 120 px margin. A fresh query is not refetched; `threadQuery` has
  `staleTime` 30 s and `gcTime` 60 s (`lib/mail/index.ts:140`). TanStack's guide confirms a
  prefetch only runs when the cached data is older than the staleTime in effect
  ([guide](https://tanstack.com/query/latest/docs/framework/react/guides/prefetching)).
  Note the page also says newer docs prefer `queryClient.query` over `prefetchQuery`;
  the pinned version is `@tanstack/react-query` 5.108.0 (`package.json:30`), and I did not
  check that API there.
- **Gap:** keyboard users move the selection and the list scrolls in steps
  (`index.tsx:508-518`), so rows in view are often already prefetched, but the rows just
  beyond the viewport edge only partly (120 px margin).
- **Proposal:** on selection settle, prefetch the next 2 and the previous 1 conversations
  by list order (`entries[i±n]`), data only, through the same `threadQuery`. Bound at 3 in
  flight; cancel on selection change (a stale prefetch is harmless, but it must not queue).
  Message bodies are already part of `threadMessages` (`thread.tsx:37,180-186`), so there is
  no separate body prefetch; a body that has not downloaded is a provider request
  (`thread.tsx:170-176`). **Do not** pre-request bodies or attachments for neighbours: it
  spends provider quota, and the roadmap holds a per-account budget
  (`roadmap.md:302`). Raise that as a decision if wanted.
- Prefetched data is data, not remote content, so the privacy concern in option 2 does not
  apply.
- TanStack's `gcTime` of 60 s means a neighbour prefetched but not opened vanishes after a
  minute; fine.

### 7. Moving work into Rust

- Height cannot be computed ahead of time: it needs a layout engine, the real column width,
  fonts and remote resources. Any estimate would be wrong for exactly the messages that
  cause jumps.
- Dark-mode recolor depends on computed styles (`email-html.tsx:52-74`) and must follow the
  live `prefers-color-scheme` (`:79-82`). Doing it in Rust would mean parsing and
  cascading CSS in the engine, a new sanitizer-adjacent surface. The sanitizer is
  deliberately small and approved (`html-sanitization-dependencies.md`). Not worth it.
- Image sizing: the sanitizer could add explicit `width`/`height` for inline data images
  it already decodes (`crates/engine/src/html.rs`, inline CID parts up to 1 MiB each).
  That is the one narrow, safe pre-processing candidate, but it only helps when the image
  has no declared size, and remote images cannot be sized this way. Park it; measure first.
- Any change to `FRAME_SCRIPT` changes `FRAME_SCRIPT_HASH` and requires updating both CSPs
  (`email-html.test.tsx:7-14`; `tauri.conf.json:32,34`). That is a coordination cost, not
  a blocker.

### Debouncing held J/K

- Each j/k sets the selection immediately (`index.tsx:508-518`), and the reader shows
  `selected`. Key repeat then mounts a new `ThreadView` and a new frame set on every
  repeat, even ones that are replaced right away.
- Debounce the reader's input (not the list selection or the scroll-into-view), so the row
  highlight stays within the 50 ms feedback target (`project-spec.md:88`). A 120 ms settle
  is a starting guess; tune it from the baseline. `useDeferredValue` is the React-native way
  for a value, but a timer is simpler and also gates the remote requests.
- Side benefit: fewer remote requests for mail passed in transit.

## Risks and open decisions

1. **Decision: should the incoming message body trail selection by up to the cap?** The
   subject/toolbar update at once; the body swaps when ready. Needs a product call on the
   cap and whether to show a quiet loading cue after it.
2. **Decision: remote content on unopened mail.** Pre-rendering and body pre-requests are
   rejected here. If wanted, record a decision first. Link it to the 2026-11-19 policy
   decision and the privacy copy.
3. **Dependencies.** None of the recommended steps needs an external dependency. Nothing here
   adds one. `useDeferredValue`, `startTransition`, `IntersectionObserver` and `Map` are
   all in React 19.3.1 or the platform.
4. **Security.** No change to `sandbox`, the frame CSP or the app CSP in the recommended
   steps. Option 5 would change the app CSP and is rejected. The new `onFirstHeight`
   callback uses the already-validated height path (`email-html.tsx:176-179`).
5. **Accessibility.** The hidden layer must be `inert` and `aria-hidden` so screen readers
   do not read two threads, and the loading status text (`thread.tsx:61-63`) should only
   announce for the committed layer. Needs VoiceOver evidence (AGENTS.md: record
   accessibility evidence).
6. **Memory.** One extra live thread at a time (typically one to a few frames). Measure.
7. **Unverified.** WKWebView memory per frame and iframe parse timing. `content-visibility`
   inside iframes. WKWebView behaviour when a hidden iframe is `visibility:hidden` with
   respect to script and layout (standard CSS says it lays out; no WebKit page cited).
   `queryClient.query` vs `prefetchQuery` on 5.108.0.

## Implementation plan (small commits, one PR, draft until verified)

1. `feat(desktop): settle the reader on a conversation before building it`: a
   `useSettledKey` hook (timer, cancel on change) in `components/inbox/` or `lib/`, test
   with fake timers; used for the reader's `threadKey` only.
2. `feat(desktop): remember each message's frame height`: height-cache module with a
   bounded LRU and tests (key, bucket, eviction); `EmailHtml` takes the initial height from
   it and reports first height through a new `onFirstHeight` prop. Extend
   `email-html.test.tsx`; the hash test is untouched because `FRAME_SCRIPT` does not change.
3. `feat(desktop): keep the open conversation until the next one is ready`: the committed and
   incoming layers in `reader.tsx`, the readiness hook, scroll reset, `inert`, cap timer;
   tests with fake providers for "swap on ready", "swap on cap", "superseded incoming
   is dropped", "error shows at once".
4. `feat(desktop): read neighbouring conversations ahead`: bounded neighbour prefetch hook
   beside `use-prefetch-visible-threads.ts`; tests for the bound and for cancel on change.
5. Docs: add the decision about the trailing body and the verification evidence to
   `docs/decisions.md` and `docs/development.md` if accepted.

Each step is independently shippable, so stop after 1 and 2 if measurement says it is
enough.

## Verification plan

Run on the real app (`bun run tauri dev` is dev only; use a release build for numbers),
macOS, with the maintainer's dataset. Record hardware, OS, build mode, cold or warm, and
distributions, as `project-spec.md:91` requires. No measurement has been done for this note.

1. **Baseline, before any change.** Time from selection to (a) data present, (b) first frame
   report, (c) last height change within 1 s. Use `performance.mark` around
   `setSelectedKey` (`index.tsx:515`), thread render, and the first `hotkeyEmailHeight`
   message (`email-html.tsx:176`); count height reports per frame. Do this for a
   plain-text, a typical HTML, an image-heavy HTML and a many-message thread; first view
   and revisit.
2. **Layout shift.** Observe `layout-shift` entries in the parent document
   (PerformanceObserver) during the switch. Only parent shifts are visible; the frame's
   internal growth shows up as the frame height changing, so also log those.
3. **Visual evidence.** Screen-record a held J (about 30 repeats) and a single J, before
   and after, at 60 fps, and compare frame by frame.
4. **Resource cost.** Activity Monitor or `footprint` for the web content process after 50
   switches, before and after step 3. Compare against a build with an extra live thread.
5. **Remote requests.** Serve a synthetic message's image over HTTPS on localhost, as
   `apps/desktop/scripts/html-isolation/fixtures.tsx` does (the frame never loads `http:`
   images, so an HTTP fixture would show no request for an unrelated reason), with remote
   images on. First open the message directly and confirm the request occurs: that is the
   positive control. Then pass a second copy of the message, with a fresh image URL, in
   transit with held J/K and confirm it is not requested. Use a fresh URL, or serve the image
   with `Cache-Control: no-store`, so a response cached by the positive control cannot make
   the transit check pass. Check separately that a message two places from the selection is
   requested once the selection rests, which is the neighbour build the outcome section
   adopts.
6. **Checks.** `bun run verify` and `bun run test`; Rust untouched. Add native checks for
   keyboard focus and VoiceOver on the swapped layers.

## Outcome

Built in `lib/reader-swap` and `components/inbox/reader*.tsx`: a selection reached by stepping
through the list settles (160 ms) and a chosen one does not, the next conversation is built
behind the one on screen and replaces it when its frames have loaded and been sized and its
attachments are known (cap 300 ms), and the four conversations ahead of the selection are built
once nothing else is being built. A selection withheld while a key is held is shown from the
list's own data until it is built. The height cache (option 1) was not built. The
[later decisions](decisions.md) record the changes since this note was written.

Differences from the plan above, each from measurement or use:

- **Neighbours are built ahead, which this note advised against.** The user decided to accept
  the remote-content exposure; see the 2026-11-24 entry in [decisions](decisions.md). They follow
  the selection once it has rested 110 ms, so a held key builds nothing.
- **The cap was 800 ms, not 250 ms, at first.** A swap before a remote image arrives lets the
  image push the page down (+200 px in the WebKit check below). It is now 300 ms.
- **Readiness waits for the frame's `load` event, not its first height report,** and for the
  attachment list. Both used to arrive after the swap.
- **Layers are held in an order that depends only on the conversation.** Ordering them by role
  made React move iframes on every selection, and a moved iframe reloads. A browser run showed
  18 frames added and removed over 6 steps where about 6 were needed.

Measured in a native WKWebView on the maintainer's Mac (synthetic 40-section mail, a remote
image delayed 300 ms, medians of 4 runs): a cold frame reports its first height in about
20 ms; the late image finishes loading at about 340 ms and grows the page; a frame that is
`visibility:hidden`, `opacity:0` or off-screen reports the same heights at the same times as a
visible one. In the engine, `sanitize` takes 1 to 8 ms for 5 to 200 KB in a release build (3 to
65 ms in a debug build). The remaining unverified items in the risks section stand.
