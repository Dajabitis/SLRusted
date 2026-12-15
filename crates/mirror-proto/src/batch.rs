//! `Mirror.Batcher` / `Unbatcher` and message packing.
//!
//! A batch is one transport message: an `f64` timestamp (the sender's `NetworkTime.localTime`),
//! then messages, each prefixed with its var-uint length. A message is a `u16` id
//! ([`crate::message_id`]) followed by its payload.

use crate::buffer::{NetworkReader, NetworkWriter, ReadError, ReadResult};

/// `Batcher.TimestampSize`.
pub const TIMESTAMP_SIZE: usize = 8;

/// Accumulates messages for one connection and channel into batches no larger than `threshold`
/// (unless a single message is larger).
#[derive(Debug)]
pub struct Batcher {
    threshold: usize,
    full: std::collections::VecDeque<NetworkWriter>,
    current: Option<NetworkWriter>,
    /// Reused var-uint length prefix. A new writer per message was one allocation for every
    /// `Spawn`, `EntityState` and RPC even when the batch itself already had capacity.
    header: NetworkWriter,
}

impl Batcher {
    pub fn new(threshold: usize) -> Self {
        Self {
            threshold,
            full: Default::default(),
            current: None,
            header: NetworkWriter::new(),
        }
    }

    /// `Batcher.AddMessage`.
    pub fn add_message(&mut self, message: &[u8], timestamp: f64) {
        self.header.clear();
        self.header.write_var_u64(message.len() as u64);
        let header_len = self.header.len();
        let needed = header_len + message.len();
        if let Some(current) = &self.current
            && current.len() + needed > self.threshold
        {
            self.full.push_back(self.current.take().unwrap());
        }
        let batch = self.current.get_or_insert_with(|| {
            let mut w = NetworkWriter::new();
            w.write_f64(timestamp);
            w
        });
        batch
            .write_bytes(self.header.as_bytes())
            .write_bytes(message);
    }

    /// Bytes currently retained by finished and in-progress batches. Diagnostic only; taking a
    /// batch transfers these bytes to the caller without copying.
    pub fn buffered_bytes(&self) -> usize {
        self.full.iter().map(NetworkWriter::len).sum::<usize>()
            + self.current.as_ref().map_or(0, NetworkWriter::len)
    }

    /// `Batcher.GetBatch`: the next finished batch, then the one being filled.
    pub fn take_batch(&mut self) -> Option<Vec<u8>> {
        self.full
            .pop_front()
            .or_else(|| self.current.take())
            .map(NetworkWriter::into_bytes)
    }
}

/// Splits a received batch into its timestamp and messages (`Unbatcher`).
pub fn unbatch(batch: &[u8]) -> Result<(f64, Vec<&[u8]>), ReadError> {
    if batch.len() < TIMESTAMP_SIZE {
        return Err(ReadError::EndOfStream {
            needed: TIMESTAMP_SIZE,
            remaining: batch.len(),
        });
    }
    let mut r = NetworkReader::new(batch);
    let timestamp = r.read_f64()?;
    let mut messages = Vec::new();
    while r.remaining() > 0 {
        messages.push(read_frame(&mut r)?);
    }
    Ok((timestamp, messages))
}

fn read_frame<'a>(reader: &mut NetworkReader<'a>) -> ReadResult<&'a [u8]> {
    let len = usize::try_from(reader.read_var_u64()?)
        .map_err(|_| ReadError::InvalidData("frame length does not fit usize"))?;
    reader.read_bytes(len)
}

/// Validates the complete framing of an inbound batch before exposing any of its frames.
///
/// Both passes borrow the same immutable bytes; the iterator retains only a cursor and an
/// exact count, not a frame table. Every frame consumes at least a length prefix and a u16
/// message id. Work is bounded by the bytes admitted by transport, without a new count cutoff.
pub fn validated_frames(
    batch: &[u8],
) -> ReadResult<(f64, impl ExactSizeIterator<Item = ReadResult<&[u8]>> + '_)> {
    let mut reader = NetworkReader::new(batch);
    let timestamp = reader.read_f64()?;
    let mut scan = reader.clone();
    let mut count = 0usize;
    while scan.remaining() != 0 {
        if read_frame(&mut scan)?.len() < std::mem::size_of::<u16>() {
            return Err(ReadError::InvalidData("frame is missing a message id"));
        }
        count += 1;
    }
    Ok((timestamp, (0..count).map(move |_| read_frame(&mut reader))))
}

/// `NetworkMessages.Pack`: id, then the payload.
pub fn pack(id: u16, payload: &[u8]) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u16(id).write_bytes(payload);
    w.into_bytes()
}

/// `NetworkMessages.UnpackId`: the id and the payload.
pub fn unpack(message: &[u8]) -> Result<(u16, &[u8]), ReadError> {
    let mut r = NetworkReader::new(message);
    let id = r.read_u16()?;
    Ok((id, r.rest()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reused_length_prefix_matches_every_var_uint_boundary() {
        // The prefix writer is reused between messages. A stale byte or a different boundary
        // would corrupt Unbatcher's framing, so compare the complete batch with a fresh writer.
        let lengths = [0, 1, 239, 240, 241, 2287, 2288, 67823, 67824];
        let mut batcher = Batcher::new(usize::MAX);
        let mut expected = NetworkWriter::new();
        expected.write_f64(1.5);
        for (index, len) in lengths.into_iter().enumerate() {
            let message = vec![index as u8; len];
            batcher.add_message(&message, 1.5);
            expected.write_var_u64(len as u64).write_bytes(&message);
        }
        assert_eq!(batcher.take_batch().unwrap(), expected.into_bytes());
    }

    #[test]
    fn validated_frames_borrow_the_exact_capacity_in_wire_order() {
        use crate::messages::Message;

        let mut batcher = Batcher::new(1024);
        let packed =
            [Message::Ready, Message::TimeSnapshot, Message::AddPlayer].map(|m| m.encode());
        let timestamp = 1.25_f64;
        for message in &packed {
            batcher.add_message(message, timestamp);
        }
        let batch = batcher.take_batch().unwrap();
        assert!(batcher.take_batch().is_none());

        // These ordinary messages consist of a short length prefix and the id.
        let min_frame_size = 1 + std::mem::size_of::<u16>();
        let (actual_timestamp, mut frames) = validated_frames(&batch).unwrap();
        assert_eq!(actual_timestamp.to_bits(), timestamp.to_bits());
        assert_eq!(
            frames.len(),
            (batch.len() - TIMESTAMP_SIZE) / min_frame_size
        );
        assert_eq!(frames.len(), packed.len());
        for (i, message) in packed.iter().enumerate() {
            let frame = frames.next().unwrap().unwrap();
            assert_eq!(frame, message.as_slice());
            let start = TIMESTAMP_SIZE + i * min_frame_size + 1;
            assert!(std::ptr::eq(frame, &batch[start..start + message.len()]));
            assert_eq!(frames.len(), packed.len() - i - 1);
        }
        assert!(frames.next().is_none());
    }

    #[test]
    fn batches_split_at_the_threshold() {
        let mut b = Batcher::new(8 + 2 * 11);
        for i in 0..5u8 {
            b.add_message(&[i; 10], 1.5);
        }
        let mut sizes = Vec::new();
        let mut all = Vec::new();
        while let Some(batch) = b.take_batch() {
            sizes.push(batch.len());
            let (ts, messages) = unbatch(&batch).unwrap();
            assert_eq!(ts, 1.5);
            all.extend(messages.into_iter().map(<[u8]>::to_vec));
        }
        assert_eq!(sizes, vec![30, 30, 19]);
        assert_eq!(all, (0..5u8).map(|i| vec![i; 10]).collect::<Vec<_>>());
    }
}
