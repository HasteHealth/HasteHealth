//! A run: one leased cursor being indexed, for as long as its project has
//! rows to read and a short time after.
//!
//! A run is a reader, lanes and an acknowledger, each a task:
//!
//! - The **reader** reads the project's rows above the cursor up to the
//!   watermark, a chunk at a time, fixes the parameters each chunk is indexed
//!   with, and routes every row to a lane. It reads on while the project is
//!   behind and waits for the watermark to move once it has caught up.
//! - A **lane** writes the rows routed to it to the search index, in the
//!   order they were read and one write at a time. A row's lane is a hash of
//!   its resource's type and id, so every version of a resource is in one
//!   lane and reaches the index in the order written. Lanes write at the
//!   same time. A small chunk is not worth a write a lane: it goes to the
//!   first lane whole (see [`Reader::sends_whole`]).
//! - The **acknowledger** moves the cursor to the last row of a chunk once
//!   every row of that chunk, and of the chunks read before it, is written.
//!
//! Nothing here is stored: a run that stops, however it stops, leaves a
//! cursor below every row not yet written, and the next run reads on from
//! it. Rows above the cursor that were already written are written again,
//! which the search index takes.

use super::{
    Indexing, IndexingWorkerError, TOTAL_INDEXED, Unacknowledged, failed_records, log_parked,
    release, to_index_resource, undecoded_record,
};
use crate::feed_cursor::Lease;
use haste_fhir_search::{
    IndexResource, SearchEngine, memory::SearchParametersIndex, project_parameters::BatchRows,
};
use haste_repository::{
    failed_indexing::FailedIndexRecord,
    sequence::{ReadLimit, ResourceSequential, SequenceChunk, UndecodedRow, sequence_of},
};
use std::{
    collections::VecDeque,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{
        Arc,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    time::Instant,
};
use tokio::{
    sync::{Notify, Semaphore, mpsc},
    task::{JoinError, JoinSet},
};

/// The rows of a chunk that one lane writes, in the order read.
struct Share {
    /// Which read of the run returned them.
    chunk: usize,
    resources: Vec<IndexResource>,
    /// The project's own parameters as of the chunk.
    parameters: Option<Arc<SearchParametersIndex>>,
}

/// The rows one read returned, until the cursor has moved past them.
struct Chunk {
    /// The sequence of its last row.
    upper: i64,
    rows: usize,
    /// The rows a lane has still to write. One that did not decode was never
    /// a lane's.
    unwritten: usize,
    bytes: u64,
}

/// What a lane's write came to.
struct Written {
    /// How many rows of each chunk it held: `(chunk, rows)`.
    rows: Vec<(usize, usize)>,
    succeeded: usize,
    /// The rows the search engine failed on, each with its sequence.
    failed: Vec<(i64, FailedIndexRecord)>,
}

/// What the acknowledger is told, in the order it happened: a chunk is read
/// before any of its rows is written.
enum Event {
    Read {
        chunk: Chunk,
        undecoded: Vec<UndecodedRow>,
    },
    Written(Result<Written, IndexingWorkerError>),
    /// The reader has stopped: no chunk follows.
    ReadingStopped,
}

/// The bytes a run has read and not yet moved its cursor past.
#[derive(Default)]
struct InFlight {
    bytes: AtomicU64,
    /// Told whenever the cursor has moved.
    freed: Notify,
}

impl InFlight {
    /// Waits until the run holds half of `most` or less, and returns what it
    /// may read on top: reads are then few and large while the run is
    /// behind. `most` is asked again after every wait, and a run that holds
    /// nothing reads whatever it is.
    async fn room(&self, most: impl Fn() -> u64) -> u64 {
        loop {
            let (most, held) = (most(), self.bytes.load(Ordering::Relaxed));
            if held <= most / 2 {
                return most.saturating_sub(held).max(1);
            }
            self.freed.notified().await;
        }
    }

    fn free(&self, bytes: u64) {
        self.bytes.fetch_sub(bytes, Ordering::Relaxed);
        self.freed.notify_one();
    }

    /// Whether the cursor has moved past every row the run has read.
    fn is_empty(&self) -> bool {
        self.bytes.load(Ordering::Relaxed) == 0
    }

    /// Waits until the cursor has moved past every row the run has read.
    async fn emptied(&self) {
        while !self.is_empty() {
            self.freed.notified().await;
        }
    }
}

/// Counts a run among those reading, which share the worker's bytes in
/// flight, until it is dropped.
struct Reading<'a>(&'a AtomicUsize);

impl<'a> Reading<'a> {
    fn new(reading: &'a AtomicUsize) -> Self {
        reading.fetch_add(1, Ordering::Relaxed);
        Reading(reading)
    }
}

impl Drop for Reading<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// The lane, of `lanes`, of the rows of the resource of this type and id.
pub(super) fn lane_of(resource_type: &str, id: &str, lanes: usize) -> usize {
    if lanes == 1 {
        return 0;
    }
    let mut hasher = DefaultHasher::new();
    (resource_type, id).hash(&mut hasher);
    usize::try_from(hasher.finish() % lanes as u64).unwrap_or_default()
}

/// [`read_on`], and then tells the acknowledger that no chunk follows.
async fn read<Engine: SearchEngine>(
    indexing: Arc<Indexing<Engine>>,
    lease: Lease,
    lanes: Vec<mpsc::Sender<Share>>,
    events: mpsc::UnboundedSender<Event>,
    in_flight: Arc<InFlight>,
) {
    read_on(&indexing, &lease, &lanes, &events, &in_flight).await;
    // The lanes' queues close as `lanes` is dropped: each lane writes what
    // it still holds and stops.
    let _ = events.send(Event::ReadingStopped);
}

/// What reading a chunk came to.
enum Read {
    /// Rows were read and sent to the lanes, and more may be left below the
    /// watermark.
    Behind,
    /// The project has no row left below the watermark.
    CaughtUp { found_rows: bool },
    /// A read failed, which is logged, or the run has stopped.
    Stopped,
}

/// The reader of a run, and how far it has read.
struct Reader<'a, Engine> {
    indexing: &'a Indexing<Engine>,
    lease: &'a Lease,
    lanes: &'a [mpsc::Sender<Share>],
    events: &'a mpsc::UnboundedSender<Event>,
    in_flight: &'a InFlight,
    /// Every row of the project at or below it has been read.
    position: i64,
    /// How many chunks the run has read.
    chunks: usize,
    /// Whether every chunk the cursor has not moved past went to the first
    /// lane whole.
    one_lane: bool,
}

impl<Engine: SearchEngine> Reader<'_, Engine> {
    /// Reads the next chunk up to `watermark`, once the run holds half its
    /// share of the worker's bytes in flight or less, and sends its rows to
    /// their lanes. A lane that is full is waited for: a search index slower
    /// than the repository stops the reads.
    async fn chunk(&mut self, watermark: i64) -> Read {
        let Self {
            indexing, lease, ..
        } = *self;
        let most = ReadLimit {
            rows: indexing.limits.batch_size,
            bytes: self
                .in_flight
                .room(|| indexing.share_of_bytes_in_flight())
                .await,
        };
        let read = indexing
            .repo
            .get_sequence(
                &lease.tenant,
                &lease.project,
                self.position.cast_unsigned(),
                watermark,
                most,
            )
            .await;
        let SequenceChunk { rows, bytes } = match read {
            Ok(read) => read,
            Err(error) => {
                log_read_failure(lease, &error);
                return Read::Stopped;
            }
        };
        let (Some(first), Some(last)) = (rows.first(), rows.last()) else {
            return Read::CaughtUp { found_rows: false };
        };
        let (first, upper, total) = (sequence_of(first), sequence_of(last), rows.len());

        // A row that does not decode is not the search engine's to index:
        // it is parked as the cursor moves past it.
        let (mut resources, mut undecoded) = (Vec::with_capacity(total), Vec::new());
        for row in rows {
            match row {
                Ok(row) => resources.push(to_index_resource(row)),
                Err(row) => undecoded.push(row),
            }
        }

        // Every row of the project above the position up to the chunk's
        // last, read up to the watermark: what `of_batch` asks of a batch.
        // The chunk's rows are all indexed with this set or a later one.
        let own_parameters = indexing
            .parameters
            .of_batch(
                &*indexing.repo,
                &lease.tenant,
                &lease.project,
                BatchRows {
                    after: self.position,
                    up_to: watermark,
                    decoded: &resources,
                    undecoded: &undecoded,
                },
            )
            .await;
        let own_parameters = match own_parameters {
            Ok(own_parameters) => own_parameters,
            Err(error) => {
                log_read_failure(lease, &error);
                return Read::Stopped;
            }
        };

        let span = upper + 1 - first;
        if total as u64 != span.unsigned_abs() {
            tracing::event!(
                tracing::Level::WARN,
                first_seq = first,
                last_seq = upper,
                total,
                diff = span,
                "Sequence gap detected while indexing tenant '{}' project '{}' ({}) - resources may have been skipped.",
                lease.tenant,
                lease.project.as_ref(),
                indexing.holder.consumer
            );
        }

        let one_lane = self.sends_whole(resources.len()).await;
        self.in_flight.bytes.fetch_add(bytes, Ordering::Relaxed);
        let chunk = Chunk {
            upper,
            rows: total,
            unwritten: resources.len(),
            bytes,
        };
        if self.events.send(Event::Read { chunk, undecoded }).is_err()
            || !self.route(resources, own_parameters, one_lane).await
        {
            return Read::Stopped;
        }
        (self.position, self.chunks) = (upper, self.chunks + 1);

        // Fewer than asked for, of rows and of bytes: there are no more.
        if (total as u64) < most.rows && bytes < most.bytes {
            Read::CaughtUp { found_rows: true }
        } else {
            Read::Behind
        }
    }

    /// Whether the chunk just read, of `rows` rows to write, goes to the
    /// first lane whole and not to each row's own lane.
    ///
    /// A small chunk does: one write then holds it, where each lane would
    /// write a few rows of it. That is a project written to a little at a
    /// time, and it has one write in flight, as large as what came since the
    /// last. A resource's versions stay in order because the two ways are
    /// never in flight together: a small chunk goes whole only if every
    /// chunk in flight did, and a larger one that follows waits here until
    /// the cursor has moved past them.
    async fn sends_whole(&mut self, rows: usize) -> bool {
        let small = rows <= self.indexing.limits.small_chunk_rows;
        if small && (self.one_lane || self.in_flight.is_empty()) {
            self.one_lane = true;
        } else if self.one_lane {
            self.in_flight.emptied().await;
            self.one_lane = false;
        }
        self.one_lane
    }

    /// Sends the rows of the chunk being read to their lanes, in order: each
    /// lane's as one share, or all of them to the first lane. False once a
    /// lane has stopped: its write failed, and the run with it.
    async fn route(
        &self,
        resources: Vec<IndexResource>,
        parameters: Option<Arc<SearchParametersIndex>>,
        one_lane: bool,
    ) -> bool {
        let lanes = self.lanes.len();
        let shares = if one_lane || lanes == 1 {
            vec![resources]
        } else {
            let mut shares: Vec<Vec<IndexResource>> = (0..lanes)
                .map(|_| Vec::with_capacity(resources.len() / lanes + 1))
                .collect();
            for resource in resources {
                let lane = lane_of(resource.resource_type.as_ref(), resource.id.as_ref(), lanes);
                shares[lane].push(resource);
            }
            shares
        };

        for (lane, resources) in self.lanes.iter().zip(shares) {
            if resources.is_empty() {
                continue;
            }
            let share = Share {
                chunk: self.chunks,
                resources,
                parameters: parameters.clone(),
            };
            if lane.send(share).await.is_err() {
                return false;
            }
        }
        true
    }
}

/// Reads the leased cursor's rows up to the watermark and routes them to
/// `lanes`, then waits for the watermark to move and reads on. It returns,
/// and the run ends once the lanes have written what they were sent, when:
///
/// - the project has had no row for [`Limits::linger`](super::Limits::linger);
/// - a cursor may be waiting for a run slot, and the run has caught up or
///   has read for [`Limits::turn`](super::Limits::turn): the cursor claimed
///   longest ago takes the slot;
/// - a read fails;
/// - the worker is stopping.
async fn read_on<Engine: SearchEngine>(
    indexing: &Indexing<Engine>,
    lease: &Lease,
    lanes: &[mpsc::Sender<Share>],
    events: &mpsc::UnboundedSender<Event>,
    in_flight: &InFlight,
) {
    let mut reader = Reader {
        indexing,
        lease,
        lanes,
        events,
        in_flight,
        position: lease.position,
        chunks: 0,
        one_lane: false,
    };
    let mut watermarks = indexing.watermark.subscribe();
    let started = Instant::now();
    let mut idle_since = tokio::time::Instant::now();

    loop {
        let watermark = *watermarks.borrow_and_update();
        let reading = Reading::new(&indexing.reading);
        // Whether the project had a row above the position up to this
        // watermark.
        let mut found_rows = false;
        loop {
            // A run reads one chunk whatever else is waiting, so that a
            // claim always moves its cursor.
            if indexing.is_stopping() || (reader.chunks > 0 && indexing.turn_is_over(started)) {
                return;
            }
            match reader.chunk(watermark).await {
                Read::Behind => found_rows = true,
                Read::CaughtUp { found_rows: more } => {
                    found_rows |= more;
                    break;
                }
                Read::Stopped => return,
            }
        }
        drop(reading);

        // Caught up. More may have been written while these rows were read.
        if found_rows {
            idle_since = tokio::time::Instant::now();
            indexing.watermark_wanted.notify_one();
        }
        // Waiting to be told before it looks, so that a worker that stops
        // meanwhile is not missed.
        let slot_wanted = indexing.slot_wanted.notified();
        tokio::pin!(slot_wanted);
        slot_wanted.as_mut().enable();
        if indexing.limits.linger.is_zero()
            || indexing.is_stopping()
            || indexing.slot_may_be_wanted()
        {
            return;
        }
        tokio::select! {
            moved = watermarks.changed() => if moved.is_err() { return },
            () = tokio::time::sleep_until(idle_since + indexing.limits.linger) => return,
            () = &mut slot_wanted => return,
        }
    }
}

/// A failed read ends its run where it stands: what was read before it is
/// written and acknowledged, and the lease given back.
fn log_read_failure(lease: &Lease, error: &haste_fhir_operation_error::OperationOutcomeError) {
    tracing::error!(
        "Failed to read tenant: '{}' project: '{}' for indexing, cause: '{:?}'",
        lease.tenant,
        lease.project.as_ref(),
        error
    );
}

/// Writes `batch`, shares of one lane in the order read, to the search
/// index. Every row is indexed with the parameters of the batch's last
/// share, which were fixed after any of the batch was written to the
/// repository.
async fn write<Engine: SearchEngine>(
    indexing: &Indexing<Engine>,
    lease: &Lease,
    batch: Vec<Share>,
) -> Result<Written, IndexingWorkerError> {
    let rows: Vec<(usize, usize)> = batch
        .iter()
        .map(|share| (share.chunk, share.resources.len()))
        .collect();
    let total = rows.iter().map(|(_, rows)| rows).sum();
    let parameters = batch.last().and_then(|share| share.parameters.clone());
    let mut resources = Vec::with_capacity(total);
    resources.extend(batch.into_iter().flat_map(|share| share.resources));

    let outcome = indexing
        .engine
        .index(lease.fhir_version.clone(), resources, parameters.as_deref())
        .await?;
    Ok(Written {
        rows,
        succeeded: outcome.succeeded,
        failed: failed_records(lease, total, outcome)?,
    })
}

/// A lane: writes the shares sent to it, in order and one write at a time.
/// A write holds whatever queued while the one before it was in flight, up
/// to [`Limits::batch_size`](super::Limits::batch_size) rows and never part
/// of a share, so writes are small while the search index keeps up and
/// large while it does not, with no timer. It stops at its first failed
/// write, and when the reader has stopped and its queue is empty. It never
/// stops holding rows without telling the acknowledger: the cursor would
/// not move past them, and the run would wait for it to.
async fn lane<Engine: SearchEngine>(
    indexing: Arc<Indexing<Engine>>,
    lease: Lease,
    mut queued: mpsc::Receiver<Share>,
    events: mpsc::UnboundedSender<Event>,
) {
    let most = indexing.limits.lane_batch();
    let mut next = queued.recv().await;
    while let Some(first) = next.take() {
        // Before the batch is taken: what queues while the lane waits for
        // its turn to write is written with it.
        let Ok(permit) = indexing.write_permits.acquire().await else {
            // The permits are never closed.
            let _ = events.send(Event::Written(Err(IndexingWorkerError::Fatal)));
            return;
        };
        let mut rows = first.resources.len();
        let mut batch = vec![first];
        while rows < most {
            match queued.try_recv() {
                Ok(share) if rows + share.resources.len() <= most => {
                    rows += share.resources.len();
                    batch.push(share);
                }
                // One share too many: the next write starts with it.
                Ok(share) => {
                    next = Some(share);
                    break;
                }
                Err(_) => break,
            }
        }

        // Boxed: the search engine's indexing future is large.
        let written = Box::pin(write(&indexing, &lease, batch)).await;
        drop(permit);
        let failed = written.is_err();
        if events.send(Event::Written(written)).is_err() || failed {
            return;
        }
        if next.is_none() {
            next = queued.recv().await;
        }
    }
}

/// What a run has read that its cursor has not yet moved past.
#[derive(Default)]
struct Unpassed {
    /// In the order read.
    chunks: VecDeque<Chunk>,
    /// Which chunk of the run the first of them is.
    first: usize,
    /// Rows to park once the cursor moves past them, each with its sequence.
    failed: Vec<(i64, FailedIndexRecord)>,
    /// Whether the reader may still read a chunk.
    reading: bool,
}

impl Unpassed {
    /// Takes in what the reader or a lane did, and returns how many rows it
    /// says the search engine indexed.
    fn take_in(&mut self, event: Event) -> Result<usize, Unacknowledged> {
        match event {
            Event::Read { chunk, undecoded } => {
                self.chunks.push_back(chunk);
                self.failed.extend(
                    undecoded
                        .into_iter()
                        .map(|row| (row.sequence, undecoded_record(row))),
                );
                Ok(0)
            }
            Event::Written(written) => {
                let written = written.map_err(Unacknowledged::WriteFailed)?;
                for (chunk, rows) in written.rows {
                    self.chunks[chunk - self.first].unwritten -= rows;
                }
                self.failed.extend(written.failed);
                Ok(written.succeeded)
            }
            Event::ReadingStopped => {
                self.reading = false;
                Ok(0)
            }
        }
    }

    /// How many chunks, from the first, have every row written.
    fn written(&self) -> usize {
        self.chunks
            .iter()
            .take_while(|chunk| chunk.unwritten == 0)
            .count()
    }

    /// Forgets the first `chunks` chunks, which the cursor has moved past,
    /// and returns how many rows and bytes they held.
    fn pass(&mut self, chunks: usize) -> (usize, u64) {
        self.first += chunks;
        self.chunks
            .drain(..chunks)
            .fold((0, 0), |(rows, bytes), chunk| {
                (rows + chunk.rows, bytes + chunk.bytes)
            })
    }
}

/// What the reader or a lane did next, or `None` once every task of the run
/// has ended and all they did is taken in. Fails once a task has panicked.
///
/// A task that panics tells nothing of the rows it held, so the cursor never
/// moves past them. The reader may be waiting for exactly that (see
/// [`InFlight`]): the run would then last, with its lease and its slot, for
/// as long as the worker.
async fn next_event(
    tasks: &mut JoinSet<()>,
    happened: &mut mpsc::UnboundedReceiver<Event>,
) -> Result<Option<Event>, JoinError> {
    loop {
        tokio::select! {
            biased;
            Some(ended) = tasks.join_next() => ended?,
            event = happened.recv() => {
                if event.is_some() {
                    return Ok(event);
                }
                // Every task has dropped its sender, as each does when it
                // ends: none is waited for long.
                while let Some(ended) = tasks.join_next().await {
                    ended?;
                }
                return Ok(None);
            }
        }
    }
}

/// A task of the run panicked, or was cancelled as the runtime shut down,
/// which is logged. The run fails as one whose write failed: the task may
/// have been writing.
fn task_panicked(lease: &Lease, ended: &JoinError) -> Unacknowledged {
    tracing::error!(
        "A task indexing tenant '{}' project '{}' did not run to its end: '{:?}'",
        lease.tenant,
        lease.project.as_ref(),
        ended
    );
    Unacknowledged::WriteFailed(IndexingWorkerError::Fatal)
}

/// Indexes the leased cursor until its reader stops (see [`read`]), and
/// ends the lease. `acknowledged` counts the rows the cursor has moved
/// past, a failure or not.
///
/// The cursor moves to a chunk's last row, in the statement that parks the
/// rows up to there that did not decode or that the search engine failed
/// on, once every row of the chunk and of the chunks before it is written,
/// and only if the lease still holds it. One statement is in flight at a
/// time and moves the cursor past everything written meanwhile. The bytes
/// of the chunks it passes are the reader's to read again.
///
/// A failed write, a task of the run that panicked, or a cursor that could
/// not be moved, ends the run at once: the search index may still be
/// writing, so the lease is not given back.
pub(super) async fn run<Engine: SearchEngine + 'static>(
    indexing: &Arc<Indexing<Engine>>,
    lease: &Lease,
    acknowledged: &AtomicUsize,
) -> Result<(), Unacknowledged> {
    let started = Instant::now();
    let (events, mut happened) = mpsc::unbounded_channel();
    let in_flight = Arc::new(InFlight::default());

    // Aborted when this returns or is dropped, which is how a run stops
    // where it stands.
    let mut tasks = JoinSet::new();
    // A lane queues a share of as many chunks as there are lanes: about the
    // rows of one write.
    let lanes = indexing.limits.lanes.max(1);
    let lanes = (0..lanes)
        .map(|_| {
            let (lane_queue, queued) = mpsc::channel(lanes.min(Semaphore::MAX_PERMITS));
            tasks.spawn(lane(
                indexing.clone(),
                lease.clone(),
                queued,
                events.clone(),
            ));
            lane_queue
        })
        .collect();
    tasks.spawn(read(
        indexing.clone(),
        lease.clone(),
        lanes,
        events,
        in_flight.clone(),
    ));

    let mut read = Unpassed {
        reading: true,
        ..Unpassed::default()
    };
    while let Some(event) = next_event(&mut tasks, &mut happened)
        .await
        .map_err(|ended| task_panicked(lease, &ended))?
    {
        // Everything that happened while the cursor last moved, at once.
        let (mut next, mut indexed) = (Some(event), 0);
        while let Some(event) = next.take() {
            indexed += read.take_in(event)?;
            next = happened.try_recv().ok();
        }
        if indexed > 0 {
            *(TOTAL_INDEXED.lock().await) += indexed;
        }

        // Every row the run will read is written: it ends with this move of
        // the cursor, or here if there is none to make.
        let written = read.written();
        let ends = !read.reading && written == read.chunks.len();
        let Some(position) = written.checked_sub(1).map(|last| read.chunks[last].upper) else {
            if ends {
                break;
            }
            continue;
        };
        let failures: Vec<FailedIndexRecord> = read
            .failed
            .extract_if(.., |(sequence, _)| *sequence <= position)
            .map(|(_, record)| record)
            .collect();

        // The run's last move of the cursor ends its lease as well. The
        // statement decides from here whether the lease still holds: a
        // renewal that raced it would report a lease it has just ended as
        // lost.
        let moved = if ends {
            indexing.held_leases.forget(lease.epoch);
            indexing
                .holder
                .acknowledge(&indexing.repo, lease, position, &failures)
                .await
        } else {
            indexing
                .holder
                .advance(&indexing.repo, lease, position, &failures)
                .await
        };
        if !moved.map_err(Unacknowledged::write_failed)? {
            return Err(Unacknowledged::LeaseLost);
        }
        log_parked(lease, &failures);

        let (rows, bytes) = read.pass(written);
        acknowledged.fetch_add(rows, Ordering::Relaxed);
        in_flight.free(bytes);
        tracing::trace!(
            "Indexed {} resources for tenant '{}' project '{}', {:.2?} into its run (up to sequence {})",
            rows,
            lease.tenant,
            lease.project.as_ref(),
            started.elapsed(),
            position
        );
        if ends {
            return Ok(());
        }
    }

    // Nothing is left to acknowledge, or every task of the run has ended. A
    // chunk still here has rows that no lane wrote, which no lane ends
    // without saying: the cursor stays below them all the same.
    if !read.chunks.is_empty() {
        return Err(Unacknowledged::WriteFailed(IndexingWorkerError::Fatal));
    }
    indexing.held_leases.forget(lease.epoch);
    release(indexing, lease).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// The wait for the next event ends when a task panics, though another
    /// task, which never ends, still holds the events open.
    #[tokio::test]
    async fn a_task_that_panics_ends_the_wait_for_the_next_event() {
        let (events, mut happened) = mpsc::unbounded_channel::<Event>();
        let mut tasks = JoinSet::new();
        tasks.spawn(async move {
            let _events = events;
            std::future::pending::<()>().await;
        });
        tasks.spawn(async { panic!("a lane panics") });

        let next = tokio::time::timeout(
            Duration::from_secs(20),
            next_event(&mut tasks, &mut happened),
        );
        let next = next.await.expect("the wait ended");
        assert!(next.is_err_and(|ended| ended.is_panic()));
    }

    /// Tasks that end are passed over: what they sent is returned in order,
    /// and then that there is no more.
    #[tokio::test]
    async fn events_are_returned_until_every_task_has_ended() {
        let (events, mut happened) = mpsc::unbounded_channel();
        let mut tasks = JoinSet::new();
        for _ in 0..3 {
            let events = events.clone();
            tasks.spawn(async move {
                let _ = events.send(Event::ReadingStopped);
            });
        }
        drop(events);

        for _ in 0..3 {
            let next = next_event(&mut tasks, &mut happened).await;
            assert!(matches!(next, Ok(Some(Event::ReadingStopped))));
        }
        assert!(matches!(
            next_event(&mut tasks, &mut happened).await,
            Ok(None)
        ));
        assert!(tasks.is_empty());
    }

    /// A task that panics after its last event is not taken to have ended
    /// as the others did: the panic is found before the events run out.
    #[tokio::test]
    async fn a_panic_is_found_before_the_events_run_out() {
        let (events, mut happened) = mpsc::unbounded_channel();
        let mut tasks = JoinSet::new();
        tasks.spawn(async move {
            let _ = events.send(Event::ReadingStopped);
            panic!("the reader panics");
        });

        loop {
            match next_event(&mut tasks, &mut happened).await {
                Ok(Some(_)) => {}
                Ok(None) => panic!("the panic was missed"),
                Err(ended) => break assert!(ended.is_panic()),
            }
        }
    }
}
