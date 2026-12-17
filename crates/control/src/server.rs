//! Servidor: escucha en el canal local y entrega cada petición a la UI con un
//! respondedor de un solo uso.
//!
//! Un hilo acepta clientes y cada conexión se atiende en el suyo, que espera
//! la respuesta de la UI.

use std::io::BufReader;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender};
use axf_ipc::{Connection, IpcError, Listener, Token, TokenRegistry};

use crate::protocol::{self, Answer, Call, ErrorCode, Failure, Reply, Request, VERSION};

/// Tope de espera a la UI. Lanzar un agente con prompt es lo más lento.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(120);
/// Cada cuánto comprueba una conexión en espera si su cliente sigue vivo.
const LIVENESS_POLL: Duration = Duration::from_millis(500);

/// Petición pendiente. Si se suelta sin responder, el cliente recibe un fallo.
pub struct ControlRequest {
    /// Pestaña que llama, según su token.
    pub caller: u64,
    /// Qué pide.
    pub call: Call,
    /// Por donde se responde.
    pub responder: Responder,
}

impl std::fmt::Debug for ControlRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ControlRequest")
            .field("caller", &self.caller)
            .finish_non_exhaustive()
    }
}

/// Respuesta de un solo uso.
#[derive(Debug)]
pub struct Responder(mpsc::Sender<Reply>);

impl Responder {
    /// Responde al cliente.
    pub fn send(self, result: Result<Answer, Failure>) {
        let _ = self.0.send(match result {
            Ok(answer) => Reply::Ok(answer),
            Err(failure) => Reply::Error(failure),
        });
    }
}

/// Servidor en marcha.
#[derive(Debug)]
pub struct ControlServer {
    endpoint: String,
    registry: TokenRegistry,
    requests: Receiver<ControlRequest>,
}

impl ControlServer {
    /// Crea el canal y arranca el hilo que acepta clientes.
    pub fn start() -> Result<Self, IpcError> {
        let endpoint = axf_ipc::endpoint_name("control")?;
        let listener = Listener::bind(&endpoint)?;
        let registry = TokenRegistry::default();
        let (sender, requests) = async_channel::unbounded();
        let tokens = registry.clone();
        std::thread::Builder::new()
            .name("axf-control".into())
            .spawn(move || accept_loop(listener, &tokens, &sender))?;
        Ok(Self {
            endpoint,
            registry,
            requests,
        })
    }

    /// Nombre del canal, para [`crate::ENDPOINT_ENV`].
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// Peticiones para la UI.
    pub fn requests(&self) -> Receiver<ControlRequest> {
        self.requests.clone()
    }

    /// Token nuevo para la pestaña `tab`; retira los anteriores.
    pub fn register(&self, tab: u64) -> Result<Token, IpcError> {
        self.registry.unregister(tab);
        self.registry.register(tab)
    }

    /// Retira el token de la pestaña `tab`.
    pub fn unregister(&self, tab: u64) {
        self.registry.unregister(tab);
    }
}

fn accept_loop(
    mut listener: Listener,
    registry: &TokenRegistry,
    requests: &Sender<ControlRequest>,
) {
    while !requests.is_closed() {
        match listener.accept() {
            Ok(connection) => {
                let registry = registry.clone();
                let requests = requests.clone();
                let spawned = std::thread::Builder::new()
                    .name("axf-control-conn".into())
                    .spawn(move || serve(&connection, &registry, &requests));
                if let Err(error) = spawned {
                    tracing::warn!("control: no se pudo atender un cliente: {error}");
                }
            }
            Err(error) => {
                tracing::warn!("control: el canal dejó de aceptar clientes: {error}");
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }
}

fn serve(connection: &Connection, registry: &TokenRegistry, requests: &Sender<ControlRequest>) {
    let mut file = connection.file();
    let Some(reply) = answer(connection, registry, requests) else {
        return;
    };
    let written = protocol::write_line(&mut file, &reply).or_else(|_| {
        protocol::write_line(
            &mut file,
            &Reply::Error(Failure::new(
                ErrorCode::Unavailable,
                "La respuesta es demasiado grande; pide menos líneas.",
            )),
        )
    });
    if let Err(error) = written {
        tracing::debug!("control: respuesta sin entregar: {error}");
    }
}

/// Respuesta a la petición de la conexión; `None` si el cliente se fue.
fn answer(
    connection: &Connection,
    registry: &TokenRegistry,
    requests: &Sender<ControlRequest>,
) -> Option<Reply> {
    let fail = |code, message: &str| Some(Reply::Error(Failure::new(code, message)));
    let request: Request = match protocol::read_line(&mut BufReader::new(connection.file())) {
        Ok(request) => request,
        Err(_) => return fail(ErrorCode::InvalidRequest, "Petición ilegible."),
    };
    let Some(caller) = registry.tag_of(&request.token) else {
        return fail(
            ErrorCode::Unauthorized,
            "El token de esta terminal no es válido o ha caducado.",
        );
    };
    if request.v != VERSION {
        return fail(
            ErrorCode::InvalidRequest,
            "axf y Axfterm son de versiones distintas; reinicia Axfterm.",
        );
    }
    let (sender, replies) = mpsc::channel();
    let sent = requests.send_blocking(ControlRequest {
        caller,
        call: request.call,
        responder: Responder(sender),
    });
    if sent.is_err() {
        return fail(ErrorCode::Unavailable, "Axfterm se está cerrando.");
    }
    let deadline = Instant::now() + ANSWER_TIMEOUT;
    loop {
        match replies.recv_timeout(LIVENESS_POLL) {
            Ok(reply) => return Some(reply),
            Err(RecvTimeoutError::Disconnected) => {
                return fail(
                    ErrorCode::Unavailable,
                    "Axfterm no pudo atender la petición.",
                );
            }
            Err(RecvTimeoutError::Timeout) if connection.is_closed() => return None,
            Err(RecvTimeoutError::Timeout) if Instant::now() >= deadline => {
                return fail(ErrorCode::Timeout, "Axfterm no respondió a tiempo.");
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::{CallError, ControlClient};

    fn code(result: Result<Answer, CallError>) -> ErrorCode {
        match result {
            Err(CallError::Refused(failure)) => failure.code,
            other => panic!("se esperaba un rechazo: {other:?}"),
        }
    }

    #[test]
    fn the_token_identifies_the_caller_and_expires() {
        let server = ControlServer::start().expect("servidor");
        let token = server.register(7).expect("token");
        let client = ControlClient::new(server.endpoint(), token.as_str());
        let requests = server.requests();
        let ui = std::thread::spawn(move || {
            let request = requests.recv_blocking().expect("petición");
            assert_eq!(request.caller, 7);
            assert_eq!(request.call, Call::AgentKinds);
            request.responder.send(Ok(Answer::Kinds(Vec::new())));
        });
        let answer = client.call(Call::AgentKinds).expect("respuesta");
        assert_eq!(answer, Answer::Kinds(Vec::new()));
        ui.join().expect("hilo");

        let stranger = ControlClient::new(server.endpoint(), "otro");
        assert_eq!(code(stranger.call(Call::Status)), ErrorCode::Unauthorized);
        let renewed = server.register(7).expect("token");
        assert_eq!(code(client.call(Call::Status)), ErrorCode::Unauthorized);
        server.unregister(7);
        let client = ControlClient::new(server.endpoint(), renewed.as_str());
        assert_eq!(code(client.call(Call::Status)), ErrorCode::Unauthorized);
    }

    #[test]
    fn other_versions_and_dropped_requests_fail_cleanly() {
        let server = ControlServer::start().expect("servidor");
        let token = server.register(1).expect("token");
        let file = axf_ipc::connect(server.endpoint()).expect("conecta");
        protocol::write_line(
            &mut &file,
            &Request {
                v: VERSION + 1,
                token: token.as_str().to_owned(),
                call: Call::Status,
            },
        )
        .expect("envía");
        let reply: Reply = protocol::read_line(&mut BufReader::new(&file)).expect("lee");
        assert!(matches!(reply, Reply::Error(f) if f.code == ErrorCode::InvalidRequest));

        let requests = server.requests();
        let ui = std::thread::spawn(move || drop(requests.recv_blocking()));
        let client = ControlClient::new(server.endpoint(), token.as_str());
        assert_eq!(code(client.call(Call::Status)), ErrorCode::Unavailable);
        ui.join().expect("hilo");
    }
}
