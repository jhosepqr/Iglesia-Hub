//! Control desde un navegador local o de la red privada.
use axum::{
    Json, Router,
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{Html, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use std::{
    io,
    net::{Ipv4Addr, SocketAddrV4, TcpListener},
};
use subtle::ConstantTimeEq;
use tokio::{
    runtime::{Builder, Runtime},
    sync::{mpsc, watch},
};

#[derive(Debug, Copy, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Previous,
    Next,
    Take,
    Black,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Stage {
    pub preview: String,
    pub program: String,
}

#[derive(Clone)]
struct WebState {
    stage: watch::Receiver<Stage>,
    actions: mpsc::Sender<Action>,
}

pub struct Remote {
    _runtime: Runtime,
    address: SocketAddrV4,
    token: Option<String>,
    stage: watch::Sender<Stage>,
}

impl Remote {
    pub fn start(port: u16) -> io::Result<(Self, mpsc::Receiver<Action>)> {
        Self::listen(Ipv4Addr::LOCALHOST, port, None)
    }

    pub fn start_lan(address: Ipv4Addr, port: u16) -> io::Result<(Self, mpsc::Receiver<Action>)> {
        if !address.is_private() && address != Ipv4Addr::LOCALHOST {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "la dirección debe ser una IPv4 privada",
            ));
        }
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
        let token = format!("{:032x}", u128::from_be_bytes(bytes));
        Self::listen(address, port, Some(token))
    }

    fn listen(
        address: Ipv4Addr,
        port: u16,
        token: Option<String>,
    ) -> io::Result<(Self, mpsc::Receiver<Action>)> {
        let listener = TcpListener::bind((address, port))?;
        listener.set_nonblocking(true)?;
        let address = SocketAddrV4::new(address, listener.local_addr()?.port());
        let (stage, screen) = watch::channel(Stage::default());
        let (actions, commands) = mpsc::channel(32);
        let runtime = Builder::new_multi_thread()
            .worker_threads(1)
            .enable_io()
            .enable_time()
            .build()?;
        let socket = {
            let _guard = runtime.enter();
            tokio::net::TcpListener::from_std(listener)?
        };
        let app = Router::new()
            .route("/", get(|| async { Html(include_str!("remote.html")) }))
            .route("/stage", get(stage_state))
            .route("/action", post(action))
            .with_state(WebState {
                stage: screen,
                actions,
            })
            .layer(middleware::from_fn_with_state(
                Access {
                    host: address.to_string(),
                    origin: format!("http://{address}"),
                    authorization: token.as_ref().map(|token| format!("Bearer {token}")),
                },
                check_access,
            ));
        runtime.spawn(async move {
            let _ = axum::serve(socket, app).await;
        });
        Ok((
            Self {
                _runtime: runtime,
                address,
                token,
                stage,
            },
            commands,
        ))
    }

    pub fn port(&self) -> u16 {
        self.address.port()
    }

    pub fn address(&self) -> SocketAddrV4 {
        self.address
    }

    pub fn pairing_url(&self) -> Option<String> {
        self.token
            .as_ref()
            .map(|token| format!("http://{}/#{token}", self.address))
    }

    pub fn update(&self, stage: Stage) {
        self.stage.send_if_modified(|current| {
            if *current == stage {
                false
            } else {
                *current = stage;
                true
            }
        });
    }
}

#[derive(Clone)]
struct Access {
    host: String,
    origin: String,
    authorization: Option<String>,
}

async fn check_access(
    State(access): State<Access>,
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let headers = request.headers();
    if headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        != Some(access.host.as_str())
    {
        return Err(StatusCode::FORBIDDEN);
    }
    if let Some(origin) = headers.get(header::ORIGIN)
        && origin.to_str().ok() != Some(access.origin.as_str())
    {
        return Err(StatusCode::FORBIDDEN);
    }
    if request.uri().path() != "/"
        && let Some(expected) = &access.authorization
        && !headers
            .get(header::AUTHORIZATION)
            .is_some_and(|value| bool::from(value.as_bytes().ct_eq(expected.as_bytes())))
    {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    Ok(response)
}

async fn stage_state(State(state): State<WebState>) -> Json<Stage> {
    Json(state.stage.borrow().clone())
}

async fn action(State(state): State<WebState>, Json(action): Json<Action>) -> StatusCode {
    match state.actions.try_send(action) {
        Ok(()) => StatusCode::ACCEPTED,
        Err(_) => StatusCode::SERVICE_UNAVAILABLE,
    }
}
