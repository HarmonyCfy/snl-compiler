use crate::frontend::token::{Token, TokenKind};
use hashmap_macro::hashmap;

use std::{collections::HashMap, rc::Rc};
use ifmt::iformat;
use crate::util::value::Value;

/// 创建错误，可以直接输入格式化字符串
macro_rules! error
{
    ($self:expr, $message: expr) =>
    {
        $self.make_error(iformat!($message))
    };
}

pub struct Scanner
{
    source: Vec<char>,
    current: usize,
    start: usize,
    line: usize,
    column: usize,
    keywords: HashMap<&'static str, TokenKind>,
}

impl Scanner
{
    pub fn new(source: &str) -> Self
    {
        use TokenKind::*;
        let keywords = hashmap! {
            "program" => Program,
            "procedure" => Procedure,
            "type" => Type,
            "var" => Var,
            "begin" => Begin,
            "end" => End,
            "if" => If,
            "then" => Then,
            "else" => Else,
            "fi" => Fi,
            "while" => While,
            "do" => Do,
            "endwh" => Endwh,
            "read" => Read,
            "return" => Return,
            "integer" => Int,
            "char" => Char,
            "array" => Array,
            "of" => Of,
            "record" => Record,

            "let" => Let,
            "ref" => Ref,
            "function" => Fn,
            "fn" => Fn,
            "endif" => Fi,
            "int" => Int,
            "array" => Array,
            "struct" => Record,
            "str" => Str,
            "and" => And,
            "or" => Or,
            "not" => Not,
            "bool" => Bool,
            "true" => Literal(Value::Bool(true)),
            "false" => Literal(Value::Bool(false)),
            "for" => For,
            "in" => In,
            "endfor" => EndFor,
        };

        Scanner { source: source.chars().collect(), current: 0, start: 0, line: 1, column: 1, keywords }
    }

    // 扫描下一个 token
    pub fn scan_token(&mut self) -> Token
    {
        self.skip_whitespace();
        self.start = self.current;

        if let Some(c) = self.advance()
        {
            use TokenKind::*;
            match c
            {
                // 单字符符号
                '(' => self.make_token(LParen),
                ')' => self.make_token(RParen),
                '[' => self.make_token(LBracket),
                ']' => self.make_token(RBracket),
                ',' => self.make_token(Comma),
                ';' => self.make_token(Semicolon),
                '{' => self.make_token(Begin),
                '}' => self.make_token(End),

                // 四则运算
                '+' => self.make_or('=', AddAssign, Plus),
                '-' => self.make_or('=', SubAssign, Minus),
                '*' => self.make_or('=', MulAssign, Star),
                '/' => self.make_or('=', DivAssign, Slash),

                // := or :
                ':' => self.make_or('=', Assign, Colon),
                // ... or .
                '.' => self.make_or('.', Range, Dot),
                // ! or !=
                '!' => self.make_or('=', NotEqual, Not),
                // < or <=
                '<' => self.make_or('=', LessEq, Less),
                // > or >=
                '>' => self.make_or('=', GreaterEq, Greater),
                // = or == (都是判断相等,支持两种写法)
                '=' => self.make_or('=', Equal, Equal),
                
                // 字符常量
                '\'' => self.scan_char(),

                // 字符串常量
                '"' => self.scan_string(),

                // 整型常量或非法起始
                c if c.is_ascii_digit() => self.scan_number(),

                // 标识符或关键字
                c if c.is_ascii_alphabetic() || c == '_' => self.scan_identifier_or_keyword(),

                _ =>
                {
                    // 未知字符，生成错误 token 或直接 panic（这里简单报错）
                    error!(self, "预期之外的字符 '{c}'")
                }
            }
        }
        else
        {
            return self.make_token(TokenKind::Eof);
        }
    }

    /// 判断是否已到达文件末尾
    fn is_at_end(&self) -> bool
    {
        self.current >= self.source.len()
    }

    /// 获取当前字符
    fn peek(&self) -> Option<char>
    {
        self.source.get(self.current).copied()
    }

    /// 获取下一个字符，并消费当前字符
    fn advance(&mut self) -> Option<char>
    {
        let c = self.source.get(self.current).copied();
        self.current += 1;
        self.column += 1;
        c
    }

    /// 匹配下一个字符，若成功消费当前字符
    fn match_char(&mut self, expected: char) -> bool
    {
        if self.is_at_end() || self.source[self.current] != expected
        {
            false
        }
        else
        {
            self.current += 1;
            self.column += 1;
            true
        }
    }

    fn make_token(&self, kind: TokenKind) -> Token
    {
        if matches!(kind, TokenKind::Eof)
        {
            return Token::new(kind, "".into(), self.line, self.column)
        }

        let lexeme: String = self.source[self.start..self.current].iter().collect();
        Token::new(kind, lexeme, self.line, self.column - (self.current - self.start) )
    }

    fn make_error(&self, message: String) -> Token
    {
        Token::new(TokenKind::Error(message), "".into(), self.line, self.column)
    }

    fn make_or(&mut self, next: char ,matched_kind: TokenKind, else_kind: TokenKind) -> Token
    {
        if self.match_char(next)
        {
            self.make_token(matched_kind)
        }
        else
        {
            self.make_token(else_kind)
        }
    }

    fn skip_whitespace(&mut self)
    {
        while let Some(c) = self.peek()
        {
            match c
            {
                ' ' | '\t' | '\r' =>
                {
                    self.advance();
                }
                '\n' =>
                {
                    self.line += 1;
                    self.column = 1;
                    self.advance();
                }
                '#' =>
                {
                    while !self.is_at_end() && self.source[self.current] != '\n'
                    {
                        self.advance();
                    }
                }
                _ => break,
            }
        }
    }

    fn scan_char(&mut self) -> Token
    {
        if let Some(c) = self.advance()
        {
            match self.advance()
            {
                Some('\'') => self.make_token(TokenKind::Literal(Value::Char(c))),
                _ => error!(self, "字符必须以'包裹"),
            }
        }
        else
        {
            error!(self, "Unexpected EOF")
        }
    }

    fn scan_string(&mut self) -> Token
    {
        let mut s = String::new();
        while let Some(c) = self.advance() && c != '"'
        {
            if c == '\n'
            {
                return error!(self, "字符串必须以\"包裹");
            }
            s.push(c);
        }
        self.make_token(TokenKind::Literal(Value::Str(Rc::new(s))))
    }

    fn scan_number(&mut self) -> Token
    {
        while let Some(c) = self.peek() && c.is_ascii_digit()
        {
            self.advance();
        }
        let lexeme: String = self.source[self.start..self.current].iter().collect();
        let value: i32 = lexeme.parse().unwrap(); // 安全，因为只包含数字
        Token {
            kind: TokenKind::Literal(Value::Int(value)),
            lexeme,
            line: self.line,
            column: self.column - (self.current - self.start),
        }
    }

    fn scan_identifier_or_keyword(&mut self) -> Token
    {
        while let Some(c) = self.peek() && (c.is_ascii_alphanumeric() || c == '_')
        {
            self.advance();
        }

        let lexeme: String = self.source[self.start..self.current].iter().collect();

        // 大小写不敏感：转为小写查关键字
        let lower = lexeme.to_lowercase();
        if let Some(kind) = self.keywords.get(lower.as_str())
        {
            Token {
                kind: kind.clone(),
                lexeme,
                line: self.line,
                column: self.column - (self.current - self.start),
            }
        }
        else
        {
            Token {
                kind: TokenKind::Ident,
                lexeme,
                line: self.line,
                column: self.column - (self.current - self.start),
            }
        }
    }

    // 一次性扫描所有 tokens，方便测试
    pub fn scan_tokens(&mut self) -> Vec<Token>
    {
        let mut tokens = vec![];
        loop
        {
            let token = self.scan_token();
            let is_eof = token.kind == TokenKind::Eof;
            tokens.push(token);
            if is_eof
            {
                break;
            }
        }
        tokens
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn test_scan_tokens()
    {
        let source = r#"
            program demo;
            let int x;
            {
                x := 10;
                print(x)
                print("Hello, World!")
            }
            ."#;
        let mut scanner = Scanner::new(source);
        let tokens = scanner.scan_tokens();
        for token in tokens 
        {
            println!("{:?}", token);
        }
        
    }
}
