//! Sample crate for the demo stand: the only dependency is resolved through the
//! standalone cargo sparse index served by the `goproxy` service.

pub fn ping() -> &'static str {
    "pong"
}
