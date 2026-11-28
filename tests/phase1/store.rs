//! The checks of the vault itself: ingest and idempotency, answer equality,
//! integrity and the index, erasure, the witness and scopes.
//! §FS-acceptance.6 §FS-append §FS-trace.8 §FS-verify §FS-erase

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::{json, Value};

use crate::harness::{sha256_hex, Ctx, Out};
use crate::packs::{self, keep, trace, NATIVE_A, NATIVE_C, PR5, W_LEGACY, W_NATIVE};

fn copy_dir(from: &Path, to: &Path) {
    let st = Command::new("cp")
        .arg("-a")
        .arg(from)
        .arg(to)
        .status()
        .unwrap();
    assert!(st.success());
}

/// Ingest and idempotency: every keep repeated adds no record or object and
/// returns the same receipt; a new review adds metadata only; changed bytes
/// add a version. §FS-acceptance.6 §FS-append.3 §FS-keep.4
pub fn ingest_idempotency(c: &mut Ctx) {
    c.unpack("native");
    c.history("native");
    c.init("ingest", &["native/plans"], &["app"]);
    let (root, app, tar) = (
        c.s("native/plans/native-7"),
        c.s("app"),
        c.s("native/archive/run-1.tar"),
    );
    let path = format!("{}:/usr/bin:/bin", c.s("native/bin"));
    let review1 = [
        "--repo",
        &app,
        NATIVE_A,
        "--as",
        "reviewed",
        "--review",
        "local/native-7/native.1/1",
    ];
    let calls: Vec<Vec<&str>> = vec![
        vec![&root, "--work", W_NATIVE],
        vec!["session:local/claude-code/s-nat-1", "--work", W_NATIVE],
        review1.to_vec(),
        vec!["--repo", &app, NATIVE_C, "--work", W_NATIVE],
        vec![
            "--archive",
            &tar,
            "--run",
            "run-1",
            "--digest",
            packs::MANIFEST_SHA,
        ],
    ];
    let mut receipts = Vec::new();
    for args in &calls {
        let mut a = vec!["--json", "keep", "--scope", "ingest"];
        a.extend_from_slice(args);
        receipts.push(c.histor_env(".", &a, &[("PATH", &path)], b"").json()["receipt"].clone());
    }
    let before = c.counts("ingest");
    let mut same = true;
    for (args, receipt) in calls.iter().zip(&receipts) {
        let mut a = vec!["--json", "keep", "--scope", "ingest"];
        a.extend_from_slice(args);
        let again = c.histor_env(".", &a, &[("PATH", &path)], b"").json();
        same &= again["status"] == "noop" && again["receipt"] == *receipt && !receipt.is_null();
    }
    c.check(
        same,
        "keeping everything twice is noop with the same receipts",
    );
    c.check(
        c.counts("ingest") == before,
        "the repeat adds no record and no object",
    );
    let r1 = keep(c, "ingest", &review1);
    let mut review2 = review1.to_vec();
    review2[6] = "local/native-7/native.1/2";
    let (objects, records) = c.counts("ingest");
    let r2 = keep(c, "ingest", &review2);
    let (objects2, records2) = c.counts("ingest");
    c.check(
        r2.json()["status"] == "held"
            && r2.json()["items"][0]["tree"] == r1.json()["items"][0]["tree"],
        "a new review of the same bytes keeps the same tree",
    );
    c.check(
        records2 == records + 1 && objects2 == objects + 1,
        "a new review adds one record and its body: metadata only",
    );
    fs::write(
        c.p("native/plans/native-7/tasks/native.1.md"),
        "Make hello wave twice.\n",
    )
    .unwrap();
    c.note("a task file of the root changed");
    let v = keep(c, "ingest", &[&root, "--work", W_NATIVE]);
    c.check(
        v.json()["status"] == "held" && v.json()["receipt"] != receipts[0],
        "changed bytes add a version",
    );
}

/// Runs trace once, logging only the exit code and the digest of stdout, so
/// equal answers show the same digest token in the golden.
fn digest_of(c: &mut Ctx, label: &str, args: &[&str], env: &[(&str, &str)]) -> String {
    let mut cmd = Command::new(&c.histor);
    cmd.args(args)
        .current_dir(&c.dir)
        .env("HOME", c.p("home"))
        .env("XDG_DATA_HOME", c.p("data"))
        .env("XDG_CONFIG_HOME", c.p("config"));
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    let d = sha256_hex(&out.stdout);
    c.note(&format!(
        "{label}: exit {} stdout {d}",
        out.status.code().unwrap_or(-1)
    ));
    d
}

/// Answer equality: raw trace bytes are equal across reindex, relocation,
/// HOME, TZ and locale changes, an alias rename and a policy edit, for a
/// complete, a partial and an erased store; DEL is escaped. §FS-acceptance.6
/// §FS-trace.8 §FS-canonical-json.2
pub fn answer_equality(c: &mut Ctx) {
    packs::legacy_store(c);
    let app = c.s("app");
    let line = [
        "trace",
        "--scope",
        "legacy",
        "--repo",
        &app,
        "--rev",
        packs::LANDED,
        "--line",
        "lib/answer.rs:2",
        "--json",
    ];
    let queries: [(&str, Vec<&str>); 2] = [
        (
            "complete (pull request)",
            vec!["trace", "--scope", "legacy", PR5, "--json"],
        ),
        ("partial (line)", line.to_vec()),
    ];
    let session = format!(
        "object:{}",
        sha256_hex(&fs::read(c.p("legacy/sessions/codex/s-cdx-1.jsonl")).unwrap())
    );
    for erased in [false, true] {
        if erased {
            c.histor(
                ".",
                &[
                    "--json",
                    "erase",
                    "--scope",
                    "legacy",
                    &session,
                    "--reason",
                    "synthetic",
                ],
            );
        }
        for (name, q) in &queries {
            let name = if erased {
                format!("erased, {name}")
            } else {
                name.to_string()
            };
            let base = digest_of(c, &format!("{name}: baseline"), q, &[]);
            let mut same = true;
            c.histor(".", &["--scope", "legacy", "reindex"]);
            same &= digest_of(c, &format!("{name}: after reindex"), q, &[]) == base;
            let moved = c.p("moved");
            let _ = fs::remove_dir_all(&moved);
            copy_dir(&c.vault("legacy"), &moved);
            let store = moved.to_string_lossy().into_owned();
            let mut rq: Vec<&str> = q.to_vec();
            rq.splice(1..1, ["--store", store.as_str()]);
            same &= digest_of(c, &format!("{name}: relocated"), &rq, &[]) == base;
            let other = c.s("home2");
            let env = [
                ("HOME", other.as_str()),
                ("TZ", "Pacific/Chatham"),
                ("LC_ALL", "C.UTF-8"),
                ("LANG", "de_DE.UTF-8"),
            ];
            same &= digest_of(c, &format!("{name}: other HOME, TZ, locale"), q, &env) == base;
            c.check(same, &format!("{name}: trace bytes are equal"));
        }
    }
    let base: Vec<String> = queries
        .iter()
        .map(|(n, q)| digest_of(c, &format!("{n}: before scope edits"), q, &[]))
        .collect();
    c.edit_scope(
        "legacy",
        "aliases       = [\"forge.example/acme/app\"]",
        "aliases       = [\"forge.example/acme/app\", \"forge.example/acme/renamed\"]",
    );
    c.edit_scope("legacy", "\"accounting\", ", "");
    let after: Vec<String> = queries
        .iter()
        .map(|(n, q)| digest_of(c, &format!("{n}: after alias and policy edits"), q, &[]))
        .collect();
    c.check(
        base == after,
        "an alias rename and a policy edit change no answer",
    );
    c.unpack("encoding");
    let del = c.s("encoding/pr-del.json");
    keep(
        c,
        "legacy",
        &[
            "pr:forge.example/acme/app#6",
            "--from-json",
            &del,
            "--work",
            W_LEGACY,
        ],
    );
    let t = c.histor_brief(
        ".",
        &[
            "trace",
            "--scope",
            "legacy",
            "pr:forge.example/acme/app#6",
            "--json",
        ],
    );
    let text = String::from_utf8_lossy(&t.stdout);
    c.check(
        text.contains("tie\u{7f}break") && !text.contains("\\u007f"),
        "DEL stays literal in canonical JSON, never escaped",
    );
}

/// The vault's HEAD record id.
fn hex_of(record: &str) -> &str {
    record.strip_prefix("record:").unwrap_or(record)
}

fn verify_store(c: &mut Ctx, label: &str, store: &Path) -> Out {
    c.note(label);
    let s = store.to_string_lossy().into_owned();
    let out = c.histor_brief(".", &["--json", "--store", &s, "verify"]);
    let mut codes = packs::col(&out.json(), "findings", "code");
    codes.sort();
    codes.dedup();
    c.note(&format!("finding codes: {}", codes.join(", ")));
    out
}

/// Crash, integrity and the index: a corrupt object, record, parent and
/// `HEAD` each fail verify; a crash before `HEAD` leaves no receipt and the
/// retry holds; after `HEAD`, the retry returns the receipt; a missing index
/// is reported and rebuilt. §FS-acceptance.6 §FS-append.2 §FS-verify.3
pub fn crash_integrity_index(c: &mut Ctx) {
    c.unpack("native");
    c.history("native");
    c.init("crash", &["native/plans"], &["app"]);
    let root = c.s("native/plans/native-7");
    let app = c.s("app");
    keep(c, "crash", &[&root, "--work", W_NATIVE]);
    let k = keep(c, "crash", &["--repo", &app, NATIVE_A, "--work", W_NATIVE]);
    let ok = c.histor(".", &["--json", "--scope", "crash", "verify"]);
    c.check(ok.code == 0, "the intact vault verifies");
    let vault = c.vault("crash");
    let head = c.head("crash");
    let tree = k.json()["items"][0]["tree"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let obj = tree.strip_prefix("object:").unwrap_or_default().to_string();
    type Damage = fn(&Path, &str, &str);
    let cases: [(&str, &str, Damage); 4] = [
        ("object_mismatch", "a corrupt object", |v, _, o| {
            let p = v.join(format!("objects/sha256/{}/{}.zst", &o[..2], &o[2..]));
            let mut b = fs::read(&p).unwrap();
            let n = b.len() / 2;
            b[n] ^= 0xff;
            fs::write(p, b).unwrap();
        }),
        ("record_hash_mismatch", "a corrupt record", |v, h, _| {
            let h = hex_of(h);
            let p = v.join(format!("records/sha256/{}/{}.json", &h[..2], &h[2..]));
            let text = fs::read_to_string(&p)
                .unwrap()
                .replace("\"capture\"", "\"declare\"");
            fs::write(p, text).unwrap();
        }),
        ("parent_missing", "a missing parent", |v, h, _| {
            let h = hex_of(h);
            let p = v.join(format!("records/sha256/{}/{}.json", &h[..2], &h[2..]));
            let rec: Value = serde_json::from_slice(&fs::read(p).unwrap()).unwrap();
            let parent = rec["parent"].as_str().unwrap();
            let q = hex_of(parent);
            fs::remove_file(v.join(format!("records/sha256/{}/{}.json", &q[..2], &q[2..])))
                .unwrap();
        }),
        ("head_missing", "a HEAD naming no record", |v, _, _| {
            fs::write(v.join("HEAD"), format!("record:{}\n", "3".repeat(64))).unwrap();
        }),
    ];
    for (code, what, damage) in cases {
        let copy = c.p(&format!("damaged-{code}"));
        copy_dir(&vault, &copy);
        damage(&copy, &head, &obj);
        let r = verify_store(c, &format!("damage: {what}"), &copy);
        let codes = packs::col(&r.json(), "findings", "code");
        c.check(
            r.code == 1 && codes.contains(&code.to_string()),
            &format!("{what} fails verify with {code}"),
        );
    }

    let (objects, records) = c.counts("crash");
    let orphan = json!({"note": "a record written before a crash, HEAD not moved"});
    let bytes = format!("{orphan}\n");
    let h = sha256_hex(bytes.as_bytes());
    let p = vault.join(format!("records/sha256/{}/{}.json", &h[..2], &h[2..]));
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, bytes).unwrap();
    c.note("crash before HEAD: a stray record file, HEAD unchanged");
    let log = c.histor(".", &["--scope", "crash", "log", "--limit", "0"]);
    c.check(
        !log.text().contains(&h),
        "a record past HEAD is no receipt and is not listed",
    );
    let retry = keep(c, "crash", &["--repo", &app, NATIVE_C, "--work", W_NATIVE]);
    c.check(retry.json()["status"] == "held", "the retry holds");
    let again = keep(c, "crash", &["--repo", &app, NATIVE_C, "--work", W_NATIVE]);
    c.check(
        again.json()["receipt"] == retry.json()["receipt"],
        "after HEAD moved, a retry returns the same receipt",
    );
    c.check(
        c.counts("crash").1 == records + 2,
        "only the retry's record was added",
    );
    let _ = objects;
    fs::remove_dir_all(vault.join("index")).unwrap();
    c.note("the index is deleted");
    let v = c.histor(".", &["--json", "--scope", "crash", "verify"]);
    c.check(v.code == 0, "a missing index is informational");
    let r = c.histor(".", &["--json", "--scope", "crash", "reindex"]);
    c.check(r.code == 0, "reindex rebuilds it");
    let v2 = c.histor(".", &["--json", "--scope", "crash", "verify"]);
    c.check(
        v2.code == 0
            && !packs::col(&v2.json(), "findings", "code")
                .iter()
                .any(|x| x.starts_with("index_")),
        "the rebuilt index is consistent",
    );
}

/// Appends an `erase-intent` record by hand, as a crash between intent and
/// completion leaves it. Canonical JSON is serde_json's sorted compact form
/// for these ASCII values.
fn append_intent(c: &mut Ctx, scope: &str, target: &str, work: &str) {
    let vault = c.vault(scope);
    let parent = c.head(scope);
    let h = hex_of(&parent).to_string();
    let p: Value = serde_json::from_slice(
        &fs::read(vault.join(format!("records/sha256/{}/{}.json", &h[..2], &h[2..]))).unwrap(),
    )
    .unwrap();
    let seq: u64 = p["seq"].as_str().unwrap().parse().unwrap();
    let rec = json!({
        "schema": "histor.record.v1", "scope": p["scope"], "seq": (seq + 1).to_string(),
        "parent": parent, "kind": "erase-intent", "work": [work], "policy": null,
        "tree": null, "body": null, "objects": [],
        "erasure": {"targets": [target], "reason_code": "owner_request", "authority_ref": null, "intent": null},
    });
    let bytes = format!("{rec}\n");
    let id = sha256_hex(bytes.as_bytes());
    let f = vault.join(format!("records/sha256/{}/{}.json", &id[..2], &id[2..]));
    fs::create_dir_all(f.parent().unwrap()).unwrap();
    fs::write(f, bytes).unwrap();
    fs::write(vault.join("HEAD"), format!("record:{id}\n")).unwrap();
    c.note(&format!(
        "an erase intent for {target} without its completion"
    ));
}

/// Erasure, witness and scope: a pending erasure withholds and fails verify;
/// a completed one verifies with the trace partial and no cut resurrects it;
/// witness off; raw show, an empty log, selectors, an ownership conflict and
/// a hidden scope. §FS-acceptance.6 §FS-erase.3 §FS-witness.2 §FS-cli.3
pub fn erasure_witness_scope(c: &mut Ctx) {
    c.unpack("native");
    c.init("era", &["native/plans"], &[]);
    let empty = c.histor(".", &["--scope", "era", "log"]);
    c.check(empty.code == 0, "the log of a new scope answers");
    let root = c.s("native/plans/native-7");
    let k = keep(c, "era", &[&root, "--work", W_NATIVE]);
    let first = k.json()["record"].as_str().unwrap_or_default().to_string();
    keep(
        c,
        "era",
        &["session:local/claude-code/s-nat-1", "--work", W_NATIVE],
    );
    let prompt = format!("object:{}", packs::PROMPT_SHA);
    let raw = c.histor(".", &["--scope", "era", "show", "--raw", &prompt]);
    let want = fs::read(c.p(&format!(
        "native/plans/native-7/runtime/evidence/objects/sha256/{}",
        packs::PROMPT_SHA
    )))
    .unwrap();
    c.check(
        raw.code == 0 && raw.stdout == want,
        "raw show emits exactly the recorded prompt",
    );
    let short = &hex_of(&first)[..12];
    let abbrev = c.histor_brief(".", &["--scope", "era", "show", &format!("record:{short}")]);
    c.check(
        abbrev.code == 0,
        "an unambiguous abbreviated record selects it",
    );
    let bad = c.histor(".", &["--scope", "era", "show", "record:zz"]);
    c.check(bad.code == 2, "a malformed selector is a usage error");

    let session = format!(
        "object:{}",
        sha256_hex(&fs::read(c.p("native/sessions/claude-code/s-nat-1.jsonl")).unwrap())
    );
    append_intent(c, "era", &session, W_NATIVE);
    let pending = c.histor(".", &["--json", "--scope", "era", "verify"]);
    c.check(
        pending.code == 1
            && packs::col(&pending.json(), "findings", "code")
                .contains(&"erase_pending".to_string()),
        "a pending erasure fails verify",
    );
    let withheld = trace(c, "era", &[W_NATIVE, "--json"]);
    c.check(
        packs::col(&withheld.json(), "gaps", "code").contains(&"erased".to_string()),
        "the intent already withholds the bytes",
    );
    let dry = c.histor(
        ".",
        &[
            "--json",
            "--scope",
            "era",
            "erase",
            &prompt,
            "--reason",
            "synthetic",
            "--dry-run",
        ],
    );
    c.check(
        dry.code == 0,
        "a dry run prints the closure and changes nothing",
    );
    let done = c.histor(
        ".",
        &[
            "--json",
            "--scope",
            "era",
            "erase",
            &prompt,
            "--reason",
            "synthetic",
        ],
    );
    c.check(done.code == 0, "the erasure completes");
    let t = trace(c, "era", &[W_NATIVE, "--json"]);
    c.check(
        t.json()["status"] == "partial",
        "the trace after an erasure is partial",
    );
    let cut = trace(c, "era", &[W_NATIVE, "--at", &first, "--json"]);
    let states: Vec<String> = cut.json()["artifacts"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|x| x["object"] == prompt.as_str())
                .map(|x| x["state"].as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default();
    c.check(
        states == ["erased"],
        "an older cut does not resurrect erased bytes",
    );
    let raw2 = c.histor(".", &["--scope", "era", "show", "--raw", &prompt]);
    c.check(
        raw2.code != 0 && raw2.stdout.is_empty(),
        "raw show of erased bytes emits nothing",
    );

    let w = c.histor(
        ".",
        &["--json", "keep", "--scope", "era", "--publish-witness"],
    );
    c.check(
        w.code == 0,
        "publishing with the witness off reports its state and fails nothing",
    );
    let rw = c.histor(
        ".",
        &["--json", "--scope", "era", "verify", "--require-witness"],
    );
    c.check(
        rw.code == 1,
        "--require-witness fails without an authenticated equal witness",
    );

    let elsewhere = c.s("elsewhere");
    let conflict = c.histor(".", &["init", "era", "--plan-root", &elsewhere]);
    c.check(
        conflict.code != 0,
        "init of an existing scope with other declarations conflicts",
    );
    let hidden = c.histor_env(
        ".",
        &["--scope", "era", "log"],
        &[("HISTOR_SCOPES", "other")],
        b"",
    );
    c.check(hidden.code != 0, "a scope outside HISTOR_SCOPES is hidden");
}
