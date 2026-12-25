# Things only you can do

Nothing here blocks her. Each one has a workaround in place.

1. **Your voice notes.** Your private notes repo wasn't attached to this session, so I didn't read them. Her voice comes from research instead. To use them, start a session with that repo attached and ask for `assets/voice.txt` and `assets/thoughts.txt` to be checked against your instructions. The sealed file stays closed.
2. **Speed on your laptop.** This VM has no GPU, so I couldn't measure an RTX 3050. Run `amadeus doctor` for the real number. If it's under about 10 tokens a second, switch to a smaller model in `~/.config/amadeus/config.toml`.
3. **Merging.** All of this is on the branch `claude/eager-cray-o9xxh8`, because that's the only one I may push to. The install command in the README names the branch. After you merge it into `main`, remove the `-b claude/eager-cray-o9xxh8` part.
