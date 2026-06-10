use crate::util::value::Value;

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind
{
    // 关键字
    Program,   // PROGRAM
    Type,      // TYPE
    Var,       // VAR, let
    Procedure, // PROCEDURE
    Fn,        // FUNCTION, fn
    Begin,     // BEGIN, {
    End,       // END, }
    If,        // IF
    Then,      // THEN
    Else,      // ELSE
    Fi,        // FI, endif
    While,     // WHILE
    Do,        // DO
    Endwh,     // ENDWH
    For,       // for
    In,        // in
    EndFor,    // endfor
    Read,      // READ
    Return,    // RETURN
    Int,       // INTEGER, int
    Char,      // CHAR
    Str,       // str
    Bool,      // bool
    Array,     // ARRAY
    Of,        // OF
    Record,    // RECORD, struct
    Ref,       // ref

    Ident, // 标识符

    // 运算符与分隔符
    Assign,    // :=
    Plus,      // +
    Minus,     // -
    Star,      // *
    Slash,     // /
    Not,       // !
    Equal,     // =
    NotEqual,  // !=
    Less,      // <
    Greater,   // >
    LessEq,    // <=
    GreaterEq, // >=
    LParen,    // (
    RParen,    // )
    LBracket,  // [
    RBracket,  // ]
    Dot,       // .
    Comma,     // ,
    Semicolon, // ;
    Colon,     // :
    Range,     // ..
    And,       // and
    Or,        // or
    AddAssign, // +=
    SubAssign, // -=
    MulAssign, // *=
    DivAssign, // /=
    Let,       // let

    // 字面量
    Literal(Value),

    // 错误
    Error(String),

    // 其他
    Eof,
}

#[derive(Debug, Clone)]
pub struct Token
{
    pub kind: TokenKind,
    pub lexeme: String,
    pub line: usize,
    pub column: usize,
}

impl Token
{
    pub fn new(kind: TokenKind, lexeme: String, line: usize, column: usize) -> Self
    {
        Token { kind, lexeme, line, column }
    }
}
