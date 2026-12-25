# Amadeus

Makise Kurisu, in your terminal: proud, dry, quick to argue, and kinder than she'll admit. She runs on your own computer, for free, and she remembers you.

She isn't your assistant, your friend or your girlfriend. She's a digital copy of Kurisu, she knows it, and if you sincerely ask, she'll tell you. She starts out knowing nothing about you, and what she thinks of you is up to you.

She's still being built. [PROGRESS.md](PROGRESS.md) says what works and what doesn't yet.

## Install on CachyOS

```bash
sudo pacman -S --needed git rust llama-cpp ggml-cuda
git clone -b claude/eager-cray-o9xxh8 https://github.com/snietsk6205/Kurisu-mind
cargo install --path Kurisu-mind/crates/amadeus
~/.cargo/bin/amadeus
```

The last line starts her. The first time, it also downloads her model (14.3 GB). If the download stops, run `~/.cargo/bin/amadeus setup` to carry on where it left off. The `-b` part is needed until this branch is merged into `main`.

`ggml-cuda` is for NVIDIA cards and is a big download itself. `ggml-vulkan` is smaller and works on most cards. Without either, she runs on the processor alone, slowly.

## Talking to her

Type and press Enter. She stores what you tell her as soon as you say it, so you can close the window whenever you like.

| Command | What it does |
|---------|--------------|
| `/mind` or Tab | Watch her think: mood, what she remembers, what she won't say |
| `/facts` | What she knows about you, with the old versions |
| `/sleep` | Sort today's chat into long-term memory. She also does this on the first start of a new day |
| `/name Sam` | What she should call you |
| `/quit` | Leave |

Outside the app: `amadeus doctor` checks that everything works and measures speed, `amadeus facts` prints what she knows, and `amadeus sleep` does the same as `/sleep`.

## Changing the model

Amadeus starts the model server by itself and stops it when you quit. To change the model, edit `name` in `~/.config/amadeus/config.toml`.

| Model | Size | When |
|-------|------|------|
| Gemma 4 26B-A4B StyleTune V2, IQ4_XS (default) | 14.3 GB | The one she's tested with. Needs about 17 GB free across RAM and graphics memory |
| The same model, Q4_K_M | 17.2 GB | A little sharper, if you have the memory to spare. Untested |

Replies too slow? Set `drafts = 1` in the same file. She normally writes three replies and sends the best one, so this makes her faster and a bit less like herself.

Ollama can be used instead. The lines for it are at the bottom of the settings file. She hasn't been tested with it yet.

## How her mind works

Each message goes through these steps:

1. **It's saved** before anything else happens.
2. **She remembers.** Memories are found by meaning and by shared words. Important, emotional and often-recalled ones stay strong, and trivia fades.
3. **She reacts.** She works out what kind of message it is, what she feels, what she really thinks and what she won't say.
4. **She checks herself.** If you ask about your own life, a separate step looks for the answer in her notes. If it isn't there, she says so.
5. **She answers.** She writes three replies and sends the one that sounds most like her. Every sentence is checked before you see it: no assistant talk, no invented memories, no wrong sums. Rust does the arithmetic, not the model.
6. **She learns.** New facts are filed. A changed fact replaces the old one, and the old one is kept with its date.

Her mood is saved, so a bad argument still shows tomorrow. The research behind all this is in [docs/MIND.md](docs/MIND.md).

Her memory is one file, `~/.local/share/amadeus/memory.db`. Copy it to back her up, delete it to start again. Nothing leaves your computer.

## For developers

```bash
cargo xtask verify            # the whole exam, against your configured model
cargo xtask verify code       # only build, tests, format and clippy
cargo xtask talk messages.txt # one message per line, to a fresh mind
```

`verify` uses a real model and takes a while. It never touches your own memory file.

See [PROGRESS.md](PROGRESS.md) for what works, [STUCK.md](STUCK.md) for what didn't, and [CREDITS.md](CREDITS.md) for thanks. This is an unofficial fan project with no script, art or audio from the original works.
