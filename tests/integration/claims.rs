//! Which works a pull request's newest observation joins it to.
//! Synthetic data only.

use std::fs;

use serde_json::{json, Value};

use crate::common::*;
use crate::fixture::{commit, git, has_git, repo};
use crate::works::{gaps, gate, run, scope, signed, works, PR, UNRECORDED};

/// Keeps pull request `pr` open at `head` over `base` under `--work w`, its
/// body `body`, and returns the keep's status.
pub fn observe(env: &Env, pr: &str, w: &str, [base, head]: [&str; 2], body: &str) -> String {
    let v = json!({
        "state": "OPEN", "body": body, "baseRefName": "main", "baseRefOid": base,
        "headRefName": "f", "headRefOid": head.trim_start_matches("git:"),
    });
    let file = env.dir.join("pull.json");
    fs::write(&file, v.to_string()).unwrap();
    let args = ["--json", "keep", pr, "--work", w, "--from-json"];
    let r = run(env, &[&args[..], &[file.to_str().unwrap()]].concat());
    serde_json::from_str::<Value>(&r).unwrap()["status"]
        .as_str()
        .unwrap()
        .to_string()
}

/// §FS-revisions.8 item 7 §FS-keep.4 §DF-pr-works-follow-the-newest-observation:
/// a person edits pull request #5's block to add another plan's real work W2,
/// whose commit is in #6 only, and a work no record names. Kept, neither joins
/// #5: each is a `claim_unrecognized` gap on #5 naming its reason, #5's block
/// still names W1 alone, and #6 stays complete. Restoring the description to
/// its first text appends a new observation rather than a `noop`, and #5 is
/// complete again.
#[test]
fn an_edited_block_joins_no_work_and_a_restored_one_clears_it() {
    if !has_git() {
        return;
    }
    let env = Env::new("works-pr-block");
    let app = repo(&env.dir.join("app"), "sha1");
    let plans = env.dir.join("plans");
    scope(&env, &app, &plans, r#"["reviewed-code"]"#);
    let dir = app.to_str().unwrap();
    let base = git(&app, &["rev-parse", "HEAD"]);
    let mut prs = Vec::new();
    for n in [5, 6] {
        let w = run(&env, &["begin", "--repo", dir]);
        git(&app, &["checkout", "-q", "-b", &format!("f{n}"), &base]);
        let head = signed(&app, &format!("c{n}"), &w);
        let id = format!("o/r/t/{n}");
        let review = ["--as", "reviewed", "--review", &id, "--work", &w];
        run(
            &env,
            &[&["keep", &head, "--repo", dir][..], &review[..]].concat(),
        );
        let body = format!("Prose.\n{}\n", run(&env, &["trace", &w, "--format", "pr"]));
        let pr = format!("pr:forge.example/acme/app#{n}");
        assert_eq!(observe(&env, &pr, &w, [&base, &head], &body), "held");
        prs.push((pr, w, head, body));
    }
    let [(p5, w1, h5, body), (p6, w2, ..)] = &prs[..] else {
        unreachable!()
    };
    let (code, t) = gate(&env, p5);
    assert_eq!(code, 0, "{t}");

    let start = "<!-- histor:v1:start -->\n";
    let lines = format!("{start}Histor-Work: {w2}\nHistor-Work: {UNRECORDED}\n");
    let edited = body.replace(start, &lines);
    assert_eq!(observe(&env, p5, w1, [&base, h5], &edited), "held");
    let (code, t) = gate(&env, p5);
    assert_eq!(code, 3, "{t}");
    assert_eq!(works(&t), std::slice::from_ref(w1), "{t}");
    let mut want = vec![
        format!("claim_unrecognized the block names {UNRECORDED}, but the scope has recorded no such work"),
        format!("claim_unrecognized the block names {w2}, but nothing besides the block ties it to the pull request"),
    ];
    want.sort();
    assert_eq!(gaps(&t, p5), want, "{t}");
    let block = run(&env, &["trace", p5, "--format", "pr"]);
    assert_eq!(
        block,
        format!("{start}Histor-Work: {w1}\n<!-- histor:v1:end -->")
    );
    assert_eq!(
        gate(&env, p6).0,
        0,
        "the other plan's pull request is untouched"
    );

    assert_eq!(observe(&env, p5, w1, [&base, h5], body), "held");
    let (code, t) = gate(&env, p5);
    assert_eq!((code, works(&t)), (0, vec![w1.clone()]), "{t}");
    assert_eq!(observe(&env, p5, w1, [&base, h5], body), "noop");
}

/// §FS-revisions.8 item 7 §DF-pr-works-follow-the-newest-observation: a
/// force-push takes W2's commit out of pull request #5, and the newest
/// observation's head no longer carries it, so #5 no longer answers for W2,
/// as the older observation's commits said it did.
#[test]
fn a_commit_the_newest_head_dropped_takes_its_work_out() {
    if !has_git() {
        return;
    }
    let env = Env::new("works-pr-moved");
    let app = repo(&env.dir.join("app"), "sha1");
    scope(&env, &app, &env.dir.join("plans"), r#"["reviewed-code"]"#);
    let dir = app.to_str().unwrap();
    let base = git(&app, &["rev-parse", "HEAD"]);
    git(&app, &["checkout", "-q", "-b", "f"]);
    let mut heads = Vec::new();
    for n in 1..=2 {
        let w = run(&env, &["begin", "--repo", dir]);
        let head = signed(&app, &format!("c{n}"), &w);
        let id = format!("o/r/t/{n}");
        let review = ["--as", "reviewed", "--review", &id, "--work", &w];
        run(
            &env,
            &[&["keep", &head, "--repo", dir][..], &review[..]].concat(),
        );
        heads.push((w, head));
    }
    let [(w1, h1), (w2, h2)] = &heads[..] else {
        unreachable!()
    };
    assert_eq!(observe(&env, PR, w1, [&base, h2], ""), "held");
    let (code, t) = gate(&env, PR);
    let mut both = vec![w1.clone(), w2.clone()];
    both.sort();
    assert_eq!((code, works(&t)), (0, both), "{t}");

    git(
        &app,
        &["reset", "-q", "--hard", h1.trim_start_matches("git:")],
    );
    assert_eq!(observe(&env, PR, w1, [&base, h1], ""), "held");
    let (code, t) = gate(&env, PR);
    assert_eq!((code, works(&t)), (0, vec![w1.clone()]), "{t}");
}

/// §FS-revisions.8 items 6-7 §FS-trace.9 item 7 §DF-unlisted-commits-are-a-gap:
/// pull request #5 carries W2's commit below W1's head. A later keep names a
/// base oid the checkout never fetched, so it cannot list #5's commits: keep
/// reports `commits_undetermined` naming that base, and #5 still answers for
/// W2, partial with that gap, until a keep with a base the checkout has lists
/// them again. Pull request #6, of one commit, is partial while its base is
/// unfetched, and the same JSON kept once it is fetched appends and clears
/// the gap.
#[test]
fn a_keep_that_cannot_list_the_commits_leaves_them_and_a_gap() {
    if !has_git() {
        return;
    }
    let env = Env::new("works-pr-unlisted");
    let app = repo(&env.dir.join("app"), "sha1");
    scope(&env, &app, &env.dir.join("plans"), r#"["reviewed-code"]"#);
    let dir = app.to_str().unwrap();
    let base = git(&app, &["rev-parse", "HEAD"]);
    git(&app, &["checkout", "-q", "-b", "f"]);
    let (w1, w2) = (
        run(&env, &["begin", "--repo", dir]),
        run(&env, &["begin", "--repo", dir]),
    );
    let c2 = signed(&app, "c2", &w2);
    run(&env, &["keep", &c2, "--repo", dir, "--work", &w2]);
    let h1 = signed(&app, "c1", &w1);
    let review = ["--as", "reviewed", "--review", "o/r/t/1", "--work", &w1];
    run(
        &env,
        &[&["keep", &h1, "--repo", dir][..], &review[..]].concat(),
    );
    let mut both = vec![w1.clone(), w2.clone()];
    both.sort();
    assert_eq!(observe(&env, PR, &w1, [&base, &h1], ""), "held");
    let (code, t) = gate(&env, PR);
    assert_eq!((code, works(&t)), (0, both.clone()), "{t}");

    let unfetched = "e".repeat(40);
    let v = json!({
        "state": "OPEN", "body": "", "baseRefName": "main", "baseRefOid": unfetched,
        "headRefName": "f", "headRefOid": h1.trim_start_matches("git:"),
    });
    let file = env.dir.join("pull.json");
    fs::write(&file, v.to_string()).unwrap();
    let args = ["--json", "keep", PR, "--work", &w1, "--from-json"];
    let r = run(&env, &[&args[..], &[file.to_str().unwrap()]].concat());
    let r: Value = serde_json::from_str(&r).unwrap();
    assert_eq!(r["findings"][0]["code"], "commits_undetermined", "{r}");
    let (code, t) = gate(&env, PR);
    assert_eq!((code, works(&t)), (3, both.clone()), "{t}");
    let g = gaps(&t, PR);
    assert_eq!(g.len(), 1, "{t}");
    assert!(
        g[0].starts_with("commits_undetermined the checkout "),
        "{t}"
    );
    assert!(g[0].contains(&format!("lacks its base {unfetched}")), "{t}");

    assert_eq!(observe(&env, PR, &w1, [&base, &h1], ""), "held");
    let (code, t) = gate(&env, PR);
    assert_eq!((code, works(&t)), (0, both), "{t}");

    // The same JSON, once the checkout fetched the base it lacked, appends.
    let other = env.dir.join("other");
    git(&env.dir, &["clone", "-q", dir, other.to_str().unwrap()]);
    git(&other, &["checkout", "-q", "-b", "m", &base]);
    let moved = commit(&other, "m.txt", "m\n", "main moves");
    let p6 = "pr:forge.example/acme/app#6";
    for left in [1, 0] {
        assert_eq!(observe(&env, p6, &w2, [&moved, &c2], ""), "held");
        let (_, t) = gate(&env, p6);
        assert_eq!(gaps(&t, p6).len(), left, "{t}");
        git(&app, &["fetch", "-q", other.to_str().unwrap(), "m"]);
    }
}
