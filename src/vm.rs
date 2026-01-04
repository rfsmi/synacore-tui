use itertools::Itertools;

macro_rules! count_params {
    ($_:ident $($rest:ident)*) => {1 + count_params!($($rest)*)};
    () => {0}
}

macro_rules! match_op {
    {$vm:ident, $([$code:literal $($params:ident)*] => $block:expr),* $(,)?} => {
        let vm: &mut VM = $vm;
        match &vm.rom[vm.ip..] {
            $(
                &[$code, $($params,)* ..] => {
                    vm.ip += 1 + count_params!($($params)*);
                    $block
                },
            )*
            &[op, ..] => {
                return Err(Error::Unimplemented(op));
            },
            [] => {
                return Err(Error::IpOoB(vm.ip));
            },
        }
    };
}

pub enum Error {
    Unimplemented(i32),
    IpOoB(usize),
    InvalidOperand(i32),
}

pub enum Effect {
    Print(char),
    Halt,
}

#[derive(Debug, Clone)]
pub struct VM {
    pub ip: usize,
    pub rom: Vec<i32>,
    pub regs: [i32; 8],
    pub stack: Vec<i32>,
}

impl VM {
    pub fn new(program: &[u8]) -> Self {
        assert!(program.len() % 2 == 0);
        let mut rom = Vec::with_capacity(program.len() / 2);
        for (&l, &h) in program.iter().tuples() {
            let (l, h) = (l as i32, h as i32);
            rom.push(h << 8 | l);
        }
        Self {
            rom,
            regs: [0; _],
            ip: 0,
            stack: Vec::new(),
        }
    }

    fn get(&self, val: i32) -> Result<i32, Error> {
        match val {
            0..=32767 => Ok(val),
            32768..32775 => Ok(self.regs[val as usize - 32768]),
            _ => Err(Error::InvalidOperand(val)),
        }
    }

    pub fn step(&mut self) -> Result<Option<Effect>, Error> {
        match_op!(self,
            [0] => return Ok(Some(Effect::Halt)),
            [6 a] => self.ip = self.get(a)? as usize,
            [7 a b] => if self.get(a)? != 0 {
                self.ip = self.get(b)? as usize;
            },
            [8 a b] => if self.get(a)? == 0 {
                self.ip = self.get(b)? as usize;
            },
            [19 a] => return match char::from_u32(a as u32) {
                Some(c) => Ok(Some(Effect::Print(c))),
                None => Err(Error::InvalidOperand(a))
            },
            [21] => (),
        );
        Ok(None)
    }
}
