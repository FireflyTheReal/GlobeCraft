//! Memory and disk budgets sized from the device (mobile plan, Phase 1).
//!
//! The GPU's tile atlas is fixed at 128 MB by the renderer (`gpu::GPU_TILE_BUDGET_BYTES`).
//! Decoded tiles in memory take a share of the device's RAM between two bounds; the
//! disk cache is what the user chose, with a floor so the view's own tiles fit.

use globecraft_data::tiles::CacheBudgets;

const MIB: u64 = 1024 * 1024;
/// Decoded tiles take this share of the device's RAM (1/12: 333 MB on a 4 GB phone).
const DECODED_SHARE_DIVISOR: u64 = 12;
/// At least this much for decoded tiles: below it a tilted view's tiles do not fit
/// together and the frame keeps asking for the ones it just dropped.
const DECODED_MIN_BYTES: u64 = 96 * MIB;
/// At most this much, whatever the device has: the desktop's default is 256 MiB.
const DECODED_MAX_BYTES: u64 = 384 * MIB;
/// The disk cache when the host does not say (Settings on the phone can change it).
pub const DISK_DEFAULT_BYTES: u64 = 2 * 1024 * MIB;
/// The smallest disk cache the host may ask for.
const DISK_MIN_BYTES: u64 = 256 * MIB;

/// The budgets for a device with `memory_bytes` of RAM (0: unknown) and a disk cache
/// of `disk_bytes` (0: the default).
pub fn for_device(memory_bytes: u64, disk_bytes: u64) -> CacheBudgets {
    let decoded = if memory_bytes == 0 {
        DECODED_MAX_BYTES
    } else {
        (memory_bytes / DECODED_SHARE_DIVISOR).clamp(DECODED_MIN_BYTES, DECODED_MAX_BYTES)
    };
    let disk = if disk_bytes == 0 {
        DISK_DEFAULT_BYTES
    } else {
        disk_bytes.max(DISK_MIN_BYTES)
    };
    CacheBudgets {
        decoded_bytes: decoded as usize,
        disk_bytes: disk,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budgets_follow_the_devices_memory_within_bounds() {
        let gib = 1024 * MIB;
        assert_eq!(for_device(gib, 0).decoded_bytes as u64, DECODED_MIN_BYTES);
        assert_eq!(for_device(4 * gib, 0).decoded_bytes as u64, 4 * gib / 12);
        assert_eq!(
            for_device(12 * gib, 0).decoded_bytes as u64,
            DECODED_MAX_BYTES
        );
        assert_eq!(for_device(0, 0).decoded_bytes as u64, DECODED_MAX_BYTES);
        assert_eq!(for_device(0, 0).disk_bytes, DISK_DEFAULT_BYTES);
        assert_eq!(for_device(0, MIB).disk_bytes, DISK_MIN_BYTES);
        assert_eq!(for_device(0, 5 * gib).disk_bytes, 5 * gib);
    }
}
