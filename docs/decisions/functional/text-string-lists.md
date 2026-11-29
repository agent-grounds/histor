# DF-text-string-lists: trace text prints a list of names, not its count

**Decision (D43, D79).** In text trace, an array of strings prints its
elements joined by `,`, each abbreviated as any id is, so a revision line
reads `observed_on refs/heads/main`. When the array is empty or an element
holds a comma or is not one plain word, the array prints as a JSON array
instead. An array of anything else, such as a work's `launches`, still
prints as its length, and an artifact's dependencies print as their count,
as the row table gives. JSON is unchanged.
[§FS-trace.4](../../../requirements.md#4-text) [§FS-revisions.7](../../../requirements.md#7-branches-stacks-merge-styles)

**Why.** The refs a revision was observed under exist so that a reader can
see the branch, and [§DF-observed-refs](observed-refs.md#df-observed-refs-a-revision-records-the-refs-it-was-observed-under) says trace shows them. Printed as a
count, a revision on main and a release-only revision read the same in text,
and only JSON tells them apart. Ref names are plain words that never hold a
space, so joining them keeps the row one line of space-separated fields;
the JSON fallback keeps any other string list lossless without a new quoting
rule.

**Alternatives.** Always printing the JSON array was rejected: it puts
brackets and quotes around every ref for the common case. Repeating the
attribute once per element was rejected: one key per field is the rule the
rest of the line follows.
