// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ArrayBuffers over bytes that belong to the host.

use std::ptr::NonNull;

use nova_vm::{
    ecmascript::{AgentOptions, ArrayBuffer, DefaultHostHooks, DetachKey, GcAgent},
    engine::Bindable,
};

#[test]
fn an_empty_buffer_keeps_an_aligned_address() {
    let mut agent = GcAgent::new(AgentOptions::default(), &DefaultHostHooks);
    let realm = agent.create_default_realm();
    let mut bytes = [0u64; 2];
    let start = NonNull::from(&mut bytes).cast::<u8>();
    agent.run_in_realm(&realm, |agent, gc| {
        let gc = gc.into_nogc();
        let second = unsafe { start.add(8) };
        let unaligned = unsafe { start.add(1) };
        for ptr in [start, second] {
            // SAFETY: nothing reads or writes an empty buffer's bytes.
            let buffer = unsafe {
                ArrayBuffer::new_over_foreign_resizable(agent, ptr, 0, 16, DetachKey {}, gc)
            }
            .expect("the address is aligned")
            .bind(gc);
            assert_eq!(buffer.as_slice(agent).as_ptr(), ptr.as_ptr());
            // SAFETY: as above.
            assert!(unsafe { buffer.repoint_foreign(agent, second, 0) });
            assert_eq!(buffer.as_slice(agent).as_ptr(), second.as_ptr());
            // SAFETY: as above.
            assert!(unsafe { buffer.repoint_foreign(agent, unaligned, 0) });
            let slice = buffer.as_slice(agent);
            assert!(slice.is_empty() && slice.as_ptr().align_offset(8) == 0);
        }
        // SAFETY: refused before anything uses the bytes.
        let refused =
            unsafe { ArrayBuffer::new_over_foreign(agent, unaligned, 1, DetachKey {}, gc) };
        assert!(refused.is_none());
    });
}
