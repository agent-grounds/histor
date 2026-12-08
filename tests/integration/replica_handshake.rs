//! `histor replica receive` up to its state frames, against a synthetic
//! home: the fixed argv, the umask, the enrollment, the session lock, the
//! hello and each offered scope's verdict. Only a `failpoints` build reads
//! the self-owned enrollment a test can write, so the sessions run there.

use std::process::{Child, Command, Stdio};
use std::time::Duration;

use crate::replica_peer::{exits_within, offered, read_only, session, Home, Received};

const LIMIT: Duration = Duration::from_secs(20);

/// Starts `cmd` with its stdin held open and nothing written to it.
fn spawn_idle(cmd: &mut Command) -> (Child, std::process::ChildStdin) {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take().unwrap();
    (child, stdin)
}

/// What came out of a child that exited.
fn output(child: Child) -> Received {
    let out = child.wait_with_output().unwrap();
    Received {
        code: out.status.code().unwrap_or(-1),
        frames: crate::replica_peer::frames(&out.stdout),
        stderr: out.stderr,
    }
}

/// `receive` under `umask`, set by the shell that execs it.
fn under_umask(h: &Home, umask: &str) -> Command {
    let mut cmd = Command::new("sh");
    cmd.arg("-c")
        .arg(format!("umask {umask}; exec \"$0\" \"$@\""))
        .arg(env!("CARGO_BIN_EXE_histor"))
        .args(["replica", "receive", "--enrollment"])
        .arg(&h.enrollment)
        .current_dir(&h.env.dir);
    cmd
}

/// §FS-replica.1 item 2: an extra argument, and each global option but
/// `--offline`, exit 2 before a byte of stdin is read: the peer never
/// writes, and the process ends anyway.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_extra_argument_or_a_global_option_exits_2_before_reading_stdin() {
    let h = Home::new("rx-argv");
    h.enroll(&[]);
    let e = h.enrollment.to_str().unwrap();
    for args in [
        vec!["replica", "receive", "--enrollment", e, "extra"],
        vec!["--scope", "work", "replica", "receive", "--enrollment", e],
        vec!["--store", "/srv/x", "replica", "receive", "--enrollment", e],
        vec!["--json", "replica", "receive", "--enrollment", e],
        vec!["--format", "json", "replica", "receive", "--enrollment", e],
    ] {
        let (mut child, _stdin) = spawn_idle(&mut h.env.command(&args));
        assert_eq!(exits_within(&mut child, LIMIT), Some(2), "{args:?}");
        assert!(output(child).frames.is_empty(), "{args:?}");
    }
}

/// §FS-replica.1 item 2 §FS-replica.2 item 4: `SSH_ORIGINAL_COMMAND` is
/// never read, and neither it nor a locale the peer passes reaches the
/// control verifier, which accepts only home's fixed environment.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn ssh_original_command_changes_nothing() {
    let h = Home::new("rx-ssh");
    const A: &str = "0123456789abcdef0123456789abcdef";
    h.enroll(&[A]);
    let offer = || session(vec![offered(A, None, &[])]);
    let plain = h.receive(&mut h.command(&[]), offer());
    let mut cmd = h.command(&[]);
    cmd.env("SSH_ORIGINAL_COMMAND", "rm -rf /")
        .env("LC_ALL", "/peer/locale");
    let forced = h.receive(&mut cmd, offer());
    if cfg!(feature = "failpoints") {
        assert_eq!(plain.code, 0, "{}", plain.error_text());
        assert_eq!(plain.states()[0]["verdict"], "noop");
    } else {
        assert_eq!(plain.code, 2);
    }
    assert_eq!(
        (plain.code, plain.frames, plain.stderr),
        (forced.code, forced.frames, forced.stderr)
    );
    assert!(h.tree.is_dir());
}

/// §FS-replica.2 items 1-2: no enrollment, a self-owned writable one, one
/// behind a symlink, and in a release build any self-owned one, are
/// `usage`, exit 2, with no frame.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_missing_or_self_owned_enrollment_is_usage_with_no_frame() {
    let h = Home::new("rx-enroll");
    let refused = |h: &Home| {
        let r = h.receive(&mut h.command(&[]), session(vec![]));
        assert_eq!((r.code, r.frames.len()), (2, 0));
        assert_eq!(r.error()["code"], "usage");
    };
    refused(&h);
    h.enroll(&[]);
    let text = std::fs::read(&h.enrollment).unwrap();
    if !cfg!(feature = "failpoints") {
        refused(&h);
    }
    let real = h.enrollment.with_extension("real");
    read_only(&real, &text);
    std::fs::remove_file(&h.enrollment).unwrap();
    std::os::unix::fs::symlink(&real, &h.enrollment).unwrap();
    refused(&h);
    std::fs::remove_file(&h.enrollment).unwrap();
    std::fs::write(&h.enrollment, &text).unwrap();
    refused(&h);
}

/// §FS-replica.1 item 2: a umask that masks any bit of 0750, the group's
/// read or search or the owner's read, write or search, refuses before
/// stdin is read; 022, 027 and 007 go on to the enrollment.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_umask_masking_a_bit_of_0750_refuses_before_reading_stdin() {
    let h = Home::new("rx-umask");
    h.enroll(&[]);
    let umask = |r: &Received| r.error_text().contains("the umask masks a bit of 0750");
    for mask in ["077", "050", "400", "200", "100"] {
        let (mut child, _stdin) = spawn_idle(&mut under_umask(&h, mask));
        assert_eq!(exits_within(&mut child, LIMIT), Some(2), "{mask}");
        let r = output(child);
        assert!(r.frames.is_empty() && umask(&r), "{mask}");
    }
    for mask in ["022", "027", "007"] {
        let r = h.receive(&mut under_umask(&h, mask), session(vec![]));
        assert!(!umask(&r), "{mask}");
        assert_eq!(
            r.code,
            if cfg!(feature = "failpoints") { 0 } else { 2 },
            "{mask}"
        );
    }
}

#[cfg(feature = "failpoints")]
pub mod sessions {
    use std::time::Instant;

    use serde_json::{json, Value};

    use super::{spawn_idle, LIMIT};
    use crate::replica_peer::{
        exits_within, frame, hello, json, offered, read_only, session, verifier, Home, HELLO,
        REFUSED, STATE,
    };

    const A: &str = "0123456789abcdef0123456789abcdef";

    fn refused(code: &str) -> (u8, Value) {
        (
            REFUSED,
            json!({"scope": null, "code": code, "detail": null}),
        )
    }

    /// §FS-replica.2 item 3: an entry missing `max_record_bytes` makes the
    /// enrollment invalid: `usage`, exit 2, no frame.
    #[cfg_attr(not(feature = "replica-proof"), test)]
    pub fn an_enrollment_missing_a_limit_is_refused() {
        let h = Home::new("rx-limit");
        let text = h
            .enrollment_text(&[A], &verifier())
            .replace("max_record_bytes = 65536\n", "");
        read_only(&h.enrollment, text.as_bytes());
        let r = h.receive(&mut h.command(&[]), session(vec![]));
        assert_eq!(
            (r.code, r.frames.len(), r.error()["code"].as_str()),
            (2, 0, Some("usage"))
        );
    }

    /// Runs `cmd` with its input held open and nothing sent: it must end
    /// within the limit on its own, having read no frame.
    fn unread(cmd: &mut std::process::Command) -> crate::replica_peer::Received {
        let (mut child, stdin) = spawn_idle(cmd);
        let code = exits_within(&mut child, LIMIT);
        drop(stdin);
        let r = super::output(child);
        assert_eq!(code, Some(r.code), "it ended on its own");
        r
    }

    /// §FS-replica.2 item 5: a uid no unretired entry names is a session
    /// `refused{scope_forbidden}`, exit 1, not a usage error, sent before
    /// any frame is read: the peer has sent nothing. A retired entry's
    /// refusal is a line of its tree's sessions ledger.
    #[cfg_attr(not(feature = "replica-proof"), test)]
    pub fn a_retired_or_unknown_uid_is_refused_scope_forbidden_exit_1() {
        let h = Home::new("rx-uid");
        let text = h.enrollment_text(&[A], &verifier());
        let uid = format!("uid = {}", h.uid());
        for (t, logged) in [
            (text.replace(&uid, &format!("uid = {}", h.uid() + 1)), 0),
            (text.replace("retired = false", "retired = true"), 1),
        ] {
            read_only(&h.enrollment, t.as_bytes());
            let r = unread(&mut h.command(&[]));
            assert_eq!((r.code, &r.frames), (1, &vec![refused("scope_forbidden")]));
            assert_eq!(r.error()["code"], "scope_forbidden");
            let lines = crate::replica_wire::ledger(&h);
            let line = json!({"code": "scope_forbidden", "detail": null, "event": "refused"});
            let same = |l: &Value| ["code", "detail", "event"].iter().all(|k| l[k] == line[k]);
            assert_eq!(
                lines.iter().filter(|l| same(l)).count(),
                logged,
                "{lines:?}"
            );
        }
    }

    /// §FS-replica.4 item 6: another protocol is unsupported before any
    /// state frame.
    #[cfg_attr(not(feature = "replica-proof"), test)]
    pub fn protocol_2_is_unsupported_with_no_state_frame() {
        let h = Home::new("rx-proto");
        h.enroll(&[A]);
        let mut v = hello(vec![offered(A, None, &[])]);
        v["protocol"] = json!(2);
        let r = h.receive(&mut h.command(&[]), json(HELLO, &v));
        assert_eq!(
            (r.code, r.frames),
            (1, vec![refused("protocol_unsupported")])
        );
    }

    /// §FS-replica.13 item 1: while one receive holds the session lock, a
    /// second for the same uid is refused `lock_failed` at once.
    #[cfg_attr(not(feature = "replica-proof"), test)]
    pub fn a_second_concurrent_receive_gets_lock_failed_at_once() {
        let h = Home::new("rx-lock");
        h.enroll(&[A]);
        let (mut first, mut stdin) = spawn_idle(&mut h.command(&[]));
        use std::io::{Read, Write};
        stdin
            .write_all(&json(HELLO, &hello(vec![offered(A, None, &[])])))
            .unwrap();
        let mut header = [0u8; 5];
        first
            .stdout
            .as_mut()
            .unwrap()
            .read_exact(&mut header)
            .unwrap();
        assert_eq!(header[4], STATE, "the first session holds the lock");
        let start = Instant::now();
        let second = unread(&mut h.command(&[]));
        assert!(start.elapsed() < LIMIT);
        assert_eq!(
            (second.code, second.frames),
            (1, vec![refused("lock_failed")])
        );
        drop(stdin);
        assert_eq!(exits_within(&mut first, LIMIT), Some(0));
        let after = h.receive(&mut h.command(&[]), session(vec![]));
        assert_eq!(after.code, 0, "{}", after.error_text());
    }

    /// §FS-replica.14 item 4: after a refusal stderr holds one canonical
    /// envelope with a fixed detail, never a byte the peer sent.
    #[cfg_attr(not(feature = "replica-proof"), test)]
    pub fn stderr_after_a_refusal_is_one_envelope_without_peer_bytes() {
        let h = Home::new("rx-stderr");
        h.enroll(&[A]);
        let mut v = hello(vec![]);
        v["histor"] = json!("PEER SUPPLIED <marker>");
        let mut input = json(HELLO, &v);
        input.extend(frame(0x0e, b"PEER SUPPLIED <marker>"));
        let r = h.receive(&mut h.command(&[]), input);
        assert_eq!(
            (r.code, r.frames.last().cloned()),
            (1, Some(refused("protocol_violation")))
        );
        let e = r.error();
        assert_eq!(
            (e["schema"].as_str(), e["code"].as_str()),
            (Some("histor.error.v1"), Some("protocol_violation"))
        );
        assert!(!r.error_text().contains("PEER") && !r.error_text().contains("marker"));
    }
}
