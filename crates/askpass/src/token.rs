//! Tokens aleatorios por pestaña y comparación en tiempo constante.

use crate::AskpassError;

/// Bytes aleatorios de cada token (se escriben en hexadecimal).
const TOKEN_BYTES: usize = 32;

/// Token que identifica a la pestaña que pide una respuesta.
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
    pub(crate) fn random() -> Result<Self, AskpassError> {
        random_hex(TOKEN_BYTES).map(Self)
    }

    /// Valor para el entorno de la pestaña.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Compara con `other` sin cortocircuito.
    pub(crate) fn matches(&self, other: &str) -> bool {
        let (a, b) = (self.0.as_bytes(), other.as_bytes());
        if a.len() != b.len() {
            return false;
        }
        a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
    }
}

/// `bytes` aleatorios en hexadecimal.
pub(crate) fn random_hex(bytes: usize) -> Result<String, AskpassError> {
    let mut buffer = vec![0u8; bytes];
    getrandom::fill(&mut buffer).map_err(|error| AskpassError::Random(error.to_string()))?;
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
}
