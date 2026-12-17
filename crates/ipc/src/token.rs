//! Tokens aleatorios por pestaña y comparación en tiempo constante.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::IpcError;

/// Bytes aleatorios de cada token (se escriben en hexadecimal).
const TOKEN_BYTES: usize = 32;

/// Token que identifica a la pestaña que habla por el canal.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Token(String);

impl std::fmt::Debug for Token {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Nunca se imprime el valor.
        formatter.write_str("Token(…)")
    }
}

impl Token {
    /// Token nuevo.
    pub fn random() -> Result<Self, IpcError> {
        random_hex(TOKEN_BYTES).map(Self)
    }

    /// Valor para el entorno de la pestaña.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Compara con `other` sin cortocircuito.
    pub fn matches(&self, other: &str) -> bool {
        let (a, b) = (self.0.as_bytes(), other.as_bytes());
        if a.len() != b.len() {
            return false;
        }
        a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
    }
}

/// Tokens vigentes con su etiqueta (la pestaña). Clonar comparte el registro.
#[derive(Clone, Debug, Default)]
pub struct TokenRegistry(Arc<Mutex<Vec<(Token, u64)>>>);

impl TokenRegistry {
    /// Token nuevo para la etiqueta `tag`.
    pub fn register(&self, tag: u64) -> Result<Token, IpcError> {
        let token = Token::random()?;
        self.lock().push((token.clone(), tag));
        Ok(token)
    }

    /// Retira los tokens de la etiqueta `tag`.
    pub fn unregister(&self, tag: u64) {
        self.lock().retain(|(_, owner)| *owner != tag);
    }

    /// Etiqueta del token, comparando con todos sin cortocircuito.
    pub fn tag_of(&self, token: &str) -> Option<u64> {
        let mut found = None;
        for (candidate, tag) in self.lock().iter() {
            if candidate.matches(token) {
                found = Some(*tag);
            }
        }
        found
    }

    fn lock(&self) -> MutexGuard<'_, Vec<(Token, u64)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// `bytes` aleatorios en hexadecimal.
pub(crate) fn random_hex(bytes: usize) -> Result<String, IpcError> {
    let mut buffer = vec![0u8; bytes];
    getrandom::fill(&mut buffer).map_err(|error| IpcError::Random(error.to_string()))?;
    Ok(buffer.iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_random_and_compared_exactly() {
        let a = Token::random().expect("token");
        let b = Token::random().expect("token");
        assert_eq!(a.as_str().len(), TOKEN_BYTES * 2);
        assert_ne!(a, b);
        assert!(a.matches(a.as_str()));
        assert!(!a.matches(b.as_str()));
        assert!(!a.matches(""));
        assert_eq!(format!("{a:?}"), "Token(…)");
    }

    #[test]
    fn registry_maps_live_tokens_to_their_tag() {
        let registry = TokenRegistry::default();
        let token = registry.register(7).expect("token");
        assert_eq!(registry.clone().tag_of(token.as_str()), Some(7));
        assert_eq!(registry.tag_of("otro"), None);
        registry.unregister(7);
        assert_eq!(registry.tag_of(token.as_str()), None);
    }
}
