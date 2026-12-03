//! RSS del proceso. En Windows lo lee `memory-stats` (working set).
//! En Linux, el mismo crate lee `VmRSS`.

/// Bytes residentes ahora, si el sistema los informa.
pub fn rss_bytes() -> Option<u64> {
    let stats = memory_stats::memory_stats()?;
    u64::try_from(stats.physical_mem).ok()
}
