//! 表达式解析与求值（对应旧版 ScriptExpression）。
//!
//! 支持：数字 / 字符串 / 布尔 / 变量 / 函数调用 / 一元 - ! / 括号 /
//! `+ - * / %`、比较、`&& ||`，字符串 `+` 为拼接。

use crate::script::Value;

#[derive(Debug, Clone)]
pub enum Expr {
    Literal(Value),
    Var(String),
    Unary(char, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

/// 解析表达式；失败返回错误信息。
pub fn parse(text: &str) -> Result<Expr, String> {
    let mut p = Parser {
        chars: text.chars().collect(),
        pos: 0,
    };
    let expr = p.parse_or()?;
    p.skip_ws();
    if p.pos < p.chars.len() {
        let rest: String = p.chars[p.pos..].iter().collect();
        return Err(format!("多余的内容「{}」", rest));
    }
    Ok(expr)
}

/// 求值；变量与函数由调用方提供。
pub fn eval(
    expr: &Expr,
    get_var: &dyn Fn(&str) -> Result<Value, String>,
    call_fn: &dyn Fn(&str, &[Value]) -> Result<Value, String>,
) -> Result<Value, String> {
    match expr {
        Expr::Literal(v) => Ok(v.clone()),
        Expr::Var(name) => get_var(name),
        Expr::Unary(op, inner) => {
            let v = eval(inner, get_var, call_fn)?;
            match op {
                '-' => Ok(Value::Number(-v.as_number())),
                '!' => Ok(Value::Bool(!v.truthy())),
                _ => Ok(v),
            }
        }
        Expr::Binary(op, left, right) => {
            let a = eval(left, get_var, call_fn)?;
            match *op {
                "&&" => {
                    if !a.truthy() {
                        return Ok(Value::Bool(false));
                    }
                    return Ok(Value::Bool(eval(right, get_var, call_fn)?.truthy()));
                }
                "||" => {
                    if a.truthy() {
                        return Ok(Value::Bool(true));
                    }
                    return Ok(Value::Bool(eval(right, get_var, call_fn)?.truthy()));
                }
                _ => {}
            }
            let b = eval(right, get_var, call_fn)?;
            match *op {
                "+" => {
                    if matches!(a, Value::Text(_)) || matches!(b, Value::Text(_)) {
                        Ok(Value::Text(format!("{}{}", a.as_text(), b.as_text())))
                    } else {
                        Ok(Value::Number(a.as_number() + b.as_number()))
                    }
                }
                "-" => Ok(Value::Number(a.as_number() - b.as_number())),
                "*" => Ok(Value::Number(a.as_number() * b.as_number())),
                "/" => {
                    if b.as_number().abs() < 1e-12 {
                        Err("除以 0".into())
                    } else {
                        Ok(Value::Number(a.as_number() / b.as_number()))
                    }
                }
                "%" => {
                    if b.as_number().abs() < 1e-12 {
                        Err("除以 0".into())
                    } else {
                        Ok(Value::Number(a.as_number() % b.as_number()))
                    }
                }
                "==" => Ok(Value::Bool(a.equals(&b))),
                "!=" => Ok(Value::Bool(!a.equals(&b))),
                "<" => Ok(Value::Bool(a.compare(&b).is_lt())),
                "<=" => Ok(Value::Bool(!a.compare(&b).is_gt())),
                ">" => Ok(Value::Bool(a.compare(&b).is_gt())),
                ">=" => Ok(Value::Bool(!a.compare(&b).is_lt())),
                other => Err(format!("未知运算符 {}", other)),
            }
        }
        Expr::Call(name, args) => {
            let mut values = Vec::with_capacity(args.len());
            for arg in args {
                values.push(eval(arg, get_var, call_fn)?);
            }
            call_fn(name, &values)
        }
    }
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_and()?;
        while self.consume("||") {
            left = Expr::Binary("||", Box::new(left), Box::new(self.parse_and()?));
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_compare()?;
        while self.consume("&&") {
            left = Expr::Binary("&&", Box::new(left), Box::new(self.parse_compare()?));
        }
        Ok(left)
    }

    fn parse_compare(&mut self) -> Result<Expr, String> {
        let left = self.parse_add()?;
        for op in ["==", "!=", "<=", ">=", "<", ">"] {
            if self.consume(op) {
                return Ok(Expr::Binary(op, Box::new(left), Box::new(self.parse_add()?)));
            }
        }
        Ok(left)
    }

    fn parse_add(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_mul()?;
        loop {
            if self.consume("+") {
                left = Expr::Binary("+", Box::new(left), Box::new(self.parse_mul()?));
            } else if self.consume("-") {
                left = Expr::Binary("-", Box::new(left), Box::new(self.parse_mul()?));
            } else {
                return Ok(left);
            }
        }
    }

    fn parse_mul(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_unary()?;
        loop {
            if self.consume("*") {
                left = Expr::Binary("*", Box::new(left), Box::new(self.parse_unary()?));
            } else if self.consume("/") {
                left = Expr::Binary("/", Box::new(left), Box::new(self.parse_unary()?));
            } else if self.consume("%") {
                left = Expr::Binary("%", Box::new(left), Box::new(self.parse_unary()?));
            } else {
                return Ok(left);
            }
        }
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        if self.consume("!") {
            return Ok(Expr::Unary('!', Box::new(self.parse_unary()?)));
        }
        if self.consume("-") {
            return Ok(Expr::Unary('-', Box::new(self.parse_unary()?)));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        self.skip_ws();
        let ch = *self.chars.get(self.pos).ok_or("表达式不完整")?;

        if ch == '(' {
            self.pos += 1;
            let inner = self.parse_or()?;
            self.skip_ws();
            if !self.consume(")") {
                return Err("缺少右括号".into());
            }
            return Ok(inner);
        }

        if ch == '"' || ch == '\'' {
            let quote = ch;
            self.pos += 1;
            let mut text = String::new();
            while self.pos < self.chars.len() {
                let c = self.chars[self.pos];
                self.pos += 1;
                if c == quote {
                    return Ok(Expr::Literal(Value::Text(text)));
                }
                if c == '\\' && self.pos < self.chars.len() {
                    let esc = self.chars[self.pos];
                    self.pos += 1;
                    text.push(match esc {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        other => other,
                    });
                } else {
                    text.push(c);
                }
            }
            return Err("字符串没有结束引号".into());
        }

        if ch.is_ascii_digit() || (ch == '.' && self.peek_is_digit()) {
            let start = self.pos;
            while self.pos < self.chars.len()
                && (self.chars[self.pos].is_ascii_digit() || self.chars[self.pos] == '.')
            {
                self.pos += 1;
            }
            let text: String = self.chars[start..self.pos].iter().collect();
            let number = text.parse::<f64>().map_err(|_| format!("非法数字「{}」", text))?;
            return Ok(Expr::Literal(Value::Number(number)));
        }

        if ch.is_alphabetic() || ch == '_' || ch == '$' || !ch.is_ascii() {
            if ch == '$' {
                self.pos += 1;
            }
            let start = self.pos;
            while self.pos < self.chars.len() {
                let c = self.chars[self.pos];
                if c.is_alphanumeric() || c == '_' || !c.is_ascii() {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if self.pos == start {
                return Err("$ 后缺少变量名".into());
            }
            let name: String = self.chars[start..self.pos].iter().collect();
            self.skip_ws();
            if self.pos < self.chars.len() && self.chars[self.pos] == '(' {
                self.pos += 1;
                let mut args = Vec::new();
                self.skip_ws();
                if self.pos < self.chars.len() && self.chars[self.pos] == ')' {
                    self.pos += 1;
                } else {
                    loop {
                        args.push(self.parse_or()?);
                        self.skip_ws();
                        if self.consume(",") {
                            continue;
                        }
                        if self.consume(")") {
                            break;
                        }
                        return Err("函数参数缺少逗号或右括号".into());
                    }
                }
                return Ok(Expr::Call(name, args));
            }
            return Ok(match name.to_ascii_lowercase().as_str() {
                "true" => Expr::Literal(Value::Bool(true)),
                "false" => Expr::Literal(Value::Bool(false)),
                _ => Expr::Var(name),
            });
        }

        Err(format!("无法识别的字符「{}」", ch))
    }

    fn peek_is_digit(&self) -> bool {
        self.chars
            .get(self.pos + 1)
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false)
    }

    fn consume(&mut self, token: &str) -> bool {
        self.skip_ws();
        let t: Vec<char> = token.chars().collect();
        if self.pos + t.len() > self.chars.len() {
            return false;
        }
        if self.chars[self.pos..self.pos + t.len()] == t[..] {
            self.pos += t.len();
            true
        } else {
            false
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.chars.len() && self.chars[self.pos].is_whitespace() {
            self.pos += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::functions;

    fn eval_text(text: &str) -> Result<Value, String> {
        let expr = parse(text)?;
        eval(
            &expr,
            &|name| match name {
                "x" => Ok(Value::Number(10.0)),
                _ => Err(format!("未定义的变量「{}」", name)),
            },
            &|name, args| functions::call(name, args).unwrap_or_else(|| Err(format!("未知函数「{}」", name))),
        )
    }

    #[test]
    fn precedence() {
        assert_eq!(eval_text("1 + 2 * 3").unwrap().as_number(), 7.0);
        assert_eq!(eval_text("(1 + 2) * 3").unwrap().as_number(), 9.0);
    }

    #[test]
    fn logic_and_text() {
        assert!(eval_text("1 < 2 && 3 > 2").unwrap().truthy());
        assert_eq!(eval_text("len(\"abc\" + \"de\")").unwrap().as_number(), 5.0);
        assert_eq!(eval_text("x + 5").unwrap().as_number(), 15.0);
    }

    #[test]
    fn errors() {
        assert!(parse("1 +").is_err());
        assert!(eval_text("y + 1").is_err());
    }
}

