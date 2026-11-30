//! Control local para el navegador en la misma computadora.
use axum::{
    Json, Router,
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{Html, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use std::{io, net::TcpListener};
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
    port: u16,
    stage: watch::Sender<Stage>,
}

impl Remote {
    pub fn start(port: u16) -> io::Result<(Self, mpsc::Receiver<Action>)> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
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
            .layer(middleware::from_fn_with_state(port, local_host));
        runtime.spawn(async move {
            let _ = axum::serve(socket, app).await;
        });
        Ok((
            Self {
                _runtime: runtime,
                port,
                stage,
            },
            commands,
        ))
    }

    pub fn port(&self) -> u16 {
        self.port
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

async fn local_host(
    State(port): State<u16>,
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let headers = request.headers();
    let host = format!("127.0.0.1:{port}");
    if headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        != Some(host.as_str())
    {
        return Err(StatusCode::FORBIDDEN);
    }
    if let Some(origin) = headers.get(header::ORIGIN)
        && origin.to_str().ok() != Some(format!("http://{host}").as_str())
    {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(next.run(request).await)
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
