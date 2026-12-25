# Credits

| What | Used for | Licence |
|------|----------|---------|
| [potion-base-8M](https://huggingface.co/minishlab/potion-base-8M) by Minish Lab | The word table behind her associative memory. Converted to int8 and compiled in as `crates/amadeus/assets/potion-8m-int8.bin` | MIT |
| [Gemma 4](https://ai.google.dev/gemma) by Google | The language model. Downloaded by you, not included here | See the model page |
| [Google's Gemma 4 26B-A4B QAT GGUF](https://huggingface.co/google/gemma-4-26B-A4B-it-qat-q4_0-gguf) | The compressed file she is tested with | See the model page |
| [llama.cpp](https://github.com/ggml-org/llama.cpp) and [Ollama](https://github.com/ollama/ollama) | Running the model. Used over HTTP, no code copied | MIT |
| [ratatui](https://github.com/ratatui/ratatui), [rusqlite](https://github.com/rusqlite/rusqlite), [ureq](https://github.com/algesten/ureq) and the other crates in `Cargo.lock` | The program | MIT or Apache-2.0 |

Ideas rebuilt in our own Rust, with no code copied:

- **Generative Agents** (Park et al. 2023, arXiv 2304.03442): scoring memories by recency, importance and relevance, and reflecting on them.
- **ACT-R** (Anderson et al.): memory strength as a sum of decaying traces.
- **MemoryBank** (Zhong et al. 2023, arXiv 2305.10250): recalling a memory makes it last longer.

Makise Kurisu and Amadeus come from *Steins;Gate* and *Steins;Gate 0* by MAGES./Nitroplus. This is an unofficial, non-commercial fan project. It contains no script, art or audio from the works, and every example line in it was written for this project.
