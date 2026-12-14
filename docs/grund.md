# GRUND-histor: a finished change can say how it was made

**Histor is experimental.** Nothing here is stable, and it is not yet shown
that keeping this record pays for itself; [§GRUND-histor.4](grund.md#4-experimental) says what that means
for anyone who picks it up.

A pull request shows what changed. It does not show how: which agent sessions
wrote it, which Rhei plans and states drove those sessions, and the exact text
of every prompt they were given. Histor is the server that memorizes that, and
answers for any pull request.

The name is the Greek ἵστωρ: the one who knows because they saw, and whose
account settles the question. *Historia*, inquiry, comes from it.

## 1. The making is lost

Everything that would answer "how was this done" exists for a while, in
different places, and none of it is kept on purpose. An agent's session is a
transcript in that agent's home directory on one machine. A Rhei run's scratch
directory is disposable by design, because the ticket is the record and the run
is not. A prompt is rendered from a template and a stack of values files, and
both have moved on by the time anyone asks what the agent was actually told.
Nothing ties any of it to the pull request it produced.

So the questions that matter after a merge cannot be answered. A change that
preserved the wrong thing cannot be traced to the instruction that caused it. A
template edit cannot be judged by the work it went on to produce, because no
one can say which pull requests were made under which version of it. And the
next agent to touch the same code starts without knowing how the last one got
there.

## 2. What histor does about it

Histor records; it does not direct. It takes in the sessions, the rheis and
the prompts as they were — a prompt as rendered, together with the versions of
the template and values it was rendered from — and binds them to the change
they produced: the branch, its commits, the pull request. Asked about a pull
request, it gives the account back.

It is a server because the making does not happen in one place. Several
machines run the same workflows against the same forge, nothing local to one of
them can see what another did, and the question is asked from wherever the
review happens.

It sits beside the tools it remembers rather than inside any of them. Grund
keeps why the code is the way it is. Rhei keeps the plan and its state while
the work is in flight. Ephor watches what is happening now. Skopos observes
what an agent read. Histor keeps what happened, once it has: the account of a
finished change, which the others are right to let go of.

A transcript holds whatever the agent saw: local paths, credentials that
crossed a terminal, judgements nobody finished arguing. What histor memorizes
is therefore private to whoever runs it. This repository holds the server and
never the record.

## 3. Who it is for

- **The reviewer and the auditor**, who need to know how a change came to be
  before trusting it, or after it turned out wrong.
- **Whoever maintains the prompts and templates**, who can only improve them
  by comparing versions through the work each one produced.
- **The next agent on the same code**, for whom the previous making is the
  cheapest context there is.

## 4. Experimental

Histor has no stable interface, storage format or protocol, and a record kept
by one revision may have to be imported again by the next. Its versions are
published on crates.io as `histor` for anyone who wants to try it, with that
caveat and no other promise; the owner's machines run a build pinned by digest.

Scope is earned. The first thing worth building is the smallest record that
answers "how was this pull request made" for the agent-grounds repositories
themselves. Anything further — live capture, search across changes, comparing
prompt versions by outcome — waits until that record has been useful to a
person at least once.

Keeping the record off the machine it was captured on is not earned scope, and
the usefulness gate is not shown met. [§RM-home](roadmap.md#rm-home-one-checked-custody-copy-at-home-before-phase-2) proceeds as a custody exception
on the owner's rulings 47 and 48 ([§DF-home-copy](decisions/functional/home-copy.md#df-home-copy-one-checked-custody-copy-at-home-before-confinement)): it adds custody, not
answers.

The label comes off by a recorded decision, not by the code growing.
