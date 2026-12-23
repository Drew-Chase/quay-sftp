use uuid::Uuid;

/// Names the password, or key passphrase, of one saved connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SecretKey {
    pub profile: Uuid,
}

impl SecretKey {
    pub(crate) fn account(&self) -> String {
        format!("connection/{}", self.profile)
    }
}

#[cfg(test)]
#[path = "../../tests/secrets/key.rs"]
mod tests;
