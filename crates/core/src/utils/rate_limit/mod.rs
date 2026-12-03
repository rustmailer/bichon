//
// Copyright (c) 2025-2026 rustmailer.com (https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.

use dashmap::DashMap;
use governor::{
    clock::{QuantaClock, QuantaInstant},
    middleware::NoOpMiddleware,
    state::{InMemoryState, NotKeyed},
    NotUntil, Quota, RateLimiter,
};
use std::{
    num::NonZero,
    sync::{Arc, LazyLock},
    time::Duration,
};

use crate::users::acl::RateLimit;

/// Login-family endpoints: twenty attempts per ten minutes per client IP
/// (one cell back every 30 seconds).
const LOGIN_QUOTA: u32 = 20;
const LOGIN_INTERVAL_SECS: u64 = 600;

/// Build a quota meaning "`quota` requests per `interval` seconds".
///
/// `Quota::with_period(interval).allow_burst(quota)` is *not* that: it
/// replenishes one cell per whole interval, so after the burst the caller is
/// down to one request per interval. For the login limiter that turned "ten
/// per ten minutes" into "ten, then one every ten minutes" — an IP that had
/// used its burst looked locked out until a restart cleared the in-memory
/// state. Split the window across the quota instead, so the steady-state rate
/// matches what the limit says.
fn quota_for(quota: u32, interval_secs: u64) -> Quota {
    let burst = NonZero::new(quota.max(1)).expect("clamped to 1");
    let replenish = Duration::from_secs(interval_secs.max(1)) / burst.get();
    Quota::with_period(replenish.max(Duration::from_nanos(1)))
        .expect("period is non-zero")
        .allow_burst(burst)
}

pub static RATE_LIMITER_MANAGER: LazyLock<UserRateLimiter> = LazyLock::new(UserRateLimiter::new);

pub struct UserRateLimiter {
    limiters: Arc<
        DashMap<
            u64,
            (
                Arc<RateLimiter<NotKeyed, InMemoryState, QuantaClock, NoOpMiddleware>>,
                RateLimit,
            ),
        >,
    >,
}

impl UserRateLimiter {
    pub fn new() -> Self {
        UserRateLimiter {
            limiters: Arc::new(DashMap::new()),
        }
    }

    pub async fn check(
        &self,
        user_id: u64,
        limit: RateLimit,
    ) -> Result<(), NotUntil<QuantaInstant>> {
        let limiter = self.get_or_update_limiter(user_id, limit).await;
        limiter.check()
    }

    async fn get_or_update_limiter(
        &self,
        user_id: u64,
        limit: RateLimit,
    ) -> Arc<RateLimiter<NotKeyed, InMemoryState, QuantaClock, NoOpMiddleware>> {
        self.limiters
            .entry(user_id)
            .and_modify(|(existing_limiter, current_limit)| {
                if current_limit.interval != limit.interval || current_limit.quota != limit.quota {
                    let quota = quota_for(limit.quota, limit.interval);
                    *existing_limiter = Arc::new(RateLimiter::direct_with_clock(
                        quota,
                        QuantaClock::default(),
                    ));
                    *current_limit = RateLimit {
                        interval: limit.interval,
                        quota: limit.quota,
                    };
                }
            })
            .or_insert({
                let quota = quota_for(limit.quota, limit.interval);
                (
                    Arc::new(RateLimiter::direct_with_clock(
                        quota,
                        QuantaClock::default(),
                    )),
                    limit,
                )
            })
            .value()
            .0
            .clone()
    }
}

pub static LOGIN_RATE_LIMITER_MANAGER: LazyLock<LoginRateLimiter> = LazyLock::new(LoginRateLimiter::new);

pub struct LoginRateLimiter {
    limiters: Arc<
        DashMap<
            String,
            Arc<RateLimiter<NotKeyed, InMemoryState, QuantaClock, NoOpMiddleware>>,
        >,
    >,
}

impl LoginRateLimiter {
    pub fn new() -> Self {
        LoginRateLimiter {
            limiters: Arc::new(DashMap::new()),
        }
    }

    pub async fn check(&self, ip: &str) -> Result<(), NotUntil<QuantaInstant>> {
        let limiter = self.limiters.entry(ip.to_string()).or_insert_with(|| {
            let quota = quota_for(LOGIN_QUOTA, LOGIN_INTERVAL_SECS);
            Arc::new(RateLimiter::direct_with_clock(quota, QuantaClock::default()))
        });
        limiter.value().check()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use governor::clock::FakeRelativeClock;

    /// A "ten per ten minutes" quota must refill one cell per minute, not one
    /// cell per ten minutes (the bug behind the login lockout reports).
    #[test]
    fn quota_is_requests_per_window() {
        let quota = quota_for(10, 600);
        assert_eq!(quota.burst_size().get(), 10);
        assert_eq!(quota.replenish_interval(), Duration::from_secs(60));
    }

    #[test]
    fn login_burst_refills_once_every_30_seconds() {
        let clock = FakeRelativeClock::default();
        let limiter = RateLimiter::direct_with_clock(
            quota_for(LOGIN_QUOTA, LOGIN_INTERVAL_SECS),
            clock.clone(),
        );

        for _ in 0..LOGIN_QUOTA {
            assert!(limiter.check().is_ok());
        }
        assert!(limiter.check().is_err(), "burst is exhausted");

        clock.advance(Duration::from_secs(29));
        assert!(limiter.check().is_err(), "30 seconds have not passed yet");

        clock.advance(Duration::from_secs(1));
        assert!(limiter.check().is_ok(), "one cell is back after 30 seconds");
        assert!(limiter.check().is_err());
    }

    /// A quota larger than the window's nanosecond count must not round the
    /// refill period to zero (which would make `Quota::with_period` return
    /// `None`).
    #[test]
    fn sub_nanosecond_refill_is_clamped() {
        let quota = quota_for(u32::MAX, 1);
        assert_eq!(quota.burst_size().get(), u32::MAX);
        assert_eq!(quota.replenish_interval(), Duration::from_nanos(1));
    }
}
