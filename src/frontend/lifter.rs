use crate::{
    frontend::semantic_analyzer::{semantic::SemanticAnalyzer, type_table::TypeRef},
    util::ast::*,
};
use std::collections::{HashMap, HashSet};

impl<'a> SemanticAnalyzer<'a>
{
    pub fn finish_func_decl(&mut self, fd: &mut FuncDecl)
    {
        self.collect_free_vars_for_func(fd);
    }

    fn collect_free_vars_for_func(&self, func: &mut FuncDecl)
    {
        // 构造当前函数局部作用域的标识符集合
        let mut local_names: HashSet<&str> = func.params.iter().map(|p| p.name.as_str()).collect();
        for vd in &func.var_decls
        {
            for name in &vd.names
            {
                local_names.insert(name.as_str());
            }
        }

        let mut mut_map: HashMap<String, bool> = HashMap::new();
        let mut type_depth_map: HashMap<String, (TypeRef, usize)> = HashMap::new();

        // 递归遍历函数体
        self.collect_free_in_stmts(&func.body, &local_names, &mut mut_map, &mut type_depth_map);

        // 构建 FreeVar 列表
        let mut free_vars = Vec::new();
        for (name, (type_ref, ..)) in type_depth_map
        {
            let is_mut = mut_map.get(&name).copied().unwrap_or(false);
            free_vars.push(FreeVar { name, is_mut, type_ref, span: func.span });
        }
        func.free_vars = free_vars;
    }

    // 遍历表达式时记录自由变量
    fn record_free_var(
        &self, name: String, is_mut: bool, mut_map: &mut HashMap<String, bool>,
        type_depth_map: &mut HashMap<String, (TypeRef, usize)>,
    )
    {
        // 只处理尚未记录类型和深度的自由变量
        if !type_depth_map.contains_key(&name)
        {
            if let Some(sym) = self.sym_table.resolve(&name)
            {
                // 跳过全局变量
                if sym.depth != 0
                {
                    type_depth_map.insert(name.clone(), (sym.type_ref, sym.depth));
                }
            }
        }
        if is_mut
        {
            mut_map.insert(name, true);
        }
    }

    // 递归遍历语句列表
    fn collect_free_in_stmts(
        &self, stmts: &[Stmt], locals: &HashSet<&str>, mut_map: &mut HashMap<String, bool>,
        type_depth_map: &mut HashMap<String, (TypeRef, usize)>,
    )
    {
        for stmt in stmts
        {
            self.collect_free_in_stmt(stmt, locals, mut_map, type_depth_map);
        }
    }

    fn collect_free_in_stmt(
        &self, stmt: &Stmt, locals: &HashSet<&str>, mut_map: &mut HashMap<String, bool>,
        type_depth_map: &mut HashMap<String, (TypeRef, usize)>,
    )
    {
        match stmt
        {
            Stmt::Assign { left, right, .. } =>
            {
                self.collect_free_in_expr(right, locals, mut_map, type_depth_map, false);
                self.collect_free_in_left_expr(left, locals, mut_map, type_depth_map);
            }
            Stmt::If { cond, then_stmts, else_stmts, .. } =>
            {
                self.collect_free_in_expr(cond, locals, mut_map, type_depth_map, false);
                self.collect_free_in_stmts(then_stmts, locals, mut_map, type_depth_map);
                self.collect_free_in_stmts(else_stmts, locals, mut_map, type_depth_map);
            }
            Stmt::While { cond, body, .. } =>
            {
                self.collect_free_in_expr(cond, locals, mut_map, type_depth_map, false);
                self.collect_free_in_stmts(body, locals, mut_map, type_depth_map);
            }
            Stmt::Read(expr, _) =>
            {
                self.collect_free_in_expr(expr, locals, mut_map, type_depth_map, false);
            }
            Stmt::Return(expr, _) =>
            {
                if let Some(expr) = expr
                {
                    self.collect_free_in_expr(expr, locals, mut_map, type_depth_map, false);
                }
            }
            Stmt::Expr(expr, _) =>
            {
                self.collect_free_in_expr(expr, locals, mut_map, type_depth_map, false);
            }
            Stmt::Block { stmts, .. } =>
            {
                self.collect_free_in_stmts(stmts, locals, mut_map, type_depth_map);
            }
            Stmt::Let { value, .. } =>
            {
                self.collect_free_in_expr(value, locals, mut_map, type_depth_map, false);
            }
            Stmt::Empty(..) => (),
        }
    }

    fn collect_free_in_expr(
        &self, expr: &Expr, locals: &HashSet<&str>, mut_map: &mut HashMap<String, bool>,
        type_depth_map: &mut HashMap<String, (TypeRef, usize)>, is_mut: bool,
    )
    {
        match expr
        {
            Expr::Call { args, .. } =>
            {
                for arg in args
                {
                    self.collect_free_in_expr(arg, locals, mut_map, type_depth_map, false);
                }
            }
            Expr::Ident(name, ..) =>
            {
                if !locals.contains(name.as_str())
                {
                    self.record_free_var(name.to_string(), is_mut, mut_map, type_depth_map);
                }
            }
            Expr::Binary { left, right, .. } =>
            {
                self.collect_free_in_expr(left, locals, mut_map, type_depth_map, is_mut);
                self.collect_free_in_expr(right, locals, mut_map, type_depth_map, is_mut);
            }
            Expr::Unary { right, .. } =>
            {
                self.collect_free_in_expr(right, locals, mut_map, type_depth_map, is_mut)
            }
            Expr::ArrayAccess { array, index, .. } =>
            {
                self.collect_free_in_expr(array, locals, mut_map, type_depth_map, is_mut);
                self.collect_free_in_expr(index, locals, mut_map, type_depth_map, is_mut);
            }
            Expr::FieldAccess { object, .. } =>
            {
                self.collect_free_in_expr(object, locals, mut_map, type_depth_map, is_mut)
            }
            Expr::Literal(..) | Expr::Empty(..) => (),
        }
    }

    /// 左值中的标识符视为被修改
    fn collect_free_in_left_expr(
        &self, expr: &Expr, locals: &HashSet<&str>, mut_map: &mut HashMap<String, bool>,
        type_depth_map: &mut HashMap<String, (TypeRef, usize)>,
    )
    {
        match expr
        {
            Expr::Ident(name, ..) =>
            {
                if !locals.contains(name.as_str())
                {
                    self.record_free_var(name.to_string(), true, mut_map, type_depth_map);
                }
            }
            Expr::ArrayAccess { array, .. } =>
            {
                self.collect_free_in_left_expr(array, locals, mut_map, type_depth_map)
            }
            Expr::FieldAccess { object, .. } =>
            {
                self.collect_free_in_left_expr(object, locals, mut_map, type_depth_map)
            }
            _ =>
            {}
        }
    }
}

pub fn lift_all(program: &mut Program)
{
    // 收集所有需要提升的嵌套函数
    let mut nested: Vec<(usize, FuncDecl)> = Vec::new();
    collect_nested_funcs(program, &mut nested);
    // 按深度降序处理
    nested.sort_by(|a, b| b.0.cmp(&a.0));

    // 为每个函数添加自由变量参数，并记录自由变量信息
    let mut func_free_vars: HashMap<String, Vec<FreeVar>> = HashMap::new();
    for (_, func) in &mut nested
    {
        func_free_vars.insert(func.name.clone(), func.free_vars.clone());
        add_params_for_free_vars(func);
    }

    // 将所有函数放回顶层
    for (_, func) in nested
    {
        program.func_decls.push(func);
    }

    // 修改所有调用点
    for (func_name, free_vars) in &func_free_vars
    {
        fix_all_call(program, func_name, free_vars);
    }
}

/// 从程序中提取所有嵌套函数并从原位置移除
fn collect_nested_funcs(program: &mut Program, out: &mut Vec<(usize, FuncDecl)>)
{
    let mut i = 0;
    while i < program.func_decls.len()
    {
        let mut func = program.func_decls.remove(i);
        collect_inner_nested(&mut func, out);
        if func.depth > 0
        {
            out.push((func.depth, func));
        }
        else
        {
            // 不应该出现 depth == 0 的函数，如果出现保留原样
            program.func_decls.insert(i, func);
            i += 1;
        }
    }
}

fn collect_inner_nested(func: &mut FuncDecl, out: &mut Vec<(usize, FuncDecl)>)
{
    let mut i = 0;
    while i < func.func_decls.len()
    {
        let mut inner = func.func_decls.remove(i);
        collect_inner_nested(&mut inner, out);
        if inner.depth > 0
        {
            out.push((inner.depth, inner));
        }
        else
        {
            func.func_decls.insert(i, inner);
            i += 1;
        }
    }
}

/// 将自由变量作为参数添加到函数签名中
fn add_params_for_free_vars(func: &mut FuncDecl)
{
    for fv in &func.free_vars
    {
        let param = Param {
            name: fv.name.clone(),
            param_type: TypeExpr::Alias(fv.name.clone()),
            type_ref: Some(fv.type_ref),
            is_ref: fv.is_mut, // 被修改的自由变量使用 VAR 传递
            span: func.span,
        };
        func.params.insert(0, param);
    }
}

/// 修改所有对指定函数的调用，添加自由变量实参
fn fix_all_call(program: &mut Program, func_name: &str, free_vars: &[FreeVar])
{
    fix_call_stmts(&mut program.body, func_name, free_vars);
    for fd in &mut program.func_decls
    {
        fix_call_stmts(&mut fd.body, func_name, free_vars);
    }
}

fn fix_call_stmts(stmts: &mut Vec<Stmt>, func_name: &str, free_vars: &[FreeVar])
{
    for stmt in stmts.iter_mut()
    {
        match stmt
        {
            // 处理表达式语句中的调用
            Stmt::Expr(expr, span) =>
            {
                if let Expr::Call { name, args, .. } = expr
                {
                    if name == func_name
                    {
                        for fv in free_vars
                        {
                            let arg = Expr::Ident(fv.name.clone(), *span, Some(fv.type_ref));
                            args.insert(0, arg);
                        }
                    }
                }
                // 递归处理内部子语句（如果有）
                fix_call_sub_stmt(stmt, func_name, free_vars);
            }

            // 处理块
            Stmt::Block { stmts: block_stmts, .. } =>
            {
                fix_call_stmts(block_stmts, func_name, free_vars);
            }

            _ =>
            {
                fix_call_sub_stmt(stmt, func_name, free_vars);
            }
        }
    }
}

fn fix_call_sub_stmt(stmt: &mut Stmt, func_name: &str, free_vars: &[FreeVar])
{
    match stmt
    {
        Stmt::If { then_stmts, else_stmts, .. } =>
        {
            fix_call_stmts(then_stmts, func_name, free_vars);
            fix_call_stmts(else_stmts, func_name, free_vars);
        }
        Stmt::While { body, .. } =>
        {
            fix_call_stmts(body, func_name, free_vars);
        }
        Stmt::Block { stmts, .. } =>
        {
            fix_call_stmts(stmts, func_name, free_vars);
        }
        _ =>
        {}
    }
}
