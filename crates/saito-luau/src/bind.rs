//! The content API as Luau sees it: handles for objects, sprites,
//! collision, content state and navi stats, the `Vec3` value type, and the
//! libraries `battle`, `field`, `dimming`, `navi_chip` and `int` (declared
//! for editors in content/exe6/core.d.luau).
//!
//! Every call goes straight to the engine through [`CoreApi`]; nothing is
//! cached or deferred, so later objects in the same tick see a change at
//! once, as in the game. (A handle, which only names what it reads, is made
//! once and given again: [`Handles`].)
//!
//! Numbers: Luau numbers are doubles. Integer arithmetic on doubles is exact
//! up to 2^53, far beyond the engine's 32-bit values, so scripts compute
//! with plain numbers and the *engine* applies the game's integer rules when
//! a value is stored: every number crossing into the engine must be an
//! integer (a fraction, NaN or infinity is an error), and a field store
//! wraps it to the field's width (`u8`, `u16`, `i32`, ...). Positions are
//! `Vec3` values held as three `i32` on the Rust side, with wrapping `+`
//! and `-`. The `int` library covers what plain arithmetic can't express
//! exactly (truncating division, arithmetic shifts, 32-bit products).

use std::cell::Cell;
use std::marker::PhantomData;
use std::ptr::NonNull;

use saito_content_api::{
    ActorField, ApiError, BattleInfo, CollisionField, CoreApi, DimmingStep, FieldType,
    HandField, HitboxSpec, HookCall, HudField, Key, Lifecycle, LinkedChip, NaviStat, NaviState, OVERLAY_STEPPINGS, ObjectField, ObstacleAction, OverlayField,
    AssetKind, SpawnAt,
    ObstacleCrush, ObstacleRequest, Pad, PanelPos, Registry, RequestFlag, ScreenFade, SpriteField, SpriteId,
    StateId, StatusFlag, StatusTimer, Value, Vec3,
};
use saito_content_api::{ObjectRef, PanelCall, RulesHook, SlideAnswer};
use saito_content_api::{ChipHandle, CollisionHandle, EffectHandle, RegionHandle, SparkHandle};

use crate::Bound;
// Subtypes 8, 17, 18 (Wind, Anubis, Otenko) and the obstacle framework.
use saito_content_api::{ObstacleHold, ObstaclePush};
use mlua::{AnyUserData, Lua, MetaMethod, UserData, UserDataFields, UserDataMethods, Value as LuaValue};

type Ctx = (NonNull<dyn CoreApi>, NonNull<Bound>);

/// The side a call of the game's rules runs for (docs/design/
/// rules-in-luau.md §5.3): whose rules' state `rules.state()` is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RulesCtx {
    pub side: u8,
}

thread_local! {
    /// The engine, and what the binding reads, of the call running on this
    /// thread.
    static CTX: Cell<Option<Ctx>> = const { Cell::new(None) };
    /// The side the running call is the rules' for, if it is the rules':
    /// what `rules.state()` reaches. Every call sets it (to none for
    /// content's own calls), so the rules' state is out of reach of
    /// anything else a hook of theirs leads to.
    static RULES: Cell<Option<RulesCtx>> = const { Cell::new(None) };
}

/// Makes the engine reachable from script callbacks for one call.
pub struct Enter<'a> {
    prev: Option<Ctx>,
    prev_rules: Option<RulesCtx>,
    _borrow: PhantomData<&'a mut ()>,
}

impl<'a> Enter<'a> {
    /// For a call of the rules' (for a side), or of content's own (none).
    pub fn new(api: &'a mut dyn CoreApi, bound: &'a Bound, rules: Option<RulesCtx>) -> Enter<'a> {
        let api: NonNull<dyn CoreApi + 'a> = NonNull::from(api);
        // SAFETY: only the lifetime is erased. The pointer is reachable
        // (through CTX) only while this guard lives, and the guard borrows
        // `api` exclusively for its whole life.
        let api: NonNull<dyn CoreApi + 'static> = unsafe { std::mem::transmute(api) };
        let prev = CTX.with(|c| c.replace(Some((api, NonNull::from(bound)))));
        let prev_rules = RULES.with(|c| c.replace(rules));
        Enter { prev, prev_rules, _borrow: PhantomData }
    }

    /// A call made while another content call runs (from an engine call of
    /// its: a hook the engine runs for it).
    pub fn nested(&self) -> bool {
        self.prev.is_some()
    }
}

impl Drop for Enter<'_> {
    fn drop(&mut self) {
        CTX.with(|c| c.set(self.prev));
        RULES.with(|c| c.set(self.prev_rules));
    }
}

/// The side the running call of the rules' is for.
fn rules_ctx(what: &str) -> mlua::Result<RulesCtx> {
    RULES.with(|c| c.get()).ok_or_else(|| {
        mlua::Error::runtime(format!("{what}: only the rules' own calls reach their state (a hook the framework calls)"))
    })
}

/// Run `f` against the engine of the running call.
fn with<R>(f: impl FnOnce(&mut dyn CoreApi, &Bound) -> mlua::Result<R>) -> mlua::Result<R> {
    let (api, bound) = CTX
        .with(|c| c.get())
        .ok_or_else(|| mlua::Error::runtime("the battle is only reachable while content runs"))?;
    // SAFETY: set by a live `Enter`, which holds the exclusive borrow.
    // Callbacks don't nest `with` calls, so this is the only reference.
    f(unsafe { &mut *api.as_ptr() }, unsafe { &*bound.as_ptr() })
}

/// Read what the binding knows (definitions, assets) during the running
/// call.
fn bound<R>(f: impl FnOnce(&Bound) -> mlua::Result<R>) -> mlua::Result<R> {
    let (_, bound) = CTX
        .with(|c| c.get())
        .ok_or_else(|| mlua::Error::runtime("the battle is only reachable while content runs"))?;
    // SAFETY: set by a live `Enter`; the binding only ever reads it.
    f(unsafe { &*bound.as_ptr() })
}

/// Handles made once for each VM and given out again: an object's
/// (`Object`), `me.sprite`, `me.collision`, `me.state`, `me.attack_state`,
/// `rules.state()` and `rules.setup()` (and of a side), `battle.navi(side)`,
/// `battle.member(side, m)`. Such a handle only names what it reads (a value
/// of its own type, which holds nothing else; an `Object`'s `__eq` compares
/// what two name), while making a userdata costs two allocations (Lua's and
/// mlua's) and the GC's work later, for each object updated, each hook's
/// argument, each read through a new one. (Nothing in the content keys a
/// table by a handle or compares two with `rawequal`, which would tell one
/// given again from a new one; and a handle is borrowed only shared, a call
/// further out may hold it: its fields' setters take it as a function's
/// argument, `object_of`.)
#[derive(Default)]
pub(crate) struct Handles {
    kept: std::cell::RefCell<Vec<Option<AnyUserData>>>,
}

/// What a handle names, for [`Handles`].
#[derive(Clone, Copy)]
enum Handle {
    Object(ObjectRef),
    Sprite(ObjectRef),
    Collision(ObjectRef),
    State(StateOf),
    Navi(saito_content_api::StatsOf),
}

impl Handles {
    /// The objects' slots: four pools of 32.
    const OBJECTS: usize = 4 * 32;
    /// The members a side's party has room for, as handles go.
    const MEMBERS: usize = 16;
    const LEN: usize = 5 * Handles::OBJECTS + 4 + 2 * (1 + Handles::MEMBERS);

    /// Where the handle of `h` is kept (none: one not kept, made each time).
    fn place(h: Handle) -> Option<usize> {
        let object = |o: ObjectRef| ((o.pool as usize) < 4 && o.slot < 32).then(|| (o.pool as usize) * 32 + o.slot as usize);
        let side = |s: u8| (s < 2).then_some(s as usize);
        let rules = 5 * Handles::OBJECTS;
        let navis = rules + 4;
        match h {
            Handle::Object(o) => object(o),
            Handle::State(StateOf::Object(o)) => object(o).map(|i| Handles::OBJECTS + i),
            Handle::State(StateOf::Action(o)) => object(o).map(|i| 2 * Handles::OBJECTS + i),
            Handle::Sprite(o) => object(o).map(|i| 3 * Handles::OBJECTS + i),
            Handle::Collision(o) => object(o).map(|i| 4 * Handles::OBJECTS + i),
            Handle::State(StateOf::Rules(c)) => side(c.side).map(|s| rules + s),
            Handle::State(StateOf::Setup(c)) => side(c.side).map(|s| rules + 2 + s),
            Handle::State(StateOf::ActionAs(..) | StateOf::Stats(_)) => None,
            Handle::Navi(of) => {
                let member = match of.member {
                    None => Some(0),
                    Some(m) => ((m as usize) < Handles::MEMBERS).then_some(m as usize + 1),
                };
                side(of.side).zip(member).map(|(s, m)| navis + s * (1 + Handles::MEMBERS) + m)
            }
        }
    }

    /// The handle of `h`: the one given before, if any.
    fn get(lua: &Lua, h: Handle) -> mlua::Result<AnyUserData> {
        match CTX.with(|c| c.get()) {
            // SAFETY: set by a live `Enter`; the binding only ever reads it.
            Some((_, bound)) => Handles::get_in(lua, unsafe { &*bound.as_ptr() }, h),
            // (Outside a content call, as a module loads: one of its own.)
            None => Handles::make(lua, h),
        }
    }

    fn make(lua: &Lua, h: Handle) -> mlua::Result<AnyUserData> {
        match h {
            Handle::Object(o) => lua.create_userdata(Object(o)),
            Handle::Sprite(o) => lua.create_userdata(Sprite(o)),
            Handle::Collision(o) => lua.create_userdata(Collision(o)),
            Handle::State(of) => lua.create_userdata(State(of)),
            Handle::Navi(of) => lua.create_userdata(Navi(of)),
        }
    }

    /// The handle of `h` in the VM `bound` is the binding of.
    fn get_in(lua: &Lua, bound: &Bound, h: Handle) -> mlua::Result<AnyUserData> {
        let make = || Handles::make(lua, h);
        let Some(at) = Handles::place(h) else { return make() };
        let handles = &bound.handles;
        if let Some(Some(ud)) = handles.kept.borrow().get(at) {
            return Ok(ud.clone());
        }
        let ud = make()?;
        let mut kept = handles.kept.borrow_mut();
        if kept.is_empty() {
            kept.resize(Handles::LEN, None);
        }
        kept[at] = Some(ud.clone());
        Ok(ud)
    }
}

fn object_handle(lua: &Lua, o: ObjectRef) -> mlua::Result<AnyUserData> {
    Handles::get(lua, Handle::Object(o))
}

/// Objects as a list (a sequence of their handles).
fn object_list(lua: &Lua, list: Vec<ObjectRef>) -> mlua::Result<mlua::Table> {
    let handles = list.into_iter().map(|o| object_handle(lua, o)).collect::<mlua::Result<Vec<_>>>()?;
    lua.create_sequence_from(handles)
}

fn state_handle(lua: &Lua, of: StateOf) -> mlua::Result<AnyUserData> {
    Handles::get(lua, Handle::State(of))
}

fn navi_handle(lua: &Lua, of: saito_content_api::StatsOf) -> mlua::Result<AnyUserData> {
    Handles::get(lua, Handle::Navi(of))
}

/// A definition of `registry` (a region, a collision type, an effect, a
/// spark): its handle.
fn def_arg(b: &Bound, v: &LuaValue, registry: Registry, what: &str) -> mlua::Result<u16> {
    match b.def(v) {
        Some((r, h)) if r == registry => Ok(h),
        Some((r, _)) => Err(mlua::Error::runtime(format!("{what}: a {r} is not a {registry}"))),
        None => Err(mlua::Error::runtime(format!("{what}: expected a {registry} definition, got {}", v.type_name()))),
    }
}

/// A record definition's handle (an absorbed obstacle's look, say).
fn record_arg(b: &Bound, v: &LuaValue, what: &str) -> mlua::Result<u16> {
    match b.def(v) {
        Some((Registry::Record, h)) => Ok(h),
        Some((r, _)) => Err(mlua::Error::runtime(format!("{what}: a {r} is not a record"))),
        None => Err(mlua::Error::runtime(format!("{what}: expected a record definition, got {}", v.type_name()))),
    }
}

/// A sound asset: its handle.
fn sound_arg(v: LuaValue) -> mlua::Result<u16> {
    bound(|b| match b.asset(&v) {
        Some((AssetKind::Sound, h)) => Ok(h),
        _ => Err(mlua::Error::runtime(format!("expected a sound (asset.sound), got {}", v.type_name()))),
    })
}

fn api_error(e: ApiError) -> mlua::Error {
    mlua::Error::runtime(e.to_string())
}

// ---- Numbers ----------------------------------------------------------------------

/// Largest integer a double holds exactly.
const EXACT: f64 = 9_007_199_254_740_992.0;

/// What a message names a value by, made only for the message (a state's
/// part's name is built from its path).
type What<'a> = &'a dyn Fn() -> String;

fn exact(n: f64, what: What) -> mlua::Result<i64> {
    if n.fract() == 0.0 && n.abs() <= EXACT {
        Ok(n as i64)
    } else {
        Err(mlua::Error::runtime(format!(
            "{}: {n} is not an integer (engine values are integers; use // or the int library)",
            what()
        )))
    }
}

fn int(v: &LuaValue, what: &str) -> mlua::Result<i64> {
    int_as(v, &|| what.to_string())
}

fn int_as(v: &LuaValue, what: What) -> mlua::Result<i64> {
    match v {
        LuaValue::Number(n) => exact(*n, what),
        LuaValue::Integer(i) => Ok(i64::from(*i)),
        v => Err(mlua::Error::runtime(format!("{}: expected an integer, got {}", what(), v.type_name()))),
    }
}

fn u8_arg(v: LuaValue, what: &str) -> mlua::Result<u8> {
    Ok(int(&v, what)? as u8)
}

/// A side: 0 or 1.
fn side_arg(v: LuaValue) -> mlua::Result<u8> {
    match int(&v, "side")? {
        s @ (0 | 1) => Ok(s as u8),
        s => Err(mlua::Error::runtime(format!("side: {s} is no side (0 or 1)"))),
    }
}

fn u16_arg(v: LuaValue, what: &str) -> mlua::Result<u16> {
    Ok(int(&v, what)? as u16)
}

fn panel(x: LuaValue, y: LuaValue) -> mlua::Result<PanelPos> {
    Ok(PanelPos { x: u8_arg(x, "panel x")?, y: u8_arg(y, "panel y")? })
}

/// A name from a set of names (a flag, a key, a lifecycle state...).
fn named<T>(s: &impl NameArg, what: &str, parse: impl Fn(&str) -> Option<T>) -> mlua::Result<T> {
    s.with_str(|s| parse(s).ok_or_else(|| mlua::Error::runtime(format!("{s:?} is not a {what}"))))?
}

/// A string a script passes, read as text.
trait NameArg {
    fn with_str<R>(&self, f: impl FnOnce(&str) -> R) -> mlua::Result<R>;
}

impl NameArg for mlua::LuaString {
    fn with_str<R>(&self, f: impl FnOnce(&str) -> R) -> mlua::Result<R> {
        Ok(f(&self.to_str()?))
    }
}

impl NameArg for Name {
    fn with_str<R>(&self, f: impl FnOnce(&str) -> R) -> mlua::Result<R> {
        Ok(f(self.to_str()?))
    }
}

/// A string argument (a field's name, a flag's), its bytes copied from the
/// stack: a `LuaString` argument holds a reference to the string, which
/// mlua makes and frees for each call, and reads its text through another.
/// What isn't a string converts as for a `LuaString` (a number to its
/// text; anything else an error).
pub(crate) enum Name {
    /// Up to [`Name::SHORT`] bytes, kept without an allocation: its length
    /// and its bytes.
    Short(u8, [u8; Name::SHORT]),
    Long(Box<[u8]>),
}

impl Name {
    const SHORT: usize = 30;

    fn of(bytes: &[u8]) -> Name {
        if bytes.len() <= Name::SHORT {
            let mut short = [0; Name::SHORT];
            short[..bytes.len()].copy_from_slice(bytes);
            Name::Short(bytes.len() as u8, short)
        } else {
            Name::Long(bytes.into())
        }
    }

    fn as_bytes(&self) -> &[u8] {
        match self {
            Name::Short(len, bytes) => &bytes[..*len as usize],
            Name::Long(bytes) => bytes,
        }
    }

    /// Its text, for a message (a field it names is UTF-8).
    fn lossy(&self) -> std::borrow::Cow<'_, str> {
        String::from_utf8_lossy(self.as_bytes())
    }

    /// Its text (an error as `LuaString::to_str`'s, if it isn't UTF-8).
    fn to_str(&self) -> mlua::Result<&str> {
        std::str::from_utf8(self.as_bytes()).map_err(|e| mlua::Error::FromLuaConversionError {
            from: "string",
            to: "&str".to_string(),
            message: Some(e.to_string()),
        })
    }
}

/// A key a script indexes a part of a state by: a name (a record's field,
/// read as a [`Name`]), or another value (an element's number).
pub(crate) enum PartKey {
    Name(Name),
    Other(LuaValue),
}

impl mlua::FromLua for PartKey {
    fn from_lua(value: LuaValue, _: &Lua) -> mlua::Result<PartKey> {
        Ok(match value {
            LuaValue::String(s) => PartKey::Name(Name::of(&s.as_bytes())),
            v => PartKey::Other(v),
        })
    }

    unsafe fn from_stack(idx: std::ffi::c_int, lua: &mlua::state::RawLua) -> mlua::Result<PartKey> {
        // SAFETY: as `Name::from_stack`.
        unsafe {
            if mlua::ffi::lua_type(lua.state(), idx) == mlua::ffi::LUA_TSTRING {
                return Ok(PartKey::Name(<Name as mlua::FromLua>::from_stack(idx, lua)?));
            }
            Ok(PartKey::Other(<LuaValue as mlua::FromLua>::from_stack(idx, lua)?))
        }
    }
}

impl mlua::FromLua for Name {
    fn from_lua(value: LuaValue, lua: &Lua) -> mlua::Result<Name> {
        let s = mlua::LuaString::from_lua(value, lua)?;
        Ok(Name::of(&s.as_bytes()))
    }

    unsafe fn from_stack(idx: std::ffi::c_int, lua: &mlua::state::RawLua) -> mlua::Result<Name> {
        let state = lua.state();
        // SAFETY: a string at `idx` of the running call's stack: its bytes
        // live while it is there, and are copied out.
        unsafe {
            if mlua::ffi::lua_type(state, idx) == mlua::ffi::LUA_TSTRING {
                let mut len = 0;
                let data = mlua::ffi::lua_tolstring(state, idx, &mut len);
                return Ok(Name::of(std::slice::from_raw_parts(data as *const u8, len)));
            }
            let s = <mlua::LuaString as mlua::FromLua>::from_stack(idx, lua)?;
            Ok(Name::of(&s.as_bytes()))
        }
    }
}

// ---- Values -------------------------------------------------------------------------

/// A named field's type, made once for the program: `ty()` makes it anew
/// each time (an enum's, a list of its names).
trait FieldTypes: Copy + 'static {
    fn all() -> &'static [Self];
    fn made(self) -> FieldType;
    fn types() -> &'static std::sync::OnceLock<Vec<FieldType>>;
    fn index(self) -> usize;

    fn field_type(self) -> &'static FieldType {
        &Self::types().get_or_init(|| Self::all().iter().map(|f| f.made()).collect())[self.index()]
    }
}

macro_rules! field_types {
    ($($t:ty),* $(,)?) => {$(
        impl FieldTypes for $t {
            fn all() -> &'static [Self] {
                <$t>::ALL
            }
            fn made(self) -> FieldType {
                self.ty()
            }
            fn types() -> &'static std::sync::OnceLock<Vec<FieldType>> {
                static TYPES: std::sync::OnceLock<Vec<FieldType>> = std::sync::OnceLock::new();
                &TYPES
            }
            fn index(self) -> usize {
                // (`ALL` lists the variants in their order.)
                self as usize
            }
        }
    )*};
}

field_types!(ObjectField, ActorField, OverlayField, SpriteField, CollisionField, NaviStat, BattleInfo, HudField, HandField);

/// A Luau value going into a field of type `ty`.
fn to_api(v: LuaValue, ty: &FieldType, what: &str) -> mlua::Result<Value> {
    to_api_as(v, ty, &|| what.to_string())
}

/// [`to_api`], the field named only for a message.
fn to_api_as(v: LuaValue, ty: &FieldType, what: What) -> mlua::Result<Value> {
    Ok(match v {
        LuaValue::Nil => Value::Nil,
        LuaValue::Table(_) => bound(|b| {
            if let Some((registry, h)) = b.def(&v) {
                if let FieldType::Ref(Registry::Record, Some(want)) = ty
                    && registry == Registry::Record
                    && b.record_type(registry, h) != Some(want.as_str())
                {
                    return Err(mlua::Error::runtime(format!(
                        "{}: expected a record:{want}, got a record:{}",
                        what(),
                        b.record_type(registry, h).unwrap_or("?")
                    )));
                }
                if let FieldType::Ref(Registry::Entry, Some(want)) = ty
                    && registry == Registry::Entry
                    && b.record_type(registry, h) != Some(want.as_str())
                {
                    return Err(mlua::Error::runtime(format!(
                        "{}: expected an entry of {want}, got one of {}",
                        what(),
                        b.record_type(registry, h).unwrap_or("?")
                    )));
                }
                return Ok(Value::Def(registry, h));
            }
            if let Some((kind, h)) = b.asset(&v) {
                return Ok(Value::Asset(kind, h));
            }
            Err(mlua::Error::runtime(format!("{}: expected {ty}, got a table that is no definition or asset", what())))
        })?,
        LuaValue::Boolean(b) => Value::Bool(b),
        LuaValue::String(s) => match ty {
            FieldType::Code => {
                let s = s.to_str()?;
                match s.as_bytes() {
                    [c] if saito_content_api::is_code(*c) => Value::Code(*c),
                    _ => return Err(mlua::Error::runtime(format!("{}: {:?} is no chip code (a letter A to Z, or *)", what(), &*s))),
                }
            }
            FieldType::Enum(names) => {
                let s = s.to_str()?;
                let i = names.iter().position(|n| *n == *s).ok_or_else(|| {
                    mlua::Error::runtime(format!("{}: {:?} is not one of {}", what(), &*s, names.join(", ")))
                })?;
                Value::Int(i as i64)
            }
            _ => return Err(mlua::Error::runtime(format!("{}: expected {ty}, got a string", what()))),
        },
        LuaValue::UserData(ud) => {
            if let Ok(o) = ud.borrow::<Object>() {
                Value::Object(o.0)
            } else if let Ok(p) = ud.borrow::<LVec3>() {
                Value::Vec3(p.0)
            } else {
                return Err(mlua::Error::runtime(format!(
                    "{}: expected {ty}, got {}",
                    what(),
                    ud.type_name().map(|s| s.to_string_lossy()).unwrap_or_default()
                )));
            }
        }
        v @ (LuaValue::Number(_) | LuaValue::Integer(_)) => Value::Int(int_as(&v, what)?),
        v => return Err(mlua::Error::runtime(format!("{}: expected {ty}, got {}", what(), v.type_name()))),
    })
}

/// An engine value coming out of a field of type `ty`.
fn from_api(lua: &Lua, v: Value, ty: &FieldType) -> mlua::Result<LuaValue> {
    Ok(match v {
        Value::Nil => LuaValue::Nil,
        Value::Bool(b) => LuaValue::Boolean(b),
        Value::Int(i) => match ty {
            FieldType::Bool => LuaValue::Boolean(i != 0),
            // (An enum nothing has stated is nil: a player's setup's, which
            // no round starts with.)
            FieldType::Enum(names) => match names.get(i as usize) {
                Some(name) => LuaValue::String(lua.create_string(name)?),
                None => LuaValue::Nil,
            },
            _ => LuaValue::Number(i as f64),
        },
        Value::Object(o) => LuaValue::UserData(object_handle(lua, o)?),
        Value::Vec3(p) => LuaValue::UserData(lua.create_userdata(LVec3(p))?),
        Value::Def(r, h) => LuaValue::Table(bound(|b| b.def_value(r, h))?),
        Value::Asset(k, h) => LuaValue::Table(bound(|b| b.asset_value(k, h))?),
        Value::Code(c) => LuaValue::String(lua.create_string([c])?),
    })
}

fn object_value(lua: &Lua, o: Option<ObjectRef>) -> mlua::Result<LuaValue> {
    o.map_or(Ok(LuaValue::Nil), |o| Ok(LuaValue::UserData(object_handle(lua, o)?)))
}

fn object_arg(v: &LuaValue, what: &str) -> mlua::Result<Option<ObjectRef>> {
    match v {
        LuaValue::Nil => Ok(None),
        LuaValue::UserData(ud) => ud
            .borrow::<Object>()
            .map(|o| Some(o.0))
            .map_err(|_| mlua::Error::runtime(format!("{what}: expected an Object"))),
        v => Err(mlua::Error::runtime(format!("{what}: expected an Object, got {}", v.type_name()))),
    }
}

/// A sprite: an asset (`asset.sprite("bomb")`).
fn sprite_id(a: LuaValue) -> mlua::Result<SpriteId> {
    bound(|bd| match bd.asset(&a) {
        Some((AssetKind::Sprite, h)) => Ok(SpriteId(h)),
        _ => Err(mlua::Error::runtime(format!("expected a sprite (asset.sprite), got {}", a.type_name()))),
    })
}

/// A chip definition, or nil: none.
fn chip_arg(b: &Bound, v: &LuaValue, what: &str) -> mlua::Result<Option<saito_content_api::ChipHandle>> {
    match (v, b.def(v)) {
        (LuaValue::Nil, _) => Ok(None),
        (_, Some((Registry::Chip, h))) => Ok(Some(saito_content_api::ChipHandle(h))),
        (_, Some((r, _))) => Err(mlua::Error::runtime(format!("{what}: a {r} is not a chip"))),
        _ => Err(mlua::Error::runtime(format!("{what}: expected a chip definition or nil, got {}", v.type_name()))),
    }
}

/// A chip as a script value: its definition, or nil for none.
fn chip_value(b: &Bound, chip: Option<saito_content_api::ChipHandle>) -> mlua::Result<LuaValue> {
    match chip {
        Some(h) => Ok(LuaValue::Table(b.def_value(Registry::Chip, h.0)?)),
        None => Ok(LuaValue::Nil),
    }
}

// ---- Object -------------------------------------------------------------------------

/// The object a handle names, the handle borrowed for as long as it is read:
/// a field's setter takes its handle so, as a handle given out again
/// ([`Handles`]) may be borrowed by a call further out (a method's, whose
/// engine call ran a hook), which a mutable borrow would refuse.
fn object_of(ud: &AnyUserData) -> mlua::Result<ObjectRef> {
    Ok(ud.borrow::<Object>()?.0)
}

/// A handle to an object slot (`Object` in core.d.luau). Like the game's
/// pointers, it can outlive the object.
#[derive(Clone, Copy)]
pub struct Object(pub ObjectRef);

impl UserData for Object {
    fn register(registry: &mut mlua::UserDataRegistry<Self>) {
        Self::add_fields(registry);
        Self::add_methods(registry);
        // `obj:method()` resolves through `__namecall`, skipping `__index`.
        registry.enable_namecall();
    }

    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        for &f in ObjectField::ALL {
            fields.add_field_method_get(f.name(), move |lua, this| {
                let v = with(|api, _| api.get(this.0, f).map_err(api_error))?;
                from_api(lua, v, f.field_type())
            });
            if f.writable() {
                fields.add_field_function_set(f.name(), move |_, this, v: LuaValue| {
                    let o = object_of(&this)?;
                    let v = to_api(v, f.field_type(), f.name())?;
                    with(|api, _| api.set(o, f, v).map_err(api_error))
                });
            }
        }
        for &f in ActorField::ALL {
            fields.add_field_method_get(f.name(), move |lua, this| {
                let v = with(|api, _| api.actor_get(this.0, f).map_err(api_error))?;
                from_api(lua, v, f.field_type())
            });
            if f.writable() {
                fields.add_field_function_set(f.name(), move |_, this, v: LuaValue| {
                    let o = object_of(&this)?;
                    let v = to_api(v, f.field_type(), f.name())?;
                    with(|api, _| api.actor_set(o, f, v).map_err(api_error))
                });
            }
        }
        for &f in OverlayField::ALL {
            fields.add_field_method_get(f.name(), move |lua, this| {
                let v = with(|api, _| api.overlay_get(this.0, f).map_err(api_error))?;
                from_api(lua, v, f.field_type())
            });
            fields.add_field_function_set(f.name(), move |_, this, v: LuaValue| {
                let o = object_of(&this)?;
                let v = to_api(v, f.field_type(), f.name())?;
                with(|api, _| api.overlay_set(o, f, v).map_err(api_error))
            });
        }
        fields.add_field_method_get("pool", |_, this| Ok(this.0.pool.name()));
        fields.add_field_method_get("kind", |lua, this| {
            let kind = with(|api, _| Ok(api.object_kind(this.0)))?;
            match kind {
                Some(h) => from_api(lua, Value::Def(Registry::Kind, h), &FieldType::Ref(Registry::Kind, None)),
                None => Ok(LuaValue::Nil),
            }
        });
        fields.add_field_method_get("lifecycle", |_, this| with(|api, _| Ok(api.lifecycle(this.0).name())));
        fields.add_field_function_set("lifecycle", |_, this, name: Name| {
            let o = object_of(&this)?;
            let l = named(&name, "lifecycle state", Lifecycle::from_name)?;
            with(|api, _| Ok(api.set_lifecycle_only(o, l)))
        });
        fields.add_field_method_get("facing", |_, this| with(|api, _| Ok(api.facing(this.0))));
        fields.add_field_method_get("sprite", |lua, this| Handles::get(lua, Handle::Sprite(this.0)));
        fields.add_field_method_get("collision", |lua, this| Handles::get(lua, Handle::Collision(this.0)));
        fields.add_field_method_get("state", |lua, this| state_handle(lua, StateOf::Object(this.0)));
        fields.add_field_method_get("attack_state", |lua, this| state_handle(lua, StateOf::Action(this.0)));
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::Eq, |_, this, other: AnyUserData| {
            Ok(other.borrow::<Object>().is_ok_and(|o| o.0 == this.0))
        });
        methods.add_meta_method(MetaMethod::ToString, |_, this, ()| {
            Ok(format!("Object({} {})", this.0.pool.name(), this.0.slot))
        });

        // A field by console.
        methods.add_method("get", |lua, this, (field, side): (Name, LuaValue)| {
            let f = named(&field, "object field", ObjectField::from_name)?;
            let side = side_arg(side)?;
            let v = with(|api, _| api.get_for(this.0, f, side).map_err(api_error))?;
            from_api(lua, v, f.field_type())
        });
        methods.add_method("set", |_, this, (field, value, side): (Name, LuaValue, Option<LuaValue>)| {
            let f = named(&field, "object field", ObjectField::from_name)?;
            let v = to_api(value, f.field_type(), f.name())?;
            match side.filter(|s| !s.is_nil()) {
                None => with(|api, _| api.set(this.0, f, v).map_err(api_error)),
                Some(s) => {
                    let side = side_arg(s)?;
                    with(|api, _| api.set_for(this.0, f, side, v).map_err(api_error))
                }
            }
        });

        // Lifecycle.
        methods.add_method("set_lifecycle", |_, this, name: Name| {
            let l = named(&name, "lifecycle state", Lifecycle::from_name)?;
            with(|api, _| Ok(api.set_lifecycle(this.0, l)))
        });
        methods.add_method("set_action", |_, this, a: LuaValue| {
            let a = u8_arg(a, "action")?;
            with(|api, _| api.set_action(this.0, a).map_err(api_error))
        });
        // Drives: what the engine runs in the object's place of the update order instead of its kind's update.
        methods.add_method("follow", |_, this, (target, spec): (mlua::UserDataRef<Object>, mlua::Table)| {
            use saito_content_api::{Drive, Follow, Held};
            let offset = vec3_arg(spec.raw_get::<Option<mlua::UserDataRef<LVec3>>>("offset")?);
            let mut looks = 0u16;
            if let Some(t) = spec.raw_get::<Option<mlua::Table>>("looks")? {
                for name in t.sequence_values::<Name>() {
                    let f = named(&name?, "sprite field", SpriteField::from_name)?;
                    looks |= 1 << SpriteField::ALL.iter().position(|x| *x == f).expect("a sprite field of ALL");
                }
            }
            let held = match (spec.raw_get::<Option<Name>>("held")?, spec.raw_get::<Option<Name>>("held_in_state")?) {
                (Some(n), None) => {
                    let object = saito_content_api::FieldType::Object;
                    let field = n.with_str(|n| (ObjectField::from_name(n), ActorField::from_name(n)))?;
                    match field {
                        (Some(f), _) if *f.field_type() == object => Held::Field(f),
                        (None, Some(f)) if *f.field_type() == object => Held::Actor(f),
                        _ => return Err(mlua::Error::runtime(format!("follow: `held` is an object field or a navi field that holds an object, not {:?}", n.lossy()))),
                    }
                }
                (None, Some(n)) => with(|api, bound| {
                    let layout = api.state_mut(target.0).map(|s| s.id()).ok_or_else(|| api_error(ApiError::NoState(target.0)))?;
                    let field = field_named(bound.manifest.schema(layout), n.as_bytes())
                        .ok_or_else(|| mlua::Error::runtime(format!("follow: the followed object's state has no field {:?}", n.lossy())))?;
                    Ok(Held::State { layout, field: field as u16 })
                })?,
                _ => return Err(mlua::Error::runtime("follow: what holds it is `held` (an object field) or `held_in_state` (a state field), one of them")),
            };
            let f = Follow {
                target: target.0,
                offset,
                looks,
                visibility: spec.raw_get::<Option<bool>>("visibility")?.unwrap_or(false),
                held,
                while_dimmed: spec.raw_get::<Option<bool>>("while_dimmed")?.unwrap_or(false),
            };
            with(|api, _| api.set_drive(this.0, Drive::Follow(f)).map_err(api_error))
        });
        methods.add_method("fly", |_, this, climbs: Option<bool>| {
            let d = saito_content_api::Drive::Fly(saito_content_api::Fly { climbs: climbs.unwrap_or(false) });
            with(|api, _| api.set_drive(this.0, d).map_err(api_error))
        });
        methods.add_method("free", |_, this, ()| with(|api, _| Ok(api.free(this.0))));
        methods.add_method("destroy", |_, this, ()| with(|api, _| Ok(api.destroy(this.0))));
        methods.add_method("add_parts", |_, this, (identity, arg): (LuaValue, LuaValue)| {
            let identity = saito_content_api::IdentityHandle(bound(|b| def_arg(b, &identity, Registry::Identity, "add_parts"))?);
            let arg = u8_arg(arg, "arg")?;
            with(|api, _| Ok(api.add_parts(this.0, identity, arg)))
        });
        methods.add_method("remove_parts", |_, this, identity: LuaValue| {
            let identity = saito_content_api::IdentityHandle(bound(|b| def_arg(b, &identity, Registry::Identity, "remove_parts"))?);
            with(|api, _| Ok(api.remove_parts(this.0, identity)))
        });

        // Sprite stepping.
        methods.add_method("set_animation", |_, this, anim: LuaValue| {
            let anim = u8_arg(anim, "anim")?;
            with(|api, _| Ok(api.set_animation(this.0, anim)))
        });
        methods.add_method("update_sprite", |_, this, ()| with(|api, _| Ok(api.update_sprite(this.0))));
        methods.add_method("update_sprite_while_dimmed", |_, this, ()| {
            with(|api, _| Ok(api.update_sprite_while_dimmed(this.0)))
        });
        methods.add_method("step_sprite", |_, this, ()| with(|api, _| Ok(api.step_sprite(this.0))));
        methods.add_method("update_sprite_even_paused", |_, this, ()| {
            with(|api, _| Ok(api.update_sprite_even_paused(this.0)))
        });
        methods.add_method("update_sprite_while_paused", |_, this, ()| {
            with(|api, _| Ok(api.update_sprite_while_paused(this.0)))
        });
        methods.add_method("load_or_step_sprite", |_, this, ()| with(|api, _| Ok(api.load_or_step_sprite(this.0))));
        methods.add_method("attach_point", |_, this, n: LuaValue| {
            let n = u8_arg(n, "attach point")?;
            with(|api, _| Ok(api.attach_point(this.0, n)))
        });

        // Position and panels.
        methods.add_method("set_coordinates_from_panel", |_, this, ()| {
            with(|api, _| Ok(api.set_coordinates_from_panel(this.0)))
        });
        methods.add_method("set_panel_from_coordinates", |_, this, ()| {
            with(|api, _| Ok(api.set_panel_from_coordinates(this.0)))
        });
        methods.add_method("update_collision_panels", |_, this, ()| {
            with(|api, _| Ok(api.update_collision_panels(this.0)))
        });
        methods.add_method("snap_to_future_panel", |_, this, ()| with(|api, _| Ok(api.snap_to_future_panel(this.0))));
        methods.add_method("set_collision_panel", |_, this, ()| with(|api, _| Ok(api.set_collision_panel(this.0))));
        methods.add_method("highlight_collision_panels", |_, this, ()| {
            with(|api, _| Ok(api.highlight_collision_panels(this.0)))
        });
        methods.add_method("reserve_panel", |_, this, (x, y): (LuaValue, LuaValue)| {
            let p = panel(x, y)?;
            with(|api, _| Ok(api.reserve_panel(this.0, p)))
        });
        methods.add_method("set_header_flags", |_, this, flags: LuaValue| {
            let flags = u8_arg(flags, "header flags")?;
            with(|api, _| Ok(api.set_header_flags(this.0, flags)))
        });
        methods.add_method("unreserve_panel", |_, this, (x, y): (LuaValue, LuaValue)| {
            let p = panel(x, y)?;
            with(|api, _| Ok(api.unreserve_panel(this.0, p)))
        });
        methods.add_method("can_step", |_, this, (x, y): (LuaValue, LuaValue)| {
            let p = panel(x, y)?;
            with(|api, _| Ok(api.can_step(this.0, p)))
        });
        methods.add_method("chips_enabled", |_, this, ()| with(|api, _| api.chips_enabled(this.0).map_err(api_error)));
        methods.add_method("move_lag", |_, this, ()| with(|api, _| api.move_lag(this.0).map_err(api_error)));
        methods.add_method("burn_on_panel", |_, this, ()| with(|api, _| api.burn_on_panel(this.0).map_err(api_error)));
        methods.add_method("leave", |_, this, ()| with(|api, _| api.leave(this.0).map_err(api_error)));
        methods.add_method("can_stand_any_side", |_, this, (x, y): (LuaValue, LuaValue)| {
            let p = panel(x, y)?;
            with(|api, _| Ok(api.can_stand_any_side(this.0, p)))
        });

        // Status.
        methods.add_method("status", |_, this, name: Name| {
            let flag = named(&name, "status flag", StatusFlag::from_name)?;
            with(|api, _| api.status(this.0, flag).map_err(api_error))
        });
        methods.add_method("set_status", |_, this, (name, on): (Name, bool)| {
            let flag = named(&name, "status flag", StatusFlag::from_name)?;
            with(|api, _| api.set_status(this.0, flag, on).map_err(api_error))
        });
        methods.add_method("clear_statuses", |_, this, ()| with(|api, _| api.clear_statuses(this.0).map_err(api_error)));
        methods.add_method("status_timer", |_, this, name: Name| {
            let t = named(&name, "status timer", StatusTimer::from_name)?;
            with(|api, _| api.status_timer(this.0, t).map_err(api_error))
        });
        methods.add_method("set_status_timer", |_, this, (name, v): (Name, LuaValue)| {
            let t = named(&name, "status timer", StatusTimer::from_name)?;
            let v = u16_arg(v, "status timer")?;
            with(|api, _| api.set_status_timer(this.0, t, v).map_err(api_error))
        });

        // Collision.
        methods.add_method("create_collision", |_, this, ()| with(|api, _| Ok(api.create_collision(this.0))));
        methods.add_method(
            "setup_collision",
            |_, this, (self_type, target_type, hit_mod): (LuaValue, LuaValue, LuaValue)| {
                let h = u8_arg(hit_mod, "hit mod")?;
                with(|api, b| {
                    let s = CollisionHandle(def_arg(b, &self_type, Registry::Collision, "setup_collision")?);
                    let t = CollisionHandle(def_arg(b, &target_type, Registry::Collision, "setup_collision")?);
                    Ok(api.setup_collision(this.0, s, t, h))
                })
            },
        );
        methods.add_method(
            "reset_collision_types",
            |_, this, (self_type, target_type, hit_mod): (LuaValue, LuaValue, LuaValue)| {
                let h = u8_arg(hit_mod, "hit mod")?;
                with(|api, b| {
                    let s = CollisionHandle(def_arg(b, &self_type, Registry::Collision, "reset_collision_types")?);
                    let t = CollisionHandle(def_arg(b, &target_type, Registry::Collision, "reset_collision_types")?);
                    Ok(api.reset_collision_types(this.0, s, t, h))
                })
            },
        );
        methods.add_method("hit_spark", |_, this, ()| with(|api, _| Ok(api.hit_spark(this.0))));
        methods.add_method("take_damage", |_, this, mode: LuaValue| {
            let mode = u8_arg(mode, "damage mode")?;
            with(|api, _| Ok(api.take_damage(this.0, mode)))
        });
        methods.add_method("raise_barrier", |_, this, t: mlua::Table| {
            let id_v: LuaValue = t.raw_get("id")?;
            let id = if id_v.is_nil() {
                None
            } else {
                Some(u8::try_from(int(&id_v, "id")?).map_err(|_| mlua::Error::runtime("barrier `id` is not a byte"))?)
            };
            let behavior_v: LuaValue = t.raw_get("behavior")?;
            let behavior = match (behavior_v, id) {
                (LuaValue::Nil, Some(_)) => 0,
                (LuaValue::String(s), _) => named(&s, "barrier behavior", |n| {
                    saito_content_api::api::BARRIER_BEHAVIORS.iter().position(|b| *b == n)
                })? as u8,
                (other, _) => {
                    return Err(mlua::Error::runtime(format!(
                        "barrier `behavior`: expected string, got {}",
                        other.type_name()
                    )));
                }
            };
            let byte = |k: &str| -> mlua::Result<u8> {
                u8::try_from(table_int(&t, k)?).map_err(|_| mlua::Error::runtime(format!("barrier `{k}` is not a byte")))
            };
            let half = |k: &str| -> mlua::Result<u16> {
                u16::try_from(table_int(&t, k)?)
                    .map_err(|_| mlua::Error::runtime(format!("barrier `{k}` is not a halfword")))
            };
            let spec = saito_content_api::api::BarrierSpec {
                id,
                behavior,
                hp: half("hp")?,
                threshold: half("threshold")?,
                timer: half("timer")?,
                weak_element: byte("weak_element")?,
            };
            with(|api, _| api.raise_barrier(this.0, spec).map_err(api_error))
        });

        // Navis: the attack, requests, state, buttons.
        methods.add_method("request", |_, this, name: Name| {
            let f = named(&name, "request", RequestFlag::from_name)?;
            with(|api, _| api.request(this.0, f).map_err(api_error))
        });
        methods.add_method("set_request", |_, this, (name, on): (Name, bool)| {
            let f = named(&name, "request", RequestFlag::from_name)?;
            with(|api, _| api.set_request(this.0, f, on).map_err(api_error))
        });
        methods.add_method("navi_state", |_, this, name: Name| {
            let f = named(&name, "navi state", NaviState::from_name)?;
            with(|api, _| api.navi_state(this.0, f).map_err(api_error))
        });
        methods.add_method("set_navi_state", |_, this, (name, on): (Name, bool)| {
            let f = named(&name, "navi state", NaviState::from_name)?;
            with(|api, _| api.set_navi_state(this.0, f, on).map_err(api_error))
        });
        methods.add_method("form_trait", |_, this, name: Name| {
            let name = name.to_str()?.to_string();
            with(|api, _| api.form_trait(this.0, &name).map_err(api_error))
        });
        for &pad in Pad::ALL {
            methods.add_method(pad.name(), move |_, this, name: Name| {
                let key = named(&name, "button", Key::from_name)?;
                with(|api, _| api.key(this.0, pad, key).map_err(api_error))
            });
        }
        methods.add_method("open_counter_window", |_, this, ticks: Option<u8>| {
            with(|api, _| Ok(api.open_counter_window(this.0, ticks.unwrap_or(0x10))))
        });
        methods.add_method("check_reactive_abort", |_, this, guard: Option<bool>| {
            with(|api, _| Ok(api.check_reactive_abort(this.0, guard.unwrap_or(false))))
        });
        methods.add_method("spawn_mode9_objects", |_, this, ()| with(|api, _| Ok(api.spawn_mode9_objects(this.0))));
        methods.add_method("start_stance_counter", |_, this, ()| with(|api, _| Ok(api.start_stance_counter(this.0))));
        methods.add_method("refresh_form_overlay", |_, this, ()| with(|api, _| Ok(api.refresh_form_overlay(this.0))));
        methods.add_method("exit_attack", |_, this, keeps_lockout: Option<bool>| {
            with(|api, _| Ok(api.exit_attack(this.0, keeps_lockout.unwrap_or(false))))
        });
        // What a game's rules do to a navi (docs/design/rules-in-luau.md §4.5).
        methods.add_method("face_default", |_, this, ()| with(|api, _| api.face_default(this.0).map_err(api_error)));
        methods.add_method("end_full_synchro_aura", |_, this, ()| {
            with(|api, _| api.end_full_synchro_aura(this.0).map_err(api_error))
        });
        methods.add_method("drop_statuses", |_, this, ()| with(|api, _| api.drop_statuses(this.0).map_err(api_error)));
        methods.add_method("end_statuses", |_, this, ()| with(|api, _| api.end_statuses(this.0).map_err(api_error)));
        methods.add_method("reset_status", |_, this, ()| with(|api, _| api.reset_status(this.0).map_err(api_error)));
        methods.add_method("strip_body_programs", |_, this, undershirt: bool| {
            with(|api, _| api.strip_body_programs(this.0, undershirt).map_err(api_error))
        });
        methods.add_method("refresh_form_flags", |_, this, ()| with(|api, _| api.refresh_form_flags(this.0).map_err(api_error)));
        methods.add_method("take_status", |_, this, status: LuaValue| {
            let status = saito_content_api::StatusHandle(bound(|b| def_arg(b, &status, Registry::Status, "take_status"))?);
            with(|api, _| api.take_status(this.0, status).map_err(api_error))
        });
        methods.add_method("take_back", |_, this, ()| with(|api, _| api.party_take_back(this.0).map_err(api_error)));
        methods.add_method("form_change_target", |_, this, ()| {
            let form = with(|api, _| Ok(api.form_change_target(this.0)))?;
            match form {
                Some(h) => Ok(LuaValue::Table(bound(|b| b.def_value(Registry::Form, h.0))?)),
                None => Ok(LuaValue::Nil),
            }
        });
        methods.add_method("ask_form_change", |_, this, form: LuaValue| {
            let form = saito_content_api::FormHandle(bound(|b| def_arg(b, &form, Registry::Form, "ask_form_change"))?);
            with(|api, _| api.ask_form_change(this.0, form).map_err(api_error))
        });
        methods.add_method("form_change_terms", |_, this, ()| with(|api, _| Ok(api.form_change_terms(this.0))));
        methods.add_method("end_attack", |_, this, ()| with(|api, _| Ok(api.end_attack(this.0))));
        methods.add_method("set_attack", |_, this, (action, kind): (LuaValue, LuaValue)| {
            let kind = u8_arg(kind, "attack kind")?;
            with(|api, b| match b.def(&action) {
                Some((Registry::Action, h)) => api.set_content_attack(this.0, h, kind).map_err(api_error),
                Some((r, _)) => Err(mlua::Error::runtime(format!("set_attack: a {r} is not an action"))),
                None => Err(mlua::Error::runtime(format!(
                    "set_attack: expected an action definition, got {}",
                    action.type_name()
                ))),
            })
        });
        methods.add_method("navi_action", |lua, this, ()| {
            let a = with(|api, _| api.navi_action(this.0).map_err(api_error))?;
            match a {
                saito_content_api::NaviAction::Content(h) => {
                    from_api(lua, Value::Def(Registry::Action, h), &FieldType::Ref(Registry::Action, None))
                }
                saito_content_api::NaviAction::Engine(name) => Ok(LuaValue::String(lua.create_string(name)?)),
            }
        });
        methods.add_method("rush_cancels", |_, this, chip: LuaValue| {
            let chip = bound(|b| def_arg(b, &chip, Registry::Chip, "rush_cancels"))?;
            with(|api, _| api.rush_cancels(this.0, chip).map_err(api_error))
        });
        methods.add_method("load_chip_attack", |_, this, chip: LuaValue| {
            let chip = bound(|b| def_arg(b, &chip, Registry::Chip, "load_chip_attack"))?;
            with(|api, _| api.load_chip_attack(this.0, chip).map_err(api_error))
        });
        methods.add_method("set_damage_word", |_, this, word: LuaValue| {
            // The damage (with its flag bits) and, above it, the counter
            // byte a hit carries: the object's damage and stamina.
            let word = int(&word, "damage word")? as u32;
            with(|api, _| {
                api.set(this.0, ObjectField::Damage, Value::Int((word & 0xFFFF) as i64)).map_err(api_error)?;
                api.set(this.0, ObjectField::Stamina, Value::Int((word >> 16) as i64)).map_err(api_error)
            })
        });
        methods.add_method("reset_attack_links", |_, this, ()| with(|api, _| Ok(api.reset_attack_links(this.0))));
        methods.add_method("held_direction", |_, this, ()| with(|api, _| Ok(api.held_direction(this.0))));
        methods.add_method("step_target", |_, this, dir: LuaValue| {
            let dir = u8_arg(dir, "direction")?;
            let p = with(|api, _| Ok(api.step_target(this.0, dir)))?;
            Ok(p.map_or((None, None), |p| (Some(p.x), Some(p.y))))
        });
        methods.add_method("start_move", |_, this, dir: LuaValue| {
            let dir = u8_arg(dir, "direction")?;
            with(|api, _| Ok(api.start_move(this.0, dir)))
        });
        methods.add_method("can_move", |_, this, ()| with(|api, _| Ok(api.can_move(this.0))));
        // A controller's (the rules' `controller` hook).
        methods.add_method("next_chip", |_, this, ()| {
            let chip = with(|api, _| api.next_chip(this.0).map_err(api_error))?;
            bound(|b| chip.map_or(Ok(LuaValue::Nil), |c| Ok(LuaValue::Table(b.def_value(Registry::Chip, c.0)?))))
        });
        methods.add_method("use_chip", |_, this, ()| with(|api, _| api.use_chip(this.0).map_err(api_error)));
        methods.add_method("start_chip_attack", |_, this, (chip, kind): (LuaValue, LuaValue)| {
            let chip = bound(|b| def_arg(b, &chip, Registry::Chip, "start_chip_attack"))?;
            let kind = int(&kind, "kind")? as u8;
            with(|api, _| api.start_chip_attack(this.0, saito_content_api::ChipHandle(chip), kind).map_err(api_error))
        });
        methods.add_method("start_move_to", |_, this, (x, y, end_lag, face): (LuaValue, LuaValue, LuaValue, LuaValue)| {
            let p = panel(x, y)?;
            let end_lag = int(&end_lag, "end_lag")? as u16;
            let face = object_arg(&face, "face")?;
            with(|api, _| api.start_move_to(this.0, p, end_lag, face).map_err(api_error))
        });
        methods.add_method("start_weapon", |_, this, (weapon, kind): (LuaValue, LuaValue)| {
            let weapon = bound(|b| def_arg(b, &weapon, Registry::Weapon, "start_weapon"))?;
            let kind = int(&kind, "kind")? as u8;
            with(|api, _| api.start_weapon(this.0, saito_content_api::WeaponHandle(weapon), kind).map_err(api_error))
        });
        // The wrapper's (the role `actions.wrapper`).
        methods.add_method("run_wrapped", |_, this, ()| with(|api, _| api.run_wrapped(this.0).map_err(api_error)));
        methods.add_method("chain_next_chip", |_, this, ()| with(|api, _| api.chain_next_chip(this.0).map_err(api_error)));
        methods.add_method("panel_trail", |_, this, (x, y): (LuaValue, LuaValue)| {
            let p = panel(x, y)?;
            with(|api, _| api.panel_trail(this.0, p).map_err(api_error))
        });
        methods.add_method("freeze_target_marker", |_, this, on: bool| {
            with(|api, _| api.freeze_target_marker(this.0, on).map_err(api_error))
        });
        methods.add_method("face_toward", |_, this, target: LuaValue| {
            let target = object_arg(&target, "face_toward")?.ok_or_else(|| mlua::Error::runtime("face_toward: expected an Object"))?;
            with(|api, _| api.face_toward(this.0, target).map_err(api_error))
        });
        methods.add_method("subtract_hp", |_, this, amount: LuaValue| {
            let amount = u16_arg(amount, "HP")?;
            with(|api, _| Ok(api.subtract_hp(this.0, amount)))
        });
        methods.add_method("heal", |_, this, (amount, anti_recovery): (LuaValue, bool)| {
            let amount = u16_arg(amount, "HP")?;
            with(|api, _| Ok(api.heal(this.0, amount, anti_recovery)))
        });
        methods.add_method("buster_damage", |_, this, ()| with(|api, _| Ok(api.buster_damage(this.0))));
        methods.add_method("prepare_chip", |_, this, ()| with(|api, _| Ok(api.prepare_chip(this.0))));
        methods.add_method("action_state", |_, this, action: LuaValue| {
            let id = with(|api, bound| {
                let action = match bound.def(&action) {
                    Some((Registry::Action, h)) => h,
                    Some((r, _)) => return Err(mlua::Error::runtime(format!("action_state: a {r} is not an action"))),
                    None => {
                        return Err(mlua::Error::runtime(format!(
                            "action_state: expected an action definition, got {}",
                            action.type_name()
                        )));
                    }
                };
                api.action_schema(action).map_err(api_error)
            })?;
            Ok(State(StateOf::ActionAs(this.0, id)))
        });

        // Field objects (obstacles; the rest is the `obstacle` service).
        methods.add_method("obstacle_flag", |_, this, name: Name| {
            let f = named(&name, "obstacle flag", saito_content_api::api::ObstacleFlag::from_name)?;
            with(|api, _| api.obstacle_flag(this.0, f).map_err(api_error))
        });
    }
}

// ---- Sprite, collision, state, navi --------------------------------------------------------

/// An object's sprite (`Sprite` in core.d.luau).
#[derive(Clone, Copy)]
pub struct Sprite(ObjectRef);

impl UserData for Sprite {
    fn register(registry: &mut mlua::UserDataRegistry<Self>) {
        Self::add_fields(registry);
        Self::add_methods(registry);
        registry.enable_namecall();
    }

    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        for &f in SpriteField::ALL {
            fields.add_field_method_get(f.name(), move |lua, this| {
                let v = with(|api, _| Ok(api.sprite_get(this.0, f)))?;
                from_api(lua, v, f.field_type())
            });
            if f.writable() {
                fields.add_field_function_set(f.name(), move |_, this, v: LuaValue| {
                    let o = this.borrow::<Sprite>()?.0;
                    let v = to_api(v, f.field_type(), f.name())?;
                    with(|api, _| api.sprite_set(o, f, v).map_err(api_error))
                });
            }
        }
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("load", |_, this, sprite: LuaValue| {
            let id = sprite_id(sprite)?;
            with(|api, _| Ok(api.sprite_load(this.0, id)))
        });
        methods.add_method("set_animation", |_, this, anim: LuaValue| {
            let anim = u8_arg(anim, "anim")?;
            with(|api, _| Ok(api.sprite_set_animation(this.0, anim)))
        });
        methods.add_method("step", |_, this, ()| with(|api, _| Ok(api.sprite_step(this.0))));
        methods.add_method("attach", |_, this, (owner, part): (LuaValue, LuaValue)| {
            let to = match object_arg(&owner, "sprite:attach's owner")? {
                Some(o) => Some((o, u8_arg(part, "part")?)),
                None => None,
            };
            with(|api, _| Ok(api.sprite_attach(this.0, to)))
        });
        methods.add_method("set_flip", |_, this, flip: LuaValue| {
            let flip = u8_arg(flip, "flip")?;
            with(|api, _| {
                api.sprite_set(this.0, SpriteField::HFlip, Value::Bool(flip & 1 != 0)).map_err(api_error)?;
                api.sprite_set(this.0, SpriteField::VFlip, Value::Bool(flip & 2 != 0)).map_err(api_error)
            })
        });
        methods.add_method("get", |lua, this, (field, side): (Name, LuaValue)| {
            let f = named(&field, "sprite field", SpriteField::from_name)?;
            let side = side_arg(side)?;
            let v = with(|api, _| Ok(api.sprite_get_for(this.0, f, side)))?;
            from_api(lua, v, f.field_type())
        });
        methods.add_method("set", |_, this, (field, value, side): (Name, LuaValue, Option<LuaValue>)| {
            let f = named(&field, "sprite field", SpriteField::from_name)?;
            let v = to_api(value, f.field_type(), f.name())?;
            match side.filter(|s| !s.is_nil()) {
                None => with(|api, _| api.sprite_set(this.0, f, v).map_err(api_error)),
                Some(s) => {
                    let side = side_arg(s)?;
                    with(|api, _| api.sprite_set_for(this.0, f, side, v).map_err(api_error))
                }
            }
        });
    }
}

/// An object's collision registration (`Collision` in core.d.luau).
#[derive(Clone, Copy)]
pub struct Collision(ObjectRef);

impl UserData for Collision {
    fn register(registry: &mut mlua::UserDataRegistry<Self>) {
        Self::add_fields(registry);
        Self::add_methods(registry);
        registry.enable_namecall();
    }

    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        for &f in CollisionField::ALL {
            fields.add_field_method_get(f.name(), move |lua, this| {
                let v = with(|api, _| api.collision_get(this.0, f).map_err(api_error))?;
                from_api(lua, v, f.field_type())
            });
            if f.writable() {
                fields.add_field_function_set(f.name(), move |_, this, v: LuaValue| {
                    let o = this.borrow::<Collision>()?.0;
                    let v = to_api(v, f.field_type(), f.name())?;
                    with(|api, _| api.collision_set(o, f, v).map_err(api_error))
                });
            }
        }
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("present", |_, this, ()| with(|api, _| Ok(api.present_collision(this.0))));
        // A region or a hit spark content defines; nil is none (the same
        // as assigning the `region` and `hit_effect` fields).
        for (name, field, registry) in [
            ("set_region", CollisionField::Region, Registry::Region),
            ("set_hit_effect", CollisionField::HitEffect, Registry::Spark),
        ] {
            methods.add_method(name, move |_, this, v: LuaValue| {
                with(|api, b| {
                    let v = match v {
                        LuaValue::Nil => Value::Nil,
                        v => Value::Def(registry, def_arg(b, &v, registry, name)?),
                    };
                    api.collision_set(this.0, field, v).map_err(api_error)
                })
            });
        }
        methods.add_method("remove", |_, this, ()| with(|api, _| Ok(api.remove_collision(this.0))));
        methods.add_method("free", |_, this, ()| with(|api, _| Ok(api.free_collision(this.0))));
        methods.add_method("element_damage", |_, this, element: LuaValue| {
            let element = u8_arg(element, "element")?;
            with(|api, _| api.collision_element_damage(this.0, element).map_err(api_error))
        });
        methods.add_method("hit_by", |lua, this, ()| {
            let hitters = with(|api, _| api.collision_hit_by(this.0).map_err(api_error))?;
            object_list(lua, hitters)
        });
        methods.add_method("add_damage", |_, this, (element, amount, raw): (LuaValue, LuaValue, bool)| {
            let (element, amount) = (u8_arg(element, "element")?, u16_arg(amount, "amount")?);
            if element > 5 {
                return Err(mlua::Error::runtime(format!("add_damage: element {element} (0 to 4, 5 the sixth slot)")));
            }
            with(|api, _| Ok(api.add_damage(this.0, element, amount, raw)))
        });
        methods.add_method("add_raw_damage", |_, this, (element, amount): (LuaValue, LuaValue)| {
            let (element, amount) = (u8_arg(element, "element")?, u16_arg(amount, "amount")?);
            if element > 5 {
                return Err(mlua::Error::runtime(format!("add_raw_damage: element {element} (0 to 4, 5 the sixth slot)")));
            }
            with(|api, _| Ok(api.add_raw_damage(this.0, element, amount)))
        });
        methods.add_method("add_mood_damage", |_, this, amount: LuaValue| {
            let amount = u16_arg(amount, "amount")?;
            with(|api, _| Ok(api.add_mood_damage(this.0, amount)))
        });
        methods.add_method("add_hit_mod", |_, this, bits: LuaValue| {
            let bits = u8_arg(bits, "bits")?;
            with(|api, _| Ok(api.add_hit_mod(this.0, bits)))
        });
        methods.add_method("add_final_hit_mod", |_, this, bits: LuaValue| {
            let bits = u8_arg(bits, "bits")?;
            with(|api, _| Ok(api.add_final_hit_mod(this.0, bits)))
        });
    }
}

/// The content-declared state of an object (`me.state`) or of the action
/// it runs (the second argument of an action's `update`). Fields are the
/// ones the kind's `state` table declares, typed as declared.
#[derive(Clone, Copy)]
pub struct State(pub StateOf);

/// Whose content state a [`State`] is.
#[derive(Clone, Copy, Debug)]
pub enum StateOf {
    /// An object's (`me.state`).
    Object(ObjectRef),
    /// The running action's (`me.attack_state`, an action update's second
    /// argument).
    Action(ObjectRef),
    /// The attack state as a state of this layout (an action's update's
    /// own, `navi:action_state(action)`), rather than the running action's.
    ActionAs(ObjectRef, StateId),
    /// The rules' state of a side (`rules.state()`).
    Rules(RulesCtx),
    /// A side's player's setup of the rules (`rules.setup()`): read-only.
    Setup(RulesCtx),
    /// A side's navi's stats of its game's own (the rules' `stats`: the
    /// names `battle.navi(side)` has beside the engine's), or a member's
    /// block's.
    Stats(saito_content_api::StatsOf),
}

impl State {
    /// Run `f` on the state's fields (`write`: to store into them). `key`
    /// names the field a write to a player's setup is refused for (made only
    /// then).
    fn with_fields<R>(
        self,
        write: bool,
        key: impl FnOnce(&Bound) -> mlua::Result<String>,
        f: impl FnOnce(&mut dyn saito_content_api::Fields, &Bound) -> mlua::Result<R>,
    ) -> mlua::Result<R> {
        with(|api, bound| {
            // (A setup is read through a copy: it can't be written. An
            // object's or an action's state is a view of its block in an
            // arena.)
            let mut setup;
            let mut view;
            let s: &mut dyn saito_content_api::Fields = match self.0 {
                StateOf::Object(o) => {
                    view = api.state_mut(o).ok_or_else(|| api_error(ApiError::NoState(o)))?;
                    &mut view
                }
                StateOf::Action(o) => {
                    view = api.action_state_mut(o).map_err(api_error)?;
                    &mut view
                }
                StateOf::ActionAs(o, id) => {
                    view = api.attack_state_for(o, id).map_err(api_error)?;
                    &mut view
                }
                StateOf::Rules(c) => api.rules_state_mut(c.side).map_err(api_error)?,
                StateOf::Stats(side) => api.navi_game_stats_mut(side).map_err(api_error)?,
                StateOf::Setup(_) if write => {
                    return Err(mlua::Error::runtime(format!(
                        "setup field `{}`: a player's setup is read-only in battle",
                        key(bound)?
                    )));
                }
                StateOf::Setup(c) => {
                    setup = api.rules_setup(c.side).map_err(api_error)?.clone();
                    &mut setup
                }
            };
            f(s, bound)
        })
    }

    /// Run `f` on the state's field `key` (by its index in the state's
    /// layout). (A key that is no UTF-8 is refused as `LuaString::to_str`
    /// refuses it, before anything else: no field has its name.)
    fn with_state<R>(
        self,
        key: &Name,
        write: bool,
        f: impl FnOnce(&mut dyn saito_content_api::Fields, &saito_content_api::Schema, usize) -> mlua::Result<R>,
    ) -> mlua::Result<R> {
        self.with_fields(write, |_| key.to_str().map(str::to_string), |s, bound| {
            let schema = bound.manifest.schema(s.id());
            let i = match field_named(schema, key.as_bytes()) {
                Some(i) => i,
                None => return Err(field_missing(schema, key.to_str()?)),
            };
            f(s, schema, i)
        })
    }
}

/// Field `name` of a layout or a record, as `Schema::index_of` finds it.
fn field_named(schema: &saito_content_api::Schema, n: &[u8]) -> Option<usize> {
    let (Some(&first), Some(&last)) = (n.first(), n.last()) else {
        return schema.fields().iter().position(|f| f.name.is_empty());
    };
    // (Names of the length with the same first and last letters compared
    // whole: a comparison of each would cost a call.)
    schema.fields().iter().position(|f| {
        let b = f.name.as_bytes();
        b.len() == n.len() && b[0] == first && b[b.len() - 1] == last && b == n
    })
}

/// Field `key` of a state's layout.
fn field_index(schema: &saito_content_api::Schema, key: &str) -> mlua::Result<usize> {
    field_named(schema, key.as_bytes()).ok_or_else(|| field_missing(schema, key))
}

fn field_missing(schema: &saito_content_api::Schema, key: &str) -> mlua::Error {
    let names: Vec<&str> = schema.fields().iter().map(|f| f.name.as_str()).collect();
    mlua::Error::runtime(format!("state has no field `{key}` (it declares {})", names.join(", ")))
}

impl UserData for State {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::Index, |lua, this, key: Name| {
            // (A scalar's value; else the part the field is, in the state's
            // layout.)
            let got = this.with_state(&key, false, |s, schema, i| {
                let ty = &schema.field(i).ty;
                if ty.is_scalar() { from_api(lua, s.get(schema, i).load(), ty).map(Ok) } else { Ok(Err((s.id(), i))) }
            })?;
            match got {
                Ok(v) => Ok(v),
                Err((id, field)) => {
                    Ok(LuaValue::UserData(lua.create_userdata(StatePart { state: State(this.0), id, field, path: Vec::new() })?))
                }
            }
        });
        methods.add_meta_method(MetaMethod::NewIndex, |_, this, (key, v): (Name, LuaValue)| {
            this.with_state(&key, true, |s, schema, i| assign(s, schema.place(i), v, &|| format!("state field `{}`", key.lossy())))
        });
    }
}

/// Store `v` at `place` of state `s`, as the place's type takes it: a
/// value; a record from a table of its fields (those it leaves out zero);
/// an array or a list from a table of its elements, from the first (a
/// list's length the table's, an array's rest zero). `name` says the place
/// in a message.
fn assign(s: &mut dyn saito_content_api::Fields, place: saito_content_api::Place, v: LuaValue, name: What) -> mlua::Result<()> {
    let ty = place.ty();
    if ty.is_scalar() {
        let v = to_api_as(v, ty, name)?;
        return s.set_at(place, v).map_err(|e| mlua::Error::runtime(format!("{}: {e}", name())));
    }
    let LuaValue::Table(t) = v else {
        return Err(mlua::Error::runtime(format!("{} is a {ty}: give it a table, not a {}", name(), v.type_name())));
    };
    match ty {
        FieldType::Record(fields) => {
            for pair in t.clone().pairs::<LuaValue, LuaValue>() {
                let (k, _) = pair?;
                let known = match &k {
                    LuaValue::String(k) => field_named(fields, k.to_str()?.as_bytes()).is_some(),
                    _ => false,
                };
                if !known {
                    let names: Vec<&str> = fields.fields().iter().map(|f| f.name.as_str()).collect();
                    return Err(mlua::Error::runtime(format!("{} has no field {k:?} ({})", name(), names.join(", "))));
                }
            }
            s.clear_at(place);
            for (i, f) in fields.fields().iter().enumerate() {
                let x: LuaValue = t.raw_get(f.name.as_str())?;
                if !x.is_nil() {
                    assign(s, place.field_at(i), x, &|| format!("{}.{}", name(), f.name))?;
                }
            }
            Ok(())
        }
        FieldType::Array(..) | FieldType::List(..) => {
            let n = t.raw_len();
            let room = place.capacity().expect("an array or a list");
            if n > room {
                return Err(mlua::Error::runtime(format!("{} holds {room}, not {n}", name())));
            }
            s.clear_at(place);
            if matches!(ty, FieldType::List(..)) {
                s.set_len_at(place, n).map_err(mlua::Error::runtime)?;
            }
            for k in 0..n {
                let x: LuaValue = t.raw_get(k + 1)?;
                assign(s, place.elem(k).expect("within its room"), x, &|| format!("{}[{}]", name(), k + 1))?;
            }
            Ok(())
        }
        _ => unreachable!("a scalar"),
    }
}

/// A step into a part of a state field: a record's field (by its index in
/// the record), an element.
#[derive(Clone, Copy, Debug)]
enum Step {
    Field(usize),
    Elem(usize),
}

/// The part `step` names of `place` (none: no such part).
fn place_step(place: saito_content_api::Place<'_>, step: Step) -> Option<saito_content_api::Place<'_>> {
    match step {
        Step::Field(i) => place.record().filter(|r| i < r.fields().len()).map(|_| place.field_at(i)),
        Step::Elem(k) => place.elem(k),
    }
}

/// What `step` adds to a part's name, from `place`: `.code`, `[2]`.
fn step_name(place: saito_content_api::Place<'_>, step: Step) -> String {
    match step {
        Step::Field(i) => format!(".{}", place.record().and_then(|r| r.fields().get(i)).map_or("?", |f| f.name.as_str())),
        Step::Elem(k) => format!("[{}]", k + 1),
    }
}

/// A part of a content state field that holds parts: an array's elements
/// (`s.targets[i]`), a list's (`s.folder[i]`, `#s.folder`), a record's
/// fields (`s.folder[i].code`), as deep as the schema nests them. Indexes
/// are 1-based like Luau arrays. A list grows by its next element
/// (`s.list[#s.list + 1] = v`); a record, a list or an array takes a table
/// whole (`s.folder[2] = { chip = c, code = "A" }`, [`assign`]).
///
/// A part holds its field and its steps by index, in the layout of the
/// state it was made from (`id`); a state that has another layout by the
/// time the part is used (its object's slot taken by another kind, its navi
/// running another action) is reached by their names, as written.
pub struct StatePart {
    state: State,
    id: StateId,
    field: usize,
    path: Vec<Step>,
}

/// A part's place as the state's layout has it: the layout, its field and
/// its steps (what a part of the part takes on).
struct Resolved<'a> {
    id: StateId,
    field: usize,
    path: &'a [Step],
}

impl StatePart {
    /// The names of the part's field and of each of its steps, in the
    /// layout it was made in: `folder`, `[2]`, `.code`.
    fn names(&self, bound: &Bound) -> (String, Vec<String>) {
        let schema = bound.manifest.schema(self.id);
        let mut place = Some(schema.place(self.field));
        let mut steps = Vec::with_capacity(self.path.len());
        for &step in &self.path {
            steps.push(place.map_or_else(|| "?".to_string(), |p| step_name(p, step)));
            place = place.and_then(|p| place_step(p, step));
        }
        (schema.field(self.field).name.clone(), steps)
    }

    /// What it is called in a message: `folder[2].code`; then `next`'s
    /// step, from the place it is a step of.
    fn name(&self, bound: &Bound, next: Option<(saito_content_api::Place, Step)>) -> String {
        let (mut out, steps) = self.names(bound);
        out.extend(steps);
        if let Some((place, step)) = next {
            out.push_str(&step_name(place, step));
        }
        out
    }

    /// Step `n` of its path leads to no part of the state.
    fn no_part(&self, bound: &Bound, n: usize) -> mlua::Error {
        let (mut out, steps) = self.names(bound);
        let again = steps.get(n).cloned().unwrap_or_default();
        out.extend(steps);
        out.push_str(&again);
        mlua::Error::runtime(format!("{out}: no such part"))
    }

    /// Run `f` on the state with this part's place.
    fn with_place<R>(
        &self,
        write: bool,
        f: impl FnOnce(&mut dyn saito_content_api::Fields, saito_content_api::Place, &Bound, Resolved) -> mlua::Result<R>,
    ) -> mlua::Result<R> {
        let field_name = |bound: &Bound| Ok(bound.manifest.schema(self.id).field(self.field).name.clone());
        self.state.with_fields(write, field_name, |s, bound| {
            let id = s.id();
            let schema = bound.manifest.schema(id);
            if id == self.id {
                let mut place = schema.place(self.field);
                for (n, &step) in self.path.iter().enumerate() {
                    place = place_step(place, step).ok_or_else(|| self.no_part(bound, n))?;
                }
                return f(s, place, bound, Resolved { id, field: self.field, path: &self.path });
            }
            // (The state has another layout: the part's names, in it.)
            let made = bound.manifest.schema(self.id);
            let field = field_index(schema, &made.field(self.field).name)?;
            let (mut was, mut place) = (made.place(self.field), schema.place(field));
            let mut path = Vec::with_capacity(self.path.len());
            for (n, &step) in self.path.iter().enumerate() {
                let here = match step {
                    Step::Field(i) => {
                        let name = &was.record().expect("a part's steps are of its layout").field(i).name;
                        place.record().and_then(|r| field_named(r, name.as_bytes())).map(Step::Field)
                    }
                    Step::Elem(k) => Some(Step::Elem(k)),
                };
                let (Some(here), Some(next)) = (here, here.and_then(|h| place_step(place, h))) else {
                    return Err(self.no_part(bound, n));
                };
                place = next;
                path.push(here);
                was = place_step(was, step).expect("a part's steps are of its layout");
            }
            f(s, place, bound, Resolved { id, field, path: &path })
        })
    }

    /// The step `key` names into this part (a record's field by name, an
    /// element by its 1-based index), and whether the element is one the
    /// list may take next (one past its end, for a write).
    fn step(&self, bound: &Bound, key: &PartKey, s: &dyn saito_content_api::Fields, place: saito_content_api::Place, write: bool) -> mlua::Result<Step> {
        match place.ty() {
            FieldType::Record(fields) => {
                let PartKey::Name(name) = key else {
                    return Err(mlua::Error::runtime(format!("{}: a record's fields have names", self.name(bound, None))));
                };
                match field_named(fields, name.as_bytes()) {
                    Some(i) => Ok(Step::Field(i)),
                    None => {
                        let name = name.to_str()?;
                        let names: Vec<&str> = fields.fields().iter().map(|f| f.name.as_str()).collect();
                        Err(mlua::Error::runtime(format!("{} has no field `{name}` ({})", self.name(bound, None), names.join(", "))))
                    }
                }
            }
            FieldType::Array(..) | FieldType::List(..) => {
                let k = match key {
                    PartKey::Other(v) => int_as(v, &|| self.name(bound, None))?,
                    // (As `int_as` refuses a string.)
                    PartKey::Name(_) => {
                        return Err(mlua::Error::runtime(format!("{}: expected an integer, got string", self.name(bound, None))));
                    }
                };
                let len = s.len_at(place).expect("an array or a list") as i64;
                let room = place.capacity().expect("an array or a list") as i64;
                let last = if write && matches!(place.ty(), FieldType::List(..)) { (len + 1).min(room) } else { len };
                if k < 1 || k > last {
                    let what = if matches!(place.ty(), FieldType::List(..)) { "list" } else { "array" };
                    return Err(mlua::Error::runtime(format!("{}[{k}] is past the {what}'s end ({len})", self.name(bound, None))));
                }
                Ok(Step::Elem(k as usize - 1))
            }
            ty => Err(mlua::Error::runtime(format!("{}: a {ty} has no parts", self.name(bound, None)))),
        }
    }
}

impl StatePart {
    /// `this[key]`: a scalar's value, or the part a record's field or a
    /// list's element is.
    fn index(lua: &Lua, this: &StatePart, key: PartKey) -> mlua::Result<LuaValue> {
        let got = this.with_place(false, |s, place, bound, at| {
            let step = this.step(bound, &key, s, place, false)?;
            let part = place_step(place, step).expect("a step into the part");
            let ty = part.ty();
            if ty.is_scalar() {
                return from_api(lua, s.get_at(part).load(), ty).map(Ok);
            }
            let mut path = Vec::with_capacity(at.path.len() + 1);
            path.extend_from_slice(at.path);
            path.push(step);
            Ok(Err(StatePart { state: State(this.state.0), id: at.id, field: at.field, path }))
        })?;
        match got {
            Ok(v) => Ok(v),
            Err(part) => Ok(LuaValue::UserData(lua.create_userdata(part)?)),
        }
    }

    /// How many elements the list or array this part is holds.
    fn len(&self) -> mlua::Result<usize> {
        self.with_place(false, |s, place, bound, _| {
            s.len_at(place).ok_or_else(|| mlua::Error::runtime(format!("{}: a record has no length", self.name(bound, None))))
        })
    }
}

impl UserData for StatePart {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::Index, |lua, this, key: PartKey| StatePart::index(lua, this, key));
        // `for i, x in list`: a list's or an array's elements from the
        // first, as a table's.
        methods.add_meta_method(MetaMethod::Iter, |lua, this, ()| {
            this.len()?;
            let next = lua.create_function(|lua, (part, i): (AnyUserData, mlua::Integer)| {
                let this = part.borrow::<StatePart>()?;
                if i < 0 || i as usize >= this.len()? {
                    return Ok((LuaValue::Nil, LuaValue::Nil));
                }
                Ok((LuaValue::Integer(i + 1), StatePart::index(lua, &this, PartKey::Other(LuaValue::Integer(i + 1)))?))
            })?;
            let me = lua.create_userdata(StatePart { state: State(this.state.0), id: this.id, field: this.field, path: this.path.clone() })?;
            Ok((next, me, 0i64))
        });
        methods.add_meta_method(MetaMethod::NewIndex, |_, this, (key, v): (PartKey, LuaValue)| {
            this.with_place(true, |s, place, bound, _| {
                let step = this.step(bound, &key, s, place, true)?;
                if let (Step::Elem(k), FieldType::List(..)) = (step, place.ty())
                    && Some(k) == s.len_at(place)
                {
                    s.set_len_at(place, k + 1).map_err(mlua::Error::runtime)?;
                }
                let at = place_step(place, step).expect("a step into the part");
                assign(s, at, v, &|| this.name(bound, Some((place, step))))
            })
        });
        methods.add_meta_method(MetaMethod::Len, |_, this, ()| this.len().map(|n| n as i64));
    }
}

/// A side's navi stats (`battle.navi(side)`), or a member's block of its
/// party (`battle.member(side, m)`): the engine's by their names, and its
/// game's own (the rules' `stats`) by theirs, as a state's fields.
#[derive(Clone, Copy)]
pub struct Navi(saito_content_api::StatsOf);

impl UserData for Navi {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        for &f in NaviStat::ALL {
            fields.add_field_method_get(f.name(), move |lua, this| {
                let v = with(|api, _| Ok(api.navi_stat(this.0, f)))?;
                from_api(lua, v, f.field_type())
            });
            if f.writable() {
                fields.add_field_function_set(f.name(), move |_, this, v: LuaValue| {
                    let of = this.borrow::<Navi>()?.0;
                    let v = to_api(v, f.field_type(), f.name())?;
                    with(|api, _| api.set_navi_stat(of, f, v).map_err(api_error))
                });
            }
        }
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        // (A name the engine's stats haven't: the game's own.)
        methods.add_meta_method(MetaMethod::Index, |lua, this, key: Name| {
            State(StateOf::Stats(this.0)).with_state(&key, false, |s, schema, i| from_api(lua, s.get(schema, i).load(), &schema.field(i).ty))
        });
        methods.add_meta_method(MetaMethod::NewIndex, |_, this, (key, v): (Name, LuaValue)| {
            State(StateOf::Stats(this.0)).with_state(&key, true, |s, schema, i| assign(s, schema.place(i), v, &|| format!("stat `{}`", key.lossy())))
        });
    }
}

// ---- Vec3 ------------------------------------------------------------------------------------

/// A 16.16 fixed-point vector: three `i32`, wrapping on `+` and `-`.
/// Immutable, like a number.
#[derive(Clone, Copy)]
pub struct LVec3(pub Vec3);

impl UserData for LVec3 {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("x", |_, this| Ok(this.0.x));
        fields.add_field_method_get("y", |_, this| Ok(this.0.y));
        fields.add_field_method_get("z", |_, this| Ok(this.0.z));
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods
            .add_meta_function(MetaMethod::Add, |_, (a, b): (mlua::UserDataRef<LVec3>, mlua::UserDataRef<LVec3>)| {
                Ok(LVec3(a.0.wrapping_add(b.0)))
            });
        methods
            .add_meta_function(MetaMethod::Sub, |_, (a, b): (mlua::UserDataRef<LVec3>, mlua::UserDataRef<LVec3>)| {
                Ok(LVec3(a.0.wrapping_sub(b.0)))
            });
        methods.add_meta_method(MetaMethod::Eq, |_, this, other: AnyUserData| {
            Ok(other.borrow::<LVec3>().is_ok_and(|o| o.0 == this.0))
        });
        methods.add_meta_method(MetaMethod::ToString, |_, this, ()| {
            Ok(format!("Vec3({:#x}, {:#x}, {:#x})", this.0.x, this.0.y, this.0.z))
        });
    }
}

fn vec3_arg(v: Option<mlua::UserDataRef<LVec3>>) -> Vec3 {
    v.map_or(Vec3::default(), |p| p.0)
}

/// Spawn a kind (a definition, or the stand-in of one of the engine's).
fn spawn_kind_def(lua: &Lua, kind: LuaValue, pos: Vec3, at: SpawnAt) -> mlua::Result<LuaValue> {
    let o = with(|api, b| match b.def(&kind) {
        Some((Registry::Kind, h)) => api.spawn_def(h, pos, at).map_err(api_error),
        Some((r, _)) => Err(mlua::Error::runtime(format!("battle.spawn: a {r} is not a kind"))),
        None => Err(mlua::Error::runtime("battle.spawn: expected a kind definition")),
    })?;
    object_value(lua, o)
}

// ---- Libraries -------------------------------------------------------------------------------------

/// Add `name = function` to a library table.
macro_rules! lib_fn {
    ($lua:expr, $t:expr, $name:literal, $f:expr) => {
        $t.set($name, $lua.create_function($f)?)?;
    };
}

/// The keys of a table a library function makes on each call, made once:
/// a key the function makes itself is hashed and looked up anew each time.
/// (The table is made whole, `create_table_from`: each `raw_set` reaches
/// it anew.)
fn keys<const N: usize>(lua: &Lua, names: [&str; N]) -> mlua::Result<[mlua::LuaString; N]> {
    let mut out = Vec::with_capacity(N);
    for name in names {
        out.push(lua.create_string(name)?);
    }
    Ok(out.try_into().unwrap_or_else(|_| unreachable!("N keys")))
}

/// A field of a table argument, as an integer (0 when absent).
fn table_int(t: &mlua::Table, key: &str) -> mlua::Result<i64> {
    let v: LuaValue = t.raw_get(key)?;
    if v.is_nil() { Ok(0) } else { int(&v, key) }
}

/// Install `battle`, `field`, `dimming`, `navi_chip`, `obstacle`, `Vec3`
/// and `int`.
pub fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    g.set("battle", battle_lib(lua)?)?;
    g.set("field", field_lib(lua)?)?;
    g.set("dimming", dimming_lib(lua)?)?;
    g.set("obstacle", obstacle_lib(lua)?)?;

    let navi_chip = lua.create_table()?;
    lib_fn!(lua, navi_chip, "warp", |_, (user, out): (mlua::UserDataRef<Object>, bool)| {
        with(|api, _| Ok(api.navi_warp(user.0, out)))
    });
    lib_fn!(
        lua,
        navi_chip,
        "spring_anti_recovery",
        |lua, (user, damage, names_trap): (mlua::UserDataRef<Object>, LuaValue, Option<bool>)| {
            let damage = int(&damage, "damage")? as u32;
            let c = with(|api, _| Ok(api.spring_anti_recovery(user.0, damage, names_trap.unwrap_or(false))))?;
            object_value(lua, c)
        }
    );
    g.set("navi_chip", navi_chip)?;

    let vec3 = lua.create_table()?;
    let wrap = |v: LuaValue, what| -> mlua::Result<i32> { Ok(int(&v, what)? as i32) };
    lib_fn!(lua, vec3, "new", move |_, (x, y, z): (LuaValue, LuaValue, LuaValue)| {
        Ok(LVec3(Vec3 { x: wrap(x, "x")?, y: wrap(y, "y")?, z: wrap(z, "z")? }))
    });
    lib_fn!(lua, vec3, "px", move |_, (x, y, z): (LuaValue, LuaValue, LuaValue)| {
        Ok(LVec3(Vec3 { x: wrap(x, "x")? << 16, y: wrap(y, "y")? << 16, z: wrap(z, "z")? << 16 }))
    });
    vec3.set("zero", LVec3(Vec3::default()))?;
    g.set("Vec3", vec3)?;

    g.set("int", int_lib(lua)?)?;
    g.set("schema", schema_lib(lua)?)?;
    g.set("rules", rules_lib(lua)?)?;
    g.set("custom", custom_lib(lua)?)?;
    Ok(())
}

/// `schema`: what a state's or a setup's declaration takes beside type
/// names, variants and records (docs/design/rust-and-luau.md, step c1):
/// `schema.list(T, n)`, a list of up to `n` elements of type `T` (a type
/// name, a list of variants, a record's table or another list), and
/// `schema.role(name, T)`, a field of type `T` the engine knows by the
/// role `name` (a player's setup field: `PlayerFact`).
fn schema_lib(lua: &Lua) -> mlua::Result<mlua::Table> {
    let t = lua.create_table()?;
    lib_fn!(lua, t, "list", |lua, (of, max): (LuaValue, LuaValue)| {
        let max = int(&max, "schema.list's length")?;
        if !(1..=saito_content_api::MAX_LIST as i64).contains(&max) {
            return Err(mlua::Error::runtime(format!("schema.list holds 1 to {} elements, not {max}", saito_content_api::MAX_LIST)));
        }
        if !matches!(of, LuaValue::String(_) | LuaValue::Table(_)) {
            return Err(mlua::Error::runtime(format!("schema.list's elements are a type, not a {}", of.type_name())));
        }
        let list = lua.create_table()?;
        list.raw_set(saito_content_api::LIST_MARK, true)?;
        list.raw_set("of", of)?;
        list.raw_set("max", max)?;
        Ok(list)
    });
    lib_fn!(lua, t, "role", |lua, (role, of): (LuaValue, LuaValue)| {
        let LuaValue::String(role) = role else {
            return Err(mlua::Error::runtime(format!("schema.role's role is a name, not a {}", role.type_name())));
        };
        if !matches!(of, LuaValue::String(_) | LuaValue::Table(_)) {
            return Err(mlua::Error::runtime(format!("schema.role's field is a type, not a {}", of.type_name())));
        }
        let field = lua.create_table()?;
        field.raw_set(saito_content_api::ROLE_MARK, true)?;
        field.raw_set("role", role)?;
        field.raw_set("of", of)?;
        Ok(field)
    });
    Ok(t)
}

/// A chip code as the rules write it: a letter, `*`, or nil for the code
/// outside the alphabet (its number: A 0, `*` 26; none).
fn code_arg(v: &LuaValue, what: &str) -> mlua::Result<Option<u8>> {
    match v {
        LuaValue::Nil => Ok(None),
        LuaValue::String(s) => {
            let s = s.to_str()?.to_string();
            match s.as_bytes() {
                [b'*'] => Ok(Some(26)),
                [c] if c.is_ascii_uppercase() => Ok(Some(c - b'A')),
                _ => Err(mlua::Error::runtime(format!("{what}: {s:?} is not a chip code (A-Z or *)"))),
            }
        }
        other => Err(mlua::Error::runtime(format!("{what}: a code is a letter or nil, not {}", other.type_name()))),
    }
}

/// ... and as they read it.
fn code_letter(code: Option<u8>) -> Option<String> {
    code.map(|c| if c == 26 { "*".to_string() } else { ((b'A' + c) as char).to_string() })
}

/// `custom`: a side's custom screen, in the rules' custom hooks
/// (docs/design/rules-in-luau.md §4.4).
fn custom_lib(lua: &Lua) -> mlua::Result<mlua::Table> {
    let t = lua.create_table()?;
    lib_fn!(lua, t, "refuse", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_refuse(side).map_err(api_error))
    });
    lib_fn!(lua, t, "sacrifice", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_sacrifice(side).map_err(api_error))
    });
    lib_fn!(lua, t, "folder", |lua, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        let chips = with(|api, _| api.custom_folder(side).map_err(api_error))?;
        let list = lua.create_table()?;
        for (i, chip) in chips.into_iter().enumerate() {
            let v = match chip {
                Some((chip, code)) => {
                    let entry = lua.create_table()?;
                    entry.raw_set("chip", bound(|b| chip_value(b, Some(chip)))?)?;
                    entry.raw_set("code", code_letter(code))?;
                    LuaValue::Table(entry)
                }
                None => LuaValue::Boolean(false),
            };
            list.raw_set(i + 1, v)?;
        }
        Ok(list)
    });
    lib_fn!(lua, t, "set_folder", |_, (side, place, chip, code): (LuaValue, LuaValue, LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let place = match u8_arg(place, "place")? {
            n @ 1..=30 => n - 1,
            n => return Err(mlua::Error::runtime(format!("custom.set_folder: a place is 1 to 30, not {n}"))),
        };
        let chip = bound(|b| chip_arg(b, &chip, "chip"))?.ok_or_else(|| mlua::Error::runtime("custom.set_folder: no chip"))?;
        let code = code_arg(&code, "custom.set_folder")?;
        with(|api, _| api.custom_set_folder(side, place, chip, code).map_err(api_error))
    });
    lib_fn!(lua, t, "slot", |lua, (side, slot): (LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let slot = u8_arg(slot, "slot")?;
        let Some(s) = with(|api, _| api.custom_slot(side, slot).map_err(api_error))? else { return Ok(LuaValue::Nil) };
        let t = lua.create_table()?;
        t.raw_set("chip", bound(|b| chip_value(b, Some(s.chip)))?)?;
        t.raw_set("code", code_letter(s.code))?;
        t.raw_set("place", s.place.map(|p| p as i64 + 1))?;
        t.raw_set("regular", s.regular)?;
        t.raw_set("picked", s.picked)?;
        t.raw_set("listed", s.listed)?;
        Ok(LuaValue::Table(t))
    });
    lib_fn!(lua, t, "picks", |lua, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        let picks = with(|api, _| api.custom_picks(side).map_err(api_error))?;
        lua.create_sequence_from(picks)
    });
    lib_fn!(lua, t, "swap_folder", |_, (side, a, b): (LuaValue, LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let place = |v: &LuaValue, what: &str| -> mlua::Result<u8> {
            let n = int(v, what)?;
            if !(1..=30).contains(&n) {
                return Err(mlua::Error::runtime(format!("custom.swap_folder: {what} is a place of the folder, 1 to 30, not {n}")));
            }
            Ok((n - 1) as u8)
        };
        let (a, b) = (place(&a, "a")?, place(&b, "b")?);
        with(|api, _| api.custom_swap_folder(side, a, b).map_err(api_error))
    });
    lib_fn!(
        lua,
        t,
        "offer",
        |_, (side, slot, chip, code, what): (LuaValue, LuaValue, LuaValue, LuaValue, Option<mlua::Table>)| {
            let side = u8_arg(side, "side")? & 1;
            let slot = u8_arg(slot, "slot")?;
            let chip = bound(|b| chip_arg(b, &chip, "chip"))?.ok_or_else(|| mlua::Error::runtime("custom.offer: no chip"))?;
            let code = code_arg(&code, "custom.offer")?;
            // (What the offer says of itself: no marks, listed, not shading.)
            let (mut marks, mut listed, mut shades) = (0, true, false);
            if let Some(what) = what {
                marks = what.raw_get::<Option<LuaValue>>("marks")?.map(|m| u8_arg(m, "marks")).transpose()?.unwrap_or(0);
                listed = what.raw_get::<Option<bool>>("listed")?.unwrap_or(true);
                shades = what.raw_get::<Option<bool>>("shades")?.unwrap_or(false);
            }
            with(|api, _| api.custom_offer(side, slot, chip, code, marks, listed, shades).map_err(api_error))
        }
    );
    lib_fn!(lua, t, "hand_size", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_hand_size(side).map_err(api_error))
    });
    lib_fn!(lua, t, "redeal", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_redeal(side).map_err(api_error))
    });
    lib_fn!(lua, t, "start_add", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_start_add(side).map_err(api_error))
    });
    lib_fn!(lua, t, "confirm_add", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_confirm_add(side).map_err(api_error))
    });
    lib_fn!(lua, t, "cancel_add", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_cancel_add(side).map_err(api_error))
    });
    lib_fn!(lua, t, "is_adding", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_is_adding(side).map_err(api_error))
    });
    lib_fn!(lua, t, "add_bonus", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_add_bonus(side).map_err(api_error))
    });
    lib_fn!(lua, t, "set_add_bonus", |_, (side, bonus): (LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let bonus = u8_arg(bonus, "bonus")?;
        with(|api, _| api.custom_set_add_bonus(side, bonus).map_err(api_error))
    });
    lib_fn!(lua, t, "reset_class_uses", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| {
            api.custom_reset_class_uses(side);
            Ok(())
        })
    });
    lib_fn!(lua, t, "last_pick_is_chip", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_last_pick_is_chip(side).map_err(api_error))
    });
    lib_fn!(lua, t, "cursor_state", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_cursor_state(side).map_err(api_error))
    });
    // (A button, a window or a form a call names is the rules': only their
    // calls make it.)
    let own = |what: &str| -> mlua::Result<()> { rules_ctx(what).map(|_| ()) };
    let chip_or_nil = |v: &LuaValue, what: &str| -> mlua::Result<Option<saito_content_api::ChipHandle>> {
        if v.is_nil() { Ok(None) } else { Ok(Some(saito_content_api::ChipHandle(bound(|b| def_arg(b, v, Registry::Chip, what))?))) }
    };
    let form_or_nil = |v: &LuaValue, what: &str| -> mlua::Result<Option<saito_content_api::FormHandle>> {
        if v.is_nil() { Ok(None) } else { Ok(Some(saito_content_api::FormHandle(bound(|b| def_arg(b, v, Registry::Form, what))?))) }
    };
    lib_fn!(lua, t, "pick", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_pick(side).map_err(api_error))
    });
    lib_fn!(lua, t, "play", |_, (side, sound): (LuaValue, String)| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_play(side, &sound).map_err(api_error))
    });
    lib_fn!(lua, t, "play_sound", |_, (side, id): (LuaValue, LuaValue)| {
        let (side, id) = (u8_arg(side, "side")? & 1, sound_arg(id)?);
        with(|api, _| api.custom_play_sound(side, id).map_err(api_error))
    });
    lib_fn!(lua, t, "set_column_icon", move |_, (side, chip): (LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let chip = chip_or_nil(&chip, "custom.set_column_icon")?;
        with(|api, _| api.custom_set_column_icon(side, chip).map_err(api_error))
    });
    lib_fn!(lua, t, "open_window", move |_, (side, window, ticks): (LuaValue, String, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        own("custom.open_window")?;
        let ticks = if ticks.is_nil() { 0 } else { int(&ticks, "ticks")? as u16 };
        with(|api, _| api.custom_open_window(side, &window, ticks).map_err(api_error))
    });
    lib_fn!(lua, t, "window_tick", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_window_tick(side).map_err(api_error))
    });
    lib_fn!(lua, t, "shake", |_, (side, magnitude, ticks): (LuaValue, LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let (magnitude, ticks) = (int(&magnitude, "magnitude")? as u16, int(&ticks, "ticks")? as u16);
        with(|api, _| api.custom_shake(side, magnitude, ticks).map_err(api_error))
    });
    lib_fn!(lua, t, "frame", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_frame(side).map_err(api_error))
    });
    lib_fn!(lua, t, "set_frame", |_, (side, frame): (LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let frame = int(&frame, "frame")? as u32;
        with(|api, _| api.custom_set_frame(side, frame).map_err(api_error))
    });
    lib_fn!(lua, t, "spin", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_spin(side).map_err(api_error))
    });
    lib_fn!(lua, t, "fade", |_, (side, mode, speed): (LuaValue, String, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let speed = int(&speed, "speed")? as u8;
        with(|api, _| api.custom_fade(side, &mode, speed).map_err(api_error))
    });
    lib_fn!(lua, t, "set_face", move |_, (side, form): (LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let form = form_or_nil(&form, "custom.set_face")?;
        with(|api, _| api.custom_set_face(side, form).map_err(api_error))
    });
    lib_fn!(lua, t, "pick_first", move |_, (side, icon): (LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let icon = chip_or_nil(&icon, "custom.pick_first")?;
        with(|api, _| api.custom_pick_first(side, icon).map_err(api_error))
    });
    lib_fn!(lua, t, "set_button_state", move |_, (side, button, state): (LuaValue, String, String)| {
        let side = u8_arg(side, "side")? & 1;
        own("custom.set_button_state")?;
        with(|api, _| api.custom_set_button_state(side, &button, &state).map_err(api_error))
    });
    lib_fn!(lua, t, "update_availability", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_update_availability(side).map_err(api_error))
    });
    lib_fn!(lua, t, "draw_emblem", |_, (side, x): (LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let x = int(&x, "x")? as u32;
        with(|api, _| api.custom_draw_emblem(side, x).map_err(api_error))
    });
    // `by`: the rules' button or window whose pick holds the form.
    lib_fn!(lua, t, "set_form", move |_, (side, by, form, turns, alternate): (LuaValue, String, LuaValue, Option<LuaValue>, Option<bool>)| {
        let side = u8_arg(side, "side")? & 1;
        own("custom.set_form")?;
        let form = form_or_nil(&form, "custom.set_form")?;
        let turns = match turns {
            Some(v) if !v.is_nil() => int(&v, "turns")? as u8,
            _ => 0,
        };
        with(|api, _| api.custom_set_form(side, &by, form, turns, alternate.unwrap_or(false)).map_err(api_error))
    });
    lib_fn!(lua, t, "last_pick", |lua, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        let Some(p) = with(|api, _| api.custom_last_pick(side).map_err(api_error))? else { return Ok(LuaValue::Nil) };
        let t = lua.create_table()?;
        t.raw_set("slot", p.slot)?;
        t.raw_set("chip", bound(|b| chip_value(b, Some(p.chip)))?)?;
        t.raw_set("regular", p.regular)?;
        t.raw_set("navi_chip", p.navi_chip)?;
        t.raw_set("attached", p.attached)?;
        Ok(LuaValue::Table(t))
    });
    lib_fn!(lua, t, "attach_to_last_pick", move |_, (side, button, modifiers): (LuaValue, String, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        own("custom.attach_to_last_pick")?;
        let modifiers = u8_arg(modifiers, "modifiers")?;
        with(|api, _| api.custom_attach_to_last_pick(side, &button, modifiers).map_err(api_error))
    });
    lib_fn!(lua, t, "hold_last_pick", move |_, (side, button): (LuaValue, String)| {
        let side = u8_arg(side, "side")? & 1;
        own("custom.hold_last_pick")?;
        with(|api, _| api.custom_hold_last_pick(side, &button).map_err(api_error))
    });
    lib_fn!(lua, t, "held_pick", move |_, (side, button): (LuaValue, String)| {
        let side = u8_arg(side, "side")? & 1;
        own("custom.held_pick")?;
        let chip = with(|api, _| api.custom_held_pick(side, &button).map_err(api_error))?;
        bound(|b| chip_value(b, chip))
    });
    lib_fn!(lua, t, "set_held_icon", move |_, (side, button, shown): (LuaValue, String, bool)| {
        let side = u8_arg(side, "side")? & 1;
        own("custom.set_held_icon")?;
        with(|api, _| api.custom_set_held_icon(side, &button, shown).map_err(api_error))
    });
    lib_fn!(lua, t, "trade_last_pick", move |_, (side, button): (LuaValue, String)| {
        let side = u8_arg(side, "side")? & 1;
        own("custom.trade_last_pick")?;
        with(|api, _| api.custom_trade_last_pick(side, &button).map_err(api_error))
    });
    lib_fn!(lua, t, "fading", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_fading(side).map_err(api_error))
    });
    lib_fn!(lua, t, "form_taken", move |_, (side, by): (LuaValue, String)| {
        let side = u8_arg(side, "side")? & 1;
        own("custom.form_taken")?;
        with(|api, _| api.custom_form_taken(side, &by).map_err(api_error))
    });
    lib_fn!(lua, t, "full", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_full(side).map_err(api_error))
    });
    lib_fn!(lua, t, "button_picked", move |_, (side, button): (LuaValue, String)| {
        let side = u8_arg(side, "side")? & 1;
        own("custom.button_picked")?;
        with(|api, _| api.custom_button_picked(side, &button).map_err(api_error))
    });
    lib_fn!(lua, t, "draw_window", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_draw_window(side).map_err(api_error))
    });
    lib_fn!(lua, t, "draw_regular", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_draw_regular(side).map_err(api_error))
    });
    lib_fn!(lua, t, "draw_cursor", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_draw_cursor(side).map_err(api_error))
    });
    lib_fn!(lua, t, "button_uses", |_, (side, button): (LuaValue, String)| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_button_uses(side, &button).map_err(api_error))
    });
    lib_fn!(lua, t, "set_button_uses", |_, (side, button, uses): (LuaValue, String, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let uses = u8_arg(uses, "uses")?;
        with(|api, _| api.custom_set_button_uses(side, &button, uses).map_err(api_error))
    });
    lib_fn!(lua, t, "draw_held", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_draw_held(side).map_err(api_error))
    });
    lib_fn!(lua, t, "show_chip_window", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_show_chip_window(side).map_err(api_error))
    });
    lib_fn!(lua, t, "set_form_list_tab", |_, (side, on): (LuaValue, bool)| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_set_form_list_tab(side, on).map_err(api_error))
    });
    lib_fn!(lua, t, "refresh_buttons", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| api.custom_refresh_buttons(side).map_err(api_error))
    });
    lib_fn!(lua, t, "player", |lua, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        let p = with(|api, _| api.custom_player(side).map_err(api_error))?;
        let t = lua.create_table()?;
        t.raw_set("emotion", p.emotion.as_str())?;
        t.raw_set("random_battle", p.random_battle)?;
        t.raw_set("member", p.member)?;
        Ok(t)
    });
    Ok(t)
}

/// `rules`: what the game's rules' own calls reach (docs/design/
/// rules-in-luau.md §4.5, §5.3): their state and the player's setup, of
/// the side they were called for, and that side.
fn rules_lib(lua: &Lua) -> mlua::Result<mlua::Table> {
    let t = lua.create_table()?;
    lib_fn!(lua, t, "state", |lua, ()| state_handle(lua, StateOf::Rules(rules_ctx("rules.state")?)));
    lib_fn!(lua, t, "setup", |lua, ()| state_handle(lua, StateOf::Setup(rules_ctx("rules.setup")?)));
    // The rules' state of side `side`, for a game's rules alone (its API
    // module, docs/design/rules-in-luau.md, As built S8): the game's API
    // reaches what its rules keep (EXE6's bug frags) for its chips, which
    // never call it themselves.
    lib_fn!(lua, t, "state_of", |lua, side: LuaValue| {
        rules_only(lua, "rules.state_of", "state")?;
        state_handle(lua, StateOf::Rules(RulesCtx { side: u8_arg(side, "side")? & 1 }))
    });
    // Side `side`'s player's setup of the rules, read-only, likewise a
    // game's rules' alone (its API module: EXE6's and EXE5's navi level,
    // the rules' `level`).
    lib_fn!(lua, t, "setup_of", |lua, side: LuaValue| {
        rules_only(lua, "rules.setup_of", "setup")?;
        state_handle(lua, StateOf::Setup(RulesCtx { side: u8_arg(side, "side")? & 1 }))
    });
    // Whether the engine calls a hook of side `side`'s rules.
    lib_fn!(lua, t, "listen", |lua, (side, hook, on): (LuaValue, Name, bool)| {
        rules_only(lua, "rules.listen", "hooks")?;
        let side = u8_arg(side, "side")? & 1;
        let hook = named(&hook, "rules hook", saito_content_api::RulesHook::named)?;
        with(|api, _| api.listen(side, hook, on).map_err(api_error))
    });
    // The panel kinds `navi_panel` is called on, for side `side`.
    lib_fn!(lua, t, "listen_panels", |lua, (side, kinds): (LuaValue, mlua::Table)| {
        rules_only(lua, "rules.listen_panels", "hooks")?;
        let side = u8_arg(side, "side")? & 1;
        let mut mask = 0u128;
        for name in kinds.sequence_values::<String>() {
            let name = name?;
            let kind = with(|api, _| Ok(api.panel_type_named(&name)))?
                .ok_or_else(|| mlua::Error::runtime(format!("rules.listen_panels: {name:?} is no panel type")))?;
            if kind >= 128 {
                return Err(mlua::Error::runtime(format!("rules.listen_panels: panel type {name:?} is number {kind}, past 127")));
            }
            mask |= 1 << kind;
        }
        with(|api, _| api.listen_panels(side, mask).map_err(api_error))
    });
    Ok(t)
}

/// A call only a game's rules make (a module under rules/: its API module).
fn rules_only(lua: &Lua, what: &str, reaches: &str) -> mlua::Result<()> {
    // (The caller's module as `define::caller` names it, read in place: the
    // chunk's name at stack level 1, as mlua's `inspect_stack` and `source`
    // read it.)
    let mut ar: mlua::ffi::lua_Debug = unsafe { std::mem::zeroed() };
    // SAFETY: the running state, level 1, what `s` fills in: its chunk's
    // name, a NUL-terminated string that lives as long as the function's
    // prototype.
    let found = unsafe { mlua::ffi::lua_getinfo(lua.state(), 1, c"s".as_ptr(), &mut ar) } != 0 && !ar.source.is_null();
    if found {
        let bytes = unsafe { std::ffi::CStr::from_ptr(ar.source) }.to_bytes();
        // (As `from_utf8_lossy` reads it, its quicker check first.)
        let source = std::str::from_utf8(bytes).map_or_else(|_| String::from_utf8_lossy(bytes), std::borrow::Cow::Borrowed);
        // (`trim_end_matches(".luau")`, without its searcher's setup.)
        let mut module = source.trim_start_matches('@');
        while let Some(m) = module.strip_suffix(".luau") {
            module = m;
        }
        if saito_content_api::keys::local(module).starts_with("rules/") {
            return Ok(());
        }
    }
    let caller = crate::define::caller(lua);
    Err(mlua::Error::runtime(format!(
        "{caller}: {what} is a game's rules' (a module under rules/, its API module): content reaches the rules' {reaches} through the game's API"
    )))
}

fn battle_lib(lua: &Lua) -> mlua::Result<mlua::Table> {
    let t = lua.create_table()?;
    lib_fn!(lua, t, "dimmed", |_, ()| with(|api, _| Ok(api.is_dimmed())));
    lib_fn!(lua, t, "battle_time", |_, ()| with(|api, _| Ok(api.battle_time())));
    lib_fn!(lua, t, "set_dimmed", |_, on: bool| with(|api, _| Ok(api.set_dimmed(on))));
    lib_fn!(
        lua,
        t,
        "spawn_navi",
        |lua, (identity, x, y, side, summoner): (LuaValue, LuaValue, LuaValue, LuaValue, LuaValue)| {
            let p = panel(x, y)?;
            let side = u8_arg(side, "side")?;
            let summoner = object_arg(&summoner, "summoner")?;
            let o = with(|api, b| {
                let identity = saito_content_api::IdentityHandle(def_arg(b, &identity, Registry::Identity, "battle.spawn_navi")?);
                api.spawn_navi(identity, p, side, summoner).map_err(api_error)
            })?;
            object_value(lua, o)
        }
    );
    lib_fn!(lua, t, "paused", |_, ()| with(|api, _| Ok(api.is_paused())));
    lib_fn!(lua, t, "over", |_, ()| with(|api, _| Ok(api.is_battle_over())));
    lib_fn!(lua, t, "time_up", |_, ()| with(|api, _| Ok(api.is_time_up())));
    lib_fn!(lua, t, "cycle", |_, which: LuaValue| {
        let which = u8_arg(which, "which")?;
        if !matches!(which, 1 | 2) {
            return Err(mlua::Error::runtime(format!("battle.cycle({which}): the battle has counts 1 and 2")));
        }
        with(|api, _| Ok(api.cycle(which)))
    });
    lib_fn!(lua, t, "weakness", |_, (receiver, hitter): (LuaValue, LuaValue)| {
        let (receiver, hitter) = (u8_arg(receiver, "receiver")?, u8_arg(hitter, "hitter")?);
        if receiver > 5 || hitter > 5 {
            return Err(mlua::Error::runtime(format!("battle.weakness({receiver}, {hitter}): elements are 0 to 5")));
        }
        with(|api, _| Ok(api.weakness(receiver, hitter)))
    });
    lib_fn!(lua, t, "lose_round", |_, side: u8| with(|api, _| {
        api.lose_round(side & 1);
        Ok(())
    }));
    lib_fn!(lua, t, "next_chip_damages", |_, user: mlua::UserDataRef<Object>| {
        with(|api, _| Ok(api.next_chip_damages(user.0)))
    });
    for &f in BattleInfo::ALL {
        t.set(
            f.name(),
            lua.create_function(move |lua, ()| {
                let v = with(|api, _| Ok(api.battle_info(f)))?;
                from_api(lua, v, f.field_type())
            })?,
        )?;
    }
    lib_fn!(lua, t, "play_sound", |_, id: LuaValue| {
        let id = sound_arg(id)?;
        with(|api, _| Ok(api.play_sound(id)))
    });
    lib_fn!(lua, t, "play_sound_for", |_, (side, id): (LuaValue, LuaValue)| {
        let (side, id) = (u8_arg(side, "side")? & 1, sound_arg(id)?);
        with(|api, _| Ok(api.play_sound_for(side, id)))
    });
    lib_fn!(lua, t, "warn", |_, (id, at, side): (LuaValue, Option<mlua::UserDataRef<LVec3>>, Option<LuaValue>)| {
        let id = match id {
            LuaValue::Nil => None,
            v => Some(sound_arg(v)?),
        };
        let side = side.map(|s| u8_arg(s, "side")).transpose()?.map(|s| s & 1);
        with(|api, _| Ok(api.warn(id, at.map(|p| p.0), side)))
    });
    lib_fn!(lua, t, "show_hp", |_, (o, spec): (mlua::UserDataRef<Object>, mlua::Table)| {
        let offset = |key: &str| -> mlua::Result<i8> {
            match spec.get::<LuaValue>(key)? {
                LuaValue::Nil => Ok(0),
                v => {
                    let n = int(&v, key)?;
                    i8::try_from(n).map_err(|_| mlua::Error::runtime(format!("battle.show_hp: {key} {n} is past a signed byte")))
                }
            }
        };
        let (dx, dy) = (offset("dx")?, offset("dy")?);
        let damage = spec.get::<Option<bool>>("damage")?.unwrap_or(false);
        let console = match spec.get::<LuaValue>("console")? {
            LuaValue::Nil => None,
            v => Some(side_arg(v)?),
        };
        with(|api, _| Ok(api.show_hp(o.0, dx, dy, damage, console)))
    });
    lib_fn!(lua, t, "hide_hp", |_, o: mlua::UserDataRef<Object>| with(|api, _| Ok(api.hide_hp(o.0))));
    lib_fn!(lua, t, "show_die_bomb", |_, (side, mult, roll): (LuaValue, LuaValue, LuaValue)| {
        let (side, mult, roll) = (u8_arg(side, "side")? & 1, u16_arg(mult, "mult")?, u8_arg(roll, "roll")?);
        with(|api, _| Ok(api.show_die_bomb(side, mult, roll)))
    });
    lib_fn!(lua, t, "hide_die_bomb", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| Ok(api.hide_die_bomb(side)))
    });
    lib_fn!(lua, t, "shake_camera", |_, (magnitude, ticks): (LuaValue, LuaValue)| {
        let (magnitude, ticks) = (u16_arg(magnitude, "magnitude")?, u16_arg(ticks, "ticks")?);
        if magnitude > 3 {
            return Err(mlua::Error::runtime(format!("camera shake magnitude {magnitude} reads past byte_8030284")));
        }
        with(|api, _| Ok(api.shake_camera(magnitude, ticks)))
    });
    lib_fn!(lua, t, "shake_camera_secondary", |_, (magnitude, ticks): (LuaValue, LuaValue)| {
        let (magnitude, ticks) = (u16_arg(magnitude, "magnitude")?, u16_arg(ticks, "ticks")?);
        if magnitude > 3 {
            return Err(mlua::Error::runtime(format!("camera shake magnitude {magnitude} reads past byte_8030284")));
        }
        with(|api, _| Ok(api.shake_camera_secondary(magnitude, ticks)))
    });
    lib_fn!(lua, t, "set_shake_through_pause", |_, on: bool| with(|api, _| Ok(api.set_shake_through_pause(on))));
    lib_fn!(lua, t, "set_chips_enabled", |_, (side, on): (LuaValue, bool)| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| Ok(api.set_chips_enabled(side, on)))
    });
    lib_fn!(lua, t, "burst", |lua, navi: mlua::UserDataRef<Object>| {
        let o = with(|api, _| Ok(api.spawn_burst(navi.0)))?;
        object_value(lua, o)
    });
    lib_fn!(lua, t, "screen_fade", |_, (fade, speed): (Name, LuaValue)| {
        let fade = named(&fade, "screen fade", ScreenFade::from_name)?;
        let speed = u8_arg(speed, "fade speed")?;
        with(|api, _| Ok(api.screen_fade(fade, speed)))
    });
    lib_fn!(lua, t, "hud", |lua, (field, side): (Name, LuaValue)| {
        let f = named(&field, "HUD field", HudField::from_name)?;
        let side = side_arg(side)?;
        let v = with(|api, _| Ok(api.hud(f, side)))?;
        from_api(lua, v, f.field_type())
    });
    lib_fn!(lua, t, "set_hud", |_, (field, value, side): (Name, LuaValue, Option<LuaValue>)| {
        let f = named(&field, "HUD field", HudField::from_name)?;
        let v = to_api(value, f.field_type(), f.name())?;
        let side = side.filter(|s| !s.is_nil()).map(side_arg).transpose()?;
        with(|api, _| api.set_hud(f, side, v).map_err(api_error))
    });
    lib_fn!(lua, t, "navi", |lua, side: LuaValue| navi_handle(lua, saito_content_api::StatsOf::side(u8_arg(side, "side")?)));
    lib_fn!(lua, t, "member", |lua, (side, m): (LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let m = u8_arg(m, "member")?;
        let count = with(|api, _| Ok(api.party(side).count))?;
        (m < count).then(|| navi_handle(lua, saito_content_api::StatsOf { side, member: Some(m) })).transpose()
    });
    lib_fn!(lua, t, "mic_level", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| Ok(api.mic_level(side)))
    });
    let party_keys = keys(lua, ["count", "active", "switches"])?;
    lib_fn!(lua, t, "party", move |lua, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        let p = with(|api, _| Ok(api.party(side)))?;
        let [count, active, switches] = &party_keys;
        lua.create_table_from([(count, p.count), (active, p.active), (switches, p.switches)])
    });
    lib_fn!(lua, t, "join_party", |lua, (side, navi): (LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let m = with(|api, b| match b.def(&navi) {
            Some((Registry::Navi, h)) => api.join_party(side, h).map_err(api_error),
            _ => Err(mlua::Error::runtime("battle.join_party: expected a navi definition")),
        })?;
        navi_handle(lua, saito_content_api::StatsOf { side, member: Some(m) })
    });
    lib_fn!(lua, t, "emotion", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| Ok(api.emotion(side)))
    });
    lib_fn!(lua, t, "set_mood", |_, (side, mood): (LuaValue, LuaValue)| {
        let (side, mood) = (u8_arg(side, "side")? & 1, u8_arg(mood, "mood")?);
        with(|api, _| Ok(api.set_mood(side, mood)))
    });
    // The folder a tool asks the rules to check (`folder_check`): { side,
    // chips = { { chip = <the definition>, code = "A" } }, regular = n?,
    // tags = { a, b }?, complete } (entries counting from 1), or nil.
    lib_fn!(lua, t, "checked_folder", |lua, ()| {
        let Some(f) = with(|api, _| Ok(api.checked_folder()))? else { return Ok(LuaValue::Nil) };
        let out = lua.create_table()?;
        out.raw_set("side", f.side)?;
        let chips = lua.create_table()?;
        for (i, (chip, code)) in f.chips.iter().enumerate() {
            let entry = lua.create_table()?;
            entry.raw_set("chip", bound(|b| b.def_value(Registry::Chip, *chip))?)?;
            let letter = if *code == 26 { "*".to_string() } else { ((b'A' + code) as char).to_string() };
            entry.raw_set("code", letter)?;
            chips.raw_set(i + 1, entry)?;
        }
        out.raw_set("chips", chips)?;
        if let Some(r) = f.regular {
            out.raw_set("regular", r as i64 + 1)?;
        }
        if let Some((a, b)) = f.tags {
            out.raw_set("tags", lua.create_sequence_from([a as i64 + 1, b as i64 + 1])?)?;
        }
        out.raw_set("complete", f.complete)?;
        if !f.offered.is_empty() {
            let offered = lua.create_table()?;
            for (i, chip) in f.offered.iter().enumerate() {
                offered.raw_set(i + 1, bound(|b| b.def_value(Registry::Chip, *chip))?)?;
            }
            out.raw_set("offered", offered)?;
        }
        Ok(LuaValue::Table(out))
    });
    // A definition's name in the content's own strings, else its key: for
    // what the rules say to a tool (`validate`).
    lib_fn!(lua, t, "name", |_, def: LuaValue| {
        let (registry, h) = bound(|b| Ok(b.def(&def)))?.ok_or_else(|| mlua::Error::runtime("battle.name takes a definition"))?;
        with(|api, _| Ok(api.def_name(registry, h)))
    });
    lib_fn!(lua, t, "side_special", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| Ok(api.side_special(side).name()))
    });
    lib_fn!(lua, t, "take_over", |_, (side, ticks): (LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let ticks = int(&ticks, "ticks")? as u16;
        with(|api, _| {
            api.take_over(side, ticks);
            Ok(())
        })
    });
    lib_fn!(lua, t, "end_takeover", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| {
            api.end_takeover(side);
            Ok(())
        })
    });
    lib_fn!(lua, t, "takeover_ticks", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| Ok(api.takeover_ticks(side)))
    });
    lib_fn!(lua, t, "player", |lua, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        let p = with(|api, _| Ok(api.player(side)))?;
        object_value(lua, p)
    });
    lib_fn!(lua, t, "sees", |_, (viewer, side): (LuaValue, LuaValue)| {
        let (viewer, side) = (side_arg(viewer)?, u8_arg(side, "side")?);
        with(|api, _| Ok(api.sees(viewer, side)))
    });
    lib_fn!(lua, t, "alive_actor_slot", |lua, (side, i): (LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let i = int(&i, "slot")?;
        if !(1..=4).contains(&i) {
            return Err(mlua::Error::runtime("battle.alive_actor_slot: a side has slots 1 to 4"));
        }
        let o = with(|api, _| Ok(api.alive_actor_slot(side, (i - 1) as u8)))?;
        object_value(lua, o)
    });
    lib_fn!(lua, t, "alive_count", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| Ok(api.alive_count(side)))
    });
    lib_fn!(lua, t, "set_alive_count", |_, (side, n): (LuaValue, LuaValue)| {
        let (side, n) = (u8_arg(side, "side")? & 1, u8_arg(n, "count")?);
        with(|api, _| Ok(api.set_alive_count(side, n)))
    });
    lib_fn!(lua, t, "alive_actors", |lua, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        let list = with(|api, _| Ok(api.alive_actors(side)))?;
        object_list(lua, list)
    });
    lib_fn!(lua, t, "tracked", |lua, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        let o = with(|api, _| Ok(api.tracked(side)))?;
        object_value(lua, o)
    });
    lib_fn!(lua, t, "objects_of", |lua, kind: LuaValue| {
        let list = with(|api, b| match b.def(&kind) {
            Some((Registry::Kind, h)) => Ok(api.objects_of_kind(h)),
            Some((r, _)) => Err(mlua::Error::runtime(format!("battle.objects_of: a {r} is not a kind"))),
            None => Err(mlua::Error::runtime("battle.objects_of: expected a kind definition")),
        })?;
        object_list(lua, list)
    });
    lib_fn!(lua, t, "rng", |_, ()| with(|api, _| Ok(api.rng())));
    lib_fn!(lua, t, "rng_positive", |_, ()| with(|api, _| Ok(api.rng_positive())));
    lib_fn!(lua, t, "console_rng_positive", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| Ok(api.console_rng_positive(side)))
    });
    // A shuffle's new order, as a list of 1-based indices.
    fn count(v: &LuaValue, what: &str) -> mlua::Result<usize> {
        usize::try_from(int(v, what)?).map_err(|_| mlua::Error::runtime(format!("{what} is a count, 0 or more")))
    }
    lib_fn!(lua, t, "shuffle_order", |lua, (n, rounds): (LuaValue, LuaValue)| {
        let (n, rounds) = (count(&n, "n")?, count(&rounds, "rounds")?);
        let order = with(|api, _| api.shuffle_order(n, rounds).map_err(api_error))?;
        lua.create_sequence_from(order.into_iter().map(|i| i + 1))
    });
    lib_fn!(lua, t, "console_shuffle_order", |lua, (side, n, rounds): (LuaValue, LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let (n, rounds) = (count(&n, "n")?, count(&rounds, "rounds")?);
        let order = with(|api, _| api.console_shuffle_order(side, n, rounds).map_err(api_error))?;
        lua.create_sequence_from(order.into_iter().map(|i| i + 1))
    });
    lib_fn!(lua, t, "jitter", |_, (mask, pos): (LuaValue, mlua::UserDataRef<LVec3>)| {
        let mask = int(&mask, "mask")? as u32;
        with(|api, _| Ok(LVec3(api.jitter(mask, pos.0))))
    });
    lib_fn!(lua, t, "hand_cursor", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| Ok(api.hand_cursor(side)))
    });
    lib_fn!(lua, t, "advance_hand", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| Ok(api.advance_hand(side)))
    });
    lib_fn!(lua, t, "hand_remaining", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| Ok(api.hand_remaining(side)))
    });
    lib_fn!(lua, t, "push_hand_chip", |_, (side, chip, damage, atk, chg): (LuaValue, LuaValue, LuaValue, Option<LuaValue>, Option<LuaValue>)| {
        let side = u8_arg(side, "side")? & 1;
        let chip = bound(|b| chip_arg(b, &chip, "battle.push_hand_chip's chip"))?
            .ok_or_else(|| mlua::Error::runtime("battle.push_hand_chip: a chip, not nil"))?;
        let damage = u16_arg(damage, "damage")?;
        let atk = match atk { Some(v) if !v.is_nil() => u16_arg(v, "attack_bonus")?, _ => 0 };
        let chg = match chg { Some(v) if !v.is_nil() => u16_arg(v, "charge_bonus")?, _ => 0 };
        with(|api, _| api.push_hand_chip(side, chip, damage, atk, chg).map_err(api_error))
    });
    lib_fn!(lua, t, "side_gauge", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| Ok(api.side_gauge(side)))
    });
    lib_fn!(lua, t, "set_side_gauge", |_, (side, n): (LuaValue, LuaValue)| {
        let (side, n) = (u8_arg(side, "side")? & 1, u16_arg(n, "gauge")?);
        with(|api, _| Ok(api.set_side_gauge(side, n)))
    });
    lib_fn!(lua, t, "gauge_rate", |_, ()| with(|api, _| Ok(api.gauge_rate())));
    lib_fn!(lua, t, "side_input", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| Ok(api.side_input(side)))
    });
    lib_fn!(lua, t, "player_folder", |lua, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        let chips = with(|api, _| Ok(api.player_folder(side)))?;
        let out = lua.create_table_with_capacity(chips.len(), 0)?;
        for (i, chip) in chips.into_iter().enumerate() {
            out.raw_set(i + 1, bound(|b| chip_value(b, Some(chip)))?)?;
        }
        Ok(out)
    });
    lib_fn!(lua, t, "practice_folder_order", |_, ()| with(|api, _| Ok(api.practice_folder_order())));
    lib_fn!(lua, t, "practice_freeze_ai", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| Ok(api.practice_freeze_ai(side)))
    });
    lib_fn!(lua, t, "take_practice_deck_change", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| Ok(api.take_practice_deck_change(side)))
    });
    lib_fn!(lua, t, "practice_catalog", |lua, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        let Some((chips, remaining)) = with(|api, _| Ok(api.practice_catalog(side)))? else {
            return Ok((None, 0));
        };
        let out = lua.create_table_with_capacity(3, 0)?;
        for (i, chip) in chips.into_iter().enumerate() {
            out.raw_set(i + 1, bound(|b| chip_value(b, chip))?)?;
        }
        Ok((Some(out), remaining))
    });
    lib_fn!(lua, t, "consume_practice_slot", |_, (side, slot): (LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let slot = u8_arg(slot, "slot")?;
        with(|api, _| Ok(api.consume_practice_slot(side, slot)))
    });
    lib_fn!(lua, t, "shuffle_practice_catalog", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| Ok(api.shuffle_practice_catalog(side)))
    });
    lib_fn!(lua, t, "set_real_op_hud", |_, (side, spec): (LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let hud = match spec {
            LuaValue::Nil => None,
            LuaValue::Table(tbl) => {
                let mut slots = [None; 3];
                if let LuaValue::Table(st) = tbl.raw_get::<LuaValue>("slots")? {
                    for (i, slot) in slots.iter_mut().enumerate() {
                        let v: LuaValue = st.raw_get(i + 1)?;
                        *slot = bound(|b| chip_arg(b, &v, "real_op_hud slot"))?;
                    }
                }
                let cursor = match tbl.raw_get::<LuaValue>("cursor")? {
                    LuaValue::Nil => 0,
                    v => u8_arg(v, "cursor")?.min(2),
                };
                let deck_remaining = match tbl.raw_get::<LuaValue>("deck_remaining")? {
                    LuaValue::Nil => 0,
                    v => u8_arg(v, "deck_remaining")?,
                };
                let shuffling = matches!(tbl.raw_get::<LuaValue>("shuffling")?, LuaValue::Boolean(true));
                let pa_mode = matches!(tbl.raw_get::<LuaValue>("pa_mode")?, LuaValue::Boolean(true));
                let pa_count = match tbl.raw_get::<LuaValue>("pa_count")? {
                    LuaValue::Nil => 0,
                    v => u8_arg(v, "pa_count")?,
                };
                let stance = match tbl.raw_get::<LuaValue>("stance")? {
                    LuaValue::Nil => 0,
                    v => u8_arg(v, "stance")?,
                };
                Some(saito_content_api::RealOpHud { slots, cursor, deck_remaining, shuffling, pa_mode, pa_count, stance })
            }
            _ => return Err(mlua::Error::runtime("battle.set_real_op_hud: expected table or nil")),
        };
        with(|api, _| Ok(api.set_real_op_hud(side, hud)))
    });
    lib_fn!(lua, t, "real_op_tactics", |lua, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        let (distance, target) = with(|api, _| Ok(api.real_op_tactics(side)))?;
        Ok((distance, object_value(lua, target)?))
    });
    lib_fn!(lua, t, "linked", |lua, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        let r = with(|api, _| Ok(api.linked(side)))?;
        let t = lua.create_table()?;
        t.raw_set("chip", bound(|b| chip_value(b, r.chip))?)?;
        t.raw_set("bonus", r.bonus)?;
        t.raw_set("damage", r.damage)?;
        t.raw_set("owner", object_value(lua, r.owner)?)?;
        t.raw_set("object", object_value(lua, r.object)?)?;
        Ok(t)
    });
    lib_fn!(lua, t, "set_linked", |_, (side, r): (LuaValue, mlua::Table)| {
        let side = u8_arg(side, "side")? & 1;
        let rec = LinkedChip {
            chip: bound(|b| chip_arg(b, &r.raw_get("chip")?, "a linked record's chip"))?,
            bonus: table_int(&r, "bonus")? as u16,
            damage: table_int(&r, "damage")? as u32,
            owner: object_arg(&r.raw_get("owner")?, "owner")?,
            object: object_arg(&r.raw_get("object")?, "object")?,
        };
        with(|api, _| Ok(api.set_linked(side, rec)))
    });
    lib_fn!(lua, t, "clear_linked", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| Ok(api.clear_linked(side)))
    });
    lib_fn!(lua, t, "show_used_chip", |_, (side, chip, damage, bonus): (LuaValue, LuaValue, LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let chip = bound(|b| chip_arg(b, &chip, "battle.show_used_chip's chip"))?
            .ok_or_else(|| mlua::Error::runtime("battle.show_used_chip: a chip, not nil"))?;
        let (damage, bonus) = (u16_arg(damage, "damage")?, u16_arg(bonus, "bonus")?);
        with(|api, _| Ok(api.show_used_chip(side, chip, damage, bonus)))
    });
    lib_fn!(lua, t, "trap_mark", |_, o: mlua::UserDataRef<Object>| with(|api, _| Ok(api.trap_mark(o.0))));
    lib_fn!(lua, t, "fill_custom_gauge", |_, ()| with(|api, _| Ok(api.fill_custom_gauge())));
    lib_fn!(lua, t, "request_custom_screen", |_, ()| with(|api, _| Ok(api.request_custom_screen())));
    lib_fn!(lua, t, "drain_custom_gauge", |_, n: LuaValue| {
        let n = u16_arg(n, "gauge")?;
        with(|api, _| Ok(api.drain_custom_gauge(n)))
    });
    lib_fn!(lua, t, "add_side_gauge", |_, (side, n): (LuaValue, LuaValue)| {
        let (side, n) = (u8_arg(side, "side")? & 1, u16_arg(n, "gauge")?);
        with(|api, _| Ok(api.add_side_gauge(side, n)))
    });
    lib_fn!(lua, t, "drain_side_gauge", |_, (side, n): (LuaValue, LuaValue)| {
        let (side, n) = (u8_arg(side, "side")? & 1, u16_arg(n, "gauge")?);
        with(|api, _| Ok(api.drain_side_gauge(side, n)))
    });
    lib_fn!(lua, t, "add_special_bonus", |_, (side, index, n): (LuaValue, LuaValue, LuaValue)| {
        let (side, index, n) = (u8_arg(side, "side")? & 1, u8_arg(index, "bonus")?, u16_arg(n, "bonus")?);
        with(|api, _| api.add_special_bonus(side, index, n).map_err(api_error))
    });
    lib_fn!(lua, t, "set_gauge_rate", |_, rate: LuaValue| {
        let rate = u16_arg(rate, "gauge rate")?;
        with(|api, _| Ok(api.set_gauge_rate(rate)))
    });
    lib_fn!(lua, t, "set_gauge_speed_ticks", |_, (side, slow, fast): (LuaValue, LuaValue, LuaValue)| {
        let (side, slow, fast) = (u8_arg(side, "side")? & 1, u16_arg(slow, "ticks")?, u16_arg(fast, "ticks")?);
        with(|api, _| Ok(api.set_gauge_speed_ticks(side, slow, fast)))
    });
    lib_fn!(lua, t, "gauge_damage", |_, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        with(|api, _| Ok(api.gauge_damage(side)))
    });
    lib_fn!(lua, t, "bump_side_stat", |_, (side, i, n): (LuaValue, LuaValue, LuaValue)| {
        let (side, i, n) = (u8_arg(side, "side")? & 1, u8_arg(i, "stat")?, u8_arg(n, "count")?);
        with(|api, _| Ok(api.bump_side_stat(side, i, n)))
    });
    lib_fn!(lua, t, "set_side_stat", |_, (side, i, n): (LuaValue, LuaValue, LuaValue)| {
        let (side, i, n) = (u8_arg(side, "side")? & 1, u8_arg(i, "stat")?, u8_arg(n, "count")?);
        with(|api, _| Ok(api.set_side_stat(side, i, n)))
    });
    lib_fn!(lua, t, "side_stat", |_, (side, i): (LuaValue, LuaValue)| {
        let (side, i) = (u8_arg(side, "side")? & 1, u8_arg(i, "stat")?);
        with(|api, _| Ok(api.side_stat(side, i)))
    });
    lib_fn!(lua, t, "abd_chip_uses", |_, (side, chip): (LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let chip = bound(|b| def_arg(b, &chip, Registry::Chip, "abd_chip_uses"))?;
        with(|api, _| Ok(api.abd_chip_uses(side, saito_content_api::ChipHandle(chip))))
    });
    lib_fn!(lua, t, "damage_carry", |lua, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        let r = with(|api, _| Ok(api.damage_carry(side)))?;
        let t = lua.create_table()?;
        t.raw_set("this_tick", r.this_tick)?;
        t.raw_set("previous", r.previous)?;
        t.raw_set("source", object_value(lua, r.source)?)?;
        t.raw_set("target", object_value(lua, r.target)?)?;
        Ok(t)
    });
    lib_fn!(lua, t, "set_damage_carry", |_, (side, r): (LuaValue, mlua::Table)| {
        let side = u8_arg(side, "side")? & 1;
        let rec = saito_content_api::api::DamageCarryInfo {
            this_tick: table_int(&r, "this_tick")? as u16,
            previous: table_int(&r, "previous")? as u16,
            source: object_arg(&r.raw_get("source")?, "source")?,
            target: object_arg(&r.raw_get("target")?, "target")?,
        };
        with(|api, _| Ok(api.set_damage_carry(side, rec)))
    });
    lib_fn!(lua, t, "loop_register", |_, ()| with(|api, _| Ok(api.loop_register())));
    lib_fn!(lua, t, "spawn", |lua, (kind, pos): (LuaValue, Option<mlua::UserDataRef<LVec3>>)| {
        spawn_kind_def(lua, kind, vec3_arg(pos), SpawnAt::AfterCurrent)
    });
    lib_fn!(lua, t, "spawn_at_end", |lua, (kind, pos): (LuaValue, Option<mlua::UserDataRef<LVec3>>)| {
        spawn_kind_def(lua, kind, vec3_arg(pos), SpawnAt::End)
    });
    lib_fn!(
        lua,
        t,
        "effect",
        |lua, (pos, id, flip, palette_add, priority): (
            mlua::UserDataRef<LVec3>,
            LuaValue,
            Option<LuaValue>,
            Option<LuaValue>,
            Option<LuaValue>
        )| {
            let opt = |v: Option<LuaValue>, what| v.map_or(Ok(0), |v| u8_arg(v, what));
            // (A flip, or each side's console's: { side 0's, side 1's }.)
            let flips = match flip {
                Some(LuaValue::Table(t)) => [u8_arg(t.raw_get(1)?, "flip")?, u8_arg(t.raw_get(2)?, "flip")?],
                flip => [opt(flip, "flip")?; 2],
            };
            let (add, prio) = (opt(palette_add, "palette")?, opt(priority, "priority")?);
            let o = with(|api, b| {
                let look = EffectHandle(def_arg(b, &id, Registry::Effect, "battle.effect")?);
                Ok(api.spawn_effect(pos.0, look, flips, add, prio))
            })?;
            object_value(lua, o)
        }
    );
    lib_fn!(
        lua,
        t,
        "effect_after_spawn",
        |lua, (z, id, flip, palette_add, priority): (
            i32,
            LuaValue,
            Option<LuaValue>,
            Option<LuaValue>,
            Option<LuaValue>
        )| {
            let opt = |v: Option<LuaValue>, what| v.map_or(Ok(0), |v| u8_arg(v, what));
            let (flip, add, prio) = (opt(flip, "flip")?, opt(palette_add, "palette")?, opt(priority, "priority")?);
            let o = with(|api, b| {
                let look = EffectHandle(def_arg(b, &id, Registry::Effect, "battle.effect_after_spawn")?);
                Ok(api.spawn_effect_after_spawn(z, look, flip, add, prio))
            })?;
            object_value(lua, o)
        }
    );
    lib_fn!(
        lua,
        t,
        "palette_flash",
        |lua, (variant, ticks, while_dimmed, while_paused): (LuaValue, LuaValue, Option<bool>, Option<bool>)| {
            let (variant, ticks) = (u8_arg(variant, "palette flash variant")?, u8_arg(ticks, "palette flash ticks")?);
            let (dimmed, paused) = (while_dimmed.unwrap_or(false), while_paused.unwrap_or(false));
            let o = with(|api, _| Ok(api.spawn_palette_flash(variant, ticks, dimmed, paused)))?;
            object_value(lua, o)
        }
    );
    lib_fn!(
        lua,
        t,
        "region_effects",
        |_, (x, y, region, side, id, z): (LuaValue, LuaValue, LuaValue, LuaValue, LuaValue, Option<LuaValue>)| {
            let (x, y) = (int(&x, "x")? as i32, int(&y, "y")? as i32);
            let side = u8_arg(side, "side")? & 1;
            let z = match z {
                Some(z) => int(&z, "z")? as i32,
                None => 0,
            };
            with(|api, b| {
                let region = RegionHandle(def_arg(b, &region, Registry::Region, "battle.region_effects")?);
                let look = EffectHandle(def_arg(b, &id, Registry::Effect, "battle.region_effects")?);
                Ok(api.spawn_region_effects(x, y, region, side, look, z))
            })
        }
    );
    lib_fn!(lua, t, "hitbox", |lua, (owner, spec): (mlua::UserDataRef<Object>, mlua::Table)| {
        // A definition; a region or a hit spark may be absent (none).
        let def = |key: &str, registry: Registry| -> mlua::Result<Option<u16>> {
            let v: LuaValue = spec.raw_get(key)?;
            if v.is_nil() {
                return Ok(None);
            }
            bound(|b| def_arg(b, &v, registry, key)).map(Some)
        };
        let collision = |key: &str| -> mlua::Result<CollisionHandle> {
            let h = def(key, Registry::Collision)?;
            h.map(CollisionHandle).ok_or_else(|| mlua::Error::runtime(format!("battle.hitbox: `{key}` is a collision type (new.collision)")))
        };
        let s = HitboxSpec {
            panel: PanelPos { x: table_int(&spec, "panel_x")? as u8, y: table_int(&spec, "panel_y")? as u8 },
            element: table_int(&spec, "element")? as u8,
            z: table_int(&spec, "z")? as i32,
            region: def("region", Registry::Region)?.map(RegionHandle),
            hit_effect: def("hit_effect", Registry::Spark)?.map(SparkHandle),
            target: collision("target")?,
            self_type: collision("self_type")?,
            damage: table_int(&spec, "damage")? as u16,
            stamina: table_int(&spec, "stamina")? as u16,
            hit_mod: table_int(&spec, "hit_mod")? as u8,
            // A status definition, or nothing.
            status: {
                let v: LuaValue = spec.raw_get("status")?;
                bound(|b| match (&v, b.def(&v)) {
                    (LuaValue::Nil, _) => Ok(None),
                    (_, Some((Registry::Status, h))) => Ok(Some(saito_content_api::StatusHandle(h))),
                    _ => Err(mlua::Error::runtime("battle.hitbox: `status` is a status definition (rules/status) or nil")),
                })?
            },
            status2: {
                let v: LuaValue = spec.raw_get("status2")?;
                bound(|b| match (&v, b.def(&v)) {
                    (LuaValue::Nil, _) => Ok(None),
                    (_, Some((Registry::Status, h))) => Ok(Some(saito_content_api::StatusHandle(h))),
                    _ => Err(mlua::Error::runtime("battle.hitbox: `status2` is a status definition (rules/status) or nil")),
                })?
            },
            bug: table_int(&spec, "bug")? as u8,
            bug_arg: table_int(&spec, "bug_arg")? as u8,
        };
        let o = with(|api, _| Ok(api.spawn_hitbox(owner.0, &s)))?;
        object_value(lua, o)
    });
    lib_fn!(lua, t, "spark", |lua, (owner, pos, id): (mlua::UserDataRef<Object>, mlua::UserDataRef<LVec3>, LuaValue)| {
        let o = with(|api, b| {
            let look = SparkHandle(def_arg(b, &id, Registry::Spark, "battle.spark")?);
            Ok(api.spawn_spark(owner.0, pos.0, look))
        })?;
        object_value(lua, o)
    });
    lib_fn!(lua, t, "form_overlay", |lua, (owner, spec): (mlua::UserDataRef<Object>, mlua::Table)| {
        let sprite = sprite_id(spec.raw_get("sprite")?)?;
        let stepping = match spec.raw_get::<Option<mlua::LuaString>>("stepping")? {
            Some(s) => named(&s, "overlay stepping", |n| OVERLAY_STEPPINGS.iter().position(|x| *x == n))? as u8,
            None => 0,
        };
        let anim_offset = table_int(&spec, "anim_offset")? as u8;
        let pinned = spec.raw_get::<Option<bool>>("pinned")?.unwrap_or(false);
        let owner_palette = spec.raw_get::<Option<bool>>("owner_palette")?.unwrap_or(false);
        let o = with(|api, _| Ok(api.spawn_form_overlay(owner.0, sprite, stepping, anim_offset, pinned, owner_palette)))?;
        object_value(lua, o)
    });
    // A hand's entries, by field (from 0; past the hand, as a negative
    // entry, none).
    let entry = |i: LuaValue| -> mlua::Result<u8> { Ok(u8::try_from(int(&i, "hand entry")?).unwrap_or(u8::MAX)) };
    lib_fn!(lua, t, "hand_entry", move |lua, (side, i, field): (LuaValue, LuaValue, Name)| {
        let (side, i) = (u8_arg(side, "side")? & 1, entry(i)?);
        let f = named(&field, "hand entry field", HandField::from_name)?;
        let v = with(|api, _| Ok(api.hand_entry(side, i, f)))?;
        from_api(lua, v, f.field_type())
    });
    lib_fn!(lua, t, "set_hand_entry", move |_, (side, i, field, value): (LuaValue, LuaValue, Name, LuaValue)| {
        let (side, i) = (u8_arg(side, "side")? & 1, entry(i)?);
        let f = named(&field, "hand entry field", HandField::from_name)?;
        let v = to_api(value, f.field_type(), f.name())?;
        with(|api, _| api.set_hand_entry(side, i, f, v).map_err(api_error))
    });
    lib_fn!(lua, t, "fold_hand_chip", |_, (side, i, whole): (LuaValue, LuaValue, bool)| {
        let (side, i) = (u8_arg(side, "side")? & 1, u8_arg(i, "hand index")?);
        with(|api, _| Ok(api.fold_hand_chip(side, i, whole)))
    });
    lib_fn!(
        lua,
        t,
        "afterimage",
        |lua, (owner, pos, spec): (mlua::UserDataRef<Object>, mlua::UserDataRef<LVec3>, mlua::Table)| {
            let sprite: LuaValue = spec.raw_get("sprite")?;
            let shadow: Option<mlua::LuaString> = spec.raw_get("shadow")?;
            let shadow = match shadow {
                Some(s) => named(&s, "shadow", |n| saito_content_api::Shadow::NAMES.iter().position(|&m| m == n).map(|i| saito_content_api::Shadow::ALL[i]))?,
                None => saito_content_api::Shadow::WithSprite,
            };
            let tether: Option<mlua::LuaString> = spec.raw_get("tether")?;
            let tether = match tether {
                Some(s) => named(&s, "afterimage tether", |n| match n {
                    "form" => Some(1),
                    "attack" => Some(2),
                    _ => None,
                })?,
                None => 0,
            };
            let s = saito_content_api::api::AfterimageSpec {
                sprite: if sprite.is_nil() { None } else { Some(sprite_id(sprite)?) },
                anim: table_int(&spec, "anim")? as u8,
                flip: table_int(&spec, "flip")? as u8,
                lifetime: table_int(&spec, "lifetime")? as u16,
                color_shader: table_int(&spec, "color_shader")? as u16,
                palette: table_int(&spec, "palette")? as u8,
                shadow,
                steady: spec.raw_get::<Option<bool>>("steady")?.unwrap_or(false),
                tether,
            };
            let o = with(|api, _| Ok(api.spawn_afterimage(owner.0, pos.0, &s)))?;
            object_value(lua, o)
        }
    );
    Ok(t)
}

fn field_lib(lua: &Lua) -> mlua::Result<mlua::Table> {
    let t = lua.create_table()?;
    lib_fn!(lua, t, "valid", |_, (x, y): (LuaValue, LuaValue)| {
        let p = panel(x, y)?;
        with(|api, _| Ok(api.panel_valid(p)))
    });
    lib_fn!(lua, t, "center", |_, (x, y): (LuaValue, LuaValue)| {
        let p = panel(x, y)?;
        with(|api, _| Ok(api.panel_center(p)))
    });
    lib_fn!(lua, t, "panel_at", |_, (x, y, side): (LuaValue, LuaValue, LuaValue)| {
        let (x, y, side) = (int(&x, "x")? as i32, int(&y, "y")? as i32, int(&side, "side")? as u8);
        let p = saito_content_api::PanelPos::under(x, y, side);
        Ok((p.x as i64, p.y as i64))
    });
    lib_fn!(lua, t, "canonical_side", |_, (): ()| Ok(saito_content_api::CANONICAL_SIDE as i64));
    lib_fn!(lua, t, "side_sign", |_, side: LuaValue| Ok(saito_content_api::side_sign(int(&side, "side")? as u8) as i64));
    lib_fn!(lua, t, "passed", |_, (new, old, target, side): (LuaValue, LuaValue, LuaValue, LuaValue)| {
        let (new, old, target) = (int(&new, "new")? as i32, int(&old, "old")? as i32, int(&target, "target")? as i32);
        Ok(match side {
            LuaValue::Nil => saito_content_api::passed(new, old, target),
            side => saito_content_api::passed_x(new, old, target, int(&side, "side")? as u8),
        })
    });
    lib_fn!(lua, t, "flags", |_, (x, y): (LuaValue, LuaValue)| {
        let p = panel(x, y)?;
        with(|api, _| Ok(api.panel_flags(p)))
    });
    lib_fn!(lua, t, "check", |_, (x, y, require, forbid): (LuaValue, LuaValue, LuaValue, LuaValue)| {
        let p = panel(x, y)?;
        let (require, forbid) = (int(&require, "require")? as u32, int(&forbid, "forbid")? as u32);
        with(|api, _| Ok(api.panel_check(p, require, forbid)))
    });
    let panel_keys = keys(lua, ["kind", "alliance", "home"])?;
    lib_fn!(lua, t, "panel", move |lua, (x, y): (LuaValue, LuaValue)| {
        let p = panel(x, y)?;
        let Some((info, name)) = with(|api, _| Ok(api.panel_info(p).map(|i| (i, api.panel_type_name(i.kind)))))? else {
            return Ok(LuaValue::Nil);
        };
        let [kind, alliance, home] = &panel_keys;
        let t = lua.create_table_from([
            (kind, mlua::Either::Left(name)),
            (alliance, mlua::Either::Right(info.alliance)),
            (home, mlua::Either::Right(info.home)),
        ])?;
        Ok(LuaValue::Table(t))
    });
    lib_fn!(lua, t, "all_objects", |lua, side: Option<LuaValue>| {
        let mut list = with(|api, _| Ok(api.all_field_objects()))?;
        // (For a side other than the canonical, the two sides' slots trade
        // places: the canonical side's order, mirrored.
        // docs/engine/side-symmetry.md.)
        if let Some(side) = side.filter(|v| !v.is_nil()) {
            let side = u8_arg(side, "side")? & 1;
            if saito_content_api::side_sign(side) < 0 {
                let sides: Vec<_> = (0..2u8).map(|s| with(|api, _| Ok(api.side_field_objects(s)))).collect::<mlua::Result<_>>()?;
                let stage: Vec<_> = list.iter().copied().filter(|o| !sides.iter().any(|l: &Vec<_>| l.contains(o))).collect();
                list = sides[1].iter().chain(sides[0].iter()).chain(stage.iter()).copied().collect();
            }
        }
        object_list(lua, list)
    });
    lib_fn!(lua, t, "objects", |lua, side: LuaValue| {
        let side = u8_arg(side, "side")? & 1;
        let list = with(|api, _| Ok(api.side_field_objects(side)))?;
        object_list(lua, list)
    });
    lib_fn!(lua, t, "object_slot", |lua, (side, i): (LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")? & 1;
        let i = int(&i, "slot")?;
        if !(1..=3).contains(&i) {
            return Err(mlua::Error::runtime("field.object_slot: a side has slots 1 to 3"));
        }
        let o = with(|api, _| Ok(api.field_object_slot(side, (i - 1) as u8)))?;
        object_value(lua, o)
    });
    let column_keys = keys(lua, ["home", "timer"])?;
    lib_fn!(lua, t, "column", move |lua, x: LuaValue| {
        let x = u8_arg(x, "column")?;
        let c = with(|api, _| Ok(api.column_info(x)))?;
        let [home, timer] = &column_keys;
        lua.create_table_from([(home, c.home as u16), (timer, c.timer)])
    });
    lib_fn!(lua, t, "set_column_timer", |_, (x, ticks): (LuaValue, LuaValue)| {
        let (x, ticks) = (u8_arg(x, "column")?, u16_arg(ticks, "ticks")?);
        with(|api, _| Ok(api.set_column_timer(x, ticks)))
    });
    lib_fn!(lua, t, "set_alliance", |_, (x, y, side): (LuaValue, LuaValue, LuaValue)| {
        let (p, side) = (panel(x, y)?, u8_arg(side, "side")?);
        with(|api, _| Ok(api.set_panel_alliance(p, side)))
    });
    lib_fn!(lua, t, "set_type", |_, (x, y, kind): (LuaValue, LuaValue, Name)| {
        let p = panel(x, y)?;
        let kind = panel_type_arg(&kind)?;
        with(|api, _| Ok(api.set_panel_type(p, kind)))
    });
    lib_fn!(lua, t, "crack", |_, (x, y): (LuaValue, LuaValue)| {
        let p = panel(x, y)?;
        with(|api, _| Ok(api.crack_panel(p)))
    });
    lib_fn!(lua, t, "break_panel", |_, (x, y, sound): (LuaValue, LuaValue, LuaValue)| {
        let p = panel(x, y)?;
        let sound = match sound {
            LuaValue::Nil => None,
            s => Some(sound_arg(s)?),
        };
        with(|api, _| Ok(api.break_panel(p, sound)))
    });
    lib_fn!(lua, t, "shatter", |_, (x, y): (LuaValue, LuaValue)| {
        let p = panel(x, y)?;
        with(|api, _| Ok(api.shatter_panel(p)))
    });
    lib_fn!(lua, t, "break_empty", |_, (x, y): (LuaValue, LuaValue)| {
        let p = panel(x, y)?;
        with(|api, _| Ok(api.break_empty_panel(p)))
    });
    lib_fn!(lua, t, "solid", |_, (x, y): (LuaValue, LuaValue)| {
        let p = panel(x, y)?;
        with(|api, _| Ok(api.panel_solid(p)))
    });
    lib_fn!(lua, t, "timer", |_, (x, y): (LuaValue, LuaValue)| {
        let p = panel(x, y)?;
        with(|api, _| Ok(api.panel_timer(p)))
    });
    lib_fn!(lua, t, "set_timer", |_, (x, y, ticks): (LuaValue, LuaValue, LuaValue)| {
        let (p, ticks) = (panel(x, y)?, u16_arg(ticks, "ticks")?);
        with(|api, _| Ok(api.set_panel_timer(p, ticks)))
    });
    lib_fn!(lua, t, "cycle", |_, ()| with(|api, _| Ok(api.field_cycle())));
    lib_fn!(lua, t, "grounded_body", |_, (x, y): (LuaValue, LuaValue)| {
        let p = panel(x, y)?;
        with(|api, _| Ok(api.panel_body_grounded(p)))
    });
    lib_fn!(lua, t, "highlight", |_, (x, y): (LuaValue, LuaValue)| {
        let p = panel(x, y)?;
        with(|api, _| Ok(api.highlight_panel(p)))
    });
    // Panel changes (dimming chip subtypes 2, 3, 5, 15 and 27).
    lib_fn!(lua, t, "overwrite", |_, (x, y, kind, sound): (LuaValue, LuaValue, Name, LuaValue)| {
        let p = panel(x, y)?;
        let kind = panel_type_arg(&kind)?;
        let sound = match sound {
            LuaValue::Nil => None,
            s => Some(sound_arg(s)?),
        };
        with(|api, _| Ok(api.overwrite_panel(p, kind, sound)))
    });
    lib_fn!(lua, t, "blink", |_, (x, y, kind, side): (LuaValue, LuaValue, Name, LuaValue)| {
        let (p, side) = (panel(x, y)?, u8_arg(side, "side")?);
        let kind = panel_type_arg(&kind)?;
        with(|api, _| Ok(api.blink_panel(p, kind, side)))
    });
    lib_fn!(lua, t, "set_visible", |_, (x, y, visible): (LuaValue, LuaValue, bool)| {
        let p = panel(x, y)?;
        with(|api, _| Ok(api.set_panel_visible(p, visible)))
    });
    Ok(t)
}

/// A panel type's name: one of the game's (its panel rules' `numbers`), as
/// its number.
fn panel_type_arg(name: &Name) -> mlua::Result<u8> {
    let s = name.to_str()?.to_string();
    with(|api, _| Ok(api.panel_type_named(&s)))?
        .ok_or_else(|| mlua::Error::runtime(format!("{s:?} is none of the game's panel types (its rules' panels.numbers)")))
}

fn dimming_lib(lua: &Lua) -> mlua::Result<mlua::Table> {
    let t = lua.create_table()?;
    for &step in DimmingStep::ALL {
        t.set(
            step.name(),
            lua.create_function(move |_, me: mlua::UserDataRef<Object>| with(|api, _| Ok(api.dimming(me.0, step))))?,
        )?;
    }
    lib_fn!(lua, t, "telop_running", |_, (me, chip): (mlua::UserDataRef<Object>, LuaValue)| {
        // The chip the telop names unless the controller's names one (nil:
        // the zeroed chip field's).
        let chip = bound(|b| chip_arg(b, &chip, "dimming.telop_running's chip"))?;
        with(|api, _| Ok(api.dimming_telop_running(me.0, chip)))
    });
    lib_fn!(lua, t, "user", |lua, side: LuaValue| {
        let side = u8_arg(side, "side")?;
        let u = with(|api, _| Ok(api.dimming_user(side)))?;
        object_value(lua, u)
    });
    lib_fn!(lua, t, "run", |_, side: LuaValue| {
        let side = u8_arg(side, "side")?;
        with(|api, _| Ok(api.dimming_run(side)))
    });
    lib_fn!(lua, t, "chip_telop", |_, (side, chip): (LuaValue, LuaValue)| {
        let side = u8_arg(side, "side")?;
        let chip = bound(|b| chip_arg(b, &chip, "dimming.chip_telop's chip"))?;
        with(|api, _| Ok(api.dimming_chip_telop(side, chip)))
    });
    lib_fn!(lua, t, "telop_done", |_, side: LuaValue| {
        let side = u8_arg(side, "side")?;
        with(|api, _| Ok(api.dimming_telop_done(side)))
    });
    lib_fn!(lua, t, "turn", |_, me: mlua::UserDataRef<Object>| with(|api, _| Ok(api.dimming_turn(me.0))));
    lib_fn!(
        lua,
        t,
        "start",
        |_, (side, no_cut_in, controller, user, telop): (LuaValue, bool, LuaValue, mlua::UserDataRef<Object>, Option<mlua::Table>)| {
            let side = u8_arg(side, "side")? & 1;
            let controller = object_arg(&controller, "controller")?;
            // What the telop names: `{ chip = <chip>?, bonus = n?, centered = bool? }`.
            let telop = match telop {
                None => None,
                Some(t) => {
                    let chip = match t.get::<LuaValue>("chip")? {
                        LuaValue::Nil => None,
                        c => Some(ChipHandle(bound(|b| def_arg(b, &c, Registry::Chip, "dimming.start's telop chip"))?)),
                    };
                    let bonus = match t.get::<LuaValue>("bonus")? {
                        LuaValue::Nil => 0,
                        v => u16_arg(v, "dimming.start's telop bonus")?,
                    };
                    let centered = match t.get::<LuaValue>("centered")? {
                        LuaValue::Nil => false,
                        LuaValue::Boolean(b) => b,
                        _ => return Err(mlua::Error::runtime("dimming.start's telop centered must be a boolean")),
                    };
                    Some((chip, bonus, centered))
                }
            };
            with(|api, _| Ok(api.start_dimming(side, no_cut_in, controller, user.0, telop)))
        }
    );
    lib_fn!(lua, t, "hide_user", |_, user: mlua::UserDataRef<Object>| with(|api, _| Ok(api.hide_user(user.0))));
    lib_fn!(lua, t, "show_user", |_, user: mlua::UserDataRef<Object>| with(|api, _| Ok(api.show_user(user.0))));
    lib_fn!(lua, t, "hide_user_sparing", |_, user: mlua::UserDataRef<Object>| {
        with(|api, _| Ok(api.hide_user_sparing(user.0)))
    });
    lib_fn!(lua, t, "hide_actor", |_, o: mlua::UserDataRef<Object>| with(|api, _| Ok(api.hide_actor(o.0))));
    lib_fn!(lua, t, "show_actor", |_, o: mlua::UserDataRef<Object>| with(|api, _| Ok(api.show_actor(o.0))));
    Ok(t)
}

/// A Lua integer as the content's: mlua's is 32 bits on wasm32.
#[allow(clippy::useless_conversion)]
fn lua_int(i: mlua::Integer) -> i64 {
    i.into()
}

fn obstacle_lib(lua: &Lua) -> mlua::Result<mlua::Table> {
    type Me = mlua::UserDataRef<Object>;
    let t = lua.create_table()?;
    lib_fn!(lua, t, "register", |_, (me, side, class): (Me, LuaValue, LuaValue)| {
        let (side, class) = (u8_arg(side, "side")? & 1, u8_arg(class, "class")?);
        if class > 1 {
            return Err(mlua::Error::runtime(format!("obstacle.register: class {class} (0 or 1)")));
        }
        with(|api, _| Ok(api.obstacle_register(me.0, side, class)))
    });
    lib_fn!(lua, t, "unregister", |_, me: Me| with(|api, _| Ok(api.obstacle_unregister(me.0))));
    lib_fn!(lua, t, "take_hits", |_, (me, push): (Me, Option<Name>)| {
        let push = match push {
            Some(p) => named(&p, "push", ObstaclePush::from_name)?,
            None => ObstaclePush::ForgetsDamage,
        };
        with(|api, _| api.obstacle_take_hits(me.0, push).map_err(api_error))
    });
    lib_fn!(lua, t, "tick_lifetime", |_, me: Me| with(|api, _| api.obstacle_tick_lifetime(me.0).map_err(api_error)));
    lib_fn!(lua, t, "react", |_, (me, crush, hold): (Me, Option<Name>, Option<Name>)| {
        let crush = match crush {
            Some(c) => named(&c, "crush", ObstacleCrush::from_name)?,
            None => ObstacleCrush::Breaks,
        };
        let hold = match hold {
            Some(h) => named(&h, "dimming hold", ObstacleHold::from_name)?,
            None => ObstacleHold::AfterAppearing,
        };
        with(|api, _| api.obstacle_react(me.0, crush, hold).map_err(api_error))
    });
    lib_fn!(lua, t, "action_byte", |_, (me, a): (Me, LuaValue)| {
        let a = u8_arg(a, "action")?;
        with(|api, _| api.obstacle_action_byte(me.0, a).map_err(api_error))
    });
    lib_fn!(lua, t, "current", |_, me: Me| with(|api, _| Ok(api.obstacle_current_action(me.0))));
    for &a in ObstacleAction::ALL {
        t.set(
            a.name(),
            lua.create_function(move |_, me: Me| with(|api, _| api.obstacle_action(me.0, a).map_err(api_error)))?,
        )?;
    }
    lib_fn!(lua, t, "removal", |_, me: Me| {
        with(|api, _| api.obstacle_removal(me.0).map(|r| r.name()).map_err(api_error))
    });
    lib_fn!(lua, t, "blink_out", |_, me: Me| {
        with(|api, _| api.obstacle_blink_out(me.0).map(|r| r.name()).map_err(api_error))
    });
    lib_fn!(lua, t, "fly_to_absorber", |_, (me, look): (Me, LuaValue)| {
        with(|api, b| {
            let look = record_arg(b, &look, "obstacle.fly_to_absorber")?;
            api.obstacle_fly_to_absorber(me.0, look).map_err(api_error)
        })
    });
    lib_fn!(lua, t, "release_tracking", |_, me: Me| with(|api, _| Ok(api.obstacle_release_tracking(me.0))));
    lib_fn!(lua, t, "stage_slot_free", |_, ()| with(|api, _| Ok(api.obstacle_stage_slot_free())));
    lib_fn!(lua, t, "enter_stage", |_, me: Me| with(|api, _| api.obstacle_enter_stage(me.0).map_err(api_error)));
    lib_fn!(lua, t, "leave_stage", |_, me: Me| with(|api, _| Ok(api.obstacle_leave_stage(me.0))));
    lib_fn!(lua, t, "absorb_all", |_, absorber: Me| with(|api, _| Ok(api.obstacle_absorb_all(absorber.0))));
    lib_fn!(lua, t, "present", |_, o: Me| with(|api, _| Ok(api.obstacle_present(o.0))));
    lib_fn!(lua, t, "throw", |_, (o, side, x, y, shake, damage): (Me, u8, u8, u8, u8, u32)| {
        with(|api, _| {
            api.obstacle_throw(o.0, side, x, y, shake, damage);
            Ok(())
        })
    });
    for &r in ObstacleRequest::ALL {
        t.set(
            r.name(),
            lua.create_function(move |_, o: Me| with(|api, _| Ok(api.obstacle_request(o.0, r))))?,
        )?;
    }
    Ok(t)
}

fn int_lib(lua: &Lua) -> mlua::Result<mlua::Table> {
    let lib = lua.create_table()?;
    macro_rules! wrapper {
        ($($name:literal => $t:ty),*) => {$(
            lib.set($name, lua.create_function(|_, v: LuaValue| Ok(int(&v, $name)? as $t))?)?;
        )*};
    }
    wrapper!("u8" => u8, "u16" => u16, "u32" => u32, "i8" => i8, "i16" => i16, "i32" => i32);
    lib_fn!(lua, lib, "asr", |_, (x, n): (LuaValue, LuaValue)| {
        let (x, n) = (int(&x, "asr")?, int(&n, "asr")?);
        Ok((x as i32) >> (n & 31))
    });
    lib_fn!(lua, lib, "shl", |_, (x, n): (LuaValue, LuaValue)| {
        let (x, n) = (int(&x, "shl")?, int(&n, "shl")?);
        Ok((x as i32).wrapping_shl(n as u32 & 31))
    });
    lib_fn!(lua, lib, "lsr", |_, (x, n): (LuaValue, LuaValue)| {
        let (x, n) = (int(&x, "lsr")?, int(&n, "lsr")?);
        Ok((x as u32) >> (n & 31))
    });
    lib_fn!(lua, lib, "tdiv", |_, (a, b): (LuaValue, LuaValue)| {
        let (a, b) = (int(&a, "tdiv")?, int(&b, "tdiv")?);
        if b == 0 {
            return Err(mlua::Error::runtime("int.tdiv: division by zero"));
        }
        Ok(a / b)
    });
    lib_fn!(lua, lib, "tmod", |_, (a, b): (LuaValue, LuaValue)| {
        let (a, b) = (int(&a, "tmod")?, int(&b, "tmod")?);
        if b == 0 {
            return Err(mlua::Error::runtime("int.tmod: division by zero"));
        }
        Ok(a % b)
    });
    lib_fn!(lua, lib, "mul32", |_, (a, b): (LuaValue, LuaValue)| {
        let (a, b) = (int(&a, "mul32")?, int(&b, "mul32")?);
        Ok((a as i32).wrapping_mul(b as i32))
    });
    Ok(lib)
}

/// Wrap the object being updated as a script value.
pub fn object(lua: &Lua, bound: &Bound, o: ObjectRef) -> mlua::Result<AnyUserData> {
    Handles::get_in(lua, bound, Handle::Object(o))
}

/// Wrap the attack state of `o`, as a state of layout `state` (the action
/// it runs), as a script value.
pub fn action_state(lua: &Lua, o: ObjectRef, state: StateId) -> mlua::Result<AnyUserData> {
    lua.create_userdata(State(StateOf::ActionAs(o, state)))
}

/// A hook call's arguments.
pub fn hook_args(lua: &Lua, call: HookCall, bound: &Bound) -> mlua::Result<mlua::MultiValue> {
    let obj = |o: ObjectRef| -> mlua::Result<LuaValue> { Ok(LuaValue::UserData(Handles::get_in(lua, bound, Handle::Object(o))?)) };
    let values = match call {
        HookCall::Weapon { navi } => vec![obj(navi)?],
        HookCall::DimmingChip { user, spec } => {
            let t = lua.create_table()?;
            t.raw_set("element", spec.element)?;
            t.raw_set("damage", spec.damage)?;
            t.raw_set("chip", chip_value(bound, spec.chip)?)?;
            t.raw_set("bonus", spec.bonus)?;
            vec![obj(user)?, LuaValue::Table(t)]
        }
        HookCall::InstantChip { user, spec } => {
            let t = lua.create_table()?;
            t.raw_set("panel_x", spec.panel.x)?;
            t.raw_set("panel_y", spec.panel.y)?;
            t.raw_set("element", spec.element)?;
            t.raw_set("z", spec.z)?;
            t.raw_set("damage", spec.damage)?;
            vec![obj(user)?, LuaValue::Table(t)]
        }
        HookCall::Place { spec } => {
            let t = lua.create_table()?;
            t.raw_set("panel_x", spec.panel.x)?;
            t.raw_set("panel_y", spec.panel.y)?;
            t.raw_set("side", spec.side)?;
            if let Some(v) = spec.variant {
                t.raw_set("variant", bound.def_value(Registry::Record, v.0)?)?;
            }
            if let Some(hp) = spec.hp {
                t.raw_set("hp", hp)?;
            }
            vec![LuaValue::Table(t)]
        }
        HookCall::RoleNavi { navi } | HookCall::FormNavi { navi } => vec![obj(navi)?],
        // A panel type's: the body, then `burn`'s whether it is a player's
        // navi, `slide`'s what reaches the panel, `hit`'s the element; or the
        // panel.
        HookCall::Panel(PanelCall::Burn { body, player }) => vec![obj(body)?, LuaValue::Boolean(player)],
        HookCall::Panel(PanelCall::Stand { body } | PanelCall::Rest { body } | PanelCall::MoveEnd { body }) => vec![obj(body)?],
        HookCall::Panel(PanelCall::Slide { body, how }) => vec![obj(body)?, LuaValue::String(lua.create_string(how.name())?)],
        HookCall::Panel(PanelCall::Hit { body, element }) => vec![obj(body)?, LuaValue::Integer(mlua::Integer::from(element))],
        HookCall::Panel(
            PanelCall::Tick { x, y }
            | PanelCall::Changed { x, y }
            | PanelCall::Start { x, y }
            | PanelCall::Trail { x, y },
        ) => {
            vec![LuaValue::Integer(mlua::Integer::from(x)), LuaValue::Integer(mlua::Integer::from(y))]
        }
        HookCall::Given { side, chip } => {
            let chip = match chip {
                Some(c) => LuaValue::Table(bound.def_value(Registry::Chip, c.0)?),
                None => LuaValue::Nil,
            };
            vec![LuaValue::Integer(mlua::Integer::from(side)), chip]
        }
        HookCall::Encased { obstacle } => vec![obj(obstacle)?],
        HookCall::RoleEncased { obstacle, ice, class } => {
            let class = class.map_or(LuaValue::Nil, |c| LuaValue::Integer(mlua::Integer::from(c)));
            vec![obj(obstacle)?, LuaValue::Boolean(ice), class]
        }
        // The side, then the navi, the chip and the weapon, where the hook
        // has them (nil in between).
        // A custom screen's form list's choice: the side, then the entry.
        HookCall::Rules { side, hook: RulesHook::CustomChooseForm, entry, .. } => vec![
            LuaValue::Integer(mlua::Integer::from(side)),
            entry.map_or(LuaValue::Nil, |e| LuaValue::Integer(mlua::Integer::from(e))),
        ],
        // A custom screen's chip hooks: the side, then the chip, and a
        // take-back's place among the picks.
        HookCall::Rules { side, hook: RulesHook::CustomChipPicked | RulesHook::CustomChipTakenBack, chip, place, .. } => {
            let mut v = vec![
                LuaValue::Integer(mlua::Integer::from(side)),
                chip.map_or(Ok(LuaValue::Nil), |c| bound.def_value(Registry::Chip, c.0).map(LuaValue::Table))?,
            ];
            if let Some(k) = place {
                v.push(LuaValue::Integer(mlua::Integer::from(k)));
            }
            v
        }
        // A button's take-back: the side, then the place among the picks.
        HookCall::Rules { side, hook: RulesHook::ButtonTakenBack, place, .. } => vec![
            LuaValue::Integer(mlua::Integer::from(side)),
            place.map_or(LuaValue::Nil, |k| LuaValue::Integer(mlua::Integer::from(k))),
        ],
        // A party's hooks: the side, the navi where they have one, then the
        // member and the mood.
        HookCall::Rules {
            side,
            hook: RulesHook::SwitchRequested | RulesHook::MemberBusy | RulesHook::SwitchAsked | RulesHook::NaviSwitched,
            navi,
            member,
            mood,
            ..
        } => {
            let n = |x: Option<u8>| x.map_or(LuaValue::Nil, |x| LuaValue::Integer(mlua::Integer::from(x)));
            let mut v = vec![LuaValue::Integer(mlua::Integer::from(side))];
            if let Some(o) = navi {
                v.push(obj(o)?);
            }
            v.push(n(member));
            v.push(n(mood));
            while v.len() > 1 && v.last().is_some_and(LuaValue::is_nil) {
                v.pop();
            }
            v
        }
        HookCall::Rules { side, navi, chip, weapon, .. } => {
            let mut v = vec![
                LuaValue::Integer(mlua::Integer::from(side)),
                navi.map_or(Ok(LuaValue::Nil), obj)?,
                chip.map_or(Ok(LuaValue::Nil), |c| bound.def_value(Registry::Chip, c.0).map(LuaValue::Table))?,
                weapon.map_or(Ok(LuaValue::Nil), |w| bound.def_value(Registry::Weapon, w.0).map(LuaValue::Table))?,
            ];
            while v.len() > 1 && v.last().is_some_and(LuaValue::is_nil) {
                v.pop();
            }
            v
        }
    };
    Ok(mlua::MultiValue::from_vec(values))
}

/// A hook's result as the engine takes it.
pub fn hook_result(v: LuaValue, call: HookCall, bound: &Bound) -> mlua::Result<Value> {
    match call {
        // An action definition; nothing for a weapon whose own instant
        // effect the engine runs.
        HookCall::Weapon { .. } if v.is_nil() => Ok(Value::Nil),
        // The routine ended the attack itself: the navi stays idle.
        HookCall::Weapon { .. } if v == LuaValue::Boolean(false) => Ok(Value::Bool(false)),
        HookCall::Weapon { .. } => match bound.def(&v) {
            Some((Registry::Action, h)) => Ok(Value::Def(Registry::Action, h)),
            // A chip: what its use starts (the weapon fires the chip).
            Some((Registry::Chip, h)) => Ok(Value::Def(Registry::Chip, h)),
            Some((r, _)) => Err(mlua::Error::runtime(format!("a weapon routine returns an action, not a {r}"))),
            None => Err(mlua::Error::runtime(format!(
                "a weapon routine returns an action definition, not a {}",
                v.type_name()
            ))),
        },
        HookCall::DimmingChip { .. } | HookCall::Place { .. } => {
            Ok(object_arg(&v, "the object a spawner returns")?.map_or(Value::Nil, Value::Object))
        }
        // A navi's role hook may hand back an object (`navi_deleted`'s).
        HookCall::RoleNavi { .. } => Ok(object_arg(&v, "the object a role hook returns")?.map_or(Value::Nil, Value::Object)),
        // A panel type's `rest`: whether it handled the body.
        HookCall::Panel(PanelCall::Rest { .. }) => match v {
            LuaValue::Boolean(b) => Ok(Value::Bool(b)),
            LuaValue::Nil => Ok(Value::Bool(false)),
            _ => Err(mlua::Error::runtime(format!("a panel type's `rest` returns whether it handled the body, not a {}", v.type_name()))),
        },
        // Its `slide`: an answer's number (1 up), nil none.
        HookCall::Panel(PanelCall::Slide { .. }) => match &v {
            LuaValue::Nil => Ok(Value::Nil),
            LuaValue::String(s) => {
                let s = s.to_str()?;
                match SlideAnswer::ALL.iter().position(|a| a.name() == &*s) {
                    Some(i) => Ok(Value::Int(i as i64 + 1)),
                    None => Err(mlua::Error::runtime(format!("a panel type's `slide` answers \"on\", \"carry\", \"stop\" or nil, not {:?}", &*s))),
                }
            }
            _ => Err(mlua::Error::runtime(format!("a panel type's `slide` answers a name or nil, not a {}", v.type_name()))),
        },
        HookCall::InstantChip { .. }
        | HookCall::RoleEncased { .. }
        | HookCall::Encased { .. }
        | HookCall::FormNavi { .. }
        | HookCall::Panel(_) => Ok(Value::Nil),
        // What a side is given: a whole number, a flag or nil.
        HookCall::Given { .. } => match &v {
            LuaValue::Nil => Ok(Value::Nil),
            LuaValue::Boolean(b) => Ok(Value::Bool(*b)),
            LuaValue::Integer(n) => Ok(Value::Int(i64::from(*n))),
            LuaValue::Number(n) if n.fract() == 0.0 && n.abs() < 1e15 => Ok(Value::Int(*n as i64)),
            _ => Err(mlua::Error::runtime(format!("a function of the side returns a whole number, a flag or nil, not {v:?}"))),
        },
        // A chip check's, cost's or substitute's chip; no other rules hook
        // returns anything.
        HookCall::Rules {
            hook: hook @ (RulesHook::ChipCheck | RulesHook::ChipCost | RulesHook::ChipSubstitute), ..
        } if !v.is_nil() => match bound.def(&v) {
            Some((Registry::Chip, h)) => Ok(Value::Def(Registry::Chip, h)),
            _ => Err(mlua::Error::runtime(format!(
                "the rules' {} returns nil or a chip definition, not a {}",
                hook.name(),
                v.type_name()
            ))),
        },
        // A controller's or a takeover's outcome, by the original's number
        // (4: an attack of the takeover's own).
        HookCall::Rules { hook: RulesHook::Controller | RulesHook::Takeover, .. } => match &v {
            LuaValue::Nil => Ok(Value::Nil),
            LuaValue::String(s) => match &*s.to_str()? {
                "nothing" => Ok(Value::Int(0)),
                "chip" => Ok(Value::Int(1)),
                "buster" => Ok(Value::Int(2)),
                "moved" => Ok(Value::Int(3)),
                "own_chip" => Ok(Value::Int(4)),
                other => Err(mlua::Error::runtime(format!(
                    "a controller returns \"nothing\", \"chip\", \"buster\", \"moved\" or \"own_chip\", not {other:?}"
                ))),
            },
            _ => Err(mlua::Error::runtime(format!("a controller returns its outcome's name, not a {}", v.type_name()))),
        },
        // A button's `shown` and `state`, a window's `update`, and whether
        // the rules took something back.
        HookCall::Rules {
            hook:
                RulesHook::ButtonShown
                | RulesHook::WindowUpdate
                | RulesHook::CustomUnchooseForm
                | RulesHook::BugMark
                | RulesHook::HpEmptied
                | RulesHook::NaviFalling
                | RulesHook::MemberBusy
                | RulesHook::OpponentChip
                | RulesHook::LowHp
                | RulesHook::HitGuard
                | RulesHook::CutInBarred,
            ..
        } => Ok(Value::Bool(v == LuaValue::Boolean(true))),
        // What the rules did with a hit's NaviCust bug: nothing of the
        // stats, edited them, or spared the navi the bug and the reload.
        HookCall::Rules { hook: RulesHook::NaviBug, .. } => match &v {
            LuaValue::Nil => Ok(Value::Nil),
            LuaValue::String(s) => match &*s.to_str()? {
                "edited" => Ok(Value::Int(1)),
                "spared" => Ok(Value::Int(2)),
                other => Err(mlua::Error::runtime(format!("navi_bug returns nil, \"edited\" or \"spared\", not {other:?}"))),
            },
            _ => Err(mlua::Error::runtime(format!("navi_bug returns nil, \"edited\" or \"spared\", not a {}", v.type_name()))),
        },
        // A button's chip, and the chip it puts in the hand.
        HookCall::Rules { hook: RulesHook::ButtonChip | RulesHook::ButtonHandChip, .. } => match bound.def(&v) {
            _ if v.is_nil() => Ok(Value::Nil),
            Some((Registry::Chip, h)) => Ok(Value::Def(Registry::Chip, h)),
            _ => Err(mlua::Error::runtime(format!("a button's chip is nil or a chip definition, not a {}", v.type_name()))),
        },
        HookCall::Rules { hook: RulesHook::ButtonState, .. } => match &v {
            LuaValue::Nil => Ok(Value::Nil),
            LuaValue::String(s) => match &*s.to_str()? {
                "selectable" => Ok(Value::Int(0)),
                "unavailable" => Ok(Value::Int(1)),
                other => Err(mlua::Error::runtime(format!(
                    "a button's state is \"selectable\" or \"unavailable\", not {other:?}"
                ))),
            },
            _ => Err(mlua::Error::runtime(format!("a button's state is its name, not a {}", v.type_name()))),
        },
        // A mood or a palette.
        HookCall::Rules { hook: hook @ (RulesHook::StartingMood | RulesHook::NaviPalette), .. } => match &v {
            LuaValue::Nil => Ok(Value::Nil),
            LuaValue::Integer(n) if (0..=255).contains(n) => Ok(Value::Int(i64::from(*n))),
            LuaValue::Number(n) if n.fract() == 0.0 && (0.0..=255.0).contains(n) => Ok(Value::Int(*n as i64)),
            _ => Err(mlua::Error::runtime(format!("{} returns a byte or nil, not {v:?}", hook.name()))),
        },
        // A color shader (16 bits: 15-bit RGB555 + bit 15 = subtract).
        HookCall::Rules { hook: RulesHook::NaviShader, .. } => match &v {
            LuaValue::Nil => Ok(Value::Nil),
            LuaValue::Integer(n) if (0..=0xFFFF).contains(n) => Ok(Value::Int(i64::from(*n))),
            LuaValue::Number(n) if n.fract() == 0.0 && (0.0..=65535.0).contains(n) => Ok(Value::Int(*n as i64)),
            _ => Err(mlua::Error::runtime(format!("navi_shader returns a 16-bit color shader or nil, not {v:?}"))),
        },
        // A hand size.
        HookCall::Rules { hook: RulesHook::CustomHandSize, .. } => match &v {
            LuaValue::Nil => Ok(Value::Nil),
            LuaValue::Integer(n) if (0..=255).contains(n) => Ok(Value::Int(i64::from(*n))),
            LuaValue::Number(n) if n.fract() == 0.0 && (0.0..=255.0).contains(n) => Ok(Value::Int(*n as i64)),
            _ => Err(mlua::Error::runtime(format!("custom.hand_size returns a count of chips, not {v:?}"))),
        },
        // The ticks a party battle's custom screen is held (none: 0).
        HookCall::Rules { hook: RulesHook::CustomHold, .. } => match &v {
            LuaValue::Nil => Ok(Value::Nil),
            LuaValue::Integer(n) if (0..=0x7FFF).contains(n) => Ok(Value::Int(i64::from(*n))),
            LuaValue::Number(n) if n.fract() == 0.0 && (0.0..=32767.0).contains(n) => Ok(Value::Int(*n as i64)),
            _ => Err(mlua::Error::runtime(format!("custom_hold returns ticks or nil, not {v:?}"))),
        },
        // Whether a switch request stands: an answer of false refuses it.
        HookCall::Rules { hook: RulesHook::SwitchRequested | RulesHook::SwitchAsked, .. } => match &v {
            LuaValue::Nil => Ok(Value::Nil),
            LuaValue::Boolean(b) => Ok(Value::Bool(*b)),
            _ => Err(mlua::Error::runtime(format!("a switch's hook returns a boolean or nil, not a {}", v.type_name()))),
        },
        HookCall::Rules { .. } => Ok(Value::Nil),
    }
}

/// A module's value as plain data (`ContentHost::module_data`): a flag, a
/// whole number, a string, a definition (by its key), a list, a table by
/// keys (in key order); a function left out.
pub fn plain_data(v: &LuaValue, bound: &Bound, depth: u32) -> mlua::Result<saito_content_api::Data> {
    use saito_content_api::{Data, DataKey};
    if depth > 16 {
        return Err(mlua::Error::runtime("data nested past 16 tables"));
    }
    Ok(match v {
        LuaValue::Nil | LuaValue::Function(_) => Data::Nil,
        LuaValue::Boolean(b) => Data::Bool(*b),
        LuaValue::Integer(i) => Data::Int(lua_int(*i)),
        LuaValue::Number(n) if n.fract() == 0.0 && n.abs() < 9.0e15 => Data::Int(*n as i64),
        LuaValue::String(s) => Data::Str(s.to_str()?.to_string()),
        LuaValue::Table(t) => {
            if let Some((r, h)) = bound.def(v) {
                let key = bound.key(r, h).ok_or_else(|| mlua::Error::runtime(format!("{r} {h} has no key")))?;
                return Ok(Data::Ref(r, key.to_string()));
            }
            let n = t.raw_len();
            let mut entries = Vec::new();
            for pair in t.clone().pairs::<LuaValue, LuaValue>() {
                let (k, x) = pair?;
                if matches!(x, LuaValue::Function(_)) {
                    continue;
                }
                let key = match &k {
                    LuaValue::String(s) => DataKey::Str(s.to_str()?.to_string()),
                    LuaValue::Integer(i) => DataKey::Int(lua_int(*i)),
                    LuaValue::Number(f) if f.fract() == 0.0 => DataKey::Int(*f as i64),
                    other => return Err(mlua::Error::runtime(format!("a table keyed by names or numbers, not {}", other.type_name()))),
                };
                entries.push((key, plain_data(&x, bound, depth + 1)?));
            }
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            // (A sequence, 1 to n, is a list.)
            if n > 0 && entries.len() == n && entries.iter().all(|(k, _)| matches!(k, DataKey::Int(i) if (1..=n as i64).contains(i))) {
                Data::List(entries.into_iter().map(|(_, x)| x).collect())
            } else {
                Data::Map(entries)
            }
        }
        other => return Err(mlua::Error::runtime(format!("no data is a {}", other.type_name()))),
    })
}

#[cfg(test)]
mod field_type_tests {
    use super::*;

    /// The types made once are each field's own: a variant's number is its
    /// place in `ALL`.
    #[test]
    fn a_field_type_is_its_fields() {
        fn check<T: FieldTypes + std::fmt::Debug>() {
            for (i, &f) in T::all().iter().enumerate() {
                assert_eq!(f.index(), i, "{f:?}");
                assert_eq!(*f.field_type(), f.made(), "{f:?}");
            }
        }
        check::<ObjectField>();
        check::<ActorField>();
        check::<OverlayField>();
        check::<SpriteField>();
        check::<CollisionField>();
        check::<NaviStat>();
        check::<BattleInfo>();
        check::<HudField>();
        check::<HandField>();
    }
}

