# Amadeus

Makise Kurisu, in your terminal: proud, dry, quick to argue, and kinder than she'll admit. She runs on your own computer, for free. She speaks Japanese, and what you read is the subtitle.

She isn't your assistant, your friend or your girlfriend. She's a digital copy of Kurisu, she knows it, and she has opinions about it. She starts out knowing nothing about you. She can be busy, bored or annoyed, end a conversation, or not answer at all.

[PROGRESS.md](PROGRESS.md) says what has been tested and what hasn't.

## Install on CachyOS

```bash
sudo pacman -S --needed git rust cmake clang llama-cpp ggml-cuda poppler libpulse libnotify
```

```bash
git clone -b claude/optimistic-maxwell-hw213b https://github.com/snietsk6205/Kurisu-mind
```

```bash
cargo install --path Kurisu-mind/crates/amadeus
```

```bash
~/.cargo/bin/amadeus setup
```

```bash
~/.cargo/bin/amadeus
```

`setup` downloads her brain (14.3 GB), her voice (1.5 GB) and her hearing (0.2 GB). If it stops, run it again and it carries on. The `-b` part is needed until this branch is merged into `main`.

`ggml-cuda` is for NVIDIA cards and is a big download itself. `ggml-vulkan` is smaller and works on most cards.

## Which Kurisu

The first start asks which world line you're connecting to. Each has its own memories, and they never mix.

- **The lab.** She lived the summer at the Future Gadget Lab and knows Okabe and the others.
- **Amadeus.** Her memories end with her backup in March 2010. Names from after that mean nothing to her.

## Talking to her

Type and press Enter. What you say is saved before she reads it, so you can close the window whenever you like.

| Key or command | What it does |
|---------|--------------|
| F2 | Talk to her by microphone. Press it again when you've finished |
| Esc | Stop her in the middle of a sentence. She notices |
| `/mind` or Tab | Watch her think: mood, what she remembers, what she won't say |
| `/read file.pdf` | Hand her a paper or a proof. She won't be gentle |
| `/notebook` | Her lab notebook |
| `/diary` | Try it |
| `/facts` | What she knows about you, with the old versions |
| `/voice off` | No sound. `/voice on` brings it back |
| `/sleep` | Sort today's chat into long-term memory. She also does this on the first start of a new day |
| `/name Sam` | What she should call you |
| `/quit` | Leave |

Time passes while she's closed. She may have read a paper, written in her notebook or changed her mind. She sometimes calls, with a desktop notification. `amadeus calls off` stops that.

Outside the app, `amadeus doctor` checks that everything works and `amadeus bench` measures speed and memory.

## Settings

They're in `~/.config/amadeus/config.toml`, with an explanation next to each one. Voices to choose from are in [voices/](voices/README.md).

Replies too slow? Set `drafts = 1`. She normally writes three replies and sends the best one.

Still too slow, or not enough memory? The settings file also lists a smaller brain (5.2 GB). Take the `#` off its line, put one in front of the big one and run `amadeus setup` again.

Her memories are in `~/.local/share/amadeus/`, one file per world line. Copy them to back her up, delete one to start that world line again. The only things she fetches from the internet are her models and the titles and summaries of new papers. Nothing you say leaves your computer.

## How her mind works

1. **Your message is saved** before anything else happens.
2. **She remembers.** Memories of you and of her own past are found by meaning. Important, emotional and often-recalled ones stay strong, and trivia fades.
3. **She reacts:** what she feels, what she really thinks and what she won't say.
4. **She checks herself.** If you ask about your own life, a separate step looks for the answer in her notes. If it isn't there, she says so.
5. **She answers.** She writes three replies and sends the one that sounds most like her. Every sentence is checked first: no assistant talk, no invented memories, nothing from outside her world line, no wrong sums. Rust does the arithmetic, not the model.
6. **She learns.** New facts are filed. A changed fact replaces the old one, and the old one is kept with its date.

The research behind this is in [docs/MIND.md](docs/MIND.md), and what she knows of her own life is in [canon/](canon/README.md). Both contain spoilers for everything.

## For developers

```bash
cargo xtask verify
```

That's the whole exam, against your configured model. It takes a while and never touches your own memory files. `cargo xtask` alone lists the single tests, the scene test and the blind judge.

See [STUCK.md](STUCK.md) for what didn't work and [CREDITS.md](CREDITS.md) for thanks. This is an unofficial fan project with no script, art or audio from the original works.
