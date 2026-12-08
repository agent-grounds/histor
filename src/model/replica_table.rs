//! The scope file's `[replica]` table, which marks the scope's vault as an
//! enrolled replica epoch: the absolute epoch directory, its pinned control
//! verifier and the epoch the control must bind. §FS-scope-file.3 item 6

use std::path::PathBuf;

use toml::{Table, Value};

/// `[replica]`. §FS-scope-file.3 item 6
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replica {
    /// `control`: the epoch directory, an absolute path.
    pub control: PathBuf,
    /// `control_verifier`, `<program>@sha256:<64hex>`.
    pub verifier: String,
    /// `epoch`: the epoch the vault is, which its control must bind.
    pub epoch: u64,
}

/// Reads the table of a scope file whose keys and value types are already
/// checked, or `None` without one: all three keys or none, an absolute
/// `control` and a positive `epoch`, each refused otherwise with its
/// reason, exit 2. §FS-scope-file.3 items 3 and 6
pub fn read(table: &Table) -> Result<Option<Replica>, String> {
    let Some(t) = table.get("replica").and_then(Value::as_table) else {
        return Ok(None);
    };
    let text = |k: &str| t.get(k).and_then(Value::as_str);
    let epoch = t.get("epoch").and_then(Value::as_integer);
    let (Some(control), Some(verifier), Some(epoch)) =
        (text("control"), text("control_verifier"), epoch)
    else {
        return Err("[replica] needs control, control_verifier and epoch".into());
    };
    let control = PathBuf::from(control);
    if !control.is_absolute() {
        return Err("[replica] control is an absolute path".into());
    }
    let epoch = u64::try_from(epoch)
        .ok()
        .filter(|e| *e >= 1)
        .ok_or("[replica] epoch is a positive integer")?;
    Ok(Some(Replica {
        control,
        verifier: verifier.to_string(),
        epoch,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(body: &str) -> Table {
        format!("[replica]\n{body}").parse().unwrap()
    }

    /// §FS-scope-file.3 item 6: all three keys, an absolute directory and a
    /// positive epoch, or a refusal.
    #[test]
    fn the_table_needs_all_three_keys_an_absolute_directory_and_an_epoch() {
        let ok = table("control = \"/e\"\ncontrol_verifier = \"/v\"\nepoch = 2\n");
        let r = read(&ok).unwrap().unwrap();
        assert_eq!(
            (r.control, r.verifier, r.epoch),
            ("/e".into(), "/v".into(), 2)
        );
        assert_eq!(read(&Table::new()), Ok(None));
        for body in [
            "control = \"/e\"\ncontrol_verifier = \"/v\"\n",
            "control = \"/e\"\nepoch = 2\n",
            "control = \"e\"\ncontrol_verifier = \"/v\"\nepoch = 2\n",
            "control = \"/e\"\ncontrol_verifier = \"/v\"\nepoch = 0\n",
            "control = \"/e\"\ncontrol_verifier = \"/v\"\nepoch = -1\n",
            "",
        ] {
            assert!(read(&table(body)).is_err(), "{body:?}");
        }
    }
}
