//! Synthetic fixture for offline analyzer qualification only.

/// Returns whether an order may advance to fulfillment.
pub fn order_is_ready(paid: bool, inventory_reserved: bool) -> bool {
    paid && inventory_reserved
}
