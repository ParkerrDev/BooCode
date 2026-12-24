"""Build the benchmark snapshot from pinned public artifacts. Python 3, standard library."""

import csv
import hashlib
import json
import statistics
import subprocess
import urllib.request
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sources = {
    "Winder.AI": (
        "winderai/llm-inference-benchmark",
        "6f181fd8a8833158c7c5322b4b6d9340c8bc8774",
    ),
    "Inference Bench": (
        "ree2raz/inference-bench",
        "621910011ce0dc925611d1d1e66f64add168bc01",
    ),
    "LLM Bench": ("BAEM1N/llm-bench", "fa1f98e10d9186a9fdd84a86acc88f291fc289ea"),
    "Michał Wojdylak": (
        "michalwojdylak/llm-inference-benchmarks",
        "721f035ebe317b2c7bfc6d90944d2b5cfc4292a3",
    ),
    "Kineticsystem": (
        "kineticsystem/qwen-4090-bench",
        "0c9b2c91f6d30f8fac9b71e5cdb057919829d9ce",
    ),
    "Inkling project": (
        "ozzenerol/inkling-engine",
        "de5955ad154af534be118adcba6bc7a58c464443",
    ),
}
suites = []


def read(source, path):
    repo, rev = sources[source]
    with urllib.request.urlopen(
        f"https://raw.githubusercontent.com/{repo}/{rev}/{path}", timeout=45
    ) as stream:
        return stream.read().decode()


def suite(
    source, paths, model, hardware, test, date, note, metrics, axis="Concurrency"
):
    repo, rev = sources[source]
    urls = [f"https://github.com/{repo}/blob/{rev}/{p}" for p in paths]
    entry = {
        "source": source,
        "urls": urls,
        "model": model,
        "hardware": hardware,
        "test": test,
        "date": date,
        "note": note,
        "metrics": metrics.split(),
        "axis": axis,
        "rows": [],
    }
    suites.append(entry)
    return entry["rows"]


def winder(qwen):
    source = "Winder.AI"
    folder = "results/" + ("qwen3.8-27b/" if qwen else "")
    paths = [folder + "h100.json"] + ([folder + "h100-sglang.json"] if qwen else [])
    rows = suite(
        source,
        paths,
        "Qwen3.8 27B" if qwen else "Llama 3.1 8B",
        "NVIDIA H100",
        "Serving",
        "Sep 2026",
        "One H100 80 GB. 20 warmups and 200 streamed completions per load, about 790 words in and up to 256 tokens out. "
        "Mixed weight formats. Output quality was not tested. GPU cost assumes continuous use at $3.49/hour. Startup includes warm compile caches. "
        + (
            "Tuned SGLang rerun. TensorRT-LLM failed to start. One empty llama.cpp stream per load. Ollama serialized requests."
            if qwen
            else "Llama 3.1 8B Instruct. The GGUF stacks share a Q8_0 file. Other engines use FP16. TensorRT-LLM captured CUDA graphs through batch 64."
        ),
        "rate ttft itl tail",
    )
    for path in paths:
        data = json.loads(read(source, path))
        versions = {e["engine"]: e for e in data["engines"]}
        for r in data["runs"]:
            key = r["engine"]
            if "output_tokens_per_s" not in r or (
                qwen and key == "sglang" and path == paths[0]
            ):
                continue
            engine = versions[key]
            rate = r["output_tokens_per_s"]
            rows.append(
                {
                    "id": key,
                    "version": engine["release"],
                    "format": engine["weights"].split(" safetensors")[0],
                    "level": r["concurrency"],
                    "rate": rate,
                    "ttft": r["ttft_p50_ms"],
                    "tt99": r["ttft_p99_ms"],
                    "itl": r["inter_token_latency_p50_ms"],
                    "latency": r["latency_p50_ms"],
                    "tail": r["latency_p99_ms"],
                    "start": r["startup_s"],
                    "rps": r["requests_per_s"],
                    "cost": round(
                        data["settings"]["gpu_hourly_cost"] * 1e6 / 3600 / rate, 5
                    ),
                    "input": r["mean_prompt_tokens"],
                    "output": r["mean_output_tokens"],
                    "success": 100
                    * r["completed_requests"]
                    / data["settings"]["requests"],
                }
            )


winder(False)
winder(True)

source = "Michał Wojdylak"
for long in [False, True]:
    rows = suite(
        source,
        ["README.md", "equal-kv-budget/README.md"],
        "Qwen3 32B",
        "NVIDIA L40S",
        "Long context" if long else "Serving",
        "Nov 2026",
        "AIPerf on one L40S 48 GB. 30 warmups, 300 requests, a shared 35,328-token FP8 KV budget. "
        "First token and inter-token times are means. Arrival waves influence queue times. Fixed input and output of "
        + ("8,000 and 512 tokens." if long else "1,024 and 256 tokens."),
        "rate meanTT meanIT tt99",
    )
    # Matched KV tables. The separate natural capacity run has a different budget.
    values = (
        [
            [46, 51602, 54478, 72.3, 0.09],
            [48.9, 48263, 53816, 68.4, 0.1],
            [25.1, 82437, 85486, 155.6, 0.05],
        ]
        if long
        else [
            [119.2, 4202, 6724, 50.1, 0.47],
            [118, 2365, 2640, 58, 0.46],
            [119.4, 1122, 1824, 54.7, 0.47],
            [230.3, 9181, 16569, 98.5, 0.90],
            [282.1, 9080, 28291, 76.1, 1.10],
            [295.1, 6336, 23384, 70.2, 1.15],
            [228.9, 40408, 63466, 99.2, 0.89],
            [283.3, 34020, 53361, 77.5, 1.11],
            [298.7, 30137, 46226, 71.5, 1.17],
        ]
    )
    for i, (rate, tt, tt99, it, rps) in enumerate(values):
        rows.append(
            {
                "id": ["vllm", "sglang", "tensorrt-llm"][i % 3],
                "version": ["0.32.0", "0.5.9", "1.2.1"][i % 3],
                "format": "FP8",
                "level": [8, 32, 64][i // 3],
                "rate": rate,
                "meanTT": tt,
                "meanIT": it,
                "tt99": tt99,
                "rps": rps,
            }
        )

source = "Inference Bench"
for quant in ["fp16", "marlin"]:
    paths = [f"results/v2_a100_{engine}_{quant}.jsonl" for engine in ["vllm", "sglang"]]
    rows = suite(
        source,
        paths,
        "Qwen2.5 7B",
        "NVIDIA A100",
        "Chat · " + ("FP16" if quant == "fp16" else "AWQ Marlin"),
        "May 2026",
        "40 GB GPU. The v2 JSONL files report 100 requests per load and up to 128 output tokens. Single repeats. The project summary rounds or differs from some raw measurements.",
        "rate ttft tpot tail",
    )
    for path in paths:
        for line in read(source, path).splitlines():
            r = json.loads(line)
            key = r["engine"].split("_")[0]
            rows.append(
                {
                    "id": key,
                    "format": "FP16" if quant == "fp16" else "AWQ Marlin",
                    "version": "0.20.1" if key == "vllm" else "latest at test",
                    "level": r["concurrency"],
                    "rate": r["throughput_tokens_per_sec"],
                    "ttft": 1000 * r["ttft_p50"],
                    "tt95": 1000 * r["ttft_p95"],
                    "tpot": 1000 * r["tpot_p50"],
                    "latency": 1000 * r["latency_p50"],
                    "p95": 1000 * r["latency_p95"],
                    "tail": 1000 * r["latency_p99"],
                    "success": 100 * r["successful_requests"] / r["total_requests"],
                }
            )
path = "results/summary.csv"
records = list(csv.DictReader(read(source, path).splitlines()))
for regime, label, detail in [
    ("short", "Chat", "Three repeats, up to 256 input and 128 output tokens."),
    ("long", "Long context", "One repeat, up to 2,048 input and 512 output tokens."),
    (
        "reasoning",
        "Reasoning",
        "30 multi-step prompts. One repeat, including thinking time.",
    ),
]:
    for quant in ["FP16", "AWQ"]:
        rows = suite(
            source,
            [path],
            "Qwen3 8B" if regime == "reasoning" else "Qwen2.5 7B",
            "NVIDIA L4",
            label + " · " + quant,
            "May 2026",
            detail
            + " L4 24 GB. Medians from the project CSV. "
            + (
                "A dependency downgrade slowed SGLang AWQ."
                if quant == "AWQ"
                else "Streaming comparison excludes the non-streaming llama.cpp run."
            ),
            "rate ttft tpot tail",
        )
        for r in records:
            name = r["engine"]
            if (
                r["regime"] != regime
                or ("awq" in name) != (quant == "AWQ")
                or name == "llamacpp"
                or "moe" in name
            ):
                continue
            key = "vllm" if "vllm" in name else "sglang"
            row = {
                "id": key,
                "version": "0.8.5" if key == "vllm" else "0.4.6",
                "format": quant,
                "level": int(r["concurrency"]),
                "rate": float(r["throughput_median"]),
                "success": 100 * float(r["success_rate_median"]),
            }
            for k, col in {
                "ttft": "ttft_p50",
                "tt95": "ttft_p95",
                "tpot": "tpot_p50",
                "latency": "latency_p50",
                "p95": "latency_p95",
                "tail": "latency_p99",
            }.items():
                row[k] = round(1000 * float(r[col + "_median"]), 4)
            rows.append(row)

source = "Inkling project"
rows = suite(
    source,
    ["docs/RESULTS.md"],
    "Inkling 2 Mini",
    "Apple M3 Max",
    "Cold prompts",
    "Nov 2026",
    "Author measurements on a 48 GB Mac. One cold ctxbench run per point, 400 output tokens at temperature 0.7. Both use 4/8-bit weights. Three MLX rows come from the earlier project brief. Treat single runs as exploratory.",
    "gen pre",
    "Context",
)
for level, mp, mg, ip, ig in [
    ("1.2k", 564.8, 23.1, 808.3, 38.5),
    ("9.5k", 602.5, 24.2, 830.7, 38.4),
    ("18.9k", 571, 23.3, 795, 36.9),
    ("38.6k", 495.4, 22, 722.8, 32.4),
    ("78.1k", 385, 16.5, 603.3, 30.4),
    ("127.5k", 324, 13.8, 497.7, 26.2),
]:
    for key, p, g, v in [
        ("inkling", ip, ig, "68d0a8a"),
        ("mlx-vlm", mp, mg, "0.8.0 + DSpark"),
    ]:
        rows.append(
            {
                "id": key,
                "version": v,
                "format": "4/8-bit",
                "level": level,
                "gen": g,
                "pre": p,
            }
        )

source = "Kineticsystem"
for config in ["precise", "long", "fast"]:
    rows = suite(
        source,
        ["README.md", "doc/research/REPORT.md"],
        "Qwen3.8 27B",
        "NVIDIA RTX 4090",
        "NInfer " + config,
        "Nov 2026",
        "Six short prompts, thinking off. Greedy accuracy on 250 GSM8K and 164 HumanEval items. Small accuracy gaps may be noise. "
        "The llama.cpp baseline uses a TurboQuant fork. Weights and cache formats differ. Context is the packaged serving limit with display headroom, not the tested prompt length.",
        "gen gsm human",
        "Workload",
    )
    for key, fmt, ctx, gen, gsm, human in [
        ("llama.cpp", "TurboQuant", 128, 89.6, 97.2, 96.3),
        ("openjet", "OpenJet", 64, 135.9, 95.6, 96.3),
        (
            "ninfer",
            config,
            *{
                "precise": (116, 137.4, 97.6, 95.1),
                "long": (172, 139, 96, 96.3),
                "fast": (76, 166, 97.2, 95.7),
            }[config],
        ),
        ("azllm", "228k", 228, 228.8, 96.8, 95.7),
    ]:
        rows.append(
            {
                "id": key,
                "version": "",
                "format": fmt,
                "level": "Short",
                "ctx": ctx,
                "gen": gen,
                "gsm": gsm,
                "human": human,
            }
        )

source = "LLM Bench"
path = "results/consolidated/all_devices.csv"
groups = defaultdict(lambda: defaultdict(list))
for r in csv.DictReader(read(source, path).splitlines(keepends=True)):
    if r["comparison_mode"] != "A" or r["run_status"] != "ok":
        continue
    groups[r["hardware_id"], r["model"], r["quantization"], r["track_type"]][
        r["backend"], r["track_id"]
    ].append(r)

for (machine, model, quant, kind), tests in sorted(groups.items()):
    generation = kind == "generation"
    levels = (
        ["gen-512", "gen-2048", "gen-4096", "gen-8192"]
        if generation
        else ["prefill-" + k + "k" for k in ["1", "4", "16", "64", "128"]]
    )
    rows = []
    for (key, track), runs in tests.items():
        if track not in levels:
            continue
        v = runs[0]["backend_version"]
        if v.startswith("ERROR") or v == "unknown":
            v = ""
        if v.startswith("version: "):
            v = "b" + v.split()[1]
        row = {
            "id": {"llamacpp": "llama.cpp", "mlx": "mlx-lm"}.get(key, key),
            "version": v,
            "format": quant if key in ("llamacpp", "ollama") else "Native",
            "level": track.split("-")[1],
            "n": len(runs),
        }
        for k, col in {
            "gen": "gen_tps",
            "pre": "prefill_tps",
            "ttft": "ttft_ms",
            "latency": "total_latency_s",
        }.items():
            vals = [float(x[col]) for x in runs if x[col] and float(x[col]) > 0]
            if vals:
                row[k] = round(
                    statistics.median(vals) * (1000 if k == "latency" else 1), 4
                )
        if not generation:
            row.pop("gen", None)
        if generation:
            rates = [
                float(x["output_tokens"]) / float(x["total_latency_s"])
                for x in runs
                if float(x["total_latency_s"]) > 0 and float(x["output_tokens"]) > 0
            ]
            if not rates:
                continue
            row["rate"] = round(statistics.median(rates), 4)
        if generation and "gen" not in row:
            continue
        rows.append(row)
    # Use an identical set of lengths for an all-length score. Split incomplete panels.
    panels = defaultdict(list)
    for level in levels:
        panel = [r for r in rows if r["level"] == level.split("-")[1]]
        if len(panel) > 1:
            panels[tuple(sorted(r["id"] for r in panel))].extend(panel)
    for panel in panels.values():
        name = {
            "macbook-m-series": "Apple M5 Max",
            "dgx-spark": "DGX Spark",
            "linux-5950x-3090x2": "2× RTX 3090",
            "ryzen-ai-max-395": "Ryzen AI Max 395",
        }[machine]
        label = ("Decode" if generation else "Prefill") + " · " + quant
        if len(panels) > 1:
            label += " · " + ", ".join(dict.fromkeys(r["level"] for r in panel))
        target = suite(
            source,
            [path, "README.md", "docs/methodology.md"],
            model.replace("qwen3.5-", "Qwen3.5 ").upper().replace("QWEN", "Qwen"),
            name,
            label,
            "Apr 2026",
            "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. "
            + (
                "64-token prompt, varying output cap."
                if generation
                else "Varying prompt length, up to 10 output tokens."
            )
            + " The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
            "gen rate" if generation else "pre latency",
            "Output cap" if generation else "Prompt",
        )
        target.extend(panel)

source = "Hidoba"
sources[source] = (
    "hidoba/llm_inference_benchmark",
    "1a3482b78c73cb02afe0fc576368878e127c61b2",
)
versions = {
    "llama.cpp": "d775992",
    "vllm": "0.20.0",
    "exllama3": "0.0.31",
    "transformers": "5.7.0",
    "lmdeploy": "0.12.3",
    "mlc": "0.20.dev162",
    "sglang": "0.5.10.post1",
    "lightllm": "1.1.0",
}
records = [
    list(map(str.strip, l.strip("|").split("|")))
    for l in read(source, "README.md").splitlines()
    if l.startswith("| ")
]
formats = {
    "4-bit": {
        "llama.cpp": "Q4_K_M",
        "vllm": "awq4",
        "exllama3": "4.00bpw",
        "transformers": "bnb4_nf4_chunk256",
        "lmdeploy": "AWQ4",
        "mlc": "q4f16_1",
    },
    "8-bit": {
        "llama.cpp": "Q8_0",
        "vllm": "bnb8",
        "exllama3": "8.00bpw",
        "transformers": "bnb8",
        "lmdeploy": "W8A8_KV8",
        "sglang": "torchao_int8dq_KVfp8_e5m2",
    },
    "16-bit": {
        "vllm": "fp16",
        "sglang": "bf16_KVfp8_e5m2",
        "lightllm": "bf16",
        "transformers": "fp16",
    },
}
for name, configs in formats.items():
    for case in ["after_15k_cache", "first_1k"]:
        measured = defaultdict(list)
        for row in records:
            if len(row) != 11 or row[4] != case or not row[7]:
                continue
            lib, quant, kv, batch, _, inputs, outputs, gen, rate, pre, wall = row
            key = {
                "llamacpp": "llama.cpp",
                "exllamav3": "exllama3",
                "mlc-llm": "mlc",
            }.get(lib, lib)
            if configs.get(key) != quant:
                continue
            measured[int(batch)].append(
                {
                    "id": key,
                    "level": int(batch),
                    "format": quant + " / KV " + kv,
                    "version": versions[key],
                    "gen": float(gen),
                    "rate": float(rate),
                    "wall": float(wall),
                    "prompt": int(inputs),
                    "generated": int(outputs),
                }
            )
        for batch, items in measured.items():
            if len(items) < 2:
                continue
            rows = suite(
                source,
                ["README.md"],
                "Qwen3.5 9B",
                "NVIDIA RTX 3090",
                name
                + " · "
                + ("15k cache" if case == "after_15k_cache" else "Short")
                + " · B"
                + str(batch),
                "May 2026",
                "One RTX 3090 24 GB. Batch "
                + str(batch)
                + ", 1,000 generated tokens per sequence after a discarded warmup. "
                "Approximate precision classes. Cache, prompt tokenization and timing paths differ. Includes offline and streaming APIs. "
                "Rate includes prefill, decode excludes it. The two metrics are correlated. Speed only. Unsupported and out-of-memory runs are omitted.",
                "rate gen",
                "Batch",
            )
            rows.extend(items)

source = "Rapid-MLX"
sources[source] = ("raullenchai/Rapid-MLX", "8436db3c8b20c6d539cf8516c5e9948df52086e3")
url = "https://rapidmlx.com/blog/assets/engine-bench-2026-08/results.json"
raw = subprocess.check_output(["curl", "-fsSL", "--max-time", "45", url])
assert (
    hashlib.sha256(raw).hexdigest()
    == "9fa173eb6e3d43fc4324db4e0061aa057f765aa25c2bb2caf1ea6b9e4db11a2a"
)
mac = json.loads(raw)
for idx, (short, model) in enumerate(
    [("gptoss", "GPT-OSS 20B"), ("qwen", "Qwen3.6 35B-A3B"), ("gemma", "Gemma 4 12B")]
):
    s = mac["pairs"][idx]["server"]
    formats = {
        "ollama": "MXFP4" if idx == 0 else "Q4_K_M",
        "llama.cpp": "MXFP4" if idx == 0 else "Q4_K_M",
        "rapid": "MLX MXFP4" if idx == 0 else "MLX 4-bit",
        "rapidstudio": "GGUF",
    }
    rows = suite(
        source,
        [],
        model,
        "Apple M2 Pro",
        "Cached prompts",
        "Aug 2026",
        "Project measurements on a 32 GB Mac mini. Median of three local streams per prompt after warmup. "
        "Long prompts repeated, so prefix caching can dominate first token. Completion lengths, token counters and weight files vary. "
        "Rapid uses the thinking-enabled series. LM Studio uses GGUF where available.",
        "gen ttft",
        "Prompt",
    )
    suites[-1]["urls"] = [url]
    for kind in ["short", "long"]:
        for engine, key, version in [
            ("llama_server", "llama.cpp", "b10330"),
            ("ollama", "ollama", "0.32.7"),
            ("rapid_mlx_thinking_enabled", "rapid", "0.12.9"),
            ("lm_studio_gguf", "rapidstudio", "2.28.2"),
        ]:
            if engine not in s:
                continue
            r = s[engine][kind]
            rows.append(
                {
                    "id": key,
                    "version": version,
                    "level": kind.title(),
                    "format": formats[key],
                    "gen": r["median_decode_tps"],
                    "ttft": r["median_ttft_ms"],
                }
            )
    rows = suite(
        source,
        [],
        model,
        "Apple M2 Pro",
        "Concurrent streams",
        "Aug 2026",
        "Project measurements. Three timed batches at each concurrency after two warmups. Unique prefixes, about 1k input tokens and up to 256 output. "
        "Throughput is the median batch rate including prefill. TTFT is the median across streams in all three batches.",
        "rate ttft",
    )
    suites[-1]["urls"] = [url]
    for level in [4, 8]:
        for engine, key, version in [
            ("llamaserver", "llama.cpp", "b10330"),
            ("ollama", "ollama", "0.32.7"),
            ("rapidmlx", "rapid", "0.12.11"),
        ]:
            r = mac["concurrency_2026_08_12"]["cells"][f"{short}-{engine}-conc{level}"]
            assert r["all_streams_ok"]
            rows.append(
                {
                    "id": key,
                    "version": version,
                    "level": level,
                    "format": formats[key],
                    "rate": r["median_wall_agg_tps"],
                    "ttft": statistics.median(
                        x["ttft_ms"] for b in r["batches"] for x in b["streams"]
                    ),
                }
            )
for model, gen, rates in [
    ("Qwen3.5 9B", [115.5, 77.9, 81], [248.2, 224.6, 230]),
    ("Qwen3.8 27B", [37.9, 25.3, 26], [82.8, 75.3, 69.7]),
    ("Qwen3.6 35B-A3B", [173.4, 145.8, 124.5], [293.9, 281.9, 265.6]),
]:
    rows = suite(
        source,
        ["README.md"],
        model,
        "Apple M5 Max",
        "4-bit streams",
        "2026 snapshot",
        "Developer report, Mac Studio 36 GB. One run per engine. Score pairs single-stream decode with four-stream total throughput. "
        "Same base 4-bit weights, different serving defaults, including Rapid MTP and oMLX SSD cache.",
        "rate gen",
        "Workload",
    )
    for i, key in enumerate(["rapid", "omlx", "rapidstudio"]):
        rows.append(
            {
                "id": key,
                "version": ["0.16.1", "0.7.0", ""][i],
                "level": "1 + 4 streams",
                "format": "4-bit",
                "gen": gen[i],
                "rate": rates[i],
            }
        )

for s in suites:
    keys = {r["id"] for r in s["rows"]}
    assert len(keys) > 1 and all(
        {r["id"] for r in s["rows"] if r["level"] == level} == keys
        for level in {r["level"] for r in s["rows"]}
    ), s["test"]
    assert all(r[k] > 0 for r in s["rows"] for k in s["metrics"])
print(len(suites), "suites,", sum(len(s["rows"]) for s in suites), "results")
(ROOT / "data/runs.js").write_text(
    "const suites = " + json.dumps(suites, ensure_ascii=False, indent=1) + "\n"
)
