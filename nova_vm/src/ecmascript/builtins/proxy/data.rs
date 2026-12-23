// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::types::Object,
    engine::bindable_handle,
    heap::{CompactionLists, HeapMarkAndSweep, WorkQueues},
};

#[derive(Debug, Clone)]
pub(crate) enum ProxyHeapData<'a> {
    /// Proxy has not been revoked.
    NonRevoked {
        /// [[ProxyTarget]]
        proxy_target: Object<'a>,
        /// [[ProxyHandler]]
        proxy_handler: Object<'a>,
        /// Whether [[Call]] was installed when this proxy was created.
        callable: bool,
        /// Whether [[Construct]] was installed when this proxy was created.
        constructor: bool,
        /// Whether the host installed [[IsHTMLDDA]] on this proxy.
        is_html_dda: bool,
    },
    /// Proxy has been revoked: its [[ProxyTarget]] and [[ProxyHandler]] are
    /// null, but it keeps the internal methods it was created with.
    Revoked {
        /// Whether [[Call]] was installed when this proxy was created.
        callable: bool,
        /// Whether [[Construct]] was installed when this proxy was created.
        constructor: bool,
    },
}

bindable_handle!(ProxyHeapData);

impl HeapMarkAndSweep for ProxyHeapData<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self::NonRevoked {
            proxy_target,
            proxy_handler,
            ..
        } = self
        else {
            return;
        };
        proxy_target.mark_values(queues);
        proxy_handler.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self::NonRevoked {
            proxy_target,
            proxy_handler,
            ..
        } = self
        else {
            return;
        };
        proxy_target.sweep_values(compactions);
        proxy_handler.sweep_values(compactions);
    }
}
