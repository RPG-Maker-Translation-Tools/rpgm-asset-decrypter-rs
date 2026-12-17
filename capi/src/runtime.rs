/// Handles a panic without returning.
pub type RpgmasdPanicFn = Option<unsafe extern "C" fn() -> !>;

#[cfg(not(feature = "std"))]
static mut PANIC_FN: RpgmasdPanicFn = None;

/// Replaces the panic handler without `std`. Pass `NULL` to restore the default. Ignored with `std`.
///
/// # Safety
/// Without `std`, synchronize changes with all library calls and other handler changes.
/// Registered handlers must remain valid for the life of the process and never return, unwind
/// or reenter the library.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rpgmasd_set_panic_handler(handler: RpgmasdPanicFn) {
    #[cfg(not(feature = "std"))]
    // SAFETY: The caller excludes concurrent handler reads and writes.
    unsafe {
        PANIC_FN = handler;
    }
    #[cfg(feature = "std")]
    let _ = handler;
}

#[cfg(not(feature = "std"))]
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    // SAFETY: The caller synchronizes handler changes with library use.
    if let Some(handler) = unsafe { PANIC_FN } {
        unsafe { handler() }
    }

    #[cfg(target_os = "none")]
    loop {
        core::hint::spin_loop();
    }
    #[cfg(not(target_os = "none"))]
    {
        unsafe extern "C" {
            fn abort() -> !;
        }
        // SAFETY: C abort has no preconditions.
        unsafe { abort() }
    }
}
