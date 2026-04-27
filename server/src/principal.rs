//! Principal construction for the server skin.
//!
//! SPEC non_goals: "no auth / access control on server" (v1). Therefore no
//! auth middleware; every request gets a default anonymous Principal. This
//! mirrors the cli skin, which also constructs its Principal inline rather
//! than via a dedicated port. If auth lands later, swap this helper for a
//! proper Principal port + middleware per protocol §2.e rule 5.
//!
//! Transport only — no logic beyond Principal construction.

use vauban_contract::result::PrincipalKind;
use vauban_contract::Principal;

/// Anonymous Principal used for every server-originated Command in v1.
pub fn anonymous() -> Principal {
    Principal {
        id: "anonymous".to_string(),
        kind: PrincipalKind::Human,
    }
}
