use std::rc::Rc;

use ifmt::{iformat, iwrite};
use rccell::RcCell;
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq)]
pub struct Array
{
    pub data: Vec<Value>,
    pub low: i32,
    pub top: i32,
}

impl Array
{
    pub fn new(default_val: Value, low: i32, top: i32) -> Self
    {
        Self { data: vec![default_val; top as usize - low as usize], low, top }
    }

    pub fn try_get(&self, index: i32) -> Option<&Value>
    {
        if index < self.low || index >= self.top
        {
            None
        }
        else
        {
            Some(&self.data[index as usize - self.low as usize])
        }
    }

    pub fn try_set(&mut self, index: i32, value: Value) -> Option<Value>
    {
        if index < self.low || index >= self.top
        {
            None
        }
        else
        {
            Some(std::mem::replace(&mut self.data[index as usize - self.low as usize], value))
        }
    }
}

#[derive(Clone, PartialEq)]
pub enum Value
{
    Int(i32),
    Char(char),
    Str(Rc<String>),
    Bool(bool),
    Array(RcCell<Array>),
    Record(RcCell<Vec<(String, Value)>>),
    Ref(usize, usize), // (帧索引, 槽位)
    None,
    FieldNames(Vec<String>),
}

impl Value
{
    pub fn as_int(&self) -> i32
    {
        match self
        {
            Value::Int(i) => *i,
            _ => panic!("{self:?} not an int"),
        }
    }

    pub fn as_char(&self) -> char
    {
        match self
        {
            Value::Char(c) => *c,
            _ => panic!("{self:?} not a char"),
        }
    }

    pub fn as_str(&self) -> &str
    {
        match self
        {
            Value::Str(s) => s.as_str(),
            _ => panic!("{self:?} not a string"),
        }
    }

    pub fn as_bool(&self) -> bool
    {
        match self
        {
            Value::Bool(b) => *b,
            _ => panic!("{self:?} not a bool"),
        }
    }

    pub fn as_array(&self) -> RcCell<Array>
    {
        match self
        {
            Value::Array(a) => a.clone(),
            _ => panic!("{self:?} not an array"),
        }
    }

    pub fn as_record(self) -> RcCell<Vec<(String, Value)>>
    {
        match self
        {
            Value::Record(r) => r.clone(),
            _ => panic!("{self:?} not a record"),
        }
    }

    pub fn as_ref(&self) -> (usize, usize)
    {
        match self
        {
            Value::Ref(f, s) => (*f, *s),
            _ => panic!("{self:?} not a ref"),
        }
    }

    pub fn to_const(&self) -> ConstValue
    {
        match self
        {
            Value::Int(v) => ConstValue::Int(*v),
            Value::Char(v) => ConstValue::Char(*v),
            Value::Bool(v) => ConstValue::Bool(*v),
            Value::Str(s) => ConstValue::Str(s.to_string()),
            Value::FieldNames(f) => ConstValue::FieldNames(f.clone()),
            Value::Ref(f, s) => ConstValue::Ref(*f, *s),
            Value::None => ConstValue::None,
            _ => panic!("{self:?} 不是常量类型"),
        }
    }

    fn get_type(&self) -> String
    {
        match self
        {
            Value::Int(_) => "int".into(),
            Value::Char(_) => "char".into(),
            Value::Str(_) => "str".into(),
            Value::Bool(_) => "bool".into(),
            Value::Array(a) =>
            {
                let a = a.borrow();
                if a.data.len() == 0
                {
                    "[]".into()
                }
                else
                {
                    iformat!("[{a.data[0].get_type()}; {a.low}..{a.top}]")
                }
            }
            Value::Record(r) =>
            {
                let r = r.borrow();
                format!(
                    "{{{}}}",
                    r.iter().map(|(_, v)| iformat!("{v.get_type()}")).collect::<Vec<_>>().join(", ")
                )
            }
            Value::Ref(..) => "ref".into(),
            Value::FieldNames(_) => "field_names".into(),
            Value::None => "none".into(),
        }
    }
}

impl std::fmt::Display for Value
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result
    {
        match self
        {
            Value::Int(i) => write!(f, "{i}"),
            Value::Char(c) => write!(f, "{c}"),
            Value::Str(s) => write!(f, "{s}"),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Array(a) =>
            {
                let a = a.borrow();
                write!(f, "[{}]", a.data.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(", "))
            }
            Value::Record(r) =>
            {
                let r = r.borrow();
                write!(
                    f,
                    "{{{}}}",
                    r.iter().map(|(k, v)| format!("{}: {}", k, v)).collect::<Vec<_>>().join(", ")
                )
            }
            Value::Ref(fr, s) => write!(f, "ref@{fr}:{s}"),
            Value::None => write!(f, "none"),
            Value::FieldNames(names) => write!(f, "fields({})", names.join(", ")),
        }
    }
}

impl std::fmt::Debug for Value
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result
    {
        match self
        {
            Value::Int(i) => write!(f, "{i}"),
            Value::Char(c) => write!(f, "'{c}'"),
            Value::Str(s) => write!(f, "\"{s}\""),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Array(_) => iwrite!(f, "{self.get_type()}"),
            Value::Record(_) => iwrite!(f, "{self.get_type()}"),
            Value::Ref(..) => write!(f, "{self}"),
            Value::None => write!(f, "none"),
            Value::FieldNames(_) => write!(f, "{self}"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ConstValue
{
    Int(i32),
    Char(char),
    Bool(bool),
    Str(String),
    Ref(usize, usize),
    FieldNames(Vec<String>),
    None,
}

impl ConstValue
{
    pub fn to_value(self) -> Value
    {
        match self
        {
            ConstValue::Int(v) => Value::Int(v),
            ConstValue::Char(v) => Value::Char(v),
            ConstValue::Bool(v) => Value::Bool(v),
            ConstValue::Str(s) => Value::Str(Rc::new(s)),
            ConstValue::Ref(f, s) => Value::Ref(f, s),
            ConstValue::FieldNames(f) => Value::FieldNames(f),
            ConstValue::None => Value::None,
        }
    }
}
