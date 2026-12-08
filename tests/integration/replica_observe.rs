//! The sender's observations as a test sees them: seeded, aged past the
//! hold and read back, with no clock of the sender's overridden
//! (§FS-replica.9 item 3, §FS-acceptance.4). A record a test writes has to
//! wait out the hold like any other, so every session a test drives through
//! [`Origin::command`] first ages what the sender will see.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::common::{canonical, record_path};
use crate::replica_sender::Origin;

impl Origin {
    /// Each configured row's scope id and vault, read from the configuration.
    pub fn rows(&self) -> Vec<(String, PathBuf)> {
        let text = fs::read_to_string(&self.config).unwrap_or_default();
        let t: toml::Table = text.parse().unwrap_or_default();
        let rows = t.get("scope").and_then(|v| v.as_array()).cloned();
        let field = |r: &toml::Value, k: &str| r.get(k)?.as_str().map(str::to_string);
        rows.unwrap_or_default()
            .iter()
            .filter_map(|r| Some((field(r, "id")?, PathBuf::from(field(r, "vault")?))))
            .collect()
    }

    /// Seeds each configured scope's observations, with no clock of the
    /// sender's overridden (§FS-replica.9 item 3, §FS-acceptance.4): its
    /// current head, when that is a plain file, and every observation
    /// already there, each first seen 25 hours ago. A state directory that
    /// is not a plain one this uid may write is left alone.
    pub fn age(&self) {
        let meta = fs::symlink_metadata(&self.state);
        if meta.is_ok_and(|m| !m.is_dir() || m.permissions().mode() & 0o022 != 0) {
            return;
        }
        for (id, vault) in self.rows() {
            let Some((seq, h)) = plain_head(&vault) else {
                continue;
            };
            let dir = self.state.join("scopes").join(&id);
            let file = dir.join("observations.json");
            let mut obs: Vec<Value> = fs::read(&file)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            let cut = json!({"seq": seq.to_string(), "head": h});
            if !obs
                .iter()
                .any(|o| o["seq"] == cut["seq"] && o["head"] == cut["head"])
            {
                obs.push(cut);
            }
            for o in &mut obs {
                o["first_seen"] = json!(ago(25));
            }
            fs::create_dir_all(&dir).unwrap();
            fs::write(&file, canonical(&Value::from(obs))).unwrap();
        }
    }

    /// Writes this scope's observations: `(seq, head, hours ago)` each.
    pub fn observe(&self, seen: &[(u64, &str, u64)]) {
        let dir = self.state.join("scopes").join(&self.scope);
        let obs: Vec<Value> = seen
            .iter()
            .map(|(seq, h, hours)| {
                json!({"seq": seq.to_string(), "head": h, "first_seen": ago(*hours)})
            })
            .collect();
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("observations.json"), canonical(&Value::from(obs))).unwrap();
    }

    /// This scope's observations as the sender stored them.
    pub fn observations(&self) -> Vec<Value> {
        let p = self.state.join("scopes").join(&self.scope);
        let bytes = fs::read(p.join("observations.json")).unwrap_or_default();
        serde_json::from_slice(&bytes).unwrap_or_default()
    }
}

/// A vault's head `(seq, id)`, when `HEAD` and its record are plain files:
/// a FIFO or a symlink a test planted is never opened here.
fn plain_head(vault: &Path) -> Option<(u64, String)> {
    let plain = |p: &Path| fs::symlink_metadata(p).is_ok_and(|m| m.is_file());
    let at = vault.join("HEAD");
    let h = plain(&at).then(|| fs::read_to_string(&at).ok())??;
    let h = h.trim_end().to_string();
    if !h.starts_with("record:") {
        return None;
    }
    let rec = record_path(vault, &h);
    let bytes = plain(&rec).then(|| fs::read(&rec).ok())??;
    let v: Value = serde_json::from_slice(&bytes).ok()?;
    Some((v["seq"].as_str()?.parse().ok()?, h))
}

/// The time `hours` ago, as the sender writes a time (§FS-canonical-json.4).
pub fn ago(hours: u64) -> String {
    let t = SystemTime::now() - Duration::from_secs(hours * 3600);
    let d = t.duration_since(UNIX_EPOCH).unwrap();
    let (days, rem) = ((d.as_secs() / 86_400) as i64, d.as_secs() % 86_400);
    // Howard Hinnant's days-to-civil conversion.
    let z = days + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{day:02}T{:02}:{:02}:{:02}.{:06}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60,
        d.subsec_micros()
    )
}
