use std::{collections::HashMap, rc::Rc};

use ifmt::iformat;

use crate::{
    backend::{
        chunk::{Chunk, OpCode, Operand, ProcInfo},
        native::NATIVE_FNS,
    },
    frontend::semantic_analyzer::type_table::{TypeKind, TypeRef, TypeTable},
    util::{ast::*, value::Value},
};

/// 发送多个字节: emit!(self, span, opcode, oprand1, oprand2,...);
macro_rules! emit {
    ($self:expr, $span:expr, $opcode:ident) => {{
        #[allow(unused_imports)]
        use crate::backend::chunk::OpCode::*;
        $self.emit(*$span, $opcode, vec![])
    }};
    ($self:expr, $span:expr, $opcode:ident, $($oprand:expr),+) => {{
        use crate::backend::chunk::OpCode::*;
        use crate::backend::chunk::Operand::*;
        $self.emit(*$span, $opcode, vec![$($oprand),+])
    }};
}

#[derive(Debug, Clone)]
struct Local
{
    name: String,
    type_ref: TypeRef,
    is_ref: bool,
}

#[derive(Debug, Clone)]
pub struct Codegen<'a>
{
    chunk: Chunk,
    locals: Vec<Local>,
    type_table: &'a TypeTable,
    func_map: HashMap<String, usize>,        // 函数名 -> 入口指令索引
    func_locals: HashMap<String, usize>,     // 函数名 -> 局部变量数量
    func_params: HashMap<String, Vec<bool>>, // 函数名 -> 参数是否为引用列表
    global_names: Vec<String>,
    global_types: Vec<TypeRef>,
    native_names: HashMap<String, usize>,
}

impl<'a> Codegen<'a>
{
    pub fn generate(mut self, program: &Program) -> Chunk
    {
        self.collect_globals(program);
        self.pre_register_all_funcs(program);

        let main_entry = self.program(program);

        let main_info =
            ProcInfo { name: "<main>".to_string(), entry: main_entry, locals_cnt: self.locals.len() };
        let mut func_infos = vec![main_info.clone()];
        self.chunk.main_entry = main_entry;

        for (name, entry) in self.func_map
        {
            let locals_cnt = self.func_locals[&name];
            func_infos.push(ProcInfo { name, entry, locals_cnt });
        }
        func_infos.sort_by_key(|p| p.entry);
        self.chunk.func_infos = func_infos;

        self.chunk
    }

    /// 获取所有全局变量
    fn collect_globals(&mut self, program: &Program)
    {
        for vd in &program.var_decls
        {
            let type_ref = vd.type_ref.expect("全局变量类型缺失");
            for name in &vd.names
            {
                self.global_names.push(name.clone());
                self.global_types.push(type_ref);
            }
        }
    }

    /// 预先获取所有参数引用信息
    fn pre_register_all_funcs(&mut self, program: &Program)
    {
        for fd in &program.func_decls
        {
            self.register_func_recursive(fd);
        }
    }

    /// 递归获取所有参数引用信息
    fn register_func_recursive(&mut self, fd: &FuncDecl)
    {
        let param_refs: Vec<bool> = fd.params.iter().map(|p| p.is_ref).collect();
        self.func_params.insert(fd.name.clone(), param_refs);

        // 占位
        self.func_map.insert(fd.name.clone(), 0);
        self.func_locals.insert(fd.name.clone(), 0);

        for inner_fd in &fd.func_decls
        {
            self.register_func_recursive(inner_fd);
        }
    }

    fn program(&mut self, program: &Program) -> usize
    {
        self.chunk.name = program.name.clone();

        for fd in &program.func_decls
        {
            self.func_decl(fd);
        }

        let main_entry = self.chunk.count();

        for vd in &program.var_decls
        {
            self.var_decl(vd);
        }

        self.body(&program.body);

        self.chunk.global_cnt = self.locals.len();

        let last_span = self.chunk.code.last().map_or(Span::zero(), |last| last.span);
        self.chunk.write(last_span, OpCode::Return, vec![]);

        main_entry
    }

    fn var_decl(&mut self, vd: &VarDecl)
    {
        let type_ref = vd.type_ref.expect("变量类型信息缺失");
        for name in &vd.names
        {
            let span = &vd.span;
            let slot = self.add_local(name, type_ref, false);

            self.default_value(type_ref, span);
            emit!(self, span, SetLocal, Index(slot));
        }
    }

    fn func_decl(&mut self, fd: &FuncDecl)
    {
        let entry = self.chunk.count();
        self.func_map.insert(fd.name.clone(), entry);

        // 暂存当前上下文
        let saved_locals = std::mem::take(&mut self.locals);

        // 添加参数
        let mut param_refs = Vec::new();
        for param in &fd.params
        {
            let type_ref = param.type_ref.expect("参数类型信息缺失");
            param_refs.push(param.is_ref);
            self.add_local(&param.name, type_ref, param.is_ref);
        }
        self.func_params.insert(fd.name.clone(), param_refs);

        // 立即记录局部变量数
        let locals_cnt = self.locals.len();
        self.func_locals.insert(fd.name.clone(), locals_cnt);

        for vd in &fd.var_decls
        {
            self.var_decl(vd);
        }

        self.body(&fd.body);

        self.ensure_return(fd);

        // 更新为最终局部变量数
        let locals_cnt = self.locals.len();
        self.func_locals.insert(fd.name.clone(), locals_cnt);

        emit!(self, &fd.span, Return);

        // 此时 locals 可能已经增加了内部声明的变量，需要更新 locals_cnt
        let locals_cnt = self.locals.len();
        self.func_locals.insert(fd.name.clone(), locals_cnt);

        // 恢复上下文
        self.locals = saved_locals;
    }

    fn ensure_return(&mut self, fd: &FuncDecl)
    {
        // 如果函数有返回语句，则不需要添加返回语句
        if self.chunk.code.last().map_or(false, |last| last.opcode == OpCode::Return)
        {
            return;
        }

        let none_idx = self.chunk.add_constant(Value::None);
        emit!(self, &fd.span, Const, Index(none_idx));
        emit!(self, &fd.span, Return);
    }

    fn default_value(&mut self, type_ref: TypeRef, span: &Span)
    {
        match self.type_table.types[type_ref].clone()
        {
            TypeKind::Array { low, top, elem_type } =>
            {
                let low_idx = self.chunk.add_constant(Value::Int(low));
                let top_idx = self.chunk.add_constant(Value::Int(top));
                emit!(self, span, Const, Index(low_idx));
                emit!(self, span, Const, Index(top_idx));

                self.default_value(elem_type, span);

                emit!(self, span, NewArray);
            }
            TypeKind::Record { fields } =>
            {
                let field_names = fields.iter().map(|f| f.name.clone()).collect();
                let names_idx = self.chunk.add_constant(Value::FieldNames(field_names));

                for field in &fields
                {
                    self.default_value(field.type_ref, span);
                }
                emit!(self, span, NewRecord, Index(names_idx), Count(fields.len()));
            }
            _ =>
            {
                let zero = match &self.type_table.types[type_ref]
                {
                    TypeKind::Int => Value::Int(0),
                    TypeKind::Char => Value::Char('\0'),
                    TypeKind::Bool => Value::Bool(false),
                    TypeKind::Str => Value::Str(Rc::new(String::new())),
                    _ => unreachable!(),
                };
                let idx = self.chunk.add_constant(zero);
                emit!(self, span, Const, Index(idx));
            }
        }
    }

    fn body(&mut self, stmts: &[Stmt])
    {
        for stmt in stmts
        {
            self.stmt(stmt);
        }
    }

    fn stmt(&mut self, stmt: &Stmt)
    {
        match stmt
        {
            Stmt::Let { name, value, type_ref, span, .. } =>
            {
                let type_ref = type_ref.expect(&format!("let 语句类型信息缺失,位于{span:?}"));
                let slot = self.add_local(name, type_ref, false);
                self.expr(value);
                emit!(self, span, SetLocal, Index(slot));
            }
            Stmt::Expr(expr, span) =>
            {
                self.expr(expr);
                emit!(self, span, Pop);
            }
            Stmt::Read(expr, span) =>
            {
                let type_ref = expr.type_ref().expect("read 目标类型缺失");
                let type_tag = match self.type_table.types[type_ref]
                {
                    TypeKind::Int => TypeTable::INT,
                    TypeKind::Char => TypeTable::CHAR,
                    TypeKind::Str => TypeTable::STR,
                    _ => panic!("read 不支持的类型"),
                };

                let tag_idx = self.chunk.add_constant(Value::Int(type_tag as i32));
                let native_read = *self.native_names.get("#read").expect("未找到原生read函数");

                // 存储返回值到左值
                match expr
                {
                    Expr::Ident(id, _, _) =>
                    {
                        emit!(self, span, Const, Index(tag_idx));
                        emit!(self, span, CallNative, Index(native_read), Count(1));
                        if let Some(slot) = self.get_local(id)
                        {
                            if self.locals[slot].is_ref
                            {
                                emit!(self, span, GetLocal, Index(slot)); // 取地址
                                emit!(self, span, StoreRef); // 写入引用指向的地方
                            }
                            else
                            {
                                emit!(self, span, SetLocal, Index(slot));
                            }
                        }
                        else if let Some(idx) = self.get_global(id)
                        {
                            emit!(self, span, SetGlobal, Index(idx));
                        }
                        else
                        {
                            panic!("未定义的变量 {id}");
                        }
                    }
                    Expr::ArrayAccess { array, index, .. } =>
                    {
                        self.expr(array); // 压入数组
                        self.expr(index); // 压入索引

                        // 再读取值
                        emit!(self, span, Const, Index(tag_idx));
                        emit!(self, span, CallNative, Index(native_read), Count(1));
                        emit!(self, span, SetIndex);
                    }
                    Expr::FieldAccess { object, field, .. } =>
                    {
                        if let Expr::Ident(obj_name, ..) = object.as_ref()
                        {
                            let obj_type = self
                                .get_local_type(obj_name)
                                .or_else(|| self.global_types.get(self.get_global(obj_name)?).copied())
                                .expect("对象类型缺失");

                            if let TypeKind::Record { ref fields } = self.type_table.types[obj_type]
                            {
                                let field_idx = fields.iter().position(|f| &f.name == field).unwrap();
                                self.expr(object); // 压入记录引用

                                // 再读取值
                                emit!(self, span, Const, Index(tag_idx));
                                emit!(self, span, CallNative, Index(native_read), Count(1));
                                emit!(self, span, SetField, FieldOffset(field_idx));
                            }
                            else
                            {
                                unreachable!("对非记录类型访问字段")
                            }
                        }
                        else
                        {
                            unimplemented!("暂不支持复杂表达式的字段访问")
                        }
                    }
                    _ => unreachable!(),
                }
            }
            Stmt::Assign { left, right, span } => match left
            {
                Expr::Ident(name, _, _) =>
                {
                    self.expr(right);
                    if let Some(slot) = self.get_local(name)
                    {
                        let local = &self.locals[slot];
                        if local.is_ref
                        {
                            emit!(self, span, GetLocal, Index(slot));
                            emit!(self, span, StoreRef);
                        }
                        else
                        {
                            emit!(self, span, SetLocal, Index(slot));
                        }
                    }
                    else if let Some(slot) = self.get_global(name)
                    {
                        // 全局变量
                        emit!(self, span, SetGlobal, Index(slot));
                    }
                    else
                    {
                        panic!("未定义的变量: {name}");
                    }
                }
                Expr::ArrayAccess { array, index, span, .. } =>
                {
                    self.expr(array);
                    self.expr(index);
                    self.expr(right);
                    emit!(self, span, SetIndex);
                }
                Expr::FieldAccess { object, field, span: _, .. } =>
                {
                    // 获取字段索引
                    if let Expr::Ident(obj_name, _, _) = object.as_ref()
                    {
                        let obj_type = self.get_local_type(obj_name).expect("缺失的记录类型");
                        if let TypeKind::Record { fields } = &self.type_table.types[obj_type]
                        {
                            let field_idx = fields.iter().position(|f| &f.name == field).unwrap();
                            self.expr(object);
                            self.expr(right);
                            emit!(self, span, SetField, FieldOffset(field_idx));
                        }
                        else
                        {
                            panic!("对非记录类型访问字段");
                        }
                    }
                    else
                    {
                        unimplemented!("不支持复杂表达式的字段访问");
                    }
                }
                _ => unreachable!(),
            },
            Stmt::Block { var_decls, stmts, .. } =>
            {
                for vd in var_decls
                {
                    self.var_decl(vd);
                }
                self.body(stmts);
            }

            Stmt::If { cond, then_stmts, else_stmts, span } =>
            {
                // 栈顶: 条件表达式
                self.expr(cond);

                // 若栈顶为假跳转到else块,先设置偏移为0,后面再回填
                let jump_to_else = emit!(self, span, JumpIfFalse, Offset(0));

                // 编译then块
                self.body(then_stmts);

                // 无条件跳转到结束,同样需要回填
                let jump_to_end = emit!(self, span, Jump, Offset(0));

                // 回填jump_to_else
                let else_start = self.chunk.count();
                self.patch_jump(jump_to_else, else_start);

                // 编译else块
                self.body(else_stmts);

                // 回填jump_to_end
                let end_start = self.chunk.count();
                self.patch_jump(jump_to_end, end_start);
            }
            Stmt::While { cond, body, span } =>
            {
                // 记录循环起始点
                let loop_start = self.chunk.count();

                // 栈顶: 循环条件
                self.expr(cond);

                // 若栈顶为假跳转到结束
                let jump_to_exit = emit!(self, span, JumpIfFalse, Offset(0));

                // 编译循环体
                self.body(body);

                // 无条件跳转到循环起始点并回填
                let jump_to_start = emit!(self, span, Loop, Offset(0));
                self.patch_jump(jump_to_start, loop_start);

                // 回填jump_to_exit
                let exit_start = self.chunk.count();
                self.patch_jump(jump_to_exit, exit_start);
            }
            Stmt::Return(expr, span) =>
            {
                // 如果有返回值表达式，编译它（结果留在栈顶）
                if let Some(e) = expr
                {
                    self.expr(e);
                }
                else
                {
                    // 无返回值,压入 none 占位
                    let none_idx = self.chunk.add_constant(Value::None);
                    emit!(self, span, Const, Index(none_idx));
                }
                // 发出返回指令
                emit!(self, span, Return);
            }
            Stmt::Empty(..) => (),
        }
    }

    fn expr(&mut self, expr: &Expr)
    {
        match expr
        {
            Expr::Literal(val, span, _) =>
            {
                let idx = self.chunk.add_constant(val.clone());
                emit!(self, span, Const, Index(idx));
            }
            Expr::Ident(name, span, _) =>
            {
                if let Some(slot) = self.get_local(name)
                {
                    let is_ref = self.locals[slot].is_ref;
                    emit!(self, span, GetLocal, Index(slot));
                    if is_ref
                    {
                        emit!(self, span, LoadRef);
                    }
                }
                else if let Some(slot) = self.get_global(name)
                {
                    // 全局变量
                    emit!(self, span, GetGlobal, Index(slot));
                }
                else
                {
                    panic!(
                        "未定义的变量: {name} 局部变量表: {:?} 全局变量表: {:?}",
                        self.locals, self.global_names
                    );
                }
            }
            Expr::ArrayAccess { span, array, index, .. } =>
            {
                self.expr(array); // 数组引用
                self.expr(index); // 索引
                emit!(self, span, GetIndex);
            }
            Expr::FieldAccess { object, field, span, .. } =>
            {
                if let Expr::Ident(name, _, _) = object.as_ref()
                {
                    let type_ref = self.get_local_type(name).expect("变量类型缺失");

                    if let TypeKind::Record { fields } = &self.type_table.types[type_ref]
                    {
                        let field_idx = fields.iter().position(|f| f.name == *field).expect("字段不存在");
                        self.expr(object);
                        emit!(self, span, GetField, FieldOffset(field_idx));
                    }
                    else
                    {
                        unreachable!("对非记录类型访问字段")
                    }
                }
                else
                {
                    unimplemented!("不支持复杂表达式的字段访问")
                }
            }
            Expr::Binary { span, left, op, right, .. } => match op
            {
                BinOp::And =>
                {
                    // 栈顶: 左值
                    self.expr(left);

                    // 复制一份栈顶值,避免被 JumpIfFalse 丢弃
                    emit!(self, span, Dup);

                    // 左值为假则跳转到结束
                    let jump_to_end = emit!(self, span, JumpIfFalse, Offset(0));

                    // 左值为真,弹出真值,计算右值
                    emit!(self, span, Pop);
                    self.expr(right);
                    self.patch_jump(jump_to_end, self.chunk.count());
                }
                BinOp::Or =>
                {
                    // 栈顶: 左值
                    self.expr(left);

                    // 复制一份栈顶值,避免被 JumpIfFalse 丢弃
                    emit!(self, span, Dup);

                    // 左值为真则跳转到结束
                    let jump_to_end = emit!(self, span, JumpIfTrue, Offset(0));

                    // 左值为假,弹出假值,计算右值
                    emit!(self, span, Pop);
                    self.expr(right);
                    self.patch_jump(jump_to_end, self.chunk.count());
                }
                _ =>
                {
                    self.expr(left);
                    self.expr(right);

                    let opcode = match op
                    {
                        BinOp::Add => OpCode::Add,
                        BinOp::Sub => OpCode::Sub,
                        BinOp::Mul => OpCode::Mul,
                        BinOp::Div => OpCode::Div,
                        BinOp::Equal => OpCode::Equal,
                        BinOp::Less => OpCode::Less,
                        BinOp::Greater => OpCode::Greater,
                        BinOp::NotEqual => OpCode::NotEqual,
                        BinOp::GreaterEq => OpCode::GreaterEq,
                        BinOp::LessEq => OpCode::LessEq,
                        _ => unreachable!(),
                    };
                    emit!(self, span, opcode);
                }
            },
            Expr::Unary { span, op, right, .. } =>
            {
                // 尝试折叠常量
                if let Expr::Literal(rv, ..) = right.as_ref()
                {
                    let folded = match op
                    {
                        UnOp::Neg => Value::Int(-rv.as_int()),
                        UnOp::Not => Value::Bool(!rv.as_bool()),
                    };

                    let idx = self.chunk.add_constant(folded);
                    emit!(self, span, Const, Index(idx));
                    return;
                }

                self.expr(right);

                let opcode = match op
                {
                    UnOp::Neg => OpCode::Neg,
                    UnOp::Not => OpCode::Not,
                };
                emit!(self, span, opcode);
            }
            Expr::Call { name, args, span, .. } =>
            {
                if let Some(&idx) = self.native_names.get(name)
                {
                    for arg in args.iter()
                    {
                        self.expr(arg);
                    }
                    emit!(self, span, CallNative, Index(idx), Count(args.len()));
                    return;
                }

                let param_refs = self
                    .func_params
                    .get(name)
                    .expect(&iformat!("缺失的参数类型: 期望查找:{name}, func_params:{self.func_params :?}"))
                    .clone();

                for (is_ref, arg) in param_refs.iter().zip(args.iter())
                {
                    if *is_ref
                    {
                        if let Expr::Ident(name, _, _) = arg
                        {
                            if let Some(slot) = self.get_local(name)
                            {
                                let local = &self.locals[slot];
                                if local.is_ref
                                {
                                    // 实参本身是引用参数 → 取出它存储的地址，直接压栈
                                    emit!(self, span, GetLocal, Index(slot));
                                }
                                else
                                {
                                    // 实参是普通变量 → 压入该变量的地址
                                    emit!(self, span, RefLocal, Index(slot));
                                }
                            }
                            else if let Some(global_slot) = self.get_global(name)
                            {
                                emit!(self, span, RefGlobal, Index(global_slot));
                            }
                            else
                            {
                                unreachable!("未定义的变量: {}", name);
                            }
                        }
                        else
                        {
                            unimplemented!("不支持复杂表达式作为引用参数");
                        }
                    }
                    else
                    {
                        self.expr(arg);
                    }
                }

                let entry = *self.func_map.get(name).expect("缺失的函数");
                let locals_cnt = *self.func_locals.get(name).expect("缺失的函数局部变量数");
                emit!(self, span, Call, Index(entry), Count(args.len()), Count(locals_cnt));
            }
            Expr::Empty(..) => (),
        }
    }
}

// 下面是辅助方法
impl<'a> Codegen<'a>
{
    pub fn new(type_table: &'a TypeTable) -> Self
    {
        let mut native_names = HashMap::new();
        let mut chunk = Chunk::new();
        for (i, (name, _)) in NATIVE_FNS.iter().enumerate()
        {
            native_names.insert(name.to_string(), i);
            chunk.native_funcs.push(name.to_string());
        }

        Codegen {
            chunk,
            locals: vec![],
            type_table,
            func_map: HashMap::new(),
            func_locals: HashMap::new(),
            func_params: HashMap::new(),
            global_names: vec![],
            global_types: vec![],
            native_names,
        }
    }

    fn emit(&mut self, span: Span, opcode: OpCode, operand: Vec<Operand>) -> usize
    {
        self.chunk.write(span, opcode, operand);
        self.chunk.count() - 1
    }

    /// 添加局部变量, 返回索引
    fn add_local(&mut self, name: &str, type_ref: TypeRef, is_ref: bool) -> usize
    {
        self.locals.push(Local { name: name.to_string(), type_ref, is_ref });
        self.locals.len() - 1
    }

    /// 获取局部变量索引
    fn get_local(&self, name: &str) -> Option<usize>
    {
        self.locals.iter().rposition(|l| l.name == name)
    }

    /// 获取全局变量索引
    fn get_global(&self, name: &str) -> Option<usize>
    {
        self.global_names.iter().position(|n| n == name)
    }

    /// 获取局部变量的类型
    fn get_local_type(&self, name: &str) -> Option<TypeRef>
    {
        self.locals.iter().rposition(|l| l.name == name).map(|i| self.locals[i].type_ref)
    }

    /// 回填跳转指令
    fn patch_jump(&mut self, inst_index: usize, target_index: usize)
    {
        let inst = &mut self.chunk.code[inst_index];
        let offset = target_index as isize - inst_index as isize - 1;
        inst.operands[0] = Operand::Offset(offset);
    }
}
