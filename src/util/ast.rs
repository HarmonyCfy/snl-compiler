use serde::{Deserialize, Serialize};

use crate::{frontend::semantic_analyzer::type_table::TypeRef, util::value::Value};

/// 源码位置信息
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Span
{
    pub line: usize,
    pub column: usize,
}

impl Span
{
    pub fn new(line: usize, column: usize) -> Self
    {
        Span { line, column }
    }

    pub fn zero() -> Self
    {
        Span { line: 0, column: 0 }
    }
}

#[derive(Debug, Clone)]
pub struct Program
{
    pub name: String,
    pub type_defs: Vec<TypeDefs>,
    pub var_decls: Vec<VarDecl>,
    pub func_decls: Vec<FuncDecl>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct TypeDefs
{
    pub name: String,
    pub type_expr: TypeExpr,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum TypeExpr
{
    Int,
    Char,
    Str,
    Bool,
    Array
    {
        low: i32,
        top: i32,
        elem_type: Box<TypeExpr>,
    },
    Record
    {
        fields: Vec<FieldDecl>,
    },
    Alias(String),
    Unit,
    Empty,
}

#[derive(Debug, Clone)]
pub struct FieldDecl
{
    pub name: String,
    pub type_expr: TypeExpr,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct VarDecl
{
    pub type_expr: TypeExpr,
    pub names: Vec<String>,
    pub type_ref: Option<TypeRef>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct FreeVar
{
    pub name: String,
    pub type_ref: TypeRef,
    pub is_mut: bool,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct FuncDecl
{
    pub name: String,
    pub span: Span,
    pub params: Vec<Param>,
    pub ret_type_expr: TypeExpr,
    pub ret_type_ref: Option<TypeRef>,
    pub type_decls: Vec<TypeDefs>,
    pub var_decls: Vec<VarDecl>,
    pub func_decls: Vec<FuncDecl>,
    pub body: Vec<Stmt>,
    pub free_vars: Vec<FreeVar>,
    pub depth: usize,
}

#[derive(Debug, Clone)]
pub struct Param
{
    pub name: String,
    pub param_type: TypeExpr,
    pub is_ref: bool,
    pub type_ref: Option<TypeRef>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum Stmt
{
    Assign
    {
        left: Expr,
        right: Expr,
        span: Span,
    },
    Let
    {
        name: String,
        type_ann: Option<TypeExpr>,
        value: Expr,
        type_ref: Option<TypeRef>,
        span: Span,
    },
    If
    {
        cond: Expr,
        then_stmts: Vec<Stmt>,
        else_stmts: Vec<Stmt>,
        span: Span,
    },
    While
    {
        cond: Expr,
        body: Vec<Stmt>,
        span: Span,
    },
    Block
    {
        var_decls: Vec<VarDecl>,
        stmts: Vec<Stmt>,
        span: Span,
    },
    Read(Expr, Span),
    Return(Option<Expr>, Span),
    Expr(Expr, Span),
    Empty(Span),
}

#[derive(Debug, Clone)]
pub enum Expr
{
    Ident(String, Span, Option<TypeRef>),
    Literal(Value, Span, Option<TypeRef>),
    Binary
    {
        left: Box<Expr>,
        op: BinOp,
        right: Box<Expr>,
        type_ref: Option<TypeRef>,
        span: Span,
    },
    Unary
    {
        op: UnOp,
        right: Box<Expr>,
        type_ref: Option<TypeRef>,
        span: Span,
    },
    ArrayAccess
    {
        array: Box<Expr>,
        index: Box<Expr>,
        type_ref: Option<TypeRef>,
        span: Span,
    },
    FieldAccess
    {
        object: Box<Expr>,
        field: String,
        type_ref: Option<TypeRef>,
        span: Span,
    },
    Call
    {
        name: String,
        args: Vec<Expr>,
        type_ref: Option<TypeRef>,
        span: Span,
    },
    Empty(Span, Option<TypeRef>),
}

impl Expr
{
    pub fn span(&self) -> Span
    {
        match self
        {
            Expr::Ident(_, span, _) => *span,
            Expr::Literal(_, span, _) => *span,
            Expr::Binary { span, .. } => *span,
            Expr::Unary { span, .. } => *span,
            Expr::ArrayAccess { span, .. } => *span,
            Expr::FieldAccess { span, .. } => *span,
            Expr::Empty(span, _) => *span,
            Expr::Call { span, .. } => *span,
        }
    }

    pub fn type_ref(&self) -> Option<TypeRef>
    {
        match self
        {
            Expr::Ident(_, _, tr) => *tr,
            Expr::Literal(_, _, tr) => *tr,
            Expr::Binary { type_ref, .. } => *type_ref,
            Expr::Unary { type_ref, .. } => *type_ref,
            Expr::ArrayAccess { type_ref, .. } => *type_ref,
            Expr::FieldAccess { type_ref, .. } => *type_ref,
            Expr::Empty(_, tr) => *tr,
            Expr::Call { type_ref, .. } => *type_ref,
        }
    }

    pub fn set_type_ref(&mut self, tr: TypeRef)
    {
        match self
        {
            Expr::Ident(_, _, type_ref) => *type_ref = Some(tr),
            Expr::Literal(_, _, type_ref) => *type_ref = Some(tr),
            Expr::Binary { type_ref, .. } => *type_ref = Some(tr),
            Expr::Unary { type_ref, .. } => *type_ref = Some(tr),
            Expr::ArrayAccess { type_ref, .. } => *type_ref = Some(tr),
            Expr::FieldAccess { type_ref, .. } => *type_ref = Some(tr),
            Expr::Empty(_, type_ref) => *type_ref = Some(tr),
            Expr::Call { type_ref, .. } => *type_ref = Some(tr),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum BinOp
{
    Add,
    Sub,
    Mul,
    Div,
    And,
    Or,
    Less,
    LessEq,
    Equal,
    NotEqual,
    Greater,
    GreaterEq,
}

#[derive(Debug, Clone, Copy)]
pub enum UnOp
{
    Neg,
    Not,
}
