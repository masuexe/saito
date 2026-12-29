//! Small, closed execution surface for Rock.Hit and its ordinary damage paths.
//! Resolve field slots, calls and byte offsets once, before taking any snapshots.
use super::class::{Class, Reader};
use crate::{Game, ScratchPad, inflate};

#[derive(Clone, Copy, Debug)]
enum Array {
    MotionData,
    Wait,
    Skills,
    Moves,
    Row(usize),
    Id,
    Point,
}

#[derive(Clone, Copy, Debug)]
enum Value {
    This,
    Int(i32),
    Ref(Array),
}

#[derive(Clone, Copy, Debug)]
enum Op {
    Push(Value),
    Load(usize),
    Store(usize),
    Increment(usize, i32),
    Read(usize),
    Write(usize, bool),
    Row,
    Element,
    SetElement,
    Math(u8),
    Branch(u8, usize),
    Call(Method),
    Return(bool),
    Unsupported,
}

#[derive(Clone, Copy, Debug)]
enum Method {
    Hit,
    Delete,
    Animate,
    InitMoves,
}

pub struct Program {
    methods: [Vec<Op>; 4],
    fields: Vec<String>,
    motion_data: Vec<i32>,
    waits: Vec<i32>,
}

// One Rock receiver and its own set of class statics per side. The input
// tables and decoded methods live in Program and cannot change during a hit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    fields: Vec<i32>,
    pub skills: [i32; 9],
    moves: [[i32; 7]; 22],
    id: [i32; 2],
    pub point: [i32; 2],
}

type Result<T> = std::result::Result<T, &'static str>;

impl Program {
    fn slot(&mut self, name: &str) -> usize {
        self.fields
            .iter()
            .position(|n| n == name)
            .unwrap_or_else(|| {
                self.fields.push(name.to_owned());
                self.fields.len() - 1
            })
    }

    fn decode(&mut self, class: &Class, code: &[u8]) -> Option<Vec<Op>> {
        use Op::*;
        use Value::*;
        let mut ops = Vec::new();
        let mut offsets = vec![None; code.len()];
        let mut r = Reader(code);
        while !r.0.is_empty() {
            let pc = code.len() - r.0.len();
            offsets[pc] = Some(ops.len());
            let op = match r.byte()? {
                n @ 0x02..=0x08 => Push(Int(n as i32 - 3)),
                0x10 => Push(Int(r.byte()? as i8 as i32)),
                0x15 => Load(r.byte()? as usize),
                n @ 0x1a..=0x1d => Load((n - 0x1a) as usize),
                0x2a => Push(This),
                0x2e => Element,
                0x32 => Row,
                0x36 => Store(r.byte()? as usize),
                n @ 0x3b..=0x3e => Store((n - 0x3b) as usize),
                0x4f => SetElement,
                0x57 => Unsupported, // only reached after an unsupported call
                n @ (0x60 | 0x64 | 0x68 | 0x6c | 0x70) => Math(n),
                0x84 => Increment(r.byte()? as usize, r.byte()? as i8 as i32),
                n @ (0x99..=0xa4 | 0xa7) => {
                    Branch(n, pc.checked_add_signed(r.short()? as i16 as isize)?)
                }
                0xac => Return(true),
                0xb1 => Return(false),
                n @ (0xb2 | 0xb3 | 0xb5) => {
                    let member = class.member(r.short()?)?;
                    match member {
                        ("app/Rock", "move", "[[I") => Push(Ref(Array::Moves)),
                        ("app/Rock", "ani_id", "[I") => Push(Ref(Array::Id)),
                        ("app/Rock", "ani_pt", "[I") => Push(Ref(Array::Point)),
                        ("app/CpCanvas", "skill_kouka", "[I") => Push(Ref(Array::Skills)),
                        ("app/CpCanvas", "rock_mo", "[I") => Push(Ref(Array::MotionData)),
                        ("app/CpCanvas", "wait_data", "[I") => Push(Ref(Array::Wait)),
                        (owner @ ("app/Rock" | "app/CpCanvas"), field, "I") => {
                            let slot = self.slot(&format!("{owner}.{field}"));
                            if n == 0xb2 {
                                Read(slot)
                            } else {
                                Write(slot, n == 0xb5)
                            }
                        }
                        _ => Unsupported,
                    }
                }
                0xb6 | 0xb8 => match class.member(r.short()?)? {
                    ("app/Rock", "Syoumetu", "()V") => Call(Method::Delete),
                    ("app/Rock", "AniSet", "(I)V") => Call(Method::Animate),
                    _ => Unsupported,
                },
                _ => return None,
            };
            ops.push(op);
        }
        for op in &mut ops {
            if let Branch(_, target) = op {
                *target = (*offsets.get(*target)?)?;
            }
        }
        Some(ops)
    }

    pub fn read(bytes: &[u8], pad: &ScratchPad) -> Option<Self> {
        if pad.game() != Game::Pon {
            return None;
        }
        let class = Class::read(bytes)?;
        let moves = pad.entry(26)?;
        let waits = inflate(pad.entry(36)?, 45 * 8)?;
        if moves.len() != 22 * 8 || waits.len() != 45 * 8 {
            return None;
        }
        let mut p = Self {
            methods: Default::default(),
            fields: vec![],
            motion_data: moves
                .as_chunks::<8>()
                .0
                .iter()
                .flat_map(|m| [3, 2, 1, 0, 7, 6].map(|i| i32::from(m[i])))
                .collect(),
            waits: waits
                .as_chunks::<8>()
                .0
                .iter()
                .flat_map(|w| w[..5].iter().copied().map(i32::from))
                .collect(),
        };
        for (method, name, desc) in [
            (Method::Hit, "Hit", "(III)Z"),
            (Method::Delete, "Syoumetu", "()V"),
            (Method::Animate, "AniSet", "(I)V"),
            (Method::InitMoves, "MoveSet", "()V"),
        ] {
            p.methods[method as usize] = p.decode(&class, class.code(name, desc)?)?;
        }
        Some(p)
    }

    pub fn field(&self, name: &str) -> usize {
        self.fields
            .iter()
            .position(|s| s == name)
            .expect("known JP field")
    }
    pub fn start(&self, hp: i32) -> Result<State> {
        let mut state = State {
            fields: vec![0; self.fields.len()],
            skills: [0; 9],
            moves: [[0; 7]; 22],
            id: [0; 2],
            point: [0; 2],
        };
        state[self.field("app/Rock.hp")] = hp;
        state[self.field("app/Rock.bas_no")] = -1;
        self.run(Method::InitMoves, &mut state, &[], &mut 8192)?;
        Ok(state)
    }

    pub fn hit(&self, state: &mut State, args: [i32; 3]) -> Result<bool> {
        // A path leaving this subset must not leak partial field writes.
        let mut next = state.clone();
        let accepted = self
            .run(Method::Hit, &mut next, &args, &mut 1024)?
            .ok_or("missing Hit result")?;
        *state = next;
        Ok(accepted != 0)
    }

    fn run(
        &self,
        method: Method,
        state: &mut State,
        args: &[i32],
        fuel: &mut usize,
    ) -> Result<Option<i32>> {
        use Op::*;
        use Value::*;
        let mut locals = [0i32; 8];
        locals[1..=args.len()].copy_from_slice(args);
        let mut stack = Vec::with_capacity(16);
        let mut pc = 0;
        let code = &self.methods[method as usize];
        loop {
            *fuel = fuel.checked_sub(1).ok_or("instruction limit")?;
            if stack.len() > 16 {
                return Err("stack limit");
            }
            let op = *code.get(pc).ok_or("invalid pc")?;
            pc += 1;
            match op {
                Push(v) => stack.push(v),
                Load(i) => stack.push(Int(*locals.get(i).ok_or("invalid local")?)),
                Store(i) => *locals.get_mut(i).ok_or("invalid local")? = int(&mut stack)?,
                Increment(i, n) => {
                    let slot = locals.get_mut(i).ok_or("invalid local")?;
                    *slot = slot.wrapping_add(n);
                }
                Read(i) => stack.push(Int(state[i])),
                Write(i, instance) => {
                    let value = int(&mut stack)?;
                    if instance {
                        receiver(&mut stack)?;
                    }
                    state[i] = value;
                }
                Row => {
                    let i = int(&mut stack)? as usize;
                    if !matches!(stack.pop(), Some(Ref(Array::Moves))) || i >= state.moves.len() {
                        return Err("invalid move row");
                    }
                    stack.push(Ref(Array::Row(i)));
                }
                Element => {
                    let i = int(&mut stack)? as usize;
                    let array: &[i32] = match stack.pop() {
                        Some(Ref(Array::MotionData)) => &self.motion_data,
                        Some(Ref(Array::Wait)) => &self.waits,
                        Some(Ref(Array::Skills)) => &state.skills,
                        Some(Ref(Array::Row(row))) => &state.moves[row],
                        _ => return Err("invalid array read"),
                    };
                    stack.push(Int(*array.get(i).ok_or("invalid array index")?));
                }
                SetElement => {
                    let value = int(&mut stack)?;
                    let i = int(&mut stack)? as usize;
                    let array: &mut [i32] = match stack.pop() {
                        Some(Ref(Array::Row(row))) => &mut state.moves[row],
                        Some(Ref(Array::Id)) => &mut state.id,
                        Some(Ref(Array::Point)) => &mut state.point,
                        _ => return Err("invalid array write"),
                    };
                    *array.get_mut(i).ok_or("invalid array index")? = value;
                }
                Math(n) => {
                    let b = int(&mut stack)?;
                    let a = int(&mut stack)?;
                    stack.push(Int(match n {
                        0x60 => a.wrapping_add(b),
                        0x64 => a.wrapping_sub(b),
                        0x68 => a.wrapping_mul(b),
                        0x6c if b != 0 => a.wrapping_div(b),
                        0x70 if b != 0 => a.wrapping_rem(b),
                        _ => return Err("division by zero"),
                    }));
                }
                Branch(0xa7, target) => pc = target,
                Branch(n, target) => {
                    let b = if n >= 0x9f { int(&mut stack)? } else { 0 };
                    let a = int(&mut stack)?;
                    if match (n - 0x99) % 6 {
                        0 => a == b,
                        1 => a != b,
                        2 => a < b,
                        3 => a >= b,
                        4 => a > b,
                        _ => a <= b,
                    } {
                        pc = target;
                    }
                }
                Call(callee) => {
                    let arg = if matches!(callee, Method::Animate) {
                        Some(int(&mut stack)?)
                    } else {
                        None
                    };
                    receiver(&mut stack)?;
                    self.run(callee, state, arg.as_slice(), fuel)?;
                }
                Return(value) => {
                    return if value {
                        int(&mut stack).map(Some)
                    } else {
                        Ok(None)
                    };
                }
                Unsupported => return Err("outside supported Rock.Hit paths"),
            }
        }
    }
}

impl std::ops::Index<usize> for State {
    type Output = i32;
    fn index(&self, i: usize) -> &i32 {
        &self.fields[i]
    }
}
impl std::ops::IndexMut<usize> for State {
    fn index_mut(&mut self, i: usize) -> &mut i32 {
        &mut self.fields[i]
    }
}

fn int(stack: &mut Vec<Value>) -> Result<i32> {
    match stack.pop() {
        Some(Value::Int(x)) => Ok(x),
        _ => Err("expected int"),
    }
}
fn receiver(stack: &mut Vec<Value>) -> Result<()> {
    match stack.pop() {
        Some(Value::This) => Ok(()),
        _ => Err("expected Rock receiver"),
    }
}

#[test]
fn failed_execution_never_commits_a_partial_hit() {
    // Synthetic programs exercise the execution limits without a local JAR.
    use Op::*;
    let mut p = Program {
        methods: std::array::from_fn(|_| vec![Return(false)]),
        fields: vec!["app/Rock.hp".into(), "app/Rock.bas_no".into()],
        motion_data: vec![],
        waits: vec![],
    };
    let mut s = p.start(90).unwrap();
    let original = s.clone();
    for (failure, reason) in [
        (Branch(0xa7, 2), "instruction limit"),
        (Unsupported, "outside supported Rock.Hit paths"),
        (Math(0x60), "expected int"),
    ] {
        p.methods[Method::Hit as usize] = vec![Load(2), Write(0, false), failure];
        assert_eq!(p.hit(&mut s, [0, 20, 0]), Err(reason));
        assert_eq!(s, original);
    }
}
