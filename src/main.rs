//! histor: the witness of how each change was made. `main` parses the
//! arguments, dispatches the verb and maps its outcome to the exit code.
//! §AR-cli.1

mod cli;
mod git;
// The model and store APIs also serve the verbs that capture and query
// build next (§AR-crate.4); until then their unit tests are their callers,
// so a test build still reports anything neither used nor tested.
#[cfg_attr(not(test), allow(dead_code))]
mod model;
mod restore;
mod sources;
#[cfg_attr(not(test), allow(dead_code))]
mod store;
mod trace;
mod witness;

fn main() {
    let outcome = match cli::parse(std::env::args_os()) {
        Ok(parsed) => cli::dispatch(parsed),
        Err(refused) => refused,
    };
    std::process::exit(outcome.emit());
}
