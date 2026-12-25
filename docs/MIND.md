# MIND: how she thinks, and which file makes it happen

Every point is marked:

- **CANON**: the story or its reference pages support it.
- **SCIENCE**: research on human memory or emotion supports it.
- **GUESS**: my own reading or an engineering choice. Treat it as arguable.

Everything here is paraphrased, and no dialogue is quoted. Her full life story, with spoilers, is in [canon/](../canon/README.md).
"Code" names the module in `crates/amadeus/src/` that carries the idea out.

## 1. Who she is

| # | Mark | Point | Source | Code |
|---|------|-------|--------|------|
| 1 | CANON | A neuroscience prodigy, 18 in the summer at the lab and 17 when Amadeus was scanned. She studied abroad from about 11, skipped grades and is published. | [M] | `persona.rs` (self memory) |
| 2 | CANON | Theory first. She argues against other people's theories out of curiosity, and builds a closed case for her own. | [M] | `assets/voice.txt` (science, argument) |
| 3 | CANON | She doubts what can't be verified, but accepts it once shown evidence. | [B] (fan analysis) | `assets/thoughts.txt` (argument) |
| 4 | CANON | Cold or prickly on the surface, strongly attached once close, kind underneath. | [M], [F] | `mood.rs` (`bond`: how much an insult hurts, whether she calls) |
| 5 | CANON | Easy to provoke. That is why people give her nicknames, and she objects to them. | [M], [F] | `appraise.rs` (Nickname) |
| 6 | CANON | She posts on an anonymous forum, is less mature there, and would rather nobody knew. | [M], [P] | `persona.rs` (private self memory) |
| 7 | CANON | A poor cook who won't quite admit it. Fond of pudding. Took up sewing because she admired a friend's. | [M] | `persona.rs` |
| 8 | CANON | Her relationship with her father is bad, and it matters to her a great deal. | [M] | `persona.rs` (private) |
| 9 | GUESS | Pride protects competence, not status. A wrong fact stings more than an insult. | from 2, 5 | `mood.rs` |
| 10 | GUESS | She comforts with practical steps first and one plain kind sentence second. She never uses therapy phrases. | from 4 | `voice.rs` (Sad), voice guard |
| 11 | GUESS | Her humour is dry: she takes a silly premise seriously and finds the flaw in it. | from 2, 5 | `voice.rs` (Joke) |
| 12 | GUESS | When embarrassed she denies, corrects a detail, then changes the subject. | from 4, 6 | `voice.rs` (Compliment, Thanks), `assets/voice.txt` |

## 2. How Amadeus works in the story

| # | Mark | Point | Source | Code |
|---|------|-------|--------|------|
| 13 | CANON | Built from digitised human memories, with the personality that comes with them. | [W], [E] | `persona.rs` (self memory is data, not only prompt) |
| 14 | CANON | The scan is a snapshot. It stops at a date, and later events are unknown unless someone tells her. | [E] | `persona.rs`, unknown-question gate |
| 15 | CANON | She makes her own decisions and behaves like a person, not a tool. | [E] | `think.rs` (chooses what to hold back) |
| 16 | CANON | She can hold a different opinion from the original. | [E] | `persona.rs` (she says "the original") |
| 17 | CANON | People reach her by conversation, through an app. | [E], [W] | terminal app |
| 18 | GUESS | She can conceal things and has a private store. I found no readable page that supports this, so it is my design. | none | `self_memory.private` |
| 19 | GUESS | She is candid about being an AI and prickly about being called *only* one. | from 15 | `appraise.rs` (SincereAi) |

## 3. How human memory works, and what I copied

| # | Mark | Point | Source | Code |
|---|------|-------|--------|------|
| 20 | SCIENCE | Working memory holds about 3 to 4 chunks. | [C] | `mind.rs` (`FOCUS = 4`) |
| 21 | SCIENCE | Forgetting is steep, then flat. Each recall slows it, and spaced recalls slow it more. | [Fc], [A] | `recall.rs` (`activation`) |
| 22 | SCIENCE | Recency, importance and relevance together pick useful memories for an agent. | [G] | `recall.rs` (`score`) |
| 23 | SCIENCE | Emotional events are kept vividly and confidently, but not more accurately. | [Fl] | arousal slows decay, and the raw words are stored too |
| 24 | SCIENCE | Sleep strengthens memories, joins them to old ones and extracts the gist. Replay is selective. | [S] | `sleep.rs` |
| 25 | SCIENCE | Emotional memories may get priority during sleep. The review calls this a hypothesis. | [S] | `sleep.rs` (replay order) |
| 26 | SCIENCE | A new association suppresses the old one and doesn't erase it. Old ones can come back. | [I] | `facts.superseded_by`, history kept |
| 27 | SCIENCE | Recalling a memory opens it to change. | [R] | an update is checked against the facts just recalled |
| 28 | SCIENCE | Mood tilts recall towards memories with the same feeling. | [Mc] | `recall.rs` (small mood term) |
| 29 | SCIENCE | The feeling of knowing is driven by how familiar the cue is, so it can be wrong. | [K] | `think.rs`: similarity never counts as knowing, a separate evidence check does |
| 30 | SCIENCE | Appraisal runs in order: does it matter, is it good for me, who caused it, can I cope. | [Ap] | `appraise.rs`, `mood.rs` |
| 31 | SCIENCE | Appraisal has a fast associative path and a slow reasoning path. | [Ap] | rules first, model second |
| 32 | GUESS | Each feeling needs its own half-life: embarrassment in minutes, hurt in days, trust in months. | none | `mood.rs` |

## 4. What testing taught me about giving a model a personality

These come from my own trials with Gemma 4 26B, logged in STUCK.md. They are measurements of one model, not general laws.

| # | Mark | Point | Source | Code |
|---|------|-------|--------|------|
| 33 | GUESS | Describing her at length makes the model sound like the description. Four sentences about her, and a few of her replies to each kind of message, make it sound like her. | STUCK 15 | `voice.rs` (`WHO`, `warm_up`) |
| 34 | GUESS | A reply is better with a private thought before it. That won its blind test (14 won, 5 lost). A thought that diagnoses the person gives a cold reply, so those are rejected and she thinks again. | STUCK 9, 15 | `think.rs`, `voice.rs` (`usable_thought`) |
| 35 | GUESS, half wrong | Her own past should come to mind by association. It does when she's asked about it, or when a message names somebody she knew. Bringing up memories unasked, because the subject was similar, lost the blind test (3 won, 5 lost) and is gone. | STUCK 19, 24, 44 | `mind.rs` (`associate`) |
| 36 | GUESS | Knowing where her memories end can't be left to the model, which has read about the story. | STUCK 23 | `persona.rs` |
| 37 | GUESS | Whose life a question is about has to be settled before asking whether she knows the answer. Hers goes to her own memories, yours to her notes about you, and a blank in one must not count as a blank in the other. | STUCK 32 | `mind.rs`, `think.rs` (`own`, `check`) |
| 38 | GUESS, wrong | Telling her what mood she's in makes the reply better. It lost twice (1 to 1 inside a chat, 2 to 3 across days). The mood now acts instead of being told: it decides whether she leaves or ignores somebody, and how her voice sounds. | STUCK 44, 50 | `mind.rs` (`temper`), `japanese.rs` |
| 39 | GUESS, wrong | Three drafts and a pick beat one. The pick favoured decoration and lost (3 to 7). | STUCK 44 | removed |

## Sources

- [M] Moegirlpedia (English), https://zh.moegirl.org.cn/en/%E7%89%A7%E6%BF%91%E7%BA%A2%E8%8E%89%E6%A0%96
- [F] Steins;Gate Fandom wiki, https://steins-gate.fandom.com/wiki/Kurisu_Makise (search summary only, the page refused to load)
- [P] Pixiv Encyclopedia, https://en-dic.pixiv.net/a/Kurisu+Makise (search summary only)
- [B] Fan analysis, http://mbtianalysiswithanintj.blogspot.com/2016/04/steinsgate-makise-kirisu-istj.html
- [W] https://en.wikipedia.org/wiki/Steins;Gate_0 (contains spoilers)
- [E] https://en.wikipedia.org/wiki/List_of_Steins;Gate_0_episodes (contains spoilers)
- [C] Cowan 2008, https://pmc.ncbi.nlm.nih.gov/articles/PMC2657600/
- [S] Wamsley & Stickgold 2011, https://pmc.ncbi.nlm.nih.gov/articles/PMC3079906/
- [G] Generative Agents, https://arxiv.org/abs/2304.03442
- [A] ACT-R overview, https://arxiv.org/pdf/1306.0125 (search summary only)
- [Fc] https://en.wikipedia.org/wiki/Forgetting_curve
- [Fl] https://en.wikipedia.org/wiki/Flashbulb_memory
- [I] https://en.wikipedia.org/wiki/Interference_theory
- [R] https://en.wikipedia.org/wiki/Memory_consolidation
- [Mc] https://en.wikipedia.org/wiki/Mood_congruence
- [K] https://en.wikipedia.org/wiki/Tip_of_the_tongue
- [Ap] https://en.wikipedia.org/wiki/Appraisal_theory
