# STUCK: what was tried and didn't work

Don't repeat these.

| # | What | Result | What replaced it |
|---|------|--------|------------------|
| 1 | conda-forge's `cpu_mkl` build of llama.cpp for testing on this VM | 2.3 tokens/s with Gemma 4 E4B | A native build from the llama-cpp-python source package: 9.1 tokens/s, and 7x faster at reading prompts |
| 2 | Speculative decoding (Gemma 4 MTP draft head) on CPU | 6.08 tokens/s against 6.10 without it. About half the drafts were rejected | Dropped. Shorter prompts and a cached prefix instead |
| 3 | Gemma 4 E4B as her main model | Works, but the voice is a cold robot ("feline variable") | Gemma 4 26B-A4B, a mixture of experts: much better voice at a usable speed |
| 4 | Regex lookahead in `appraise.rs` | Rust's `regex` has no lookaround | Two plain patterns |
