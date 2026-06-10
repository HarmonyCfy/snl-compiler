use ifmt::iformat;
use thiserror::Error;

/// 编译期错误细分（词法、语法、12类语义错误）
#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum CompileError
{
    #[error("词法错误")]
    Lexical,
    #[error("语法错误")]
    Syntax,

    #[error("标识符重复定义")]
    DuplicateDefinition,
    #[error("未声明的标识符")]
    UndefinedIdentifier,
    #[error("标识符类别错误")]
    UnexpectedIdentifierKind,
    #[error("数组下标越界")]
    ArrayIndexOutOfBounds,
    #[error("非法域或下标访问")]
    IllegalFieldOrIndexAccess,
    #[error("类型不匹配")]
    TypeMismatch,
    #[error("赋值左端不是变量")]
    NotAVariable,
    #[error("参数类型不匹配")]
    ArgumentTypeMismatch,
    #[error("参数个数不匹配")]
    ArgumentCountMismatch,
    #[error("不是函数标识符")]
    NotAProcedure,
    #[error("条件表达式不是布尔值")]
    ConditionNotBool,
    #[error("运算分量类型不相容")]
    IncompatibleOperands,
    #[error("不支持的读取类型")]
    IllegalTypeForRead,
}

/// 统一错误种类
#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum ErrorKind
{
    #[error("错误: {0}")]
    Compile(CompileError),
    #[error("运行时错误")]
    Runtime,
}

/// 完整的错误信息，包含种类、消息、位置
#[derive(Error, Debug, Clone)]
pub struct SnlError
{
    pub kind: ErrorKind,
    pub message: String,
    pub line: usize,
    pub column: usize,
}

impl std::fmt::Display for SnlError
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result
    {
        write!(f, "[{}] 第{}行,第{}列", self.kind, self.line, self.column)?;
        if !self.message.is_empty()
        {
            write!(f, ": {}", self.message)?;
        }
        Ok(())
    }
}

pub type Result<T> = std::result::Result<T, SnlError>;

#[derive(Default)]
pub struct ErrorCollector
{
    errors: Vec<SnlError>,
    lines: Vec<String>,
}

impl ErrorCollector
{
    pub fn new(source: &str) -> Self
    {
        Self { errors: vec![], lines: source.lines().map(|s| s.to_string()).collect() }
    }

    /// 报告一个编译期或运行时错误
    pub fn report(&mut self, error: SnlError)
    {
        self.errors.push(error);
    }

    pub fn has_error(&self) -> bool
    {
        !self.errors.is_empty()
    }

    /// 获取所有错误的格式化字符串（带上下文）
    pub fn format_all(&self) -> String
    {
        let mut output = String::new();
        for err in &self.errors
        {
            output.push_str(&format!("{}\n", self.format_one_error(err)));
        }
        output
    }

    /// 格式化单个错误，附带源代码行和指示符
    fn format_one_error(&self, err: &SnlError) -> String
    {
        let mut result = String::new();

        // 错误类型和消息
        result.push_str(&iformat!("[{err.kind}] 第{err.line}行第{err.column}列: {err.message}\n"));

        // 如果行号有效且源代码已加载，则附加源代码行和指示符
        if err.line > 0 && err.line <= self.lines.len()
        {
            let line = &self.lines[err.line - 1]; // 行号从1开始

            // 构造行号前缀（如 "3 | "），固定宽度为4
            let prefix = format!("{:4} | ", err.line);
            result.push_str(&format!("{prefix}{line}\n"));

            // 构造指示符行
            // 指针位置 = 前缀宽度 + (列号 - 1)
            let pointer_offset = prefix.len() + (err.column.saturating_sub(2));
            let pointer_line = format!("{}^", " ".repeat(pointer_offset));
            result.push_str(&format!("{pointer_line}"));
        }
        result
    }

    /// 打印所有错误到 stderr
    pub fn print_all(&self)
    {
        eprint!("{}", self.format_all());
    }

    #[allow(dead_code)]
    pub fn errors(&self) -> &Vec<SnlError>
    {
        &self.errors
    }

    pub fn count(&self) -> usize
    {
        self.errors.len()
    }
}
