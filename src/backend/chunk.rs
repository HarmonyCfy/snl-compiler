use serde::{Deserialize, Serialize};

use crate::util::{
    ast::Span,
    value::{ConstValue, Value},
};

#[rustfmt::skip]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OpCode {
    /// 从当前函数返回. 无操作数. 栈行为: 无.
    Return,
    /// 加载常量. 操作数: `Index(常量池索引)`. 栈行为: 压入常量值.
    Const,
    /// 弹出栈顶值. 无操作数. 栈行为: 弹出栈顶值.
    Pop,
    /// 复制栈顶值. 无操作数. 栈行为: 压入栈顶值.
    Dup,

    // ---- 二元运算 ----
    /// 整数加法. 无操作数. 栈行为: 弹出右值, 弹出左值, 压入左+右.
    Add,
    /// 整数减法. 无操作数. 栈行为: 弹出右值, 弹出左值, 压入左-右.
    Sub,
    /// 整数乘法. 无操作数. 栈行为: 弹出右值, 弹出左值, 压入左*右.
    Mul,
    /// 整数除法. 无操作数. 栈行为: 弹出右值, 弹出左值, 压入左/右(若除零则错误).
    Div,
    /// 等于比较. 无操作数. 栈行为: 弹出右, 弹出左, 压入 bool(left == right).
    Equal,
    /// 小于比较. 无操作数. 栈行为: 弹出右, 弹出左, 压入 bool(left < right).
    Less,
    /// 大于比较. 无操作数. 栈行为: 弹出右, 弹出左, 压入 bool(left > right).
    Greater,
    /// 不等于比较. 无操作数. 栈行为: 弹出右, 弹出左, 压入 bool(left != right).
    NotEqual,
    /// 小于等于比较. 无操作数. 栈行为: 弹出右, 弹出左, 压入 bool(left <= right).
    LessEq,
    /// 大于等于比较. 无操作数. 栈行为: 弹出右, 弹出左, 压入 bool(left >= right).
    GreaterEq,

    // ---- 一元运算 ----
    /// 逻辑非. 无操作数. 栈行为: 弹出值, 压入 bool(!value).
    Not,
    /// 算术取负. 无操作数. 栈行为: 弹出整数, 压入 -value.
    Neg,

    // ---- 逻辑运算(暂未短路) ----
    /// 逻辑与. 无操作数. 栈行为: 弹出右, 弹出左, 压入 bool(left && right).
    And,
    /// 逻辑或. 无操作数. 栈行为: 弹出右, 弹出左, 压入 bool(left || right).
    Or,

    // ---- 变量存取 ----
    /// 读取局部变量. 操作数: `Index(槽位)`. 栈行为: 压入局部变量值.
    GetLocal,
    /// 写入局部变量. 操作数: `Index(槽位)`. 栈行为: 弹出栈顶值, 存入指定槽位.
    SetLocal,
    /// 读取全局变量. 操作数: `Index(槽位)`. 栈行为: 压入全局变量值.
    GetGlobal,
    /// 写入全局变量. 操作数: `Index(槽位)`. 栈行为: 弹出栈顶值, 存入指定槽位.
    SetGlobal,

    // ---- 控制流 ----
    /// 无条件跳转. 操作数: `Offset(偏移量)`. 栈行为: 无. ip 加上偏移量.
    Jump,
    /// 条件跳转. 操作数: `Offset(偏移量)`. 栈行为: 弹出条件值, 若为 true 则跳转.
    JumpIfTrue,
    /// 条件跳转. 操作数: `Offset(偏移量)`. 栈行为: 弹出条件值, 若为 false 则跳转.
    JumpIfFalse,
    /// 循环回跳(同无条件跳转, 但用于结构化循环). 操作数: `Offset(偏移量)`. 栈行为: 无. ip 加上偏移量.
    Loop,

    // ---- 数组 ----
    /// 创建数组. 无操作数, 但需栈上顺序压入: `low, top, len, default_val`. 
    /// 栈行为: 弹出 low, top, len, default_val, 压入新数组.
    NewArray,
    /// 读取数组元素. 无操作数. 栈行为: 弹出索引, 弹出数组引用, 压入 element.
    GetIndex,
    /// 写入数组元素. 无操作数. 栈行为: 弹出值, 弹出索引, 弹出数组引用, 写入元素.
    SetIndex,

    // ---- 记录 ----
    /// 创建记录. 操作数: `Index(字段名常量索引)`, `Count(字段数)`. 栈行为: 按字段顺序弹出字段值, 压入新记录.
    NewRecord,
    /// 读取记录字段. 操作数: `FieldOffset(字段索引)`. 栈行为: 弹出记录引用, 压入字段值.
    GetField,
    /// 写入记录字段. 操作数: `FieldOffset(字段索引)`. 栈行为: 弹出值, 弹出记录引用, 写入字段.
    SetField,

    // ---- 函数 ----
    /// 调用函数. 操作数: `Index(函数入口指令索引)`, `Count(参数个数)`,  `Count(局部变量总数)`. 
    /// 栈行为: 弹出 arg_count 个参数值，压入返回值(无返回值时忽略).
    Call,
    /// 向栈压入局部变量引用. 无操作数. 栈行为: 压入引用.
    RefLocal,
    /// 向栈压入全局变量引用. 无操作数. 栈行为: 压入引用.
    RefGlobal,
    /// 读取引用. 无操作数. 栈行为: 弹出引用, 压入引用指向的值.
    LoadRef,
    /// 写入引用. 无操作数. 栈行为: 弹出值, 弹出引用, 写入引用指向的值.
    StoreRef,
    /// 调用原生函数. 操作数: `Index(函数入口指令索引)`, `Count(参数个数)`. 
    /// 栈行为: 弹出参数, 压入返回值(无返回值时忽略).
    CallNative,

}

/// 指令操作数类型
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Operand
{
    /// 无符号索引（常量池索引、局部槽位、全局槽位等）
    Index(usize),
    /// 跳转偏移（相对于当前指令的偏移量，正数向前，负数向后）
    Offset(isize),
    /// 数量（参数个数、数组长度等）
    Count(usize),
    /// 记录字段偏移
    FieldOffset(usize),
}

impl Operand
{
    pub fn as_index(&self) -> usize
    {
        match self
        {
            Operand::Index(v) => *v,
            _ => panic!("Expected Index operand"),
        }
    }
    pub fn as_offset(&self) -> isize
    {
        match self
        {
            Operand::Offset(v) => *v,
            _ => panic!("Expected Offset operand"),
        }
    }
    pub fn as_count(&self) -> usize
    {
        match self
        {
            Operand::Count(v) => *v,
            _ => panic!("Expected Count operand"),
        }
    }

    pub fn as_field_offset(&self) -> usize
    {
        match self
        {
            Operand::FieldOffset(v) => *v,
            _ => panic!("Expected FieldOffset operand"),
        }
    }
}

/// 单条指令
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Instruction
{
    pub offset: usize,
    pub span: Span,
    pub opcode: OpCode,
    pub operands: Vec<Operand>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProcInfo
{
    pub name: String,
    pub entry: usize,
    pub locals_cnt: usize,
}

#[derive(Debug, Clone)]
pub struct Chunk
{
    pub name: String,
    pub code: Vec<Instruction>,
    pub constants: Vec<Value>,
    pub func_infos: Vec<ProcInfo>,
    pub main_entry: usize,
    pub global_cnt: usize,
    pub native_funcs: Vec<String>,
}

impl Chunk
{
    pub fn new() -> Self
    {
        Chunk {
            name: String::new(),
            code: vec![],
            constants: vec![],
            func_infos: vec![],
            main_entry: 0,
            global_cnt: 0,
            native_funcs: vec![],
        }
    }

    pub fn write(&mut self, span: Span, opcode: OpCode, oprands: Vec<Operand>) -> usize
    {
        let offset = self.code.len();
        self.code.push(Instruction { offset, span, opcode, operands: oprands });
        offset
    }

    pub fn add_constant(&mut self, value: Value) -> usize
    {
        // 常量去重
        if let Value::Int(_) | Value::Char(_) | Value::Bool(_) | Value::Str(_) = &value
        {
            for (i, c) in self.constants.iter().enumerate()
            {
                if c == &value
                {
                    return i;
                }
            }
        }

        self.constants.push(value);
        self.constants.len() - 1
    }

    pub fn count(&self) -> usize
    {
        self.code.len()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConstChunk
{
    pub name: String,
    pub code: Vec<Instruction>,
    pub constants: Vec<ConstValue>,
    pub func_infos: Vec<ProcInfo>,
    pub main_entry: usize,
    pub global_cnt: usize,
    pub native_funcs: Vec<String>,
}

impl ConstChunk
{
    pub fn from_chunk(chunk: Chunk) -> Self
    {
        let name = chunk.name;
        let code = chunk.code;
        let constants = chunk.constants.into_iter().map(|v| v.to_const()).collect();
        let func_infos = chunk.func_infos;
        let main_entry = chunk.main_entry;
        let global_cnt = chunk.global_cnt;
        let native_funcs = chunk.native_funcs;
        ConstChunk { name, code, constants, func_infos, main_entry, global_cnt, native_funcs }
    }

    pub fn to_chunk(self) -> Chunk
    {
        let name = self.name;
        let code = self.code;
        let constants = self.constants.into_iter().map(|v| v.to_value()).collect();
        let func_infos = self.func_infos;
        let main_entry = self.main_entry;
        let global_cnt = self.global_cnt;
        let native_funcs = self.native_funcs;
        Chunk { name, code, constants, func_infos: func_infos, main_entry, global_cnt, native_funcs }
    }

    pub fn save_chunk_json_compact_lines(&self, path: &str) -> std::io::Result<()>
    {
        use std::io::Write;
        let mut file = std::fs::File::create(path)?;

        writeln!(file, "{{")?;
        writeln!(file, "  \"name\": {},", serde_json::to_string(&self.name)?)?;
        writeln!(file, "  \"main_entry\": {},", serde_json::to_string(&self.main_entry)?)?;
        writeln!(file, "  \"global_cnt\": {},", self.global_cnt)?;

        // 输出常量池
        writeln!(file, "  \"constants\": {},", serde_json::to_string(&self.constants)?)?;

        writeln!(file, "  \"func_infos\": {},", serde_json::to_string(&self.func_infos)?)?;

        // 输出指令数组，每条指令一行
        writeln!(file, "  \"code\": [")?;
        for (i, inst) in self.code.iter().enumerate()
        {
            let inst_json = serde_json::to_string(inst)?; // 紧凑的指令 JSON
            if i < self.code.len() - 1
            {
                writeln!(file, "    {},", inst_json)?;
            }
            else
            {
                writeln!(file, "    {}", inst_json)?;
            }
        }
        writeln!(file, "  ]")?;
        writeln!(file, "}}")?;
        Ok(())
    }
}
