# InferBench

Open [InferBench.html](InferBench.html) directly in a browser. It contains the complete site, data, fonts and icons. For development, open [index.html](index.html). Neither version needs a server, login, API key or runtime download. The static site has no analytics or network requests. Project and evidence links open external pages.

## RTX 4060 Laptop study

In Benchmarks, select **Qwen4 35B on an RTX 4060 Laptop**. Compare eight verification runs and 16 starts by cache state or switch the chart to draft acceptance, answer checks, projection error and speed. The header pools 21 unmodified starts and eleven speed runs. The loader view separates controlled cold reads from restarts that retain 16.88 GiB of host memory. This is a comparison within the Strata engine. It stays outside the cross-engine leaderboard. See the [verification study](https://github.com/ParkerrDev/qwen4-35b-rtx4060-laptop/blob/8fa86c48d9978e94796eeb568bdeaa081537b36b/WINDOWS.md), [loading study](https://github.com/ParkerrDev/qwen4-35b-rtx4060-laptop/blob/8fa86c48d9978e94796eeb568bdeaa081537b36b/LOADING.md) and the [draft study](https://github.com/ParkerrDev/qwen4-35b-rtx4060-laptop/blob/8fa86c48d9978e94796eeb568bdeaa081537b36b/DRAFTS.md).

[The importer](tools/laptop.py) reads a pinned commit from a local clone of the public benchmark repository. To refresh the snapshot, run the following commands in this directory. Adjust the path to the clone as needed.

```sh
python3 tools/laptop.py ../qwen4-35b-rtx4060-laptop
python3 tools/portable.py
node tools/check.cjs
node tools/check-laptop.cjs
```

## Coverage

The December 12, 2026 snapshot contains 854 engine and workload records from 99 comparison suites on 12 hardware configurations. A record may summarize many requests or multiple runs. The directory includes 109 projects spanning engines, serving layers, frameworks, compilers and experiments. Twenty have sufficient matched data for at least one ranking. Six projects explicitly labeled vibe-coded by their developers have a separate directory filter.

Select a suite in Benchmarks, or change the model, hardware, workload or load on the leaderboard. Selecting an incompatible model or device switches the other filters to an available combination. Compare starts with two leaders when no engines are checked. A row opens individual values and project evidence. The slash key searches projects. The current load selection controls the chart, scores, table and CSV export. The separate scaling plot always shows the complete sweep.

## Calculation

For each test level, [metrics.js](metrics.js) divides each higher-is-better value by its best peer and divides the best lower-is-better value by each observation. It computes geometric means across the selected levels, then combines the resulting ratios with a weighted geometric mean on a 100-point scale. Balanced assigns unit weights. Changing weights changes the composite, leaving every measurement intact. A weight of zero removes that metric. Missing measurements never become zero.

The frontier considers just the two displayed axes and all visible points. A point is dominated if another is at least as good on both dimensions and better on one. Scores compare peers at each load. Cross-suite comparisons show separate rows because hardware, precision, workload and scoring dimensions can change. Comparisons of different weight formats describe the tested stacks. They do not isolate the software effect. A test lead is descriptive, with no significance claim.

## Data and maintenance

- [Benchmark import](tools/import.py) builds [the snapshot](data/runs.js) using Python 3 and curl. It reads pinned GitHub files and a checksum-verified Rapid-MLX file. Compact tables from the L40S, Inkling, RTX 4090 and M5 Max reports are transcribed with source revisions. Suite dates can refer to the published snapshot when exact run dates are absent. Update the pin and the corresponding table together.
- [Catalog](data/engines.js) contains editorial descriptions with project links. [Supplemental measurements](data/notes.js) preserve select single-metric and unmatched results without scoring them.
- [Hosted model snapshot](data/hosted.js) records the [Artificial Analysis language leaderboard](https://artificialanalysis.ai/leaderboards/models) at 2026-12-12 10:54 UTC. Refresh separately with the public language catalog, sorting descending by performance_v3.mean_output_tokens_per_second. Include time to first token in seconds and separate input and output prices per million tokens. Preserve reasoning variants, missing values, model URLs and retrieval time. Hosted model metrics never enter engine scores.
- Run `node tools/check.cjs` from this directory for the integrity, scoring, chart scale and Pareto checks. Run `python3 tools/portable.py` after editing the site to refresh the offline copy. To publish the portable version on a static host, use it as the host's index.html.

## Assets

Geist and Geist Mono use the bundled OFL licenses. Interface glyphs come from [Lucide](https://lucide.dev), version 1.91.0. The Ollama, NVIDIA and vLLM marks come from [Lobe Icons](https://github.com/lobehub/lobe-icons). Notices are in [marks](marks). The [SGLang project](https://github.com/sgl-project/sglang/blob/main/assets/logo_square.svg) and [llama.cpp brand repository](https://github.com/ggml-org/llama-brand/blob/master/logo/svg/icon/icon-light.svg) provide their own marks. Names and logos identify the projects compared.
