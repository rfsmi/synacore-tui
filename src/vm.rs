use itertools::Itertools;

macro_rules! count_params {
    ($_:ident $($rest:ident)*) => {1 + count_params!($($rest)*)};
    () => {0}
}

macro_rules! match_op {
    {$vm:ident, $([$code:literal $($params:ident)*] => $block:expr),* $(,)?} => {
        let vm: &mut VM = $vm;
        match &vm.mem[vm.ip as usize..] {
            $(
                &[$code, $($params,)* ..] => {
                    vm.ip += 1 + count_params!($($params)*);
                    $block
                },
            )*
            &[op, ..] => {
                return Err(format!("op {op} unimplemented"));
            },
            [] => {
                return Err(format!("ip {} out of bounds", vm.ip));
            },
        }
    };
}

pub enum Effect {
    Print(char),
    Halt,
}

#[derive(Debug, Clone)]
pub struct VM {
    pub ip: u32,
    pub mem: Vec<u32>,
    pub regs: [u32; 8],
    pub stack: Vec<u32>,
}

impl VM {
    pub fn new(program: &[u8]) -> Self {
        assert!(program.len() % 2 == 0);
        let mut rom = Vec::with_capacity(program.len() / 2);
        for (&l, &h) in program.iter().tuples() {
            let (l, h) = (l as u32, h as u32);
            rom.push(h << 8 | l);
        }
        Self {
            mem: rom,
            regs: [0; _],
            ip: 0,
            stack: Vec::new(),
        }
    }

    fn get_mem(&self, addr: u32) -> Result<u32, String> {
        let addr = self.get(addr)?;
        match self.mem.get(addr as usize) {
            Some(&val) => Ok(val),
            None => Err(format!("addr {addr} out of bounds")),
        }
    }

    fn get_mem_mut(&mut self, addr: u32) -> Result<&mut u32, String> {
        let addr = self.get(addr)?;
        match self.mem.get_mut(addr as usize) {
            Some(val) => Ok(val),
            None => Err(format!("addr {addr} out of bounds")),
        }
    }

    fn get(&self, val: u32) -> Result<u32, String> {
        let val = match val {
            0..=32767 => val,
            32768..=32775 => self.regs[val as usize - 32768],
            _ => return Err(format!("Invalid operand {val:X>04}")),
        };
        Ok(val % 32768)
    }

    fn get_mut(&mut self, reg: u32) -> Result<&mut u32, String> {
        match reg {
            32768..=32775 => Ok(&mut self.regs[reg as usize - 32768]),
            _ => Err(format!("Invalid reg {reg:X>04}")),
        }
    }

    pub fn step(&mut self) -> Result<Option<Effect>, String> {
        match_op!(self,
            [0] => return Ok(Some(Effect::Halt)),
            [1 a b] => *self.get_mut(a)? = self.get(b)?,
            [2 a] => self.stack.push(self.get(a)?),
            [3 a] => match self.stack.pop() {
                Some(b) => *self.get_mut(a)? = b,
                None => return Err(format!("Stack exhausted")),
            },
            [4 a b c] => *self.get_mut(a)? = (self.get(b)? == self.get(c)?).into(),
            [5 a b c] => *self.get_mut(a)? = (self.get(b)? > self.get(c)?).into(),
            [6 a] => self.ip = self.get(a)?,
            [7 a b] => if self.get(a)? != 0 {
                self.ip = self.get(b)?;
            },
            [8 a b] => if self.get(a)? == 0 {
                self.ip = self.get(b)?;
            },
            [9 a b c] => *self.get_mut(a)? = self.get(b)? + self.get(c)?,
            [10 a b c] => *self.get_mut(a)? = self.get(b)? * self.get(c)?,
            [11 a b c] => *self.get_mut(a)? = self.get(b)? % self.get(c)?,
            [12 a b c] => *self.get_mut(a)? = self.get(b)? & self.get(c)?,
            [13 a b c] => *self.get_mut(a)? = self.get(b)? | self.get(c)?,
            [14 a b] => *self.get_mut(a)? = !self.get(b)?,
            [15 a b] => *self.get_mut(a)? = self.get_mem(b)?,
            [16 a b] => *self.get_mem_mut(a)? = self.get(b)?,
            [17 a] => {
                self.stack.push(self.ip as u32);
                self.ip = self.get(a)?;
            },
            [18] => match self.stack.pop() {
                Some(val) => self.ip = val,
                None => return Ok(Some(Effect::Halt)),
            },
            [19 a] => {
                let a = self.get(a)?;
                return match char::from_u32(a) {
                    Some(c) => Ok(Some(Effect::Print(c))),
                    None => Err(format!("{a:X>04} not ascii"))
                }
            },
            [21] => (),
        );
        Ok(None)
    }
}
