use crate::util::ast::Span;
use crate::util::error::Result;
use ifmt::iformat;
use std::collections::HashMap;

/// 快速创建错误, 返回 Result<T> 的错误变体: error!(error_kind, span, message)
macro_rules! error {
    ($error_kind: ident, $span: expr, $message: expr) => {{
        let message = iformat!($message);
        use crate::util::error::{CompileError::*, ErrorKind, SnlError};
        Err(SnlError {
            kind: ErrorKind::Compile($error_kind),
            message,
            line: $span.line,
            column: $span.column,
        })
    }};
}

#[derive(Debug, Clone, PartialEq)]
pub enum SymbolKind
{
    Type, // 类型名
    Var,  // 变量名或参数名
    Func, // 函数名
}

/// 符号表中一个条目的信息
#[derive(Debug, Clone)]
pub struct Symbol
{
    pub name: String,                            // 标识符名字
    pub kind: SymbolKind,                        // 种类
    pub type_ref: usize,                         // 对应类型在类型表中的索引（对函数无意义）
    pub depth: usize,                            // 定义时的嵌套深度（0 为全局）
    pub func_params: Option<Vec<FuncParamInfo>>, // 函数特有的信息：形参列表
}

impl Symbol
{
    pub fn new(
        name: impl Into<String>, kind: SymbolKind, type_ref: usize, depth: usize,
        func_params: impl Into<Option<Vec<FuncParamInfo>>>,
    ) -> Self
    {
        Symbol { name: name.into(), kind, type_ref, depth, func_params: func_params.into() }
    }
}

/// 函数形参的简化信息（供符号表存储）
#[derive(Debug, Clone)]
pub struct FuncParamInfo
{
    pub type_ref: usize,
    pub is_ref: bool,
}

/// 栈式符号表：每个作用域是一个 HashMap
pub struct SymbolTable
{
    scopes: Vec<HashMap<String, Symbol>>,
}

impl SymbolTable
{
    pub fn new() -> Self
    {
        SymbolTable { scopes: vec![HashMap::new()] }
    }
    /// 进入新作用域
    pub fn enter_scope(&mut self)
    {
        self.scopes.push(HashMap::new());
    }

    /// 退出作用域
    pub fn exit_scope(&mut self)
    {
        self.scopes.pop();
    }

    /// 当前嵌套深度(从0开始)
    pub fn current_depth(&self) -> usize
    {
        self.scopes.len().saturating_sub(1)
    }

    /// 在当前最内层作用域中定义一个新符号; 同名符号已存在时,返回 SnlError。
    pub fn define(&mut self, sym: Symbol, span: Span) -> Result<()>
    {
        let scope = self.scopes.last_mut().unwrap();
        if scope.contains_key(&sym.name)
        {
            return error!(DuplicateDefinition, span, "标识符 {sym.name} 重复定义");
        }
        scope.insert(sym.name.clone(), sym);
        Ok(())
    }

    /// 从内向外查找符号,返回第一个匹配的
    pub fn resolve(&self, name: &str) -> Option<&Symbol>
    {
        for scope in self.scopes.iter().rev()
        {
            if let Some(sym) = scope.get(name)
            {
                return Some(sym);
            }
        }
        None
    }

    /// 可变查找
    pub fn lookup_mut(&mut self, name: &str) -> Option<&mut Symbol>
    {
        for scope in self.scopes.iter_mut().rev()
        {
            if let Some(sym) = scope.get_mut(name)
            {
                return Some(sym);
            }
        }
        None
    }

    /// 查找标识符,并检查其种类是否为期望的种类,失败时返回 SnlError。
    pub fn resolve_kind(&self, name: &str, expected: SymbolKind, span: Span) -> Result<&Symbol>
    {
        if let Some(sym) = self.resolve(name)
        {
            if sym.kind != expected
            {
                return error!(
                    UnexpectedIdentifierKind,
                    span, "'{name}' 期望类型是 {expected:?}，但实际是 {sym.kind:?}"
                );
            }
            Ok(sym)
        }
        else
        {
            error!(UndefinedIdentifier, span, "未定义的标识符 '{name}'")
        }
    }

    /// 查找函数
    pub fn resolve_func(&self, name: &str, span: Span) -> Result<&Symbol>
    {
        if let Some(sym) = self.resolve(name)
        {
            if sym.kind != SymbolKind::Func
            {
                return error!(NotAProcedure, span, "'{name}' 不是函数");
            }
            Ok(sym)
        }
        else
        {
            error!(UndefinedIdentifier, span, "未定义的函数 '{name}'")
        }
    }
}
