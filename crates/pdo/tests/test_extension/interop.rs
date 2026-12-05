//! The interop peers of the test extension (amendment #34 of ADR-0081): small
//! extensions that own an entity, the `item` (`<id>/item`), and mutate it
//! through the [`Host`] the core hands them at `start`, as any extension does
//! its own entities. Three of them installed together (`a`, `b`, `c`) interoperate
//! without naming each other:
//!
//! - Each declares its `item` in its Manifest, so the catalogue lists
//!   `a/item`, `b/item`, `c/item`.
//! - **`authorize`** (the Host's): `POST /ext/<id>/items` asks every extension
//!   whether the actor may create the item, in the Projets its body names
//!   (`{"name": …, "projects": […]}`, none by default); a refusal answers the core's
//!   `403` `operation_refused` with the refusing extension's reason, and
//!   nothing is stored. Same for `DELETE /ext/<id>/items/<item>`.
//! - **`publish`** and **`applied`**: a creation publishes `item_created`
//!   (on `/ws` and to the other extensions), then its `OperationApplied`.
//! - **`on_create`** (the Host's): the item stores the attributes the other
//!   extensions stamp on it, prefixed with their ids, and returns them.
//!
//! - **`call_extension`** (API 0.53, the Appel entre Extensions): `POST
//!   /ext/<id>/call` (`{"callee": …, "name": …, "payload": …}`) asks the
//!   peer `callee` through the Host and answers what it answers, or its typed
//!   refusal. As a callee, a peer answers `who` (who calls, and who it is),
//!   `items` (its items), `refuse` (a refusal of its own) and `boom` (a panic).
//!
//! As an extension, each peer refuses every Operation on an extension's
//! resource once told to (`POST /ext/<id>/refusal {"refuses": true}`), stamps
//! `witness` (who created the entity) on whatever it sees created, and records
//! what `on_event` receives (`GET /ext/<id>/events`).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use pdo::extension_api::axum::extract::{Path, State};
use pdo::extension_api::axum::http::StatusCode;
use pdo::extension_api::axum::response::{IntoResponse, Response};
use pdo::extension_api::axum::routing::{get, post};
use pdo::extension_api::axum::{Extension as Ext, Json, Router};
use pdo::extension_api::{
    Actor, Attributes, Authorization, CallRefused, EntityRef, Extension, ExtensionCall,
    ExtensionContext, ExtensionEvent, Host, Manifest, NeutralHost, Operation, OperationApplied,
    ResourceDeclaration, ResourceKind, Verb,
};
use serde_json::{json, Value};

/// The kind of entity every peer owns.
pub const ITEM: &str = "item";

/// The name of the event a creation publishes.
pub const ITEM_CREATED: &str = "item_created";

/// The ids of the three peers of the demo daemon.
pub const PEERS: [&str; 3] = ["a", "b", "c"];

/// The reason the peer `id` gives for refusing `operation`.
pub fn reason(id: &str, operation: &Operation) -> String {
    format!(
        "extension `{id}` refuses {} {}",
        operation.verb.name(),
        operation.resource
    )
}

/// The test's side of one peer.
#[derive(Clone)]
pub struct PeerControl {
    id: &'static str,
    host: Arc<Mutex<Arc<dyn Host>>>,
    items: Arc<Mutex<BTreeMap<String, Value>>>,
    next: Arc<AtomicU64>,
    refuses: Arc<AtomicBool>,
    events: Arc<Mutex<Vec<Value>>>,
}

impl PeerControl {
    fn new(id: &'static str) -> Self {
        Self {
            id,
            host: Arc::new(Mutex::new(Arc::new(NeutralHost))),
            items: Arc::default(),
            next: Arc::default(),
            refuses: Arc::default(),
            events: Arc::default(),
        }
    }

    /// Refuse every Operation on an extension's resource, or stop refusing.
    pub fn set_refuses(&self, refuses: bool) {
        self.refuses.store(refuses, Ordering::Relaxed);
    }

    /// Every event `on_event` received, in order.
    pub fn events(&self) -> Vec<Value> {
        self.events.lock().unwrap().clone()
    }

    fn host(&self) -> Arc<dyn Host> {
        self.host.lock().unwrap().clone()
    }

    fn kind(&self) -> ResourceKind {
        ResourceKind::extension(self.id, ITEM)
    }

    fn items(&self) -> Vec<Value> {
        self.items.lock().unwrap().values().cloned().collect()
    }

    fn item(&self, id: &str) -> Option<Value> {
        self.items.lock().unwrap().get(id).cloned()
    }

    /// Create an item named `name` as `actor`, in the Projets `projects`
    /// (the peer fills its own Operations' Projets), through the Host: `201`
    /// and the item, or the refusal.
    fn create(&self, actor: Actor, name: &str, projects: Vec<String>) -> Response {
        let host = self.host();
        let operation = Operation::new(self.kind(), Verb::Create).in_projects(projects);
        if let Err(denied) = host.authorize(&actor, &operation).into_result() {
            return denied.into_response();
        }
        let id = format!(
            "{}-{}",
            self.id,
            self.next.fetch_add(1, Ordering::Relaxed) + 1
        );
        let entity = EntityRef::new(self.kind(), id.clone());
        let attributes = host.on_create(&actor, &entity);
        let item = json!({ "id": id, "name": name, "attributes": attributes });
        self.items.lock().unwrap().insert(id, item.clone());
        host.publish(ExtensionEvent::new(ITEM_CREATED, item.clone()));
        host.applied(OperationApplied::new(actor, operation, Some(entity)));
        (StatusCode::CREATED, Json(item)).into_response()
    }

    /// Delete the item `id` as `actor`, through the Host: `204`, or the
    /// refusal.
    fn delete(&self, actor: Actor, id: &str) -> Response {
        if self.item(id).is_none() {
            return not_found(id);
        }
        let host = self.host();
        let operation = Operation::new(self.kind(), Verb::Delete).on(id);
        if let Err(denied) = host.authorize(&actor, &operation).into_result() {
            return denied.into_response();
        }
        self.items.lock().unwrap().remove(id);
        let entity = EntityRef::new(self.kind(), id);
        host.applied(OperationApplied::new(actor, operation, Some(entity)));
        StatusCode::NO_CONTENT.into_response()
    }
}

/// One interop peer.
pub struct Peer {
    control: PeerControl,
}

impl Peer {
    /// The peer `id`, and its control.
    pub fn new(id: &'static str) -> (Self, PeerControl) {
        let control = PeerControl::new(id);
        (
            Self {
                control: control.clone(),
            },
            control,
        )
    }

    /// The three peers `a`, `b`, `c`, boxed, and their controls.
    pub fn trio() -> (Vec<Box<dyn Extension>>, Vec<PeerControl>) {
        PEERS
            .iter()
            .map(|id| {
                let (peer, control) = Peer::new(id);
                (Box::new(peer) as Box<dyn Extension>, control)
            })
            .unzip()
    }
}

impl Extension for Peer {
    fn manifest(&self) -> Manifest {
        Manifest::new(
            self.control.id,
            format!("Interop {}", self.control.id),
            "0.0.0",
        )
        .with_resource(ResourceDeclaration::new(
            ITEM,
            "Items",
            ["create", "delete"],
        ))
    }

    fn start(&self, context: &ExtensionContext) {
        *self.control.host.lock().unwrap() = context.host.clone();
    }

    fn authorize(&self, _actor: &Actor, operation: &Operation) -> Authorization {
        let refuses = self.control.refuses.load(Ordering::Relaxed);
        match &operation.resource {
            ResourceKind::Extension { .. } if refuses => {
                Authorization::deny(reason(self.control.id, operation))
            }
            _ => Authorization::Allow,
        }
    }

    fn on_create(&self, actor: &Actor, _entity: &EntityRef) -> Attributes {
        let witness = match actor {
            Actor::Identified { id, .. } => id.clone(),
            other => other.kind().to_string(),
        };
        Attributes::from([("witness".to_string(), witness)])
    }

    fn on_event(&self, event: &Value) {
        self.control.events.lock().unwrap().push(event.clone());
    }

    fn on_call(&self, call: &ExtensionCall) -> Result<Value, CallRefused> {
        match call.name.as_str() {
            "who" => Ok(json!({
                "me": self.control.id,
                "caller": call.caller,
                "actor": call.actor.kind(),
                "payload": call.payload,
            })),
            "items" => Ok(Value::Array(self.control.items())),
            "refuse" => Err(CallRefused::new(409, "not_today", "not today")),
            "boom" => panic!("the peer panics in on_call"),
            other => Err(CallRefused::unknown(other)),
        }
    }

    fn routes(&self) -> Option<Router> {
        Some(router(self.control.clone()))
    }
}

fn not_found(id: &str) -> Response {
    let body = json!({ "error": "item_not_found", "message": format!("no item `{id}`") });
    (StatusCode::NOT_FOUND, Json(body)).into_response()
}

fn router(control: PeerControl) -> Router {
    Router::new()
        .route(
            "/",
            get(|State(c): State<PeerControl>| async move {
                Json(json!({ "id": c.id, "refuses": c.refuses.load(Ordering::Relaxed) }))
            }),
        )
        .route(
            "/items",
            get(|State(c): State<PeerControl>| async move { Json(Value::Array(c.items())) }).post(
                |State(c): State<PeerControl>, Ext(actor): Ext<Actor>, Json(body): Json<Value>| async move {
                    let name = body["name"].as_str().unwrap_or("unnamed").to_string();
                    let projects = body["projects"]
                        .as_array()
                        .map(|projects| {
                            projects
                                .iter()
                                .filter_map(|p| p.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    c.create(actor, &name, projects)
                },
            ),
        )
        .route(
            "/items/{id}",
            get(
                |State(c): State<PeerControl>, Path(id): Path<String>| async move {
                    match c.item(&id) {
                        Some(item) => Json(item).into_response(),
                        None => not_found(&id),
                    }
                },
            )
            .delete(
                |State(c): State<PeerControl>, Ext(actor): Ext<Actor>, Path(id): Path<String>| async move {
                    c.delete(actor, &id)
                },
            ),
        )
        .route(
            "/call",
            post(
                |State(c): State<PeerControl>, Ext(actor): Ext<Actor>, Json(body): Json<Value>| async move {
                    let text = |key: &str| body[key].as_str().unwrap_or_default().to_string();
                    let called = c
                        .host()
                        .call_extension(&actor, &text("callee"), &text("name"), body["payload"].clone())
                        .await;
                    match called {
                        Ok(answer) => Json(json!({ "answer": answer })).into_response(),
                        Err(refused) => (
                            StatusCode::from_u16(refused.status).unwrap_or(StatusCode::BAD_GATEWAY),
                            Json(json!({ "refused": refused })),
                        )
                            .into_response(),
                    }
                },
            ),
        )
        .route(
            "/refusal",
            post(
                |State(c): State<PeerControl>, Json(body): Json<Value>| async move {
                    let refuses = body["refuses"].as_bool().unwrap_or(true);
                    c.set_refuses(refuses);
                    Json(json!({ "id": c.id, "refuses": refuses }))
                },
            ),
        )
        .route(
            "/events",
            get(|State(c): State<PeerControl>| async move { Json(Value::Array(c.events())) }),
        )
        .with_state(control)
}
