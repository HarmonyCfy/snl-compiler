use snl::{compile, read_bytecode, run, write_bytecode, CompileMode};
use std::{fs::read_to_string, path::Path, process::exit};

fn main()
{
    let args: Vec<String> = std::env::args().collect();

    let (mode, input_path) = match parse_args(&args)
    {
        Ok(r) => r,
        Err(msg) =>
        {
            eprintln!("{msg}");
            print_usage();
            exit(1);
        }
    };

    match mode
    {
        CompileMode::RunOnly =>
        {
            let chunk = read_bytecode(&input_path).unwrap_or_else(|e| {
                eprintln!("{e}");
                exit(1);
            });
            run(chunk);
        }

        CompileMode::CompileOnly =>
        {
            let source = read_to_string(&input_path).unwrap_or_else(|e| {
                eprintln!("无法读取源文件 '{input_path}': {e}");
                exit(1);
            });

            if let Some(chunk) = compile(&source)
            {
                let output_path = change_extension(&input_path, "snbc");
                write_bytecode(&chunk, &output_path).unwrap_or_else(|e| {
                    eprintln!("{e}");
                    exit(1);
                });
                println!("编译成功!\n已生成字节码文件: {output_path}");
            }
            else
            {
                exit(1)
            }
        }

        CompileMode::Full =>
        {
            let source = read_to_string(&input_path).unwrap_or_else(|e| {
                eprintln!("无法读取源文件 '{input_path}': {e}");
                exit(1);
            });

            if let Some(chunk) = compile(&source)
            {
                let output_path = change_extension(&input_path, "snbc");
                write_bytecode(&chunk, &output_path).unwrap_or_else(|e| {
                    eprintln!("{e}");
                    exit(1);
                });
                println!("编译成功!\n已生成字节码文件: {output_path}");
                run(chunk);
            }
            else
            {
                exit(1)
            }
        }
    }
}

fn parse_args(args: &[String]) -> Result<(CompileMode, String), String>
{
    let mut mode = CompileMode::Full;
    let mut path = None;

    for arg in args.iter().skip(1)
    {
        match arg.as_str()
        {
            "-o" if mode == CompileMode::Full => mode = CompileMode::CompileOnly,
            "-r" if mode == CompileMode::Full => mode = CompileMode::RunOnly,
            "-o" | "-r" => return Err("错误：不能同时使用 -o 和 -r".into()),
            "-h" | "--help" => return Err("显示帮助".into()),
            s if s.starts_with('-') => return Err(format!("错误：未知选项 '{s}'")),
            _ if path.is_some() => return Err(format!("错误：多余的参数 '{arg}'")),
            _ => path = Some(arg.clone()),
        }
    }

    Ok((mode, path.ok_or_else(|| "错误：未指定输入文件".to_string())?))
}

/// 打印使用说明
fn print_usage()
{
    eprintln!(
        r#"用法: snl [选项] <文件>

选项:
    -o          只编译，生成 .snbc 字节码文件（不运行）
    -r          只运行 .snbc 字节码文件（不编译）
    -h, --help  显示此帮助

示例:
    snl program.snl         编译并运行 program.snl
    snl -o program.snl      编译生成 program.snbc
    snl -r program.snbc     运行 program.snbc

可设置环境变量:
    SNL_SHOW_CODES = 1      开启编译后输出字节码(默认为1)
    SNL_TRACE = 1           开启运行时栈追踪(默认为1)
"#
    );
}

/// 替换文件扩展名
fn change_extension(path: &str, new_ext: &str) -> String
{
    let p = Path::new(path);
    match p.extension()
    {
        Some(_) =>
        {
            let stem = p.file_stem().unwrap().to_str().unwrap();
            format!("{}.{new_ext}", p.with_file_name(stem).display())
        }
        None => format!("{path}.{new_ext}"),
    }
}
