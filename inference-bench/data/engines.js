// Slug, project, repository, deployment target, distinguishing design, optional author notes.
const catalog = {}
function register(group, text) {
  for (const line of text.trim().split('\n')) {
    const [id, name, repo, target, summary, report] = line.split('|')
    catalog[id] = { id, name, group, target, summary, report, url: 'https://github.com/' + repo }
  }
}

register(
  'Server',
  `
vllm|vLLM|vllm-project/vllm|GPU, CPU, TPU|PagedAttention allocates key and value memory in blocks. Continuous batching admits new requests as others finish, which matters when response lengths vary.
sglang|SGLang|sgl-project/sglang|GPU clusters|RadixAttention indexes shared prefixes in a radix tree. Repeated system prompts, tool calls and branching conversations can reuse earlier computation.
tensorrt-llm|TensorRT-LLM|NVIDIA/TensorRT-LLM|NVIDIA GPU|NVIDIA kernels, quantization and in-flight batching target high accelerator utilization. Batch and graph capture settings can change throughput under heavy load.
tgi|Text Generation Inference|huggingface/text-generation-inference|GPU servers|A router batches streaming HTTP requests for model shards. Integrates with the Hugging Face model and tokenizer ecosystem.
lmdeploy|LMDeploy|InternLM/lmdeploy|GPU servers|Selects between TurboMind and PyTorch backends. Supports persistent batching, weight quantization and multimodal serving.
lightllm|LightLLM|ModelTC/lightllm|GPU clusters|Allocates cache memory at token granularity and schedules requests with a Python and Triton stack.
mii|DeepSpeed-MII|microsoft/DeepSpeed-MII|GPU clusters|DeepSpeed-FastGen mixes prompt processing and decoding through Dynamic SplitFuse to balance the work in each forward pass.
triton|Triton Inference Server|triton-inference-server/server|GPU and CPU|Schedules multiple model backends behind HTTP and gRPC. Dynamic batching and model ensembles sit above the execution runtime.
dynamo|NVIDIA Dynamo|ai-dynamo/dynamo|GPU clusters|Routes requests across workers with cache awareness and separates prefill from decode. Uses downstream engines to execute models.
tensorrt|TensorRT|NVIDIA/TensorRT|NVIDIA GPU|Builds optimized engines from neural network graphs. Layer fusion, precision selection and kernel tuning happen before or during deployment.
max|MAX|modular/modular|GPU and CPU|A graph compiler and Mojo kernels power a serving system that can run across accelerator vendors.
jetstream|JetStream|AI-Hypercomputer/JetStream|TPU|A serving layer for accelerators that coordinates prefill and autoregressive decode engines with continuous batching.
maxtext|MaxText|AI-Hypercomputer/maxtext|TPU and GPU|JAX implementation of large Transformer models with distributed execution, training and inference paths.
tokenspeed|TokenSpeed|lightseekorg/tokenspeed|GPU clusters|A serving runtime with a dedicated scheduler and specialized execution paths for large language models.
turbomind|TurboMind|InternLM/lmdeploy/tree/main/src/turbomind|NVIDIA GPU|LMDeploy’s C++ inference backend combines specialized CUDA kernels and long-running request batches.
aphrodite|Aphrodite Engine|aphrodite-engine/aphrodite-engine|GPU servers|Serves language models with configurable sampling and quantization, including workloads for interactive fiction.
textemb|Text Embeddings Inference|huggingface/text-embeddings-inference|GPU and CPU|Batches by token count for embeddings, classification and reranking. It has a different output contract from generative servers.
ray|Ray Serve|ray-project/ray|Distributed|Deploys Python model replicas, composes request pipelines and scales them. Model execution depends on the chosen backend.
bentoml|BentoML|bentoml/BentoML|Distributed|Packages model code as services with batching, resource management and configurable worker processes.
localai|LocalAI|mudler/LocalAI|GPU and CPU|Runs multiple backends behind a common local API for text, images, embeddings and audio.
`,
)

register(
  'Local',
  `
llama.cpp|llama.cpp|ggml-org/llama.cpp|CPU, CUDA, Metal, Vulkan|A C and C++ runtime for GGUF models. Quantized weights and partial GPU offload let a model span system and device memory.
ollama|Ollama|ollama/ollama|Desktop and server|Manages model downloads, loading and runner lifetimes behind a local API. Parallel slots and model residency change how requests queue.
mlx-lm|MLX LM|ml-explore/mlx-lm|Apple silicon|Uses MLX arrays in unified memory. Model conversion, low-bit weights and prompt caching are available through Python and the command line.
mlx-vlm|MLX-VLM|Blaizzy/mlx-vlm|Apple silicon|Extends the MLX stack to multimodal generation by pairing visual encoders and language decoders on a Mac.
lemonade|Lemonade|lemonade-sdk/lemonade|AMD NPU, GPU and CPU|Manages local models and routes requests through hardware-specific backends, including Ryzen AI processors.
openjet|OpenJet|L-Forster/open-jet|NVIDIA GPU|Targets local inference with memory management for models larger than available GPU memory. The 4090 study uses a text-only configuration.
ninfer|NInfer|sergiuszm/ninfer-4090|RTX 4090|A specialized Qwen implementation with multiple cache precision settings. The 4090 tests expose the trade between served context and decode speed.
azllm|azllm|xhinker/azllm|NVIDIA GPU|A tqllm fork with serving changes for coding agents, retaining the underlying kernels and model formats. The 4090 benchmark pairs the engine with compressed cache storage.
exllama|ExLlamaV2|turboderp-org/exllamav2|Consumer GPU|Optimizes quantized Transformer inference. EXL2 supports mixed bit widths to fit a model into a given memory budget.
exllama3|ExLlamaV3|turboderp-org/exllamav3|Consumer GPU|Uses the EXL3 quantization format and specialized GPU kernels for local generation.
tabby|TabbyAPI|theroyallab/tabbyAPI|Consumer GPU|Provides a local API around ExLlama with model loading, sampling and speculative decoding controls.
kobold|KoboldCpp|LostRuins/koboldcpp|Desktop|Packages a llama.cpp derivative, local HTTP server and storytelling interface as a single application.
ik|ik_llama.cpp|ikawrakow/ik_llama.cpp|CPU and GPU|A llama.cpp fork for additional low-bit quantization types, CPU kernels and hybrid inference.
mistralrs|mistral.rs|EricLBuehler/mistral.rs|CUDA, Metal and CPU|Rust runtime for text, vision and other model types with in-place quantization and adapter support.
llamafile|llamafile|Mozilla-Ocho/llamafile|Desktop|Packages a local runtime and optionally its weights into a portable executable.
candle|Candle|huggingface/candle|CPU, Metal and CUDA|A Rust tensor library with model implementations and examples for embedding inference into applications.
ctranslate|CTranslate2|OpenNMT/CTranslate2|CPU and GPU|Converts Transformer models into a compact format and optimizes translation, speech and generation using quantized kernels.
ctransformers|C Transformers|marella/ctransformers|Desktop|Exposes C and C++ GGML model implementations through Python bindings.
fastllm|Fastllm|ztxz16/fastllm|CPU and GPU|A C++ inference library with quantization and device mapping for local and server deployments.
ktrans|KTransformers|kvcache-ai/ktransformers|CPU and GPU|Places selected operators and mixture-of-experts weights on CPU while keeping attention and other work on GPU.
power|PowerInfer|SJTU-IPADS/PowerInfer|CPU and GPU|Uses activation sparsity to keep frequently activated neurons on the GPU and offload less frequent ones.
exo|exo|exo-explore/exo|Networked devices|Shards models across a cluster of everyday machines to pool available memory.
petals|Petals|bigscience-workshop/petals|Distributed|Routes hidden states through remote Transformer blocks on participating peers.
rapid|Rapid-MLX|raullenchai/Rapid-MLX|Apple silicon|A local MLX server with support for tool use and multiple API formats.
vmlx|vllm-mlx|waybarrios/vllm-mlx|Apple silicon|Brings continuous batching and a familiar HTTP serving interface to MLX models.
swiftlm|SwiftLM|SharpAI/SwiftLM|Apple silicon|A native Swift language model server targeting Apple hardware.
strata|Strata|stratalab/strata-inference|CPU and GPU|A Rust implementation of GGUF inference with embedding and text generation as design goals.
bitnet|BitNet|microsoft/BitNet|CPU and GPU|Specialized kernels run ternary language models with very low weight precision.
`,
)

register(
  'Edge & web',
  `
webllm|WebLLM|mlc-ai/web-llm|Browser WebGPU|Runs compiled language models in browser GPU memory and offers a chat completions API to JavaScript.
mlc|MLC LLM|mlc-ai/mlc-llm|GPU, mobile and web|Compiles model graphs with TVM into target-specific programs for desktop, mobile and browser deployment.
onnx|ONNX Runtime|microsoft/onnxruntime|Cross-platform|Partitions an ONNX graph between execution providers, allowing the same model representation to target multiple accelerators.
onnxgen|ONNX Runtime GenAI|microsoft/onnxruntime-genai|Desktop and mobile|Adds tokenization, sampling and a generation loop around ONNX Runtime sessions.
openvino|OpenVINO|openvinotoolkit/openvino|Intel CPU, GPU and NPU|Compiles and schedules model graphs for Intel processors and supports heterogeneous device execution.
ovgen|OpenVINO GenAI|openvinotoolkit/openvino.genai|Intel hardware|Provides higher-level generative pipelines with tokenization, cache management and continuous batching.
exec|ExecuTorch|pytorch/executorch|Embedded and mobile|Runs exported PyTorch programs in a small runtime that delegates supported operations to device backends.
litert|LiteRT|google-ai-edge/LiteRT|Embedded and mobile|A mobile-first runtime for converted models with hardware acceleration through delegates.
mnn|MNN|alibaba/MNN|Mobile and desktop|A lightweight graph engine for on-device neural networks, including local language and vision models.
ncnn|ncnn|Tencent/ncnn|Mobile CPU and Vulkan|Mobile-oriented inference with ARM kernels and optional Vulkan acceleration.
tvm|Apache TVM|apache/tvm|Cross-platform|A compiler stack for tensor programs with deployment runtimes for multiple hardware targets.
tjs|Transformers.js|huggingface/transformers.js|Browser and Node|Runs pretrained Transformers pipelines in JavaScript through ONNX Runtime using WebAssembly or WebGPU.
tfjs|TensorFlow.js|tensorflow/tfjs|Browser and Node|Executes TensorFlow models through JavaScript backends such as WebGL and WebGPU.
wllama|wllama|ngxson/wllama|Browser WASM|Runs llama.cpp in WebAssembly with a JavaScript interface, including CPU-only browsers.
burn|Burn|tracel-ai/burn|Cross-platform|A Rust deep learning framework with interchangeable compute backends for model deployment.
tract|Tract|sonos/tract|Embedded CPU|Small Rust inference engine for imported neural network graphs, with an emphasis on portable execution.
rknn|RKNN Toolkit 2|airockchip/rknn-toolkit2|Rockchip NPU|Converts and quantizes models for Rockchip neural processors and supplies a target runtime.
paddle|Paddle Lite|PaddlePaddle/Paddle-Lite|Mobile and embedded|Optimizes and runs neural networks on mobile CPUs, GPUs and dedicated accelerators.
`,
)

register(
  'Research',
  `
nano|Nano-vLLM|GeeeekExplorer/nano-vllm|NVIDIA GPU|A compact Python implementation of a paged, batched language model server for studying inference internals.
nanochat|nanochat|karpathy/nanochat|GPU|A small end-to-end language model project with its own generation engine and cached attention.
llama2c|llama2.c|karpathy/llama2.c|CPU|A minimal C implementation of Transformer inference intended for reading the full token loop.
llama3np|Llama 3 from scratch|naklecha/llama3-from-scratch|PyTorch|Walks through weight loading, rotary embeddings, attention and a single next-token prediction.
minivllm|Mini-SGLang|sgl-project/mini-sglang|GPU|A smaller serving implementation for studying scheduling, cache reuse and request batching.
flex|FlexGen|FMInference/FlexGen|CPU, GPU and disk|Moves weights, activations and cache across memory tiers to optimize large-batch throughput on a single GPU.
flexflow|FlexFlow Serve|flexflow/flexflow-serve|GPU clusters|Uses parallel inference and speculative techniques to accelerate serving across multiple devices.
distserve|DistServe|LLMServe/DistServe|GPU clusters|Separates prompt processing and token generation to allocate resources according to their different latency objectives.
sarathi|Sarathi-Serve|microsoft/sarathi-serve|GPU clusters|Splits prefill into chunks and combines them with decode batches to reduce generation stalls.
orca|FastServe|LLMServe/FastServe|GPU clusters|Uses preemptive scheduling to limit the time short requests spend waiting behind long sequences.
marlin|Marlin|IST-DASLab/marlin|NVIDIA GPU|A mixed-precision matrix multiplication kernel for 4-bit weights and 16-bit activations. A component used by other engines.
whisper|whisper.cpp|ggml-org/whisper.cpp|Desktop and mobile|Runs automatic speech recognition locally with GGML. Audio duration and transcription time replace generation throughput.
sd|stable-diffusion.cpp|leejet/stable-diffusion.cpp|Desktop|A C and C++ diffusion runtime with quantized weights and multiple GPU backends. Its output is measured in images.
faster|faster-whisper|SYSTRAN/faster-whisper|CPU and GPU|Implements Whisper speech transcription using CTranslate2 with support for quantized execution.
`,
)

register(
  'Vibe-coded',
  `
inkling|Inkling Engine|ozzenerol/inkling-engine|Apple M3 Max|Experimental C++ and Metal implementation of Inkling 2 Mini. Its author identifies the engine, kernels and tests as vibe-coded.|The project reports cold-prompt measurements against MLX-VLM on one 48 GB laptop. Each point is a single run.
arcan|Arcan|Azcar15/Arcan|Radeon RX 7900 XT|Native HIP implementation of Inkling 2 Mini using a persistent decode kernel. The author describes human-guided vibe coding.|The project reports 186.2 tok/s for batch-one NVFP4-All decode without MTP, falling to 140.2 with Q4 cache at 64k context. No independent repeat here.
rustyllama|RustyLlama|VelocityLinux/RustyLlama|Desktop|Experimental Rust reimplementation of llama.cpp. The project labels itself heavily vibe-coded and documents incomplete features.|No comparable result in this collection.
poorman|PoorMansLlama|gazbg/poormansllama|Low-VRAM GPU|A self-described vibe-coded llama.cpp optimization for long prompts and limited VRAM, including GTX 1070 experiments.|The author reports 96 tok/s at about 100k prompt tokens on a Qwen 4 test. The compared runs use different generation lengths.
giga|GigaToken llama.cpp|chynggi/gigatoken-llama.cpp|CPU and GPU|An experimental llama.cpp fork integrating a SIMD BPE tokenizer. The repository description calls it vibe-coded.|Tokenizer throughput is a separate metric from model decode speed.
granite|granite.cpp|mseri/granite-speech-5.cpp|CPU and Metal|A largely vibe-coded C implementation of Granite Speech 5.0 with greedy CTC decoding.|A project example processes 11 seconds of audio in 0.62 seconds. Speech workloads are separate from text generation.
`,
)

register(
  'Local',
  `
rapidstudio|LM Studio|lmstudio-ai/mlx-engine|Desktop|Supports local models through different runtimes. The M2 Pro table uses its GGUF backend and the M5 Max study uses 4-bit weights. The linked project documents the MLX engine.
omlx|oMLX|jundot/omlx|Apple silicon|Serves MLX models with tiered caching that can retain prompt state on SSD.
vmetal|vLLM Metal|vllm-project/vllm-metal|Apple silicon|A platform plugin for vLLM that targets Macs with Apple silicon.
tqllm|tqllm|turbo-tan/tqllm|NVIDIA GPU|A C++ and CUDA implementation for Qwen with TurboQuant weight support. The azllm fork adapts its serving layer.
ggml|GGML|ggml-org/ggml|Cross-platform|Tensor operations, quantization and graph execution for projects such as llama.cpp and whisper.cpp.
`,
)
register(
  'Server',
  `
transformers|Transformers|huggingface/transformers|GPU and CPU|Model architectures, tokenizers and generation utilities. The RTX 3090 study uses a manual loop to measure prefill and decode separately.
scalellm|ScaleLLM|vectorch-ai/ScaleLLM|GPU servers|A C++ serving system with continuous batching, GPU memory management and a Python interface.
fastchat|FastChat|lm-sys/FastChat|Distributed|Uses a controller and workers to serve chat models through multiple backend implementations.
openllm|OpenLLM|bentoml/OpenLLM|GPU servers|Packages model servers with BentoML to run language models through a common API.
xinference|Xinference|xorbitsai/inference|Distributed|Lets a deployment choose among model backends for chat, embedding and other tasks.
`,
)
register(
  'Edge & web',
  `
litertlm|LiteRT-LM|google-ai-edge/LiteRT-LM|Mobile and desktop|On-device orchestration of language models on LiteRT, including token sampling and multimodal processing.
onnxmlir|ONNX-MLIR|onnx/onnx-mlir|Native CPU|Compiles ONNX models through MLIR into native code for use in an application.
tinygrad|tinygrad|tinygrad/tinygrad|Cross-platform|A small framework for tensor computation with its own kernel generation and execution system.
`,
)
register(
  'Research',
  `
nanochagg|nanochagg.ml|k-ye/nanochagg.ml|CPU and Metal|GGML rewrite of nanochat’s generation path. The author describes experimenting with AI agents and testing float32 on Metal.|On an M3 Max the author estimates roughly one third of the PyTorch implementation’s throughput. The README gives no absolute timing.
torchchat|torchchat|pytorch/torchchat|Desktop and mobile|PyTorch examples for running language models directly in Python and exporting them for native desktop and mobile deployment.
fastertransformer|FasterTransformer|NVIDIA/FasterTransformer|NVIDIA GPU|CUDA and C++ Transformer kernels with model and pipeline parallelism. An earlier NVIDIA implementation predating TensorRT-LLM.
`,
)
register(
  'Edge & web',
  `
coreml|Core ML Tools|apple/coremltools|Apple hardware|Converts and compresses models for the Core ML runtime, including weight palettization and quantization.
mediapipe|MediaPipe|google/mediapipe|Mobile and web|Composes device-side inference with pre- and postprocessing in task pipelines for vision, audio and language.
edge|LiteRT Torch|google-ai-edge/ai-edge-torch|Mobile|Converts PyTorch models into LiteRT programs for edge deployment.
`,
)
register(
  'Server',
  `
ascend|vLLM Ascend|vllm-project/vllm-ascend|Ascend NPU|An out-of-tree plugin connecting vLLM scheduling to Huawei Ascend NPU execution.
omni|vLLM Omni|vllm-project/vllm-omni|GPU servers|Extends vLLM with multistage execution for generative workloads involving audio, image and video.
optimum|Optimum Intel|huggingface/optimum-intel|Intel hardware|Integrates Hugging Face models with Intel optimization and inference tools including OpenVINO.
`,
)
register(
  'Local',
  `
onebit|1bit Engine|1bit-MONSTER/engine|AMD Strix Halo|Combines a Radeon 8060S execution path with an XDNA 2 NPU runtime and a llama.cpp fallback for GGUF.
`,
)
