//! R1: launches and hooks. begin binds a work to each launch, the
//! commit-msg hook adds the trailer only under a matching binding, and the
//! pre-push hook keeps every replaced or deleted remote head.
//! §FS-begin §FS-hook §DF-explicit-binding

use std::fs;
use std::path::Path;

use crate::common::{head, read_record, Env, WORK_A, WORK_B};
use crate::fixture::{body, commit, git, has_git, repo, rhei_root};

/// §FS-begin.3 §FS-begin.1: bind only prints W, or one result whose item is
/// W, and appends one bind record; a fresh work is minted even when
/// `HISTOR_WORK` is inherited.
#[test]
fn bind_only_prints_the_work_and_appends_a_bind() {
    if !has_git() {
        return;
    }
    let env = Env::new("begin-bind");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let r = env.histor_in(&app, &["begin"], &[("HISTOR_WORK", WORK_A)], b"");
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let w = r.out().trim().to_string();
    assert!(w.starts_with("histor:v1:") && w != WORK_A, "a fresh work");
    let rec = read_record(&env.vault("demo"), &head(&env.vault("demo")));
    assert_eq!(rec["kind"], "bind");
    assert_eq!(rec["work"][0], w.as_str());
    let b = body(&env, "demo", &head(&env.vault("demo")));
    assert_eq!(b["details"]["worktree"], app.to_str().unwrap());

    let j = env.histor_in(&app, &["--json", "begin", "--work", &w], &[], b"");
    let v = j.json();
    assert_eq!(v["status"], "unheld");
    assert_eq!(v["items"][0]["target"], w.as_str());
    assert_eq!(v["items"][0]["status"], "unheld");
    assert_eq!(v["receipt"], serde_json::Value::Null);

    for args in [
        &["begin", "--keep-on-exit"][..],
        &["begin", "--report", "r.json"],
    ] {
        assert_eq!(env.histor_in(&app, args, &[], b"").code, 2, "{args:?}");
    }
    let outside = env.dir.join("plain");
    fs::create_dir_all(&outside).unwrap();
    assert_eq!(
        env.histor_in(&outside, &["begin"], &[], b"").code,
        2,
        "no top-level"
    );
}

/// §FS-begin.2 §DF-explicit-binding: a join names a work the scope has
/// recorded; a well-formed id it never recorded is refused, exit 2, and
/// nothing is bound, so a typo never reaches a trailer.
#[test]
fn a_join_of_an_unrecorded_work_is_refused() {
    if !has_git() {
        return;
    }
    let env = Env::new("begin-unknown-work");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let before = head(&env.vault("demo"));
    for args in [
        &["begin", "--work", WORK_A][..],
        &["begin", "--work", WORK_A, "--", "true"],
    ] {
        let r = env.histor_in(&app, args, &[], b"");
        assert_eq!(r.code, 2, "{args:?}");
        assert!(r.stdout.is_empty(), "{args:?}");
        assert_eq!(r.error()["code"], "selector_invalid", "{args:?}");
        assert_eq!(head(&env.vault("demo")), before, "nothing is bound");
    }
    let w = mint(&env, &app);
    let joined = env.histor_in(&app, &["begin", "--work", &w], &[], b"");
    assert_eq!(
        joined.code,
        0,
        "{}",
        String::from_utf8_lossy(&joined.stderr)
    );
    assert_eq!(joined.out(), format!("{w}\n"));
}

/// §FS-begin.4 §FS-begin.6: the child runs under the binding, its exit and
/// its signal pass through.
#[test]
fn exec_sets_the_binding_and_passes_the_child_exit_through() {
    if !has_git() {
        return;
    }
    let env = Env::new("begin-exec");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let out = env.dir.join("seen");
    let script = format!(
        "printf '%s %s' \"$HISTOR_WORK\" \"$HISTOR_WORKTREE\" > {}",
        out.display()
    );
    let w = mint(&env, &app);
    let r = env.histor_in(
        &app,
        &["begin", "--work", &w, "--", "sh", "-c", &script],
        &[],
        b"",
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert!(r.stdout.is_empty(), "the child's stdout is its own");
    assert_eq!(
        fs::read_to_string(&out).unwrap(),
        format!("{w} {}", app.display())
    );
    let seven = env.histor_in(&app, &["begin", "--", "sh", "-c", "exit 7"], &[], b"");
    assert_eq!(seven.code, 7);
    let killed = env.histor_in(
        &app,
        &["begin", "--", "sh", "-c", "kill -TERM $$"],
        &[],
        b"",
    );
    assert_eq!(killed.code, 128 + 15);
}

/// §FS-begin.4: a signal begin inherits as ignored (`nohup`'s SIGHUP) it
/// does not receive, so it neither catches nor forwards it, and the child
/// inherits it ignored, as it would without begin.
#[test]
fn exec_leaves_an_inherited_ignored_signal_ignored() {
    use std::os::unix::process::CommandExt;
    if !has_git() {
        return;
    }
    let env = Env::new("begin-sigign");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    // The child hangs itself up: it survives only if SIGHUP is still ignored.
    let mut cmd = env.command(&["begin", "--", "sh", "-c", "kill -HUP $$; exit 3"]);
    cmd.current_dir(&app);
    // SAFETY: signal is async-signal-safe; runs between fork and exec.
    unsafe {
        cmd.pre_exec(|| {
            libc::signal(libc::SIGHUP, libc::SIG_IGN);
            Ok(())
        });
    }
    let out = cmd.output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(3),
        "the child kept SIGHUP ignored: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// begin on a fresh pseudo-terminal as its session leader, running a shell
/// that traps `sig` by appending a line to `seen` and loops until `done`
/// exists. Returns begin, held as a [`Begun`] from the moment it is spawned,
/// the terminal's master side and the three paths.
/// begin starts with the terminal's signals at their defaults, as on a fresh
/// terminal, whatever this test inherited: a test run in the background
/// ignores SIGINT and SIGQUIT, and one under `nohup` SIGHUP, and begin and
/// its child keep an inherited ignored signal ignored (§FS-begin.4), so the
/// child's trap would never be set.
#[cfg(target_os = "linux")]
fn begin_on_a_terminal(
    env: &Env,
    app: &Path,
    sig: &str,
) -> (Begun, std::fs::File, [std::path::PathBuf; 3]) {
    use std::os::fd::FromRawFd;
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    // SAFETY: plain libc calls on descriptors this test owns.
    let (master, slave) = unsafe {
        let m = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC);
        assert!(m >= 0 && libc::grantpt(m) == 0 && libc::unlockpt(m) == 0);
        let mut name = [0 as libc::c_char; 128];
        assert_eq!(libc::ptsname_r(m, name.as_mut_ptr(), name.len()), 0);
        let s = libc::open(
            name.as_ptr(),
            libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC,
        );
        assert!(s >= 0);
        (fs::File::from_raw_fd(m), fs::File::from_raw_fd(s))
    };
    let paths = ["ready", "seen", "done"].map(|f| env.dir.join(f));
    let [ready, seen, done] = paths.each_ref().map(|p| p.display().to_string());
    let script = format!(
        "trap 'echo {sig} >> {seen}' {sig}; : > {ready}; \
         while [ ! -e {done} ]; do sleep 0.05; done"
    );
    let mut cmd = env.command(&["begin", "--", "sh", "-c", &script]);
    cmd.current_dir(app)
        .stdin(Stdio::from(slave.try_clone().unwrap()))
        .stdout(Stdio::from(slave))
        .stderr(Stdio::from(
            fs::File::create(env.dir.join("stderr")).unwrap(),
        ));
    // SAFETY: signal, setsid and ioctl are async-signal-safe; runs between
    // fork and exec.
    unsafe {
        cmd.pre_exec(|| {
            for s in [libc::SIGHUP, libc::SIGINT, libc::SIGQUIT] {
                libc::signal(s, libc::SIG_DFL);
            }
            if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let begin = Begun {
        child: cmd.spawn().unwrap(),
        done: paths[2].clone(),
    };
    assert!(wait_for(|| paths[0].exists()), "the child started");
    (begin, master, paths)
}

/// begin on its terminal, with the `done` file its shell loops on. It ends
/// begin when dropped, so every path out of a test, a failing assertion
/// included, resumes begin, ends its shell and reaps begin: a stopped begin
/// and a shell looping on `done` never outlive the test.
#[cfg(target_os = "linux")]
struct Begun {
    child: std::process::Child,
    done: std::path::PathBuf,
}

#[cfg(target_os = "linux")]
impl Begun {
    fn pid(&self) -> libc::pid_t {
        self.child.id() as libc::pid_t
    }

    /// Writes `done`, resumes begin if it is stopped and reaps it; a begin
    /// still running 30 s on is killed with its process group, which its
    /// shell shares. Returns whether begin ended by itself. Ending it again
    /// changes nothing.
    fn end(&mut self) -> bool {
        let _ = fs::write(&self.done, "");
        if let Ok(None) = self.child.try_wait() {
            // SAFETY: begin is this test's unreaped child, so pid is still its.
            unsafe { libc::kill(self.pid(), libc::SIGCONT) };
        }
        let ended = wait_for(|| !matches!(self.child.try_wait(), Ok(None)));
        if !ended {
            // SAFETY: as above; begin leads its session, so its process group.
            unsafe { libc::kill(-self.pid(), libc::SIGKILL) };
            let _ = self.child.wait();
        }
        ended
    }
}

#[cfg(target_os = "linux")]
impl Drop for Begun {
    fn drop(&mut self) {
        self.end();
    }
}

#[cfg(target_os = "linux")]
fn wait_for(mut cond: impl FnMut() -> bool) -> bool {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !cond() {
        if std::time::Instant::now() > end {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    true
}

#[cfg(target_os = "linux")]
fn lines(p: &Path) -> usize {
    fs::read_to_string(p).map_or(0, |s| s.lines().count())
}

/// §FS-begin.4 §DF-terminal-signals: one Ctrl-C goes to the whole foreground
/// process group, which the child shares with begin, so begin does not
/// forward it and the child receives it once, as it would without begin.
#[cfg(target_os = "linux")]
#[test]
fn exec_does_not_forward_a_terminal_signal_the_child_already_received() {
    use std::io::Write;
    if !has_git() {
        return;
    }
    let env = Env::new("begin-tty-int");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let (mut begin, mut master, [_, seen, _]) = begin_on_a_terminal(&env, &app, "INT");
    let pid = begin.pid();
    // Hold begin stopped so the child takes the terminal's copy first and a
    // forwarded copy cannot merge with it.
    let mut st = 0;
    // SAFETY: plain libc calls on begin, this test's child.
    unsafe {
        libc::kill(pid, libc::SIGSTOP);
        assert_eq!(libc::waitpid(pid, &mut st, libc::WUNTRACED), pid);
    }
    master.write_all(b"\x03").unwrap();
    assert!(wait_for(|| lines(&seen) == 1), "the terminal's Ctrl-C");
    // SAFETY: as above.
    unsafe { libc::kill(pid, libc::SIGCONT) };
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(begin.end(), "begin ended once its shell did");
    assert_eq!(
        lines(&seen),
        1,
        "one Ctrl-C reaches the child once: {}",
        fs::read_to_string(env.dir.join("stderr")).unwrap()
    );
}

/// §FS-begin.4 §DF-terminal-signals: the hangup the kernel sends a session
/// leader reaches the leader alone, so begin, leading its session, forwards
/// it.
#[cfg(target_os = "linux")]
#[test]
fn exec_forwards_the_hangup_a_session_leader_receives_alone() {
    if !has_git() {
        return;
    }
    let env = Env::new("begin-tty-hup");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let (mut begin, master, [_, seen, _]) = begin_on_a_terminal(&env, &app, "HUP");
    drop(master);
    let heard = wait_for(|| lines(&seen) >= 1);
    assert!(begin.end(), "begin ended once its shell did");
    assert!(heard, "the child heard the hangup");
}

/// §FS-begin.6 §FS-cli.5: a command that cannot be spawned leaves the bind
/// appended, so begin reports it as bind only would, writes no report and
/// exits 1 with one error.
#[test]
fn a_command_that_cannot_spawn_still_reports_the_bind() {
    if !has_git() {
        return;
    }
    let env = Env::new("begin-nospawn");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let missing = env.dir.join("missing-cmd");
    let missing = missing.to_str().unwrap();
    let report = env.dir.join("report.json");
    let w = mint(&env, &app);
    let args = [
        "--json",
        "begin",
        "--work",
        &w,
        "--report",
        report.to_str().unwrap(),
        "--",
        missing,
    ];
    let r = env.histor_in(&app, &args, &[], b"");
    assert_eq!(r.code, 1);
    let v = r.json();
    assert_eq!(v["schema"], "histor.result.v1");
    assert_eq!(v["items"][0]["target"], w.as_str());
    assert_eq!(v["items"][0]["status"], "unheld");
    let e: serde_json::Value = serde_json::from_slice(&r.stderr).unwrap();
    assert_eq!(e["code"], "io_failed");
    let id = head(&env.vault("demo"));
    assert_eq!(read_record(&env.vault("demo"), &id)["kind"], "bind");
    assert!(v["record"].as_str().unwrap().ends_with(&id));
    assert!(!report.exists(), "nothing ran, so no report");

    let t = env.histor_in(&app, &["begin", "--work", &w, "--", missing], &[], b"");
    assert_eq!(t.code, 1);
    assert_eq!(t.out(), format!("{w}\n"));
}

/// §FS-begin.1 item 4 §FS-scope-file.5 item 2 §DF-explicit-binding: a root's
/// scope never binds into a worktree whose repository another scope owns,
/// named or resolved; a worktree no scope enrolls still binds. The refusal
/// names the owner in its detail and leaves candidates empty, by a root or by
/// `--repo`. §FS-output.5 §DF-error-candidates
#[test]
fn begin_refuses_a_worktree_another_scope_owns() {
    if !has_git() {
        return;
    }
    let env = Env::new("begin-foreign-worktree");
    let app = repo(&env.dir.join("app"), "sha1");
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    env.scope("logs", &[], &[&app], &[]);
    env.scope("plans", &[&plans], &[], &[]);
    let rp = root.to_str().unwrap();
    let ap = app.to_str().unwrap();
    let before = head(&env.vault("plans"));
    for args in [
        &["--scope", "plans", "begin", "--rhei", rp, "--", "true"][..],
        &["--scope", "plans", "begin", "--rhei", rp],
        &["begin", "--rhei", rp, "--", "true"],
        &["--scope", "plans", "begin", "--repo", ap],
    ] {
        let r = env.histor_in(&app, args, &[], b"");
        assert_eq!(r.code, 2, "{args:?}");
        assert!(r.stdout.is_empty(), "{args:?}");
        let e = r.error();
        assert_eq!(e["code"], "scope_forbidden", "{args:?}");
        assert_eq!(e["candidates"], serde_json::json!([]), "{args:?}");
        let detail = e["detail"].as_str().unwrap();
        assert!(detail.ends_with("; logs does"), "{args:?}: {detail}");
        assert_eq!(head(&env.vault("plans")), before, "nothing is bound");
    }
    let loose = repo(&env.dir.join("loose"), "sha1");
    let r = env.histor_in(
        &loose,
        &["--scope", "plans", "begin", "--rhei", rp],
        &[],
        b"",
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
}

/// §FS-begin.1 item 4 §FS-scope-file.5 item 2: a worktree no scope enrolls
/// binds in the scope `--scope` names, root or no root, and its bind record
/// names no repository. With neither `--scope` nor `--rhei` nothing declares
/// the launch: `ownership_unknown`, exit 1, and nothing is bound.
#[test]
fn begin_binds_an_unenrolled_worktree_in_the_named_scope() {
    if !has_git() {
        return;
    }
    let env = Env::new("begin-unenrolled-worktree");
    let app = repo(&env.dir.join("app"), "sha1");
    let scratch = repo(&env.dir.join("scratch"), "sha1");
    env.scope("logs", &[], &[&app], &[]);
    let sp = scratch.to_str().unwrap();
    let before = head(&env.vault("logs"));
    let r = env.histor_in(&scratch, &["begin", "--repo", sp], &[], b"");
    assert_eq!(r.code, 1);
    assert!(r.stdout.is_empty());
    assert_eq!(r.error()["code"], "ownership_unknown");
    assert_eq!(head(&env.vault("logs")), before, "nothing is bound");

    let r = env.histor_in(
        &scratch,
        &["--scope", "logs", "begin", "--repo", sp],
        &[],
        b"",
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert!(r.out().starts_with("histor:v1:"), "{}", r.out());
    let at = head(&env.vault("logs"));
    assert_eq!(read_record(&env.vault("logs"), &at)["kind"], "bind");
    let b = body(&env, "logs", &at);
    assert_eq!(b["details"]["repository"], serde_json::Value::Null);
    let r = env.histor_in(
        &scratch,
        &["--scope", "logs", "begin", "--", "true"],
        &[],
        b"",
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
}

/// §FS-begin.2 §FS-workspace.1 §FS-cli.4: `--rhei` names a rhei root; a
/// directory holding no `*.rhei.md` plan is a usage error, exit 2, as keep
/// says of the same directory, and nothing is bound.
#[test]
fn begin_refuses_a_directory_that_is_not_a_rhei_root() {
    if !has_git() {
        return;
    }
    let env = Env::new("begin-not-a-root");
    let app = repo(&env.dir.join("app"), "sha1");
    let plans = env.dir.join("plans");
    let bare = plans.join("r2");
    fs::create_dir_all(bare.join("tasks")).unwrap();
    env.scope("demo", &[&plans], &[&app], &[]);
    let bp = bare.to_str().unwrap();
    let before = head(&env.vault("demo"));
    let keep = env.histor_in(&app, &["keep", bp], &[], b"");
    for args in [
        &["begin", "--rhei", bp][..],
        &["begin", "--rhei", bp, "--", "true"],
    ] {
        let r = env.histor_in(&app, args, &[], b"");
        assert_eq!(r.code, 2, "{args:?}");
        assert_eq!(r.code, keep.code, "{args:?}");
        assert!(r.stdout.is_empty(), "{args:?}");
        assert_eq!(r.error()["code"], "usage", "{args:?}");
        assert_eq!(r.error()["code"], keep.error()["code"], "{args:?}");
        assert_eq!(r.error()["detail"], format!("{bp} is not a rhei root"));
        assert_eq!(head(&env.vault("demo")), before, "nothing is bound");
    }
}

/// §FS-begin.2 §FS-begin.5: a root's work is reused across launches, a
/// conflicting join refuses, a new root at a reused path gets its own work,
/// and `--keep-on-exit` keeps the root into a report outside the workspace.
#[test]
fn a_root_keeps_its_work_and_keep_on_exit_reports() {
    if !has_git() {
        return;
    }
    let env = Env::new("begin-root");
    let app = repo(&env.dir.join("app"), "sha1");
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    env.scope("demo", &[&plans], &[&app], &[]);
    let rp = root.to_str().unwrap();
    let first = env.histor_in(&app, &["begin", "--rhei", rp], &[], b"");
    assert_eq!(first.code, 0, "{}", String::from_utf8_lossy(&first.stderr));
    let w = first.out().trim().to_string();
    let second = env.histor_in(&app, &["begin", "--rhei", rp], &[], b"");
    assert_eq!(second.out().trim(), w, "a detached retry reuses W");
    let conflict = env.histor_in(&app, &["begin", "--rhei", rp, "--work", WORK_A], &[], b"");
    assert_eq!(conflict.code, 2);
    assert_eq!(conflict.error()["code"], "identity_conflict");

    let report = env.dir.join("report.json");
    let r = env.histor_in(
        &app,
        &[
            "begin",
            "--rhei",
            rp,
            "--keep-on-exit",
            "--report",
            report.to_str().unwrap(),
            "--",
            "true",
        ],
        &[],
        b"",
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(v["schema"], "histor.begin.v1");
    assert_eq!(v["work"], w.as_str());
    assert_eq!(v["child_exit"], 0);
    assert_eq!(v["capture_status"], "held");
    assert_eq!(v["loss_record"], serde_json::Value::Null);
    let again = env.histor_in(
        &app,
        &[
            "begin",
            "--rhei",
            rp,
            "--report",
            report.to_str().unwrap(),
            "--",
            "true",
        ],
        &[],
        b"",
    );
    assert_eq!(again.code, 2, "an existing report refuses before spawning");
    let inside = app.join("r.json");
    let r = env.histor_in(
        &app,
        &["begin", "--report", inside.to_str().unwrap(), "--", "true"],
        &[],
        b"",
    );
    assert_eq!(r.code, 2, "a report inside the workspace refuses");
    assert!(!inside.exists());

    // A new root at the reused path is a new identity.
    let fresh = plans.join("p1-new");
    fs::create_dir_all(&fresh).unwrap();
    fs::write(fresh.join("demo.rhei.md"), "# Plan\n").unwrap();
    fs::remove_dir_all(&root).unwrap();
    fs::rename(&fresh, &root).unwrap();
    let reborn = env.histor_in(&app, &["begin", "--rhei", rp], &[], b"");
    assert_eq!(reborn.code, 0);
    assert_ne!(reborn.out().trim(), w);
}

/// §FS-begin.5 item 1 §FS-begin.6 item 4 §DF-bound-root-must-exist: a root
/// the child removed is a failed capture, never an empty held one.
#[test]
fn keep_on_exit_of_a_root_the_child_removed_fails() {
    if !has_git() {
        return;
    }
    let env = Env::new("begin-gone");
    let app = repo(&env.dir.join("app"), "sha1");
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    env.scope("demo", &[&plans], &[&app], &[]);
    let rp = root.to_str().unwrap();
    let report = env.dir.join("report.json");
    let rep = report.to_str().unwrap();
    let r = env.histor_in(
        &app,
        &[
            "begin",
            "--rhei",
            rp,
            "--keep-on-exit",
            "--report",
            rep,
            "--",
            "rm",
            "-rf",
            rp,
        ],
        &[],
        b"",
    );
    assert_eq!(r.code, 1, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(r.error()["code"], "bytes_missing");
    let v: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(v["child_exit"], 0);
    assert_eq!(v["capture_status"], "failed");
    assert_eq!(v["capture_record"], serde_json::Value::Null);
    assert_eq!(v["receipt"], serde_json::Value::Null);
    let bind = v["record"].as_str().unwrap();
    assert_eq!(head(&env.vault("demo")), bind, "only the bind is appended");
}

/// §FS-output.5 §FS-output.3 item 1 §FS-begin.5 item 1: a failed
/// keep-on-exit capture is begin's error, so its envelope names `begin`.
#[test]
fn keep_on_exit_failure_is_begins_error() {
    use std::os::unix::fs::PermissionsExt;
    if !has_git() {
        return;
    }
    let env = Env::new("begin-unreadable");
    let app = repo(&env.dir.join("app"), "sha1");
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    let z = root.join("z.md");
    fs::write(&z, "z\n").unwrap();
    fs::set_permissions(&z, fs::Permissions::from_mode(0o000)).unwrap();
    let superuser = fs::read(&z).is_ok();
    fs::set_permissions(&z, fs::Permissions::from_mode(0o644)).unwrap();
    if superuser {
        return; // a superuser reads it anyway
    }
    env.scope("demo", &[&plans], &[&app], &[]);
    let zp = z.to_str().unwrap();
    let r = env.histor_in(
        &app,
        &[
            "begin",
            "--rhei",
            root.to_str().unwrap(),
            "--keep-on-exit",
            "--",
            "chmod",
            "000",
            zp,
        ],
        &[],
        b"",
    );
    fs::set_permissions(&z, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(r.code, 1, "{}", String::from_utf8_lossy(&r.stderr));
    let e = r.error();
    assert_eq!(e["code"], "io_failed");
    assert_eq!(e["operation"], "begin");
}

/// §FS-cli.5 item 1 §FS-begin.4 §FS-begin.5 item 2 §DF-launch-report: once
/// the child is launched stdout is the child's alone, and the report names
/// the capture's record and receipt beside its status, as keep would.
#[test]
fn a_launch_reports_its_capture_record_and_receipt() {
    if !has_git() {
        return;
    }
    let env = Env::new("begin-receipt");
    let app = repo(&env.dir.join("app"), "sha1");
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    env.scope("demo", &[&plans], &[&app], &[]);
    let rp = root.to_str().unwrap();
    let launch = |name: &str, keep: bool| {
        let report = env.dir.join(name);
        let mut args = vec!["begin", "--rhei", rp];
        if keep {
            args.push("--keep-on-exit");
        }
        args.extend(["--report", report.to_str().unwrap(), "--", "true"]);
        let r = env.histor_in(&app, &args, &[], b"");
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        assert!(r.stdout.is_empty(), "stdout is the child's alone");
        let v: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
        v
    };
    let v = launch("kept.json", true);
    assert_eq!(v["capture_status"], "held");
    let capture = head(&env.vault("demo"));
    assert_ne!(v["record"], capture.as_str(), "the bind is not the capture");
    assert_eq!(v["capture_record"], capture.as_str());
    assert_eq!(v["receipt"], capture.as_str());
    let shown = env.histor(&["show", &capture, "--json"]);
    assert_eq!(shown.code, 0, "{}", String::from_utf8_lossy(&shown.stderr));
    assert_eq!(shown.json()["kind"], "capture");

    // An unchanged root matches the earlier capture, as a repeated keep does.
    let again = launch("again.json", true);
    assert_eq!(again["capture_status"], "noop");
    assert_eq!(again["capture_record"], capture.as_str());
    assert_eq!(again["receipt"], capture.as_str());

    let plain = launch("plain.json", false);
    assert_eq!(plain["capture_status"], serde_json::Value::Null);
    assert_eq!(plain["capture_record"], serde_json::Value::Null);
    assert_eq!(plain["receipt"], serde_json::Value::Null);
}

/// §FS-begin.1 item 3 §FS-trace.9: the bind record relates the root
/// `part-of` the work, so a later keep of the root without `--work` reaches
/// the work, and trace of the work lists the root.
#[test]
fn a_bound_root_kept_without_work_reaches_its_work() {
    if !has_git() {
        return;
    }
    let env = Env::new("begin-root-join");
    let app = repo(&env.dir.join("app"), "sha1");
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    env.scope("demo", &[&plans], &[&app], &[]);
    let rp = root.to_str().unwrap();
    let w = env.histor_in(&app, &["begin", "--rhei", rp], &[], b"");
    assert_eq!(w.code, 0, "{}", String::from_utf8_lossy(&w.stderr));
    let w = w.out().trim().to_string();
    let rels = body(&env, "demo", &head(&env.vault("demo")))["relations"].clone();
    let rels = rels.as_array().unwrap();
    assert_eq!(rels.len(), 1, "{rels:?}");
    let r = rels[0]["from"].as_str().unwrap().to_string();
    assert_eq!(rels[0]["type"], "part-of");
    assert_eq!(rels[0]["to"], w.as_str());
    assert_eq!(rels[0]["basis"], "declared");

    let kept = env.histor(&["keep", "--scope", "demo", rp, "--json"]);
    assert_eq!(kept.code, 0, "{}", String::from_utf8_lossy(&kept.stderr));
    assert_eq!(kept.json()["items"][0]["target"], r.as_str());
    for sel in [w.as_str(), r.as_str()] {
        let t = env
            .histor(&["trace", "--scope", "demo", sel, "--json"])
            .json();
        assert_ne!(t["status"], "no_record", "{sel}: {t}");
        let ids: Vec<&str> = t["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|n| n["id"].as_str())
            .collect();
        assert!(
            ids.contains(&w.as_str()) && ids.contains(&r.as_str()),
            "{sel}: {ids:?}"
        );
        assert!(
            t["relations"]
                .as_array()
                .unwrap()
                .iter()
                .any(|x| x["from"] == r.as_str()
                    && x["type"] == "part-of"
                    && x["to"] == w.as_str()),
            "{sel}: {t}"
        );
    }
}

/// §FS-hook.1: the trailer is added only when bound to this worktree, once,
/// and a covered backport keeps both works once each.
#[test]
fn commit_msg_adds_the_trailer_only_under_a_matching_binding() {
    if !has_git() {
        return;
    }
    let env = Env::new("hook-msg");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let msg = env.dir.join("MSG");
    fs::write(&msg, "Subject\n\nBody.\n").unwrap();
    let m = msg.to_str().unwrap();
    let tree = app.to_str().unwrap();
    let bound = [("HISTOR_WORK", WORK_A), ("HISTOR_WORKTREE", tree)];
    let r = env.histor_in(&app, &["hook", "commit-msg", m], &bound, b"");
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(
        r.out(),
        format!("Subject\n\nBody.\n\nHistor-Work: {WORK_A}\n")
    );
    assert_eq!(
        fs::read_to_string(&msg).unwrap(),
        "Subject\n\nBody.\n",
        "writes nothing"
    );

    fs::write(&msg, r.out()).unwrap();
    let twice = env.histor_in(&app, &["hook", "commit-msg", m], &bound, b"");
    assert_eq!(twice.out(), r.out(), "addIfDifferent adds it once");
    let other = [("HISTOR_WORK", WORK_B), ("HISTOR_WORKTREE", tree)];
    let both = env.histor_in(&app, &["hook", "commit-msg", m], &other, b"");
    assert_eq!(
        both.out(),
        format!("Subject\n\nBody.\n\nHistor-Work: {WORK_A}\nHistor-Work: {WORK_B}\n")
    );

    fs::write(&msg, "Subject\n").unwrap();
    let elsewhere = env.dir.to_str().unwrap();
    for e in [
        &[("HISTOR_WORK", WORK_A), ("HISTOR_WORKTREE", elsewhere)][..],
        &[
            ("HISTOR_WORK", "histor:v1:nothex"),
            ("HISTOR_WORKTREE", tree),
        ],
        &[("HISTOR_WORK", WORK_A)],
        &[],
    ] {
        let r = env.histor_in(&app, &["hook", "commit-msg", m], e, b"");
        assert_eq!(r.code, 0);
        assert_eq!(r.out(), "Subject\n", "{e:?}");
    }
    let missing = env.histor_in(&app, &["hook", "commit-msg", "nope"], &bound, b"");
    assert_eq!(missing.code, 1);
}

/// §FS-hook.1: a message without a final newline, as `git merge --no-edit`
/// writes it, still gets the trailer in its own paragraph, where git parses
/// it, instead of on the subject line.
#[test]
fn commit_msg_puts_the_trailer_after_a_message_without_final_newline() {
    if !has_git() {
        return;
    }
    let env = Env::new("hook-msg-eol");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let msg = env.dir.join("MSG");
    let m = msg.to_str().unwrap();
    let bound = [
        ("HISTOR_WORK", WORK_A),
        ("HISTOR_WORKTREE", app.to_str().unwrap()),
    ];
    for (raw, want) in [
        ("Merge branch 'side'", "Merge branch 'side'\n\n"),
        ("Subject\n\nBody.", "Subject\n\nBody.\n\n"),
    ] {
        fs::write(&msg, raw).unwrap();
        let r = env.histor_in(&app, &["hook", "commit-msg", m], &bound, b"");
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        assert_eq!(r.out(), format!("{want}Histor-Work: {WORK_A}\n"));
        assert_eq!(fs::read_to_string(&msg).unwrap(), raw, "writes nothing");
        fs::write(&msg, r.out()).unwrap();
        let parsed = git(&app, &["interpret-trailers", "--parse", m]);
        assert_eq!(parsed.trim(), format!("Histor-Work: {WORK_A}"));
    }
}

/// §FS-hook.1 item 1 §DF-trailer-past-divider: a `---` line in the message is
/// body, as git reads a commit's trailers, so the trailer lands in the final
/// trailer block, never above it, and the commit names its work.
#[test]
fn commit_msg_puts_the_trailer_past_a_divider_line() {
    use std::os::unix::fs::PermissionsExt;
    if !has_git() {
        return;
    }
    let env = Env::new("hook-msg-divider");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let raw = "Add a\n\nSummary.\n\n---\n\nNotes for reviewers.\n";
    let msg = env.dir.join("MSG");
    let m = msg.to_str().unwrap();
    fs::write(&msg, raw).unwrap();
    let bound = [
        ("HISTOR_WORK", WORK_A),
        ("HISTOR_WORKTREE", app.to_str().unwrap()),
    ];
    let r = env.histor_in(&app, &["hook", "commit-msg", m], &bound, b"");
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(r.out(), format!("{raw}\nHistor-Work: {WORK_A}\n"));

    let hook = app.join(".git/hooks/commit-msg");
    let bin = env!("CARGO_BIN_EXE_histor");
    let script =
        format!("#!/bin/sh\n'{bin}' hook commit-msg \"$1\" > \"$1.h\" && mv \"$1.h\" \"$1\"\n");
    fs::write(&hook, script).unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(app.join("a"), "a\n").unwrap();
    bound_git(&env, &app, &["add", "a"]);
    bound_git(&env, &app, &["commit", "-q", "-F", m]);
    let f = "--format=%(trailers:key=Histor-Work,valueonly)";
    assert_eq!(bound_git(&env, &app, &["log", "-1", f]), WORK_A);
}

/// §FS-begin.1 item 4 §FS-hook.1 item 1 §DF-unenrolled-trailer: a worktree
/// no scope enrolls still binds through a root, and its commits follow the
/// `commit_trailer` of the scope whose vault records the work, with or
/// without `--scope`; a scope that never recorded it gates nothing.
#[test]
fn commit_msg_in_an_unenrolled_worktree_follows_the_recording_scope() {
    if !has_git() {
        return;
    }
    let env = Env::new("hook-msg-unenrolled");
    let app = repo(&env.dir.join("app"), "sha1");
    let scratch = repo(&env.dir.join("scratch"), "sha1");
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    env.scope("demo", &[&plans], &[&app], &[]);
    env.scope("other", &[&env.dir.join("plans2")], &[], &[]);
    let (rp, tree) = (root.to_str().unwrap(), scratch.to_str().unwrap());
    let args = ["--scope", "demo", "begin", "--rhei", rp, "--repo", tree];
    let w = env.histor_in(&env.dir, &args, &[], b"");
    assert_eq!(w.code, 0, "{}", String::from_utf8_lossy(&w.stderr));
    let w = w.out().trim().to_string();
    let msg = env.dir.join("MSG");
    let m = msg.to_str().unwrap();
    fs::write(&msg, "Subject\n").unwrap();
    let bound = [("HISTOR_WORK", w.as_str()), ("HISTOR_WORKTREE", tree)];
    let trailed = format!("Subject\n\nHistor-Work: {w}\n");
    for (args, want) in [
        (&["hook", "commit-msg", m][..], trailed.as_str()),
        (&["--scope", "demo", "hook", "commit-msg", m], &trailed),
        (&["--scope", "other", "hook", "commit-msg", m], "Subject\n"),
    ] {
        let r = env.histor_in(&scratch, args, &bound, b"");
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        assert_eq!(r.out(), want, "{args:?}");
    }
    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("commit_trailer = true"), "{text}");
    fs::write(
        &file,
        text.replace("commit_trailer = true", "commit_trailer = false"),
    )
    .unwrap();
    let off = env.histor_in(&scratch, &["hook", "commit-msg", m], &bound, b"");
    assert_eq!(off.out(), "Subject\n", "the recording scope turned it off");
}

/// §FS-hook.1 item 2 §DF-empty-message: under a binding, a message that is
/// empty or only blank lines and comments, before any scissors line, is
/// printed unchanged, so git still aborts the commit as empty instead of
/// committing the trailer alone.
#[test]
fn commit_msg_leaves_an_empty_message_unchanged() {
    if !has_git() {
        return;
    }
    let env = Env::new("hook-msg-empty");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let msg = env.dir.join("MSG");
    let m = msg.to_str().unwrap();
    // An editor runs, so git strips comment lines.
    let bound = [
        ("HISTOR_WORK", WORK_A),
        ("HISTOR_WORKTREE", app.to_str().unwrap()),
        ("GIT_EDITOR", "true"),
    ];
    for raw in [
        "",
        "\n\n",
        "# Please enter the commit message.\n#\n",
        "\n# comment\n# ------------------------ >8 ------------------------\n\
         diff --git a/f b/f\n",
    ] {
        fs::write(&msg, raw).unwrap();
        let r = env.histor_in(&app, &["hook", "commit-msg", m], &bound, b"");
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        assert_eq!(r.out(), raw, "{raw:?}");
    }
    fs::write(&msg, "Subject\n# comment\n").unwrap();
    let r = env.histor_in(&app, &["hook", "commit-msg", m], &bound, b"");
    let want = format!("Subject\n\nHistor-Work: {WORK_A}\n# comment\n");
    assert_eq!(r.out(), want, "a subject is not empty");
}

/// §FS-hook.1 item 2 §DF-empty-message: when git runs no editor, as under
/// `-m` or `-F`, its default cleanup keeps comment lines, so a message of
/// nothing but `#` lines is committed as written and gets the trailer; only
/// what git still aborts, blank lines, stays unchanged.
#[test]
fn commit_msg_binds_a_comment_line_message_git_keeps() {
    use std::os::unix::fs::PermissionsExt;
    if !has_git() {
        return;
    }
    let env = Env::new("hook-msg-hash");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let hook = app.join(".git/hooks/commit-msg");
    let bin = env!("CARGO_BIN_EXE_histor");
    let script =
        format!("#!/bin/sh\n'{bin}' hook commit-msg \"$1\" > \"$1.h\" && mv \"$1.h\" \"$1\"\n");
    fs::write(&hook, script).unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    let run = |args: &[&str]| bound_git(&env, &app, args);
    run(&["commit", "-q", "--allow-empty", "-m", "#42 fix the parser"]);
    let f = "--format=%s|%(trailers:key=Histor-Work,valueonly)";
    let want = format!("#42 fix the parser|{WORK_A}");
    assert_eq!(run(&["log", "-1", f]), want);

    let msg = env.dir.join("MSG");
    let m = msg.to_str().unwrap();
    let wt = app.to_str().unwrap();
    for (editor, raw, bound) in [
        (":", "", false),
        (":", "\n\n", false),
        (":", "#42 fix the parser\n", true),
        ("true", "#42 fix the parser\n", false),
    ] {
        fs::write(&msg, raw).unwrap();
        let vars = [
            ("HISTOR_WORK", WORK_A),
            ("HISTOR_WORKTREE", wt),
            ("GIT_EDITOR", editor),
        ];
        let r = env.histor_in(&app, &["hook", "commit-msg", m], &vars, b"");
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        let want = match bound {
            true => format!("{raw}\nHistor-Work: {WORK_A}\n"),
            false => raw.to_string(),
        };
        assert_eq!(r.out(), want, "GIT_EDITOR={editor} {raw:?}");
    }
}

/// §FS-hook.1 item 2 §DF-empty-message: git's test for an empty message
/// skips lines starting `Signed-off-by: `, so a message of nothing else, as
/// `git commit -s` leaves one the author never wrote, stays unchanged under a
/// binding and git aborts the commit, as it does unbound, instead of
/// committing the sign-off and the trailer alone.
#[test]
fn commit_msg_leaves_a_sign_off_only_message_unchanged() {
    use std::os::unix::fs::PermissionsExt;
    if !has_git() {
        return;
    }
    let env = Env::new("hook-msg-signoff");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let msg = env.dir.join("MSG");
    let m = msg.to_str().unwrap();
    let wt = app.to_str().unwrap();
    let a = "Signed-off-by: A <a@example.invalid>";
    for (editor, raw, bound) in [
        (
            "true",
            format!("\n{a}\n# Please enter the commit message.\n"),
            false,
        ),
        (":", format!("{a}\n\n{a}\n"), false),
        (":", format!("Subject\n\n{a}\n"), true),
        (":", format!("  {a}\n"), true),
    ] {
        fs::write(&msg, &raw).unwrap();
        let vars = [
            ("HISTOR_WORK", WORK_A),
            ("HISTOR_WORKTREE", wt),
            ("GIT_EDITOR", editor),
        ];
        let r = env.histor_in(&app, &["hook", "commit-msg", m], &vars, b"");
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        let trailer = format!("Histor-Work: {WORK_A}\n");
        assert_eq!(r.out().ends_with(&trailer), bound, "{raw:?}: {}", r.out());
        if !bound {
            assert_eq!(r.out(), raw);
        }
    }

    let hook = app.join(".git/hooks/commit-msg");
    let bin = env!("CARGO_BIN_EXE_histor");
    let script =
        format!("#!/bin/sh\n'{bin}' hook commit-msg \"$1\" > \"$1.h\" && mv \"$1.h\" \"$1\"\n");
    fs::write(&hook, script).unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    let before = git(&app, &["rev-parse", "HEAD"]);
    let mut cmd = std::process::Command::new("git");
    for (k, v) in env.command(&[]).get_envs() {
        match v {
            Some(v) => cmd.env(k, v),
            None => cmd.env_remove(k),
        };
    }
    let out = cmd
        .arg("-C")
        .arg(&app)
        .args(["commit", "-q", "-s", "--allow-empty"])
        .env("HISTOR_WORK", WORK_A)
        .env("HISTOR_WORKTREE", &app)
        .env("GIT_EDITOR", "true")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "A")
        .env("GIT_AUTHOR_EMAIL", "a@example.invalid")
        .env("GIT_COMMITTER_NAME", "A")
        .env("GIT_COMMITTER_EMAIL", "a@example.invalid")
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "git committed the trailer alone");
    assert!(err.contains("empty commit message"), "{err}");
    assert_eq!(git(&app, &["rev-parse", "HEAD"]), before);
}

/// §FS-begin.2: the first bind of a root mints its work once. Two first
/// begins of one root, each having found the root unbound and minted a work
/// before either takes the vault's lock, bind the one work whichever appends
/// first, and a later begin reuses it.
#[test]
fn concurrent_first_begins_of_a_root_bind_one_work() {
    if !has_git() {
        return;
    }
    let env = Env::new("begin-race");
    let app = repo(&env.dir.join("app"), "sha1");
    let plans = env.dir.join("plans");
    fs::create_dir_all(plans.join("r")).unwrap();
    fs::write(plans.join("r/demo.rhei.md"), "# Plan\n").unwrap();
    env.scope("demo", &[&plans], &[&app], &[]);
    let root = plans.join("r");
    let begin = || {
        let mut cmd = env.command(&["begin", "--rhei", root.to_str().unwrap()]);
        cmd.current_dir(&app);
        cmd
    };
    let lock = env.vault("demo").join("lock");
    let Some(runs) = crate::common::racing(&lock, vec![begin(), begin()]) else {
        return;
    };
    for r in &runs {
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    }
    assert_eq!(runs[0].out(), runs[1].out(), "one work for the root");
    let again = env.histor_in(&app, &["begin", "--rhei", root.to_str().unwrap()], &[], b"");
    assert_eq!(again.out(), runs[0].out());
}

/// §FS-hook.1 item 2 §DF-hook-comment-string: the hook reads comments with
/// the comment string of the git that runs it, from its global configuration
/// or a `git -c`: a comment-only message stays empty, and under
/// `git commit -v` the trailer goes above that git's scissors line, exactly
/// as with `#` and no configuration.
#[test]
fn commit_msg_reads_comments_with_the_callers_comment_string() {
    if !has_git() {
        return;
    }
    let env = Env::new("hook-msg-comment");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let global = env.dir.join("gitconfig");
    // Quoted: a bare `;` would start a comment of the configuration file.
    fs::write(&global, "[core]\n\tcommentChar = \";\"\n").unwrap();
    let msg = env.dir.join("MSG");
    let m = msg.to_str().unwrap();
    let wt = app.to_str().unwrap();
    let hook = |raw: &str, config: &[(&str, &str)]| {
        fs::write(&msg, raw).unwrap();
        let mut vars = vec![
            ("HISTOR_WORK", WORK_A),
            ("HISTOR_WORKTREE", wt),
            ("GIT_EDITOR", "true"),
            ("GIT_CONFIG_NOSYSTEM", "1"),
        ];
        vars.extend_from_slice(config);
        let r = env.histor_in(&app, &["hook", "commit-msg", m], &vars, b"");
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        r.out()
    };
    let unset = [("GIT_CONFIG_GLOBAL", "/dev/null")];
    let file = [("GIT_CONFIG_GLOBAL", global.to_str().unwrap())];
    let dash_c = [
        ("GIT_CONFIG_GLOBAL", "/dev/null"),
        ("GIT_CONFIG_PARAMETERS", "'core.commentchar=;'"),
    ];
    let cut = " ------------------------ >8 ------------------------";
    for raw in [
        "\n# Please enter the commit message for your changes.\n#\n".to_string(),
        format!(
            "fix the parser\n\n# Please enter the commit message.\n#{cut}\n\
             # Do not modify or remove the line above.\ndiff --git a/f b/f\n+x\n"
        ),
    ] {
        let want = hook(&raw, &unset);
        let semi = raw.replace('#', ";");
        for config in [&file[..], &dash_c[..]] {
            assert_eq!(hook(&semi, config), want.replace('#', ";"), "{config:?}");
        }
    }
    let verbose = hook(&format!("fix\n;{cut}\ndiff\n"), &file);
    let at = verbose.find("Histor-Work").expect("the trailer");
    assert!(at < verbose.find(cut).unwrap(), "{verbose}");
}

/// §FS-hook.1 item 4 §DF-hook-unreadable-scope: a bound commit that gets no
/// trailer because a scope file cannot be parsed is not blocked, but says so
/// on stderr, naming the scope file and the TOML error; unbound, it is silent.
#[test]
fn commit_msg_reports_an_unreadable_scope_file() {
    if !has_git() {
        return;
    }
    let env = Env::new("hook-msg-unreadable");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let msg = env.dir.join("MSG");
    let m = msg.to_str().unwrap();
    fs::write(&msg, "Subject\n").unwrap();
    let bound = [
        ("HISTOR_WORK", WORK_A),
        ("HISTOR_WORKTREE", app.to_str().unwrap()),
    ];
    let ok = env.histor_in(&app, &["hook", "commit-msg", m], &bound, b"");
    assert!(
        ok.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, format!("{text}garbage = [\n")).unwrap();
    let r = env.histor_in(&app, &["hook", "commit-msg", m], &bound, b"");
    assert_eq!(r.code, 0, "the commit is not blocked");
    assert_eq!(r.out(), "Subject\n");
    let e = r.error();
    assert_eq!(e["exit_code"], 0, "{e}");
    assert_eq!(e["operation"], "hook", "{e}");
    let detail = e["detail"].as_str().unwrap();
    assert!(detail.contains("scope file demo"), "{detail}");
    assert!(detail.contains("TOML parse error"), "{detail}");
    let unbound = env.histor_in(&app, &["hook", "commit-msg", m], &[], b"");
    assert_eq!((unbound.code, unbound.out().as_str()), (0, "Subject\n"));
    assert!(unbound.stderr.is_empty(), "an unbound commit loses nothing");
}

/// Git bound to `WORK_A` in `dir`, in `env`'s home, as a harness would run it.
fn bound_git(env: &Env, dir: &Path, args: &[&str]) -> String {
    let mut cmd = std::process::Command::new("git");
    for (k, v) in env.command(&[]).get_envs() {
        match v {
            Some(v) => cmd.env(k, v),
            None => cmd.env_remove(k),
        };
    }
    let out = cmd
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("HISTOR_WORK", WORK_A)
        .env("HISTOR_WORKTREE", dir)
        .env("GIT_EDITOR", "true")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "A")
        .env("GIT_AUTHOR_EMAIL", "a@example.invalid")
        .env("GIT_COMMITTER_NAME", "A")
        .env("GIT_COMMITTER_EMAIL", "a@example.invalid")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// §FS-hook.1 item 5: commit-msg runs only where git runs it, so under a
/// binding a plain cherry-pick, revert, rebase or am commits without the
/// trailer, and each covered form, which makes the commit with `git commit`,
/// carries it.
#[test]
fn only_commits_git_commit_makes_carry_the_trailer() {
    use std::os::unix::fs::PermissionsExt;
    if !has_git() {
        return;
    }
    let env = Env::new("hook-skips");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    git(&app, &["checkout", "-q", "-b", "side"]);
    fs::write(app.join("p.txt"), "p\n").unwrap();
    git(&app, &["add", "p.txt"]);
    let carried = format!("Histor-Work: {WORK_B}");
    git(&app, &["commit", "-q", "-m", "P", "-m", &carried]);
    let p = git(&app, &["rev-parse", "HEAD"]);
    let q = commit(&app, "q.txt", "q\n", "Q");
    git(&app, &["checkout", "-q", "main"]);
    commit(&app, "b.txt", "b\n", "B");
    let hook = app.join(".git/hooks/commit-msg");
    let bin = env!("CARGO_BIN_EXE_histor");
    let script =
        format!("#!/bin/sh\n'{bin}' hook commit-msg \"$1\" > \"$1.h\" && mv \"$1.h\" \"$1\"\n");
    fs::write(&hook, script).unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    let run = |args: &[&str]| bound_git(&env, &app, args);
    let works = |rev: &str| {
        let f = "--format=%(trailers:key=Histor-Work,valueonly,separator=%x2C)";
        run(&["log", "-1", f, rev])
    };
    let (a, b) = (WORK_A, WORK_B);
    let patch = env.dir.join("q.patch");
    fs::write(&patch, run(&["format-patch", "-1", "--stdout", &q]) + "\n").unwrap();

    for (skips, args) in [
        ("cherry-pick", &["cherry-pick", p.as_str()][..]),
        ("edited cherry-pick", &["cherry-pick", "-e", p.as_str()]),
        ("edited revert", &["revert", "HEAD"]),
        ("revert --no-edit", &["revert", "--no-edit", "HEAD"]),
        ("am", &["am", "-q", patch.to_str().unwrap()]),
    ] {
        run(args);
        let want = if args[0] == "cherry-pick" { b } else { "" };
        assert_eq!(works("HEAD"), want, "{skips} skips commit-msg");
        if skips == "am" {
            run(&["commit", "-q", "--amend", "--no-edit"]);
            assert_eq!(works("HEAD"), a, "amending what am wrote is covered");
        }
        run(&["reset", "-q", "--hard", "HEAD~1"]);
    }

    run(&["checkout", "-q", "-b", "replay", "side"]);
    run(&["rebase", "-q", "main"]);
    assert_eq!(works("HEAD~1"), b, "a replay keeps the trailers it carries");
    assert_eq!(works("HEAD"), "", "and gains none");
    run(&[
        "rebase",
        "-q",
        "--exec",
        "git commit -q --amend --no-edit",
        "main",
    ]);
    assert_eq!(works("HEAD~1"), format!("{b},{a}"), "covered rebase");
    assert_eq!(works("HEAD"), a, "covered rebase");
    run(&["checkout", "-q", "main"]);

    run(&["cherry-pick", "--no-commit", &p]);
    run(&["commit", "-q", "-C", &p]);
    assert_eq!(works("HEAD"), format!("{b},{a}"), "covered backport");
    run(&["revert", "--no-commit", "HEAD"]);
    run(&["commit", "-q", "--no-edit"]);
    assert_eq!(run(&["log", "-1", "--format=%s"]), "Revert \"P\"");
    assert_eq!(works("HEAD"), a, "covered revert");
    run(&["merge", "-q", "--no-ff", "--no-edit", "side"]);
    assert_eq!(works("HEAD"), a, "git merge runs commit-msg");
}

/// §FS-hook.1 item 3, §DF-squash-trailers: a squash leaves the earlier
/// commit's `Histor-Work:` line in the body, where git parses no trailer;
/// under a binding the hook moves every such line into the trailer block, so
/// the covered squash joins both works. The subject and the last paragraph
/// stay as written, and a malformed value is text.
#[test]
fn covered_squash_keeps_both_works_trailers() {
    use std::os::unix::fs::PermissionsExt;
    if !has_git() {
        return;
    }
    let env = Env::new("hook-squash");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let (a, b) = (WORK_A, WORK_B);
    let msg = env.dir.join("MSG");
    let m = msg.to_str().unwrap();
    let bound = [
        ("HISTOR_WORK", a),
        ("HISTOR_WORKTREE", app.to_str().unwrap()),
    ];
    let raw = format!(
        "P\nHistor-Work: {b}\n\nHistor-Work: {b}\n\nbody\nHistor-Work: nope\n\n\
         Q\n\nHistor-Work: {a}\n# comment\n"
    );
    fs::write(&msg, &raw).unwrap();
    let r = env.histor_in(&app, &["hook", "commit-msg", m], &bound, b"");
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let want = format!(
        "P\nHistor-Work: {b}\n\nbody\nHistor-Work: nope\n\n\
         Q\n\nHistor-Work: {a}\nHistor-Work: {b}\n# comment\n"
    );
    assert_eq!(r.out(), want);
    let r = env.histor_in(&app, &["hook", "commit-msg", m], &[], b"");
    assert_eq!(r.out(), raw, "unbound, the message is unchanged");

    for (name, work) in [("p.txt", b), ("q.txt", a)] {
        fs::write(app.join(name), "x\n").unwrap();
        git(&app, &["add", name]);
        let line = format!("Histor-Work: {work}");
        git(
            &app,
            &["commit", "-q", "-m", &name[..1].to_uppercase(), "-m", &line],
        );
    }
    let hook = app.join(".git/hooks/commit-msg");
    let bin = env!("CARGO_BIN_EXE_histor");
    let script =
        format!("#!/bin/sh\n'{bin}' hook commit-msg \"$1\" > \"$1.h\" && mv \"$1.h\" \"$1\"\n");
    fs::write(&hook, script).unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    let run = |args: &[&str]| bound_git(&env, &app, args);
    let works = || {
        let f = "--format=%(trailers:key=Histor-Work,valueonly,separator=%x2C)";
        run(&["log", "-1", f])
    };
    // Newer git writes the todo line as `pick <id> # Q`, so match the end.
    let squash = "sequence.editor=sed -i '/ Q$/s/^pick /squash /'";
    let tip = run(&["rev-parse", "HEAD"]);
    run(&["-c", squash, "rebase", "-q", "-i", "HEAD~2"]);
    assert_eq!(works(), a, "a plain squash keeps only the block git parses");
    run(&["commit", "-q", "--amend", "--no-edit"]);
    assert_eq!(works(), format!("{a},{b}"), "the amend joins both works");
    run(&["reset", "-q", "--hard", &tip]);
    let exec = "git commit -q --amend --no-edit";
    run(&["-c", squash, "rebase", "-q", "-i", "--exec", exec, "HEAD~2"]);
    assert_eq!(run(&["rev-list", "--count", "HEAD"]), "2", "squashed");
    assert_eq!(works(), format!("{a},{b}"), "covered squash");
}

/// §FS-hook.1 items 3 and 5, §DF-squash-trailers: `git merge --squash`
/// quotes each squashed commit's message indented by four spaces, its
/// `Histor-Work:` lines included, where git parses no trailer; the
/// `git commit` that follows under a binding moves every quoted line into the
/// trailer block, the last paragraph's included, so the squash joins the
/// squashed works. A line in a paragraph not quoted throughout, such as a
/// trailer's continuation, and any other indent stay as written; committed
/// unbound, the message is unchanged.
#[test]
fn covered_squash_merge_joins_the_quoted_works() {
    use std::os::unix::fs::PermissionsExt;
    if !has_git() {
        return;
    }
    let env = Env::new("hook-squash-merge");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let (a, b, c) = (WORK_A, WORK_B, "histor:v1:0000000000000000000000000000c0de");
    let msg = env.dir.join("MSG");
    let m = msg.to_str().unwrap();
    let bound = [
        ("HISTOR_WORK", a),
        ("HISTOR_WORKTREE", app.to_str().unwrap()),
    ];
    let raw = format!(
        "S\n\ncommit 2\n\n    Q\n\n    Histor-Work: {b}\n\nT: t\n    Histor-Work: {b}\n\n\
         \x20   P\n     Histor-Work: {b}\n\n    Histor-Work: {b}\n"
    );
    fs::write(&msg, &raw).unwrap();
    let r = env.histor_in(&app, &["hook", "commit-msg", m], &bound, b"");
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let want = format!(
        "S\n\ncommit 2\n\n    Q\n\nT: t\n    Histor-Work: {b}\n\n\
         \x20   P\n     Histor-Work: {b}\n\nHistor-Work: {b}\nHistor-Work: {a}\n"
    );
    assert_eq!(r.out(), want);
    let r = env.histor_in(&app, &["hook", "commit-msg", m], &[], b"");
    assert_eq!(r.out(), raw, "unbound, the message is unchanged");

    git(&app, &["checkout", "-q", "-b", "feat"]);
    for (name, work) in [("p.txt", b), ("q.txt", c)] {
        fs::write(app.join(name), "x\n").unwrap();
        git(&app, &["add", name]);
        let line = format!("Histor-Work: {work}");
        git(&app, &["commit", "-q", "-m", name, "-m", &line]);
    }
    git(&app, &["checkout", "-q", "-"]);
    let hook = app.join(".git/hooks/commit-msg");
    let bin = env!("CARGO_BIN_EXE_histor");
    let script =
        format!("#!/bin/sh\n'{bin}' hook commit-msg \"$1\" > \"$1.h\" && mv \"$1.h\" \"$1\"\n");
    fs::write(&hook, script).unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    let run = |args: &[&str]| bound_git(&env, &app, args);
    run(&["merge", "-q", "--squash", "feat"]);
    run(&["commit", "-q", "--no-edit"]);
    let f = "--format=%(trailers:key=Histor-Work,valueonly,separator=%x2C)";
    let works = run(&["log", "-1", f]);
    assert_eq!(works, format!("{c},{b},{a}"), "covered squash merge");
}

/// §FS-revisions.8 item 4, §FS-sources.1: a kept commit's `Histor-Work:` trailer
/// joins it to the work, `part-of` with basis `recorded`, so the commit and
/// its lines answer through the work; a malformed value joins nothing.
#[test]
fn a_kept_commits_trailer_joins_it_to_its_work() {
    if !has_git() {
        return;
    }
    let env = Env::new("trailer-join");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let w = env
        .histor_in(&app, &["begin"], &[], b"")
        .out()
        .trim()
        .to_string();
    let msg = format!("one\n\nHistor-Work: histor:v1:nothex\nHistor-Work: {w}\n");
    let c = commit(&app, "f.txt", "a\n", &msg);
    let tree = app.to_str().unwrap();
    let kept = env.histor_in(
        &app,
        &["keep", "--repo", tree, &format!("git:{c}")],
        &[],
        b"",
    );
    assert_eq!(kept.code, 0, "{}", String::from_utf8_lossy(&kept.stderr));

    let sel = format!("git:sha1:{c}");
    for q in [sel.as_str(), "line:f.txt:1"] {
        let t = env.histor_in(&app, &["--json", "trace", q], &[], b"");
        assert_eq!(t.code, 0, "{q}: {}", String::from_utf8_lossy(&t.stderr));
        let v = t.json();
        assert_ne!(v["status"], "no_record", "{q}: {v}");
        let joins: Vec<_> = v["relations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["from"] == sel.as_str() && r["type"] == "part-of")
            .collect();
        assert_eq!(joins.len(), 1, "{q}: one join, the malformed value skipped");
        assert_eq!(joins[0]["to"], w.as_str());
        assert_eq!(joins[0]["basis"], "recorded");
        assert_eq!(joins[0]["evidence"]["locator"], "Histor-Work");
    }
}

/// §FS-keep.7 item 1, §FS-sources.1: the logs-alone flow (begin, a trailered
/// commit, `keep --all`, trace) holds the commit, so its line reaches the
/// work; a commit naming no work the scope holds, or none, stays unheld, and
/// a repeat over the unchanged repository is a noop.
#[test]
fn keep_all_holds_the_commits_that_carry_a_work_the_scope_holds() {
    if !has_git() {
        return;
    }
    let env = Env::new("all-trailers");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let w = env
        .histor_in(&app, &["begin"], &[], b"")
        .out()
        .trim()
        .to_string();
    let plain = commit(&app, "g.txt", "g\n", "plain");
    let other = commit(
        &app,
        "h.txt",
        "h\n",
        &format!("other\n\nHistor-Work: {WORK_B}\n"),
    );
    let c = commit(
        &app,
        "f.txt",
        "a\n",
        &format!("agent\n\nHistor-Work: {w}\n"),
    );

    let all = env.histor_in(&app, &["--json", "keep", "--all"], &[], b"");
    assert_eq!(all.code, 0, "{}", String::from_utf8_lossy(&all.stderr));
    let v = all.json();
    let targets: Vec<&str> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["target"].as_str().unwrap())
        .collect();
    let sel = format!("git:sha1:{c}");
    assert_eq!(targets, [sel.as_str()], "{v}");
    assert!(!targets
        .iter()
        .any(|t| t.contains(&plain) || t.contains(&other)));

    let t = env.histor_in(&app, &["--json", "trace", "line:f.txt:1"], &[], b"");
    let v = t.json();
    assert_ne!(v["status"], "no_record", "{v}");
    assert!(
        v["relations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["from"] == sel.as_str()
                && r["type"] == "part-of"
                && r["to"] == w.as_str()
                && r["basis"] == "recorded"),
        "{v}"
    );

    let again = env.histor_in(&app, &["--json", "keep", "--all"], &[], b"");
    assert_eq!(again.json()["status"], "noop");
}

/// §FS-trace.10 item 3, §FS-trace.9 item 7, §DF-line-blame-runs: a line
/// range names the revision each run of its lines blames to, and a blamed
/// revision that reaches no work is a gap of its own, so a human line on
/// top of a kept agent commit is never read as the agent's work, and the
/// range grades that line as the line alone does.
#[test]
fn a_line_range_maps_each_run_of_lines_to_its_revision() {
    if !has_git() {
        return;
    }
    let env = Env::new("line-runs");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let w = env
        .histor_in(&app, &["begin"], &[], b"")
        .out()
        .trim()
        .to_string();
    let agent = commit(
        &app,
        "f.txt",
        "a\nb\n",
        &format!("agent\n\nHistor-Work: {w}\n"),
    );
    let tree = app.to_str().unwrap();
    let kept = env.histor_in(
        &app,
        &["keep", "--repo", tree, &format!("git:{agent}")],
        &[],
        b"",
    );
    assert_eq!(kept.code, 0, "{}", String::from_utf8_lossy(&kept.stderr));
    let human = commit(&app, "f.txt", "a\nb\nc\n", "human");
    let (agent, human) = (format!("git:sha1:{agent}"), format!("git:sha1:{human}"));

    let trace = |q: &str| {
        let t = env.histor_in(&app, &["--json", "trace", q], &[], b"");
        assert_eq!(t.code, 0, "{q}: {}", String::from_utf8_lossy(&t.stderr));
        t.json()
    };
    // The cause_unknown and work_unknown rows of one subject.
    let reach = |v: &serde_json::Value, subject: &str| -> Vec<serde_json::Value> {
        v["gaps"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|g| g["subject"] == subject)
            .filter(|g| g["code"] == "cause_unknown" || g["code"] == "work_unknown")
            .cloned()
            .collect()
    };

    let range = trace("line:f.txt:1-3");
    assert_eq!(
        range["query"]["lines"],
        serde_json::json!({"start": 1, "end": 3, "blame": [
            {"start": 1, "end": 2, "revision": agent},
            {"start": 3, "end": 3, "revision": human},
        ]}),
        "{range}"
    );
    assert_eq!(range["status"], "partial", "{range}");
    assert_eq!(reach(&range, &agent), Vec::<serde_json::Value>::new());
    let human_gaps = reach(&range, &human);
    assert_eq!(human_gaps.len(), 1, "{range}");
    assert_eq!(human_gaps[0]["code"], "cause_unknown", "{range}");

    // Line 3 alone: no record, and the same gap row for its revision.
    let alone = trace("line:f.txt:3");
    assert_eq!(alone["status"], "no_record", "{alone}");
    assert_eq!(reach(&alone, &human), human_gaps, "{alone}");
    assert_eq!(
        alone["query"]["lines"]["blame"],
        serde_json::json!([{"start": 3, "end": 3, "revision": human}])
    );

    // Text prints each run in the selector section, abbreviated.
    let t = env.histor_in(&app, &["trace", "line:f.txt:1-3"], &[], b"");
    let out = t.out();
    for want in [
        format!("blame 1-2 {}\n", &agent[..21]),
        format!("blame 3-3 {}\n", &human[..21]),
    ] {
        assert!(out.contains(&want), "{want:?} in {out}");
    }
}

fn pre_push_formats(format: &str) {
    let env = Env::new(&format!("hook-push-{format}"));
    let app = repo(&env.dir.join("app"), format);
    let old = git(&app, &["rev-parse", "HEAD"]);
    let gone = commit(&app, "g.txt", "gone\n", "deleted branch");
    git(&app, &["reset", "-q", "--hard", &old]);
    let new = amend(&app, "rewrite");
    env.scope("demo", &[], &[&app], &[]);
    let zero = "0".repeat(old.len());
    let stdin = format!(
        "refs/heads/main {new} refs/heads/main {old}\n(delete) {zero} refs/heads/gone {gone}\nrefs/heads/x {new} refs/heads/x {zero}\n"
    );
    let tree = app.to_str().unwrap();
    let bound = [("HISTOR_WORK", WORK_A), ("HISTOR_WORKTREE", tree)];
    let r = env.histor_in(
        &app,
        &[
            "--json",
            "hook",
            "pre-push",
            "origin",
            "https://forge.example/acme/app",
        ],
        &bound,
        stdin.as_bytes(),
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    let mut targets: Vec<String> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["target"].as_str().unwrap().to_string())
        .collect();
    targets.sort();
    let mut want = vec![
        format!("git:{format}:{old}"),
        format!("git:{format}:{gone}"),
    ];
    want.sort();
    assert_eq!(targets, want);
    let rec = read_record(&env.vault("demo"), v["record"].as_str().unwrap());
    assert_eq!(rec["work"][0], WORK_A);
    let b = body(&env, "demo", v["record"].as_str().unwrap());
    assert_eq!(b["details"]["items"][0]["role"], "superseded");

    let unknown = format!(
        "{} {} refs/heads/y {}\n",
        "refs/heads/y",
        new,
        "1".repeat(old.len())
    );
    let r = env.histor_in(
        &app,
        &["hook", "pre-push", "origin", "u"],
        &[],
        unknown.as_bytes(),
    );
    assert_eq!(r.code, 1, "missing ancestry stops the push under refuse");
}

/// §FS-hook.2: replaced and deleted remote heads are kept as superseded with
/// the bound work, for SHA-1 and SHA-256; unknown ancestry refuses.
#[test]
fn pre_push_keeps_replaced_and_deleted_heads() {
    if !has_git() {
        return;
    }
    pre_push_formats("sha1");
    pre_push_formats("sha256");
}

/// §FS-hook.2 item 1 §DF-push-rewrites: a head the bound work pushes over is
/// related to it by `rewrites`, never `part-of`; the push asserts nothing
/// about which work produced the head.
#[test]
fn pre_push_relates_a_replaced_head_by_rewrites() {
    if !has_git() {
        return;
    }
    let env = Env::new("hook-push-rewrites");
    let app = repo(&env.dir.join("app"), "sha1");
    let old = git(&app, &["rev-parse", "HEAD"]);
    let new = amend(&app, "rewrite");
    env.scope("demo", &[], &[&app], &[]);
    let stdin = format!("refs/heads/main {new} refs/heads/main {old}\n");
    let tree = app.to_str().unwrap();
    let bound = [("HISTOR_WORK", WORK_B), ("HISTOR_WORKTREE", tree)];
    let r = env.histor_in(
        &app,
        &["hook", "pre-push", "origin", "u"],
        &bound,
        stdin.as_bytes(),
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let rec = read_record(&env.vault("demo"), &head(&env.vault("demo")));
    assert_eq!(rec["work"][0], WORK_B, "the record names the pushing work");
    let target = format!("git:sha1:{old}");
    let t = env.histor(&["trace", "--scope", "demo", &target, "--format", "json"]);
    assert_eq!(t.code, 0, "{}", String::from_utf8_lossy(&t.stderr));
    let rels: Vec<String> = t.json()["relations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| format!("{} {} {} {}", r["from"], r["type"], r["to"], r["basis"]))
        .collect();
    assert_eq!(
        rels,
        [format!(
            "\"{WORK_B}\" \"rewrites\" \"{target}\" \"declared\""
        )]
    );
}

/// §FS-trace.9 item 1 §FS-trace.9 item 7 §FS-trace.7 item 1
/// §DF-rewriter-is-not-a-producer: a head no work produced, pushed over under
/// a binding, still answers `work_unknown`; the pushing work is a node only
/// as its rewriter, and the PR block does not list it.
#[test]
fn a_pushed_over_head_keeps_its_unknown_producer() {
    if !has_git() {
        return;
    }
    let env = Env::new("hook-push-rewriter");
    let app = repo(&env.dir.join("app"), "sha1");
    let old = git(&app, &["rev-parse", "HEAD"]);
    let new = amend(&app, "rewrite");
    env.scope("demo", &[], &[&app], &[]);
    let stdin = format!("refs/heads/main {new} refs/heads/main {old}\n");
    let tree = app.to_str().unwrap();
    let bound = [("HISTOR_WORK", WORK_B), ("HISTOR_WORKTREE", tree)];
    let r = env.histor_in(
        &app,
        &["hook", "pre-push", "origin", "u"],
        &bound,
        stdin.as_bytes(),
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let target = format!("git:sha1:{old}");
    let t = env.histor(&["trace", "--scope", "demo", &target, "--format", "json"]);
    assert_eq!(t.code, 0, "{}", String::from_utf8_lossy(&t.stderr));
    let j = t.json();
    assert_eq!(j["status"], "partial");
    let works: Vec<&str> = j["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["kind"] == "work")
        .filter_map(|n| n["id"].as_str())
        .collect();
    assert_eq!(works, [WORK_B], "the rewriter stays a node of the answer");
    let gaps: Vec<String> = j["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| format!("{} {}", g["code"], g["subject"]))
        .collect();
    assert!(
        gaps.contains(&format!("\"work_unknown\" \"{target}\"")),
        "{gaps:?}"
    );
    assert!(
        gaps.iter().all(|g| !g.contains(WORK_B)),
        "the rewriter's requirements are not graded: {gaps:?}"
    );
    let block = env.histor(&["trace", "--scope", "demo", &target, "--format", "pr"]);
    assert_eq!(block.code, 0, "{}", String::from_utf8_lossy(&block.stderr));
    assert!(!block.out().contains("Histor-Work:"), "{}", block.out());
    // The pushing work's own answer still reaches the head it rewrote.
    let w = env.histor(&["trace", "--scope", "demo", WORK_B, "--format", "json"]);
    let nodes = w.json()["nodes"].to_string();
    assert!(nodes.contains(&target), "{nodes}");
}

/// A commit that replaces HEAD instead of descending from it.
fn amend(dir: &Path, msg: &str) -> String {
    git(
        dir,
        &["commit", "-q", "--amend", "--allow-empty", "-m", msg],
    );
    git(dir, &["rev-parse", "HEAD"])
}

/// §FS-hook.2 item 1 §DF-push-fast-forward: a fast-forward leaves the old
/// head on the ref, so nothing is kept for it; in the same push a
/// rewritten ref keeps only its replaced head.
#[test]
fn pre_push_keeps_nothing_for_a_fast_forward() {
    if !has_git() {
        return;
    }
    let env = Env::new("hook-push-ff");
    let app = repo(&env.dir.join("app"), "sha1");
    let old = git(&app, &["rev-parse", "HEAD"]);
    let new = commit(&app, "n.txt", "new\n", "next");
    env.scope("demo", &[], &[&app], &[]);
    let tree = app.to_str().unwrap();
    let bound = [("HISTOR_WORK", WORK_A), ("HISTOR_WORKTREE", tree)];
    let before = head(&env.vault("demo"));
    let stdin = format!("refs/heads/main {new} refs/heads/main {old}\n");
    let args = ["--json", "hook", "pre-push", "origin", "u"];
    let r = env.histor_in(&app, &args, &bound, stdin.as_bytes());
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(
        head(&env.vault("demo")),
        before,
        "a fast-forward appends nothing"
    );
    let target = format!("git:sha1:{old}");
    let t = env.histor(&["trace", "--scope", "demo", &target, "--json"]);
    assert_eq!(t.json()["status"], "no_record", "{}", t.out());

    let side = amend(&app, "rewrite");
    let stdin = format!(
        "refs/heads/main {new} refs/heads/main {old}\nrefs/heads/s {side} refs/heads/s {new}\n"
    );
    let r = env.histor_in(&app, &args, &bound, stdin.as_bytes());
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    let targets: Vec<&str> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["target"].as_str().unwrap())
        .collect();
    assert_eq!(targets, [format!("git:sha1:{new}")]);
}

/// §FS-hook.2 item 1 §FS-revisions.4 item 4: a replaced annotated tag is
/// kept as the tag object the remote named, not peeled to its commit, and
/// trace answers for it.
#[test]
fn pre_push_keeps_a_replaced_annotated_tag_as_itself() {
    if !has_git() {
        return;
    }
    let env = Env::new("hook-push-tag");
    let app = repo(&env.dir.join("app"), "sha1");
    git(&app, &["tag", "-a", "v1", "-m", "first"]);
    let old = git(&app, &["rev-parse", "v1"]);
    let peeled = git(&app, &["rev-parse", "v1^{commit}"]);
    assert_ne!(old, peeled, "an annotated tag is its own object");
    commit(&app, "n.txt", "new\n", "next");
    git(&app, &["tag", "-f", "-a", "v1", "-m", "second"]);
    let new = git(&app, &["rev-parse", "v1"]);
    env.scope("demo", &[], &[&app], &[]);
    let stdin = format!("refs/tags/v1 {new} refs/tags/v1 {old}\n");
    let tree = app.to_str().unwrap();
    let bound = [("HISTOR_WORK", WORK_A), ("HISTOR_WORKTREE", tree)];
    let r = env.histor_in(
        &app,
        &["--json", "hook", "pre-push", "origin", "u"],
        &bound,
        stdin.as_bytes(),
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let target = format!("git:sha1:{old}");
    assert_eq!(r.json()["items"][0]["target"], target.as_str());
    let args = ["trace", "--scope", "demo", &target, "--json"];
    for t in [env.histor(&args), env.histor_in(&app, &args, &[], b"")] {
        let v = t.json();
        assert_eq!(v["nodes"][0]["id"], target.as_str(), "{v}");
        assert_ne!(v["status"], "no_record", "{v}");
        assert!(
            v["artifacts"]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| a["kind"] == "bundle" && a["state"] == "present"),
            "{v}"
        );
    }
}

/// §FS-hook.2 item 4: a repository no scope enrolls is not histor's.
#[test]
fn pre_push_in_an_unenrolled_repository_keeps_nothing() {
    if !has_git() {
        return;
    }
    let env = Env::new("hook-unenrolled");
    let app = repo(&env.dir.join("app"), "sha1");
    let other = repo(&env.dir.join("other"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let before = head(&env.vault("demo"));
    let oid = git(&other, &["rev-parse", "HEAD"]);
    let stdin = format!("refs/heads/main {oid} refs/heads/main {oid}\n");
    let r = env.histor_in(
        &other,
        &["hook", "pre-push", "o", "u"],
        &[],
        stdin.as_bytes(),
    );
    assert_eq!(r.code, 0);
    assert!(r.stdout.is_empty());
    assert_eq!(head(&env.vault("demo")), before);
}

/// §FS-hook.2 item 2 §DF-push-reads-ref-bytes: git allows a ref name that is
/// not UTF-8, so such a name never stops a push: a repository no scope
/// enrolls passes, and a replaced head under it is kept, observed on the name
/// read as UTF-8 with U+FFFD for each invalid sequence.
#[test]
fn pre_push_reads_a_ref_name_that_is_not_utf8() {
    if !has_git() {
        return;
    }
    let env = Env::new("hook-push-bytes");
    let app = repo(&env.dir.join("app"), "sha1");
    let other = repo(&env.dir.join("other"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let zero = "0".repeat(40);
    let tuple = |local: &str, remote: &str| {
        let r: &[u8] = b"refs/heads/caf\xe9";
        [
            r,
            b" ",
            local.as_bytes(),
            b" ",
            r,
            b" ",
            remote.as_bytes(),
            b"\n",
        ]
        .concat()
    };
    let mine = git(&other, &["rev-parse", "HEAD"]);
    let r = env.histor_in(
        &other,
        &["hook", "pre-push", "o", "u"],
        &[],
        &tuple(&mine, &zero),
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert!(r.stdout.is_empty() && r.stderr.is_empty());

    let old = git(&app, &["rev-parse", "HEAD"]);
    let new = amend(&app, "rewrite");
    let args = ["--json", "hook", "pre-push", "origin", "u"];
    let r = env.histor_in(&app, &args, &[], &tuple(&new, &old));
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "held", "{v}");
    let b = body(&env, "demo", v["record"].as_str().unwrap());
    let seen = &b["details"]["attributes"][format!("git:sha1:{old}").as_str()]["observed_on"];
    assert_eq!(seen, &serde_json::json!(["refs/heads/caf\u{fffd}"]), "{b}");
}

/// §FS-trace.9 item 3 §FS-begin.1 item 3: a work begun twice shows two
/// launches on its node, each with its record, worktree, repository and root,
/// in chain order.
#[test]
fn trace_of_a_work_shows_each_launch() {
    if !has_git() {
        return;
    }
    let env = Env::new("begin-trace-launches");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let w = env
        .histor_in(&app, &["begin"], &[], b"")
        .out()
        .trim()
        .to_string();
    let first = head(&env.vault("demo"));
    let r = env.histor_in(&app, &["begin", "--work", &w], &[], b"");
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let second = head(&env.vault("demo"));

    let v = env
        .histor_in(&app, &["--json", "trace", &w], &[], b"")
        .json();
    // The scope enrolls no producer source, so the answer is partial.
    // §FS-trace.9 item 6
    assert_eq!(v["status"], "partial");
    let node = &v["nodes"][0];
    assert_eq!(node["id"], w.as_str());
    let repository = env.repo_id("demo");
    let launch = |rec: &str| {
        serde_json::json!({"record": rec, "repository": repository,
                           "root": null, "worktree": app.to_str().unwrap()})
    };
    assert_eq!(
        node["attributes"]["launches"],
        serde_json::json!([launch(&first), launch(&second)])
    );
}

/// A work the scope has recorded: one bind-only begin mints it. §FS-begin.2
fn mint(env: &Env, app: &Path) -> String {
    let r = env.histor_in(app, &["begin"], &[], b"");
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    r.out().trim().to_string()
}
