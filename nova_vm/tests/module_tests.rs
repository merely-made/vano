// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Loading, linking and evaluating module graphs through a host with an
//! in-memory module map.

use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    fmt,
};

use nova_vm::{
    ecmascript::{
        AbstractModule, Agent, AgentOptions, ExceptionType, GcAgent, GraphLoadingStateRecord,
        HostDefined, HostHooks, InternalMethods, Job, ModuleRequest, Object, OrdinaryObject,
        PropertyDescriptor, PropertyKey, Referrer, String as JsString,
        finish_loading_imported_module, parse_module, unwrap_try,
    },
    engine::{Bindable, GcScope, Global, NoGcScope},
};

#[derive(Default)]
struct ModuleHost {
    sources: HashMap<&'static str, &'static str>,
    loaded: RefCell<HashMap<String, Global<AbstractModule<'static>>>>,
    /// Modules whose specifier starts with "compiled" have a module source
    /// object with this prototype.
    module_source_prototype: RefCell<Option<Global<Object<'static>>>>,
    module_sources: RefCell<Vec<Global<Object<'static>>>>,
    jobs: RefCell<VecDeque<Job>>,
    requests: RefCell<Vec<String>>,
}

impl fmt::Debug for ModuleHost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ModuleHost").finish_non_exhaustive()
    }
}

impl HostHooks for ModuleHost {
    fn enqueue_generic_job(&self, job: Job) {
        self.jobs.borrow_mut().push_back(job);
    }

    fn enqueue_promise_job(&self, job: Job) {
        self.jobs.borrow_mut().push_back(job);
    }

    fn enqueue_timeout_job(&self, job: Job, _milliseconds: u64) {
        self.jobs.borrow_mut().push_back(job);
    }

    fn get_supported_import_attributes(&self) -> &[&'static str] {
        &["type"]
    }

    fn get_module_source_kind<'gc>(
        &self,
        agent: &mut Agent,
        object: Object,
        gc: NoGcScope<'gc, '_>,
    ) -> Option<JsString<'gc>> {
        let is_ours = self
            .module_sources
            .borrow()
            .iter()
            .any(|module_source| module_source.get(agent, gc) == object);
        is_ours.then(|| JsString::from_static_str(agent, "Compiled", gc))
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
        let attributes: String = module_request
            .attributes(agent)
            .iter()
            .map(|attribute| {
                format!(
                    ";{}={}",
                    attribute.key().to_string_lossy(agent),
                    attribute.value().to_string_lossy(agent)
                )
            })
            .collect();
        self.requests
            .borrow_mut()
            .push(format!("{specifier}{attributes}"));
        let known = self
            .loaded
            .borrow()
            .get(&specifier)
            .map(|module| module.get(agent, gc));
        let result = match (known, self.sources.get(specifier.as_str())) {
            (Some(module), _) => Ok(module),
            (None, None) => Err(agent.throw_exception(
                ExceptionType::Error,
                format!("no module {specifier}"),
                gc,
            )),
            (None, Some(source)) => {
                let source = JsString::from_static_str(agent, source, gc);
                let realm = referrer.realm(agent, gc);
                match parse_module(agent, source, realm, None, gc) {
                    Ok(module) => {
                        let module: AbstractModule<'gc> = module.into();
                        if specifier.starts_with("compiled") {
                            self.define_module_source(agent, module, gc);
                        }
                        let global = Global::new(agent, module.unbind());
                        self.loaded.borrow_mut().insert(specifier, global);
                        Ok(module)
                    }
                    Err(errors) => Err(agent.throw_exception(
                        ExceptionType::SyntaxError,
                        errors[0].to_string(),
                        gc,
                    )),
                }
            }
        };
        finish_loading_imported_module(agent, referrer, module_request, payload, result, gc);
    }
}

impl ModuleHost {
    /// Gives script the `AbstractModuleSource` constructor, and the prototype
    /// of our module source objects as `compiledPrototype`.
    fn define_module_source_prototype(&self, agent: &mut Agent, mut gc: GcScope) {
        let realm = agent.current_realm(gc.nogc());
        let constructor = realm.abstract_module_source(agent);
        let global = realm.global_object(agent);
        let key = PropertyKey::from_static_str(agent, "AbstractModuleSource", gc.nogc());
        let descriptor = PropertyDescriptor::new_prototype_method_descriptor(constructor);
        unwrap_try(global.try_define_own_property(agent, key, descriptor, None, gc.nogc()));
        let source = JsString::from_static_str(
            agent,
            "globalThis.compiledPrototype = Object.create(AbstractModuleSource.prototype)",
            gc.nogc(),
        );
        let prototype = agent
            .run_script(source.unbind(), gc.reborrow())
            .unbind()
            .expect("script should run")
            .bind(gc.nogc());
        let prototype = Object::try_from(prototype).expect("an object");
        let prototype = Global::new(agent, prototype.unbind());
        *self.module_source_prototype.borrow_mut() = Some(prototype);
    }

    fn define_module_source<'gc>(
        &self,
        agent: &mut Agent,
        module: AbstractModule<'gc>,
        gc: NoGcScope<'gc, '_>,
    ) {
        let prototype = self
            .module_source_prototype
            .borrow()
            .as_ref()
            .map(|prototype| prototype.get(agent, gc));
        let object: Object = OrdinaryObject::create_object(agent, prototype, &[])
            .expect("an object")
            .into();
        module.set_module_source(agent, object);
        let object = Global::new(agent, object.unbind());
        self.module_sources.borrow_mut().push(object);
    }
}

fn evaluate(agent: &mut Agent, source: &str, mut gc: GcScope) -> String {
    let source = JsString::from_string(agent, source.to_owned(), gc.nogc()).unbind();
    match agent.run_script(source, gc.reborrow()) {
        Ok(value) => {
            let value = value.unbind();
            value
                .string_repr(agent, gc)
                .to_string_lossy(agent)
                .into_owned()
        }
        Err(error) => {
            let error = error.unbind();
            format!(
                "threw {}",
                error.to_string(agent, gc).to_string_lossy(agent)
            )
        }
    }
}

struct Run {
    log: String,
    requests: Vec<String>,
    jobs: usize,
}

/// Runs `script` with the given modules importable and `log` writing to a
/// list, then every job. `collect` says before which jobs the garbage collector
/// runs. The first collection drops modules that were parsed before all others,
/// which moves every module that is in use.
fn run_with(
    sources: &[(&'static str, &'static str)],
    script: &str,
    collect: impl Fn(usize) -> bool,
) -> Run {
    let host: &'static ModuleHost = Box::leak(Box::new(ModuleHost {
        sources: sources.iter().copied().collect(),
        ..Default::default()
    }));
    let mut agent = GcAgent::new(AgentOptions::default(), host);
    let realm = agent.create_default_realm();
    let mut jobs = 0;
    let log = agent.run_in_realm(&realm, |agent, mut gc| {
        for _ in 0..3 {
            let source = JsString::from_static_str(agent, "import 'unused';", gc.nogc());
            let realm = agent.current_realm(gc.nogc());
            parse_module(agent, source, realm, None, gc.nogc()).expect("module should parse");
        }
        evaluate(
            agent,
            "globalThis.lines = []; globalThis.log = line => { lines.push(String(line)); };",
            gc.reborrow(),
        );
        host.define_module_source_prototype(agent, gc.reborrow());
        let result = evaluate(agent, script, gc.reborrow());
        assert!(!result.starts_with("threw"), "{result}");
        loop {
            let Some(job) = host.jobs.borrow_mut().pop_front() else {
                break;
            };
            if collect(jobs) {
                agent.gc(gc.reborrow());
            }
            jobs += 1;
            if let Err(error) = job.run(agent, gc.reborrow()) {
                let error = error.unbind();
                let error = error.to_string(agent, gc.reborrow()).unbind();
                panic!("job threw {}", error.to_string_lossy(agent));
            }
        }
        evaluate(agent, "lines.join(' ')", gc)
    });
    let requests = host.requests.borrow().clone();
    host.loaded.borrow_mut().clear();
    host.module_sources.borrow_mut().clear();
    host.module_source_prototype.borrow_mut().take();
    agent.remove_realm(realm);
    Run {
        log,
        requests,
        jobs,
    }
}

/// Runs without a collection, then with one before every job, then once for
/// each job with a collection only there. All of them must log the same.
fn run(sources: &[(&'static str, &'static str)], script: &str) -> String {
    let Run { log, jobs, .. } = run_with(sources, script, |_| false);
    let collected = run_with(sources, script, |_| true).log;
    assert_eq!(log, collected, "collections before every job");
    for at in 0..jobs {
        let collected = run_with(sources, script, |job| job == at).log;
        assert_eq!(log, collected, "a collection before job {at}");
    }
    log
}

#[test]
fn import_attributes_reach_the_host_with_their_values() {
    let Run { log, requests, .. } = run_with(
        &[
            ("a", "export default 1;"),
            ("b", "import 'a' with { type: 'json' }; export default 2;"),
        ],
        "import('a', { with: { type: 'css' } }).then(ns => log(ns.default));
         import('b').then(ns => log(ns.default));",
        |_| false,
    );
    assert_eq!(log, "1 2");
    assert_eq!(requests, ["a;type=css", "b", "a;type=json"]);
}

#[test]
fn unsupported_attributes_of_a_static_import_are_a_syntax_error() {
    let Run { log, requests, .. } = run_with(
        &[
            ("entry", "import 'a' with { kind: 'x' }; log('ran');"),
            ("a", "log('a');"),
        ],
        "import('entry').then(() => log('loaded'), error => log(error.name));",
        |_| false,
    );
    assert_eq!(log, "SyntaxError");
    assert_eq!(requests, ["entry"]);
}

#[test]
fn a_loaded_request_is_not_asked_for_again() {
    let Run { log, requests, .. } = run_with(
        &[
            ("entry", "import 'a'; import 'missing'; log('ran');"),
            ("a", "log('a');"),
        ],
        "import('entry').catch(error => {
             log(error.message);
             return import('entry');
         }).catch(error => log(error.message));",
        |_| false,
    );
    assert_eq!(log, "no module missing no module missing");
    assert_eq!(
        requests,
        ["entry", "a", "missing", "entry", "missing"],
        "a was loaded the first time"
    );
}

#[test]
fn an_importer_waits_for_the_root_of_an_asynchronous_cycle() {
    let log = run(
        &[
            ("entry", "import 'a'; import 'c'; log('entry');"),
            (
                "a",
                "import 'b'; log('a-start'); await null; await null; log('a-end');",
            ),
            ("b", "import 'a'; await null; log('b');"),
            ("c", "import 'b'; log('c');"),
        ],
        "import('entry').then(() => log('done'));",
    );
    assert_eq!(log, "b a-start a-end c entry done");
}

#[test]
fn a_link_error_leaves_the_whole_cycle_unlinked() {
    let log = run(
        &[
            ("a", "import 'b'; import { missing } from 'c'; log('a');"),
            ("b", "import 'a'; log('b');"),
            ("c", "log('c');"),
        ],
        "import('a').catch(error => {
             log(error.name);
             return import('b');
         }).then(() => log('linked'), error => log(error.name));",
    );
    assert_eq!(log, "SyntaxError SyntaxError");
}

#[test]
fn a_failed_graph_rejects_each_of_its_modules() {
    let log = run(
        &[
            ("entry", "import 'a'; log('entry');"),
            ("a", "import 'b'; log('a');"),
            ("b", "import 'a'; throw new Error('b failed');"),
        ],
        "const report = error => log(error.message);
         import('entry').catch(report)
             .then(() => import('b')).catch(report)
             .then(() => import('a')).catch(report)
             .then(() => import('entry')).catch(report);",
    );
    assert_eq!(log, "b failed b failed b failed b failed");
}

#[test]
fn a_dependency_can_settle_after_its_importer_failed() {
    let log = run(
        &[
            ("entry", "import 'slow'; import 'broken'; log('entry');"),
            (
                "slow",
                "log('slow-start'); for (let i = 0; i < 4; i++) await null; log('slow-end');",
            ),
            ("broken", "throw new Error('broken');"),
        ],
        "import('entry').catch(error => log(error.message));
         import('slow').then(() => log('slow-loaded'));",
    );
    assert_eq!(log, "slow-start broken slow-end slow-loaded");
}

#[test]
fn an_asynchronous_failure_rejects_dependencies_before_importers() {
    let log = run(
        &[
            ("b", "import 'a'; log('b');"),
            ("a", "await null; throw new Error('a failed');"),
        ],
        "import('b').catch(() => log('b-rejected'));
         import('a').catch(() => log('a-rejected'));",
    );
    assert_eq!(log, "a-rejected b-rejected");
}

#[test]
fn modules_can_run_in_another_order_than_they_were_linked_in() {
    let log = run(
        &[
            ("entry", "import 'broken'; import 'a'; log('entry');"),
            ("broken", "throw new Error('broken');"),
            (
                "a",
                "import { value } from 'b';
                 try { value; } catch (error) { log(error.name); }
                 export const read = () => value;",
            ),
            (
                "b",
                "import { read } from 'a';
                 export const value = 'b-value';
                 log(read());",
            ),
        ],
        "import('entry').catch(error => {
             log(error.message);
             return import('b');
         }).then(() => log('done'));",
    );
    assert_eq!(log, "broken ReferenceError b-value done");
}

#[test]
fn import_bindings_survive_the_collection_of_other_requests() {
    let log = run(
        &[
            ("x", "export default 'x';"),
            (
                "entry",
                "import first from 'x';
                 import { default as second } from 'y';
                 export { default as third } from 'z';
                 export * from 'star';
                 log(first + second);
                 await import('x');
                 await null;",
            ),
            ("y", "await null; export default 'y';"),
            ("z", "export default 'z';"),
            ("star", "export const star = 'star';"),
        ],
        "import('x');
         import('x');
         import('x');
         import('entry').then(ns => log([ns.third, ns.star, Object.keys(ns)]));",
    );
    assert_eq!(log, "xy z,star,star,third");
}

#[test]
fn a_link_error_names_the_module_and_the_export() {
    let modules = [
        ("missing", "import { gone } from 'a';"),
        ("reexport", "export { gone as here } from 'a';"),
        ("twice", "import { same } from 'both';"),
        ("both", "export * from 'a'; export * from 'b';"),
        ("a", "export const same = 1;"),
        ("b", "export const same = 2;"),
    ];
    for (entry, expected) in [
        (
            "missing",
            "The requested module 'a' does not provide an export named 'gone'",
        ),
        (
            "reexport",
            "The requested module 'a' does not provide an export named 'gone'",
        ),
        (
            "twice",
            "The requested module 'both' has more than one export named 'same'",
        ),
    ] {
        let script = format!("import('{entry}').catch(error => log(error));");
        assert_eq!(run(&modules, &script), format!("SyntaxError: {expected}"));
    }
}

#[test]
fn requested_modules_run_in_source_order_and_are_asked_for_once() {
    let Run { log, requests, .. } = run_with(
        &[
            (
                "entry",
                "export * from 'a';
                 import 'b';
                 export { c } from 'c';
                 import * as a from 'a';
                 import 'd' with { type: 'x' };
                 export {} from 'd';
                 log('entry');",
            ),
            ("a", "log('a');"),
            ("b", "log('b');"),
            ("c", "log('c'); export const c = 1;"),
            ("d", "log('d');"),
        ],
        "import('entry');",
        |_| false,
    );
    assert_eq!(log, "a b c d entry");
    assert_eq!(requests, ["entry", "a", "b", "c", "d;type=x", "d"]);
}

#[test]
fn an_unnamed_default_function_exists_before_its_module_runs() {
    let log = run(
        &[
            (
                "plain",
                "log(f.name + f());
                 import f from 'plain';
                 import * as self from 'plain';
                 export default function () { return 1; }
                 log(f === self.default);",
            ),
            (
                "generator",
                "log(f.name + f().next().value);
                 import f from 'generator';
                 export default function* () { yield 2; }",
            ),
            (
                "class",
                "try { f; } catch (error) { log(error.name); }
                 import f from 'class';
                 export default class {}
                 log(f.name);",
            ),
        ],
        "import('plain').then(() => import('generator')).then(() => import('class'));",
    );
    assert_eq!(log, "default1 true default2 ReferenceError default");
}

#[test]
fn export_names_can_look_like_numbers() {
    let log = run(
        &[(
            "a",
            "let a = 'a', b = 'b';
             export { a as '0', b as '01', a as '10', b as '2', a as '-1', b as '-01' };",
        )],
        "import('a').then(ns => {
             log(Object.keys(ns));
             log([ns[0], ns['01'], ns[10], ns[2], ns[-1], ns['-01'], ns[1]]);
             log([0 in ns, 1 in ns, '01' in ns, Reflect.has(ns, -1)]);
             log([Reflect.deleteProperty(ns, 0), Reflect.deleteProperty(ns, 1)]);
             log(Object.getOwnPropertyDescriptor(ns, '2').value);
         });",
    );
    assert_eq!(
        log,
        "-01,-1,0,01,10,2 a,b,a,b,a,b, true,false,true,true false,true b"
    );
}

#[test]
fn export_names_are_sorted_by_code_unit() {
    let log = run(
        &[(
            "a",
            "const a = 1; export { a as '\u{ff5e}', a as '\u{10000}', a as 'z' };",
        )],
        "import('a').then(ns => log(Object.keys(ns).map(key => key.codePointAt(0).toString(16))));",
    );
    assert_eq!(log, "7a,10000,ff5e");
}

#[test]
fn an_import_settles_one_job_after_its_module_ran() {
    let log = run(
        &[("good", "log('good');"), ("bad", "throw new Error('bad');")],
        "const count = async () => { for (let i = 1; i < 5; i++) { await null; log(i); } };
         import('good').then(() => log('imported'));
         count().then(() => {
             import('bad').catch(error => log(error.message));
             return count();
         });",
    );
    assert_eq!(log, "good 1 2 imported 3 4 1 2 bad 3 4");
}

#[test]
fn an_exported_then_is_called() {
    let log = run(
        &[
            (
                "thenable",
                "export function then(resolve) { resolve('from then'); }",
            ),
            ("value", "export const then = 1;"),
            (
                "throws",
                "export const then = (resolve, reject) => { throw 'thrown'; };",
            ),
        ],
        "const show = value => log(typeof value === 'string' ? value : value.then);
         import('thenable').then(show)
             .then(() => import('value')).then(show)
             .then(() => import('throws')).catch(show);",
    );
    assert_eq!(log, "from then 1 thrown");
}

#[test]
fn a_source_import_gives_the_module_source_object() {
    let log = run(
        &[
            (
                "entry",
                "import source a from 'compiled-a';
                 import source from from 'compiled-a';
                 import source b from 'compiled-b';
                 log([a === from, a === b, typeof b]);
                 log(Object.getPrototypeOf(a) === compiledPrototype);
                 try { a = 1; } catch (error) { log(error.name); }
                 export { a };",
            ),
            ("compiled-a", "log('a ran');"),
            ("compiled-b", "log('b ran');"),
        ],
        "import('entry')
             .then(ns => import.source('compiled-a').then(a => log(a === ns.a)))
             .then(() => import.source('missing'))
             .catch(error => log(error.message));",
    );
    assert_eq!(
        log,
        "true,false,object true TypeError true no module missing"
    );
}

#[test]
fn a_source_import_can_be_exported_again() {
    let log = run(
        &[
            (
                "entry",
                "import { source as named, star } from 'middle';
                 import * as ns from 'middle';
                 import source direct from 'compiled';
                 log([named === direct, star === direct]);
                 log([ns.source === direct, ns.star === direct]);
                 log(Object.keys(ns));
                 log(Object.getOwnPropertyDescriptor(ns, 'star').value === direct);",
            ),
            (
                "middle",
                "import source source from 'compiled'; export { source }; export * from 'star';",
            ),
            (
                "star",
                "import source star from 'compiled'; export { star };",
            ),
            ("compiled", "log('ran');"),
        ],
        "import('entry').catch(log);",
    );
    assert_eq!(log, "true,true true,true source,star true");
}

#[test]
fn star_exports_of_one_module_source_are_not_ambiguous() {
    let modules = [
        ("same", "export * from 'a'; export * from 'b';"),
        ("different", "export * from 'a'; export * from 'c';"),
        ("a", "import source x from 'compiled'; export { x };"),
        ("b", "import source x from 'compiled'; export { x };"),
        ("c", "import * as x from 'compiled'; export { x };"),
        ("compiled", ""),
        ("good", "import { x } from 'same'; log(typeof x);"),
        ("bad", "import { x } from 'different'; log(typeof x);"),
    ];
    let log = run(
        &modules,
        "import('good').then(() => import('bad')).catch(error => log(error.message));
         import('different').then(ns => log(Object.keys(ns).length));",
    );
    assert_eq!(
        log,
        "object 0 The requested module 'different' has more than one export named 'x'"
    );
}

#[test]
fn a_module_without_a_source_cannot_be_imported_for_it() {
    let log = run(
        &[
            ("entry", "import source a from 'a'; log('ran');"),
            ("reexport", "import source a from 'a'; export { a };"),
            ("through", "import { a } from 'reexport'; log('ran');"),
            ("a", "log('a');"),
        ],
        "const report = error => log(error);
         import('entry').catch(report)
             .then(() => import('through')).catch(report)
             .then(() => import.source('a')).catch(report)
             .then(() => import('a'));",
    );
    let error = "SyntaxError: The requested module 'a' cannot be imported as a module source";
    assert_eq!(log, format!("{error} {error} {error} a"));
}

#[test]
fn a_module_imported_for_its_source_is_not_linked_or_run() {
    let modules = [
        (
            "entry",
            "import source a from 'compiled'; log(typeof a); export { a };",
        ),
        (
            "compiled",
            "import 'missing'; import { nope } from 'entry'; log('ran');",
        ),
    ];
    let script = "import('entry')
             .then(() => import.source('compiled')).then(a => log(typeof a))
             .then(() => import('compiled')).catch(error => log(error.message));";
    let expected = "object object no module missing";
    assert_eq!(run(&modules, script), expected);
    let Run { log, requests, .. } = run_with(&modules, script, |_| false);
    assert_eq!(log, expected);
    assert_eq!(
        requests,
        ["entry", "compiled", "compiled", "compiled", "missing"]
    );
}

#[test]
fn one_module_can_be_imported_for_its_source_and_run() {
    let modules = [
        (
            "entry",
            "import source a from 'compiled';
             import { value } from 'compiled';
             log(typeof a + value);",
        ),
        (
            "reverse",
            "import { value } from 'compiled-reverse';
             import source a from 'compiled-reverse';
             log(typeof a + value);",
        ),
        (
            "compiled",
            "import { b } from 'b'; log('ran'); export const value = b;",
        ),
        (
            "compiled-reverse",
            "import { b } from 'b'; log('ran'); export const value = b + 1;",
        ),
        ("b", "export const b = 1;"),
    ];
    let script = "import('entry').then(() => import('reverse'));";
    let expected = "ran object1 ran object2";
    assert_eq!(run(&modules, script), expected);
    let Run { log, requests, .. } = run_with(&modules, script, |_| false);
    assert_eq!(log, expected);
    assert_eq!(
        requests,
        ["entry", "compiled", "b", "reverse", "compiled-reverse", "b"]
    );
}

#[test]
fn a_source_import_with_a_then_property_is_called() {
    let log = run(
        &[("compiled", "")],
        "let then;
         Object.defineProperty(compiledPrototype, 'then', {
             get() { log('get'); return then(); }
         });
         const show = value => log(typeof value);
         then = () => undefined;
         import.source('compiled').then(show)
             .then(() => {
                 then = () => resolve => resolve('from then');
                 return import.source('compiled').then(log);
             }).then(() => {
                 then = () => { throw 'thrown'; };
                 return import.source('compiled').catch(log);
             });
         log('sync');",
    );
    assert_eq!(log, "sync get object get from then get thrown");
}

#[test]
fn an_import_with_a_then_getter_on_all_objects_settles() {
    let log = run(
        &[
            ("a", "export {};"),
            ("compiled", "import 'a'; export const x = 1;"),
        ],
        "let count = 0;
         Object.defineProperty(Object.prototype, 'then', {
             configurable: true,
             get() { count++; return undefined; }
         });
         import('compiled').then(ns => {
             log(ns.x);
             return import.source('compiled');
         }).then(source => {
             log(typeof source);
             delete Object.prototype.then;
             log(count > 0);
         });",
    );
    assert_eq!(log, "1 object true");
}

#[test]
fn module_source_objects_have_an_abstract_class() {
    let log = run(
        &[("compiled", "")],
        "const { prototype } = AbstractModuleSource;
         const show = Object.prototype.toString;
         import.source('compiled').then(source => {
             log(show.call(source));
             log(show.call(prototype));
             log(show.call(Object.create(source)));
             const { get, set } = Object.getOwnPropertyDescriptor(prototype, Symbol.toStringTag);
             log([get.call(source), get.call(1), get.call({}), get.name, set]);
             log(source.constructor === AbstractModuleSource);
             for (const make of [
                 () => new AbstractModuleSource(),
                 () => AbstractModuleSource(),
                 () => new (class extends AbstractModuleSource {})(),
             ]) {
                 try { make(); } catch (error) { log(error.name); }
             }
         });",
    );
    assert_eq!(
        log,
        "[object Compiled] [object Object] [object Object] \
         Compiled,,,get [Symbol.toStringTag], true TypeError TypeError TypeError"
    );
}

#[test]
fn a_module_can_wait_in_a_for_await_or_a_pattern_only() {
    let log = run(
        &[
            (
                "loop",
                "for await (const x of [Promise.resolve(1), 2]) log(x); log('loop');",
            ),
            (
                "nested",
                "{ if (true) for await (const x of [3]) log(x); } log('nested');",
            ),
            (
                "key",
                "let x; ({ [await 'a']: x } = { a: 4 }); log(x); log('key');",
            ),
            (
                "rest",
                "const x = {}; ({ ...x[await 'a'] } = { b: 5 }); log(x.a.b); log('rest');",
            ),
            (
                "element",
                "const [...{ length = 0, x = await 6 }] = []; log(x); log('element');",
            ),
        ],
        "(async () => {
             for (const name of ['loop', 'nested', 'key', 'rest', 'element']) {
                 await import(name);
                 log('loaded');
             }
         })().catch(error => log(error));",
    );
    assert_eq!(
        log,
        "1 2 loop loaded 3 nested loaded 4 key loaded 5 rest loaded 6 element loaded"
    );
}

#[test]
fn the_value_of_the_last_statement_of_a_module_is_not_used() {
    assert_eq!(
        run(
            &[
                (
                    "waited",
                    "await 0; ({ then() { log('then of waited'); } });",
                ),
                (
                    "asynchronous",
                    "if (false) await 0; ({ then() { log('then of asynchronous'); } });",
                ),
                (
                    "importer",
                    "import 'waited'; import 'asynchronous'; log('ran');"
                ),
            ],
            "import('importer').then(() => log('loaded'));",
        ),
        "ran loaded"
    );
}

#[test]
fn a_module_disposes_of_its_values_before_its_importer_runs() {
    let log = run(
        &[
            (
                "resources",
                "export function resource(name, error) {
                     const dispose = () => { log('-' + name); if (error) throw error; };
                     return {
                         name,
                         [Symbol.dispose]: dispose,
                         async [Symbol.asyncDispose]() { await 0; dispose(); },
                     };
                 }",
            ),
            (
                "asynchronous",
                "import { resource } from 'resources';
                 await using a = resource('a');
                 using b = resource('b');
                 export { a, b };
                 log('asynchronous');",
            ),
            (
                "synchronous",
                "import { resource } from 'resources';
                 using c = resource('c');
                 export { c };
                 log('synchronous');",
            ),
            (
                "importer",
                "import { a, b } from 'asynchronous';
                 import { c } from 'synchronous';
                 log(a.name + b.name + c.name);",
            ),
            (
                "failing",
                "import { resource } from 'resources';
                 using d = resource('d', 'first');
                 await using e = resource('e', 'second');
                 throw 'third';",
            ),
            ("exported", "export using f = null;"),
        ],
        "import('importer')
             .then(() => import('failing'))
             .catch(({ error, suppressed }) => log([error, suppressed.error, suppressed.suppressed]))
             .then(() => import('exported'))
             .catch(error => log(error.name));",
    );
    assert_eq!(
        log,
        "asynchronous -b synchronous -c -a abc -e -d first,second,third SyntaxError"
    );
}
