//! Snapshot of transport counters for the owner and Monitor.
#[derive(Clone, Copy, Debug, Default)]
pub struct TransportSnapshot {
    pub datagrams: usize,
    pub bytes: usize,
    pub reliable_bytes: usize,
    pub max_peer_reliable_bytes: usize,
    pub pending_requests: usize,
}
