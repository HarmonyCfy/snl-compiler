use ifmt::iformat;
use rccell::RcCell;

use crate::backend::chunk::{Chunk, Instruction, OpCode};
use crate::backend::debug::Debugger;
use crate::backend::native::{get_native_fn, NativeFn};
use crate::util::error::Result;
use crate::util::value::{Array, Value};

/// 创建一个错误: error!(self, message)
macro_rules! error {
    ($self: ident, $message: expr) => {{
        use crate::util::error::{ErrorKind, SnlError};
        let message = iformat!($message);
        let span = &$self.chunk.code[$self.ip].span;
        SnlError { kind: ErrorKind::Runtime, message, line: span.line, column: span.column }
    }};
}

/// 创建一个错误变体的Result: report!(self, message)
macro_rules! report {
    ($self: ident, $message: expr) => {{
        Err(error!($self, $message))
    }};
}

/// 获取当前帧: frame!(self)
macro_rules! frame {
    ($self: ident) => {
        $self.frames.last_mut().expect("无活动帧")
    };
}

#[derive(Debug, Clone)]
struct Frame
{
    locals: Vec<Value>,
    return_ip: usize,
}

#[derive(Debug)]
pub struct Vm
{
    pub stack_trace: bool,
    pub output: String,
    chunk: Chunk,
    ip: usize,
    stack: Vec<Value>,
    frames: Vec<Frame>,
    native_funcs: Vec<NativeFn>,
    debugger: Option<Debugger>,
}

impl Vm
{
    pub fn new(chunk: Chunk) -> Self
    {
        let main_frame = Frame { locals: vec![Value::None; chunk.global_cnt], return_ip: 0 };
        let main_entry = chunk.main_entry;

        let stack_trace =
            std::env::var("SNL_TRACE").map(|v| v == "1" || v.to_lowercase() == "true").unwrap_or(true);

        let native_funcs: Vec<NativeFn> = chunk
            .native_funcs
            .iter()
            .map(|name| get_native_fn(name).expect(&format!("未知原生函数: {name}")))
            .collect();

        Vm {
            chunk,
            ip: main_entry,
            stack: vec![],
            frames: vec![main_frame],
            debugger: Some(Debugger::new()),
            stack_trace,
            output: String::new(),
            native_funcs,
        }
    }

    pub fn run(&mut self) -> Result<()>
    {
        if self.stack_trace
        {
            println!("==== trace ====");
        }
        loop
        {
            let inst = &self.chunk.code[self.ip];
            let inst_idx = self.ip;

            use OpCode::*;
            match inst.opcode
            {
                Return =>
                {
                    if self.frames.len() > 1
                    {
                        let frame = self.frames.pop().unwrap();
                        self.ip = frame.return_ip;
                    }
                    else
                    {
                        return Ok(());
                    }
                }
                Const =>
                {
                    let idx = inst.operands[0].as_index();
                    let val = self.chunk.constants[idx].clone();
                    self.push(val);
                }
                Pop =>
                {
                    self.pop();
                }
                Dup =>
                {
                    let val = self.peek().clone();
                    self.push(val);
                }
                Add | Sub | Mul | Div | Equal | Less | Greater | NotEqual | LessEq | GreaterEq | And
                | Or =>
                {
                    let opcode = inst.opcode;
                    let b = self.pop();
                    let a = self.pop();
                    let res = match opcode
                    {
                        Add => match (a, b)
                        {
                            (Value::Int(a), Value::Int(b)) => Value::Int(a + b),
                            (Value::Str(a), Value::Str(b)) => Value::Str(format!("{a}{b}").into()),
                            _ => panic!("+ 运算符只能用于数字和字符串,此错误应该在语法检查阶段检测到"),
                        },
                        Sub => Value::Int(a.as_int() - b.as_int()),
                        Mul => Value::Int(a.as_int() * b.as_int()),
                        Div =>
                        {
                            if b == Value::Int(0)
                            {
                                return report!(self, "除数不能为0");
                            }
                            Value::Int(a.as_int() / b.as_int())
                        }
                        Equal => Value::Bool(a == b),
                        Less => Value::Bool(a.as_int() < b.as_int()),
                        Greater => Value::Bool(a.as_int() > b.as_int()),
                        NotEqual => Value::Bool(a != b),
                        LessEq => Value::Bool(a.as_int() <= b.as_int()),
                        GreaterEq => Value::Bool(a.as_int() >= b.as_int()),
                        And => Value::Bool(a.as_bool() && b.as_bool()),
                        Or => Value::Bool(a.as_bool() || b.as_bool()),
                        _ => unreachable!(),
                    };
                    self.push(res);
                }
                Not | Neg =>
                {
                    let opcode = inst.opcode;
                    let val = self.pop();
                    let res = match opcode
                    {
                        Not => Value::Bool(!val.as_bool()),
                        Neg => Value::Int(-val.as_int()),
                        _ => unreachable!(),
                    };
                    self.push(res);
                }
                GetLocal =>
                {
                    let slot = inst.operands[0].as_index();
                    self.check_frame_slots(slot);
                    let val = frame!(self).locals[slot].clone();
                    self.push(val);
                }
                SetLocal =>
                {
                    let slot = inst.operands[0].as_index();
                    self.check_frame_slots(slot);
                    frame!(self).locals[slot] = self.pop();
                }
                GetGlobal =>
                {
                    let slot = inst.operands[0].as_index();
                    let val = self.frames[0].locals[slot].clone();
                    self.push(val);
                }
                SetGlobal =>
                {
                    let slot = inst.operands[0].as_index();
                    let val = self.pop();
                    self.frames[0].locals[slot] = val;
                }
                Jump | Loop =>
                {
                    let offset = inst.operands[0].as_offset();
                    self.ip = ((self.ip as isize) + offset + 1) as usize;
                }
                JumpIfFalse =>
                {
                    let offset = inst.operands[0].as_offset();
                    let val = self.pop();
                    if !val.as_bool()
                    {
                        self.ip = ((self.ip as isize) + offset + 1) as usize;
                    }
                }
                JumpIfTrue =>
                {
                    let offset = inst.operands[0].as_offset();
                    let val = self.pop();
                    if val.as_bool()
                    {
                        self.ip = ((self.ip as isize) + offset + 1) as usize;
                    }
                }
                NewArray =>
                {
                    let defalult_val = self.pop();
                    let top = self.pop().as_int();
                    let low = self.pop().as_int();
                    let arr = RcCell::new(Array::new(defalult_val, low, top));
                    self.push(Value::Array(arr));
                }
                GetIndex =>
                {
                    let idx = self.pop().as_int();
                    let arr = self.pop().as_array();
                    let arr = arr.borrow();
                    if let Some(val) = arr.try_get(idx)
                    {
                        self.push(val.clone());
                    }
                    else
                    {
                        return report!(self, "数组索引越界, 索引为{idx}, 数组范围为{arr.low}..{arr.top}");
                    }
                }
                SetIndex =>
                {
                    let val = self.pop();
                    let idx = self.pop().as_int();
                    let arr = self.pop().as_array();
                    let mut arr = arr.borrow_mut();
                    if arr.try_set(idx, val).is_none()
                    {
                        return report!(self, "数组索引越界, 索引为{idx}, 数组范围为{arr.low}..{arr.top}");
                    }
                }
                NewRecord =>
                {
                    let names_idx = inst.operands[0].as_index();
                    let num_fields = inst.operands[1].as_count();
                    let names_val = &self.chunk.constants[names_idx];
                    let field_names = if let Value::FieldNames(names) = names_val
                    {
                        names.clone()
                    }
                    else
                    {
                        return report!(self, "NewRecord 常量类型错误");
                    };

                    // 栈顶是最后压入的字段值，所以需反向弹出
                    let mut values = Vec::with_capacity(num_fields);
                    for _ in 0..num_fields
                    {
                        values.push(self.pop());
                    }
                    values.reverse(); // 恢复成字段定义顺序
                    let fields: Vec<(String, Value)> = field_names.into_iter().zip(values).collect();
                    self.push(Value::Record(RcCell::new(fields)));
                }
                GetField =>
                {
                    let field_idx = inst.operands[0].as_field_offset();

                    let record = self.pop().as_record();
                    let record = record.borrow();

                    if field_idx >= record.len()
                    {
                        panic!("字段索引越界");
                    }
                    self.stack.push(record[field_idx].1.clone());
                }
                SetField =>
                {
                    let field_idx = inst.operands[0].as_field_offset();
                    let val = self.pop();
                    let record = self.pop().as_record();
                    let mut record = record.borrow_mut();
                    if field_idx >= record.len()
                    {
                        panic!("字段索引越界");
                    }
                    record[field_idx].1 = val;
                }
                Call =>
                {
                    let entry = inst.operands[0].as_index();
                    let arg_nums = inst.operands[1].as_count();
                    let locals_cnt = inst.operands[2].as_count();

                    let mut args = Vec::with_capacity(arg_nums);
                    for _ in 0..arg_nums
                    {
                        args.push(self.pop());
                    }
                    args.reverse();

                    let mut func_locals = vec![Value::None; locals_cnt];
                    for (i, v) in args.into_iter().enumerate()
                    {
                        func_locals[i] = v;
                    }
                    let frame = Frame { locals: func_locals, return_ip: self.ip + 1 };
                    self.frames.push(frame);
                    self.ip = entry;
                }
                CallNative =>
                {
                    let idx = inst.operands[0].as_index();
                    let arg_count = inst.operands[1].as_count();
                    let func = *self.native_funcs.get(idx).expect(&format!("无效的函数索引:{idx}"));

                    let mut args = Vec::with_capacity(arg_count);
                    for _ in 0..arg_count
                    {
                        args.push(self.pop());
                    }
                    args.reverse();

                    let ret = func(self, &args).or_else(|s| report!(self, s))?;
                    self.push(ret);
                }
                RefLocal =>
                {
                    let slot = inst.operands[0].as_index();
                    let frame_idx = self.frames.len() - 1;
                    self.stack.push(Value::Ref(frame_idx, slot));
                }
                RefGlobal =>
                {
                    let slot = inst.operands[0].as_index();
                    self.stack.push(Value::Ref(0, slot));
                }
                LoadRef =>
                {
                    let (addr, frame_idx) = self.pop().as_ref();
                    let frame = &self.frames[frame_idx];
                    if addr < frame.locals.len()
                    {
                        let val = frame.locals[addr].clone();
                        self.stack.push(val);
                    }
                    else
                    {
                        panic!("LoadRef: 非法地址 addr:{addr} locals:{}", frame.locals.len());
                    }
                }
                StoreRef =>
                {
                    let (addr, frame_idx) = self.pop().as_ref();
                    let val = self.pop();
                    let frame = &mut self.frames[frame_idx];
                    if addr < frame.locals.len()
                    {
                        frame.locals[addr] = val;
                    }
                    else
                    {
                        panic!("StoreRef: 非法地址 addr:{addr} locals:{}", frame.locals.len());
                    }
                }
            }

            if self.ip == inst_idx
            {
                self.ip += 1;
            }

            if self.stack_trace
            {
                self.print_stack_trace(self.chunk.code[inst_idx].clone());
            }
        }
    }

    /// 输出字符串到缓冲区,没有默认换行
    pub fn output_str(&mut self, output: &str)
    {
        if self.stack_trace
        {
            self.output.push_str(output);
        }
        else
        {
            print!("{output}");
        }
    }

    fn push(&mut self, val: Value)
    {
        self.stack.push(val);
    }

    fn pop(&mut self) -> Value
    {
        self.stack.pop().expect("栈溢出")
    }

    fn peek(&self) -> &Value
    {
        self.stack.last().expect("栈溢出")
    }

    fn check_frame_slots(&self, slot: usize)
    {
        let frame = self.frames.last().expect("栈帧为空");
        if slot >= frame.locals.len()
        {
            panic!("无效的slot, slot: {slot}, frame: {frame:?}")
        }
    }

    fn print_stack_trace(&mut self, inst: Instruction)
    {
        if let Some(debugger) = &mut self.debugger
        {
            debugger.dissemble_inst(&self.chunk, &inst);

            if self.stack.is_empty()
            {
                println!("          [ ]");
            }
            else
            {
                print!("          [ ");
                for (i, val) in self.stack.iter().enumerate()
                {
                    if i > 0
                    {
                        print!(", ");
                    }
                    print!("{val:?}");
                }
                println!(" ]");
            }
        }
    }
}
