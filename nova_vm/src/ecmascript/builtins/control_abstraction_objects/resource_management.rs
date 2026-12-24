// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ## [27.2 Resource Management](https://tc39.es/ecma262/#sec-resource-management)

mod async_disposable_stack;
mod disposable_stack;
mod disposable_stack_objects;

pub(crate) use async_disposable_stack::*;
pub(crate) use disposable_stack::*;
pub use disposable_stack_objects::*;
