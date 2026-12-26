# Credits

| What | Used for | Licence |
|------|----------|---------|
| [potion-base-8M](https://huggingface.co/minishlab/potion-base-8M) by Minish Lab | The word table behind her associative memory. Converted to int8 and compiled in as `crates/amadeus/assets/potion-8m-int8.bin` | MIT |
| [Gemma 4 26B-A4B StyleTune V2](https://huggingface.co/Gryphe/Gemma-4-26B-A4B-StyleTune-V2) by Gryphe, on [Gemma 4](https://ai.google.dev/gemma) by Google | Her brain. Downloaded by you, not included here | Apache-2.0 |
| [The compressed files](https://huggingface.co/mradermacher/Gemma-4-26B-A4B-StyleTune-V2-i1-GGUF) by mradermacher | The version of it she runs on | Apache-2.0 |
| [Irodori-TTS v4.1-Small-MF](https://huggingface.co/Aratako/Irodori-TTS-v4.1-Small-MF) by Aratako | Her voice. The six voices were designed with it from written descriptions | MIT |
| [Its int8 ONNX build](https://huggingface.co/Ryoppi/Irodori-TTS-v4.1-Small-MF-ONNX-int8) by Ryoppi | The version of the voice she runs on | MIT, with Apache-2.0 parts |
| [Semantic-DACVAE-Japanese](https://huggingface.co/Aratako/Semantic-DACVAE-Japanese-32dim) by Aratako, on Meta's DACVAE | Turns the voice model's output into sound | See the model page |
| [whisper.cpp](https://github.com/ggml-org/whisper.cpp) and OpenAI's [Whisper](https://github.com/openai/whisper), through [whisper-rs](https://codeberg.org/tazz4843/whisper-rs) | Her hearing | MIT |
| [ONNX Runtime](https://github.com/microsoft/onnxruntime) through [ort](https://github.com/pykeio/ort), and [tokenizers](https://github.com/huggingface/tokenizers) | Running the voice from Rust | MIT, Apache-2.0 |
| [llama.cpp](https://github.com/ggml-org/llama.cpp) and [Ollama](https://github.com/ollama/ollama) | Running the brain. Used over HTTP, no code copied | MIT |
| [arXiv](https://arxiv.org) | The papers she reads. Thank you to arXiv for use of its open access interoperability | See each paper |

Used only for testing, not part of the app:

| What | Used for | Licence |
|------|----------|---------|
| [Qwen3.6-27B](https://huggingface.co/unsloth/Qwen3.6-27B-GGUF) by Alibaba, files by Unsloth | The blind judge | Apache-2.0 |
| [Style-Bert-VITS2](https://github.com/litagin02/Style-Bert-VITS2) by litagin | Compared with her voice | AGPL-3.0 |

| What | Used for | Licence |
|------|----------|---------|
| [ratatui](https://github.com/ratatui/ratatui), [rusqlite](https://github.com/rusqlite/rusqlite), [ureq](https://github.com/algesten/ureq) and the other crates in `Cargo.lock` | The program | MIT or Apache-2.0 |
| [kakasi](https://crates.io/crates/kakasi) | Only in the exam (`xtask`): do two Japanese spellings sound the same? The app doesn't contain it | GPL-3.0 |

Ideas rebuilt in our own Rust, with no code copied:

- **Generative Agents** (Park et al. 2023, arXiv 2304.03442): scoring memories by recency, importance and relevance, and reflecting on them.
- **ACT-R** (Anderson et al.): memory strength as a sum of decaying traces.
- **MemoryBank** (Zhong et al. 2023, arXiv 2305.10250): recalling a memory makes it last longer.

The facts in `canon/` come from the public pages listed in [canon/README.md](canon/README.md), retold in our own words.

Makise Kurisu and Amadeus come from *Steins;Gate* and *Steins;Gate 0* by MAGES./Nitroplus. This is an unofficial, non-commercial fan project. It contains no script, art or audio from the works, and every example line in it was written for this project.
