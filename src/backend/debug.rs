use ifmt::iprintln;

use crate::backend::chunk::{Chunk, Instruction, OpCode};

#[derive(Debug, Clone)]
pub struct Debugger
{
    last_line: Option<usize>,
    func_idx: usize,
}

impl Debugger
{
    pub fn new() -> Self
    {
        Debugger { last_line: None, func_idx: 0 }
    }

    pub fn dissemble_inst(&mut self, chunk: &Chunk, inst: &Instruction)
    {
        while self.func_idx < chunk.func_infos.len() && chunk.func_infos[self.func_idx].entry == inst.offset
        {
            println!("== {} ==", chunk.func_infos[self.func_idx].name);
            self.func_idx += 1;
        }

        print!("{:04} ", inst.offset);

        if let Some(prev) = self.last_line
        {
            if inst.span.line == prev
            {
                print!("   | ");
            }
            else
            {
                print!("{:4} ", inst.span.line);
            }
        }
        else
        {
            print!("{:4} ", inst.span.line);
        }
        self.last_line = Some(inst.span.line);

        // 调用 Chunk 提供的格式化打印方法
        chunk.print_opcode_and_operands(inst);
    }
}

impl Chunk
{
    pub fn disassemble(&self)
    {
        let mut debugger = Debugger::new();
        iprintln!("==== {self.name} ====");
        for inst in &self.code
        {
            debugger.dissemble_inst(self, inst);
        }
        println!();
    }

    fn print_opcode_and_operands(&self, inst: &Instruction)
    {
        use OpCode::*;
        match inst.opcode
        {
            Const => self.print_constant("CONST", inst),
            Pop => self.print_simple("POP"),
            Dup => self.print_simple("DUP"),
            Return => self.print_simple("RETURN"),
            Add => self.print_simple("ADD"),
            Sub => self.print_simple("SUB"),
            Mul => self.print_simple("MUL"),
            Div => self.print_simple("DIV"),
            Equal => self.print_simple("EQUAL"),
            Less => self.print_simple("LESS"),
            Greater => self.print_simple("GREATER"),
            GreaterEq => self.print_simple("GREATER_EQ"),
            LessEq => self.print_simple("LESS_EQ"),
            NotEqual => self.print_simple("NOT_EQUAL"),
            And => self.print_simple("AND"),
            Or => self.print_simple("OR"),
            Neg => self.print_simple("NEG"),
            Not => self.print_simple("NOT"),
            GetLocal => self.print_index("GET_LOCAL", inst),
            SetLocal => self.print_index("SET_LOCAL", inst),
            GetGlobal => self.print_index("GET_GLOBAL", inst),
            SetGlobal => self.print_index("SET_GLOBAL", inst),
            Jump => self.print_jump("JUMP", inst),
            JumpIfFalse => self.print_jump("JUMP_IF_FALSE", inst),
            JumpIfTrue => self.print_jump("JUMP_IF_TRUE", inst),
            Loop => self.print_jump("LOOP", inst),
            NewArray => self.print_simple("NEW_ARRAY"),
            GetIndex => self.print_simple("INDEX_GET"),
            SetIndex => self.print_simple("INDEX_SET"),
            NewRecord => self.print_simple("NEW_RECORD"),
            GetField => self.print_field("GET_FIELD", inst),
            SetField => self.print_field("SET_FIELD", inst),
            Call => self.print_call("CALL", inst),
            CallNative => self.print_call_native("CALL_NATIVE", inst),
            RefLocal => self.print_index("REF_LOCAL", inst),
            RefGlobal => self.print_index("REF_GLOBAL", inst),
            LoadRef => self.print_simple("LOAD_REF"),
            StoreRef => self.print_simple("STORE_REF"),
        }
    }

    fn print_simple(&self, name: &str)
    {
        println!("{name}");
    }

    fn print_constant(&self, name: &str, inst: &Instruction)
    {
        let idx = inst.operands[0].as_index();
        let val = &self.constants[idx];
        println!("{:<24} {:>4}  [ {:?} ]", name, idx, val);
    }

    fn print_index(&self, name: &str, inst: &Instruction)
    {
        let slot = inst.operands[0].as_index();
        println!("{:<24} {:>4}", name, slot);
    }

    fn print_jump(&self, name: &str, inst: &Instruction)
    {
        let offset = inst.operands[0].as_offset();
        let target = (inst.offset as isize + offset + 1) as usize;
        println!("{:<24} {:>4}  -> {}", name, offset, target);
    }

    fn print_field(&self, name: &str, inst: &Instruction)
    {
        let idx = inst.operands[0].as_field_offset();
        println!("{:<24}    field_idx:{}", name, idx);
    }

    fn print_call(&self, name: &str, inst: &Instruction)
    {
        let entry = inst.operands[0].as_index();
        let count = inst.operands[1].as_count();
        println!("{:<24}    entry:{} count:{}", name, entry, count);
    }

    fn print_call_native(&self, name: &str, inst: &Instruction)
    {
        let idx = inst.operands[0].as_index();
        let native_name = &self.native_funcs[idx];
        let count = inst.operands[1].as_count();
        println!("{:<24}    {} count:{}", name, native_name, count);
    }
}
