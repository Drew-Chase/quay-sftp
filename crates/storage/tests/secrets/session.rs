use uuid::Uuid;

use super::*;

#[test]
fn keeps_and_removes_values_without_printing_them() {
    let store = SessionStore::new();
    let key = SecretKey {
        profile: Uuid::from_u128(1),
    };

    store.set(&key, "hunter2").unwrap();
    assert_eq!(store.get(&key).unwrap().as_deref(), Some("hunter2"));
    assert!(!format!("{store:?}{key:?}").contains("hunter2"));

    store.remove(&key).unwrap();
    store.remove(&key).unwrap();
    assert_eq!(store.get(&key).unwrap(), None);
    assert!(!store.persists());
}
