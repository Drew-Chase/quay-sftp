use std::sync::Mutex;

use async_trait::async_trait;
use quay_core::{ConnectHandler, Prompt, Secret, ServerIdentity};

/// Answers a client's questions in tests and remembers them.
#[derive(Default)]
pub struct Answers {
    pub refuses: bool,
    pub code: Option<&'static str>,
    pub identities: Mutex<Vec<ServerIdentity>>,
}

#[async_trait]
impl ConnectHandler for Answers {
    async fn trust(&self, identity: ServerIdentity) -> bool {
        self.identities.lock().expect("no test panicked").push(identity);
        !self.refuses
    }

    async fn answer(&self, _: String, prompts: Vec<Prompt>) -> Option<Vec<Secret>> {
        let code = self.code?;
        Some(prompts.iter().map(|_| Secret::new(code)).collect())
    }
}
