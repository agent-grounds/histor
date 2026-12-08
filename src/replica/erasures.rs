//! What the sender's status shows of one scope's erasures, read from its
//! state alone: each intent a receipt covered still pending, with when it
//! was sent and its age, and each acknowledged one with the host's snapshot
//! and when it was verified, attesting live removal only. Ids, times,
//! counts and codes only; `replica status` shows it as the scope's
//! `intents`, beside the acknowledgements the last session rejected.
//! §FS-replica.9 item 9 §FS-replica.10 item 6

use std::time::SystemTime;

use serde_json::{json, Value};

use super::state::ScopeState;
use crate::store::canonical;

/// What an acknowledgement attests: the live replica's removal, never that
/// snapshots or backups expired. §FS-replica.10 item 4
pub const ATTESTS: &str = "live_removal_only";

/// The erasures of a scope as of `now`: `{pending, acknowledged}`. A
/// pending intent's `age` is the whole seconds since `sent_at`, `"0"` for
/// one in the future. §FS-replica.9 item 9
pub fn erasures(state: &ScopeState, now: SystemTime) -> Value {
    let (mut pending, mut acknowledged) = (Vec::new(), Vec::new());
    for e in &state.intents {
        let (epoch, intent) = (&e["epoch"], &e["intent"]);
        match &e["ack"] {
            Value::Null => {
                let sent = e["sent_at"].as_str().and_then(canonical::parse_utc);
                let age = sent.map(|t| now.duration_since(t).map_or(0, |d| d.as_secs()));
                pending.push(json!({
                    "epoch": epoch,
                    "intent": intent,
                    "sent_at": e["sent_at"],
                    "age": age.map(canonical::decimal),
                }));
            }
            a => acknowledged.push(json!({
                "epoch": epoch,
                "intent": intent,
                "snapshot": a["snapshot"],
                "verified_at": a["verified_at"],
                "attests": ATTESTS,
            })),
        }
    }
    json!({"pending": pending, "acknowledged": acknowledged})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    /// §FS-replica.9 item 9: pending with its age, acknowledged with its
    /// snapshot and `verified_at`, labelled as live removal only.
    #[test]
    fn erasures_show_pending_ages_and_what_an_acknowledgement_attests() {
        let intent = |c: char| format!("record:{}", c.to_string().repeat(64));
        let state = ScopeState {
            intents: vec![
                json!({"epoch": "1", "intent": intent('a'), "targets_digest": "d",
                       "sent_at": "1970-01-01T00:01:00.000000Z", "ack": null}),
                json!({"epoch": "2", "intent": intent('b'), "targets_digest": "d",
                       "sent_at": "1970-01-01T00:00:00.000000Z",
                       "ack": {"snapshot": "zfs@daily", "verified_at": "1970-01-01T00:00:09.000000Z"}}),
                json!({"epoch": "2", "intent": intent('c'), "targets_digest": "d",
                       "sent_at": "1970-01-02T00:00:00.000000Z", "ack": null}),
            ],
            ..ScopeState::default()
        };
        let v = erasures(&state, UNIX_EPOCH + Duration::from_secs(3600));
        assert_eq!(v["pending"][0]["age"], json!("3540"));
        assert_eq!(v["pending"][1]["age"], json!("0"), "a time in the future");
        assert_eq!(v["pending"][1]["intent"], json!(intent('c')));
        let acked = &v["acknowledged"][0];
        assert_eq!(acked["snapshot"], json!("zfs@daily"));
        assert_eq!(acked["verified_at"], json!("1970-01-01T00:00:09.000000Z"));
        assert_eq!(
            (&acked["epoch"], &acked["attests"]),
            (&json!("2"), &json!(ATTESTS))
        );
    }
}
