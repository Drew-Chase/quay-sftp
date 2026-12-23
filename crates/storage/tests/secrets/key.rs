use super::*;

#[test]
fn accounts_differ_by_connection() {
    let (one, two) = (Uuid::from_u128(1), Uuid::from_u128(2));
    let account = |profile| SecretKey { profile }.account();
    assert_eq!(account(one), "connection/00000000-0000-0000-0000-000000000001");
    assert_ne!(account(one), account(two));
}
