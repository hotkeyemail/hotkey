use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

/// Drives a future that completes without waiting, as every synthetic mailbox
/// future does. Keeps the engine's tests free of an async runtime.
pub fn complete<F: Future>(future: F) -> F::Output {
    let mut context = Context::from_waker(Waker::noop());
    match pin!(future).poll(&mut context) {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("synthetic mailbox futures must complete immediately"),
    }
}
