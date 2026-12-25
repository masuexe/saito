//! The battle's content scripts (see docs/design/scripting.md and
//! docs/design/content-model-v2.md): the Luau runtime loaded from the
//! content's scripts ([`Content::scripts`]), and dispatch from the engine to
//! the functions the content implements ([`Content::defs`]: object kinds'
//! updates, actions' updates, hooks). The engine keeps a content kind's
//! declared state in the object (`Vars::Content`) and an action's in the
//! attack state (`ActionVars::Content`), and serves the scripts' calls
//! through [`CoreApi`] (`core_api`).
//!
//! The runtime is not part of a battle: a battle is plain data (`Send`,
//! snapshotted by cloning). Each thread keeps runtimes in a cache keyed by
//! the content's hash, which the battle's setup carries
//! (`RoundSetup::content`); every runtime made from the same content
//! behaves the same, so which one runs a tick doesn't matter.
//! [`with_runtime`] runs code on a runtime of the caller's choosing (one
//! loaded with particular options, a fresh one).

mod core_api;

use std::cell::RefCell;
use std::rc::Rc;

use saito_content_api::{
    ActionHandle, BindPlan, ContentError, ContentHost, CoreApi, FnId, HookCall, KindHandle, Manifest, SpawnAt,
    Value,
};

use crate::battle::Battle;
use crate::content::{Content, ContentHash};
use crate::kinds::{self, Vars};
use crate::object::{ObjectRef, Vec3};

pub use saito_luau::Options;

/// A loaded content runtime: shared, immutable code (cloning shares it).
#[derive(Clone, Default)]
pub struct Behaviors {
    loaded: Option<Rc<Loaded>>,
}

struct Loaded {
    host: Box<dyn ContentHost>,
}

impl std::fmt::Debug for Behaviors {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("Behaviors").field("runtime", &self.runtime()).finish()
    }
}

thread_local! {
    /// This thread's runtimes, by content (most recently used last).
    static CACHE: RefCell<Vec<(ContentHash, Behaviors)>> = const { RefCell::new(Vec::new()) };
    /// Runtimes callers chose ([`with_runtime`]), innermost last.
    static CHOSEN: RefCell<Vec<Behaviors>> = const { RefCell::new(Vec::new()) };
    /// Runtimes this thread loaded for its cache ([`Behaviors::loads`]).
    static LOADS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// A content runtime prepared on another thread, ready to install into the receiving thread's
/// [`Behaviors`] cache without blocking it.
pub struct PreparedRuntime {
    hash: ContentHash,
    host: Option<saito_luau::PreparedLuau>,
}

impl std::fmt::Debug for PreparedRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("PreparedRuntime")
            .field("hash", &self.hash)
            .field("has_scripts", &self.host.is_some())
            .finish()
    }
}

/// Runtimes a thread keeps (large enough to hold every playable title plus alternate replay
/// revisions without background prewarming evicting the active game).
const CACHED: usize = 16;

/// What the runtime binds for `content`.
fn plan(content: &Content) -> BindPlan {
    use saito_content_api::Registry;
    let d = &content.defs;
    // The entries that are no definition (the engine's own, registration by
    // number's): scripts reach them as stand-ins.
    let defined: std::collections::HashSet<(Registry, &str)> =
        d.definitions.defs.iter().map(|x| (x.registry, x.key.as_str())).collect();
    let mut entries = Vec::new();
    let mut add = |registry: Registry, keys: &mut dyn Iterator<Item = &String>| {
        for (i, key) in keys.enumerate() {
            if !defined.contains(&(registry, key.as_str())) {
                entries.push((registry, i as u16, key.clone()));
            }
        }
    };
    add(Registry::Kind, &mut d.kinds.iter().map(|k| &k.key));
    add(Registry::Action, &mut d.actions.iter().map(|a| &a.key));
    add(Registry::Weapon, &mut d.weapons.iter().map(|w| &w.key));
    BindPlan {
        functions: d.functions.clone(),
        schemas: d.schemas.iter().map(|s| s.schema.clone()).collect(),
        definitions: d.definitions.clone(),
        handles: d.handles.clone(),
        entries,
        assets: content.assets.clone(),
    }
}

impl Behaviors {
    /// No scripts.
    pub fn none() -> Behaviors {
        Behaviors { loaded: None }
    }

    /// The content's scripts, loaded once per thread and content (a VM is
    /// a per-thread cache: every VM made from the same content behaves the
    /// same, and none holds battle state).
    pub fn for_content(content: &Content) -> Result<Behaviors, ContentError> {
        Behaviors::cached(content.hash(), content)
    }

    /// How many runtimes this thread has loaded for its cache so far: one
    /// the first time a battle of some content is made or stepped on it
    /// (the content's whole script load, the slowest thing a battle's
    /// start can wait for), none after while the thread keeps it. A host
    /// that loads the runtime before a match ([`Behaviors::for_content`] on
    /// the thread that will step the battle) sees the count stay where it
    /// was through the match.
    pub fn loads() -> u64 {
        LOADS.with(|n| n.get())
    }

    /// Whether this thread keeps a runtime of the content of this hash
    /// already (a round's setup carries it, `RoundSetup::content`;
    /// `Content::hash` walks the whole content for it): a battle of it made
    /// or stepped here loads none.
    pub fn is_loaded(content: ContentHash) -> bool {
        CACHE.with(|c| c.borrow().iter().any(|(h, _)| *h == content))
    }

    /// The same, for content whose hash the caller has (a battle's setup
    /// carries it).
    fn cached(hash: ContentHash, content: &Content) -> Result<Behaviors, ContentError> {
        let hit = CACHE.with(|c| {
            let mut c = c.borrow_mut();
            if let Some((h, b)) = c.last()
                && *h == hash
            {
                return Some(b.clone());
            }
            let i = c.iter().position(|(h, _)| *h == hash)?;
            let entry = c.remove(i);
            let b = entry.1.clone();
            c.push(entry);
            Some(b)
        });
        if let Some(b) = hit {
            return Ok(b);
        }
        let b = Behaviors::load(content, Options::default())?;
        LOADS.with(|n| n.set(n.get() + 1));
        CACHE.with(|c| {
            let mut c = c.borrow_mut();
            if c.len() == CACHED {
                c.remove(0);
            }
            c.push((hash, b.clone()));
        });
        Ok(b)
    }

    /// Load the content's scripts afresh, with runtime options (native
    /// code, a garbage collection after every call...).
    pub fn load(content: &Content, options: Options) -> Result<Behaviors, ContentError> {
        if !content.defs.defined {
            return Err(ContentError::new("the content isn't defined (Content::define)"));
        }
        if content.defs.functions.is_empty() && content.defs.definitions.is_empty() {
            return Ok(Behaviors::none());
        }
        let host = saito_luau::LuauContent::load(&content.scripts.pack(), &plan(content), options)?;
        Ok(Behaviors { loaded: Some(Rc::new(Loaded { host: Box::new(host) })) })
    }

    /// Build a standalone runtime with default battle options on any thread so it can be moved
    /// to the thread that runs battles and installed via [`Behaviors::install`] without blocking
    /// that thread. Custom runtime options stay scoped to [`with_runtime`] and never enter the
    /// thread-local default cache.
    pub fn prepare(content: &Content) -> Result<PreparedRuntime, ContentError> {
        if !content.defs.defined {
            return Err(ContentError::new("the content isn't defined (Content::define)"));
        }
        let hash = content.hash();
        if content.defs.functions.is_empty() && content.defs.definitions.is_empty() {
            return Ok(PreparedRuntime { hash, host: None });
        }
        let host = saito_luau::PreparedLuau::load(&content.scripts.pack(), &plan(content), Options::default())?;
        Ok(PreparedRuntime { hash, host: Some(host) })
    }

    /// Install a runtime built off-thread by [`Behaviors::prepare`] into this thread's cache.
    /// Returns `true` when installed, or `false` if this thread already cached it.
    pub fn install(prepared: PreparedRuntime) -> bool {
        let PreparedRuntime { hash, host } = prepared;
        let already = CACHE.with(|c| {
            let mut c = c.borrow_mut();
            let Some(i) = c.iter().position(|(h, _)| *h == hash) else {
                return false;
            };
            let entry = c.remove(i);
            c.push(entry);
            true
        });
        if already {
            return false;
        }
        let b = match host {
            Some(host) => Behaviors { loaded: Some(Rc::new(Loaded { host: Box::new(host.into_inner()) })) },
            None => Behaviors::none(),
        };
        LOADS.with(|n| n.set(n.get() + 1));
        CACHE.with(|c| {
            let mut c = c.borrow_mut();
            if c.len() == CACHED {
                c.remove(0);
            }
            c.push((hash, b));
        });
        true
    }

    /// Which runtime runs the content ("none" without scripts).
    pub fn runtime(&self) -> &str {
        self.loaded.as_ref().map_or("none", |l| l.host.runtime())
    }

    pub fn manifest(&self) -> Option<&Manifest> {
        self.loaded.as_ref().map(|l| l.host.manifest())
    }
}

/// Run `f` with `runtime` running the content of the battles it steps (for
/// runtimes loaded with particular options, or to show a fresh VM changes
/// nothing). The runtime must be of the battles' content.
pub fn with_runtime<R>(runtime: &Behaviors, f: impl FnOnce() -> R) -> R {
    struct Pop;
    impl Drop for Pop {
        fn drop(&mut self) {
            CHOSEN.with(|c| c.borrow_mut().pop());
        }
    }
    CHOSEN.with(|c| c.borrow_mut().push(runtime.clone()));
    let _pop = Pop;
    f()
}

/// The runtime running `b`'s content on this thread.
fn loaded(b: &Battle) -> Rc<Loaded> {
    // A runtime the caller chose runs whatever it was loaded from (tests
    // run edited scripts on a battle this way).
    if let Some(chosen) = CHOSEN.with(|c| c.borrow().last().cloned()) {
        return chosen.loaded.expect("content kinds, actions and hooks come from loaded scripts");
    }
    Behaviors::cached(b.setup.content, &b.content)
        .unwrap_or_else(|e| panic!("{e}"))
        .loaded
        .expect("content kinds, actions and hooks come from loaded scripts")
}

/// Stop the battle on a content error, the same way on every machine.
fn content_error(runtime: &str, what: impl std::fmt::Display, r: impl std::fmt::Debug, e: ContentError) -> ! {
    panic!("{runtime} content error in {what} ({r:?}): {e}")
}

/// The engine's calls into Luau, counted and timed by what is called
/// (feature `luau-profile`; docs/design/rules-in-luau.md §6.5): what
/// decides the content's share of a tick is how many calls it makes.
#[cfg(feature = "luau-profile")]
pub mod profile {
    use std::cell::RefCell;
    use std::time::{Duration, Instant};

    /// What was called.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    pub enum Called {
        /// A kind's update.
        Object,
        /// An action's update.
        Action,
        /// A hook: a weapon's setup, a chip's use, a role's, the rules'.
        Hook,
    }

    /// Calls and the time they took, by what was called.
    #[derive(Clone, Debug, Default)]
    pub struct Profile {
        pub calls: std::collections::BTreeMap<Called, (u64, Duration)>,
    }

    thread_local! {
        static PROFILE: RefCell<Profile> = RefCell::new(Profile::default());
    }

    /// Times one call until dropped.
    pub(crate) struct Timer(Called, Instant);

    impl Timer {
        pub(crate) fn start(c: Called) -> Timer {
            Timer(c, Instant::now())
        }
    }

    impl Drop for Timer {
        fn drop(&mut self) {
            let t = self.1.elapsed();
            PROFILE.with(|p| {
                let mut p = p.borrow_mut();
                let e = p.calls.entry(self.0).or_default();
                e.0 += 1;
                e.1 += t;
            });
        }
    }

    /// This thread's profile since the last take, and start over.
    pub fn take() -> Profile {
        PROFILE.with(|p| std::mem::take(&mut *p.borrow_mut()))
    }
}

/// Run content object kind `kind` (its update, `f`) for `r`.
pub(crate) fn run_object(b: &mut Battle, kind: KindHandle, f: FnId, r: ObjectRef) {
    #[cfg(feature = "luau-profile")]
    let _t = profile::Timer::start(profile::Called::Object);
    let l = loaded(b);
    if let Err(e) = l.host.update_object(b as &mut dyn CoreApi, f, r) {
        let key = b.content.defs.kind(kind).key.clone();
        let source = &b.content.defs.functions[f.0 as usize];
        content_error(l.host.runtime(), format!("kind {key} ({source})"), r, e);
    }
}

/// Run content action `action` for the navi `r`.
pub(crate) fn run_action(b: &mut Battle, action: ActionHandle, r: ObjectRef) {
    #[cfg(feature = "luau-profile")]
    let _t = profile::Timer::start(profile::Called::Action);
    let l = loaded(b);
    let a = b.content.defs.action(action);
    let (f, state) = (a.update, a.schema);
    // An action of the rules' (its `actions`) reaches
    // their state of the navi's side, if the side plays by them.
    let side = b.objects.get(r).alliance;
    let rules = (b.content.defs.is_rules_action(action) && b.has_rules(side)).then_some(side);
    if let Err(e) = l.host.update_action(b as &mut dyn CoreApi, f, r, state, rules) {
        let key = b.content.defs.action(action).key.clone();
        let source = &b.content.defs.functions[f.0 as usize];
        content_error(l.host.runtime(), format!("action {key} ({source})"), r, e);
    }
}

/// What module `module` returned as the content loaded, as plain data
/// (`Battle::module_data`).
pub(crate) fn module_data(b: &Battle, module: &str) -> Option<Result<saito_content_api::Data, String>> {
    loaded(b).host.module_data(module).map(|r| r.map_err(|e| format!("{module}.luau: {e}")))
}

/// For tools: what module `module` of `content` (by its name,
/// `exe6:rules/builds`) returned as it loaded, as plain data, a function in
/// it left out; nothing is called, and no battle is needed (the content's
/// runtime on this thread is asked). None: no module of that name, or the
/// content has no scripts.
pub fn content_module_data(content: &Content, module: &str) -> Option<Result<saito_content_api::Data, String>> {
    let runtime = match Behaviors::for_content(content) {
        Ok(b) => b,
        Err(e) => return Some(Err(e.to_string())),
    };
    let loaded = runtime.loaded?;
    loaded.host.module_data(module).map(|r| r.map_err(|e| format!("{module}.luau: {e}")))
}

/// Call the content function `f` for a hook.
pub(crate) fn call_hook(b: &mut Battle, f: FnId, call: HookCall) -> Value {
    #[cfg(feature = "luau-profile")]
    let _t = profile::Timer::start(profile::Called::Hook);
    let l = loaded(b);
    match l.host.call_hook(b as &mut dyn CoreApi, f, call) {
        Ok(v) => v,
        Err(e) => {
            let source = b.content.defs.functions[f.0 as usize].clone();
            content_error(l.host.runtime(), source, call, e)
        }
    }
}

/// Spawn the content object kind `key`, its state zeroed: how tests and
/// tools spawn a kind content defines. None if the pool is full; panics if
/// no kind has the key.
pub fn spawn_kind(b: &mut Battle, key: &str, pos: Vec3) -> Option<ObjectRef> {
    let kind = b.content.defs.kind_by_key(key).unwrap_or_else(|| panic!("no object kind is named {key:?}"));
    kinds::spawn(b, kind, SpawnAt::AfterCurrent, pos, [0; 4])
}

/// Set an enum state field of a content object by variant name.
pub fn set_state_variant(b: &mut Battle, r: ObjectRef, name: &str, variant: &str) {
    let content = b.content.clone();
    let Vars::Content(id) = b.objects.get(r).vars else {
        panic!("{r:?} is not a content object");
    };
    let schema = content.defs.schema(id);
    let i = schema.index_of(name).unwrap_or_else(|| panic!("content state has no field `{name}`"));
    let saito_content_api::FieldType::Enum(names) = &schema.field(i).ty else {
        panic!("content state field `{name}` is not an enum");
    };
    let v = names.iter().position(|n| n == variant).unwrap_or_else(|| panic!("`{name}` has no variant `{variant}`"));
    set_state_field(b, r, name, Value::Int(v as i64));
}

/// Set a state field of a content object by name: how engine code that
/// spawns a content kind passes it arguments.
/// Whether `r` is an active content object whose state has a field `name`.
pub fn has_state_field(b: &Battle, r: ObjectRef, name: &str) -> bool {
    if b.objects.get(r).flags & crate::object::flags::ACTIVE == 0 {
        return false;
    }
    let Vars::Content(id) = b.objects.get(r).vars else { return false };
    b.content.defs.schema(id).index_of(name).is_some()
}

pub fn set_state_field(b: &mut Battle, r: ObjectRef, name: &str, v: Value) {
    let content = b.content.clone();
    let Some(mut state) = b.objects.state_mut(r) else {
        panic!("{r:?} is not a content object");
    };
    let schema = content.defs.schema(state.id());
    let i = schema.index_of(name).unwrap_or_else(|| panic!("content state has no field `{name}`"));
    state.set(schema, i, v).unwrap_or_else(|e| panic!("field `{name}`: {e}"));
}

#[cfg(test)]
mod tests;
