use crate::frontend::token::{Token, TokenKind};
use crate::util::ast::*;
use crate::util::error::{CompileError, ErrorCollector, ErrorKind, SnlError};
use crate::util::value::Value;
use ifmt::iformat;

/// 检查当前 token 是否为期望类型: check!(self, kind1|kind2|...)
macro_rules! check {
    ($self:expr, $($kind:ident)|+ $(,)?) =>
    {{
        use TokenKind::*;
        matches!($self.peek_kind(), $($kind)|+)
    }};
}

/// 检查当前 token 是否为期望类型，如果是则消费当前 token: ismatches!(self, kind1|kind2|...)
macro_rules! ismatches
{
    ($self:expr, $($kind:ident)|+ $(,)?) =>
    {{
        use TokenKind::*;
        false $(|| $self.match_token($kind).is_some())+
    }};
}

/// 检查当前 token 是否为期望类型，如果是则消费当前 token 并返回消耗的 token: matched!(self, kind1|kind2|...)
macro_rules! matched
{
    ($self:expr, $($kind:ident)|+ $(,)?) =>
    {{
        use TokenKind::*;
        let mut result = None;
        $(
            if result.is_none() {
                result = $self.match_token($kind);
            }
        )+
        result
    }};
}

/// 断言当前 token 为期望类型, 否则生成错误, 同时进入 panic 模式: consume!(self, kind, message)
macro_rules! consume {
    ($self:expr, $kind:ident, $message: expr) => {{
        use TokenKind::*;
        let message = iformat!($message);
        $self.consume($kind, &message)
    }};
}

/// 检查当前 token 是否为期望类型，如果是则消费当前 token: matched!(self, kind1|kind2|...)
macro_rules! consume_if
{
    ($self:expr, $($kind:ident)|+ $(,)?) =>
    {{
        use TokenKind::*;

        let mut result = None;
        $(
            #[allow(unused_assignments)]
            if result.is_none() {
                result = $self.match_token($kind);
            }
        )+
    }};
}

pub struct Parser<'a>
{
    tokens: &'a [Token],
    pos: usize,
    errors: &'a mut ErrorCollector,
    panic_mode: bool,
}

impl<'a> Parser<'a>
{
    pub fn parse(&mut self) -> Program
    {
        self.program()
    }

    /**
     * Program → ProgHead DeclPart Body '.'
     * ProgHead → PROGRAM ID
     *Body → BEGIN StmtList END
     */
    fn program(&mut self) -> Program
    {
        consume!(self, Program, "程序开头需要 'program'");
        let name = self.ident();
        consume_if!(self, Semicolon);
        let (type_decls, var_decls, func_decls) = self.decl_part();
        consume!(self, Begin, "语句前需要 'begin' 或 '{{'");
        let body = self.stmt_list();
        consume!(self, End, "语句后需要 'end' 或 '}}'");
        consume_if!(self, Dot);
        Program { name, span: self.span(), type_defs: type_decls, var_decls, func_decls, body }
    }

    /// DeclPart → TypeDefs? VarDecls? ProcDecls?
    fn decl_part(&mut self) -> (Vec<TypeDefs>, Vec<VarDecl>, Vec<FuncDecl>)
    {
        let type_decl = self.type_defs();
        let var_decls = self.var_decls();
        let func_decls = self.func_decls();
        (type_decl, var_decls, func_decls)
    }

    /**
     * TypeDefs → TYPE ( TypeDef )*
     * TypeDef → ID '=' TypeExpr ';'
     */
    fn type_defs(&mut self) -> Vec<TypeDefs>
    {
        let mut defs = vec![];
        if ismatches!(self, Type)
        {
            loop
            {
                if !check!(self, Ident)
                {
                    break;
                }
                let name = self.ident();
                consume!(self, Equal, "类型定义中标识符后需要 '='");
                let type_expr = self.type_expr();
                consume_if!(self, Semicolon);
                defs.push(TypeDefs { name, span: self.span(), type_expr });

                if self.panic_mode
                {
                    self.synchronize();
                }
            }
        }
        defs
    }

    ///TypeExpr → BaseType | ArrayType | RecordType | ID
    fn type_expr(&mut self) -> TypeExpr
    {
        match self.peek_kind()
        {
            TokenKind::Int | TokenKind::Char | TokenKind::Str | TokenKind::Bool => self.base_type(),
            TokenKind::Array => self.array_type(),
            TokenKind::Record => self.record_type(),
            TokenKind::Ident =>
            {
                let name = self.ident();
                TypeExpr::Alias(name)
            }
            _ =>
            {
                self.error("类型定义中需要一个类型标识符");
                TypeExpr::Empty // 占位
            }
        }
    }

    /// BaseType → INTEGER | CHAR | STR
    fn base_type(&mut self) -> TypeExpr
    {
        match self.peek_kind()
        {
            TokenKind::Int =>
            {
                self.advance();
                TypeExpr::Int
            }
            TokenKind::Char =>
            {
                self.advance();
                TypeExpr::Char
            }
            TokenKind::Str =>
            {
                self.advance();
                TypeExpr::Str
            }
            TokenKind::Bool =>
            {
                self.advance();
                TypeExpr::Bool
            }
            _ =>
            {
                self.error("需要一个基本类型名称");
                TypeExpr::Empty // 占位
            }
        }
    }

    /// ArrayType → ARRAY '[' INTC '..' INTC ']' OF ( INTEGER | CHAR | STRING | Bool )
    fn array_type(&mut self) -> TypeExpr
    {
        consume!(self, Array, "数组类型定义中需要 'array'");
        consume!(self, LBracket, "数组类型定义中需要 '['");
        let low = self.int_const();
        consume!(self, Range, "数组类型定义中需要 '..'");
        let top = self.int_const();
        consume!(self, RBracket, "数组类型定义中需要 ']'");
        consume!(self, Of, "数组类型定义中需要 'of'");
        let elem_type = self.base_type();
        TypeExpr::Array { low, top, elem_type: Box::new(elem_type) }
    }

    /**
     * RecordType → RECORD ( FieldDecl )* END
     * FieldList → ( ( INTEGER | CHAR | STRING | Bool | ArrayType ) IdList ';' )
     */
    fn record_type(&mut self) -> TypeExpr
    {
        consume!(self, Record, "结构体类型定义开头需要 'record' 或 'struct'");
        let mut fields = vec![];
        loop
        {
            if !check!(self, Int | Char | Str | Bool | Array)
            {
                break;
            }
            let type_expr = if check!(self, Array) { self.array_type() } else { self.base_type() };

            let names = self.id_list();
            for name in names
            {
                fields.push(FieldDecl { name, span: self.span(), type_expr: type_expr.clone() });
            }
            consume_if!(self, Semicolon);

            if self.panic_mode
            {
                self.synchronize();
            }
        }
        consume!(self, End, "结构体类型定义结尾需要 'end'");
        TypeExpr::Record { fields }
    }

    /// IdList → ID ( ',' ID )*
    fn id_list(&mut self) -> Vec<String>
    {
        let mut names = vec![self.ident()];
        while ismatches!(self, Comma)
        {
            names.push(self.ident());
        }
        names
    }

    /**
     * VarDecls → VAR ( VarDecl )*
     * VarDecl → Type IdList ';'
     */
    fn var_decls(&mut self) -> Vec<VarDecl>
    {
        let mut decls = vec![];
        if ismatches!(self, Var)
        {
            loop
            {
                if check!(self, Var)
                {
                    self.error("多余的 var 关键字，变量声明应在同一个 var 块内");
                    self.advance();
                }

                if !check!(self, Ident | Int | Char | Str | Bool | Array | Record)
                {
                    break;
                }
                let type_expr = self.type_expr();
                let names = self.id_list();

                consume_if!(self, Semicolon | Comma);

                decls.push(VarDecl { span: self.span(), type_expr, names, type_ref: None });
                if self.panic_mode
                {
                    self.synchronize();
                }
            }
        }
        decls
    }

    /**
     * ProcDecls → ProcDecl*
     * ProcDecl → (PROCEDURE ID '(' ParamList ')' ';' DeclPart Body)
     *          | (FN ID '(' ParamList ')' ':' Type ';' DeclPart Body)
     */
    fn func_decls(&mut self) -> Vec<FuncDecl>
    {
        let mut decls = vec![];
        while check!(self, Fn | Procedure)
        {
            let is_proc = check!(self, Procedure);
            self.advance();

            let name = self.ident();
            consume!(self, LParen, "函数名后需要 '('");
            let params = self.param_list();
            consume!(self, RParen, "参数列表后需要 ')'");

            // 返回值类型,默认为unit
            let ret_type_expr = if ismatches!(self, Colon)
            {
                if is_proc
                {
                    self.error("过程没有返回值");
                    TypeExpr::Unit
                }
                else
                {
                    self.type_expr()
                }
            }
            else
            {
                TypeExpr::Unit
            };
            consume_if!(self, Semicolon);

            let (type_decls, var_decls, func_decls) = self.decl_part();
            consume!(self, Begin, "函数体需要 'begin' 或 '{{'");
            let body = self.stmt_list();
            consume!(self, End, "函数体需要 'end' 或 '}}'");
            consume_if!(self, Semicolon);

            decls.push(FuncDecl {
                name,
                span: self.span(),
                params,
                ret_type_expr,
                ret_type_ref: None,
                type_decls,
                var_decls,
                func_decls,
                body,
                free_vars: vec![],
                depth: 0,
            });
            if self.panic_mode
            {
                self.synchronize();
            }
        }
        decls
    }

    /**
     * ParamList → ( Param ( ';' Param )* )?
     * Param → ( VAR )? Type IdList
     */
    fn param_list(&mut self) -> Vec<Param>
    {
        let mut params = vec![];
        if check!(self, RParen)
        {
            return params;
        }
        loop
        {
            if self.panic_mode
            {
                self.synchronize();
                // 同步后若发现 ')' 则立即退出
                if check!(self, RParen)
                {
                    break;
                }
            }

            let is_ref = ismatches!(self, Var | Ref);
            let param_type = self.type_expr();
            let names = self.id_list();
            for name in names
            {
                params.push(Param {
                    name,
                    span: self.span(),
                    param_type: param_type.clone(),
                    is_ref,
                    type_ref: None,
                });
            }

            if check!(self, RParen)
            {
                break; // 参数列表正常结束
            }
            else if ismatches!(self, Semicolon)
            {
                continue;
            }
            else
            {
                self.error("参数之间需要 ';'");
                self.synchronize();
                break;
            }
        }
        params
    }

    /// StmtList → ( Stmt ( ';' Stmt )* )?
    fn stmt_list(&mut self) -> Vec<Stmt>
    {
        let mut stmts = vec![];
        if check!(self, End | Fi | Else | Endwh | EndFor | Eof)
        {
            return stmts;
        }
        stmts.push(self.stmt());
        if self.panic_mode
        {
            self.synchronize();
        }
        loop
        {
            // 正常的分号分隔
            if ismatches!(self, Semicolon)
            {
                // 分号后若立即是结束符，则退出
                if check!(self, End | Else | Fi | Endwh | EndFor | Eof)
                {
                    break;
                }
                stmts.push(self.stmt());
                if self.panic_mode
                {
                    self.synchronize();
                }
            }
            else
            {
                // 分号缺失，但下一个 token 明确是一个语句的开头
                if check!(self, If | While | Read | Return | Ident)
                {
                    self.error("语句之间需要 ';'");
                    self.panic_mode = false;
                    // 直接解析下一条语句，无需分号
                    stmts.push(self.stmt());
                    if self.panic_mode
                    {
                        self.synchronize();
                    }
                    continue; // 继续循环
                }
                // 否则，可能遇到的是结束符或其他意外，交给上层处理
                break;
            }
        }
        stmts
    }

    /// Stmt → IfStmt | WhileStmt | ForStmt | BlockStmt | ReadStmts | ReturnStmt | ID AssignOrCall
    fn stmt(&mut self) -> Stmt
    {
        match self.peek_kind()
        {
            TokenKind::If =>
            {
                self.advance();
                self.if_stmt()
            }
            TokenKind::While =>
            {
                self.advance();
                self.while_stmt()
            }
            TokenKind::For =>
            {
                self.advance();
                self.for_stmt()
            }
            TokenKind::Begin =>
            {
                self.advance();
                self.block_stmt()
            }
            TokenKind::Read =>
            {
                self.advance();
                self.read_stmt()
            }
            TokenKind::Return =>
            {
                self.advance();
                self.return_stmt()
            }
            TokenKind::Ident => self.assign_or_call(),
            TokenKind::Let =>
            {
                self.advance();
                self.let_stmt()
            }
            _ =>
            {
                self.error("无法识别的语句");
                self.synchronize();
                Stmt::Empty(self.span()) // 占位
            }
        }
    }

    /// AssignOrCall → ( VarMore (':='|'+='|..) Expr ) | ( '(' ArgList ')' )
    fn assign_or_call(&mut self) -> Stmt
    {
        let name = self.ident();
        let span = self.span();

        if ismatches!(self, LParen)
        {
            let args = self.arg_list();
            self.consume(TokenKind::RParen, "需要 ')'");
            return Stmt::Expr(Expr::Call { name, args, type_ref: None, span }, span);
        }

        let left = self.var_more(Expr::Ident(name, self.span(), None));
        let span = left.span();

        match self.peek_kind()
        {
            TokenKind::AddAssign =>
            {
                self.advance();
                let right = self.expr();
                let bin = Expr::Binary {
                    span,
                    left: Box::new(left.clone()),
                    op: BinOp::Add,
                    right: Box::new(right),
                    type_ref: None,
                };
                Stmt::Assign { span, left, right: bin }
            }
            TokenKind::SubAssign =>
            {
                self.advance();
                let right = self.expr();
                let bin = Expr::Binary {
                    span,
                    left: Box::new(left.clone()),
                    op: BinOp::Sub,
                    right: Box::new(right),
                    type_ref: None,
                };
                Stmt::Assign { span, left, right: bin }
            }
            TokenKind::MulAssign =>
            {
                self.advance();
                let right = self.expr();
                let bin = Expr::Binary {
                    span,
                    left: Box::new(left.clone()),
                    op: BinOp::Mul,
                    right: Box::new(right),
                    type_ref: None,
                };
                Stmt::Assign { span, left, right: bin }
            }
            TokenKind::DivAssign =>
            {
                self.advance();
                let right = self.expr();
                let bin = Expr::Binary {
                    span,
                    left: Box::new(left.clone()),
                    op: BinOp::Div,
                    right: Box::new(right),
                    type_ref: None,
                };
                Stmt::Assign { span, left, right: bin }
            }
            TokenKind::Assign =>
            {
                self.advance();
                let right = self.expr();
                Stmt::Assign { span, left, right }
            }
            _ => Stmt::Expr(left, span),
        }
    }

    /// VarMore → ( '[' Expr ']' | '.' FieldAccess )*
    fn var_more(&mut self, mut expr: Expr) -> Expr
    {
        loop
        {
            match self.peek_kind()
            {
                TokenKind::LBracket =>
                {
                    self.advance();
                    let index = self.expr();
                    consume!(self, RBracket, "数组下标后需要 ']'");
                    expr = Expr::ArrayAccess {
                        span: self.span(),
                        array: Box::new(expr),
                        index: Box::new(index),
                        type_ref: None,
                    };
                }
                TokenKind::Dot =>
                {
                    self.advance();
                    let field = self.ident();
                    expr = Expr::FieldAccess {
                        span: self.span(),
                        object: Box::new(expr),
                        field,
                        type_ref: None,
                    };
                }
                _ => break,
            }
        }
        expr
    }

    /// LetStmt → LET ID (':' Type '=' Expr) | ( ':=' Expr)
    fn let_stmt(&mut self) -> Stmt
    {
        let span = self.span();

        let name = self.ident();

        if ismatches!(self, Colon)
        {
            let type_ann = Some(self.type_expr());
            consume!(self, Equal, "let 语句类型声明后需要 '='");
            let value = self.expr();
            Stmt::Let { span, name, type_ann, value, type_ref: None }
        }
        else
        {
            consume!(self, Assign, "let 语句赋值后需要 ':='");
            let value = self.expr();
            Stmt::Let { span, name, type_ann: None, value, type_ref: None }
        }
    }

    /// IfStmt → IF Expr THEN StmtList ELSE StmtList FI
    fn if_stmt(&mut self) -> Stmt
    {
        let cond = self.expr();
        consume!(self, Then, "if 语句条件后需要 'then'");
        let then_stmts = self.stmt_list();
        consume!(self, Else, "if 语句then后需要 'else'");
        let else_stmts = self.stmt_list();
        consume!(self, Fi, "if 语句结尾需要 'fi' 或 'endif'");
        Stmt::If { span: self.span(), cond, then_stmts, else_stmts }
    }

    /// WhileStmt → WHILE Expr DO StmtList ENDWH
    fn while_stmt(&mut self) -> Stmt
    {
        let cond = self.expr();
        consume!(self, Do, "while 语句条件后需要 'do'");
        let body = self.stmt_list();
        consume!(self, Endwh, "while 语句结尾需要 'endwh'");
        Stmt::While { span: self.span(), cond, body }
    }

    /// BlockStmt → BEGIN VarDecls StmtList END
    fn block_stmt(&mut self) -> Stmt
    {
        let span = self.span();

        let var_decls = self.var_decls();
        let stmts = self.stmt_list();

        consume!(self, End, "block 语句结尾需要 'end' 或 '}}'");
        Stmt::Block { span, var_decls, stmts }
    }

    /// 脱糖为while
    /// ForStmt → FOR ID IN (Expr '..' Expr)
    fn for_stmt(&mut self) -> Stmt
    {
        let span = self.span();

        let loop_var = self.ident();
        consume!(self, In, "for 语句中需要 'in'");
        let start = self.expr();
        consume!(self, Range, "for 语句中需要 '..'");
        let end = self.expr();
        consume!(self, Do, "for 语句中需要 'do'");
        let mut body = self.stmt_list();
        consume!(self, EndFor, "for 语句结尾需要 'endfor'");

        let var_ident = Expr::Ident(loop_var.clone(), span, None);

        // let i := start;
        let init = Stmt::Let { span, name: loop_var, type_ann: None, value: start, type_ref: None };
        // i < end
        let cond = Expr::Binary {
            span,
            left: Box::new(var_ident.clone()),
            op: BinOp::Less,
            right: Box::new(end),
            type_ref: None,
        };
        // i := i + 1
        let inc = Stmt::Assign {
            left: var_ident.clone(),
            right: Expr::Binary {
                span,
                left: Box::new(var_ident.clone()),
                op: BinOp::Add,
                right: Box::new(Expr::Literal(Value::Int(1), span, None)),
                type_ref: None,
            },
            span,
        };

        body.push(inc);
        let while_stmt = Stmt::While { span, cond, body };
        Stmt::Block { span, var_decls: vec![], stmts: vec![init, while_stmt] }
    }

    /// ReadStmt → READ '(' Variable ')'
    fn read_stmt(&mut self) -> Stmt
    {
        consume!(self, LParen, "read 语句后需要 '('");

        let name = self.ident();
        let var = self.var_more(Expr::Ident(name, self.span(), None));
        consume!(self, RParen, "read 语句参数后需要 ')'");
        Stmt::Read(var, self.span())
    }

    /// ReturnStmt → RETURN (';' | '(' Expr ')')
    fn return_stmt(&mut self) -> Stmt
    {
        if check!(self, Semicolon)
        {
            return Stmt::Return(None, self.span());
        }

        consume_if!(self, LParen);
        let expr = self.expr();
        consume_if!(self, RParen);
        Stmt::Return(Some(expr), self.span())
    }

    /// ArgList → ( Expr ( ',' Expr )* )?
    fn arg_list(&mut self) -> Vec<Expr>
    {
        let mut args = vec![];
        if check!(self, RParen)
        {
            return args;
        }
        args.push(self.expr());
        while ismatches!(self, Comma)
        {
            args.push(self.expr());
        }
        args
    }

    /// Expr → OrExpr
    fn expr(&mut self) -> Expr
    {
        self.or_expr()
    }

    /// OrExpr → AndExpr ( 'or' AndExpr )*
    fn or_expr(&mut self) -> Expr
    {
        let mut expr = self.and_expr();
        while ismatches!(self, Or)
        {
            let right = self.and_expr();
            expr = Expr::Binary {
                left: Box::new(expr),
                op: BinOp::Or,
                right: Box::new(right),
                span: self.span(),
                type_ref: None,
            };
        }
        expr
    }

    /// AndExpr → RelExpr ( 'and' RelExpr )*
    fn and_expr(&mut self) -> Expr
    {
        let mut expr = self.rel_expr();
        while ismatches!(self, And)
        {
            let right = self.rel_expr();
            expr = Expr::Binary {
                left: Box::new(expr),
                op: BinOp::And,
                right: Box::new(right),
                span: self.span(),
                type_ref: None,
            };
        }
        expr
    }

    /// RelExpr → AddExpr ( ( '<' | '<=' | '>' | '>=' | '=' | '!=' ) AddExpr )?
    fn rel_expr(&mut self) -> Expr
    {
        let mut expr = self.add_expr();
        if let Some(op_token) = matched!(self, Less | LessEq | Greater | GreaterEq | Equal | NotEqual)
        {
            let op = match op_token.kind
            {
                TokenKind::Less => BinOp::Less,
                TokenKind::LessEq => BinOp::LessEq,
                TokenKind::Greater => BinOp::Greater,
                TokenKind::GreaterEq => BinOp::GreaterEq,
                TokenKind::Equal => BinOp::Equal,
                TokenKind::NotEqual => BinOp::NotEqual,
                _ => return expr,
            };
            let right = self.add_expr();
            expr = Expr::Binary {
                span: self.span(),
                left: Box::new(expr),
                op,
                right: Box::new(right),
                type_ref: None,
            };
        }
        expr
    }

    /// AddExpr → MulExpr ( ( '+' | '-' ) MulExpr )*
    fn add_expr(&mut self) -> Expr
    {
        let mut expr = self.mul_expr();
        while let Some(op_token) = matched!(self, Plus | Minus)
        {
            let op = match op_token.kind
            {
                TokenKind::Plus => BinOp::Add,
                TokenKind::Minus => BinOp::Sub,
                _ => return expr,
            };
            let right = self.mul_expr();
            expr = Expr::Binary {
                span: self.span(),
                left: Box::new(expr),
                op,
                right: Box::new(right),
                type_ref: None,
            };
        }
        expr
    }

    /// MulExpr → Unary ( ( '*' | '/' ) Unary )*
    fn mul_expr(&mut self) -> Expr
    {
        let mut expr = self.unary();
        while let Some(op_token) = matched!(self, Star | Slash)
        {
            let op = match op_token.kind
            {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                _ => return expr,
            };
            let right = self.unary();
            expr = Expr::Binary {
                span: self.span(),
                left: Box::new(expr),
                op,
                right: Box::new(right),
                type_ref: None,
            };
        }
        expr
    }

    /// Unary → ( 'not' | '-' ) Unary | Factor
    fn unary(&mut self) -> Expr
    {
        if ismatches!(self, Not)
        {
            let right = self.unary();
            return Expr::Unary {
                span: self.span(),
                op: UnOp::Not,
                right: Box::new(right),
                type_ref: None,
            };
        }
        if ismatches!(self, Minus)
        {
            let right = self.unary();
            return Expr::Unary {
                span: self.span(),
                op: UnOp::Neg,
                right: Box::new(right),
                type_ref: None,
            };
        }
        self.factor()
    }

    /// Factor → '(' Expr ')' | INTCONST | CHARCONST | STRINGCONST | BOOLCONST | Variable
    fn factor(&mut self) -> Expr
    {
        match self.peek_kind()
        {
            TokenKind::LParen =>
            {
                self.advance();
                let expr = self.expr();
                consume!(self, RParen, "需要 ')'");
                expr
            }
            TokenKind::Literal(_) =>
            {
                let token = self.advance();
                if let TokenKind::Literal(val) = &token.kind
                {
                    Expr::Literal(val.clone(), Span::new(token.line, token.column), None)
                }
                else
                {
                    unreachable!()
                }
            }
            TokenKind::Ident =>
            {
                let span = self.span();
                let name = self.ident();
                if ismatches!(self, LParen)
                {
                    let args = self.arg_list();
                    consume!(self, RParen, "需要 ')'");
                    Expr::Call { name, args, type_ref: None, span }
                }
                else
                {
                    self.var_more(Expr::Ident(name, span, None))
                }
            }
            _ =>
            {
                self.error("需要表达式");
                Expr::Empty(self.span(), None)
            }
        }
    }
}

/// 下面是辅助方法
impl<'a> Parser<'a>
{
    pub fn new(tokens: &'a [Token], errors: &'a mut ErrorCollector) -> Self
    {
        Self { tokens, pos: 0, errors, panic_mode: false }
    }

    /// 检查当前 Token 是否为 Error Token，如果是则报告错误并向前同步
    fn check_error_token(&mut self, token: &Token)
    {
        if let TokenKind::Error(message) = &token.kind
        {
            // 报告词法错误（使用原始词法错误信息）
            self.errors.report(SnlError {
                kind: ErrorKind::Compile(CompileError::Lexical),
                message: message.clone(),
                line: token.line,
                column: token.column,
            });
            // 同步：跳过直到安全点
            self.synchronize();
        }
    }

    /// 获取当前 token
    fn peek(&self) -> &Token
    {
        &self.tokens[self.pos]
    }

    /// 获取当前 token 的类型
    fn peek_kind(&self) -> TokenKind
    {
        self.peek().kind.clone()
    }

    /// 获取下一个 token, 并消费当前token
    fn advance(&mut self) -> &Token
    {
        let token = &self.tokens[self.pos];
        if token.kind != TokenKind::Eof
        {
            self.pos += 1;
        }
        self.check_error_token(token);
        token
    }

    /// 检查当前 token 是否为期望类型
    fn check(&self, kind: TokenKind) -> bool
    {
        self.peek_kind() == kind
    }

    /// 检查当前 token 是否为期望类型，如果是则消费当前 token 并返回消耗的 token
    fn match_token(&mut self, kind: TokenKind) -> Option<&Token>
    {
        if self.check(kind)
        {
            Some(self.advance())
        }
        else
        {
            None
        }
    }

    /// 断言当前 token 为期望类型, 否则生成错误, 同时进入 panic 模式
    pub fn consume(&mut self, kind: TokenKind, msg: &str)
    {
        if self.check(kind.clone())
        {
            self.advance();
        }
        else
        {
            self.error(msg);
        }
    }

    /// 生成错误
    fn error(&mut self, msg: &str) -> SnlError
    {
        let token = self.peek();
        let error = SnlError {
            kind: ErrorKind::Compile(CompileError::Syntax),
            message: iformat!("{msg},当前符号为 '{token.lexeme}'"),
            line: token.line,
            column: token.column,
        };
        self.errors.report(error.clone());
        self.panic_mode = true;
        error
    }

    /// 同步：跳过输入直到遇到安全点，并退出恐慌模式
    fn synchronize(&mut self)
    {
        self.panic_mode = false;
        loop
        {
            if check!(self, Semicolon | End | Fi | Endwh | EndFor | Eof | Begin | RParen)
            {
                return;
            }
            else
            {
                self.advance();
            }
        }
    }

    /// 获取当前 token 的位置
    fn span(&self) -> Span
    {
        let token = self.peek();
        Span::new(token.line, token.column)
    }

    /// 获取当前 token 的标识符
    fn ident(&mut self) -> String
    {
        if let TokenKind::Ident = self.peek_kind()
        {
            let name = self.peek().lexeme.clone();
            self.advance();
            name
        }
        else
        {
            self.error("需要标识符");
            String::new()
        }
    }

    fn int_const(&mut self) -> i32
    {
        if let TokenKind::Literal(Value::Int(val)) = self.peek_kind()
        {
            self.advance();
            val
        }
        else
        {
            self.error("需要整型常量");
            0
        }
    }
}

#[cfg(test)]
mod tests
{
    use super::*;
    use crate::frontend::scanner::Scanner;

    fn run_test(source: &str)
    {
        let mut scanner = Scanner::new(source);
        let tokens = scanner.scan_tokens();
        let mut errors = ErrorCollector::new(source);
        let mut parser = Parser::new(&tokens, &mut errors);
        let ast = parser.parse();
        println!("{ast:?}");
        assert!(!errors.has_error(), "解析器错误:\n{}", errors.format_all());
    }

    fn run_fail(source: &str)
    {
        let mut scanner = Scanner::new(source);
        let tokens = scanner.scan_tokens();
        let mut errors = ErrorCollector::new(source);
        let mut parser = Parser::new(&tokens, &mut errors);
        let ast = parser.parse();
        println!("{ast:?}");
        assert!(errors.has_error(), "解析器应该错误,但是没有发生错误");
        errors.print_all();
    }

    #[test]
    fn test_empty_program()
    {
        run_test("program Empty begin end.");
    }

    #[test]
    fn test_var_decl_and_read_write()
    {
        run_test(
            r#"program Vars
var 
    integer x, y;
    bool b;
begin
    read(x);
    y := x + 1;
    write(y);
    b := x = y;
    write(b);
end."#,
        );
    }

    #[test]
    fn test_types_array_record()
    {
        run_test(
            r#"program Types
type
    t1 = integer;
    t2 = array [1..10] of integer;
    t3 = record
        integer a;
        char    b;
        array [0..5] of integer c;
    end;
var
    t1 a;
    t2 arr;
    t3 rec;
begin
    a := 5;
    arr[0] := a;
    rec.a := a;
    rec.c[2] := arr[0];
    write(rec.b)
end."#,
        );
    }

    #[test]
    fn test_control_flow()
    {
        run_test(
            r#"program Control
var integer n;
begin
    read(n);
    if n < 10 then
        write(1)
    else
        write(0)
    fi;
    while n > 0 do
        n := n - 1;
        write(n)
    endwh
end."#,
        );
    }

    #[test]
    fn test_nested_procedures()
    {
        run_test(
            r#"program NestedProc
var integer global;

procedure Outer(int p1);
    var integer outerVar;

    procedure Inner(int p2);
    begin
        outerVar := p2 + global;
        write(outerVar)
    end

begin
    outerVar := p1 * 2;
    Inner(outerVar)
end

begin
    global := 10;
    Outer(5)
end."#,
        );
    }

    #[test]
    fn test_ref_parameters()
    {
        run_test(
            r#"program SwapTest
var int a, b;

fn swap(ref int x; ref int y);
let int tmp;
{
    tmp := x;
    x := y;
    y := tmp
}

{
    a := 3;
    b := 7;
    swap(a, b);
    write(a);
    write(b)
}."#,
        );
    }

    #[test]
    fn test_complex_expressions()
    {
        run_test(
            r#"program ExprTest
type Point = record
    integer x;
    integer y;
end;
var Point p;
begin
    p.x := (2 + 3) * 4 - 1;
    p.y := p.x / 2;
    write(p.x);
    write(p.y)
end."#,
        );
    }

    #[test]
    fn test_string_extension()
    {
        run_test(
            r#"program StrDemo
var str s;
begin
    s := "hello";
    write(s)
end."#,
        );
    }

    #[test]
    fn test_syntax_error_missing_semicolon()
    {
        run_fail(
            r#"program Broken
var integer x
begin
    x := 10
    if x < 5 then
        write(x)
    else
        write(0)
    fi
    y := 20;
end."#,
        );
    }

    #[test]
    fn test_syntax_error_missing_end()
    {
        run_fail(
            r#"program MissingEnd
var integer a;
begin
    a := 1
."#,
        );
    }

    #[test]
    fn test_empty_procedure()
    {
        run_test(
            r#"program EmptyProc
procedure DoNothing();
begin
end
begin
    DoNothing();
end."#,
        );
    }

    #[test]
    fn test_deeply_nested_procedures()
    {
        run_test(
            r#"program ManyLevels
var integer level;
procedure level0();
    procedure level1();
        procedure level2();
            procedure level3();
            begin
                write(level)
            end
        begin
            level3()
        end
    begin
        level2()
    end
begin
    level1()
end
begin
    level := 42;
    level0()
end."#,
        );
    }

    #[test]
    fn test_double_var()
    {
        run_fail(
            r#"program P
var integer x;
var char c;
begin
end."#,
        );
    }

    #[test]
    fn test_semicolon_after_end()
    {
        run_fail(
            r#"program P
procedure P();
begin
end;
begin
end."#,
        );
    }

    #[test]
    fn test_compound()
    {
        run_test(
            r#"program compound;
var integer x;
begin
    x := 10;
    x += 5;
    x -= 3;
    x *= 2;
    x /= 4;
    write(x);
end."#,
        );
    }

    #[test]
    fn test_for()
    {
        run_test(
            r#"program compound;
var array [0..10] of int arr;
begin
    for i in 0..5 do
        arr[i] := i * 2;
    endfor;
end."#,
        );
    }

    #[test]
    fn test_func()
    {
        run_test(
            r#"program test_func
fn add(int a, b): int
begin
    return a + b;
end

procedure greet(str name)
begin
    write(name);
end

begin
    let result := add(3, 4);
    write(result);
    greet("hello");
end."#,
        );
    }
}
