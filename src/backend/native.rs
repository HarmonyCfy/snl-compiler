use ifmt::iformat;
use lazy_static::lazy_static;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::SystemTime;

use crate::{
    backend::vm::Vm,
    frontend::semantic_analyzer::type_table::{TypeRef, TypeTable},
    util::value::Value,
};

pub type NativeFn = fn(&mut Vm, &[Value]) -> Result<Value, String>;

#[derive(Debug, Clone)]
pub struct NativeFuncDef
{
    pub func: NativeFn,
    pub params: Option<Vec<TypeRef>>, // None 表示任意参数个数和类型
    pub return_type: TypeRef,
}

pub fn clock(_vm: &mut Vm, _args: &[Value]) -> Result<Value, String>
{
    let millis =
        SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_err(|e| e.to_string())?.as_millis()
            as i32;
    Ok(Value::Int(millis))
}

pub fn write(vm: &mut Vm, args: &[Value]) -> Result<Value, String>
{
    vm.output_str(&args.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" "));
    vm.output_str("\n");
    Ok(Value::None)
}

fn format(_vm: &mut Vm, args: &[Value]) -> Result<Value, String>
{
    let fmt_str = args[0].as_str();
    let fmt_args = &args[1..];

    let mut result = String::new();
    let mut arg_idx = 0;
    let mut arg_cnt = 0;
    let mut chars = fmt_str.chars().peekable();

    while let Some(c) = chars.next()
    {
        if c == '{' && chars.peek() == Some(&'{')
        // 忽略 {{
        {
            result.push('{');
            chars.next();
        }
        else if c == '}'
        {
            // 忽略 }}
            if chars.peek() == Some(&'}')
            {
                result.push('}');
                chars.next();
            }
            else
            {
                return Err("格式化字符串中有未闭合的'}'".to_string());
            }
        }
        else if c == '{'
        // 参数开始
        {
            let mut placeholder = String::new();
            loop
            {
                match chars.next()
                {
                    Some('}') => break,
                    Some(c) => placeholder.push(c),
                    None => return Err("格式化字符串中有未闭合的'{'".to_string()),
                }
            }

            if placeholder.is_empty()
            {
                if arg_idx >= fmt_args.len()
                {
                    return Err(iformat!("格式化字符串中第 {arg_idx + 1} 个隐式占位符缺少对应的参数"));
                }
                result.push_str(&fmt_args[arg_idx].to_string());
                arg_idx += 1;
                arg_cnt += 1;
            }
            else if let Ok(pos) = placeholder.parse::<usize>()
            {
                if pos >= fmt_args.len()
                {
                    return Err(iformat!(
                        "格式化字符串占位符 {arg_idx} 超出范围,参数数量: {fmt_args.len()}"
                    ));
                }
                result.push_str(&fmt_args[pos].to_string());
                arg_cnt += 1;
            }
            else
            {
                result.push_str(&format!("{{{placeholder}}}"));
            }
        }
        else
        {
            result.push(c);
        }
    }

    if arg_cnt != fmt_args.len()
    {
        return Err(iformat!("格式化字符串参数数量({fmt_args.len()})与占位符数量({arg_cnt})不匹配"));
    }
    Ok(Value::Str(Rc::new(result)))
}

pub fn print(vm: &mut Vm, args: &[Value]) -> Result<Value, String>
{
    let res = format(vm, args)?;
    vm.output_str(res.as_str());
    Ok(Value::None)
}

pub fn println(vm: &mut Vm, args: &[Value]) -> Result<Value, String>
{
    print(vm, args)?;
    vm.output_str("\n");
    Ok(Value::None)
}

pub fn nat_read(_vm: &mut Vm, args: &[Value]) -> Result<Value, String>
{
    let type_tag = args[0].as_int() as usize;
    let mut input = String::new();
    std::io::stdin().read_line(&mut input).map_err(|e| e.to_string())?;
    match type_tag
    {
        TypeTable::INT =>
        {
            let val: i32 = input.trim().parse().map_err(|_| "需要整数".to_string())?;
            Ok(Value::Int(val))
        }
        TypeTable::CHAR =>
        {
            let ch = input.chars().next().ok_or("需要字符".to_string())?;
            Ok(Value::Char(ch))
        }
        TypeTable::STR =>
        {
            let s = input.trim_end_matches(|c| c == '\n' || c == '\r').to_string();
            Ok(Value::Str(Rc::new(s)))
        }
        _ => panic!("无效的read类型标签"),
    }
}

/// 返回所有原生函数注册信息（顺序固定，即索引）
pub fn all_natives() -> Vec<(&'static str, NativeFuncDef)>
{
    use crate::frontend::semantic_analyzer::type_table::TypeTable;

    let mut natives = Vec::new();

    let mut add_native = |name: &'static str, func, params, return_type| {
        natives.push((name, NativeFuncDef { func, params, return_type }));
    };

    add_native("clock", clock, Some(vec![]), TypeTable::INT);
    add_native("write", write, None, TypeTable::UNIT);
    add_native("format", format, None, TypeTable::STR);
    add_native("print", print, None, TypeTable::UNIT);
    add_native("println", println, None, TypeTable::UNIT);
    add_native("#read", nat_read, Some(vec![TypeTable::INT]), TypeTable::UNIT);

    natives
}

lazy_static! {
    pub static ref NATIVE_FNS: Vec<(&'static str, NativeFuncDef)> = all_natives();
    pub static ref NATIVE_FN_MAP: HashMap<String, NativeFn> =
        all_natives().iter().map(|(name, def)| (name.to_string(), def.func)).collect();
}

pub fn get_native_fn(name: &str) -> Option<NativeFn>
{
    NATIVE_FN_MAP.get(name).copied()
}
