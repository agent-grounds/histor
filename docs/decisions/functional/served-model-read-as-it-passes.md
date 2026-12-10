# DF-served-model-read-as-it-passes: a transcript line is read for its model as its bytes pass

**Decision.** A keep reads the model a Claude Code reply line names as the
line's bytes are staged, by a JSON reading that holds the line's top-level
`type`, its `message.model` and its depth, and never the line itself. The
last of a repeated key is its value, an escaped surrogate pair is its
character and a lone escaped surrogate U+FFFD. A line whose arrays and
objects nest deeper than 127, which a strict JSON reader refuses, names no
model, and neither does one whose `message.model` is longer than 1024
bytes, which no model's name is.
[§FS-sources.8](../../../requirements.md#8-served-models) item 1
[§FS-append.1](../../../requirements.md#1-order) step 4

**Why.** The keep buffered each line whole and parsed it, so one long line,
as a tool result reading a large file or a reply writing one, took memory of
its length: a transcript with a 64 MiB line aborted a keep under an 8 MiB data
segment, while the same bytes in a Codex session, whose models histor does
not read, were kept. Staging promises a keep's memory does not grow with a
file's size, and a line is part of a file. Reading as the bytes pass keeps the
models exactly those of the bytes held
([§DF-served-models](served-models.md#df-served-models-a-model-row-names-the-model-that-served-it)), in the one pass staging already makes.
The two limits bound what the reading holds: the depth is the one the strict
reading had, and a model value past 1024 bytes is not a model's name.
