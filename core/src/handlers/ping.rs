//! Placeholder handler. Ping → Pong. Replace with real commands.

use vauban_contract::result::PingResult;
use vauban_contract::{Error, Principal};

pub fn handle(_principal: Principal) -> Result<PingResult, Error> {
    Ok(PingResult {
        pong: "pong".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use vauban_contract::result::PrincipalKind;

    #[test]
    fn ping_returns_pong() {
        let p = Principal {
            id: "test".into(),
            kind: PrincipalKind::System,
        };
        let r = handle(p).unwrap();
        assert_eq!(r.pong, "pong");
    }
}
