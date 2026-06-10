use crate::backend::native::NATIVE_FNS;
use crate::frontend::semantic_analyzer::{
    sym_table::{FuncParamInfo, Symbol, SymbolKind, SymbolTable},
    type_table::{TypeKind, TypeRef, TypeTable},
};
use crate::util::ast::*;
use crate::util::error::{ErrorCollector, Result};
use crate::util::value::Value;
use ifmt::iformat;

/// 快速报告错误: report!(self, error_kind, span, message)
macro_rules! report {
    ($self: ident, $error_kind: ident, $span: expr, $message: expr) => {{
        let message = iformat!($message);
        use crate::util::error::{CompileError::*, ErrorKind, SnlError};
        $self.ec.report(SnlError {
            kind: ErrorKind::Compile($error_kind),
            message,
            line: $span.line,
            column: $span.column,
        })
    }};
}

pub trait SemanticResult<T>
{
    fn or_report(self, ec: &mut ErrorCollector, default: T) -> T;
}

impl<T> SemanticResult<T> for Result<T>
{
    fn or_report(self, ec: &mut ErrorCollector, default: T) -> T
    {
        match self
        {
            Ok(t) => t,
            Err(e) =>
            {
                ec.report(e.clone());
                default
            }
        }
    }
}

pub struct SemanticAnalyzer<'a>
{
    pub sym_table: SymbolTable,
    pub type_table: TypeTable,
    pub ec: &'a mut ErrorCollector,
    pub return_type: TypeRef,
}

impl<'a> SemanticAnalyzer<'a>
{
    /// 创建分析器，预定义基本类型标识符
    pub fn new(ec: &'a mut ErrorCollector) -> Self
    {
        let type_table = TypeTable::new();
        let mut sym_table = SymbolTable::new();

        // 将基本类型名插入符号表，方便用户直接使用 int/char/bool/str
        let _ =
            sym_table.define(Symbol::new("int", SymbolKind::Type, TypeTable::INT, 0, None), Span::zero());

        let _ =
            sym_table.define(Symbol::new("char", SymbolKind::Type, TypeTable::CHAR, 0, None), Span::zero());

        let _ =
            sym_table.define(Symbol::new("bool", SymbolKind::Type, TypeTable::BOOL, 0, None), Span::zero());

        let _ =
            sym_table.define(Symbol::new("str", SymbolKind::Type, TypeTable::STR, 0, None), Span::zero());

        SemanticAnalyzer { sym_table, type_table, ec, return_type: TypeTable::UNIT }
    }

    fn depth(&self) -> usize
    {
        self.sym_table.current_depth()
    }

    pub fn register_natives(&mut self)
    {
        for (name, def) in NATIVE_FNS.iter()
        {
            let proc_params = def.params.as_ref().map(|params| {
                params
                    .iter()
                    .enumerate()
                    .map(|(_, p)| FuncParamInfo { type_ref: *p, is_ref: false })
                    .collect()
            });

            let sym = Symbol::new(name.to_string(), SymbolKind::Func, def.return_type, 0, proc_params);
            self.sym_table.define(sym, Span::zero()).ok();
        }
    }

    /// 对程序进行语义分析：先收集声明,再类型检查
    pub fn analyze(&mut self, program: &mut Program)
    {
        self.pass1_declarations(program);
        self.pass2_type_check(program);
    }

    /// 第一遍：声明收集
    fn pass1_declarations(&mut self, program: &mut Program)
    {
        // 收集全局类型定义
        for td in &program.type_defs
        {
            self.declare_type_def(td);
        }
        // 收集全局变量声明
        for vd in &mut program.var_decls
        {
            self.declare_var_decl(vd);
        }
        // 收集全局函数声明
        for fd in &mut program.func_decls
        {
            self.declare_func_decl(fd);
        }
    }

    /// 处理一条类型定义
    fn declare_type_def(&mut self, td: &TypeDefs)
    {
        let span = td.span;
        let type_ref = self.type_table.add_type_from_expr(&td.type_expr);
        let sym = Symbol::new(td.name.clone(), SymbolKind::Type, type_ref, 0, None);
        self.sym_table.define(sym, span).or_report(self.ec, ());
    }

    /// 处理一组变量声明
    fn declare_var_decl(&mut self, vd: &mut VarDecl)
    {
        let span = vd.span;
        // 解析类型：对于别名，需要通过符号表查找
        let type_ref = self.resolve_type_of(&vd.type_expr, span);
        vd.type_ref = Some(type_ref);
        for name in &vd.names
        {
            let sym = Symbol::new(name.clone(), SymbolKind::Var, type_ref, self.depth(), None);
            self.sym_table.define(sym, span).or_report(self.ec, ());
        }
    }

    /// 处理函数声明（包含嵌套声明）
    fn declare_func_decl(&mut self, fd: &mut FuncDecl)
    {
        let span = fd.span;

        let ret_type_ref = self.resolve_type_of(&fd.ret_type_expr, span);
        fd.ret_type_ref = Some(ret_type_ref);

        // 定义函数名
        let func_sym = Symbol::new(fd.name.clone(), SymbolKind::Func, ret_type_ref, self.depth(), None);
        self.sym_table.define(func_sym, span).or_report(self.ec, ());

        // 进入作用域
        self.sym_table.enter_scope();

        // 设置函数的深度
        let func_depth = self.depth();
        fd.depth = func_depth;
        // 更新符号表中的函数深度
        if let Some(func_sym_mut) = self.sym_table.lookup_mut(&fd.name)
        {
            func_sym_mut.depth = func_depth;
        }

        // 处理参数
        let mut param_infos = vec![];
        for param in &mut fd.params
        {
            let type_ref = self.resolve_type_of(&param.param_type, span);
            param.type_ref = Some(type_ref);
            let param_sym = Symbol::new(param.name.clone(), SymbolKind::Var, type_ref, self.depth(), None);
            self.sym_table.define(param_sym, span).or_report(self.ec, ());
            param_infos.push(FuncParamInfo { type_ref, is_ref: param.is_ref });
        }

        // 更新函数符号的形参信息
        if let Some(func_sym_mut) = self.sym_table.lookup_mut(&fd.name)
        {
            func_sym_mut.func_params = Some(param_infos);
        }

        // 处理函数内部的声明（类型、变量、嵌套函数）
        for td in &fd.type_decls
        {
            self.declare_type_def(td);
        }
        for vd in &mut fd.var_decls
        {
            self.declare_var_decl(vd);
        }
        for inner_fd in &mut fd.func_decls
        {
            self.declare_func_decl(inner_fd);
        }

        self.finish_func_decl(fd);

        // 离开函数作用域
        self.sym_table.exit_scope();
    }

    /// 解析 TypeExpr 对应的 TypeRef, 若别名未定义，报告错误并返回 ERROR 类型。
    fn resolve_type_of(&mut self, texpr: &TypeExpr, span: Span) -> TypeRef
    {
        match texpr
        {
            TypeExpr::Int => TypeTable::INT,
            TypeExpr::Char => TypeTable::CHAR,
            TypeExpr::Bool => TypeTable::BOOL,
            TypeExpr::Str => TypeTable::STR,
            TypeExpr::Array { .. } | TypeExpr::Record { .. } =>
            {
                // 匿名复合类型：先加入类型表再返回索引
                self.type_table.add_type_from_expr(texpr)
            }
            TypeExpr::Alias(name, ..) => match self.sym_table.resolve_kind(name, SymbolKind::Type, span)
            {
                Ok(sym) => sym.type_ref,
                Err(e) =>
                {
                    self.ec.report(e);
                    TypeTable::ERROR
                }
            },
            TypeExpr::Unit => TypeTable::UNIT,
            TypeExpr::Empty => TypeTable::ERROR,
        }
    }

    /// 第二遍：类型检查
    fn pass2_type_check(&mut self, program: &mut Program)
    {
        for stmt in &mut program.body
        {
            self.check_stmt(stmt);
        }

        // 检查所有函数体（包括嵌套函数）
        for fd in &mut program.func_decls
        {
            self.check_func_body(fd);
        }
    }

    // 检查函数体
    fn check_func_body(&mut self, fd: &mut FuncDecl)
    {
        // 进入作用域
        self.sym_table.enter_scope();

        // 重新插入参数符号
        for param in &fd.params
        {
            let sym = Symbol::new(
                param.name.clone(),
                SymbolKind::Var,
                param.type_ref.unwrap_or(TypeTable::ERROR),
                self.depth(),
                None,
            );
            self.sym_table.define(sym, fd.span).ok(); // 忽略重复定义（第一遍已检查）
        }

        // 重新插入局部变量符号
        for vd in &fd.var_decls
        {
            let var_type = vd.type_ref.unwrap_or(TypeTable::ERROR);
            for name in &vd.names
            {
                let sym = Symbol::new(name.clone(), SymbolKind::Var, var_type, self.depth(), None);
                self.sym_table.define(sym, vd.span).ok();
            }
        }

        //  收集参数信息（用于自身和嵌套函数的符号）
        let self_params: Vec<FuncParamInfo> = fd
            .params
            .iter()
            .map(|p| FuncParamInfo { type_ref: p.type_ref.unwrap_or(TypeTable::ERROR), is_ref: p.is_ref })
            .collect();

        // 插入自身函数名（支持递归）
        let self_sym = Symbol::new(
            fd.name.clone(),
            SymbolKind::Func,
            0, // 返回类型，当前为函数
            self.depth(),
            self_params.clone(),
        );
        self.sym_table.define(self_sym, fd.span).ok();

        // 插入直接声明的嵌套函数名
        for inner in &fd.func_decls
        {
            let inner_params: Vec<FuncParamInfo> = inner
                .params
                .iter()
                .map(|p| FuncParamInfo {
                    type_ref: p.type_ref.unwrap_or(TypeTable::ERROR),
                    is_ref: p.is_ref,
                })
                .collect();
            let inner_sym =
                Symbol::new(inner.name.clone(), SymbolKind::Func, 0, self.depth(), inner_params);
            self.sym_table.define(inner_sym, inner.span).ok();
        }

        // 保存旧的返回类型并更新
        let old_return = self.return_type;
        self.return_type = fd.ret_type_ref.unwrap();

        // 递归检查函数体内的语句
        for stmt in &mut fd.body
        {
            self.check_stmt(stmt);
        }

        // 递归处理嵌套的内部函数
        for inner_fd in &mut fd.func_decls
        {
            self.check_func_body(inner_fd);
        }

        // 恢复返回类型
        self.return_type = old_return;

        // 离开作用域
        self.sym_table.exit_scope();
    }

    /// 检查一条语句
    fn check_stmt(&mut self, stmt: &mut Stmt)
    {
        match stmt
        {
            Stmt::Assign { left, right, span } => self.check_assign(left, right, *span),
            Stmt::Let { name, type_ann, value, type_ref, span } =>
            {
                // 推导类型
                let mut value_type = self.type_of_expr(value);

                // 检查推导类型是否匹配类型注解
                if let Some(texpr) = type_ann
                {
                    let announced = self.resolve_type_of(texpr, *span);
                    if !self.type_table.compatible(announced, value_type)
                    {
                        report!(self, TypeMismatch, span, "类型注解与初始化表达式类型不匹配");
                    }
                    value_type = announced;
                }

                // 定义符号
                let sym = Symbol::new(name.clone(), SymbolKind::Var, value_type, self.depth(), None);
                self.sym_table.define(sym, *span).or_report(self.ec, ());

                // 保存类型
                *type_ref = Some(value_type);
            }
            Stmt::If { cond, then_stmts, else_stmts, span } =>
            {
                self.check_condition(cond, *span);
                for s in then_stmts
                {
                    self.check_stmt(s);
                }
                for s in else_stmts
                {
                    self.check_stmt(s);
                }
            }
            Stmt::While { cond, body, span } =>
            {
                self.check_condition(cond, *span);
                for s in body
                {
                    self.check_stmt(s);
                }
            }
            Stmt::Block { var_decls, stmts, .. } =>
            {
                self.sym_table.enter_scope();
                for vd in var_decls
                {
                    self.declare_var_decl(vd);
                }
                for s in stmts
                {
                    self.check_stmt(s);
                }
                self.sym_table.exit_scope();
            }
            Stmt::Read(expr, span) => self.check_read(expr, *span),
            Stmt::Return(expr, span) =>
            {
                let expr_type =
                    if let Some(expr) = expr { self.type_of_expr(expr) } else { TypeTable::UNIT };
                if !self.type_table.compatible(self.return_type, expr_type)
                {
                    report!(self, TypeMismatch, *span, "返回类型不匹配");
                }
            }
            Stmt::Expr(expr, ..) =>
            {
                self.type_of_expr(expr);
            }
            Stmt::Empty(_) => (),
        }
    }

    /// 检查赋值语句
    fn check_assign(&mut self, left: &mut Expr, right: &mut Expr, span: Span)
    {
        self.check_lvalue(left);
        let left_type = self.type_of_expr(left);
        let right_type = self.type_of_expr(right);

        // 如果任一侧由于错误已经返回 ERROR 类型，则跳过类型匹配检查
        if left_type == TypeTable::ERROR || right_type == TypeTable::ERROR
        {
            return;
        }

        if !self.type_table.compatible(left_type, right_type)
        {
            report!(self, TypeMismatch, span, "赋值语句左右类型不匹配");
        }
    }

    /// 检查左值
    fn check_lvalue(&mut self, expr: &Expr)
    {
        let valid = match expr
        {
            Expr::Ident(name, span, _) => self.sym_table.resolve_kind(name, SymbolKind::Var, *span).is_ok(),
            Expr::ArrayAccess { .. } | Expr::FieldAccess { .. } => true,
            _ => false,
        };
        if !valid
        {
            report!(self, NotAVariable, expr.span(), "赋值左端必须是变量、数组元素或记录域");
        }
    }

    /// 检查条件表达式
    fn check_condition(&mut self, cond: &mut Expr, span: Span)
    {
        let cond_type = self.type_of_expr(cond);
        if cond_type != TypeTable::BOOL
        {
            report!(self, ConditionNotBool, span, "条件表达式类型必须是布尔值");
        }
    }

    /// 检查读语句
    fn check_read(&mut self, expr: &mut Expr, span: Span)
    {
        // 首先验证左值合法性（必须是变量、数组元素或记录字段，即可以读取并修改）
        self.check_lvalue(expr);

        let actual_type = self.type_of_expr(expr);

        let kind = &self.type_table.types[actual_type];
        if !matches!(kind, TypeKind::Int | TypeKind::Char | TypeKind::Str)
        {
            report!(self, IllegalTypeForRead, span, "read 语句只能读取 int / char / str 类型");
        }
    }

    /// 检查表达式的类型，并将结果填充到 expr 的 type_ref 字段中
    fn type_of_expr(&mut self, expr: &mut Expr) -> TypeRef
    {
        let result = match expr
        {
            Expr::Empty(_, _) => TypeTable::ERROR,
            Expr::Literal(val, _, _) => match val
            {
                Value::Int(_) => TypeTable::INT,
                Value::Char(_) => TypeTable::CHAR,
                Value::Bool(_) => TypeTable::BOOL,
                Value::Str(_) => TypeTable::STR,
                _ => TypeTable::ERROR,
            },
            Expr::Ident(name, span, _) => match self.sym_table.resolve_kind(name, SymbolKind::Var, *span)
            {
                Ok(sym) => sym.type_ref,
                Err(e) =>
                {
                    self.ec.report(e);
                    TypeTable::ERROR
                }
            },
            Expr::Call { name, args, type_ref, span } =>
            {
                let sym = match self.sym_table.resolve_func(name, *span).cloned()
                {
                    Ok(s) => s,
                    Err(e) =>
                    {
                        self.ec.report(e);
                        *type_ref = Some(TypeTable::ERROR);
                        return TypeTable::ERROR;
                    }
                };

                // 检查参数（个数、类型、引用）
                if let Some(params) = sym.func_params.as_ref()
                {
                    if args.len() != params.len()
                    {
                        report!(self, ArgumentCountMismatch, *span, "参数个数不匹配");
                    }
                    else
                    {
                        for (arg, param) in args.iter_mut().zip(params.iter())
                        {
                            let arg_type = self.type_of_expr(arg);
                            if !self.type_table.compatible(arg_type, param.type_ref)
                            {
                                report!(self, ArgumentTypeMismatch, arg.span(), "参数类型不匹配");
                            }
                            if param.is_ref
                            {
                                self.check_lvalue(arg);
                            }
                        }
                    }
                }

                let ret = sym.type_ref; // 返回类型由符号存储
                *type_ref = Some(ret);
                ret
            }
            Expr::ArrayAccess { span, array, index, .. } =>
            {
                let array_type = self.type_of_expr(array);
                if let TypeKind::Array { low, top, elem_type } = self.type_table.types[array_type]
                {
                    // 检查索引类型和范围
                    let index_type = self.type_of_expr(index);
                    if index_type != TypeTable::INT
                    {
                        report!(self, IncompatibleOperands, index.span(), "数组索引类型必须是整数");
                    }
                    if let Expr::Literal(Value::Int(v), _, _) = index.as_ref()
                    {
                        if *v < low || *v > top
                        {
                            report!(
                                self,
                                ArrayIndexOutOfBounds,
                                span,
                                "数组下标 {v} 超出范围 [{low}..{top}]"
                            );
                        }
                    }
                    elem_type
                }
                else
                {
                    report!(self, IllegalFieldOrIndexAccess, *span, "对非数组类型使用下标");
                    TypeTable::ERROR
                }
            }
            Expr::FieldAccess { span, object, field, .. } =>
            {
                let obj_type = self.type_of_expr(object);
                if let TypeKind::Record { fields } = &self.type_table.types[obj_type]
                {
                    match fields.iter().find(|f| &f.name == field)
                    {
                        Some(field_info) => field_info.type_ref,
                        None =>
                        {
                            report!(self, IllegalFieldOrIndexAccess, *span, "字段 '{field}' 不存在");
                            TypeTable::ERROR
                        }
                    }
                }
                else
                {
                    report!(self, IllegalFieldOrIndexAccess, *span, "对非记录类型使用域访问");
                    TypeTable::ERROR
                }
            }
            Expr::Binary { span, left, op, right, .. } =>
            {
                let left_type = self.type_of_expr(left);
                let right_type = self.type_of_expr(right);
                use BinOp::*;
                match op
                {
                    Add => match (left_type, right_type)
                    {
                        (TypeTable::INT, TypeTable::INT) => TypeTable::INT,
                        (TypeTable::STR, TypeTable::STR) => TypeTable::STR,
                        _ =>
                        {
                            report!(self, IncompatibleOperands, *span, "+ 运算只支持字符串相加和整数相加");
                            TypeTable::ERROR
                        }
                    },

                    Sub | Mul | Div =>
                    {
                        if left_type != TypeTable::INT || right_type != TypeTable::INT
                        {
                            report!(self, IncompatibleOperands, *span, "算术运算要求整数操作数")
                        }
                        TypeTable::INT
                    }
                    Less | LessEq | Greater | GreaterEq | Equal | NotEqual =>
                    {
                        if left_type != right_type
                        {
                            report!(self, IncompatibleOperands, span, "比较运算要求相同类型");
                        }
                        TypeTable::BOOL
                    }
                    And | Or =>
                    {
                        if left_type != TypeTable::BOOL || right_type != TypeTable::BOOL
                        {
                            report!(self, IncompatibleOperands, *span, "逻辑运算要求布尔操作数");
                        }
                        TypeTable::BOOL
                    }
                }
            }
            Expr::Unary { span, op, right, .. } =>
            {
                let right_type = self.type_of_expr(right);
                use UnOp::*;
                match op
                {
                    Not =>
                    {
                        if right_type != TypeTable::BOOL
                        {
                            report!(self, IncompatibleOperands, *span, "逻辑运算要求布尔操作数");
                        }
                        TypeTable::BOOL
                    }
                    Neg =>
                    {
                        if right_type != TypeTable::INT
                        {
                            report!(self, IncompatibleOperands, *span, "运算要求整数操作数");
                        }
                        TypeTable::INT
                    }
                }
            }
        };
        // 将推导出的类型填充到表达式的 type_ref 字段中
        expr.set_type_ref(result);
        result
    }
}
