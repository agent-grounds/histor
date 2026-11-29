# DF-trailer-past-divider: the trailer goes past a `---` line in the message

**Decision.** The commit-msg hook calls `git interpret-trailers` with
`--no-divider`, so a `---` line in the proposed message is body and the
`Histor-Work:` trailer lands in the message's final trailer block, below it.
The scissors line of `git commit -v` still ends the message.
[§FS-hook.1](../../../requirements.md#1-commit-msg)

**Why.** Without `--no-divider`, `interpret-trailers` reads the first `---`
line as the start of a patch, as in a `git format-patch` mail, and puts the
trailer above it, in the middle of the body. Git reads a commit's trailers
from the end of the whole message: `%(trailers)`, which joins a commit to its
work ([§FS-revisions.8](../../../requirements.md#8-links-in-commits-and-pull-requests) item 4), and `git commit --trailer` both ignore the
divider. A message with a `---` line, as reviewer notes often have, would
then carry a trailer git does not parse, and a commit made under a valid
binding would join no work and say nothing. Following git keeps one reading of
the message: the hook writes the trailer where git reads it, and the move of
body trailers ([§DF-squash-trailers](squash-trailers.md#df-squash-trailers-a-trailer-left-in-the-body-moves-into-the-trailer-block)) already treats the last paragraph
of the whole message as the trailer block.
