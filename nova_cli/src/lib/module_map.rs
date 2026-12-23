// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A datastructure for keeping track of the loaded modules.

use std::{
    borrow::Cow,
    cell::RefCell,
    collections::HashMap,
    ops::ControlFlow,
    path::{Path, PathBuf},
    rc::Rc,
};

use nova_vm::{
    ecmascript::{
        AbstractModule, Agent, InternalMethods, Object, OrdinaryObject, PropertyKey, Realm,
        String as JsString, TryGetResult, parse_module,
    },
    engine::{Bindable, Global, NoGcScope},
};

/// The specifier that Test262 imports a module with a source phase by.
const MODULE_SOURCE_SPECIFIER: &str = "<module source>";

pub(crate) fn specifier_target<F: FnOnce() -> Rc<PathBuf>>(
    specifier: Cow<'_, str>,
    get_referrer_path: F,
) -> PathBuf {
    if let Some(specifier) = specifier.strip_prefix("./") {
        let referrer_path = get_referrer_path();
        let parent = referrer_path
            .parent()
            .expect("Attempted to get sibling file of root");
        parent.join(specifier)
    } else if specifier.starts_with("../") {
        get_referrer_path()
            .join(&*specifier)
            .canonicalize()
            .expect("Failed to canonicalize target path")
    } else {
        match specifier {
            std::borrow::Cow::Borrowed(str) => PathBuf::from(str),
            std::borrow::Cow::Owned(string) => PathBuf::from(string),
        }
    }
}

#[derive(Default)]
pub struct ModuleMap {
    map: RefCell<HashMap<PathBuf, Global<AbstractModule<'static>>>>,
    /// The module source object of the `<module source>` module.
    module_source: RefCell<Option<Global<Object<'static>>>>,
}

impl ModuleMap {
    pub fn new() -> Self {
        Default::default()
    }

    pub fn add(&self, path: PathBuf, module: Global<AbstractModule<'static>>) {
        self.map.borrow_mut().insert(path, module);
    }

    pub fn get<'a>(
        &self,
        agent: &Agent,
        path: &PathBuf,
        gc: NoGcScope<'a, '_>,
    ) -> Option<AbstractModule<'a>> {
        self.map.borrow().get(path).map(|g| g.get(agent, gc))
    }

    /// Get the module that Test262 imports as `<module source>`: an empty
    /// module with a module source object. Returns None for other paths.
    pub fn get_or_create_module_source<'a>(
        &self,
        agent: &mut Agent,
        path: &Path,
        realm: Realm,
        gc: NoGcScope<'a, '_>,
    ) -> Option<AbstractModule<'a>> {
        if path.as_os_str() != MODULE_SOURCE_SPECIFIER {
            return None;
        }
        let module = parse_module(agent, JsString::EMPTY_STRING, realm.unbind(), None, gc)
            .expect("Failed to parse an empty module");
        let module = AbstractModule::from(module);
        let constructor = realm.abstract_module_source(agent);
        let key = PropertyKey::from_static_str(agent, "prototype", gc);
        let prototype = constructor.try_get(agent, key, constructor.into(), None, gc);
        let ControlFlow::Continue(TryGetResult::Value(prototype)) = prototype else {
            unreachable!("%AbstractModuleSource%.prototype is a data property");
        };
        let mut prototype = Object::try_from(prototype).ok();
        for _ in 0..2 {
            let object = OrdinaryObject::create_object(agent, prototype, &[])
                .expect("Failed to create a module source object");
            prototype = Some(object.into());
        }
        let module_source = prototype.unwrap();
        module.set_module_source(agent, module_source);
        *self.module_source.borrow_mut() = Some(Global::new(agent, module_source.unbind()));
        self.add(path.to_path_buf(), Global::new(agent, module.unbind()));
        Some(module)
    }

    pub fn is_module_source(&self, agent: &Agent, object: Object, gc: NoGcScope) -> bool {
        self.module_source
            .borrow()
            .as_ref()
            .is_some_and(|module_source| module_source.get(agent, gc) == object)
    }
}
