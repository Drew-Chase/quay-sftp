use super::*;
use crate::storage::tests::open;

fn identity(host: &str, fingerprint: &str) -> ServerIdentity {
    ServerIdentity {
        host: host.to_owned(),
        port: 22,
        kind: IdentityKind::SshKey {
            algorithm: "ssh-ed25519".to_owned(),
        },
        fingerprint: fingerprint.to_owned(),
    }
}

#[test]
fn a_changed_key_is_never_mistaken_for_a_new_one() {
    let (_folder, storage) = open();
    let first = identity("example.test", "SHA256:a");
    assert_eq!(storage.trust(&first), Trust::New);
    storage.accept(&first).unwrap();
    assert_eq!(storage.trust(&identity("Example.test", "SHA256:a")), Trust::Known);
    let before = "SHA256:a".to_owned();
    assert_eq!(
        storage.trust(&identity("example.test", "SHA256:b")),
        Trust::Changed { before }
    );
    let other_port = ServerIdentity { port: 2222, ..first };
    assert_eq!(storage.trust(&other_port), Trust::New);
}
