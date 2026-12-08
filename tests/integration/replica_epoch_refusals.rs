//! How a reader refuses a replica epoch whose control fails, past the cases
//! of `replica_epoch_readers` (§FS-replica.11 item 5, §FS-scope-file.3
//! item 6, §FS-verify.2 item 5, §FS-restore.6): a read among several
//! scopes never answers from the others, `keep` and `erase` move no
//! `HEAD`, a genuine record of another epoch does not pass, a relative
//! `control` is refused, the verifier sees only a private copy, a FIFO or a
//! symlink is refused at once, and a package's evidence is streamed whole.

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::{json, Value};

use crate::common::{canonical, head, sha256, Run};
use crate::replica_epoch_readers::{findings, oid, reader_verifier, Epoch, X};
use crate::replica_peer::script;

/// `(exit, error code)` of a run.
fn refused(r: &Run) -> (i32, Value) {
    (r.code, r.error()["code"].clone())
}

fn invalid() -> (i32, Value) {
    (1, json!("epoch_control_invalid"))
}

/// Rewrites the scope file's `[replica]` table with `lines`.
fn table(e: &Epoch, lines: &str) {
    let file = e.env.scope_file("demo");
    let text = fs::read_to_string(&file).unwrap();
    let text = text.split("\n[replica]\n").next().unwrap().to_string();
    fs::write(&file, text + "\n[replica]\n" + lines).unwrap();
}

/// `restore --scope demo --scope-image --to <to>`.
fn image(e: &Epoch, to: &Path) -> Run {
    let to = to.to_str().unwrap();
    e.histor(&[
        "--json",
        "restore",
        "--scope",
        "demo",
        "--scope-image",
        "--to",
        to,
    ])
}

/// Whether anything was published at `to` or left staging beside it.
fn nothing_at(e: &Epoch, to: &Path) -> bool {
    let staging = fs::read_dir(&e.env.dir).unwrap().any(|f| {
        let name = f.unwrap().file_name();
        name.to_string_lossy().contains("histor-staging")
    });
    !to.exists() && !staging
}

/// §FS-replica.11 item 5: with a second authorized scope, `show`, `trace`
/// and `restore` that resolve their scope among both refuse
/// `epoch_control_invalid` once the epoch's control fails, and never answer
/// from the other scope; `keep` and `erase` refuse so too, and no `HEAD`
/// moves.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_failing_control_refuses_reads_among_several_scopes_and_writes() {
    let e = Epoch::new("epoch-refuse-many");
    e.env.init("work");
    let x = oid(X);
    assert_eq!(e.histor(&["--json", "show", &x]).error()["code"], "erased");
    fs::write(e.dir.join("epoch.json.sig"), "0".repeat(64)).unwrap();
    let tip = head(&e.vault);
    let to = e.env.dir.join("restored");
    let to_s = to.to_str().unwrap();
    let root = e.env.dir.join("plans/p1");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("p.rhei.md"), "# Plan\n").unwrap();
    let root = root.to_str().unwrap();
    let runs: [&[&str]; 5] = [
        &["show", &x],
        &["trace", &e.rx],
        &["restore", &e.rx, "--to", to_s],
        &["--scope", "demo", "--offline", "keep", root],
        &["--scope", "demo", "erase", &x, "--reason", "carried"],
    ];
    for args in runs {
        let r = e.histor(&[&["--json"][..], args].concat());
        assert_eq!(refused(&r), invalid(), "{args:?}: {}", r.out());
    }
    assert_eq!(head(&e.vault), tip, "no HEAD moves");
    assert!(!to.exists());
}

/// §FS-replica.11 item 5 §FS-scope-file.3 item 6: epoch 1's genuine,
/// signed record in the directory of epoch 2 binds another epoch than the
/// scope file pins: verify fails with that alone, reads and the package
/// refuse. A relative `control`, though it would resolve from where histor
/// runs, refuses as usage.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_record_of_another_epoch_or_a_relative_control_does_not_pass() {
    let e = Epoch::new("epoch-pinned");
    let one = canonical(&json!({
        "schema": "histor.epoch.v1", "scope": e.scope, "old_epoch": null, "old_head": null,
        "receipted": null, "corrected": null, "epoch": "1", "endpoint": "demo-m1.e1",
        "rejected": [], "carried": [],
    }));
    fs::write(e.dir.join("epoch.json"), &one).unwrap();
    fs::write(e.dir.join("epoch.json.sig"), sha256(&one)).unwrap();
    let v = e.histor(&["--json", "verify", "--scope", "demo"]);
    assert_eq!(v.code, 1, "{}", v.out());
    assert_eq!(
        findings(&v),
        vec![("epoch_control_invalid".into(), Value::Null)]
    );
    let show = e.histor(&["--json", "show", "--scope", "demo", &oid(X)]);
    assert_eq!(refused(&show), invalid(), "never bytes_missing");
    let to = e.env.dir.join("package");
    assert_eq!(refused(&image(&e, &to)), invalid());
    assert!(nothing_at(&e, &to));
    fs::write(e.dir.join("epoch.json"), &e.control).unwrap();
    fs::write(e.dir.join("epoch.json.sig"), sha256(&e.control)).unwrap();
    let pin = reader_verifier();
    table(
        &e,
        &format!("control = \"epoch-dir\"\ncontrol_verifier = \"{pin}\"\nepoch = 2\n"),
    );
    let v = e.histor(&["--json", "verify", "--scope", "demo"]);
    assert_eq!(refused(&v), (2, json!("usage")));
}

/// §FS-replica.11 item 5: the verifier runs on a private copy, never on the
/// epoch directory, and the copy is gone once the read is done.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn the_verifier_sees_only_a_private_copy() {
    let e = Epoch::new("epoch-private");
    let log = e.env.dir.join("verified.log");
    let pin = script(&format!(
        "#!/bin/sh\n/bin/echo \"$1\" >> {}\n[ \"$(/usr/bin/sha256sum < \"$1\" | \
         /usr/bin/cut -d ' ' -f 1)\" = \"$(/bin/cat \"$1.sig\")\" ]\n",
        log.display()
    ));
    let dir = e.dir.display();
    table(
        &e,
        &format!("control = \"{dir}\"\ncontrol_verifier = \"{pin}\"\nepoch = 2\n"),
    );
    let v = e.histor(&["--json", "verify", "--scope", "demo"]);
    assert_eq!(v.code, 0, "{}", v.out());
    let text = fs::read_to_string(&log).unwrap();
    let paths: Vec<&Path> = text.lines().map(Path::new).collect();
    assert_eq!(paths.len(), 1, "{text}");
    assert!(!paths[0].starts_with(&e.dir), "{text}");
    assert!(paths[0].ends_with("epoch.json"), "{text}");
    assert!(!paths[0].parent().unwrap().exists(), "the copy is removed");
}

/// §FS-verify.2 item 5: a failing control is verify's only finding, even
/// beside a witness file whose checkpoint names another scope.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_failing_control_is_verify_s_only_finding_beside_a_witness() {
    let e = Epoch::new("epoch-witness");
    fs::remove_file(e.dir.join("epoch.json")).unwrap();
    let point = json!({"schema": "histor.witness.v1", "scope": "f".repeat(32), "seq": "0",
                       "head": head(&e.vault), "previous": null});
    let file = e.env.dir.join("other.jsonl");
    fs::write(&file, canonical(&point)).unwrap();
    let w = file.to_str().unwrap();
    let v = e.histor(&["--json", "verify", "--scope", "demo", "--witness-file", w]);
    assert_eq!(v.code, 1, "{}", v.out());
    assert_eq!(
        findings(&v),
        vec![("epoch_control_invalid".into(), Value::Null)]
    );
}

/// §FS-restore.6: a package whose control's signature fails, or that names
/// another scope, is refused before anything is staged, as is one whose
/// witness file is a FIFO; a FIFO or a symlink at `epoch.json` fails verify
/// at once; and a witness file past any fixed size is copied whole.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_package_is_refused_unless_every_file_is_a_verified_regular_one() {
    let e = Epoch::new("epoch-package-refused");
    let other = String::from_utf8(e.control.clone())
        .unwrap()
        .replace(&e.scope, &"f".repeat(32));
    let (control, sig) = (e.dir.join("epoch.json"), e.dir.join("epoch.json.sig"));
    let restore = || {
        fs::write(&control, &e.control).unwrap();
        fs::write(&sig, sha256(&e.control)).unwrap();
    };
    let fifo = |p: &Path| {
        let _ = fs::remove_file(p);
        assert!(Command::new("mkfifo").arg(p).status().unwrap().success());
    };
    let cases: [(&str, &dyn Fn()); 3] = [
        ("a bad signature", &|| {
            fs::write(&sig, "0".repeat(64)).unwrap()
        }),
        ("another scope", &|| {
            fs::write(&control, &other).unwrap();
            fs::write(&sig, sha256(other.as_bytes())).unwrap();
        }),
        ("a FIFO witness", &|| fifo(&e.dir.join("witness.jsonl"))),
    ];
    for (case, make) in cases {
        make();
        let to = e.env.dir.join("package");
        assert_eq!(refused(&image(&e, &to)), invalid(), "{case}");
        assert!(nothing_at(&e, &to), "{case}");
        restore();
    }
    let witness = e.dir.join("witness.jsonl");
    fs::remove_file(&witness).unwrap();
    let cases: [(&str, &dyn Fn()); 2] = [
        ("a FIFO", &|| fifo(&control)),
        ("a symlink", &|| {
            fs::remove_file(&control).unwrap();
            fs::write(e.dir.join("real.json"), &e.control).unwrap();
            std::os::unix::fs::symlink(e.dir.join("real.json"), &control).unwrap();
        }),
    ];
    for (case, make) in cases {
        make();
        let v = e.histor(&["--json", "verify", "--scope", "demo"]);
        assert_eq!(v.code, 1, "{case}: {}", v.out());
        assert_eq!(
            findings(&v),
            vec![("epoch_control_invalid".into(), Value::Null)]
        );
        fs::remove_file(&control).unwrap();
        restore();
    }
    let big = fs::File::create(&witness).unwrap();
    big.set_len((64 << 20) + 1).unwrap();
    let to = e.env.dir.join("package");
    let r = image(&e, &to);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let copied = fs::metadata(to.join("epoch/witness.jsonl")).unwrap();
    assert_eq!(copied.len(), (64 << 20) + 1);
}
