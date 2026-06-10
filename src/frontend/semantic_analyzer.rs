pub mod semantic;
pub mod sym_table;
pub mod type_table;

#[cfg(test)]
mod tests
{
    use crate::frontend::semantic_analyzer::semantic::SemanticAnalyzer;
    use crate::util::error;
    use crate::*;

    /// 辅助函数：编译源代码，返回错误列表（如果有）
    fn compile_and_get_errors(source: &str) -> Vec<error::SnlError>
    {
        let mut scanner = Scanner::new(source);
        let tokens = scanner.scan_tokens();

        let mut ec = ErrorCollector::new(source);
        let mut parser = Parser::new(&tokens, &mut ec);
        let mut program = parser.parse();

        let mut analyzer = SemanticAnalyzer::new(&mut ec);
        analyzer.analyze(&mut program);
        ec.errors().clone()
    }

    /// 断言编译通过（无错误）
    fn assert_no_errors(source: &str)
    {
        let errors = compile_and_get_errors(source);
        if !errors.is_empty()
        {
            eprintln!("预期外的错误");
            for e in &errors
            {
                eprintln!("{}", e);
            }
            panic!("预期没有错误,实际有 {} 个", errors.len());
        }
    }

    /// 断言编译失败，且至少包含指定种类的错误
    fn assert_has_error(source: &str, expected_kind: error::ErrorKind)
    {
        let errors = compile_and_get_errors(source);
        if errors.is_empty()
        {
            panic!("预期错误类型为 {:?}, 实际没有错误", expected_kind);
        }
        let found = errors.iter().any(|e| e.kind == expected_kind);
        if !found
        {
            eprintln!("发现错误:");
            for e in &errors
            {
                eprintln!("{}", e);
            }
            panic!("预期错误类型为 {:?}, 但是实际错误里没有", expected_kind);
        }
    }

    macro_rules! assert_has_error {
        ($source: expr, $expected: ident) => {{
            use crate::util::error;
            use crate::util::error::CompileError::*;
            assert_has_error($source, error::ErrorKind::Compile($expected));
        }};
    }

    // ================== 正确用例 ==================

    #[test]
    fn correct_simple_assign()
    {
        assert_no_errors(
            r#"program P
var integer x;
begin
    x := 10;
    write(x)
end."#,
        );
    }

    #[test]
    fn correct_bool_and_condition()
    {
        assert_no_errors(
            r#"program P
var integer a, b;
begin
    a := 1;
    b := 2;
    if (a < b) and (b > 0) then
        write(1)
    else
        write(0)
    fi
end."#,
        );
    }

    #[test]
    fn correct_procedure_call()
    {
        assert_no_errors(
            r#"program P
var integer x;
procedure AddOne(integer n);
begin
    x := n + 1
end
begin
    AddOne(5);
    write(x)
end."#,
        );
    }

    #[test]
    fn correct_nested_procedure_and_record()
    {
        assert_no_errors(
            r#"program P
type Point = record integer x; integer y; end;
var Point p;
procedure Move(integer dx; integer dy);
begin
    p.x := p.x + dx;
    p.y := p.y + dy
end
begin
    p.x := 0;
    p.y := 0;
    Move(3, 4);
    write(p.x);
    write(p.y)
end."#,
        );
    }

    #[test]
    fn correct_array_usage()
    {
        assert_no_errors(
            r#"program P
var 
    array [1..5] of integer arr;
    integer i;
begin
    i := 1;
    arr[i] := 10;
    write(arr[1])
end."#,
        );
    }

    // ================== 错误用例 ==================

    #[test]
    fn error_duplicate_var()
    {
        assert_has_error!(
            r#"program P
var 
    integer x;
    integer x;
begin
end."#,
            DuplicateDefinition
        );
    }

    #[test]
    fn error_undefined_var()
    {
        assert_has_error!(
            r#"program P
begin
    x := 5
end."#,
            UndefinedIdentifier
        );
    }

    #[test]
    fn error_identifier_kind_mismatch()
    {
        assert_has_error!(
            r#"program P
var integer v;
procedure p();
begin
end
begin
    v := p
end."#,
            UnexpectedIdentifierKind
        );
    }

    #[test]
    fn error_array_index_out_of_bounds_constant()
    {
        assert_has_error!(
            r#"program P
var array [1..3] of integer a;
begin
    a[5] := 1
end."#,
            ArrayIndexOutOfBounds
        );
    }

    #[test]
    fn error_illegal_field_access()
    {
        assert_has_error!(
            r#"program P
type Point = record integer x; integer y; end;
var Point p;
begin
    p.z := 1
end."#,
            IllegalFieldOrIndexAccess
        );
    }

    #[test]
    fn error_type_mismatch_assign()
    {
        assert_has_error!(
            r#"program P
var 
    integer x;
    char c;
begin
    x := c
end."#,
            TypeMismatch
        );
    }

    #[test]
    fn error_not_a_variable_assign_to_literal()
    {
        assert_has_error!(
            r#"program P
procedure p();
begin 
end
begin
    p := 10
end."#,
            NotAVariable
        );
    }

    #[test]
    fn error_argument_count_mismatch()
    {
        assert_has_error!(
            r#"program P
procedure Foo(integer a);
begin 
end
begin
    Foo(1, 2)
end."#,
            ArgumentCountMismatch
        );
    }

    #[test]
    fn error_argument_type_mismatch()
    {
        assert_has_error!(
            r#"program P
procedure Foo(integer a);
begin 
end
begin
    Foo('c')
end."#,
            ArgumentTypeMismatch
        );
    }

    #[test]
    fn error_not_a_procedure()
    {
        assert_has_error!(
            r#"program P
var integer f;
begin
    f(10)
end."#,
            NotAProcedure
        );
    }

    #[test]
    fn error_condition_not_bool()
    {
        assert_has_error!(
            r#"program P
var integer x;
begin
    x := 5;
    if x then
        write(1)
    else
        write(0)
    fi
end."#,
            ConditionNotBool
        );
    }

    #[test]
    fn error_incompatible_operands_addition()
    {
        assert_has_error!(
            r#"program P
var 
    integer x;
    char c;
begin
    x := 1 + c
end."#,
            IncompatibleOperands
        );
    }

    #[test]
    fn error_incompatible_operands_comparison()
    {
        assert_has_error!(
            r#"program P
var 
    integer x;
    char c;
begin
    if x = c then
        write(1)
    else
        write(0)
    fi
end."#,
            IncompatibleOperands
        );
    }

    #[test]
    fn error_illegal_read()
    {
        assert_has_error!(
            r#"program P
var 
    bool x;
begin
    read(x)
end."#,
            IllegalTypeForRead
        );
    }
}
