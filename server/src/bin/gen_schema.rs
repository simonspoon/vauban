//! Regenerate `api-schema.json` from the frozen contract types.
//!
//! Usage: `cargo run --bin gen-schema -p vauban-server > server/api-schema.json`
//!
//! The schema documents each HTTP route + a representative JSON sample of
//! its response body built from contract types via serde. If contract
//! shapes drift, the sample shifts and the committed `api-schema.json`
//! no longer matches — `schema_matches_contract` test fails. That is the
//! "regenerated from contract" guarantee the protocol calls for.

fn main() {
    let doc = vauban_server::schema::build_schema();
    let s = serde_json::to_string_pretty(&doc).expect("schema serializes");
    println!("{}", s);
}
