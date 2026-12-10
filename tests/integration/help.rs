//! `histor --help` and each verb's help (§FS-cli.8): every verb, hook,
//! argument and option has a line, and no line names a spec point; and the
//! verb a command line histor cannot parse fails as (§FS-output.5).

use crate::common::Env;

/// Every help page histor prints: the top level, the thirteen verbs
/// (§FS-cli.1), the replica forms and the two hooks.
const PAGES: [&[&str]; 20] = [
    &[],
    &["init"],
    &["begin"],
    &["keep"],
    &["link"],
    &["trace"],
    &["log"],
    &["show"],
    &["restore"],
    &["verify"],
    &["erase"],
    &["reindex"],
    &["replica"],
    &["replica", "receive"],
    &["replica", "send"],
    &["replica", "status"],
    &["replica", "erase-confirm"],
    &["hook"],
    &["hook", "commit-msg"],
    &["hook", "pre-push"],
];

/// The entries of a help page's `Commands:`, `Arguments:` and `Options:`
/// lists that have no help: nothing after the name, or only the possible
/// values. An entry is indented at most six columns; a wrapped help line is
/// indented further and belongs to the entry above it.
fn blank_entries(page: &str) -> Vec<String> {
    let mut blank = Vec::new();
    let mut listing = false;
    for line in page.lines() {
        if matches!(line, "Commands:" | "Arguments:" | "Options:") {
            listing = true;
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if line.trim().is_empty() || indent == 0 {
            listing = false;
            continue;
        }
        if !listing || indent > 6 {
            continue;
        }
        let entry = line.trim_start();
        let (name, help) = entry.split_once("  ").unwrap_or((entry, ""));
        // clap's own entries, which it describes itself.
        if name == "help" || name.starts_with("-h, --help") || name.starts_with("-V, --version") {
            continue;
        }
        let help = help.trim();
        if help.is_empty() || help.starts_with("[possible values") {
            blank.push(name.to_string());
        }
    }
    blank
}

/// §FS-cli.8 items 1-3
#[test]
fn every_verb_argument_and_option_has_help_that_names_no_spec_point() {
    let env = Env::new("help");
    for args in PAGES {
        let mut call = args.to_vec();
        call.push("--help");
        let r = env.histor(&call);
        let page = r.out();
        let name = format!("histor {}", args.join(" "));
        assert_eq!(
            r.code,
            0,
            "{name} --help: {}",
            String::from_utf8_lossy(&r.stderr)
        );
        assert_eq!(
            blank_entries(&page),
            Vec::<String>::new(),
            "{name} --help:\n{page}"
        );
        let cited: Vec<&str> = page.lines().filter(|l| l.contains('§')).collect();
        assert!(
            cited.is_empty(),
            "{name} --help names a spec point: {cited:?}"
        );
    }
}

/// The two lines a reader of `histor --help` needs most, and the one
/// requirement `--keep-on-exit` adds beside a command. §FS-cli.8 items 1-2
#[test]
fn help_says_what_a_verb_does_and_what_an_option_needs() {
    let env = Env::new("help-lines");
    let top = env.histor(&["--help"]).out();
    assert!(top.contains("  trace    Walk back from"), "{top}");
    assert!(top.contains("  keep     Hold "), "{top}");
    let begin = env.histor(&["begin", "--help"]).out();
    let keep_on_exit = begin
        .lines()
        .find(|l| l.contains("--keep-on-exit"))
        .unwrap();
    assert!(
        keep_on_exit.contains("needs a command and `--rhei`"),
        "{keep_on_exit}"
    );
}

/// §FS-output.5: a command line histor cannot parse fails as the verb it
/// selects, never as a global option's value that spells another verb, and
/// as `histor` when it selects none.
#[test]
fn a_usage_refusal_names_the_verb_not_an_option_value() {
    let env = Env::new("usage-verb");
    env.init("show");
    for (args, verb) in [
        (&["--scope", "show", "log", "--limit", "x"][..], "log"),
        (&["--store", "init", "show"][..], "show"),
        (&["--format", "json", "--scope", "trace"][..], "histor"),
    ] {
        let r = env.histor(args);
        let e = r.error();
        assert_eq!((r.code, e["code"].as_str()), (2, Some("usage")), "{args:?}");
        assert_eq!(e["operation"], verb, "{args:?}: {e}");
    }
}
