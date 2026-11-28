# DF-isolated-proof: the acceptance proof runs isolated or not at all

**Decision (D09).** The phase-1 acceptance runner fails with
`harness prerequisite failed: isolation unavailable` when it cannot enforce
network and filesystem isolation. It tries `unshare`, then a configured `bwrap`
or `podman` wrapper. There is no non-strict acceptance mode. [§FS-acceptance.4](../../../requirements.md#4-isolation)

**Why.** A proof is isolated or it is not a proof: an answer that silently
read a hidden original, the network or the host's configuration would pass
for the wrong reason. Unit and integration tests run anywhere; only the
acceptance proof needs isolation.
