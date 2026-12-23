// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A host that parses a whole module graph before it links it, and answers
//! `import()` calls after they were made.

use std::{
    any::Any,
    cell::RefCell,
    collections::{HashMap, VecDeque},
    fmt,
    rc::Rc,
};

use nova_vm::{
    ecmascript::{
        AbstractModule, Agent, AgentOptions, ArgumentsList, Behaviour, BindingName,
        BuiltinFunctionArgs, ExceptionType, GcAgent, GraphLoadingStateRecord, HostDefined,
        HostHooks, InternalMethods, Job, JsError, JsResult, ModuleRequest, Promise,
        PropertyDescriptor, PropertyKey, Referrer, ResolvedBinding, String as JsString, Value,
        create_builtin_function, finish_loading_imported_module, parse_module, unwrap_try,
    },
    engine::{Bindable, GcScope, Global, NoGcScope},
};

/// An `import()` call that has no answer yet.
struct OpenImport {
    specifier: String,
    referrer: Global<Referrer<'static>>,
    request: Global<ModuleRequest<'static>>,
    promise: Global<Promise<'static>>,
}

#[derive(Default)]
struct GraphHost {
    modules: RefCell<HashMap<String, Global<AbstractModule<'static>>>>,
    imports: RefCell<Vec<OpenImport>>,
    /// What the next answer throws if there is no module.
    failure: RefCell<Option<Global<Value<'static>>>>,
    jobs: RefCell<VecDeque<Job>>,
}

impl fmt::Debug for GraphHost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GraphHost").finish_non_exhaustive()
    }
}

impl HostHooks for GraphHost {
    fn enqueue_generic_job(&self, job: Job) {
        self.jobs.borrow_mut().push_back(job);
    }

    fn enqueue_promise_job(&self, job: Job) {
        self.jobs.borrow_mut().push_back(job);
    }

    fn enqueue_timeout_job(&self, job: Job, _milliseconds: u64) {
        self.jobs.borrow_mut().push_back(job);
    }

    fn get_host_data(&self) -> &dyn Any {
        self
    }

    fn load_imported_module<'gc>(
        &self,
        agent: &mut Agent,
        referrer: Referrer<'gc>,
        module_request: ModuleRequest<'gc>,
        _host_defined: Option<HostDefined>,
        payload: &mut GraphLoadingStateRecord<'gc>,
        gc: NoGcScope<'gc, '_>,
    ) {
        let specifier = module_request
            .specifier(agent)
            .to_string_lossy(agent)
            .into_owned();
        if let Some(promise) = payload.import_call_promise() {
            let import = OpenImport {
                specifier,
                referrer: Global::new(agent, referrer.unbind()),
                request: Global::new(agent, module_request.unbind()),
                promise: Global::new(agent, promise.unbind()),
            };
            self.imports.borrow_mut().push(import);
            return;
        }
        // The request is one of the referrer's, and we have parsed them all.
        let name = referrer.host_defined(agent).unwrap();
        let referring_module = self.module(agent, name.downcast_ref::<String>().unwrap(), gc);
        assert!(
            referring_module
                .requested_modules(agent)
                .contains(&module_request)
        );
        let module = self.module(agent, &specifier, gc);
        finish_loading_imported_module(agent, referrer, module_request, payload, Ok(module), gc);
    }
}

impl GraphHost {
    fn module<'gc>(
        &self,
        agent: &Agent,
        name: &str,
        gc: NoGcScope<'gc, '_>,
    ) -> AbstractModule<'gc> {
        self.modules.borrow()[name].get(agent, gc)
    }

    /// Parses the module and everything it requests, then asks the engine to
    /// load it.
    fn load(&self, agent: &mut Agent, name: &str, sources: &[(&str, &str)], gc: NoGcScope) {
        self.parse(agent, name, sources, gc);
        let promise = self
            .module(agent, name, gc)
            .load_requested_modules(agent, None, gc);
        assert!(matches!(promise.try_get_result(agent, gc), Some(Ok(_))));
    }

    fn parse(&self, agent: &mut Agent, name: &str, sources: &[(&str, &str)], gc: NoGcScope) {
        if self.modules.borrow().contains_key(name) {
            return;
        }
        let (_, source) = sources.iter().find(|(n, _)| *n == name).unwrap();
        let source = JsString::from_string(agent, source.to_string(), gc);
        let realm = agent.current_realm(gc);
        let host_defined: HostDefined = Rc::new(name.to_owned());
        let module = parse_module(agent, source, realm, Some(host_defined), gc);
        let module = AbstractModule::from(module.expect("module should parse"));
        let global = Global::new(agent, module.unbind());
        self.modules.borrow_mut().insert(name.to_owned(), global);
        let requested: Vec<String> = module
            .requested_modules(agent)
            .iter()
            .map(|request| request.specifier(agent).to_string_lossy(agent).into_owned())
            .collect();
        for name in requested {
            self.parse(agent, &name, sources, gc);
        }
    }

    fn run_jobs(&self, agent: &mut Agent, mut gc: GcScope) {
        loop {
            let Some(job) = self.jobs.borrow_mut().pop_front() else {
                break;
            };
            assert!(job.run(agent, gc.reborrow()).is_ok());
        }
    }

    /// Answers the open `import()` call for this specifier with the module, or
    /// with an error if there is none.
    fn answer(&self, agent: &mut Agent, specifier: &str, gc: NoGcScope) {
        let mut imports = self.imports.borrow_mut();
        let index = imports.iter().position(|i| i.specifier == specifier);
        let import = imports.remove(index.expect("an open import"));
        let known = self.modules.borrow().contains_key(specifier);
        let result = if known {
            Ok(self.module(agent, specifier, gc))
        } else if let Some(failure) = self.failure.borrow_mut().take() {
            Err(JsError::new(failure.take(agent).bind(gc)))
        } else {
            let message = format!("no module {specifier}");
            Err(agent.throw_exception(ExceptionType::Error, message, gc))
        };
        let promise = import.promise.take(agent).bind(gc);
        finish_loading_imported_module(
            agent,
            import.referrer.take(agent).bind(gc),
            import.request.take(agent).bind(gc),
            &mut GraphLoadingStateRecord::for_import_call(promise),
            result,
            gc,
        );
    }
}

fn evaluate(agent: &mut Agent, source: &str, mut gc: GcScope) -> String {
    let source = JsString::from_string(agent, source.to_owned(), gc.nogc()).unbind();
    let result = agent.run_script(source, gc.reborrow()).unbind();
    describe(agent, result, gc)
}

fn describe(agent: &mut Agent, result: JsResult<Value>, gc: GcScope) -> String {
    let (prefix, value) = match result.unbind() {
        Ok(value) => ("", value),
        Err(error) => ("threw ", error.value()),
    };
    let value = value.string_repr(agent, gc);
    format!("{prefix}{}", value.to_string_lossy(agent))
}

fn with_host(f: impl FnOnce(&GraphHost, &mut Agent, GcScope)) {
    let host: &'static GraphHost = Box::leak(Box::default());
    let mut agent = GcAgent::new(AgentOptions::default(), host);
    let realm = agent.create_default_realm();
    agent.run_in_realm(&realm, |agent, mut gc| {
        evaluate(
            agent,
            "globalThis.lines = []; globalThis.log = line => { lines.push(String(line)); };",
            gc.reborrow(),
        );
        f(host, agent, gc);
    });
    host.modules.borrow_mut().clear();
    agent.remove_realm(realm);
}

#[test]
fn an_import_call_can_be_answered_later() {
    let modules = [
        ("unused", "import 'also unused';"),
        ("also unused", ""),
        ("a", "import { b } from 'b'; export default 'a' + b;"),
        ("b", "export const b = 'b';"),
    ];
    with_host(|host, agent, mut gc| {
        // The garbage collector moves everything that comes after these.
        host.load(agent, "unused", &modules, gc.nogc());
        host.load(agent, "a", &modules, gc.nogc());
        evaluate(
            agent,
            "const show = ns => log(ns.default);
             const report = error => log(error.message);
             import('a').then(show, report);
             import('missing').then(show, report);
             log('sync');",
            gc.reborrow(),
        );
        for name in ["unused", "also unused"] {
            host.modules.borrow_mut().remove(name).unwrap().take(agent);
        }
        agent.gc(gc.reborrow());
        host.run_jobs(agent, gc.reborrow());
        assert_eq!(evaluate(agent, "lines.join()", gc.reborrow()), "sync");

        host.answer(agent, "missing", gc.nogc());
        host.run_jobs(agent, gc.reborrow());
        agent.gc(gc.reborrow());
        host.answer(agent, "a", gc.nogc());
        agent.gc(gc.reborrow());
        host.run_jobs(agent, gc.reborrow());
        assert_eq!(
            evaluate(agent, "lines.join()", gc.reborrow()),
            "sync,no module missing,ab"
        );
        assert!(host.imports.borrow().is_empty());
    });
}

#[test]
fn a_host_can_throw_a_value_that_it_kept() {
    with_host(|host, agent, mut gc| {
        evaluate(
            agent,
            "globalThis.kept = {}; import('missing').catch(error => log(error === kept));",
            gc.reborrow(),
        );
        let source = JsString::from_static_str(agent, "kept", gc.nogc()).unbind();
        let kept = agent.run_script(source, gc.reborrow()).unwrap().unbind();
        *host.failure.borrow_mut() = Some(Global::new(agent, kept));
        agent.gc(gc.reborrow());
        host.answer(agent, "missing", gc.nogc());
        host.run_jobs(agent, gc.reborrow());
        assert_eq!(evaluate(agent, "lines.join()", gc.reborrow()), "true");
    });
}

#[test]
fn a_host_can_link_and_run_a_module() {
    let modules = [
        (
            "entry",
            "import { b as local } from 'b';
             import * as ns from 'b';
             export { local as again, ns };
             export * from 'b';
             export * from 'c';
             export let own = 'own';
             log('entry');",
        ),
        (
            "b",
            "export let b = 1; export const same = 1; log('b'); await null;",
        ),
        (
            "c",
            "export const same = 2; log('c'); throw new Error('c');",
        ),
        ("broken", "import { none } from 'b';"),
    ];
    with_host(|host, agent, mut gc| {
        host.load(agent, "entry", &modules, gc.nogc());
        host.load(agent, "broken", &modules, gc.nogc());

        let gc_scope = gc.nogc();
        let entry = host.module(agent, "entry", gc_scope);
        let mut names: Vec<String> = entry
            .exported_names(agent, gc_scope)
            .into_iter()
            .map(|name| name.to_string_lossy(agent).into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["again", "b", "ns", "own", "same"]);
        let b = host.module(agent, "b", gc_scope);
        let mut resolve = |name: &'static str| {
            let name = JsString::from_static_str(agent, name, gc_scope);
            entry.resolve_exported_name(agent, name, gc_scope)
        };
        assert!(resolve("none").is_none());
        assert!(matches!(resolve("same"), Some(ResolvedBinding::Ambiguous)));
        let resolved = ["again", "b", "ns", "own"].map(|name| match resolve(name) {
            Some(ResolvedBinding::Resolved {
                module,
                binding_name,
            }) => (module, binding_name),
            _ => panic!("{name} should resolve"),
        });
        let resolved = resolved.map(|(module, binding_name)| {
            let name = match binding_name {
                BindingName::Name(name) => name.to_string_lossy(agent).into_owned(),
                BindingName::Namespace => "namespace".to_owned(),
                BindingName::Source => "source".to_owned(),
            };
            (module == b, name)
        });
        assert_eq!(
            resolved.each_ref().map(|(is_b, name)| (*is_b, &**name)),
            [
                (true, "b"),
                (true, "b"),
                (true, "namespace"),
                (false, "own")
            ]
        );

        let broken = host.module(agent, "broken", gc.nogc()).unbind();
        let result = broken.link(agent, gc.nogc()).map(|()| Value::Undefined);
        let result = result.unbind();
        assert_eq!(
            describe(agent, result, gc.reborrow()),
            "threw SyntaxError: The requested module 'b' does not provide an export named 'none'"
        );

        let entry = host.module(agent, "entry", gc.nogc()).unbind();
        assert!(entry.link(agent, gc.nogc()).is_ok());
        let first = entry.evaluate(agent, gc.reborrow()).unbind();
        let first = Global::new(agent, first);
        host.run_jobs(agent, gc.reborrow());
        let entry = host.module(agent, "entry", gc.nogc()).unbind();
        let second = entry.evaluate(agent, gc.reborrow()).unbind();
        for promise in [first.take(agent), second] {
            let result = promise.try_get_result(agent, gc.nogc());
            let result = result.expect("a settled promise").unbind();
            assert_eq!(describe(agent, result, gc.reborrow()), "threw Error: c");
        }
        assert_eq!(evaluate(agent, "lines.join()", gc.reborrow()), "b,c");
    });
}

/// Links "running" and "late", and returns the namespace of "running".
fn link<'gc>(
    agent: &mut Agent,
    _: Value,
    _: ArgumentsList,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let gc = gc.into_nogc();
    let host: &GraphHost = agent.get_host_data().downcast_ref().unwrap();
    let modules = ["running", "late"].map(|name| host.module(agent, name, gc));
    for module in modules {
        module.link(agent, gc)?;
    }
    Ok(modules[0].module_namespace(agent, gc).into())
}

#[test]
fn a_host_can_link_to_a_module_that_is_running() {
    let modules = [
        (
            "running",
            "export let early = 'early';
             const ns = link();
             log(ns.early);
             try { ns.later; } catch (error) { log(error.name); }
             export let later = 'later';",
        ),
        (
            "late",
            "import { early, later } from 'running'; log(early + later);",
        ),
    ];
    with_host(|host, agent, mut gc| {
        let function = create_builtin_function(
            agent,
            Behaviour::Regular(link),
            BuiltinFunctionArgs::new(0, "link"),
            gc.nogc(),
        );
        let global = agent.current_realm(gc.nogc()).global_object(agent);
        let key = PropertyKey::from_static_str(agent, "link", gc.nogc());
        let descriptor = PropertyDescriptor::new_prototype_method_descriptor(function);
        unwrap_try(global.try_define_own_property(agent, key, descriptor, None, gc.nogc()));

        host.load(agent, "late", &modules, gc.nogc());
        for name in ["running", "late"] {
            let module = host.module(agent, name, gc.nogc()).unbind();
            assert!(module.link(agent, gc.nogc()).is_ok());
            let promise = module.evaluate(agent, gc.reborrow()).unbind();
            let result = promise.try_get_result(agent, gc.nogc());
            assert!(matches!(result, Some(Ok(_))), "{name}");
        }
        assert_eq!(
            evaluate(agent, "lines.join()", gc.reborrow()),
            "early,ReferenceError,earlylater"
        );
    });
}

#[test]
fn a_host_can_take_the_value_of_an_export_away() {
    let modules = [
        ("host", "let e0 = 1, e1 = 2; export { e0 as x, e1 as y };"),
        (
            "entry",
            "import * as ns from 'host';
             import { x, y } from 'host';
             globalThis.read = [() => x, () => y, () => ns.x, () => ns.y];",
        ),
    ];
    with_host(|host, agent, mut gc| {
        host.load(agent, "entry", &modules, gc.nogc());
        let entry = host.module(agent, "entry", gc.nogc()).unbind();
        assert!(entry.link(agent, gc.nogc()).is_ok());
        entry.evaluate(agent, gc.reborrow());
        let show = "read.map(f => { try { return f(); } catch (error) { return error.name; } })
                        .join()";
        assert_eq!(evaluate(agent, show, gc.reborrow()), "1,2,1,2");

        let entry = host.module(agent, "host", gc.nogc());
        let name = JsString::from_static_str(agent, "x", gc.nogc());
        let Some(ResolvedBinding::Resolved {
            module,
            binding_name: BindingName::Name(name),
        }) = entry.resolve_exported_name(agent, name, gc.nogc())
        else {
            panic!("x should resolve to a binding");
        };
        assert_eq!(name.to_string_lossy(agent), "e0");
        module.uninitialize_binding(agent, name, gc.nogc());
        assert_eq!(
            evaluate(agent, show, gc.reborrow()),
            "ReferenceError,2,ReferenceError,2"
        );
    });
}

#[test]
fn a_reaction_job_keeps_the_realm_that_made_its_handler() {
    let modules = [("broken", "import { none } from 'empty';"), ("empty", "")];
    let host: &'static GraphHost = Box::leak(Box::default());
    let mut agent = GcAgent::new(AgentOptions::default(), host);
    let first = agent.create_default_realm();
    let second = agent.create_default_realm();
    agent.run_in_realm(&second, |agent, mut gc| {
        evaluate(
            agent,
            "globalThis.lines = [];
             import('broken').catch(error => lines.push(error instanceof SyntaxError));
             async function* generator() {}
             generator().return().then(
                 result => lines.push(Object.getPrototypeOf(result) === Object.prototype));",
            gc.reborrow(),
        );
        host.load(agent, "broken", &modules, gc.nogc());
        host.answer(agent, "broken", gc.nogc());
    });
    agent.gc();
    agent.run_in_realm(&first, |agent, gc| host.run_jobs(agent, gc));
    agent.run_in_realm(&second, |agent, gc| {
        assert_eq!(evaluate(agent, "lines.join()", gc), "true,true");
    });
    host.modules.borrow_mut().clear();
    agent.remove_realm(second);
    agent.remove_realm(first);
}
