# Six voice candidates

All six are original. Each was designed from a short written description with
[Irodori-TTS v4.1-Small-MF](https://huggingface.co/Aratako/Irodori-TTS-v4.1-Small-MF) (MIT).
No recording of anyone was used, and none of them imitates the actress.
They all say the same invented sentence: "Once I have a hypothesis, I try to break it myself
first. If it survives, maybe I can believe it a little."

| File | Description given | Pitch | Misheard characters |
|---|---|---|---|
| 1-clear | around 18, clear mid voice, bright mind, fairly quick | 247 Hz | 14% |
| 2-low | late teens, a little low and composed, slightly curt | 202 Hz | 0% |
| 3-bright | late teens, bright and firm, competitive | 217 Hz | 0% |
| 4-soft | around 18, soft with some breath, quiet and rational | 241 Hz | 2% |
| 5-dry | late teens, dry mid-low voice, ironic and flat | 184 Hz | 0% |
| 6-warm | around 18, warm mid voice, serious and careful | 222 Hz | 0% |

"Misheard" is how much of the sentence Whisper small got wrong, on one sentence per voice.

# Which voice engine

Six invented sentences, spoken on the same 4 CPU cores and written down by Whisper large-v3-turbo. "Work" is seconds of computing per second of speech, once the model is loaded.

| Engine | Runs on | Model size | RAM | Work | Misheard |
|---|---|---|---|---|---|
| **Irodori v4.1-Small-MF, int8 (used)** | ONNX, from Rust | 1.7 GB | 1.5 GB | 0.1 s | 0% |
| Irodori v4.1-Small-MF | PyTorch | 3.1 GB | 5.4 GB | 2.1 s | 2% |
| Irodori v4.1-Small, official int8 | PyTorch | 0.9 GB | 4.1 GB | 3.5 s | 0% |
| Irodori v4.1-Small, 40 steps | PyTorch | 3.1 GB | 6.1 GB | 5.0 s | 0% |
| Style-Bert-VITS2 JP-Extra | PyTorch | 1.6 GB | 3.6 GB | 1.2 s | 1% |

The int8 MF build wins on speed by a wide margin and loses nothing in clarity. It's also the only one of these that needs no Python. Style-Bert-VITS2 has clear speech too, but its ready-made voices are recordings of real actors, and a new voice needs recordings to train on. Irodori can design one from a description.

The table was made with 4 steps per sentence for the MF builds. Over 50 of her own lines that garbled 6, so the app now takes 8 steps, which garbled 1. That costs about twice the work. On Kaggle's slower shared cores it comes to 0.5 s per second of speech, still faster than she talks.

What this doesn't measure is how natural each one sounds. That needs ears.
