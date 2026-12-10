//! Money on the multi-stop routes travels as integer minor units in a decimal string
//! (`{"amountMinor": "250000", "currency": "NGN"}` is NGN 2,500.00), so no amount ever
//! passes through a float.

use crate::error::WaysdropError;
use crate::multi_stop::{MoneyInput, MoneyWire};

/// The server's input rule: 0, or up to 18 digits without a leading zero (so below 10^18).
const MAX_INPUT_MINOR: u64 = 1_000_000_000_000_000_000;

/// The amount of a [`MoneyWire`] as an `i128` of minor units.
///
/// Fails with [`WaysdropError::InvalidInput`] when `amount_minor` is not an integer string
/// (`"1.5"` and `"01"` are refused) or does not fit an `i128`. O(digits).
pub fn parse_minor_units(m: &MoneyWire) -> Result<i128, WaysdropError> {
    let digits = m.amount_minor.strip_prefix('-').unwrap_or(&m.amount_minor);
    let canonical = !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && (digits.len() == 1 || !digits.starts_with('0'));
    if !canonical {
        return Err(WaysdropError::InvalidInput(format!(
            "amountMinor must be an integer string, got \"{}\"",
            m.amount_minor
        )));
    }
    m.amount_minor.parse::<i128>().map_err(|_| {
        WaysdropError::InvalidInput(format!("amountMinor is out of range: \"{}\"", m.amount_minor))
    })
}

/// A [`MoneyInput`] from integer minor units.
///
/// Fails with [`WaysdropError::InvalidInput`] for an amount of 10^18 or more and for a
/// currency that is not three upper-case ASCII letters, before anything is sent. O(1).
pub fn minor_units(amount: u64, currency: &str) -> Result<MoneyInput, WaysdropError> {
    if amount >= MAX_INPUT_MINOR {
        return Err(WaysdropError::InvalidInput(
            "amount must be 0 or a positive integer of at most 18 digits".into(),
        ));
    }
    if currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(WaysdropError::InvalidInput(
            "currency must be an ISO 4217 code such as NGN".into(),
        ));
    }
    Ok(MoneyInput {
        amount_minor: amount.to_string(),
        currency: currency.to_string(),
    })
}
