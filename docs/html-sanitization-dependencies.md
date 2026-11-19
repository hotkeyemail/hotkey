# HTML sanitization dependency proposal

Status: **approved 2026-11-19 and adopted at exactly 4.2.5.** It serves [workstream W5](engine-completion-plan.md#w5-reading-search-and-organization)
and the [content safety design](email-engine-design.md#content-safety): the engine
produces sanitized HTML with remote resources replaced by placeholders, and the
desktop renders it in a sandboxed frame with a strict content security policy as a
second, independent layer.

Registry and advisory facts were read on 2026-11-19 from crates.io, docs.rs, GitHub
and RustSec. Where a page did not say, this document says "not found". Statements
that are inferences are marked.

> Policy update, 2026-11-19: the original policy below is historical. The user
> requested remote images/styles on by default. The renderer now retains CSS and
> HTTPS resource references inside the opaque sandbox, with independent resource
> CSP controls. See the [implementation decision](decisions.md#desktop-reading-feedback-and-diagnostics-implementation--2026-11-19).
> The sanitizer version and approved dependency graph are unchanged.

## Need

Mail HTML is hostile input: scripts, event handlers, `javascript:` URLs, tracking
pixels, remote stylesheets, SVG and MathML tricks. Hotkey's rules are to disable email
scripting, block remote images by default and isolate rendering. Writing an HTML
sanitizer is a security project of its own, and the engine has no HTML parser today.

## Proposal

Add to `crates/engine`:

```toml
ammonia = "=4.2.5"
```

| Fact | Value (read 2026-11-19) |
| --- | --- |
| Version | 4.2.5, released 2026-11-13 |
| License | MIT OR Apache-2.0 |
| MSRV | 1.85 (the toolchain is newer) |
| Repository | `rust-ammonia/ammonia`; owners on docs.rs: Michael Howell and the `rust-ammonia` team |
| Downloads | about 22.4 million total |
| Last commit | 2026-11-13 (the 4.2.5 release merge) |
| Direct dependencies | `html5ever` 0.40, `cssparser` 0.38 (no default features), `maplit` 1.0, `url` 2 |
| Features | none declared |

**Transitive footprint.** `html5ever 0.40.1` and `cssparser 0.38.0` are already in
`Cargo.lock`, but **no crate in the macOS build compiles them today**, so this adds
code to the build. Resolving the locked entries gives about twelve new compiled
crates: `html5ever`, `markup5ever`, `cssparser`, `phf` with `phf_shared`,
`phf_generator`, `phf_codegen` and `phf_macros`, `string_cache` with
`string_cache_codegen`, and `web_atoms`, plus `ammonia` and `maplit`. `url` is already
approved. The list comes from the lockfile and is confirmed with `cargo tree` on
resolution; licenses of the transitive crates were **not** verified here and are
checked from the registry sources as part of approval, as the
[`mail-parser` approval](dependency-approvals.md#mime-parsing-mail-parser-and-gmail-adapter-scope)
did. The code-generating crates run build scripts, so clean build time grows by an
amount not yet measured.

## Security record

RustSec lists ten advisories for `ammonia`, six of them in 2026. The four most recent
are all fixed by **4.2.5**, the version proposed:

| Advisory | Date | What it was | Patched in the 4.2 line |
| --- | --- | --- | --- |
| RUSTSEC-2026-0533 | 2026-11-13 | Embedded SVG and MathML: a filter that removes the namespace-switching root can leave a gadget that parses differently and runs script (mutation XSS) | 4.2.5 |
| RUSTSEC-2026-0373 | 2026-10-17 | CSS `url(...)` matched case-sensitively, so `URL(...)` escapes URL filtering; impact stated as tracking pixels | 4.2.4 |
| RUSTSEC-2026-0213 | 2026-07-22 | SVG `animate` and `set`: `to`, `from` and `values` were not sanitized as URLs | 4.1.4 and later |
| RUSTSEC-2026-0193 | 2026-06-30 | MathML `annotation-xml`: namespace-incompatible tags not stripped | 4.1.3 and later |

Each page says applications that do not explicitly allow the affected tags (SVG,
MathML) should not be affected, "since none are allowed by default"; the CSS issues
concern `style` attributes, which ammonia drops by default. **That is the basis of the
policy below.** The pages give no severity and no workaround. The changelog also
records that 4.2.2 "was accidentally released with an incomplete fix": a sign of how
subtle this code is, and of why upgrades must be quick and routine. Security fixes
are supported for the 3.3, 4.1 and 4.2 lines only. Affected versions are not a field
on the advisory pages; reading them as "anything below the patched line" is an
inference.

## Policy this proposal assumes

1. **Defaults, plus nothing that the advisories involved.** Use ammonia's default tag
   and attribute allowlists. Never allow `svg`, `math` or any animation element. The
   defaults documented on docs.rs do not allow `svg`, `math`, `style`, `script`,
   `form` or `iframe`, and remove the contents of `script` and `style` elements.
2. **No `style` attributes at first.** The default drops them (not on the default
   attribute lists). Mail will render plainer than in Gmail: newsletters that rely
   on inline styling lose layout. Allowing a vetted set of properties through
   `filter_style_properties` is possible later and is a separate decision, because the
   2026 CSS advisories sit exactly there.
3. **Remote images are not blocked by ammonia's defaults.** `img` is allowed with `src`,
   and `http` and `https` are in the default URL schemes. The engine must rewrite
   `img src` through ammonia's `attribute_filter` callback to a placeholder and keep
   the original URL where the explicit load-remote-content action can restore it
   (`srcset`, `background` and `<link>` are not allowed by default). `cid:` and
   `data:` are not in the default schemes, so inline images need engine handling
   before sanitization. The callback's exact signature was not verified; it is
   confirmed against the pinned version.
4. **Never store sanitized HTML.** Derive it on demand from the stored message each
   time it is shown, so upgrading `ammonia` fixes mail that arrived earlier. The raw
   message is preserved (see the [compression proposal](engine-storage-dependencies.md)).
5. **A second layer that does not depend on the sanitizer.** The desktop renders in a
   sandboxed frame without scripts and with a content security policy that denies
   network access, so a sanitizer bypass still cannot run script or fetch remote
   content. That layer is part of the isolation evidence the roadmap requires.

## Alternatives

| Option | Assessment |
| --- | --- |
| `lol_html` 3.0.3 (BSD-3-Clause, Cloudflare) | A streaming HTML rewriter with a CSS-selector API; its README describes rewriting, not an allowlist. A sanitizer would be written on top of it, which means owning the policy that ammonia already provides. Not preferred. |
| `html5ever` directly, with a hand-written allowlist serializer | Smallest dependency set, but the 2026 advisories are namespace and serialization mistakes of exactly the kind a new implementation would repeat. Rejected. |
| Sanitizing in the webview (a JavaScript library) | Puts the security boundary in the same process that renders the app, and contradicts the design where the engine owns sanitization. Rejected. |
| Plain-text rendering only | Safe, but not a mail client people will accept for HTML mail. May remain the fallback when a message has a usable `text/plain` part. |

## Maintenance and update process

`ammonia` has one primary maintainer and a small team, ships often (several releases in
October and November 2026), and fixes security issues quickly. The risk is not
neglect but that a new bypass class appears again. So:

- Pin the exact version and check RustSec's `ammonia` page and the changelog on every
  update and every release.
- Treat an `ammonia` security release as a priority update, ahead of other work.
- Whether to adopt an advisory-checking tool in CI is a separate approval and is not
  proposed here.

## Verification

- A regression test for each advisory above, built from the advisory's description
  (SVG `foreignObject` and MathML integration points, uppercase `URL(`, `set` and
  `animate` with `javascript:` targets, `annotation-xml`), asserting the output has no
  script-capable or remote-loading content.
- An adversarial corpus of mXSS and filter-evasion payloads and malformed HTML, run
  through the engine's sanitize function.
- Tests that the configuration is the policy above: no `svg`, `math`, `style`,
  `script`, `form`, `iframe`, `style` attributes or `javascript:`, `data:` and `cid:`
  URLs in the output; remote `img` sources replaced by the placeholder and restorable.
- A property that sanitizing twice gives the same result.
- Desktop isolation evidence: the frame cannot run script or reach the network even
  with a deliberately weakened sanitizer. This stays open under M0 until recorded.
- `cargo tree -p hotkey-engine` before and after: only the crates listed above are
  added; record the clean-build time change.

## Decisions requested

1. Approve `ammonia =4.2.5` in `crates/engine` with its transitive additions, or
   prefer another option above.
2. Confirm the policy: default allowlist, no SVG or MathML, no `style` attributes at
   first (plainer rendering for newsletters), remote images replaced by a restorable
   placeholder, sanitized output derived on demand and never stored.
3. Agree that an `ammonia` security release is a priority update.
