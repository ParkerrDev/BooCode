const suites = [
 {
  "source": "Winder.AI",
  "urls": [
   "https://github.com/winderai/llm-inference-benchmark/blob/6f181fd8a8833158c7c5322b4b6d9340c8bc8774/results/h100.json"
  ],
  "model": "Llama 3.1 8B",
  "hardware": "NVIDIA H100",
  "test": "Serving",
  "date": "Sep 2026",
  "note": "One H100 80 GB. 20 warmups and 200 streamed completions per load, about 790 words in and up to 256 tokens out. Mixed weight formats. Output quality was not tested. GPU cost assumes continuous use at $3.49/hour. Startup includes warm compile caches. Llama 3.1 8B Instruct. The GGUF stacks share a Q8_0 file. Other engines use FP16. TensorRT-LLM captured CUDA graphs through batch 64.",
  "metrics": [
   "rate",
   "ttft",
   "itl",
   "tail"
  ],
  "axis": "Concurrency",
  "rows": [
   {
    "id": "vllm",
    "version": "0.30.0",
    "format": "FP16",
    "level": 1,
    "rate": 150.14,
    "ttft": 51.0,
    "tt99": 64.4,
    "itl": 6.5,
    "latency": 1705.6,
    "tail": 1724.2,
    "start": 39.4,
    "rps": 0.586,
    "cost": 6.45694,
    "input": 917.2,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "vllm",
    "version": "0.30.0",
    "format": "FP16",
    "level": 10,
    "rate": 1234.74,
    "ttft": 199.6,
    "tt99": 260.7,
    "itl": 7.3,
    "latency": 2073.2,
    "tail": 2127.2,
    "start": 39.5,
    "rps": 4.823,
    "cost": 0.78514,
    "input": 917.2,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "vllm",
    "version": "0.30.0",
    "format": "FP16",
    "level": 50,
    "rate": 3687.58,
    "ttft": 677.3,
    "tt99": 1221.7,
    "itl": 10.9,
    "latency": 3487.3,
    "tail": 3607.9,
    "start": 39.6,
    "rps": 14.405,
    "cost": 0.26289,
    "input": 917.2,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "sglang",
    "version": "0.5.20",
    "format": "FP16",
    "level": 1,
    "rate": 153.89,
    "ttft": 39.8,
    "tt99": 47.7,
    "itl": 6.4,
    "latency": 1665.4,
    "tail": 1672.7,
    "start": 43.6,
    "rps": 0.601,
    "cost": 6.29959,
    "input": 917.2,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "sglang",
    "version": "0.5.20",
    "format": "FP16",
    "level": 10,
    "rate": 1233.01,
    "ttft": 158.6,
    "tt99": 260.1,
    "itl": 7.5,
    "latency": 2072.1,
    "tail": 2116.7,
    "start": 46.6,
    "rps": 4.816,
    "cost": 0.78624,
    "input": 917.2,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "sglang",
    "version": "0.5.20",
    "format": "FP16",
    "level": 50,
    "rate": 3616.77,
    "ttft": 731.8,
    "tt99": 1111.0,
    "itl": 11.1,
    "latency": 3529.1,
    "tail": 3567.9,
    "start": 46.4,
    "rps": 14.128,
    "cost": 0.26804,
    "input": 917.2,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "tensorrt-llm",
    "version": "1.2.1",
    "format": "FP16",
    "level": 1,
    "rate": 141.34,
    "ttft": 39.0,
    "tt99": 59.5,
    "itl": 6.9,
    "latency": 1806.8,
    "tail": 1881.3,
    "start": 39.4,
    "rps": 0.552,
    "cost": 6.85895,
    "input": 917.2,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "tensorrt-llm",
    "version": "1.2.1",
    "format": "FP16",
    "level": 10,
    "rate": 1126.59,
    "ttft": 209.0,
    "tt99": 274.0,
    "itl": 8.1,
    "latency": 2267.8,
    "tail": 2329.8,
    "start": 39.4,
    "rps": 4.401,
    "cost": 0.86051,
    "input": 917.2,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "tensorrt-llm",
    "version": "1.2.1",
    "format": "FP16",
    "level": 50,
    "rate": 3218.87,
    "ttft": 539.9,
    "tt99": 1254.3,
    "itl": 13.3,
    "latency": 3918.1,
    "tail": 4289.0,
    "start": 42.5,
    "rps": 12.574,
    "cost": 0.30118,
    "input": 917.2,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "llama.cpp",
    "version": "b11179",
    "format": "GGUF Q8_0",
    "level": 1,
    "rate": 185.16,
    "ttft": 190.8,
    "tt99": 214.0,
    "itl": 4.7,
    "latency": 1382.0,
    "tail": 1406.4,
    "start": 3.0,
    "rps": 0.723,
    "cost": 5.23571,
    "input": 917.2,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "llama.cpp",
    "version": "b11179",
    "format": "GGUF Q8_0",
    "level": 10,
    "rate": 538.93,
    "ttft": 1190.9,
    "tt99": 1882.5,
    "itl": 14.0,
    "latency": 4736.6,
    "tail": 5826.5,
    "start": 3.1,
    "rps": 2.105,
    "cost": 1.79883,
    "input": 917.2,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "llama.cpp",
    "version": "b11179",
    "format": "GGUF Q8_0",
    "level": 50,
    "rate": 702.87,
    "ttft": 984.0,
    "tt99": 6919.0,
    "itl": 69.2,
    "latency": 18805.2,
    "tail": 24533.6,
    "start": 3.0,
    "rps": 2.746,
    "cost": 1.37927,
    "input": 917.2,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "ollama",
    "version": "0.34.4",
    "format": "GGUF Q8_0",
    "level": 1,
    "rate": 79.04,
    "ttft": 436.3,
    "tt99": 1081.1,
    "itl": 10.9,
    "latency": 3207.8,
    "tail": 3886.1,
    "start": 8.0,
    "rps": 0.309,
    "cost": 12.26524,
    "input": 951.2,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "ollama",
    "version": "0.34.4",
    "format": "GGUF Q8_0",
    "level": 10,
    "rate": 239.15,
    "ttft": 1036.9,
    "tt99": 3085.0,
    "itl": 38.5,
    "latency": 10743.8,
    "tail": 12030.0,
    "start": 8.0,
    "rps": 0.934,
    "cost": 4.05371,
    "input": 951.2,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "ollama",
    "version": "0.34.4",
    "format": "GGUF Q8_0",
    "level": 50,
    "rate": 276.74,
    "ttft": 1697.2,
    "tt99": 10721.0,
    "itl": 165.0,
    "latency": 44201.4,
    "tail": 59737.4,
    "start": 5.3,
    "rps": 1.081,
    "cost": 3.50309,
    "input": 951.2,
    "output": 256.0,
    "success": 100.0
   }
  ]
 },
 {
  "source": "Winder.AI",
  "urls": [
   "https://github.com/winderai/llm-inference-benchmark/blob/6f181fd8a8833158c7c5322b4b6d9340c8bc8774/results/qwen3.8-27b/h100.json",
   "https://github.com/winderai/llm-inference-benchmark/blob/6f181fd8a8833158c7c5322b4b6d9340c8bc8774/results/qwen3.8-27b/h100-sglang.json"
  ],
  "model": "Qwen3.8 27B",
  "hardware": "NVIDIA H100",
  "test": "Serving",
  "date": "Sep 2026",
  "note": "One H100 80 GB. 20 warmups and 200 streamed completions per load, about 790 words in and up to 256 tokens out. Mixed weight formats. Output quality was not tested. GPU cost assumes continuous use at $3.49/hour. Startup includes warm compile caches. Tuned SGLang rerun. TensorRT-LLM failed to start. One empty llama.cpp stream per load. Ollama serialized requests.",
  "metrics": [
   "rate",
   "ttft",
   "itl",
   "tail"
  ],
  "axis": "Concurrency",
  "rows": [
   {
    "id": "vllm",
    "version": "0.30.0",
    "format": "FP8",
    "level": 1,
    "rate": 76.02,
    "ttft": 167.9,
    "tt99": 183.6,
    "itl": 12.6,
    "latency": 3369.6,
    "tail": 3385.9,
    "start": 72.7,
    "rps": 0.297,
    "cost": 12.75249,
    "input": 896.1,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "vllm",
    "version": "0.30.0",
    "format": "FP8",
    "level": 10,
    "rate": 589.26,
    "ttft": 615.0,
    "tt99": 660.7,
    "itl": 14.6,
    "latency": 4335.7,
    "tail": 4520.5,
    "start": 75.9,
    "rps": 2.302,
    "cost": 1.64519,
    "input": 896.1,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "vllm",
    "version": "0.30.0",
    "format": "FP8",
    "level": 50,
    "rate": 1610.26,
    "ttft": 2096.3,
    "tt99": 2890.0,
    "itl": 22.5,
    "latency": 7901.7,
    "tail": 9029.3,
    "start": 78.9,
    "rps": 6.29,
    "cost": 0.60204,
    "input": 896.1,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "llama.cpp",
    "version": "b11179",
    "format": "GGUF Q8_0",
    "level": 1,
    "rate": 56.27,
    "ttft": 747.9,
    "tt99": 812.2,
    "itl": 14.9,
    "latency": 4543.7,
    "tail": 4608.9,
    "start": 6.1,
    "rps": 0.22,
    "cost": 17.22844,
    "input": 896.0,
    "output": 256.0,
    "success": 99.5
   },
   {
    "id": "llama.cpp",
    "version": "b11179",
    "format": "GGUF Q8_0",
    "level": 10,
    "rate": 137.96,
    "ttft": 6284.5,
    "tt99": 8936.0,
    "itl": 48.0,
    "latency": 18479.2,
    "tail": 21967.2,
    "start": 6.1,
    "rps": 0.539,
    "cost": 7.027,
    "input": 896.0,
    "output": 256.0,
    "success": 99.5
   },
   {
    "id": "llama.cpp",
    "version": "b11179",
    "format": "GGUF Q8_0",
    "level": 50,
    "rate": 96.63,
    "ttft": 8177.7,
    "tt99": 271721.0,
    "itl": 262.9,
    "latency": 76326.6,
    "tail": 341142.4,
    "start": 6.1,
    "rps": 0.377,
    "cost": 10.03254,
    "input": 896.0,
    "output": 256.0,
    "success": 99.5
   },
   {
    "id": "ollama",
    "version": "0.34.4",
    "format": "GGUF Q8_0",
    "level": 1,
    "rate": 32.98,
    "ttft": 1260.4,
    "tt99": 1588.9,
    "itl": 25.4,
    "latency": 7724.0,
    "tail": 8747.6,
    "start": 8.1,
    "rps": 0.129,
    "cost": 29.39492,
    "input": 948.1,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "ollama",
    "version": "0.34.4",
    "format": "GGUF Q8_0",
    "level": 10,
    "rate": 32.82,
    "ttft": 71060.9,
    "tt99": 77574.6,
    "itl": 25.4,
    "latency": 77520.0,
    "tail": 84019.9,
    "start": 5.0,
    "rps": 0.128,
    "cost": 29.53822,
    "input": 948.1,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "ollama",
    "version": "0.34.4",
    "format": "GGUF Q8_0",
    "level": 50,
    "rate": 32.89,
    "ttft": 381065.8,
    "tt99": 385041.0,
    "itl": 25.4,
    "latency": 387568.6,
    "tail": 391540.9,
    "start": 8.1,
    "rps": 0.128,
    "cost": 29.47536,
    "input": 948.1,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "sglang",
    "version": "0.5.20",
    "format": "FP8",
    "level": 1,
    "rate": 81.27,
    "ttft": 78.5,
    "tt99": 87.2,
    "itl": 12.1,
    "latency": 3153.9,
    "tail": 3162.7,
    "start": 152.7,
    "rps": 0.317,
    "cost": 11.92869,
    "input": 896.1,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "sglang",
    "version": "0.5.20",
    "format": "FP8",
    "level": 10,
    "rate": 626.57,
    "ttft": 527.4,
    "tt99": 564.2,
    "itl": 13.9,
    "latency": 4083.2,
    "tail": 4131.6,
    "start": 152.8,
    "rps": 2.448,
    "cost": 1.54722,
    "input": 896.1,
    "output": 256.0,
    "success": 100.0
   },
   {
    "id": "sglang",
    "version": "0.5.20",
    "format": "FP8",
    "level": 50,
    "rate": 1724.82,
    "ttft": 1466.4,
    "tt99": 2419.9,
    "itl": 23.3,
    "latency": 7412.6,
    "tail": 7444.0,
    "start": 152.8,
    "rps": 6.738,
    "cost": 0.56206,
    "input": 896.1,
    "output": 256.0,
    "success": 100.0
   }
  ]
 },
 {
  "source": "Michał Wojdylak",
  "urls": [
   "https://github.com/michalwojdylak/llm-inference-benchmarks/blob/721f035ebe317b2c7bfc6d90944d2b5cfc4292a3/README.md",
   "https://github.com/michalwojdylak/llm-inference-benchmarks/blob/721f035ebe317b2c7bfc6d90944d2b5cfc4292a3/equal-kv-budget/README.md"
  ],
  "model": "Qwen3 32B",
  "hardware": "NVIDIA L40S",
  "test": "Serving",
  "date": "Nov 2026",
  "note": "AIPerf on one L40S 48 GB. 30 warmups, 300 requests, a shared 35,328-token FP8 KV budget. First token and inter-token times are means. Arrival waves influence queue times. Fixed input and output of 1,024 and 256 tokens.",
  "metrics": [
   "rate",
   "meanTT",
   "meanIT",
   "tt99"
  ],
  "axis": "Concurrency",
  "rows": [
   {
    "id": "vllm",
    "version": "0.32.0",
    "format": "FP8",
    "level": 8,
    "rate": 119.2,
    "meanTT": 4202,
    "meanIT": 50.1,
    "tt99": 6724,
    "rps": 0.47
   },
   {
    "id": "sglang",
    "version": "0.5.9",
    "format": "FP8",
    "level": 8,
    "rate": 118,
    "meanTT": 2365,
    "meanIT": 58,
    "tt99": 2640,
    "rps": 0.46
   },
   {
    "id": "tensorrt-llm",
    "version": "1.2.1",
    "format": "FP8",
    "level": 8,
    "rate": 119.4,
    "meanTT": 1122,
    "meanIT": 54.7,
    "tt99": 1824,
    "rps": 0.47
   },
   {
    "id": "vllm",
    "version": "0.32.0",
    "format": "FP8",
    "level": 32,
    "rate": 230.3,
    "meanTT": 9181,
    "meanIT": 98.5,
    "tt99": 16569,
    "rps": 0.9
   },
   {
    "id": "sglang",
    "version": "0.5.9",
    "format": "FP8",
    "level": 32,
    "rate": 282.1,
    "meanTT": 9080,
    "meanIT": 76.1,
    "tt99": 28291,
    "rps": 1.1
   },
   {
    "id": "tensorrt-llm",
    "version": "1.2.1",
    "format": "FP8",
    "level": 32,
    "rate": 295.1,
    "meanTT": 6336,
    "meanIT": 70.2,
    "tt99": 23384,
    "rps": 1.15
   },
   {
    "id": "vllm",
    "version": "0.32.0",
    "format": "FP8",
    "level": 64,
    "rate": 228.9,
    "meanTT": 40408,
    "meanIT": 99.2,
    "tt99": 63466,
    "rps": 0.89
   },
   {
    "id": "sglang",
    "version": "0.5.9",
    "format": "FP8",
    "level": 64,
    "rate": 283.3,
    "meanTT": 34020,
    "meanIT": 77.5,
    "tt99": 53361,
    "rps": 1.11
   },
   {
    "id": "tensorrt-llm",
    "version": "1.2.1",
    "format": "FP8",
    "level": 64,
    "rate": 298.7,
    "meanTT": 30137,
    "meanIT": 71.5,
    "tt99": 46226,
    "rps": 1.17
   }
  ]
 },
 {
  "source": "Michał Wojdylak",
  "urls": [
   "https://github.com/michalwojdylak/llm-inference-benchmarks/blob/721f035ebe317b2c7bfc6d90944d2b5cfc4292a3/README.md",
   "https://github.com/michalwojdylak/llm-inference-benchmarks/blob/721f035ebe317b2c7bfc6d90944d2b5cfc4292a3/equal-kv-budget/README.md"
  ],
  "model": "Qwen3 32B",
  "hardware": "NVIDIA L40S",
  "test": "Long context",
  "date": "Nov 2026",
  "note": "AIPerf on one L40S 48 GB. 30 warmups, 300 requests, a shared 35,328-token FP8 KV budget. First token and inter-token times are means. Arrival waves influence queue times. Fixed input and output of 8,000 and 512 tokens.",
  "metrics": [
   "rate",
   "meanTT",
   "meanIT",
   "tt99"
  ],
  "axis": "Concurrency",
  "rows": [
   {
    "id": "vllm",
    "version": "0.32.0",
    "format": "FP8",
    "level": 8,
    "rate": 46,
    "meanTT": 51602,
    "meanIT": 72.3,
    "tt99": 54478,
    "rps": 0.09
   },
   {
    "id": "sglang",
    "version": "0.5.9",
    "format": "FP8",
    "level": 8,
    "rate": 48.9,
    "meanTT": 48263,
    "meanIT": 68.4,
    "tt99": 53816,
    "rps": 0.1
   },
   {
    "id": "tensorrt-llm",
    "version": "1.2.1",
    "format": "FP8",
    "level": 8,
    "rate": 25.1,
    "meanTT": 82437,
    "meanIT": 155.6,
    "tt99": 85486,
    "rps": 0.05
   }
  ]
 },
 {
  "source": "Inference Bench",
  "urls": [
   "https://github.com/ree2raz/inference-bench/blob/621910011ce0dc925611d1d1e66f64add168bc01/results/v2_a100_vllm_fp16.jsonl",
   "https://github.com/ree2raz/inference-bench/blob/621910011ce0dc925611d1d1e66f64add168bc01/results/v2_a100_sglang_fp16.jsonl"
  ],
  "model": "Qwen2.5 7B",
  "hardware": "NVIDIA A100",
  "test": "Chat · FP16",
  "date": "May 2026",
  "note": "40 GB GPU. The v2 JSONL files report 100 requests per load and up to 128 output tokens. Single repeats. The project summary rounds or differs from some raw measurements.",
  "metrics": [
   "rate",
   "ttft",
   "tpot",
   "tail"
  ],
  "axis": "Concurrency",
  "rows": [
   {
    "id": "vllm",
    "format": "FP16",
    "version": "0.20.1",
    "level": 1,
    "rate": 79.92,
    "ttft": 25.1,
    "tt95": 26.599999999999998,
    "tpot": 12.4,
    "latency": 1600.2,
    "p95": 1602.0,
    "tail": 1612.4,
    "success": 100.0
   },
   {
    "id": "vllm",
    "format": "FP16",
    "version": "0.20.1",
    "level": 16,
    "rate": 1096.07,
    "ttft": 73.2,
    "tt95": 88.6,
    "tpot": 12.6,
    "latency": 1676.7,
    "p95": 1690.1999999999998,
    "tail": 1695.1000000000001,
    "success": 100.0
   },
   {
    "id": "vllm",
    "format": "FP16",
    "version": "0.20.1",
    "level": 64,
    "rate": 3114.2,
    "ttft": 173.2,
    "tt95": 191.3,
    "tpot": 15.2,
    "latency": 2096.5,
    "p95": 2147.9,
    "tail": 2150.3,
    "success": 100.0
   },
   {
    "id": "sglang",
    "format": "FP16",
    "version": "latest at test",
    "level": 1,
    "rate": 60.53,
    "ttft": 37.6,
    "tt95": 43.0,
    "tpot": 16.2,
    "latency": 2092.5,
    "p95": 2211.6,
    "tail": 2805.0,
    "success": 100.0
   },
   {
    "id": "sglang",
    "format": "FP16",
    "version": "latest at test",
    "level": 16,
    "rate": 829.49,
    "ttft": 75.6,
    "tt95": 83.2,
    "tpot": 16.8,
    "latency": 2205.1,
    "p95": 2224.2999999999997,
    "tail": 2228.4,
    "success": 100.0
   },
   {
    "id": "sglang",
    "format": "FP16",
    "version": "latest at test",
    "level": 64,
    "rate": 2177.55,
    "ttft": 601.8,
    "tt95": 642.7,
    "tpot": 20.1,
    "latency": 3151.3,
    "p95": 3195.0,
    "tail": 3196.7,
    "success": 100.0
   }
  ]
 },
 {
  "source": "Inference Bench",
  "urls": [
   "https://github.com/ree2raz/inference-bench/blob/621910011ce0dc925611d1d1e66f64add168bc01/results/v2_a100_vllm_marlin.jsonl",
   "https://github.com/ree2raz/inference-bench/blob/621910011ce0dc925611d1d1e66f64add168bc01/results/v2_a100_sglang_marlin.jsonl"
  ],
  "model": "Qwen2.5 7B",
  "hardware": "NVIDIA A100",
  "test": "Chat · AWQ Marlin",
  "date": "May 2026",
  "note": "40 GB GPU. The v2 JSONL files report 100 requests per load and up to 128 output tokens. Single repeats. The project summary rounds or differs from some raw measurements.",
  "metrics": [
   "rate",
   "ttft",
   "tpot",
   "tail"
  ],
  "axis": "Concurrency",
  "rows": [
   {
    "id": "vllm",
    "format": "AWQ Marlin",
    "version": "0.20.1",
    "level": 1,
    "rate": 177.1,
    "ttft": 19.2,
    "tt95": 21.8,
    "tpot": 5.5,
    "latency": 718.7,
    "p95": 721.9,
    "tail": 826.0,
    "success": 100.0
   },
   {
    "id": "vllm",
    "format": "AWQ Marlin",
    "version": "0.20.1",
    "level": 16,
    "rate": 2284.78,
    "ttft": 59.4,
    "tt95": 69.3,
    "tpot": 6.0,
    "latency": 819.2,
    "p95": 830.7,
    "tail": 832.5,
    "success": 100.0
   },
   {
    "id": "vllm",
    "format": "AWQ Marlin",
    "version": "0.20.1",
    "level": 64,
    "rate": 4894.81,
    "ttft": 170.7,
    "tt95": 198.7,
    "tpot": 10.0,
    "latency": 1435.5,
    "p95": 1513.8,
    "tail": 1515.0,
    "success": 100.0
   },
   {
    "id": "sglang",
    "format": "AWQ Marlin",
    "version": "latest at test",
    "level": 1,
    "rate": 194.57,
    "ttft": 19.7,
    "tt95": 23.400000000000002,
    "tpot": 5.0,
    "latency": 650.8000000000001,
    "p95": 655.0,
    "tail": 744.6,
    "success": 100.0
   },
   {
    "id": "sglang",
    "format": "AWQ Marlin",
    "version": "latest at test",
    "level": 16,
    "rate": 2340.82,
    "ttft": 62.8,
    "tt95": 69.8,
    "tpot": 5.7,
    "latency": 789.4,
    "p95": 801.3000000000001,
    "tail": 804.5,
    "success": 100.0
   },
   {
    "id": "sglang",
    "format": "AWQ Marlin",
    "version": "latest at test",
    "level": 64,
    "rate": 2228.6,
    "ttft": 159.6,
    "tt95": 212.5,
    "tpot": 21.3,
    "latency": 2872.2,
    "p95": 2922.8999999999996,
    "tail": 2925.8,
    "success": 100.0
   }
  ]
 },
 {
  "source": "Inference Bench",
  "urls": [
   "https://github.com/ree2raz/inference-bench/blob/621910011ce0dc925611d1d1e66f64add168bc01/results/summary.csv"
  ],
  "model": "Qwen2.5 7B",
  "hardware": "NVIDIA L4",
  "test": "Chat · FP16",
  "date": "May 2026",
  "note": "Three repeats, up to 256 input and 128 output tokens. L4 24 GB. Medians from the project CSV. Streaming comparison excludes the non-streaming llama.cpp run.",
  "metrics": [
   "rate",
   "ttft",
   "tpot",
   "tail"
  ],
  "axis": "Concurrency",
  "rows": [
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "FP16",
    "level": 1,
    "rate": 17.12,
    "success": 100.0,
    "ttft": 118.6,
    "tt95": 130.4,
    "tpot": 57.7,
    "latency": 7447.2,
    "p95": 7663.4,
    "tail": 7687.5
   },
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "FP16",
    "level": 4,
    "rate": 66.77,
    "success": 100.0,
    "ttft": 119.3,
    "tt95": 255.2,
    "tpot": 58.9,
    "latency": 7603.1,
    "p95": 7945.7,
    "tail": 7991.9
   },
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "FP16",
    "level": 16,
    "rate": 261.47,
    "success": 100.0,
    "ttft": 221.6,
    "tt95": 232.2,
    "tpot": 60.1,
    "latency": 7859.1,
    "p95": 7871.1,
    "tail": 7877.8
   },
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "FP16",
    "level": 32,
    "rate": 483.31,
    "success": 100.0,
    "ttft": 244.2,
    "tt95": 276.5,
    "tpot": 64.9,
    "latency": 8505.7,
    "p95": 8539.3,
    "tail": 8546.8
   },
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "FP16",
    "level": 64,
    "rate": 913.9,
    "success": 100.0,
    "ttft": 313.5,
    "tt95": 338.1,
    "tpot": 69.0,
    "latency": 9080.2,
    "p95": 9123.2,
    "tail": 9125.9
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "FP16",
    "level": 1,
    "rate": 17.11,
    "success": 100.0,
    "ttft": 69.4,
    "tt95": 72.4,
    "tpot": 58.3,
    "latency": 7478.1,
    "p95": 7507.7,
    "tail": 7525.3
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "FP16",
    "level": 4,
    "rate": 66.16,
    "success": 100.0,
    "ttft": 122.6,
    "tt95": 125.6,
    "tpot": 60.0,
    "latency": 7738.6,
    "p95": 7775.1,
    "tail": 7788.4
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "FP16",
    "level": 16,
    "rate": 254.83,
    "success": 100.0,
    "ttft": 195.6,
    "tt95": 226.7,
    "tpot": 61.8,
    "latency": 8047.1,
    "p95": 8080.8,
    "tail": 8082.6
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "FP16",
    "level": 32,
    "rate": 460.71,
    "success": 100.0,
    "ttft": 344.6,
    "tt95": 355.2,
    "tpot": 67.9,
    "latency": 8948.0,
    "p95": 8986.3,
    "tail": 8989.4
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "FP16",
    "level": 64,
    "rate": 831.76,
    "success": 100.0,
    "ttft": 578.1,
    "tt95": 598.1,
    "tpot": 75.7,
    "latency": 10194.8,
    "p95": 10216.2,
    "tail": 10220.8
   }
  ]
 },
 {
  "source": "Inference Bench",
  "urls": [
   "https://github.com/ree2raz/inference-bench/blob/621910011ce0dc925611d1d1e66f64add168bc01/results/summary.csv"
  ],
  "model": "Qwen2.5 7B",
  "hardware": "NVIDIA L4",
  "test": "Chat · AWQ",
  "date": "May 2026",
  "note": "Three repeats, up to 256 input and 128 output tokens. L4 24 GB. Medians from the project CSV. A dependency downgrade slowed SGLang AWQ.",
  "metrics": [
   "rate",
   "ttft",
   "tpot",
   "tail"
  ],
  "axis": "Concurrency",
  "rows": [
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "AWQ",
    "level": 1,
    "rate": 8.27,
    "success": 100.0,
    "ttft": 242.5,
    "tt95": 246.8,
    "tpot": 120.0,
    "latency": 15484.8,
    "p95": 15496.0,
    "tail": 15501.5
   },
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "AWQ",
    "level": 4,
    "rate": 33.24,
    "success": 100.0,
    "ttft": 240.4,
    "tt95": 244.5,
    "tpot": 119.4,
    "latency": 15402.8,
    "p95": 15413.5,
    "tail": 15424.2
   },
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "AWQ",
    "level": 16,
    "rate": 133.4,
    "success": 100.0,
    "ttft": 230.5,
    "tt95": 242.0,
    "tpot": 119.1,
    "latency": 15351.1,
    "p95": 15366.4,
    "tail": 15400.0
   },
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "AWQ",
    "level": 32,
    "rate": 261.77,
    "success": 100.0,
    "ttft": 335.1,
    "tt95": 495.4,
    "tpot": 120.1,
    "latency": 15690.8,
    "p95": 15734.2,
    "tail": 15748.9
   },
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "AWQ",
    "level": 64,
    "rate": 505.83,
    "success": 100.0,
    "ttft": 515.5,
    "tt95": 555.3,
    "tpot": 124.9,
    "latency": 16379.4,
    "p95": 16412.6,
    "tail": 16418.0
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "AWQ",
    "level": 1,
    "rate": 43.19,
    "success": 100.0,
    "ttft": 35.6,
    "tt95": 39.8,
    "tpot": 22.9,
    "latency": 2947.8,
    "p95": 2969.4,
    "tail": 2973.0
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "AWQ",
    "level": 4,
    "rate": 162.58,
    "success": 100.0,
    "ttft": 65.7,
    "tt95": 82.6,
    "tpot": 24.2,
    "latency": 3141.1,
    "p95": 3214.6,
    "tail": 3273.9
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "AWQ",
    "level": 16,
    "rate": 549.07,
    "success": 100.0,
    "ttft": 228.7,
    "tt95": 265.7,
    "tpot": 27.9,
    "latency": 3763.7,
    "p95": 3827.4,
    "tail": 3832.1
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "AWQ",
    "level": 32,
    "rate": 752.23,
    "success": 100.0,
    "ttft": 441.5,
    "tt95": 478.0,
    "tpot": 40.3,
    "latency": 5551.3,
    "p95": 5586.8,
    "tail": 5592.9
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "AWQ",
    "level": 64,
    "rate": 975.64,
    "success": 100.0,
    "ttft": 651.1,
    "tt95": 851.0,
    "tpot": 67.7,
    "latency": 9375.2,
    "p95": 9440.2,
    "tail": 9448.0
   }
  ]
 },
 {
  "source": "Inference Bench",
  "urls": [
   "https://github.com/ree2raz/inference-bench/blob/621910011ce0dc925611d1d1e66f64add168bc01/results/summary.csv"
  ],
  "model": "Qwen2.5 7B",
  "hardware": "NVIDIA L4",
  "test": "Long context · FP16",
  "date": "May 2026",
  "note": "One repeat, up to 2,048 input and 512 output tokens. L4 24 GB. Medians from the project CSV. Streaming comparison excludes the non-streaming llama.cpp run.",
  "metrics": [
   "rate",
   "ttft",
   "tpot",
   "tail"
  ],
  "axis": "Concurrency",
  "rows": [
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "FP16",
    "level": 1,
    "rate": 17.13,
    "success": 100.0,
    "ttft": 119.8,
    "tt95": 448.0,
    "tpot": 58.2,
    "latency": 29873.1,
    "p95": 30079.3,
    "tail": 30216.7
   },
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "FP16",
    "level": 16,
    "rate": 249.28,
    "success": 100.0,
    "ttft": 247.1,
    "tt95": 310.1,
    "tpot": 63.9,
    "latency": 32897.7,
    "p95": 33123.0,
    "tail": 33131.2
   },
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "FP16",
    "level": 64,
    "rate": 839.56,
    "success": 100.0,
    "ttft": 889.4,
    "tt95": 948.4,
    "tpot": 76.4,
    "latency": 39977.4,
    "p95": 40069.0,
    "tail": 40075.6
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "FP16",
    "level": 1,
    "rate": 16.94,
    "success": 100.0,
    "ttft": 75.6,
    "tt95": 423.1,
    "tpot": 58.9,
    "latency": 30192.4,
    "p95": 30530.0,
    "tail": 30600.5
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "FP16",
    "level": 16,
    "rate": 242.64,
    "success": 100.0,
    "ttft": 204.0,
    "tt95": 256.3,
    "tpot": 65.9,
    "latency": 33893.2,
    "p95": 33979.1,
    "tail": 33982.6
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "FP16",
    "level": 64,
    "rate": 776.53,
    "success": 100.0,
    "ttft": 680.9,
    "tt95": 811.8,
    "tpot": 84.7,
    "latency": 43957.4,
    "p95": 44137.0,
    "tail": 44140.7
   }
  ]
 },
 {
  "source": "Inference Bench",
  "urls": [
   "https://github.com/ree2raz/inference-bench/blob/621910011ce0dc925611d1d1e66f64add168bc01/results/summary.csv"
  ],
  "model": "Qwen2.5 7B",
  "hardware": "NVIDIA L4",
  "test": "Long context · AWQ",
  "date": "May 2026",
  "note": "One repeat, up to 2,048 input and 512 output tokens. L4 24 GB. Medians from the project CSV. A dependency downgrade slowed SGLang AWQ.",
  "metrics": [
   "rate",
   "ttft",
   "tpot",
   "tail"
  ],
  "axis": "Concurrency",
  "rows": [
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "AWQ",
    "level": 1,
    "rate": 8.29,
    "success": 100.0,
    "ttft": 245.8,
    "tt95": 576.9,
    "tpot": 120.3,
    "latency": 61692.2,
    "p95": 62193.3,
    "tail": 62219.8
   },
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "AWQ",
    "level": 16,
    "rate": 129.75,
    "success": 100.0,
    "ttft": 249.9,
    "tt95": 481.1,
    "tpot": 123.0,
    "latency": 63086.8,
    "p95": 63511.6,
    "tail": 63517.9
   },
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "AWQ",
    "level": 64,
    "rate": 486.93,
    "success": 100.0,
    "ttft": 637.2,
    "tt95": 664.2,
    "tpot": 132.8,
    "latency": 68474.8,
    "p95": 68501.7,
    "tail": 68507.8
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "AWQ",
    "level": 1,
    "rate": 42.11,
    "success": 100.0,
    "ttft": 41.1,
    "tt95": 509.5,
    "tpot": 23.6,
    "latency": 12111.5,
    "p95": 12555.7,
    "tail": 12620.6
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "AWQ",
    "level": 16,
    "rate": 501.23,
    "success": 100.0,
    "ttft": 227.6,
    "tt95": 279.8,
    "tpot": 31.8,
    "latency": 16488.4,
    "p95": 16586.0,
    "tail": 16590.4
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "AWQ",
    "level": 64,
    "rate": 893.45,
    "success": 100.0,
    "ttft": 700.3,
    "tt95": 994.7,
    "tpot": 78.2,
    "latency": 40755.4,
    "p95": 40952.7,
    "tail": 40958.0
   }
  ]
 },
 {
  "source": "Inference Bench",
  "urls": [
   "https://github.com/ree2raz/inference-bench/blob/621910011ce0dc925611d1d1e66f64add168bc01/results/summary.csv"
  ],
  "model": "Qwen3 8B",
  "hardware": "NVIDIA L4",
  "test": "Reasoning · FP16",
  "date": "May 2026",
  "note": "30 multi-step prompts. One repeat, including thinking time. L4 24 GB. Medians from the project CSV. Streaming comparison excludes the non-streaming llama.cpp run.",
  "metrics": [
   "rate",
   "ttft",
   "tpot",
   "tail"
  ],
  "axis": "Concurrency",
  "rows": [
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "FP16",
    "level": 1,
    "rate": 15.81,
    "success": 100.0,
    "ttft": 198.4,
    "tt95": 217.0,
    "tpot": 63.3,
    "latency": 429394.9,
    "p95": 522640.4,
    "tail": 523443.6
   },
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "FP16",
    "level": 4,
    "rate": 55.78,
    "success": 100.0,
    "ttft": 283.1,
    "tt95": 290.3,
    "tpot": 71.9,
    "latency": 502181.4,
    "p95": 596713.2,
    "tail": 601017.3
   },
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "FP16",
    "level": 16,
    "rate": 146.96,
    "success": 90.0,
    "ttft": 393.6,
    "tt95": 513714.7,
    "tpot": 76.2,
    "latency": 791718.4,
    "p95": 1074663.2,
    "tail": 1148037.5
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "FP16",
    "level": 1,
    "rate": 15.42,
    "success": 100.0,
    "ttft": 151.7,
    "tt95": 153.5,
    "tpot": 64.6,
    "latency": 528653.7,
    "p95": 530787.2,
    "tail": 531751.2
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "FP16",
    "level": 4,
    "rate": 54.81,
    "success": 100.0,
    "ttft": 232.6,
    "tt95": 271.9,
    "tpot": 73.2,
    "latency": 591444.9,
    "p95": 607756.7,
    "tail": 610968.1
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "FP16",
    "level": 16,
    "rate": 174.21,
    "success": 100.0,
    "ttft": 453.9,
    "tt95": 455.9,
    "tpot": 81.0,
    "latency": 625107.5,
    "p95": 979430.1,
    "tail": 1016368.7
   }
  ]
 },
 {
  "source": "Inference Bench",
  "urls": [
   "https://github.com/ree2raz/inference-bench/blob/621910011ce0dc925611d1d1e66f64add168bc01/results/summary.csv"
  ],
  "model": "Qwen3 8B",
  "hardware": "NVIDIA L4",
  "test": "Reasoning · AWQ",
  "date": "May 2026",
  "note": "30 multi-step prompts. One repeat, including thinking time. L4 24 GB. Medians from the project CSV. A dependency downgrade slowed SGLang AWQ.",
  "metrics": [
   "rate",
   "ttft",
   "tpot",
   "tail"
  ],
  "axis": "Concurrency",
  "rows": [
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "AWQ",
    "level": 1,
    "rate": 8.04,
    "success": 100.0,
    "ttft": 376.9,
    "tt95": 385.0,
    "tpot": 124.5,
    "latency": 1019855.1,
    "p95": 1020480.8,
    "tail": 1020600.8
   },
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "AWQ",
    "level": 4,
    "rate": 29.01,
    "success": 100.0,
    "ttft": 515.3,
    "tt95": 554.3,
    "tpot": 138.1,
    "latency": 1076177.3,
    "p95": 1140409.2,
    "tail": 1140414.6
   },
   {
    "id": "sglang",
    "version": "0.4.6",
    "format": "AWQ",
    "level": 16,
    "rate": 110.54,
    "success": 100.0,
    "ttft": 505.0,
    "tt95": 508.6,
    "tpot": 145.1,
    "latency": 912819.3,
    "p95": 1194984.2,
    "tail": 1194984.8
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "AWQ",
    "level": 1,
    "rate": 24.98,
    "success": 100.0,
    "ttft": 113.1,
    "tt95": 156.2,
    "tpot": 39.7,
    "latency": 308943.2,
    "p95": 338287.3,
    "tail": 346573.0
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "AWQ",
    "level": 4,
    "rate": 99.2,
    "success": 100.0,
    "ttft": 135.8,
    "tt95": 164.9,
    "tpot": 40.0,
    "latency": 325566.4,
    "p95": 334121.0,
    "tail": 334121.3
   },
   {
    "id": "vllm",
    "version": "0.8.5",
    "format": "AWQ",
    "level": 16,
    "rate": 345.49,
    "success": 100.0,
    "ttft": 524.5,
    "tt95": 527.9,
    "tpot": 47.0,
    "latency": 374453.8,
    "p95": 386999.0,
    "tail": 386999.4
   }
  ]
 },
 {
  "source": "Inkling project",
  "urls": [
   "https://github.com/ozzenerol/inkling-engine/blob/de5955ad154af534be118adcba6bc7a58c464443/docs/RESULTS.md"
  ],
  "model": "Inkling 2 Mini",
  "hardware": "Apple M3 Max",
  "test": "Cold prompts",
  "date": "Nov 2026",
  "note": "Author measurements on a 48 GB Mac. One cold ctxbench run per point, 400 output tokens at temperature 0.7. Both use 4/8-bit weights. Three MLX rows come from the earlier project brief. Treat single runs as exploratory.",
  "metrics": [
   "gen",
   "pre"
  ],
  "axis": "Context",
  "rows": [
   {
    "id": "inkling",
    "version": "68d0a8a",
    "format": "4/8-bit",
    "level": "1.2k",
    "gen": 38.5,
    "pre": 808.3
   },
   {
    "id": "mlx-vlm",
    "version": "0.8.0 + DSpark",
    "format": "4/8-bit",
    "level": "1.2k",
    "gen": 23.1,
    "pre": 564.8
   },
   {
    "id": "inkling",
    "version": "68d0a8a",
    "format": "4/8-bit",
    "level": "9.5k",
    "gen": 38.4,
    "pre": 830.7
   },
   {
    "id": "mlx-vlm",
    "version": "0.8.0 + DSpark",
    "format": "4/8-bit",
    "level": "9.5k",
    "gen": 24.2,
    "pre": 602.5
   },
   {
    "id": "inkling",
    "version": "68d0a8a",
    "format": "4/8-bit",
    "level": "18.9k",
    "gen": 36.9,
    "pre": 795
   },
   {
    "id": "mlx-vlm",
    "version": "0.8.0 + DSpark",
    "format": "4/8-bit",
    "level": "18.9k",
    "gen": 23.3,
    "pre": 571
   },
   {
    "id": "inkling",
    "version": "68d0a8a",
    "format": "4/8-bit",
    "level": "38.6k",
    "gen": 32.4,
    "pre": 722.8
   },
   {
    "id": "mlx-vlm",
    "version": "0.8.0 + DSpark",
    "format": "4/8-bit",
    "level": "38.6k",
    "gen": 22,
    "pre": 495.4
   },
   {
    "id": "inkling",
    "version": "68d0a8a",
    "format": "4/8-bit",
    "level": "78.1k",
    "gen": 30.4,
    "pre": 603.3
   },
   {
    "id": "mlx-vlm",
    "version": "0.8.0 + DSpark",
    "format": "4/8-bit",
    "level": "78.1k",
    "gen": 16.5,
    "pre": 385
   },
   {
    "id": "inkling",
    "version": "68d0a8a",
    "format": "4/8-bit",
    "level": "127.5k",
    "gen": 26.2,
    "pre": 497.7
   },
   {
    "id": "mlx-vlm",
    "version": "0.8.0 + DSpark",
    "format": "4/8-bit",
    "level": "127.5k",
    "gen": 13.8,
    "pre": 324
   }
  ]
 },
 {
  "source": "Kineticsystem",
  "urls": [
   "https://github.com/kineticsystem/qwen-4090-bench/blob/0c9b2c91f6d30f8fac9b71e5cdb057919829d9ce/README.md",
   "https://github.com/kineticsystem/qwen-4090-bench/blob/0c9b2c91f6d30f8fac9b71e5cdb057919829d9ce/doc/research/REPORT.md"
  ],
  "model": "Qwen3.8 27B",
  "hardware": "NVIDIA RTX 4090",
  "test": "NInfer precise",
  "date": "Nov 2026",
  "note": "Six short prompts, thinking off. Greedy accuracy on 250 GSM8K and 164 HumanEval items. Small accuracy gaps may be noise. The llama.cpp baseline uses a TurboQuant fork. Weights and cache formats differ. Context is the packaged serving limit with display headroom, not the tested prompt length.",
  "metrics": [
   "gen",
   "gsm",
   "human"
  ],
  "axis": "Workload",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "",
    "format": "TurboQuant",
    "level": "Short",
    "ctx": 128,
    "gen": 89.6,
    "gsm": 97.2,
    "human": 96.3
   },
   {
    "id": "openjet",
    "version": "",
    "format": "OpenJet",
    "level": "Short",
    "ctx": 64,
    "gen": 135.9,
    "gsm": 95.6,
    "human": 96.3
   },
   {
    "id": "ninfer",
    "version": "",
    "format": "precise",
    "level": "Short",
    "ctx": 116,
    "gen": 137.4,
    "gsm": 97.6,
    "human": 95.1
   },
   {
    "id": "azllm",
    "version": "",
    "format": "228k",
    "level": "Short",
    "ctx": 228,
    "gen": 228.8,
    "gsm": 96.8,
    "human": 95.7
   }
  ]
 },
 {
  "source": "Kineticsystem",
  "urls": [
   "https://github.com/kineticsystem/qwen-4090-bench/blob/0c9b2c91f6d30f8fac9b71e5cdb057919829d9ce/README.md",
   "https://github.com/kineticsystem/qwen-4090-bench/blob/0c9b2c91f6d30f8fac9b71e5cdb057919829d9ce/doc/research/REPORT.md"
  ],
  "model": "Qwen3.8 27B",
  "hardware": "NVIDIA RTX 4090",
  "test": "NInfer long",
  "date": "Nov 2026",
  "note": "Six short prompts, thinking off. Greedy accuracy on 250 GSM8K and 164 HumanEval items. Small accuracy gaps may be noise. The llama.cpp baseline uses a TurboQuant fork. Weights and cache formats differ. Context is the packaged serving limit with display headroom, not the tested prompt length.",
  "metrics": [
   "gen",
   "gsm",
   "human"
  ],
  "axis": "Workload",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "",
    "format": "TurboQuant",
    "level": "Short",
    "ctx": 128,
    "gen": 89.6,
    "gsm": 97.2,
    "human": 96.3
   },
   {
    "id": "openjet",
    "version": "",
    "format": "OpenJet",
    "level": "Short",
    "ctx": 64,
    "gen": 135.9,
    "gsm": 95.6,
    "human": 96.3
   },
   {
    "id": "ninfer",
    "version": "",
    "format": "long",
    "level": "Short",
    "ctx": 172,
    "gen": 139,
    "gsm": 96,
    "human": 96.3
   },
   {
    "id": "azllm",
    "version": "",
    "format": "228k",
    "level": "Short",
    "ctx": 228,
    "gen": 228.8,
    "gsm": 96.8,
    "human": 95.7
   }
  ]
 },
 {
  "source": "Kineticsystem",
  "urls": [
   "https://github.com/kineticsystem/qwen-4090-bench/blob/0c9b2c91f6d30f8fac9b71e5cdb057919829d9ce/README.md",
   "https://github.com/kineticsystem/qwen-4090-bench/blob/0c9b2c91f6d30f8fac9b71e5cdb057919829d9ce/doc/research/REPORT.md"
  ],
  "model": "Qwen3.8 27B",
  "hardware": "NVIDIA RTX 4090",
  "test": "NInfer fast",
  "date": "Nov 2026",
  "note": "Six short prompts, thinking off. Greedy accuracy on 250 GSM8K and 164 HumanEval items. Small accuracy gaps may be noise. The llama.cpp baseline uses a TurboQuant fork. Weights and cache formats differ. Context is the packaged serving limit with display headroom, not the tested prompt length.",
  "metrics": [
   "gen",
   "gsm",
   "human"
  ],
  "axis": "Workload",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "",
    "format": "TurboQuant",
    "level": "Short",
    "ctx": 128,
    "gen": 89.6,
    "gsm": 97.2,
    "human": 96.3
   },
   {
    "id": "openjet",
    "version": "",
    "format": "OpenJet",
    "level": "Short",
    "ctx": 64,
    "gen": 135.9,
    "gsm": 95.6,
    "human": 96.3
   },
   {
    "id": "ninfer",
    "version": "",
    "format": "fast",
    "level": "Short",
    "ctx": 76,
    "gen": 166,
    "gsm": 97.2,
    "human": 95.7
   },
   {
    "id": "azllm",
    "version": "",
    "format": "228k",
    "level": "Short",
    "ctx": 228,
    "gen": 228.8,
    "gsm": 96.8,
    "human": 95.7
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 122B-A10B",
  "hardware": "DGX Spark",
  "test": "Decode · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "512",
    "n": 2,
    "gen": 6.58,
    "pre": 108.64,
    "ttft": 90027.06,
    "latency": 90027.0,
    "rate": 6.4701
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 21.96,
    "pre": 194.62,
    "ttft": 507.13,
    "latency": 23824.0,
    "rate": 21.4909
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 23.62,
    "pre": 181.13,
    "ttft": 205877.53,
    "latency": 229961.0,
    "rate": 8.9059
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 21.84,
    "pre": 195.77,
    "ttft": 389.37,
    "latency": 94269.0,
    "rate": 21.7251
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 23.27,
    "pre": 180.28,
    "ttft": 190555.75,
    "latency": 276746.0,
    "rate": 14.6566
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 21.48,
    "pre": 189.32,
    "ttft": 498.34,
    "latency": 172917.0,
    "rate": 21.4207
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 3,
    "gen": 7.77,
    "pre": 168.55,
    "ttft": 146524.25,
    "latency": 464437.0,
    "rate": 7.7277
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 21.39,
    "pre": 187.48,
    "ttft": 512.09,
    "latency": 171543.0,
    "rate": 21.3378
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 122B-A10B",
  "hardware": "DGX Spark",
  "test": "Prefill · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 405.88,
    "ttft": 111667.32,
    "latency": 111667.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 535.03,
    "ttft": 1255.88,
    "latency": 1578.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 497.12,
    "ttft": 114582.45,
    "latency": 114582.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 667.02,
    "ttft": 3848.43,
    "latency": 4179.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 507.21,
    "ttft": 211542.82,
    "latency": 211543.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 622.84,
    "ttft": 16313.22,
    "latency": 16671.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 10,
    "pre": 485.42,
    "ttft": 84357.755,
    "latency": 84357.5
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 450.29,
    "ttft": 90006.1,
    "latency": 90471.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 10,
    "pre": 458.765,
    "ttft": 210691.33,
    "latency": 210691.5
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 339.01,
    "ttft": 239679.88,
    "latency": 240235.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 27B",
  "hardware": "DGX Spark",
  "test": "Decode · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 11.51,
    "pre": 285.24,
    "ttft": 426.52,
    "latency": 44923.0,
    "rate": 11.3973
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 11.36,
    "pre": 420.03,
    "ttft": 45635.6,
    "latency": 45636.0,
    "rate": 11.2192
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "512",
    "n": 5,
    "gen": 8.51,
    "pre": 134.22,
    "ttft": 476.84,
    "latency": 60616.0,
    "rate": 8.4466
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 11.19,
    "pre": 269.85,
    "ttft": 400.16,
    "latency": 183387.0,
    "rate": 11.1676
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 11.3,
    "pre": 420.64,
    "ttft": 182389.29,
    "latency": 182389.0,
    "rate": 11.2287
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "2048",
    "n": 5,
    "gen": 8.48,
    "pre": 134.85,
    "ttft": 474.59,
    "latency": 241927.0,
    "rate": 8.4654
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 11.08,
    "pre": 270.52,
    "ttft": 423.48,
    "latency": 328812.0,
    "rate": 11.0647
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 11.27,
    "pre": 410.39,
    "ttft": 240740.47,
    "latency": 365545.0,
    "rate": 11.2052
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "4096",
    "n": 5,
    "gen": 8.46,
    "pre": 134.74,
    "ttft": 474.98,
    "latency": 484698.0,
    "rate": 8.4506
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 11.09,
    "pre": 274.75,
    "ttft": 290.2,
    "latency": 323407.0,
    "rate": 11.0815
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 11.27,
    "pre": 419.85,
    "ttft": 161004.27,
    "latency": 374944.0,
    "rate": 11.2043
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "8192",
    "n": 5,
    "gen": 8.42,
    "pre": 134.7,
    "ttft": 475.12,
    "latency": 973740.0,
    "rate": 8.4129
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 27B",
  "hardware": "DGX Spark",
  "test": "Prefill · Q4_K_M · 1k, 4k, 16k, 64k",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 661.64,
    "ttft": 1012.26,
    "latency": 1792.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 583.08,
    "ttft": 2131.73,
    "latency": 2132.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "1k",
    "n": 10,
    "pre": 1243.865,
    "ttft": 823.24,
    "latency": 1874.5
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 724.23,
    "ttft": 3538.0,
    "latency": 4348.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 596.7,
    "ttft": 5299.11,
    "latency": 5299.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "4k",
    "n": 10,
    "pre": 1524.53,
    "ttft": 2686.805,
    "latency": 3740.5
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 624.87,
    "ttft": 16274.62,
    "latency": 17173.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 600.82,
    "ttft": 17969.64,
    "latency": 17970.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "16k",
    "n": 10,
    "pre": 1613.99,
    "ttft": 10151.78,
    "latency": 11224.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 549.04,
    "ttft": 113943.08,
    "latency": 113943.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 423.95,
    "ttft": 95581.65,
    "latency": 96854.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "64k",
    "n": 10,
    "pre": 1500.77,
    "ttft": 43670.355,
    "latency": 44807.5
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 27B",
  "hardware": "DGX Spark",
  "test": "Prefill · Q4_K_M · 128k",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 518.07,
    "ttft": 211292.94,
    "latency": 211293.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 306.67,
    "ttft": 264065.37,
    "latency": 265637.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 27B",
  "hardware": "DGX Spark",
  "test": "Decode · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 7.6,
    "pre": 201.52,
    "ttft": 531.11,
    "latency": 67884.0,
    "rate": 7.5423
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 7.44,
    "pre": 335.91,
    "ttft": 69448.69,
    "latency": 69449.0,
    "rate": 7.3723
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 7.48,
    "pre": 200.98,
    "ttft": 516.65,
    "latency": 274189.0,
    "rate": 7.4693
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 7.41,
    "pre": 334.41,
    "ttft": 217034.59,
    "latency": 277478.0,
    "rate": 7.3808
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 7.42,
    "pre": 197.29,
    "ttft": 531.88,
    "latency": 456121.0,
    "rate": 7.4147
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 7.4,
    "pre": 326.58,
    "ttft": 226146.77,
    "latency": 555896.0,
    "rate": 7.3683
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 7.44,
    "pre": 208.49,
    "ttft": 373.62,
    "latency": 461801.0,
    "rate": 7.4338
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 7.39,
    "pre": 331.17,
    "ttft": 258246.91,
    "latency": 605182.0,
    "rate": 7.3647
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 27B",
  "hardware": "DGX Spark",
  "test": "Prefill · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 469.3,
    "ttft": 1426.64,
    "latency": 2604.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 424.66,
    "ttft": 2974.22,
    "latency": 2974.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 526.47,
    "ttft": 4870.79,
    "latency": 6079.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 438.41,
    "ttft": 7262.98,
    "latency": 7263.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 470.93,
    "ttft": 21575.12,
    "latency": 22868.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 443.66,
    "ttft": 24365.76,
    "latency": 24366.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 432.64,
    "ttft": 95289.19,
    "latency": 95289.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 347.4,
    "ttft": 116602.48,
    "latency": 118280.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 410.47,
    "ttft": 199163.13,
    "latency": 199163.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 261.86,
    "ttft": 309224.16,
    "latency": 311196.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 35B-A3B",
  "hardware": "DGX Spark",
  "test": "Decode · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 61.25,
    "pre": 613.08,
    "ttft": 134.81,
    "latency": 8493.0,
    "rate": 60.2849
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 59.19,
    "pre": 626.44,
    "ttft": 9159.63,
    "latency": 9160.0,
    "rate": 55.8952
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "512",
    "n": 5,
    "gen": 34.82,
    "pre": 483.9,
    "ttft": 132.26,
    "latency": 14840.0,
    "rate": 34.5013
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 59.0,
    "pre": 560.92,
    "ttft": 181.68,
    "latency": 34886.0,
    "rate": 58.7055
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 59.06,
    "pre": 633.08,
    "ttft": 35837.59,
    "latency": 35838.0,
    "rate": 57.146
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "2048",
    "n": 5,
    "gen": 34.36,
    "pre": 486.95,
    "ttft": 131.43,
    "latency": 59734.0,
    "rate": 34.2826
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 54.19,
    "pre": 540.16,
    "ttft": 203.75,
    "latency": 46880.0,
    "rate": 53.9622
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 58.33,
    "pre": 625.45,
    "ttft": 51439.01,
    "latency": 72192.0,
    "rate": 56.7034
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "4096",
    "n": 5,
    "gen": 34.39,
    "pre": 494.09,
    "ttft": 129.53,
    "latency": 71069.0,
    "rate": 34.3093
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 58.07,
    "pre": 567.94,
    "ttft": 187.74,
    "latency": 44678.0,
    "rate": 57.6515
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 58.29,
    "pre": 634.46,
    "ttft": 49976.49,
    "latency": 97600.0,
    "rate": 56.793
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "8192",
    "n": 5,
    "gen": 34.23,
    "pre": 499.14,
    "ttft": 128.22,
    "latency": 87910.0,
    "rate": 34.1711
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 35B-A3B",
  "hardware": "DGX Spark",
  "test": "Prefill · Q4_K_M · 1k, 4k, 16k, 64k",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 1600.32,
    "ttft": 426.8,
    "latency": 549.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 1237.45,
    "ttft": 888.6,
    "latency": 889.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "1k",
    "n": 10,
    "pre": 2471.73,
    "ttft": 414.285,
    "latency": 618.5
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 1927.6,
    "ttft": 1343.57,
    "latency": 1471.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 821.42,
    "ttft": 3465.55,
    "latency": 3466.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "4k",
    "n": 10,
    "pre": 3643.175,
    "ttft": 1124.295,
    "latency": 1330.5
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 1694.15,
    "ttft": 6043.13,
    "latency": 6196.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 1424.42,
    "ttft": 7549.24,
    "latency": 7549.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "16k",
    "n": 10,
    "pre": 4330.74,
    "ttft": 3783.19,
    "latency": 3993.5
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 1301.14,
    "ttft": 146918.28,
    "latency": 146918.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 1179.83,
    "ttft": 34414.57,
    "latency": 34663.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "64k",
    "n": 10,
    "pre": 4014.715,
    "ttft": 16323.96,
    "latency": 16543.5
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 35B-A3B",
  "hardware": "DGX Spark",
  "test": "Prefill · Q4_K_M · 128k",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 3,
    "pre": 1224.26,
    "ttft": 277069.0,
    "latency": 277069.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 866.33,
    "ttft": 93592.75,
    "latency": 93919.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 35B-A3B",
  "hardware": "DGX Spark",
  "test": "Decode · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 53.6,
    "pre": 489.6,
    "ttft": 165.52,
    "latency": 9715.0,
    "rate": 52.702
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 46.14,
    "pre": 534.0,
    "ttft": 11635.81,
    "latency": 11636.0,
    "rate": 44.0014
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 52.12,
    "pre": 470.66,
    "ttft": 210.05,
    "latency": 38292.0,
    "rate": 51.7643
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 45.83,
    "pre": 526.16,
    "ttft": 45772.46,
    "latency": 45865.0,
    "rate": 44.6528
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 49.58,
    "pre": 461.87,
    "ttft": 236.07,
    "latency": 81076.0,
    "rate": 49.3405
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 45.65,
    "pre": 548.97,
    "ttft": 67436.89,
    "latency": 91692.0,
    "rate": 44.6713
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 49.08,
    "pre": 444.27,
    "ttft": 222.53,
    "latency": 58104.0,
    "rate": 48.8951
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 45.69,
    "pre": 529.08,
    "ttft": 60654.94,
    "latency": 120251.0,
    "rate": 44.764
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 35B-A3B",
  "hardware": "DGX Spark",
  "test": "Prefill · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 1339.85,
    "ttft": 499.69,
    "latency": 637.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 1125.41,
    "ttft": 988.61,
    "latency": 989.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 1712.02,
    "ttft": 1512.24,
    "latency": 1655.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 1298.66,
    "ttft": 2345.81,
    "latency": 2346.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 1518.76,
    "ttft": 6710.29,
    "latency": 6876.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 1324.6,
    "ttft": 8097.09,
    "latency": 8097.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 1214.6,
    "ttft": 242934.17,
    "latency": 242934.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 1081.96,
    "ttft": 37525.0,
    "latency": 37787.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 1131.33,
    "ttft": 109970.8,
    "latency": 109971.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 825.78,
    "ttft": 98170.93,
    "latency": 98510.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "DGX Spark",
  "test": "Decode · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 35.74,
    "pre": 896.98,
    "ttft": 182.36,
    "latency": 14489.0,
    "rate": 35.3372
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 35.12,
    "pre": 1185.75,
    "ttft": 15017.22,
    "latency": 15017.0,
    "rate": 34.0947
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "512",
    "n": 5,
    "gen": 12.93,
    "pre": 630.91,
    "ttft": 101.44,
    "latency": 39687.0,
    "rate": 12.9009
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 34.73,
    "pre": 886.07,
    "ttft": 133.83,
    "latency": 59099.0,
    "rate": 34.6537
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 34.69,
    "pre": 1070.2,
    "ttft": 40917.35,
    "latency": 60107.0,
    "rate": 34.0726
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "2048",
    "n": 5,
    "gen": 12.74,
    "pre": 633.22,
    "ttft": 101.07,
    "latency": 160820.0,
    "rate": 12.7347
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 33.56,
    "pre": 837.28,
    "ttft": 101.23,
    "latency": 122142.0,
    "rate": 33.5347
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 34.5,
    "pre": 1223.75,
    "ttft": 58663.81,
    "latency": 120504.0,
    "rate": 33.9906
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "4096",
    "n": 5,
    "gen": 12.74,
    "pre": 649.75,
    "ttft": 98.5,
    "latency": 321596.0,
    "rate": 12.7365
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 31.9,
    "pre": 713.55,
    "ttft": 179.45,
    "latency": 252182.0,
    "rate": 31.8792
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 34.4,
    "pre": 1216.29,
    "ttft": 65842.7,
    "latency": 148123.0,
    "rate": 33.8908
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "8192",
    "n": 5,
    "gen": 12.72,
    "pre": 630.54,
    "ttft": 101.5,
    "latency": 644194.0,
    "rate": 12.7167
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "DGX Spark",
  "test": "Prefill · Q4_K_M · 1k, 4k, 16k, 64k",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 2185.45,
    "ttft": 314.39,
    "latency": 403.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 10,
    "pre": 1829.555,
    "ttft": 821.625,
    "latency": 821.5
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "1k",
    "n": 5,
    "pre": 5994.97,
    "ttft": 170.81,
    "latency": 407.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 2466.47,
    "ttft": 1051.69,
    "latency": 1144.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 10,
    "pre": 1870.7,
    "ttft": 1837.57,
    "latency": 1837.5
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "4k",
    "n": 5,
    "pre": 6610.29,
    "ttft": 619.64,
    "latency": 856.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 2235.9,
    "ttft": 4575.05,
    "latency": 4679.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 10,
    "pre": 1904.435,
    "ttft": 5845.355,
    "latency": 5845.5
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "16k",
    "n": 5,
    "pre": 6773.33,
    "ttft": 2418.9,
    "latency": 2656.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 10,
    "pre": 1554.67,
    "ttft": 27104.3,
    "latency": 27104.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 1489.22,
    "ttft": 27256.1,
    "latency": 27411.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "64k",
    "n": 5,
    "pre": 6099.61,
    "ttft": 10744.29,
    "latency": 10982.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "DGX Spark",
  "test": "Prefill · Q4_K_M · 128k",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 10,
    "pre": 1448.945,
    "ttft": 57427.08,
    "latency": 57427.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 1081.69,
    "ttft": 74982.96,
    "latency": 75190.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "DGX Spark",
  "test": "Decode · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 24.58,
    "pre": 693.13,
    "ttft": 214.07,
    "latency": 21014.0,
    "rate": 24.3647
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 24.75,
    "pre": 1031.1,
    "ttft": 21141.98,
    "latency": 21142.0,
    "rate": 24.2172
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "512",
    "n": 5,
    "gen": 12.9,
    "pre": 625.79,
    "ttft": 102.27,
    "latency": 39804.0,
    "rate": 12.863
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 24.04,
    "pre": 655.21,
    "ttft": 160.72,
    "latency": 85367.0,
    "rate": 23.9905
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 24.52,
    "pre": 1026.18,
    "ttft": 84582.88,
    "latency": 84587.0,
    "rate": 24.2118
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "2048",
    "n": 5,
    "gen": 12.79,
    "pre": 625.06,
    "ttft": 102.39,
    "latency": 160211.0,
    "rate": 12.7831
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 23.39,
    "pre": 640.51,
    "ttft": 125.59,
    "latency": 175238.0,
    "rate": 23.3739
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 24.4,
    "pre": 1006.44,
    "ttft": 96234.01,
    "latency": 169602.0,
    "rate": 24.1507
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "4096",
    "n": 5,
    "gen": 12.76,
    "pre": 621.24,
    "ttft": 103.02,
    "latency": 321093.0,
    "rate": 12.7564
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 22.51,
    "pre": 557.51,
    "ttft": 210.34,
    "latency": 364208.0,
    "rate": 22.4926
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 24.28,
    "pre": 1021.81,
    "ttft": 160511.23,
    "latency": 247083.0,
    "rate": 24.0365
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "8192",
    "n": 5,
    "gen": 12.72,
    "pre": 624.94,
    "ttft": 102.41,
    "latency": 644202.0,
    "rate": 12.7165
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "DGX Spark",
  "test": "Prefill · Q8_0 · 1k, 4k, 16k, 64k",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 1602.35,
    "ttft": 426.68,
    "latency": 553.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "1k",
    "n": 10,
    "pre": 1417.23,
    "ttft": 1044.585,
    "latency": 1044.5
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "1k",
    "n": 5,
    "pre": 6115.62,
    "ttft": 167.44,
    "latency": 404.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 1853.27,
    "ttft": 1396.26,
    "latency": 1531.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "4k",
    "n": 10,
    "pre": 1487.935,
    "ttft": 2294.295,
    "latency": 2294.5
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "4k",
    "n": 5,
    "pre": 6595.07,
    "ttft": 621.07,
    "latency": 857.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 1716.79,
    "ttft": 5934.79,
    "latency": 6080.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "16k",
    "n": 10,
    "pre": 1511.22,
    "ttft": 7329.385,
    "latency": 7329.5
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "16k",
    "n": 5,
    "pre": 6767.65,
    "ttft": 2420.93,
    "latency": 2655.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "64k",
    "n": 10,
    "pre": 1406.93,
    "ttft": 29561.64,
    "latency": 29561.5
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 1226.55,
    "ttft": 33104.47,
    "latency": 33303.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "64k",
    "n": 5,
    "pre": 6085.98,
    "ttft": 10768.35,
    "latency": 11004.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "DGX Spark",
  "test": "Prefill · Q8_0 · 128k",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 951.58,
    "ttft": 85185.26,
    "latency": 85435.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 1319.4,
    "ttft": 62280.87,
    "latency": 62281.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 27B",
  "hardware": "2× RTX 3090",
  "test": "Decode · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 36.67,
    "pre": 643.55,
    "ttft": 14554.47,
    "latency": 14554.0,
    "rate": 35.1793
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 41.55,
    "pre": 413.42,
    "ttft": 391.24,
    "latency": 12715.0,
    "rate": 40.2674
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "512",
    "n": 5,
    "gen": 19.27,
    "pre": 608.02,
    "ttft": 105.26,
    "latency": 26681.0,
    "rate": 19.1897
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 36.34,
    "pre": 657.07,
    "ttft": 57616.62,
    "latency": 57617.0,
    "rate": 35.5451
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 41.12,
    "pre": 393.18,
    "ttft": 451.85,
    "latency": 50259.0,
    "rate": 40.7489
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "2048",
    "n": 5,
    "gen": 19.45,
    "pre": 607.44,
    "ttft": 105.36,
    "latency": 105384.0,
    "rate": 19.4337
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 36.09,
    "pre": 670.12,
    "ttft": 73885.97,
    "latency": 115592.0,
    "rate": 35.435
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 40.9,
    "pre": 392.71,
    "ttft": 530.22,
    "latency": 95917.0,
    "rate": 40.6741
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "4096",
    "n": 5,
    "gen": 19.77,
    "pre": 625.24,
    "ttft": 102.36,
    "latency": 176458.0,
    "rate": 19.7626
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 36.01,
    "pre": 651.53,
    "ttft": 66390.04,
    "latency": 131570.0,
    "rate": 35.3804
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 40.91,
    "pre": 376.66,
    "ttft": 560.57,
    "latency": 89744.0,
    "rate": 40.6722
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "8192",
    "n": 5,
    "gen": 19.59,
    "pre": 602.41,
    "ttft": 106.24,
    "latency": 163046.0,
    "rate": 19.5681
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 27B",
  "hardware": "2× RTX 3090",
  "test": "Prefill · Q4_K_M · 1k, 4k, 16k",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 965.24,
    "ttft": 1174.34,
    "latency": 1174.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 1024.92,
    "ttft": 935.69,
    "latency": 1158.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "1k",
    "n": 5,
    "pre": 2470.27,
    "ttft": 414.53,
    "latency": 819.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 1006.03,
    "ttft": 3040.56,
    "latency": 3041.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 1579.04,
    "ttft": 1988.02,
    "latency": 2216.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "4k",
    "n": 5,
    "pre": 2805.84,
    "ttft": 1459.81,
    "latency": 1858.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 997.64,
    "ttft": 10728.83,
    "latency": 10729.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 1798.51,
    "ttft": 6364.23,
    "latency": 6594.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "16k",
    "n": 5,
    "pre": 2845.48,
    "ttft": 5757.91,
    "latency": 6061.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 27B",
  "hardware": "2× RTX 3090",
  "test": "Prefill · Q4_K_M · 64k, 128k",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 884.78,
    "ttft": 46504.79,
    "latency": 46505.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 1610.67,
    "ttft": 27432.87,
    "latency": 27686.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 768.76,
    "ttft": 106250.77,
    "latency": 106251.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 1348.22,
    "ttft": 64388.04,
    "latency": 64672.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 27B",
  "hardware": "2× RTX 3090",
  "test": "Decode · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 5.4,
    "pre": 186.76,
    "ttft": 95807.75,
    "latency": 95808.0,
    "rate": 5.344
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 27.54,
    "pre": 394.76,
    "ttft": 407.15,
    "latency": 18996.0,
    "rate": 26.953
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 5.37,
    "pre": 189.84,
    "ttft": 383332.33,
    "latency": 383332.0,
    "rate": 5.3426
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 27.39,
    "pre": 404.86,
    "ttft": 459.32,
    "latency": 75233.0,
    "rate": 27.2221
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 5.33,
    "pre": 187.18,
    "ttft": 343184.56,
    "latency": 771187.0,
    "rate": 5.31
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 27.31,
    "pre": 401.21,
    "ttft": 517.34,
    "latency": 134056.0,
    "rate": 27.2011
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 5.34,
    "pre": 184.1,
    "ttft": 245202.25,
    "latency": 695685.0,
    "rate": 5.3185
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 27.3,
    "pre": 379.15,
    "ttft": 558.03,
    "latency": 137324.0,
    "rate": 27.1864
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 27B",
  "hardware": "2× RTX 3090",
  "test": "Prefill · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 502.48,
    "ttft": 3257.48,
    "latency": 3257.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 1050.56,
    "ttft": 911.58,
    "latency": 1243.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 586.5,
    "ttft": 6308.12,
    "latency": 6308.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 1630.63,
    "ttft": 1925.92,
    "latency": 2261.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 610.9,
    "ttft": 18678.22,
    "latency": 18678.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 1853.06,
    "ttft": 6224.16,
    "latency": 6563.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 558.75,
    "ttft": 75043.56,
    "latency": 75044.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 1658.26,
    "ttft": 26734.65,
    "latency": 27018.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 502.07,
    "ttft": 164369.89,
    "latency": 164370.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 1379.52,
    "ttft": 63115.85,
    "latency": 63424.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 35B-A3B",
  "hardware": "2× RTX 3090",
  "test": "Decode · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "512",
    "n": 10,
    "gen": 138.56,
    "pre": 731.48,
    "ttft": 211.55,
    "latency": 3906.0,
    "rate": 131.0805
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 101.74,
    "pre": 814.95,
    "ttft": 5617.06,
    "latency": 5617.0,
    "rate": 91.1519
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "512",
    "n": 5,
    "gen": 156.31,
    "pre": 1331.67,
    "ttft": 48.06,
    "latency": 3323.0,
    "rate": 154.0776
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 10,
    "gen": 137.83,
    "pre": 687.235,
    "ttft": 3367.19,
    "latency": 17879.0,
    "rate": 115.6729
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 101.84,
    "pre": 804.24,
    "ttft": 21476.76,
    "latency": 21477.0,
    "rate": 95.3578
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "2048",
    "n": 5,
    "gen": 156.12,
    "pre": 1400.44,
    "ttft": 45.7,
    "latency": 11203.0,
    "rate": 155.5286
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 10,
    "gen": 137.82,
    "pre": 744.645,
    "ttft": 230.77,
    "latency": 13482.0,
    "rate": 134.87
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 101.47,
    "pre": 818.5,
    "ttft": 24495.17,
    "latency": 42727.0,
    "rate": 95.8644
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "4096",
    "n": 5,
    "gen": 155.91,
    "pre": 1411.87,
    "ttft": 45.33,
    "latency": 12770.0,
    "rate": 155.4824
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 10,
    "gen": 137.18,
    "pre": 738.305,
    "ttft": 252.685,
    "latency": 16775.5,
    "rate": 135.1364
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 101.92,
    "pre": 816.14,
    "ttft": 26237.84,
    "latency": 56741.0,
    "rate": 96.6151
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "8192",
    "n": 5,
    "gen": 155.92,
    "pre": 1371.92,
    "ttft": 46.65,
    "latency": 19764.0,
    "rate": 155.5322
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 35B-A3B",
  "hardware": "2× RTX 3090",
  "test": "Prefill · Q4_K_M · 1k, 4k, 16k",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 10,
    "pre": 2256.97,
    "ttft": 432.975,
    "latency": 486.5
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 1864.93,
    "ttft": 680.56,
    "latency": 681.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "1k",
    "n": 5,
    "pre": 9069.97,
    "ttft": 112.9,
    "latency": 160.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 10,
    "pre": 3711.3,
    "ttft": 840.235,
    "latency": 897.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 1128.85,
    "ttft": 2616.91,
    "latency": 2617.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "4k",
    "n": 5,
    "pre": 12201.01,
    "ttft": 335.71,
    "latency": 380.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 10,
    "pre": 4186.205,
    "ttft": 2723.16,
    "latency": 2781.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 2239.15,
    "ttft": 4935.55,
    "latency": 4936.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "16k",
    "n": 5,
    "pre": 13146.01,
    "ttft": 1246.31,
    "latency": 1288.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 35B-A3B",
  "hardware": "2× RTX 3090",
  "test": "Prefill · Q4_K_M · 64k, 128k",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 10,
    "pre": 3736.69,
    "ttft": 11622.765,
    "latency": 11688.5
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 2002.82,
    "ttft": 20734.6,
    "latency": 20735.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 10,
    "pre": 3144.955,
    "ttft": 30526.58,
    "latency": 30602.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 1767.65,
    "ttft": 46468.08,
    "latency": 46468.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 35B-A3B",
  "hardware": "2× RTX 3090",
  "test": "Decode · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "512",
    "n": 8,
    "gen": 130.145,
    "pre": 720.28,
    "ttft": 210.855,
    "latency": 4143.5,
    "rate": 123.567
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 31.02,
    "pre": 443.48,
    "ttft": 17193.76,
    "latency": 17194.0,
    "rate": 29.7778
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 30.86,
    "pre": 443.9,
    "ttft": 67727.39,
    "latency": 67800.0,
    "rate": 30.2065
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 129.62,
    "pre": 754.01,
    "ttft": 216.12,
    "latency": 13115.0,
    "rate": 127.5695
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "4096",
    "n": 9,
    "gen": 127.75,
    "pre": 740.03,
    "ttft": 248.1,
    "latency": 32285.0,
    "rate": 126.8701
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 30.75,
    "pre": 454.24,
    "ttft": 76593.74,
    "latency": 135629.0,
    "rate": 30.2
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "8192",
    "n": 8,
    "gen": 127.675,
    "pre": 722.385,
    "ttft": 237.985,
    "latency": 32365.0,
    "rate": 126.7228
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 30.76,
    "pre": 454.84,
    "ttft": 63154.02,
    "latency": 147321.0,
    "rate": 30.2268
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 35B-A3B",
  "hardware": "2× RTX 3090",
  "test": "Prefill · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "1k",
    "n": 10,
    "pre": 2251.31,
    "ttft": 438.3,
    "latency": 496.5
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 1230.59,
    "ttft": 1070.09,
    "latency": 1070.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "4k",
    "n": 10,
    "pre": 2716.46,
    "ttft": 1386.205,
    "latency": 1585.5
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 1541.29,
    "ttft": 2201.26,
    "latency": 2201.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "16k",
    "n": 10,
    "pre": 4305.4,
    "ttft": 2657.095,
    "latency": 2715.5
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 1561.6,
    "ttft": 7079.72,
    "latency": 7080.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "64k",
    "n": 10,
    "pre": 3818.805,
    "ttft": 11427.45,
    "latency": 11496.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 1430.58,
    "ttft": 29020.6,
    "latency": 29021.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "128k",
    "n": 10,
    "pre": 3206.64,
    "ttft": 26900.495,
    "latency": 26979.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 1302.86,
    "ttft": 63001.74,
    "latency": 63002.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "2× RTX 3090",
  "test": "Decode · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 117.31,
    "pre": 1328.44,
    "ttft": 204.47,
    "latency": 4566.0,
    "rate": 112.1332
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 100.48,
    "pre": 1789.43,
    "ttft": 5607.45,
    "latency": 5607.0,
    "rate": 91.3144
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "512",
    "n": 5,
    "gen": 83.58,
    "pre": 1361.99,
    "ttft": 46.99,
    "latency": 6175.0,
    "rate": 82.915
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 116.19,
    "pre": 971.84,
    "ttft": 2988.72,
    "latency": 20615.0,
    "rate": 99.3451
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 99.6,
    "pre": 1745.18,
    "ttft": 21677.23,
    "latency": 21677.0,
    "rate": 94.478
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "2048",
    "n": 5,
    "gen": 83.07,
    "pre": 1369.57,
    "ttft": 46.73,
    "latency": 24702.0,
    "rate": 82.9083
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 115.53,
    "pre": 1373.8,
    "ttft": 168.15,
    "latency": 35642.0,
    "rate": 114.9206
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 98.82,
    "pre": 1756.35,
    "ttft": 23117.37,
    "latency": 43426.0,
    "rate": 94.3214
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "4096",
    "n": 5,
    "gen": 82.77,
    "pre": 1292.67,
    "ttft": 49.51,
    "latency": 49536.0,
    "rate": 82.6873
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 114.14,
    "pre": 1246.76,
    "ttft": 377.01,
    "latency": 72215.0,
    "rate": 113.439
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 98.72,
    "pre": 1749.95,
    "ttft": 18553.54,
    "latency": 47624.0,
    "rate": 94.3432
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "8192",
    "n": 5,
    "gen": 82.28,
    "pre": 1353.35,
    "ttft": 47.29,
    "latency": 99613.0,
    "rate": 82.2383
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "2× RTX 3090",
  "test": "Prefill · Q4_K_M · 1k, 4k, 16k",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 3365.96,
    "ttft": 35621.97,
    "latency": 35650.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 2891.91,
    "ttft": 558.05,
    "latency": 558.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "1k",
    "n": 5,
    "pre": 5958.34,
    "ttft": 171.86,
    "latency": 208.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 5283.4,
    "ttft": 647.71,
    "latency": 676.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 3105.9,
    "ttft": 1160.26,
    "latency": 1160.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "4k",
    "n": 5,
    "pre": 8060.29,
    "ttft": 508.17,
    "latency": 543.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 6236.32,
    "ttft": 1970.81,
    "latency": 2000.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 3100.69,
    "ttft": 3660.81,
    "latency": 3661.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "16k",
    "n": 5,
    "pre": 8397.7,
    "ttft": 1951.01,
    "latency": 1984.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "2× RTX 3090",
  "test": "Prefill · Q4_K_M · 64k, 128k",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 5777.55,
    "ttft": 8072.98,
    "latency": 8104.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 2761.1,
    "ttft": 15155.77,
    "latency": 15156.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 4940.61,
    "ttft": 17598.95,
    "latency": 17644.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 2407.57,
    "ttft": 34313.05,
    "latency": 34313.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "2× RTX 3090",
  "test": "Decode · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "512",
    "n": 3,
    "gen": 130.6,
    "pre": 780.83,
    "ttft": 197.04,
    "latency": 4117.0,
    "rate": 124.3624
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 73.49,
    "pre": 1748.55,
    "ttft": 7467.92,
    "latency": 7468.0,
    "rate": 68.5592
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "512",
    "n": 5,
    "gen": 83.54,
    "pre": 1329.18,
    "ttft": 48.15,
    "latency": 6176.0,
    "rate": 82.9016
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "2048",
    "n": 4,
    "gen": 129.095,
    "pre": 702.825,
    "ttft": 3278.325,
    "latency": 18880.5,
    "rate": 109.389
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 73.0,
    "pre": 1853.1,
    "ttft": 28056.03,
    "latency": 29147.0,
    "rate": 70.2645
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "2048",
    "n": 5,
    "gen": 83.06,
    "pre": 1362.28,
    "ttft": 46.98,
    "latency": 24703.0,
    "rate": 82.9049
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "4096",
    "n": 1,
    "gen": 128.89,
    "pre": 827.76,
    "ttft": 187.65,
    "latency": 22159.0,
    "rate": 127.8036
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 72.58,
    "pre": 1832.17,
    "ttft": 27699.38,
    "latency": 58359.0,
    "rate": 70.1706
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "4096",
    "n": 5,
    "gen": 82.8,
    "pre": 1370.16,
    "ttft": 46.71,
    "latency": 49507.0,
    "rate": 82.7358
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "8192",
    "n": 1,
    "gen": 129.28,
    "pre": 825.61,
    "ttft": 212.25,
    "latency": 16627.0,
    "rate": 127.6237
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 72.52,
    "pre": 1827.05,
    "ttft": 29922.89,
    "latency": 64783.0,
    "rate": 70.1459
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "8192",
    "n": 5,
    "gen": 82.33,
    "pre": 1366.94,
    "ttft": 46.82,
    "latency": 99552.0,
    "rate": 82.2887
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "2× RTX 3090",
  "test": "Prefill · Q8_0 · 1k, 4k, 16k",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 3306.74,
    "ttft": 317.69,
    "latency": 357.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 3034.19,
    "ttft": 587.98,
    "latency": 588.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "1k",
    "n": 5,
    "pre": 5888.78,
    "ttft": 173.89,
    "latency": 210.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 5405.54,
    "ttft": 628.15,
    "latency": 667.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 3221.18,
    "ttft": 1170.92,
    "latency": 1171.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "4k",
    "n": 5,
    "pre": 7974.46,
    "ttft": 513.64,
    "latency": 548.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 6456.48,
    "ttft": 1923.7,
    "latency": 1964.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 3211.1,
    "ttft": 3568.83,
    "latency": 3569.0
   },
   {
    "id": "vllm",
    "version": "",
    "format": "Native",
    "level": "16k",
    "n": 5,
    "pre": 8417.29,
    "ttft": 1946.47,
    "latency": 1979.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "2× RTX 3090",
  "test": "Prefill · Q8_0 · 64k, 128k",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 5951.38,
    "ttft": 7788.62,
    "latency": 7834.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 2862.17,
    "ttft": 14706.39,
    "latency": 14706.0
   },
   {
    "id": "llama.cpp",
    "version": "b8635",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 5079.37,
    "ttft": 18054.71,
    "latency": 18108.0
   },
   {
    "id": "ollama",
    "version": "0.19.0",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 2476.16,
    "ttft": 33445.45,
    "latency": 33445.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 122B-A10B",
  "hardware": "Apple M5 Max",
  "test": "Decode · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "512",
    "n": 5,
    "gen": 66.76,
    "pre": 87.02,
    "ttft": 990.27,
    "latency": 8663.0,
    "rate": 59.1019
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 38.47,
    "pre": 306.81,
    "ttft": 270.96,
    "latency": 13579.0,
    "rate": 37.7053
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "512",
    "n": 10,
    "gen": 28.65,
    "pre": 55.29,
    "ttft": 31290.49,
    "latency": 31290.5,
    "rate": 17.9235
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "2048",
    "n": 5,
    "gen": 63.69,
    "pre": 87.23,
    "ttft": 984.82,
    "latency": 33147.0,
    "rate": 61.7854
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 39.69,
    "pre": 309.12,
    "ttft": 299.26,
    "latency": 51887.0,
    "rate": 39.4704
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 10,
    "gen": 27.79,
    "pre": 58.13,
    "ttft": 76449.025,
    "latency": 77768.5,
    "rate": 26.3346
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "4096",
    "n": 5,
    "gen": 61.93,
    "pre": 86.37,
    "ttft": 996.81,
    "latency": 67028.0,
    "rate": 61.1088
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 38.65,
    "pre": 310.2,
    "ttft": 296.66,
    "latency": 104697.0,
    "rate": 38.5325
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 10,
    "gen": 27.505,
    "pre": 55.675,
    "ttft": 78310.02,
    "latency": 147414.0,
    "rate": 26.7303
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "8192",
    "n": 5,
    "gen": 62.77,
    "pre": 87.09,
    "ttft": 991.2,
    "latency": 55927.0,
    "rate": 61.4171
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 38.86,
    "pre": 303.63,
    "ttft": 290.76,
    "latency": 104313.0,
    "rate": 38.7634
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 10,
    "gen": 27.17,
    "pre": 53.93,
    "ttft": 80959.585,
    "latency": 183822.5,
    "rate": 25.0496
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 122B-A10B",
  "hardware": "Apple M5 Max",
  "test": "Prefill · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "1k",
    "n": 5,
    "pre": 508.84,
    "ttft": 1410.77,
    "latency": 1553.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 807.6,
    "ttft": 863.01,
    "latency": 1029.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 10,
    "pre": 230.5,
    "ttft": 158821.665,
    "latency": 158822.0
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "4k",
    "n": 5,
    "pre": 976.47,
    "ttft": 2729.65,
    "latency": 2877.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 969.65,
    "ttft": 2693.14,
    "latency": 2860.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 10,
    "pre": 348.06,
    "ttft": 7810.76,
    "latency": 7811.0
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "16k",
    "n": 5,
    "pre": 1280.67,
    "ttft": 8039.61,
    "latency": 8207.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 658.26,
    "ttft": 15462.16,
    "latency": 15692.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 340.6,
    "ttft": 30304.81,
    "latency": 30305.0
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "64k",
    "n": 5,
    "pre": 942.22,
    "ttft": 43108.38,
    "latency": 43356.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 447.55,
    "ttft": 90553.28,
    "latency": 90787.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 10,
    "pre": 274.01,
    "ttft": 148396.685,
    "latency": 148396.5
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "128k",
    "n": 5,
    "pre": 688.74,
    "ttft": 117689.33,
    "latency": 117918.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 276.93,
    "ttft": 292419.07,
    "latency": 292760.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 190.3,
    "ttft": 426116.32,
    "latency": 426116.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 27B",
  "hardware": "Apple M5 Max",
  "test": "Decode · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "512",
    "n": 5,
    "gen": 28.77,
    "pre": 209.06,
    "ttft": 476.68,
    "latency": 18280.0,
    "rate": 28.0088
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 5.9,
    "pre": 268.48,
    "ttft": 346.88,
    "latency": 87078.0,
    "rate": 5.8798
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "512",
    "n": 10,
    "gen": 15.7,
    "pre": 107.705,
    "ttft": 33866.43,
    "latency": 33866.5,
    "rate": 15.1191
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "2048",
    "n": 5,
    "gen": 29.88,
    "pre": 209.67,
    "ttft": 477.54,
    "latency": 69019.0,
    "rate": 29.673
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 23.62,
    "pre": 281.52,
    "ttft": 340.8,
    "latency": 87051.0,
    "rate": 23.5264
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 10,
    "gen": 16.695,
    "pre": 109.87,
    "ttft": 124724.225,
    "latency": 124945.5,
    "rate": 16.4012
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "4096",
    "n": 5,
    "gen": 31.29,
    "pre": 224.43,
    "ttft": 447.57,
    "latency": 97550.0,
    "rate": 31.143
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 23.08,
    "pre": 277.55,
    "ttft": 340.06,
    "latency": 158548.0,
    "rate": 23.034
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 10,
    "gen": 14.175,
    "pre": 112.72,
    "ttft": 255153.595,
    "latency": 296928.5,
    "rate": 13.9911
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "8192",
    "n": 5,
    "gen": 29.49,
    "pre": 220.94,
    "ttft": 453.85,
    "latency": 128811.0,
    "rate": 29.4025
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 22.99,
    "pre": 275.9,
    "ttft": 326.03,
    "latency": 174911.0,
    "rate": 22.9431
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 10,
    "gen": 14.07,
    "pre": 105.48,
    "ttft": 188096.83,
    "latency": 384475.0,
    "rate": 13.9007
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 27B",
  "hardware": "Apple M5 Max",
  "test": "Prefill · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "1k",
    "n": 5,
    "pre": 706.92,
    "ttft": 1047.81,
    "latency": 1328.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 503.01,
    "ttft": 1338.1,
    "latency": 1671.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 10,
    "pre": 205.94,
    "ttft": 3853.75,
    "latency": 3854.0
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "4k",
    "n": 5,
    "pre": 898.58,
    "ttft": 2948.34,
    "latency": 3235.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 470.03,
    "ttft": 5513.01,
    "latency": 5884.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 10,
    "pre": 216.325,
    "ttft": 13184.98,
    "latency": 13185.0
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "16k",
    "n": 5,
    "pre": 784.31,
    "ttft": 13049.44,
    "latency": 13348.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 351.85,
    "ttft": 28888.67,
    "latency": 29385.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 10,
    "pre": 191.685,
    "ttft": 56870.39,
    "latency": 56870.5
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "64k",
    "n": 5,
    "pre": 624.46,
    "ttft": 64973.22,
    "latency": 65462.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 287.07,
    "ttft": 141117.47,
    "latency": 141582.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 10,
    "pre": 153.905,
    "ttft": 268090.48,
    "latency": 268090.5
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "128k",
    "n": 5,
    "pre": 491.34,
    "ttft": 164891.97,
    "latency": 165421.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 211.95,
    "ttft": 382343.36,
    "latency": 382892.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 108.45,
    "ttft": 870272.76,
    "latency": 870273.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 27B",
  "hardware": "Apple M5 Max",
  "test": "Decode · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "512",
    "n": 5,
    "gen": 16.46,
    "pre": 177.61,
    "ttft": 537.03,
    "latency": 31655.0,
    "rate": 16.1744
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 15.01,
    "pre": 289.3,
    "ttft": 281.89,
    "latency": 34390.0,
    "rate": 14.888
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 13.44,
    "pre": 92.37,
    "ttft": 39570.29,
    "latency": 39570.0,
    "rate": 12.9391
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "2048",
    "n": 5,
    "gen": 17.57,
    "pre": 177.17,
    "ttft": 539.26,
    "latency": 117091.0,
    "rate": 17.4907
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 16.46,
    "pre": 285.97,
    "ttft": 325.55,
    "latency": 124746.0,
    "rate": 16.4174
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 13.42,
    "pre": 92.61,
    "ttft": 136918.04,
    "latency": 155363.0,
    "rate": 13.182
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "4096",
    "n": 5,
    "gen": 17.65,
    "pre": 177.88,
    "ttft": 539.71,
    "latency": 189371.0,
    "rate": 17.6028
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 16.39,
    "pre": 293.99,
    "ttft": 322.4,
    "latency": 227708.0,
    "rate": 16.3631
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 11.04,
    "pre": 108.8,
    "ttft": 191834.45,
    "latency": 381143.0,
    "rate": 10.7466
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "8192",
    "n": 5,
    "gen": 17.58,
    "pre": 179.8,
    "ttft": 531.78,
    "latency": 218402.0,
    "rate": 17.5365
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 16.5,
    "pre": 283.0,
    "ttft": 322.64,
    "latency": 207627.0,
    "rate": 16.4718
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 9.97,
    "pre": 109.12,
    "ttft": 291267.76,
    "latency": 503239.0,
    "rate": 7.4517
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 27B",
  "hardware": "Apple M5 Max",
  "test": "Prefill · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "1k",
    "n": 5,
    "pre": 634.95,
    "ttft": 1151.63,
    "latency": 1641.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 522.48,
    "ttft": 1293.21,
    "latency": 1790.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 219.54,
    "ttft": 3824.43,
    "latency": 3824.0
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "4k",
    "n": 5,
    "pre": 829.49,
    "ttft": 3187.95,
    "latency": 3687.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 491.81,
    "ttft": 5216.47,
    "latency": 5757.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 226.53,
    "ttft": 12070.46,
    "latency": 12070.0
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "16k",
    "n": 5,
    "pre": 694.35,
    "ttft": 14727.41,
    "latency": 15235.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 358.16,
    "ttft": 28384.62,
    "latency": 29067.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 198.02,
    "ttft": 52325.22,
    "latency": 52325.0
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "64k",
    "n": 5,
    "pre": 581.72,
    "ttft": 69732.83,
    "latency": 70404.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 285.29,
    "ttft": 142020.53,
    "latency": 142503.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 166.62,
    "ttft": 243974.46,
    "latency": 243974.0
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "128k",
    "n": 5,
    "pre": 464.52,
    "ttft": 174418.67,
    "latency": 175111.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 211.1,
    "ttft": 383553.55,
    "latency": 384103.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 133.11,
    "ttft": 609257.5,
    "latency": 609257.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 35B-A3B",
  "hardware": "Apple M5 Max",
  "test": "Decode · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "512",
    "n": 20,
    "gen": 138.33,
    "pre": 382.095,
    "ttft": 303.25,
    "latency": 4006.5,
    "rate": 127.7928
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 90.96,
    "pre": 860.5,
    "ttft": 97.0,
    "latency": 5727.0,
    "rate": 89.4011
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 57.03,
    "pre": 177.15,
    "ttft": 9782.76,
    "latency": 9783.0,
    "rate": 52.3357
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "2048",
    "n": 20,
    "gen": 136.635,
    "pre": 392.3,
    "ttft": 301.92,
    "latency": 15293.0,
    "rate": 132.811
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 87.49,
    "pre": 785.9,
    "ttft": 117.49,
    "latency": 23521.0,
    "rate": 87.0711
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 56.63,
    "pre": 182.98,
    "ttft": 37375.15,
    "latency": 37600.0,
    "rate": 54.4681
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "4096",
    "n": 15,
    "gen": 131.34,
    "pre": 394.75,
    "ttft": 300.23,
    "latency": 31322.0,
    "rate": 130.0483
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 86.88,
    "pre": 794.58,
    "ttft": 109.89,
    "latency": 19970.0,
    "rate": 86.6617
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 54.91,
    "pre": 200.83,
    "ttft": 46599.21,
    "latency": 76828.0,
    "rate": 53.3139
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "8192",
    "n": 15,
    "gen": 131.94,
    "pre": 398.21,
    "ttft": 294.83,
    "latency": 48409.0,
    "rate": 130.4829
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 77.41,
    "pre": 827.36,
    "ttft": 105.19,
    "latency": 25130.0,
    "rate": 77.0125
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 55.16,
    "pre": 184.56,
    "ttft": 45196.23,
    "latency": 94898.0,
    "rate": 53.6684
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 35B-A3B",
  "hardware": "Apple M5 Max",
  "test": "Prefill · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "1k",
    "n": 10,
    "pre": 1991.57,
    "ttft": 437.125,
    "latency": 497.5
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 2294.89,
    "ttft": 304.35,
    "latency": 380.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 700.45,
    "ttft": 1221.84,
    "latency": 1222.0
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "4k",
    "n": 10,
    "pre": 3412.96,
    "ttft": 859.515,
    "latency": 920.5
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 2797.86,
    "ttft": 935.4,
    "latency": 1013.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 959.37,
    "ttft": 2968.34,
    "latency": 2968.0
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "16k",
    "n": 5,
    "pre": 3774.02,
    "ttft": 2781.31,
    "latency": 2851.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 2412.39,
    "ttft": 4247.85,
    "latency": 4338.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 1057.63,
    "ttft": 9891.63,
    "latency": 9892.0
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "64k",
    "n": 5,
    "pre": 2615.52,
    "ttft": 15616.22,
    "latency": 15712.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 1265.03,
    "ttft": 32096.35,
    "latency": 32212.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 795.1,
    "ttft": 51298.47,
    "latency": 51298.0
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "128k",
    "n": 5,
    "pre": 1426.02,
    "ttft": 56935.47,
    "latency": 57048.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 763.64,
    "ttft": 106123.2,
    "latency": 106269.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 588.38,
    "ttft": 138089.16,
    "latency": 138089.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 35B-A3B",
  "hardware": "Apple M5 Max",
  "test": "Decode · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "512",
    "n": 5,
    "gen": 100.58,
    "pre": 261.13,
    "ttft": 391.01,
    "latency": 5485.0,
    "rate": 93.3455
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 88.25,
    "pre": 761.16,
    "ttft": 112.26,
    "latency": 5914.0,
    "rate": 86.5742
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 52.73,
    "pre": 132.32,
    "ttft": 10653.59,
    "latency": 10654.0,
    "rate": 48.0571
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "2048",
    "n": 5,
    "gen": 99.21,
    "pre": 261.67,
    "ttft": 388.95,
    "latency": 21039.0,
    "rate": 97.2044
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 85.08,
    "pre": 732.78,
    "ttft": 130.94,
    "latency": 24199.0,
    "rate": 84.6316
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 50.3,
    "pre": 134.11,
    "ttft": 42425.19,
    "latency": 42425.0,
    "rate": 48.2734
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "4096",
    "n": 5,
    "gen": 99.12,
    "pre": 261.85,
    "ttft": 399.85,
    "latency": 25590.0,
    "rate": 97.15
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 85.6,
    "pre": 717.07,
    "ttft": 135.5,
    "latency": 25287.0,
    "rate": 85.1426
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 49.65,
    "pre": 138.7,
    "ttft": 60427.06,
    "latency": 84879.0,
    "rate": 48.2569
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "8192",
    "n": 5,
    "gen": 97.64,
    "pre": 259.2,
    "ttft": 395.77,
    "latency": 37066.0,
    "rate": 96.6114
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 80.37,
    "pre": 721.51,
    "ttft": 128.31,
    "latency": 29126.0,
    "rate": 80.0316
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 50.91,
    "pre": 140.28,
    "ttft": 59288.97,
    "latency": 112858.0,
    "rate": 49.425
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 35B-A3B",
  "hardware": "Apple M5 Max",
  "test": "Prefill · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "1k",
    "n": 5,
    "pre": 1507.43,
    "ttft": 542.37,
    "latency": 620.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 2186.15,
    "ttft": 324.78,
    "latency": 415.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 609.47,
    "ttft": 1409.57,
    "latency": 1410.0
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "4k",
    "n": 5,
    "pre": 2904.8,
    "ttft": 968.88,
    "latency": 1050.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 2392.73,
    "ttft": 1092.58,
    "latency": 1220.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 961.34,
    "ttft": 2954.8,
    "latency": 2955.0
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "16k",
    "n": 5,
    "pre": 3445.53,
    "ttft": 3045.27,
    "latency": 3156.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 627.78,
    "ttft": 16205.79,
    "latency": 16480.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 1014.43,
    "ttft": 10344.65,
    "latency": 10345.0
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "64k",
    "n": 5,
    "pre": 2397.59,
    "ttft": 17036.93,
    "latency": 17161.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 1177.03,
    "ttft": 34483.46,
    "latency": 34610.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 768.83,
    "ttft": 53073.17,
    "latency": 53073.0
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "128k",
    "n": 5,
    "pre": 1840.78,
    "ttft": 44139.85,
    "latency": 44259.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 759.25,
    "ttft": 106751.42,
    "latency": 106917.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 575.24,
    "ttft": 141217.46,
    "latency": 141217.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "Apple M5 Max",
  "test": "Decode · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "512",
    "n": 10,
    "gen": 40.7,
    "pre": 334.7,
    "ttft": 13602.68,
    "latency": 13602.5,
    "rate": 38.6602
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "512",
    "n": 10,
    "gen": 102.355,
    "pre": 696.37,
    "ttft": 211.875,
    "latency": 5223.5,
    "rate": 98.0206
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 75.43,
    "pre": 866.3,
    "ttft": 96.8,
    "latency": 6896.0,
    "rate": 74.2459
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "2048",
    "n": 10,
    "gen": 100.845,
    "pre": 677.43,
    "ttft": 217.92,
    "latency": 20530.5,
    "rate": 99.754
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 70.16,
    "pre": 856.03,
    "ttft": 111.07,
    "latency": 29303.0,
    "rate": 69.8905
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 10,
    "gen": 52.06,
    "pre": 307.725,
    "ttft": 33239.735,
    "latency": 40661.5,
    "rate": 50.3694
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "4096",
    "n": 10,
    "gen": 97.8,
    "pre": 670.665,
    "ttft": 221.21,
    "latency": 42101.5,
    "rate": 97.2916
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 68.31,
    "pre": 818.12,
    "ttft": 110.37,
    "latency": 60069.0,
    "rate": 68.1883
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 10,
    "gen": 50.23,
    "pre": 332.35,
    "ttft": 37419.235,
    "latency": 80154.5,
    "rate": 48.5238
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "8192",
    "n": 5,
    "gen": 95.31,
    "pre": 657.67,
    "ttft": 211.7,
    "latency": 86178.0,
    "rate": 95.0591
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 64.36,
    "pre": 815.11,
    "ttft": 108.36,
    "latency": 60743.0,
    "rate": 64.2214
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 10,
    "gen": 50.79,
    "pre": 347.105,
    "ttft": 37454.055,
    "latency": 80951.5,
    "rate": 49.2108
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "Apple M5 Max",
  "test": "Prefill · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "1k",
    "n": 5,
    "pre": 2338.7,
    "ttft": 374.15,
    "latency": 472.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 1720.3,
    "ttft": 393.27,
    "latency": 434.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 10,
    "pre": 678.73,
    "ttft": 1262.125,
    "latency": 1262.5
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "4k",
    "n": 5,
    "pre": 3073.71,
    "ttft": 933.98,
    "latency": 1035.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 1840.98,
    "ttft": 1410.85,
    "latency": 1453.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 10,
    "pre": 765.965,
    "ttft": 3630.615,
    "latency": 3630.5
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "16k",
    "n": 5,
    "pre": 3011.22,
    "ttft": 3462.78,
    "latency": 3570.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 1290.61,
    "ttft": 7883.45,
    "latency": 7929.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 10,
    "pre": 729.945,
    "ttft": 14221.955,
    "latency": 14222.0
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "64k",
    "n": 5,
    "pre": 2092.19,
    "ttft": 19493.29,
    "latency": 19632.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 965.91,
    "ttft": 42102.47,
    "latency": 42164.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 10,
    "pre": 587.86,
    "ttft": 69282.01,
    "latency": 69282.0
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "128k",
    "n": 5,
    "pre": 1716.15,
    "ttft": 47325.07,
    "latency": 47477.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 664.17,
    "ttft": 122250.21,
    "latency": 122322.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 10,
    "pre": 462.505,
    "ttft": 175579.645,
    "latency": 175580.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "Apple M5 Max",
  "test": "Decode · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "512",
    "n": 5,
    "gen": 59.63,
    "pre": 540.49,
    "ttft": 246.51,
    "latency": 8841.0,
    "rate": 57.912
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 49.56,
    "pre": 909.84,
    "ttft": 95.0,
    "latency": 10426.0,
    "rate": 49.108
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "512",
    "n": 10,
    "gen": 35.0,
    "pre": 250.22,
    "ttft": 15938.675,
    "latency": 15938.5,
    "rate": 33.4741
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "2048",
    "n": 5,
    "gen": 59.29,
    "pre": 525.32,
    "ttft": 239.88,
    "latency": 34813.0,
    "rate": 58.8286
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 51.23,
    "pre": 845.98,
    "ttft": 109.51,
    "latency": 40079.0,
    "rate": 51.0991
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "2048",
    "n": 10,
    "gen": 39.675,
    "pre": 303.34,
    "ttft": 40108.705,
    "latency": 52807.5,
    "rate": 38.7959
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "4096",
    "n": 5,
    "gen": 58.46,
    "pre": 519.7,
    "ttft": 236.99,
    "latency": 70341.0,
    "rate": 58.2306
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 49.92,
    "pre": 824.7,
    "ttft": 113.92,
    "latency": 82166.0,
    "rate": 49.8503
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "4096",
    "n": 10,
    "gen": 36.915,
    "pre": 313.735,
    "ttft": 59647.97,
    "latency": 107662.5,
    "rate": 36.1206
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "8192",
    "n": 5,
    "gen": 58.03,
    "pre": 537.04,
    "ttft": 231.59,
    "latency": 141418.0,
    "rate": 57.9276
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 49.35,
    "pre": 808.9,
    "ttft": 105.6,
    "latency": 166112.0,
    "rate": 49.3161
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "8192",
    "n": 10,
    "gen": 38.46,
    "pre": 286.195,
    "ttft": 51658.64,
    "latency": 108550.5,
    "rate": 37.7334
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "Apple M5 Max",
  "test": "Prefill · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "1k",
    "n": 5,
    "pre": 2067.07,
    "ttft": 423.58,
    "latency": 588.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 1782.71,
    "ttft": 381.13,
    "latency": 438.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "1k",
    "n": 10,
    "pre": 599.505,
    "ttft": 1547.6,
    "latency": 1547.5
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "4k",
    "n": 5,
    "pre": 2858.65,
    "ttft": 984.05,
    "latency": 1150.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 1924.47,
    "ttft": 1345.91,
    "latency": 1403.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "4k",
    "n": 10,
    "pre": 699.085,
    "ttft": 4001.77,
    "latency": 4001.5
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "16k",
    "n": 5,
    "pre": 2739.19,
    "ttft": 3801.3,
    "latency": 3969.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 1446.98,
    "ttft": 7060.39,
    "latency": 7122.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "16k",
    "n": 10,
    "pre": 644.445,
    "ttft": 16363.765,
    "latency": 16363.5
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "64k",
    "n": 5,
    "pre": 1989.77,
    "ttft": 20490.57,
    "latency": 20775.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 998.25,
    "ttft": 40735.71,
    "latency": 40813.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "64k",
    "n": 10,
    "pre": 479.365,
    "ttft": 85123.74,
    "latency": 85123.5
   },
   {
    "id": "mlx-lm",
    "version": "0.31.2",
    "format": "Native",
    "level": "128k",
    "n": 5,
    "pre": 1681.15,
    "ttft": 48327.59,
    "latency": 48539.0
   },
   {
    "id": "llama.cpp",
    "version": "b8500",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 674.2,
    "ttft": 120386.54,
    "latency": 120478.0
   },
   {
    "id": "ollama",
    "version": "0.18.2",
    "format": "Q8_0",
    "level": "128k",
    "n": 10,
    "pre": 394.865,
    "ttft": 212756.4,
    "latency": 212756.5
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 122B-A10B",
  "hardware": "Ryzen AI Max 395",
  "test": "Decode · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 22.84,
    "pre": 91.67,
    "ttft": 923.92,
    "latency": 23339.0,
    "rate": 21.9375
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "512",
    "n": 10,
    "gen": 4.6,
    "pre": 5225.215,
    "ttft": 52838.03,
    "latency": 52838.0,
    "rate": 4.4622
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 22.59,
    "pre": 94.37,
    "ttft": 840.66,
    "latency": 167085.0,
    "rate": 22.4866
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 8,
    "gen": 5.12,
    "pre": 11721.61,
    "ttft": 5.46,
    "latency": 5.0,
    "rate": 5.0795
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 122B-A10B",
  "hardware": "Ryzen AI Max 395",
  "test": "Prefill · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 209.03,
    "ttft": 3205.21,
    "latency": 3545.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 186861.31,
    "ttft": 5.48,
    "latency": 5.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 288.87,
    "ttft": 8990.71,
    "latency": 9331.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 728825.62,
    "ttft": 5.62,
    "latency": 6.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 312.56,
    "ttft": 32608.12,
    "latency": 32930.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 2629855.54,
    "ttft": 6.23,
    "latency": 6.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 255.5,
    "ttft": 158533.34,
    "latency": 158898.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 8657331.57,
    "ttft": 7.57,
    "latency": 8.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 204.06,
    "ttft": 396780.09,
    "latency": 397185.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 14451157.66,
    "ttft": 9.07,
    "latency": 9.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 27B",
  "hardware": "Ryzen AI Max 395",
  "test": "Decode · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 12.27,
    "pre": 144.04,
    "ttft": 673.42,
    "latency": 42408.0,
    "rate": 12.0732
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 11.12,
    "pre": 237.67,
    "ttft": 46677.63,
    "latency": 46678.0,
    "rate": 10.9688
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "512",
    "n": 10,
    "gen": 11.33,
    "pre": 149.95,
    "ttft": 426.81,
    "latency": 45654.0,
    "rate": 11.2148
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 12.14,
    "pre": 143.82,
    "ttft": 696.02,
    "latency": 169319.0,
    "rate": 12.0955
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 11.07,
    "pre": 233.63,
    "ttft": 185981.97,
    "latency": 185982.0,
    "rate": 11.0118
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "2048",
    "n": 5,
    "gen": 11.27,
    "pre": 148.24,
    "ttft": 431.74,
    "latency": 182145.0,
    "rate": 11.2438
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 12.08,
    "pre": 145.06,
    "ttft": 555.24,
    "latency": 328663.0,
    "rate": 12.0562
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 11.03,
    "pre": 235.68,
    "ttft": 254292.03,
    "latency": 372861.0,
    "rate": 10.9853
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "4096",
    "n": 7,
    "gen": 11.27,
    "pre": 148.13,
    "ttft": 432.05,
    "latency": 300008.0,
    "rate": 11.2564
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 12.02,
    "pre": 143.93,
    "ttft": 712.14,
    "latency": 312074.0,
    "rate": 11.9968
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 11.01,
    "pre": 237.96,
    "ttft": 246269.66,
    "latency": 425410.0,
    "rate": 10.9706
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "8192",
    "n": 10,
    "gen": 11.29,
    "pre": 149.15,
    "ttft": 429.105,
    "latency": 294031.0,
    "rate": 11.2731
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 27B",
  "hardware": "Ryzen AI Max 395",
  "test": "Prefill · Q4_K_M · 1k, 4k, 16k, 64k",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 274.61,
    "ttft": 2557.55,
    "latency": 3296.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 295.43,
    "ttft": 3264.97,
    "latency": 3265.0
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "1k",
    "n": 5,
    "pre": 494.54,
    "ttft": 2070.6,
    "latency": 2868.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 319.14,
    "ttft": 8198.71,
    "latency": 8950.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 298.22,
    "ttft": 9594.92,
    "latency": 9595.0
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "4k",
    "n": 5,
    "pre": 607.24,
    "ttft": 6745.25,
    "latency": 7541.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 298.02,
    "ttft": 34145.11,
    "latency": 34924.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 286.71,
    "ttft": 36461.24,
    "latency": 36461.0
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "16k",
    "n": 5,
    "pre": 566920.42,
    "ttft": 28.9,
    "latency": 29.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 177.16,
    "ttft": 228720.48,
    "latency": 229656.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 233.37,
    "ttft": 174728.44,
    "latency": 174728.0
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "64k",
    "n": 5,
    "pre": 300872.28,
    "ttft": 217.82,
    "latency": 218.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 27B",
  "hardware": "Ryzen AI Max 395",
  "test": "Prefill · Q4_K_M · 128k",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 69.65,
    "ttft": 1162191.81,
    "latency": 1163257.0
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "128k",
    "n": 5,
    "pre": 740143.43,
    "ttft": 177.09,
    "latency": 177.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 27B",
  "hardware": "Ryzen AI Max 395",
  "test": "Decode · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 7.7,
    "pre": 128.21,
    "ttft": 753.78,
    "latency": 67272.0,
    "rate": 7.6109
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 7.12,
    "pre": 108.97,
    "ttft": 72994.46,
    "latency": 72994.0,
    "rate": 7.0143
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 7.64,
    "pre": 127.64,
    "ttft": 756.2,
    "latency": 268773.0,
    "rate": 7.6198
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 7.09,
    "pre": 107.69,
    "ttft": 290112.7,
    "latency": 290132.0,
    "rate": 7.0589
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 7.61,
    "pre": 126.76,
    "ttft": 620.8,
    "latency": 534135.0,
    "rate": 7.5983
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 7.08,
    "pre": 106.9,
    "ttft": 285446.7,
    "latency": 580687.0,
    "rate": 7.0537
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 7.62,
    "pre": 124.84,
    "ttft": 774.04,
    "latency": 462674.0,
    "rate": 7.6045
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 7.07,
    "pre": 107.14,
    "ttft": 447830.43,
    "latency": 714649.0,
    "rate": 7.0482
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 27B",
  "hardware": "Ryzen AI Max 395",
  "test": "Prefill · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 252.95,
    "ttft": 2636.36,
    "latency": 3920.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "1k",
    "n": 10,
    "pre": 58307.74,
    "ttft": 3540.935,
    "latency": 3541.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 333.22,
    "ttft": 7846.86,
    "latency": 9029.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "4k",
    "n": 10,
    "pre": 137140.59,
    "ttft": 11621.385,
    "latency": 11621.5
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 309.29,
    "ttft": 33093.36,
    "latency": 34315.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "16k",
    "n": 10,
    "pre": 913324.35,
    "ttft": 44600.965,
    "latency": 44601.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 178.55,
    "ttft": 226811.98,
    "latency": 227877.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 8212531.33,
    "ttft": 7.98,
    "latency": 8.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 69.4,
    "ttft": 1166397.81,
    "latency": 1167563.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 13753620.15,
    "ttft": 9.53,
    "latency": 10.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 35B-A3B",
  "hardware": "Ryzen AI Max 395",
  "test": "Decode · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 58.42,
    "pre": 316.76,
    "ttft": 300.79,
    "latency": 9085.0,
    "rate": 56.3566
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 43.94,
    "pre": 351.51,
    "ttft": 12168.2,
    "latency": 12168.0,
    "rate": 42.0776
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "512",
    "n": 5,
    "gen": 48.01,
    "pre": 321.19,
    "ttft": 199.26,
    "latency": 10907.0,
    "rate": 46.9423
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 58.08,
    "pre": 309.66,
    "ttft": 252.95,
    "latency": 35534.0,
    "rate": 57.6349
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 43.6,
    "pre": 357.9,
    "ttft": 47831.72,
    "latency": 47842.0,
    "rate": 42.8076
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "2048",
    "n": 5,
    "gen": 47.65,
    "pre": 300.41,
    "ttft": 213.04,
    "latency": 42126.0,
    "rate": 47.403
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 57.47,
    "pre": 309.83,
    "ttft": 308.27,
    "latency": 49159.0,
    "rate": 57.1437
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 43.38,
    "pre": 358.14,
    "ttft": 95682.94,
    "latency": 95683.0,
    "rate": 42.8013
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "4096",
    "n": 5,
    "gen": 47.72,
    "pre": 307.19,
    "ttft": 208.34,
    "latency": 54668.0,
    "rate": 47.5279
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 56.93,
    "pre": 310.53,
    "ttft": 310.9,
    "latency": 49856.0,
    "rate": 56.603
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 43.3,
    "pre": 368.04,
    "ttft": 61873.04,
    "latency": 116443.0,
    "rate": 42.706
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "8192",
    "n": 5,
    "gen": 47.62,
    "pre": 271.4,
    "ttft": 235.81,
    "latency": 48605.0,
    "rate": 47.4025
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 35B-A3B",
  "hardware": "Ryzen AI Max 395",
  "test": "Prefill · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 731.93,
    "ttft": 922.31,
    "latency": 1056.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 693.04,
    "ttft": 1344.49,
    "latency": 1344.0
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "1k",
    "n": 5,
    "pre": 1253.43,
    "ttft": 816.96,
    "latency": 964.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 938.88,
    "ttft": 2733.22,
    "latency": 2859.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 786.59,
    "ttft": 3643.47,
    "latency": 3643.0
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "4k",
    "n": 5,
    "pre": 1753.69,
    "ttft": 2335.64,
    "latency": 2488.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 960.03,
    "ttft": 10718.33,
    "latency": 10850.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 753.65,
    "ttft": 13883.96,
    "latency": 13884.0
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "16k",
    "n": 5,
    "pre": 569086.49,
    "ttft": 28.79,
    "latency": 29.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 768.22,
    "ttft": 52783.71,
    "latency": 52952.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 601.47,
    "ttft": 67848.21,
    "latency": 67848.0
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "64k",
    "n": 5,
    "pre": 447253.12,
    "ttft": 146.53,
    "latency": 147.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 587.57,
    "ttft": 137906.03,
    "latency": 138114.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 475.94,
    "ttft": 170741.42,
    "latency": 170741.0
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "128k",
    "n": 5,
    "pre": 735780.85,
    "ttft": 178.14,
    "latency": 178.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 35B-A3B",
  "hardware": "Ryzen AI Max 395",
  "test": "Decode · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 50.61,
    "pre": 312.86,
    "ttft": 307.38,
    "latency": 10426.0,
    "rate": 49.108
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 35.09,
    "pre": 174.14,
    "ttft": 15367.78,
    "latency": 15368.0,
    "rate": 33.316
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 50.27,
    "pre": 305.78,
    "ttft": 254.18,
    "latency": 39078.0,
    "rate": 49.9171
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 34.92,
    "pre": 171.78,
    "ttft": 59219.5,
    "latency": 59824.0,
    "rate": 34.2338
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 49.72,
    "pre": 311.23,
    "ttft": 315.84,
    "latency": 62529.0,
    "rate": 49.4471
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 34.79,
    "pre": 169.1,
    "ttft": 73661.57,
    "latency": 119363.0,
    "rate": 34.3155
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 49.75,
    "pre": 310.1,
    "ttft": 308.42,
    "latency": 73087.0,
    "rate": 49.5437
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 34.78,
    "pre": 173.33,
    "ttft": 59582.35,
    "latency": 127457.0,
    "rate": 34.341
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 35B-A3B",
  "hardware": "Ryzen AI Max 395",
  "test": "Prefill · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 747.05,
    "ttft": 907.38,
    "latency": 1068.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 321.08,
    "ttft": 2527.71,
    "latency": 2528.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 945.52,
    "ttft": 2727.28,
    "latency": 2888.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 362.47,
    "ttft": 7508.53,
    "latency": 7509.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 988.75,
    "ttft": 10419.29,
    "latency": 10569.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 353.75,
    "ttft": 29164.25,
    "latency": 29164.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 786.65,
    "ttft": 51543.97,
    "latency": 51727.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 314.01,
    "ttft": 129535.56,
    "latency": 129536.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 601.74,
    "ttft": 134659.24,
    "latency": 134874.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 275.88,
    "ttft": 294078.09,
    "latency": 294078.0
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "Ryzen AI Max 395",
  "test": "Decode · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 36.21,
    "pre": 432.27,
    "ttft": 233.18,
    "latency": 14374.0,
    "rate": 35.6199
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "512",
    "n": 5,
    "gen": 31.87,
    "pre": 680.91,
    "ttft": 16476.11,
    "latency": 16476.0,
    "rate": 31.0755
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "512",
    "n": 15,
    "gen": 33.25,
    "pre": 361.3,
    "ttft": 177.14,
    "latency": 15577.0,
    "rate": 32.869
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 35.67,
    "pre": 432.12,
    "ttft": 244.26,
    "latency": 57647.0,
    "rate": 35.5266
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "2048",
    "n": 5,
    "gen": 31.7,
    "pre": 688.53,
    "ttft": 55799.71,
    "latency": 65388.0,
    "rate": 31.3207
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "2048",
    "n": 10,
    "gen": 20.045,
    "pre": 220.305,
    "ttft": 3144.455,
    "latency": 178864.5,
    "rate": 19.9161
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 34.71,
    "pre": 425.99,
    "ttft": 294.43,
    "latency": 118309.0,
    "rate": 34.6212
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "4096",
    "n": 5,
    "gen": 31.56,
    "pre": 687.77,
    "ttft": 49486.54,
    "latency": 121968.0,
    "rate": 31.2481
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "4096",
    "n": 11,
    "gen": 8.17,
    "pre": 10.54,
    "ttft": 6073.42,
    "latency": 300008.0,
    "rate": 8.0031
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 34.08,
    "pre": 428.92,
    "ttft": 185.22,
    "latency": 240539.0,
    "rate": 34.0568
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "8192",
    "n": 5,
    "gen": 31.39,
    "pre": 691.14,
    "ttft": 122689.86,
    "latency": 186595.0,
    "rate": 31.1048
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "8192",
    "n": 10,
    "gen": 20.345,
    "pre": 225.765,
    "ttft": 3283.5,
    "latency": 210597.0,
    "rate": 20.2249
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "Ryzen AI Max 395",
  "test": "Prefill · Q4_K_M",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 851.29,
    "ttft": 843.53,
    "latency": 928.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "1k",
    "n": 5,
    "pre": 904.52,
    "ttft": 1196.61,
    "latency": 1197.0
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "1k",
    "n": 10,
    "pre": 706.96,
    "ttft": 27699.535,
    "latency": 27929.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 971.16,
    "ttft": 2713.71,
    "latency": 2802.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "4k",
    "n": 5,
    "pre": 917.84,
    "ttft": 3254.21,
    "latency": 3254.0
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "4k",
    "n": 10,
    "pre": 915.11,
    "ttft": 108780.455,
    "latency": 109006.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 914.58,
    "ttft": 11146.88,
    "latency": 11239.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "16k",
    "n": 5,
    "pre": 879.84,
    "ttft": 12037.71,
    "latency": 12038.0
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "16k",
    "n": 10,
    "pre": 426724.325,
    "ttft": 38.395,
    "latency": 38.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 636.8,
    "ttft": 63658.54,
    "latency": 63782.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "64k",
    "n": 5,
    "pre": 707.97,
    "ttft": 57815.98,
    "latency": 57816.0
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "64k",
    "n": 10,
    "pre": 703997.825,
    "ttft": 93.095,
    "latency": 93.5
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 322.01,
    "ttft": 251490.24,
    "latency": 251639.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q4_K_M",
    "level": "128k",
    "n": 5,
    "pre": 560.69,
    "ttft": 145139.11,
    "latency": 145139.0
   },
   {
    "id": "lemonade",
    "version": "10.0.1",
    "format": "Native",
    "level": "128k",
    "n": 10,
    "pre": 633912.015,
    "ttft": 210.61,
    "latency": 210.5
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "Ryzen AI Max 395",
  "test": "Decode · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. 64-token prompt, varying output cap. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "gen",
   "rate"
  ],
  "axis": "Output cap",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 23.55,
    "pre": 405.39,
    "ttft": 249.58,
    "latency": 21990.0,
    "rate": 23.2833
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "512",
    "n": 5,
    "gen": 21.97,
    "pre": 351.94,
    "ttft": 23818.61,
    "latency": 23819.0,
    "rate": 21.4954
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 23.43,
    "pre": 395.34,
    "ttft": 270.76,
    "latency": 87676.0,
    "rate": 23.3523
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "2048",
    "n": 5,
    "gen": 21.52,
    "pre": 352.54,
    "ttft": 92723.09,
    "latency": 96054.0,
    "rate": 21.3213
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 22.96,
    "pre": 377.34,
    "ttft": 310.35,
    "latency": 178676.0,
    "rate": 22.9242
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "4096",
    "n": 5,
    "gen": 21.45,
    "pre": 349.5,
    "ttft": 128323.66,
    "latency": 192367.0,
    "rate": 21.2926
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 22.72,
    "pre": 392.41,
    "ttft": 198.89,
    "latency": 360774.0,
    "rate": 22.7067
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "8192",
    "n": 5,
    "gen": 21.42,
    "pre": 349.67,
    "ttft": 106229.09,
    "latency": 225025.0,
    "rate": 21.2687
   }
  ]
 },
 {
  "source": "LLM Bench",
  "urls": [
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/results/consolidated/all_devices.csv",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/README.md",
   "https://github.com/BAEM1N/llm-bench/blob/fa1f98e10d9186a9fdd84a86acc88f291fc289ea/docs/methodology.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "Ryzen AI Max 395",
  "test": "Prefill · Q8_0",
  "date": "Apr 2026",
  "note": "Track A. Median of positive readings from successful runs in the consolidated CSV, without the article’s variation filter. Varying prompt length, up to 10 output tokens. The quantization label is the track reference. Native backends may use other formats, including MLX or GPTQ. Some prefill rates are estimated. Ollama first-token measurements may scale with output length and are unscored. Decode tests pair generation speed with end-to-end tokens per second. Unsuccessful and single-engine cells are excluded.",
  "metrics": [
   "pre",
   "latency"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 857.5,
    "ttft": 835.65,
    "latency": 965.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "1k",
    "n": 5,
    "pre": 405.36,
    "ttft": 2250.56,
    "latency": 2251.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 1004.16,
    "ttft": 2628.95,
    "latency": 2759.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "4k",
    "n": 5,
    "pre": 405.01,
    "ttft": 6926.67,
    "latency": 6927.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 930.64,
    "ttft": 10977.92,
    "latency": 11114.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "16k",
    "n": 5,
    "pre": 396.52,
    "ttft": 26242.25,
    "latency": 26242.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 640.46,
    "ttft": 63525.78,
    "latency": 63691.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "64k",
    "n": 5,
    "pre": 356.91,
    "ttft": 114195.91,
    "latency": 114196.0
   },
   {
    "id": "llama.cpp",
    "version": "b8657",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 322.16,
    "ttft": 251957.47,
    "latency": 252150.0
   },
   {
    "id": "ollama",
    "version": "0.20.0",
    "format": "Q8_0",
    "level": "128k",
    "n": 5,
    "pre": 315.22,
    "ttft": 257652.28,
    "latency": 257652.0
   }
  ]
 },
 {
  "source": "Hidoba",
  "urls": [
   "https://github.com/hidoba/llm_inference_benchmark/blob/1a3482b78c73cb02afe0fc576368878e127c61b2/README.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "NVIDIA RTX 3090",
  "test": "4-bit · 15k cache · B1",
  "date": "May 2026",
  "note": "One RTX 3090 24 GB. Batch 1, 1,000 generated tokens per sequence after a discarded warmup. Approximate precision classes. Cache, prompt tokenization and timing paths differ. Includes offline and streaming APIs. Rate includes prefill, decode excludes it. The two metrics are correlated. Speed only. Unsupported and out-of-memory runs are omitted.",
  "metrics": [
   "rate",
   "gen"
  ],
  "axis": "Batch",
  "rows": [
   {
    "id": "llama.cpp",
    "level": 1,
    "format": "Q4_K_M / KV q8_0",
    "version": "d775992",
    "gen": 110.0,
    "rate": 78.5,
    "wall": 12.7,
    "prompt": 14376,
    "generated": 1000
   },
   {
    "id": "exllama3",
    "level": 1,
    "format": "4.00bpw / KV fp16",
    "version": "0.0.31",
    "gen": 83.1,
    "rate": 56.4,
    "wall": 17.7,
    "prompt": 15000,
    "generated": 1000
   },
   {
    "id": "transformers",
    "level": 1,
    "format": "bnb4_nf4_chunk256 / KV fp16",
    "version": "5.7.0",
    "gen": 58.7,
    "rate": 36.9,
    "wall": 27.1,
    "prompt": 15000,
    "generated": 1000
   },
   {
    "id": "vllm",
    "level": 1,
    "format": "awq4 / KV auto",
    "version": "0.20.0",
    "gen": 21.0,
    "rate": 19.6,
    "wall": 51.0,
    "prompt": 15000,
    "generated": 1000
   },
   {
    "id": "lmdeploy",
    "level": 1,
    "format": "AWQ4 / KV q8",
    "version": "0.12.3",
    "gen": 70.3,
    "rate": 56.3,
    "wall": 17.8,
    "prompt": 14385,
    "generated": 1000
   },
   {
    "id": "mlc",
    "level": 1,
    "format": "q4f16_1 / KV fp16",
    "version": "0.20.dev162",
    "gen": 28.8,
    "rate": 19.8,
    "wall": 50.4,
    "prompt": 14376,
    "generated": 1000
   }
  ]
 },
 {
  "source": "Hidoba",
  "urls": [
   "https://github.com/hidoba/llm_inference_benchmark/blob/1a3482b78c73cb02afe0fc576368878e127c61b2/README.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "NVIDIA RTX 3090",
  "test": "4-bit · 15k cache · B10",
  "date": "May 2026",
  "note": "One RTX 3090 24 GB. Batch 10, 1,000 generated tokens per sequence after a discarded warmup. Approximate precision classes. Cache, prompt tokenization and timing paths differ. Includes offline and streaming APIs. Rate includes prefill, decode excludes it. The two metrics are correlated. Speed only. Unsupported and out-of-memory runs are omitted.",
  "metrics": [
   "rate",
   "gen"
  ],
  "axis": "Batch",
  "rows": [
   {
    "id": "llama.cpp",
    "level": 10,
    "format": "Q4_K_M / KV q8_0",
    "version": "d775992",
    "gen": 164.2,
    "rate": 149.3,
    "wall": 67.0,
    "prompt": 143760,
    "generated": 10000
   },
   {
    "id": "exllama3",
    "level": 10,
    "format": "4.00bpw / KV fp16",
    "version": "0.0.31",
    "gen": 425.1,
    "rate": 125.0,
    "wall": 80.0,
    "prompt": 150000,
    "generated": 10000
   },
   {
    "id": "transformers",
    "level": 10,
    "format": "bnb4_nf4_chunk256 / KV fp16",
    "version": "5.7.0",
    "gen": 92.1,
    "rate": 61.8,
    "wall": 161.8,
    "prompt": 150000,
    "generated": 10000
   },
   {
    "id": "vllm",
    "level": 10,
    "format": "awq4 / KV auto",
    "version": "0.20.0",
    "gen": 115.8,
    "rate": 111.0,
    "wall": 90.1,
    "prompt": 150000,
    "generated": 10000
   },
   {
    "id": "lmdeploy",
    "level": 10,
    "format": "AWQ4 / KV q8",
    "version": "0.12.3",
    "gen": 171.2,
    "rate": 161.3,
    "wall": 62.0,
    "prompt": 143850,
    "generated": 10000
   }
  ]
 },
 {
  "source": "Hidoba",
  "urls": [
   "https://github.com/hidoba/llm_inference_benchmark/blob/1a3482b78c73cb02afe0fc576368878e127c61b2/README.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "NVIDIA RTX 3090",
  "test": "4-bit · Short · B1",
  "date": "May 2026",
  "note": "One RTX 3090 24 GB. Batch 1, 1,000 generated tokens per sequence after a discarded warmup. Approximate precision classes. Cache, prompt tokenization and timing paths differ. Includes offline and streaming APIs. Rate includes prefill, decode excludes it. The two metrics are correlated. Speed only. Unsupported and out-of-memory runs are omitted.",
  "metrics": [
   "rate",
   "gen"
  ],
  "axis": "Batch",
  "rows": [
   {
    "id": "llama.cpp",
    "level": 1,
    "format": "Q4_K_M / KV q8_0",
    "version": "d775992",
    "gen": 118.0,
    "rate": 117.9,
    "wall": 8.5,
    "prompt": 1,
    "generated": 1000
   },
   {
    "id": "exllama3",
    "level": 1,
    "format": "4.00bpw / KV fp16",
    "version": "0.0.31",
    "gen": 89.0,
    "rate": 88.9,
    "wall": 11.3,
    "prompt": 2,
    "generated": 1000
   },
   {
    "id": "transformers",
    "level": 1,
    "format": "bnb4_nf4_chunk256 / KV fp16",
    "version": "5.7.0",
    "gen": 66.1,
    "rate": 66.0,
    "wall": 15.2,
    "prompt": 1,
    "generated": 1000
   },
   {
    "id": "vllm",
    "level": 1,
    "format": "awq4 / KV auto",
    "version": "0.20.0",
    "gen": 21.4,
    "rate": 21.4,
    "wall": 46.8,
    "prompt": 1,
    "generated": 1000
   },
   {
    "id": "lmdeploy",
    "level": 1,
    "format": "AWQ4 / KV q8",
    "version": "0.12.3",
    "gen": 76.6,
    "rate": 76.4,
    "wall": 13.1,
    "prompt": 11,
    "generated": 1000
   },
   {
    "id": "mlc",
    "level": 1,
    "format": "q4f16_1 / KV fp16",
    "version": "0.20.dev162",
    "gen": 102.0,
    "rate": 101.8,
    "wall": 9.8,
    "prompt": 1,
    "generated": 1000
   }
  ]
 },
 {
  "source": "Hidoba",
  "urls": [
   "https://github.com/hidoba/llm_inference_benchmark/blob/1a3482b78c73cb02afe0fc576368878e127c61b2/README.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "NVIDIA RTX 3090",
  "test": "4-bit · Short · B10",
  "date": "May 2026",
  "note": "One RTX 3090 24 GB. Batch 10, 1,000 generated tokens per sequence after a discarded warmup. Approximate precision classes. Cache, prompt tokenization and timing paths differ. Includes offline and streaming APIs. Rate includes prefill, decode excludes it. The two metrics are correlated. Speed only. Unsupported and out-of-memory runs are omitted.",
  "metrics": [
   "rate",
   "gen"
  ],
  "axis": "Batch",
  "rows": [
   {
    "id": "llama.cpp",
    "level": 10,
    "format": "Q4_K_M / KV q8_0",
    "version": "d775992",
    "gen": 457.7,
    "rate": 456.9,
    "wall": 21.9,
    "prompt": 10,
    "generated": 10000
   },
   {
    "id": "exllama3",
    "level": 10,
    "format": "4.00bpw / KV fp16",
    "version": "0.0.31",
    "gen": 542.2,
    "rate": 538.9,
    "wall": 18.6,
    "prompt": 20,
    "generated": 10000
   },
   {
    "id": "transformers",
    "level": 10,
    "format": "bnb4_nf4_chunk256 / KV fp16",
    "version": "5.7.0",
    "gen": 109.1,
    "rate": 109.0,
    "wall": 91.8,
    "prompt": 10,
    "generated": 10000
   },
   {
    "id": "vllm",
    "level": 10,
    "format": "awq4 / KV auto",
    "version": "0.20.0",
    "gen": 202.8,
    "rate": 202.6,
    "wall": 49.4,
    "prompt": 10,
    "generated": 10000
   },
   {
    "id": "lmdeploy",
    "level": 10,
    "format": "AWQ4 / KV q8",
    "version": "0.12.3",
    "gen": 697.3,
    "rate": 696.0,
    "wall": 14.4,
    "prompt": 110,
    "generated": 10000
   }
  ]
 },
 {
  "source": "Hidoba",
  "urls": [
   "https://github.com/hidoba/llm_inference_benchmark/blob/1a3482b78c73cb02afe0fc576368878e127c61b2/README.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "NVIDIA RTX 3090",
  "test": "8-bit · 15k cache · B1",
  "date": "May 2026",
  "note": "One RTX 3090 24 GB. Batch 1, 1,000 generated tokens per sequence after a discarded warmup. Approximate precision classes. Cache, prompt tokenization and timing paths differ. Includes offline and streaming APIs. Rate includes prefill, decode excludes it. The two metrics are correlated. Speed only. Unsupported and out-of-memory runs are omitted.",
  "metrics": [
   "rate",
   "gen"
  ],
  "axis": "Batch",
  "rows": [
   {
    "id": "llama.cpp",
    "level": 1,
    "format": "Q8_0 / KV q8_0",
    "version": "d775992",
    "gen": 78.5,
    "rate": 61.5,
    "wall": 16.3,
    "prompt": 14376,
    "generated": 1000
   },
   {
    "id": "exllama3",
    "level": 1,
    "format": "8.00bpw / KV fp16",
    "version": "0.0.31",
    "gen": 68.4,
    "rate": 49.2,
    "wall": 20.3,
    "prompt": 15000,
    "generated": 1000
   },
   {
    "id": "transformers",
    "level": 1,
    "format": "bnb8 / KV fp16",
    "version": "5.7.0",
    "gen": 18.6,
    "rate": 17.6,
    "wall": 56.7,
    "prompt": 15000,
    "generated": 1000
   },
   {
    "id": "vllm",
    "level": 1,
    "format": "bnb8 / KV auto",
    "version": "0.20.0",
    "gen": 18.1,
    "rate": 17.2,
    "wall": 58.0,
    "prompt": 15000,
    "generated": 1000
   },
   {
    "id": "lmdeploy",
    "level": 1,
    "format": "W8A8_KV8 / KV q8",
    "version": "0.12.3",
    "gen": 28.1,
    "rate": 27.0,
    "wall": 37.0,
    "prompt": 14385,
    "generated": 1000
   },
   {
    "id": "sglang",
    "level": 1,
    "format": "torchao_int8dq_KVfp8_e5m2 / KV fp8_e5m2",
    "version": "0.5.10.post1",
    "gen": 4.7,
    "rate": 4.6,
    "wall": 217.6,
    "prompt": 14376,
    "generated": 1000
   }
  ]
 },
 {
  "source": "Hidoba",
  "urls": [
   "https://github.com/hidoba/llm_inference_benchmark/blob/1a3482b78c73cb02afe0fc576368878e127c61b2/README.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "NVIDIA RTX 3090",
  "test": "8-bit · 15k cache · B10",
  "date": "May 2026",
  "note": "One RTX 3090 24 GB. Batch 10, 1,000 generated tokens per sequence after a discarded warmup. Approximate precision classes. Cache, prompt tokenization and timing paths differ. Includes offline and streaming APIs. Rate includes prefill, decode excludes it. The two metrics are correlated. Speed only. Unsupported and out-of-memory runs are omitted.",
  "metrics": [
   "rate",
   "gen"
  ],
  "axis": "Batch",
  "rows": [
   {
    "id": "llama.cpp",
    "level": 10,
    "format": "Q8_0 / KV q8_0",
    "version": "d775992",
    "gen": 153.6,
    "rate": 140.6,
    "wall": 71.1,
    "prompt": 143760,
    "generated": 10000
   },
   {
    "id": "exllama3",
    "level": 10,
    "format": "8.00bpw / KV fp16",
    "version": "0.0.31",
    "gen": 386.4,
    "rate": 121.1,
    "wall": 82.6,
    "prompt": 150000,
    "generated": 10000
   },
   {
    "id": "vllm",
    "level": 10,
    "format": "bnb8 / KV auto",
    "version": "0.20.0",
    "gen": 98.1,
    "rate": 94.0,
    "wall": 106.4,
    "prompt": 150000,
    "generated": 10000
   },
   {
    "id": "lmdeploy",
    "level": 10,
    "format": "W8A8_KV8 / KV q8",
    "version": "0.12.3",
    "gen": 236.4,
    "rate": 226.5,
    "wall": 44.1,
    "prompt": 143850,
    "generated": 10000
   },
   {
    "id": "sglang",
    "level": 10,
    "format": "torchao_int8dq_KVfp8_e5m2 / KV fp8_e5m2",
    "version": "0.5.10.post1",
    "gen": 32.8,
    "rate": 32.1,
    "wall": 311.3,
    "prompt": 143760,
    "generated": 10000
   }
  ]
 },
 {
  "source": "Hidoba",
  "urls": [
   "https://github.com/hidoba/llm_inference_benchmark/blob/1a3482b78c73cb02afe0fc576368878e127c61b2/README.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "NVIDIA RTX 3090",
  "test": "8-bit · Short · B1",
  "date": "May 2026",
  "note": "One RTX 3090 24 GB. Batch 1, 1,000 generated tokens per sequence after a discarded warmup. Approximate precision classes. Cache, prompt tokenization and timing paths differ. Includes offline and streaming APIs. Rate includes prefill, decode excludes it. The two metrics are correlated. Speed only. Unsupported and out-of-memory runs are omitted.",
  "metrics": [
   "rate",
   "gen"
  ],
  "axis": "Batch",
  "rows": [
   {
    "id": "llama.cpp",
    "level": 1,
    "format": "Q8_0 / KV q8_0",
    "version": "d775992",
    "gen": 82.8,
    "rate": 82.7,
    "wall": 12.1,
    "prompt": 1,
    "generated": 1000
   },
   {
    "id": "exllama3",
    "level": 1,
    "format": "8.00bpw / KV fp16",
    "version": "0.0.31",
    "gen": 72.4,
    "rate": 72.3,
    "wall": 13.8,
    "prompt": 2,
    "generated": 1000
   },
   {
    "id": "transformers",
    "level": 1,
    "format": "bnb8 / KV fp16",
    "version": "5.7.0",
    "gen": 19.1,
    "rate": 19.0,
    "wall": 52.5,
    "prompt": 1,
    "generated": 1000
   },
   {
    "id": "vllm",
    "level": 1,
    "format": "bnb8 / KV auto",
    "version": "0.20.0",
    "gen": 18.0,
    "rate": 18.0,
    "wall": 55.6,
    "prompt": 1,
    "generated": 1000
   },
   {
    "id": "lmdeploy",
    "level": 1,
    "format": "W8A8_KV8 / KV q8",
    "version": "0.12.3",
    "gen": 28.7,
    "rate": 28.6,
    "wall": 34.9,
    "prompt": 11,
    "generated": 1000
   },
   {
    "id": "sglang",
    "level": 1,
    "format": "torchao_int8dq_KVfp8_e5m2 / KV fp8_e5m2",
    "version": "0.5.10.post1",
    "gen": 4.8,
    "rate": 4.7,
    "wall": 210.8,
    "prompt": 1,
    "generated": 1000
   }
  ]
 },
 {
  "source": "Hidoba",
  "urls": [
   "https://github.com/hidoba/llm_inference_benchmark/blob/1a3482b78c73cb02afe0fc576368878e127c61b2/README.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "NVIDIA RTX 3090",
  "test": "8-bit · Short · B10",
  "date": "May 2026",
  "note": "One RTX 3090 24 GB. Batch 10, 1,000 generated tokens per sequence after a discarded warmup. Approximate precision classes. Cache, prompt tokenization and timing paths differ. Includes offline and streaming APIs. Rate includes prefill, decode excludes it. The two metrics are correlated. Speed only. Unsupported and out-of-memory runs are omitted.",
  "metrics": [
   "rate",
   "gen"
  ],
  "axis": "Batch",
  "rows": [
   {
    "id": "llama.cpp",
    "level": 10,
    "format": "Q8_0 / KV q8_0",
    "version": "d775992",
    "gen": 365.9,
    "rate": 365.3,
    "wall": 27.4,
    "prompt": 10,
    "generated": 10000
   },
   {
    "id": "exllama3",
    "level": 10,
    "format": "8.00bpw / KV fp16",
    "version": "0.0.31",
    "gen": 479.2,
    "rate": 476.0,
    "wall": 21.0,
    "prompt": 20,
    "generated": 10000
   },
   {
    "id": "transformers",
    "level": 10,
    "format": "bnb8 / KV fp16",
    "version": "5.7.0",
    "gen": 142.6,
    "rate": 142.4,
    "wall": 70.2,
    "prompt": 10,
    "generated": 10000
   },
   {
    "id": "vllm",
    "level": 10,
    "format": "bnb8 / KV auto",
    "version": "0.20.0",
    "gen": 135.5,
    "rate": 135.3,
    "wall": 73.9,
    "prompt": 10,
    "generated": 10000
   },
   {
    "id": "lmdeploy",
    "level": 10,
    "format": "W8A8_KV8 / KV q8",
    "version": "0.12.3",
    "gen": 376.4,
    "rate": 375.5,
    "wall": 26.6,
    "prompt": 110,
    "generated": 10000
   },
   {
    "id": "sglang",
    "level": 10,
    "format": "torchao_int8dq_KVfp8_e5m2 / KV fp8_e5m2",
    "version": "0.5.10.post1",
    "gen": 39.6,
    "rate": 39.5,
    "wall": 253.0,
    "prompt": 10,
    "generated": 10000
   }
  ]
 },
 {
  "source": "Hidoba",
  "urls": [
   "https://github.com/hidoba/llm_inference_benchmark/blob/1a3482b78c73cb02afe0fc576368878e127c61b2/README.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "NVIDIA RTX 3090",
  "test": "16-bit · 15k cache · B1",
  "date": "May 2026",
  "note": "One RTX 3090 24 GB. Batch 1, 1,000 generated tokens per sequence after a discarded warmup. Approximate precision classes. Cache, prompt tokenization and timing paths differ. Includes offline and streaming APIs. Rate includes prefill, decode excludes it. The two metrics are correlated. Speed only. Unsupported and out-of-memory runs are omitted.",
  "metrics": [
   "rate",
   "gen"
  ],
  "axis": "Batch",
  "rows": [
   {
    "id": "vllm",
    "level": 1,
    "format": "fp16 / KV auto",
    "version": "0.20.0",
    "gen": 45.9,
    "rate": 39.8,
    "wall": 25.1,
    "prompt": 15000,
    "generated": 1000
   },
   {
    "id": "sglang",
    "level": 1,
    "format": "bf16_KVfp8_e5m2 / KV fp8_e5m2",
    "version": "0.5.10.post1",
    "gen": 44.3,
    "rate": 38.4,
    "wall": 26.1,
    "prompt": 14376,
    "generated": 1000
   },
   {
    "id": "lightllm",
    "level": 1,
    "format": "bf16 / KV bf16",
    "version": "1.1.0",
    "gen": 44.7,
    "rate": 38.0,
    "wall": 26.3,
    "prompt": 14376,
    "generated": 1000
   }
  ]
 },
 {
  "source": "Hidoba",
  "urls": [
   "https://github.com/hidoba/llm_inference_benchmark/blob/1a3482b78c73cb02afe0fc576368878e127c61b2/README.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "NVIDIA RTX 3090",
  "test": "16-bit · Short · B1",
  "date": "May 2026",
  "note": "One RTX 3090 24 GB. Batch 1, 1,000 generated tokens per sequence after a discarded warmup. Approximate precision classes. Cache, prompt tokenization and timing paths differ. Includes offline and streaming APIs. Rate includes prefill, decode excludes it. The two metrics are correlated. Speed only. Unsupported and out-of-memory runs are omitted.",
  "metrics": [
   "rate",
   "gen"
  ],
  "axis": "Batch",
  "rows": [
   {
    "id": "transformers",
    "level": 1,
    "format": "fp16 / KV fp16",
    "version": "5.7.0",
    "gen": 41.3,
    "rate": 41.3,
    "wall": 24.2,
    "prompt": 1,
    "generated": 1000
   },
   {
    "id": "vllm",
    "level": 1,
    "format": "fp16 / KV auto",
    "version": "0.20.0",
    "gen": 47.7,
    "rate": 47.6,
    "wall": 21.0,
    "prompt": 1,
    "generated": 1000
   },
   {
    "id": "sglang",
    "level": 1,
    "format": "bf16_KVfp8_e5m2 / KV fp8_e5m2",
    "version": "0.5.10.post1",
    "gen": 45.1,
    "rate": 45.0,
    "wall": 22.2,
    "prompt": 1,
    "generated": 1000
   },
   {
    "id": "lightllm",
    "level": 1,
    "format": "bf16 / KV bf16",
    "version": "1.1.0",
    "gen": 46.0,
    "rate": 45.6,
    "wall": 21.9,
    "prompt": 1,
    "generated": 1000
   }
  ]
 },
 {
  "source": "Hidoba",
  "urls": [
   "https://github.com/hidoba/llm_inference_benchmark/blob/1a3482b78c73cb02afe0fc576368878e127c61b2/README.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "NVIDIA RTX 3090",
  "test": "16-bit · Short · B10",
  "date": "May 2026",
  "note": "One RTX 3090 24 GB. Batch 10, 1,000 generated tokens per sequence after a discarded warmup. Approximate precision classes. Cache, prompt tokenization and timing paths differ. Includes offline and streaming APIs. Rate includes prefill, decode excludes it. The two metrics are correlated. Speed only. Unsupported and out-of-memory runs are omitted.",
  "metrics": [
   "rate",
   "gen"
  ],
  "axis": "Batch",
  "rows": [
   {
    "id": "transformers",
    "level": 10,
    "format": "fp16 / KV fp16",
    "version": "5.7.0",
    "gen": 348.2,
    "rate": 347.8,
    "wall": 28.7,
    "prompt": 10,
    "generated": 10000
   },
   {
    "id": "vllm",
    "level": 10,
    "format": "fp16 / KV auto",
    "version": "0.20.0",
    "gen": 440.1,
    "rate": 439.6,
    "wall": 22.7,
    "prompt": 10,
    "generated": 10000
   },
   {
    "id": "lightllm",
    "level": 10,
    "format": "bf16 / KV bf16",
    "version": "1.1.0",
    "gen": 415.3,
    "rate": 409.8,
    "wall": 24.4,
    "prompt": 10,
    "generated": 10000
   }
  ]
 },
 {
  "source": "Rapid-MLX",
  "urls": [
   "https://rapidmlx.com/blog/assets/engine-bench-2026-08/results.json"
  ],
  "model": "GPT-OSS 20B",
  "hardware": "Apple M2 Pro",
  "test": "Cached prompts",
  "date": "Aug 2026",
  "note": "Project measurements on a 32 GB Mac mini. Median of three local streams per prompt after warmup. Long prompts repeated, so prefix caching can dominate first token. Completion lengths, token counters and weight files vary. Rapid uses the thinking-enabled series. LM Studio uses GGUF where available.",
  "metrics": [
   "gen",
   "ttft"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b10330",
    "level": "Short",
    "format": "MXFP4",
    "gen": 43.49,
    "ttft": 165.5
   },
   {
    "id": "ollama",
    "version": "0.32.7",
    "level": "Short",
    "format": "MXFP4",
    "gen": 33.37,
    "ttft": 455.2
   },
   {
    "id": "rapid",
    "version": "0.12.9",
    "level": "Short",
    "format": "MLX MXFP4",
    "gen": 50.39,
    "ttft": 226.4
   },
   {
    "id": "rapidstudio",
    "version": "2.28.2",
    "level": "Short",
    "format": "GGUF",
    "gen": 52.63,
    "ttft": 144.2
   },
   {
    "id": "llama.cpp",
    "version": "b10330",
    "level": "Long",
    "format": "MXFP4",
    "gen": 42.62,
    "ttft": 115.2
   },
   {
    "id": "ollama",
    "version": "0.32.7",
    "level": "Long",
    "format": "MXFP4",
    "gen": 32.13,
    "ttft": 421.4
   },
   {
    "id": "rapid",
    "version": "0.12.9",
    "level": "Long",
    "format": "MLX MXFP4",
    "gen": 45.34,
    "ttft": 260.6
   },
   {
    "id": "rapidstudio",
    "version": "2.28.2",
    "level": "Long",
    "format": "GGUF",
    "gen": 42.24,
    "ttft": 113.8
   }
  ]
 },
 {
  "source": "Rapid-MLX",
  "urls": [
   "https://rapidmlx.com/blog/assets/engine-bench-2026-08/results.json"
  ],
  "model": "GPT-OSS 20B",
  "hardware": "Apple M2 Pro",
  "test": "Concurrent streams",
  "date": "Aug 2026",
  "note": "Project measurements. Three timed batches at each concurrency after two warmups. Unique prefixes, about 1k input tokens and up to 256 output. Throughput is the median batch rate including prefill. TTFT is the median across streams in all three batches.",
  "metrics": [
   "rate",
   "ttft"
  ],
  "axis": "Concurrency",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b10330",
    "level": 4,
    "format": "MXFP4",
    "rate": 41.88,
    "ttft": 7568.65
   },
   {
    "id": "ollama",
    "version": "0.32.7",
    "level": 4,
    "format": "MXFP4",
    "rate": 36.99,
    "ttft": 8400.0
   },
   {
    "id": "rapid",
    "version": "0.12.11",
    "level": 4,
    "format": "MLX MXFP4",
    "rate": 34.1,
    "ttft": 13398.2
   },
   {
    "id": "llama.cpp",
    "version": "b10330",
    "level": 8,
    "format": "MXFP4",
    "rate": 43.23,
    "ttft": 15411.25
   },
   {
    "id": "ollama",
    "version": "0.32.7",
    "level": 8,
    "format": "MXFP4",
    "rate": 39.32,
    "ttft": 16798.35
   },
   {
    "id": "rapid",
    "version": "0.12.11",
    "level": 8,
    "format": "MLX MXFP4",
    "rate": 34.68,
    "ttft": 26608.95
   }
  ]
 },
 {
  "source": "Rapid-MLX",
  "urls": [
   "https://rapidmlx.com/blog/assets/engine-bench-2026-08/results.json"
  ],
  "model": "Qwen3.6 35B-A3B",
  "hardware": "Apple M2 Pro",
  "test": "Cached prompts",
  "date": "Aug 2026",
  "note": "Project measurements on a 32 GB Mac mini. Median of three local streams per prompt after warmup. Long prompts repeated, so prefix caching can dominate first token. Completion lengths, token counters and weight files vary. Rapid uses the thinking-enabled series. LM Studio uses GGUF where available.",
  "metrics": [
   "gen",
   "ttft"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b10330",
    "level": "Short",
    "format": "Q4_K_M",
    "gen": 38.68,
    "ttft": 59.2
   },
   {
    "id": "ollama",
    "version": "0.32.7",
    "level": "Short",
    "format": "Q4_K_M",
    "gen": 39.25,
    "ttft": 274.7
   },
   {
    "id": "rapid",
    "version": "0.12.9",
    "level": "Short",
    "format": "MLX 4-bit",
    "gen": 61.82,
    "ttft": 227.6
   },
   {
    "id": "llama.cpp",
    "version": "b10330",
    "level": "Long",
    "format": "Q4_K_M",
    "gen": 38.33,
    "ttft": 62.3
   },
   {
    "id": "ollama",
    "version": "0.32.7",
    "level": "Long",
    "format": "Q4_K_M",
    "gen": 39.04,
    "ttft": 285.0
   },
   {
    "id": "rapid",
    "version": "0.12.9",
    "level": "Long",
    "format": "MLX 4-bit",
    "gen": 59.02,
    "ttft": 325.6
   }
  ]
 },
 {
  "source": "Rapid-MLX",
  "urls": [
   "https://rapidmlx.com/blog/assets/engine-bench-2026-08/results.json"
  ],
  "model": "Qwen3.6 35B-A3B",
  "hardware": "Apple M2 Pro",
  "test": "Concurrent streams",
  "date": "Aug 2026",
  "note": "Project measurements. Three timed batches at each concurrency after two warmups. Unique prefixes, about 1k input tokens and up to 256 output. Throughput is the median batch rate including prefill. TTFT is the median across streams in all three batches.",
  "metrics": [
   "rate",
   "ttft"
  ],
  "axis": "Concurrency",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b10330",
    "level": 4,
    "format": "Q4_K_M",
    "rate": 35.75,
    "ttft": 9487.7
   },
   {
    "id": "ollama",
    "version": "0.32.7",
    "level": 4,
    "format": "Q4_K_M",
    "rate": 28.24,
    "ttft": 16386.7
   },
   {
    "id": "rapid",
    "version": "0.12.11",
    "level": 4,
    "format": "MLX 4-bit",
    "rate": 39.87,
    "ttft": 12037.349999999999
   },
   {
    "id": "llama.cpp",
    "version": "b10330",
    "level": 8,
    "format": "Q4_K_M",
    "rate": 36.22,
    "ttft": 19300.25
   },
   {
    "id": "ollama",
    "version": "0.32.7",
    "level": 8,
    "format": "Q4_K_M",
    "rate": 26.34,
    "ttft": 37220.45
   },
   {
    "id": "rapid",
    "version": "0.12.11",
    "level": 8,
    "format": "MLX 4-bit",
    "rate": 41.81,
    "ttft": 24249.5
   }
  ]
 },
 {
  "source": "Rapid-MLX",
  "urls": [
   "https://rapidmlx.com/blog/assets/engine-bench-2026-08/results.json"
  ],
  "model": "Gemma 4 12B",
  "hardware": "Apple M2 Pro",
  "test": "Cached prompts",
  "date": "Aug 2026",
  "note": "Project measurements on a 32 GB Mac mini. Median of three local streams per prompt after warmup. Long prompts repeated, so prefix caching can dominate first token. Completion lengths, token counters and weight files vary. Rapid uses the thinking-enabled series. LM Studio uses GGUF where available.",
  "metrics": [
   "gen",
   "ttft"
  ],
  "axis": "Prompt",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b10330",
    "level": "Short",
    "format": "Q4_K_M",
    "gen": 19.35,
    "ttft": 343.3
   },
   {
    "id": "ollama",
    "version": "0.32.7",
    "level": "Short",
    "format": "Q4_K_M",
    "gen": 18.92,
    "ttft": 630.6
   },
   {
    "id": "rapid",
    "version": "0.12.9",
    "level": "Short",
    "format": "MLX 4-bit",
    "gen": 22.41,
    "ttft": 335.0
   },
   {
    "id": "rapidstudio",
    "version": "2.28.2",
    "level": "Short",
    "format": "GGUF",
    "gen": 17.53,
    "ttft": 383.6
   },
   {
    "id": "llama.cpp",
    "version": "b10330",
    "level": "Long",
    "format": "Q4_K_M",
    "gen": 18.31,
    "ttft": 390.4
   },
   {
    "id": "ollama",
    "version": "0.32.7",
    "level": "Long",
    "format": "Q4_K_M",
    "gen": 17.98,
    "ttft": 678.2
   },
   {
    "id": "rapid",
    "version": "0.12.9",
    "level": "Long",
    "format": "MLX 4-bit",
    "gen": 18.68,
    "ttft": 719.7
   },
   {
    "id": "rapidstudio",
    "version": "2.28.2",
    "level": "Long",
    "format": "GGUF",
    "gen": 18.0,
    "ttft": 397.8
   }
  ]
 },
 {
  "source": "Rapid-MLX",
  "urls": [
   "https://rapidmlx.com/blog/assets/engine-bench-2026-08/results.json"
  ],
  "model": "Gemma 4 12B",
  "hardware": "Apple M2 Pro",
  "test": "Concurrent streams",
  "date": "Aug 2026",
  "note": "Project measurements. Three timed batches at each concurrency after two warmups. Unique prefixes, about 1k input tokens and up to 256 output. Throughput is the median batch rate including prefill. TTFT is the median across streams in all three batches.",
  "metrics": [
   "rate",
   "ttft"
  ],
  "axis": "Concurrency",
  "rows": [
   {
    "id": "llama.cpp",
    "version": "b10330",
    "level": 4,
    "format": "Q4_K_M",
    "rate": 16.57,
    "ttft": 25684.25
   },
   {
    "id": "ollama",
    "version": "0.32.7",
    "level": 4,
    "format": "Q4_K_M",
    "rate": 15.75,
    "ttft": 27372.65
   },
   {
    "id": "rapid",
    "version": "0.12.11",
    "level": 4,
    "format": "MLX 4-bit",
    "rate": 12.74,
    "ttft": 38141.6
   },
   {
    "id": "llama.cpp",
    "version": "b10330",
    "level": 8,
    "format": "Q4_K_M",
    "rate": 16.79,
    "ttft": 56149.3
   },
   {
    "id": "ollama",
    "version": "0.32.7",
    "level": 8,
    "format": "Q4_K_M",
    "rate": 16.06,
    "ttft": 57591.5
   },
   {
    "id": "rapid",
    "version": "0.12.11",
    "level": 8,
    "format": "MLX 4-bit",
    "rate": 12.3,
    "ttft": 76129.9
   }
  ]
 },
 {
  "source": "Rapid-MLX",
  "urls": [
   "https://github.com/raullenchai/Rapid-MLX/blob/8436db3c8b20c6d539cf8516c5e9948df52086e3/README.md"
  ],
  "model": "Qwen3.5 9B",
  "hardware": "Apple M5 Max",
  "test": "4-bit streams",
  "date": "2026 snapshot",
  "note": "Developer report, Mac Studio 36 GB. One run per engine. Score pairs single-stream decode with four-stream total throughput. Same base 4-bit weights, different serving defaults, including Rapid MTP and oMLX SSD cache.",
  "metrics": [
   "rate",
   "gen"
  ],
  "axis": "Workload",
  "rows": [
   {
    "id": "rapid",
    "version": "0.16.1",
    "level": "1 + 4 streams",
    "format": "4-bit",
    "gen": 115.5,
    "rate": 248.2
   },
   {
    "id": "omlx",
    "version": "0.7.0",
    "level": "1 + 4 streams",
    "format": "4-bit",
    "gen": 77.9,
    "rate": 224.6
   },
   {
    "id": "rapidstudio",
    "version": "",
    "level": "1 + 4 streams",
    "format": "4-bit",
    "gen": 81,
    "rate": 230
   }
  ]
 },
 {
  "source": "Rapid-MLX",
  "urls": [
   "https://github.com/raullenchai/Rapid-MLX/blob/8436db3c8b20c6d539cf8516c5e9948df52086e3/README.md"
  ],
  "model": "Qwen3.8 27B",
  "hardware": "Apple M5 Max",
  "test": "4-bit streams",
  "date": "2026 snapshot",
  "note": "Developer report, Mac Studio 36 GB. One run per engine. Score pairs single-stream decode with four-stream total throughput. Same base 4-bit weights, different serving defaults, including Rapid MTP and oMLX SSD cache.",
  "metrics": [
   "rate",
   "gen"
  ],
  "axis": "Workload",
  "rows": [
   {
    "id": "rapid",
    "version": "0.16.1",
    "level": "1 + 4 streams",
    "format": "4-bit",
    "gen": 37.9,
    "rate": 82.8
   },
   {
    "id": "omlx",
    "version": "0.7.0",
    "level": "1 + 4 streams",
    "format": "4-bit",
    "gen": 25.3,
    "rate": 75.3
   },
   {
    "id": "rapidstudio",
    "version": "",
    "level": "1 + 4 streams",
    "format": "4-bit",
    "gen": 26,
    "rate": 69.7
   }
  ]
 },
 {
  "source": "Rapid-MLX",
  "urls": [
   "https://github.com/raullenchai/Rapid-MLX/blob/8436db3c8b20c6d539cf8516c5e9948df52086e3/README.md"
  ],
  "model": "Qwen3.6 35B-A3B",
  "hardware": "Apple M5 Max",
  "test": "4-bit streams",
  "date": "2026 snapshot",
  "note": "Developer report, Mac Studio 36 GB. One run per engine. Score pairs single-stream decode with four-stream total throughput. Same base 4-bit weights, different serving defaults, including Rapid MTP and oMLX SSD cache.",
  "metrics": [
   "rate",
   "gen"
  ],
  "axis": "Workload",
  "rows": [
   {
    "id": "rapid",
    "version": "0.16.1",
    "level": "1 + 4 streams",
    "format": "4-bit",
    "gen": 173.4,
    "rate": 293.9
   },
   {
    "id": "omlx",
    "version": "0.7.0",
    "level": "1 + 4 streams",
    "format": "4-bit",
    "gen": 145.8,
    "rate": 281.9
   },
   {
    "id": "rapidstudio",
    "version": "",
    "level": "1 + 4 streams",
    "format": "4-bit",
    "gen": 124.5,
    "rate": 265.6
   }
  ]
 }
]
