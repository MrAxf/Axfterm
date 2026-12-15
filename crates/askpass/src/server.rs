//! Servidor del askpass: escucha en el canal local y entrega cada petición a
//! la UI por un canal async con un respondedor de un solo uso.
//!
//! Un hilo acepta clientes y cada conexión se atiende en su propio hilo, que
//! espera la respuesta de la UI. Si el cliente desaparece antes (ssh muere,
//! Ctrl+C), se avisa con [`AskpassEvent::Gone`] para cerrar el modal.

use std::io::BufReader;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use zeroize::Zeroizing;

use crate::AskpassError;
use crate::pipe::{self, Connection, Listener};
use crate::protocol::{self, Reply, Request};
use crate::token::{Token, random_hex};

/// Cada cuánto comprueba una conexión en espera si su cliente sigue vivo.
const LIVENESS_POLL: Duration = Duration::from_millis(250);

/// Identificador de una petición, único en la vida del servidor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RequestId(u64);

/// Lo que el servidor comunica a la UI.
#[derive(Debug)]
pub enum AskpassEvent {
    /// Una pestaña pide una respuesta.
    Request(AskpassRequest),
    /// El cliente de esa petición ya no espera.
    Gone(RequestId),
}

/// Petición pendiente. Si se suelta sin responder, `ssh` recibe un fallo.
pub struct AskpassRequest {
    /// Identificador.
    pub id: RequestId,
    /// Etiqueta con la que se registró el token (la pestaña).
    pub tag: u64,
    /// Texto del prompt de `ssh`.
    pub prompt: String,
    responder: Option<mpsc::Sender<Reply>>,
}

impl std::fmt::Debug for AskpassRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // El prompt puede nombrar rutas de claves: no se imprime.
        formatter
            .debug_struct("AskpassRequest")
            .field("id", &self.id)
            .field("tag", &self.tag)
            .finish_non_exhaustive()
    }
}

impl AskpassRequest {
    /// Envía la respuesta a `ssh`. La copia interna se borra al enviarse.
    pub fn answer(mut self, answer: Zeroizing<String>) {
        if let Some(responder) = self.responder.take() {
            let _ = responder.send(Reply {
                ok: true,
                answer: answer.as_str().to_owned(),
            });
        }
    }

    /// Petición sin cliente, para que Studio capture el modal.
    #[cfg(feature = "studio")]
    pub fn preview(tag: u64, prompt: impl Into<String>) -> Self {
        Self {
            id: RequestId(u64::MAX),
            tag,
            prompt: prompt.into(),
            responder: None,
        }
    }

    /// `ssh` recibe un fallo y prueba otro método o aborta.
    pub fn cancel(mut self) {
        if let Some(responder) = self.responder.take() {
            let _ = responder.send(Reply {
                ok: false,
                answer: String::new(),
            });
        }
    }
}

/// Tokens vigentes con su etiqueta.
type Registry = Arc<Mutex<Vec<(Token, u64)>>>;

/// Servidor en marcha.
#[derive(Debug)]
pub struct AskpassServer {
    endpoint: String,
    registry: Registry,
    events: Receiver<AskpassEvent>,
}

impl AskpassServer {
    /// Crea el canal y arranca el hilo que acepta clientes.
    pub fn start() -> Result<Self, AskpassError> {
        let endpoint = pipe::endpoint_name(&random_hex(8)?);
        let listener = Listener::bind(&endpoint)?;
        let registry: Registry = Arc::default();
        let (sender, events) = async_channel::unbounded();
        let accept_registry = Arc::clone(&registry);
        std::thread::Builder::new()
            .name("axf-askpass".into())
            .spawn(move || accept_loop(listener, accept_registry, sender))?;
        Ok(Self {
            endpoint,
            registry,
            events,
        })
    }

    /// Nombre del canal, para `AXF_ASKPASS_ENDPOINT`.
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// Eventos para la UI.
    pub fn events(&self) -> Receiver<AskpassEvent> {
        self.events.clone()
    }

    /// Token nuevo para la etiqueta `tag` (la pestaña).
    pub fn register(&self, tag: u64) -> Result<Token, AskpassError> {
        let token = Token::random()?;
        self.lock().push((token.clone(), tag));
        Ok(token)
    }

    /// Retira los tokens de la etiqueta `tag`.
    pub fn unregister(&self, tag: u64) {
        self.lock().retain(|(_, owner)| *owner != tag);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<(Token, u64)>> {
        self.registry.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn accept_loop(mut listener: Listener, registry: Registry, events: Sender<AskpassEvent>) {
    let ids = Arc::new(AtomicU64::new(1));
    loop {
        if events.is_closed() {
            return;
        }
        match listener.accept() {
            Ok(connection) => {
                let registry = Arc::clone(&registry);
                let events = events.clone();
                let ids = Arc::clone(&ids);
                let spawned = std::thread::Builder::new()
                    .name("axf-askpass-conn".into())
                    .spawn(move || serve(&connection, &registry, &events, &ids));
                if let Err(error) = spawned {
                    tracing::warn!("askpass: no se pudo atender un cliente: {error}");
                }
            }
            Err(error) => {
                tracing::warn!("askpass: el canal dejó de aceptar clientes: {error}");
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }
}

/// Etiqueta del token, comparando con todos sin cortocircuito.
fn tag_of(registry: &Registry, token: &str) -> Option<u64> {
    let tokens = registry.lock().unwrap_or_else(PoisonError::into_inner);
    let mut found = None;
    for (candidate, tag) in tokens.iter() {
        if candidate.matches(token) {
            found = Some(*tag);
        }
    }
    found
}

fn serve(
    connection: &Connection,
    registry: &Registry,
    events: &Sender<AskpassEvent>,
    ids: &AtomicU64,
) {
    let mut file = &connection.0;
    let request: Request = match protocol::read_line(&mut BufReader::new(file)) {
        Ok(request) => request,
        Err(error) => {
            tracing::debug!("askpass: petición ilegible: {error}");
            return;
        }
    };
    let refuse = |mut file: &std::fs::File| {
        let _ = protocol::write_line(
            &mut file,
            &Reply {
                ok: false,
                answer: String::new(),
            },
        );
    };
    let tag = match tag_of(registry, &request.token) {
        Some(tag) if protocol::supported(&request) => tag,
        _ => {
            tracing::debug!("askpass: petición sin token válido");
            refuse(file);
            return;
        }
    };
    let id = RequestId(ids.fetch_add(1, Ordering::Relaxed));
    tracing::debug!("askpass: petición {} de la pestaña {tag}", id.0);
    let (responder, replies) = mpsc::channel();
    let sent = events.send_blocking(AskpassEvent::Request(AskpassRequest {
        id,
        tag,
        prompt: request.prompt.clone(),
        responder: Some(responder),
    }));
    if sent.is_err() {
        refuse(file);
        return;
    }
    loop {
        match replies.recv_timeout(LIVENESS_POLL) {
            Ok(reply) => {
                let _ = protocol::write_line(&mut file, &reply);
                return;
            }
            Err(RecvTimeoutError::Timeout) => {
                if connection.is_closed() {
                    let _ = events.send_blocking(AskpassEvent::Gone(id));
                    return;
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                refuse(file);
                return;
            }
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn ask(endpoint: &str, token: &str, prompt: &str) -> Result<Option<String>, AskpassError> {
        crate::client::ask(endpoint, token, prompt).map(|answer| answer.map(|a| a.to_string()))
    }

    #[test]
    fn answers_reach_the_client_and_bad_tokens_get_nothing() {
        let server = AskpassServer::start().expect("servidor");
        let token = server.register(7).expect("token");
        let endpoint = server.endpoint().to_owned();
        let secret = token.as_str().to_owned();
        let client = std::thread::spawn(move || ask(&endpoint, &secret, "Password: "));
        let AskpassEvent::Request(request) = server.events().recv_blocking().expect("evento")
        else {
            panic!("se esperaba una petición");
        };
        assert_eq!(request.tag, 7);
        assert_eq!(request.prompt, "Password: ");
        request.answer(Zeroizing::new("hunter2".into()));
        assert_eq!(
            client.join().expect("hilo").expect("respuesta").as_deref(),
            Some("hunter2")
        );

        let rejected = ask(server.endpoint(), "no-es-un-token", "Password: ").expect("respuesta");
        assert_eq!(rejected, None);
        server.unregister(7);
        let gone = ask(server.endpoint(), token.as_str(), "Password: ").expect("respuesta");
        assert_eq!(gone, None, "token retirado");
    }

    #[test]
    fn cancel_and_drop_both_refuse() {
        let server = AskpassServer::start().expect("servidor");
        let token = server.register(1).expect("token");
        for cancel in [true, false] {
            let endpoint = server.endpoint().to_owned();
            let secret = token.as_str().to_owned();
            let client = std::thread::spawn(move || ask(&endpoint, &secret, "Passphrase: "));
            let AskpassEvent::Request(request) = server.events().recv_blocking().expect("evento")
            else {
                panic!("se esperaba una petición");
            };
            if cancel {
                request.cancel();
            } else {
                drop(request);
            }
            assert_eq!(client.join().expect("hilo").expect("respuesta"), None);
        }
    }

    #[test]
    fn a_vanished_client_is_reported() {
        let server = AskpassServer::start().expect("servidor");
        let token = server.register(3).expect("token");
        {
            let mut file = pipe::connect(server.endpoint()).expect("conecta");
            protocol::write_line(
                &mut file,
                &Request::new(token.as_str().to_owned(), "Password: ".into()),
            )
            .expect("envía");
            let AskpassEvent::Request(request) = server.events().recv_blocking().expect("evento")
            else {
                panic!("se esperaba una petición");
            };
            // El cliente se va con la petición abierta.
            drop(file);
            let AskpassEvent::Gone(id) = server.events().recv_blocking().expect("evento") else {
                panic!("se esperaba Gone");
            };
            assert_eq!(id, request.id);
        }
    }
}
