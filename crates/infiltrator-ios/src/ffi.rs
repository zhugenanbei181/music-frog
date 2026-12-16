//! C-ABI FFI exports for Swift and NetworkExtension PacketTunnelProvider (IOS-040-01).

use crate::{IOS_NETWORK_EXTENSION_MAX_MEMORY_BYTES, IosMemoryBudgetSnapshot};
use std::ffi::c_char;

// Preserve the C ABI's existing negative error status. A PacketTunnel
// operation is unsupported until a real native owner is wired.
const PACKET_TUNNEL_UNSUPPORTED: i32 = -1;
const PRODUCT_VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "\0");

/// Returns the C-string version of the Infiltrator iOS core.
#[unsafe(no_mangle)]
pub extern "C" fn infiltrator_ios_version() -> *const c_char {
    PRODUCT_VERSION.as_ptr().cast()
}

/// Returns the strict 15MB physical memory ceiling enforced by iOS NetworkExtension.
#[unsafe(no_mangle)]
pub extern "C" fn infiltrator_ios_max_memory_bytes() -> usize {
    IOS_NETWORK_EXTENSION_MAX_MEMORY_BYTES
}

/// Evaluates if the current resident memory usage is safe (< 80% watermark).
/// Returns `1` if safe, `0` if approaching the 15MB ceiling.
#[unsafe(no_mangle)]
pub extern "C" fn infiltrator_ios_memory_check(current_bytes: usize) -> i32 {
    let budget = IosMemoryBudgetSnapshot::new(current_bytes);
    if budget.is_near_limit { 0 } else { 1 }
}

/// Requests a Packet Tunnel start. Returns `-1` while no native owner is wired.
///
/// A file descriptor alone is not proof of an established tunnel. This entry
/// point neither uses nor takes ownership of the caller's descriptor.
#[unsafe(no_mangle)]
pub extern "C" fn infiltrator_ios_start_packet_tunnel(_tunnel_fd: i32) -> i32 {
    PACKET_TUNNEL_UNSUPPORTED
}

/// Returns `-1` because this entry point has no Packet Tunnel owner to stop.
#[unsafe(no_mangle)]
pub extern "C" fn infiltrator_ios_stop_packet_tunnel() -> i32 {
    PACKET_TUNNEL_UNSUPPORTED
}

/// Reports no running Packet Tunnel while this entry point has no owner.
#[unsafe(no_mangle)]
pub extern "C" fn infiltrator_ios_is_tunnel_running() -> i32 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c_abi_reports_the_memory_budget() {
        assert_eq!(infiltrator_ios_max_memory_bytes(), 15 * 1024 * 1024);
        assert_eq!(infiltrator_ios_memory_check(5 * 1024 * 1024), 1);
        assert_eq!(infiltrator_ios_memory_check(14 * 1024 * 1024), 0);
    }

    #[test]
    fn c_abi_cannot_report_a_tunnel_without_a_native_owner() {
        assert_eq!(infiltrator_ios_is_tunnel_running(), 0);
        for fd in [-1, 0, 42] {
            assert_eq!(infiltrator_ios_start_packet_tunnel(fd), -1);
            assert_eq!(infiltrator_ios_is_tunnel_running(), 0);
        }
        assert_eq!(infiltrator_ios_stop_packet_tunnel(), -1);
        assert_eq!(infiltrator_ios_is_tunnel_running(), 0);
    }
}
