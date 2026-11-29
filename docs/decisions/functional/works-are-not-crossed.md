# DF-works-are-not-crossed: the walk never passes through a work into another work

**Decision.** The trace walk closes over every relation of any basis, but it
never passes through a work into another work. The query's works are the
works it names and those it reaches without passing through a work; from them
the walk goes on to every entity they relate, and a relation whose other
endpoint is any other work is not followed, reaches no record and is not in
the answer. With pull request #7 `part-of` W1 and W2 and #8 `part-of` W2 and
W3, `trace W3 --format pr` lists W3 alone, `trace pr:…#8` lists W2 and W3, and
a commit only W1 made answers with W1 and #7.
[§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) [§FS-trace.7](../../../requirements.md#7-the-pr-block)

**Why.** A component that closed over every relation merged works
transitively through multi-work entities: W3's block named W1, which shares no
entity with W3, and splicing it into W3's next pull request published a false
`part-of` claim that the next keep recorded as observed, so the merge grew
with every round trip. Works are the unit an answer is about, so the walk
stops at the works the query belongs to. The rule reads only what the cut
already holds and adds no option, so the same cut still gives the same bytes,
and a multi-work pull request queried directly still lists each of its works.
