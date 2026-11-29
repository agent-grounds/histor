# DF-readable-trace-text: trace text prints one readable line per row

**Decision (D79).** Text trace prints each row on one line in JSON order:
its kind, its id, its role, state or relation, and its time, title or name
where the row carries one. Record, object and git ids abbreviate to the 12
hex digits a selector accepts back; work ids and other selectors print in
full. Evidence, profiles and relation ids stay in JSON, which remains the
byte-stable projection; the header lines keep their full ids.
[§FS-trace.4](../../../requirements.md#4-text) [§FS-output.1](../../../requirements.md#1-text)

**Why.** Each row printed its canonical JSON, so a terminal showed an
evidence blob of 64-digit hashes before anything a reader could use. The
text form is for reading; the JSON form already serves machines and byte
comparison. Abbreviating as `git log --oneline` does keeps every printed id
usable as a selector while unique.
