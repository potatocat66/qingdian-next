//! 脚本内置函数（对应旧版 ScriptRuntime.BuiltinFunction）。

use crate::script::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Number(0.0))
}

fn next_random() -> u64 {
    static SEED: AtomicU64 = AtomicU64::new(0);
    let mut s = SEED.load(Ordering::Relaxed);
    if s == 0 {
        s = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15)
            | 1;
    }
    s ^= s << 13;
    s ^= s >> 7;
    s ^= s << 17;
    SEED.store(s, Ordering::Relaxed);
    s
}

/// 未知函数返回 None，调用方可给出本地化错误。
pub fn call(name: &str, args: &[Value]) -> Option<Result<Value, String>> {
    let result = match name.to_ascii_lowercase().as_str() {
        "random" => {
            let mut min = arg(args, 0).as_number().round() as i64;
            let mut max = arg(args, 1).as_number().round() as i64;
            if max < min {
                std::mem::swap(&mut min, &mut max);
            }
            let span = (max - min + 1).max(1) as u64;
            Ok(Value::Number((min + (next_random() % span) as i64) as f64))
        }
        "randomf" => {
            let mut min = arg(args, 0).as_number();
            let mut max = arg(args, 1).as_number();
            if max < min {
                std::mem::swap(&mut min, &mut max);
            }
            let ratio = (next_random() % 1_000_000) as f64 / 1_000_000.0;
            Ok(Value::Number(min + ratio * (max - min)))
        }
        "abs" => Ok(Value::Number(arg(args, 0).as_number().abs())),
        "min" => Ok(Value::Number(
            arg(args, 0).as_number().min(arg(args, 1).as_number()),
        )),
        "max" => Ok(Value::Number(
            arg(args, 0).as_number().max(arg(args, 1).as_number()),
        )),
        "round" => Ok(Value::Number(arg(args, 0).as_number().round())),
        "floor" => Ok(Value::Number(arg(args, 0).as_number().floor())),
        "ceil" => Ok(Value::Number(arg(args, 0).as_number().ceil())),
        "sqrt" => Ok(Value::Number(arg(args, 0).as_number().max(0.0).sqrt())),
        "pow" => Ok(Value::Number(
            arg(args, 0).as_number().powf(arg(args, 1).as_number()),
        )),
        "len" => Ok(Value::Number(arg(args, 0).as_text().chars().count() as f64)),
        "upper" => Ok(Value::Text(arg(args, 0).as_text().to_uppercase())),
        "lower" => Ok(Value::Text(arg(args, 0).as_text().to_lowercase())),
        "contains" => Ok(Value::Bool(
            arg(args, 0).as_text().contains(&arg(args, 1).as_text()),
        )),
        "str" => Ok(Value::Text(arg(args, 0).as_text())),
        "num" => Ok(Value::Number(arg(args, 0).as_number())),
        _ => return None,
    };
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basics() {
        assert_eq!(
            call("max", &[Value::Number(3.0), Value::Number(5.0)]).unwrap().unwrap().as_number(),
            5.0
        );
        assert_eq!(
            call("len", &[Value::Text("abcd".into())]).unwrap().unwrap().as_number(),
            4.0
        );
        assert!(call("nope", &[]).is_none());
    }
}
