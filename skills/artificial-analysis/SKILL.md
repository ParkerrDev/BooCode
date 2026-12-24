---
name: artificial-analysis
description: Look up, compare, filter, and rank AI models using Artificial Analysis benchmark, inference speed, pricing, and media arena data through the artificial-analysis MCP server.
---

# Artificial Analysis

For a quick look at scores, run `boocode models QUERY`. It reads the copy saved on this computer, needs no key and says how old it is. Use the MCP server for anything more.

The default `public` edition reads Artificial Analysis directly from its website. It works without a login or API key.

Use `search_models` to resolve model names and reasoning variants. An empty search browses the catalog. The default catalog is `language`. For media, choose the modality in the tool schema. Keep the same catalog and edition across related calls. Use `next_offset` to continue a result page.

Use `get_model` with the ID returned by search, especially when multiple reasoning variants share a release slug. Public language lookups read the model page, including older releases from the site directory. The `website_details` field holds variant-specific benchmarks, licensing, and provider information when published. A release without a unique matching variant can return `release_variants`.

Public language search covers the site's directory and leaderboard. Numeric queries use the measurements on the leaderboard. Check `list_metrics` for coverage or read the model page for a directory-only entry. Speech-to-text uses the non-streaming comparison. Video and video-with-audio use their respective boards.

Use `list_metrics` to discover measured numeric paths and coverage. Pass paths verbatim to `query_models`. Each filter takes a field and inclusive minimum, maximum, or both. The result includes each filter and sort value. Use `fields` to display additional measurements.

For example, to find the strongest measured language models at or below $3 per million output tokens, use this `query_models` call.

```json
{
  "filters": [{"field": "pricing.price_1m_output_tokens", "maximum": 3}],
  "sort_by": "evaluations.artificial_analysis_intelligence_index",
  "order": "desc",
  "limit": 5
}
```

State the ranking metric, constraints, and units. Use ascending order for price, latency, and word error rate. Use descending order for intelligence, output speed, and arena Elo. For current language speed and latency, use `performance_v3` measurements. Keep token input and output prices distinct. Missing measurements are excluded when filtering or ranking, and displayed as null when selected only. Keep media arena scores within their catalog. For Intelligence Index comparisons, report the returned version when available.

Cite the returned `source` link and use `retrieved_at` for the time the server read the data. The optional `free` and `pro` editions use the official API for requests that specifically need it. Both require `AA_API_KEY`. For a rate limit, respect the returned retry interval.
