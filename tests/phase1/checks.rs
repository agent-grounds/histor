//! The named checks of the matrix, in its order. §FS-acceptance.6

use crate::harness::Ctx;
use crate::{custody, packs, store};

pub type Check = fn(&mut Ctx);

pub const CHECKS: &[(&str, Check)] = &[
    ("ingest_idempotency", store::ingest_idempotency),
    ("legacy_answers", packs::legacy_answers),
    ("native_custody_recovery", packs::native_custody_recovery),
    ("answer_equality", store::answer_equality),
    ("binding_launches_hooks", custody::binding_launches_hooks),
    ("rewrites", custody::rewrites),
    ("topologies", custody::topologies),
    ("disposal", custody::disposal),
    ("crash_integrity_index", store::crash_integrity_index),
    ("erasure_witness_scope", store::erasure_witness_scope),
    ("archive_digest", packs::archive_digest),
];
