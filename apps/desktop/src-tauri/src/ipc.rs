//! The named-pipe server the browser host talks to. Protocol: docs/PROTOCOL.md.

use std::io;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sarout_core::{Error, ItemData, PagePolicy, Site, UnlockedVault};
use sarout_host::win::{self, OwnerOnly};
use sarout_host::{MAX_REQUEST, MAX_RESPONSE};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use uuid::Uuid;

use crate::autolock::{self, Reason};
use crate::session::Session;

const POLICY: PagePolicy = if cfg!(debug_assertions) {
    PagePolicy::DEV
} else {
    PagePolicy::RELEASE
};

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Call {
    Status,
    ListLogins { url: String },
    GetLogin { url: String, item_id: String },
    Lock,
}

const CALLS: [&str; 4] = ["status", "list_logins", "get_login", "lock"];

#[derive(Serialize)]
struct Response {
    id: Value,
    #[serde(flatten)]
    body: Body,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Body {
    Result(Reply),
    Error(Code),
}

#[derive(Serialize)]
#[serde(untagged)]
enum Reply {
    Status { locked: bool, version: &'static str },
    Logins(Vec<Summary>),
    Login { username: String, password: String },
    Done { ok: bool },
}

#[derive(Serialize)]
struct Summary {
    item_id: String,
    title: String,
    username: String,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum Code {
    Locked,
    RefusedPage,
    NotFound,
    BadRequest,
    UnknownType,
    TooLarge,
    Internal,
}

fn handle(session: &Session, request: &[u8], lock: impl FnOnce()) -> Vec<u8> {
    let request: Value = serde_json::from_slice(request).unwrap_or_default();
    let id = match request.get("id") {
        Some(id @ (Value::Number(_) | Value::String(_))) => id.clone(),
        _ => Value::Null,
    };
    let body = match dispatch(session, &id, request, lock) {
        Ok(reply) => Body::Result(reply),
        Err(code) => Body::Error(code),
    };
    let response = encode(id.clone(), body);
    if response.len() <= MAX_RESPONSE {
        return response;
    }
    encode(id, Body::Error(Code::TooLarge))
}

fn encode(id: Value, body: Body) -> Vec<u8> {
    // Plain strings, numbers and structs: serializing them can't fail.
    serde_json::to_vec(&Response { id, body }).unwrap_or_default()
}

fn dispatch(
    session: &Session,
    id: &Value,
    request: Value,
    lock: impl FnOnce(),
) -> Result<Reply, Code> {
    let kind = request.get("type").and_then(Value::as_str);
    let kind = kind.ok_or(Code::BadRequest)?;
    if id.is_null() {
        return Err(Code::BadRequest);
    }
    if !CALLS.contains(&kind) {
        return Err(Code::UnknownType);
    }
    match serde_json::from_value(request).map_err(|_| Code::BadRequest)? {
        Call::Status => Ok(Reply::Status {
            locked: !session.is_unlocked(),
            version: env!("CARGO_PKG_VERSION"),
        }),
        Call::ListLogins { url } => {
            let site = site(&url)?;
            unlocked(session, |vault| list_logins(vault, &site))
        }
        Call::GetLogin { url, item_id } => {
            let site = site(&url)?;
            let item_id = Uuid::parse_str(&item_id).map_err(|_| Code::BadRequest)?;
            unlocked(session, |vault| get_login(vault, &site, item_id))
        }
        Call::Lock => {
            lock();
            Ok(Reply::Done { ok: true })
        }
    }
}

fn site(url: &str) -> Result<Site, Code> {
    Site::from_page_url(url, POLICY).map_err(|_| Code::RefusedPage)
}

fn unlocked(
    session: &Session,
    f: impl FnOnce(&UnlockedVault) -> Result<Reply, Code>,
) -> Result<Reply, Code> {
    session
        .with(|vault| Ok::<_, &str>(f(vault)))
        .map_err(|_| Code::Locked)?
}

fn list_logins(vault: &UnlockedVault, site: &Site) -> Result<Reply, Code> {
    let listing = vault.list_items().map_err(|_| Code::Internal)?;
    let mut logins: Vec<Summary> = listing
        .items
        .iter()
        .filter_map(|item| match &item.data {
            ItemData::Login(login) if site.matches_any(&login.urls) => Some(Summary {
                item_id: item.id.to_string(),
                title: login.title.clone(),
                username: login.username.clone(),
            }),
            _ => None,
        })
        .collect();
    logins.sort_by_cached_key(|l| (l.title.to_lowercase(), l.username.to_lowercase()));
    Ok(Reply::Logins(logins))
}

fn get_login(vault: &UnlockedVault, site: &Site, id: Uuid) -> Result<Reply, Code> {
    let item = vault.get_item(id).map_err(|e| match e {
        Error::ItemNotFound(_) => Code::NotFound,
        _ => Code::Internal,
    })?;
    match &item.data {
        ItemData::Login(login) if site.matches_any(&login.urls) => Ok(Reply::Login {
            username: login.username.clone(),
            password: login.password.clone(),
        }),
        _ => Err(Code::NotFound),
    }
}

pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let answer = Arc::new(move |request: &[u8]| {
            handle(&app.state::<Session>(), request, || {
                autolock::lock(&app, Reason::Browser);
            })
        });
        let paths =
            win::pipe_name().and_then(|name| Ok((name, win::beside_me(sarout_host::HOST_EXE)?)));
        // Without the pipe the app still works; only the browser can't reach it.
        let (name, host) = match paths {
            Ok(paths) => paths,
            Err(e) => return eprintln!("the browser connection is unavailable: {e}"),
        };
        loop {
            let server = Server::bind_when_free(&name).await;
            if let Err(e) = server.run(host.clone(), Arc::clone(&answer)).await {
                eprintln!("the browser connection broke, reopening it: {e}");
            }
        }
    });
}

const RETRY: Duration = Duration::from_secs(2);

struct Server {
    name: String,
    next: NamedPipeServer,
}

impl Server {
    /// Fails if the pipe already exists: somebody else is serving it.
    fn bind(name: &str) -> io::Result<Self> {
        Ok(Self {
            next: instance(name, true)?,
            name: name.to_owned(),
        })
    }

    // A copy of the app that is still quitting holds the pipe for a moment; giving up would
    // leave the browser cut off until the next restart, with nothing on screen to say so.
    async fn bind_when_free(name: &str) -> Self {
        let mut reported = false;
        loop {
            match Self::bind(name) {
                Ok(server) => return server,
                Err(e) if !reported => {
                    eprintln!("the browser connection is unavailable, retrying: {e}");
                    reported = true;
                }
                Err(_) => {}
            }
            tokio::time::sleep(RETRY).await;
        }
    }

    async fn run<F>(mut self, client: PathBuf, answer: Arc<F>) -> io::Result<()>
    where
        F: Fn(&[u8]) -> Vec<u8> + Send + Sync + 'static,
    {
        loop {
            let connected = self.next.connect().await;
            // The next instance exists before this one is served or dropped, so the name is
            // never free for another process to take.
            let pipe = std::mem::replace(&mut self.next, instance(&self.name, false)?);
            if connected.is_ok() {
                tauri::async_runtime::spawn(serve(pipe, client.clone(), Arc::clone(&answer)));
            }
        }
    }
}

#[allow(unsafe_code)]
fn instance(name: &str, first: bool) -> io::Result<NamedPipeServer> {
    let mut owner_only = OwnerOnly::new()?;
    let mut options = ServerOptions::new();
    options
        .first_pipe_instance(first)
        .reject_remote_clients(true);
    // SAFETY: the pointer is to a SECURITY_ATTRIBUTES that `owner_only` keeps alive past the call.
    unsafe { options.create_with_security_attributes_raw(name, owner_only.as_ptr()) }
}

// A connection that breaks the framing, or isn't from the host, is just dropped.
async fn serve<F>(mut pipe: NamedPipeServer, client: PathBuf, answer: Arc<F>)
where
    F: Fn(&[u8]) -> Vec<u8> + Send + Sync + 'static,
{
    if let Err(e) = require(&pipe, &client) {
        eprintln!("refused a browser connection: {e}");
        return;
    }
    while let Ok(request) = read_request(&mut pipe).await {
        let answer = Arc::clone(&answer);
        // Decrypting and locking block.
        let Ok(response) = tauri::async_runtime::spawn_blocking(move || answer(&request)).await
        else {
            return;
        };
        // The wiping allocator zeroes this copy of a password when it is freed.
        let len = (response.len() as u32).to_le_bytes();
        if pipe
            .write_all(&[&len[..], &response].concat())
            .await
            .is_err()
        {
            return;
        }
    }
}

fn require(pipe: &NamedPipeServer, client: &Path) -> io::Result<()> {
    win::require_client(pipe.as_raw_handle(), client)
}

async fn read_request(pipe: &mut NamedPipeServer) -> io::Result<Vec<u8>> {
    let len = pipe.read_u32_le().await? as usize;
    if len > MAX_REQUEST {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut request = vec![0; len];
    pipe.read_exact(&mut request).await?;
    Ok(request)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use sarout_core::{KdfParams, Login, MemoryKeyStore};
    use sarout_host::{APP_UNAVAILABLE, forward, read_frame, write_frame};
    use serde_json::json;

    use super::*;
    use crate::session;

    const FAST_KDF: KdfParams = KdfParams {
        mem_kib: 8,
        iterations: 1,
        parallelism: 1,
    };

    fn login(title: &str, url: &str) -> ItemData {
        let mut login = Login::default();
        login.title = title.into();
        login.urls = vec![url.into()];
        login.username = "example-user".into();
        login.password = "example-password".into();
        ItemData::Login(login)
    }

    /// An unlocked session with a github.com login and an example.com one.
    fn session() -> (tempfile::TempDir, Session, String, String) {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, _) = session::create(
            &dir.path().join("vault.db"),
            "correct horse battery",
            &MemoryKeyStore::default(),
            FAST_KDF,
        )
        .unwrap();
        let github = session::save(&mut vault, None, login("GitHub", "https://github.com"));
        let other = session::save(&mut vault, None, login("Example", "example.com"));
        let session = Session::default();
        session.begin_open().finish(vault).unwrap();
        let ids = (github.unwrap().to_string(), other.unwrap().to_string());
        (dir, session, ids.0, ids.1)
    }

    fn ask(session: &Session, request: Value) -> Value {
        let response = handle(session, &serde_json::to_vec(&request).unwrap(), || {
            session.lock();
        });
        serde_json::from_slice(&response).unwrap()
    }

    #[test]
    fn lists_and_returns_only_the_pages_logins() {
        let (_dir, session, github, other) = session();
        let url = "https://gist.github.com/login";

        assert_eq!(
            ask(
                &session,
                json!({"id": 1, "type": "list_logins", "url": url})
            ),
            json!({"id": 1, "result": [
                {"item_id": github, "title": "GitHub", "username": "example-user"}
            ]})
        );
        assert_eq!(
            ask(
                &session,
                json!({"id": "a", "type": "get_login", "url": url, "item_id": github})
            ),
            json!({"id": "a", "result":
                {"username": "example-user", "password": "example-password"}})
        );
        for (url, item) in [
            (url, other.as_str()),
            ("https://github.com.evil.example", github.as_str()),
            ("https://evil-github.com", github.as_str()),
            (url, "00000000-0000-4000-8000-000000000000"),
        ] {
            assert_eq!(
                ask(
                    &session,
                    json!({"id": 2, "type": "get_login", "url": url, "item_id": item})
                ),
                json!({"id": 2, "error": "not_found"}),
                "{url}"
            );
        }
    }

    #[test]
    fn refuses_what_it_should_not_answer() {
        let (_dir, session, github, _) = session();
        for (request, error) in [
            (
                json!({"id": 1, "type": "list_logins", "url": "http://github.com"}),
                "refused_page",
            ),
            (json!({"id": 1, "type": "list_logins"}), "bad_request"),
            (json!({"id": 1, "type": "save_login"}), "unknown_type"),
            (json!({"id": 1}), "bad_request"),
        ] {
            assert_eq!(ask(&session, request), json!({"id": 1, "error": error}));
        }
        assert_eq!(
            ask(&session, json!({"type": "lock"})),
            json!({"id": null, "error": "bad_request"})
        );
        assert!(session.is_unlocked());

        assert_eq!(
            ask(&session, json!({"id": 1, "type": "lock"})),
            json!({"id": 1, "result": {"ok": true}})
        );
        let url = "https://github.com";
        for request in [
            json!({"id": 1, "type": "list_logins", "url": url}),
            json!({"id": 1, "type": "get_login", "url": url, "item_id": github}),
        ] {
            assert_eq!(ask(&session, request), json!({"id": 1, "error": "locked"}));
        }
        assert_eq!(
            ask(&session, json!({"id": 1, "type": "status"}))["result"]["locked"],
            true
        );
    }

    /// Serves a pipe expecting `client`, then sends it one request the way the host does.
    fn round_trip(client: PathBuf) -> Vec<u8> {
        let name = format!(r"\\.\pipe\sarout-test-{}", Uuid::new_v4());
        let echo = Arc::new(|request: &[u8]| [b"echo:", request].concat());
        let server = tauri::async_runtime::block_on(async { Server::bind(&name) }).unwrap();
        assert!(
            tauri::async_runtime::block_on(async { Server::bind(&name) }).is_err(),
            "a second server joined the pipe"
        );
        tauri::async_runtime::spawn(server.run(client, echo));

        let me = std::env::current_exe().unwrap();
        let mut input = Vec::new();
        write_frame(&mut input, b"hello").unwrap();
        let mut output = Vec::new();
        forward(&mut Cursor::new(input), &mut output, || {
            win::connect(&name, &me)
        })
        .unwrap();
        read_frame(&mut &output[..], MAX_RESPONSE)
            .unwrap()
            .unwrap()
            .to_vec()
    }

    #[test]
    fn the_pipe_serves_the_expected_client_and_no_other() {
        let me = std::env::current_exe().unwrap();
        assert_eq!(round_trip(me), b"echo:hello");

        let other = PathBuf::from(std::env::var("ComSpec").unwrap());
        assert_eq!(round_trip(other), APP_UNAVAILABLE);
    }

    #[test]
    fn the_server_takes_the_pipe_once_it_is_free() {
        let name = format!(r"\\.\pipe\sarout-test-{}", Uuid::new_v4());
        tauri::async_runtime::block_on(async {
            let holder = Server::bind(&name).unwrap();
            let waiting = tauri::async_runtime::spawn({
                let name = name.clone();
                async move { Server::bind_when_free(&name).await.name }
            });
            drop(holder);
            assert_eq!(waiting.await.unwrap(), name);
        });
    }

    #[test]
    fn the_host_refuses_a_pipe_served_by_another_program() {
        let name = format!(r"\\.\pipe\sarout-test-{}", Uuid::new_v4());
        let _server = tauri::async_runtime::block_on(async { Server::bind(&name) }).unwrap();
        let other = PathBuf::from(std::env::var("ComSpec").unwrap());

        let err = win::connect(&name, &other).unwrap_err();

        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
    }
}
