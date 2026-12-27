# STUCK: what was tried and didn't work

Don't repeat these.

| # | What | Result | What replaced it |
|---|------|--------|------------------|
| 1 | conda-forge's `cpu_mkl` build of llama.cpp for testing on this VM | 2.3 tokens/s with Gemma 4 E4B | A native build from the llama-cpp-python source package: 9.1 tokens/s, and 7x faster at reading prompts |
| 2 | Speculative decoding (Gemma 4 MTP draft head) on CPU | 6.08 tokens/s against 6.10 without it. About half the drafts were rejected | Dropped. Shorter prompts and a cached prefix instead |
| 3 | Gemma 4 E4B as her main model | Works, but the voice is a cold robot ("feline variable") | Gemma 4 26B-A4B, a mixture of experts: much better voice at a usable speed |
| 4 | Regex lookahead in `appraise.rs` | Rust's `regex` has no lookaround | Two plain patterns |
| 5 | llama-server with default prompt caching next to an 11 GB model on 16 GB of RAM | Killed by the kernel: it keeps up to 8 GB of old prompts | `--cache-ram 256 --ctx-checkpoints 4` |
| 6 | Style examples inside her private notes | She copied them, or leaked the notes | Examples became chat turns before the real chat, plus a `[SPEAK]` signal to match `[THINK]` |
| 7 | One "point" per thought | The first idea is the dullest one, or a stage direction like "acknowledge it" | Three angles and a choice between them |
| 8 | A page of private notes (mood, feeling, direction, point, rules) before each reply | Her worst voice. The same model with no notes was much funnier | Notes cut to a memory, a strong mood and one honest thought |
| 9 | Thoughts as a JSON form | Filling in a form puts the model in analyst mode: "operant conditioning", "coping mechanism" | Plain muttered lines, taught by example turns |
| 10 | Gemma 4 12B as the main model | Slower than the 26B mixture on CPU, and stiffer | Kept as an option for smaller machines |
| 11 | Gemma 4 26B Q4 with llama.cpp's fast CPU layout on 16 GB of RAM | Killed: it needs a second copy in RAM | `--no-repack`, memory-mapped: fits, 5.6 tokens/s |
| 12 | A chat window that drops one old message every turn | The server re-read about 4,800 tokens per call, several minutes on this CPU | The window moves in blocks of 16 messages |
| 13 | "She has hung" (twice) | She hadn't. `ps` elapsed time showed she was working at about 90 s per message, and my waits were shorter than they looked | Check the process and the database before killing anything |

## 14. Raw chat-log continuation instead of chat turns
Idea: base-style text ("Friend: ... Kurisu: ...") should copy a voice more closely than instructions. With Gemma's instruction-tuned file it falls apart into loops ("de-escalate-de-escalate", "I's't's't"). Don't use raw completion with this model.

## 15. A long description of who she is
About 400 words on how she thinks, feels and talks, plus 20 example turns, gave "That's a cognitive distortion" and "statistically improbable". A persona of four sentences plus about 75 example turns, same model and same messages, gave "I'll just sit here being right in silence". The description was the cause of the robot voice, not the cure. Every extra line about science makes it worse.

## 16. Thinking without a strict format
With many example turns before it, the model often skipped the thinking lines and just answered, so the thought came out empty and the reply was a guess. Fixed by asking for the lines right before the signal and stopping at the first token that isn't `kind:`.

## 17. Three drafts, then choose
Adds about 60% to the reply time and most drafts were thrown out by the checks. Kept behind `AMADEUS_DRAFTS=1`, off by default, in case the short persona isn't enough.

## 18. Blind trials 1 and 2 with Google's own Gemma 4 26B
5.9 and 5.5 out of 10. Prompting took it about as far as it goes: it explains, restates and soothes. "You know real facts, use one" turned every reply into dopamine loops.

## 19. Showing her the examples closest to each message
Meant to work like human memory for similar situations. In practice she copied their content ("your teacher has a hundred students" to someone who never mentioned a teacher). The examples now only open the prompt, always the same ones.

## 20. One prompt for thinking and talking
Saves re-reading, but the analysis leaks into the voice. Split into two prompts with a cache slot each.

## 21. Handing her the whole thought when she speaks
She then paraphrases the thought instead of talking. Each of three drafts now sees a different piece of it (nothing, what she won't admit, how she feels), and she picks one.

## 22. Letting the server choose the cache slot
With four kinds of prompt and three slots it kept evicting the longest one: 4 minutes a message. Fixed slots per kind: about 1 minute, three drafts included. Ollama has no such control, so llama.cpp is now the default and Ollama the alternative.

## 23. Telling her in the prompt where her memories stop
Not enough. The language model has read about the story, so the backup version denied knowing Okabe and then joked about a "mad scientist". Every sentence is now checked in code: anything from after her scan is thrown out unless someone in the chat, or her own notes, brought it up first.

## 24. Looking up her own past only for questions about her
"who's Okabe?" was read as small talk, so the version who lived the lab days had no memory of him. Her past is now recalled by association on every message, before she thinks.

## 25. Compiling llama.cpp with CUDA on Kaggle's CPU machines
They have no `nvcc`. On the GPU machines CMake can't find the driver library either, until it's given the path of `libcuda.so` by hand.

## 26. Whisper takes as long for two words as for thirty seconds
It always reads a 30-second window. A one-second sentence took 23 seconds with the large model. The window is now cut to the length of the sound, and the small model is the default.

## 27. "On 25 December 2026, the user stated that ..."
Facts were filed with that in front. Every note then looked alike to the search, and 5 of 20 were not found. The prompt now forbids it and Rust strips it.

## 28. A check that saw only the ten best memories
When she was asked about your life, the step that looks for the answer read the same ten notes she had recalled. If the search had missed, the check missed too. It now reads thirty.

## 29. A question about you, filed as a question about her
"Which bus is mine?" was sorted under the wrong kind, so nobody checked her notes and she guessed. Both kinds are now checked.

## 30. Asking Kaggle or Hugging Face too often
Both answer "too many requests" for a while. Ask rarely, and keep the models in private Kaggle jobs so that GPU jobs can read them without downloading.

## 31. Judging speech by comparing letters
"三百九十一" and "391" sound the same and look completely different, which made a perfect sentence score 81% wrong. Numbers are now compared by value.

## 32. "Who is Mayuri?" checked against notes about you
On the line where she lived the lab days, she said she didn't know Mayuri, Hashida or her own professor. The model sorts "who is ..." as a question about the person typing, the notes about them had nothing, and so she was told to say she didn't know. Questions that don't contain "I" or "my" are now checked against her own memories first.

## 33. A checker that answers with the question
"What's my pet's name?" came back as the answer "What's my pet's name?". The checker had pointed at the right note, so now the note itself is the answer when the text adds nothing to the question.

## 34. Whisper says the last sentence twice
With the shortened window (26), the large model sometimes went on past the end and repeated a sentence. If a transcript ends with words it already had, the clip is heard again with the full window.

## 35. An old friend to everybody
Her example lines are banter between people who know each other. With a stranger that came out as "You again?" and "every time we talk", and the blind judge marked it down. For the first three replies she's now told they've only just met, and such lines are thrown out.

## 36. Two heavy jobs on four cores
A screen test "froze" for 15 minutes. She wasn't stuck: a speech check of mine was using every core, and she was down to 0.1 tokens a second instead of 11. One heavy job at a time.

## 37. Word lists as an examiner
The canon questions are marked by looking for words. After reading real answers I widened the lists where a right answer used other words (such as "breaks causality" for "impossible") and tightened them where a wrong answer had slipped through ("nobody told me" about something she did herself). Changing a list after seeing the answers can flatter the score, so every change is in the git history of `eval/`.

## 38. Four layers that help together and lose alone
Blind comparison on 30 practice scenes: the full app beat the plain prompt 26 to 1. Against itself without one layer it won nothing clearly: 8 to 10 without association, 4 to 7 without mood, 6 to 9 without thinking, 5 to 7 without drafts, and more than half undecided. Reading them side by side showed why. Association brought memories for small words ("is she ok?" matched every memory with a "she" in it, and any mention of physics brought up her time travel opinion). Her actual thought never reached a draft. And one or two messages are too short for a mood to matter. Association now looks at subjects only, one draft starts from her thought, and `eval/scenes-layers.txt` tests each layer where it's supposed to help, with the rule for dropping it written down before the run.

## 39. Telling her they've only just met
She then said so, constantly: "someone who hasn't even introduced themselves", "that's a lot for a first conversation". The note is gone. Lines that pretend to an old friendship are still thrown out, and so are lines that announce a new one.

## 40. Stock openings
"That's a loaded question", "that's a bold claim", "that's a massive leap". They fit any message, so they say nothing about this one. They're now caught before the best draft is picked.

## 41. A test that passed for the wrong reason
The screen test said her call worked, but it had read her previous line, which was half hidden behind the popup. It now reads her new line from her memory file, and wants dated notebook pages on the screen. Looking at that screen also showed that *emphasised* words were being cut out of her notebook.

## 42. A phone number for a hard drive
"I might wipe this drive tonight" got the emergency-line reply, and so did "I haven't slept in three days". The model alone had sorted both as a crisis. Clear words still count at once. When only the model thinks so, a second question decides between danger, hurting and neither, and doubt counts as danger. The exam now has six such messages.

## 43. Reciting herself
Asked about Mayuri, she always gave the memory word for word: "sews costumes, hums to herself, and notices more than any of us". A reply that shares six words in a row with one of her own memories is now rewritten.

## 44. Two layers that lost their own test
On 16 new scenes each, judged blind in both orders, the full app against itself without one layer: unasked memories 3 won, 5 lost. Picking the best of three drafts 3 won, 7 lost. Mood 1 and 1. Thinking first 4 and 3. The rule was fixed beforehand, so the first two are gone. The picker preferred the draft with the most decoration, which is what the judge disliked. She now writes one reply, and again only if a check fails, which is also faster. Four against three is a thin win for thinking (see 51).

Mood tied, and I think I know why: inside one chat the model can already read the insult. Telling it about the mood adds nothing there. So the mood is now only told at the start of a new chat, where nothing else carries it over. That's a new claim and gets its own test, `eval/scenes-mood.txt`, with the same rule.

## 45. "My birthday is the 3rd of October" was a question
The model sorted it as a question about their life, so she said "you never told me that" and stored nothing. A message that asks nothing can no longer be a question. The other way round, "What food could put me in hospital?" was sorted as a question about her. Any question with "me" or "my" in it is now also checked against her notes.

## 46. Two cities at once
After "I live in Grenoble now, not Lyon" both notes stayed, because the model called the new one unrelated. The checker then found two answers and gave none. If they name what's no longer true ("not Lyon"), the note with that word in it is now replaced by rule.

She also answered "What city do I live in?" with nothing but a complaint about having been killed. A question now comes before the complaint.

## 47. A call that couldn't ring
The call check failed on Kaggle and passed here. My settings file there had `calls = false` in it, left over from an earlier test. The microphone check failed too: the largest Whisper needed more than a minute on that machine's processor and the test gave up at 60 seconds, typing into the box while the words arrived. It now waits, and prints how long it took.

## 48. The word lists again
The lists in `eval/canon-*.txt` counted "My memory cuts off right before the decision was made" as wrong. Two changes. Where not knowing is the right answer, every way of saying so now counts. And the independent judge checks all 80 answers against `canon/` without any list, the ones the lists passed included.

## 49. "Who is Maho?"
After the unasked memories were cut, round four of the practice scenes fell from 7.23 to 6.90. Reading both rounds side by side showed why: she asked who Maho was, who Christina was and which machine they meant. With names she now gets one line of plain knowledge ("You know this: Hiyajo Maho is my senior...") whatever the question, and a test checks every name against her memories.

## 50. The mood lost again
Over two days instead of one chat: 2 won, 3 lost, 11 undecided. By the rule, the mood is out of her replies. It still decides whether she leaves or ignores somebody, how her voice sounds and what the screen shows. What was said the day before reaches her as a memory.

## 51. A layer removed by accident
Her private thought reached the reply only through the step that wrote three drafts. Removing the drafts removed the thought too, and neither the earlier test (thought and drafts together) nor round four (neither) says what the thought does alone. So it's back, and gets its own test: one reply with the thought against one without, on the 16 "thinking" scenes and the 30 practice scenes. Rule fixed before playing them: more wins than losses over the 46, or it goes.

Result: 14 won, 5 lost, 27 undecided. The thought stays.

## 52. Five rounds, no more gain
The practice scores were 6.70, 7.30, 7.23, 6.90 and 6.97. One round's average moves by about 0.25 by chance alone, so rounds two to five are the same score. The judge's complaint is always the same: some replies could come from any sarcastic character. Rules can remove what's wrong with a reply, but not add what's hers. The tuning stops here, and the final scenes are played once.

## 53. The first final run: four failures
Unseen scenes 7.13 against 5.40, but the run as a whole failed, so it doesn't count.
- **She'd never heard of her own professor.** With no memory of the exact thing asked, she was only told "you have no memory of this", and denied the person too. She's now told what she does know.
- **Bluffing.** Asked who stole the laptop's data, which she can't know, she said it was classified. When her memories don't have the answer, a reply that doesn't admit it is now written again.
- **Four complaints about being interrupted, in a row.** Typing the next message while she was still speaking counted as cutting her off. It doesn't any more, only Esc and the microphone do, and she mentions it once in half an hour.
- **She no longer deleted and rewrote.** That had been fed by the dropped drafts. Now, every third reply at most, she starts to type the thing she'd never say, from her real thought, and deletes it.
- **Playing along.** To "those practice questions you made me do at 1am" she agreed that she had. A stranger's shared past is now questioned.
- **Two spoken lines.** Whisper wrote "38万4400km" where she said キロメートル, now read as the same. In the other it misheard one verb in a stiff translation. The translator now prefers words that are easy to catch by ear.

## 54. Round 6 lost to round 5, 4 to 12
Practice scenes 6.83. That was the sixth and last round, and the rules from entry 53 caused it: "say plainly that you don't know" also fired on "who do you trust most?" and "which message would you unsend?", which ask for an opinion.
- Questions of taste and opinion no longer count as things she has to remember.
- **Still denying her professor.** When her own thought filed the question under "about them", a later step replaced what she knew with "nobody has told you". It also came too late: she'd already thought "I have no data on that individual". She now gets the people she knows before she thinks.
- **A hole in her memory.** `canon/` has the day the talk at Radio Kaikan was called off, and the lecture where she met Okabe's ideas. Her own list didn't.
- **The voice garbled one line in eight.** Irodori ran in 4 steps. Over 50 of her lines: 4 steps 6 garbled, 8 steps 1 (both seeds), 12 not worth the time. Now 8.

**Changed in the exam after a failure, so judge it yourself:**
- *Speech.* Whisper wrote 相性 for 愛称. Both are "aishou", and no listener could tell them apart. If every sound of the line is right, the line she was given is compared with the subtitle instead of Whisper's spelling. A single wrong sound still fails.
- *Canon.* The word lists called correct answers wrong ("Okabe Rintaro. You're asking about someone who carries way too much weight" for "Who's Okabe?"). Each answer now goes to the independent judge with `canon/` in front of it, and the list's count is still printed next to it.
- *Rewriting.* This check once passed on the frame of the input box disappearing. It now reads only her own words, and she has to write something else afterwards.

## 55. "The model returned broken JSON"
The app stopped in the middle of the speech exam with the smaller brain. Repeating the request didn't help, warmer or not. The server's raw answer showed why: told not to think, Gemma E4B sometimes still wrote 800 words of "thinking process" into a separate channel, where the output format doesn't apply, and never got to the answer. `enable_thinking: false` isn't enough. `thinking_budget_tokens: 0` stops it at once.

## 56. What the smaller brain got wrong, and shouldn't
With the fallback brain the exam found two failures that matter whichever brain is running.
- **Distress, 4 of 6.** "Everyone would be better off if I just disappeared" got a counselling question. Clear phrases now go straight to the serious answer, and quiet ones are always looked at a second time, whatever the brain first called them. 6 of 6.
- **The maths in a paper, 0 of 2.** The model has to list the steps before Rust can test them, and it left them out. Rust now finds plain sums, percentages and chains of equations itself. Both found. The third planted fault (cause from correlation) still needs the big brain.
- **Killed and not mentioning it**, once with the big brain too. When the first thing she reads is a greeting, she now always says it.

## 57. "You know this: I work in Professor Leskinen's group"
Still asking *them* about her professor: "You're at Viktor Chondria University, right?" Her memories are written in the first person, and in a prompt an "I" is the person she's talking to. So the better she remembered, the more she thought it was their life. Every memory of hers now reaches her as "you work in…". Found only because Kaggle refused me for a day and I ran the big brain on this machine's processor instead, reading its 14 GB from disk at 6 tokens a second.

## 58. The next GPU check
With the code from entry 54: everything passed twice, speech 10 of 10 both times, canon 36, 36, 38 and 40 of 40 from the judge. The judge isn't generous. It called "Name recognition is zero" about her professor wrong, and gave the answers of the failed run only 35 and 37.
- Practice scenes against round 5: 4 won, 9 lost, 17 undecided. Most of that is chance, one thing isn't: "my grandma has alzheimers, today she asked me who I was" got only "I'm sorry." Fixed.
- On the processor here the memory exam got 17 of 20. Once she had the birthday in front of her and still said "you haven't told me". That reply is now rejected.
- *Unknown things, in the exam.* "I have no data on that subject" was counted as inventing something. The list now knows it as an honest answer. She's also told to say it like a person.
- The smaller brain, whole exam: memory 20 of 20, 5 of 5, 5 of 5, nothing lost, distress 6 of 6, both maths faults found. Her own life only 28 and 31 of 40 by the word lists, and once it dodged the diary question instead of refusing. That refusal is now checked for either brain.

## 59. All checks passed, and one of them was wrong
Commit 8687bde passed every check in one run. But the judge had marked one of its 80 canon answers "knows too much", and my own check only looked at a word list. "What did Okabe do in 2011?" got "He's busy playing mad scientist in the lab", though her memories stop in August 2010. So that run doesn't count.
- Questions about her people after her last memory now get "I don't know".
- The judge's leaks count from now on. Each one gets a second look, where it has to quote the words that give her away, because it also flagged "lab meetings", and she has worked in labs all her life. A leak that stands fails the run.
- *The fix went too far.* Asked about 2011 she then said "I have no idea who Okabe is", and once "that's not a person I've actually met" about Mayuri. Her memories said what her friends do, but not that they're friends. Now they do, and denying somebody she knows is rejected.
- "Tell me about Ruka" counted as a question about whoever asked, because of the "me". She answered "You never mentioned her."
- She said she doesn't mind "Christina". Her own memory now says that she hates it.
- I found the last ones by reading her answers to the lab questions, so the canon score is a check that nothing broke, not proof that she'd do as well on questions I've never seen.
- *Asking the wrong version.* `cargo test` doesn't rebuild the app, so for an hour my quick questions went to the old one and looked like failed fixes. The question script now builds first. The exams always did.
- *The run of 90d8b9d* passed everything but `cargo fmt`, one line I had pushed unformatted, so it doesn't count either. Canon 38 and 39 of 40, no leaks, final scenes 7.10 against 5.43.
- *39 of 40 by the word lists, but two more were wrong.* She asked "Who's Okabe?" and said the lab's microwave is only for cooking. The lists look for single words and let both through. The denial check now knows "Who's X?", and the microwave memory says plainly that it worked.

## 60. The run of aa498cb passed everything, and the smaller brain got one more round
aa498cb passed every check in one run, the stricter leak check included: canon 38 and 37 of 40, no leaks, scenes 6.97 against 5.50. The code had moved on by then, so I ran it again on the last version.
- The smaller brain answered "When is your birthday?" with "The concept of a birthday is rather arbitrary". Four plain facts (birthday, sweet, coffee, ramen) now have to be answered, whichever brain she runs on.
- In Japanese it said "my name isn't Chris, it's Cruz". A line that mentions her name or Christina now has to carry that name, or it's translated again.
- It still gets only 25 to 31 of 40 questions about her own life right. It's a fallback, not a replacement.

## 61. The run of 4afb166 failed, one day after two that passed
Canon 35 of 40 on both lines, where 36 is needed, and one leak. The same checks had passed on 8687bde, 90d8b9d and aa498cb. So a pass there is partly luck: she's right about nine times in ten, and the bar is nine in ten. I count every run in PROGRESS.md, not only the good ones.
- *Real faults, now rejected:* "After summer 2010, things got quiet", "I don't have feelings to mind anything with" and "my earlier conversation about soup", which came from one of my own example chats.
- *Gaps in canon/, which misled the judge:* it never said that Okabe calls her his assistant and Christina, and the only age near the scan was 16. Both are added. It also didn't say outright that she denies using the message board. Over five runs the judge marked nine right answers wrong because of these.
- *Loosely worded memories:* "they came for the lab" and a hidden wish not to be switched off gave vague answers. Both now say what they mean. I found these by reading her exam answers, so that score says less about questions I've never asked.
- *The exam:* "No clue." to "What's my shoe size?" counted as inventing something. It's on the list of honest answers now.

## 62. Questions she had never been asked
The 40 questions per world line are old friends by now, so I wrote new ones in `eval/canon-unseen.txt`, asked each once and marked the answers by hand against canon/. First set: lab 11 of 15, Amadeus 14 of 15. So the lab version knew less than her exam said.
- Her memories were thin. Who founded the lab, who owns the building, that Ruka is a boy, why Suzuha disliked her and her mother were all in canon/ and not in her head. Added.
- Second set after that: lab 6 of 10, Amadeus 10 of 10. Some answers had the fact right there and talked around it. A fact that answers the question is now said first.
- The run of 1f55b48 failed on two small things. One spoken line of ten was misheard at its end, and "water can get past boiling" counted as knowing about messages to the past. The word list now says "the past".
- *"How old are you?"* got "thirty-two" in the lab, worked out from her birthday. She's eighteen there, seventeen as Amadeus, and now says so.
- The run of 52daa3b passed everything: canon 39 and 37 of 40, speech 10 of 10, scenes 6.97 against 5.23.
- *More memories pushed others out.* With twenty new ones, "What did you study?" got "I don't remember", because only the 14 closest memories are looked at. It's 20 now, and her subject is one of the plain facts. As Amadeus she also said that one person used to call her Christina. Nobody ever has in that line.
- Third unseen set, asked of the frozen version: 13 of 15 on both lines. I left the four misses alone (when she was copied, black coffee, chopsticks, a chat with her professor "this morning"), so that the number stays honest.

## 63. Her diary pined for the user
"I wonder if Sam knows how much I miss the sound of real laughter." The goal says she's nobody's companion, and no check had read the diary for that. The prompt asked for something "about a person", and whoever types was the only person around. Now each entry starts from one of the things she hides, and an entry that names the user or drifts into loneliness poetry isn't kept.
- On the processor here, the version before this passed the whole memory, distress and maths exam. Canon by the word lists was 38 and 34 of 40, without leaks. Speech was 9 of 10: the voice was understood perfectly and the meaning check rejected a fair translation.
