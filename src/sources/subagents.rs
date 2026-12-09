//! The subagents a held session's directory shows but histor does not hold:
//! a Claude Code subagent's `.meta.json` with no transcript beside it, and a
//! link or special file where its subagents would be kept. Each makes the
//! session's `accounting-transcripts` row a gap. File names alone decide, so
//! no turn is read. §FS-sources.3 §FS-sources.4 §DF-subagent-is-part-of-its-session

use std::collections::BTreeSet;

use super::capture::Part;
use super::served;

/// The omission reason of a link or special file, never followed.
/// §DF-whole-session
const SPECIAL: &str = "special-file";

/// The gap reasons of the subagents the session held in `p` does not hold,
/// none when it holds them all: those without a transcript, then the links or
/// special files where its subagents would be kept. `dir` is the session
/// directory's path under the session, `<harness>/<directory name>`, whether a
/// directory or a link stands there. §FS-sources.3 §DF-subagent-is-part-of-its-session
pub fn unheld(p: &Part, harness: &str, dir: &[u8]) -> Vec<String> {
    // Only Claude Code's layout says where a subagent's transcript is.
    let claude = harness == served::HARNESS;
    let sub = [dir, b"/subagents"].concat();
    let under = [&sub[..], b"/"].concat();
    let in_tree = |o: &[u8]| claude && (o == sub || o.starts_with(&under));
    let mut links: Vec<String> = p
        .omitted
        .iter()
        .filter(|(o, r)| r == SPECIAL && (o == dir || in_tree(o)))
        .map(|(o, _)| String::from_utf8_lossy(o).into_owned())
        .collect();
    links.sort();
    let lone = if claude {
        without_transcript(p, &under)
    } else {
        Vec::new()
    };
    let mut out = Vec::new();
    if !lone.is_empty() {
        out.push(said(&lone, "subagent", "subagents", "without a transcript"));
    }
    if !links.is_empty() {
        let (one, many) = ("link or special file", "links or special files");
        out.push(said(
            &links,
            one,
            many,
            "where its subagents would be kept, not followed",
        ));
    }
    out
}

/// Each held `<name>.meta.json` under `under`, the session's `subagents/`
/// path, with nothing standing at `<name>.jsonl` beside it, held or omitted,
/// as its path under `subagents/` without `.meta.json`, sorted. A transcript
/// omitted as unreadable or as a link is a gap of its own reason.
fn without_transcript(p: &Part, under: &[u8]) -> Vec<String> {
    let stands: BTreeSet<&[u8]> = p
        .files
        .iter()
        .map(|f| &f.path[..])
        .chain(p.omitted.iter().map(|(o, _)| &o[..]))
        .collect();
    let mut lone: Vec<String> = p
        .files
        .iter()
        .filter_map(|f| {
            let name = f.path.strip_prefix(under)?.strip_suffix(b".meta.json")?;
            let transcript = [under, name, b".jsonl"].concat();
            let alone = !stands.contains(&transcript[..]);
            alone.then(|| String::from_utf8_lossy(name).into_owned())
        })
        .collect();
    lone.sort();
    lone
}

/// `N <noun> <what>: A, B`, the noun singular when N is 1.
fn said(names: &[String], one: &str, many: &str, what: &str) -> String {
    let n = names.len();
    let noun = if n == 1 { one } else { many };
    format!("{n} {noun} {what}: {}", names.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::trees::Mode;
    use crate::sources::capture::{Body, File, Hold};

    fn part(files: &[&str], omitted: &[(&str, &str)]) -> Part {
        let mut p = Part::new("session:x", Hold::Held);
        p.files = files
            .iter()
            .map(|f| File {
                path: f.as_bytes().to_vec(),
                kind: "transcript",
                mode: Mode::File,
                body: Body::Bytes(Vec::new()),
            })
            .collect();
        p.omitted = omitted
            .iter()
            .map(|(o, r)| (o.as_bytes().to_vec(), r.to_string()))
            .collect();
        p
    }

    /// §FS-sources.3: a link where the session's directory would be is a gap
    /// in any harness; the `subagents/` layout is Claude Code's alone, and a
    /// link elsewhere in the directory is no subagent of it.
    #[test]
    fn only_claude_code_has_a_subagents_layout() {
        let at = |h: &str| format!("{h}/s");
        let link = |h: &str| part(&[], &[(&at(h), SPECIAL)]);
        let codex = unheld(&link("codex"), "codex", at("codex").as_bytes());
        let want =
            "1 link or special file where its subagents would be kept, not followed: codex/s";
        assert_eq!(codex, [want]);
        let meta = "codex/s/subagents/agent-1.meta.json";
        let sub = ("codex/s/subagents", SPECIAL);
        let p = part(&[meta], &[sub]);
        assert!(unheld(&p, "codex", b"codex/s").is_empty());
        let p = part(&[], &[("claude-code/s/tool-results/t", SPECIAL)]);
        assert!(unheld(&p, served::HARNESS, b"claude-code/s").is_empty());
    }
}
