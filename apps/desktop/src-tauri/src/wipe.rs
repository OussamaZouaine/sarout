//! Every heap block is zeroed as it is freed. `Zeroize` on our own types can't reach the copies
//! serde and Tauri's IPC make of a secret on its way to the window.

use std::alloc::{GlobalAlloc, Layout, System};
use std::mem::MaybeUninit;

use zeroize::Zeroize;

struct Wiping;

// `realloc` is left to the default (allocate, copy, `dealloc`): `System.realloc` could move a block
// and free the old one unwiped.
// SAFETY: every call goes to `System` with the caller's own arguments.
unsafe impl GlobalAlloc for Wiping {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract is `System`'s.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: as above.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` is a live block of `layout.size()` bytes that nothing else uses any more;
        // `MaybeUninit` because parts of it may never have been written.
        unsafe {
            std::slice::from_raw_parts_mut(ptr.cast::<MaybeUninit<u8>>(), layout.size()).zeroize();
            System.dealloc(ptr, layout);
        }
    }
}

#[global_allocator]
static ALLOCATOR: Wiping = Wiping;
