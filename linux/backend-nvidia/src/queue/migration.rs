//! Coordinate a guest ring change with the queue's doorbells and GPU fence.
use super::*;

impl<R: Rm> NvidiaBackend<R> {
    /// Let the guest prepare work on the new ring before the move retires.
    /// A second move must wait until the old control block is reusable.
    pub(super) fn settle_move(
        &mut self,
        host: &dyn HostServices,
        queue_id: u32,
        now: Instant,
    ) -> Result<(), WorkStart> {
        let Some(queue) = self.queues.get_mut(&queue_id) else { return Ok(()) };
        let Some(pending) = queue.pending_move else { return Ok(()) };
        // A wait in the core may hold the move. The guest can still prepare work on
        // the destination. Its doorbells are ordered behind the move on this queue.
        if queue.channel.channel().is_some_and(Channel::has_separate_destination) {
            return Ok(());
        }
        let fail = |queue: &mut LiveQueue, why: String| {
            log::warn!("queue {queue_id:#x} gives up its move to ring {:#x}: {why}", pending.ring_address);
            queue.pending_move = None;
            Err(WorkStart::QueueFailed)
        };
        let seen = match host.fence_value(pending.fence) {
            Ok(seen) => seen,
            Err(error) => return fail(queue, format!("its fence can't be read: {error}")),
        };
        if seen < pending.reached {
            if now.saturating_duration_since(pending.registered) > MOVE_TIMEOUT {
                return fail(queue, format!("its fence is at {seen:#x} and not {:#x}", pending.reached));
            }
            if matches!(&queue.channel, QueueChannel::Ring { ring_address, .. } if *ring_address == pending.ring_address)
            {
                return Ok(());
            }
            return Err(WorkStart::Busy);
        }
        queue.pending_move = None;
        let QueueChannel::Ring { channel, ring_address } = &mut queue.channel else { return Ok(()) };
        channel.follow_ring(&mut self.device, pending.ring_entries);
        // An independent destination may already have received later work.
        if *ring_address != pending.ring_address {
            *ring_address = pending.ring_address;
            queue.position = Some(FIRST_POSITION_ON_NEW_RING);
        }
        log::info!(
            "a channel moved to ring {:#x} of {:#x} entries",
            pending.ring_address,
            pending.ring_entries
        );
        Ok(())
    }

    /// The submission that names a new ring. The guest's driver asked for the ring and got a handle,
    /// which this submission carries, and put a method naming the handle at the end of its commands.
    /// The entries are still on the old ring, so they run as usual, and the GPU makes the move when
    /// it reaches the method. The new ring's first entry holds the commands that followed it.
    pub(super) fn begin_ring_move(
        &mut self,
        work: &Work<'_>,
        ring_address: u64,
        entries: u32,
        end: u32,
    ) -> Result<(), WorkStart> {
        let stop = |why: &str| {
            log::warn!("queue {:#x} moved to ring {ring_address:#x} and stops: {why}", work.queue);
            WorkStart::QueueFailed
        };
        let named = word(work.private, MOVE_HANDLE);
        let RingMove { handle, entries: ring_entries } =
            (self.ring_moves.take(work.space, ring_address, named))
                .ok_or_else(|| stop("no ring was asked for there under that handle"))?;
        let queue = self.queues.get_mut(&work.queue).ok_or(WorkStart::Finished)?;
        let QueueChannel::Ring { channel, .. } = &mut queue.channel else {
            return Err(WorkStart::Finished);
        };
        if let Err(error) = channel.register_move(&mut self.device, handle, ring_address, ring_entries) {
            return Err(stop(&format!("the move can't be registered: {error}")));
        }
        queue.pending_move = Some(PendingMove {
            ring_address,
            ring_entries,
            fence: work.fence,
            reached: work.fence_value,
            registered: Instant::now(),
        });
        // Only the final source doorbell is published on the old control
        // block. Leave every pending entry in the old ring untouched.
        log::info!(
            "queue {:#x} moves to ring {ring_address:#x} of {ring_entries:#x} entries after {entries} entries ending at {end:#x}",
            work.queue
        );
        Ok(())
    }
}
