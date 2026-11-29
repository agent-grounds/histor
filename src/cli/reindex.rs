//! `histor reindex`: under the lock, rebuild `index/` and `refs/` from the
//! authoritative history and reclaim `tmp/` leftovers. It never touches
//! objects, records or `HEAD`; the result is `noop` with `record` set to
//! `HEAD`. §FS-reindex

use super::{resolve_read, ErrorEnv, Global, Outcome, ResultEnv};
use crate::store::{index, lock, reclaim_staging};

const OP: &str = "reindex";

#[derive(clap::Args, Debug)]
pub struct Args {}

pub fn run(g: &Global, _a: Args) -> Outcome {
    let rebuild = || -> Result<ResultEnv, ErrorEnv> {
        let target = resolve_read(g, OP, None, None)?
            .ok_or_else(|| ErrorEnv::new(OP, "scope_unknown", "no scope"))?;
        let store = target.open(OP)?;
        let store_err = |e| ErrorEnv::from_store(OP, e);
        let _lock = lock::exclusive(&store.vault).map_err(store_err)?;
        reclaim_staging(&store.vault);
        let head = store.head().map_err(store_err)?;
        let chain = store.chain(&head).map_err(store_err)?;
        index::rebuild(&store.vault, &head, &chain).map_err(store_err)?;
        Ok(ResultEnv::noop(OP, Some(head), vec![], vec![]))
    };
    match rebuild() {
        Ok(result) => Outcome::changed(g, &result, None),
        Err(e) => Outcome::refuse(e),
    }
}
