//! `fixtures/replica/manifest.json`, `histor.replica.manifest.v1`: the
//! limits the bound is measured at, the count and seed of the random
//! kills, every failpoint with its crash, and every case of the proof with
//! the tests that prove it. Checked whole before anything runs.
//! §FS-acceptance.7 item 6
#![warn(dead_code, unused_imports)]

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde_json::Value;

pub const SCHEMA: &str = "histor.replica.manifest.v1";

#[derive(Debug)]
pub struct Manifest {
    pub max_record_bytes: u64,
    pub max_object_bytes: u64,
    pub kills: u64,
    pub seed: u64,
    /// Each failpoint and its proof: `crash`, the runner's own, or an
    /// integration test that crashes there.
    pub failpoints: Vec<(String, String)>,
    /// Each case of the proof and the names of what proves it.
    pub cases: Vec<(String, Vec<String>)>,
}

fn number(v: &Value, key: &str) -> Result<u64, String> {
    v[key]
        .as_u64()
        .ok_or(format!("the manifest's {key} is no number"))
}

fn text(v: &Value, key: &str) -> Result<String, String> {
    (v[key].as_str().map(String::from)).ok_or(format!("an entry's {key} is no string: {v}"))
}

pub fn read(path: &Path) -> Result<Manifest, String> {
    let bytes = fs::read(path).map_err(|e| format!("the manifest: {e}"))?;
    let v: Value = serde_json::from_slice(&bytes).map_err(|e| format!("the manifest: {e}"))?;
    if v["schema"] != SCHEMA {
        return Err(format!("the manifest's schema is not {SCHEMA}"));
    }
    let list = |key: &str| v[key].as_array().cloned().ok_or(format!("no {key} list"));
    let mut failpoints = Vec::new();
    for f in list("failpoints")? {
        failpoints.push((text(&f, "point")?, text(&f, "proof")?));
    }
    let mut cases = Vec::new();
    for c in list("cases")? {
        let proofs = (c["proof"].as_array().into_iter().flatten())
            .map(|p| {
                p.as_str()
                    .map(String::from)
                    .ok_or(format!("a proof of {c}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        cases.push((text(&c, "case")?, proofs));
    }
    Ok(Manifest {
        max_record_bytes: number(&v["bound"], "max_record_bytes")?,
        max_object_bytes: number(&v["bound"], "max_object_bytes")?,
        kills: number(&v["kills"], "count")?,
        seed: number(&v["kills"], "seed")?,
        failpoints,
        cases,
    })
}

/// Every point the source declares, by its `failpoint!` and `failpoint_io!`
/// calls, as the build's own unit test reads them.
pub fn declared(repo: &Path) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut todo = vec![repo.join("src")];
    while let Some(dir) = todo.pop() {
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                todo.push(p);
                continue;
            }
            if p.ends_with("failpoint.rs") {
                continue;
            }
            let text = fs::read_to_string(&p).unwrap_or_default();
            for call in [
                concat!("failpoint", "!(\""),
                concat!("failpoint", "_io!(\""),
            ] {
                for rest in text.split(call).skip(1) {
                    found.insert(rest.split('"').next().unwrap_or_default().to_string());
                }
            }
        }
    }
    found
}

/// The points whose `histor-failpoint:` marker the binary carries: at each
/// marker, the longest declared name that follows it.
pub fn carried(binary: &[u8], points: &BTreeSet<String>) -> BTreeSet<String> {
    const MARK: &[u8] = b"histor-failpoint:";
    let mut out = BTreeSet::new();
    let mut at = 0;
    while let Some(i) = binary[at..].windows(MARK.len()).position(|w| w == MARK) {
        let rest = &binary[at + i + MARK.len()..];
        let best =
            (points.iter().filter(|p| rest.starts_with(p.as_bytes()))).max_by_key(|p| p.len());
        out.extend(best.cloned());
        at += i + MARK.len();
    }
    out
}

/// A test a default build runs, `default:<file>::<function>`: the file
/// declares the function.
fn default_test(repo: &Path, name: &str) -> bool {
    let Some((file, function)) = name.rsplit_once("::") else {
        return false;
    };
    let text = fs::read_to_string(repo.join(file)).unwrap_or_default();
    text.contains(&format!("fn {function}("))
}

/// Everything the manifest names that does not resolve, and every
/// failpoint, case or test it leaves out.
pub fn check(m: &Manifest, repo: &Path, binary: &[u8], tests: &BTreeSet<&str>) -> Vec<String> {
    let mut out = crate::table::check(repo);
    let declared = declared(repo);
    let named: BTreeSet<String> = m.failpoints.iter().map(|(p, _)| p.clone()).collect();
    out.extend((declared.difference(&named)).map(|p| format!("the failpoint {p} has no crash")));
    out.extend((named.difference(&declared)).map(|p| format!("no source declares {p}")));
    let carried = carried(binary, &declared);
    out.extend((declared.difference(&carried)).map(|p| format!("the build lacks the point {p}")));
    let crashes = crate::crash::points();
    for (point, proof) in &m.failpoints {
        let ok = match proof.as_str() {
            "crash" => crashes.contains(&point.as_str()),
            test => {
                tests.contains(test) && {
                    let module = test.split("::").next().unwrap_or_default();
                    let file = repo.join(format!("tests/integration/{module}.rs"));
                    fs::read_to_string(file)
                        .unwrap_or_default()
                        .contains(point.as_str())
                }
            }
        };
        if !ok {
            out.push(format!(
                "the failpoint {point}'s proof {proof} reaches no crash there"
            ));
        }
    }
    for (case, proofs) in &m.cases {
        if proofs.is_empty() {
            out.push(format!("the case {case:?} has no proof"));
        }
        for p in proofs {
            let ok = match p.split_once(':') {
                Some(("crash", point)) => crashes.contains(&point),
                Some(("default", name)) => default_test(repo, name),
                _ => ["kills", "bound"].contains(&p.as_str()) || tests.contains(p.as_str()),
            };
            if !ok {
                out.push(format!(
                    "the case {case:?} names {p}, which the runner does not hold"
                ));
            }
        }
    }
    out
}
