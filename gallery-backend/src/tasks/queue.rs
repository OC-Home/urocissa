//! A bounded, ordered work window. Accepts both streamed filesystem events
//! and finite batches. Futures are polled in FIFO order, with backpressure
//! from the consumer. A slow first item cannot grow the reorder buffer.
use futures::{Stream, StreamExt, stream};
use std::{future::Future, sync::LazyLock};
use tokio::sync::{Semaphore, SemaphorePermit, mpsc};

pub static CONCURRENCY: LazyLock<usize> = LazyLock::new(|| {
    std::env::var("UROCISSA_MEDIA_CONCURRENCY")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|n| (1..=32).contains(n))
        .unwrap_or(8)
});
static SLOTS: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(*CONCURRENCY));

/// Shared across producers. Acquire before opening files, never while holding
/// a media lock or waiting for another job in this queue.
pub async fn media_slot() -> SemaphorePermit<'static> {
    SLOTS.acquire().await.expect("media semaphore never closed")
}

pub fn channel<T>(capacity: usize) -> (mpsc::Sender<T>, impl Stream<Item = T>) {
    let (tx, mut rx) = mpsc::channel(capacity);
    (tx, stream::poll_fn(move |cx| rx.poll_recv(cx)))
}

pub fn ordered<S, F, Fut>(input: S, limit: usize, work: F) -> impl Stream<Item = Fut::Output>
where
    S: Stream,
    F: FnMut(S::Item) -> Fut,
    Fut: Future,
{
    assert!(limit > 0);
    input.map(work).buffered(limit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test]
    async fn bounded_even_while_head_is_blocked_and_results_stay_ordered() {
        let started = AtomicUsize::new(0);
        let (release, wait) = tokio::sync::oneshot::channel();
        let mut first = Some(wait);
        let output = ordered(stream::iter(0..1000), 4, |id| {
            started.fetch_add(1, Ordering::Relaxed);
            let wait = first.take();
            async move {
                if let Some(wait) = wait {
                    wait.await.unwrap();
                }
                id
            }
        });
        futures::pin_mut!(output);
        assert!(futures::poll!(output.next()).is_pending());
        assert_eq!(started.load(Ordering::Relaxed), 4);
        release.send(()).unwrap();
        assert_eq!(
            output.collect::<Vec<_>>().await,
            (0..1000).collect::<Vec<_>>()
        );
    }

    #[tokio::test]
    async fn full_queue_blocks_producer_and_close_releases_it() {
        let (tx, queue) = channel(2);
        tx.try_send(1).unwrap();
        tx.try_send(2).unwrap();
        assert!(tx.try_send(3).is_err());
        drop(queue);
        assert!(tx.send(4).await.is_err());
    }
}
