# Glyphs metrics contract

This is the complete allowlist of what Glyphs measures. It applies to `/metrics` on the
ops listener (JSON `schema` 2) and to any later exporter: anything not listed here must
not leave the server. [metrics_contract.rs](../../infra/glyphs/tests/metrics_contract.rs)
fails when the served JSON and these tables differ.

No metric carries a sender domain, URL, client address, User-Agent text, error text or
per-request timestamp. Attribute values come from fixed lists. The only free strings are
the build's own version and commit.

## Fields

| Field | Unit | Type | Meaning |
| --- | --- | --- | --- |
| `schema` | none | integer | Contract version, `2` |
| `build.version` | none | string | Release version |
| `build.commit` | none | string | Source commit hash or `unknown` |
| `bucket_seconds` | seconds | integer | Length of a history bucket, `300` |
| `uptime_seconds` | seconds | integer | Time since the process started |
| `seconds_into_newest_bucket` | seconds | integer | Age of the newest bucket |
| `gauges.cache_entries` | entries | gauge | Entries in the answer and site caches together |
| `gauges.cache_bytes` | bytes | gauge | Image bytes in both caches; an image held by both counts twice |
| `gauges.lookups_in_flight` | lookups | gauge | Distinct domains being resolved, including ones waiting for a render |
| `gauges.clients_tracked` | clients | gauge | Rate-limiter entries, including expired ones not yet removed |
| `totals` | counts | counters | The counters below, since the process started |
| `series.fields` | none | strings | Column names, `<attribute>:<value>` |
| `series.rows` | counts | integers | One row per bucket, oldest first, at most 2,016 (7 days) |

## Counters

The first column is the key in `totals`. A request or event adds one.

| Total | Attribute | Counts | Values |
| --- | --- | --- | --- |
| `outcomes` | `outcome` | requests | `hit` `miss` `invalid` `blocked_client` `rate_limited` `upstream_failure` |
| `cache` | `cache` | requests that consulted the answer cache | `hit` `stale` `miss` |
| `sources` | `source` | requests | `bimi` `site` `none` |
| `failures` | `failure` | failed steps | `dns` `upstream` `blocked_address` `decode` `below_floor` `overload` `deadline` |
| `latency` | `latency` | requests | `<=10ms` `<=50ms` `<=100ms` `<=250ms` `<=500ms` `<=1s` `<=2.5s` `<=5s` `>5s` |
| `clients` | `client` | requests with a numeric major version | `0` `1` `2` `3` `4` `5` `6` `7` `8` `9` `10` `11` `12` `13` `14` `15` `other` |

- `outcome`: `hit` is `200`, `miss` is `404`, `invalid` is `400` or `405`,
  `blocked_client` is `403`, `rate_limited` is `429` and `upstream_failure` is `503`.
- `source` is `none` for every request that returned no icon.
- `failure` counts steps, not requests: one lookup can record several, or none. `dns` is a
  failed `TXT` query; a failed address query counts as `upstream`. `decode` also covers
  refused logos, oversized bodies and unusable redirects. `overload` is a refused lookup.
- `latency` is a histogram in non-overlapping buckets named by their upper bound. It
  covers all requests from receipt of the headers to the reply, cached or not. Time
  spent sending the response is not included.

`/metrics?window=<seconds>` limits `series`, never `totals`. All values reset on restart.
Adding a field or value updates this document. Removing or redefining one also raises
`schema`.

## What these metrics cannot show

- `503` for an upstream failure and for overload share `upstream_failure`.
- There is no counter for unexpected server errors, such as a crashed request task.
- Latency is not split by cache result, so cached and new lookups cannot be timed apart.
- Memory, CPU, restarts and reachability need host and external monitoring.

The first three limit which release targets can be measured. Changing them depends on the
agreed targets.
