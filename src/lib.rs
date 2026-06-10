use ifmt::iprintln;

use frontend::parser::Parser;
use frontend::scanner::Scanner;
use frontend::semantic_analyzer::semantic::SemanticAnalyzer;
use util::error::ErrorCollector;

use crate::backend::chunk::{Chunk, ConstChunk};
use crate::backend::codegen::Codegen;
use crate::backend::vm::Vm;
use crate::frontend::fold_value::fold_stmts;
use crate::frontend::lifter::lift_all;

mod backend;
mod frontend;
mod util;

/// 编译模式
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CompileMode
{
    /// 编译并运行（默认）
    Full,
    /// 只编译，生成字节码文件
    CompileOnly,
    /// 只运行字节码文件
    RunOnly,
}

/// 编译源文件：词法分析 → 语法分析 → 语义分析 → λ‑lifting → 代码优化 → 生成字节码
pub fn compile(source: &str) -> Option<Chunk>
{
    let mut scanner = Scanner::new(source);
    let tokens = scanner.scan_tokens();

    let mut ec = ErrorCollector::new(source);
    let mut parser = Parser::new(&tokens, &mut ec);
    let mut program = parser.parse();
    if ec.has_error()
    {
        iprintln!("语法错误: 共 {ec.count()} 个错误");
        ec.print_all();
        return None;
    }

    let mut analyzer = SemanticAnalyzer::new(&mut ec);
    analyzer.register_natives();
    analyzer.analyze(&mut program);
    if analyzer.ec.has_error()
    {
        iprintln!("语义错误: 共 {ec.count()} 个错误");
        ec.print_all();
        return None;
    }

    // λ‑lifting,用来处理嵌套函数
    lift_all(&mut program);
    // 常量折叠
    fold_stmts(&mut program.body);

    let codegen = Codegen::new(&analyzer.type_table);
    let chunk = codegen.generate(&program);

    let show_codes =
        std::env::var("SNL_SHOW_CODES").map(|v| v == "1" || v.to_lowercase() == "true").unwrap_or(true);
    if show_codes
    {
        chunk.disassemble();
    }

    Some(chunk)
}

/// 运行字节码
pub fn run(chunk: Chunk)
{
    let mut vm = Vm::new(chunk);
    if let Err(e) = vm.run()
    {
        println!("==== runtime error ====\n{e}");
    }
    if vm.stack_trace
    {
        println!("==== output ====");
        iprintln!("{vm.output}")
    }
}

/// 从文件读取字节码
pub fn read_bytecode(path: &str) -> std::io::Result<Chunk>
{
    let json = std::fs::read_to_string(path)?;
    let chunk: ConstChunk = serde_json::from_str(&json)?;
    Ok(chunk.to_chunk())
}

/// 将字节码写入文件
pub fn write_bytecode(chunk: &Chunk, path: &str) -> std::io::Result<()>
{
    let chunk = ConstChunk::from_chunk(chunk.clone());
    chunk.save_chunk_json_compact_lines(path)
}

#[cfg(test)]
mod backend_tests
{
    use super::*;

    fn run_test(source: &str)
    {
        let chunk = compile(source).unwrap();
        run(chunk);
    }

    #[test]
    fn test_empty()
    {
        run_test(
            r#"program test_empty
begin
end."#,
        );
    }

    #[test]
    fn test_write()
    {
        run_test(
            r#"program test_write
begin
    write(42);
end."#,
        );
    }

    #[test]
    fn test_bin()
    {
        run_test(
            r#"program test_bin
    write(2 + 3 * 4);
    write(10 > 5);
    write(3 = 4);
    write(true and false);
end."#,
        );
    }

    #[test]
    fn test_unary()
    {
        run_test(
            r#"program test_unary
begin
    write(-2);
    write(not true);
end."#,
        );
    }

    #[test]
    fn test_local()
    {
        run_test(
            r#"program test_local
var integer x, y;
begin
    x := 10;
    y := x + 5;
    write(y);
end."#,
        );
    }

    #[test]
    fn test_read()
    {
        run_test(
            r#"program test_read
var 
    integer age;
    char initial;
    str name;
begin
    read(age);
    read(initial);
    read(name);
    write(age);
    write(initial);
    write(name);
end."#,
        );
    }

    #[test]
    fn test_if()
    {
        run_test(
            r#"program test_if
var integer x;
begin
    x := 10;
    if x > 5 then
        write(x);
    else
        write(x + 1);
    endif;
end."#,
        );
    }

    #[test]
    fn test_while()
    {
        run_test(
            r#"program test_while
var integer x;
begin
    x := 0;
    while x < 10 do
        write(x);
        x := x + 1;
    endwh;
end."#,
        );
    }

    #[test]
    fn test_array()
    {
        run_test(
            r#"program test_array
var 
    array [0..5] of integer arr;
    integer i;
begin
    i := 0;
    while i <= 5 do
        write(arr[i]);
        i := i + 1
    endwh;

    i := 0;
    while i <= 5 do
        arr[i] := i * 10;
        i := i + 1
    endwh;

    i := 0;
    while i <= 5 do
        write(arr[i]);
        i := i + 1
    endwh
end."#,
        );
    }

    #[test]
    fn test_record()
    {
        run_test(
            r#"program test_record
type Point = record integer x; integer y; end;
var 
    Point p;
begin
    p.x := 3;
    p.y := 4;
    write(p.x);
    write(p.y);
    p.x := p.x + 1;
    write(p.x);
end.
        "#,
        );
    }

    #[test]
    fn test_short_circuit()
    {
        run_test(
            r#"program test_short_circuit
begin
    write(true or (1 / 0 = 0));   # 应输出 true，不触发除零
    write(false and (1 / 0 = 0)); # 应输出 false，不触发除零
end."#,
        );
    }

    #[test]
    fn test_proc_no_args()
    {
        run_test(
            r#"program test_proc_no_args
procedure p();
begin
    write(10);
end
begin
    p();
end."#,
        );
    }

    #[test]
    fn test_proc_args()
    {
        run_test(
            r#"program test_proc_args
procedure p(integer x);
begin
    write(x+1);
end
begin
    p(9);
end."#,
        );
    }

    #[test]
    fn test_proc_ref_args()
    {
        run_test(
            r#"program test_proc_ref_args
var integer a, b;

procedure swap(VAR integer x; VAR integer y);
    var integer tmp;
begin
    tmp := x;
    x := y;
    y := tmp
end

begin
    a := 3;
    b := 7;
    swap(a, b);
    write(a);
    write(b);
end."#,
        );
    }

    #[test]
    fn test_lift_1()
    {
        run_test(
            r#"program test_lift_1
var integer global;

procedure outer(integer y);
    var integer z;
    procedure inner();
    begin
        z := global + y;
        write(z)
    end
begin
    inner()
end

begin
    global := 10;
    outer(5)
end."#,
        )
    }

    #[test]
    fn test_lift_2()
    {
        run_test(
            r#"program test_lift_2
var integer result;

procedure Level1(integer a);
    var integer b;
    procedure Level2();
        var integer c;
        procedure Level3();
        begin
            c := a + b;
            result := c * 2;
            write(result)
        end
    begin
        b := a * 3;
        Level3()
    end
begin
    Level2()
end

begin
    result := 0;
    Level1(7)
end."#,
        );
    }

    #[test]
    fn test_lift_3()
    {
        run_test(
            r#"program test_lift_3
var integer count;

procedure Recursive(integer n);
begin
    if n > 0 then
        count := count + 1;
        Recursive(n - 1)
    else
    fi
end

begin
    count := 0;
    Recursive(5);
    write(count)
end."#,
        );
    }

    #[test]
    fn test_lift_4()
    {
        run_test(
            r#"program RecursiveNested;
var integer result;

procedure Factorial(integer n)
begin
    if n <= 1 then
        result := 1
    else
        Factorial(n - 1);
        result := result * n;
    fi
end

procedure Compute()
    procedure Helper(integer x)
    begin
        if x <= 1 then
            result := 1;
        else
            Helper(x - 1);
            result := result * x;
        fi
    end
begin
    Helper(5);
end

begin
    result := 0;
    Factorial(5);
    write(result);   # 期望输出 120

    result := 0;
    Compute();
    write(result);    # 期望输出 120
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
            r#"program test_for;
var integer x;
begin
    x := 0;
    for i in 1..4 do
        x := i;
        write(x)
    endfor;
    write(x)   # 应输出 3
end."#,
        );
    }

    #[test]
    fn test_let()
    {
        run_test(
            r#"program test_let;
begin
    let a := 10;
    let b: int = a + 5;
    write(a, b); 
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
    greet("Alice");
end."#,
        );
    }

    #[test]
    fn test_native()
    {
        run_test(
            r#"program test_native
fn fibonacci(int n): int
begin
    if n <= 1 then
        return n;
    else
        return fibonacci(n - 1) + fibonacci(n - 2);
    fi
end

begin
    let _start := clock();
    write(fibonacci(20));
    let _end := clock();
    write("time:", _end - _start);
end."#,
        );
    }

    #[test]
    fn test_fmt()
    {
        run_test(
            r#"program test_fmt
begin
    let a := 10;
    let b := "hello";
    write("a =", a, ",b =", b);
    println("a = {}, b = {}", a, b);
    println("a = {0}, b = {1}", a, b);
    println("a = {1}, b = {0}", a, b);
    println("a = {1}, b = {}", a, b);
end."#,
        );
    }

    #[test]
    fn test_fold_value()
    {
        run_test(
            r#"program test_fmt
begin
    let a := 1+2*3;
    let b := "hello"+" world";
    let c := !true;
end."#,
        );
    }
}
