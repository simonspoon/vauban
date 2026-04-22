//! Variant-coverage tests for diagram commands.
//!
//! Every `Command` variant has at least one happy-path test, and every
//! `DiagramError` variant is exercised through at least one path.

use std::sync::Arc;
use std::time::Duration;

use vauban_contract::diagram::{DiagramError, DiagramEvent, DiagramId, Timestamp};
use vauban_contract::result::{Principal, PrincipalKind};
use vauban_contract::{Command, Error};

use vauban_core::adapters::memory::{
    FixedClock, InMemoryDiagramStore, InMemoryEventBus, SeqIdGen,
};
use vauban_core::ports::{DiagramStore, EventBus};
use vauban_core::{Kernel, Payload};

fn principal() -> Principal {
    Principal {
        id: "test".into(),
        kind: PrincipalKind::System,
    }
}

fn build_kernel() -> (Kernel, Arc<InMemoryDiagramStore>, Arc<InMemoryEventBus>) {
    let store = Arc::new(InMemoryDiagramStore::new());
    let bus = Arc::new(InMemoryEventBus::new());
    let clock = Arc::new(FixedClock::from_millis(1_700_000_000_000));
    let id_gen = Arc::new(SeqIdGen::new());
    let kernel = Kernel::builder()
        .store(store.clone())
        .bus(bus.clone())
        .clock(clock)
        .id_gen(id_gen)
        .build()
        .expect("all ports wired");
    (kernel, store, bus)
}

// ---------- Command::CreateDiagram ----------

#[test]
fn create_happy_writes_record_and_publishes_event() {
    let (k, store, bus) = build_kernel();
    let rx = bus.subscribe(None);

    let res = k
        .execute(
            Command::CreateDiagram {
                source: "graph TD\n  A --> B".into(),
                title: Some("flow".into()),
            },
            principal(),
        )
        .unwrap();

    let Payload::DiagramCreated(created) = res else {
        panic!("wrong payload");
    };
    assert_eq!(created.id.as_str(), "diag00000001");
    assert_eq!(created.created_at, Timestamp(1_700_000_000_000));

    let rec = store.get(&created.id).unwrap();
    assert_eq!(rec.version, 1);
    assert_eq!(rec.title.as_deref(), Some("flow"));

    let ev = rx.recv_timeout(Duration::from_millis(200)).unwrap();
    match ev {
        DiagramEvent::Created { id, version, .. } => {
            assert_eq!(id.as_str(), "diag00000001");
            assert_eq!(version, 1);
        }
        _ => panic!("expected Created"),
    }
}

#[test]
fn create_invalid_syntax_returns_diagram_invalid_syntax() {
    let (k, store, _bus) = build_kernel();
    let err = k
        .execute(
            Command::CreateDiagram {
                source: "not mermaid at all".into(),
                title: None,
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(
        err,
        Error::Diagram(DiagramError::InvalidSyntax(_))
    ));
    // No record written.
    assert!(store.list().unwrap().is_empty());
}

#[test]
fn create_store_error_propagates() {
    let (k, store, _bus) = build_kernel();
    store.inject_error(DiagramError::StoreError("disk full".into()));
    let err = k
        .execute(
            Command::CreateDiagram {
                source: "graph TD\nA-->B".into(),
                title: None,
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(err, Error::Diagram(DiagramError::StoreError(_))));
}

#[test]
fn create_empty_source_rejected() {
    let (k, _store, _bus) = build_kernel();
    let err = k
        .execute(
            Command::CreateDiagram {
                source: "".into(),
                title: None,
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(
        err,
        Error::Diagram(DiagramError::InvalidSyntax(_))
    ));
}

// ---------- Command::UpdateDiagram ----------

#[test]
fn update_happy_bumps_version_and_publishes() {
    let (k, _store, bus) = build_kernel();
    let Payload::DiagramCreated(c) = k
        .execute(
            Command::CreateDiagram {
                source: "graph TD\nA-->B".into(),
                title: None,
            },
            principal(),
        )
        .unwrap()
    else {
        panic!("create failed")
    };

    let rx = bus.subscribe(Some(c.id.clone()));

    let res = k
        .execute(
            Command::UpdateDiagram {
                id: c.id.clone(),
                source: "graph TD\nA-->C".into(),
                title: Some("renamed".into()),
            },
            principal(),
        )
        .unwrap();
    let Payload::DiagramUpdated(u) = res else {
        panic!("wrong payload")
    };
    assert_eq!(u.id, c.id);
    assert_eq!(u.version, 2);

    let ev = rx.recv_timeout(Duration::from_millis(200)).unwrap();
    match ev {
        DiagramEvent::Updated {
            id,
            version,
            title,
            ..
        } => {
            assert_eq!(id, c.id);
            assert_eq!(version, 2);
            assert_eq!(title.as_deref(), Some("renamed"));
        }
        _ => panic!("expected Updated"),
    }
}

#[test]
fn update_unknown_id_is_not_found() {
    let (k, _store, _bus) = build_kernel();
    let err = k
        .execute(
            Command::UpdateDiagram {
                id: DiagramId("ghost000".into()),
                source: "graph TD\nA-->B".into(),
                title: None,
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(err, Error::Diagram(DiagramError::NotFound(_))));
}

#[test]
fn update_invalid_syntax_returns_error() {
    let (k, _store, _bus) = build_kernel();
    let Payload::DiagramCreated(c) = k
        .execute(
            Command::CreateDiagram {
                source: "graph TD\nA-->B".into(),
                title: None,
            },
            principal(),
        )
        .unwrap()
    else {
        panic!("create failed")
    };
    let err = k
        .execute(
            Command::UpdateDiagram {
                id: c.id,
                source: "totally bogus".into(),
                title: None,
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(
        err,
        Error::Diagram(DiagramError::InvalidSyntax(_))
    ));
}

#[test]
fn update_store_error_propagates() {
    let (k, store, _bus) = build_kernel();
    // Plant a record the handler will find, then force store to error
    // on the update call only. Simplest way: inject before call.
    store.inject_error(DiagramError::StoreError("offline".into()));
    let err = k
        .execute(
            Command::UpdateDiagram {
                id: DiagramId("anyid".into()),
                source: "graph TD\nA-->B".into(),
                title: None,
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(err, Error::Diagram(DiagramError::StoreError(_))));
}

// ---------- Command::ListDiagrams ----------

#[test]
fn list_happy_returns_summaries() {
    let (k, _store, _bus) = build_kernel();
    k.execute(
        Command::CreateDiagram {
            source: "graph TD\nA-->B".into(),
            title: Some("one".into()),
        },
        principal(),
    )
    .unwrap();
    k.execute(
        Command::CreateDiagram {
            source: "flowchart LR\nX-->Y".into(),
            title: Some("two".into()),
        },
        principal(),
    )
    .unwrap();

    let Payload::DiagramList(items) = k.execute(Command::ListDiagrams, principal()).unwrap()
    else {
        panic!("wrong payload");
    };
    assert_eq!(items.len(), 2);
}

#[test]
fn list_store_error_propagates() {
    let (k, store, _bus) = build_kernel();
    store.inject_error(DiagramError::StoreError("io broke".into()));
    let err = k.execute(Command::ListDiagrams, principal()).unwrap_err();
    assert!(matches!(err, Error::Diagram(DiagramError::StoreError(_))));
}

// ---------- Command::WatchDiagram ----------

#[test]
fn watch_happy_receives_created_and_updated() {
    let (k, _store, _bus) = build_kernel();

    // Subscribe first so we do not race the publish.
    let rx = k.subscribe(None, principal()).unwrap();

    let Payload::DiagramCreated(c) = k
        .execute(
            Command::CreateDiagram {
                source: "graph TD\nA-->B".into(),
                title: None,
            },
            principal(),
        )
        .unwrap()
    else {
        panic!()
    };
    k.execute(
        Command::UpdateDiagram {
            id: c.id.clone(),
            source: "graph TD\nA-->C".into(),
            title: None,
        },
        principal(),
    )
    .unwrap();

    let a = rx.recv_timeout(Duration::from_millis(200)).unwrap();
    let b = rx.recv_timeout(Duration::from_millis(200)).unwrap();
    assert!(matches!(a, DiagramEvent::Created { .. }));
    assert!(matches!(b, DiagramEvent::Updated { .. }));
}

#[test]
fn watch_specific_id_unknown_is_not_found() {
    let (k, _store, _bus) = build_kernel();
    let err = k
        .subscribe(Some(DiagramId("ghost000".into())), principal())
        .unwrap_err();
    assert!(matches!(err, Error::Diagram(DiagramError::NotFound(_))));
}

#[test]
fn watch_store_error_propagates() {
    let (k, store, _bus) = build_kernel();
    store.inject_error(DiagramError::StoreError("io gone".into()));
    let err = k
        .subscribe(Some(DiagramId("whatever".into())), principal())
        .unwrap_err();
    assert!(matches!(err, Error::Diagram(DiagramError::StoreError(_))));
}

#[test]
fn watch_variant_constructs_from_command() {
    // Variant-reach sanity: Command::WatchDiagram is pattern-matchable
    // and kernel.execute rejects it with InvalidInput so callers are
    // steered toward subscribe().
    let (k, _s, _b) = build_kernel();
    let cmd = Command::WatchDiagram {
        id: Some(DiagramId("abc12345".into())),
    };
    let err = k.execute(cmd, principal()).unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)));
}

// ---------- Error::NotFound & Error::InvalidInput sanity ----------

#[test]
fn invalid_input_returned_for_watch_via_execute() {
    let (k, _s, _b) = build_kernel();
    let err = k
        .execute(Command::WatchDiagram { id: None }, principal())
        .unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)));
}
