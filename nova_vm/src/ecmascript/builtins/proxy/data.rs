// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::types::{Object, OrdinaryObject},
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
        /// [[PrivateElements]], held in an object of their own. The Proxy gets
        /// them if it is what a class's parent constructor returns.
        private_elements: Option<OrdinaryObject<'a>>,
    },
    /// Proxy has been revoked: its [[ProxyTarget]] and [[ProxyHandler]] are
    /// null, but it keeps the internal methods it was created with.
    Revoked {
        /// Whether [[Call]] was installed when this proxy was created.
        callable: bool,
        /// Whether [[Construct]] was installed when this proxy was created.
        constructor: bool,
        /// [[PrivateElements]], which revoking the Proxy does not remove.
        private_elements: Option<OrdinaryObject<'a>>,
    },
}

bindable_handle!(ProxyHeapData);

impl HeapMarkAndSweep for ProxyHeapData<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        match self {
            Self::NonRevoked {
                proxy_target,
                proxy_handler,
                callable: _,
                constructor: _,
                is_html_dda: _,
                private_elements,
            } => {
                proxy_target.mark_values(queues);
                proxy_handler.mark_values(queues);
                private_elements.mark_values(queues);
            }
            Self::Revoked {
                callable: _,
                constructor: _,
                private_elements,
            } => private_elements.mark_values(queues),
        }
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        match self {
            Self::NonRevoked {
                proxy_target,
                proxy_handler,
                callable: _,
                constructor: _,
                is_html_dda: _,
                private_elements,
            } => {
                proxy_target.sweep_values(compactions);
                proxy_handler.sweep_values(compactions);
                private_elements.sweep_values(compactions);
            }
            Self::Revoked {
                callable: _,
                constructor: _,
                private_elements,
            } => private_elements.sweep_values(compactions),
        }
    }
}
