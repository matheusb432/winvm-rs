use std::{
    thread,
    time::{Duration, Instant},
};

use super::GuestClient;
use crate::error::Error;

#[cqrsy::query]
pub fn execute(elevated: bool, client: &impl GuestClient) -> Result<(), Error> {
    let timeout = client.readiness_timeout();
    let deadline = Instant::now()
        .checked_add(timeout)
        .ok_or_else(|| Error::InvalidRequest("readiness timeout is too large".into()))?;
    loop {
        if client.guest_ready(elevated)? {
            return Ok(());
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Error::ReadinessTimeout(timeout.as_secs()));
        }
        thread::sleep(remaining.min(Duration::from_millis(500)));
    }
}
