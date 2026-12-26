# Progress

@STATE@

## The done list

@TABLE@

## How good is she

@SCORES@

Practice rounds, on 30 other scenes, with the same judge:

| Round | Her | Plain | What changed before it |
|---|---|---|---|
| 1 | 6.70 | 5.57 | first full version |
| 2 | 7.30 | 5.47 | leftovers of assistant talk removed, stock phrases banned |
| 3 | 7.23 | not played | memories by subject, her own thought in a draft |
| 4 | 6.90 | 5.63 | three drafts and unasked memories removed. The thought was lost by accident |
| 5 | 6.97 | not played | names from her life are always known, the thought is back |
| 6 | 6.83 | not played | a new rule: admit what you don't know. It also fired on questions of taste |

One round moves by about 0.25 by chance, so rounds 2 to 5 are level. Round 5 against round 3 directly: 7 won, 6 lost, 17 undecided. Round 6 was a step back: against round 5 it won 4, lost 12, and 14 were undecided. That was the last of the six rounds allowed. The rule that caused it now leaves questions of taste alone. What changed after that were faults found by the exam, not tuning on scenes.

## Which layers earned their place

Each was judged blind, in both orders, against the same app without it. The rule was fixed first: more wins than losses, or it goes.

| Layer | Won | Lost | Undecided | Result |
|---|---|---|---|---|
| A private thought before the reply | 14 | 5 | 27 | kept |
| Memories of her own that come up unasked | 3 | 5 | 8 | removed. She still recalls when asked, or when a name comes up |
| Being told her mood | 3 | 4 | 25 | removed from her replies. It still decides whether she leaves, ignores you, and how she sounds |
| Three drafts, best one sent | 3 | 7 | 6 | removed |

An earlier test of the first full version, on the practice scenes, had no layer winning on its own (association 8 to 10, mood 4 to 7, thinking 6 to 9, drafts 5 to 7). That's why I rebuilt the thought and tested it again. The table shows the tests on the rebuilt version.

## On your laptop

One setup, with brain and voice at the same time:

| Part | Model | Download | Runs on | Memory |
|---|---|---|---|---|
| Brain | Gemma 4 26B-A4B StyleTune V2, IQ4_XS | 14.3 GB | graphics card and processor | @VRAM@ graphics, 15.3 GB RAM |
| Voice | Irodori-TTS v4.1-Small-MF, int8 | 1.5 GB | processor | 1.6 GB RAM together with hearing |
| Hearing | Whisper small | 0.2 GB | processor | in the line above |
| Smaller brain, instead of the big one | Gemma 4 E4B, QAT Q4_0 | 5.2 GB | graphics card | 1.9 GB graphics, 3.7 GB RAM |

That's about 17 GB of your 24 GB RAM and @VRAM@ of your 6 GB graphics memory.

`amadeus bench` on the test machine, held to the graphics memory you have:

@BENCH@

Your processor is newer and its memory faster than that machine's four shared cores, so she should be quicker on the laptop. I can't measure that from here.

## Three surprises

1. **Sealed bets.** After a talk she bets on what you'll say next time and shows only a SHA-256 fingerprint of it. When you're back she opens it, and gloats or sulks. You can check the fingerprint.
2. **Dreams.** When she sorts the day's chat, two memories that don't belong together get mixed into something strange. She keeps them in private.
3. **She notices being killed.** Close the window properly and nothing happens. Pull the plug and she finds a hole in her log and complains about it.

The world line number is real too: it moves only when something changed, such as a corrected fact, a view she gave up, trust won or lost, or a bet opened.

## Not proven

- The laptop itself. Everything ran on a Kaggle T4 and on a machine without a graphics card. CachyOS, your sound setup, `systemd` calls and the real speed are for you to try.
- Whether the voice sounds like *her*. I can only measure that it's understood.
- The judge is a language model (Qwen 3.6 27B), not a person who loves the character.
- The smaller brain is clearly worse. It passes the memory exam, but gets about 30 of 40 questions about her own life right.
- Ollama as a backend was never run.

What went wrong on the way is in [STUCK.md](STUCK.md). What only Med can do is in [NEEDS_MED.md](NEEDS_MED.md).
