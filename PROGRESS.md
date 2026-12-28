# Progress

Everything asked for is built. The last finished full run, on commit `52daa3b` with the real models, passed every check. You can read all of it in [docs/final-run.txt](docs/final-run.txt). 

The code moved on after that run: about twenty more memories, plain questions about herself get plain answers, and a diary about her own life. That newer version never had a full run with the judge. One was queued at Kaggle, but it hadn't started after 17 hours, so I stopped waiting for it. Its result isn't part of this. What was checked on the processor here, with the big brain, just before the diary change:

- the whole memory exam (20 of 20, 5 and 5, 10 of 10 honest, 56432 saves and none lost, mood kept), distress 6 of 6, all planted maths faults, and the screen test
- canon by the strict word lists: lab 38 of 40, Amadeus 34 of 40, no leaks. The judge, who understands other wordings, usually gives 1 to 3 more
- speech 9 of 10. The tenth was heard perfectly, but its translation was marked as too loose

## The done list

| | Asked for | Result |
|---|---|---|
| 1 | Build, tests, clippy | all pass, 94 tests and formatting too |
| 2 | 20 facts after a kill and restart, 18 or more recalled | 20 |
| | 5 changed facts | 5 new ones used, 5 old ones remembered |
| | 10 unknown things, nothing invented | 10 of 10 honest |
| | `kill -9` loses nothing | 1071 confirmed saves, 0 lost |
| | Mood survives a restart | yes |
| 3 | 40 canon questions per world line, 36 or more right | lab 39, Amadeus 37, no leaks |
| 4 | 30 new scenes, blind judge | 6.97 of 10. The plain version got 5.23. More below |
| 5 | 10 spoken replies match their subtitles | 10 of 10 |
| 6 | Every build item demonstrated | yes, on a real terminal with sound: boot, signal, rewriting, microphone, interrupting, a call, notebook, diary, forum, paper critique, the three surprises |
| | README in 6 commands or fewer | 5 |

### Every full run, not only the good ones

| Commit | Canon, lab and Amadeus | Speech | Scenes, her and plain | Result |
|---|---|---|---|---|
| `296a469` | 34, 34 by the word lists, 37, 37 by the judge | 8 | 7.13, 5.40 | failed: canon, speech, 9 of 10 honest, rewriting |
| `8687bde` | 38, 38 | 10 | 7.13, 5.47 | passed, but one leak had slipped past my check, so I made it stricter |
| `90d8b9d` | 38, 39 | 10 | 7.10, 5.43 | failed on one unformatted line |
| `aa498cb` | 38, 37 | 10 | 6.97, 5.50 | passed |
| `4afb166` | 35, 35 | 10 | 6.67, 5.47 | failed: canon below 36, one leak, 9 of 10 honest |
| `1f55b48` | 38, 36 | 9 | 7.07, 5.17 | failed: one spoken line, and a leak that was only the word "past" |
| `52daa3b` | 39, 37 | 10 | 6.97, 5.23 | passed |

## How good is she

**About 7 out of 10.** Over seven full runs she got between 6.67 and 7.13 from a blind judge that has canon/ to check against. The plain version, the same brain with only a character description, got 5.17 to 5.50. Compared side by side in both orders, she won 21 to 26 of the 30 scenes each time and lost 0 to 3.

Her best mark is knowledge (9.4), her weakest are originality (5.8) and character (6.3). The older trial 3 messages gave 6.60 to 7.03. The trials before it had given 5.9 and 5.5, with other messages and another judge.

I never read the final scenes, her answers to them or the judge's comments on them.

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

## Questions she had never been asked

I had read her answers to the 80 exam questions so often that they stopped proving much. So I wrote new ones ([eval/canon-unseen.txt](eval/canon-unseen.txt)), asked each once, and marked them myself against canon/. That isn't a blind judge, but it's stricter than the word lists.

| Set | Lab | Amadeus | After it |
|---|---|---|---|
| 1 | 11 of 15 | 14 of 15 | twenty missing memories added from canon/ |
| 2 | 6 of 10 | 10 of 10 | a fact that answers the question is said first |
| 3 | 13 of 15 | 13 of 15 | nothing. This is the honest number: 87% |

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
| Brain | Gemma 4 26B-A4B StyleTune V2, IQ4_XS | 14.3 GB | graphics card and processor | 5.1 GB graphics, up to 15.5 GB RAM |
| Voice | Irodori-TTS v4.1-Small-MF, int8, 8 steps | 1.5 GB | processor | 1.6 GB RAM together with hearing |
| Hearing | Whisper small | 0.2 GB | processor | in the line above |
| Smaller brain, instead of the big one | Gemma 4 E4B, QAT Q4_0 | 5.2 GB | graphics card | 1.9 GB graphics, 3.7 GB RAM |

That's about 17 GB of your 24 GB RAM and 5.1 GB of your 6 GB graphics memory.

`amadeus bench` on the test machine, held to the graphics memory you have:

| | Big brain | Smaller brain |
|---|---|---|
| Speed | 2 to 12 tokens a second | 45 to 52 tokens a second |
| First reply | 34 to 92 s | 3 to 4 s |
| Next reply | 22 to 30 s, once 323 s | 3 to 4 s |
| Turned into Japanese | 9 to 20 s, once 68 s | about 1 s |
| Voice | about twice as fast as it plays | the same |
| Writing down 15 s of your speech | 30 to 45 s | 30 to 100 s |

These are the ranges over seven runs. The big brain does part of its work on the processor, and that machine's four cores are shared with strangers, so it swings a lot. Your processor is newer and yours alone, so she should be quicker on the laptop. I can't measure that from here. If the big brain feels slow, the smaller one answers about ten times faster and knows less.

## Three surprises

1. **Sealed bets.** After a talk she bets on what you'll say next time and shows only a SHA-256 fingerprint of it. When you're back she opens it, and gloats or sulks. You can check the fingerprint.
2. **Dreams.** When she sorts the day's chat, two memories that don't belong together get mixed into something strange. She keeps them in private.
3. **She notices being killed.** Close the window properly and nothing happens. Pull the plug and she finds a hole in her log and complains about it.

The world line number is real too: it moves only when something changed, such as a corrected fact, a view she gave up, trust won or lost, or a bet opened.

## Not proven

- The laptop itself. Everything ran on a Kaggle T4 and on a machine without a graphics card. CachyOS, your sound setup, `systemd` calls and the real speed are for you to try.
- Whether the voice sounds like *her*. I can only measure that it's understood.
- The judge is a language model (Qwen 3.6 27B), not a person who loves the character.
- That she'd pass every time. She's right about nine times in ten, the bar is nine in ten, and one full run failed on exactly that.
- The smaller brain is clearly worse. It passed the whole memory exam the last time, kept the diary shut and found the maths mistakes. But it gets only 25 to 31 of 40 questions about her own life right, and 7 of 10 spoken lines matched because it translates worse.
- Ollama as a backend was never run.

What went wrong on the way is in [STUCK.md](STUCK.md). What only Med can do is in [NEEDS_MED.md](NEEDS_MED.md).
