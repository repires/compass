//! The engine's external `SearchProvider2` IPC path against a real private
//! session bus: discovery listing, search and activation, with a fake
//! provider. Nothing here reaches the developer's own bus.

#[path = "../../compass-search-provider/tests/support/bus.rs"]
#[allow(dead_code)]
mod bus;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use compass::serve::{EngineState, handle};
use compass_core::{AppIndex, JsonFrecencyStore, SystemClock};
use compass_ipc::{Request, Response, SocketPath};
use compass_search_provider::ProviderInfo;
use tokio::sync::RwLock;
use zbus::zvariant::{OwnedValue, Value};

struct MockProvider {
    calls: Arc<Mutex<Vec<String>>>,
}

#[zbus::interface(name = "org.gnome.Shell.SearchProvider2")]
impl MockProvider {
    fn get_initial_result_set(&self, terms: Vec<String>) -> Vec<String> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("initial {terms:?}"));
        vec!["doc-1".to_owned(), "doc-2".to_owned()]
    }

    fn get_result_metas(&self, ids: Vec<String>) -> Vec<HashMap<String, OwnedValue>> {
        ids.into_iter()
            .map(|id| {
                let mut meta = HashMap::new();
                for (key, value) in [
                    ("id", id.clone()),
                    ("name", format!("Letter {id}")),
                    ("description", "~/Documents/letter.odt".to_owned()),
                    ("gicon", ". GThemedIcon x-office-document".to_owned()),
                ] {
                    meta.insert(
                        key.to_owned(),
                        OwnedValue::try_from(Value::from(value)).unwrap(),
                    );
                }
                meta
            })
            .collect()
    }

    fn activate_result(&self, id: String, terms: Vec<String>, _timestamp: u32) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("activate {id} {terms:?}"));
    }

    fn launch_search(&self, _terms: Vec<String>, _timestamp: u32) {}
}

fn provider(bus_name: &str, object_path: &str) -> ProviderInfo {
    ProviderInfo {
        id: "org.mock.letters".to_owned(),
        desktop_id: Some("org.mock.Letters.desktop".to_owned()),
        bus_name: bus_name.to_owned(),
        object_path: object_path.to_owned(),
        version: 2,
    }
}

#[tokio::test]
async fn the_engine_lists_searches_and_activates_a_fake_provider() {
    let Some(bus) = bus::start_or_skip("the_engine_lists_searches_and_activates_a_fake_provider")
    else {
        return;
    };

    let calls = Arc::new(Mutex::new(Vec::new()));
    let server = zbus::connection::Builder::address(bus.address())
        .unwrap()
        .name("org.mock.Letters")
        .unwrap()
        .serve_at(
            "/mock/SearchProvider",
            MockProvider {
                calls: Arc::clone(&calls),
            },
        )
        .unwrap()
        .build()
        .await
        .unwrap();

    let client = zbus::connection::Builder::address(bus.address())
        .unwrap()
        .build()
        .await
        .unwrap();

    let dir = tempfile::tempdir().unwrap();
    let index = AppIndex::builder().dir(dir.path()).build();
    let frecency = Box::new(JsonFrecencyStore::in_memory(Arc::new(SystemClock)));
    let state = Arc::new(RwLock::new(EngineState::with_index(
        index,
        frecency,
        SocketPath::exact(dir.path().join("ipc.sock")),
        50,
    )));
    state.write().await.set_search_providers(
        vec![
            provider("org.mock.Letters", "/mock/SearchProvider"),
            // Compass's own overview provider must never be queried.
            ProviderInfo {
                id: "org.tunaos.compass".to_owned(),
                desktop_id: Some("org.tunaos.compass.desktop".to_owned()),
                bus_name: compass::shell_search::BUS_NAME.to_owned(),
                object_path: compass::shell_search::OBJECT_PATH.to_owned(),
                version: 2,
            },
        ],
        client,
    );

    let listed = handle(&state, Request::ListSearchProviders).await;
    match listed {
        Response::SearchProviders { providers } => {
            assert_eq!(providers.len(), 1, "Compass's own provider is excluded");
            assert_eq!(providers[0].id, "org.mock.letters");
            assert_eq!(providers[0].name, "org.mock.Letters");
            assert_eq!(
                providers[0].desktop_id.as_deref(),
                Some("org.mock.Letters.desktop")
            );
        }
        other => panic!("unexpected ListSearchProviders answer: {other:?}"),
    }

    let found = handle(
        &state,
        Request::SearchProviders {
            query: "quarterly report".to_owned(),
        },
    )
    .await;
    match found {
        Response::SearchProviderResults { groups } => {
            assert_eq!(groups.len(), 1);
            assert_eq!(groups[0].provider_id, "org.mock.letters");
            assert_eq!(groups[0].provider_name, "org.mock.Letters");
            let ids: Vec<_> = groups[0]
                .results
                .iter()
                .map(|result| result.id.as_str())
                .collect();
            assert_eq!(ids, ["doc-1", "doc-2"]);
            assert_eq!(groups[0].results[0].name, "Letter doc-1");
            assert_eq!(
                groups[0].results[0].description.as_deref(),
                Some("~/Documents/letter.odt")
            );
        }
        other => panic!("unexpected SearchProviders answer: {other:?}"),
    }

    let activated = handle(
        &state,
        Request::ActivateSearchProviderResult {
            provider_id: "org.mock.letters".to_owned(),
            result_id: "doc-2".to_owned(),
            terms: vec!["quarterly".to_owned(), "report".to_owned()],
        },
    )
    .await;
    assert!(matches!(activated, Response::Ack), "{activated:?}");

    let unknown = handle(
        &state,
        Request::ActivateSearchProviderResult {
            provider_id: "org.example.missing".to_owned(),
            result_id: "doc-1".to_owned(),
            terms: Vec::new(),
        },
    )
    .await;
    assert!(
        matches!(unknown, Response::Error(ref error) if error.kind == compass_ipc::ErrorKind::BadRequest),
        "{unknown:?}"
    );

    assert_eq!(
        *calls.lock().unwrap(),
        vec![
            r#"initial ["quarterly", "report"]"#.to_owned(),
            r#"activate doc-2 ["quarterly", "report"]"#.to_owned(),
        ]
    );

    drop(server);
}
