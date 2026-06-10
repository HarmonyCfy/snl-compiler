use crate::util::ast::{BinOp, Expr, Stmt, UnOp};
use crate::util::value::Value;

fn try_fold_unary_value(op: &UnOp, value: &Value) -> Option<Value>
{
    use UnOp::*;
    match (op, value)
    {
        (Neg, Value::Int(v)) => Some(Value::Int(-v)),
        (Not, Value::Bool(v)) => Some(Value::Bool(!v)),
        _ => None,
    }
}

fn try_fold_bin_value(op: &BinOp, left: &Value, right: &Value) -> Option<Value>
{
    use BinOp::*;
    match (left, right)
    {
        (Value::Int(l), Value::Int(r)) => match op
        {
            Add => Some(Value::Int(l + r)),
            Sub => Some(Value::Int(l - r)),
            Mul => Some(Value::Int(l * r)),
            Div =>
            {
                if *r == 0
                {
                    None
                }
                else
                {
                    Some(Value::Int(l / r))
                }
            }
            Equal => Some(Value::Bool(l == r)),
            NotEqual => Some(Value::Bool(l != r)),
            Less => Some(Value::Bool(l < r)),
            LessEq => Some(Value::Bool(l <= r)),
            Greater => Some(Value::Bool(l > r)),
            GreaterEq => Some(Value::Bool(l >= r)),
            _ => None,
        },
        (Value::Str(l), Value::Str(r)) => match op
        {
            Add => Some(Value::Str(format!("{l}{r}").into())),
            Equal => Some(Value::Bool(l == r)),
            NotEqual => Some(Value::Bool(l != r)),
            _ => None,
        },
        (Value::Bool(l), Value::Bool(r)) => match op
        {
            And => Some(Value::Bool(*l && *r)),
            Or => Some(Value::Bool(*l || *r)),
            Equal => Some(Value::Bool(l == r)),
            NotEqual => Some(Value::Bool(l != r)),
            _ => None,
        },
        _ => None,
    }
}

fn fold_expr(expr: &mut Expr)
{
    match expr
    {
        Expr::Binary { left, op, right, .. } =>
        {
            fold_expr(left);
            fold_expr(right);

            if let (Expr::Literal(lv, ..), Expr::Literal(rv, ..)) = (left.as_ref(), right.as_ref())
            {
                if let Some(v) = try_fold_bin_value(op, lv, rv)
                {
                    *expr = Expr::Literal(v, expr.span(), None);
                }
            }
        }
        Expr::Unary { op, right, .. } =>
        {
            fold_expr(right);

            if let Expr::Literal(v, ..) = right.as_ref()
            {
                if let Some(v) = try_fold_unary_value(op, v)
                {
                    *expr = Expr::Literal(v, expr.span(), None);
                }
            }
        }
        _ => (),
    }
}

pub fn fold_stmts(stmts: &mut Vec<Stmt>)
{
    for stmt in stmts
    {
        fold_stmt(stmt);
    }
}

fn fold_stmt(stmt: &mut Stmt)
{
    use Stmt::*;
    match stmt
    {
        Assign { left, right, .. } =>
        {
            fold_expr(left);
            fold_expr(right);
        }
        If { cond, then_stmts, else_stmts, .. } =>
        {
            fold_expr(cond);
            fold_stmts(then_stmts);
            fold_stmts(else_stmts);
        }
        While { cond, body, .. } =>
        {
            fold_expr(cond);
            fold_stmts(body);
        }
        Read(expr, _) =>
        {
            fold_expr(expr);
        }
        Return(expr, _) =>
        {
            if let Some(e) = expr
            {
                fold_expr(e);
            }
        }
        Expr(expr, _) =>
        {
            fold_expr(expr);
        }
        Let { value, .. } =>
        {
            fold_expr(value);
        }
        Block { stmts, .. } => fold_stmts(stmts),
        _ => (),
    }
}
