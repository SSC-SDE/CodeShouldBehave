use csb_public_canary::order_is_ready;

#[test]
fn readiness_requires_payment_and_reserved_inventory() {
    assert!(order_is_ready(true, true));
    assert!(!order_is_ready(false, true));
    assert!(!order_is_ready(true, false));
    assert!(!order_is_ready(false, false));
}
