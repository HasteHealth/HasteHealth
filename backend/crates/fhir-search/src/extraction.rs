//! The threads that extract what is indexed from resources.
//!
//! Extracting evaluates every search parameter's expression against a
//! resource: it takes processor time and waits for nothing. Run as tasks of
//! the runtime that serves I/O, it holds that runtime's threads, and what has
//! to run on time there (a lease's renewal, a timer, the answer to a
//! request) waits behind it. So it has threads of its own, and a batch is
//! extracted a chunk a thread, not a task a resource.

use std::{
    future::Future,
    sync::{
        LazyLock,
        atomic::{AtomicUsize, Ordering},
    },
};

use haste_fhir_model::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use tokio::{
    runtime::{Builder, Runtime},
    task::JoinSet,
};

/// A thread's stack, that of the server's own threads: an expression is
/// evaluated by recursion, as deep as the resource is nested.
const STACK_BYTES: usize = 1024 * 8000;

/// Fewer items than this are not worth a thread of their own.
const SMALLEST_CHUNK: usize = 16;

/// How many threads extract. Zero: one for each of the machine's processors.
static THREADS: AtomicUsize = AtomicUsize::new(0);

/// Started when the first batch is extracted, so a process that indexes
/// nothing has no such threads.
static POOL: LazyLock<std::io::Result<Runtime>> = LazyLock::new(|| {
    Builder::new_multi_thread()
        .worker_threads(threads())
        .thread_name("extract")
        .thread_stack_size(STACK_BYTES)
        .build()
});

/// Sets how many threads extract, for the whole process. It is read when the
/// first batch is extracted, and has no effect after that.
pub fn set_threads(threads: usize) {
    THREADS.store(threads, Ordering::Relaxed);
}

/// How many threads extract: what [`set_threads`] was given, or one for each
/// of the machine's processors.
#[must_use]
pub fn threads() -> usize {
    match THREADS.load(Ordering::Relaxed) {
        0 => std::thread::available_parallelism().map_or(1, std::num::NonZero::get),
        threads => threads,
    }
}

fn failure(what: &str, cause: &dyn std::fmt::Display) -> OperationOutcomeError {
    OperationOutcomeError::fatal(IssueType::exception(), format!("{what}: {cause}"))
}

/// How many chunks `items` items are extracted in, by `threads` threads.
fn chunks_of(items: usize, threads: usize) -> usize {
    items.div_ceil(SMALLEST_CHUNK).clamp(1, threads.max(1))
}

/// Splits `items` into `chunks` runs of nearly the same length, in order.
fn split<Item>(items: Vec<Item>, chunks: usize) -> Vec<Vec<Item>> {
    let (each, longer) = (items.len() / chunks, items.len() % chunks);
    let mut items = items.into_iter();
    (0..chunks)
        .map(|chunk| {
            items
                .by_ref()
                .take(each + usize::from(chunk < longer))
                .collect()
        })
        .collect()
}

/// Extracts `items` on the extraction threads, a chunk of them a thread, and
/// returns what `extract` made of every chunk, in the order of the items.
/// The chunks not yet started are dropped with the returned future.
///
/// # Errors
///
/// The threads could not be started, or `extract` panicked.
pub async fn in_chunks<Item, Made, Extract, Extracting>(
    items: Vec<Item>,
    extract: Extract,
) -> Result<Vec<Made>, OperationOutcomeError>
where
    Item: Send + 'static,
    Made: Send + 'static,
    Extract: Fn(Vec<Item>) -> Extracting,
    Extracting: Future<Output = Vec<Made>> + Send + 'static,
{
    let pool = POOL
        .as_ref()
        .map_err(|error| failure("The extraction threads did not start", error))?;
    let total = items.len();

    let mut extracting = JoinSet::new();
    for (chunk, items) in split(items, chunks_of(total, threads()))
        .into_iter()
        .enumerate()
    {
        let made = extract(items);
        extracting.spawn_on(async move { (chunk, made.await) }, pool.handle());
    }

    // Chunks end in any order.
    let mut made: Vec<Vec<Made>> = (0..extracting.len()).map(|_| Vec::new()).collect();
    while let Some(ended) = extracting.join_next().await {
        let (chunk, of_chunk) = ended.map_err(|error| failure("Extraction failed", &error))?;
        made[chunk] = of_chunk;
    }
    Ok(made
        .into_iter()
        .fold(Vec::with_capacity(total), |mut all, mut of_chunk| {
            all.append(&mut of_chunk);
            all
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };

    fn named(chunk: Vec<usize>) -> impl Future<Output = Vec<(usize, String)>> + Send + 'static {
        async move {
            let thread = std::thread::current()
                .name()
                .unwrap_or_default()
                .to_string();
            chunk
                .into_iter()
                .map(|item| (item, thread.clone()))
                .collect()
        }
    }

    #[test]
    fn a_batch_is_split_into_chunks_of_nearly_the_same_length() {
        assert_eq!(chunks_of(0, 8), 1);
        assert_eq!(chunks_of(SMALLEST_CHUNK, 8), 1);
        assert_eq!(chunks_of(SMALLEST_CHUNK + 1, 8), 2);
        assert_eq!(chunks_of(1000, 8), 8);
        assert_eq!(chunks_of(1000, 0), 1);

        let lengths = |items: usize, chunks: usize| -> Vec<usize> {
            split((0..items).collect(), chunks)
                .iter()
                .map(Vec::len)
                .collect()
        };
        assert_eq!(lengths(10, 3), [4, 3, 3]);
        assert_eq!(lengths(2, 3), [1, 1, 0]);
        assert_eq!(
            split((0..7).collect(), 2),
            [vec![0, 1, 2, 3], vec![4, 5, 6]]
        );
    }

    #[tokio::test]
    async fn every_item_comes_back_in_order_from_the_extraction_threads() {
        let made = in_chunks((0..1000).collect(), named).await.unwrap();

        assert_eq!(
            made.iter().map(|(item, _)| *item).collect::<Vec<_>>(),
            (0..1000).collect::<Vec<_>>()
        );
        assert!(made.iter().all(|(_, thread)| thread == "extract"));
        assert!(in_chunks(Vec::new(), named).await.unwrap().is_empty());
    }

    /// The runtime that waits has one thread. Extraction that ran on it would
    /// keep its timer from firing until a chunk was done.
    #[tokio::test]
    async fn a_timer_of_the_waiting_runtime_fires_while_a_batch_is_extracted() {
        const BUSY: Duration = Duration::from_millis(300);
        const TICK: Duration = Duration::from_millis(10);
        let ticks = Arc::new(AtomicUsize::new(0));
        let ticking = tokio::spawn({
            let ticks = ticks.clone();
            async move {
                loop {
                    tokio::time::sleep(TICK).await;
                    ticks.fetch_add(1, Ordering::Relaxed);
                }
            }
        });
        let started = Instant::now();

        let made = in_chunks((0..64).collect::<Vec<usize>>(), |chunk| async move {
            let until = Instant::now() + BUSY;
            while Instant::now() < until {
                std::hint::spin_loop();
            }
            chunk
        })
        .await
        .unwrap();
        let (took, ticks) = (started.elapsed(), ticks.load(Ordering::Relaxed));
        ticking.abort();

        assert_eq!(made.len(), 64);
        assert!(took >= BUSY);
        // At least every other tick: on the waiting runtime's thread it
        // would be one tick a chunk.
        assert!(
            ticks as u128 >= took.as_millis() / TICK.as_millis() / 2,
            "{ticks} ticks in {took:?}"
        );
    }

    #[tokio::test]
    async fn a_chunk_that_panics_fails_the_batch() {
        let failed = in_chunks(vec![1, 2, 3], |chunk: Vec<usize>| async move {
            assert!(chunk.is_empty(), "no chunk is empty");
            chunk
        })
        .await;

        assert!(failed.is_err());
    }
}
