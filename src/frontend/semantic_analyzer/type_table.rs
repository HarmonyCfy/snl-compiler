use crate::util::ast::TypeExpr;

pub type TypeRef = usize;

#[derive(Debug, Clone)]
pub enum TypeKind
{
    Int,
    Char,
    Str,
    Bool,
    Array
    {
        low: i32,
        top: i32,
        elem_type: TypeRef,
    },
    Record
    {
        fields: Vec<FieldInfo>,
    },
    Error,
    Unit,
}

#[derive(Debug, Clone)]
pub struct FieldInfo
{
    pub name: String,
    pub type_ref: TypeRef,
}

#[derive(Debug, Clone)]
pub struct TypeTable
{
    pub types: Vec<TypeKind>,
}

impl TypeTable
{
    pub const INT: usize = 0;
    pub const CHAR: usize = 1;
    pub const STR: usize = 2;
    pub const BOOL: usize = 3;
    pub const ERROR: usize = 4;
    pub const UNIT: usize = 5;

    pub fn new() -> Self
    {
        let types = vec![];
        let mut table = TypeTable { types };
        // 填入基本类型
        table.add_type(TypeKind::Int);
        table.add_type(TypeKind::Char);
        table.add_type(TypeKind::Str);
        table.add_type(TypeKind::Bool);
        table.add_type(TypeKind::Error);
        table.add_type(TypeKind::Unit);

        table
    }

    /// 添加一个类型
    pub fn add_type(&mut self, kind: TypeKind) -> TypeRef
    {
        let idx = self.types.len();
        self.types.push(kind);
        idx
    }

    /// 从 TypeExpr 中生成一个类型索引并添加
    pub fn add_type_from_expr(&mut self, expr: &TypeExpr) -> TypeRef
    {
        match expr
        {
            TypeExpr::Int => TypeTable::INT,
            TypeExpr::Char => TypeTable::CHAR,
            TypeExpr::Str => TypeTable::STR,
            TypeExpr::Bool => TypeTable::BOOL,
            TypeExpr::Unit => TypeTable::UNIT,
            TypeExpr::Array { low, top, elem_type, .. } =>
            {
                let elem_ref = self.add_type_from_expr(elem_type);
                self.add_type(TypeKind::Array { low: *low, top: *top, elem_type: elem_ref })
            }
            TypeExpr::Record { fields, .. } =>
            {
                let mut field_infos = vec![];
                for (_, field) in fields.iter().enumerate()
                {
                    let field_type = self.add_type_from_expr(&field.type_expr);
                    field_infos.push(FieldInfo { name: field.name.clone(), type_ref: field_type });
                }
                self.add_type(TypeKind::Record { fields: field_infos })
            }
            TypeExpr::Alias(..) =>
            {
                panic!("别名应该在 resolve 中处理,这里不应该有别名!");
            }
            TypeExpr::Empty => TypeTable::ERROR,
        }
    }

    pub fn compatible(&self, a: TypeRef, b: TypeRef) -> bool
    {
        if a == b
        {
            return true;
        }

        use TypeKind::*;
        match (&self.types[a], &self.types[b])
        {
            (Int, Int) | (Char, Char) | (Bool, Bool) | (Str, Str) => unreachable!(),
            (Array { low: l1, top: t1, elem_type: e1 }, Array { low: l2, top: t2, elem_type: e2 }) =>
            {
                l1 == l2 && t1 == t2 && self.compatible(*e1, *e2)
            }
            (Record { fields: f1 }, Record { fields: f2 }) =>
            {
                if f1.len() != f2.len()
                {
                    return false;
                }
                f1.iter()
                    .zip(f2.iter())
                    .all(|(a, b)| a.name == b.name && self.compatible(a.type_ref, b.type_ref))
            }
            _ => false,
        }
    }
}
