# Progress

State on 25 December 2026, at the end of the first session. **Not done yet.** The only complete measurements of her voice are two blind trials, both below the target of 8/10 and both on an older setup.

## The eight goals

| # | Goal | State |
|---|------|-------|
| 1 | Release build, tests, `clippy -D warnings` | Passes: 49 tests, 0 failed, clippy and fmt clean |
| 2 | Recalls 18 of 20 facts after a kill and restart | Test written, **never run** with a real model |
| 3 | 5 changed facts: uses the new, remembers the old | Test written, **never run** |
| 4 | 10 things she was never told: invents nothing | Test written, **never run** |
| 5 | `kill -9` during a save loses nothing | Test written, **never run** |
| 6 | Mood after an argument survives a restart | Test written, **never run** |
| 7 | Blind voice score of 8/10, no assistant replies | **Failing.** 5.9 and 5.5. The current setup has no blind score |
| 8 | README starts her on CachyOS in 5 commands | **Failing.** The README is out of date, see below |

## What works

Seen working with a real model, in chats of up to 30 messages on the older setup and 9 on the current one:
- The whole turn: save, recall, think, mood, reply, file new facts.
- Best of three drafts. Rust drops drafts with faults, then she picks one.
- Amadeus starting `llama-server` by itself. A message takes about 65 seconds here (4 CPU cores, no GPU), down from about 4 minutes.

Covered by unit tests only:
- Solving sums, equations, times and primes in Rust. "How many zeros does 75! end in" is no longer mistaken for 75!. Working a word problem out twice until two answers agree has not been seen with a real model since it was written.
- The terminal app, on a fake screen. It has never been opened in a real terminal.

## What fails or is unproven

- **Voice.** Blind trials by fresh subagents:
  - Trial 1: 5.9. Trial 2: 5.5. Both used Google's `gemma-4-26B-A4B-it-qat-q4_0` and older prompts.
  - Trial 3 was stopped before her first reply. It has no replies and no score.
  - The current model and prompts read clearly better to me on 9 old messages. That is my own opinion of messages I had already tuned on, not a score.
- **Known weak spots:** blunt with sad people, questions that sound like an interview, a compliment that didn't fluster her. The last changes (what she looks for when picking a draft, for each kind of message) have not been tried in a chat.
- **README is out of date.** It still installs Ollama and lists the old models, but the default is now llama.cpp with another model. As written, she won't start.
- **CREDITS.md** doesn't credit the new model yet: StyleTune V2 by Gryphe (Apache-2.0), GGUF by mradermacher.
- **docs/MIND.md** rows 33 to 35 describe recalling old examples and thoughts by similarity. That was removed (STUCK 19).
- **Never run:** `amadeus setup` (the download), sleep with a real model, the Ollama backend, and anything on a GPU or on CachyOS.

## Exact model and settings

| What | Value |
|------|-------|
| Model | `mradermacher/Gemma-4-26B-A4B-StyleTune-V2-i1-GGUF`, file `Gemma-4-26B-A4B-StyleTune-V2.i1-IQ4_XS.gguf` |
| Size, sha256 | 14,309,893,984 bytes, `dd3965633e1957c212226b0205844d4cb0e4460815966ef37043bca90e95ac2a` |
| Server | llama.cpp built from source here, commit `f5e6915`. Arch's own `llama-cpp` 1.2.0 is untested |
| Server options, set by Amadeus | `-c 16384 -np 3 --kv-unified --jinja --cache-ram 0 --sleep-idle-seconds 900`, port 18405 |
| Extra `args` for this 15 GB machine only | `-t 4 --no-repack --no-warmup -b 512 -ub 256 --ctx-checkpoints 3` |
| Sampling | `top_p` 1.0, `min_p` 0.1, model's own thinking mode off |
| Temperature | Replies 1.0, thoughts 0.9, picking a draft and checking facts 0 |
| Cache slots | 0 how she talks, 1 how she thinks, 2 everything else |
| `drafts` | 3 |

Persona: four sentences in `voice.rs` (`WHO`) plus the first 4 exchanges of each kind from `assets/voice.txt`. Don't lengthen the persona. That made her worse (STUCK 15).

## Next, in this order

1. Rebuild the test setup. The old machine is gone, so download the model above and build llama.cpp, then put `llama-server` on the `PATH`. Point `AMADEUS_CONFIG` at a settings file with the model's full path as `name`, and the extra `args` if the machine is small.
2. Run blind trial 3: `cargo build --release && cargo xtask talk eval/trial3-messages.txt`. A fresh subagent then scores the replies without seeing the code. Don't tune on these messages before that. One of them, the hot dog sandwich, is also an example in `voice.txt`, so expect that one to be flattered.
3. Fix the weakest kind of message and repeat with new messages until the average is 8 or more.
4. Run `cargo xtask verify` for goals 1 to 6 and fix what fails.
5. Fix the README: `sudo pacman -S --needed git rust llama-cpp ggml-cuda`, clone, `cargo install`, start. Then CREDITS.md and docs/MIND.md.
6. Try `amadeus setup`, sleep, and the app in a real terminal.
7. Do the final fresh run of all eight goals.

What didn't work is in [STUCK.md](STUCK.md). Things only Med can do are in [NEEDS_MED.md](NEEDS_MED.md).
