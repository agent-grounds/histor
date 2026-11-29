# DF-dirty-line-note: a line blamed at HEAD says when the checkout's file differs

**Decision.** A line query without `--rev` blames the checkout's `HEAD`.
When the checkout's file at the path differs from the file at `HEAD`, staged
or not, the answer stays `HEAD`'s and stderr carries one plain line,
`histor: note: <path> differs in the checkout from <revision>; the lines are that revision's`.
The answer gains no gap, row or field, and with `--rev` no note is printed:
the caller named the revision.
[§FS-trace.10](../../../requirements.md#10-resolving-the-query) [§FS-cli.5](../../../requirements.md#5-the-store-is-never-silent-about-a-change)

**Why.** Asked of an edited file, the answer credited the edited line to the
commit that wrote the old text, and only the `revision` row hinted that the
lines were `HEAD`'s. A gap would say so inside the answer, but dirty files
never enter it ([§FS-trace.8](../../../requirements.md#8-projection-stability) item 2): the same
question must give the same bytes whatever the working tree holds, and the
edit is unheld. Blaming the working file, as `git blame` with no revision
does, would put those unheld bytes in the answer. A note on stderr tells the
person reading it without touching the answer, costs one `git diff`, and
leaves `--json` output byte-stable.
