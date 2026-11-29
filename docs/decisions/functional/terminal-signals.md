# DF-terminal-signals: begin does not forward what the terminal already sent the child

**Decision.** begin forwards a signal to its child unless the kernel sent it
(`si_code` `SI_KERNEL` on Linux) and the child is still in begin's process
group. The kernel sends a terminal's SIGINT, SIGQUIT and SIGHUP to the whole
foreground process group, which the child shares with begin, so the child
already has it and one Ctrl-C reaches it once, as without begin. The one
exception is the hangup the kernel sends a session leader alone: begin
forwards it when it leads its session, or the child would never hear it.
Every signal a process sends begin is forwarded as before.
[§FS-begin.4](../../../requirements.md#4-exec)

**Why.** Forwarding everything delivered a Ctrl-C twice, once from the
terminal and once from begin, and a program that reads a second SIGINT or
SIGTERM as force-quit quit hard on one keystroke. The kernel reports who sent
a signal, not to whom: a process's kill of begin's process group looks the
same as a kill of begin, so begin forwards it, as `sudo` does in the same
position. Moving the child into its own process group would make begin a job
controller (terminal ownership, Ctrl-Z, `fg`) and let a group kill orphan the
child, and ignoring SIGINT outright, as git does around its editor, would
drop a SIGINT aimed at begin alone. Reading the sender keeps begin a
transparent wrapper with no option.
